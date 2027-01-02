# Pranish Native & Self-Hosted Compiler (M1+)

Pranish is being built toward a fully independent, self-hosted native compiler while keeping the existing Rust -> C11 backend as the supported default until the native pipeline is complete and reviewed.

## Milestones

- **M1 (Self-Hosted Lexer & Parser in Pranish):** Full Pranish lexer (`selfhost/words.pn`, `selfhost/lexer.pn`) and recursive-descent/Pratt parser (`selfhost/ast.pn`, `selfhost/parser.pn`, `selfhost/main.pn`) written in Pranish itself, compiled by the existing Rust compiler. Includes error recovery with `line:col` diagnostics and `--dump-ast` canonical AST output verified for 100% parse parity against `pranish dump-ast` across all valid `.pn` files in the repository.
- **M2:** Type checker, ownership/move checker, and Pranish Intermediate Representation (IR) in Pranish.
- **M3:** Native ARM64 machine code generator + Mach-O output.
- **M4:** Native x86-64 ELF and Windows PE backends.
- **M5:** Own linker and full bootstrap (Pranish compiler compiling itself).

## Canonical AST Parity

Both `pranish dump-ast <file.pn>` (Rust) and the compiled `selfhost` binary (`selfhost --dump-ast <file.pn>`) emit the same deterministic S-expression AST format covering every item, statement, expression, pattern, and type expression in Pranish.

## Native runtime behaviour (selfhost backends)

- `print(x)` with a `bool` prints `true` or `false` (IR op `print_bool`; ARM64 and x86-64 write the word and a newline; wasm32 ignores it like the other prints).
- `env.args()` returns a growable `[str]` of the command-line arguments without the program name. It is built by the runtime function `__rt_env_args` from `env.arg_count()` and `env.arg_at(i)`, which include the program name at index 0. A `[str]` keeps its element type, so `args[i]` prints, compares with `==` and passes as a `str`.
- `fs.write_text(path, text)` writes the bytes of `text` (runtime function `__rt_str_to_bytes`, then `write_file`). The `catch` block after a statement or `let` is parsed but not run: there is no error value yet.
- ARM64 keeps the argument vector at `[heap base + 24]` because the heap setup overwrites the register that held it.
- ARM64 `read_file` and `write_file` check the carry flag after `open`. A file that cannot be opened reads as an empty string and writes nothing. Before this, a missing file made the program read from the wrong descriptor and hang.
- A call to a function that has no definition in the compiled file is now a trap (`brk #1` on ARM64, `ud2` on x86-64) and no longer jumps to itself.

## Stage 1 status

`tools/selfhost_bootstrap.py` builds `selfhost/main.pn` with the Rust compiler (stage 0), then asks stage 0 to compile `selfhost/main.pn` to ARM64 (stage 1). Stage 1 used to hang because `env.args()` had no lowering: the call went to a function that does not exist and the ARM64 call jumped to itself. Now stage 1 starts, reads its arguments and the probe file, and stops with `SIGTRAP` at its first call into another module (`words.build_word_map`).

The reason is that the native lowering compiles one file. `import words`, `import parser` and the rest are not merged, so every `module.function(...)` call has no definition. Stage 1 can only work after the native pipeline links several files (symbol names per module, merged ASTs). Stages 2 and 3 and the fixed point stay blocked until then. The harness prints the number of such calls.

