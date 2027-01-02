use crate::diag::Lang;
use std::path::Path;
use std::process::Command;

fn say<'a>(lang: Lang, en: &'a str, hi: &'a str) -> &'a str {
    if lang == Lang::Hi { hi } else { en }
}

fn probe(spec: &str) -> Option<String> {
    let mut cmd = if Path::new(spec).is_file() {
        Command::new(spec)
    } else {
        let mut parts = spec.split_whitespace();
        let prog = parts.next()?;
        let mut cmd = Command::new(prog);
        cmd.args(parts);
        cmd
    };
    let out = cmd.arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = if out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stderr).into_owned()
    } else {
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_string)
}

fn find_cc() -> Option<(String, String)> {
    let (names, _) = crate::compilers();
    for name in names {
        if let Some(ver) = probe(&name) {
            return Some((name, ver));
        }
    }
    None
}

fn find_debugger() -> Option<(&'static str, String)> {
    for name in ["lldb", "gdb"] {
        if let Some(ver) = probe(name) {
            return Some((name, ver));
        }
    }
    None
}

fn self_check() -> bool {
    let path = std::env::temp_dir().join("pranish-doctor-check.pn");
    let c = crate::compile(&path.display().to_string(), "fn main() {\n  print(1 + 2)\n}\n".into(), false);
    if !c.ok() {
        return false;
    }
    let Some(info) = c.info.as_ref() else { return false };
    let code = crate::cgen::generate(&c.units, info, &c.src, false, false, None, false);
    code.contains("int main(") && code.contains("pn_print(")
}

pub fn run(lang: Lang) -> i32 {
    let ver = env!("CARGO_PKG_VERSION");
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let cc = find_cc();
    let dbg = find_debugger();
    let std_count = crate::load::STD.len();
    let headers = crate::cgen::runtime_headers();
    let check_ok = self_check();
    let ok = say(lang, "ok", "ठीक");
    let missing = say(lang, "missing", "नहीं मिला");

    println!("Pranish:    {ver}");
    println!("{:<12}{os} / {arch}", say(lang, "System:", "सिस्टम:"));
    match &cc {
        Some((name, info)) => println!("{:<12}{ok} - {name} ({info})", say(lang, "C compiler:", "C कंपाइलर:")),
        None => println!("{:<12}{missing} - {}", say(lang, "C compiler:", "C कंपाइलर:"), crate::missing_cc(lang)),
    }
    match &dbg {
        Some((name, info)) => println!("{:<12}{ok} - {name} ({info})", say(lang, "Debugger:", "डीबगर:")),
        None => println!(
            "{:<12}{missing} - {}",
            say(lang, "Debugger:", "डीबगर:"),
            say(lang, "install lldb or gdb", "lldb या gdb इंस्टॉल करें")
        ),
    }
    println!(
        "{:<12}{ok} - {std_count} {}",
        "Stdlib:",
        say(lang, "embedded modules", "अंतर्निहित मॉड्यूल")
    );
    println!(
        "{:<12}{ok} - {headers} {}",
        say(lang, "Runtime:", "रनटाइम:"),
        say(lang, "embedded headers", "अंतर्निहित हेडर")
    );
    let check_status = if check_ok { ok } else { say(lang, "failed", "विफल") };
    println!("{:<12}{check_status}", say(lang, "Self-check:", "स्व-जाँच:"));

    i32::from(cc.is_none() || !check_ok)
}
