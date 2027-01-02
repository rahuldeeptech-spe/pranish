use crate::words;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub lo: usize,
    pub hi: usize,
}
impl Span {
    pub fn new(lo: usize, hi: usize) -> Span {
        Span { lo, hi }
    }
    pub fn to(self, o: Span) -> Span {
        Span { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Hi,
}

#[derive(Clone, Debug)]
pub struct Msg {
    pub en: String,
    pub hi: String,
}
impl Msg {
    pub fn get(&self, l: Lang) -> &str {
        if l == Lang::Hi { &self.hi } else { &self.en }
    }
}
#[macro_export]
macro_rules! msg {
    ($en:literal, $hi:literal $(,)?) => {
        $crate::diag::Msg { en: format!($en), hi: format!($hi) }
    };
    ($en:literal, $hi:literal, $a:expr) => {
        $crate::diag::Msg { en: format!($en, $a), hi: format!($hi, $a) }
    };
}

#[derive(Clone, Debug)]
pub struct Fix {
    pub span: Span,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub code: &'static str,
    pub span: Span,
    pub msg: Msg,
    pub notes: Vec<(Span, Msg)>,
    pub help: Option<Msg>,
    pub fix: Option<Fix>,
}
impl Diag {
    pub fn new(code: &'static str, span: Span, msg: Msg) -> Diag {
        Diag { code, span, msg, notes: vec![], help: None, fix: None }
    }
    pub fn note(mut self, s: Span, m: Msg) -> Diag {
        self.notes.push((s, m));
        self
    }
    pub fn help(mut self, m: Msg) -> Diag {
        self.help = Some(m);
        self
    }
    pub fn fix(mut self, span: Span, text: impl Into<String>) -> Diag {
        self.fix = Some(Fix { span, text: text.into() });
        self
    }
    pub fn is_error(&self) -> bool {
        self.code.starts_with('E')
    }
}

pub struct File {
    pub name: String,
    pub text: String,
    pub base: usize,
    lines: Vec<usize>,
}
#[derive(Default)]
pub struct Source {
    pub files: Vec<File>,
}
impl Source {
    pub fn add(&mut self, name: &str, text: String) -> usize {
        let base = self.files.last().map(|f| f.base + f.text.len() + 1).unwrap_or(0);
        let mut lines = vec![0];
        lines.extend(text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i + 1));
        self.files.push(File { name: name.into(), text, base, lines });
        self.files.len() - 1
    }
    pub fn file(&self, off: usize) -> usize {
        self.files.partition_point(|f| f.base <= off).max(1) - 1
    }
    pub fn pos(&self, off: usize) -> (usize, usize) {
        let f = &self.files[self.file(off)];
        let off = (off - f.base).min(f.text.len());
        let l = f.lines.partition_point(|&s| s <= off) - 1;
        let mut e = off;
        while !f.text.is_char_boundary(e) {
            e -= 1;
        }
        (l + 1, f.text[f.lines[l]..e].chars().count() + 1)
    }
    fn line(&self, off: usize) -> &str {
        let f = &self.files[self.file(off)];
        let n = self.pos(off).0;
        let b = f.lines.get(n).copied().unwrap_or(f.text.len());
        f.text[f.lines[n - 1]..b].trim_end_matches(['\n', '\r'])
    }
    pub fn slice(&self, s: Span) -> &str {
        let f = &self.files[self.file(s.lo)];
        &f.text[s.lo - f.base..s.hi - f.base]
    }
}

pub fn render(d: &Diag, src: &Source, lang: Lang, color: bool) -> String {
    let c = |code: &str, s: &str| if color { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() };
    let (word, col) = match (d.is_error(), lang) {
        (true, Lang::En) => ("error", "1;31"),
        (true, Lang::Hi) => ("त्रुटि", "1;31"),
        (false, Lang::En) => ("warning", "1;33"),
        (false, Lang::Hi) => ("चेतावनी", "1;33"),
    };
    let (l, k) = src.pos(d.span.lo);
    let mut o = format!("{}: {}\n", c(col, &format!("{word} {}", d.code)), c("1", d.msg.get(lang)));
    o += &format!("  {} {}:{}:{}\n", c("36", "-->"), src.files[src.file(d.span.lo)].name, l, k);
    let mut marks: Vec<(Span, Option<&Msg>, char)> = d.notes.iter().map(|(s, m)| (*s, Some(m), '-')).collect();
    marks.push((d.span, None, '^'));
    let home = src.file(d.span.lo);
    marks.sort_by_key(|m| (src.file(m.0.lo) != home, m.0.lo));
    let w = marks.iter().map(|m| src.pos(m.0.lo).0.to_string().len()).max().unwrap_or(1);
    let mut last = (home, 0);
    for (s, m, ch) in marks {
        let (l, k) = src.pos(s.lo);
        let text = src.line(s.lo);
        let here = (src.file(s.lo), l);
        if here.0 != last.0 {
            o += &format!("  {} {}:{}:{}\n", c("36", "-->"), src.files[here.0].name, l, k);
        }
        if here != last {
            o += &format!("{} {}\n", c("36", &format!("{l:>w$} |")), text);
            last = here;
        }
        let (l2, k2) = src.pos(s.hi);
        let n = if l2 == l { k2.saturating_sub(k).max(1) } else { text.chars().count().saturating_sub(k - 1).max(1) };
        let pad: String = text.chars().take(k - 1).filter(|c| !words::mark(*c)).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        let hidden = text.chars().skip(k - 1).take(n).filter(|c| words::mark(*c)).count();
        let mark = ch.to_string().repeat(n.saturating_sub(hidden).max(1));
        let tail = m.map(|m| format!(" {}", m.get(lang))).unwrap_or_default();
        o += &format!("{} {pad}{}\n", c("36", &format!("{:>w$} |", "")), c(if ch == '^' { col } else { "36" }, &(mark + &tail)));
    }
    if let Some(h) = &d.help {
        o += &format!("{}: {}\n", c("1;32", if lang == Lang::Hi { "सुझाव" } else { "help" }), h.get(lang));
    }
    o
}

pub fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            '\t' => o += "\\t",
            c if (c as u32) < 32 => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o + "\""
}

pub fn to_json(ds: &[Diag], src: &Source) -> String {
    let range = |s: Span| {
        let ((l, c), (l2, c2)) = (src.pos(s.lo), src.pos(s.hi));
        format!("\"line\":{l},\"column\":{c},\"end_line\":{l2},\"end_column\":{c2}")
    };
    let two = |m: &Msg| format!("{{\"en\":{},\"hi\":{}}}", json_str(&m.en), json_str(&m.hi));
    let items: Vec<String> = ds
        .iter()
        .map(|d| {
            let notes: Vec<String> = d.notes.iter().map(|(s, m)| format!("{{\"file\":{},{},\"message\":{}}}", json_str(&src.files[src.file(s.lo)].name), range(*s), two(m))).collect();
            format!(
                "{{\"code\":\"{}\",\"severity\":\"{}\",\"file\":{},{},\"message\":{},\"notes\":[{}],\"help\":{},\"fix\":{}}}",
                d.code,
                if d.is_error() { "error" } else { "warning" },
                json_str(&src.files[src.file(d.span.lo)].name),
                range(d.span),
                two(&d.msg),
                notes.join(","),
                d.help.as_ref().map(two).unwrap_or("null".into()),
                d.fix.as_ref().map(|f| format!("{{{},\"text\":{}}}", range(f.span), json_str(&f.text))).unwrap_or("null".into())
            )
        })
        .collect();
    format!("{{\"version\":1,\"diagnostics\":[{}]}}", items.join(","))
}

pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    let mut prev2 = row.clone();
    for i in 1..=a.len() {
        let mut cur = vec![i];
        for j in 1..=b.len() {
            let mut v = (row[j] + 1).min(cur[j - 1] + 1).min(row[j - 1] + (a[i - 1] != b[j - 1]) as usize);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur.push(v);
        }
        prev2 = std::mem::replace(&mut row, cur);
    }
    row[b.len()]
}

pub fn closest<'a>(name: &str, options: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let n = name.chars().count();
    let mut best: Option<(usize, &str)> = None;
    for o in options {
        let longest = n.max(o.chars().count());
        let limit = if longest >= 5 { 2 } else { 1 };
        let d = distance(name, o);
        if d <= limit && d < n && best.is_none_or(|b| d < b.0 || (d == b.0 && o < b.1)) {
            best = Some((d, o));
        }
    }
    best.map(|b| b.1.to_string())
}
