# Pranish (.pn)

A young compiled language.

> **Status (2 January 2027): a preview, not ready for important production work.** The compiler you install is written in Rust with no external crates. It writes C11, so it needs a C compiler (`clang`, `gcc`, or `zig`). On 2 January 2027 it was installed from a clean copy and checked on macOS Apple Silicon, and sample programs and small web, database, package and screen apps ran on Ubuntu x86_64. Linux arm64 (Debian 12, Debian 13, Ubuntu 24.04) and x86_64 were checked earlier, in December 2026. Windows ARM64 was checked only under Wine, not on a real Windows. Windows x86_64 is experimental: simple programs run, but some tests fail there, among them HTTPS, the debugger and calling a Pranish library from another language.

```
enum UserError { InvalidAge(i32) }

struct User { name: str, age: i32 }

fn greet(u: User) -> str fails UserError {
  if u.age < 0 { fail .InvalidAge(u.age) }
  return "Hello, ${u.name}!"
}

fn main() {
  let u = User { name: "Asha", age: 30 }
  print(greet(u) ?? "Guest")
}
```

## Why Pranish

- **Errors must be handled** (`fails`, `?`, `catch`).
- **Memory is freed when the owner ends**, with no garbage collector or lifetime marks.
- **Working language features:** structs, enums, `match`, generics, interfaces, function values, tasks (`scope`, `spawn`, `Mutex`, `Channel`), `extern "C"`, `defer`, `if let`, ranges in `match`, list slices written `xs[a..b]`, and tests inside files.
- **Libraries written in Pranish:** `fs`, `io`, `env`, `log`, `time`, `math`, `list`, `text`, `csv`, `path`, `stats`, `linear`, `decimal`, `vector`, `graph`, `plot` (SVG charts), `algo`, `crypto`, `process`, `json`, `toml`, `regex`, `fetch` (http and https), `http` (small web server), `ui` (screen in the browser), `db` (SQLite with `sql"..."` parameters), `gpu` (OpenCL, kernels written as C text), `tensor`, `nn`, `net`.
- **Messages in English and Hindi** (`--lang hi`). Code can also be written in Hindi, Sanskrit or Roman Hindi (a file that starts with `bhasha roman`), and `translate` converts between them.

- **Tools:** `lint`, `audit`, a local package lock file (`lock`), a debugger command (`debug`, lldb or gdb) and an editor server (`lsp`).

Not there yet: open-ended or inclusive slices (`xs[a..]`, `xs[..b]`, `xs[a..=b]`), a public package registry, HTTPS on Windows, Android, iOS, a full operating system.

## Try it now

Download a ready build for macOS, Linux or Windows from [Releases](https://github.com/rahuldeeptech-spe/pranish/releases), or build it yourself. A C compiler is needed either way.

You need Rust (`cargo`) and a C compiler (`clang`, `gcc`, or `zig`).

```sh
cargo install --path compiler
pranish new hello
pranish run hello/src/main.pn
pranish run examples/guestbook.pn
```

The last one is a small web server. Open http://127.0.0.1:8080 and stop it with Ctrl-C.

Commands: `run`, `build`, `build --library` (C library other languages call), `build --bare` (no operating system; `examples/kernel` boots in QEMU on 64-bit ARM and prints text, and it is not an operating system), `check`, `test`, `fmt`, `lsp`, `new`, `explain`, `learn`, `translate`, `words`, `doc`, `scan` (runs another language's own checker on a file, without running the file).

See [docs/LANGUAGE.md](docs/LANGUAGE.md).

## The compiler written in Pranish (experimental)

`selfhost/` holds a second compiler, written in Pranish. It writes machine code itself. On macOS Apple Silicon:

```sh
python3 tools/selfbuild.py
~/.pranish/bin/pranish-self build app.pn -o app
```

Do not use it for real work yet. Local packages and `pranish.lock` work. It has no networking yet, so programs that use `std.http`, `std.web` or `std.ui` build with a warning and stop when they start. It has no `run` command. It does not read files that start with `bhasha roman`, a type alias works only inside its own file, and a misspelled field of a library struct is not reported. It cannot call C functions: the build warns, and the program stops when it reaches the call. Programs it builds never free memory, and some programs that work with the Rust compiler do not build or run with it. On 2 January 2027 it matched the first compiler on 109 of 134 test programs.

An editor extension for VS Code style editors is in [editors/vscode](editors/vscode).

## What is here

| Path | Contents |
|---|---|
| [docs/LANGUAGE.md](docs/LANGUAGE.md) | Language documentation |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Roadmap |
| [docs/CODE_GUIDE.md](docs/CODE_GUIDE.md) | Code guide |
| [compiler](compiler) | Compiler in Rust (no external crates) |
| [selfhost](selfhost) | Compiler in Pranish (experimental) |
| [spec/pranish.lark](spec/pranish.lark) | Grammar |
| [examples](examples) | Example apps: `billing`, `inventory.pn`, `notes.pn`, `school.pn`, `guestbook.pn`, `kernel`, `library` |
| [editors/vscode](editors/vscode) | Extension for VS Code style editors |
| [tools/check.sh](tools/check.sh) | Runs the checks |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Trying to write a real program and reporting what felt awkward is the most useful help right now.

## Pranish Rakshak

Pranish Rakshak ("protector") is a defensive security tool written in Pranish. It looks for hidden AI models, suspicious processes, network activity and auto-start entries on your own computer, and moves a file aside only after you say yes. Its source is not published yet.

## हिंदी में

प्राणिश एक नई प्रोग्रामिंग भाषा है, जो शून्य से बनाई जा रही है। गलतियाँ हिंदी और अंग्रेज़ी दोनों में बताई जाती हैं, और कोड हिंदी में भी लिखा जा सकता है। यह अभी पूर्वावलोकन (preview) है।

## Comments and suggestions

- Share thoughts and questions in [Discussions](https://github.com/rahuldeeptech-spe/pranish/discussions).
- Suggest a feature or idea in [Issues](https://github.com/rahuldeeptech-spe/pranish/issues/new/choose).

Created by [@rahuldeeptech-spe](https://github.com/rahuldeeptech-spe).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), as you prefer.
