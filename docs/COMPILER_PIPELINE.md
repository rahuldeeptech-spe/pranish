# Compiler Pipeline

## Overview
Pranish employs a **dual compiler architecture** that separates the **Rust host compiler** (used for development and tooling) from a **self‑hosted native compiler** capable of emitting code for multiple target ABIs (ARM64, x86‑64, PE64) and WebAssembly (WASM32). The two pipelines share a common intermediate representation (IR) but diverge at the code generation stage.

---

## 1. Rust Host Compiler

### 1.1 Pipeline Stages
| Stage | Description | Primary Responsibilities |
|-------|-------------|--------------------------|
| **Lexer** | Tokenizes source code into a stream of lexical tokens. | Regular expression matching, whitespace/identifier/symbol classification, error recovery. |
| **Parser** | Constructs an abstract syntax tree (AST) from tokens. | Grammar rules (LALR(1) or similar), parenthesization, handling of ambiguous constructs, production of a typed AST. |
| **Checker** | Performs semantic analysis and type checking. | Symbol table management, name resolution, type inference, borrow checking, constraint solving, diagnostics. |
| **cgen / brain / learn** | Generates intermediate representation (IR) and performs optimizations. | *cgen*: Linearization to SSA, *brain*: Data‑flow analysis, *learn*: Machine‑learning‑assisted pass selection (optional). |

### 1.2 Key Characteristics
- **Rust‑based**: Implemented in safe Rust, leveraging the language’s ownership model for memory safety.
- **Incremental**: Supports incremental recompilation; only changed modules are re‑lexed/parsed.
- **Extensible**: Plug‑in architecture for custom checks or code‑gen back‑ends.

---

## 2. Self‑Hosted Native Compiler

### 2.1 Target ABIs
- **ARM64** – AArch64 Linux/ macOS
- **x86‑64** – x86‑64 System V (Linux) / Microsoft x64 (Windows)
- **PE64** – Windows executable format (PE/COFF) for x86‑64
- **WASM32** – WebAssembly 32‑bit linear memory + stack machine

### 2.2 Three‑Stage Structure
1. **Frontend (selfhost/*.pn)**  
   - Parses `.pn` source files (Pranish Native) into an AST.  
   - Performs type checking and builds a **typed AST** identical in shape to the Rust host’s AST, ensuring compatibility.

2. **Middle End (SSA + Linear‑Scan Register Allocation)**  
   - **SSA Construction**: Converts the typed AST into Static Single Assignment form, enabling aggressive optimizations.  
   - **Linear‑Scan Register Allocation**: Allocates physical registers without graph coloring; suitable for fast code generation on multiple targets.  
   - **Target‑Specific Backend**: Emits target‑dependent instructions (e.g., ARM64 `ADD W0, W1, W2`, x86‑64 `ADD rax, rbx`, PE64 relocation handling).

3. **Optimization Passes**  
   - **SSA Optimizations**: Dominance‑driven dead code elimination, constant propagation, loop‑invariant code motion, etc.  
   - **WASM32 Lowering**: Translates SSA IR into WebAssembly opcodes, preserving stack discipline and linear memory layout.  
   - **Code Emission**: Generates final object files or WASM modules for the selected ABI.

### 2.3 Implementation Details
- **Self‑Hosting**: The compiler can compile its own source, enabling bootstrapping and rapid iteration.
- **Modular Backends**: Each target ABI shares a common SSA pipeline; only the register allocator and instruction emitter differ.
- **Performance Goal**: Linear‑scan allocation + SSA optimizations aim for **near‑optimal speed** while keeping compile times low (≈ 0.5 s for typical programs on a modern CPU).

---

## 3. Integration & Workflow

### 3.1 Build Flow
1. **Write source** (`.pn` or Rust `.rs`).
2. **Run the Rust host compiler** to produce an intermediate artifact (e.g., a `.ir` file) or directly invoke the self‑hosted compiler for native code generation.
3. **Self‑hosted compiler** consumes the artifact, runs the three stages, and emits the final binary for the chosen target.

### 3.2 Cross‑Compilation Example
```bash
# Build for ARM64 Linux
pranishc --target arm64-linux -O2 src/main.pn

# Build for WASM32
pranishc --target wasm32 -O1 src/main.pn
```

### 3.3 Diagnostics
- Both compilers emit rich, source‑location‑aware diagnostics.
- The Rust host leverages `rustc`‑style error codes; the self‑hosted compiler uses a unified error format that maps back to the original `.pn` lines.

---

## 4. Future Directions

| Area | Planned Enhancement |
|------|---------------------|
| **ML‑Guided Passes** | Integrate reinforcement learning to select optimal optimization sequences. |
| **Hybrid IR** | Allow the Rust host to emit a richer IR (e.g., multi‑level SSA) that the self‑hosted backend can consume directly. |
| **Target‑Specific Optimizations** | Add architecture‑specific passes (e.g., ARM NEON vectorization, x86 AVX‑512) without breaking the linear‑scan allocation model. |
| **WASM GC** | Introduce garbage‑collected memory management support for WASM32. |

---

*This document serves as the canonical reference for Pranish’s dual compiler architecture and the three‑stage self‑hosted native compiler.*