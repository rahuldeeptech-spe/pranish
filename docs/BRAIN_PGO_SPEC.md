# BRAIN_PGO_SPEC.md  

## 1. Overview  

The **Brain** subsystem provides two orthogonal capabilities for the Pranish compiler:  

| Capability | Purpose | Invocation |
|------------|---------|------------|
| **PGO Cost Model** | Derive a lightweight static “profile” from source code to influence optimization decisions. | Internally called by the optimizer during a normal compilation pass. |
| **Explicit‑only Self‑Learning Loop** | Record the frequency of diagnostic/message codes the compiler emits, and optionally surface explanatory lessons after a configurable number of occurrences. | Triggered only through the public `pranish learn …` command; never runs automatically on `build`, `run`, or `test`. |

Both components are implemented in `compiler/src/brain.rs` and `compiler/src/learn.rs` respectively.

---

## 2. PGO Cost Model  

### 2.1 Data Structure  

```rust
pub struct ProgramFeatures {
    pub functions: usize,          // number of `fn` keywords
    pub loops: usize,              // `while` + `for` + `loop`
    pub branches: usize,           // `if` + `match` + `else`
    pub arithmetic: usize,         // occurrences of + - * / %
    pub array_ops: usize,          // '[' characters (array indexing / literals)
    pub recursion: bool,           // true if any function name appears >1 time
    pub workload_class: String,    // result of `classify`
}
```

All fields are **static** (computed from source text alone), no runtime profiling is performed.

### 2.2 Feature Extraction (`extract_features`)  

1. **Keyword counts** – `count_word` scans the source byte‑wise, ensuring matches are whole identifiers (preceded/followed by non‑identifier bytes).  
2. **Arithmetic symbols** – simple byte filter for `+ - * / %`.  
3. **Array operations** – count of `'['` bytes.  
4. **Function names** – `function_names` walks the byte stream, finds `fn` tokens, skips whitespace, then captures the identifier that follows.  
5. **Recursion detection** – for each function name, `count_occurrences` counts its textual appearances; if any count > 1, `recursion` is true.  
6. **Workload classification** – `classify` maps the numeric feature set to a string label. The current implementation contains only the first two branches (see §2.3).  

All helper functions (`count_word`, `is_ident_byte`, `function_names`, `count_occurrences`) are pure, deterministic, and have **O(n)** complexity where *n* is source length.

### 2.3 Classification Rules (`classify`)  

```rust
fn classify(_functions: usize, loops: usize, branches: usize,
            arithmetic: usize, array_ops: usize) -> String
```

| Condition (checked in order) | Returned `workload_class` |
|-------------------------------|---------------------------|
| `loops ≥ 1` **and** (`arithmetic ≥ 2·loops` **or** `arithmetic ≥ 8`) **and** `loops ≥ branches` | `"compute_loop"` |
| `branches > loops` **and** `branches ≥ 3` | `"branch_heavy"` |
| otherwise | `"general"` |

> **Note** – The `_functions` and `array_ops` parameters are presently unused but retained for future extensions.

### 2.4 Integration with the Optimizer  

The optimizer consumes a `ProgramFeatures` instance to adjust heuristic costs:

| Heuristic | Influencing Feature(s) | Example Adjustment |
|-----------|------------------------|--------------------|
| Loop‑unrolling aggressiveness | `loops`, `arithmetic`, `workload_class` | Prefer aggressive unroll when `workload_class == "compute_loop"` |
| Inlining threshold | `functions`, `recursion` | Reduce inlining for recursive functions |
| Branch prediction weighting | `branches`, `loops` | Favor branch‑splitting when `branches > loops` |
| Vectorization eligibility | `arithmetic`, `array_ops` | Enable SIMD when arithmetic count is high and array ops are present |

The exact numeric weights are defined in `optimizer/src/costs.rs` (outside the scope of this spec) and are **not** inferred at runtime.

---

## 3. Explicit‑only Self‑Learning Loop  

The learning subsystem records how often the compiler emits a particular **diagnostic code** (e.g., `"E001"`). It is deliberately **disabled by default** and must be toggled via the `pranish learn` command.

### 3.1 Persistent Store  

* **Location** – `$PRANISH_HOME/learned` or `$HOME/.pranish/learned` (fallback).  
* **Format** – plain text: first line is `on` or `off`; subsequent lines are `<code> <count>` pairs.  
* **Atomicity** – writes are performed to a temporary file named `<original>.{pid}` and then renamed, guaranteeing crash‑safe replacement.

### 3.2 Core Types  

```rust
struct Book {
    on: bool,                     // learning enabled?
    seen: Vec<(String, u32)>,     // (code, occurrence count)
}
```

*`Book` is deliberately simple; no locking is required because the compiler is single‑process per invocation.*

### 3.3 Public API  

| Function | Signature | Description |
|----------|-----------|-------------|
| `note` | `pub fn note(codes: &[&str], lang: Lang) -> Option<String>` | Increment counters for the supplied diagnostic codes **iff** learning is on. Returns an optional lesson string when a counter reaches a multiple of `OFTEN` (currently `3`). |
| `command` | `pub fn command(what: Option<&str>, lang: Lang) -> Result<String, String>` | Handles user commands: `"on"`, `"off"`, `"forget"`; returns a localized status message or an error string. |

#### `note` Workflow  

1. Load the current `Book` via `read()`.  
2. If `book.on` is false → return `None`.  
3. For each unique `code` in `codes`:  
   * Locate or append a `(code, count)` entry.  
   * Increment the count (saturating addition).  
   * If `count % OFTEN == 0`, fetch an explanation with `explain::explain(code, lang)` and format a lesson string:  

   ```
   <localized header>\n<explanation>
   ```

4. Persist the updated `Book` with `write(&book)`.  
5. Return the first generated lesson (or `None` if none triggered).

#### `command` Workflow  

| Input | Action |
|-------|--------|
| `Some("on")` or `Some("off")` | Set `book.on` accordingly, write file, return localized confirmation. |
| `Some("forget")` | Delete the learning file if it exists, return localized “All forgotten.” message. |
| `None` | (not used in current CLI) – will fall through to error handling. |

Error handling is limited to I/O failures when writing or deleting the file; the error string is localized based on `lang`.

### 3.4 Localization  

`Lang` enum currently supports `En` (English) and `Hi` (Hindi). All user‑visible strings in `command` and the lesson header are selected via `match lang`. The `explain` module supplies the detailed explanation in the requested language.

### 3.5 Interaction Model  

1. **Enable** – `pranish learn on`  
2. **Compile** – compiler emits diagnostic codes; each call to `note` updates the learning file.  
3. **Lesson** – after every 3rd occurrence of a particular code, the compiler prints the lesson (if any) **once per compile**.  
4. **Disable** – `pranish learn off`  
5. **Reset** – `pranish learn forget` removes all stored counts.

Because the learning loop is **explicit‑only**, it never runs automatically during normal `pranish build/run/test` commands. It is invoked only when the user explicitly runs the `learn` sub‑command.

---

## 4. Security & Reliability Considerations  

* **Path sanitisation** – file paths are constructed from environment variables only; no user‑supplied path components are accepted.  
* **Atomic writes** – temporary file with PID suffix followed by `rename` ensures the learning file is never left in a partially‑written state.  
* **No concurrency** – the compiler does not spawn parallel processes that share the same learning file; thus race conditions are impossible under normal usage.  
* **Error tolerance** – failures to read or write the learning file are silently ignored in `note` (the function returns `None`). `command` propagates I/O errors as user‑visible messages.

---

## 5. Versioning & Extensibility  

| Component | Current Version | Extensibility Point |
|-----------|----------------|---------------------|
| `ProgramFeatures` | 1.0 | Add fields (e.g., `vector_ops`) and extend `classify`. |
| Classification logic | 1.0 | Insert additional `if` branches for new workload classes. |
| Learning file format | 1.0 | Prepend a version header if future format changes are needed. |
| `OFTEN` threshold | 1.0 | Expose via a configuration flag to allow user tuning. |

All changes must preserve backward compatibility with existing learning files; unknown lines should be ignored by `read()`.

---

## 6. API Summary (for internal use)  

```rust
// brain.rs
pub struct ProgramFeatures { /* fields as above */ }
pub fn extract_features(src: &str) -> ProgramFeatures;

// learn.rs
pub fn note(codes: &[&str], lang: Lang) -> Option<String>;
pub fn command(what: Option<&str>, lang: Lang) -> Result<String, String>;
```

Both modules are **self‑contained**; they do not expose any additional public symbols.

---  

*End of BRAIN_PGO_SPEC.md*
