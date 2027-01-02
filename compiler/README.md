# The Pranish compiler, v0.2

Rust, no dependencies. `.pn` → syntax → types and errors → ownership → C11 → native program.

The parts are explained in [docs/CODE_GUIDE.md](../docs/CODE_GUIDE.md), the language in [docs/LANGUAGE.md](../docs/LANGUAGE.md).

## Limits you should know

- No generics, interfaces, function values, tasks, `arena`, C calls or SQL yet. The compiler says so when you use one.
- The web server answers one request at a time and speaks plain HTTP.
- `upper` and `lower` change only A to Z. `len` counts Unicode characters and walks through the text each time.
- Tested on Linux with gcc and clang. macOS is untested. Windows is not supported.

## Tests

```sh
../tools/check.sh smoke      # after each change
../tools/check.sh verify     # before a merge
python3 bench/run.py         # speed compared with C
```

If the sanitizers are not installed, set `PRANISH_TEST_SANITIZE=""`.

## Update (30 December 2026)

The v0.2 limits above are historical. The compiler now supports generics, interfaces, function values, tasks (`scope`/`spawn`/`Mutex`/`Channel`), `arena`, `Shared`/`Weak`, `extern "C"`, SQLite (`std.db`), concurrent HTTP/WebSocket server, IPv6, `std.random`, `std.regex` captures/replace/split, local time, systems/freestanding attributes and `unsafe` intrinsics, `dump-ast`, and is tested on macOS arm64, Linux x86_64/arm64, and Windows (under Wine).
