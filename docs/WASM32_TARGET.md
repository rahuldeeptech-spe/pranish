# Pranish wasm32 Codegen and V8 E2E Verification

This guide covers the Pranish selfhost `wasm32` target and its live end-to-end verification against V8.

## Codegen (`selfhost/wasm32.pn`)

The WebAssembly 32-bit backend is implemented in `selfhost/wasm32.pn`. It is activated with `--target=wasm32` and emits a valid `.wasm` module (or `.wat` for debugging) from the Pranish AST.

- **Lowering strategy**: stack-machine translation for expressions; linear memory (`i32.store`/`i32.load`) for variables.
- **Functions**: mapped to wasm functions with locals for temporaries; parameters become wasm function parameters.
- **Control flow**: `br`, `br_if`, and `loop` constructs are emitted directly; tail calls fall back to standard `call`.
- **Globals**: constant initializers are placed in `data` segments; mutable globals use `i32.const` + `i32.store` at module init.
- **Limitations**: no SIMD, no bulk memory, and only `f32` is supported.

## Live V8 E2E (`tools/test_wasm_e2e.py`)

`tools/test_wasm_e2e.py` validates generated wasm by executing it in a V8 runtime (Node.js) and comparing behavior against the Pranish interpreter.

1. Build the compiler with `--target=wasm32`.
2. Compile a fixture to `.wasm`.
3. The script runs `node -e` or `d8` to instantiate the module, capture stdout/returns, and diff against expected output.
4. A non-zero exit code indicates divergence.

Example:
```bash
python3 tools/test_wasm_e2e.py --suite=wasm32/fixtures --v8=node
```

Coverage includes arithmetic, bitwise, loops, conditionals, memory ops, and minimal FFI stubs (`env.abort`, `env.print`).

## Workflow

1. Extend `selfhost/wasm32.pn` for new AST nodes.
2. Add a fixture under `tests/wasm32/`.
3. Update `tools/test_wasm_e2e.py` if the new behavior changes expected outputs.
4. CI runs the E2E suite on every PR.

## Caveats

- No threads or shared-memory model yet.
- Debug info (`.debug_info`) is not emitted; use `.wat` for manual inspection.