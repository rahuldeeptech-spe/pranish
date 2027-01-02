use crate::ast::*;
use crate::check::{self, Callee, DefKind, Errs, Res, Ty};
use crate::diag::{self, Span};
use crate::lexer::KEYWORDS;
use crate::words;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};

struct Doc {
    text: String,
    lines: Vec<usize>,
    base: usize,
    file: usize,
    checked: crate::Checked,
    idx: Idx,
}

struct Idx {
    hits: Vec<Hit>,
    defs: HashMap<Sym, Loc>,
    locals: Vec<Local>,
    inlays: Vec<Inlay>,
    top: Vec<Comp>,
    members: HashMap<usize, Vec<Comp>>,
    modules: HashMap<usize, Vec<Comp>>,
    builtins: HashMap<String, Vec<Comp>>,
    types: HashMap<(usize, String), usize>,
    fns: HashMap<(usize, String), usize>,
    consts: HashMap<(usize, String), usize>,
    links: HashMap<String, Imp>,
    link_at: HashMap<String, Span>,
    aliases: HashMap<String, String>,
}

struct Inlay {
    at: usize,
    label: String,
}

struct Hit {
    lo: usize,
    hi: usize,
    sym: Sym,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Sym {
    Var(usize),
    Sig(usize),
    Def(usize),
    Const(usize),
    Part(usize, String),
    Link(String),
    Built(String),
}

#[derive(Clone, Copy)]
struct Loc {
    file: usize,
    span: Span,
    can: bool,
}

struct Local {
    name: String,
    var: usize,
    from: usize,
    to: usize,
}

#[derive(Clone)]
struct Comp {
    label: String,
    kind: u32,
    detail: String,
    insert: String,
}

enum Imp {
    Built(String),
    Unit(usize),
    Ty(usize, String),
}

enum Thing {
    Val(Ty),
    Type(usize),
    Mod(usize),
    Built(String),
    Named(String),
}

#[derive(Clone)]
#[derive(PartialEq)]
enum Val {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
    Arr(Vec<Val>),
    Obj(Vec<(String, Val)>),
}

enum ReqId {
    Num(i64),
    Str(String),
}

struct Js<'a> {
    s: &'a [u8],
    i: usize,
}

impl Val {
    fn get(&self, k: &str) -> Option<&Val> {
        match self {
            Val::Obj(o) => o.iter().find(|p| p.0 == k).map(|p| &p.1),
            _ => None,
        }
    }
    fn str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s),
            _ => None,
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            Val::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn arr(&self) -> Option<&[Val]> {
        match self {
            Val::Arr(a) => Some(a),
            _ => None,
        }
    }
}

impl<'a> Js<'a> {
    fn skip(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn eat(&mut self, b: u8) -> bool {
        self.skip();
        if self.s.get(self.i) == Some(&b) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn val(&mut self, d: usize) -> Option<Val> {
        if d > 80 {
            return None;
        }
        self.skip();
        match self.s.get(self.i)? {
            b'n' => self.word("null").then_some(Val::Null),
            b't' => self.word("true").then_some(Val::Bool(true)),
            b'f' => self.word("false").then_some(Val::Bool(false)),
            b'"' => self.string().map(Val::Str),
            b'[' => self.arr(d),
            b'{' => self.obj(d),
            b'-' | b'0'..=b'9' => self.num(),
            _ => None,
        }
    }
    fn word(&mut self, w: &str) -> bool {
        if self.s[self.i..].starts_with(w.as_bytes()) {
            self.i += w.len();
            true
        } else {
            false
        }
    }
    fn string(&mut self) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut o = String::new();
        loop {
            if self.i >= self.s.len() {
                return None;
            }
            let c = self.s[self.i];
            if c == b'"' {
                self.i += 1;
                return Some(o);
            }
            if c == b'\\' {
                self.i += 1;
                let e = *self.s.get(self.i)?;
                self.i += 1;
                match e {
                    b'"' => o.push('"'),
                    b'\\' => o.push('\\'),
                    b'/' => o.push('/'),
                    b'b' => o.push('\u{0008}'),
                    b'f' => o.push('\u{000c}'),
                    b'n' => o.push('\n'),
                    b'r' => o.push('\r'),
                    b't' => o.push('\t'),
                    b'u' => {
                        let u = self.hex4()?;
                        if (0xD800..=0xDBFF).contains(&u) {
                            if self.s.get(self.i..self.i + 2) != Some(br"\u") {
                                return None;
                            }
                            self.i += 2;
                            let v = self.hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&v) {
                                return None;
                            }
                            let c = 0x10000 + (((u - 0xD800) << 10) | (v - 0xDC00));
                            o.push(char::from_u32(c)?);
                        } else if (0xDC00..=0xDFFF).contains(&u) {
                            return None;
                        } else {
                            o.push(char::from_u32(u)?);
                        }
                    }
                    _ => return None,
                }
            } else {
                let st = self.i;
                while self.i < self.s.len() && self.s[self.i] != b'"' && self.s[self.i] != b'\\' {
                    self.i += 1;
                }
                o.push_str(std::str::from_utf8(&self.s[st..self.i]).ok()?);
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        if self.i + 4 > self.s.len() {
            return None;
        }
        let h = std::str::from_utf8(&self.s[self.i..self.i + 4]).ok()?;
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }
    fn arr(&mut self, d: usize) -> Option<Val> {
        if !self.eat(b'[') {
            return None;
        }
        let mut v = vec![];
        self.skip();
        if self.eat(b']') {
            return Some(Val::Arr(v));
        }
        loop {
            v.push(self.val(d + 1)?);
            self.skip();
            if self.eat(b']') {
                return Some(Val::Arr(v));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }
    fn obj(&mut self, d: usize) -> Option<Val> {
        if !self.eat(b'{') {
            return None;
        }
        let mut v = vec![];
        self.skip();
        if self.eat(b'}') {
            return Some(Val::Obj(v));
        }
        loop {
            self.skip();
            let k = self.string()?;
            if !self.eat(b':') {
                return None;
            }
            v.push((k, self.val(d + 1)?));
            self.skip();
            if self.eat(b'}') {
                return Some(Val::Obj(v));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }
    fn num(&mut self) -> Option<Val> {
        let st = self.i;
        if self.s.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        let d0 = self.i;
        while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
            self.i += 1;
        }
        if self.i == d0 {
            return None;
        }
        let mut frac = false;
        if self.s.get(self.i) == Some(&b'.') {
            frac = true;
            self.i += 1;
            let d1 = self.i;
            while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                self.i += 1;
            }
            if self.i == d1 {
                return None;
            }
        }
        if matches!(self.s.get(self.i), Some(b'e' | b'E')) {
            frac = true;
            self.i += 1;
            if matches!(self.s.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            let d1 = self.i;
            while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                self.i += 1;
            }
            if self.i == d1 {
                return None;
            }
        }
        let t = std::str::from_utf8(&self.s[st..self.i]).ok()?;
        if frac {
            Some(Val::Num(t.parse::<f64>().ok()? as i64))
        } else {
            Some(Val::Num(t.parse().ok()?))
        }
    }
}

fn parse(text: &str) -> Option<Val> {
    let mut p = Js { s: text.as_bytes(), i: 0 };
    let v = p.val(0)?;
    p.skip();
    if p.i != p.s.len() {
        return None;
    }
    Some(v)
}

fn id_of(v: &Val) -> Option<ReqId> {
    match v.get("id") {
        Some(Val::Num(n)) => Some(ReqId::Num(*n)),
        Some(Val::Str(s)) => Some(ReqId::Str(s.clone())),
        _ => None,
    }
}

fn id_text(id: &ReqId) -> String {
    match id {
        ReqId::Num(n) => n.to_string(),
        ReqId::Str(s) => diag::json_str(s),
    }
}

fn ok(id: &ReqId, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{result}}}", id_text(id))
}

fn fail(id: &ReqId, code: i64, en: &str, hi: &str) -> String {
    let m = format!("{en}\n{hi}");
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":{code},\"message\":{}}}}}", id_text(id), diag::json_str(&m))
}

fn read_body(inp: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut len = None;
    loop {
        let mut line = String::new();
        let n = inp.read_line(&mut line).ok()?;
        if n == 0 {
            return None;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            len = v.trim().parse().ok();
        }
    }
    let len = len?;
    if len > 64 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0; len];
    inp.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn write_body(out: &mut impl Write, body: &str) -> bool {
    let b = body.as_bytes();
    write!(out, "Content-Length: {}\r\n\r\n", b.len()).is_ok() && out.write_all(b).is_ok() && out.flush().is_ok()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(high), Some(low)) = ((b[i + 1] as char).to_digit(16), (b[i + 2] as char).to_digit(16)) {
                o.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
        }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

fn uri_path(uri: &str) -> String {
    let Some(rest) = uri.strip_prefix("file://") else { return "untitled.pn".into() };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let path = decode(rest);
    if cfg!(windows) {
        let t = path.strip_prefix('/').unwrap_or(&path);
        if t.as_bytes().get(1) == Some(&b':') {
            return t.to_string();
        }
    }
    path
}

fn path_uri(path: &str) -> String {
    let mut o = String::from("file://");
    if cfg!(windows) && !path.starts_with('/') && path.as_bytes().get(1) == Some(&b':') {
        o.push('/');
    }
    for &b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut v = vec![0];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            v.push(i + 1);
        }
    }
    v
}

fn byte_at(text: &str, lines: &[usize], line: usize, character: usize) -> usize {
    let start = lines.get(line).copied().unwrap_or(text.len());
    if start >= text.len() {
        return text.len();
    }
    let end = lines.get(line + 1).copied().unwrap_or(text.len() + 1);
    let mut i = start;
    let mut u = 0;
    while i < text.len() && i < end && u < character {
        if text.as_bytes()[i] == b'\n' {
            break;
        }
        let ch = text[i..].chars().next().unwrap_or('\0');
        if ch == '\0' {
            break;
        }
        let n = ch.len_utf16();
        if u + n > character {
            break;
        }
        u += n;
        i += ch.len_utf8();
    }
    i
}

fn coord(text: &str, lines: &[usize], byte: usize) -> (usize, usize) {
    let byte = byte.min(text.len());
    if lines.is_empty() {
        return (0, 0);
    }
    let line = lines.partition_point(|&s| s <= byte).saturating_sub(1);
    let mut i = lines[line];
    let mut u = 0;
    while i < byte && i < text.len() {
        let ch = text[i..].chars().next().unwrap_or('\0');
        if ch == '\0' || i + ch.len_utf8() > byte {
            break;
        }
        u += ch.len_utf16();
        i += ch.len_utf8();
    }
    (line, u)
}

fn range_json(text: &str, lines: &[usize], base: usize, span: Span) -> String {
    let lo = span.lo.saturating_sub(base).min(text.len());
    let hi = span.hi.saturating_sub(base).min(text.len());
    let (l1, c1) = coord(text, lines, lo);
    let (l2, c2) = coord(text, lines, hi);
    format!("{{\"start\":{{\"line\":{l1},\"character\":{c1}}},\"end\":{{\"line\":{l2},\"character\":{c2}}}}}")
}

fn prepare(path: &str, text: String) -> crate::Checked {
    let parts = !crate::lexer::has_main(&text);
    let mut c = crate::compile(path, text, parts);
    if c.info.is_none() && c.units.len() > 1 {
        let mut extra = Vec::new();
        c.info = Some(check::check(&c.units, &c.public, true, &mut extra));
    }
    c
}

fn main_file(c: &crate::Checked) -> usize {
    let base = c.units.get(1).map(|u| u.base).unwrap_or(0);
    c.src.files.iter().position(|f| f.base == base).unwrap_or(0)
}

fn comp(label: &str, kind: u32, detail: &str) -> Comp {
    Comp { label: label.into(), kind, detail: detail.into(), insert: String::new() }
}

fn keywords() -> Vec<Comp> {
    let mut top = Vec::new();
    for k in KEYWORDS {
        top.push(comp(k, 14, ""));
    }
    for t in check::INTS.iter().copied().chain(["f32", "f64", "bool", "str", "Map", "Atomic", "Shared", "Weak", "RawHtml"]) {
        top.push(comp(t, 22, t));
    }
    top.push(Comp { label: "print".into(), kind: 3, detail: builtin_text("print"), insert: String::new() });
    top.push(Comp { label: "panic".into(), kind: 3, detail: builtin_text("panic"), insert: String::new() });
    top.push(Comp { label: "html_raw".into(), kind: 3, detail: builtin_text("html_raw"), insert: String::new() });
    top
}

fn sig_text(info: &check::Info, s: &check::Sig) -> String {
    let mut parts = Vec::new();
    for (i, (mode, name, ty)) in s.params.iter().enumerate() {
        if i == 0 && name == "self" {
            parts.push(match mode {
                Mode::Mut => "mut self".to_string(),
                Mode::Take => "take self".to_string(),
                Mode::Read => "self".to_string(),
            });
        } else {
            let mode = match mode {
                Mode::Mut => "mut ",
                Mode::Take => "take ",
                Mode::Read => "",
            };
            parts.push(format!("{mode}{name}: {}", info.show(ty)));
        }
    }
    let ret = if s.ret == Ty::Unit { String::new() } else { format!(" -> {}", info.show(&s.ret)) };
    let fails = match &s.errs {
        Errs::No => String::new(),
        Errs::Any => " fails".to_string(),
        Errs::Set(_) => format!(" fails {}", info.show_errs(&s.errs)),
    };
    let owner = s.owner.and_then(|d| info.defs.get(d)).map(|d| format!("{}.", d.name)).unwrap_or_default();
    format!("fn {owner}{}({}){ret}{fails}", s.name, parts.join(", "))
}

fn type_text(info: &check::Info, d: usize) -> String {
    let d = info.base(d);
    let def = &info.defs[d];
    match &def.kind {
        DefKind::Struct(fs) => {
            if fs.is_empty() {
                format!("struct {}", def.name)
            } else {
                let body = fs.iter().map(|(n, t)| format!("  {n}: {}", info.show(t))).collect::<Vec<_>>().join("\n");
                format!("struct {} {{\n{body}\n}}", def.name)
            }
        }
        DefKind::Enum(vs) => {
            let body = vs
                .iter()
                .map(|(n, ts)| {
                    if ts.is_empty() {
                        format!("  {n}")
                    } else {
                        format!("  {n}({})", ts.iter().map(|t| info.show(t)).collect::<Vec<_>>().join(", "))
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!("enum {} {{\n{body}\n}}", def.name)
        }
    }
}

fn part_text(info: &check::Info, d: usize, name: &str) -> String {
    let tuple = info.defs[d].tuple;
    let d = if tuple { d } else { info.base(d) };
    let home = if tuple { info.show(&Ty::User(d)) } else { info.defs[d].name.clone() };
    match &info.defs[d].kind {
        DefKind::Struct(fs) => fs.iter().find(|f| f.0 == name).map(|f| format!("{name}: {}", info.show(&f.1))).unwrap_or_else(|| name.into()),
        DefKind::Enum(vs) => vs
            .iter()
            .find(|v| v.0 == name)
            .map(|v| {
                if v.1.is_empty() {
                    format!("{home}.{name}")
                } else {
                    format!("{home}.{name}({})", v.1.iter().map(|t| info.show(t)).collect::<Vec<_>>().join(", "))
                }
            })
            .unwrap_or_else(|| name.into()),
    }
}

fn builtin_text(name: &str) -> String {
    let tail = name.rsplit('.').next().unwrap_or(name).trim_start_matches('.');
    match name {
        "print" => "fn print(...)".into(),
        "panic" => "fn panic(message: str)".into(),
        "html_raw" => "fn html_raw(text: str) -> RawHtml".into(),
        "fs.read_text" => "fn read_text(path: str) -> str fails IoError".into(),
        "fs.write_text" => "fn write_text(path: str, text: str) fails IoError".into(),
        "fs.exists" => "fn exists(path: str) -> bool".into(),
        "io.read_line" => "fn read_line() -> str?".into(),
        "env.args" => "fn args() -> [str]".into(),
        "env.get" => "fn get(name: str) -> str?".into(),
        "log.info" => "fn info(message: str)".into(),
        "log.error" => "fn error(message: str)".into(),
        "task.cancelled" => "fn cancelled() -> bool".into(),
        "atomic.new" => "fn new(value: i64) -> Atomic".into(),
        ".load" => "fn load() -> i64".into(),
        ".store" => "fn store(value: i64)".into(),
        ".swap_if" => "fn swap_if(expected: i64, new: i64) -> bool".into(),
        "math.pow" | "math.atan2" | "math.hypot" => format!("fn {tail}(a: f64, b: f64) -> f64"),
        "math.pi" | "math.e" => format!("fn {tail}() -> f64"),
        "math.is_nan" | "math.is_finite" => format!("fn {tail}(n: f64) -> bool"),
        "math.abs" | "math.min" | "math.max" => format!("fn {tail}(n)"),
        n if n.starts_with("math.") => format!("fn {tail}(n: f64) -> f64"),
        ".len" | ".byte_len" => format!("fn {tail}() -> i64"),
        ".is_empty" => "fn is_empty() -> bool".into(),
        ".clone" => "fn clone()".into(),
        ".to_f64" => "fn to_f64() -> f64".into(),
        ".trim" | ".upper" | ".lower" => format!("fn {tail}() -> str"),
        ".lines" | ".chars" => format!("fn {tail}() -> [str]"),
        ".add" => "fn add(value)".into(),
        "shared.new" => "fn new(value) -> Shared<T>".into(),
        ".get" => "fn get() -> T".into(),
        ".set" => "fn set(value)".into(),
        ".weak" => "fn weak() -> Weak<T>".into(),
        ".upgrade" => "fn upgrade() -> Shared<T>?".into(),
        _ => format!("fn {tail}"),
    }
}

fn value_table(ty: &Ty) -> &'static [(&'static str, &'static str)] {
    match ty {
        Ty::Str => &[
            ("len", "fn len() -> i64"),
            ("byte_len", "fn byte_len() -> i64"),
            ("is_empty", "fn is_empty() -> bool"),
            ("trim", "fn trim() -> str"),
            ("upper", "fn upper() -> str"),
            ("lower", "fn lower() -> str"),
            ("contains", "fn contains(part: str) -> bool"),
            ("starts_with", "fn starts_with(part: str) -> bool"),
            ("ends_with", "fn ends_with(part: str) -> bool"),
            ("split", "fn split(at: str) -> [str]"),
            ("lines", "fn lines() -> [str]"),
            ("chars", "fn chars() -> [str]"),
            ("replace", "fn replace(old: str, new: str) -> str"),
            ("repeat", "fn repeat(n: i64) -> str"),
            ("find", "fn find(part: str) -> i64?"),
            ("slice", "fn slice(from: i64, to: i64) -> str"),
            ("byte_at", "fn byte_at(i: i64) -> u8"),
        ],
        Ty::List(_) => &[
            ("len", "fn len() -> i64"),
            ("is_empty", "fn is_empty() -> bool"),
            ("push", "fn push(value)"),
            ("pop", "fn pop() -> T?"),
            ("get", "fn get(i: i64) -> T?"),
            ("insert", "fn insert(i: i64, value)"),
            ("remove", "fn remove(i: i64) -> T"),
            ("clear", "fn clear()"),
            ("reverse", "fn reverse()"),
            ("sort", "fn sort()"),
            ("contains", "fn contains(value) -> bool"),
            ("join", "fn join(sep: str) -> str"),
            ("map", "fn map(f)"),
            ("filter", "fn filter(f)"),
            ("fold", "fn fold(start, f)"),
            ("any", "fn any(f) -> bool"),
            ("all", "fn all(f) -> bool"),
            ("find", "fn find(f) -> T?"),
        ],
        Ty::Array(..) => &[("len", "fn len() -> i64")],
        Ty::Map(_, _) => &[
            ("len", "fn len() -> i64"),
            ("is_empty", "fn is_empty() -> bool"),
            ("has", "fn has(key) -> bool"),
            ("get", "fn get(key) -> V?"),
            ("set", "fn set(key, value)"),
            ("remove", "fn remove(key) -> V?"),
            ("keys", "fn keys() -> [K]"),
            ("values", "fn values() -> [V]"),
            ("clear", "fn clear()"),
        ],
        Ty::Task(..) => &[("wait", "fn wait() -> T")],
        Ty::Mutex(_) => &[("with", "fn with(fn(mut value) => { })"), ("get", "fn get() -> T"), ("set", "fn set(value)")],
        Ty::Shared(_) => &[
            ("with", "fn with(fn(mut value) => { })"),
            ("get", "fn get() -> T"),
            ("set", "fn set(value)"),
            ("weak", "fn weak() -> Weak<T>"),
        ],
        Ty::Weak(_) => &[("upgrade", "fn upgrade() -> Shared<T>?")],
        Ty::Channel(_) => &[("send", "fn send(value)"), ("recv", "fn recv() -> T?"), ("close", "fn close()"), ("len", "fn len() -> i64")],
        Ty::Atomic => &[
            ("load", "fn load() -> i64"),
            ("store", "fn store(value: i64)"),
            ("add", "fn add(n: i64) -> i64"),
            ("swap_if", "fn swap_if(expected: i64, new: i64) -> bool"),
        ],
        Ty::Arena(_) => &[("add", "fn add(value) -> Handle<T>"), ("len", "fn len() -> i64")],
        Ty::Int(_) => &[("to_f64", "fn to_f64() -> f64")],
        Ty::F32 | Ty::F64 => &[("fixed", "fn fixed(digits: i64) -> str")],
        _ => &[],
    }
}

fn type_table(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" => &[
            ("parse", "fn parse(text: str) fails ParseError"),
            ("from", "fn from(n) fails RangeError"),
            ("max_value", "fn max_value()"),
            ("min_value", "fn min_value()"),
        ],
        "f32" | "f64" => &[("parse", "fn parse(text: str) fails ParseError"), ("from", "fn from(n) fails RangeError")],
        "Map" => &[("new", "fn new() -> Map<K, V>")],
        "Mutex" => &[("new", "fn new(value) -> Mutex<T>")],
        "Channel" => &[("new", "fn new(room: i64) -> Channel<T>")],
        "Atomic" => &[("new", "fn new(value: i64) -> Atomic")],
        "Shared" => &[("new", "fn new(value) -> Shared<T>")],
        _ => &[],
    }
}

fn table_comps(rows: &[(&str, &str)]) -> Vec<Comp> {
    rows.iter().map(|(n, d)| comp(n, 2, d)).collect()
}

fn named_type(name: &str) -> bool {
    check::INTS.contains(&name) || matches!(name, "f32" | "f64" | "bool" | "str" | "Map" | "Mutex" | "Channel" | "Atomic" | "Arena" | "Handle" | "Shared" | "Weak")
}

fn good_name(n: &str) -> bool {
    let mut c = n.chars();
    match c.next() {
        Some(f) if f == '_' || f.is_ascii_alphabetic() || words::starts(f) => c.all(|ch| ch == '_' || ch.is_ascii_alphanumeric() || words::goes_on(ch)),
        _ => false,
    }
}

fn in_hole(text: &str, at: usize) -> bool {
    let at = at.min(text.len());
    let start = text[..at].rfind('\n').map_or(0, |k| k + 1);
    let line = &text[start..at];
    let Some(open) = line.rfind("${") else { return false };
    if line[..open].ends_with('\\') {
        return false;
    }
    let mut depth = 1i32;
    for c in line[open + 2..].chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return false;
        }
    }
    true
}

fn in_code(text: &str, at: usize) -> bool {
    let b = text.as_bytes();
    let at = at.min(b.len());
    let mut i = 0;
    let mut quoted = false;
    let mut multi = false;
    let mut line_start = true;
    while i < at {
        if multi {
            if line_start {
                let mut ws = i;
                while ws < at && matches!(b[ws], b' ' | b'\t') {
                    ws += 1;
                }
                if b[ws..].starts_with(b"\"\"\"") && ws + 3 <= at {
                    multi = false;
                    line_start = false;
                    i = ws + 3;
                    continue;
                }
            }
            if b[i] == b'\n' {
                line_start = true;
                i += 1;
                continue;
            }
            line_start = false;
            if b[i] == b'\\' && i + 1 < at && b[i + 1] != b'\n' {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if quoted {
            if b[i] == b'\\' {
                i += 2;
                continue;
            }
            if b[i] == b'"' {
                quoted = false;
            }
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"\"\"\"") && matches!(b.get(i + 3), Some(b'\n' | b'\r')) {
            if i + 3 >= at {
                return false;
            }
            multi = true;
            line_start = false;
            i += 3;
            continue;
        }
        if b[i] == b'"' {
            quoted = true;
            i += 1;
            continue;
        }
        if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < at && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    !quoted && !multi
}

fn prev_char(text: &str, i: usize) -> (usize, char) {
    let mut k = i - 1;
    while k > 0 && !text.is_char_boundary(k) {
        k -= 1;
    }
    (k, text[k..i].chars().next().unwrap_or('\0'))
}

fn skip_ws_back(text: &str, mut i: usize) -> usize {
    while i > 0 {
        let (k, ch) = prev_char(text, i);
        if !ch.is_whitespace() {
            break;
        }
        i = k;
    }
    i
}

fn ident_end(text: &str, end: usize) -> usize {
    let mut i = end;
    while i > 0 {
        let (k, ch) = prev_char(text, i);
        if !(ch == '_' || ch.is_ascii_alphanumeric() || words::goes_on(ch)) {
            break;
        }
        i = k;
    }
    i
}

fn context(text: &str, off: usize) -> (String, Vec<String>) {
    let start = ident_end(text, off);
    let prefix = text[start..off].to_string();
    let j = skip_ws_back(text, start);
    if j == 0 || text.as_bytes()[j - 1] != b'.' || (j >= 2 && text.as_bytes()[j - 2] == b'.') {
        return (prefix, vec![]);
    }
    let mut chain = vec![];
    let mut k = j - 1;
    loop {
        k = skip_ws_back(text, k);
        let s = ident_end(text, k);
        if s == k {
            break;
        }
        let word = &text[s..k];
        let first = word.chars().next().unwrap_or('\0');
        if !(first == '_' || first.is_ascii_alphanumeric() || words::starts(first)) {
            break;
        }
        chain.push(word.to_string());
        k = skip_ws_back(text, s);
        if k == 0 || text.as_bytes()[k - 1] != b'.' || (k >= 2 && text.as_bytes()[k - 2] == b'.') {
            break;
        }
        k -= 1;
    }
    chain.reverse();
    if chain.is_empty() { (prefix, vec![]) } else { (prefix, chain) }
}

struct Walk<'a> {
    c: &'a crate::Checked,
    info: &'a check::Info,
    main_file: usize,
    main_unit: usize,
    sig_lo: &'a HashMap<usize, usize>,
    idx: &'a mut Idx,
}

impl<'a> Walk<'a> {
    fn hit(&mut self, span: Span, sym: Sym) {
        if span.hi <= span.lo || self.c.src.file(span.lo) != self.main_file {
            return;
        }
        self.idx.hits.push(Hit { lo: span.lo, hi: span.hi, sym });
    }
    fn loc_of(&self, span: Span, can: bool) -> Loc {
        Loc { file: self.c.src.file(span.lo), span, can }
    }
    fn bind_range(&mut self, name: &Ident, from: usize, to: usize) {
        let Some(&v) = self.info.binders.get(&name.id) else { return };
        self.hit(name.span, Sym::Var(v));
        if self.c.src.file(name.span.lo) == self.main_file {
            self.idx.locals.push(Local { name: name.name.clone(), var: v, from, to });
        }
    }
    fn type_sym(&self, name: &str) -> Option<Sym> {
        if let Some((m, t)) = name.split_once('.') {
            return self.member_sym(m, t);
        }
        if let Some(&d) = self.idx.types.get(&(self.main_unit, name.to_string())) {
            return Some(Sym::Def(d));
        }
        if let Some(&d) = self.idx.types.get(&(0, name.to_string())) {
            return Some(Sym::Def(d));
        }
        if let Some(Imp::Ty(u, t)) = self.idx.links.get(name) {
            return self.idx.types.get(&(*u, t.clone())).copied().map(Sym::Def);
        }
        None
    }
    fn member_sym(&self, module: &str, name: &str) -> Option<Sym> {
        match self.idx.links.get(module)? {
            Imp::Built(n) => Some(Sym::Built(format!("{n}.{name}"))),
            Imp::Unit(u) => self.idx.fns.get(&(*u, name.to_string())).copied().map(Sym::Sig).or_else(|| self.idx.consts.get(&(*u, name.to_string())).copied().map(Sym::Const)).or_else(|| self.idx.types.get(&(*u, name.to_string())).copied().map(Sym::Def)),
            Imp::Ty(u, t) => self.idx.types.get(&(*u, t.clone())).copied().map(Sym::Def),
        }
    }
    fn hit_type(&mut self, name: &str, span: Span) {
        if let Some((module, _)) = name.split_once('.') {
            if self.idx.links.contains_key(module) {
                self.hit(Span::new(span.lo, (span.lo + module.len()).min(span.hi)), Sym::Link(module.into()));
            }
        }
        let alias = || self.idx.aliases.contains_key(name).then(|| Sym::Link(format!("type {name}")));
        if let Some(sym) = self.type_sym(name).or_else(alias) {
            let end = (span.lo + name.len()).min(span.hi);
            self.hit(Span::new(span.lo, end), sym);
        }
    }
    fn part_type(&self, name: &str, field: &str) -> Option<Sym> {
        let Sym::Def(d) = self.type_sym(name)? else { return None };
        let b = self.info.base(d);
        match &self.info.defs[b].kind {
            DefKind::Struct(fs) if fs.iter().any(|f| f.0 == field) => Some(Sym::Part(b, field.into())),
            DefKind::Enum(vs) if vs.iter().any(|v| v.0 == field) => Some(Sym::Part(b, field.into())),
            _ => self.info.methods.get(&(b, field.to_string())).copied().map(Sym::Sig),
        }
    }
    fn part_expr(&self, b: &Expr, name: &str) -> Option<Sym> {
        let ty = self.info.types.get(&b.id)?;
        let Ty::User(d) = ty else { return None };
        let base = if self.info.defs[*d].tuple { *d } else { self.info.base(*d) };
        match &self.info.defs[base].kind {
            DefKind::Struct(fs) if fs.iter().any(|f| f.0 == name) => Some(Sym::Part(base, name.into())),
            DefKind::Enum(vs) if vs.iter().any(|v| v.0 == name) => Some(Sym::Part(base, name.into())),
            _ => self.info.methods.get(&(base, name.to_string())).copied().map(Sym::Sig),
        }
    }
    fn walk_ty(&mut self, t: &TyExpr) {
        match t {
            TyExpr::Name(n, s) | TyExpr::Of(n, _, s) => self.hit_type(n, *s),
            TyExpr::List(t) | TyExpr::Array(t, _, _) | TyExpr::Opt(t) => self.walk_ty(t),
            TyExpr::Tuple(ts) => {
                for t in ts {
                    self.walk_ty(t);
                }
            }
            TyExpr::Map(k, v, _) => {
                self.walk_ty(k);
                self.walk_ty(v);
            }
            TyExpr::Fn(ps, r) => {
                for p in ps {
                    self.walk_ty(p);
                }
                if let Some(r) = r {
                    self.walk_ty(r);
                }
            }
        }
        if let TyExpr::Of(_, args, _) = t {
            for a in args {
                self.walk_ty(a);
            }
        }
    }
    fn walk_parts(&mut self, parts: &[Part]) {
        for p in parts {
            if let Part::Expr(e) = p {
                self.walk_expr(e);
            }
        }
    }
    fn case_of(&self, ty: Option<&Ty>, name: &str) -> Option<(usize, Vec<Ty>)> {
        let base = match ty? {
            Ty::User(d) => self.info.base(*d),
            _ => return None,
        };
        let DefKind::Enum(cases) = &self.info.defs[base].kind else { return None };
        cases.iter().find(|c| c.0 == name).map(|c| (base, c.1.clone()))
    }
    fn walk_pat(&mut self, p: &Pat, end: usize, ty: Option<&Ty>) {
        match &p.kind {
            PK::Bind(n) => self.bind_range(n, p.span.hi, end),
            PK::Variant(t, n, ps) => {
                let case = self.case_of(ty, &n.name);
                if let Some(t) = t {
                    self.hit_type(&t.name, t.span);
                    if let Some(sym) = self.part_type(&t.name, &n.name) {
                        self.hit(n.span, sym);
                    }
                } else if let Some((base, _)) = &case {
                    self.hit(n.span, Sym::Part(*base, n.name.clone()));
                }
                for (i, c) in ps.iter().enumerate() {
                    let inner = case.as_ref().and_then(|(_, types)| types.get(i)).cloned();
                    self.walk_pat(c, end, inner.as_ref());
                }
            }
            _ => {}
        }
    }
    fn walk_body(&mut self, b: &ArmBody) {
        match b {
            ArmBody::Expr(e) => self.walk_expr(e),
            ArmBody::Block(b) => self.walk_block(b),
        }
    }
    fn walk_call(&mut self, call: &Expr, f: &Expr) {
        let sym = match self.info.callee.get(&call.id) {
            Some(Callee::Fn(k, _)) => Some(Sym::Sig(*k)),
            Some(Callee::Builtin(n)) => Some(Sym::Built(n.clone())),
            Some(Callee::Method(n, _)) => Some(Sym::Built(format!(".{n}"))),
            _ => None,
        };
        match &f.kind {
            EK::Name(_) => {
                if let Some(sym) = sym {
                    self.hit(f.span, sym);
                } else {
                    self.walk_expr(f);
                }
            }
            EK::Field(b, m) => {
                self.walk_expr(b);
                if let Some(sym) = sym {
                    self.hit(m.span, sym);
                } else if let Some(sym) = self.part_expr(b, &m.name) {
                    self.hit(m.span, sym);
                } else if let EK::Name(mod_name) = &b.kind {
                    if let Some(sym) = self.member_sym(mod_name, &m.name) {
                        self.hit(m.span, sym);
                    }
                }
            }
            EK::Static(t, m) => {
                self.hit_type(&t.name, t.span);
                if let Some(sym) = sym {
                    self.hit(m.span, sym);
                } else if let Some(sym) = self.part_type(&t.name, &m.name) {
                    self.hit(m.span, sym);
                }
            }
            _ => self.walk_expr(f),
        }
    }
    fn walk_expr(&mut self, e: &Expr) {
        match &e.kind {
            EK::Name(n) => {
                if let Some(res) = self.info.names.get(&e.id) {
                    let sym = match res {
                        Res::Local(v) => Sym::Var(*v),
                        Res::Const(c) => Sym::Const(*c),
                    };
                    self.hit(e.span, sym);
                } else if let Some(&k) = self.info.fnrefs.get(&e.id) {
                    self.hit(e.span, Sym::Sig(k));
                } else if self.idx.links.contains_key(n) {
                    self.hit(e.span, Sym::Link(n.clone()));
                } else if let Some(sym) = self.type_sym(n) {
                    self.hit(e.span, sym);
                }
            }
            EK::Call(f, args) => {
                self.walk_call(e, f);
                for a in args {
                    self.walk_expr(&a.expr);
                }
            }
            EK::Field(b, n) => {
                self.walk_expr(b);
                if let Some(sym) = self.part_expr(b, &n.name) {
                    self.hit(n.span, sym);
                } else if let EK::Name(m) = &b.kind {
                    if let Some(sym) = self.member_sym(m, &n.name) {
                        self.hit(n.span, sym);
                    }
                }
            }
            EK::Static(t, m) => {
                self.hit_type(&t.name, t.span);
                if let Some(sym) = self.part_type(&t.name, &m.name) {
                    self.hit(m.span, sym);
                }
            }
            EK::Struct(n, fs) => {
                self.hit_type(&n.name, n.span);
                for (f, v) in fs {
                    if let Some(sym) = self.part_type(&n.name, &f.name) {
                        self.hit(f.span, sym);
                    }
                    self.walk_expr(v);
                }
            }
            EK::Variant(t, n, args) => {
                if let Some(t) = t {
                    self.hit_type(&t.name, t.span);
                    if let Some(sym) = self.part_type(&t.name, &n.name) {
                        self.hit(n.span, sym);
                    }
                } else if let Some((base, _)) = self.case_of(self.info.types.get(&e.id), &n.name) {
                    self.hit(n.span, Sym::Part(base, n.name.clone()));
                }
                if let Some(args) = args {
                    for a in args {
                        self.walk_expr(&a.expr);
                    }
                }
            }
            EK::List(v) => {
                for e in v {
                    self.walk_expr(e);
                }
            }
            EK::Repeat(a, b) => {
                self.walk_expr(a);
                self.walk_expr(b);
            }
            EK::Tuple(es) => {
                for e in es {
                    self.walk_expr(e);
                }
            }
            EK::MapOf(v) => {
                for (k, val) in v {
                    self.walk_expr(k);
                    self.walk_expr(val);
                }
            }
            EK::Str(p) | EK::Sql(p) | EK::Html(p) => self.walk_parts(p),
            EK::Index(a, b) | EK::Bin(_, a, b) | EK::And(a, b) | EK::Or(a, b) | EK::Coalesce(a, b) | EK::Range(a, b) => {
                self.walk_expr(a);
                self.walk_expr(b);
            }
            EK::Try(a) | EK::Neg(a) | EK::BitNot(a) | EK::Not(a) => self.walk_expr(a),
            EK::Cast(a, _) => self.walk_expr(a),
            EK::Match(s, arms) => {
                self.walk_expr(s);
                let matched = self.info.types.get(&s.id).cloned();
                for a in arms {
                    for p in &a.pats {
                        self.walk_pat(p, a.span.hi, matched.as_ref());
                    }
                    if let Some(g) = &a.guard {
                        self.walk_expr(g);
                    }
                    self.walk_body(&a.body);
                }
            }
            EK::Lambda(ps, ret, body) => {
                for (n, t) in ps {
                    if let Some(t) = t {
                        self.walk_ty(t);
                    }
                    self.bind_range(n, n.span.hi, e.span.hi);
                }
                if let Some(t) = ret {
                    self.walk_ty(t);
                }
                self.walk_body(body);
            }
            EK::Comptime(body) => self.walk_body(body),
            EK::Spawn(task) => self.walk_expr(task),
            EK::With(m, value, body) => {
                self.walk_expr(m);
                self.bind_range(value, value.span.hi, e.span.hi);
                self.walk_body(body);
            }
            EK::TyCall(f, targs, args) => {
                self.walk_expr(f);
                for t in targs { self.walk_ty(t); }
                for a in args { self.walk_expr(&a.expr); }
            }
            EK::Asm(tmpl, ops) => {
                self.walk_expr(tmpl);
                for op in ops {
                    self.walk_expr(&op.reg);
                    if let Some(ex) = &op.expr { self.walk_expr(ex); }
                }
            }
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Bad => {}
        }
    }
    fn walk_block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.walk_stmt(s, b.span.hi);
        }
    }
    fn bind_target_range(&mut self, t: &Target, from: usize, to: usize) {
        match t {
            Target::One(n) => self.bind_range(n, from, to),
            Target::Tuple(items, _) => {
                for i in items {
                    self.bind_target_range(i, from, to);
                }
            }
        }
    }
    fn inlay_target(&mut self, t: &Target) {
        match t {
            Target::One(n) => {
                if self.c.src.file(n.span.lo) != self.main_file || n.span.hi <= n.span.lo || n.name == "_" {
                    return;
                }
                let Some(&v) = self.info.binders.get(&n.id) else { return };
                let Some(var) = self.info.vars.get(v) else { return };
                if matches!(var.ty, Ty::Bad) {
                    return;
                }
                let shown = self.info.show(&var.ty);
                if shown.is_empty() {
                    return;
                }
                self.idx.inlays.push(Inlay { at: n.span.hi, label: format!(": {shown}") });
            }
            Target::Tuple(items, _) => {
                for i in items {
                    self.inlay_target(i);
                }
            }
        }
    }
    fn walk_stmt(&mut self, s: &Stmt, end: usize) {
        match &s.kind {
            SK::Let { target, ty, value, handler, .. } => {
                if let Some(t) = ty {
                    self.walk_ty(t);
                }
                self.walk_expr(value);
                self.bind_target_range(target, s.span.hi, end);
                if ty.is_none() {
                    self.inlay_target(target);
                }
                if let Some(h) = handler {
                    match h {
                        Handler::Catch(n, b) => {
                            self.bind_range(n, b.span.lo, b.span.hi);
                            self.walk_block(b);
                        }
                        Handler::Else(b) => self.walk_block(b),
                    }
                }
            }
            SK::Assign(l, _, r) => {
                self.walk_expr(l);
                self.walk_expr(r);
            }
            SK::Expr(e) | SK::Fail(e) => self.walk_expr(e),
            SK::Return(e) => {
                if let Some(e) = e {
                    self.walk_expr(e);
                }
            }
            SK::If(c, b, e) => {
                self.walk_expr(c);
                self.walk_block(b);
                if let Some(e) = e {
                    self.walk_stmt(e, end);
                }
            }
            SK::While(c, b) => {
                self.walk_expr(c);
                self.walk_block(b);
            }
            SK::For(n, second, e, b) => {
                self.walk_expr(e);
                self.bind_range(n, b.span.lo, b.span.hi);
                if let Some(s) = second {
                    self.bind_range(s, b.span.lo, b.span.hi);
                }
                self.walk_block(b);
            }
            SK::Block(b) | SK::Unsafe(b) | SK::Scope(b) | SK::Defer(b) => self.walk_block(b),
            SK::Arena(name, b) => {
                self.bind_range(name, b.span.lo, b.span.hi);
                self.walk_block(b);
            }
            SK::Assert(e, p) => {
                self.walk_expr(e);
                if let Some(p) = p {
                    let matched = self.info.types.get(&e.id).cloned();
                    self.walk_pat(p, s.span.hi, matched.as_ref());
                }
            }
            SK::Try(e, n, b) => {
                self.walk_expr(e);
                self.bind_range(n, b.span.lo, b.span.hi);
                self.walk_block(b);
            }
            SK::Break | SK::Continue => {}
        }
    }
    fn add_comp(&mut self, u: usize, id: Id, item: Comp, method: bool) {
        let share = u == self.main_unit || self.c.public.contains(&id);
        if !share {
            return;
        }
        if u == self.main_unit && !method {
            self.idx.top.push(item.clone());
        }
        self.idx.modules.entry(u).or_default().push(item);
    }
    fn on_item(&mut self, u: usize, it: &Item, const_i: &mut usize) {
        match it {
            Item::Import(path, alias, span) => {
                if u != self.main_unit {
                    return;
                }
                let key = alias.as_ref().map(|a| a.name.clone()).unwrap_or_else(|| path.rsplit('.').next().unwrap_or(path).to_string());
                let imp = self.c.units[u].links.get(&key);
                if let Some(link) = imp {
                    let kind = match link {
                        Link::Builtin(n) => Imp::Built(n.clone()),
                        Link::Module(m) => Imp::Unit(*m),
                        Link::Type(m, t) => Imp::Ty(*m, t.clone()),
                    };
                    self.idx.links.insert(key.clone(), kind);
                }
                if let Some(a) = alias {
                    self.hit(a.span, Sym::Link(key.clone()));
                    self.idx.defs.insert(Sym::Link(key.clone()), self.loc_of(a.span, true));
                } else {
                    self.idx.defs.insert(Sym::Link(key.clone()), self.loc_of(*span, false));
                }
                self.idx.link_at.insert(key, *span);
            }
            Item::Const(n, t, e, _) => {
                if *const_i < self.info.consts.len() {
                    let i = *const_i;
                    let here = self.c.src.file(n.span.lo) == self.main_file;
                    self.idx.defs.insert(Sym::Const(i), self.loc_of(n.span, here));
                    self.idx.consts.insert((u, n.name.clone()), i);
                    self.hit(n.span, Sym::Const(i));
                    let detail = format!("const {}: {}", n.name, self.info.show(&self.info.consts[i].1));
                    self.add_comp(u, n.id, comp(&n.name, 21, &detail), false);
                    *const_i += 1;
                }
                self.walk_ty(t);
                self.walk_expr(e);
            }
            Item::Alias(_, t) => self.walk_ty(t),
            Item::Struct(n, _, fs, _) => {
                if let Some(&d) = self.idx.types.get(&(u, n.name.clone())) {
                    self.hit(n.span, Sym::Def(d));
                    let detail = type_text(self.info, d);
                    self.add_comp(u, n.id, comp(&n.name, 22, &detail), false);
                    if let DefKind::Struct(typed) = &self.info.defs[d].kind {
                        for (field, fty) in typed {
                            let src = fs.iter().find(|f| f.0.name == *field);
                            let show = u == self.main_unit || src.map(|f| self.c.public.contains(&f.0.id)).unwrap_or(false);
                            if !show {
                                continue;
                            }
                            if let Some(src) = src {
                                let here = self.c.src.file(src.0.span.lo) == self.main_file;
                                self.idx.defs.insert(Sym::Part(d, field.clone()), self.loc_of(src.0.span, here));
                                self.hit(src.0.span, Sym::Part(d, field.clone()));
                            }
                            let detail = format!("{field}: {}", self.info.show(fty));
                            self.idx.members.entry(d).or_default().push(comp(field, 5, &detail));
                        }
                    }
                }
                for (_, t) in fs {
                    self.walk_ty(t);
                }
            }
            Item::Enum(n, _, vs) => {
                if let Some(&d) = self.idx.types.get(&(u, n.name.clone())) {
                    self.hit(n.span, Sym::Def(d));
                    let detail = type_text(self.info, d);
                    self.add_comp(u, n.id, comp(&n.name, 13, &detail), false);
                    if let DefKind::Enum(typed) = &self.info.defs[d].kind {
                        for (name, ts) in typed {
                            if let Some(src) = vs.iter().find(|v| v.0.name == *name) {
                                let here = self.c.src.file(src.0.span.lo) == self.main_file;
                                self.idx.defs.insert(Sym::Part(d, name.clone()), self.loc_of(src.0.span, here));
                                self.hit(src.0.span, Sym::Part(d, name.clone()));
                            }
                            let detail = if ts.is_empty() {
                                name.clone()
                            } else {
                                format!("{name}({})", ts.iter().map(|t| self.info.show(t)).collect::<Vec<_>>().join(", "))
                            };
                            self.idx.members.entry(d).or_default().push(comp(name, 20, &detail));
                        }
                    }
                }
                for (_, ts) in vs {
                    for t in ts {
                        self.walk_ty(t);
                    }
                }
            }
            Item::Interface(n, _, fs) => {
                self.add_comp(u, n.id, comp(&n.name, 8, &format!("interface {}", n.name)), false);
                for f in fs {
                    for p in &f.params {
                        if let Some(t) = &p.ty {
                            self.walk_ty(t);
                        }
                    }
                    if let Some(t) = &f.ret {
                        self.walk_ty(t);
                    }
                }
            }
            Item::Fn(f) => {
                let Some(&k) = self.sig_lo.get(&f.name.span.lo) else {
                    self.walk_fn_body(f);
                    return;
                };
                self.hit(f.name.span, Sym::Sig(k));
                if let Some(owner) = &f.owner {
                    if u == self.main_unit {
                        self.hit_type(&owner.name, owner.span);
                    }
                }
                let detail = sig_text(self.info, &self.info.sigs[k]);
                if let Some(owner) = &f.owner {
                    if let Some(&d) = self.idx.types.get(&(u, owner.name.clone())) {
                        if u == self.main_unit || self.c.public.contains(&f.name.id) {
                            self.idx.members.entry(d).or_default().push(comp(&f.name.name, 2, &detail));
                        }
                    }
                } else {
                    self.add_comp(u, f.name.id, comp(&f.name.name, 3, &detail), false);
                }
                self.walk_fn_body(f);
            }
            Item::Test(_, b) => self.walk_block(b),
            Item::Impl(interface, owner, _, assocs) => {
                if u == self.main_unit {
                    self.hit_type(&interface.name, interface.span);
                    self.hit_type(&owner.name, owner.span);
                }
                for (_, t) in assocs {
                    self.walk_ty(t);
                }
            }
            Item::Extern(_) => {}
        }
    }
    fn walk_fn_body(&mut self, f: &Func) {
        for g in &f.generics {
            for b in &g.bounds {
                self.hit_type(&b.name, b.span);
            }
        }
        for p in &f.params {
            if let Some(t) = &p.ty {
                self.walk_ty(t);
            }
            self.bind_range(&p.name, f.body.span.lo, f.body.span.hi);
        }
        if let Some(t) = &f.ret {
            self.walk_ty(t);
        }
        if !f.c {
            self.walk_block(&f.body);
        }
    }
}

fn build(c: &crate::Checked) -> Idx {
    let mut idx = Idx {
        aliases: HashMap::new(),
        hits: vec![],
        defs: HashMap::new(),
        locals: vec![],
        inlays: vec![],
        top: keywords(),
        members: HashMap::new(),
        modules: HashMap::new(),
        builtins: HashMap::new(),
        types: HashMap::new(),
        fns: HashMap::new(),
        consts: HashMap::new(),
        links: HashMap::new(),
        link_at: HashMap::new(),
    };
    let Some(info) = c.info.as_ref() else { return idx };
    let main_file = main_file(c);
    let main_unit = if c.units.len() > 1 { 1 } else { 0 };
    for (i, d) in info.defs.iter().enumerate() {
        if d.base == i && !d.tuple {
            let here = c.src.file(d.span.lo) == main_file;
            idx.defs.insert(Sym::Def(i), Loc { file: c.src.file(d.span.lo), span: d.span, can: here });
            idx.types.insert((d.unit, d.name.clone()), i);
        }
    }
    let mut sig_lo = HashMap::new();
    for (k, s) in info.sigs.iter().enumerate() {
        sig_lo.insert(s.span.lo, k);
        let here = c.src.file(s.span.lo) == main_file;
        idx.defs.insert(Sym::Sig(k), Loc { file: c.src.file(s.span.lo), span: s.span, can: here });
        if s.owner.is_none() {
            idx.fns.insert((s.unit, s.name.clone()), k);
        }
    }
    for (v, var) in info.vars.iter().enumerate() {
        let here = c.src.file(var.span.lo) == main_file;
        idx.defs.insert(Sym::Var(v), Loc { file: c.src.file(var.span.lo), span: var.span, can: here });
    }
    for (u, unit) in c.units.iter().enumerate() {
        for it in &unit.items {
            let Item::Alias(name, _) = it else { continue };
            if u != main_unit {
                continue;
            }
            let file = c.src.file(name.span.lo);
            let source = &c.src.files[file];
            let rest = &source.text[name.span.lo - source.base..];
            let line = format!("type {}", rest.lines().next().unwrap_or_default().trim_end());
            idx.aliases.insert(name.name.clone(), line);
            let sym = Sym::Link(format!("type {}", name.name));
            idx.defs.insert(sym.clone(), Loc { file, span: name.span, can: false });
            idx.hits.push(Hit { lo: name.span.lo, hi: name.span.hi, sym });
        }
    }
    let mut walk = Walk { c, info, main_file, main_unit, sig_lo: &sig_lo, idx: &mut idx };
    let mut const_i = 0;
    for (u, unit) in c.units.iter().enumerate() {
        for it in &unit.items {
            walk.on_item(u, it, &mut const_i);
        }
    }
    let links: Vec<(String, Span)> = idx.link_at.iter().map(|(k, s)| (k.clone(), *s)).collect();
    for (alias, span) in links {
        let Some(imp) = idx.links.get(&alias) else { continue };
        match imp {
            Imp::Ty(u, t) => {
                let u = *u;
                let t = t.clone();
                if let Some(&d) = idx.types.get(&(u, t)) {
                    let kind = match &info.defs[d].kind {
                        DefKind::Enum(_) => 13,
                        _ => 22,
                    };
                    let detail = type_text(info, d);
                    idx.top.push(comp(&alias, kind, &detail));
                }
            }
            Imp::Built(n) => {
                let n = n.clone();
                if !idx.builtins.contains_key(&n) {
                    if let Some(md) = check::MODULES.iter().find(|m| m.0 == n) {
                        let items = md.1.iter().map(|f| Comp { label: (*f).into(), kind: 3, detail: builtin_text(&format!("{n}.{f}")), insert: String::new() }).collect::<Vec<_>>();
                        for f in md.1 {
                            idx.defs.insert(Sym::Built(format!("{n}.{f}")), Loc { file: main_file, span, can: false });
                        }
                        idx.builtins.insert(n, items);
                    }
                }
                let items = idx.builtins.get(&alias_builtin(&idx, &alias)).cloned().unwrap_or_default();
                idx.top.push(comp(&alias, 9, &format!("module {alias}")));
                for mut item in items {
                    item.insert = format!("{alias}.{}", item.label);
                    idx.top.push(item);
                }
            }
            Imp::Unit(u) => {
                let items = idx.modules.get(u).cloned().unwrap_or_default();
                idx.top.push(comp(&alias, 9, &format!("module {alias}")));
                for mut item in items {
                    item.insert = format!("{alias}.{}", item.label);
                    idx.top.push(item);
                }
            }
        }
    }
    idx.inlays.sort_by_key(|h| h.at);
    idx.inlays.dedup_by_key(|h| h.at);
    idx
}

fn alias_builtin(idx: &Idx, alias: &str) -> String {
    match idx.links.get(alias) {
        Some(Imp::Built(n)) => n.clone(),
        _ => String::new(),
    }
}

fn local_var(idx: &Idx, name: &str, at: usize) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for l in &idx.locals {
        if l.name == name && l.from <= at && at < l.to && best.map(|(from, _)| l.from >= from).unwrap_or(true) {
            best = Some((l.from, l.var));
        }
    }
    best.map(|(_, v)| v)
}

fn thing_of(doc: &Doc, name: &str, at: usize) -> Option<Thing> {
    let info = doc.checked.info.as_ref()?;
    let main_unit = if doc.checked.units.len() > 1 { 1 } else { 0 };
    if let Some(v) = local_var(&doc.idx, name, at) {
        return Some(Thing::Val(info.vars.get(v)?.ty.clone()));
    }
    if let Some(imp) = doc.idx.links.get(name) {
        return Some(match imp {
            Imp::Built(n) => Thing::Built(n.clone()),
            Imp::Unit(u) => Thing::Mod(*u),
            Imp::Ty(u, t) => {
                let d = doc.idx.types.get(&(*u, t.clone())).copied()?;
                Thing::Type(d)
            }
        });
    }
    if let Some(&d) = doc.idx.types.get(&(main_unit, name.to_string())) {
        return Some(Thing::Type(d));
    }
    if let Some(&d) = doc.idx.types.get(&(0, name.to_string())) {
        return Some(Thing::Type(d));
    }
    if let Some(&c) = doc.idx.consts.get(&(main_unit, name.to_string())) {
        return info.consts.get(c).map(|c| Thing::Val(c.1.clone()));
    }
    if named_type(name) {
        return Some(Thing::Named(name.into()));
    }
    None
}

fn step(doc: &Doc, thing: Thing, name: &str) -> Option<Thing> {
    let info = doc.checked.info.as_ref()?;
    match thing {
        Thing::Mod(u) => doc.idx.types.get(&(u, name.to_string())).copied().map(Thing::Type),
        Thing::Type(d) | Thing::Val(Ty::User(d)) => {
            let b = if info.defs.get(d).is_some_and(|def| def.tuple) { d } else { info.base(d) };
            match &info.defs.get(b)?.kind {
                DefKind::Struct(fs) => fs.iter().find(|f| f.0 == name).map(|f| Thing::Val(f.1.clone())),
                _ => None,
            }
        }
        _ => None,
    }
}

fn with_clone(mut v: Vec<Comp>, ty: &Ty) -> Vec<Comp> {
    if !matches!(ty, Ty::Unit | Ty::Never | Ty::Bad | Ty::Arena(_)) && !v.iter().any(|c| c.label == "clone") {
        v.push(comp("clone", 2, "fn clone()"));
    }
    v
}

fn members_of(doc: &Doc, thing: Thing) -> Vec<Comp> {
    let info = match doc.checked.info.as_ref() {
        Some(i) => i,
        None => return vec![],
    };
    match thing {
        Thing::Mod(u) => doc.idx.modules.get(&u).cloned().unwrap_or_default(),
        Thing::Built(n) => doc.idx.builtins.get(&n).cloned().unwrap_or_default(),
        Thing::Type(d) => doc.idx.members.get(&info.base(d)).cloned().unwrap_or_default(),
        Thing::Val(Ty::User(d)) => {
            if info.defs[d].tuple {
                let mut out = Vec::new();
                if let DefKind::Struct(fs) = &info.defs[d].kind {
                    for (n, t) in fs {
                        out.push(comp(n, 5, &format!("{n}: {}", info.show(t))));
                    }
                }
                with_clone(out, &Ty::User(d))
            } else {
                with_clone(doc.idx.members.get(&info.base(d)).cloned().unwrap_or_default(), &Ty::User(d))
            }
        }
        Thing::Val(ty) => with_clone(table_comps(value_table(&ty)), &ty),
        Thing::Named(n) => table_comps(type_table(&n)),
    }
}

fn resolve(doc: &Doc, chain: &[String], at: usize) -> Option<Thing> {
    let mut cur = thing_of(doc, chain.first()?, at)?;
    for name in &chain[1..] {
        cur = step(doc, cur, name)?;
    }
    Some(cur)
}

fn local_comps(doc: &Doc, at: usize, prefix: &str) -> (Vec<Comp>, HashSet<String>) {
    let mut best: HashMap<String, (usize, usize)> = HashMap::new();
    for l in &doc.idx.locals {
        if l.name.starts_with(prefix) && l.from <= at && at < l.to && best.get(&l.name).map(|b| l.from >= b.0).unwrap_or(true) {
            best.insert(l.name.clone(), (l.from, l.var));
        }
    }
    let mut names = HashSet::new();
    let mut out = Vec::new();
    let Some(info) = doc.checked.info.as_ref() else { return (out, names) };
    for (name, (_, v)) in best {
        names.insert(name.clone());
        let ty = info.vars.get(v).map(|var| info.show(&var.ty)).unwrap_or_else(|| "?".into());
        out.push(Comp { label: name.clone(), kind: 6, detail: format!("{name}: {ty}"), insert: String::new() });
    }
    (out, names)
}

fn complete(doc: &Doc, line: usize, character: usize) -> Vec<Comp> {
    let off = byte_at(&doc.text, &doc.lines, line, character);
    if !in_code(&doc.text, off) && !in_hole(&doc.text, off) {
        return vec![];
    }
    let (prefix, chain) = context(&doc.text, off);
    let at = doc.base + off;
    let mut out = Vec::new();
    if chain.is_empty() {
        let (locals, seen) = local_comps(doc, at, &prefix);
        out.extend(locals);
        for c in &doc.idx.top {
            if c.label.starts_with(&prefix) && !seen.contains(&c.label) {
                out.push(c.clone());
            }
        }
    } else if let Some(thing) = resolve(doc, &chain, at) {
        for c in members_of(doc, thing) {
            if c.label.starts_with(&prefix) {
                out.push(c);
            }
        }
    }
    out.sort_by(|a, b| a.label.cmp(&b.label).then(a.insert.cmp(&b.insert)));
    out
}

fn comp_json(c: &Comp) -> String {
    let mut s = format!("{{\"label\":{},\"kind\":{}", diag::json_str(&c.label), c.kind);
    if !c.detail.is_empty() {
        s.push_str(&format!(",\"detail\":{}", diag::json_str(&c.detail)));
    }
    if !c.insert.is_empty() && c.insert != c.label {
        s.push_str(&format!(",\"insertText\":{}", diag::json_str(&c.insert)));
    }
    s.push('}');
    s
}

fn covering(idx: &Idx, at: usize) -> Option<Sym> {
    let inside = idx.hits.iter().filter(|h| h.lo <= at && at < h.hi).min_by_key(|h| h.hi - h.lo);
    let edge = idx.hits.iter().filter(|h| h.hi == at).min_by_key(|h| h.hi - h.lo);
    inside.or(edge).map(|h| h.sym.clone())
}

fn word_at(text: &str, off: usize) -> String {
    let s = ident_end(text, off);
    let mut e = off;
    let b = text.as_bytes();
    while e < b.len() {
        let ch = text[e..].chars().next().unwrap_or('\0');
        if ch == '\0' || !(ch == '_' || ch.is_ascii_alphanumeric() || words::goes_on(ch)) {
            break;
        }
        e += ch.len_utf8();
    }
    text[s..e].to_string()
}

fn hover_text(doc: &Doc, sym: &Sym) -> Option<String> {
    let info = doc.checked.info.as_ref()?;
    Some(match sym {
        Sym::Sig(k) => sig_text(info, info.sigs.get(*k)?),
        Sym::Def(d) => type_text(info, *d),
        Sym::Part(d, n) => part_text(info, *d, n),
        Sym::Var(v) => {
            let var = info.vars.get(*v)?;
            let ty = info.show(&var.ty);
            if let Ty::User(d) = &var.ty {
                if info.defs[*d].tuple {
                    format!("{}: {ty}", var.name)
                } else {
                    format!("{}: {ty}\n{}", var.name, type_text(info, *d))
                }
            } else {
                format!("{}: {ty}", var.name)
            }
        }
        Sym::Const(c) => {
            let (n, t) = info.consts.get(*c)?;
            format!("const {n}: {}", info.show(t))
        }
        Sym::Link(n) => match n.strip_prefix("type ").and_then(|a| doc.idx.aliases.get(a)) {
            Some(line) => line.clone(),
            None => format!("module {n}"),
        },
        Sym::Built(n) => builtin_text(n),
    })
}

fn hover(doc: &Doc, line: usize, character: usize) -> Option<String> {
    let off = byte_at(&doc.text, &doc.lines, line, character);
    let at = doc.base + off;
    if let Some(sym) = covering(&doc.idx, at) {
        return hover_text(doc, &sym);
    }
    let word = word_at(&doc.text, off);
    if named_type(&word) {
        return Some(word);
    }
    if KEYWORDS.contains(&word.as_str()) {
        return Some(word);
    }
    None
}

fn location(doc: &Doc, loc: Loc, open: &str) -> Option<String> {
    let file = doc.checked.src.files.get(loc.file)?;
    if file.name.starts_with('<') {
        return None;
    }
    let uri = if loc.file == doc.file { open.to_string() } else { path_uri(&file.name) };
    let lines = if loc.file == doc.file { doc.lines.clone() } else { line_starts(&file.text) };
    let range = range_json(&file.text, &lines, file.base, loc.span);
    Some(format!("{{\"uri\":{},\"range\":{range}}}", diag::json_str(&uri)))
}

fn definition(doc: &Doc, open: &str, line: usize, character: usize) -> Option<String> {
    let off = byte_at(&doc.text, &doc.lines, line, character);
    let sym = covering(&doc.idx, doc.base + off)?;
    let loc = doc.idx.defs.get(&sym).copied()?;
    location(doc, loc, open)
}

fn rename(doc: &Doc, open: &str, line: usize, character: usize, new_name: &str) -> Result<String, (&'static str, &'static str)> {
    if KEYWORDS.contains(&new_name) {
        return Err(("`{name}` is a reserved word", "`{name}` आरक्षित शब्द है"));
    }
    if !good_name(new_name) {
        return Err(("`{name}` is not a name", "`{name}` एक नाम नहीं है"));
    }
    let off = byte_at(&doc.text, &doc.lines, line, character);
    let Some(sym) = covering(&doc.idx, doc.base + off) else {
        return Err(("there is no name here", "यहाँ कोई नाम नहीं है"));
    };
    let Some(loc) = doc.idx.defs.get(&sym).copied() else {
        return Err(("rename stays inside this file", "नाम बदलना इसी फ़ाइल के अंदर रहता है"));
    };
    if !loc.can || loc.file != doc.file {
        return Err(("rename stays inside this file", "नाम बदलना इसी फ़ाइल के अंदर रहता है"));
    }
    if exported(doc, loc.span) {
        return Err(("this name is public: other files may use it", "यह नाम public है: दूसरी फ़ाइलें इसे इस्तेमाल कर सकती हैं"));
    }
    let mut spans = Vec::new();
    for h in &doc.idx.hits {
        if h.sym == sym {
            let pair = (h.lo, h.hi);
            if !spans.contains(&pair) {
                spans.push(pair);
            }
        }
    }
    let def = (loc.span.lo, loc.span.hi);
    if !spans.contains(&def) {
        spans.push(def);
    }
    if spans.is_empty() {
        return Err(("there is no name here", "यहाँ कोई नाम नहीं है"));
    }
    spans.sort_by_key(|s| s.0);
    let file = &doc.checked.src.files[doc.file];
    if !means_the_same(doc, &uri_path(open), &spans, def, new_name) {
        return Err(("the program would no longer be right with the name `{name}`", "`{name}` नाम रखने पर प्रोग्राम सही नहीं रहेगा"));
    }
    let edits: Vec<String> = spans
        .into_iter()
        .map(|(lo, hi)| {
            let range = range_json(&file.text, &doc.lines, file.base, Span::new(lo, hi));
            format!("{{\"range\":{range},\"newText\":{}}}", diag::json_str(new_name))
        })
        .collect();
    let uri = diag::json_str(open);
    Ok(format!("{{\"changes\":{{{uri}:[{}]}}}}", edits.join(",")))
}

fn exported(doc: &Doc, span: Span) -> bool {
    use crate::ast::Item;
    let open = |id: &crate::ast::Id| doc.checked.public.contains(id);
    doc.checked.units.iter().flat_map(|u| &u.items).any(|it| match it {
        Item::Fn(f) => f.name.span == span && open(&f.name.id),
        Item::Struct(name, _, fields, _) => (name.span == span && open(&name.id)) || fields.iter().any(|(n, _)| n.span == span && open(&n.id)),
        Item::Enum(name, _, variants) => open(&name.id) && (name.span == span || variants.iter().any(|(n, _)| n.span == span)),
        Item::Interface(name, _, methods) => open(&name.id) && (name.span == span || methods.iter().any(|f| f.name.span == span)),
        Item::Const(name, ..) => name.span == span && open(&name.id),
        _ => false,
    })
}

fn means_the_same(doc: &Doc, path: &str, spans: &[(usize, usize)], def: (usize, usize), new_name: &str) -> bool {
    let old_base = doc.checked.src.files[doc.file].base;
    let mut renamed = String::new();
    let mut copied = 0;
    let mut expected = Vec::new();
    let mut declared = 0;
    for &(lo, hi) in spans {
        let (from, to) = (lo - old_base, hi - old_base);
        renamed.push_str(&doc.text[copied..from]);
        let start = renamed.len();
        renamed.push_str(new_name);
        expected.push((start, renamed.len()));
        if (lo, hi) == def {
            declared = start;
        }
        copied = to;
    }
    renamed.push_str(&doc.text[copied..]);
    let after = prepare(path, renamed);
    let errors = |c: &crate::Checked| c.diags.iter().filter(|d| d.is_error()).count();
    if errors(&after) > errors(&doc.checked) {
        return false;
    }
    let base = after.src.files.get(main_file(&after)).map(|f| f.base).unwrap_or(0);
    let idx = build(&after);
    idx.defs.iter().filter(|(_, l)| l.span.lo == base + declared).any(|(sym, l)| {
        let mut found: Vec<(usize, usize)> = idx.hits.iter().filter(|h| &h.sym == sym).map(|h| (h.lo, h.hi)).chain([(l.span.lo, l.span.hi)]).collect();
        found.sort();
        found.dedup();
        found.len() == expected.len() && found.iter().zip(&expected).all(|(f, e)| (f.0 - base, f.1 - base) == *e)
    })
}

fn note_text(en: &str, hi: &str, name: &str) -> (String, String) {
    (en.replace("{name}", name), hi.replace("{name}", name))
}

fn keyword_span_before(text: &str, before: usize, kw: &str) -> Option<(usize, usize)> {
    if before > text.len() {
        return None;
    }
    let mut i = before;
    let b = text.as_bytes();
    while i > 0 && matches!(b[i - 1], b' ' | b'\t') {
        i -= 1;
    }
    if i == before || i < kw.len() {
        return None;
    }
    let start = i - kw.len();
    if &text[start..i] != kw {
        return None;
    }
    if start > 0 {
        let (_, prev) = prev_char(text, start);
        if prev == '_' || prev.is_ascii_alphanumeric() || words::goes_on(prev) {
            return None;
        }
    }
    Some((start, i))
}

fn inlay_hints(doc: &Doc, range: Option<((usize, usize), (usize, usize))>) -> String {
    let bounds = range.map(|((sl, sc), (el, ec))| (byte_at(&doc.text, &doc.lines, sl, sc), byte_at(&doc.text, &doc.lines, el, ec)));
    let mut items = Vec::new();
    for h in &doc.idx.inlays {
        let off = h.at.saturating_sub(doc.base);
        if off > doc.text.len() {
            continue;
        }
        if let Some((lo, hi)) = bounds {
            if off < lo || off > hi {
                continue;
            }
        }
        let (line, ch) = coord(&doc.text, &doc.lines, off);
        items.push(format!("{{\"position\":{{\"line\":{line},\"character\":{ch}}},\"label\":{},\"kind\":1}}", diag::json_str(&h.label)));
    }
    format!("[{}]", items.join(","))
}

fn diag_json(doc: &Doc, d: &diag::Diag) -> String {
    let file = &doc.checked.src.files[doc.file];
    let range = range_json(&file.text, &doc.lines, file.base, d.span);
    let sev = if d.is_error() { 1 } else { 2 };
    let mut message = format!("{}\n{}", d.msg.en, d.msg.hi);
    if let Some(h) = &d.help {
        message.push('\n');
        message.push_str(&h.en);
        message.push('\n');
        message.push_str(&h.hi);
    }
    format!("{{\"range\":{range},\"severity\":{sev},\"code\":\"{}\",\"source\":\"pranish\",\"message\":{}}}", d.code, diag::json_str(&message))
}

fn quickfix_json(doc: &Doc, uri: &str, title: &str, diag_obj: &str, span: Span, new_text: &str) -> String {
    let file = &doc.checked.src.files[doc.file];
    let range = range_json(&file.text, &doc.lines, file.base, span);
    let edit = format!("{{\"range\":{range},\"newText\":{}}}", diag::json_str(new_text));
    format!(
        "{{\"title\":{},\"kind\":\"quickfix\",\"diagnostics\":[{diag_obj}],\"isPreferred\":true,\"edit\":{{\"changes\":{{{}:[{edit}]}}}}}}",
        diag::json_str(title),
        diag::json_str(uri)
    )
}

fn imported_diag_json(doc: &Doc, d: &diag::Diag) -> String {
    let src = &doc.checked.src;
    let file = &src.files[src.file(d.span.lo)];
    let (line, column) = src.pos(d.span.lo);
    let mut shown = d.clone();
    shown.span = import_span(&doc.checked, file.base).unwrap_or(Span::new(doc.base, doc.base));
    let place = format!("{}:{line}:{column}", file.name);
    shown.msg.hi = format!("{}\n{place}", shown.msg.hi);
    diag_json(doc, &shown)
}

fn import_span(c: &crate::Checked, base: usize) -> Option<Span> {
    let main = c.units.get(1)?;
    main.items.iter().find_map(|item| {
        let crate::ast::Item::Import(path, alias, span) = item else { return None };
        let last = path.rsplit('.').next()?;
        let link = main.links.get(alias.as_ref().map(|a| a.name.as_str()).unwrap_or(last))?;
        let mut open = vec![link];
        let mut seen = std::collections::HashSet::new();
        while let Some(link) = open.pop() {
            let (crate::ast::Link::Module(u) | crate::ast::Link::Type(u, _)) = link else { continue };
            if !seen.insert(*u) {
                continue;
            }
            let unit = c.units.get(*u)?;
            if unit.base == base {
                return Some(*span);
            }
            open.extend(unit.links.values());
        }
        None
    })
}

fn code_actions(doc: &Doc, uri: &str, range: Option<((usize, usize), (usize, usize))>) -> String {
    let bounds = range.map(|((sl, sc), (el, ec))| (doc.base + byte_at(&doc.text, &doc.lines, sl, sc), doc.base + byte_at(&doc.text, &doc.lines, el, ec)));
    let mut actions = Vec::new();
    for d in &doc.checked.diags {
        if doc.checked.src.file(d.span.lo) != doc.file {
            continue;
        }
        if let Some((req_lo, req_hi)) = bounds {
            if d.span.hi < req_lo || d.span.lo > req_hi {
                continue;
            }
        }
        let diag_obj = diag_json(doc, d);
        let before = actions.len();
        match d.code {
            "W0001" => {
                let lo = d.span.lo.saturating_sub(doc.base);
                let hi = d.span.hi.saturating_sub(doc.base);
                if lo < hi && hi <= doc.text.len() {
                    let name = &doc.text[lo..hi];
                    if !name.starts_with('_') {
                        actions.push(quickfix_json(doc, uri, &format!("Prefix `{name}` with `_`"), &diag_obj, d.span, &format!("_{name}")));
                    }
                }
            }
            "E0304" => {
                if d.msg.en.contains("write `mut` here") {
                    actions.push(quickfix_json(doc, uri, "Add `mut` marker", &diag_obj, Span::new(d.span.lo, d.span.lo), "mut "));
                } else if d.msg.en.contains("remove `mut`") {
                    let lo = d.span.lo.saturating_sub(doc.base);
                    if let Some((m_lo, _)) = keyword_span_before(&doc.text, lo, "mut") {
                        actions.push(quickfix_json(doc, uri, "Remove unnecessary `mut`", &diag_obj, Span::new(doc.base + m_lo, doc.base + lo), ""));
                    }
                }
            }
            "E0105" => {
                let Some(Sym::Var(v)) = covering(&doc.idx, d.span.lo) else { continue };
                let Some(loc) = doc.idx.defs.get(&Sym::Var(v)).copied() else { continue };
                if loc.file != doc.file {
                    continue;
                }
                let help_en = d.help.as_ref().map(|h| h.en.as_str()).unwrap_or("");
                let def_lo = loc.span.lo.saturating_sub(doc.base);
                if help_en.contains("use `var ") {
                    if let Some((k_lo, k_hi)) = keyword_span_before(&doc.text, def_lo, "let") {
                        actions.push(quickfix_json(doc, uri, "Change `let` to `var`", &diag_obj, Span::new(doc.base + k_lo, doc.base + k_hi), "var"));
                    }
                } else if help_en.contains("write `mut ") && keyword_span_before(&doc.text, def_lo, "mut").is_none() {
                    actions.push(quickfix_json(doc, uri, "Add `mut` to parameter", &diag_obj, Span::new(loc.span.lo, loc.span.lo), "mut "));
                }
            }
            _ => {}
        }
        if actions.len() == before {
            if let (Some(fix), Some(help)) = (&d.fix, &d.help) {
                if doc.checked.src.file(fix.span.lo) == doc.file && fix.span.hi <= doc.base + doc.text.len() {
                    actions.push(quickfix_json(doc, uri, &help.en, &diag_obj, fix.span, &fix.text));
                }
            }
        }
    }
    format!("[{}]", actions.join(","))
}

fn references(doc: &Doc, open: &str, line: usize, character: usize, declaration: bool) -> String {
    let off = byte_at(&doc.text, &doc.lines, line, character);
    let Some(sym) = covering(&doc.idx, doc.base + off) else {
        return "[]".into();
    };
    let mut spans: Vec<(usize, usize)> = doc.idx.hits.iter().filter(|h| h.sym == sym).map(|h| (h.lo, h.hi)).collect();
    if let Some(loc) = doc.idx.defs.get(&sym) {
        let def = (loc.span.lo, loc.span.hi);
        spans.retain(|s| *s != def);
        if declaration {
            spans.push(def);
        }
    }
    spans.sort_unstable();
    spans.dedup();
    let items: Vec<String> = spans
        .into_iter()
        .filter_map(|(lo, hi)| location(doc, Loc { file: doc.checked.src.file(lo), span: Span::new(lo, hi), can: false }, open))
        .collect();
    format!("[{}]", items.join(","))
}

fn open_call(text: &str, off: usize) -> Option<(usize, usize, String)> {
    let b = &text.as_bytes()[..off.min(text.len())];
    let mut open: Vec<(u8, usize, usize)> = Vec::new();
    let (mut i, mut quoted, mut multi) = (0, false, false);
    while i < b.len() {
        let c = b[i];
        if b[i..].starts_with(b"\"\"\"") && !quoted {
            multi = !multi;
            i += 3;
            continue;
        }
        if multi {
        } else if quoted {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' || c == b'\n' {
                quoted = false;
            }
        } else if c == b'"' {
            quoted = true;
        } else if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        } else if matches!(c, b'(' | b'[' | b'{') {
            open.push((c, i, 0));
        } else if matches!(c, b')' | b']' | b'}') {
            open.pop();
        } else if c == b',' {
            if let Some(top) = open.last_mut() {
                top.2 += 1;
            }
        }
        i += 1;
    }
    let &(_, paren, commas) = open.iter().rev().find(|o| o.0 == b'(')?;
    let closers = open.iter().rev().map(|o| match o.0 {
        b'(' => ')',
        b'[' => ']',
        _ => '}',
    });
    Some((paren, commas, closers.collect()))
}

fn signature_help(doc: &Doc, path: &str, line: usize, character: usize) -> Option<String> {
    let off = byte_at(&doc.text, &doc.lines, line, character);
    if !in_code(&doc.text, off) {
        return None;
    }
    let (paren, commas, closers) = open_call(&doc.text, off)?;
    let name = ident_end(&doc.text, paren);
    if name == paren {
        return None;
    }
    let mut whole = doc.text[..off].to_string();
    if whole.trim_end().ends_with([',', '+', '-', '*', '/', '=', '<', '>', '&', '|', ':']) {
        whole.push('0');
    }
    whole.push_str(&closers);
    whole.push_str(&doc.text[off..]);
    let checked = prepare(path, whole);
    let base = checked.src.files.get(main_file(&checked))?.base;
    let Some(Sym::Sig(k)) = covering(&build(&checked), base + name) else {
        return None;
    };
    let info = checked.info.as_ref()?;
    let sig = info.sigs.get(k)?;
    let params: Vec<String> = sig
        .params
        .iter()
        .filter(|p| p.1 != "self")
        .map(|(mode, name, ty)| {
            let mode = match mode {
                Mode::Mut => "mut ",
                Mode::Take => "take ",
                Mode::Read => "",
            };
            format!("{{\"label\":{}}}", diag::json_str(&format!("{mode}{name}: {}", info.show(ty))))
        })
        .collect();
    let active = commas.min(params.len().saturating_sub(1));
    Some(format!(
        "{{\"signatures\":[{{\"label\":{},\"parameters\":[{}]}}],\"activeSignature\":0,\"activeParameter\":{active}}}",
        diag::json_str(&sig_text(info, sig)),
        params.join(",")
    ))
}

struct Server {
    docs: HashMap<String, Doc>,
    ready: bool,
    shut: bool,
}

impl Server {
    fn load(&mut self, uri: &str, text: String, out: &mut impl Write) -> bool {
        let path = uri_path(uri);
        let text = text.strip_prefix('\u{feff}').map(String::from).unwrap_or(text);
        let checked = prepare(&path, text.clone());
        let file = main_file(&checked);
        let base = checked.src.files.get(file).map(|f| f.base).unwrap_or(0);
        let idx = build(&checked);
        let lines = line_starts(&text);
        self.docs.insert(uri.to_string(), Doc { text, lines, base, file, checked, idx });
        self.publish(uri, out)
    }
    fn change(&mut self, uri: &str, params: &Val, out: &mut impl Write) -> bool {
        let Some(doc) = self.docs.get(uri) else {
            let text = params.get("contentChanges").and_then(|v| v.arr()).and_then(|a| a.last()).and_then(|c| c.get("text")).and_then(|t| t.str()).unwrap_or("");
            return self.load(uri, text.to_string(), out);
        };
        let mut text = doc.text.clone();
        let mut lines = doc.lines.clone();
        let Some(changes) = params.get("contentChanges").and_then(|v| v.arr()) else { return true };
        if changes.is_empty() {
            return true;
        }
        for change in changes {
            let Some(next) = change.get("text").and_then(|t| t.str()) else { continue };
            if change.get("range").is_none() {
                text = next.to_string();
                lines = line_starts(&text);
                continue;
            }
            let Some(start) = change.get("range").and_then(|r| r.get("start")) else { continue };
            let Some(end) = change.get("range").and_then(|r| r.get("end")) else { continue };
            let sl = start.get("line").and_then(|v| v.int()).unwrap_or(0).max(0) as usize;
            let sc = start.get("character").and_then(|v| v.int()).unwrap_or(0).max(0) as usize;
            let el = end.get("line").and_then(|v| v.int()).unwrap_or(0).max(0) as usize;
            let ec = end.get("character").and_then(|v| v.int()).unwrap_or(0).max(0) as usize;
            let a = byte_at(&text, &lines, sl, sc);
            let b = byte_at(&text, &lines, el, ec);
            let mut made = String::new();
            made.push_str(&text[..a]);
            made.push_str(next);
            made.push_str(&text[b.min(text.len())..]);
            text = made;
            lines = line_starts(&text);
        }
        self.load(uri, text, out)
    }
    fn publish(&self, uri: &str, out: &mut impl Write) -> bool {
        let Some(doc) = self.docs.get(uri) else {
            let body = format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[]}}}}", diag::json_str(uri));
            return write_body(out, &body);
        };
        let mut items = Vec::new();
        for d in &doc.checked.diags {
            if doc.checked.src.file(d.span.lo) == doc.file {
                items.push(diag_json(doc, d));
            } else if d.is_error() {
                items.push(imported_diag_json(doc, d));
            }
        }
        let body = format!(
            "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[{}]}}}}",
            diag::json_str(uri),
            items.join(",")
        );
        write_body(out, &body)
    }
    fn pos_at(p: &Val) -> Option<(usize, usize)> {
        let line = p.get("line")?.int()?;
        let ch = p.get("character")?.int()?;
        if line < 0 || ch < 0 {
            return None;
        }
        Some((line as usize, ch as usize))
    }
    fn pos(params: &Val) -> Option<(usize, usize)> {
        Self::pos_at(params.get("position")?)
    }
    fn range(params: &Val) -> Option<((usize, usize), (usize, usize))> {
        let r = params.get("range")?;
        Some((Self::pos_at(r.get("start")?)?, Self::pos_at(r.get("end")?)?))
    }
    fn answer(&mut self, id: &ReqId, method: &str, params: &Val, out: &mut impl Write) -> bool {
        if self.shut {
            return write_body(out, &fail(id, -32600, "the session is closed", "सत्र बंद हो चुका है"));
        }
        if !self.ready && method != "initialize" {
            return write_body(out, &fail(id, -32002, "the editor has not started the session", "एडिटर ने सत्र शुरू नहीं किया"));
        }
        let result = match method {
            "initialize" => {
                self.ready = true;
                "{\"capabilities\":{\"textDocumentSync\":1,\"completionProvider\":{\"triggerCharacters\":[\".\"]},\"hoverProvider\":true,\"definitionProvider\":true,\"referencesProvider\":true,\"signatureHelpProvider\":{\"triggerCharacters\":[\"(\",\",\"]},\"renameProvider\":true,\"inlayHintProvider\":true,\"codeActionProvider\":true,\"documentSymbolProvider\":true,\"documentFormattingProvider\":true},\"serverInfo\":{\"name\":\"pranish\",\"version\":\"0.2.0\"}}".to_string()
            }
            "shutdown" => {
                self.shut = true;
                "null".to_string()
            }
            "textDocument/completion" => {
                let items = params
                    .get("textDocument")
                    .and_then(|d| d.get("uri"))
                    .and_then(|u| u.str())
                    .and_then(|uri| self.docs.get(uri))
                    .and_then(|doc| Self::pos(params).map(|(l, c)| complete(doc, l, c)))
                    .unwrap_or_default();
                let body = items.iter().map(comp_json).collect::<Vec<_>>().join(",");
                format!("{{\"isIncomplete\":false,\"items\":[{body}]}}")
            }
            "textDocument/hover" => {
                let text = params.get("textDocument").and_then(|d| d.get("uri")).and_then(|u| u.str()).zip(Self::pos(params)).and_then(|(uri, (l, c))| {
                    let doc = self.docs.get(uri)?;
                    hover(doc, l, c)
                });
                match text {
                    Some(t) => format!("{{\"contents\":{{\"kind\":\"plaintext\",\"value\":{}}}}}", diag::json_str(&t)),
                    None => "null".into(),
                }
            }
            "textDocument/definition" => {
                let loc = params.get("textDocument").and_then(|d| d.get("uri")).and_then(|u| u.str()).zip(Self::pos(params)).and_then(|(uri, (l, c))| {
                    let doc = self.docs.get(uri)?;
                    definition(doc, uri, l, c)
                });
                loc.unwrap_or_else(|| "null".into())
            }
            "textDocument/references" => {
                let declaration = params.get("context").and_then(|c| c.get("includeDeclaration")) != Some(&Val::Bool(false));
                let uri = params.get("textDocument").and_then(|d| d.get("uri")).and_then(|u| u.str());
                uri.zip(Self::pos(params))
                    .and_then(|(uri, (l, c))| Some(references(self.docs.get(uri)?, uri, l, c, declaration)))
                    .unwrap_or_else(|| "[]".into())
            }
            "textDocument/signatureHelp" => {
                let uri = params.get("textDocument").and_then(|d| d.get("uri")).and_then(|u| u.str());
                uri.zip(Self::pos(params))
                    .and_then(|(uri, (l, c))| signature_help(self.docs.get(uri)?, &uri_path(uri), l, c))
                    .unwrap_or_else(|| "null".into())
            }
            "textDocument/rename" => {
                let uri = match params.get("textDocument").and_then(|d| d.get("uri")).and_then(|u| u.str()) {
                    Some(u) => u,
                    None => return write_body(out, &fail(id, -32602, "the request is missing a value", "अनुरोध में एक वैल्यू कम है")),
                };
                let new_name = match params.get("newName").and_then(|n| n.str()) {
                    Some(n) => n.to_string(),
                    None => return write_body(out, &fail(id, -32602, "the request is missing a value", "अनुरोध में एक वैल्यू कम है")),
                };
                let Some((line, ch)) = Self::pos(params) else {
                    return write_body(out, &fail(id, -32602, "the request is missing a value", "अनुरोध में एक वैल्यू कम है"));
                };
                let Some(doc) = self.docs.get(uri) else {
                    return write_body(out, &fail(id, -32602, "the file is not open", "फ़ाइल खुली नहीं है"));
                };
                match rename(doc, uri, line, ch, &new_name) {
                    Ok(edit) => edit,
                    Err((en, hi)) => {
                        let (en, hi) = note_text(en, hi, &new_name);
                        return write_body(out, &fail(id, -32602, &en, &hi));
                    }
                }
            }
            "textDocument/inlayHint" => {
                let r = Self::range(params);
                params
                    .get("textDocument")
                    .and_then(|d| d.get("uri"))
                    .and_then(|u| u.str())
                    .and_then(|uri| self.docs.get(uri))
                    .map(|doc| inlay_hints(doc, r))
                    .unwrap_or_else(|| "[]".into())
            }
            "textDocument/documentSymbol" => {
                params
                    .get("textDocument")
                    .and_then(|d| d.get("uri"))
                    .and_then(|u| u.str())
                    .and_then(|uri| self.docs.get(uri).map(document_symbols))
                    .unwrap_or_else(|| "[]".into())
            }
            "textDocument/formatting" => {
                params
                    .get("textDocument")
                    .and_then(|d| d.get("uri"))
                    .and_then(|u| u.str())
                    .and_then(|uri| self.docs.get(uri).map(|doc| format_doc(doc, uri)))
                    .unwrap_or_else(|| "[]".into())
            }
            "textDocument/codeAction" => {
                let r = Self::range(params);
                params
                    .get("textDocument")
                    .and_then(|d| d.get("uri"))
                    .and_then(|u| u.str())
                    .and_then(|uri| self.docs.get(uri).map(|doc| code_actions(doc, uri, r)))
                    .unwrap_or_else(|| "[]".into())
            }
            _ => return write_body(out, &fail(id, -32601, "this request is not supported", "यह अनुरोध नहीं चलता")),
        };
        write_body(out, &ok(id, &result))
    }
    fn dispatch(&mut self, v: &Val, out: &mut impl Write) -> bool {
        let method = v.get("method").and_then(|m| m.str()).unwrap_or("");
        let params = v.get("params").cloned().unwrap_or(Val::Null);
        if method == "exit" {
            return true;
        }
        if let Some(id) = id_of(v) {
            return !self.answer(&id, method, &params, out);
        }
        if !self.ready || self.shut {
            return false;
        }
        match method {
            "textDocument/didOpen" => {
                let Some(doc) = params.get("textDocument") else { return false };
                let Some(uri) = doc.get("uri").and_then(|u| u.str()) else { return false };
                let text = doc.get("text").and_then(|t| t.str()).unwrap_or("").to_string();
                !self.load(uri, text, out)
            }
            "textDocument/didChange" => {
                let Some(uri) = params.get("textDocument").and_then(|d| d.get("uri")).and_then(|u| u.str()) else { return false };
                let uri = uri.to_string();
                !self.change(&uri, &params, out)
            }
            "textDocument/didClose" => {
                let Some(uri) = params.get("textDocument").and_then(|d| d.get("uri")).and_then(|u| u.str()) else { return false };
                let uri = uri.to_string();
                self.docs.remove(&uri);
                let body = format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[]}}}}", diag::json_str(&uri));
                !write_body(out, &body)
            }
            _ => false,
        }
    }
}

fn offset_to_lc(text: &str, lines: &[usize], off: usize) -> (usize, usize) {
    let clamped = off.min(text.len());
    let line = lines.partition_point(|&s| s <= clamped).saturating_sub(1);
    let start = lines.get(line).copied().unwrap_or(0);
    let col = text[start..clamped].encode_utf16().count();
    (line, col)
}

fn document_symbols(doc: &Doc) -> String {
    let mut items: Vec<String> = Vec::new();
    let mine = doc.base..doc.base + doc.text.len();
    for u in &doc.checked.units {
        for it in &u.items {
            let (name, kind, span) = match it {
                crate::ast::Item::Fn(f) => (f.name.name.clone(), 12, f.name.span),
                crate::ast::Item::Struct(id, ..) => (id.name.clone(), 23, id.span),
                crate::ast::Item::Enum(id, ..) => (id.name.clone(), 10, id.span),
                crate::ast::Item::Interface(id, ..) => (id.name.clone(), 11, id.span),
                crate::ast::Item::Const(id, ..) => (id.name.clone(), 14, id.span),
                crate::ast::Item::Test(nm, blk) => (nm.clone(), 12, blk.span),
                _ => continue,
            };
            if !mine.contains(&span.lo) {
                continue;
            }
            let lo = span.lo.saturating_sub(doc.base);
            let hi = span.hi.saturating_sub(doc.base).max(lo);
            let (sl, sc) = offset_to_lc(&doc.text, &doc.lines, lo);
            let (el, ec) = offset_to_lc(&doc.text, &doc.lines, hi);
            let rng = format!("{{\"start\":{{\"line\":{sl},\"character\":{sc}}},\"end\":{{\"line\":{el},\"character\":{ec}}}}}");
            items.push(format!("{{\"name\":{},\"kind\":{kind},\"range\":{rng},\"selectionRange\":{rng}}}", diag::json_str(&name)));
        }
    }
    format!("[{}]", items.join(","))
}

fn format_doc(doc: &Doc, uri: &str) -> String {
    let path = uri_path(uri);
    if !crate::fmt::parses(&path, &doc.text) {
        return "[]".into();
    }
    let formatted = crate::fmt::layout(&path, &doc.text);
    if formatted == doc.text || !crate::fmt::same(&doc.text, &formatted) {
        return "[]".into();
    }
    let (el, ec) = offset_to_lc(&doc.text, &doc.lines, doc.text.len());
    format!("[{{\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":{el},\"character\":{ec}}}}},\"newText\":{}}}]", diag::json_str(&formatted))
}

pub(crate) fn serve() -> i32 {
    let stdin = std::io::stdin();
    let mut inp = std::io::BufReader::new(stdin.lock());
    let mut out = std::io::stdout().lock();
    let mut server = Server { docs: HashMap::new(), ready: false, shut: false };
    loop {
        let Some(buf) = read_body(&mut inp) else { return if server.shut { 0 } else { 1 } };
        let Ok(text) = String::from_utf8(buf) else { continue };
        let Some(v) = parse(&text) else { continue };
        if server.dispatch(&v, &mut out) {
            return if server.shut { 0 } else { 1 };
        }
    }
}

#[cfg(test)]
mod hole_tests {
    use super::in_hole;

    #[test]
    fn completion_works_inside_a_text_hole_only() {
        let text = "print(\"a ${x.";
        assert!(in_hole(text, text.len()));
        for text in ["print(\"a x.", "print(\"${x} y.", "print(\"\\${x."] {
            assert!(!in_hole(text, text.len()), "{text}");
        }
    }
}
