# Pranish Tutorial (Hinglish)

Is guide mein hum bilkul shuru se — install karne se lekar ek poora dukaan billing web app (`examples/billing/`) banane tak — kadam-kadam par seekhenge. Har kadam mein ek chhota, poora `.pn` program diya gaya hai.

---

## Shuru karne se pehle: Install karna

Pranish `.pn` code ko C11 mein badalkar ek C compiler se tez native program banata hai. Iske liye do cheezein chahiye:

1. **Rust** (`cargo` aur `rustc`) — [rustup.rs](https://rustup.rs) se
2. **Ek C compiler** (`gcc`, `clang`, ya `zig cc`)

Platform ke hisab se setup:

- **macOS:** `xcode-select --install` chalayein, phir Rust install karein, phir `sh tools/install.sh`
- **Linux:** `sudo apt install gcc` (ya `dnf`), phir Rust install karein, phir `sh tools/install.sh`
- **Windows:** Rust aur MinGW-w64 (ya Zig) install karein, phir PowerShell mein `.\tools\install.ps1`

Poori jaankari [INSTALL.md](INSTALL.md) mein hai. Install hone ke baad check karein:

```sh
pranish --version
pranish new hello
pranish run hello
pranish test hello
```

Agar error messages Hindi mein chahiye, to `--lang hi` jodein:

```sh
pranish check hello/src/main.pn --lang hi
```

---

## Kadam 1: Pehla program, variables aur `test`

Ek file `namaste.pn` banayein:

```pn
fn greet(name: str) -> str {
  return "Namaste, ${name}!"
}

fn main() {
  let shop = "Apni Dukaan"
  var count = 0
  while count < 2 {
    print(greet(shop), count)
    count += 1
  }
}

test "greet message" {
  assert greet("Asha") == "Namaste, Asha!"
}
```

Isse chalane aur test karne ke liye:

```sh
pranish run namaste.pn
pranish test namaste.pn
```

**Dhyan dene wali baatein:**

- Line ke end mein `;` nahi lagta. Nayi line hi statement khatam karti hai.
- `let` se bani value badal nahi sakti; `var` badal sakti hai.
- Text ke andar `${...}` se value jod sakte hain, lekin `${...}` ke andar quotes (`"`) nahi aa sakte. Pehle ek `let` mein rakh lein.
- `test "..." { ... }` ko `pranish test` chalata hai; `pranish run` sirf `main()` chalata hai.

---

## Kadam 2: Paise ka hisab (`i64`, `const`, `if`/`else`)

Dukaan ke hisab mein `f64` (decimal) se rounding ki galti ho sakti hai. Isliye har keemat ko **paise mein poori sankhya (`i64`)** rakhte hain — jaise Rs 45.50 ko `4550`.

```pn
const TAX_PERCENT: i64 = 18

fn tax(paise: i64) -> i64 {
  return (paise * TAX_PERCENT + 50) / 100
}

fn show(paise: i64) -> str {
  let rupees = paise / 100
  let rest = paise % 100
  if rest < 10 {
    return "Rs ${rupees}.0${rest}"
  } else {
    return "Rs ${rupees}.${rest}"
  }
}

fn main() {
  let price = 1003
  let gst = tax(price)
  print("Price:", show(price), "Tax:", show(gst), "Total:", show(price + gst))
}

test "tax aur formatting" {
  assert tax(1003) == 181
  assert tax(1002) == 180
  assert show(5) == "Rs 0.05"
  assert show(118055) == "Rs 1180.55"
}
```

**Dhyan dein:** `else` hamesha band hone wale `}` ke saath usi line par likhna hota hai: `} else {`.

---

## Kadam 3: `struct`, list `[T]`, `for` aur `impl`

Ab ek item ki line aur poora bill rakhne ke liye `struct` aur methods (`impl`) banate hain:

```pn
struct Line {
  item: str
  qty: i64
  price: i64
}

struct Bill {
  customer: str
  lines: [Line]
}

impl Bill {
  fn add(mut self, item: str, qty: i64, price: i64) {
    self.lines.push(Line { item: item, qty: qty, price: price })
  }

  fn subtotal(self) -> i64 {
    var sum = 0
    for l in self.lines {
      sum += l.qty * l.price
    }
    return sum
  }
}

fn main() {
  var b = Bill { customer: "Ravi", lines: [] }
  b.add("Copy", 2, 4500)
  b.add("Pen", 5, 1000)
  print(b.customer, b.subtotal())
}

test "bill subtotal" {
  var b = Bill { customer: "Asha", lines: [] }
  b.add("Pen", 3, 1000)
  assert b.subtotal() == 3000
}
```

**Dhyan dein:**

- Jo method `Bill` ko badalta hai (`add`), usmein `mut self` likhte hain, aur bill variable ko `var` banate hain.
- Jo method sirf padhta hai (`subtotal`), usmein sirf `self` likhte hain.
- Khali list `[]` ka type agar context se pata na chale (jaise `var items: [str] = []`), to `: [Type]` likhna zaroori hai.

---

## Kadam 4: Galti sambhalna (`enum`, `match`, `fails`, `?`, `??`, `catch`)

Pranish mein koi error chupchap ignore nahi ho sakta. Agar koi function fail ho sakta hai, to uske signature mein `fails ErrorType` likhna hota hai:

```pn
enum BillError {
  EmptyItem
  BadQty(i64)
}

fn add_check(item: str, qty: i64) -> i64 fails BillError {
  if item.trim().is_empty() { fail .EmptyItem }
  if qty < 1 { fail .BadQty(qty) }
  return qty
}

fn safe_qty(text: str) -> i64 {
  let n = i64.parse(text.trim()) ?? 1
  let ok = add_check("Pen", n) catch e {
    let msg = match e {
      .EmptyItem => "naam khali hai"
      .BadQty(q) => "galat ginti: ${q}"
    }
    print(msg)
    return 1
  }
  return ok
}

fn main() {
  print(safe_qty("3"), safe_qty("0"), safe_qty("abc"))
}

test "error checks" {
  assert add_check(" ", 1) fails BillError.EmptyItem
  assert add_check("Pen", 0) fails BillError.BadQty(0)
  assert safe_qty("-5") == 1
}
```

**Teen tareeke error sambhalne ke:**

1. `?` — error ko upar wale function ko bhej dein (usmein bhi `fails` hona chahiye).
2. `?? default` — agar fail ho ya `T?` khali ho, to seedha default value le lein.
3. `let x = ... catch e { ... }` — error pakdein; `catch` block se `return`, `fail`, `break` ya `continue` se nikalna zaroori hai.

---

## Kadam 5: Ownership aur `.clone()`

Pranish bina garbage collector ke memory turant khaali karta hai. Niyam chhote aur pakke hain:

1. Har value ka **ek malik** hota hai. Block khatam hote hi memory free ho jati hai.
2. Numbers, `bool` aur `str` apne aap copy ho jate hain.
3. Lists, maps, `struct` aur data wale `enum` move hote hain.
4. Agar kisi variable ko aap kisi function ko de rahe hain (`take`) ya list mein daal rahe hain, aur baad mein phir use karna chahte hain, to `.clone()` karein.

```pn
struct Item { name: str, price: i64 }

fn show_all(items: [Item]) {
  for x in items {
    print(x.name, x.price)
  }
}

fn add_item(mut items: [Item], take one: Item) {
  items.push(take one)
}

fn main() {
  var cart: [Item] = []
  let pen = Item { name: "Pen", price: 1000 }
  let book = Item { name: "Book", price: 4500 }
  add_item(mut cart, pen.clone())
  add_item(mut cart, take book)
  print("Still have:", pen.name)
  show_all(cart)
}
```

Call karte waqt `mut` aur `take` ko variable ke aage dohrana padta hai, taaki padhne wale ko saaf dikhe ki kaun si value badal rahi hai ya move ho rahi hai.

---

## Kadam 6: Generics aur `interface`

Jab alag-alag types par ek jaisa kaam karna ho — jaise `Line` list aur `Bill` list dono ko JSON array mein badalna — tab `interface` aur generics kaam aate hain:

```pn
import std.json

interface ToJson {
  fn to_json(self) -> json.Json
}

struct Line { item: str, price: i64 }

impl ToJson for Line {
  fn to_json(self) -> json.Json {
    var row: Map<str, json.Json> = Map.new()
    row["item"] = json.Json.Text(self.item)
    row["price"] = json.Json.Number(f64.from(self.price) ?? 0.0)
    return json.Json.Object(row)
  }
}

fn to_json_list<T: ToJson>(items: [T]) -> json.Json {
  var rows: [json.Json] = []
  for item in items {
    rows.push(item.to_json())
  }
  return json.Json.List(rows)
}

fn main() {
  let lines = [Line { item: "Tea", price: 1500 }, Line { item: "Bun", price: 2000 }]
  print(to_json_list(lines).to_text())
}

test "json list" {
  let lines = [Line { item: "Tea", price: 1500 }]
  assert to_json_list(lines).to_text() == "[{\"item\":\"Tea\",\"price\":1500}]"
}
```

**Dhyan dein:** `Map.new()` ke saath variable par `Map<K, V>` type likhna zaroori hai, aur `i64` se `f64` mein badalne ke liye `f64.from(x)` lagta hai (`as` sirf chhote safe conversions mein chalta hai).

---

## Kadam 7: JSON file save aur load (`std.fs`, `std.json`)

File mein likhne ke liye `fs.write_text` aur padhne ke liye `fs.exists` + `fs.read_text` hain:

```pn
import std.fs
import std.json

fn save_names(path: str, names: [str]) fails IoError {
  var rows: [json.Json] = []
  for n in names {
    rows.push(json.Json.Text(n))
  }
  fs.write_text(path, json.Json.List(rows).to_text())?
}

fn load_names(path: str) -> [str] fails IoError | json.JsonError {
  if not fs.exists(path) { return [] }
  let text = fs.read_text(path)?
  var out: [str] = []
  for j in json.parse(text)?.items() {
    out.push(j.text() ?? "")
  }
  return out
}

fn main() fails {
  let path = "sample_names.json"
  save_names(path, ["Asha", "Ravi"])?
  print(load_names(path)?)
}
```

Note: `fn main() fails` sirf `main` aur `test` par chal sakta hai; baaki functions mein error ka naam likhna zaroori hai.

---

## Kadam 8: Chhota web page aur form (`std.http`)

`std.http` se bina kisi extra library ke `127.0.0.1` par chhota web server chalta hai:

```pn
import std.http

fn page(items: [str]) -> str {
  var rows = ""
  for item in items {
    rows = "${rows}<li>${http.escape(item)}</li>"
  }
  let form = "<form method=post action=/add><input name=item required><button>Add</button></form>"
  return "<!doctype html><html><meta charset=utf-8><title>List</title><h1>Items</h1>${form}<ul>${rows}</ul></html>"
}

fn main() fails {
  var items: [str] = []
  let server = http.listen("127.0.0.1", 8080)?
  print("Open http://127.0.0.1:${server.port}")
  while true {
    let r = server.next()?
    match r.path {
      "/" => r.html(200, page(items))
      "/add" if r.method == "POST" => {
        let form = r.form()
        let item = (form.get("item") ?? "").trim()
        if not item.is_empty() {
          items.push(item)
        }
        r.redirect("/")
      }
      _ => r.text(404, "Page not found")
    }
  }
}

test "html escapes tags" {
  let html = page(["<b>hi</b>"])
  assert not html.contains("<b>hi</b>")
  assert html.contains("&lt;b&gt;hi&lt;/b&gt;")
}
```

Browser se aaye kisi bhi text ko HTML mein dikhane se pehle hamesha `http.escape(...)` se saaf karein.

---

## Kadam 9: Program ko kai files mein baantna (`import`, `pub`)

Bade program ko ek file mein rakhne ke bajay alag modules mein rakhna aasaan hai. `examples/billing/` mein paanch files hain:

1. `examples/billing/money.pn` — `TAX_PERCENT`, `tax`, `show`, aur text (`"45.50"`) ko bina float ke paise (`4550`) mein badalne wala `parse_paise`
2. `examples/billing/store.pn` — `ToJson` interface, generic `to_json_list<T: ToJson>` aur JSON field helpers
3. `examples/billing/bill.pn` — `Line`, `Bill`, `BillError`, `impl store.ToJson for Line`, `impl store.ToJson for Bill`, tax/total methods, aur JSON mein badalna
4. `examples/billing/main.pn` — `127.0.0.1` par web page aur forms (`/add`, `/save`, `/clear`, `/bills.json`) plus `test` blocks
5. `examples/billing/records.pn` — bills ko SQLite database mein rakhna: `std.db`, `sql"..."`, `begin` / `commit` / `rollback`

Doosri file mein koi function, `struct`, `enum`, `interface` ya `const` dikhane ke liye uske aage `pub` lagate hain (`pub struct`, `pub fn`, `pub const`, aur struct ke fields par `pub item: str`).

---

## Kadam 10: Poora Billing App chalana

Saare `test` blocks chalane ke liye:

```sh
pranish test examples/billing/main.pn
```

Billing web server chalane ke liye (default port `8080` aur database `bills.db`):

```sh
pranish run examples/billing/main.pn
```

Apne port aur database file ke saath:

```sh
pranish run examples/billing/main.pn 8080 my_bills.db
```

Phir browser mein `http://127.0.0.1:8080` kholein:

- Item ka naam, quantity, aur price (`45.50` ya `45`) daalkar **Add** karein.
- Subtotal, 18% Tax aur Total apne aap paise ke sahi hisab se dikhte hain.
- Customer ka naam daalkar **Save bill** dabayein — bill `bills.db` database mein save ho jata hai, band karke dobara chalane par bhi rehta hai, aur `/bills.json` par JSON dikhta hai.

Agar aap is program ko Hindi ya Sanskrit keywords mein dekhna chahein, to `pranish translate --to hi examples/billing/money.pn` chala kar dekh sakte hain.
