# Language and library gaps found while building real programs

Checked again on 30 December 2026 by running a small program for each one.

## Still open

| Gap | What happens today | What to write instead |
|---|---|---|
| `.get()` on a list or map of structs or lists | `E0302`, because `.get` hands out copies | check the index or `.has(key)`, then `list[i].clone()` |
| `std.json` has only `f64` numbers | whole numbers go through `f64.from` and back through `i64.from` | a small helper for your own field type |
| An interface cannot ask for a constructor such as `from_json` | `E0133`: every function takes `self` | one plain function for each type |

## By design

- `??` binds looser than `*` and `+`, as in Swift, Kotlin and C#. Write `(i64.parse(text) ?? 0) * 100`.
- `else` sits on the line of the closing brace: `} else {`.

## Closed

- Typed work is not lost when a window closes or a program stops: `std.ui` keeps drafts, `std.draft`, `pranish recover`.
- `catch` on a call that returns nothing.
- Quotes inside `${...}`, and text over several lines with `"""`.
- `if` as an expression: `let name = if raw.is_empty() { "Walk-in" } else { raw }`.
- Function values: `list.all(fn(c) => ...)`.
- When one task of a `scope` fails, the others are cancelled: `task.cancelled()`, and a waiting `send` or `recv` wakes up.
- `test` blocks in imported files now run.
- A web server answers several requests at once, and `std.fetch` can call it from a test.
