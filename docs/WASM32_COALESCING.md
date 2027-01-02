# Pranish `selfhost/wasm32.pn` Optimizations

## Overview
- Improves WebAssembly output of the `pn` self‑hosted compiler.  
- Adds **local coalescing** and a **peephole optimizer**.

## Liveness Analysis
- Backward data‑flow pass computes live‑out sets per instruction.  
- Builds an interference matrix for all locals.

## Local Coalescing
- Starts with 170 locals → **38 locals** after coloring (**‑78 %**).  
- Non‑interfering locals are merged; indices rewritten in one pass.

## Peephole Optimizer
- Runs post‑generation, pre‑binary.  
- Sample rewrites: `i32.const 0; i32.add` → `local.get`, eliminate redundant `local.tee`, merge adjacent branches.

## Size Reduction
- Binary size drops **12.1 % – 15.0 %** across the suite.  
- Example: `hello.wasm` 12 KB → 10.2 KB (‑15 %).

## Test Coverage
- **Unit tests:** 53 / 53 passed.  
- **Live V8 E2E:** 4 / 4 passed.

## Usage
```bash
cargo run --release --bin pn -- \
    --target wasm32-unknown-unknown \
    --opt-local-coalesce \
    --opt-peephole
```
