use crate::ast::*;
use crate::diag::{Diag, Lang};
use crate::lexer::Tok;
use crate::{fmt, parser, words};
use std::collections::HashSet;
use std::fmt::Write;
use std::path::Path;

pub fn render(path: &str, src: &str, lang: Lang) -> Result<String, Vec<Diag>> {
    let names = fmt::names(path, src);
    let mut ds = Vec::new();
    let mut next = 0usize;
    let mut public = HashSet::new();
    let items = parser::parse(src, 0, &mut next, &mut public, &names, &mut ds);
    if ds.iter().any(Diag::is_error) {
        return Err(ds);
    }
    let file = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path);
    let mut body = String::new();
    for item in &items {
        let Some((title, sig)) = entry(src, item, &public) else { continue };
        let _ = write!(body, "\n## {title}\n\n```pn\n{sig}\n```\n");
    }
    if body.is_empty() {
        return Ok(match lang {
            Lang::En => format!("No public items in `{file}`.\n"),
            Lang::Hi => format!("`{file}` में कोई खुला (`pub`) आइटम नहीं है।\n"),
        });
    }
    Ok(format!("# {file}\n{body}"))
}

fn entry(src: &str, item: &Item, public: &HashSet<Id>) -> Option<(String, String)> {
    match item {
        Item::Const(name, _, _, _) if public.contains(&name.id) => {
            let end = find_byte(src, name.span.hi, b'=')?;
            let kw = keyword(src, name.span.lo, "const");
            Some((name.name.clone(), format!("{kw} {}", src[name.span.lo..end].trim_end())))
        }
        Item::Alias(name, _) if public.contains(&name.id) => {
            let end = src[name.span.hi..].find('\n').map_or(src.len(), |k| name.span.hi + k);
            let kw = keyword(src, name.span.lo, "type");
            Some((name.name.clone(), format!("{kw} {}", src[name.span.lo..end].trim_end())))
        }
        Item::Struct(name, ..) | Item::Enum(name, ..) | Item::Interface(name, ..) if public.contains(&name.id) => {
            let fallback = match item {
                Item::Struct(..) => "struct",
                Item::Enum(..) => "enum",
                _ => "interface",
            };
            let close = close_brace(src, name.span.hi)?;
            let kw = keyword(src, name.span.lo, fallback);
            Some((name.name.clone(), format!("{kw} {}", src[name.span.lo..=close].trim_end())))
        }
        Item::Fn(f) if public.contains(&f.name.id) && !f.c && f.body.span.lo > f.name.span.lo => {
            let kw = keyword(src, f.name.span.lo, "fn");
            let rest = src[f.name.span.lo..f.body.span.lo].trim_end();
            match &f.owner {
                Some(owner) => {
                    let head = match f.owner_args.last().and_then(|a| find_byte(src, a.span.hi, b'>')) {
                        Some(gt) => src[owner.span.lo..=gt].trim_end(),
                        None => owner.name.as_str(),
                    };
                    Some((format!("{}.{}", owner.name, f.name.name), format!("{kw} {head}.{rest}")))
                }
                None => Some((f.name.name.clone(), format!("{kw} {rest}"))),
            }
        }
        _ => None,
    }
}

fn keyword<'a>(src: &'a str, before: usize, fallback: &'a str) -> &'a str {
    let mut end = before;
    while end > 0 {
        let ch = src[..end].chars().next_back().unwrap();
        if !ch.is_whitespace() {
            break;
        }
        end -= ch.len_utf8();
    }
    let mut start = end;
    while start > 0 {
        let ch = src[..start].chars().next_back().unwrap();
        if !(ch == '_' || ch.is_ascii_alphanumeric() || words::goes_on(ch)) {
            break;
        }
        start -= ch.len_utf8();
    }
    let w = &src[start..end];
    if matches!(words::token(w), Tok::Kw(_)) { w } else { fallback }
}

fn skip_comment(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) == Some(&b'/') && b.get(i + 1) == Some(&b'/') {
        let mut j = i + 2;
        while j < b.len() && b[j] != b'\n' {
            j += 1;
        }
        return Some(j);
    }
    None
}

fn find_byte(src: &str, from: usize, target: u8) -> Option<usize> {
    let b = src.as_bytes();
    let mut i = from;
    while i < b.len() {
        if let Some(j) = skip_comment(b, i) {
            i = j;
            continue;
        }
        if b[i] == target {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn close_brace(src: &str, from: usize) -> Option<usize> {
    let open = find_byte(src, from, b'{')?;
    let b = src.as_bytes();
    let mut i = open + 1;
    let mut depth = 1usize;
    while i < b.len() {
        if let Some(j) = skip_comment(b, i) {
            i = j;
            continue;
        }
        if b[i] == b'{' {
            depth += 1;
        } else if b[i] == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn render_html(path: &str, src: &str, _lang: Lang) -> Result<String, Vec<Diag>> {
    let names = fmt::names(path, src);
    let mut ds = Vec::new();
    let mut next = 0usize;
    let mut public = HashSet::new();
    let items = parser::parse(src, 0, &mut next, &mut public, &names, &mut ds);
    if ds.iter().any(Diag::is_error) {
        return Err(ds);
    }
    let file = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path);
    let mut nav = String::new();
    let mut sections = String::new();
    for item in &items {
        let Some((title, sig)) = entry(src, item, &public) else { continue };
        let et = html_escape(&title);
        let es = html_escape(&sig);
        let _ = write!(nav, "<li><a href=\"#{et}\">{et}</a></li>");
        let _ = write!(sections, "<section id=\"{et}\"><h2>{et}</h2><pre><code>{es}</code></pre></section>");
    }
    let ef = html_escape(file);
    Ok(format!("<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{ef} - Pranish Docs</title><style>body{{font-family:system-ui,sans-serif;background:#0d1117;color:#e6edf3;margin:0;display:flex}}nav{{width:240px;padding:20px;border-right:1px solid #30363d;background:#161b22}}nav ul{{list-style:none;padding:0}}nav a{{color:#58a6ff;text-decoration:none;display:block;padding:4px 0}}main{{flex:1;padding:28px 36px;max-width:900px}}pre{{background:#161b22;border:1px solid #30363d;border-radius:8px;padding:14px;overflow-x:auto}}code{{font-family:ui-monospace,monospace;color:#79c0ff}}</style></head><body><nav><h3>{ef}</h3><ul>{nav}</ul></nav><main><h1>{ef}</h1>{sections}</main></body></html>\n"))
}
