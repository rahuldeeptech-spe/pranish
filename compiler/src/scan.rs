use crate::diag::Lang;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const PY: &str = "import sys\nsrc=sys.stdin.buffer.read()\ntry:\n compile(src,'<scan>','exec')\nexcept Exception as err:\n line=getattr(err,'lineno',None) or 1\n text=(getattr(err,'msg',None) or str(err)).replace('\\n',' ').replace('\\t',' ')\n sys.stdout.write('%s\\t%s\\n'%(line,text))\n sys.exit(1)\n";

struct Tmp(PathBuf);
impl Tmp {
    fn new(lang: Lang) -> Result<Tmp, String> {
        for n in 0..1000 {
            let p = std::env::temp_dir().join(format!("pranish-scan-{}-{n}", std::process::id()));
            if std::fs::create_dir(&p).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700));
                }
                return Ok(Tmp(p));
            }
        }
        Err(match lang {
            Lang::En => "cannot create a temporary folder".into(),
            Lang::Hi => "अस्थायी फ़ोल्डर नहीं बन सका".into(),
        })
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn say(lang: Lang, en: &str, hi: &str) -> String {
    match lang {
        Lang::En => en.into(),
        Lang::Hi => hi.into(),
    }
}

fn missing(prog: &str, lang: Lang) -> String {
    match lang {
        Lang::En => format!("{prog} is not installed"),
        Lang::Hi => format!("{prog} इंस्टॉल नहीं है"),
    }
}

fn find_prog(prog: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path).filter(|d| d.is_absolute()) {
        let plain = dir.join(prog);
        if plain.is_file() {
            return Some(plain);
        }
        #[cfg(windows)]
        for ext in ["exe", "bat", "cmd", "com"] {
            let with = dir.join(format!("{prog}.{ext}"));
            if with.is_file() {
                return Some(with);
            }
        }
    }
    None
}

fn quiet(cmd: &mut Command) {
    for key in ["NODE_OPTIONS", "NODE_PATH", "GOFLAGS", "PYTHONPATH", "PYTHONSTARTUP", "PYTHONHOME", "PYTHONINSPECT", "CCC_OVERRIDE_OPTIONS", "CCACHE_PREFIX", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "BASH_ENV"] {
        cmd.env_remove(key);
    }
}

fn run_at(prog: &str, args: &[&str], dir: &Path, stdin: Option<&[u8]>, env: &[(&str, &str)], lang: Lang) -> Result<Output, String> {
    let Some(bin) = find_prog(prog) else { return Err(missing(prog, lang)) };
    let mut cmd = Command::new(bin);
    cmd.args(args).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped());
    quiet(&mut cmd);
    for (k, v) in env {
        cmd.env(k, v);
    }
    if stdin.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(missing(prog, lang)),
        Err(e) => return Err(match lang {
            Lang::En => format!("cannot run {prog}: {e}"),
            Lang::Hi => format!("{prog} नहीं चल सका: {e}"),
        }),
    };
    if let Some(buf) = stdin {
        if let Some(mut pipe) = child.stdin.take() {
            let _ = pipe.write_all(buf);
        }
    }
    child.wait_with_output().map_err(|e| match lang {
        Lang::En => format!("cannot run {prog}: {e}"),
        Lang::Hi => format!("{prog} नहीं चल सका: {e}"),
    })
}

fn write_in(dir: &Path, name: &str, bytes: &[u8], lang: Lang) -> Result<(), String> {
    std::fs::write(dir.join(name), bytes).map_err(|e| match lang {
        Lang::En => format!("cannot write a temporary file: {e}"),
        Lang::Hi => format!("अस्थायी फ़ाइल नहीं लिखी जा सकी: {e}"),
    })
}

fn find_mark(line: &str, mark: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut from = 0;
    while let Some(rel) = line[from..].find(mark) {
        let i = from + rel;
        let ok = i == 0 || matches!(bytes[i - 1], b'/' | b'\\' | b' ' | b'\t');
        if ok {
            return Some(i);
        }
        from = i + mark.len();
    }
    None
}

fn num_at(s: &str) -> Option<(u32, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    Some((s[..end].parse().ok()?, &s[end..]))
}

fn line_of(line: &str, name: &str) -> Option<u32> {
    let mark = format!("{name}:");
    let i = find_mark(line, &mark)?;
    num_at(&line[i + mark.len()..]).map(|(n, _)| n)
}

fn rest_msg(after: &str) -> &str {
    let after = after.trim_start();
    let after = if let Some(cut) = after.strip_prefix(':') { cut.trim_start() } else { after };
    if let Some((col, more)) = after.split_once(':') {
        if !col.is_empty() && col.bytes().all(|b| b.is_ascii_digit()) {
            return more.trim();
        }
    }
    after
}

fn hits(text: &str, name: &str) -> Vec<(u32, String)> {
    let mark = format!("{name}:");
    let mut out = vec![];
    for line in text.lines() {
        let Some(i) = find_mark(line, &mark) else { continue };
        let Some((n, after)) = num_at(&line[i + mark.len()..]) else { continue };
        let msg = rest_msg(after);
        if !msg.is_empty() {
            out.push((n, msg.to_string()));
        }
    }
    out
}

fn first_line(text: &str, lang: Lang) -> String {
    match text.lines().map(str::trim).find(|l| !l.is_empty()) {
        Some(l) => l.chars().take(240).collect(),
        None => say(lang, "the checker found a mistake", "जाँच में एक गलती मिली"),
    }
}

fn from_err(o: &Output, lang: Lang, parse: impl Fn(&str) -> Vec<(u32, String)>) -> Vec<(u32, String)> {
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    let mut found = parse(&err);
    if found.is_empty() && !o.status.success() {
        found.push((1, first_line(&err, lang)));
    }
    found
}

fn rust_hits(text: &str) -> Vec<(u32, String)> {
    let mut out = vec![];
    let mut msg = None;
    for line in text.lines() {
        let t = line.trim();
        let head = (t.starts_with("error") || t.starts_with("warning")) && !t.contains("aborting") && !t.contains("emitted") && !t.contains("could not compile");
        if head {
            msg = Some(t.to_string());
            continue;
        }
        if t.starts_with("-->") {
            if let Some(m) = msg.take() {
                out.push((line_of(t, "input.rs").unwrap_or(1), m));
            }
        }
    }
    out
}

fn node_hits(text: &str, name: &str) -> Vec<(u32, String)> {
    let mut out = vec![];
    let mut line_no = 1u32;
    let mut saw = false;
    for line in text.lines() {
        if let Some(n) = line_of(line, name) {
            line_no = n;
            saw = true;
            continue;
        }
        let t = line.trim();
        if saw && t.contains("Error:") && !t.starts_with("at ") {
            out.push((line_no, t.to_string()));
            saw = false;
        }
    }
    out
}

fn py_hits(text: &str) -> Vec<(u32, String)> {
    text.lines().filter_map(|line| {
        let (n, msg) = line.split_once('\t')?;
        let msg = msg.trim();
        if msg.is_empty() {
            return None;
        }
        Some((n.trim().parse().unwrap_or(1), msg.to_string()))
    }).collect()
}

fn tip(kind: &str, msg: &str, lang: Lang) -> &'static str {
    let m = msg.to_ascii_lowercase();
    let hi = lang == Lang::Hi;
    if m.contains("indent") {
        return if hi { "ऊपर वाले ब्लॉक जैसा ही इंडेंट रखें।" } else { "Make the indent match the block above." };
    }
    if m.contains("unterminated") || m.contains("unclosed") || m.contains("eof") || m.contains("delimiter") {
        return if hi { "जो कोष्ठक या उद्धरण खुला है उसे बंद करें।" } else { "Close the bracket or quote that is still open." };
    }
    if m.contains("cannot find") || m.contains("not defined") || m.contains("undeclared") || m.contains("undefined") || m.contains("not found") {
        return if hi { "इस नाम की घोषणा करें या उसकी वर्तनी देखें।" } else { "Declare this name, or check its spelling." };
    }
    if m.contains("expected") {
        return if hi { "संदेश में लिखा चिह्न इसी पंक्ति पर रखें।" } else { "Put the token the message names on this line." };
    }
    match kind {
        "py" | "js" => if hi { "इस पंक्ति में कोलन, कोष्ठक या उद्धरण देखें।" } else { "Check this line for a missing colon, bracket or quote." },
        "c" => if hi { "संदेश जिस चिह्न का नाम ले उसे ठीक करें।" } else { "Fix the token the message names." },
        "go" => if hi { "संदेश जिस नाम या चिह्न को कहे उसे ठीक करें।" } else { "Fix the name or token the message names." },
        _ => if hi { "इस पंक्ति को संदेश के अनुसार ठीक करें।" } else { "Fix this line the way the message says." },
    }
}

fn finish(path: &str, found: Vec<(u32, String)>, kind: &str, lang: Lang) -> Result<i32, String> {
    if found.is_empty() {
        eprintln!("{}", say(lang, "no mistakes found", "सब ठीक है"));
        return Ok(0);
    }
    let extra = found.len().saturating_sub(30);
    for (line, msg) in found.into_iter().take(30) {
        let word = if lang == Lang::Hi { "सुझाव" } else { "tip" };
        eprintln!("{path}:{line}: {msg}");
        eprintln!("{word}: {}", tip(kind, &msg, lang));
    }
    if extra > 0 {
        eprintln!("{}", match lang {
            Lang::En => format!("... {extra} more"),
            Lang::Hi => format!("... और {extra}"),
        });
    }
    Ok(1)
}

fn pranish_file(path: &str, lang: Lang) -> Result<i32, String> {
    let (name, text) = crate::load(path);
    let parts = !crate::lexer::has_main(&text);
    let c = crate::compile(&name, text, parts);
    crate::report(&c, lang);
    if c.ok() {
        eprintln!("{}", say(lang, "no mistakes found", "सब ठीक है"));
        Ok(0)
    } else {
        Ok(1)
    }
}

fn python(bytes: &[u8], path: &str, lang: Lang) -> Result<i32, String> {
    let tmp = Tmp::new(lang)?;
    let o = run_at("python3", &["-I", "-c", PY], &tmp.0, Some(bytes), &[("PYTHONDONTWRITEBYTECODE", "1")], lang)?;
    let out = String::from_utf8_lossy(&o.stdout);
    let mut found = py_hits(&out);
    if found.is_empty() && !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let raw = if err.trim().is_empty() { out } else { err };
        found.push((1, first_line(&raw, lang)));
    }
    finish(path, found, "py", lang)
}

fn c_like(prog: &str, bytes: &[u8], path: &str, lang: Lang) -> Result<i32, String> {
    let tmp = Tmp::new(lang)?;
    let home = std::fs::canonicalize(path).ok().and_then(|p| p.parent().map(|d| d.display().to_string())).unwrap_or_else(|| ".".into());
    let leaf = if prog == "c++" { "input.cpp" } else { "input.c" };
    write_in(&tmp.0, leaf, bytes, lang)?;
    let o = run_at(prog, &["-fsyntax-only", "-Wall", "-Wextra", "-iquote", &home, leaf], &tmp.0, None, &[], lang)?;
    finish(path, from_err(&o, lang, |text| hits(text, leaf)), "c", lang)
}

fn rust(bytes: &[u8], path: &str, lang: Lang) -> Result<i32, String> {
    let tmp = Tmp::new(lang)?;
    write_in(&tmp.0, "input.rs", bytes, lang)?;
    let out = tmp.0.join("out.rmeta");
    let dest = out.display().to_string();
    let o = run_at("rustc", &["--edition", "2021", "--emit=metadata", "-o", &dest, "input.rs"], &tmp.0, None, &[], lang)?;
    finish(path, from_err(&o, lang, rust_hits), "rs", lang)
}

fn vet_runs_code(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else { return true };
    let mut group = false;
    for line in text.lines() {
        let t = match line.find("//") {
            Some(i) => line[..i].trim(),
            None => line.trim(),
        };
        if t.contains("#cgo") || t.contains("import \"C\"") || t.contains("import `C`") {
            return true;
        }
        if t.starts_with("import") && t.contains('(') {
            group = true;
        }
        if group && (t.contains("\"C\"") || t.contains("`C`")) {
            return true;
        }
        if group && t.contains(')') {
            group = false;
        }
    }
    false
}

fn go(bytes: &[u8], path: &str, lang: Lang) -> Result<i32, String> {
    let tmp = Tmp::new(lang)?;
    write_in(&tmp.0, "input.go", bytes, lang)?;
    let formatted = run_at("gofmt", &["-e", "input.go"], &tmp.0, None, &[], lang)?;
    let found = from_err(&formatted, lang, |text| hits(text, "input.go"));
    if !found.is_empty() {
        return finish(path, found, "go", lang);
    }
    if vet_runs_code(bytes) {
        eprintln!("{}", say(lang, "go vet was skipped because it could run this file", "go vet छोड़ा गया क्योंकि यह फ़ाइल चल सकती है"));
        return Ok(0);
    }
    write_in(&tmp.0, "go.mod", b"module scan\n\ngo 1.20\n", lang)?;
    let env = [("CGO_ENABLED", "0"), ("GOPROXY", "off"), ("GOSUMDB", "off"), ("GOFLAGS", ""), ("GOTOOLCHAIN", "local")];
    let vetted = run_at("go", &["vet", "-mod=readonly", "input.go"], &tmp.0, None, &env, lang)?;
    finish(path, from_err(&vetted, lang, |text| hits(text, "input.go")), "go", lang)
}

fn js(bytes: &[u8], path: &str, leaf: &str, lang: Lang) -> Result<i32, String> {
    let tmp = Tmp::new(lang)?;
    write_in(&tmp.0, leaf, bytes, lang)?;
    let o = run_at("node", &["--check", leaf], &tmp.0, None, &[], lang)?;
    let err = String::from_utf8_lossy(&o.stderr);
    let mut found = node_hits(&err, leaf);
    if found.is_empty() {
        found = hits(&err, leaf);
    }
    if found.is_empty() && !o.status.success() {
        found.push((1, first_line(&err, lang)));
    }
    finish(path, found, "js", lang)
}

pub fn run(path: &str, lang: Lang) -> Result<i32, String> {
    if path.is_empty() || path.contains('\n') || path.contains('\r') {
        return Err(say(lang, "the file name is not usable", "यह फ़ाइल नाम काम नहीं आता"));
    }
    let file = Path::new(path);
    if file.is_dir() || file.extension().is_some_and(|e| e == "pn") {
        return pranish_file(path, lang);
    }
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    let bytes = std::fs::read(file).map_err(|e| match lang {
        Lang::En => format!("cannot read `{path}`: {e}"),
        Lang::Hi => format!("`{path}` पढ़ी नहीं जा सकी: {e}"),
    })?;
    match ext {
        "py" | "pyw" => python(&bytes, path, lang),
        "c" | "h" => c_like("cc", &bytes, path, lang),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "C" => c_like("c++", &bytes, path, lang),
        "rs" => rust(&bytes, path, lang),
        "go" => go(&bytes, path, lang),
        "js" => js(&bytes, path, "input.js", lang),
        "mjs" => js(&bytes, path, "input.mjs", lang),
        "cjs" => js(&bytes, path, "input.cjs", lang),
        _ => Err(match lang {
            Lang::En => format!("no checker for `{path}`"),
            Lang::Hi => format!("`{path}` के लिए कोई जाँच नहीं"),
        }),
    }
}
