use crate::diag::{Diag, Span};
use crate::{msg, words};

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Name(String),
    Type(String),
    Const(String),
    Int(u64),
    Float(f64),
    Str(String, String, usize),
    MStr(String, Vec<(String, usize)>),
    Kw(&'static str),
    P(&'static str),
    Nl,
    Eof,
}
#[derive(Clone, Debug)]
pub struct Token {
    pub t: Tok,
    pub span: Span,
}

pub const KEYWORDS: &[&str] = &[
    "import", "as", "pub", "const", "comptime", "struct", "enum", "interface", "impl", "for", "extern", "fn", "test", "fails",
    "let", "var", "catch", "else", "return", "fail", "break", "continue", "if", "in", "while", "scope",
    "arena", "unsafe", "defer", "assert", "spawn", "match", "and", "or", "not", "true", "false", "self", "mut", "take",
];
const PUNCT: &[&str] = &[
    "??", "->", "=>", "..", "+%", "-%", "*%", "+|", "-|", "==", "!=", "<=", ">=", "<<", ">>", "+=", "-=", "*=", "/=",
    "+", "-", "*", "/", "%", "&", "|", "^", "~", "<", ">", "=", "?", ".", ",", ":", ";", "(", ")", "[", "]", "{", "}", "@",
];
const CONTINUES: &[&str] = &[
    "{", "(", "[", ",", "=", "=>", "->", "??", "..", "+", "-", "*", "/", "%", "&", "|", "^", "<<", "==", "!=",
    "<=", ">=", "<", "+%", "-%", "*%", "+|", "-|", "+=", "-=", "*=", "/=", ".", ":", "and", "or", "not",
];

pub fn has_main(src: &str) -> bool {
    let toks = lex(src, 0, &mut vec![]);
    let mut depth = 0i32;
    for i in 0..toks.len() {
        match &toks[i].t {
            Tok::P("{") => depth += 1,
            Tok::P("}") => depth = (depth - 1).max(0),
            Tok::Kw("fn") if depth == 0 => {
                let mut j = i + 1;
                while matches!(toks.get(j).map(|t| &t.t), Some(Tok::Nl)) {
                    j += 1;
                }
                if matches!(toks.get(j).map(|t| &t.t), Some(Tok::Name(n)) if n == "main") {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub fn lex(src: &str, base: usize, ds: &mut Vec<Diag>) -> Vec<Token> {
    lex_as(src, base, ds, words::roman_mark(src).is_some())
}

pub fn lex_as(src: &str, base: usize, ds: &mut Vec<Diag>, roman: bool) -> Vec<Token> {
    let b = src.as_bytes();
    let mark = words::roman_mark(src).filter(|_| roman);
    let mut out: Vec<Token> = vec![];
    let mut stack: Vec<u8> = vec![];
    let mut i = 0;
    let mut nl: Option<usize> = None;
    let sp = |a: usize, z: usize| Span::new(base + a, base + z);
    while i < b.len() {
        if let Some((_, end)) = mark.filter(|(lo, _)| *lo == i) {
            i = end;
            continue;
        }
        let c = b[i];
        if c == b'\n' {
            let cont = match out.last() {
                None => true,
                Some(Token { t: Tok::P(p) | Tok::Kw(p), .. }) => CONTINUES.contains(p),
                _ => false,
            };
            if !cont && !matches!(stack.last(), Some(b'(' | b'[')) {
                nl.get_or_insert(i);
            }
            i += 1;
            continue;
        }
        if c == b' ' || c == b'\t' || c == b'\r' {
            i += 1;
            continue;
        }
        if src[i..].starts_with("//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if let Some(p) = nl.take() {
            if c != b'}' {
                out.push(Token { t: Tok::Nl, span: sp(p, p + 1) });
            }
        }
        let st = i;
        if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let w = &src[st..i];
            if i < b.len() && b[i] == b'"' && matches!(w, "sql" | "html" | "b") {
                let t = text(src, &mut i, w, base, ds);
                out.push(Token { t, span: sp(st, i) });
                continue;
            }
            let t = if let Some(en) = words::roman_english(w).filter(|_| roman) {
                words::token(en)
            } else if let Some(k) = KEYWORDS.iter().find(|k| **k == w) {
                Tok::Kw(k)
            } else if w.as_bytes()[0].is_ascii_uppercase() {
                if w.bytes().any(|c| c.is_ascii_lowercase()) {
                    if w.contains('_') {
                        ds.push(Diag::new("E0006", sp(st, i), msg!("type names do not use `_`: `{w}`", "टाइप के नाम में `_` नहीं आता: `{w}`")));
                    }
                    Tok::Type(w.into())
                } else {
                    Tok::Const(w.into())
                }
            } else {
                if w.bytes().any(|c| c.is_ascii_uppercase()) {
                    let mut s = String::new();
                    for ch in w.chars() {
                        if ch.is_uppercase() {
                            s.push('_');
                        }
                        s.push(ch.to_ascii_lowercase());
                    }
                    ds.push(
                        Diag::new("E0006", sp(st, i), msg!("names of values use lower_case: `{w}`", "वैल्यू के नाम lower_case में लिखें: `{w}`"))
                            .help(msg!("write `{s}`", "`{s}` लिखें"))
                            .fix(sp(st, i), s.clone()),
                    );
                }
                Tok::Name(w.into())
            };
            out.push(Token { t, span: sp(st, i) });
            continue;
        }
        if c.is_ascii_digit() {
            let no_float = matches!(out.last(), Some(Token { t: Tok::P("."), .. }));
            let t = number(src, &mut i, base, ds, no_float);
            out.push(Token { t, span: sp(st, i) });
            continue;
        }
        if c == b'"' {
            let t = text(src, &mut i, "", base, ds);
            out.push(Token { t, span: sp(st, i) });
            continue;
        }
        let habit = [("&&", "and"), ("||", "or")].iter().find(|h| src[i..].starts_with(h.0));
        if let Some((bad, good)) = habit {
            i += 2;
            ds.push(
                Diag::new("E0002", sp(st, i), msg!("Pranish writes `{good}` instead of `{bad}`", "Pranish में `{bad}` की जगह `{good}` लिखते हैं"))
                    .fix(sp(st, i), *good),
            );
            out.push(Token { t: Tok::Kw(good), span: sp(st, i) });
            continue;
        }
        if c == b'!' && matches!(b.get(i + 1), Some(b'(' | b'[')) && st > 0 && (b[st - 1].is_ascii_alphanumeric() || b[st - 1] == b'_') {
            i += 1;
            let name = match out.last() {
                Some(Token { t: Tok::Name(n), .. }) => n.clone(),
                _ => "name".into(),
            };
            let d = Diag::new("E0002", sp(st, i), msg!("Pranish has no macros: write `{name}(...)` without `!`", "Pranish में मैक्रो नहीं हैं: `!` के बिना `{name}(...)` लिखें")).fix(sp(st, i), "");
            ds.push(match name.as_str() {
                "println" | "eprintln" | "print" | "eprint" => d.help(msg!("`print(...)` already ends the line", "`print(...)` खुद नई लाइन पर छापता है")),
                "vec" => d.help(msg!("write a list directly: `[1, 2, 3]`", "लिस्ट सीधे लिखें: `[1, 2, 3]`")),
                "format" => d.help(msg!("put the values inside the text: \"${{name}}\"", "वैल्यू टेक्स्ट के अंदर लिखें: \"${{name}}\"")),
                _ => d,
            });
            continue;
        }
        if c == b'!' && b.get(i + 1) != Some(&b'=') {
            i += 1;
            ds.push(
                Diag::new("E0002", sp(st, i), msg!("Pranish writes `not` instead of `!`", "Pranish में `!` की जगह `not` लिखते हैं"))
                    .fix(sp(st, i), "not "),
            );
            out.push(Token { t: Tok::Kw("not"), span: sp(st, i) });
            continue;
        }
        if c == b'\'' {
            let mut j = i + 1;
            while j < b.len() && b[j] != b'\'' && b[j] != b'\n' {
                j += 1;
            }
            let closed = j < b.len() && b[j] == b'\'';
            let inner = src[i + 1..j].to_string();
            i = if closed { j + 1 } else { j };
            ds.push(
                Diag::new("E0003", sp(st, i), msg!("text uses double quotes", "टेक्स्ट के लिए डबल कोट लगते हैं"))
                    .help(msg!("write \"{inner}\"", "\"{inner}\" लिखें"))
                    .fix(sp(st, i), format!("\"{inner}\"")),
            );
            out.push(Token { t: Tok::Str(String::new(), inner, base + st + 1), span: sp(st, i) });
            continue;
        }
        if let Some(p) = PUNCT.iter().find(|p| src[i..].starts_with(**p)) {
            i += p.len();
            match *p {
                "(" | "[" | "{" => stack.push(c),
                ")" | "]" | "}" => {
                    stack.pop();
                }
                ";" if !matches!(stack.last(), Some(b'[')) => {
                    ds.push(
                        Diag::new("E0004", sp(st, i), msg!("semicolons are not needed: a new line ends the statement", "सेमीकोलन की ज़रूरत नहीं: नई लाइन से स्टेटमेंट पूरा हो जाता है"))
                            .fix(sp(st, i), ""),
                    );
                    if !matches!(out.last(), Some(Token { t: Tok::Nl, .. }) | None) {
                        nl.get_or_insert(st);
                    }
                    continue;
                }
                _ => {}
            }
            out.push(Token { t: Tok::P(p), span: sp(st, i) });
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        if words::starts(ch) {
            while let Some(n) = src[i..].chars().next().filter(|c| words::goes_on(*c)) {
                i += n.len_utf8();
            }
            out.push(Token { t: words::token(&src[st..i]), span: sp(st, i) });
            continue;
        }
        if words::digit(ch).is_some() {
            let no_float = matches!(out.last(), Some(Token { t: Tok::P("."), .. }));
            let mut plain = String::new();
            let mut rest = src[i..].chars().peekable();
            while let Some(c) = rest.next() {
                let more = words::digit(c).or((c == '_' || (!no_float && c == '.' && rest.peek().is_some_and(|n| words::digit(*n).is_some()))).then_some(c));
                let Some(d) = more else { break };
                plain.push(d);
                i += c.len_utf8();
            }
            let t = number(&plain, &mut 0, base + st, ds, no_float);
            out.push(Token { t, span: sp(st, i) });
            continue;
        }
        i += ch.len_utf8();
        ds.push(Diag::new("E0001", sp(st, i), msg!("`{ch}` is not part of the language", "`{ch}` इस भाषा का हिस्सा नहीं है")));
    }
    out.push(Token { t: Tok::Eof, span: sp(b.len(), b.len()) });
    out
}

fn number(src: &str, i: &mut usize, base: usize, ds: &mut Vec<Diag>, no_float: bool) -> Tok {
    let b = src.as_bytes();
    let st = *i;
    let radix = match src.get(st..st + 2) {
        Some("0x") => 16,
        Some("0b") => 2,
        _ => 10,
    };
    if radix != 10 {
        *i += 2;
    }
    let mut float = false;
    while *i < b.len() {
        let c = b[*i];
        if c == b'_' || c.is_ascii_alphanumeric() {
            *i += 1;
        } else if !no_float && radix == 10 && !float && c == b'.' && b.get(*i + 1).is_some_and(|d| d.is_ascii_digit()) {
            float = true;
            *i += 1;
        } else if float && (c == b'+' || c == b'-') && matches!(b[*i - 1], b'e' | b'E') && b.get(*i + 1).is_some_and(|d| d.is_ascii_digit()) {
            *i += 1;
        } else {
            break;
        }
    }
    let span = Span::new(base + st, base + *i);
    let text: String = src[st..*i].chars().filter(|c| *c != '_').collect();
    if float {
        if let Ok(v) = text.parse::<f64>() {
            return Tok::Float(v);
        }
    } else {
        let digits = if radix == 10 { &text[..] } else { &text[2..] };
        match u64::from_str_radix(digits, radix) {
            Ok(v) => return Tok::Int(v),
            Err(e) if *e.kind() == std::num::IntErrorKind::PosOverflow => {
                ds.push(Diag::new("E0103", span, msg!("this number is too large for any integer type", "यह संख्या किसी भी इंटीजर टाइप में नहीं आएगी")));
                return Tok::Int(0);
            }
            _ => {}
        }
    }
    ds.push(Diag::new("E0005", span, msg!("`{text}` is not a valid number", "`{text}` सही संख्या नहीं है")));
    Tok::Int(0)
}

fn escaped(b: &[u8], i: usize) -> bool {
    b[i] == b'\\' && i + 1 < b.len() && b[i + 1] != b'\n'
}

fn closing_quote(b: &[u8], from: usize, depth: usize) -> Option<usize> {
    let mut i = from;
    let mut open = 0;
    while i < b.len() && b[i] != b'\n' {
        if escaped(b, i) {
            i += 2;
            continue;
        }
        match b[i] {
            b'"' if open == 0 => return Some(i),
            b'"' if depth < 8 => i = closing_quote(b, i + 1, depth + 1)?,
            b'$' if open == 0 && b.get(i + 1) == Some(&b'{') => {
                open = 1;
                i += 1;
            }
            b'{' if open > 0 => open += 1,
            b'}' if open > 0 => open -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

fn text(src: &str, i: &mut usize, prefix: &str, base: usize, ds: &mut Vec<Diag>) -> Tok {
    if src[*i..].starts_with("\"\"\"") {
        multiline_string(src, i, prefix, base, ds)
    } else {
        string(src, i, prefix, base, ds)
    }
}

fn multiline_string(src: &str, i: &mut usize, prefix: &str, base: usize, ds: &mut Vec<Diag>) -> Tok {
    let b = src.as_bytes();
    let st = *i;
    let mut k = st + 3;
    let body_start = if b.get(k) == Some(&b'\n') {
        k + 1
    } else if b.get(k) == Some(&b'\r') && b.get(k + 1) == Some(&b'\n') {
        k + 2
    } else {
        while k < b.len() && b[k] != b'\n' && !b[k..].starts_with(b"\"\"\"") {
            k += 1;
        }
        if b[k..].starts_with(b"\"\"\"") {
            k += 3;
        }
        while !src.is_char_boundary(k) {
            k += 1;
        }
        *i = k;
        ds.push(
            Diag::new("E0003", Span::new(base + st, base + *i), msg!("multiline text must start with a new line after `\"\"\"`", "बहु-लाइन टेक्स्ट `\"\"\"` के बाद नई लाइन से शुरू होना चाहिए"))
                .help(msg!("put the text on the next line and end with `\"\"\"` on its own line", "टेक्स्ट अगली लाइन पर लिखें और अपनी अलग लाइन पर `\"\"\"` से बंद करें")),
        );
        return Tok::MStr(prefix.into(), vec![]);
    };
    k = body_start;
    let mut line_start = body_start;
    let mut open = 0usize;
    let mut in_quote = false;
    let mut lines: Vec<(usize, usize)> = vec![];
    let mut close_ws = None;
    while k < b.len() {
        if open == 0 && k == line_start {
            let mut ws = line_start;
            while ws < b.len() && matches!(b[ws], b' ' | b'\t') {
                ws += 1;
            }
            if b[ws..].starts_with(b"\"\"\"") {
                close_ws = Some((line_start, ws));
                *i = ws + 3;
                break;
            }
        }
        if b[k] == b'\n' {
            lines.push((line_start, k));
            k += 1;
            line_start = k;
            in_quote = false;
            continue;
        }
        if open == 0 {
            if escaped(b, k) {
                k += 1 + src[k + 1..].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            if b[k] == b'$' && b.get(k + 1) == Some(&b'{') {
                open = 1;
                k += 2;
                continue;
            }
        } else if in_quote {
            if escaped(b, k) {
                k += 1 + src[k + 1..].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            if b[k] == b'"' {
                in_quote = false;
            }
        } else {
            match b[k] {
                b'"' => in_quote = true,
                b'{' => open += 1,
                b'}' => open -= 1,
                _ => {}
            }
        }
        k += 1;
    }
    let Some((close_lo, close_hi)) = close_ws else {
        *i = b.len();
        ds.push(
            Diag::new("E0003", Span::new(base + st, base + *i), msg!("this multiline text has no closing `\"\"\"`", "इस बहु-लाइन टेक्स्ट का बंद करने वाला `\"\"\"` नहीं है"))
                .help(msg!("end it with `\"\"\"` on a line of its own", "इसे अपनी अलग लाइन पर `\"\"\"` लिखकर बंद करें")),
        );
        return Tok::MStr(prefix.into(), vec![]);
    };
    let indent = &src[close_lo..close_hi];
    let mut segs = Vec::with_capacity(lines.len());
    for (lo, hi) in lines {
        let end = if hi > lo && b[hi - 1] == b'\r' { hi - 1 } else { hi };
        let line = &src[lo..end];
        if line.is_empty() {
            segs.push(("\n".into(), base + lo));
        } else if let Some(rest) = line.strip_prefix(indent) {
            segs.push((format!("{rest}\n"), base + lo + indent.len()));
        } else {
            let had = line.bytes().take_while(|c| matches!(c, b' ' | b'\t')).count();
            let mark_hi = (lo + had).max((lo + 1).min(end));
            ds.push(
                Diag::new("E0021", Span::new(base + lo, base + mark_hi), msg!("this line has less indentation than the closing `\"\"\"`", "इस लाइन का इंडेंट बंद करने वाले `\"\"\"` से कम है"))
                    .note(Span::new(base + close_lo, base + close_hi), msg!("closing `\"\"\"` has this indentation", "बंद करने वाले `\"\"\"` का इंडेंट यह है"))
                    .help(msg!("indent every non-empty line at least as far as the closing `\"\"\"`", "हर गैर-खाली लाइन को कम से कम बंद करने वाले `\"\"\"` जितना इंडेंट करें")),
            );
            segs.push((format!("{}\n", line.trim_start_matches([' ', '\t'])), base + lo + had));
        }
    }
    Tok::MStr(prefix.into(), segs)
}

fn string(src: &str, i: &mut usize, prefix: &str, base: usize, ds: &mut Vec<Diag>) -> Tok {
    let b = src.as_bytes();
    let st = *i;
    *i = closing_quote(b, st + 1, 0).unwrap_or_else(|| {
        let mut j = st + 1;
        while j < b.len() && b[j] != b'"' && b[j] != b'\n' {
            j += if escaped(b, j) { 2 } else { 1 };
        }
        j.min(b.len())
    });
    while !src.is_char_boundary(*i) {
        *i += 1;
    }
    let inner = src[st + 1..*i].to_string();
    if *i < b.len() && b[*i] == b'"' {
        *i += 1;
    } else {
        ds.push(
            Diag::new("E0003", Span::new(base + st, base + *i), msg!("this text has no closing quote", "इस टेक्स्ट का बंद करने वाला कोट नहीं है"))
                .help(msg!("add `\"` at the end of the text", "टेक्स्ट के अंत में `\"` लगाएँ"))
                .fix(Span::new(base + *i, base + *i), "\""),
        );
    }
    Tok::Str(prefix.into(), inner, base + st + 1)
}
