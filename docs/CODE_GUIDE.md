# Code guide

The code holds no comments. What a part does, and why, is written here. Change this file in the same commit as the code.

## Path of a program

`load.rs` reads all files → `lexer.rs` → `parser.rs` → `check.rs` → `moves.rs` → `cgen.rs` writes one C file with `runtime/pranish.h` on top → `cc` → native program.

Types are reported before ownership. If there are syntax errors, the type step is skipped, because errors in half-understood code confuse. One mistake gives one message at one place.

## Files

| File | Job | Rules to keep |
|---|---|---|
| `src/main.rs` | Commands `new run build test check scan explain fmt doc lint audit lock`, calls the C compiler | Runs on a thread with a large stack. Options for `run` stop at the file name; the rest belongs to the program. For `scan`, the file name may start with `-`. The temporary folder is private and always deleted. Honours `CC`, adds `.exe` and `-lws2_32 -lbcrypt` on Windows, and reports missing C compiler in English and Hindi |
| `src/diag.rs` | Messages in English and Hindi, text and JSON output, `Source` with all files | A `Span` is an offset into all files together. Columns count characters. Every message needs both languages |
| `src/explain.rs` | `pranish explain CODE` | A test fails if a code has no explanation |
| `src/fmt.rs` | `pranish fmt FILE` writes the one style | Spaces, indent and blank lines only; one line adds at most one level. The token stream must be the same before and after, or nothing is written. Comments, text, numbers, names and Devanagari words stay as written. A file that does not parse is not written. `--check` writes nothing and exits 1 when the text would change |
| `src/doc.rs` | `pranish doc FILE` writes Markdown for every `pub` item | Parses the file and slices signatures directly from the source text using AST spans so generics stay as written; lists items in source order and reports an empty public API in English and Hindi |
| `src/lint.rs` | `pranish lint FILE` and `pranish audit FILE` | Inspects only non-`std` units (the project and local packages). `lint` reports `L0001`..`L0008` in English/Hindi or `--json` (without repeating `W0001`..`W0005`), respects `_`-prefixed `catch` names, skips impure expressions on `L0006` and mutating/other-use loops on `L0005`, and exits 0/1. `audit` lists `unsafe` blocks, `extern "C"` items/functions with file and line, and local packages with versions, exiting 0 |
| `src/scan.rs` | `pranish scan FILE` runs one file's own checker | The tool is taken from `PATH` and run with arguments, never a shell. The scanned name is not an argument: Python reads the bytes on stdin and calls `compile` (the `'exec'` mode only compiles). C, C++, Rust, Go and JavaScript see a copy named `input.*` in a private folder, so a name starting with `-` cannot be a flag. `cc` and `c++` get `-fsyntax-only -Wall -Wextra`. `rustc` gets `--edition 2021 --emit=metadata -o` in that folder. Go is `gofmt -e`, then `go vet` only when the file is UTF-8 and does not import C or use `#cgo`; vet runs with `CGO_ENABLED=0`, `GOPROXY=off` and `GOTOOLCHAIN=local`. JavaScript is `node --check`. A missing tool is named, in English `not installed`. `.pn` uses the normal check. Each mistake is file, line, message and one tip, in English or Hindi |
| `src/lexer.rs` | Text to tokens, new-line rule | A new line ends a statement unless it is inside `( )` or `[ ]`, follows an operator, comma or `{`, or comes before `}`. `>>` does not continue a line, because it can end a map type. Habits of other languages (`;`, `&&`, `'x'`) get a helpful message and are then read as if they were right |
| `src/ast.rs` | Syntax tree. Unit 0 is the prelude, unit 1 the main file, then imports | Every expression and name has its own `Id`, which later steps use as a key |
| `src/parser.rs` | Recursive descent with recovery at the next statement or declaration | Nesting and long chains have a limit. Features of later versions go through `later()` |
| `src/load.rs` | Finds imported files, standard modules (`STD`), local packages | Own modules are searched from the main file's folder. `import name` of a dependency reads that package's `lib.pn`; `import name.part` reads `part.pn`. At most 1000 files |
| `src/package.rs` | `pranish.toml`, `pranish.lock`, SHA-256 | See Packages below |
| `src/check.rs` | Names, types, typed errors, complete `match`, privacy | Result is `Info`: types, callees, automatic `T` to `T?` steps, variables |
| `src/moves.rs` | Ownership: use after move, moving a borrowed value, changing what is being read | A loop body is checked twice if the first round gave something away. Guards of `match` may only look |
| `src/cgen.rs` | C11 output | See below |
| `runtime/pranish.h` | Text, lists, maps, errors, files, processes, web server | See below. Uses `#ifdef _WIN32` for Win32/Winsock2/UTF-16 paths on Windows while keeping POSIX unchanged |
| `tools/install.sh` | Per-user installer for Linux, macOS and Termux | Checks Rust and a C compiler, builds release, installs without root, safe to run twice |
| `tools/install.ps1` | Per-user installer for Windows | Same checks and idempotent user `PATH` setup |
| `tools/package.sh` | Builds release archives into `dist/` | Always writes `.tar.gz`; writes `.deb` and `.rpm` on Linux when `dpkg-deb` and `rpmbuild` exist |
| `docs/INSTALL.md` | Install instructions in English and Hinglish | States plainly which platforms were tested and which were not |
| `.github/workflows/release.yml` | Builds, tests, and attaches release files on `v*` tags | Matrix: Linux x86_64/arm64, macOS arm64/x86_64, Windows x86_64 |
| `std/*.pn` | Standard modules written in Pranish on top of the hidden module `sys` | `sys` is only for this folder. `list`, `text`, `csv`, `path` and `collections` use the language only |
| `tests/suite.rs` | Runs `tests/run` (output), `tests/panic` (message), `tests/fail` (codes), `tests/serve` (web), `examples` | Generated C must compile with `-Wall -Wextra -Werror` and pass the address, undefined-behaviour and leak checks |
| `editors/vscode/extension.js` | Runs `check --json` on open and save, shows the messages, quick fixes, run and test | The compiler counts characters, the editor counts UTF-16 units; `column()` converts. Only the newest answer per file is shown. `pranish.path` cannot be set by a folder |
| `editors/vscode/test.js` | The extension against the real compiler with a stand-in editor | Part of the smoke test |
| `tools/vsix.py` | Packs the extension without extra packages | |
| `tools/ask.sh` | Gives work to other AI tools | Reviewers get text only. A writer works in its own copy and cannot run commands; the script runs the checks |
| `fuzz/*.py` | `numbers`: arithmetic against exact integers. `ownership`: random lists, maps, structs and moves against a model, with memory checks. `broken`: damaged programs. `steady`: server memory | A failure is saved in `fuzz/found`. Turn each one into a test |

## Checker

`block()` checks every statement, also those after `return`, `break` or `continue`. The code generator needs a type for each of them. It warns once, at the first one.

## Code generator

- Every step gets a C temporary, so evaluation is strictly left to right.
- `V` says what a C value is: `Plain` (nothing to release), `Ref` (belongs to something else, only read), `Own` (a temporary that owns it and can be emptied).
- An owner is declared with `PN_OWN(drop_T)`, the C `cleanup` attribute. It is released on every way out: end of block, `return`, `break`, `goto`.
- `PN_TAKE(x)` moves a value out and leaves zeros. Releasing zeros does nothing, so a value moved in only one branch needs no flag.
- `expr()` gives a value to read. `own()` gives a value the receiver owns. `given(take=false)` copies instead of moving. The choice must agree with `moves.rs`.
- `busy` is set when a statement both reads and changes or gives away variables. Then values are copied into temporaries at once, so a later part of the statement cannot free them.
- `close()` puts a statement with owning temporaries into its own C block, so memory goes back at the end of the statement and not of the function. `simple()` does the same for conditions.
- A `take` parameter arrives as `p_name` and is moved into an owned variable. Plain parameters are borrowed copies of the header. `mut` parameters are pointers.
- A fallible call returns `R_T { ok, v, e }`.
- `match` on a fresh value takes its parts out. On a borrowed value the names only look. Parts of an unknown error are cloned, because an error box can have several holders.
- `helpers()` writes `show_ eq_ clone_ drop_` for each type. Lists come before maps, since maps use them.
- `line()` packs file number and line into one `int`.
- Unit order here, in `check.rs` and in `moves.rs` must be the same: functions, constants and types are numbered by it.

## Runtime

- Text never changes, so copies share one counted block. `pn_from` extends the block in place when nothing follows in it, which keeps building text in a loop fast.
- Lists and maps have one owner. Error boxes are counted, with the counter 16 bytes before the content.
- `PN_MAP`: entries in the order of adding, `h` is 0 for a removed entry, `ix` is an open-addressing table of entry number + 1, at most half full. `room` grows or removes gaps. Hashing is SipHash-1-3 with a random key, so nobody can choose keys that all collide.
- Text from outside becomes valid UTF-8. Broken bytes turn into `?`.
- `pn_run` starts programs without a shell.
- Web server: header up to 16 KB, body up to 4 MB, 5 seconds per request. Two different lengths, chunked bodies and bad requests are refused. A request without an answer gets status 500.
- Overflow, division by zero, a bad index, endless recursion: message, place, exit code 101.
- `sys.random` gets 32 bytes from `/dev/urandom` or `BCryptGenRandom`, returns lowercase hex, and fails if the system source fails. `sys.platform` reports the runtime platform.
- `sys.now_ms`, `sys.sleep_ms`, `sys.mono_ns` and `sys.local_offset_s` wrap `pn_now_ms`, `pn_sleep_ms`, `pn_mono_ns` and `pn_local_offset_s`; `pn_mono_ns` uses `CLOCK_MONOTONIC` on POSIX and `QueryPerformanceCounter` on Windows, and `pn_local_offset_s` computes the civil-time difference between `localtime_r`/`localtime_s` and `gmtime_r`/`gmtime_s`.

## Add something

- **Built-in function:** list it in `MODULES` or `method()` in `check.rs`, generate it in `cgen.rs`, add runtime code, a test, and a line in `docs/LANGUAGE.md`.
- **Standard module:** add `std/name.pn` and a line in `STD`.
- **Syntax:** `lexer.rs`, `parser.rs`, `spec/pranish.lark`, one valid and one invalid example.
- **Message:** new code, both languages, an entry in `explain.rs`, a file in `tests/fail`.

## Generics and interfaces

- A generic body is checked once, with `Ty::Param` for each type parameter. `Info::params` holds the bounds. A parameter is never `copy`, so ownership rules are the strict ones.
- `Info::instance` makes one `Def` for each set of type arguments of a struct or enum. `base` is the generic definition. Methods and interfaces are looked up by `base`.
- `solve` finds the type arguments of a call or literal: first from arguments with a clear type, then from the expected type, then from literals and `.None`.
- A call on a value of type `T` goes to a `proto` signature made from the interface.
- `expand` walks from the non-generic functions and tests and lists every copy (`Info::copies`) and which copy each call uses (`Info::calls`). It also makes every type a copy needs, so the code generator only looks types up (`Info::applied`).
- A generic that asks for a new type inside itself without end stops at `MAX_NEST` with `E0107`.
- In `selfhost/ir.pn`, enum variants retain generic payload tags separately from their lower-level match tags. Constructor arguments or an expected type infer the concrete enum tag, and generated display helpers substitute it recursively, including nested lists.

## Three languages

- `words.rs` holds the one table of words. The lexer turns a Devanagari word into the same token as the English one, so nothing after the lexer knows which language was used. A file whose first line is `bhasha roman` also reads the words of the `ROMAN` table as keywords; `spec/check.py` reads that table from `words.rs`.
- Devanagari has no capital letters. `words::declare` collects the names of types, cases and constants from the program's files before parsing, and the parser marks those tokens.
- `words::plain` makes look-alike spellings equal: nukta letters and Devanagari digits.
- `cgen::ascii` writes non-English names as `_uXXXX` in the C code, outside quotes only.

## C interop

- An `extern "C"` function is an ordinary signature marked `c`, with no body. `check::c_types` says which types may cross.
- `load::c_files` turns `header`, `source` and `library` into an include line, a full path or a `-l` option, and refuses anything that could be read as another option.
- `cgen::external` calls the C name directly. The header gives the declaration, so C converts the arguments. Pointers are cast to `void *`.
- `std/ffi.pn` holds `Ptr`. The checker knows it by name and because it comes from the standard library.

## Ports and `catch`

- On Mac a bind to `127.0.0.1` succeeds even when another program listens on every address, so `pn_listen` tries the wildcard address first. On Windows `SO_EXCLUSIVEADDRUSE` does the same job.
- `SK::Try` is `catch` after a call that returns nothing. Its block may fall through.

## Science

- `f64` work is done by the C library and is not reordered (`-ffp-contract=off`), so a sum gives the same bits as the same C.
- The self-hosted IR type inference marks floating-point `std.math` calls as `Float64`; a call result stored in a local must keep that type so later arithmetic is not lowered as integer operations.
- `stats.sum` is Neumaier's method.
- `linear.solve` and `determinant` use Gaussian elimination with the largest pivot. A pivot smaller than `scale * n * 2.2e-16` counts as zero.

## Function values

- A value of type `fn(A) -> R` is a C struct `{call, env}`. It is copied like text: a clone adds one to `env->rc`, a drop takes one away, and the last one frees what was kept.
- A named function used as a value gets one small wrapper `thunkN` and no `env`.
- `lambda` in `cgen.rs` writes each `fn` as a C function `LN` with a struct `EN` for the kept copies. They are collected in `lambdas` and printed after the prototypes.
- The checker keeps a stack `frames`: a name found outside the frame's scope is a kept copy. Only values that are copied are allowed (`E0137`), so no borrow can live inside a function value and no cycle can be built.
- `map`, `filter`, `fold`, `any`, `all` and `find` become plain C loops.

## Network

`std/fetch.pn` sends HTTP/1.0 so that a server does not split its answer into chunks in the middle of a character. It parses only `http://` URLs, rejects CR/LF in URLs and content types, closes its connection on success and failure, and caps decoded response bodies at 4 MB. It accepts one `Content-Length` or `Transfer-Encoding: chunked`, never both.

- `std/net.pn` is plain Pranish on the built-ins `sys.connect`, `serve`, `connection`, `send`, `receive`, `udp`, `send_to`, `from`, `resolve` and `close`. `pn_find_host`, `pn_listen`, `pn_port`, `pn_udp`, `pn_send_to`, `pn_receive_from` and `pn_resolve_list` support both IPv4 and IPv6 addresses (including bracketed literals such as `[::1]`) using `sockaddr_storage` and `AF_UNSPEC`.
- A program never sees a socket number. `pn_socks` gives each open socket a new number, so a closed or copied handle can not reach a socket opened later. The `id` field is private.
- `receive_line` looks with `MSG_PEEK` and takes only up to the new line, so nothing is lost between calls. What arrives must be UTF-8. One line is at most 1 MB, a whole reply 16 MB.

## Learning

- `src/learn.rs` counts error codes when the file it keeps says `on`. It runs only after a message was already printed, never with `--json`, so the editor does not add to the counts.
- The file holds only codes and numbers. `PRANISH_HOME` moves it; the tests and `tools/check.sh` point it away from the real one.

## Compiler brain

- `src/brain.rs` picks C compiler flag sets (arms). `profile_source` reads the program once (Hindi and Sanskrit words are turned into English first) and gives a `Profile`: loops, nest depth, a guessed trip count for each loop (literal `0..N` and `i < N` bounds, else 16), branch, call and arithmetic counts weighted by the trip counts around them, token count, live names in the hottest loop as a register-pressure guess, and whether a function calls itself.
- `predict` scores one arm for one `Target` (`arm64-m1`, `x86_64`, `generic`; `Target::detect` follows the machine). Gains: loops (more with depth, unrolling and, with `-march=native`, wider vectors), branches and calls (both lifted when real profile data exists, calls lowered by recursion). Costs: code size against the target's instruction cache, and spill when the live names times the unroll factor pass the general registers. The result is a relative time, lower is better, clamped to 0.05 to 4. `CostWeights` (six numbers, kept in 0.25 to 4) scale the terms.
- `build --brain` reads the ledger of `brain tune` first, then the model, and never writes either. `brain score FILE` shows the terms for each arm and writes nothing.
- `src/learn.rs` also holds the self-learning loop. It runs only from `pranish brain learn FILE`. No other command calls it; `tests/brain.rs` checks that `check`, `run`, `test`, `build`, `build --brain` and `--pgo` leave no file behind.
- `brain learn` builds and times every arm (median of `--runs`), appends one row for each arm to `brain_ledger.json` (compile time, run time, size, the profile, `usable`), and calls `learn::step`. A run whose baseline is faster than `--min-ms` (default 1) is kept in the ledger as not usable and teaches nothing.
- `step` moves each weight by at most `max_step` times `damping` (0.2 times 0.5, smaller with every generation) with a `tanh` of the gradient of the log-ratio loss, then tries half, quarter and eighth steps until all guards hold: the loss on the new run falls, the loss on the last 8 usable runs does not rise by more than 2%, and the arm the model would pick is not slower on average. If none holds the weights stay. Before that, if the newest generation did worse than the one before on the new run in both loss and pick, it is rolled back.
- `brain_model.json` keeps the weights, the generation and up to 8 earlier snapshots; `brain rollback` pops one. `brain_ledger.json` keeps up to 2000 rows and 200 update notes. `PRANISH_BRAIN_DIR` moves both (default `.pranish`). A damaged or out-of-range file is read as defaults or clamped, never trusted.

## Database

- `std/db.pn` is Pranish over three built-ins: `db_open`, `db_run`, `db_close`.
- `sql"..."` becomes `db.Sql`: the text with `?` marks, one letter of kind for each value, and the values. Its fields are private, so no other code can make one.
- The checker refuses a value inside quotes or a comment (`E0140`), a placeholder written by hand and a second statement (`E0141`). At run time the number of marks must match the values.
- `runtime/sqlite.h` is added only when `std.db` is used. It opens the system's SQLite when the program runs, so nothing is installed to build it. A database is known by a number that is never used twice. On Windows only the system's `winsqlite3.dll` is loaded, so a file placed next to a program is never picked up. The table of open databases is locked when the program uses tasks.

## Graphics card

- `std/gpu.pn` flattens the inputs into one list and their sizes, and calls `sys.gpu_run`.
- `runtime/gpu.h` is added only when `std.gpu` is used. It opens OpenCL while the program runs. `runtime/dynamic.h` holds what SQLite and OpenCL share. `PRANISH_OPENCL_CPU` also lets a processor device be used when there is no card.
- Compiled kernels are kept, because Apple's `clCreateKernel` leaks a little memory on every call.
- Every argument of a kernel must be `__global float *`; this is checked before anything is given to the card. The output starts as zeros, so no old memory of the card is ever read.

## Vectors (`std/vector.pn`)

- `Vec2`, `Vec3`, `Vec4` and row-major `Mat4` (`[f64]` of 16 entries, checked via `cell` so malformed lists return `0.0` instead of panicking).
- Rotation matrices follow the right-hand rule on column vectors (`M * v`), and `perspective` maps view-space `[-near, -far]` along `-Z` to `[-1, 1]`. Invalid `perspective` inputs fall back to the identity matrix.

## Graphs (`std/graph.pn`)

- Adjacency lists `[[Edge]]` with node indices `0..n`. Out-of-range indices are ignored on insert and return empty results on traversal.
- `dfs` is iterative and pushes neighbors in reverse order so it matches recursive pre-order without risking stack overflow.
- `shortest_path` uses an internal binary min-heap (`HeapStep`), rejects negative or non-finite weights, and stops once `goal` is settled.
- `topological_order` uses Kahn's algorithm; `connected_parts` treats directed edges as undirected and sorts each component.

## Charts (`std/plot.pn`)

- Builds SVG chunks in `[str]` and joins once. `escape` strips invalid XML control bytes (`< 32` other than tab, newline, carriage return) and escapes `&`, `<`, `>`, `"` and `'`.
- Every numeric input is checked with `math.is_finite` before range finding or formatting, so `nan` and `inf` never enter SVG attributes and empty or non-finite inputs fall back to a valid SVG frame.
- `line` splits polylines across non-finite gaps and renders single-point segments as `<circle>`. `pie` renders a single positive slice as `<circle>` so a full `2*pi` arc does not collapse.
- `scatter_3d` and `surface_3d` normalize coordinates to `[-1, 1]^3`, build view and perspective matrices with `std.vector`, skip points with `clip.w <= 0.0001`, and depth-sort with a merge sort before emitting SVG elements.

## Collections (`std/collections.pn`)

- `Set<T>` keeps one copy of each value in hash buckets. The bucket is FNV-1a of the value's text and the match is `==`. `to_list` is the insertion order. `insert` and `remove` say whether the set changed.
- `BTreeMap<K: Ord, V>` is a 2-3-4 tree: order 4, at most 3 keys in a node, stored as a pool of nodes addressed by index. `range` includes both ends. A second `insert` of the same key replaces the value and does not change `len`.
- `Deque<T>` is a circular buffer of `T?` that starts empty and doubles from 8. `push_front`, `push_back`, `pop_front` and `pop_back` are amortized O(1).
- `BitSet` packs bits into `[u64]`. `len` is how many bits can be addressed. `count_ones` is how many are set. `test` is a reserved word, so the probe is `test_bit`. `union_with` and `intersect_with` update the receiver; a missing bit counts as unset.
- `RingBuffer<T>` never grows. `push` returns false when the buffer is full and does not drop the oldest value. A capacity of 0 is empty and full at the same time, and every `push` fails.
- `PriorityQueue<T: Ord>` is a binary heap. `new_min` yields the smallest value first and `new_max` yields the largest. Equal values stay in either order.
- `RangeIter` walks `start .. end`, the same half-open range as `for`. `SliceIter` walks a list from the front. `next`, `collect`, `count` and `fold` consume what has not been taken yet.

## Algorithms (`std/algo.pn`)

- `sort_by` evaluates `key` once per item and runs a bottom-up merge sort over indices, preserving the order of equal keys in `O(n log n)` time.
- `PriorityQueue` stores parallel `priorities` and `values` lists so no wrapper struct is needed; `Queue` tracks a `head` offset and compacts when at least half of a buffer of 32+ items has been popped.
- `Set<K: Key>` wraps `Map<K, bool>`. `primes` uses `p <= limit / p` and bounds checks before `m += p` to avoid integer overflow.

## Complex numbers (`std/complex.pn`)

- `Complex` holds two `f64` fields (`re`, `im`). `div` uses scaled components to avoid overflow on large or small operands, `sqrt` chooses the stable half-angle formula by sign of `re` to prevent cancellation, and `to_text` normalizes `-0.0` to `0.0`.

## Big integers (`std/bigint.pn`)

- `BigInt` stores `sign` (`-1`, `0`, `1`) and little-endian base-`10^9` limbs in `[i64]`, trimmed so zero is always `sign = 0` with an empty list and `a * b + c` never overflows `i64`.
- `from_i64` peels base-`10^9` remainders directly without negating `n`, so `i64.min_value()` never overflows.
- `div_mod` uses truncated division matching `i64` signs and finds each base-`10^9` quotient limb by binary search (`0..BASE`), avoiding normalization edge cases.

## ODEs and integration (`std/ode.pn`)

- `rk4_step`, `rk4`, and `rk4_path` implement classic 4th-order Runge-Kutta over `[f64]`, returning `.None` if `y` is empty, `steps < 1`, any coordinate or bound is non-finite, or `f` returns a list whose length differs from `y`.
- `simpson` evaluates composite Simpson's 1/3 rule and requires finite bounds and an even `steps >= 2`.

## Cryptography (`std/crypto.pn`)

- `sha256` and `hmac_sha256` do all 32-bit word operations in `u64` masked with `0xFFFFFFFF` (`MASK32`) so additions never overflow in Pranish. `hmac_sha256` runs over raw `[u64]` bytes internally so keys longer than 64 bytes hash to 32 raw bytes and inner digests feed directly into the outer hash without UTF-8 conversion.
- `equal` XORs the byte lengths and scans `b` while masking missing bytes of `a`, accumulating differences with `|` rather than returning on mismatch.
- `base64` and `from_base64` follow RFC 4648 with strict length, alphabet, `=` padding and canonical trailing-bit checks; `from_base64` validates UTF-8 on the decoded bytes and turns each scalar into text with `sys.from_code`, failing with `ParseError` on invalid input.
- `token` delegates to `sys.random`, which reads 32 bytes from `/dev/urandom` or `BCryptGenRandom`.

## TOML (`std/toml.pn`)

- Uses a flat `[Node]` arena during parsing (`values` for leaf values, `children` for subtable indices, `keys` to keep insertion order, `explicit` to distinguish `[a.b]` creating `a` implicitly from an explicit `[a]` header) and builds the nested `Toml.Table` tree once at the end in `build_table`, avoiding map mutations through nested borrows.
- Enforces single-line strings and single-line flat arrays; unsupported TOML features (`"""`/`'''`, multiline or nested arrays, `{ ... }` inline tables, `[[...]]`, dotted keys `a.b = 1`, dates/times, `inf`/`nan`, and `0x`/`0o`/`0b` integers) and bare `\r` or duplicate definitions fail with `TomlError.Invalid(str, i64)`.
- Table header nesting is capped at `MAX_DEPTH` (`200`) to bound `build_table` recursion.

## Time (`std/time.pn`)

- `DateTime`, `Weekday`, and `Clock` are implemented in Pranish on top of `sys.now_ms`, `sys.sleep_ms`, `sys.mono_ns`, and `sys.local_offset_s` (`pn_now_ms`, `pn_sleep_ms`, `pn_mono_ns`, and `pn_local_offset_s` in `runtime/pranish.h`). Local time helpers (`local_offset_seconds`, `local_offset_at`, `from_unix_local`, `now_local`, `DateTime.now_local`, and `DateTime.to_local`) apply the host timezone's UTC offset at the given Unix timestamp.
- Calendar conversion between Unix days and UTC `(year, month, day)` uses Howard Hinnant's proleptic Gregorian formulas with `floor_div` and non-negative remainder so negative timestamps before 1970 work without overflow.
- `parse` validates exact `"YYYY-MM-DD HH:MM:SS"` layout and `days_in_month` (400-year leap rule: 2000 is leap, 2100 is not), failing with `ParseError.Invalid`. `Clock` reads `sys.mono_ns` (`CLOCK_MONOTONIC` on Linux/macOS, `QueryPerformanceCounter` on Windows) so elapsed durations never go backwards.

## Browser UI

- `std/ui.pn` builds a fixed set of HTML controls over `std.http`. Caller text and attributes go through `http.escape`; pictures are generated SVG with escaped text. `KEEPER` is the one script of the page: it sends what is typed to `/<secret>/draft` and fills the fields again. A draft holds the starting value beside the typed one, so a field the program changed is left alone. It is cleared at the next `wait` or `close`, not at the press, so a program that dies while handling a button loses nothing.
- `std/draft.pn` keeps one file per name (the SHA-256 of the name) and the version before it. `pn_save_file` in `runtime/pranish.h` writes `.part` and renames it over the file.
- Every open socket has a send lock in the runtime: two tasks never mix their frames, and a socket is closed only when no task is writing to it.
- A scope joins its finished tasks only when its list is full, and grows the list only then; `compiler/fuzz/steady.py` watches this.
- `src/lint.rs` holds `pranish lint` and `pranish audit`. Lint reports only what is surely worth changing; an `if` inside an `else if` chain is left alone.
- `src/recover.rs` keeps the file from before `pranish fmt` and swaps it back for `pranish recover`.
- A window binds to `127.0.0.1` on a free port, opens the browser through `std.process`, and keeps a system-random form secret. Every request must have the exact window `Host`; form submissions also need that secret and a known button. Returned values contain only declared fields, not the secret or button.
- `Window.wait` serves a screen and returns one button press. The redirect after a press lets a later `wait` serve the next screen; `Window.close` answers that pending redirect before closing the listener.

## Editor support

- `lsp.rs` reads and writes its own JSON. It checks the unsaved text with the same loader and checker as `pranish check`, then builds an index of names, places and members from the result. Positions are counted the way editors count them. A leading byte order mark is dropped, as when a file is loaded. Errors from imported files are moved to the `import` line that leads to them; their warnings are left out. `tools/test_lsp_diagnostics.py` drives `pranish lsp` over stdio and is part of `tools/check.sh`.
- `editors/vscode/client.js` sends the text before a question only when it has changed, and starts the server again if it stopped.
- `std/tensor.pn` keeps a matrix as a list of rows. `std/nn.pn` gives every layer and loss its own backward function; `tests/run/nn.pn` compares each of them with a slope measured by moving one number a little.

## Libraries for other languages (`export.rs`)

`build --library` compiles without `main`. `export::api` picks the `pub fn` of the first file that can cross a C boundary and names the rest. `wrappers` writes one C function for each: it copies texts in, runs the Pranish function inside the same jump used by `test`, and keeps the message for `NAME_error`. `header` writes the C header. The constructor seeds hashing and makes the constants. The runtime is built with its thread-safe parts, because the caller may use many threads. A panic inside a task that the library itself started still ends the process.

## Tasks (`scope`, `spawn`, `Mutex`, `Channel`, `Atomic`)

- The rule that keeps tasks free of data races: a task owns everything it gets. Arguments are cloned (or moved with `take`), a `spawn` block copies what it uses, and changing a copied value is refused (`need_mut`, `E0152`). The only shared mutable things are inside `Mutex`, `Channel` and `Atomic`, which synchronize themselves.
- `Checker::sendable` lists what may cross into a task. A generic value, `db.Db`, `http.Request`, `ui.Window` and C pointers may not. `http.Server` may, which is how several workers share one listening socket.
- `held` is set inside `with`, where leaving or starting tasks is refused (`E0154`), so the C code can take and give the lock in a straight line.
- `spawn` becomes a struct `S{n}` holding the task header, the result and the arguments, plus `Run{n}` and `Drop{n}`. The header is counted twice: once for the scope, once for the `Task` value. A `pn_scope` with a cleanup attribute joins the threads on every way out of the block, and tracks parent-child scope links via thread-local `pn_cur_scope`. Finished tasks are joined early when the list is full, so their stacks do not pile up.
- Cooperative cancellation: when a fallible task finishes with `!ok` (setting `t->failed`), or when `cgen::fail_with` fails out of a `scope` body, `pn_scope_cancel` marks the scope and its child scopes cancelled under `pn_cancel_lock` (strictly ordered before any `pn_chan->lock`) and wakes any blocked channel waiters (`pn_waiter`) via `pn_cond_wake` with no busy waiting. Cancelled `pn_chan_recv` returns `false` (`.None`); cancelled `pn_chan_send` returns `false` so the generated `{m}_send` wrapper drops the unsent owned value once. `std.task` (`task.cancelled()`) calls `pn_cancelled()`, which expands to `false` when `PN_THREADS` is not defined.
- `Atomic` (`pn_atomic`) holds a reference-counted `int64_t` accessed with `__ATOMIC_SEQ_CST` operations; `pn_atomic_add` checks overflow with `__builtin_add_overflow` before swapping and calls `pn_overflow_i` on overflow.
- A block's captured values are moved out of its environment into locals when it runs, because a task runs exactly once.
- `#define PN_THREADS` is written only for programs with tasks, locks, channels or atomics. Then reference counts are atomic, the print buffer, the web client and the test jump are per thread, and `-pthread` is passed to the C compiler. A text block remembers the thread that made it (`by`), and only that thread may append to it in place.
- `runtime/threads.h` uses pthreads, or Win32 threads and `SRWLOCK` on Windows. The Windows side has not been run.
- Check with `PRANISH_CFLAGS="-fsanitize=thread -w"`.
- A listening socket is known by its number in `pn_socks`, the same as for `std.net`. With tasks on Mac and Linux the listening socket does not block, and `pn_next_client` looks every 0.1 seconds, so `close()` from another task wakes the waiting ones. Closing a socket alone does not wake `accept` on macOS.

## Tuples

- Tuple types `(A, B)` reuse `DefKind::Struct` via `Info::tuple_base(arity)` (`tuple: true`, fields `"0"`, `"1"`, ...), so generics (`Info::instance`, `subst`, `applied`), ownership (`moves.rs`), and C drops/clones/equality (`cgen.rs`) share the struct machinery. Only `Info::show`, `check::field`, `check::same`, `cgen::helpers` (`show_`), and `lsp.rs` branch on `Def::tuple`.
- `lexer.rs` disables float scanning directly after `.` so chained tuple projections such as `t.0.1` lex as `.`, `0`, `.`, `1`.
- `SK::Let` holds a `Target` (`One` or `Tuple`), which `check::bind_target`, `moves::fresh_target`, and `cgen::collect_target` unpack while moving owned parts via `PN_TAKE` inside a scoped temporary block.

## Without an operating system (runtime/bare.h)

`cgen::bare` runs the normal generator but puts `bare.h` in front instead of `pranish.h`, writes only the type bodies (`plain_defs`), and replaces `main` with `pn_kernel`. `gaps` then reports every type that needs the heap and every `pn_` function the program calls that `bare.h` does not define, so a new runtime function is refused without being listed anywhere. `memcpy` and `memset` are in `bare.h` because a C compiler may call them on its own.

## Packages (`package.rs`)

`pranish.toml` sits next to the main file. `[package]` gives `name` and `version`. `[dependencies]` gives lines `name = { path = "../folder" }`. The path is relative to the toml that writes it, and it must be a folder on this computer. A URL, a git address or any other remote name is refused (`E0161`). Other sections, including anything that looks like a script, are ignored and never run. A dependency folder needs its own `pranish.toml`, and the name there must match the name in the dependency line. Packages may depend on packages. The walk remembers the folders already on the chain; meeting one again is `E0162`. The same package reached by two paths is kept once.

`import name` from a file reads `lib.pn` in a direct dependency of that file's package (the program's toml for the main folder). `import name.part` reads `part.pn` there, and a longer tail uses folders the way `import forms.login` does. Inside a package, a name that is not a dependency is still a `.pn` file in that package's folder. The program's own files stay relative to the main file's folder, as before. The cache key of a local file is its canonical path, so two packages can both have a `helper.pn`.

`pranish lock FILE` rewrites `pranish.lock` beside `FILE`. The program itself is not an entry. Each dependency, including nested ones, is one block sorted by name:

```
[[package]]
name = "money"
version = "0.2.0"
path = "../money"
sha256 = "..."
```

`path` is relative to the main file's folder, with `/`. The SHA-256 is computed in `package.rs` with no crate. The bytes are, for every `.pn` file under the package in sorted relative-path order: the relative path in UTF-8 with `/`, a zero byte, the file bytes, a zero byte. Symlinked directories are not walked. `check`, `run`, `build` and `test` hash the packages again when `pranish.lock` exists. Any difference is `E0163` and tells you to run `pranish lock` again. `E0160` is a toml that does not match this shape. Explanations are in `explain.rs`.

- `selfhost/packages.pn` does the same for the self-hosted compiler: manifest rules, the dependency walk, error codes and a byte-identical `pranish.lock`. It finds files with `/usr/bin/find` and resolves paths as text, so symlinked folders are not followed the way `canonicalize` follows them. A module of a package gets the prefix `name` or `name_part`. `tools/test_selfhost_packages.py` compares both compilers.

## HTTPS (runtime/tls.h)

The TLS library is loaded while the program runs, like SQLite, so programs that do not use it need nothing. Pranish writes no encryption of its own. A secured socket keeps its TLS object beside the file descriptor in `pn_socks`; `net_send` and `net_take` reach it through the `pn_tls_hooks` table, so `pranish.h` does not know about TLS. Each object has a use count and a lock because a `Conn` can be given to a task: closing while another thread reads only marks it, and the last user frees it. The handshake runs outside the shared lock. Certificate and name checks are always on, TLS 1.2 is the lowest version, and an end without the TLS goodbye is an error, so a cut answer is not taken as complete.

## Arenas and handles

- `SK::Arena(name, block)` binds `name` to `Ty::Arena(Ty::Unit)` until the first `add(value)` or `Arena<T>` parameter resolves its element type; a second element type fails with `E0101`.
- `Ty::Arena` is non-`copy`, non-`sendable`, cannot be stored, returned, cloned, assigned, or passed with `take` (`E0156`), and may only be created by `arena NAME { ... }` or borrowed via `Arena<T>` / `mut Arena<T>` parameters.
- `Ty::Handle<T>` is a `copy` struct `{ uint64_t arena; int64_t i; }` (`holds` is false). `pn_arena_id()` assigns a unique non-zero sequence number to each arena block, and `pn_arena_at()` checks both arena ID and bounds before indexing (`A_{m}` holds `{ T *p; int64_t n, cap; uint64_t id; }` and frees every element via `PN_OWN(drop_A_{m})` on every exit from the block).

## Shared and weak references

- `Ty::Shared(T)` and `Ty::Weak(T)` are non-`copy`, non-`sendable` (`E0151` directs callers to `Mutex` or `Channel`), and `holds` is `true`. `Shared.new(v)` and `.set(v)` move their argument in `moves.rs` and `cgen.rs`.
- Both wrap a pointer to `struct Sh_{m}_box { int64_t strong, weak; bool lent; {c} v; }` emitted after `define()` so self-referential structs compile in C. `weak` starts at `1` for the strong group: dropping `v` runs when `strong` hits `0`, and `free` runs when `weak` hits `0` afterward so a `Weak` inside `v` cannot free the box mid-drop.
- `Shared.with` shares `EK::With` with `Mutex` and uses `pn_lend_guard` (`PN_OWN`) to clear `lent` on exit; `get`, `set`, and re-entrant `with` panic when `lent` is `true`.
- `Info::has_shared_cycle` detects static type cycles through `Shared` so `==`, `!=`, and `list.contains` (including instantiated generics) are refused with `E0102` (except `.None` comparisons on `Opt`). `show_` tracks active box pointers in thread-local `pn_showing` to print `Shared(<cycle>)` without looping.

## Debugging

A debug build uses `-O0` and `-gno-column-info`, so a source line is one stop. Each statement is one C line under its `#line`, and in a debug build the closing brace of a block gets its own mark, so freeing at the end of a block is not counted to the last statement. Variables are named `name_number` only in a debug build; elsewhere they keep the `v` prefix. `editors/vscode/pranish_lldb.py` tells lldb how to show `pn_str` and the list types; the compiler carries the same file for `pranish debug`. The editor uses `lldb-dap` itself: `debug.js` only builds the program and hands over its path, and `debug_session.js` speaks the protocol in the test.

On a Mac with Developer mode off, `debugserver` asks for a password (`system.privilege.taskport.debug`) and stays blocked until someone answers; the permission lasts 10 hours. This once left the debug tests hanging. So the tests never wait without a limit: `within` in `tests/suite.rs` and `session` in `editors/vscode/debug_session.js` stop the debugger and every process under it when the time is over, and fail with that explanation. Unattended runs need `sudo DevToolsSecurity -enable` once, which is the owner's choice. `pranish debug` and the editor itself set no limit, because a person is there to answer.

## Fixed arrays

- `Ty::Array(T, N)` and `TyExpr::Array(T, N, span)` represent `[T; N]` (`1 <= N <= 4096`), and `EK::Repeat(val, count)` represents `[val; N]`. `check.rs` validates the size `1..=4096` (`E0157`), element count on array literals (`E0123`), constant indices (`const_index`, `E0158`), and refuses `push`/`pop`/`insert`/`remove`/`clear` (`E0100`, suggesting a list).
- `Ty::Array` is non-`copy` and `holds` is `true`, so ownership (`moves.rs`), bounds checks, `for` loops, `.len()`, `==`, `.clone()`, and `show_` in `cgen.rs` use the same `{ T *p; int64_t n, cap; }` layout as lists without `PN_LIST` growth helpers.

## Multiline text

- `lexer.rs` lexes `"""` followed by `\n` or `\r\n` up to a closing line `[ \t]*"""` as `Tok::MStr(prefix, segs)`, storing `(line_text, source_offset)` pairs after removing the closing indentation and rejecting non-empty lines with less indentation (`E0021`).
- `parser.rs` processes both `Tok::Str` and `Tok::MStr` through `parts_from`, mapping byte spans inside escapes and `${...}` back to exact source offsets. `fmt.rs`, `words::translate`, and `lsp.rs` (`in_code` tracks `"""` blocks) keep multiline text as written.

## Web (`std/http.pn` and `std/web.pn`)

- `std/http.pn` adds `request(method, target, headers, body)` (for building requests without a socket, `id = -1`), `Request.header(name)` (case-insensitive lookup), `Request.reply_with`, and `Request.redirect_with` (appending validated extra response headers while skipping framing headers and stripping CR/LF), and joins duplicate `Cookie` headers with `; `.
- `std/web.pn` wraps `Html` with a private `code` field so callers cannot build unescaped HTML without calling `web.raw`. `safe_url` rejects ASCII control bytes (`< 32`, `127`) before extracting the scheme so `java\tscript:` cannot bypass the scheme check, and only permits `http`, `https`, `mailto`, or relative paths. `safe_attr_name` and `safe_tag` block `on*`, `srcdoc`, and active tags (`script`, `style`, `iframe`, `object`, `embed`, `base`).
- `Sessions` stores `SessionEntry` values in memory with `expires_ms`, prunes expired entries on `open_at`, generates both session IDs and CSRF tokens via `crypto.token`, requires 64 lowercase hex digits plus an active unexpired entry before reusing a cookie, and compares CSRF tokens in constant time with `crypto.equal`.
- `parse_multipart_with` validates the boundary, caps total body bytes, part count, and per-part bytes, rejects truncated headers, bodies, or closing boundaries, and strips directory components, control characters, and leading dots via `safe_filename` so client filenames never pass through unchanged.

## WebSocket (`std/socket.pn`)

- `runtime/pranish.h` adds `pn_upgrade`, `pn_net_send_raw`, and `pn_net_recv_raw` (alongside `pn_leftover` in `pn_accept` so pipelined bytes after `\r\n\r\n` are preserved into `pn_socks` without changing `pn_accept`'s HTTP path), exposed via `sys.upgrade`, `sys.send_bytes`, `sys.recv_bytes`, and `sys.bytes_to_str` in `check.rs` and `cgen.rs` (plus `net.Conn.send_bytes` / `receive_bytes` and `http.Request.upgrade`). `pn_upgrade` clears `SO_RCVTIMEO` so idle WebSocket connections do not time out while keeping `SO_SNDTIMEO`, and `pn_net_close` shuts down plain sockets before closing so blocked readers wake up across tasks.
- `std/crypto.pn` adds `sha1_bytes`, `sha1`, `base64_bytes`, and `from_base64_bytes` on `[u8]` (sharing base64 encode/decode logic with `base64`/`from_base64`).
- `std/socket.pn` separates pure byte framing (`encode_frame`, `encode_masked_frame`, `encode_close`, `decode_frame`, `decode_messages`, `decode_close`) and handshake validation (`accept_key`, `same_origin`, `accept_with`, `accept`) from socket I/O. `decode_frame` checks reserved bits, opcode, mask requirement, control-frame invariants, minimal/non-negative length encoding, and `plen <= max_bytes` before allocating any payload list, and `Socket.receive` shares the `Assembler` state machine with `decode_messages` while sending the matching close frame (`1002`, `1007`, or `1009`) before closing on protocol errors. `Socket` and `Sender` hold only sendable values so live connections run in `spawn` tasks (`examples/chat_web.pn`).

## Random numbers and regular expressions (`std/random.pn`, `std/regex.pn`)

- `std/random.pn` implements `xorshift128+` (`Rng`) seeded from `SplitMix64` (`Rng.seeded`) or 32 bytes of `sys.random` (`Rng.fresh`, falling back to clock/monotonic entropy). `Rng.int` handles reversed bounds and full `i64` ranges using unsigned two's-complement bit conversions (`bits`/`from_bits`) with rejection sampling to avoid modulo bias.
- `std/regex.pn` compiles patterns into Thompson NFA bytecode with `KIND_SAVE` slot instructions (`0` for match start, `2 * g` / `2 * g + 1` for capture group `g`, skipping slots on `(?:...)`). `matches`, `find`, and `find_all` run the slot-0-only `run` path unchanged; `captures`, `captures_all`, `replace`, `replace_all`, and `split` run `run_caps` (cloning capture arrays at `KIND_SPLIT` and `KIND_SAVE` while keeping leftmost-first priority order via `seen[pc] == stamp`) and return `Match` with byte offsets (`start`, `end`) and `groups[0]` = full match. `expand_replace` expands `$0`..`$9` and `$$` in replacement text.

## Selfhost native bootstrap (`selfhost/*.pn`, `tools/selfhost_bootstrap.py`)

- `selfhost/main.pn` bundles imported modules into one AST arena (`load_combined_ast`). Functions of an imported module get a `prefix__name` rename only when they have no owner (methods keep their names) and only calls to functions defined in that module are renamed; plain names are never renamed to function names, so locals that share a name with a function stay intact. `transform_target` copies tuple sub-targets into the destination arena. `--dump-ir` uses the same bundled tree, so unresolved imported calls show up there exactly as in the native build.
- `collect_modules` also bundles `std` modules from `compiler/std`, found in the folder given with `--std`, then by walking up from the entry file (then `./compiler/std`); when neither has it the build stops with E0109. The compiler reads no environment variable, so it can still be built for x86_64 and Windows. A `module.name` that the module does not have stops with E0100 (`refuse_unknown_members`), and a variable with the name of a module stays a variable (`mark_shadowed`). `fs`, `io`, `env`, `log`, `task`, `math` and `process` stay built into `ir.pn`. `std.sys` is the Pranish source in `std_sys_source`: `bytes_to_str`, `from_code`, `quote`, `url_decode`, `random`, `now_ms`, `mono_ns`, `sleep_ms` and `local_offset_s`, the last five through libSystem and so arm64 macOS only. `db_open`, `db_run`, `db_close` and `metal_available`, `metal_device_name`, `metal_matmul` live in `compiler/std/native/db/sys.pn` and `compiler/std/native/metal/sys.pn`; `collect_modules` adds them to the `sys` module when `std.db` or `std.tensor` is imported (arm64 macOS only). They call `libsqlite3`, `libobjc` and Metal through `__c_` imports, which `emit_macho_linked` binds to the right library (`import_library`, `import_symbol`), and use the `__x_` helpers in `selfhost/arm64.pn` for `f32` bits, `double` arguments and results, and `snprintf`. Metal builds the device and pipeline again on every call, so it is slower than the C runtime. The other `sys` functions (sockets, `gpu_name`, `gpu_run`, SIMD, event loop) are missing and trap. Integers are 64-bit words. `selfhost/ir.pn` records the integer width of variables (`widths`) and derives that of an expression (`int_kind`). From it, `+%`, `-%`, `*%` narrow the result to the width, `+|` and `-|` clamp to its range, and `u64` compare, divide, remainder, right shift and printing use the `__rt_u64_` helpers of `rt_int_src`, which is added only when a program calls them.
- `cli_mode` in `selfhost/main.pn` accepts a flag only with its exact argument count and returns an empty string otherwise, which makes `main` print the usage text and exit 2. `friendly` turns `check <file>` and `build <file> [-o <out>]` into those flags. `tools/test_selfhost_alone.py` runs the compiler outside the checkout with no `PATH`.
- `selfhost/ir.pn` lowers every value to one 64-bit word. Structs use 8 bytes per field, vectors a 24-byte header, strings a pointer with an 8-byte length before it, enums boxed cells with the tag at offset 0 (tags are global per variant name, `None` is 0 and a null pointer), tuples boxed cells tracked by tags such as `(i64,str)`. Methods are dispatched by receiver struct (`find_method`, `method_for_call`) with the receiver as first argument. `match` goes through `lower_match` and `lower_pat_test` (or-patterns, guards, `Some`/`None`, payload bindings); value `if` arrives as a match with `.Then`.
- `print` with one scalar argument uses `print_i64`, `print_bool` or `print_str` directly. With several arguments, none, or a list, `lower_print_line` turns each value into a string (`show_value`), joins them with one space and prints once. Lists of `i64`, `str` and `bool`, also nested, are formatted by `__rt_list_to_str` in the runtime prelude; strings inside a list are quoted and escaped. The list kind comes from the struct name (`[]i64`, `[]str`, `[]bool`, `[][]i64`). A `const` is lowered again at each use; `ConstDef.sn` keeps its list kind.
- `.remove(x)` shifts a list (`__rt_vec_remove`, exit 101 out of range) when the receiver is tagged `[]...` and takes a map key otherwise, returning the value or `None`, so every list type needs a tag; element types without their own are `[]?`. Lists also have `get`, `pop`, `insert`, `reverse`, `clear`, `sort` (`[str]` sorts by bytes) and `contains` (compares values); maps have `values`, `clear` and `m[k]` read, write and compound write (a missing key exits 101). `list.pop`, `list.get` and `map.remove` use the smallest `i64` for `None`, so `??`, `let ... else`, `match` and printing tell an empty result from zero. `let ... else` asks the same presence test as `??` (`map.get`, `parse_i64`, `find`). `str.len()` counts characters.
- A type is named by a tag: `i64`, `str`, `bool`, a struct or enum name, `[]T`, `(A,B)` or `{K,V}`. For every aggregate tag that is printed, compared, searched or deep-cloned, `gen_type_src` writes `__rt_show_N`, `__rt_eq_N`, `__rt_clone_N` (and `__rt_has_N` for lists) as runtime source, `N` being the index in `ctx.types`. Lists of `i64`, `str` and `bool` still print through `__rt_list_to_str`.
- `.clone()` is deep only for `let b = a.clone()` where `a` is a `var` or `mut` binding. Every other clone copies one level, because native programs never free memory and deep copies of the compiler's own tables do not fit its heap. So a nested change after `x.field.clone()` or a clone passed straight into a call can still be seen through both values, unlike the Rust compiler.
- A `mut` parameter of type `i64`, `str`, `bool` or an enum is passed as a one-word cell: the callee copies it in, writes it back at every return (`emit_ret`), and `emit_user_call` stores it into the caller's variable, field or element.
- `ir.pn` builds one `LowerCtx` per program and `lower_func` resets the per-function fields. List literals and `clone` reserve exactly their length and `__rt_vec_push` grows from 4; `__rt_str_join` allocates once. All three exist to stay inside the heap: when stage 1 dies with SIGSEGV while building stage 2, the heap is full.
- Generics in `selfhost/ir.pn` are monomorphized while lowering. `prep` walks an expression before it is lowered, binds the type names from argument tags and the wanted type, and rewrites the call, the `Box.new` owner or the struct literal to the instance name (`keep<i64>`, `Box<str>`); `ensure_struct` adds the layout and the methods of a struct instance. Instances are lowered after the ordinary functions, with the template's type nodes rebound for that time. Generic enum payloads, methods with their own type parameters and generic functions used as values are not covered. The self-compiled compiler shares nested structs on `clone`, so `renamed` builds a new `Func` instead of editing a copy. `tools/selfhost_bootstrap.py` runs parity with the Rust-built stage 0 only, so check a change here with stage 2 too (`tools/selfhost_dogfood.py`).
- A function value in `selfhost/ir.pn` is a pointer to a cell: the code address at offset 0, then one word per captured variable, copied when the value is made. `settle` types lambdas before lowering and gives the tag `fn(params)->ret`; `lower_closure` builds the cell and queues the body, which `drain_lambdas` lowers as a function taking the cell as `__env`, while the type bindings of the surrounding instance are still in place. A named function used as a value goes through a `__ref_name` thunk. Calls through a value are `call_ind`. For a generic function `unify_args` types the other arguments first and the lambdas after them.
- `+%`, `-%` and `*%` in `selfhost/ir.pn` lower to the plain 64-bit add, subtract and multiply, and `fold_op` folds them with wrapping. `u64` is not a separate tag: `uint_slots` marks `u64` variables and parameters, and `is_u64_expr` follows them through constants, struct fields, casts, arithmetic, `??`, `u64.from` and functions and methods that return `u64`. For those `lower_unsigned` builds unsigned `/`, `%`, `>>` and ordering from signed operations, so no backend needs a new instruction. Printing and `u64` held in enum payloads, closure results or tuples that are not written as a literal are still treated as signed.
- Arithmetic checks in `selfhost/ir.pn` are made only by `lower_program_checked`, which `main.pn` uses for every output; `lower_program` keeps plain ops for the `test` blocks. `lower_checked` picks the type with `arith_kind` and calls the `__rt_ck_` helpers of `rt_int_src` for `+`, `-`, `*`, negation, `/`, `%` and shifts; the runtime source itself is never checked. A divisor or shift amount written as a safe literal needs no call. `rt_die_src` writes the message to stderr on arm64 and prints it to stdout on the other targets, which have no libc. A value whose type is not inferred is checked as `i64`, so a narrow one overflows only at the `i64` limits, and a `u64` from an enum payload, a generic function or an unannotated lambda parameter panics when it crosses the `i64` maximum. The panic has no file and line yet. `fold_op` and `optimize_func` fold with wrapping and leave unsafe divisions and shifts unfolded.
- Approximations that remain: `?`, `fail` and `catch` follow only the success path, `log.*` writes to stdout, and `Some(0)` is kept apart from `None` only for a plain `i64?` in a variable, parameter, struct field or return value, where `None` is stored as the smallest `i64`; stored list elements, enum payloads, tuple parts and other integer optionals still cannot tell them apart.
- Optionals in `selfhost/ir.pn` have two forms. `i64?`, `f64?` and `bool?` are one word in which the smallest `i64` means `None` (`opt_slots`, `FieldLayout.opt`, tags that start with `?`). A value below that word plus 2^48 could be mistaken for the marker or for a box, so `__rt_box` puts it in an 8-byte heap cell and the optional holds the cell address with the top bit set. This covers the smallest `i64`, `-0.0` and a few tiny negative floats. `__rt_unbox` reads the value back and leaves `None` as it is. Every path that makes an optional from a plain value must box once (`lower_opt`, `opt_wrap`, the runtime functions that return list, map and channel items), and every path that reads the value must unbox. Boxes are not freed. A function used as a value boxes its optional arguments and unboxes its result in its `__ref_name` thunk. Every other optional is a null pointer (`ref_opts`, shapes that start with `~`). `show_value` asks `ref_opt_tag` for the second form, so `${...}` prints `None` for it, and the generated record and quoted text printers accept a null pointer. Enum payload tags keep the shape, and a `match` binding takes the form from it. Inside `[i64?]`, `[f64?]` and `[bool?]` a `None` is still stored as 0. `f32` is lowered like `f64`: it is computed and printed with double precision and is not rounded to single precision, so results differ from the C runtime when a value is not exact in `f32`.
- `selfhost/ir.pn` lowers `ptr_of`, `ptr_from`, `ptr_addr`, `ptr_offset`, `ptr_read`, `ptr_write`, their volatile forms and `addr_of` (`lower_address`, `lower_ptr_call`). A pointer is the address of a 64-bit cell: a local variable or a struct field. A struct value is already its address. `ptr_offset` steps one cell, and a read or write of a narrow integer type uses the whole cell, so this is not a byte view of memory. `SlotAddr` gives the address of a stack slot; a function that has one keeps those slots out of registers (`addressed_slots`) and does not forward stored values to later loads. Only arm64 supports it, `x86_64.pn` and `pe64.pn` trap. `addr_of` of an array element, the `volatile_*` calls and the sized `ptr_read_*` and `ptr_write_*` calls are not lowered yet.
- An `f64` in `selfhost/ir.pn` is its IEEE bit pattern in an ordinary word. One op, `Float(kind, a, b)`, covers arithmetic, negation, `sqrt`, `floor`, `ceil`, `trunc`, `round`, `abs`, `min`, `max`, comparisons, the `int` conversion and the truncating `toint` conversion; `selfhost/arm64.pn` moves the words to `d0` and `d1` for it, while `x86_64.pn` and `pe64.pn` trap on it. Int literals are converted where a float is expected (`lower_float`, `lower_tagged`), and `as f64` converts an integer value. `__rt_int_from_f64` backs `i64.from` and the narrower `from` on a float, and returns the none sentinel for a fraction, NaN or a value out of range (`u64.from` on a float is not handled, `?` and `catch` do not see the failure, and `i64.min_value()` as a float reads as `None`). `f64_bits` builds literal bits with float arithmetic. Printing and `f64.parse` live in the runtime prelude and use exact decimal digits (`__rt_dec`), so output matches the C runtime. `__rt_parse_f64` returns the none marker on failure and a boxed word for `-0.0`; `lower_float_parse` unboxes it after the error test. `x86_64.pn` and `pe64.pn` can parse only zero, because the parser needs float arithmetic. The prelude parser takes at most 400 characters, so a longer float literal compiles to 0 in the self-compiled compiler. Of `math`, `sqrt`, `floor`, `ceil`, `trunc`, `round`, `abs`, `min`, `max`, `pi`, `e`, `is_nan` and `is_finite` work (`abs`, `min` and `max` also on integers). `pow`, `atan2`, `hypot`, the trigonometric, exponential and log functions and `cbrt` call libm through `__m_name` trampolines, which `selfhost/arm64.pn` emits to move the two words to `d0` and `d1`; other targets still trap on them.
- Errors in `selfhost/ir.pn` travel through a one-word error cell. A function with `fails` takes the cell as a hidden last parameter and writes the error into it; a function without it makes its own cell in the entry block. The cell is zero unless an error is on its way out, so `catch` and `??` clear it. `fail_tag` says which calls can fail and names the error type, and a set of several types gets one joined enum such as `MarksError|ParseError`. An error that leaves `main` is written to `/dev/stderr` and ends with code 1. Only user functions and `i64.parse` report errors; `fs` calls and `f64.parse` do not yet with `?` or `catch`.
- `arena` in `selfhost/ir.pn` is a list header of four words (length, capacity, items, id) tagged `@Elem`. A `Handle` is one word, `id * 2^32 + index`; `__rt_arena_slot` stops with code 101 on a handle of another arena or an index outside it, without printing the message of the C runtime. The id counter is at offset 32 of the heap globals. Header and item buffer come from `__rt_malloc` and are freed when the block is left; the values the items point to are not freed, as everywhere in selfhost. An arena written without a type learns it from its first `add` or from the parameter it is passed to. `pe64.pn` emits nothing for `HeapBase`, so arenas do not work on Windows output. It also emits nothing for `PrintBool`, so `print` of a single `bool` writes nothing there.
- Concurrency in selfhost works on arm64 macOS only. `selfhost/ir.pn` keeps the runtime as Pranish source (`rt_sync_src`), added only when a program uses tasks, channels, mutexes, atomics or `time.sleep_ms`; it calls libSystem through `__c_` names. One process-wide mutex and condition variable serve channel waits, task completion and cancellation. A scope is `[cancelled, parent, task list]`, the current scope and current task live in two pthread keys, and `task.cancelled()` walks the parent chain. `spawn f(x)` evaluates and copies the arguments in the parent, then starts a closure; a failing task writes into its own error cell, cancels its scope, and `wait` copies the error to the caller. Scope end (join) and `with` unlock are entries in `ctx.cleanups`, so `return`, `break`, `?` and `fail` run them. Each running task bumps allocations in its own 64 MiB chunk, returned to a pool after the join, and nothing bounds-checks a chunk. `selfhost/arm64.pn` adds the thread entry, atomic helpers (`ldar`, `stlr`, `casal`), import stubs and, only for programs with `__c_` calls, a Mach-O with `__DATA` and dyld bind information (`emit_macho_linked`); other programs are emitted as before. x86_64, pe64 and wasm refuse such programs. Panics from this runtime have no line number. `Shared`, sockets and web tasks are not lowered. `tools/test_selfhost_concurrency.py` compares the run cases with their expected output. `fcntl` is variadic, and arm64 macOS reads variadic arguments from the stack, so `selfhost/arm64.pn` routes every `__c_fcntl` call through `__x_fcntl`, which puts the third argument there. Without it `O_NONBLOCK` is not set and `process.run` hangs on large input.
- `defer <expr>` works in both compilers; `tools/test_selfhost_arena_defer.py` checks the selfhost behaviour. `ctx.cleanups` holds deferred expressions and open arenas in one stack. It runs last first at the end of a block and before `return`, `fail`, a failing `?`, `break` and `continue`, after the returned value is computed. A panic, a failed `assert` and `process.exit` run nothing. A deferred expression sees the names that were visible where it was written; `?`, `return`, `fail`, `break` and `continue` inside it are refused with E0202.
- `selfhost/arm64.pn` loads string literals with `adrp` + `add` (`adr` reaches only 1 MiB and a large binary overflowed it), keeps argument strings NUL-terminated by aligning the heap pointer to 16, maps a 2 GiB heap (x86_64 and pe64 still map 1 GiB; compiling the compiler itself needs about 1 GiB), and removes an existing output file before `fs.write_text` creates it, so a rewritten signed binary gets a fresh inode (the kernel kills a signed binary that is overwritten in place). Writing to an existing file therefore breaks hard links to it.
- `selfhost/arm64.pn` allocates registers with linear scan. `compute_live` numbers instructions in block order (parameters at 0) and gives every value and every stack slot one interval. A value used in a single block is `[def, last use]`. Slots and values that cross blocks get a block-level liveness pass (bit sets, backward until nothing changes), and the interval is widened to every block where they are live in or out, so a loop-carried variable stays live from the loop head to the back edge whatever the block order. Each interval also records whether a call-like instruction (`Call`, print, file and argument runtime calls) lies strictly inside it, and a weight (uses and defs, 8 times more per loop depth, depth capped at 4). `assign_regs` walks intervals by start: x13-x15 (caller-saved, only for intervals that cross no call) and x19-x25 (callee-saved); x26-x28 stay reserved for argc, argv and the heap, and x9-x12 stay scratch for spilled operands. With no free register the interval of lowest weight among those that may take the register is spilled (a value gets a frame cell after the slots, a slot keeps its own cell). Only the callee-saved registers actually used are saved after `sub sp` and restored before each `ret`. The frame is slots + spilled values + saved registers, rounded to 16. `compile_module(m, false)` turns allocation off (every value in memory, the old code shape); the tests compare both. `alloc_consistent` checks that overlapping intervals never share a register and that call-crossing intervals never sit in a caller-saved one.
- `selfhost/arm64.pn` runs a peephole pass when register allocation is on. `compile_func` lets `emit_func` write one function into a local buffer, `peephole` compacts it, and the branch, call and string patches are moved through the returned index map. It drops `mov xA, xA`, `add` or `sub xA, xA, #0`, and an `ldr` that reloads the register just stored to the same `sp` or `x29` offset (spill cells are `sp` relative). A block start ends the reload match. `emit_mul` turns a multiply by a constant 2, 4, ... 2^62 into `lsl`; the constant is still materialised. The runtime helpers are not touched, because they use fixed branch offsets.
- `selfhost/x86_64.pn` folds while it emits, when register allocation is on. `x + 0`, `0 + x` and `x - 0` become a move, and a multiply by a constant 2, 4, ... 2^62 (either side) becomes `shl`. A constant that only a fold used is not materialised. Only values defined once count as constants. `emit_mov` never writes a move from a register to itself. `selfhost/pe64.pn` folds the same way; it keeps its own copy.
- `tools/selfhost_bootstrap.py` reports compile, native parity (19 programs checked against `pranish run`) and stage 0 to 3. Stage 1 to 3 have the same size and sha256, which is the fixed point.

## selfhost/wasm32.pn: local coalescing and peephole

`emit_wasm32` optimizes by default. `emit_wasm32_with(m, false, st)` keeps one local per value and slot, and serves as the baseline in tests.

- Liveness runs over values and slots together. Slot `s` is variable `nvals + s`.
- Two variables share a local only if their intervals do not overlap. Loop back edges extend an interval over the whole loop.
- A variable that is live at entry gets its own zeroed local. Parameters keep their parameter locals.
- A `local.set` followed at once by a `local.get` of the same variable becomes `local.tee`, or nothing when that is the last read. A value that is never read becomes `drop`.
- Liveness relies on the terminator being the last instruction of a block, which the lowering guarantees.
