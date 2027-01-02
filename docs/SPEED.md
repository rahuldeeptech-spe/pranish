# Speed

Measured on 30 December 2026 on the owner's Mac (Apple M1, 8 GB) with `python3 bench/run.py`. Each time is the best of three runs. All five programs print the same answer for each task.

Compilers: Pranish `build --release`, Apple clang 21 `-O3`, Rust 1.100.1 `opt-level=3` with overflow checks, Go 1.27.5, Python 3.13.9.

| program | language | seconds | peak memory MB |
|---|---|---|---|
| primes | Pranish | 0.07 | 22.6 |
| primes | C | 0.07 | 20.5 |
| primes | Rust | 0.07 | 20.6 |
| primes | Go | 0.06 | 23.7 |
| primes | Python | 4.33 | 33.7 |
| chains | Pranish | 0.61 | 1.4 |
| chains | C | 0.44 | 1.3 |
| chains | Rust | 0.66 | 1.5 |
| chains | Go | 0.62 | 3.9 |
| chains | Python | 42.82 | 14.6 |
| objects | Pranish | 0.13 | 2.4 |
| objects | C | 0.14 | 1.7 |
| objects | Rust | 0.07 | 2.3 |
| objects | Go | 0.13 | 10.7 |
| objects | Python | 0.61 | 18.0 |
| words | Pranish | 0.20 | 8.0 |
| words | C | 0.13 | 4.1 |
| words | Rust | 0.14 | 6.7 |
| words | Go | 0.15 | 12.1 |
| words | Python | 0.44 | 20.3 |

## What it says

- `primes`: Pranish, C, Rust and Go take the same time.
- `chains`: Pranish is 1.4 times C, and level with Rust and Go.
- `objects`: Pranish is level with C and Go; Rust is nearly twice as fast.
- `words`: Pranish is the slowest of the four compiled languages, 1.5 times C.

These are four small programs on one computer. They do not show that Pranish is as fast as C in general.
