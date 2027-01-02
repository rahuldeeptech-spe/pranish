use crate::diag::Diag;
use crate::lexer::{lex, lex_as, Tok, Token};
use crate::parser;
use crate::words;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Norm,
    Unary,
    Open,
    Close,
    Close2,
    MapOpen,
    MapClose,
}

enum Piece {
    Code { text: String, tok: Tok, role: Role },
    Note(String),
    Raw(String),
    Break { sep: bool },
}

pub fn parses(path: &str, src: &str) -> bool {
    let (types, consts) = names(path, src);
    let mut ds = Vec::new();
    let mut next = 0usize;
    let mut public = HashSet::new();
    parser::parse(src, 0, &mut next, &mut public, &(types, consts), &mut ds);
    !ds.iter().any(Diag::is_error)
}

pub fn layout(path: &str, src: &str) -> String {
    let (types, consts) = names(path, src);
    let mark = words::roman_mark(src);
    let body = mark.map_or(src, |(_, end)| src[end..].trim_start_matches(['\r', '\n']));
    let mut ds = Vec::new();
    let mut toks = lex_as(body, 0, &mut ds, mark.is_some());
    retag(&mut toks, &types, &consts);
    let role = roles(&toks);
    let text = render(split(pieces(body, &toks, &role)));
    match mark {
        Some((lo, _)) => format!("{}{}\n\n{text}", &src[..lo], words::ROMAN_MARK),
        None => text,
    }
}

pub fn same(a: &str, b: &str) -> bool {
    let roman = words::roman_mark(a).is_some() || words::roman_mark(b).is_some();
    let plain = |s: &str| if roman { words::translate(s, "en") } else { s.to_string() };
    let (a, b) = (plain(a), plain(b));
    let words = |s: &str| {
        let mut ds = Vec::new();
        lex(s, 0, &mut ds).into_iter().map(|t| match t.t {
            Tok::Str(a, b, _) => Tok::Str(a, b, 0),
            Tok::MStr(a, s) => Tok::MStr(a, s.into_iter().map(|(x, _)| (x, 0)).collect()),
            t => t,
        }).collect::<Vec<_>>()
    };
    words(&a) == words(&b)
}

pub(crate) fn names(path: &str, src: &str) -> (HashSet<String>, HashSet<String>) {
    let mut types = HashSet::new();
    let mut consts = HashSet::new();
    let mut seen = HashSet::new();
    let root = Path::new(path).parent().unwrap_or(Path::new("."));
    collect(src, root, &mut types, &mut consts, &mut seen);
    (types, consts)
}

fn collect(src: &str, root: &Path, types: &mut HashSet<String>, consts: &mut HashSet<String>, seen: &mut HashSet<PathBuf>) {
    words::declare(src, types, consts);
    for line in src.lines() {
        let mut parts = line.split_whitespace();
        if !parts.next().is_some_and(words::is_import) {
            continue;
        }
        let Some(path) = parts.next() else { continue };
        let file = root.join(words::plain(path).replace('.', "/")).with_extension("pn");
        if seen.len() < 1000 && seen.insert(file.clone()) {
            if let Ok(t) = std::fs::read_to_string(&file) {
                collect(&t, root, types, consts, seen);
            }
        }
    }
}

fn retag(toks: &mut [Token], types: &HashSet<String>, consts: &HashSet<String>) {
    for i in 0..toks.len() {
        let Tok::Name(n) = &toks[i].t else { continue };
        let typed = matches!(toks.get(i + 1).map(|t| &t.t), Some(Tok::P(":")));
        if types.contains(n) && !typed {
            toks[i].t = Tok::Type(n.clone());
        } else if consts.contains(n) {
            toks[i].t = Tok::Const(n.clone());
        }
    }
}

fn roles(toks: &[Token]) -> Vec<Role> {
    let mut out = vec![Role::Norm; toks.len()];
    let mut depth = 0i32;
    let mut braces = Vec::new();
    for i in 0..toks.len() {
        match &toks[i].t {
            Tok::P("{") => {
                let map = map_at(toks, i);
                braces.push(map);
                if map {
                    out[i] = Role::MapOpen;
                }
            }
            Tok::P("}") => {
                if braces.pop() == Some(true) {
                    out[i] = Role::MapClose;
                }
            }
            Tok::P("<") if generic_at(toks, i) => {
                out[i] = Role::Open;
                depth += 1;
            }
            Tok::P(">") if depth > 0 => {
                out[i] = Role::Close;
                depth -= 1;
            }
            Tok::P(">>") if depth >= 1 => {
                out[i] = Role::Close2;
                depth = (depth - 2).max(0);
            }
            _ => {}
        }
    }
    out
}

fn map_at(toks: &[Token], i: usize) -> bool {
    let before = (0..i).rev().find(|j| !matches!(toks[*j].t, Tok::Nl));
    before.is_some_and(|j| matches!(toks[j].t, Tok::P("=" | "(" | "," | "[" | ":") | Tok::Kw("return")))
}

fn generic_at(toks: &[Token], i: usize) -> bool {
    let Some(p) = (0..i).rev().find(|j| !matches!(toks[*j].t, Tok::Nl)) else { return false };
    match &toks[p].t {
        Tok::Type(_) => true,
        Tok::Name(_) | Tok::Const(_) => closed_angles(toks, i),
        _ => false,
    }
}

fn closed_angles(toks: &[Token], i: usize) -> bool {
    let mut depth = 1i32;
    let mut j = i + 1;
    while j < toks.len() {
        match &toks[j].t {
            Tok::Nl => {}
            Tok::Name(_) | Tok::Type(_) | Tok::Const(_) => {}
            Tok::P("<") => depth += 1,
            Tok::P(">") => {
                depth -= 1;
                if depth == 0 {
                    return true;
                }
            }
            Tok::P(">>") => {
                depth -= 2;
                if depth <= 0 {
                    return true;
                }
            }
            Tok::P(p) if matches!(*p, "[" | "]" | "," | ":" | "+" | "." | "?") => {}
            _ => return false,
        }
        j += 1;
    }
    false
}

fn pieces(src: &str, toks: &[Token], role: &[Role]) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut i = 0usize;
    for (n, t) in toks.iter().enumerate() {
        if matches!(t.t, Tok::Eof) {
            break;
        }
        let (lo, hi) = (t.span.lo, t.span.hi);
        if lo < i || hi < lo || hi > src.len() || !src.is_char_boundary(lo) || !src.is_char_boundary(hi) {
            continue;
        }
        blanks(src, i, lo, &mut out);
        i = hi;
        if matches!(t.t, Tok::Nl) {
            out.push(Piece::Break { sep: true });
            continue;
        }
        let mut r = role[n];
        if matches!(t.t, Tok::P("~")) || (matches!(t.t, Tok::P("-")) && !expr_end(&out)) {
            r = Role::Unary;
        }
        out.push(Piece::Code { text: src[lo..hi].to_string(), tok: t.t.clone(), role: r });
    }
    blanks(src, i, src.len(), &mut out);
    out
}

fn blanks(src: &str, from: usize, to: usize, out: &mut Vec<Piece>) {
    let b = src.as_bytes();
    let mut i = from;
    while i < to {
        match b[i] {
            b' ' | b'\t' | b'\r' => i += 1,
            b'\n' => {
                out.push(Piece::Break { sep: false });
                i += 1;
            }
            b'/' if i + 1 < to && b[i + 1] == b'/' => {
                let s = i;
                i += 2;
                while i < to && b[i] != b'\n' {
                    i += 1;
                }
                out.push(Piece::Note(src[s..i].to_string()));
            }
            _ => {
                let ch = src[i..].chars().next().unwrap();
                let n = ch.len_utf8();
                out.push(Piece::Raw(src[i..i + n].to_string()));
                i += n;
            }
        }
    }
}

fn expr_end(ps: &[Piece]) -> bool {
    for p in ps.iter().rev() {
        match p {
            Piece::Note(_) | Piece::Raw(_) => continue,
            Piece::Break { sep: false } => continue,
            Piece::Break { sep: true } => return false,
            Piece::Code { tok, .. } => {
                return match tok {
                    Tok::Name(_) | Tok::Type(_) | Tok::Const(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(..) | Tok::MStr(..) => true,
                    Tok::Kw("true" | "false" | "self") => true,
                    Tok::P(")" | "]" | "?") => true,
                    _ => false,
                };
            }
        }
    }
    false
}

struct Line {
    items: Vec<Piece>,
    skip: usize,
}

fn split(ps: Vec<Piece>) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut cur = Vec::new();
    let mut skip = 0usize;
    for p in ps {
        if let Piece::Break { .. } = p {
            if cur.is_empty() {
                skip += 1;
            } else {
                lines.push(Line { items: std::mem::take(&mut cur), skip });
                skip = 0;
            }
        } else {
            cur.push(p);
        }
    }
    if !cur.is_empty() {
        lines.push(Line { items: cur, skip });
    }
    lines
}

fn render(lines: Vec<Line>) -> String {
    let mut out = String::new();
    let mut open: Vec<usize> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.skip > 0 {
            out.push('\n');
        }
        let body = joined(&line.items).trim_end().to_string();
        if !body.is_empty() {
            let kept = open.len().saturating_sub(closing(&line.items));
            for _ in 0..levels(&open[..kept]) {
                out.push_str("  ");
            }
            out.push_str(&body);
        }
        out.push('\n');
        for it in &line.items {
            let d = delta(it);
            for _ in 0..d {
                open.push(at);
            }
            for _ in d..0 {
                open.pop();
            }
        }
    }
    if out.is_empty() {
        out.push('\n');
    }
    out
}

fn levels(open: &[usize]) -> usize {
    open.len() - open.windows(2).filter(|w| w[0] == w[1]).count()
}

fn closing(items: &[Piece]) -> usize {
    let mut n = 0;
    for it in items {
        let c = match it {
            Piece::Code { role: Role::Close, .. } => 1,
            Piece::Code { role: Role::Close2, .. } => 2,
            Piece::Code { tok: Tok::P(p), .. } if matches!(*p, "}" | ")" | "]") => 1,
            _ => 0,
        };
        if c == 0 {
            break;
        }
        n += c;
    }
    n
}

fn delta(p: &Piece) -> i32 {
    match p {
        Piece::Code { role: Role::Open, .. } => 1,
        Piece::Code { role: Role::Close, .. } => -1,
        Piece::Code { role: Role::Close2, .. } => -2,
        Piece::Code { tok: Tok::P(p), .. } => match *p {
            "{" | "(" | "[" => 1,
            "}" | ")" | "]" => -1,
            _ => 0,
        },
        _ => 0,
    }
}

fn joined(items: &[Piece]) -> String {
    let mut s = String::new();
    let mut prev: Option<&Piece> = None;
    for it in items {
        if let Some(p) = prev {
            if apart(p, it) {
                s.push(' ');
            }
        }
        s.push_str(piece_text(it));
        prev = Some(it);
    }
    s
}

fn piece_text(p: &Piece) -> &str {
    match p {
        Piece::Code { text, .. } => text,
        Piece::Note(t) | Piece::Raw(t) => t,
        Piece::Break { .. } => "",
    }
}

fn apart(left: &Piece, right: &Piece) -> bool {
    if matches!(left, Piece::Note(_) | Piece::Raw(_)) || matches!(right, Piece::Note(_) | Piece::Raw(_)) {
        return true;
    }
    let Piece::Code { tok: lt, role: lr, .. } = left else { return true };
    let Piece::Code { tok: rt, role: rr, .. } = right else { return true };
    if punct(lt, ".") || punct(lt, "..") || punct(rt, "..") || punct(lt, "@") {
        return false;
    }
    if punct(rt, ".") {
        return !(value(lt) || punct(lt, "(") || punct(lt, "["));
    }
    if *lr == Role::Open || *rr == Role::Open || *rr == Role::Close || *rr == Role::Close2 {
        return false;
    }
    if *lr == Role::Close || *lr == Role::Close2 {
        return !shut(rt);
    }
    if punct(lt, "(") || punct(lt, "[") {
        return false;
    }
    if punct(rt, ")") || punct(rt, "]") || punct(rt, ",") || punct(rt, ":") || punct(rt, "?") || punct(rt, ";") {
        return false;
    }
    if *lr == Role::Unary {
        return false;
    }
    if (punct(rt, "(") || punct(rt, "[")) && call(lt) {
        return false;
    }
    if punct(lt, "{") && punct(rt, "}") {
        return false;
    }
    if *lr == Role::MapOpen || *rr == Role::MapClose {
        return false;
    }
    true
}

fn shut(t: &Tok) -> bool {
    match t {
        Tok::P(p) => matches!(*p, "(" | "[" | ")" | "]" | "," | "." | "?" | ">" | ">>" | ":"),
        _ => false,
    }
}

fn value(t: &Tok) -> bool {
    matches!(t, Tok::Name(_) | Tok::Type(_) | Tok::Const(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(..) | Tok::MStr(..) | Tok::Kw("true" | "false" | "self") | Tok::P(")" | "]" | "?" | "}" | ">" | ">>"))
}

fn call(t: &Tok) -> bool {
    match t {
        Tok::Name(_) | Tok::Type(_) | Tok::Const(_) | Tok::Int(_) | Tok::P(")" | "]") => true,
        Tok::Kw("self" | "fn") => true,
        _ => false,
    }
}

fn punct(t: &Tok, p: &str) -> bool {
    matches!(t, Tok::P(q) if *q == p)
}
