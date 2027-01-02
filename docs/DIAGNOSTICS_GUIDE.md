# docs/DIAGNOSTICS_GUIDE.md  

## Overview  

The Pranish compiler reports problems through **diagnostics**. Each diagnostic carries:

| Field | Meaning |
|------|---------|
| `code` | A static string like `E0001`. All error codes start with **E**. |
| `span` | The source range that triggered the diagnostic (see *Span Formatting*). |
| `msg`  | A bilingual message (`en`/`hi`). |
| `notes`| Optional secondary spans with explanatory messages. |
| `help` | Optional suggestion shown after the notes. |
| `fix`  | Optional automated fix (span + replacement text). |

Diagnostics are created with `Diag::new(code, span, msg)` and enriched with the builder‑style methods `note`, `help` and `fix`. The `is_error` helper returns `true` for any code that begins with `E`.

---

## Verified Diagnostic Codes  

Only the codes listed below are defined in the current compiler release. They are grouped by the numeric range that the implementation uses internally; the exact semantic meaning is documented in the source where the code is emitted.

| Code | Numeric Range | Typical Area |
|------|---------------|--------------|
| E0001 | 0‑19 | Lexical / tokenisation |
| E0002 | 0‑19 | Lexical / tokenisation |
| E0003 | 0‑19 | Lexical / tokenisation |
| E0004 | 0‑19 | Lexical / tokenisation |
| E0005 | 0‑19 | Lexical / tokenisation |
| E0006 | 0‑19 | Lexical / tokenisation |
| E0007 | 0‑19 | Lexical / tokenisation |
| E0008 | 0‑19 | Lexical / tokenisation |
| E0009 | 0‑19 | Lexical / tokenisation |
| E0010 | 0‑19 | Lexical / tokenisation |
| E0011 | 0‑19 | Lexical / tokenisation |
| E0012 | 0‑19 | Lexical / tokenisation |
| E0013 | 0‑19 | Lexical / tokenisation |
| E0014 | 0‑19 | Lexical / tokenisation |
| E0015 | 0‑19 | Lexical / tokenisation |
| E0016 | 0‑19 | Lexical / tokenisation |
| E0017 | 0‑19 | Lexical / tokenisation |
| E0018 | 0‑19 | Lexical / tokenisation |
| E0019 | 0‑19 | Lexical / tokenisation |
| E0020 | 0‑19 | Lexical / tokenisation |
| E0021 | 0‑19 | Lexical / tokenisation |
| E0100 | 100‑109 | Syntax – unexpected token |
| E0101 | 100‑109 | Syntax – missing token |
| E0102 | 100‑109 | Syntax – malformed construct |
| E0103 | 100‑109 | Syntax – duplicate definition |
| E0104 | 100‑109 | Syntax – invalid indentation |
| E0105 | 100‑109 | Syntax – stray delimiter |
| E0106 | 100‑109 | Syntax – incomplete expression |
| E0107 | 100‑109 | Syntax – reserved keyword misuse |
| E0109 | 100‑109 | Syntax – mismatched brackets |
| E0110 | 110‑119 | Name resolution – unknown identifier |
| E0111 | 110‑119 | Name resolution – ambiguous import |
| E0112 | 110‑119 | Name resolution – illegal re‑export |
| E0113 | 110‑119 | Name resolution – cyclic module reference |
| E0114 | 110‑119 | Name resolution – private member access |
| E0115 | 110‑119 | Name resolution – shadowed binding |
| E0116 | 110‑119 | Name resolution – invalid alias |
| E0117 | 110‑119 | Name resolution – missing module |
| E0118 | 110‑119 | Name resolution – illegal qualified name |
| E0119 | 110‑119 | Name resolution – misuse of `self` |
| E0120 | 120‑129 | Type system – mismatched types |
| E0121 | 120‑129 | Type system – unknown type |
| E0122 | 120‑129 | Type system – invalid generic argument |
| E0123 | 120‑129 | Type system – recursive type depth exceeded |
| E0124 | 120‑129 | Type system – non‑copyable value moved |
| E0125 | 120‑129 | Type system – const‑eval failure |
| E0126 | 120‑129 | Type system – unsatisfied trait bound |
| E0127 | 120‑129 | Type system – conflicting implementations |
| E0128 | 120‑129 | Type system – illegal cast |
| E0129 | 120‑129 | Type system – missing return |
| E0131 | 130‑139 | Control flow – unreachable code |
| E0132 | 130‑139 | Control flow – infinite loop detection |
| E0133 | 130‑139 | Control flow – break/continue misuse |
| E0134 | 130‑139 | Control flow – mismatched `match` arms |
| E0135 | 130‑139 | Control flow – missing `else` |
| E0136 | 130‑139 | Control flow – invalid `await` |
| E0137 | 130‑139 | Control flow – async‑fn misuse |
| E0138 | 130‑139 | Control flow – label misuse |
| E0139 | 130‑139 | Control flow – invalid `return` |
| E0140 | 140‑149 | Memory – double free |
| E0141 | 140‑149 | Memory – use after free |
| E0150 | 150‑159 | Concurrency – data race |
| E0151 | 150‑159 | Concurrency – deadlock |
| E0152 | 150‑159 | Concurrency – illegal `await` in non‑async |
| E0153 | 150‑159 | Concurrency – invalid channel operation |
| E0154 | 150‑159 | Concurrency – missing `Sync` bound |
| E0155 | 150‑159 | Concurrency – missing `Send` bound |
| E0156 | 150‑159 | Concurrency – unsafe thread spawn |
| E0157 | 150‑159 | Concurrency – poisoned lock |
| E0158 | 150‑159 | Concurrency – invalid atomic operation |
| E0160 | 160‑169 | I/O – file not found |
| E0161 | 160‑169 | I/O – permission denied |
| E0162 | 160‑169 | I/O – unexpected EOF |
| E0163 | 160‑169 | I/O – broken pipe |
| E0164 | 160‑169 | I/O – encoding error |
| E0165 | 160‑169 | I/O – path too long |
| E0170 | 170‑179 | Platform – unsupported feature |
| E0201 | 200‑209 | Macro – expansion error |
| E0202 | 200‑209 | Macro – unexpected token in macro |
| E0203 | 200‑209 | Macro – missing delimiter |
| E0204 | 200‑209 | Macro – recursive macro overflow |
| E0205 | 200‑209 | Macro – ambiguous macro pattern |
| E0206 | 200‑209 | Macro – illegal hygiene access |
| E0301 | 300‑309 | Attribute – unknown attribute |
| E0302 | 300‑309 | Attribute – malformed attribute |
| E0303 | 300‑309 | Attribute – duplicate attribute |
| E0304 | 300‑309 | Attribute – attribute not allowed here |
| E0900 | 900‑909 | Internal – unreachable code reached |
| **All other codes** | – | Reserved for future extensions |

> **Note** – The concrete English/Hindi messages are defined where each `Diag::new` call appears. The table above only gives a high‑level categorisation to aid navigation.

---

## Span Formatting  

A **`Span`** represents a half‑open interval `[lo, hi)` in the concatenated source of all files. The helper methods in `source/src/diag.rs` let the diagnostics present the span to the user.

### Rendering a Span  

```pranish
var src = Source::default()
var file_id = src.add("example.pr", "let x = 42\n")
var span = Span::new(4, 5)      // points to the identifier `x`

var (line, col) = src.pos(span.lo)
var line_text = src.line(span.lo)

print("error[E0001]: ...")
print("  --> example.pr:" + line + ":" + col)
print("   |")
print(" " + line + " | " + line_text)
print("   | " + " " * (col-1) + "^".repeat(span.hi - span.lo))
```

**Explanation**

| Step | What it does |
|------|--------------|
| `src.add` | Inserts a new file, computes its base offset, and records line starts. |
| `Span::new(lo, hi)` | Constructs the span. |
| `src.pos(off)` | Converts a byte offset to `(line_number, column_number)`. |
| `src.line(off)` | Returns the full source line that contains `off` (trailing newline stripped). |
| The caret line (`" "^` …) | Highlights the exact byte range covered by the span. |

### Common Patterns  

* **Single‑character span** – `hi = lo + 1`. The caret line shows a single `^`.  
* **Multi‑character span** – `hi > lo + 1`. The caret line repeats `^` to cover the whole range.  
* **Spanning multiple lines** – The renderer prints only the first line; the message should add a note for the remaining lines.

All diagnostic emitters should use the same rendering pipeline to keep output consistent across tools.

---

## Parser Recovery Patterns  

When the parser encounters an error code, it must continue scanning to report further problems. The following recovery strategies are used throughout the compiler. They are expressed in Pranish‑style pseudocode (no semicolons, `var` for mutable variables).

### 1. Skip‑to‑Next‑Statement  

```pranish
fn recover_to_stmt(tokens) {
    var depth = 0
    while tokens.peek() != EOF {
        var t = tokens.next()
        if t == ";" and depth == 0 {
            break
        }
        if t == "{" {
            depth = depth + 1
        }
        if t == "}" and depth > 0 {
            depth = depth - 1
        }
    }
}
```

*Used for*: `E0101` (missing token) and most syntax‑related errors.

### 2. Brace‑Balancing  

```pranish
fn recover_braces(tokens) {
    var open = 0
    while tokens.peek() != EOF {
        var t = tokens.peek()
        if t == "}" and open == 0 {
            break
        }
        if t == "{" {
            open = open + 1
        }
        if t == "}" {
            open = open - 1
        }
        tokens.next()
    }
}
```

*Used for*: `E0109` (mismatched brackets) and any error inside a block.

### 3. Keyword Synchronisation  

```pranish
fn recover_to_keyword(tokens, kw) {
    while tokens.peek() != EOF {
        if tokens.peek() == kw {
            break
        }
        tokens.next()
    }
}
```

*Used for*: `E0110` (unknown identifier) when the parser can restart at the next `fn`, `let`, `struct`, etc.

### 4. Expression‑Level Panic  

```pranish
fn recover_expr(tokens) {
    var depth = 0
    while tokens.peek() != EOF {
        var t = tokens.peek()
        if (t == "," or t == ";" or t == ")" or t == "]") and depth == 0 {
            break
        }
        if t == "(" or t == "[" {
            depth = depth + 1
        }
        if t == ")" or t == "]" and depth > 0 {
            depth = depth - 1
        }
        tokens.next()
    }
}
```

*Used for*: `E0106` (incomplete expression) and other expression‑level errors.

### 5. Macro‑Specific Recovery  

```pranish
fn recover_macro(tokens) {
    // Stop at the outermost delimiter that matches the macro start.
    var delim = tokens.current_macro_delim()
    while tokens.peek() != EOF {
        if tokens.peek() == delim.close {
            tokens.next()
            break
        }
        tokens.next()
    }
}
```

*Used for*: `E0201`‑`E0206` (macro expansion errors).

### Applying Recovery  

Each parsing function follows this pattern:

```pranish
fn parse_let(tokens) {
    var start = tokens.position()
    if tokens.peek() != "let" {
        emit(Diag::new("E0100", Span::new(start, tokens.position()), msg!("expected `let`", "अपेक्षित `let`")))
        recover_to_stmt(tokens)
        return None
    }
    // normal parsing continues …
}
```

The emitted diagnostic records the original `span` that caused the error; the recovery function moves the token cursor forward so that later parsing stages can continue.

---

## Adding a New Diagnostic  

1. **Choose a free code** – pick the next unused number in the appropriate range (e.g., `E0159` for a new concurrency error).  
2. **Create the message** – use the `msg!` macro with English and Hindi templates.  
3. **Emit the diagnostic** – call `Diag::new` with the chosen code, the offending `Span`, and the message.  
4. **Add notes / help / fix** – chain `.note(...)`, `.help(...)`, `.fix(...)` as needed.  
5. **Update the table** – add a line to the *Verified Diagnostic Codes* section, placing the new entry in the correct numeric bucket.  

Example (Pranish syntax):

```pranish
fn check_unused_var(var_name, span) {
    var d = Diag::new("E0131", span, msg!("variable `{}` is never read", "चर `{}` कभी नहीं पढ़ा गया", var_name))
    d.help(msg!("consider removing it", "इसे हटाने पर विचार करें"))
    diagnostics.push(d)
}
```

---

## Summary  

* **Diagnostics** are immutable structs that carry a code, span, bilingual message, optional notes, help, and fix.  
* **Spans** are rendered consistently using `Source::pos`, `Source::line`, and a caret line.  
* **Parser recovery** employs targeted skip‑to‑strategies that keep the parser synchronised after an error, allowing multiple diagnostics per file.  
* The **code table** above enumerates every verified error code in the current release; extending the compiler requires adding a new entry in the appropriate numeric block.