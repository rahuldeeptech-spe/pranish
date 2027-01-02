mod ast;
mod ast_dump;
mod brain;
mod cgen;
mod check;
mod diag;
mod doc;
mod doctor;
mod explain;
mod export;
mod fmt;
mod learn;
mod lexer;
mod lint;
mod load;
mod lsp;
mod moves;
mod package;
mod parser;
mod scan;
mod recover;
mod words;

use diag::{Diag, Lang, Source, Span};
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

const HELP: &str = "Pranish 0.2.0

  pranish new NAME            make a new project folder
  pranish run FILE [ARGS]     compile and start a program
  pranish repl                start an interactive read-eval-print session
  pranish build FILE [-o OUT] make a program file (--release for full speed)
  pranish check FILE          find mistakes without running (--json for editors)
  pranish scan FILE           check one file with that language's checker
  pranish test FILE           run every `test` block
  pranish debug FILE          stop at lines and look at values (lldb or gdb)
  pranish fmt FILE            rewrite a file in one style (--check looks only; --to en|hi|sa also writes keywords in that language)
  pranish recover FILE        bring back the file from before fmt (again to undo)
  pranish doc FILE            write Markdown documentation for public items
  pranish lint FILE           check for common style and bug patterns (--json for editors)
  pranish audit FILE          list unsafe blocks, extern \"C\" items and local packages
  pranish doctor              check your system, C compiler, debugger and stdlib
  pranish lsp                 answer an editor over stdin and stdout (--stdio too)
  pranish explain CODE        more about a message, for example E0301
  pranish lock FILE           write pranish.lock for local packages
  pranish learn [on|off|forget]  remember your common mistakes, on this computer only
  pranish brain tune FILE     time each optimisation arm (--runs N)
  pranish brain score FILE    show the cost model for each arm (--cpu arm64|x86_64|generic)
  pranish brain learn FILE    measure, record and update the cost model (only when you ask)
  pranish brain model|ledger|rollback|forget   look at, undo or erase what the brain learned
  pranish translate --to hi FILE  show the file in Hindi (hi), Sanskrit (sa) or English (en)
  pranish words               every word in the three languages (--all adds synonyms, spellings and Roman words)
  pranish dump-ast FILE       print the canonical parsed AST for a file

  --lang hi                   messages in Hindi (or set PRANISH_LANG=hi)
  --debug                     with build: a program a debugger can follow
  --emit-c                    with build: write the C code instead
  --library                   with build: a library other languages can call, with its C header
  --bare                      with build: C code for a machine with no operating system
  --freestanding              with build: freestanding C, object (.o) or binary with no OS
  --entry NAME                with build --freestanding: entry symbol (default: _start or main)
  --linker-script PATH        with build --freestanding: linker script (-T PATH)
  --target TRIPLE             with build --freestanding: x86_64-none, aarch64-none, riscv64-none
";

pub(crate) struct Checked {
    pub(crate) units: Vec<ast::Unit>,
    pub(crate) src: Source,
    pub(crate) info: Option<check::Info>,
    pub(crate) diags: Vec<Diag>,
    pub(crate) public: std::collections::HashSet<ast::Id>,
}
impl Checked {
    pub(crate) fn ok(&self) -> bool {
        !self.diags.iter().any(|d| d.is_error())
    }
}

pub(crate) fn compile(name: &str, text: String, tests: bool) -> Checked {
    let mut ds = vec![];
    let mut p = load::Loader::new(name, &mut ds);
    p.main(name, text);
    let (units, src, public) = p.done();
    let mut info = None;
    if !ds.iter().any(|d| d.is_error() && !matches!(d.code, "E0002" | "E0004" | "E0019" | "E0006" | "E0016" | "E0017" | "E0109" | "E0900")) {
        let mark = ds.len();
        let x = check::check(&units, &public, tests, &mut ds);
        if !ds[mark..].iter().any(|d| d.is_error()) {
            moves::check(units.iter().flat_map(|u| &u.items), &x, &mut ds);
        }
        info = Some(x);
    }
    let main = src.file(units[1].base);
    ds.sort_by_key(|d| (!d.is_error(), src.file(d.span.lo) != main, d.span.lo));
    ds.dedup_by(|a, b| a.code == b.code && a.span == b.span);
    let mut seen: Vec<Span> = vec![];
    ds.retain(|d| {
        let dup = d.is_error() && seen.contains(&d.span) && d.span != Span::default();
        seen.push(d.span);
        !dup
    });
    Checked { units, src, info, diags: ds, public }
}

fn die(m: &str) -> ! {
    eprintln!("{m}");
    exit(2)
}

pub(crate) fn load(p: &str) -> (String, String) {
    let mut path = PathBuf::from(p);
    if path.is_dir() {
        path = path.join("src").join("main.pn");
    }
    if path.extension().is_none_or(|e| e != "pn") {
        die(&format!("`{}` is not a .pn file", path.display()));
    }
    let b = std::fs::read(&path).unwrap_or_else(|e| die(&format!("cannot read `{}`: {e}", path.display())));
    let Ok(t) = String::from_utf8(b) else { die(&format!("`{}` is not UTF-8 text", path.display())) };
    (path.display().to_string(), t.strip_prefix('\u{feff}').map(String::from).unwrap_or(t))
}

pub(crate) fn report(c: &Checked, lang: Lang) {
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in c.diags.iter().take(30) {
        eprintln!("{}", diag::render(d, &c.src, lang, color));
    }
    if c.diags.len() > 30 {
        eprintln!("... {} more", c.diags.len() - 30);
    }
    let n = c.diags.iter().filter(|d| d.is_error()).count();
    if n > 0 {
        match lang {
            Lang::En => eprintln!("{n} error(s). `pranish explain {}` tells you more.", c.diags[0].code),
            Lang::Hi => eprintln!("{n} त्रुटि। ज़्यादा जानने के लिए: `pranish explain {}`", c.diags[0].code),
        }
        let codes: Vec<&str> = c.diags.iter().filter(|d| d.is_error()).map(|d| d.code).collect();
        if let Some(lesson) = learn::note(&codes, lang) {
            eprint!("{lesson}");
        }
    }
}

pub(crate) struct Work(PathBuf);
impl Work {
    fn new() -> Work {
        for n in 0..1000 {
            let p = std::env::temp_dir().join(format!("pranish-{}-{n}", std::process::id()));
            if std::fs::create_dir(&p).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700));
                }
                return Work(p);
            }
        }
        die("cannot create a temporary folder")
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn compilers() -> (Vec<String>, bool) {
    if let Ok(g) = std::env::var("CC") {
        let g = g.trim().to_string();
        if !g.is_empty() {
            return (vec![g], true);
        }
    }
    let list = if cfg!(windows) {
        &["gcc", "clang", "zig cc", "cc"][..]
    } else {
        &["cc", "gcc", "clang", "zig cc"][..]
    };
    (list.iter().map(|s| (*s).into()).collect(), false)
}

pub(crate) fn missing_cc(lang: Lang) -> String {
    match (lang, cfg!(windows), cfg!(target_os = "macos"), cfg!(target_os = "android")) {
        (Lang::Hi, true, _, _) => "कोई C कंपाइलर नहीं मिला। MinGW-w64 (gcc या clang) या Zig (`zig cc`) इंस्टॉल करें, या CC सेट करें।".into(),
        (Lang::En, true, _, _) => "no C compiler found. Install MinGW-w64 (gcc or clang) or Zig (`zig cc`), or set CC.".into(),
        (Lang::Hi, _, true, _) => "कोई C कंपाइलर नहीं मिला। इंस्टॉल करें: `xcode-select --install`, या CC सेट करें।".into(),
        (Lang::En, _, true, _) => "no C compiler found. Install one: `xcode-select --install`, or set CC.".into(),
        (Lang::Hi, _, _, true) => "कोई C कंपाइलर नहीं मिला। इंस्टॉल करें: `pkg install clang`, या CC सेट करें।".into(),
        (Lang::En, _, _, true) => "no C compiler found. Install one: `pkg install clang`, or set CC.".into(),
        (Lang::Hi, _, _, _) => "कोई C कंपाइलर नहीं मिला। इंस्टॉल करें: `sudo apt install gcc` (Linux), या CC सेट करें।".into(),
        (Lang::En, _, _, _) => "no C compiler found. Install one: `sudo apt install gcc` (Linux), or set CC.".into(),
    }
}

fn c_parts(units: &[ast::Unit]) -> (Vec<String>, bool) {
    let (mut parts, mut used) = (vec![], false);
    for item in units.iter().flat_map(|u| &u.items) {
        let ast::Item::Extern(uses) = item else { continue };
        used = true;
        for kind in ["source", "library"] {
            parts.extend(uses.iter().filter(|u| u.0 == kind).map(|u| u.1.clone()));
        }
    }
    parts.sort_by_key(|p| p.starts_with("-l"));
    let mut seen = std::collections::HashSet::new();
    parts.retain(|p| seen.insert(p.clone()));
    (parts, used)
}

fn debugger(work: &Path, exe: &Path) -> Result<Command, String> {
    let found = |name: &str| Command::new(name).arg("--version").output().is_ok_and(|o| o.status.success());
    if found("lldb") {
        let script = work.join("pranish_lldb.py");
        std::fs::write(&script, include_str!("../../editors/vscode/pranish_lldb.py")).map_err(|e| e.to_string())?;
        let mut cmd = Command::new("lldb");
        cmd.arg("-o").arg(format!("command script import \"{}\"", script.display())).arg("--").arg(exe);
        Ok(cmd)
    } else if found("gdb") {
        let mut cmd = Command::new("gdb");
        cmd.arg("--args").arg(exe);
        Ok(cmd)
    } else {
        Err("no debugger found: install lldb or gdb (कोई debugger नहीं मिला: lldb या gdb लगाएँ)".into())
    }
}

fn native(c_code: &str, out: &Path, level: &str, lang: Lang, (parts, foreign): &(Vec<String>, bool)) -> Result<(), String> {
    let w = Work::new();
    let c = w.0.join("program.c");
    std::fs::write(&c, c_code).map_err(|e| match lang {
        Lang::En => format!("cannot write the C code: {e}"),
        Lang::Hi => format!("C कोड लिखा नहीं जा सका: {e}"),
    })?;
    let (names, from_env) = compilers();
    let mut last_err = None;
    for cc in &names {
        let mut cmd = if Path::new(cc).is_file() {
            Command::new(cc)
        } else {
            let mut parts = cc.split_whitespace();
            let Some(prog) = parts.next() else { continue };
            let mut cmd = Command::new(prog);
            cmd.args(parts);
            cmd
        };
        cmd.args(["-std=gnu11", "-g", "-fno-strict-aliasing", "-ffp-contract=off"]);
        cmd.arg(level);
        if level == "-O0" {
            cmd.arg("-gno-column-info");
        }
        if let Ok(f) = std::env::var("PRANISH_CFLAGS") {
            cmd.args(f.split_whitespace());
        } else {
            cmd.arg("-w");
        }
        cmd.arg("-o").arg(out).arg(&c).args(parts).arg("-lm");
        if cfg!(windows) {
            cmd.args(["-lws2_32", "-lbcrypt"]);
        }
        if c_code.contains("#define PN_LIBRARY") {
            cmd.args(["-shared", "-fPIC", "-fvisibility=hidden"]);
        }
        if !cfg!(windows) && c_code.contains("#define PN_THREADS") {
            cmd.arg("-pthread");
        }
        if cfg!(target_os = "linux") && c_code.contains("pn_library") {
            cmd.arg("-ldl");
        }
        match cmd.output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                if *foreign {
                    return Err(match lang {
                        Lang::En => format!("the C compiler found a mistake. Check your `extern` functions, and that each header and library is installed:\n{err}"),
                        Lang::Hi => format!("C कंपाइलर को गलती मिली। अपने `extern` फ़ंक्शन देखें, और कि हर header और library इंस्टॉल है:\n{err}"),
                    });
                }
                return Err(match lang {
                    Lang::En => format!("the C compiler refused the generated code; this is a Pranish bug, please report it:\n{err}"),
                    Lang::Hi => format!("C कंपाइलर ने बनाया हुआ कोड अस्वीकार कर दिया; यह Pranish का बग है, कृपया रिपोर्ट करें:\n{err}"),
                });
            }
            Err(e) => last_err = Some((cc.clone(), e)),
        }
    }
    if from_env {
        if let Some((cc, e)) = last_err {
            return Err(match lang {
                Lang::En => format!("no C compiler found: cannot run `{cc}` from CC ({e})"),
                Lang::Hi => format!("कोई C कंपाइलर नहीं मिला: CC से `{cc}` नहीं चल सका ({e})"),
            });
        }
    }
    Err(missing_cc(lang))
}

fn freestanding_compilers(target: Option<&str>) -> (Vec<String>, bool) {
    if let Ok(g) = std::env::var("CC") {
        let g = g.trim().to_string();
        if !g.is_empty() {
            return (vec![g], true);
        }
    }
    let mut list: Vec<String> = vec![];
    match target {
        Some("x86_64-none") => {
            list.extend(["clang", "cc", "zig cc", "x86_64-elf-gcc", "x86_64-none-elf-gcc", "x86_64-linux-gnu-gcc", "gcc"].iter().map(|s| (*s).into()));
        }
        Some("aarch64-none") => {
            list.extend(["clang", "cc", "zig cc", "aarch64-elf-gcc", "aarch64-none-elf-gcc", "aarch64-linux-gnu-gcc", "gcc"].iter().map(|s| (*s).into()));
        }
        Some("riscv64-none") => {
            list.extend(["clang", "cc", "zig cc", "riscv64-unknown-elf-gcc", "riscv64-elf-gcc", "riscv64-none-elf-gcc", "riscv64-linux-gnu-gcc", "gcc"].iter().map(|s| (*s).into()));
        }
        _ => {
            let base = if cfg!(windows) {
                &["gcc", "clang", "zig cc", "cc"][..]
            } else {
                &["cc", "gcc", "clang", "zig cc"][..]
            };
            list.extend(base.iter().map(|s| (*s).into()));
        }
    }
    (list, false)
}

fn freestanding_native(c_code: &str, out: &Path, level: &str, lang: Lang, (parts, foreign): &(Vec<String>, bool), target: Option<&str>, linker_script: Option<&str>, entry: Option<&str>) -> Result<(), String> {
    let w = Work::new();
    let c = w.0.join("program.c");
    std::fs::write(&c, c_code).map_err(|e| match lang {
        Lang::En => format!("cannot write the C code: {e}"),
        Lang::Hi => format!("C कोड लिखा नहीं जा सका: {e}"),
    })?;
    let is_obj = out.extension().is_some_and(|e| e == "o");
    let (names, from_env) = freestanding_compilers(target);
    let mut last_err = None;
    let mut last_target_err = None;
    for cc in &names {
        let (prog, extra): (&str, Vec<&str>) = if Path::new(cc).is_file() {
            (cc.as_str(), vec![])
        } else {
            let mut ws = cc.split_whitespace();
            let Some(p) = ws.next() else { continue };
            (p, ws.collect())
        };
        let is_zig = Path::new(prog).file_name().is_some_and(|n| n == "zig");
        let is_clang = !is_zig && Command::new(prog).arg("--version").output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("clang"));
        if let Some(t) = target {
            if !from_env && !is_zig && !is_clang && prog == "gcc" {
                let host_match = (t == "x86_64-none" && cfg!(target_arch = "x86_64"))
                    || (t == "aarch64-none" && cfg!(target_arch = "aarch64"))
                    || (t == "riscv64-none" && cfg!(target_arch = "riscv64"));
                if !host_match {
                    continue;
                }
            }
        }
        let mut cmd = Command::new(prog);
        cmd.args(&extra);
        if let Some(t) = target {
            if is_zig {
                let zt = match t {
                    "x86_64-none" => "x86_64-freestanding-none",
                    "aarch64-none" => "aarch64-freestanding-none",
                    _ => "riscv64-freestanding-none",
                };
                cmd.args(["-target", zt]);
            } else if is_clang {
                let ct = match t {
                    "x86_64-none" => "x86_64-none-elf",
                    "aarch64-none" => "aarch64-none-elf",
                    _ => "riscv64-none-elf",
                };
                cmd.args(["-target", ct]);
            }
        }
        cmd.args(["-std=gnu11", "-ffreestanding", "-fno-builtin", "-nostdlib", "-fno-stack-protector", "-fno-strict-aliasing", "-ffp-contract=off"]);
        cmd.arg(level);
        if let Ok(f) = std::env::var("PRANISH_CFLAGS") {
            cmd.args(f.split_whitespace());
        } else {
            cmd.arg("-w");
        }
        cmd.arg("-fno-sanitize=all");
        if is_obj {
            cmd.arg("-c");
        } else {
            if let Some(script) = linker_script {
                cmd.arg("-T").arg(script);
            }
            if let Some(e) = entry {
                if target.is_some() || !cfg!(target_os = "macos") {
                    cmd.arg(format!("-Wl,-e,{e}"));
                } else {
                    cmd.arg(format!("-Wl,-e,_{e}"));
                }
            }
        }
        cmd.arg("-o").arg(out).arg(&c).args(parts);
        match cmd.output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).to_string();
                let target_miss = target.is_some() && !from_env && (err.contains("No available targets") || err.contains("unable to create target") || err.contains("unknown target") || err.contains("unsupported"));
                if target_miss {
                    last_target_err = Some(err);
                    continue;
                }
                if *foreign {
                    return Err(match lang {
                        Lang::En => format!("the C compiler found a mistake. Check your `extern` functions, and that each header and library is installed:\n{err}"),
                        Lang::Hi => format!("C कंपाइलर को गलती मिली। अपने `extern` फ़ंक्शन देखें, और कि हर header और library इंस्टॉल है:\n{err}"),
                    });
                }
                return Err(match lang {
                    Lang::En => format!("the C compiler refused the generated code; this is a Pranish bug, please report it:\n{err}"),
                    Lang::Hi => format!("C कंपाइलर ने बनाया हुआ कोड अस्वीकार कर दिया; यह Pranish का बग है, कृपया रिपोर्ट करें:\n{err}"),
                });
            }
            Err(e) => last_err = Some((cc.clone(), e)),
        }
    }
    if let Some(err) = last_target_err {
        return Err(err);
    }
    if from_env {
        if let Some((cc, e)) = last_err {
            return Err(match lang {
                Lang::En => format!("no C compiler found: cannot run `{cc}` from CC ({e})"),
                Lang::Hi => format!("कोई C कंपाइलर नहीं मिला: CC से `{cc}` नहीं चल सका ({e})"),
            });
        }
    }
    Err(missing_cc(lang))
}

fn repl_starts_kw(s: &str, kw: &str) -> bool {
    s.strip_prefix(kw).is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace))
}

fn repl_is_decl(s: &str) -> bool {
    let body = s
        .strip_prefix("pub")
        .and_then(|r| if r.starts_with(char::is_whitespace) { Some(r.trim_start()) } else { None })
        .unwrap_or(s);
    repl_starts_kw(body, "fn")
        || repl_starts_kw(body, "struct")
        || repl_starts_kw(body, "enum")
        || repl_starts_kw(body, "const")
        || repl_starts_kw(body, "impl")
        || repl_starts_kw(body, "type")
}

fn repl_is_binding(s: &str) -> bool {
    repl_starts_kw(s, "let") || repl_starts_kw(s, "var")
}

fn repl_is_stmt_kw(s: &str) -> bool {
    repl_starts_kw(s, "if")
        || s.starts_with("if(")
        || repl_starts_kw(s, "for")
        || repl_starts_kw(s, "while")
        || repl_starts_kw(s, "loop")
        || s.starts_with("loop{")
        || repl_starts_kw(s, "match")
        || repl_starts_kw(s, "return")
        || repl_starts_kw(s, "break")
        || repl_starts_kw(s, "continue")
        || repl_starts_kw(s, "assert")
        || repl_starts_kw(s, "unsafe")
        || s.starts_with('{')
}

fn repl_is_assignment(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => {
                let prev = if i > 0 { bytes[i - 1] } else { 0 };
                let next = bytes.get(i + 1).copied().unwrap_or(0);
                if !matches!(prev, b'=' | b'!' | b'<' | b'>') && !matches!(next, b'=' | b'>') {
                    return true;
                }
                if next == b'=' {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

fn repl_brace_delta(s: &str) -> i32 {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for b in s.bytes() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn repl_source(imports: &[String], defs: &[String], bindings: &[String], extra: Option<&str>) -> String {
    let mut out = String::new();
    for imp in imports {
        out.push_str(imp);
        out.push('\n');
    }
    for def in defs {
        out.push_str(def);
        out.push('\n');
    }
    out.push_str("fn main() {\n");
    for b in bindings {
        out.push_str("  ");
        out.push_str(b);
        out.push('\n');
    }
    if let Some(ex) = extra {
        out.push_str("  ");
        out.push_str(ex);
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn repl_compiles(work: &Work, source: &str, lang: Lang, show_err: bool) -> bool {
    let path = work.0.join("repl.pn");
    let name = path.display().to_string();
    let c = compile(&name, source.to_string(), false);
    if !c.ok() {
        if show_err {
            report(&c, lang);
        }
        return false;
    }
    true
}

fn repl_eval(work: &Work, source: &str, lang: Lang, show_err: bool) -> Option<String> {
    let path = work.0.join("repl.pn");
    let name = path.display().to_string();
    let c = compile(&name, source.to_string(), false);
    if !c.ok() {
        if show_err {
            report(&c, lang);
        }
        return None;
    }
    let info = c.info.as_ref()?;
    let code = cgen::generate(&c.units, info, &c.src, false, true, None, false);
    let exe = work.0.join(if cfg!(windows) { "repl.exe" } else { "repl_bin" });
    if let Err(e) = native(&code, &exe, "-O1", lang, &c_parts(&c.units)) {
        if show_err {
            eprintln!("{e}");
        }
        return None;
    }
    match Command::new(&exe).output() {
        Ok(out) => {
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if !out.status.success() {
                return None;
            }
            Some(String::from_utf8_lossy(&out.stdout).into_owned())
        }
        Err(e) => {
            if show_err {
                eprintln!("cannot start the program: {e}");
            }
            None
        }
    }
}

fn repl_print_new(out: &str, prev_out: &str) {
    let fresh = out.strip_prefix(prev_out).unwrap_or(out);
    if !fresh.is_empty() {
        print!("{fresh}");
        if !fresh.ends_with('\n') {
            println!();
        }
        let _ = std::io::stdout().flush();
    }
}

fn repl_step(
    work: &Work,
    input: &str,
    lang: Lang,
    interactive: bool,
    imports: &mut Vec<String>,
    defs: &mut Vec<String>,
    bindings: &mut Vec<String>,
    prev_out: &mut String,
) -> bool {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return false;
    }
    match trimmed {
        ":quit" | ":q" => return true,
        ":help" | ":h" => {
            println!("  :help, :h    show REPL commands");
            println!("  :vars        show persisted let/var bindings");
            println!("  :defs        show persisted imports and declarations");
            println!("  :reset       clear all persisted state");
            println!("  :quit, :q    exit the REPL");
            return false;
        }
        ":reset" => {
            imports.clear();
            defs.clear();
            bindings.clear();
            prev_out.clear();
            if interactive {
                println!("REPL state reset.");
            }
            return false;
        }
        ":vars" => {
            if bindings.is_empty() {
                println!("(no bindings)");
            } else {
                for b in bindings.iter() {
                    println!("{b}");
                }
            }
            return false;
        }
        ":defs" => {
            if imports.is_empty() && defs.is_empty() {
                println!("(no definitions)");
            } else {
                for i in imports.iter() {
                    println!("{i}");
                }
                for d in defs.iter() {
                    println!("{d}");
                }
            }
            return false;
        }
        _ if trimmed.starts_with(':') => {
            eprintln!("unknown REPL command `{trimmed}` (:help for commands)");
            return false;
        }
        _ => {}
    }
    if repl_starts_kw(trimmed, "import") {
        let mut next_imports = imports.clone();
        next_imports.push(trimmed.to_string());
        if repl_compiles(work, &repl_source(&next_imports, defs, bindings, None), lang, true) {
            imports.push(trimmed.to_string());
        }
    } else if repl_is_decl(trimmed) {
        let mut next_defs = defs.clone();
        next_defs.push(trimmed.to_string());
        if repl_compiles(work, &repl_source(imports, &next_defs, bindings, None), lang, true) {
            defs.push(trimmed.to_string());
        }
    } else if repl_is_binding(trimmed) || repl_is_assignment(trimmed) {
        if let Some(out) = repl_eval(work, &repl_source(imports, defs, bindings, Some(trimmed)), lang, true) {
            repl_print_new(&out, prev_out);
            *prev_out = out;
            bindings.push(trimmed.to_string());
        }
    } else if repl_is_stmt_kw(trimmed) || trimmed.contains('\n') {
        if let Some(out) = repl_eval(work, &repl_source(imports, defs, bindings, Some(trimmed)), lang, true) {
            repl_print_new(&out, prev_out);
        }
    } else {
        let printed = format!("print({trimmed})");
        if repl_compiles(work, &repl_source(imports, defs, bindings, Some(&printed)), lang, false) {
            if let Some(out) = repl_eval(work, &repl_source(imports, defs, bindings, Some(&printed)), lang, true) {
                repl_print_new(&out, prev_out);
            }
        } else if let Some(out) = repl_eval(work, &repl_source(imports, defs, bindings, Some(trimmed)), lang, true) {
            repl_print_new(&out, prev_out);
        }
    }
    false
}

fn run_repl(lang: Lang) -> i32 {
    let stdin = std::io::stdin();
    let interactive = stdin.is_terminal();
    if interactive {
        match lang {
            Lang::En => println!("Pranish 0.2.0 REPL (:help for help, :quit to quit)"),
            Lang::Hi => println!("Pranish 0.2.0 REPL (मदद के लिए :help, बाहर निकलने के लिए :quit)"),
        }
    }
    let work = Work::new();
    let mut imports: Vec<String> = vec![];
    let mut defs: Vec<String> = vec![];
    let mut bindings: Vec<String> = vec![];
    let mut prev_out = String::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    let mut reader = stdin.lock();
    let mut line = String::new();
    loop {
        if interactive {
            print!("{}", if depth > 0 { "... " } else { "pranish> " });
            let _ = std::io::stdout().flush();
        }
        line.clear();
        let Ok(n) = reader.read_line(&mut line) else {
            break;
        };
        if n == 0 {
            if !buf.trim().is_empty() {
                repl_step(&work, &buf, lang, interactive, &mut imports, &mut defs, &mut bindings, &mut prev_out);
            }
            break;
        }
        if depth == 0 && buf.is_empty() && line.trim().starts_with(':') {
            if repl_step(&work, &line, lang, interactive, &mut imports, &mut defs, &mut bindings, &mut prev_out) {
                break;
            }
            continue;
        }
        depth += repl_brace_delta(&line);
        if depth < 0 {
            depth = 0;
        }
        buf.push_str(&line);
        if depth == 0 {
            let chunk = std::mem::take(&mut buf);
            if repl_step(&work, &chunk, lang, interactive, &mut imports, &mut defs, &mut bindings, &mut prev_out) {
                break;
            }
        }
    }
    0
}

fn keeps_meaning(name: &str, text: &str, lang: Lang) {
    let taken = words::taken_in_roman(text).join("`, `");
    if !taken.is_empty() {
        die(&match lang {
            Lang::En => format!("`{name}` uses `{taken}` as a name, and that is a keyword in a Roman file. Rename it first"),
            Lang::Hi => format!("`{name}` में `{taken}` नाम है, जो Roman file में keyword है। पहले नाम बदलें"),
        });
    }
}

fn real_main() -> i32 {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut lang = if std::env::var("PRANISH_LANG").is_ok_and(|l| l.starts_with("hi")) { Lang::Hi } else { Lang::En };
    let limit = |a: &[String]| if a.first().is_some_and(|c| c == "run") { a.iter().position(|x| x.ends_with(".pn")).unwrap_or(a.len()) } else { a.len() };
    let mut opt = |name: &str, value: bool| -> Option<String> {
        let i = args[..limit(&args)].iter().position(|a| a == name)?;
        args.remove(i);
        if !value {
            return Some(String::new());
        }
        if i >= args.len() {
            die(&format!("`{name}` needs a value"));
        }
        Some(args.remove(i))
    };
    match opt("--lang", true).as_deref() {
        Some("hi") => lang = Lang::Hi,
        Some("en") => lang = Lang::En,
        Some(l) => die(&format!("unknown language `{l}`; use `en` or `hi`")),
        None => {}
    }
    let json = opt("--json", false).is_some();
    let release = opt("--release", false).is_some();
    let debug = opt("--debug", false).is_some();
    let emit_c = opt("--emit-c", false).is_some();
    let library = opt("--library", false).is_some();
    let bare = opt("--bare", false).is_some();
    let freestanding = opt("--freestanding", false).is_some();
    let entry = opt("--entry", true);
    let linker_script = opt("--linker-script", true);
    let target = opt("--target", true);
    if let Some(t) = target.as_deref() {
        if !matches!(t, "x86_64-none" | "aarch64-none" | "riscv64-none") {
            die(&match lang {
                Lang::En => format!("unknown target `{t}`; use `x86_64-none`, `aarch64-none` or `riscv64-none`"),
                Lang::Hi => format!("अनजान टारगेट `{t}`; `x86_64-none`, `aarch64-none` या `riscv64-none` लिखें"),
            });
        }
    }
    let out = opt("-o", true);
    let to = opt("--to", true);
    let look = opt("--check", false).is_some();
    let all_words = opt("--all", false).is_some();
    let _ = opt("--stdio", false);
    let html_doc = opt("--html", false).is_some();
    let stdlib_doc_dir = opt("--stdlib", true);
    let test_filter = opt("--filter", true);
    let brain_runs = opt("--runs", true);
    let brain_min_ms = opt("--min-ms", true);
    let brain_cpu = opt("--cpu", true);
    let ws_lock = opt("--workspace", false).is_some();
    let mut brain_enabled = false;
    let mut brain_file: Option<String> = None;
    let mut pgo = false;
    let mut bi = 0;
    while bi < args.len() {
        if args[bi] == "--pgo" {
            pgo = true;
            args.remove(bi);
        } else if args[bi] == "--brain" {
            brain_enabled = true;
            args.remove(bi);
            if bi < args.len() && args[bi].ends_with(".pn") {
                brain_file = Some(args.remove(bi));
            }
        } else {
            bi += 1;
        }
    }
    let cmd = args.first().cloned().unwrap_or_else(|| "help".into());
    let end = if cmd == "scan" { 1 } else { limit(&args) };
    if let Some(bad) = args[..end].iter().skip(1).find(|a| a.starts_with('-')) {
        die(&format!("unknown option `{bad}`; see `pranish help`"));
    }
    if look && cmd != "fmt" {
        die(match lang {
            Lang::En => "`--check` is only for `pranish fmt`",
            Lang::Hi => "`--check` सिर्फ़ `pranish fmt` के साथ चलता है",
        });
    }
    let file = || args.get(1).cloned().unwrap_or_else(|| die(&format!("which file? For example: pranish {cmd} hello.pn")));
    match cmd.as_str() {
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            0
        }
        "version" | "--version" | "-V" => {
            println!("pranish 0.2.0");
            0
        }
        "translate" => {
            let Some(to) = to.filter(|t| words::LANGS.contains(&t.as_str()) || t == "roman") else { die("write the language: pranish translate --to hi file.pn (en, hi, sa or roman)") };
            let name = file();
            let Ok(text) = std::fs::read_to_string(&name) else { die(&format!("cannot read `{name}`")) };
            if to == "roman" {
                keeps_meaning(&name, &text, lang);
            }
            print!("{}", words::translate(&text, &to));
            0
        }
        "dump-ast" => {
            let target_file = brain_file.clone().unwrap_or_else(file);
            let (name, text) = load(&target_file);
            let (out, ds, src) = ast_dump::dump_file(&name, text);
            for d in &ds {
                eprintln!("{}", diag::render(d, &src, lang, false));
            }
            print!("{out}");
            if ds.iter().any(|d| d.is_error()) { 1 } else { 0 }
        }
        "words" => {
            let all = all_words;
            for r in words::WORDS {
                if all {
                    let mut forms = words::spellings_of(r[0]);
                    forms.extend(words::ROMAN.iter().chain(words::ROMAN_SYNONYMS).filter(|(w, en)| *en == r[0] && *w != r[0]).map(|(w, _)| w.to_string()));
                    println!("{}", forms.join(" "));
                } else {
                    println!("{}", r.join(" "));
                }
            }
            0
        }
        "recover" => {
            let name = file();
            match recover::swap(&name) {
                Ok(true) => {
                    println!("{}", match lang {
                        Lang::En => format!("`{name}` is back to how it was. Run it again to undo"),
                        Lang::Hi => format!("`{name}` पहले जैसी हो गई। वापस करने के लिए यही command दोबारा चलाएँ"),
                    });
                    0
                }
                Ok(false) => {
                    eprintln!("{}", match lang {
                        Lang::En => format!("no earlier copy of `{name}` was kept"),
                        Lang::Hi => format!("`{name}` की कोई पुरानी copy नहीं रखी गई"),
                    });
                    1
                }
                Err(e) => die(&match lang {
                    Lang::En => format!("cannot bring back `{name}`: {e}"),
                    Lang::Hi => format!("`{name}` वापस नहीं लाई जा सकी: {e}"),
                }),
            }
        }
        "fmt" => {
            let (name, text) = load(&file());
            if let Some(style) = &to {
                if !words::LANGS.contains(&style.as_str()) && style != "roman" {
                    die("write the style: pranish fmt --to hi file.pn (en, hi, sa or roman)");
                }
                if style == "roman" {
                    keeps_meaning(&name, &text, lang);
                }
            }
            if !fmt::parses(&name, &text) {
                let parts = !lexer::has_main(&text);
                let c = compile(&name, text, parts);
                report(&c, lang);
                return if c.ok() { 0 } else { 1 };
            }
            let mut next = fmt::layout(&name, &text);
            if let Some(style) = &to {
                next = words::translate(&next, style);
            }
            if !fmt::same(&text, &next) {
                die(&match lang {
                    Lang::En => format!("`{name}` was left unchanged: formatting it would change what it says. Please report this"),
                    Lang::Hi => format!("`{name}` को नहीं बदला गया: format करने से उसका मतलब बदल जाता। कृपया यह गलती बताएँ"),
                });
            }
            if look {
                if next != text {
                    eprintln!("{}", match lang {
                        Lang::En => format!("`{name}` is not in the one style"),
                        Lang::Hi => format!("`{name}` एक शैली में नहीं है"),
                    });
                    return 1;
                }
                return 0;
            }
            if next != text {
                if let Err(e) = recover::replace(&name, &text, &next) {
                    die(&match lang {
                        Lang::En => format!("cannot write `{name}`: {e}"),
                        Lang::Hi => format!("`{name}` लिखा नहीं जा सका: {e}"),
                    });
                }
            }
            0
        }
        "doc" => {
            if let Some(dir) = &stdlib_doc_dir {
                let out_dir = Path::new(dir);
                if let Err(e) = std::fs::create_dir_all(out_dir) { die(&e.to_string()); }
                let mut names: Vec<&str> = load::STD.iter().map(|(n, _)| *n).collect();
                names.sort();
                let mut links = String::new();
                for &(mname, msrc) in load::STD {
                    let fname = format!("std.{mname}.html");
                    let rendered = doc::render_html(&format!("std.{mname}"), msrc, lang).unwrap_or_else(|_| format!("<h1>std.{mname}</h1>"));
                    if let Err(e) = std::fs::write(out_dir.join(&fname), rendered) { die(&e.to_string()); }
                }
                for mname in &names {
                    links.push_str(&format!(r#"<li data-m="std.{mname}"><a href="std.{mname}.html"><code>std.{mname}</code></a></li>"#, mname = mname));
                    links.push('\n');
                }
                let head = r#"<!doctype html><html><head><meta charset="utf-8"><title>Pranish Stdlib Docs</title><style>body{font-family:system-ui,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;background:#0b1020;color:#e5e7eb}input{width:100%;padding:.7rem;font-size:1rem;border-radius:8px;border:1px solid #334155;background:#111827;color:#f8fafc;margin:1rem 0}ul{display:grid;grid-template-columns:repeat(auto-fill,minmax(190px,1fr));gap:.6rem;list-style:none;padding:0}li a{display:block;padding:.6rem .8rem;background:#111827;border:1px solid #1f2937;border-radius:8px;color:#38bdf8;text-decoration:none}li a:hover{border-color:#38bdf8}</style></head><body>"#;
                let filter_js = r#"<input id="q" placeholder="Filter std.* modules..." oninput="for(const li of document.querySelectorAll('li'))li.style.display=li.dataset.m.includes(this.value.toLowerCase())?'':'none'">"#;
                let index = format!("{head}<h1>Pranish Standard Library ({} modules)</h1>{filter_js}<ul>{links}</ul></body></html>", names.len());
                if let Err(e) = std::fs::write(out_dir.join("index.html"), index) { die(&e.to_string()); }
                eprintln!("wrote {} stdlib HTML docs to {}", names.len(), out_dir.display());
                return 0;
            }
            let html = html_doc;
            let (name, text) = load(&file());
            match if html { doc::render_html(&name, &text, lang) } else { doc::render(&name, &text, lang) } {
                Ok(out) => {
                    print!("{out}");
                    0
                }
                Err(mut ds) => {
                    let mut src = Source::default();
                    src.add(&name, text);
                    ds.sort_by_key(|d| (!d.is_error(), d.span.lo));
                    report(&Checked { units: vec![], src, info: None, diags: ds, public: std::collections::HashSet::new() }, lang);
                    1
                }
            }
        }
        "lint" => {
            let (name, text) = load(&file());
            lint::run_lint(&name, text, lang, json)
        }
        "audit" => {
            let (name, text) = load(&file());
            lint::run_audit(&name, text, lang)
        }
        "doctor" => doctor::run(lang),
        "fetch" => {
            let main_file = args.get(1).cloned().unwrap_or_else(|| die("usage: pranish fetch <main.pn> <name> [git-url]"));
            let dep_name = args.get(2).cloned().unwrap_or_else(|| die("usage: pranish fetch <main.pn> <name> [git-url]"));
            if let Some(url) = args.get(3).cloned() {
                match package::fetch_git(&main_file, &dep_name, &url) {
                    Ok(path) => {
                        println!("fetched {} and updated {}", dep_name, path.display());
                        0
                    }
                    Err(d) => {
                        let src = Source::default();
                        report(&Checked { units: vec![], src, info: None, diags: vec![d], public: std::collections::HashSet::new() }, lang);
                        1
                    }
                }
            } else {
                let source = match package::registry_resolve(&dep_name) {
                    Ok(s) => s,
                    Err(d) => {
                        let src = Source::default();
                        report(&Checked { units: vec![], src, info: None, diags: vec![d], public: std::collections::HashSet::new() }, lang);
                        return 1;
                    }
                };
                match package::fetch_source(&main_file, &dep_name, &source) {
                    Ok(path) => {
                        println!("fetched {} and updated {}", dep_name, path.display());
                        0
                    }
                    Err(d) => {
                        let src = Source::default();
                        report(&Checked { units: vec![], src, info: None, diags: vec![d], public: std::collections::HashSet::new() }, lang);
                        1
                    }
                }
            }
        }
        "lock" => {
            if ws_lock {
                match package::workspace_members(Path::new(".")) {
                    Ok(members) => {
                        for m in members { println!("{}", m.display()); }
                        return 0;
                    }
                    Err(f) => {
                        let src = Source::default();
                        report(&Checked { units: vec![], src, info: None, diags: vec![f.diag(crate::diag::Span::default())], public: std::collections::HashSet::new() }, lang);
                        return 1;
                    }
                }
            }
            let (name, text) = load(&file());
            match if args.iter().any(|a| a == "--verify") { package::verify(&name) } else { package::write(&name) } {
                Ok(path) => {
                    println!("{}", match lang {
                        Lang::En => format!("wrote {}", path.display()),
                        Lang::Hi => format!("{} लिख दी", path.display()),
                    });
                    0
                }
                Err(d) => {
                    let mut src = Source::default();
                    src.add(&name, text);
                    report(&Checked { units: vec![], src, info: None, diags: vec![d], public: std::collections::HashSet::new() }, lang);
                    1
                }
            }
        }
        "learn" => match learn::command(args.get(1).map(|s| s.as_str()), lang) {
            Ok(text) => {
                print!("{text}");
                0
            }
            Err(e) => die(&e),
        },
        "explain" => match args.get(1).and_then(|c| explain::explain(c, lang)) {
            Some(t) => {
                print!("{t}");
                0
            }
            None => die("write a code from a message, for example: pranish explain E0301"),
        },
        "new" => {
            let name = args.get(1).cloned().unwrap_or_else(|| die("write a name, for example: pranish new hello"));
            let p = Path::new(&name);
            if p.exists() {
                die(&format!("`{name}` already exists"));
            }
            let make = || -> std::io::Result<()> {
                std::fs::create_dir_all(p.join("src"))?;
                std::fs::write(p.join("src").join("main.pn"), "fn greeting(name: str) -> str {\n  return \"Namaste, ${name}!\"\n}\n\nfn main() {\n  print(greeting(\"World\"))\n}\n\ntest \"greeting uses the name\" {\n  assert greeting(\"Asha\") == \"Namaste, Asha!\"\n}\n")
            };
            if let Err(e) = make() {
                die(&format!("cannot create `{name}`: {e}"));
            }
            println!("Created {name}/src/main.pn\nStart it with: pranish run {name}/src/main.pn");
            0
        }
        "lsp" => lsp::serve(),
        "brain" => {
            let runs = match brain_runs.as_deref() {
                Some(n) => n.parse().unwrap_or_else(|_| die("--runs needs a number")),
                None => 3usize,
            };
            let min_ms = brain_min_ms.as_deref().map(|n| n.parse().unwrap_or_else(|_| die("--min-ms needs a number")));
            match args.get(1).map(|s| s.as_str()) {
                Some("tune") => {
                    let f = args.get(2).cloned().unwrap_or_else(|| die("usage: pranish brain tune <file.pn> [--runs N]"));
                    brain::tune(&f, runs)
                }
                Some("status") => brain::status(),
                _ => brain::learn_command(&args, runs, min_ms, brain_cpu.clone()),
            }
        }
        "repl" => run_repl(lang),
        "scan" => {
            if args.len() != 2 {
                die(match lang {
                    Lang::En => "scan takes one file, for example: pranish scan hello.py",
                    Lang::Hi => "scan एक फ़ाइल लेता है, उदाहरण: pranish scan hello.py",
                });
            }
            match scan::run(&args[1], lang) {
                Ok(code) => code,
                Err(e) => die(&e),
            }
        }
        "check" | "run" | "build" | "test" | "debug" => {
            if debug && (release || cmd != "build") {
                die("`--debug` goes with `build`, without `--release`");
            }
            let level = if release { "-O3" } else if debug || cmd == "debug" { "-O0" } else { "-O1" };
            let (name, text) = load(&file());
            let tests = cmd == "test";
            let only_parts = cmd == "check" && !lexer::has_main(&text);
            let is_freestanding = freestanding || entry.is_some() || linker_script.is_some() || target.is_some();
            if library && cmd != "build" {
                die("`--library` goes with `build`");
            }
            if (bare || is_freestanding) && (cmd != "build" || library) {
                die("`--bare` and `--freestanding` go with `build`, without `--library`");
            }
            let c = compile(&name, text.clone(), tests || only_parts || library || is_freestanding);
            if json {
                println!("{}", diag::to_json(&c.diags, &c.src));
                return !c.ok() as i32;
            }
            report(&c, lang);
            if !c.ok() {
                return 1;
            }
            if cmd == "check" {
                eprintln!("{}", if lang == Lang::Hi { "सब ठीक है" } else { "no mistakes found" });
                return 0;
            }
            let stem = Path::new(&name).file_stem().unwrap().to_string_lossy().to_string();
            let info = c.info.as_ref().unwrap();
            if bare && !is_freestanding {
                let code = cgen::bare(&c.units, info, &c.src).unwrap_or_else(|missing| {
                    let list = missing.join(", ");
                    die(&match lang {
                        Lang::En => format!("`--bare` has no operating system, so this cannot be used: {list}"),
                        Lang::Hi => format!("`--bare` में ऑपरेटिंग सिस्टम नहीं है, इसलिए ये नहीं चलेंगे: {list}"),
                    })
                });
                let o = out.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(format!("{stem}.c")));
                if let Err(e) = std::fs::write(&o, code) {
                    die(&e.to_string());
                }
                eprintln!("wrote {}", o.display());
                return 0;
            }
            if is_freestanding {
                let code = cgen::freestanding(&c.units, info, &c.src, entry.as_deref()).unwrap_or_else(|missing| {
                    let list = missing.join(", ");
                    die(&match lang {
                        Lang::En => format!("`--freestanding` has no operating system, so this cannot be used: {list}"),
                        Lang::Hi => format!("`--freestanding` में ऑपरेटिंग सिस्टम नहीं है, इसलिए ये नहीं चलेंगे: {list}"),
                    })
                });
                let o = out.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(if emit_c { format!("{stem}.c") } else { stem.clone() }));
                let r = if emit_c {
                    std::fs::write(&o, code).map_err(|e| e.to_string())
                } else {
                    freestanding_native(&code, &o, level, lang, &c_parts(&c.units), target.as_deref(), linker_script.as_deref(), entry.as_deref())
                };
                if let Err(e) = r {
                    die(&e);
                }
                eprintln!("wrote {}", o.display());
                return 0;
            }
            let api = library.then(|| export::api(info, &stem));
            for line in api.iter().flat_map(|a| a.left_out(lang)) {
                eprintln!("{line}");
            }
            if api.as_ref().is_some_and(|a| a.given.is_empty()) {
                die(match lang {
                    Lang::En => "nothing to export: write `pub fn` with numbers, `bool` or `str`",
                    Lang::Hi => "बाहर देने के लिए कुछ नहीं: संख्या, `bool` या `str` वाला `pub fn` लिखें",
                });
            }
            let code = cgen::generate(&c.units, info, &c.src, tests, !emit_c, api.as_ref(), debug || cmd == "debug");
            if let Some(api) = &api {
                let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
                let start = if cfg!(windows) { "" } else { "lib" };
                let o = out.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(if emit_c { format!("{stem}.c") } else { format!("{start}{}.{ext}", api.name) }));
                let header = o.with_file_name(format!("{}.h", api.name));
                let made = if emit_c { std::fs::write(&o, code).map_err(|e| e.to_string()) } else { native(&code, &o, level, lang, &c_parts(&c.units)) };
                if let Err(e) = made.and_then(|_| std::fs::write(&header, api.header(info)).map_err(|e| e.to_string())) {
                    die(&e);
                }
                eprintln!("wrote {} and {}", o.display(), header.display());
                return 0;
            }
            if cmd == "build" {
                let o = match out {
                    Some(s) if cfg!(windows) && !emit_c && Path::new(&s).extension().is_none() => PathBuf::from(format!("{s}.exe")),
                    Some(s) => PathBuf::from(s),
                    None => PathBuf::from(if emit_c { format!("{stem}.c") } else if cfg!(windows) { format!("{stem}.exe") } else { stem }),
                };
                let r = if emit_c {
                    std::fs::write(&o, code).map_err(|e| e.to_string())
                } else if brain_enabled {
                    let state = brain::BrainState::load(&brain::brain_path());
                    let model = learn::ModelFile::load(&brain::model_path(&brain::brain_dir()));
                    let arm = brain::choose_arm(&text, &state, &model.weights, brain::Target::detect(), pgo);
                    brain::compile_arm(&code, &o, &arm, pgo, &c_parts(&c.units))
                } else {
                    native(&code, &o, level, lang, &c_parts(&c.units))
                };
                if let Err(e) = r {
                    die(&e);
                }
                eprintln!("wrote {}", o.display());
                return 0;
            }
            let w = Work::new();
            let exe = w.0.join(if cfg!(windows) { format!("{stem}.exe") } else { stem });
            if let Err(e) = native(&code, &exe, level, lang, &c_parts(&c.units)) {
                drop(w);
                die(&e);
            }
            let mut start = if cmd == "debug" { debugger(&w.0, &exe).unwrap_or_else(|e| die(&e)) } else { Command::new(&exe) };
            if let Some(f) = &test_filter { start.env("PRANISH_TEST_FILTER", f); }
            match start.args(&args[2..]).status() {
                Ok(s) => {
                    #[cfg(unix)]
                    if let Some(sig) = std::os::unix::process::ExitStatusExt::signal(&s) {
                        return 128 + sig;
                    }
                    s.code().unwrap_or(1)
                }
                Err(e) => {
                    eprintln!("cannot start the program: {e}");
                    2
                }
            }
        }
        c => {
            let g = diag::closest(c, ["run", "build", "check", "test", "debug", "fmt", "recover", "doc", "lint", "audit", "doctor", "lsp", "repl", "new", "explain", "learn", "lock", "fetch", "translate", "words", "dump-ast", "scan", "help"]);
            die(&format!("unknown command `{c}`{}", g.map(|g| format!("; did you mean `{g}`?")).unwrap_or("; see `pranish help`".into())))
        }
    }
}

fn main() {
    let stack = if cfg!(target_pointer_width = "32") { 32 << 20 } else { 512 << 20 };
    let t = std::thread::Builder::new().stack_size(stack).spawn(real_main).expect("cannot start");
    exit(t.join().unwrap_or(70))
}
