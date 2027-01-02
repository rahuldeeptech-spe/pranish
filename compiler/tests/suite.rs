use std::path::{Path, PathBuf};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Output, Stdio};

fn command(args: &[&str]) -> Command {
    let san = std::env::var("PRANISH_TEST_SANITIZE").unwrap_or("-fsanitize=undefined,address -fno-sanitize-recover=all".into());
    let flags = format!("-Wall -Wextra -Werror -Wno-unknown-warning-option -Wno-infinite-recursion -Wno-parentheses-equality -Wno-unused-label -Wno-unused-value -Wno-unused-function {san}");
    let leaks = u8::from(cfg!(target_os = "linux") && (args[0] == "run" || args.get(1).is_some_and(|a| a.contains("examples"))));
    let mut c = Command::new(env!("CARGO_BIN_EXE_pranish"));
    c.env("PRANISH_NO_BROWSER", "1").env("CI", "1");
    c.args(args).env("PRANISH_HOME", std::env::temp_dir().join("pranish-suite-home")).env("ASAN_OPTIONS", format!("handle_segv=0:detect_leaks={leaks}:detect_stack_use_after_return=0")).env("PRANISH_CFLAGS", if args[0] == "check" { "" } else { &flags });
    c
}
fn pranish(args: &[&str]) -> Output {
    let mut c = command(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    let pid = child.id() as i32;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out_thread = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut v);
        v
    });
    let err_thread = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stderr, &mut v);
        v
    });
    #[cfg(unix)]
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let started = std::time::Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if started.elapsed() > std::time::Duration::from_secs(if args[0] == "build" { 900 } else { 120 }) {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    #[cfg(unix)]
    unsafe {
        kill(-pid, 9);
    }
    let status = child.wait().unwrap();
    Output {
        status,
        stdout: out_thread.join().unwrap(),
        stderr: err_thread.join().unwrap(),
    }
}
fn files(dir: &str) -> Vec<PathBuf> {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "pn")).collect();
    v.sort();
    assert!(!v.is_empty());
    v
}
fn read(p: &Path, ext: &str) -> String {
    std::fs::read_to_string(p.with_extension(ext)).unwrap()
}
fn all(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)
}

#[test]
fn programs_print_the_right_result() {
    for p in files("tests/run") {
        let o = pranish(&["run", p.to_str().unwrap()]);
        assert!(o.status.success(), "{}: {}", p.display(), all(&o));
        assert_eq!(String::from_utf8_lossy(&o.stdout), read(&p, "out"), "{}", p.display());
    }
}
#[test]
fn the_graphics_card_computes() {
    for p in files("tests/gpu") {
        let o = pranish(&["run", p.to_str().unwrap()]);
        assert!(o.status.success(), "{}: {}", p.display(), all(&o));
        let got = String::from_utf8_lossy(&o.stdout);
        if got == "no card\n" {
            eprintln!("skipped: this computer has no graphics card that OpenCL can use");
            continue;
        }
        assert_eq!(got, read(&p, "out"), "{}", p.display());
    }
}
#[test]
fn recover_brings_back_the_file_from_before_fmt() {
    let dir = std::env::temp_dir().join(format!("pranish-recover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("r.pn");
    let messy = "fn main(){\n      let x=1\n  print( x )\n}\n";
    std::fs::write(&source, messy).unwrap();
    let file = source.to_str().unwrap();
    let _ = std::fs::remove_dir_all(dir.join("home"));
    let pranish = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_pranish")).args(args).env("PRANISH_HOME", dir.join("home")).output().unwrap()
    };
    let none = pranish(&["recover", file]);
    assert!(!none.status.success(), "{}", all(&none));
    assert!(pranish(&["fmt", file]).status.success());
    let tidy = std::fs::read_to_string(&source).unwrap();
    assert_ne!(tidy, messy);
    assert!(pranish(&["recover", file]).status.success());
    assert_eq!(std::fs::read_to_string(&source).unwrap(), messy);
    assert!(pranish(&["recover", file]).status.success());
    assert_eq!(std::fs::read_to_string(&source).unwrap(), tidy);
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn panics_are_clean() {
    for p in files("tests/panic") {
        let o = pranish(&["run", p.to_str().unwrap()]);
        let want = read(&p, "err");
        assert_eq!(o.status.code(), Some(101), "{}: {}", p.display(), all(&o));
        assert!(String::from_utf8_lossy(&o.stderr).contains(want.trim()), "{}: {}", p.display(), all(&o));
    }
}
#[test]
fn mistakes_are_found() {
    let mut bad = vec![];
    for p in files("tests/fail") {
        let o = pranish(&["check", p.to_str().unwrap()]);
        let text = String::from_utf8_lossy(&o.stderr).to_string();
        let mut got: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("error ")).map(|l| &l[..5]).collect();
        got.sort();
        let want = read(&p, "err");
        if o.status.code() != Some(1) || got != want.lines().collect::<Vec<_>>() {
            bad.push(format!("{}: wanted {:?}, got {:?}\n{text}", p.display(), want.lines().collect::<Vec<_>>(), got));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
#[test]
fn every_language_means_the_same() {
    let dir = std::env::temp_dir().join(format!("pranish-words-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for p in files("tests/run") {
        let text = std::fs::read_to_string(&p).unwrap();
        let name = p.file_stem().unwrap().to_string_lossy().to_string();
        let to = |lang: &str, from: &Path| {
            let o = pranish(&["translate", "--to", lang, from.to_str().unwrap()]);
            assert!(o.status.success(), "{name}: {}", all(&o));
            String::from_utf8(o.stdout).unwrap()
        };
        let own = if text.starts_with("bhasha roman") { "roman" } else if name == "hindi" { "hi" } else if name == "sanskrit" { "sa" } else { "en" };
        for lang in ["en", "hi", "sa"] {
            let other = dir.join(format!("{name}_{lang}.pn"));
            std::fs::write(&other, to(lang, &p)).unwrap();
            assert_eq!(to(own, &other), text, "{name} to {lang} and back");
            if own != "en" {
                let o = pranish(&["run", other.to_str().unwrap()]);
                assert_eq!(String::from_utf8_lossy(&o.stdout), read(&p, "out"), "{name} in {lang}: {}", all(&o));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn examples_work() {
    let mut all_files = files("../examples");
    all_files.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/shop/main.pn"));
    for p in all_files {
        let o = pranish(&["test", p.to_str().unwrap()]);
        assert!(o.status.success(), "{}: {}", p.display(), all(&o));
        assert!(!all(&o).contains("warning"), "{}: {}", p.display(), all(&o));
    }
}
#[test]
fn failing_tests_show_both_sides() {
    let p = std::env::temp_dir().join(format!("pranish-suite-{}.pn", std::process::id()));
    std::fs::write(&p, "test \"a\" {\n  assert 1 + 1 == 3\n}\ntest \"b\" {\n  let n = i64.parse(\"z\")?\n  print(n)\n}\ntest \"c\" {}\n").unwrap();
    let o = pranish(&["test", p.to_str().unwrap()]);
    let _ = std::fs::remove_file(&p);
    let t = all(&o);
    assert_eq!(o.status.code(), Some(1), "{t}");
    for part in ["left:  2", "right: 3", "Invalid(\"z\")", "1 passed, 2 failed"] {
        assert!(t.contains(part), "{t}");
    }
}
#[cfg(unix)]
#[test]
fn bare_refuses_what_needs_an_operating_system() {
    let dir = std::env::temp_dir().join(format!("pranish-bare-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("bad.pn");
    std::fs::write(&source, "fn main() {\n  var a: [i64] = []\n  a.push(1)\n  print(\"x\")\n}\n").unwrap();
    let o = pranish(&["build", "--bare", source.to_str().unwrap(), "-o", dir.join("bad.c").to_str().unwrap()]);
    assert!(!o.status.success() && all(&o).contains("cannot be used: [T], print"), "{}", all(&o));
    std::fs::remove_dir_all(dir).ok();
}
#[test]
fn a_kernel_boots() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let zig = root.join(".venv/lib/python3.13/site-packages/ziglang/zig");
    let qemu = Command::new("qemu-system-aarch64").arg("--version").output();
    if !zig.exists() || qemu.is_err() {
        eprintln!("skipped: needs zig in .venv and qemu-system-aarch64");
        return;
    }
    let dir = std::env::temp_dir().join(format!("pranish-kernel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let o = Command::new("sh")
        .arg(root.join("examples/kernel/build.sh"))
        .arg(&dir)
        .env("PRANISH", env!("CARGO_BIN_EXE_pranish"))
        .env("CC", format!("{} cc -target aarch64-freestanding-none", zig.display()))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", all(&o));
    let mut machine = Command::new("qemu-system-aarch64")
        .args(["-M", "virt", "-cpu", "cortex-a53", "-nographic", "-kernel"])
        .arg(dir.join("kernel.elf"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..300 {
        if machine.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    machine.kill().ok();
    let o = machine.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace('\r', ""), "Pranish kernel\nprimes below 1000: 168\nsum: 76127\nनमस्ते\n");
    std::fs::remove_dir_all(dir).ok();
}
#[test]
fn https_checks_the_certificate() {
    let dir = std::env::temp_dir().join(format!("pranish-tls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = (dir.join("cert.pem"), dir.join("key.pem"));
    let made = Command::new("openssl")
        .args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost", "-keyout"])
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .output();
    if !made.is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: needs the openssl command");
        return;
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut server = Command::new("openssl")
        .args(["s_server", "-quiet", "-www", "-accept", &port.to_string(), "-cert"])
        .arg(&cert)
        .arg("-key")
        .arg(&key)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let ask = |host: &str, trusted: bool| {
        let source = dir.join("ask.pn");
        std::fs::write(&source, format!("import std.fetch\n\nfn main() fails {{\n  let page = fetch.get(\"https://{host}:{port}/\")?\n  print(page.status)\n}}\n")).unwrap();
        let mut c = command(&["run", source.to_str().unwrap()]);
        c.env_remove("SSL_CERT_FILE");
        if trusted {
            c.env("SSL_CERT_FILE", &cert);
        }
        c.output().unwrap()
    };
    let good = ask("localhost", true);
    let unknown = ask("localhost", false);
    let other_name = ask("127.0.0.1", true);
    server.kill().ok();
    server.wait().ok();
    assert_eq!(String::from_utf8_lossy(&good.stdout), "200\n", "{}", all(&good));
    for o in [unknown, other_name] {
        assert!(!o.status.success() && all(&o).contains("certificate"), "{}", all(&o));
    }
    std::fs::remove_dir_all(dir).ok();
}
#[test]
fn another_language_can_call_a_library() {
    let dir = std::env::temp_dir().join(format!("pranish-library-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/library/mathlib.pn");
    let lib = dir.join(if cfg!(target_os = "macos") { "libmathlib.dylib" } else { "libmathlib.so" });
    let o = command(&["build", "--library", source.to_str().unwrap(), "-o", lib.to_str().unwrap()]).env("PRANISH_CFLAGS", "").output().unwrap();
    assert!(o.status.success(), "{}", all(&o));
    assert!(all(&o).contains("`parts` is not exported"), "{}", all(&o));
    std::fs::write(dir.join("use.c"), "#include <stdio.h>\n#include <string.h>\n#include \"mathlib.h\"\nint main(void) {\n  char *g = mathlib_greet(\"Ravi\");\n  printf(\"%lld %s\\n\", (long long)mathlib_add(2, 3), g);\n  mathlib_free(g);\n  printf(\"%lld %d\\n\", (long long)mathlib_third(1), mathlib_error() == NULL);\n  mathlib_third(9);\n  printf(\"%d\\n\", strstr(mathlib_error(), \"outside the list\") != NULL);\n  printf(\"%d %d\\n\", mathlib_greet(\"\\xff\") == NULL, mathlib_is_prime(97));\n  return 0;\n}\n").unwrap();
    let exe = dir.join("use");
    let cc = std::env::var("CC").unwrap_or("cc".into());
    let o = Command::new(cc).arg(dir.join("use.c")).arg("-I").arg(&dir).arg(&lib).arg("-o").arg(&exe).output().unwrap();
    assert!(o.status.success(), "{}", all(&o));
    let o = Command::new(&exe).env("LD_LIBRARY_PATH", &dir).env("DYLD_LIBRARY_PATH", &dir).output().unwrap();
    std::fs::write(dir.join("pn_task.pn"), "pub fn release() {}\n").unwrap();
    let clash = command(&["build", "--library", dir.join("pn_task.pn").to_str().unwrap(), "-o", dir.join("clash.so").to_str().unwrap()]).env("PRANISH_CFLAGS", "").output().unwrap();
    assert!(clash.status.success(), "{}", all(&clash));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "5 Namaste, Ravi! (rupees)\n20 1\n1\n1 1\n", "{}", all(&o));
}
fn ask(port: &str, request: &str) -> String {
    let mut c = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    c.write_all(request.as_bytes()).unwrap();
    let mut t = String::new();
    let _ = c.read_to_string(&mut t);
    t
}
#[test]
fn a_web_server_answers() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/serve/guests.pn");
    let mut c = command(&["run", p.to_str().unwrap()]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(c.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port = line.trim();
    assert!(!port.is_empty(), "{}", all(&c.wait_with_output().unwrap()));
    let cases = [
        ("GET / HTTP/1.1\r\n\r\n", "HTTP/1.1 200 OK", "<ul></ul>"),
        ("POST /add HTTP/1.1\r\nContent-Length: 14\r\n\r\nname=%3Cb%3E+x", "HTTP/1.1 303 See Other", "Location: /"),
        ("GET / HTTP/1.1\r\n\r\n", "HTTP/1.1 200 OK", "<li>&lt;b&gt; x</li>"),
        ("GET /find?q=%E0%A4%A8+1&z HTTP/1.1\r\n\r\n", "HTTP/1.1 200 OK", "\u{928} 1"),
        ("GET /none HTTP/1.1\r\n\r\n", "HTTP/1.1 404 Not Found", "not here"),
        ("GET /silent HTTP/1.1\r\n\r\n", "HTTP/1.1 500", ""),
        ("nonsense\r\n\r\n", "HTTP/1.1 400", ""),
        ("POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n", "HTTP/1.1 400", ""),
        ("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", "HTTP/1.1 501", ""),
        ("POST / HTTP/1.1\r\nContent-Length: 999999999\r\n\r\n", "HTTP/1.1 413", ""),
        ("GET /stop HTTP/1.1\r\n\r\n", "HTTP/1.1 200 OK", "bye"),
    ];
    for (request, start, part) in cases {
        let got = ask(port, request);
        assert!(got.starts_with(start) && got.contains(part), "{request}\n{got}");
    }
    let o = c.wait_with_output().unwrap();
    assert!(o.status.success(), "{}", all(&o));
}
fn copy_pn(from: &Path, to: &Path, cmd: &'static str, jobs: &mut Vec<(PathBuf, PathBuf, &'static str)>) {
    std::fs::create_dir_all(to).unwrap();
    let mut kids: Vec<_> = std::fs::read_dir(from).unwrap().map(|e| e.unwrap().path()).collect();
    kids.sort();
    for p in kids {
        let dest = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_pn(&p, &dest, cmd, jobs);
        } else if p.extension().is_some_and(|e| e == "pn") {
            std::fs::copy(&p, &dest).unwrap();
            jobs.push((p, dest, cmd));
        }
    }
}
struct Rm(PathBuf);
impl Drop for Rm {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn formatting_is_one_style() {
    let raw = concat!(
        "fn add(a:i64,b:i64)->i64{return a+b}\n",
        "\n",
        "\n",
        "fn main(){\n",
        "let x=1+2  \n",
        "print( x,x )\n",
        "let name:str=\"a  b\"//keep\n",
        "// टिप्पणी\n",
        "var s=0..2\n",
        "let p:Pair<i64,i64> =Pair{left:1,right:2+ -3}\n",
        "if x>0{\n",
        "print(name,p.left)\n",
        "}else{\n",
        "print(\"no\")\n",
        "\n",
        "\n",
        "}\n",
        "let ह=१\n",
        "लिखो(ह)\n",
        "}\n",
    );
    let want = concat!(
        "fn add(a: i64, b: i64) -> i64 { return a + b }\n",
        "\n",
        "fn main() {\n",
        "  let x = 1 + 2\n",
        "  print(x, x)\n",
        "  let name: str = \"a  b\" //keep\n",
        "  // टिप्पणी\n",
        "  var s = 0..2\n",
        "  let p: Pair<i64, i64> = Pair { left: 1, right: 2 + -3 }\n",
        "  if x > 0 {\n",
        "    print(name, p.left)\n",
        "  } else {\n",
        "    print(\"no\")\n",
        "\n",
        "  }\n",
        "  let ह = १\n",
        "  लिखो(ह)\n",
        "}\n",
    );
    let dir = std::env::temp_dir().join(format!("pranish-fmt-style-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("messy.pn");
    std::fs::write(&p, raw).unwrap();
    let o = pranish(&["fmt", "--check", p.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1), "{}", all(&o));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), raw);
    let o = pranish(&["fmt", p.to_str().unwrap()]);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
    let o = pranish(&["fmt", p.to_str().unwrap()]);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
    let o = pranish(&["fmt", "--check", p.to_str().unwrap()]);
    assert!(o.status.success(), "{}", all(&o));
    let broken = "fn {\n";
    let bad = dir.join("broken.pn");
    std::fs::write(&bad, broken).unwrap();
    let o = pranish(&["fmt", bad.to_str().unwrap()]);
    let t = all(&o);
    assert_eq!(o.status.code(), Some(1), "{t}");
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), broken);
    assert!(t.contains("error") || t.contains("त्रुटि"), "{t}");
}
#[test]
fn formatting_keeps_the_meaning() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("pranish-fmt-keep-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    let mut jobs = Vec::new();
    copy_pn(&root.join("tests/run"), &dir.join("run"), "run", &mut jobs);
    copy_pn(&root.join("../examples"), &dir.join("examples"), "test", &mut jobs);
    assert!(!jobs.is_empty());
    for (origin, copy, cmd) in jobs {
        let src = std::fs::read_to_string(&origin).unwrap();
        let o = pranish(&["fmt", copy.to_str().unwrap()]);
        if !o.status.success() {
            assert_eq!(std::fs::read_to_string(&copy).unwrap(), src, "{}", origin.display());
            continue;
        }
        let once = std::fs::read_to_string(&copy).unwrap();
        let again = pranish(&["fmt", copy.to_str().unwrap()]);
        assert!(again.status.success(), "{}: {}", origin.display(), all(&again));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), once, "twice {}", origin.display());
        if once == src {
            continue;
        }
        let formatted = pranish(&[cmd, copy.to_str().unwrap()]);
        let original = pranish(&[cmd, origin.to_str().unwrap()]);
        assert_eq!(original.status.code(), formatted.status.code(), "{}: {}", origin.display(), all(&formatted) + &all(&original));
        assert_eq!(original.stdout, formatted.stdout, "{}", origin.display());
    }
}
#[test]
fn it_learns_from_mistakes() {
    let dir = std::env::temp_dir().join(format!("pranish-learn-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.pn");
    std::fs::write(&bad, "fn main() {\n  let a = 1\n  a = 2\n  print(a)\n}\n").unwrap();
    let home = dir.join("home");
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_pranish")).args(args).env("PRANISH_HOME", &home).env_remove("PRANISH_LANG").output().unwrap();
        String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).into_owned()
    };
    let check = ["check", bad.to_str().unwrap()];

    run(&check);
    assert!(!home.exists(), "learning must be off until asked for");
    assert!(run(&["learn"]).contains("pranish learn on"));

    run(&["learn", "on"]);
    assert!(!run(&check).contains("times"));
    assert!(!run(&check).contains("times"));
    let third = run(&check);
    assert!(third.contains("3 times") && third.contains("Example:"), "{third}");
    run(&["check", "--json", bad.to_str().unwrap()]);
    let list = run(&["learn"]);
    assert!(list.contains("E0105") && list.contains(" 3 "), "{list}");
    let kept = std::fs::read_to_string(home.join("learned")).unwrap();
    assert!(!kept.contains("main") && !kept.contains("bad.pn"), "{kept}");

    run(&["learn", "off"]);
    run(&check);
    assert!(run(&["learn"]).contains(" 3 "));
    run(&["learn", "forget"]);
    assert!(!home.join("learned").exists());
}
#[test]
fn tests_of_imported_files_run() {
    let dir = std::env::temp_dir().join(format!("pranish-imported-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("helper.pn"), "pub fn double(n: i64) -> i64 { return n * 2 }\n\ntest \"helper doubles\" {\n  assert double(2) == 4\n}\n").unwrap();
    let main = dir.join("main.pn");
    std::fs::write(&main, "import helper\nimport std.list\n\ntest \"main uses helper\" {\n  assert helper.double(3) == 6\n}\n").unwrap();
    let o = pranish(&["test", main.to_str().unwrap()]);
    let t = all(&o);
    assert!(o.status.success() && t.contains("helper doubles") && t.contains("main uses helper") && t.contains("2 passed"), "{t}");
}
#[test]
fn a_changed_package_needs_a_new_lock() {
    let dir = std::env::temp_dir().join(format!("pranish-pkg-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    let app = dir.join("app");
    let money = dir.join("money");
    let rate = dir.join("rate");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&money).unwrap();
    std::fs::create_dir_all(&rate).unwrap();
    std::fs::write(rate.join("pranish.toml"), "[package]\nname = \"rate\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(rate.join("lib.pn"), "pub fn tax(n: i64) -> i64 { return n / 10 }\n").unwrap();
    std::fs::write(money.join("pranish.toml"), "[package]\nname = \"money\"\nversion = \"0.2.0\"\n\n[dependencies]\nrate = { path = \"../rate\" }\n").unwrap();
    std::fs::write(money.join("lib.pn"), "import rate\n\npub fn total(n: i64) -> i64 { return n + rate.tax(n) }\n").unwrap();
    std::fs::write(money.join("coins.pn"), "pub fn one() -> i64 { return 1 }\n").unwrap();
    std::fs::write(app.join("pranish.toml"), "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n\n[dependencies]\nmoney = { path = \"../money\" }\n").unwrap();
    let main = app.join("main.pn");
    std::fs::write(&main, "import money\nimport money.coins\n\nfn main() {\n  print(money.total(10))\n  print(coins.one())\n}\n").unwrap();
    let main = main.to_str().unwrap();
    let first = pranish(&["run", main]);
    assert!(first.status.success(), "{}", all(&first));
    assert_eq!(String::from_utf8_lossy(&first.stdout), "11\n1\n");
    let locked = pranish(&["lock", main]);
    assert!(locked.status.success(), "{}", all(&locked));
    let lock = std::fs::read_to_string(app.join("pranish.lock")).unwrap();
    assert!(lock.contains("name = \"money\"") && lock.contains("version = \"0.2.0\"") && lock.contains("path = \"../money\""), "{lock}");
    assert!(lock.contains("name = \"rate\"") && lock.contains("version = \"0.1.0\"") && lock.contains("path = \"../rate\""), "{lock}");
    assert!(!lock.contains("name = \"shop\""), "{lock}");
    for line in lock.lines() {
        if let Some(h) = line.strip_prefix("sha256 = \"") {
            let h = h.trim_end_matches('"');
            assert_eq!(h.len(), 64, "{lock}");
            assert!(h.chars().all(|c| c.is_ascii_hexdigit()), "{lock}");
        }
    }
    let again = pranish(&["run", main]);
    assert!(again.status.success(), "{}", all(&again));
    assert_eq!(String::from_utf8_lossy(&again.stdout), "11\n1\n");
    std::fs::write(money.join("lib.pn"), "import rate\n\npub fn total(n: i64) -> i64 { return n + rate.tax(n) + 1 }\n").unwrap();
    let out = app.join("out");
    for cmd in ["check", "run", "build", "test"] {
        let o = if cmd == "build" { pranish(&["build", main, "-o", out.to_str().unwrap()]) } else { pranish(&[cmd, main]) };
        let t = all(&o);
        assert!(!o.status.success() && t.contains("E0163") && t.contains("pranish lock"), "{cmd}: {t}");
    }
    let renewed = pranish(&["lock", main]);
    assert!(renewed.status.success(), "{}", all(&renewed));
    let fixed = pranish(&["run", main]);
    assert!(fixed.status.success(), "{}", all(&fixed));
    assert_eq!(String::from_utf8_lossy(&fixed.stdout), "12\n1\n");
    let explained = pranish(&["explain", "E0163"]);
    let text = all(&explained);
    assert!(explained.status.success() && text.contains("E0163") && text.contains("pranish lock"), "{text}");
}
#[test]
fn package_cycles_and_urls_are_refused() {
    let dir = std::env::temp_dir().join(format!("pranish-pkg-bad-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    let app = dir.join("app");
    let a = dir.join("a");
    let b = dir.join("b");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(a.join("pranish.toml"), "[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[dependencies]\nb = { path = \"../b\" }\n").unwrap();
    std::fs::write(b.join("pranish.toml"), "[package]\nname = \"b\"\nversion = \"0.1.0\"\n\n[dependencies]\na = { path = \"../a\" }\n").unwrap();
    std::fs::write(a.join("lib.pn"), "pub fn n() -> i64 { return 1 }\n").unwrap();
    std::fs::write(b.join("lib.pn"), "pub fn n() -> i64 { return 2 }\n").unwrap();
    std::fs::write(app.join("pranish.toml"), "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n\n[dependencies]\na = { path = \"../a\" }\n").unwrap();
    let main = app.join("main.pn");
    std::fs::write(&main, "import a\n\nfn main() {\n  print(a.n())\n}\n").unwrap();
    let cycle = pranish(&["check", main.to_str().unwrap()]);
    let cycle_text = all(&cycle);
    assert!(!cycle.status.success() && cycle_text.contains("E0162"), "{cycle_text}");
    std::fs::write(app.join("pranish.toml"), "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n\n[dependencies]\na = { path = \"https://example.com/a\" }\n").unwrap();
    let url = pranish(&["check", main.to_str().unwrap()]);
    let url_text = all(&url);
    assert!(!url.status.success() && url_text.contains("E0161") && !url_text.contains("E0162"), "{url_text}");
}
fn framed(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}
#[test]
fn an_editor_gets_answers() {
    let text = "struct Point { x: i64 }\\n\\nfn twice(n: i64) -> i64 {\\n  return n * 2\\n}\\n\\nfn main() {\\n  let p = Point { x: 1 }\\n  print(twice(p.x))\\n}\\n";
    let at = |id: u32, method: &str, line: u32, character: u32| {
        format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/{method}\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///tmp/pranish-suite/a.pn\"}},\"position\":{{\"line\":{line},\"character\":{character}}}}}}}")
    };
    let messages = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"capabilities\":{}}}".to_string(),
        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///tmp/pranish-suite/a.pn\",\"languageId\":\"pranish\",\"version\":1,\"text\":\"{text}\"}}}}}}"),
        at(2, "hover", 8, 9),
        at(3, "definition", 8, 9),
        at(4, "completion", 8, 16),
        at(6, "documentSymbol", 0, 0),
        "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"shutdown\"}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string(),
    ];
    let mut c = command(&["lsp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let input: String = messages.iter().map(|m| framed(m)).collect();
    c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    let got = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{got}");
    for part in ["\"diagnostics\":[]", "fn twice(n: i64) -> i64", "\"start\":{\"line\":2,\"character\":3}", "\"label\":\"x\"", "\"name\":\"Point\"", "\"name\":\"twice\"", "\"name\":\"main\""] {
        assert!(got.contains(part), "{part} missing in {got}");
    }
    assert!(!got.contains("\"name\":\"RawHtml\""), "{got}");
}
fn renamed(text: &str, line: usize, character: usize) -> String {
    let uri = "file:///tmp/pranish-suite/r%20😀%😀.pn";
    let source = text.replace('\n', "\\n").replace('"', "\\\"");
    let messages = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"capabilities\":{}}}".to_string(),
        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\",\"languageId\":\"pranish\",\"version\":1,\"text\":\"{source}\"}}}}}}"),
        format!("{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/rename\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\"}},\"position\":{{\"line\":{line},\"character\":{character}}},\"newName\":\"Zed\"}}}}"),
        "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string(),
    ];
    let mut c = command(&["lsp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let input: String = messages.iter().map(|m| framed(m)).collect();
    c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let got = String::from_utf8_lossy(&c.wait_with_output().unwrap().stdout).into_owned();
    got[got.find("\"id\":2").expect(&got)..].to_string()
}
fn scan_at(dir: &Path, path_env: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pranish")).args(args).current_dir(dir).env("PATH", path_env).env_remove("PRANISH_LANG").output().unwrap()
}
#[test]
fn scan_says_when_a_tool_is_missing() {
    let dir = std::env::temp_dir().join(format!("pranish-scan-miss-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    let bins = dir.join("bin");
    std::fs::create_dir_all(&bins).unwrap();
    let cases = [("bad.py", "python3"), ("bad.c", "cc"), ("bad.cpp", "c++"), ("bad.rs", "rustc"), ("bad.go", "gofmt"), ("bad.js", "node")];
    for (name, tool) in cases {
        std::fs::write(dir.join(name), "???\n").unwrap();
        let en = scan_at(&dir, &bins, &["scan", name]);
        let text = all(&en);
        assert_eq!(en.status.code(), Some(2), "{name}: {text}");
        assert!(text.contains(&format!("{tool} is not installed")), "{name}: {text}");
        assert!(!text.contains("unknown option"), "{name}: {text}");
        let hi = scan_at(&dir, &bins, &["--lang", "hi", "scan", name]);
        let text = all(&hi);
        assert_eq!(hi.status.code(), Some(2), "{name}: {text}");
        assert!(text.contains(&format!("{tool} इंस्टॉल नहीं है")), "{name}: {text}");
    }
    std::fs::write(dir.join("-bad.py"), "???\n").unwrap();
    let dashed = all(&scan_at(&dir, &bins, &["scan", "-bad.py"]));
    assert!(dashed.contains("python3 is not installed"), "{dashed}");
    assert!(!dashed.contains("unknown option"), "{dashed}");
}
#[test]
fn scan_checks_a_pranish_file() {
    let dir = std::env::temp_dir().join(format!("pranish-scan-pn-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_pranish")).args(args).current_dir(&dir).env_remove("PRANISH_LANG").output().unwrap();
        (o.status.code(), all(&o))
    };
    std::fs::write(dir.join("bad.pn"), "fn {\n").unwrap();
    let (code, text) = run(&["scan", "bad.pn"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error"), "{text}");
    std::fs::write(dir.join("ok.pn"), "fn main() {\n  print(1)\n}\n").unwrap();
    let (code, text) = run(&["scan", "ok.pn"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("no mistakes found"), "{text}");
    let (code, text) = run(&["--lang", "hi", "scan", "ok.pn"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("सब ठीक है"), "{text}");
    std::fs::write(dir.join("notes.txt"), "hello\n").unwrap();
    let (code, text) = run(&["scan", "notes.txt"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("no checker"), "{text}");
    let (code, text) = run(&["--lang", "hi", "scan", "notes.txt"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("कोई जाँच नहीं"), "{text}");
    let (_, help) = run(&["help"]);
    assert!(help.contains("pranish scan FILE"), "{help}");
    let (_, guess) = run(&["scn"]);
    assert!(guess.contains("scan"), "{guess}");
}
#[test]
fn a_rename_keeps_the_meaning() {
    let text = "struct Point { x: i64 }\nenum Shape { Dot, Line(i64) }\nimpl Point {\n  fn get(self) -> i64 {\n    return self.x\n  }\n}\nfn main() {\n  let s = Shape.Line(Point { x: 1 }.get())\n  match s {\n    .Dot => print(\"none\")\n    .Line(n) => print(n)\n  }\n}\n";
    for (line, character, places) in [(0, 8, 3), (1, 14, 2), (1, 19, 3)] {
        let got = renamed(text, line, character);
        assert_eq!(got.matches("\"newText\":\"Zed\"").count(), places, "line {line} character {character}: {got}");
    }
    let taken = "fn main() {\n  let a = 1\n  let Zed = 2\n  print(a, Zed)\n}\n";
    assert!(renamed(taken, 1, 6).contains("\"error\""));
}
#[test]
fn a_rename_of_a_public_name_is_refused() {
    let text = "pub struct Point { pub x: i64 }\nimpl Point {\n  pub fn get(self) -> i64 {\n    return self.x\n  }\n}\npub fn helper(a: i64) -> i64 {\n  return a\n}\nstruct Own { y: i64 }\nfn main() {\n  print(helper(Point { x: 1 }.get()))\n  print(Own { y: 2 }.y)\n}\n";
    for (line, character) in [(0, 11), (0, 22), (2, 9), (6, 7)] {
        let got = renamed(text, line, character);
        assert!(got.contains("\"error\""), "line {line} character {character}: {got}");
    }
    for (line, character) in [(9, 7)] {
        let got = renamed(text, line, character);
        assert_eq!(got.matches("\"newText\":\"Zed\"").count(), 2, "line {line} character {character}: {got}");
    }
}
fn asked(text: &str, method: &str, line: usize, character: usize, extra: &str) -> String {
    let uri = "file:///tmp/pranish-suite/q.pn";
    let source = text.replace('\n', "\\n").replace('"', "\\\"");
    let messages = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"capabilities\":{}}}".to_string(),
        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\",\"languageId\":\"pranish\",\"version\":1,\"text\":\"{source}\"}}}}}}"),
        format!("{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/{method}\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\"}},\"position\":{{\"line\":{line},\"character\":{character}}}{extra}}}}}"),
        "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string(),
    ];
    let mut c = command(&["lsp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let input: String = messages.iter().map(|m| framed(m)).collect();
    c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let got = String::from_utf8_lossy(&c.wait_with_output().unwrap().stdout).into_owned();
    got[got.find("\"id\":2").expect(&got)..].to_string()
}
#[test]
fn an_editor_finds_every_use() {
    let text = "fn twice(n: i64) -> i64 {\n  return n * 2\n}\nfn main() {\n  print(twice(1), twice(2))\n}\n";
    let all = asked(text, "references", 0, 4, ",\"context\":{\"includeDeclaration\":true}");
    assert_eq!(all.matches("\"uri\"").count(), 3, "{all}");
    let uses = asked(text, "references", 0, 4, ",\"context\":{\"includeDeclaration\":false}");
    assert_eq!(uses.matches("\"uri\"").count(), 2, "{uses}");
    let local = asked(text, "references", 1, 9, "");
    assert_eq!(local.matches("\"uri\"").count(), 2, "{local}");
}
#[test]
fn an_editor_shows_the_signature_while_typing() {
    let head = "struct Box { n: i64 }\nimpl Box {\n  fn add(self, by: i64, label: str) -> i64 {\n    return self.n + by\n  }\n}\nfn join(a: str, b: i64) -> str {\n  return a\n}\nfn main() {\n  let b = Box { n: 1 }\n";
    for (line, active, label) in [
        ("  print(join(", 0, "fn join(a: str, b: i64) -> str"),
        ("  print(join(\"x,(\", ", 1, "fn join(a: str, b: i64) -> str"),
        ("  print(b.add(1, ", 1, "fn Box.add(self, by: i64, label: str) -> i64"),
        ("  print(join(join(\"a\", 1), ", 1, "fn join(a: str, b: i64) -> str"),
    ] {
        let text = format!("{head}{line}\n}}\n");
        let got = asked(&text, "signatureHelp", 11, line.len(), "");
        assert!(got.contains(label), "{line}: {got}");
        assert!(got.contains(&format!("\"activeParameter\":{active}")), "{line}: {got}");
    }
    let none = asked(&format!("{head}  let x = 1\n}}\n"), "signatureHelp", 11, 11, "");
    assert!(none.contains("\"result\":null"), "{none}");
}
#[test]
fn an_editor_offers_the_suggested_name() {
    let text = "fn main() {\n  var count = 1\n  print(cout)\n}\n";
    let range = ",\"range\":{\"start\":{\"line\":2,\"character\":8},\"end\":{\"line\":2,\"character\":12}},\"context\":{\"diagnostics\":[]}";
    let got = asked(text, "codeAction", 2, 8, range);
    assert!(got.contains("did you mean `count`?") && got.contains("\"newText\":\"count\""), "{got}");
    let clean = asked("fn main() {\n  print(1)\n}\n", "codeAction", 1, 2, range);
    assert!(clean.contains("\"result\":[]"), "{clean}");
}
#[test]
fn docs_list_public_items() {
    let dir = std::env::temp_dir().join(format!("pranish-doc-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let api = dir.join("api.pn");
    std::fs::write(&api, concat!(
        "struct Hidden { x: i64 }\n",
        "pub struct Box<T: Ord + Clone> {\n",
        "  pub value: T\n",
        "  label: str\n",
        "}\n",
        "pub enum Outcome<T, E> {\n",
        "  Ok(T)\n",
        "  Err(E)\n",
        "}\n",
        "fn secret() {}\n",
        "pub fn combine<A: Ord, B>(a: A, b: B) -> A fails IoError | ParseError {\n",
        "  return a\n",
        "}\n",
        "impl Box<T> {\n",
        "  pub fn make(take value: T, label: str) -> Box<T> {\n",
        "    return Box { value: value, label: label }\n",
        "  }\n",
        "  fn helper(self) {}\n",
        "  pub fn peek(self) -> T {\n",
        "    return self.value.clone()\n",
        "  }\n",
        "}\n",
    )).unwrap();
    let o = pranish(&["doc", api.to_str().unwrap()]);
    assert!(o.status.success(), "{}", all(&o));
    let md = String::from_utf8(o.stdout).unwrap();
    let parts = [
        "## Box",
        "```pn\nstruct Box<T: Ord + Clone> {\n  pub value: T\n  label: str\n}\n```",
        "## Outcome",
        "```pn\nenum Outcome<T, E> {\n  Ok(T)\n  Err(E)\n}\n```",
        "## combine",
        "```pn\nfn combine<A: Ord, B>(a: A, b: B) -> A fails IoError | ParseError\n```",
        "## Box.make",
        "```pn\nfn Box<T>.make(take value: T, label: str) -> Box<T>\n```",
        "## Box.peek",
        "```pn\nfn Box<T>.peek(self) -> T\n```",
    ];
    let mut prev = 0;
    for part in parts {
        let at = md[prev..].find(part).unwrap_or_else(|| panic!("missing {part} in:\n{md}"));
        prev += at + part.len();
    }
    for hidden in ["Hidden", "secret", "helper"] {
        assert!(!md.contains(hidden), "unexpected {hidden} in:\n{md}");
    }

    let plain = dir.join("plain.pn");
    std::fs::write(&plain, "fn main() {\n  print(1)\n}\n").unwrap();
    let en = pranish(&["doc", plain.to_str().unwrap()]);
    assert!(en.status.success(), "{}", all(&en));
    assert!(String::from_utf8_lossy(&en.stdout).contains("No public items"));
    let hi = pranish(&["doc", "--lang", "hi", plain.to_str().unwrap()]);
    assert!(hi.status.success(), "{}", all(&hi));
    assert!(String::from_utf8_lossy(&hi.stdout).contains("खुला"));

    let bad = dir.join("bad.pn");
    std::fs::write(&bad, "fn {\n").unwrap();
    let err = pranish(&["doc", bad.to_str().unwrap()]);
    assert_eq!(err.status.code(), Some(1), "{}", all(&err));
}

fn kill_tree(root: u32) {
    let Ok(ps) = Command::new("ps").args(["-axo", "pid=,ppid="]).output() else { return };
    let table: Vec<(u32, u32)> = String::from_utf8_lossy(&ps.stdout)
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace().map(|w| w.parse().ok());
            Some((words.next()??, words.next()??))
        })
        .collect();
    let mut tree = vec![root];
    let mut at = 0;
    while at < tree.len() {
        let parent = tree[at];
        tree.extend(table.iter().filter(|p| p.1 == parent).map(|p| p.0));
        at += 1;
    }
    let _ = Command::new("kill").arg("-9").args(tree.iter().map(u32::to_string)).output();
}

fn within(command: &mut Command, dir: &std::path::Path, limit: std::time::Duration) -> Option<(String, String)> {
    let (out, err) = (dir.join("out.txt"), dir.join("err.txt"));
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::fs::File::create(&out).unwrap())
        .stderr(std::fs::File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > limit {
            kill_tree(child.id());
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let read = |path| String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
    Some((read(out), read(err)))
}

#[cfg(unix)]
#[test]
fn a_stuck_command_is_stopped_with_its_children() {
    let dir = std::env::temp_dir().join(format!("pranish-stuck-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let mut stuck = Command::new("sh");
    stuck.args(["-c", "sleep 60 & echo $! > child; wait"]).current_dir(&dir);
    assert!(within(&mut stuck, &dir, std::time::Duration::from_secs(2)).is_none());
    let child = std::fs::read_to_string(dir.join("child")).unwrap();
    let alive = || Command::new("kill").args(["-0", child.trim()]).output().unwrap().status.success();
    for _ in 0..50 {
        if !alive() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the child {child} is still running");
}

#[test]
fn a_debug_build_stops_at_a_line() {
    if Command::new("lldb").arg("--version").output().is_err() {
        eprintln!("skipped: lldb is needed");
        return;
    }
    let dir = std::env::temp_dir().join(format!("pranish-debug-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("steps.pn");
    std::fs::write(&source, "fn main() {\n  let word = \"halt\"\n  print(word)\n}\n").unwrap();
    let program = dir.join("steps");
    let built = Command::new(env!("CARGO_BIN_EXE_pranish")).args(["build", "--debug"]).arg(&source).arg("-o").arg(&program).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let mut lldb = Command::new("lldb");
    lldb.args(["--batch", "-o", "breakpoint set --file steps.pn --line 3", "-o", "run", "-o", "frame variable"]).arg(&program);
    let (said, errors) = within(&mut lldb, &dir, std::time::Duration::from_secs(120))
        .expect("lldb did not finish in 120 s. On a Mac it may be waiting at the password window for Developer Tools Access: answer it, or run `sudo DevToolsSecurity -enable` once");
    assert!(said.contains("steps.pn:3") && said.contains("word_"), "{said}{errors}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn multiline_text_stays_exact() {
    let dir = std::env::temp_dir().join(format!("pranish-multiline-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let body = concat!(
        "fn main() {\n",
        "  let name = \"Asha\"\n",
        "  let text = \"\"\"\n",
        "    if let \"hi\" ${name} // keep\n",
        "      indented   \n",
        "    \"\"\"\n",
        "  let xs: [i64; 3] = [0; 3]\n",
        "  print(text, xs.len())\n",
        "}\n",
    );
    let p = dir.join("keep.pn");
    std::fs::write(&p, body).unwrap();
    let o = pranish(&["fmt", "--check", p.to_str().unwrap()]);
    assert!(o.status.success(), "{}", all(&o));
    let messy = body.replace("xs: [i64; 3] = [0; 3]", "xs:[i64;3]=[0;3]");
    std::fs::write(&p, &messy).unwrap();
    let o = pranish(&["fmt", p.to_str().unwrap()]);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), body);

    for to in ["hi", "sa"] {
        let tr = pranish(&["translate", "--to", to, p.to_str().unwrap()]);
        assert!(tr.status.success(), "{}", all(&tr));
        let out = String::from_utf8(tr.stdout).unwrap();
        assert!(out.contains("    if let \"hi\" ${name} // keep\n      indented   \n    \"\"\""), "{out}");
        let back_file = dir.join(format!("keep_{to}.pn"));
        std::fs::write(&back_file, out).unwrap();
        let back = pranish(&["translate", "--to", "en", back_file.to_str().unwrap()]);
        assert!(back.status.success(), "{}", all(&back));
        assert_eq!(String::from_utf8(back.stdout).unwrap(), body);
    }

    let lsp_src = concat!(
        "fn main() {\n",
        "  let who = \"Asha\"\n",
        "  let note = \"\"\"\n",
        "    say \"hi\" ${who}\n",
        "    \"\"\"\n",
        "  print(note.len())\n",
        "}\n",
    );
    let uri = "file:///tmp/pranish-suite/multi.pn";
    let escaped = lsp_src.replace('\n', "\\n").replace('"', "\\\"");
    let messages = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"capabilities\":{}}}".to_string(),
        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"{uri}\",\"languageId\":\"pranish\",\"version\":1,\"text\":\"{escaped}\"}}}}}}"),
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/completion\",\"params\":{\"textDocument\":{\"uri\":\"file:///tmp/pranish-suite/multi.pn\"},\"position\":{\"line\":5,\"character\":13}}}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"textDocument/rename\",\"params\":{\"textDocument\":{\"uri\":\"file:///tmp/pranish-suite/multi.pn\"},\"position\":{\"line\":1,\"character\":6},\"newName\":\"guest\"}}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"shutdown\"}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string(),
    ];
    let mut c = command(&["lsp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let input: String = messages.iter().map(|m| framed(m)).collect();
    c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    let got = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{got}");
    assert!(got.contains("\"diagnostics\":[]"), "{got}");
    assert!(got.contains("\"label\":\"len\""), "{got}");
    assert!(got.contains("\"newText\":\"guest\""), "{got}");

    let push_test = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fail/fixed_array_push.pn");
    let en = pranish(&["check", push_test.to_str().unwrap()]);
    assert!(all(&en).contains("list"), "{}", all(&en));
    let hi = pranish(&["--lang", "hi", "check", push_test.to_str().unwrap()]);
    assert!(all(&hi).contains("लिस्ट"), "{}", all(&hi));
}

#[test]
fn a_package_is_found_from_inside_the_folder() {
    let dir = std::env::temp_dir().join(format!("pranish-near-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::create_dir_all(dir.join("money")).unwrap();
    std::fs::write(dir.join("app/pranish.toml"), "[package]\nname = \"app\"\nversion = \"1.0.0\"\n\n[dependencies]\nmoney = { path = \"../money\" }\n").unwrap();
    std::fs::write(dir.join("money/pranish.toml"), "[package]\nname = \"money\"\nversion = \"1.0.0\"\n").unwrap();
    std::fs::write(dir.join("money/lib.pn"), "pub fn rupees(n: i64) -> str {\n  return \"Rs ${n}\"\n}\n").unwrap();
    std::fs::write(dir.join("app/main.pn"), "import money\n\nfn main() {\n  print(money.rupees(40))\n}\n").unwrap();
    for args in [["lock", "main.pn"], ["check", "main.pn"], ["run", "main.pn"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_pranish")).args(args).current_dir(dir.join("app")).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn lint_finds_every_issue() {
    let dir = std::env::temp_dir().join(format!("pranish-lint-bad-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let mut body = String::from("fn long_body(x: i64) -> i64 {\n  var s = x\n");
    for _ in 0..80 {
        body.push_str("  s += 1\n");
    }
    body.push_str("  return s\n}\n");
    let src = format!(
        concat!(
            "import std.list\n",
            "import std.csv\n\n",
            "enum BadError {{ Oops }}\n\n",
            "fn check_flag(flag: bool) -> bool {{\n",
            "  if flag == true {{ return true }}\n",
            "  if false != flag {{ return false }}\n",
            "  return flag\n",
            "}}\n\n",
            "fn is_pos(n: i64) -> bool {{\n",
            "  if n > 0 {{\n",
            "    return true\n",
            "  }} else {{\n",
            "    return false\n",
            "  }}\n",
            "}}\n\n",
            "fn is_non_pos(n: i64) -> bool {{\n",
            "  if n > 0 {{\n",
            "    return false\n",
            "  }} else {{\n",
            "    return true\n",
            "  }}\n",
            "}}\n\n",
            "fn empty_blocks(xs: [i64]) {{\n",
            "  if xs.is_empty() {{\n",
            "  }} else {{\n",
            "  }}\n",
            "  for _x in xs {{\n",
            "  }}\n",
            "  let n = 0\n",
            "  while n < 0 {{\n",
            "  }}\n",
            "  print(n)\n",
            "}}\n\n",
            "fn might_fail(flag: bool) fails BadError {{\n",
            "  if flag {{ fail .Oops }}\n",
            "}}\n\n",
            "fn drop_error() {{\n",
            "  might_fail(true) catch err {{\n",
            "  }}\n",
            "}}\n\n",
            "fn sum_indexed(xs: [i64]) -> i64 {{\n",
            "  var total = 0\n",
            "  for i in 0..xs.len() {{\n",
            "    total += xs[i]\n",
            "  }}\n",
            "  return total\n",
            "}}\n\n",
            "fn dup_cond(a: i64, b: bool) -> bool {{\n",
            "  if b and b {{ return true }}\n",
            "  if a > 0 or a > 0 {{ return true }}\n",
            "  if a == a {{ return true }}\n",
            "  return a != a\n",
            "}}\n\n",
            "{body}\n",
            "fn many_params(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64) -> i64 {{\n",
            "  return a + b + c + d + e + f + g\n",
            "}}\n\n",
            "fn main() {{\n",
            "  print(check_flag(true), is_pos(1), is_non_pos(1))\n",
            "  empty_blocks([1])\n",
            "  drop_error()\n",
            "  print(sum_indexed([1, 2]), dup_cond(1, true))\n",
            "  print(long_body(1), many_params(1, 2, 3, 4, 5, 6, 7))\n",
            "  print(list.sum([1, 2]), csv.write([[\"a\"]]))\n",
            "}}\n"
        ),
        body = body
    );
    let p = dir.join("bad.pn");
    std::fs::write(&p, src).unwrap();
    let p = p.to_str().unwrap();

    let checked = pranish(&["check", p]);
    assert!(checked.status.success(), "{}", all(&checked));

    let en = pranish(&["lint", p]);
    let en_text = all(&en);
    assert_eq!(en.status.code(), Some(1), "{en_text}");
    for code in ["L0001", "L0002", "L0003", "L0004", "L0005", "L0006", "L0007", "L0008"] {
        assert!(en_text.contains(code), "missing {code} in:\n{en_text}");
    }
    assert!(en_text.contains("help:"), "{en_text}");
    assert!(!en_text.contains("<std>"), "{en_text}");
    for w in ["W0001", "W0002", "W0003", "W0004", "W0005"] {
        assert!(!en_text.contains(w), "unexpected {w} in:\n{en_text}");
    }

    let hi = pranish(&["--lang", "hi", "lint", p]);
    let hi_text = all(&hi);
    assert_eq!(hi.status.code(), Some(1), "{hi_text}");
    assert!(hi_text.contains("चेतावनी") && hi_text.contains("सुझाव:"), "{hi_text}");

    let js = pranish(&["lint", "--json", p]);
    assert_eq!(js.status.code(), Some(1), "{}", all(&js));
    let js_out = String::from_utf8(js.stdout).unwrap();
    assert!(js_out.contains("\"version\":1") && js_out.contains("\"diagnostics\":[") && js_out.contains("\"severity\":\"warning\""), "{js_out}");
    for code in ["L0001", "L0002", "L0003", "L0004", "L0005", "L0006", "L0007", "L0008"] {
        assert!(js_out.contains(code), "missing {code} in json:\n{js_out}");
        let exp = pranish(&["explain", code]);
        assert!(exp.status.success(), "{code}: {}", all(&exp));
    }
}

#[test]
fn lint_ignores_near_misses() {
    let dir = std::env::temp_dir().join(format!("pranish-lint-ok-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let mut exact = String::from("fn exact_eighty(x: i64) -> i64 {\n  var s = x\n");
    for _ in 0..78 {
        exact.push_str("  s += 1\n");
    }
    exact.push_str("  return s\n}\n");
    let src = format!(
        concat!(
            "import std.list\n\n",
            "enum SoftError {{ Minor }}\n\n",
            "struct Box6 {{ v: i64 }}\n\n",
            "impl Box6 {{\n",
            "  fn sum6(self, a: i64, b: i64, c: i64, d: i64, e: i64, f: i64) -> i64 {{\n",
            "    return self.v + a + b + c + d + e + f\n",
            "  }}\n",
            "}}\n\n",
            "fn six_params(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64) -> i64 {{\n",
            "  return a + b + c + d + e + f\n",
            "}}\n\n",
            "fn next_val(x: i64) -> i64 {{\n",
            "  return x + 1\n",
            "}}\n\n",
            "fn might_fail(flag: bool) fails SoftError {{\n",
            "  if flag {{ fail .Minor }}\n",
            "}}\n\n",
            "fn near_misses(flag: bool, other: bool, opt: i64?, mut xs: [i64], ys: [i64]) {{\n",
            "  let eq = flag == other\n",
            "  print(eq)\n",
            "  match flag {{\n",
            "    true => print(\"yes\")\n",
            "    false => print(\"no\")\n",
            "  }}\n",
            "  match opt {{\n",
            "    .Some(v) => print(v)\n",
            "    .None => {{}}\n",
            "  }}\n",
            "  might_fail(false) catch _ignored {{}}\n",
            "  might_fail(false) catch _ {{}}\n",
            "  for i in 0..xs.len() {{ print(i, xs[i]) }}\n",
            "  for i in 0..xs.len() {{ xs[i] += 1 }}\n",
            "  for i in 0..xs.len() {{ print(ys[i]) }}\n",
            "  for i in 1..xs.len() {{ print(xs[i]) }}\n",
            "  for i, v in xs {{ print(i, v) }}\n",
            "  if next_val(1) == next_val(2) {{ print(\"calls\") }}\n",
            "  if next_val(1) == 2 and next_val(1) == 2 {{ print(\"side\") }}\n",
            "  var unchanged = 1\n",
            "  let unused = 2\n",
            "  print(unchanged)\n",
            "}}\n\n",
            "fn near_ret(a: i64, other: bool) -> bool {{\n",
            "  if a > 0 {{ return true }} else {{ return other }}\n",
            "}}\n\n",
            "fn same_ret(a: i64) -> bool {{\n",
            "  if a > 0 {{ return true }} else {{ return true }}\n",
            "}}\n\n",
            "fn chain_ret(a: i64) -> bool {{\n",
            "  if a > 0 {{ return true }} else if a < 0 {{ return false }} else {{ return true }}\n",
            "}}\n\n",
            "fn noop() {{}}\n\n",
            "{exact}\n",
            "fn main() {{\n",
            "  var nums = [1, 2, 3]\n",
            "  near_misses(true, false, .Some(1), mut nums, [4, 5, 6])\n",
            "  print(near_ret(1, false), same_ret(1), chain_ret(0))\n",
            "  noop()\n",
            "  let b = Box6 {{ v: 0 }}\n",
            "  print(six_params(1, 2, 3, 4, 5, 6), b.sum6(1, 2, 3, 4, 5, 6), exact_eighty(0), list.sum([1]))\n",
            "}}\n"
        ),
        exact = exact
    );
    let p = dir.join("clean.pn");
    std::fs::write(&p, src).unwrap();
    let p = p.to_str().unwrap();

    let checked = pranish(&["check", p]);
    assert!(checked.status.success(), "{}", all(&checked));

    let o = pranish(&["lint", p]);
    let t = all(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(!t.contains("L000") && !t.contains("W000"), "{t}");

    let js = pranish(&["lint", "--json", p]);
    assert_eq!(js.status.code(), Some(0), "{}", all(&js));
    assert_eq!(String::from_utf8(js.stdout).unwrap().trim(), "{\"version\":1,\"diagnostics\":[]}");
}

#[test]
fn audit_lists_unsafe_extern_and_packages() {
    let dir = std::env::temp_dir().join(format!("pranish-audit-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    let app = dir.join("app");
    let native = dir.join("native");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&native).unwrap();
    std::fs::write(native.join("pranish.toml"), "[package]\nname = \"native\"\nversion = \"0.3.2\"\n").unwrap();
    std::fs::write(
        native.join("lib.pn"),
        concat!(
            "extern \"C\" {\n",
            "  header \"math.h\"\n",
            "  library \"m\"\n",
            "  fn fabs(x: f64) -> f64\n",
            "}\n\n",
            "pub fn mag(x: f64) -> f64 {\n",
            "  var out = 0.0\n",
            "  unsafe {\n",
            "    out = fabs(x)\n",
            "  }\n",
            "  return out\n",
            "}\n"
        ),
    ).unwrap();
    std::fs::write(app.join("pranish.toml"), "[package]\nname = \"app\"\nversion = \"1.0.0\"\n\n[dependencies]\nnative = { path = \"../native\" }\n").unwrap();
    let main = app.join("main.pn");
    std::fs::write(
        &main,
        concat!(
            "import native\n\n",
            "extern \"C\" {\n",
            "  header \"stdlib.h\"\n",
            "  fn abs(n: i32) -> i32\n",
            "}\n\n",
            "fn main() {\n",
            "  let x: i32 = 4\n",
            "  var a: i32 = 0\n",
            "  unsafe {\n",
            "    a = abs(x)\n",
            "  }\n",
            "  print(a, native.mag(-2.5))\n",
            "}\n"
        ),
    ).unwrap();

    let o = pranish(&["audit", main.to_str().unwrap()]);
    let out = all(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    for expected in ["main.pn:11:", "lib.pn:9:", "unsafe", "extern \"C\"", "main.pn:4:", "lib.pn:2:", "abs", "fabs", "native", "0.3.2"] {
        assert!(out.contains(expected), "missing `{expected}` in:\n{out}");
    }

    let hi = pranish(&["--lang", "hi", "audit", main.to_str().unwrap()]);
    let hi_out = all(&hi);
    assert_eq!(hi.status.code(), Some(0), "{hi_out}");
    assert!(hi_out.contains("पैकेज") && hi_out.contains("0.3.2"), "{hi_out}");

    let clean = dir.join("plain.pn");
    std::fs::write(&clean, "fn main() {\n  print(1)\n}\n").unwrap();
    let c_out = pranish(&["audit", clean.to_str().unwrap()]);
    assert_eq!(c_out.status.code(), Some(0), "{}", all(&c_out));

    let help = all(&pranish(&["help"]));
    assert!(help.contains("pranish lint") && help.contains("pranish audit"), "{help}");
}

#[cfg(unix)]
#[test]
fn freestanding_systems_features_compile_to_object() {
    let dir = std::env::temp_dir().join(format!("pranish-freestanding-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let src_path = dir.join("sys.pn");
    std::fs::write(
        &src_path,
        concat!(
            "@packed\n",
            "@align(16)\n",
            "struct BootEntry {\n",
            "  flags: u16\n",
            "  addr: u64\n",
            "}\n\n",
            "@section(\".data.boot\")\n",
            "const MAGIC: u32 = 0x12345678\n\n",
            "@interrupt\n",
            "fn isr_handler() {\n",
            "  unsafe {\n",
            "    asm(\"nop\")\n",
            "  }\n",
            "}\n\n",
            "@no_mangle\n",
            "@section(\".text.boot\")\n",
            "fn _start() {\n",
            "  let e = BootEntry { flags: 1, addr: 0x1000 }\n",
            "  unsafe {\n",
            "    volatile_write_u32(e.addr, MAGIC)\n",
            "    asm(\"nop\")\n",
            "  }\n",
            "}\n"
        ),
    ).unwrap();
    let c_out = dir.join("sys.c");
    let o = pranish(&["build", "--freestanding", "--emit-c", src_path.to_str().unwrap(), "-o", c_out.to_str().unwrap()]);
    assert!(o.status.success(), "{}", all(&o));
    let c_code = std::fs::read_to_string(&c_out).unwrap();
    for needle in [
        "__attribute__((packed))",
        "__attribute__((aligned(16)))",
        ".text.boot",
        ".data.boot",
        "__attribute__((interrupt))",
        "defined(__x86_64__) || defined(__i386__)",
        "defined(__riscv)",
        "void _start(void)",
        "pn_volatile_write_u32(",
        "__asm__ __volatile__(\"nop\" ::: \"memory\");",
    ] {
        assert!(c_code.contains(needle), "missing `{needle}` in:\n{c_code}");
    }
    assert!(!c_code.contains("PN_FN void _start("), "should not be static:\n{c_code}");

    let host_obj = dir.join("sys_host.o");
    let cc = std::env::var("CC").unwrap_or("cc".into());
    let cc_out = Command::new(&cc)
        .args(["-std=gnu11", "-Wall", "-Wextra", "-Werror", "-ffreestanding", "-fno-builtin", "-nostdlib", "-c"])
        .arg(&c_out)
        .arg("-o")
        .arg(&host_obj)
        .output()
        .unwrap();
    assert!(cc_out.status.success(), "cc failed:\n{}", all(&cc_out));
    assert!(host_obj.exists());

    let cli_obj = dir.join("sys_cli.o");
    let cli = command(&["build", "--freestanding", src_path.to_str().unwrap(), "-o", cli_obj.to_str().unwrap()]).output().unwrap();
    assert!(cli.status.success(), "{}", all(&cli));
    assert!(cli_obj.exists());

    if let Ok(nm) = Command::new("nm").arg(&cli_obj).output() {
        if nm.status.success() {
            let syms = String::from_utf8_lossy(&nm.stdout);
            assert!(syms.contains(" _start") || syms.contains(" __start") || syms.contains(" T _start") || syms.contains(" T __start"), "{syms}");
        }
    }
    if let Ok(obj) = Command::new("objdump").arg("-h").arg(&cli_obj).output() {
        if obj.status.success() {
            let secs = String::from_utf8_lossy(&obj.stdout);
            assert!(secs.contains("boot"), "{secs}");
        }
    }

    let x86_c = dir.join("sys_x86.c");
    let x86 = pranish(&["build", "--freestanding", "--target", "x86_64-none", "--emit-c", "--entry", "kmain", src_path.to_str().unwrap(), "-o", x86_c.to_str().unwrap()]);
    assert!(x86.status.success(), "{}", all(&x86));
    let x86_code = std::fs::read_to_string(&x86_c).unwrap();
    assert!(x86_code.contains("void kmain(void)"), "{x86_code}");

    let arm_obj = dir.join("sys_arm64.o");
    let arm = command(&["build", "--freestanding", "--target", "aarch64-none", src_path.to_str().unwrap(), "-o", arm_obj.to_str().unwrap()]).output().unwrap();
    assert!(arm.status.success(), "{}", all(&arm));
    assert!(arm_obj.exists());
}

#[test]
fn doctor_reports_environment_and_language() {
    let o = pranish(&["doctor"]);
    let out = all(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    for expected in ["Pranish:", "System:", "C compiler:", "Debugger:", "Stdlib:", "Runtime:", "Self-check:"] {
        assert!(out.contains(expected), "missing `{expected}` in:\n{out}");
    }

    let hi = pranish(&["--lang", "hi", "doctor"]);
    let hi_out = all(&hi);
    assert_eq!(hi.status.code(), Some(0), "{hi_out}");
    for expected in ["Pranish:", "सिस्टम:", "C कंपाइलर:", "डीबगर:", "Stdlib:", "रनटाइम:", "स्व-जाँच:"] {
        assert!(hi_out.contains(expected), "missing `{expected}` in:\n{hi_out}");
    }

    let no_cc = command(&["doctor"]).env("PATH", "").env("CC", "").output().unwrap();
    let no_cc_out = all(&no_cc);
    assert_eq!(no_cc.status.code(), Some(1), "{no_cc_out}");
    assert!(no_cc_out.contains("C compiler: missing"), "{no_cc_out}");

    let help = all(&pranish(&["help"]));
    assert!(help.contains("pranish doctor"), "{help}");
}

#[test]
fn selfhost_m1_parser_matches_rust_ast() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let dir = std::env::temp_dir().join(format!("pranish-m1-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let bin = dir.join(if cfg!(windows) { "pranish_m1.exe" } else { "pranish_m1" });
    let selfhost_main = root.join("selfhost").join("main.pn");
    let build = pranish(&["build", "--release", selfhost_main.to_str().unwrap(), "-o", bin.to_str().unwrap()]);
    assert!(build.status.success(), "{}", all(&build));
    let samples = [
        root.join("compiler/tests/run/regex.pn"),
        root.join("compiler/tests/run/systems_unsafe.pn"),
        root.join("compiler/tests/run/hw.pn"),
        root.join("selfhost/words.pn"),
        root.join("selfhost/lexer.pn"),
    ];
    for p in samples {
        let r = pranish(&["dump-ast", p.to_str().unwrap()]);
        assert!(r.status.success(), "{}: {}", p.display(), all(&r));
        let s = Command::new(&bin).args(["--dump-ast", p.to_str().unwrap()]).output().unwrap();
        assert!(s.status.success(), "{}: {}", p.display(), all(&s));
        assert_eq!(String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&s.stdout), "AST mismatch on {}", p.display());
    }
    let bad = root.join("compiler/tests/fail/bad_syntax.pn");
    if bad.exists() {
        let s = Command::new(&bin).args(["--dump-ast", bad.to_str().unwrap()]).output().unwrap();
        assert!(!s.status.success(), "expected syntax error on {}", bad.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn freestanding_advanced_systems_compile_to_object() {
    let dir = std::env::temp_dir().join(format!("pranish-freestanding-adv-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("kadv.pn");
    let obj = dir.join("kadv.o");
    std::fs::write(
        &src,
        r#"@packed
struct Reg {
  tag: u8
  val: u64
}
fn kalloc(n: u64) -> u64 { return n }
fn kfree(_p: u64) {}
@no_mangle
@section(".text.kadv")
fn kadv_entry() -> u64 {
  var v: u64 = size_of<Reg>() + offset_of<Reg>("val")
  var out_v: u64 = 0
  unsafe {
    let a = addr_of(v)
    atomic_fetch_add_u64(a, 5, "seq_cst")
    atomic_fence("seq_cst")
    let p: Ptr<u64> = ptr_from<u64>(a)
    let r = ptr_read<u64>(p)
    asm("", out("=r", out_v), in("0", r), clobber("memory"))
    set_allocator(kalloc, kfree)
    reset_allocator()
  }
  return out_v
}
"#,
    ).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_pranish")).args(["build", "--freestanding", src.to_str().unwrap(), "-o", obj.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "freestanding adv build failed: {}", String::from_utf8_lossy(&out.stderr));
    assert!(obj.exists() && std::fs::metadata(&obj).unwrap().len() > 0);
    let nm = Command::new("nm").arg(&obj).output().unwrap();
    assert!(nm.status.success());
    let syms = String::from_utf8_lossy(&nm.stdout);
    assert!(syms.contains("kadv_entry"), "missing kadv_entry in nm: {syms}");
}

#[test]
fn freestanding_list_and_str_with_allocator() {
    let dir = std::env::temp_dir().join(format!("pranish-freestanding-alloc-{}", std::process::id()));
    let _rm = Rm(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("klist.pn");
    let obj = dir.join("klist.o");
    std::fs::write(
        &src,
        r#"@no_mangle
@section(".text.klist")
fn klist_entry() -> i64 {
  var xs: [i64] = []
  xs.push(10)
  xs.push(20)
  xs.push(12)
  let tag = "kernel"
  let s = "hello ${tag} ${xs[0]}"
  return xs[0] + xs[1] + xs[2] + s.byte_len()
}
"#,
    ).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_pranish")).args(["build", "--freestanding", src.to_str().unwrap(), "-o", obj.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "freestanding list/str build failed: {}", String::from_utf8_lossy(&out.stderr));
    assert!(obj.exists() && std::fs::metadata(&obj).unwrap().len() > 0);
    let nm = Command::new("nm").arg(&obj).output().unwrap();
    assert!(nm.status.success());
    let syms = String::from_utf8_lossy(&nm.stdout);
    assert!(syms.contains("klist_entry"), "missing klist_entry in nm: {syms}");
}

#[test]
fn repl_evaluates_bindings_and_expressions() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new(env!("CARGO_BIN_EXE_pranish"))
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(
                b"let x = 21\nprint(x * 2)\nfn sq(n: i64) -> i64 { return n * n }\nprint(sq(7))\n:quit\n",
            )
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "repl failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("42"), "missing 42 in repl stdout: {stdout}");
    assert!(stdout.contains("49"), "missing 49 in repl stdout: {stdout}");
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn selfhost_m3_emits_and_runs_native_arm64_macho() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("pranish-m3-native-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let selfhost_bin = d.join("selfhost_m3");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let b = Command::new(env!("CARGO_BIN_EXE_pranish"))
        .args(["build", root.join("selfhost/main.pn").to_str().unwrap(), "-o", selfhost_bin.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(b.status.success(), "build selfhost failed: {}", String::from_utf8_lossy(&b.stderr));
    let src = d.join("demo.pn");
    std::fs::write(&src, "fn add(a: i64, b: i64) -> i64 {\n  return a + b\n}\nfn main() -> i64 {\n  var s = 0\n  var i = 1\n  while i <= 6 {\n    s = add(s, i)\n    i += 1\n  }\n  return s\n}\n").unwrap();
    let native_bin = d.join("demo_native");
    let e = Command::new(&selfhost_bin)
        .args(["--emit-arm64", src.to_str().unwrap(), native_bin.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(e.status.success(), "emit-arm64 failed: {}", String::from_utf8_lossy(&e.stderr));
    std::fs::set_permissions(&native_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let r = Command::new(&native_bin).output().unwrap();
    assert_eq!(r.status.code(), Some(21), "native ARM64 Mach-O returned wrong exit code: {:?}", r.status);
    let _ = std::fs::remove_dir_all(&d);
}
