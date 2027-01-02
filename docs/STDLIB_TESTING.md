# Contributor Guide – Writing Zero‑Comment Pranish Stdlib Tests  

This guide explains how to add tests for the Pranish standard library (`std.<module>`) that contain **no comments**. Follow the steps below to keep the test suite consistent and pass the `tools/no_comments.py` check.

---

## 1. Test File Location & Naming  

| Type | Path | Naming Pattern |
|------|------|----------------|
| Stdlib test | `tests/std/<module>/` | `test_<feature>.prn` |
| Example | `tests/std/math/test_abs.prn` | `test_abs.prn` |

Create the directory if it does not exist.

---

## 2. Boilerplate – Import the Module  

At the top of every test file, import the module you are testing:

```prn
import std.<module>
```

*Replace `<module>` with the actual name (e.g., `std.math`).*  
No other imports are required unless you need a helper from `std` itself.

---

## 3. Test Blocks  

A test block starts with the keyword `test` followed by a descriptive name (underscores are allowed). The block body contains only Pranish statements and `assert` expressions.

```prn
test abs_positive_numbers
    assert std.math.abs(5) == 5
    assert std.math.abs(123) == 123
```

**Rules**

- The block name must be unique within the file.  
- Indentation is two spaces (or a consistent style you use throughout the repo).  
- Do **not** add any comment lines (`# …`) inside the block.

---

## 4. Assertions  

Use the built‑in `assert` keyword. It raises a failure if the expression evaluates to `false`.

```prn
assert std.math.abs(-7) == 7
assert std.string.upper("pran") == "PRAN"
```

*Only plain expressions are allowed—no custom messages or comment‑style notes.*

---

## 5. Enforcing Zero‑Comment Policy  

The repository ships a lint helper:

```
tools/no_comments.py
```

Run it locally to ensure your test file contains no comment tokens (`#`).  

```bash
python tools/no_comments.py tests/std/<module>/test_<feature>.prn
```

The script exits with status `0` if the file passes; otherwise it prints offending line numbers.

**Tip:** Add this as a pre‑commit hook or part of your CI pipeline.

---

## 6. Running the Test Suite  

Pranish provides a test runner that discovers `test_*.prn` files under `tests/`.

```bash
pranish test
```

The runner will:

1. Parse each file.  
2. Execute every `test` block.  
3. Report successes and failures.

Make sure all your assertions pass before submitting a PR.

---

## 7. Example – Full Test File (`tests/std/math/test_abs.prn`)  

```prn
import std.math

test abs_zero
  assert std.math.abs(0) == 0

test abs_positive
  assert std.math.abs(42) == 42
  assert std.math.abs(9999) == 9999

test abs_negative
  assert std.math.abs(-1) == 1
  assert std.math.abs(-12345) == 12345
```

*Notice: there are **no** comment lines anywhere in the file.*

---

## 8. Checklist Before Submitting  

- [ ] Test file placed under `tests/std/<module>/`.  
- [ ] Imported the correct `std.<module>`.  
- [ ] All test blocks use the `test` keyword and contain only `assert` statements.  
- [ ] No `#` comments anywhere in the file. Run `tools/no_comments.py` to confirm.  
- [ ] `pranish test` passes locally.  

Once the checklist is satisfied, open a Pull Request targeting the `main` branch.

---  

Happy testing! 🚀