# Pranish

A new programming language. Files end in `.pn`.

**Status: in development, not released.** The source code is not public yet. This page says what Pranish is and where it stands.

## The idea

- Memory is freed when its owner ends. No garbage collector, no lifetime annotations.
- A function says how it can fail, and the caller must handle it.
- Tasks get their own copies of data, so a data race is refused before the program runs.
- Messages in English and Hindi. Keywords can also be written in Hindi or Sanskrit.

```
fn double(n: i64) -> i64 {
  return n * 2
}

fn main() {
  scope {
    let a = spawn double(20)
    let b = spawn double(1)
    print(a.wait() + b.wait())
  }
}
```

The compiler is written in Rust with no external packages. It writes C11, and a C compiler builds the program.

## What works today

Tested on a Mac (Apple M1) and on Linux (arm64).

- Static types, generics, interfaces, function values
- Tasks, channels and locks
- Web server, SQLite database, plain HTTP client, SHA-256 and HMAC
- Libraries that Python and C can call, and calls from Pranish into C
- Editor extension with completion and error marks
- Early libraries for the graphics card (OpenCL, tried on M1 only) and small neural networks (one CPU core)

## Not there yet

- Not for production use
- No HTTPS
- Windows support is not finished
- No mobile, no operating system kernel

## Next

HTTPS, Windows, tuples, more libraries and example apps.

## How it compares

| | Memory | Errors | Data races |
|---|---|---|---|
| C | by hand | return codes, can be ignored | not checked |
| C++ | by hand or RAII | exceptions | not checked |
| Rust | ownership and lifetimes | `Result`, the compiler warns | refused at compile time |
| Go | garbage collector | error values, can be ignored | found at run time by a race detector |
| Python | garbage collector | exceptions | not checked |
| Pranish | ownership, no lifetime annotations | must be handled | refused at compile time |

Rust, Go, C, C++ and Python are mature, with large libraries and communities. Pranish has neither yet, and it copies values in places where Rust would borrow them.

### Speed

Seconds on one Apple M1, four small programs. This does not show that any language is the fastest.

| Program | Pranish | C | Rust | Go | Python |
|---|---|---|---|---|---|
| primes | 0.06 | 0.07 | 0.07 | 0.06 | 4.24 |
| arithmetic loop | 0.60 | 0.44 | 0.66 | 0.61 | 43.13 |
| many objects | 0.13 | 0.14 | 0.07 | 0.13 | 0.62 |
| word counting | 0.20 | 0.13 | 0.14 | 0.15 | 0.44 |
