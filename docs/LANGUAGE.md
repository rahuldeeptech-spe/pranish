# Pranish v0.2: the language as it works today

Every `pn` block here is a complete program or test file. `tools/check.sh` compiles and tests all of them.

## Program

```pn
const GREETING: str = "Namaste"

fn greet(name: str) -> str {
  return "${GREETING}, ${name}!"
}

fn main() {
  let who = "Asha"
  var count = 0
  while count < 2 {
    print(greet(who), count)
    count += 1
  }
}

test "greet" {
  assert greet("Ravi") == "Namaste, Ravi!"
}
```

- Braces make blocks. A new line ends a statement. There is no `;`.
- `let` never changes, `var` can. Parameters never change unless they are `mut`.
- Names: `lower_case` values, `CamelCase` types, `UPPER_CASE` constants. A type name needs a small letter, so `P` is not a type.
- `and`, `or`, `not`. Comparisons do not chain.
- Text in `${ }` cannot contain quotes. Put the value in a `let` first.
- `else` stands on the line of the closing `}`.
- `//` starts a comment.

## Values

| Type | Notes |
|---|---|
| `i8 i16 i32 i64 u8 u16 u32 u64 usize` | Whole numbers are `i64` unless the place needs another type. Overflow stops the program |
| `f32 f64` | |
| `bool`, `str` | `str` is UTF-8 and never changes |
| `[T]`, `[T; N]`, `Map<K, V>`, `T?` | Map keys are `str`, `bool` or whole numbers. A map keeps the order of adding |

A decimal number may end in a power of ten with a sign, such as `1.0e-7` or `2.5E+3`. `+%` `-%` `*%` wrap, `+|` `-|` stop at the limit. `as` only widens. `i32.from(x)` narrows and can fail with `RangeError`. `n.to_f64()` turns a whole number into the nearest `f64` and cannot fail. `x.fixed(3)` writes an `f64` with 3 digits after the point. `i64.parse(text)` can fail with `ParseError`.

`&`, `<<` and `>>` bind like `*`, and `|` and `^` bind like `+`, so `1 << 2 + 1` is 5. C and Rust group these differently.

Floating-point results from `std.math` keep their `f64` type when stored in a local or used in later arithmetic.

```pn
fn main() {
  var ages: Map<str, i64> = Map.new()
  ages["Asha"] = 30
  ages["Asha"] += 1
  print(ages["Asha"], ages.get("Ravi") ?? 0, ages.has("Ravi"))
  for name in ages.keys() { print(name) }

  var list = [3, 1, 2]
  list.push(10)
  list.sort()
  print(list, list[0], list.get(99) ?? -1)

  let small: u8 = 250
  print(small +% 10, small +| 10)

  let at = "key=value".find("=") ?? 0
  print("key=value".slice(at + 1, 9))
}
```

- `str`: `len byte_len is_empty trim upper lower contains starts_with ends_with split lines chars replace repeat find slice byte_at`. `len` counts characters. `find`, `slice` and `byte_at` use byte positions.
- Lists: `len is_empty push pop get insert remove clear reverse sort contains join clone`
- Maps: `len is_empty has get set remove keys values clear clone`
- Reading `m[key]` or `list[i]` that is not there stops the program. `.get` gives `T?`.

## Structs, enums, match

```pn
struct Point { x: i64, y: i64 }

enum Shape {
  Dot(Point)
  Line(Point, Point)
  Nothing
}

impl Point {
  fn origin() -> Point { return Point { x: 0, y: 0 } }
  fn far(self) -> i64 { return self.x * self.x + self.y * self.y }
  fn shift(mut self, by: i64) { self.x += by }
}

fn name(s: Shape) -> str {
  return match s {
    .Dot(p) if p.far() == 0 => "origin"
    .Dot(_) => "dot"
    .Line(_, _) => "line"
    .Nothing => "nothing"
  }
}

test "shapes" {
  var p = Point.origin()
  assert name(.Dot(p.clone())) == "origin"
  p.shift(3)
  assert name(.Dot(p)) == "dot"
  assert name(.Nothing) == "nothing"
}
```

`match` must cover every case. Patterns: `_`, a name, numbers, text, `true`, `.Case(a, b)`, and `a | b`.

## Errors

```pn
import std.fs

enum PortError { OutOfRange(i64) }

fn port(text: str) -> i64 fails ParseError | PortError {
  let n = i64.parse(text.trim())?
  if n < 1 or n > 65535 { fail .OutOfRange(n) }
  return n
}

fn load(path: str) -> i64 {
  let text = fs.read_text(path) ?? "8080"
  let n = port(text) catch e {
    let why = match e {
      ParseError.Invalid(t) => "not a number: ${t}"
      PortError.OutOfRange(n) => "${n} is not a port"
      _ => "unknown"
    }
    print(why)
    return 8080
  }
  return n
}

fn first(xs: [str]) -> str {
  let x = xs.get(0) else { return "none" }
  return x
}

test "errors" {
  assert port("70000") fails .OutOfRange(70000)
  assert load("/no/such/file") == 8080
  assert first([]) == "none"
}
```

- A call that can fail needs `?`, `??` or `catch`. After `let name = ... catch` and `else`, the block must leave with `return`, `fail`, `break` or `continue`, because the name needs a value. A call that returns nothing takes `catch` alone, and the program goes on after the block: `save() catch e { print(e) }`.
- With several error types, write the type in the pattern and add `_`.
- Plain `fails` is only for `main` and tests.
- Built in: `IoError { NotFound(str), Denied(str), Other(str) }`, `ParseError { Invalid(str) }`, `RangeError { OutOfRange }`.
- `panic("text")` is for bugs. It stops the program with exit code 101.

## Memory

```pn
fn total(xs: [i64]) -> i64 {
  var sum = 0
  for x in xs { sum += x }
  return sum
}

fn add(mut xs: [i64], x: i64) { xs.push(x) }

fn keep(take xs: [i64]) -> [i64] { return xs }

fn main() {
  var a = [1, 2]
  add(mut a, 3)
  print(total(a))
  let b = a.clone()
  let c = keep(take a)
  print(b == c)
}
```

1. Every value has one owner and is freed when the owner's block ends.
2. Numbers, `bool` and `str` copy. Lists, maps, tuples, structs and enums with data move.
3. A plain parameter only reads. `mut` may change it. `take` becomes the owner. The call repeats `mut` or `take` before a variable name.
4. A borrowed value cannot be given away or stored. Use `.clone()`.
5. Nothing may read a value while the same call changes it.

## Generics and interfaces

A function, struct or enum can take types as parameters. The compiler writes one C copy for each set of types that the program uses, so there is no cost at run time.

An interface is a list of functions. `impl Name for Type` gives a type those functions. A bound such as `T: Show` says which types fit.

```pn
interface Show {
  fn show(self) -> str
}

struct User { name: str }

impl Show for User {
  fn show(self) -> str { return "user ${self.name}" }
}

struct Stack<T> { items: [T] }

impl Stack<T> {
  fn new() -> Stack<T> { return Stack { items: [] } }
  fn push(mut self, take x: T) { self.items.push(take x) }
}

fn all<T: Show>(items: [T]) -> str {
  var out: [str] = []
  for x in items { out.push(x.show()) }
  return out.join(", ")
}

fn largest<T: Ord + Clone>(items: [T]) -> T? {
  if items.is_empty() { return .None }
  var best = items[0].clone()
  for x in items { if x > best { best = x.clone() } }
  return best
}

fn main() {
  var numbers: Stack<i64> = Stack.new()
  numbers.push(4)
  print(numbers, largest([3, 9, 2]), all([User { name: "Asha" }]))
}
```

| Bound | What the type can do |
|---|---|
| `Ord` | `<`, `<=`, `>`, `>=`, `sort` (numbers and text) |
| `Key` | be the key of a `Map` (text, whole numbers, `bool`) |
| `Eq`, `Clone` | every type can, so these only document the intent |
| an interface | call its functions |

Inside generic code a value of type `T` has one owner, as a list does: pass it on with `take`, or copy it with `.clone()`.

When a generic enum is printed, its payloads use the concrete type arguments, including inside nested lists and enum values.

`Self` in an interface means the type that implements it. An interface is used as a bound, not as the type of a value. Not yet: generic functions inside an interface, and two interfaces that give one type the same function name.

## Writing in Hindi or Sanskrit

English is the first language of Pranish. The same program can also be written in Hindi or Sanskrit: every keyword, the built-in types and `print` have a word in each. Names may be in Devanagari, and numbers may use Devanagari digits.

You can type in English and convert:

```
pranish translate --to hi hello.pn
pranish translate --to en namaste.pn
```

Converting changes only the built-in words. Your own names, text and layout stay as they are, and converting back gives the same file. Words inside `${...}` in a text are not converted. Names of library functions such as `push` are still English.

```pn
फलन main() {
  चर जोड़ = ०
  हर x में १..४ { जोड़ += x }
  अगर जोड़ == ६ { लिखो("जोड़", जोड़) } वरना { लिखो("ग़लत") }
}
```

A name declared as a `struct`, `enum`, `interface` or case is a type everywhere in the program, so do not use it for a value too.

| English | हिन्दी | संस्कृत |
|---|---|---|
| `en` | hi | sa |
| `import` | लाओ | आनय |
| `as` | जैसे | इव |
| `pub` | खुला | प्रकट |
| `const` | स्थिर | नित्य |
| `struct` | ढाँचा | रचना |
| `enum` | विकल्प | विकल्प |
| `interface` | अनुबंध | सन्धि |
| `impl` | लागू | साधय |
| `for` | हर | प्रति |
| `extern` | बाहरी | बाह्य |
| `fn` | फलन | विधि |
| `test` | जाँच | परीक्षा |
| `fails` | विफलता | स्खलति |
| `needs` | ज़रूरत | अपेक्षा |
| `let` | मान | अस्तु |
| `var` | चर | चल |
| `catch` | पकड़ो | गृहाण |
| `else` | वरना | अन्यथा |
| `return` | लौटाओ | प्रतिदेहि |
| `fail` | विफल | स्खल |
| `break` | रुको | विरम |
| `continue` | आगे | अनुवर्त |
| `if` | अगर | यदि |
| `in` | में | अन्तः |
| `while` | जबतक | यावत् |
| `scope` | दायरा | क्षेत्र |
| `arena` | अखाड़ा | रङ्ग |
| `unsafe` | कच्चा | असुरक्षित |
| `defer` | बादमें | पश्चात् |
| `assert` | पक्का | प्रतिज्ञा |
| `spawn` | शुरू | सृज |
| `match` | मिलाओ | अन्वय |
| `and` | और | तथा |
| `or` | या | अथवा |
| `not` | नहीं | नहि |
| `true` | सही | सत्य |
| `false` | गलत | असत्य |
| `self` | खुद | स्व |
| `mut` | बदल | विकार्य |
| `take` | सौंपो | आदान |
| `print` | लिखो | मुद्रय |
| `panic` | घबराओ | त्रस्य |
| `new` | नया | नव |
| `i8` | पूर्ण8 | अङ्क8 |
| `i16` | पूर्ण16 | अङ्क16 |
| `i32` | पूर्ण32 | अङ्क32 |
| `i64` | पूर्णांक | पूर्णाङ्क |
| `u8` | धन8 | धनाङ्क8 |
| `u16` | धन16 | धनाङ्क16 |
| `u32` | धन32 | धनाङ्क32 |
| `u64` | धन64 | धनाङ्क64 |
| `usize` | सूचकांक | सूचकाङ्क |
| `f32` | दशमलव32 | दशांश32 |
| `f64` | दशमलव | दशांश |
| `bool` | तर्क | तार्किक |
| `str` | पाठ | वाक्य |
| `Map` | कोश | कोश |
| `Self` | खुदप्रकार | स्वप्रकार |
| `None` | कुछनहीं | रिक्त |
| `Some` | कुछ | किञ्चित् |
| `Ord` | क्रमयोग्य | क्रमार्ह |
| `Key` | कुंजीयोग्य | कुञ्चिकार्ह |

## Writing in Roman Hindi

Hindi can also be typed in English letters. Put `bhasha roman` on the first line of the file. Only in such a file are the words below keywords. In every other file `har`, `maan`, `sahi` or `ya` stay ordinary names.

```
bhasha roman

falan main() {
  char jod = 0
  har x mein 1..5 { jod += x }
  agar jod == 10 { likho("jod ${jod}") } warna { likho("galat") }
}
```

English words keep working in a Roman file. Also accepted: `varna` (else), `nahin` (not), `wapas` (return), `chhapo` and `batao` (print), `jarurat` (needs). Each file chooses for itself, so a Roman file can import an English one.

```
pranish translate --to roman hello.pn
pranish translate --to en namaste.pn
pranish fmt --to roman hello.pn
```

Converting to Roman is refused when the file already uses one of these words as a name. The compiler written in Pranish does not read Roman files yet.

| English | Roman |
|---|---|
| `import` | `lao` |
| `as` | `jaise` |
| `pub` | `khula` |
| `const` | `sthir` |
| `comptime` | `sankalankaal` |
| `type` | `prakar` |
| `struct` | `dhancha` |
| `enum` | `vikalp` |
| `interface` | `anubandh` |
| `impl` | `laagu` |
| `for` | `har` |
| `extern` | `bahari` |
| `fn` | `falan` |
| `test` | `jaanch` |
| `fails` | `vifalta` |
| `needs` | `zarurat` |
| `let` | `maan` |
| `var` | `char` |
| `catch` | `pakdo` |
| `else` | `warna` |
| `return` | `lautao` |
| `fail` | `vifal` |
| `break` | `ruko` |
| `continue` | `aage` |
| `if` | `agar` |
| `in` | `mein` |
| `while` | `jabtak` |
| `scope` | `dayra` |
| `arena` | `akhada` |
| `unsafe` | `kachcha` |
| `defer` | `baadmein` |
| `assert` | `pakka` |
| `spawn` | `shuru` |
| `match` | `milao` |
| `and` | `aur` |
| `or` | `ya` |
| `not` | `nahi` |
| `true` | `sahi` |
| `false` | `galat` |
| `self` | `khud` |
| `mut` | `badal` |
| `take` | `saumpo` |
| `print` | `likho` |
| `panic` | `ghabrao` |
| `new` | `naya` |
| `i8` | `poorn8` |
| `i16` | `poorn16` |
| `i32` | `poorn32` |
| `i64` | `poornank` |
| `u8` | `dhan8` |
| `u16` | `dhan16` |
| `u32` | `dhan32` |
| `u64` | `dhan64` |
| `usize` | `suchkank` |
| `f32` | `dashamlav32` |
| `f64` | `dashamlav` |
| `bool` | `tark` |
| `str` | `paath` |
| `Map` | `kosh` |
| `Self` | `khudprakar` |
| `None` | `kuchnahin` |
| `Some` | `kuch` |
| `Ord` | `kramyogya` |
| `Key` | `kunjiyogya` |

## Using C libraries

A program can call C. List the functions inside `extern "C"`, and call them inside `unsafe { }`.

```pn
extern "C" {
  header "math.h"
  library "m"
  fn sqrt(x: f64) -> f64
}

fn main() {
  unsafe { print(sqrt(16.0)) }
}
```

| Line | Meaning |
|---|---|
| `header "math.h"` | the C header that declares the functions. A file beside your program is used first. At least one is needed |
| `source "mylib.c"` | a C file beside your program, compiled with it |
| `library "sqlite3"` | an installed library to link |

| Pranish | C |
|---|---|
| `i8` to `u64`, `usize`, `f32`, `f64`, `bool` | the same size of number |
| `str` | `const char *`, a copy that lasts only for the call. It ends at the first zero byte |
| `[u8]` | pointer to the bytes; give the length as another argument |
| `mut` number or `mut ffi.Ptr` | pointer, so C can write the result |
| `ffi.Ptr` | any C pointer. `import std.ffi`, then `ffi.Ptr.null()` and `p.is_null()` |
| result `str?` | a `const char *` that is copied; `NULL` gives no value |

Pranish cannot check a C declaration. A wrong type in `extern` can damage memory, which is why every call needs `unsafe`. Memory that C gives you must be freed with the C function made for that. C structs passed by value and C callbacks are not supported yet.

A header or library in an unusual folder is found through `PRANISH_CFLAGS`, for example `-I/opt/homebrew/include -L/opt/homebrew/lib`.

## Using Pranish from other languages

A Pranish file can become a library. Python, C, C++, Rust, Java, C#, Go and others call it the way they call a C library.

```pn
pub fn add(a: i64, b: i64) -> i64 {
  return a + b
}

fn main() {
  print(add(2, 3))
}
```

```bash
pranish build --library mathlib.pn
```

This writes `libmathlib.dylib` (`.so` on Linux, `mathlib.dll` on Windows) and the C header `mathlib.h`. The function above is `mathlib_add` there. `examples/library/use.py` calls such a library from Python.

- A library file needs no `main`. Only `pub fn` of this file whose values are numbers, `bool` or `str` go out. The others are named with the reason, and no `fails`, generics or `mut`.
- A text given in must be UTF-8 and ends at its first zero byte. A text that comes back must be given to `mathlib_free`.
- A mistake that would stop a program (overflow, an index outside a list) does not stop the caller. The function returns 0 or NULL and `mathlib_error()` says what happened, until the next call. After such a call the memory it held is not freed, and tasks it had started keep running.
- Several threads may call at once.

For the other direction, calling C from Pranish, see above. Programs in other languages can also talk over the network or be started with `std.process`.

## `if let`, `while let` and number ranges in `match`

`if let` runs its block only when an optional value is there, and gives it a name. `else` is for the empty case. `while let` repeats until the value is empty.

```
if let v = xs.pop() { print("last ${v}") } else { print("empty") }
while let v = xs.pop() { print("${v}") }
```

In `match`, `a..b` stands for every whole number from `a` up to, but not including, `b`, the same as in `for`. A `_` case is still needed.

```
match n {
  0..5 => "low"
  5..10 => "mid"
  _ => "high"
}
```

## A part of a list

`xs[a..b]` is a new list with the items from position `a` up to, but not including, `b`. It is a copy, so changing `xs` later does not change it, and it cannot be assigned to. A range that does not fit the list stops the program. Text uses `.slice` instead.

```
let middle = xs[1..3]
```

## Permissions with `needs`

A function can say what it is allowed to touch: `fn save(x: str) needs Fs`. The names are `Fs` (files and the database), `Net` (network), `Env` (environment), `Proc` (running programs and exit), `Ffi` (C code through `extern "C"`, and `asm`) and `Pure` (none). The compiler follows the calls, so a function cannot get a permission through a helper. A function without `needs` is not checked.

These are checks on Pranish source while it is compiled. They are not an operating system sandbox, and memory written through raw pointers in `unsafe` can still do harm.

## `defer`

`defer` puts code aside and runs it when the block it is written in is left, by any way: reaching the end, `return`, `break`, `continue`, `fail` or `?`. Several run in reverse order. It does not run when the program stops with a panic. Inside it there is no `return`, `break`, `continue`, `fail`, `?` or another `defer`.

```
fn copy_all(path: str) -> i64 fails IoError {
  defer print("done with ${path}")
  let text = fs.read_text(path)?
  return text.len()
}
```

## Money with `std.decimal`

`f64` cannot hold `0.1` exactly, so do not use it for money. `std.decimal` keeps a whole number of the smallest unit and the number of decimal places.

```
import std.decimal

let price = decimal.new(19999, 2)
let tax = price.mul(decimal.new(18, 2)).round(2)
print(price.add(tax).to_str())
```

`new`, `from_int`, `parse`, `add`, `sub`, `mul`, `div(other, places)`, `round(places)`, `compare`, `neg`, `to_str`. Rounding goes away from zero at one half. There can be at most 18 places. A result that does not fit stops the program.

## Another name for a type

`type Marks = [i64]` gives a type a second name. It is the same type, so the two mix freely. The new name starts with a capital letter and has a small letter, like other types. `pub type` can be used from another file as `file.Marks`. An alias cannot be generic and cannot be used to write a struct literal.

## Loops over lists and maps

```pn
fn main() {
  var price: Map<str, i64> = Map.new()
  price["chai"] = 10
  price["doodh"] = 30
  for name, rupees in price { print(name, rupees) }
  for i, name in ["a", "b"] { print(i, name) }
}
```

With one name a list gives each value. With two it gives the position and the value. A map needs two names: the key and the value. The list or map cannot be changed inside its own loop.

## Lists, text, CSV and paths

`std.list`, `std.text`, `std.csv` and `std.path` are written in Pranish. A character is one Unicode scalar, the same count as `len` and `chars`. An empty input, a negative count or a count past the end returns a value or `None`. `csv.parse` fails with `CsvError` when the text is not valid CSV. `sum` still stops if the total passes the limit of `i64`.

`sum(items)` adds `i64` values. An empty list is `0`. A total past the limit of `i64` stops the program, like any other `+`. There is no numeric bound, and a built-in number cannot implement an interface, so one generic `sum` cannot cover `f64` and the other widths.

`min` and `max` need `Ord`. An empty list is `None`. Equal values keep the first one. Comparison is the language's `<` and `>`.

`index_of(items, wanted)` is the first index where `==` holds, or `None`.

`unique` keeps the first of each value, in the same order.

`chunk(items, size)` splits into lists of that length. The last list is shorter when the length does not divide. `None` when `size` is below `1`. A size past the end is one list of everything that is there.

`reversed` returns a new list, back to front. The list passed in stays as it is.

`prefix(items, n)` is the first `n` values. The name is `prefix` because `take` is a keyword. `n` below `1` gives an empty list. `n` past the end keeps the whole list. `skip(items, n)` drops the first `n`. `n` below `1` drops nothing. `n` past the end gives an empty list.

`pad_left`, `pad_right` and `center` make the text a given width. The fill is used one character at a time, and it repeats. `center` puts any extra character on the right. A width that is smaller than the text, zero or negative, and an empty fill, all return the text unchanged.

`count(text, part)` is how many times `part` occurs, without overlap. An empty `part` is `0`.

`is_digit` is true only when the text is not empty and every character is a decimal digit from one of these sets: ASCII `0-9`, Arabic-Indic `٠-٩`, Extended Arabic-Indic `۰-۹`, Devanagari `०-९`, fullwidth `０-９`. Other digits, and an empty text, are false.

`words` splits on the spaces that `trim` removes: space, tab and the line breaks. An empty text, or only those spaces, is an empty list. A space from another script stays inside a word.

`title` makes the first character of each word upper case and the rest lower case, then joins the words with one space. Only ASCII letters change case.

`csv.parse(text)` returns rows of fields, or fails `CsvError.Invalid(str)`. A comma separates fields. `\n`, `\r\n` and a lone `\r` separate rows. A field in `"` may contain commas and line breaks, and a quote inside it is written twice. A quote that never closes, text after a closing quote, or a quote that does not wrap the whole field, all fail. An empty text is no rows. A line break at the end does not add another row. A blank line is one empty field.

`csv.write(rows)` joins fields with `,` and rows with `\n`, and ends with `\n` when there is at least one row. A field that contains a comma, a quote or a line break is quoted. `parse(write(rows))` gives the same rows. A row with no fields is written as an empty line, which reads back as one empty field. An empty list of rows is `""`.

`path.join(parts)` joins with `/`. An empty part is skipped. A part that starts with `/` or `\`, or with a drive letter and `:`, replaces what came before. An empty list is `""`. A part that already ends in `/` or `\` keeps that separator.

`path.name` is the last part. A trailing separator is removed first, so `a/b/` is `b`. The root and an empty path are `""`.

`path.extension` is the text after the last `.` in the name, without the dot. It is `""` when there is no dot, the only dot is first (`.gitignore`), or nothing follows the dot (`a.` and `..`).

`path.parent` drops the last part. It is `None` for an empty path, a single part, and the root `/` or `\`. The parent of `/a` is `/`. These functions do not treat `.` or `..` as special, and they do not rewrite one separator into the other.

## Function values

A function is a value. Write one in place with `fn`, or use the name of a function.

```pn
struct Button { label: str, click: fn(str) -> str }

fn double(x: i64) -> i64 { return x * 2 }

fn adder(n: i64) -> fn(i64) -> i64 {
  return fn(x) => x + n
}

fn main() {
  let xs = [1, 2, 3, 4]
  let limit = 2
  print(xs.map(fn(x) => x * 2))
  print(xs.map(double))
  print(xs.filter(fn(x) => x > limit))
  print(xs.fold(0, fn(sum, x) => sum + x))
  print(xs.any(fn(x) => x == 3), xs.all(fn(x) => x > 0))
  print(xs.find(fn(x) => x > 9) ?? -1)

  let add_ten = adder(10)
  print(add_ten(5))

  let button = Button { label: "Go", click: fn(name) => "${name}!" }
  print(button.click("Asha"))

  let longer = fn(a: str, b: str) -> str {
    if a.len() >= b.len() { return a.clone() }
    return b.clone()
  }
  print(longer("chai", "kaju katli"))
}
```

- The type is written `fn(i64, str) -> bool`; leave out `->` when nothing comes back.
- Lists have `map`, `filter`, `fold(start, f)`, `any`, `all` and `find`.
- A function value keeps **its own copy** of the numbers, `bool`, text and functions it uses, taken when it is made. A list, map or struct cannot go inside; pass it as a parameter.
- Changing a copied name inside is refused, because it would change nothing outside.
- A function value cannot fail, and its parameters are only read.

## Tasks: doing several things at once

A task runs beside the rest of the program. `spawn` starts one, and it is written inside `scope { }`. The scope does not end until every task in it has ended.

```pn
fn square(n: i64) -> i64 { return n * n }

fn main() {
  scope {
    let a = spawn square(3)
    let b = spawn square(4)
    print(a.wait() + b.wait())
  }
}
```

`spawn` takes a call of your own function, or a block: `spawn { ... }`. The result is a `Task<T>`, and `wait()` gives the value. If the function can fail, `wait()` can fail the same way, so you write `t.wait()?` or use `catch`. A task that can fail has to be waited for.

**A task works on its own copy.** Changing a value from outside inside a task is refused (`E0152`), so two tasks can never change the same thing by accident. A list given with `take` moves into the task without being copied. A database connection, a web request, a `ui` window and a C pointer cannot be given to a task.

There are three ways to share.

A `Mutex` holds one value that only one task touches at a time:

```pn
fn main() {
  let total = Mutex.new(0)
  scope {
    for _ in 0..10 {
      spawn {
        total.with(fn(mut n) => { n += 1 })
      }
    }
  }
  print(total.get())
}
```

`with` lends you the value and holds the lock while the block runs. The block cannot `return`, `break`, use `?` or start tasks. `get()` gives a copy and `set(x)` replaces the value.

A `Channel` passes values from one task to another:

```pn
fn worker(jobs: Channel<i64>, done: Channel<str>) {
  while true {
    let n = jobs.recv() else { return }
    done.send("${n} done")
  }
}

fn main() {
  let jobs: Channel<i64> = Channel.new(8)
  let done: Channel<str> = Channel.new(8)
  scope {
    spawn worker(jobs, done)
    spawn worker(jobs, done)
    for n in 0..4 { jobs.send(n) }
    jobs.close()
  }
  print(done.len())
}
```

`Channel.new(8)` has room for 8 values. `send` waits while it is full. `recv` waits while it is empty, and gives nothing once the channel is closed and empty. `close` tells the receivers that no more is coming.

An `Atomic` holds one `i64` that tasks can read and update without a lock:

```pn
fn main() {
  let count = Atomic.new(0)
  scope {
    for _ in 0..4 {
      spawn {
        count.add(1)
      }
    }
  }
  print(count.load())
}
```

`Atomic.new(n)` creates an atomic `i64`. `load()` reads it, `store(n)` replaces it, `add(n)` adds `n` and returns the new value (stopping the program on overflow, as plain `+` does), and `swap_if(expected, new)` replaces the value with `new` only if it currently equals `expected`, returning `bool`.

Cancellation is cooperative (`import std.task`):

```pn
import std.task

enum WorkError { Stopped }

fn fail_now() fails WorkError {
  fail .Stopped
}

fn main() {
  let ch: Channel<i64> = Channel.new(1)
  scope {
    let a = spawn {
      let _ = ch.recv() else {
        print(task.cancelled())
        return
      }
    }
    let b = spawn fail_now()
    b.wait() catch _e {}
    a.wait()
  }
}
```

Things to know:

- A scope waits for its tasks. A worker that waits on a channel nobody closes keeps the program waiting for ever, unless the scope is cancelled. `close()` on a server or listener wakes the tasks that wait on it, and they get an error.
- When a task in a `scope` fails, or the body of the `scope` fails after spawning, the scope becomes cancelled and the error is passed on. No thread is ever killed from outside.
- `task.cancelled()` returns `true` if the current scope has been cancelled, and `false` outside a task. A nested `scope` inside a cancelled task is cancelled too.
- When a scope is cancelled, any task blocked in `Channel.recv()` wakes up and gets `.None`; any task blocked in `Channel.send(v)` wakes up, discards `v`, and returns.
- A panic in any task stops the whole program.
- Every task is one thread of the computer. For thousands of jobs, start a few workers and send the jobs through a `Channel`.

## Several files

`import bill` reads `bill.pn` next to the main file, `import forms.login` reads `forms/login.pn`. Use `bill.new()`, `bill.Bill`, `bill.MAX`. `import bill.Bill` brings one type, `import bill as b` renames. Only `pub` names, fields and functions are visible outside their file. `examples/shop` shows a program with three files. A `pranish.toml` beside the main file can name local packages; see Packages.

## Standard modules

| Module | Contents |
|---|---|
| `std.fs` | `read_text`, `write_text`, `exists` |
| `std.draft` | `save(name, text)`, `load(name)`, `previous(name)`, `clear(name)` |
| `std.io` | `read_line() -> str?` |
| `std.env` | `args() -> [str]`, `get(name) -> str?` |
| `std.log` | `info`, `error` |
| `std.task` | `cancelled() -> bool` |
| `std.time` | `now`, `now_local`, `now_ms`, `local_offset_seconds`, `local_offset_at`, `parse`, `from_unix`, `from_unix_local`, `from_unix_ms`, `from_parts`, `sleep_ms`, `monotonic_ms`, `monotonic_ns`, `clock`, `diff_seconds`, `is_leap_year`, `days_in_month`; `DateTime`, `Weekday`, `Clock` |
| `std.math` | `sqrt cbrt pow hypot exp log log10 log2`, `sin cos tan asin acos atan atan2 sinh cosh tanh` (angles in radians), `floor ceil round trunc`, `abs min max` for any number type, `pi() e()`, `is_nan is_finite` |
| `std.random` | `Rng` (`seeded`, `fresh`, `next_u64`, `int`, `float`, `bool`, `bytes`, `choose`, `shuffle`), and top-level `seeded`, `int`, `float`, `bool`, `bytes`, `choose`, `shuffle` |
| `std.list` | `sum`, `min`, `max`, `index_of`, `unique`, `chunk`, `reversed`, `prefix`, `skip` |
| `std.text` | `pad_left`, `pad_right`, `center`, `count`, `is_digit`, `words`, `title` |
| `std.csv` | `parse`, `write`; `CsvError { Invalid(str) }` |
| `std.path` | `join`, `name`, `extension`, `parent` |
| `std.stats` | on `[f64]`: `sum` (keeps small parts that plain adding loses), `mean median variance sample_variance deviation`; no value for too few numbers |
| `std.linear` | `dot norm cross`, `transpose multiply solve determinant` on `[[f64]]`; no value for wrong sizes or a matrix with no single answer |
| `std.complex` | `Complex` (`re`, `im`): `new`, `add`, `sub`, `mul`, `div`, `abs`, `arg`, `conjugate`, `exp`, `sqrt`, `to_text` |
| `std.bigint` | `BigInt`, `DivMod`, `BigIntError`: `zero`, `from_i64`, `from_str`, `add`, `sub`, `mul`, `div_mod`, `div`, `rem`, `cmp`, `eq`, `lt`, `le`, `gt`, `ge`, `neg`, `abs`, `is_zero`, `signum`, `to_text` |
| `std.ode` | `Step`: `rk4`, `rk4_path`, `rk4_step` for `[f64]`, `simpson` for integrating `fn(f64) -> f64` |
| `std.vector` | `Vec2 Vec3 Vec4 Mat4`: `add sub scale dot cross length normalize`, `mul mul_vec3 mul_vec4 translate rotate_x rotate_y rotate_z perspective look_at` |
| `std.graph` | `Graph` (`Edge`, `Path`): `bfs`, `dfs`, `shortest_path` (Dijkstra), `topological_order`, `connected_parts` |
| `std.plot` | SVG charts (`Style`, `View3d`): `line`, `bar`, `scatter`, `pie`, `scatter_3d`, `surface_3d`, `escape` |
| `std.algo` | `binary_search`, `lower_bound`, `sort_by`, `MinHeap`, `PriorityQueue`, `Queue`, `Set`, `gcd`, `lcm`, `primes` |
| `std.collections` | `Set` (hash buckets, insertion order), `BTreeMap` (order 4), `Deque`, `BitSet` (`test_bit`), `RingBuffer`, `PriorityQueue` (`new_min`, `new_max`), `RangeIter`, `SliceIter` |
| `std.crypto` | `sha256`, `hmac_sha256`, `sha1`, `sha1_bytes`, `equal`, `base64`, `from_base64`, `base64_bytes`, `from_base64_bytes`, `token` |
| `std.process` | `run([str], input) -> Output { code, out, err }`, `exit(code)` |
| `std.hw` | `os()`, `arch()`, `cpu_cores()`, `ram_mb()`, `cpu_brand()`, `simd()`, `gpu_name()`, `info() -> HardwareInfo` |
| `std.json` | `parse`, `quote`; `Json` with `to_text field text number bool items` |
| `std.regex` | `compile` gives a `Pattern` with `matches`, `find`, `find_all`, `captures`, `captures_all`, `replace`, `replace_all`, `split`; `Match` (`text`, `start`, `end`, `groups`, `group`); `RegexError { Bad(str) }` |
| `std.fetch` | `get(url)`, `post(url, kind, body)`, each giving `status`, `headers`, `body` |
| `std.toml` | `parse`; `Toml` with `field text int float bool items keys`; `TomlError { Invalid(str, i64) }` |
| `std.http` | `listen(host, port) -> Server`; `listen_free(host, port)` takes `port`, or the next free one of 20, or any free one; port `0` means any free one; `server.port` is the number that was taken; `Server.next() -> Request`; `Request` has `method path query headers body`, `header form html text json reply reply_with redirect redirect_with upgrade`; `request`, `escape` |
| `std.socket` | `accept`, `accept_with`, `Socket` (`receive`, `send_text`, `send_binary`, `ping`, `pong`, `close`, `close_with`, `sender`), `Message`, `SocketError`, `accept_key`, `encode_frame`, `encode_masked_frame`, `encode_close`, `decode_frame`, `decode_messages`, `decode_close`, `str_bytes`, `bytes_str`, `same_origin` |
| `std.web` | `page(title) -> Page`, `text`, `raw`, `el`, `link`, `attr`, `safe_url`, `sessions(ttl_seconds)`, `check_token`, `csrf_field`, `multipart`, `parse_multipart`, `safe_filename`, `safe_upload_path`, `send_html`, `send_redirect`; `WebError` |
| `std.ui` | `Screen.new(title)` with `text input number choice table picture button`; `ui.open()` opens a loopback browser window; `Window.wait(screen)` returns a `Press` with the button and field values; `window.close()` |

```pn
import std.http
import std.json

fn answer(name: str) -> str {
  var row: Map<str, json.Json> = Map.new()
  row["hello"] = json.Json.Text(name)
  return json.Json.Object(row).to_text()
}

fn main() fails {
  let server = http.listen_free("127.0.0.1", 8080)?
  while true {
    let r = server.next()?
    match r.path {
      "/" => r.html(200, "<h1>Namaste</h1>")
      "/hello" => r.json(200, answer(r.query.get("name") ?? "World"))
      _ => r.text(404, "Page not found")
    }
  }
}

test "answer" {
  assert answer("Asha") == "{\"hello\":\"Asha\"}"
}
```

One loop handles one request at a time. To handle several, start a few workers on the same server, each calling `next()`; `examples/server.pn` does this with 8:

```pn waits
import std.http

fn worker(server: http.Server) {
  while true {
    let request = server.next() catch _problem { return }
    request.text(200, "Namaste")
  }
}

fn main() fails {
  let server = http.listen_free("127.0.0.1", 8080)?
  scope {
    for _ in 0..8 { spawn worker(server) }
  }
}
```

A client that sends nothing holds one worker for up to 5 seconds. The server speaks plain HTTP, so put a reverse proxy with HTTPS in front of it on the internet.

## Web pages, sessions and uploads

`std.web` builds on `std.http` and `std.crypto` with safe defaults:

- **Safe HTML (`Page` and `Html`):** `web.page(title)` and `web.text(s)` escape every value inserted into text or attributes. Only `web.raw(html)` inserts unescaped HTML. Attribute names must be plain names (no `on*` handlers or `srcdoc`), `<script>`/`<style>`/`<iframe>` tags are refused in `web.el`, and `safe_url` / `link` refuse `javascript:`, `vbscript:`, `data:`, and control bytes.
- **Sessions:** `web.sessions(ttl_seconds)` keeps session data on the server and puts a random 256-bit `crypto.token()` id in a `Set-Cookie` header with `Path=/; HttpOnly; SameSite=Lax`. A store keeps at most `store.max` sessions (10000), dropping empty ones first. After a login call `store.renew(mut sess)` to give the session a new id. Expired, unknown, or forged cookies get a fresh empty session.
- **Form tokens:** each `Session` holds a random `token()`, `page.form` embeds it in `_csrf`, and `sess.verify_form(form)` compares it with `crypto.equal`.
- **Uploads:** `web.multipart(req)` and `web.parse_multipart_with(ct, body, limits)` parse `multipart/form-data` with limits on part count (`32`), part bytes (`1 MB`), and total bytes (`4 MB`), refuse truncated bodies, and clean client file names with `safe_filename` / `safe_upload_path` so `../` never reaches disk paths. `examples/notes_web.pn` shows a complete notes server.

```pn
import std.http
import std.web

test "web safety basics" {
  var pg = web.page("Hello")
  pg.text("<script>alert(1)</script>")
  pg.add(web.raw("<b>ok</b>"))
  let out = pg.html()
  assert not out.contains("<script>") and out.contains("<b>ok</b>")
  assert web.link("javascript:alert(1)", "x") fails web.WebError.UnsafeUrl(_)

  var store = web.sessions(60)
  let sess = store.open(http.request("GET", "/", Map.new(), ""))?
  assert sess.cookie().contains("HttpOnly") and sess.cookie().contains("SameSite=Lax")
  assert sess.verify_form({"_csrf": "wrong"}) fails web.WebError.BadToken
  assert web.safe_filename("../../secret.txt") == "secret.txt"
}
```

## WebSocket (`std.socket`)

`std.socket` implements server-side WebSockets (RFC 6455) on top of `std.http` and `std.crypto`:

- **Handshake:** `socket.accept(req)` verifies method `GET`, `Host`, `Upgrade: websocket`, `Connection: Upgrade`, `Sec-WebSocket-Version: 13`, a 16-byte Base64 `Sec-WebSocket-Key`, and a same-origin check (refusing foreign or `null` `Origin` headers with `403 Forbidden`). Use `socket.accept_with(req, allow_origin)` to control the `Origin` check.
- **Limits:** a client that sends nothing for 10 minutes is closed, and a write that is stuck for 30 seconds fails. One program holds at most 512 open sockets. A request without an `Origin` header is accepted, because only browsers send it.
- **Frames and messages:** `receive()` answers `Ping` with `Pong`, reassembles fragmented text and binary messages, and closes cleanly on `Close`. Every client frame must be masked; payload lengths over `sock.max_bytes` (default 1 MB) are refused with close code `1009` before allocating payload memory; reserved bits, unknown opcodes, fragmented or oversized control frames, bad continuations, and invalid close codes close with `1002`; invalid UTF-8 in text frames or close reasons closes with `1007`.
- **Byte helpers and tasks:** `encode_frame`, `encode_masked_frame`, `encode_close`, `decode_frame`, `decode_messages`, `decode_close`, and `accept_key` work directly on `[u8]` bytes without a network. A `Socket` can be moved into a `spawn` task (`take ws`) so live connections never block the server from answering other requests (`examples/chat_web.pn`).

```pn
import std.crypto
import std.http
import std.socket

test "websocket basics" {
  assert socket.accept_key("dGhlIHNhbXBsZSBub25jZQ==") == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
  let mask: [u8] = [0x37, 0xfa, 0x21, 0x3d]
  let raw = socket.encode_masked_frame(true, socket.OP_TEXT, socket.str_bytes("namaste"), mask)?
  let msgs = socket.decode_messages(raw, socket.DEFAULT_MAX_MESSAGE, true)?
  assert msgs.len() == 1
  let ok = match msgs[0] {
    .Text(t) => t == "namaste"
    _ => false
  }
  assert ok
  let bad = http.request("GET", "/ws", {
    "Host": "127.0.0.1:8080",
    "Origin": "http://evil.com",
    "Upgrade": "websocket",
    "Connection": "Upgrade",
    "Sec-WebSocket-Version": "13",
    "Sec-WebSocket-Key": crypto.base64("the sample nonce")
  }, "")
  assert socket.accept(bad) fails socket.SocketError.OriginDenied(_)
}
```

`std.ui` serves only on `127.0.0.1`, chooses a free port and opens the system browser. Every screen value is HTML-escaped; `picture` puts escaped text inside generated SVG. Each window has a system-random form secret and accepts only requests whose `Host` matches its own address and whose form carries that secret. `examples/calculator.pn` shows a small local screen.

What is typed into a window is kept by default. Closing the tab, pressing Esc or stopping the program loses nothing: the next time the same screen opens, the fields are filled again, with a line that says so and a button to discard it. The draft goes when the program has handled a button and waits again or closes. A field whose starting value the program has changed is not overwritten.

## Drafts

`std.draft` keeps text that must survive a crash. A save writes a new file and then puts it in place of the old one, so half a file is never left.

```pn
import std.draft

fn main() fails IoError {
  draft.save("letter", "Dear Asha")?
  print(draft.load("letter") ?? "nothing kept")
  draft.clear("letter")?
  print(draft.previous("letter") ?? "nothing kept")
}
```

`previous` gives the text from before the last change, also after `clear`. Drafts are kept in `~/.pranish/drafts` (or under `PRANISH_HOME`), readable only by you. They are not encrypted, so do not keep passwords in them.

## Getting a file back

`pranish fmt` keeps a copy of the file before it changes it. `pranish recover FILE` swaps the file with that copy, and running it again swaps back. The extension for RDCode and VS Code saves `.pn` files by itself.

```pn waits
import std.ui

fn main() fails {
  var window = ui.open()?
  var screen = ui.Screen.new("Name")
  screen.text("Enter your name")
  screen.input("name", "Name", "")
  screen.button("save", "Save")
  let press = window.wait(screen)?
  print(press.button, press.values.get("name") ?? "")
  window.close()?
}
```

## Networks

`std.net` speaks TCP and UDP over IPv4. `std.http` builds a web server on top of the same system.

```pn
import std.net

fn main() fails IoError {
  let server = net.listen_free("127.0.0.1", 9000)?
  let client = net.connect("127.0.0.1", server.port)?
  let peer = server.accept()?

  client.send_line("namaste")?
  print(peer.receive_line()? ?? "-")
  peer.send_line("hello")?
  print(client.receive_line()? ?? "-")

  client.close()
  peer.close()
  server.close()
  print(net.resolve("localhost")?)
  print(net.open_ports("127.0.0.1", 1, 30, 100))
}
```

- `connect`, `listen`, `listen_free`, `udp`, `resolve`, `is_open`, `open_ports`.
- A connection has `send`, `send_line`, `receive_line` (`None` when the other side closed), `receive_all` and `close`.
- A UDP socket has `send(host, port, text)` and `receive(wait_ms)`, which gives `None` when nothing came.
- A connection waits at most 30 seconds for the other side. Close what you open.
- Text only, IPv4 only, one thing at a time, and no encryption. Scan only machines that you own or may test.

`std.fetch` sends plain HTTP requests over `std.net`. `fetch.get(url)` and `fetch.post(url, kind, body)` return a response with its status, lower-case headers and body. Both can fail with `IoError`. Requests go as HTTP/1.0, response bodies are limited to 4 MB, `Content-Length` and chunked responses are read, and HTTPS URLs are refused before connecting. Answers must be UTF-8 text, so pictures and other binary files cannot be fetched yet.

## Learning from your mistakes

`pranish learn on` makes Pranish count your mistakes. When you meet one for the third, sixth or ninth time, it shows an example by itself. `pranish learn` lists your most common ones.

- Off until you turn it on. `learn off` stops it, `learn forget` erases it.
- Only message codes and counts are kept, in `.pranish/learned` in your home folder. No code, no names, nothing is sent anywhere.
- It never changes what a program means or does.

## Short forms

```pn
fn main() {
  let prices = {"chai": 10, "kaju": 90}
  var seen: Map<str, bool> = {}
  seen.set("chai", true)

  let n = 7
  let parity = if n % 2 == 0 { "even" } else { "odd" }
  let names = ["a", "b"]
  print("${n} is ${parity}: ${names.join(", ")}")
  print(prices, seen)
}
```

- A map is written `{key: value}`. `{}` needs a written type. A key written twice is refused.
- `if` can give a value: each branch is one value in braces and `else` is required.
- Text in quotes can stand inside `${...}`.
- `pranish test main.pn` also runs the `test` blocks of the files it imports.

## Databases

`std.db` uses the SQLite that the computer already has. `sql"..."` is its own type: `exec` and `query` take only that, never plain text.

```pn
import std.db

fn main() fails IoError {
  let conn = db.open(":memory:")?
  conn.exec(sql"CREATE TABLE users (name TEXT, age INTEGER)")?

  let name = "Asha"
  conn.exec(sql"INSERT INTO users VALUES (${name}, ${30})")?

  let least = 18
  for row in conn.query(sql"SELECT name, age FROM users WHERE age > ${least}")? {
    print(row.text("name"), row.int("age"))
  }
  conn.close()
}
```

- A value in `${...}` is sent to the database by itself. It can never change the meaning of the SQL, so no quotes are written around it. Values are numbers up to `i64`, `bool`, `str`, and these with `?` for `NULL`.
- `open` takes a file name or `":memory:"`. Foreign keys are checked and files use WAL.
- A database has `query`, `exec`, `changes`, `last_id`, `begin`, `commit`, `rollback` and `close`.
- A row has `text`, `int`, `float`, `flag`, `maybe`, `is_null` and `columns`. A missing column or a `NULL` read with `text` stops the program.
- One statement in each call. Table and column names are written in the SQL, not sent as values. Blob columns are not supported yet.
- SQLite is part of macOS and Windows 10 and later. On Linux it is the `libsqlite3` package.

## Graphics card

`std.gpu` runs a kernel on the graphics card through OpenCL, which macOS has and which Linux and Windows get with the card's driver. It works on Apple and NVIDIA cards. CUDA itself needs an NVIDIA card.

```pn
import std.gpu

fn main() fails {
  let a: [f32] = [1.0, 2.0, 3.0]
  let square = "__kernel void square(__global const float *a, __global float *out) { size_t i = get_global_id(0); out[i] = a[i] * a[i]; }"
  let out = gpu.run(square, "square", [a.clone()], 3) catch e {
    print("no result from the card: ${e}")
    return
  }
  print(out)
}
```

- `gpu.run(source, kernel, inputs, count)` gives the kernel one `__global float *` for each input and one more for the `count` numbers it returns. The kernel runs `count` times.
- `gpu.name()`, `gpu.add`, `gpu.multiply` and `gpu.matmul` are ready to use.
- A kernel is compiled once and kept for the next call.
- The kernel text is C for the card. Pranish does not check it: an index outside a list is not stopped there.
- Numbers are `f32`. A computer without a usable card gives `IoError`.
- To try kernels where there is no card, install an OpenCL driver for the processor (such as `pocl`) and set `PRANISH_OPENCL_CPU=1`.

## Vectors and matrices

`std.vector` provides `Vec2`, `Vec3`, `Vec4` and row-major `Mat4` for 2D and 3D math.

- Vectors have `new`, `zero`, `add`, `sub`, `scale`, `dot`, `length_sq`, `length`, `normalize`, `distance` and `lerp`. `Vec2` and `Vec3` add `cross`. `Vec4` has `xyz` and `project` (perspective divide by `w`). Zero-length or non-finite vectors normalize to the zero vector.
- `Mat4` has `identity`, `zero`, `from_list`, `at`, `mul`, `mul_vec4`, `mul_vec3`, `transform_dir`, `transpose`, `translate`, `scale`, `rotate_x`, `rotate_y`, `rotate_z`, `perspective` and `look_at`. Rotations use radians under the right-hand rule.

## Graphs

`std.graph` implements a weighted `Graph` with nodes numbered `0` to `n - 1`, either directed or undirected (`Graph.new(nodes, directed)`).

- `add_edge(from, to, weight)` and `neighbors(node)` ignore out-of-range node indices.
- `bfs(start)` and `dfs(start)` return visited node numbers in order.
- `shortest_path(start, goal)` runs Dijkstra's algorithm and returns `Path { distance, nodes }`, or `None` when no path exists, an index is invalid, or an edge has a negative or non-finite weight.
- `topological_order()` returns a topological order for a directed acyclic graph, or `None` for an undirected graph or a cycle.
- `connected_parts()` returns sorted node lists for each connected component (weakly connected when the graph is directed).

## Charts

`std.plot` writes SVG text using `Style` (`width`, `height`, `title`, `x_label`, `y_label`, `color`) and `View3d` (`rx`, `ry`, `rz`, `distance`, `fov`).

- 2D charts: `line(xs, ys, style)`, `scatter(xs, ys, style)`, `bar(labels, values, style)` and `pie(labels, values, style)`.
- 3D charts: `scatter_3d(points, view, style)` and `surface_3d(grid, view, style)`, rotated and projected through `std.vector` matrices with depth sorting.
- All text (`title`, axis labels, category labels, slice labels and color) is XML-escaped via `escape`, and non-finite or empty inputs produce a valid SVG without stopping the program.

## Algorithms

`std.algo` adds search, sorting, data structures and number helpers on top of lists and `std.list`:

- `binary_search(items, target)` and `lower_bound(items, target)` on sorted lists of `Ord` values.
- `sort_by(items, key)` performs a stable `O(n log n)` merge sort using `key: fn(T) -> K`.
- `MinHeap<T: Ord>`, `PriorityQueue<P: Ord, T>`, `Queue<T>` and `Set<K: Key>` (`union`, `intersect`, `difference`, `is_subset`).
- `gcd(a, b)`, `lcm(a, b)` and `primes(limit)` (Sieve of Eratosthenes).

## Complex numbers

`std.complex` provides `Complex { re: f64, im: f64 }`.

- `Complex.new(re, im)` constructs a number, and `add`, `sub`, `mul`, `div`, `abs`, `arg`, `conjugate`, `exp`, `sqrt` and `to_text` work on it.

## Big integers

`std.bigint` provides signed whole numbers of any size (`BigInt`).

- `BigInt.zero()`, `BigInt.from_i64(n)` and `BigInt.from_str(text)` build values; `from_str` fails with `BigIntError.Invalid(str)` on invalid text.
- `add`, `sub`, `mul`, `div_mod` (returning `DivMod { quotient, remainder }`), `div`, `rem`, `neg`, `abs`, `is_zero`, `signum`, `cmp`, `eq`, `lt`, `le`, `gt`, `ge` and `to_text`. Division by zero fails with `BigIntError.DivisionByZero`.

## Differential equations and integration

`std.ode` solves initial value problems and definite integrals over `f64`.

- `rk4(f, t0, y0, t1, steps)` and `rk4_path(f, t0, y0, t1, steps)` solve `y' = f(t, y)` for `y: [f64]` with the classic fourth-order Runge-Kutta method (`rk4_step` takes one step).
- `simpson(f, a, b, steps)` integrates `f: fn(f64) -> f64` over `[a, b]` using composite Simpson's rule for an even positive `steps`. Both return `None` when inputs are invalid.

## Cryptography

`std.crypto` provides hashing, message authentication, constant-time comparison, Base64 encoding and system-random tokens.

- `sha256(data)` returns the SHA-256 digest of the UTF-8 bytes of `data` as 64 lower-case hex characters.
- `hmac_sha256(key, data)` returns the HMAC-SHA-256 tag as 64 lower-case hex characters.
- `equal(a, b)` checks whether two texts match without stopping early on the first differing byte.
- `base64(data)` encodes the UTF-8 bytes of `data` with standard Base64 and `=` padding. `from_base64(text)` decodes it back to UTF-8 text and fails with `ParseError` if the input is invalid Base64 or not valid UTF-8.
- `token()` reads 32 random bytes from the system random source and returns 64 lower-case hex characters, or fails with `IoError`.

```pn
import std.crypto

fn main() fails {
  let digest = crypto.sha256("namaste")
  let mac = crypto.hmac_sha256("secret", "namaste")
  let encoded = crypto.base64("namaste")
  let decoded = crypto.from_base64(encoded)?
  let secret = crypto.token()?
  print(crypto.equal(decoded, "namaste"), digest.byte_len(), mac.byte_len(), secret.byte_len())
}
```

## TOML

`std.toml` parses the everyday part of TOML with `toml.parse(text) -> Toml fails TomlError`.

- Supported: `#` comments, `key = value` (bare, `"..."` and `'...'` keys), single-line basic `"..."` and literal `'...'` texts, decimal whole numbers (`Int(i64)`), decimal floats (`Float(f64)` with `.` or `e`/`E`), `true`/`false` (`Bool(bool)`), one-level `[table]` and dotted `[a.b]` headers (`Table(Map<str, Toml>)`), and single-line arrays (`List([Toml])`) of texts, whole numbers, decimals and booleans.
- Values are read with `field`, `text`, `int`, `float`, `bool`, `items` and `keys`.
- Not supported (every unsupported form fails with `TomlError.Invalid(str, i64)` instead of being skipped): multiline strings (`"""` and `'''`), multiline arrays, comments inside arrays, nested arrays, inline tables (`{ ... }`), arrays of tables (`[[...]]`), dotted keys (`a.b = 1`), dates and times, `inf`/`nan`, `0x`/`0o`/`0b` integers, `_` inside numbers, exponents (`1e3`), and `\u` escapes.

```pn
import std.toml

fn main() fails {
  let doc = "title = \"App\"\n[server]\nport = 8080\ntags = [\"web\", \"api\"]"
  let cfg = toml.parse(doc)?
  let srv = cfg.field("server") ?? toml.Toml.Bool(false)
  print((cfg.field("title") ?? toml.Toml.Bool(false)).text() ?? "")
  print((srv.field("port") ?? toml.Toml.Bool(false)).int() ?? 0)
  print((srv.field("tags") ?? toml.Toml.Bool(false)).items().len())
}
```

## Time

`std.time` provides UTC calendar dates and times, formatting and parsing in `"YYYY-MM-DD HH:MM:SS"` form, millisecond sleep, and a monotonic clock for measuring elapsed time.

- `now()` returns the current UTC `DateTime` (`year`, `month`, `day`, `hour`, `minute`, `second`, `weekday`). `now_ms()` returns the current Unix timestamp in milliseconds, and `from_unix(seconds)` / `from_unix_ms(ms)` convert timestamps to `DateTime`.
- `now_local()` (and `DateTime.now_local()`), `from_unix_local(seconds)`, `dt.to_local()`, `local_offset_seconds()`, and `local_offset_at(unix_seconds)` convert between UTC timestamps and local wall-clock `DateTime` using the system timezone offset.
- `DateTime` has `format()` (`"2026-12-30 14:05:09"`), `format_date()`, `format_time()`, `unix()`, `add_seconds(n)`, `add_days(n)`, and `diff_seconds(other)`. `Weekday` is `Monday` through `Sunday` with `number()` (`1` to `7`), `name()`, and `short_name()`.
- `parse(text)` and `from_parts(year, month, day, hour, minute, second)` validate leap years and calendar bounds and fail with `ParseError`. `is_leap_year(year)` and `days_in_month(year, month)` expose the same calendar rules.
- `sleep_ms(ms)` sleeps for at least `ms` milliseconds. `monotonic_ms()`, `monotonic_ns()`, and `Clock.start()` (`elapsed_ns()`, `elapsed_ms()`, `elapsed_seconds()`, `reset()`) use a monotonic clock that never moves backwards.

```pn
import std.time

fn main() fails {
  let t = time.parse("2026-12-30 14:05:09")?
  let next = t.add_days(2).add_seconds(61)
  print(next.format(), next.weekday, next.diff_seconds(t))

  let sw = time.Clock.start()
  time.sleep_ms(1)
  print(sw.elapsed_ms() >= 0, time.now().year >= 1970)
}
```

## One style

`pranish fmt FILE` rewrites that file into the one style. `pranish fmt --check FILE` changes nothing and exits with status 1 when the file would change.

Indent is two spaces. A binary operator has one space on each side. A comma or a colon has one space after it. A line has no trailing spaces. Blank lines come one at a time, and the file ends with one newline. The line breaks stay where the author put them, and nothing is reordered. Comments, text, numbers, names and Devanagari words stay as written.

A file that does not parse is left unchanged. The usual messages are shown.

```pn
fn main() {
  let total = 1 + 2
  print(total)
}
```

## Documentation

`pranish doc FILE` prints Markdown to standard output for every `pub` item in the file (structs with fields, enums with variants, constants, interfaces, functions including `fails`, and `pub` methods inside `impl`), in source order, with one heading per item and its signature in a `pn` code block. Signatures are taken from the source text so generics appear as written. When a file has no `pub` items, it prints a notice in English or Hindi (`--lang hi`).

```
pranish doc compiler/std/csv.pn
```

## Linting and auditing

`pranish lint FILE` checks the parsed program (the main file, imported project files, and local packages, never the standard library) for common style and bug patterns without duplicating `check` warnings (`W0001` to `W0005`). Each finding has a code (`L0001` to `L0008`), file, line, message and help line in English or Hindi (`--lang hi`). `--json` outputs the same JSON format as `check --json`. It exits 0 when nothing is found and 1 when findings exist. Name a `catch` variable starting with `_` (such as `catch _ignored {}`) when an empty `catch` block is intentional.

`pranish audit FILE` lists, with file and line, every `unsafe` block and every `extern "C"` header, source, library and function in the program and its local packages, together with each local package and its version. It reports only and exits 0.

```
pranish lint main.pn
pranish audit main.pn
```

## System check

`pranish doctor` prints the Pranish version, OS and CPU architecture, detected C compiler (`cc`/`gcc`/`clang`/`zig`) and version, debugger (`lldb`/`gdb`), embedded standard module count, embedded runtime headers, and a compiler self-check in English or Hindi (`--lang hi`). It exits 0 when a C compiler is found and 1 when missing.

```
pranish doctor
pranish --lang hi doctor
```

## Scanning a file

`pranish scan FILE` runs the checker that belongs to that file. It does not run the file, and it does not run anything from the file's folder. The name is never given to a shell. A name that starts with `-` is still the file name.

| Ending | Checker |
|---|---|
| `.pn` | the normal Pranish check |
| `.py`, `.pyw` | `python3 -I -c` and the built-in `compile` function, so the file is not run |
| `.c`, `.h` | `cc -fsyntax-only -Wall -Wextra`; headers beside the file are found |
| `.cpp`, `.cc`, `.cxx`, `.C`, `.hpp`, `.hh`, `.hxx` | `c++ -fsyntax-only -Wall -Wextra` |
| `.rs` | `rustc --edition 2021 --emit=metadata -o` in a temporary folder |
| `.go` | `gofmt -e`, then `go vet` only when that cannot run the file |
| `.js`, `.mjs`, `.cjs` | `node --check` |

Each mistake is the file, the line, the checker's message, and one short tip. `--lang hi` (or `PRANISH_LANG=hi`) writes the tip and the other sentences in Hindi. If a checker is not on `PATH`, the message names it and says `not installed`.

```
notes.py:4: invalid syntax
tip: Check this line for a missing colon, bracket or quote.
```

## Building AI: tensors and neural networks

Pranish itself uses no AI. These libraries are for programs that do. A matrix is `[[f64]]`, and a call gives `none` when the shapes do not fit.

`std.tensor` has `create`, `zeros`, `random`, `matmul` (matrix product), `multiply` (place by place), `add`, `subtract`, `scale`, `transpose`, `sum`, `relu`, `sigmoid`, `tanh` and `softmax`.

`std.nn` has dense, embedding and attention layers, each with its backward step, the losses `mse`, `cross_entropy` and `logit_loss` with their gradients, `descend` and `adam` to learn, saving and reading weights, and a small vocabulary for text. There is no automatic differentiation: you call the backward functions in reverse order, as `examples/learn_xor.pn` shows.

```
import std.nn
import std.tensor

fn main() {
  let layer = nn.dense(2, 3, 1) else { return }
  let out = nn.dense_forward(layer, [[0.5, -0.5]]) else { return }
  let chances = tensor.softmax(out) else { return }
  print(chances[0].len())
}
```

This code runs on the processor, one core. It is for learning and small models, not for training large ones.

## Editors

`pranish lsp` speaks the Language Server Protocol, so any editor that knows it can show mistakes, complete names, describe what is under the cursor, jump to a definition, list every use of a name, show the parameters of a call while it is typed, and rename inside a file. The mistakes are the ones `pranish check` reports, with the message in English and Hindi, and they are refreshed on every change. A mistake in an imported file is shown on the `import` line that leads to it, with the file, line and column. A suggestion in a mistake, such as "did you mean", is offered as a quick fix. A rename that would leave the program wrong, or change which thing a name means, is refused. A `pub` name is not renamed, because other files may use it. The extension in `editors/vscode` uses it in VS Code and RDCode. The setting `pranish.output` chooses where a running program writes: the terminal, or a box of its own.

## Tuples

A tuple groups two or more values of possibly different types: `(i64, str)` or `(i64, i64, bool)`. Read parts by position with `.0`, `.1`, ..., or unpack them with `let (a, b) = value` and `var (a, b) = value`. `(x)` stays a plain bracketed expression. Tuples follow the same ownership rules as structs, and support `print`, `==` and `.clone()`.

```pn
fn swap(take p: (i64, str)) -> (str, i64) {
  let (n, label) = p
  return (label, n)
}

test "tuples" {
  let pair: (i64, str) = (1, "chai")
  var triple = (10, 20, "ok")
  triple.0 += 5
  assert pair.0 == 1 and pair.1 == "chai"
  assert swap(take pair) == ("chai", 1)
  let (a, b, c) = triple
  assert a == 15 and b == 20 and c == "ok"
}
```

## Arenas and handles

An `arena` block holds values of one type in one place until the block ends. A `Handle<T>` is a small copy value that names an element inside the arena that made it.

```pn
struct Node { name: str, next: Handle<Node>? }

fn append(mut nodes: Arena<Node>, name: str, next: Handle<Node>?) -> Handle<Node> {
  return nodes.add(Node { name: name, next: next })
}

test "arenas" {
  arena nodes {
    let a = append(mut nodes, "a", .None)
    let b = nodes.add(Node { name: "b", next: a })
    nodes[a].next = b
    assert nodes[b].name == "b" and nodes.len() == 2
  }
}
```

- `arena NAME { ... }` creates the arena for that block; the element type comes from the first `NAME.add(value)` (or a typed `Arena<T>` parameter), and all elements are freed when the block ends, including on `return`, `?`, `break` and `continue`.
- `NAME[handle]` reads or updates an element or its fields, and `NAME.len()` counts the elements.
- Every arena has its own number and every `Handle<T>` carries it; indexing with a handle from an ended or different arena stops the program.
- An arena cannot be returned, stored, cloned, or given to a task; pass it to a function as `mut nodes: Arena<Node>` or `nodes: Arena<Node>`.

## Shared and weak references

`Shared<T>` lets several owners share one value on the heap by reference counting, and `Weak<T>` points to the same box without keeping the value alive.

```pn
struct TreeNode {
  name: str
  parent: Weak<TreeNode>?
  children: [Shared<TreeNode>]
}

test "shared and weak" {
  let a = Shared.new([1, 2])
  let b = a.clone()
  a.with(fn(mut xs) => { xs.push(3) })
  assert b.get() == [1, 2, 3]

  let root = Shared.new(TreeNode { name: "root", parent: .None, children: [] })
  let child = Shared.new(TreeNode { name: "leaf", parent: root.weak(), children: [] })
  root.with(fn(mut r) => { r.children.push(child.clone()) })

  var parent_name = ""
  child.with(fn(mut c) => {
    match c.parent {
      .Some(w) => {
        match w.upgrade() {
          .Some(p) => { parent_name = p.get().name }
          .None => {}
        }
      }
      .None => {}
    }
  })
  assert parent_name == "root"
}
```

- `Shared.new(value)` moves `value` in; `s.clone()` makes another owner of the same value without copying `value`, while plain assignment and parameters move or borrow as for other owned values.
- `s.get()` returns a copy of the value, `s.set(x)` replaces it, and `s.with(fn(mut v) => { ... })` lends it for changing (with the same restrictions as `Mutex.with`: no `return`, `fail`, `?`, `scope`, or `spawn` inside). Calling `get`, `set`, or `with` on the same value through any owner while `with` is active stops the program.
- `s.weak()` gives a `Weak<T>`, and `w.upgrade()` gives `Shared<T>?` (`.None` once the last `Shared` is gone). The value is freed when the last `Shared` goes, and the box when the last `Weak` goes too.
- `Shared` and `Weak` cannot be given to a task (use `Mutex` or `Channel` instead). `==` is refused when a type can form a cycle through `Shared`, and printing stops at `Shared(<cycle>)`.

## Fixed arrays

A fixed array `[T; N]` holds `N` values of type `T`, where `N` is a whole number literal from `1` to `4096`. Write `[1, 2, 3, 4]` when the expected type is a fixed array, or `[value; N]` to repeat one value `N` times. Fixed arrays support `[i]` (reading and writing with bounds checks), `.len()`, `for x in a`, `==`, `.clone()`, `print`, struct fields, parameters and results. They cannot grow or shrink, so `push` and `pop` are refused (use `[T]` instead), and a constant index outside `0..N` is a compile error.

```pn
struct Box4 { items: [i64; 4] }

fn sum_four(a: [i64; 4]) -> i64 {
  var total = 0
  for x in a { total += x }
  return total
}

test "fixed arrays" {
  let a: [i64; 4] = [1, 2, 3, 4]
  var b = [0; 4]
  b[0] = 10
  let box4 = Box4 { items: a.clone() }
  assert a.len() == 4 and sum_four(a) == 10
  assert box4.items == [1, 2, 3, 4] and b != box4.items
}
```

## Text over several lines

A multiline text literal starts with `"""` followed by a line end, and ends with `"""` on a line of its own. The first line end is not part of the text, the indentation of the closing `"""` is removed from every non-empty line (a line with less indentation is an error), `${}` and the usual escapes work, and `"` may stand alone inside. `pranish fmt`, `pranish translate` and `pranish lsp` keep multiline text as written.

```pn
fn card(name: str) -> str {
  return """
    Hello, "${name}"!
      Welcome.
    """
}

test "multiline text" {
  assert card("Asha") == "Hello, \"Asha\"!\n  Welcome.\n"
}
```

## Packages

A program can use a local package. Put `pranish.toml` in the same folder as the main file:

```toml
[package]
name = "shop"
version = "1.0.0"

[dependencies]
money = { path = "../money" }
```

`path` is a folder on this computer, relative to the `pranish.toml` that writes it. That folder has its own `pranish.toml`, a `lib.pn`, and any other `.pn` files. `import money` reads `lib.pn`. `import money.coins` reads `coins.pn`. Names stay `pub` outside their file. A package may depend on another package. A chain that comes back to a package already in it is an error. The compiler does not download packages and does not run scripts.

`pranish lock main.pn` writes `pranish.lock` beside the main file. Each entry has the package name, version, path and a SHA-256 of that package's `.pn` files. When `pranish.lock` is present and a package no longer matches it, `check`, `run`, `build` and `test` stop and tell you to run `pranish lock` again.

## Not there yet

Forms arrive in v0.5; WebAssembly in v0.6. The compiler says so with `E0900`.

## Without an operating system

`pranish build kernel.pn --bare -o kernel.c` writes C that needs no operating system and no C library. You add the board part yourself: the first instructions, how a character reaches the screen or serial line, and `pn_bare_panic(why, line)`. `examples/kernel` boots on the QEMU `virt` machine for 64-bit ARM:

```
sh examples/kernel/build.sh out
qemu-system-aarch64 -M virt -cpu cortex-a53 -nographic -kernel out/kernel.elf
```

Under `--bare` there is no memory manager, so these are refused: `print`, lists, maps, building text, `fails`, function values, tasks, and a struct that holds a `str`. Numbers, `bool`, text written in the source, structs, enums, loops and `extern "C"` work. This is the first step towards an operating system, not an operating system: there are no drivers, no memory pages and no scheduler.

## Regular expressions

`regex.compile(pattern)` gives a `Pattern` or fails with `RegexError.Bad`. `matches` asks whether the whole text fits, `find` gives the first part that fits, and `find_all` gives every part, without overlaps. `captures` and `captures_all` return `Match` values with `text`, byte offsets `start` and `end`, `groups` (`groups[0]` is the full match and `groups[1..]` are parenthesized capture groups, `.None` when unmatched), and `group(n)`. `replace` and `replace_all` substitute the first or every non-overlapping match and expand `$0`..`$9` and `$$` in the replacement text. `split` divides text around every non-overlapping match. A pattern may use plain characters, `.` (any character except a new line), `^` and `$`, `(...)`, `(?:...)`, `|`, `*`, `+`, `?`, classes `[a-z]` and `[^a-z]`, and `\d`, `\w`, `\s`. Counts such as `{3}` and lazy forms such as `+?` are refused. `find_all` can take a long time on a long text.

```pn
import std.regex

fn main() fails {
  let word = regex.compile("[a-z]+")?
  print(word.find("id: 42 abc") ?? "")
  print(word.find_all("one 2 two"))
}
```

## Fetching a web page

`fetch.get(url)` and `fetch.post(url, kind, body)` give a `Response` with `status`, `headers` (names in small letters) and `body`, or fail with `IoError`. Both `http://` and `https://` work. With `https://` the server's certificate and name are checked, and there is no way to switch the check off. Over `http://` anyone on the way can read what you send. HTTPS uses the TLS library of the computer (Apple's on a Mac, OpenSSL on Linux); Windows does not ship one, so it fails there unless `libssl-3` is installed. `SSL_CERT_FILE` names your own list of trusted certificates. `net.connect_secure(host, port)` gives a secured connection for other protocols; on it, one task at a time reads or writes, so a waiting `receive` also holds back a `send` from another task. A new line in the address or in `kind`, or a space in the address, is refused. Very large answers fail.

```pn
import std.fetch

fn main() fails {
  let page = fetch.get("http://example.com/")?
  print(page.status)
}
```

## Debugging

`pranish debug file.pn` builds the program without optimising and opens it in `lldb` (or `gdb`). Set a stop with `breakpoint set --file file.pn --line 12`, then `run`, `next`, `step`, `frame variable`, `bt` and `continue`. In VS Code or RDCode, click left of a line and choose **Pranish: Debug this file**. `pranish build --debug` makes the same program without starting a debugger.

A variable shows with a number at the end, such as `name_3`, and a few helpers such as `t4` also show. Text and lists show their values with `lldb`; with `gdb` they show as the raw fields.

### Hindi synonyms and spelling variants

One file can mix English, shuddh Hindi, everyday spoken Hindi and Sanskrit. Besides the हिन्दी and संस्कृत columns, many keywords accept more Hindi words. Every form means exactly the same thing, so the program's result does not depend on which form is written.

| English | हिन्दी | संस्कृत | और रूप / more forms |
|---|---|---|---|
| import | लाओ | आनय | आयात |
| as | जैसे | इव | बतौर |
| pub | खुला | प्रकट | सार्वजनिक |
| const | स्थिर | नित्य | अचर |
| comptime | संकलनकाल | सङ्कलनकाल | सँकलनकाल |
| type | प्रकार | प्रकारः | किस्म |
| struct | ढाँचा | रचना | ढांचा संरचना सँरचना |
| enum | विकल्प | विकल्प | — |
| interface | अनुबंध | सन्धि | अनुबँध अनुबन्ध संधि समझौता |
| impl | लागू | साधय | कार्यान्वयन |
| for | हर | प्रति | प्रत्येक |
| extern | बाहरी | बाह्य | — |
| fn | फलन | विधि | फ़ंक्शन फ़ँक्शन फ़ङ्क्शन फंक्शन |
| test | जाँच | परीक्षा | परीक्षण परख |
| fails | विफलता | स्खलति | असफलता |
| needs | ज़रूरत | अपेक्षा | जरूरत आवश्यकता |
| let | मान | अस्तु | — |
| var | चर | चल | — |
| catch | पकड़ो | गृहाण | पकडो पकड़ पकड |
| else | वरना | अन्यथा | — |
| return | लौटाओ | प्रतिदेहि | वापस लौटा |
| fail | विफल | स्खल | चूक असफल |
| break | रुको | विरम | बस रोक |
| continue | आगे | अनुवर्त | अगला जारी |
| if | अगर | यदि | जो |
| in | में | अन्तः | मेँ अंतः भीतर |
| while | जबतक | यावत् | — |
| scope | दायरा | क्षेत्र | — |
| arena | अखाड़ा | रङ्ग | अखाडा रंग |
| unsafe | कच्चा | असुरक्षित | — |
| defer | बादमें | पश्चात् | बादमेँ |
| assert | पक्का | प्रतिज्ञा | सुनिश्चित |
| spawn | शुरू | सृज | आरंभ आरँभ आरम्भ |
| match | मिलाओ | अन्वय | मिलान |
| and | और | तथा | एवं एवँ |
| or | या | अथवा | — |
| not | नहीं | नहि | नहीँ |
| true | सही | सत्य | सच |
| false | गलत | असत्य | झूठ |
| self | खुद | स्व | स्वयं स्वयँ |
| mut | बदल | विकार्य | — |
| take | सौंपो | आदान | सौँपो सौम्पो |
| print | लिखो | मुद्रय | छापो बताओ |
| panic | घबराओ | त्रस्य | — |
| new | नया | नव | नवीन |
| i8 | पूर्ण8 | अङ्क8 | अंक8 |
| i16 | पूर्ण16 | अङ्क16 | अंक16 |
| i32 | पूर्ण32 | अङ्क32 | अंक32 |
| i64 | पूर्णांक | पूर्णाङ्क | पूर्णाँक |
| u8 | धन8 | धनाङ्क8 | धनांक8 |
| u16 | धन16 | धनाङ्क16 | धनांक16 |
| u32 | धन32 | धनाङ्क32 | धनांक32 |
| u64 | धन64 | धनाङ्क64 | धनांक64 |
| usize | सूचकांक | सूचकाङ्क | सूचकाँक |
| f32 | दशमलव32 | दशांश32 | दशाँश32 |
| f64 | दशमलव | दशांश | दशाँश |
| bool | तर्क | तार्किक | — |
| str | पाठ | वाक्य | — |
| Map | कोश | कोश | — |
| Self | खुदप्रकार | स्वप्रकार | — |
| None | कुछनहीं | रिक्त | कुछनहीँ |
| Some | कुछ | किञ्चित् | किंचित् |
| Ord | क्रमयोग्य | क्रमार्ह | — |
| Key | कुंजीयोग्य | कुञ्चिकार्ह | कुँजीयोग्य कुञ्जीयोग्य कुंचिकार्ह |

Spelling variants are accepted too. A nukta letter written as one character or as a letter plus nukta is the same word, and the nukta may be left out: ज़रूरत and जरूरत both mean `needs`. Chandrabindu and anusvara are read the same way, and so is a nasal written as a conjunct of the same sound: ढाँचा and ढांचा mean `struct`, पूर्णाङ्क and पूर्णाँक mean `i64`. The one exception is जांच (with anusvara), which stays a normal name because existing programs use it as a function name; जाँच (with chandrabindu) means `test`.

दिखाओ is not a word for `print`, because existing Hindi programs use it as a method name.

Only single words are keywords. A phrase such as जब तक with a space is two words, so write जबतक.

To rewrite every keyword of a file in one language, use `pranish fmt --to hi FILE` (or `--to sa`, `--to en`). It formats the file and replaces each synonym and spelling variant with the standard word of that language. `pranish translate --to hi FILE` does the same replacement without formatting. `pranish words --all` lists every accepted form of every word.
