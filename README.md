# Pranish

A new systems programming language, built from scratch. Files end in `.pn`.

> **Status: in active development.** Source code is not public yet. Pranish will launch step by step, one part at a time.

## What it is

- **No garbage collector.** Memory is freed when its owner ends, with no lifetime annotations.
- **Errors you cannot ignore.** A function says how it can fail, and the caller must handle it.
- **Safe concurrency.** A data race is refused before the program runs.
- **Bilingual.** Errors and docs in English and Hindi. Keywords can also be written in Hindi or Sanskrit.
- **Self-hosting.** The compiler is written in Pranish and compiles itself.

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

See more in [examples](examples/): a calculator and a program written fully in Hindi.

## How it compares

| | Memory | Errors | Data races | Self-hosted | Hindi |
|---|---|---|---|---|---|
| C | by hand | return codes, can be ignored | not checked | yes | no |
| C++ | by hand or RAII | exceptions | not checked | yes | no |
| Rust | ownership and lifetimes | `Result`, compiler warns | refused at compile time | yes | no |
| Go | garbage collector | error values, can be ignored | found at run time | yes | no |
| Python | garbage collector | exceptions | not checked | no | no |
| **Pranish** | ownership, no lifetime annotations | must be handled | refused at compile time | yes | yes |

C, C++, Rust, Go and Python are mature, with large libraries and communities. Pranish is young and is growing its own.

## Milestones

- **31 Dec 2026: self-hosting.** The Pranish compiler builds itself, and stage 2 and stage 3 are byte-for-byte identical (Apple M1).
- **Native backends:** ARM64, x86-64, Windows x64 and WebAssembly, with SSA optimization, register allocation and peephole passes.
- **Compiler brain:** tunes code for the target chip, and learns only when you ask it to.
- **Standard library and tools:** dozens of tested modules, formatter, test runner, Hindi hints, VS Code and Neovim support.

## Targets

One language for the whole stack: compiler, web and servers, databases, AI/ML, GPU and hardware, networking, and every operating system. Everything is being built in Pranish itself.

## Launch plan

Pranish will be released in parts, not all at once: the language and compiler first, then the standard library and tools, then the larger platforms. Each part ships when it is tested and ready.

## Pranish Rakshak

**Pranish Rakshak** ("protector") is a security guard written in Pranish. Its mission: if an AI ever tries to take control of people or their computers, Rakshak finds it and stops it.

- Scans for hidden or rogue AI models, suspicious processes, network activity and auto-start entries.
- Read-only by default. Quarantine happens only after a human says yes, and it never deletes on its own.
- Runs only when a person starts it.
- Rakshak will be made stronger year after year, and will also be published here.

## हिंदी में

प्राणिश एक नई प्रोग्रामिंग भाषा है, जो शून्य से बनाई जा रही है। यह खुद अपना कंपाइलर बनाती है, गलतियाँ हिंदी और अंग्रेज़ी दोनों में बताती है, और इसे धीरे-धीरे, भाग-भाग करके लॉन्च किया जाएगा। प्राणिश रक्षक इंसानों और उनके कंप्यूटरों को बेकाबू AI से बचाने वाला सुरक्षा कवच है, जिसे हर साल और मज़बूत बनाया जाएगा।

## Comments and suggestions

- Share thoughts and questions in [Discussions](https://github.com/rahuldeeptech-spe/pranish/discussions).
- Suggest a feature or idea in [Issues](https://github.com/rahuldeeptech-spe/pranish/issues/new/choose).

---

Created by [@rahuldeeptech-spe](https://github.com/rahuldeeptech-spe).
