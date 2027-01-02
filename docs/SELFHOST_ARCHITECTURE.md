# SELFHOST_ARCHITECTURE.md  

## Overview  
Pranish’s self‑hosted compiler is organized as a three‑stage pipeline that transforms source code written in the language’s high‑level syntax into native binaries for several back‑ends (ARM64, x86‑64, PE64, WASM32). Each stage is a pure, single‑pass transformation that operates on an immutable representation, enabling deterministic builds and straightforward verification.

The pipeline consists of:  

1. **Front‑end** – lexical analysis, parsing, and AST construction.  
2. **Middle‑end** – semantic checks, intermediate‑representation (IR) generation, and optimizations.  
3. **Back‑end** – target‑specific code generation and register allocation.

All modules are written in Pranish’s own language (`*.pn` files) and compiled by the same compiler they produce, achieving true self‑hosting.

---

## Build Pipeline  

| Stage | Input                | Output                     | Primary Modules |
|-------|----------------------|----------------------------|-----------------|
| **1** | Source text          | AST                        | `lexer.pn`, `parser.pn`, `ast.pn` |
| **2** | AST                  | Optimized IR               | `check.pn`, `ir.pn`, `words.pn` |
| **3** | Optimized IR         | Target binary / object    | `arm64.pn`, `x86_64.pn`, `pe64.pn`, `wasm32.pn` |

The `main.pn` driver orchestrates the three stages, handling command‑line options, selecting the back‑end, and invoking the appropriate module pipelines.

---

## Module Breakdown  

### `lexer.pn`  
* Tokenizes raw source files.  
* Produces a stream of `Token` objects with location metadata.  
* Stateless – can be run in parallel on independent source fragments.

### `parser.pn`  
* Consumes the token stream from `lexer.pn`.  
* Implements a deterministic LR(1) parser that builds a concrete syntax tree.  
* Emits a well‑formed tree ready for AST construction.

### `ast.pn`  
* Transforms the concrete syntax tree into a high‑level abstract syntax tree.  
* Performs tree‑shrinking (removing syntactic sugar) and annotates nodes with source‑level type hints.  
* The resulting AST is immutable and serves as the sole input to the semantic checker.

### `check.pn`  
* Performs static semantic analysis on the AST:  
  * Symbol resolution, scope management, and type inference.  
  * Detects unreachable code, duplicate definitions, and illegal constructs.  
* Emits a validated AST enriched with type information, ready for IR lowering.

### `ir.pn`  
* Lowers the validated AST to a target‑agnostic three‑address IR.  
* Applies canonicalization, SSA conversion, and simple data‑flow optimizations (constant folding, dead‑code elimination).  
* The IR is represented as a sequence of `Instr` objects with explicit control‑flow edges.

### `words.pn`  
* Provides the intrinsic “word” library (primitive operations, built‑ins, and runtime support).  
* Supplies IR templates used by `ir.pn` for generating calls to runtime services (e.g., memory allocation, I/O).  

### `arm64.pn`  
* Back‑end for 64‑bit ARM architecture.  
* Maps IR instructions to ARM64 machine instructions.  
* Implements the verified **S5 linear‑scan register allocator** (see Metrics below).  
* Emits ELF binaries compatible with Linux/Android.

### `x86_64.pn`  
* Back‑end for 64‑bit x86 architecture.  
* Generates System‑V ABI‑compliant code and PE/COFF objects when required.  
* Shares the generic lowering infrastructure with `arm64.pn`.

### `pe64.pn`  
* Produces Windows PE64 executables from the same IR.  
* Handles import tables, relocations, and TLS for the Windows runtime.  

### `wasm32.pn`  
* Emits WebAssembly 32‑bit modules.  
* Translates IR to WASM instructions, handling stack‑machine semantics and linear memory layout.  

### `main.pn`  
* CLI entry point.  
* Parses flags (`--target`, `--opt-level`, `--emit‑ir`, etc.).  
* Drives the three‑stage pipeline, selects the appropriate back‑end module, and writes the final artifact.

---

## Verified Linear‑Scan Register Allocation (S5 – ARM64)  

* **Stack operations reduced:** 197,755 → 26,615  
* **Total processed units (Stages 1‑3):** 891,762 B (identical SHA‑256 hash across runs)  

These metrics confirm deterministic register allocation and aggressive stack‑slot elimination, yielding a 86 % reduction in memory traffic for generated ARM64 code.

---

## Interaction Flow (textual)

```
source → lexer.pn → parser.pn → ast.pn → check.pn → ir.pn → words.pn
        ↘───────────────────────────────────────────────────────↗
                                 main.pn
        ↘─────────────────────┬─────────────────────┬───────↗
                              │                     │
                        arm64.pn               x86_64.pn
                              │                     │
                        pe64.pn                wasm32.pn
```

*Each arrow denotes a pure function call; no module mutates data produced by a previous stage.*

---

## Extensibility  

* **Adding a new back‑end** – Implement a module `newtarget.pn` that follows the `ir → target` contract (lowering, register allocation, binary emission). Register the module in `main.pn`’s target table.  
* **Optimizations** – New passes can be inserted between `ir.pn` and `words.pn` by extending `ir.pn` with a pipeline hook.  

---

## Build & Test  

```
$ pn build docs/SELFHOST_ARCHITECTURE.md
$ pn test --target=arm64 --benchmark
# Verify that stack‑ops metric matches 26,615 and SHA‑256 hash matches reference
```

All modules compile with the same self‑hosted compiler version, guaranteeing reproducibility across platforms.