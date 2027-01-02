import pathlib
import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import signal
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SELFHOST_DIR = ROOT / "selfhost"
MAIN_SRC = SELFHOST_DIR / "main.pn"
PRIMARY_COMPILER = Path(str(pathlib.Path(__file__).resolve().parent.parent / "compiler/target/release/pranish"))
LOCAL_COMPILER = ROOT / "compiler" / "target" / "release" / "pranish"
EXPECTED_FILES = 12
TARGETS = (
    ("arm64", "--emit-arm64", bytes([0xCF, 0xFA, 0xED, 0xFE])),
    ("x86_64", "--emit-x86_64", bytes([0x7F, 0x45, 0x4C, 0x46])),
)
BUILD_TIMEOUT = 1800
EMIT_TIMEOUT = 300
NATIVE_TIMEOUT = 20
PROBE_TIMEOUT = 20

ARITHMETIC = """fn fib(n: i64) -> i64 {
  if n < 2 { return n }
  return fib(n - 1) + fib(n - 2)
}

fn main() {
  print(1 + 2 * 3)
  print((10 - 4) / 2)
  print(7 % 3)
  print(8 - 5)
  print(fib(15))
  var i = 0
  var acc = 0
  while i < 100 {
    acc += i * i
    i += 1
  }
  print(acc)
}
"""

STRUCTS = """struct Point { x: i64, y: i64 }
struct Line { a: Point, b: Point }

fn span(l: Line) -> i64 {
  return (l.b.x - l.a.x) + (l.b.y - l.a.y)
}

fn main() {
  let p = Point { x: 3, y: 4 }
  print(p.x + p.y)
  print(p.x * p.y)
  let l = Line { a: Point { x: 1, y: 2 }, b: Point { x: 10, y: 20 } }
  print(span(l))
}
"""

STRINGS = """fn main() {
  let name = "Pranish"
  print("hi ${name}")
  let s = "abcdef"
  print(s.slice(1, 4))
  print(s.byte_len())
  if s == "abcdef" { print(1) } else { print(0) }
  if s != "abcdeg" { print(1) } else { print(0) }
  if s.starts_with("abc") { print(1) } else { print(0) }
  if s.ends_with("def") { print(1) } else { print(0) }
  if s.contains("cde") { print(1) } else { print(0) }
  let n = 42
  print("n=${n}")
}
"""

VECTORS = """fn main() {
  var v: [i64] = []
  var i = 0
  while i < 5000 {
    v.push(i * 2)
    i += 1
  }
  print(v.len())
  print(v[0])
  print(v[2500])
  print(v[4999])
  var sum = 0
  for x in v {
    sum += x
  }
  print(sum)
}
"""

TAGGED_ENUMS = """enum Shape {
  Circle(i64)
  Rect(i64, i64)
}

fn area(s: Shape) -> i64 {
  match s {
    .Circle(r) => return 3 * r * r
    .Rect(w, h) => return w * h
  }
  return 0
}

fn maybe(b: bool) -> i64? {
  if b { return 7 }
  return .None
}

fn main() {
  print(area(.Circle(5)))
  print(area(.Rect(2, 3)))
  print(maybe(true) ?? 0)
  print(maybe(false) ?? 9)
}
"""

OPTION_ZERO = """fn pick(a: i64) -> i64? {
  return a
}

fn main() {
  print(pick(0) ?? 7)
  print(match pick(0) {
    .None => 99
    .Some(v) => v
  })
}
"""

BOOL_PRINT = """fn main() {
  print(1 < 2)
  print(2 < 1)
}
"""

FILE_IO = """import std.fs

fn main() {
  fs.write_text("@WORK@/io_probe.txt", "hello file") catch _e {
    print(0)
    return
  }
  let t = fs.read_text("@WORK@/io_probe.txt") catch _e {
    print(0)
    return
  }
  print(t)
  print(t.byte_len())
}
"""

CLI_ARGS = """import std.env

fn main() {
  let args = env.args()
  print(args.len())
  var i = 0
  while i < args.len() {
    print(args[i])
    i += 1
  }
}
"""

METHODS = """struct Counter {
  n: i64
}

impl Counter {
  fn bump(mut self, by: i64) -> i64 {
    self.n = self.n + by
    return self.n
  }
  fn get(self) -> i64 {
    return self.n
  }
}

fn main() {
  var c = Counter { n: 1 }
  print(c.bump(4))
  print(c.bump(10))
  print(c.get())
}
"""

VALUE_IF_TUPLE = """fn pair(a: i64) -> (i64, str) {
  return (a * 2, "dbl")
}

fn main() {
  let x = 5
  let y = if x > 3 { 100 } else { 200 }
  print(y)
  let (n, label) = pair(21)
  print(n)
  print(label)
  let t = pair(4)
  print(t.0)
  print(t.1)
}
"""

MATCH_FORMS = """enum Tok {
  Num(i64)
  Plus
  Minus
}

fn score(t: Tok) -> i64 {
  match t {
    .Num(v) if v > 10 => return 100
    .Num(v) => return v
    .Plus | .Minus => return -1
  }
  return 0
}

fn main() {
  print(score(.Num(50)))
  print(score(.Num(7)))
  print(score(.Plus))
  print(score(.Minus))
}
"""

BITWISE = """fn a(x: i64, y: i64) -> i64 { return x & y }
fn o(x: i64, y: i64) -> i64 { return x | y }
fn x_(x: i64, y: i64) -> i64 { return x ^ y }
fn l(x: i64, y: i64) -> i64 { return x << y }
fn r(x: i64, y: i64) -> i64 { return x >> y }

fn main() {
  print(a(12, 10))
  print(o(12, 10))
  print(x_(12, 10))
  print(l(3, 4))
  print(r(256, 3))
  print(a(-1, 255))
  print(o(-16, 5))
  print(x_(-1, 0))
  print(l(-3, 2))
  print(r(-16, 2))
  print(r(-1, 63))
  print(l(1, 62))
  print(12 & 10)
  print(12 | 10)
  print(12 ^ 10)
  print(3 << 4)
  print(-16 >> 2)
  print(~5)
  var m = 240
  m = m & 60
  m = m | 1
  m = m ^ 255
  m = m << 2
  m = m >> 1
  print(m)
}
"""

SIGNED_DIVISION = """fn d(x: i64, y: i64) -> i64 { return x / y }
fn m(x: i64, y: i64) -> i64 { return x % y }

fn main() {
  print(d(-7, 2))
  print(d(7, -2))
  print(d(-7, -2))
  print(m(-7, 2))
  print(m(7, -2))
  print(m(-7, -2))
  print(d(-1, 2))
  print(m(-1, 2))
  print(d(-8, 8))
  print(m(-8, 8))
  print(-7 / 2)
  print(-7 % 2)
  print(7 / -2)
  print(7 % -2)
  var q = -100
  q /= 7
  print(q)
  var s = -100
  s = s % 7
  print(s)
}
"""

NESTED_MATCH = """enum Leaf {
  Val(i64)
  Nil
}

enum Node {
  One(Leaf)
  Two(Leaf, Leaf)
  Zero
}

fn depth(n: Node, k: i64) -> i64 {
  return match n {
    .One(a) => match a {
      .Val(v) => match k {
        0 => v
        1 => match v {
          5 => 500
          _ => v * 10
        }
        _ => -v
      }
      .Nil => -1
    }
    .Two(a, b) => match a {
      .Val(x) => match b {
        .Val(y) => match x > y {
          true => x - y
          false => y - x
        }
        .Nil => x
      }
      .Nil => match b {
        .Val(y) => y
        .Nil => -2
      }
    }
    .Zero => -3
  }
}

fn main() {
  print(depth(.One(.Val(5)), 0))
  print(depth(.One(.Val(5)), 1))
  print(depth(.One(.Val(6)), 1))
  print(depth(.One(.Val(6)), 2))
  print(depth(.One(.Nil), 0))
  print(depth(.Two(.Val(9), .Val(4)), 0))
  print(depth(.Two(.Val(4), .Val(9)), 0))
  print(depth(.Two(.Val(4), .Nil), 0))
  print(depth(.Two(.Nil, .Val(8)), 0))
  print(depth(.Two(.Nil, .Nil), 0))
  print(depth(.Zero, 0))
}
"""

FIELD_MUTATION = """struct Inner { a: i64, b: i64 }
struct Outer { left: Inner, right: Inner, n: i64 }

fn poke(mut o: Outer) {
  o.n = o.n + 100
  o.right.b = -9
}

fn main() {
  var o = Outer { left: Inner { a: 1, b: 2 }, right: Inner { a: 3, b: 4 }, n: 5 }
  o.n = 6
  o.left.a = 10
  o.left.b += 20
  o.right.a -= 7
  o.right.b *= 5
  print(o.left.a)
  print(o.left.b)
  print(o.right.a)
  print(o.right.b)
  print(o.n)
  poke(mut o)
  print(o.n)
  print(o.right.b)
  print(o.left.a)
  var i = 0
  while i < 10 {
    o.left.a += i
    o.n = o.n ^ i
    i += 1
  }
  print(o.left.a)
  print(o.n)
  var v: [Inner] = [Inner { a: 1, b: 1 }, Inner { a: 2, b: 2 }]
  v[1].a = 77
  print(v[0].a)
  print(v[1].a)
}
"""

CONSTS_AND_MULTI_PRINT = """const HOUR: i64 = 60 * 60
const DAY: i64 = 24 * HOUR
const NAMES: [str] = ["a", "b"]
const PRIMES: [i64] = [2, 3, 5]
const EMPTY: [i64] = []
const TITLE: str = "clock"
const LOW: i64 = -9223372036854775807 - 1

fn flags() -> [bool] {
  return [true, false]
}

fn main() {
  print(DAY, NAMES)
  print(PRIMES, EMPTY, TITLE)
  print(TITLE, HOUR, 1 < 2, flags())
  var grid: [[i64]] = [[1, 2], [3]]
  print(grid)
  print(["q\\"uote", "back\\\\slash", "tab\\there"])
  print(LOW, 0, -7)
  var seen = [10, -20]
  seen.push(30)
  print(seen, seen[1], NAMES[0])
  print("in ${seen} and ${NAMES}")
  for flag in flags() {
    print(flag)
  }
  print(HOUR, DAY)
}
"""

LIST_REMOVE_OPT_ELSE_INTERP = """struct Item { name: str, n: i64 }

struct Shelf { items: [Item], tags: [str] }

fn largest(items: [Item]) -> Item? {
  if items.is_empty() { return .None }
  return items[0].clone()
}

fn count(ok: bool) -> i64? {
  if ok { return 0 }
  return .None
}

fn twice(x: i64) -> i64 { return x * 2 }

fn report(items: [Item]) {
  let big = largest(items) else {
    print("empty")
    return
  }
  print("big ${big.name} ${big.n} ${twice(big.n)} ${big.n > 1}")
}

fn zero(ok: bool) {
  let v = count(ok) else {
    print("no count ${count(ok)}")
    return
  }
  print("count ${v} ${count(ok)}")
}

fn main() {
  var xs = [10, 20, 30, 40]
  let gone = xs.remove(1)
  xs.remove(2)
  print(gone, xs, xs.len())
  var shelf = Shelf { items: [Item { name: "a", n: 1 }, Item { name: "b", n: 2 }], tags: ["x", "y", "z"] }
  let first = shelf.items.remove(0)
  print("${first.name} ${shelf.items.len()} ${shelf.items[0].name}")
  print("${shelf.tags.remove(0)} ${shelf.tags.pop()} ${shelf.tags}")
  var grid = [[1, 2], [3], [4]]
  let row = grid.remove(1)
  print(row, grid)
  var m: Map<str, i64> = Map.new()
  m.set("zero", 0)
  m.set("one", 1)
  m.remove("one")
  let z = m.get("zero") else { return }
  print("zero ${z} ${m.has("one")} ${m.get("one")}")
  report(shelf.items)
  report([])
  zero(true)
  zero(false)
  let word = "नम a"
  print("${word.len()} ${word.byte_len()} ${word.is_empty()} ${word.find("zz")}")
}
"""

COLLECTIONS_AND_STRUCT_PRINT = r"""struct Point {
  x: i64
  y: i64
}

struct Empty {
}

struct Node {
  name: str
  kids: [Node]
  age: i64?
  tags: Map<str, [i64]>
}

enum Shape {
  Dot
  Square(i64)
  Label(str, bool)
  Poly([Point])
}

fn grow(mut n: i64, mut s: str, mut sh: Shape) {
  n += 10
  s = "${s}!"
  sh = .Square(n)
}

fn origin() -> Point {
  return Point { x: 0, y: 0 }
}

fn main() {
  let p = Point { x: 1, y: 2 }
  print(p)
  print("p=${p}", p == origin(), p != origin(), p == p.clone())
  let shapes: [Shape] = [.Dot, .Square(4), .Label("a\"b", true), .Poly([p.clone()])]
  print(shapes)
  print(shapes[1], shapes[2] == shapes[2].clone(), shapes[0] == shapes[1])
  let s = Shape.Square(7)
  print(s, Shape.Dot)
  let t = (1, "two", true, p.clone())
  print(t, t == (1, "two", true, origin()))
  var n = 1
  var word = "hi"
  var sh: Shape = .Dot
  grow(mut n, mut word, mut sh)
  print(n, word, sh)
  var root = Node { name: "r", kids: [], age: .None, tags: Map.new() }
  root.tags["a"] = [1]
  root.kids.push(Node { name: "k", kids: [], age: 0, tags: Map.new() })
  var twin = root.clone()
  print(root == twin)
  twin.tags["a"].push(2)
  twin.kids[0].name = "z"
  print(root)
  print(twin)
  print(root == twin, root.kids.contains(twin.kids[0]))
  var names = ["b", "a"]
  print(names.contains("a"), names.contains("c"), names.get(1), names.get(9))
  names.sort()
  let first = names.pop() else { return }
  print(first, names.pop(), names.pop())
  print(names.pop() ?? "empty")
  var xs: [i64] = []
  print(xs.pop() ?? 42, xs.pop(), xs.len())
  let m = xs.pop()
  match m {
    .Some(v) => print("got ${v}")
    .None => print("nothing")
  }
  var ages = { "a": 1, "b": 2 }
  print(ages, ages.values())
  print(ages.remove("a"), ages.remove("zz"))
  print(ages)
  var pts: Map<i64, Point> = Map.new()
  pts[3] = p.clone()
  print(pts, pts.values())
  print(Empty {})
  var seq = [5, 3, 9, 1]
  seq.insert(1, 7)
  let gone = seq.remove(0)
  seq.sort()
  print(seq, gone, seq.contains(9), seq.contains(8))
  seq.reverse()
  print(seq.pop(), seq.pop(), seq.get(0), seq.get(99), seq.len())
  var scores: Map<str, i64> = Map.new()
  scores["x"] = 1
  scores["x"] += 4
  print(scores, scores["x"], scores.values())
  scores.clear()
  print(scores, scores.len())
}
"""

FLOATS_BASIC = """import std.math

struct Body { mass: f64, parts: [f64] }

enum Shape {
  Circle(f64)
  Rect(f64, f64)
  Empty
}

const PI: f64 = 3.141592653589793
const TWO: f64 = 2

impl Shape {
  fn area(self) -> f64 {
    return match self {
      .Circle(r) => PI * r * r
      .Rect(w, h) => w * h
      .Empty => 0
    }
  }
}

fn half(x: f64) -> f64 { return x / 2 }

fn three() -> f64 { return 3 }

fn maybe(ok: bool) -> f64? {
  if ok { return 0 }
  return .None
}

fn bump(mut x: f64) { x += 0.5 }

fn main() {
  let a: f64 = 7
  let b = 2.5
  print(a + b, a - b, a * b, a / b, -a, -b)
  print(a + 1, 1 - a, 3 * b, b / 2, half(5), three(), TWO)
  print(a < b, a <= b, a > b, a >= b, a == b, a != b, a == 7)
  let nan = 0.0 / 0.0
  print(nan == nan, nan != nan, nan < 1.0, nan <= 1.0, nan > 1.0, nan >= 1.0, 0.0 == -0.0)
  print(nan, 1.0 / 0.0, -1.0 / 0.0, 0.0, -0.0)
  print(0.1 + 0.2, 100.0 / 3.0, 2.0 / 3.0, 123456789012345.0, 1234567890123456.0)
  print(1000000000000000000000.0, 0.0001, 0.00001, 0.00000015, 9007199254740993.0)
  var big = 1.0
  var tiny = 1.0
  var i = 0
  while i < 1023 {
    big *= 2
    tiny /= 2
    i += 1
  }
  print(big, tiny, tiny / 4503599627370496.0, big * 2)
  let n = 41
  print(f64.from(n) ?? 0, f64.from(0) ?? -1, f64.from(-3) ?? 0.5)
  print(f64.from(9007199254740993) ?? -1, f64.from(9223372036854775807) ?? -1, f64.from(-9223372036854775807 - 1) ?? -1)
  print(math.sqrt(2.0), math.sqrt(16), "half is ${half(a)}")
  var xs: [f64] = [3, -1.5, 2.25]
  xs.push(4)
  xs.push(-8)
  xs[0] += 1
  xs.sort()
  var total = 0.0
  for x in xs {
    total += x
  }
  print(xs, total, xs[1], xs.contains(4), xs.contains(5))
  var body = Body { mass: 3, parts: [1, 2] }
  body.mass = 3
  var copy = body.clone()
  copy.mass *= 1.5
  copy.parts.push(0.125)
  print(body, copy, body == copy)
  var t = 1.0
  bump(mut t)
  print(t, maybe(true), maybe(false), maybe(true) ?? 9, maybe(false) ?? 9)
  let shapes = [Shape.Circle(1.5), Shape.Rect(2, 4.5), .Empty]
  for s in shapes {
    print(s, "has area", s.area())
  }
  var ages = { "a": 1.5 }
  ages["b"] = 2
  ages["a"] += 1
  print(ages, ages["a"] * 2, ages.get("zz") ?? 7)
  for text in ["0", "2.5", "-1.5e3", "1.", ".5", "1e", "x", "", "1e999", "9007199254740993.0", "0.1000000000000000055511151231257827"] {
    print(text, f64.parse(text) ?? -1)
  }
  let pair = (1.5, 2, "x")
  print(pair, pair.0 * 2)
  print(math.floor(2.7), math.floor(-2.5), math.floor(-0.0), math.ceil(2.1), math.ceil(-0.5))
  print(math.round(2.5), math.round(-2.5), math.round(0.49999999999999994), math.trunc(-2.7))
  let low = -3
  print(math.abs(-2.5), math.abs(low), math.abs(-0.0), math.min(2.5, 1.0), math.max(2.5, 1))
  print(math.min(low, 2), math.max(low, 2), math.min(nan, 1.0), math.max(1.0, nan))
  print(math.min(0.0, -0.0), math.max(-0.0, 0.0), math.pi(), math.e(), math.pi() * 2)
  print(math.is_nan(nan), math.is_nan(1.0), math.is_finite(1.0 / 0.0), math.is_finite(2.0))
  let small: i32 = 5
  print(small as f64 / 2, 7 as f64, half(small as f64))
  print(i64.from(2.5) ?? -1, i64.from(3.0) ?? -1, i64.from(-3.0) ?? -1, i64.from(-0.0) ?? -1)
  print(i64.from(10000000000000000000.0) ?? -1, i64.from(9223372036854775807.0) ?? -1, i64.from(nan) ?? -1)
  print(i32.from(3000000000.0) ?? -1, u8.from(255.0) ?? 7, u8.from(-1.0) ?? 7, i8.from(-128.0) ?? 7)
  print((i64.from(9.0) ?? 0) + 1)
}
"""

FAILS_AND_CATCH = """enum Oops { Aa(str), Bb, Cc(i64, str) }

struct Box {
  n: i64
}

fn pick(n: i64) -> i64 fails Oops {
  if n == 1 { fail .Aa("x y") }
  if n == 2 { fail .Bb }
  if n == 3 { fail .Cc(7, "q") }
  return n * 10
}

fn twice(n: i64) -> i64 fails Oops {
  let v = pick(n)?
  return v * 2
}

fn boxed(s: str) -> Box fails Oops | ParseError {
  let n = i64.parse(s.trim())?
  return Box { n: twice(n)? }
}

fn check(mut seen: i64, n: i64) fails Oops {
  seen += 1
  let _ = pick(n)?
}

fn main() fails Oops | ParseError {
  for i in 0..5 {
    let v = twice(i) catch e {
      print(e)
      print("got ${e}")
      match e {
        .Aa(s) => print("A", s)
        .Bb => print("B")
        _ => print("other")
      }
      continue
    }
    print(v)
  }
  for s in "4\\n 5 \\r\\n\\nzz\\n+6\\n-\\n1\\n9223372036854775808\\n".lines() {
    let b = boxed(s) catch problem {
      print("skipped:", problem)
      continue
    }
    print(b)
  }
  print(i64.parse("-9223372036854775808") ?? 1, i64.parse("1_0") ?? 2, pick(2) ?? 3, pick(4) ?? 3)
  var seen = 0
  check(mut seen, 0) catch _e {
    print("never")
  }
  check(mut seen, 2) catch e {
    print(e)
  }
  print(seen, pick(4)? + twice(5)?)
  print(boxed("7")?)
}
"""

GENERICS_MONO = """struct Pair<A, B> { left: A, right: B }

struct Stack<T> { items: [T] }

impl Stack<T> {
  fn new() -> Stack<T> { return Stack { items: [] } }
  fn push(mut self, take x: T) { self.items.push(take x) }
  fn pop(mut self) -> T? { return self.items.pop() }
  fn len(self) -> i64 { return self.items.len() }
}

fn largest<T: Ord + Clone>(items: [T]) -> T? {
  if items.is_empty() { return .None }
  var best = items[0].clone()
  for x in items { if x > best { best = x.clone() } }
  return best
}

fn keep<T>(take x: T) -> T { return x }

fn twice<T>(x: T) -> [T] { return [x.clone(), x.clone()] }

fn both<T>(x: T) -> [[T]] { return twice(twice(x)) }

fn pair_of<A, B>(a: A, b: B) -> Pair<A, B> {
  return Pair { left: a.clone(), right: b.clone() }
}

fn flip<A, B>(p: Pair<A, B>) -> Pair<B, A> {
  return Pair { left: p.right.clone(), right: p.left.clone() }
}

fn same<T>(a: T, b: T) -> bool { return a == b }

struct Box<T> { value: T, count: i64 }

struct Holder { names: Box<str>, nums: [Box<i64>] }

impl Box<T> {
  fn get(self) -> T { return self.value.clone() }
  fn bump(mut self) { self.count += 1 }
  fn set(mut self, take v: T) {
    self.value = v
    self.bump()
  }
}

fn wrap<T>(x: T) -> Box<T> { return Box { value: x.clone(), count: 0 } }

fn unwrap_box<T>(b: Box<T>) -> T { return b.value.clone() }

fn depth<T>(x: T, n: i64) -> i64 {
  if n == 0 { return 0 }
  return 1 + depth(x, n - 1)
}

fn add_two<T>(mut xs: [T], a: T) {
  xs.push(a.clone())
  xs.push(a.clone())
}

fn pick<T>(flag: bool, a: T, b: T) -> T {
  if flag { return a.clone() }
  return b.clone()
}

fn second() {
  var h = Holder { names: wrap("ram"), nums: [] }
  h.nums.push(wrap(5))
  h.names.set("sita")
  print(h, h.names.get(), h.names.count)
  let deep = wrap(wrap(wrap(2.5)))
  print(deep, unwrap_box(unwrap_box(deep)), deep.value.value.value + 1.0)
  var xs: [str] = []
  add_two(mut xs, "q")
  print(xs, depth("a", 3), depth(4, 2))
  print(pick(true, "x", "y"), pick(false, 1, 2) + 40)
  var i = 0
  while i < pick(true, 3, 9) { i += 1 }
  print("i=${i} ${pick(false, "l", "r")}")
  let b: Box<bool> = Box { value: true, count: 7 }
  print(b, b.get(), b == wrap(true), wrap("a") == wrap("a"))
}

fn main() {
  print(largest([3, 9, 2]), largest(["pear", "apple"]), largest([1.5, 0.5]))
  let empty: [i64] = []
  print(largest(empty) ?? -1)
  var numbers: Stack<i64> = Stack.new()
  numbers.push(1)
  numbers.push(2)
  print(numbers.pop() ?? 0, numbers.len())
  var names = Stack { items: ["a"] }
  names.push("b")
  var lists: Stack<[i64]> = Stack.new()
  let one = [1]
  lists.push(take one)
  lists.push([2, 3])
  print(names, lists.pop())
  var kept = [5]
  kept = keep(take kept)
  print(kept, keep(7), keep("x"))
  print(both(4), twice([1]))
  let p = pair_of(1, "one")
  print(p, flip(p), p.left + 1)
  print(same(p, pair_of(1, "one")), same([1], [2]))
  print("abc" < "abd", "b" <= "a", "ab" > "a", "a" >= "a")
  second()
}
"""

CLOSURES = """struct Op { name: str, run: fn(i64, i64) -> i64 }

fn double(x: i64) -> i64 { return x * 2 }

fn shout(text: str) { print(text.upper()) }

fn twice(x: i64, f: fn(i64) -> i64) -> i64 { return f(f(x)) }

fn apply<T, U>(x: T, f: fn(T) -> U) -> U { return f(x) }

fn later<T>(x: T, n: i64) -> fn() -> i64 { return fn() => n }

fn compose<A, B, C>(f: fn(A) -> B, g: fn(B) -> C) -> fn(A) -> C {
  return fn(x) => g(f(x))
}

fn adder(n: i64) -> fn(i64) -> i64 {
  return fn(x) => x + n
}

fn main() {
  let xs = [1, 2, 3, 4, 5]
  print(xs.map(double), xs.map(fn(x) => "n${x}"), xs.filter(fn(x) => x % 2 == 1))
  print(xs.fold(0, fn(sum, x) => sum + x), xs.any(fn(x) => x == 3), xs.all(fn(x) => x < 3))
  print(xs.find(fn(x) => x > 2) ?? -1, xs.find(fn(x) => x > 9) ?? -1)
  let f = double
  print(f(21), twice(5, f), twice(5, fn(x) => x + 1))
  print(apply(3, fn(x) => x + 1), apply("a", fn(s) => "${s}!"), apply(4, fn(x) => [x, x]))
  var base = 100
  let frozen = fn(x: i64) => x + base
  base = 200
  print(frozen(1), base, xs.map(adder(3)), adder(7)(1))
  let ops = [Op { name: "add", run: fn(a, b) => a + b }, Op { name: "mul", run: fn(a, b) => a * b }]
  for op in ops { print(op.name, op.run(6, 7)) }
  var table: Map<str, fn(i64) -> i64> = Map.new()
  table["square"] = fn(x) => x * x
  let square = table.get("square") ?? double
  print(square(9))
  let hooks: [fn(str)] = [shout, fn(s) => print("<${s}>")]
  for h in hooks { h("ok") }
  let nine: fn(i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64 = fn(a, b, c, d, e, f, g, h, i) => a + h * 10 + i * 100
  print(nine(1, 2, 3, 4, 5, 6, 7, 8, 9))
  print(12.5.fixed(0), 13.5.fixed(0), 1234.5678.fixed(3), 9.999.fixed(2), "ab".repeat(3))
  print(later(7, 1)(), later("seven", 2)(), compose(double, fn(n) => "v${n}")(4))
}
"""

PARITY_CASES = (
    ("arithmetic", ARITHMETIC, []),
    ("structs", STRUCTS, []),
    ("strings", STRINGS, []),
    ("growable_vectors", VECTORS, []),
    ("tagged_enums", TAGGED_ENUMS, []),
    ("option_zero", OPTION_ZERO, []),
    ("bool_print", BOOL_PRINT, []),
    ("file_io", FILE_IO, []),
    ("cli_args", CLI_ARGS, ["alpha", "beta", "gamma"]),
    ("methods", METHODS, []),
    ("value_if_tuple", VALUE_IF_TUPLE, []),
    ("match_forms", MATCH_FORMS, []),
    ("bitwise", BITWISE, []),
    ("signed_division", SIGNED_DIVISION, []),
    ("nested_match", NESTED_MATCH, []),
    ("field_mutation", FIELD_MUTATION, []),
    ("consts_and_multi_print", CONSTS_AND_MULTI_PRINT, []),
    ("list_remove_opt_else_interp", LIST_REMOVE_OPT_ELSE_INTERP, []),
    ("collections_and_struct_print", COLLECTIONS_AND_STRUCT_PRINT, []),
    ("floats_basic", FLOATS_BASIC, []),
    ("fails_and_catch", FAILS_AND_CATCH, []),
    ("generics_mono", GENERICS_MONO, []),
    ("closures", CLOSURES, []),
)

PROBE_SRC = "fn main() {\n  print(1 + 2)\n}\n"


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def run(cmd, timeout, cwd=None):
    start = time.monotonic()
    try:
        p = pranish_test_process.run(
            [str(c) for c in cmd],
            cwd=cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=timeout,
        )
        return {
            "rc": p.returncode,
            "out": p.stdout.decode("utf-8", "replace"),
            "err": p.stderr.decode("utf-8", "replace"),
            "timeout": False,
            "secs": time.monotonic() - start,
        }
    except subprocess.TimeoutExpired as e:
        return {
            "rc": None,
            "out": (e.stdout or b"").decode("utf-8", "replace"),
            "err": (e.stderr or b"").decode("utf-8", "replace"),
            "timeout": True,
            "secs": time.monotonic() - start,
        }
    except OSError as e:
        return {"rc": None, "out": "", "err": str(e), "timeout": False, "secs": 0.0}


def first_line(text, limit=160):
    for line in text.splitlines():
        if line.strip():
            return line.strip()[:limit]
    return ""


def describe(r):
    if r["timeout"]:
        return "timeout after " + format(r["secs"], ".0f") + "s"
    if r["rc"] is None:
        return first_line(r["err"]) or "could not start"
    if r["rc"] < 0:
        try:
            name = signal.Signals(-r["rc"]).name
        except ValueError:
            name = str(-r["rc"])
        return "killed by " + name + " " + first_line(r["err"] or r["out"])
    if r["rc"] != 0:
        return "rc=" + str(r["rc"]) + " " + first_line(r["err"] or r["out"])
    return ""


def make_executable(path):
    os.chmod(path, 0o755)


def size_of(path):
    try:
        return Path(path).stat().st_size
    except OSError:
        return None


def host_info():
    system = platform.system()
    machine = platform.machine()
    native = system == "Darwin" and machine in ("arm64", "aarch64")
    return {"system": system, "machine": machine, "native_arm64_macho": native}


def build_selfhost(compiler, out):
    r = run([compiler, "build", MAIN_SRC, "-o", out], BUILD_TIMEOUT)
    ok = r["rc"] == 0 and Path(out).is_file()
    errors = sum(1 for ln in (r["out"] + r["err"]).splitlines() if ln.startswith("error"))
    if ok:
        make_executable(out)
    return {
        "compiler": str(compiler),
        "ok": ok,
        "errors": errors,
        "secs": round(r["secs"], 2),
        "detail": "" if ok else (first_line(r["err"] or r["out"]) or describe(r)),
    }


def choose_compiler(candidates, out):
    attempts = []
    for c in candidates:
        if not Path(c).is_file():
            attempts.append({"compiler": str(c), "ok": False, "errors": 0, "secs": 0.0, "detail": "missing"})
            continue
        a = build_selfhost(c, out)
        attempts.append(a)
        if a["ok"]:
            return Path(c), attempts
    return None, attempts


def check_magic(path, magic):
    try:
        with open(path, "rb") as f:
            return f.read(len(magic)) == magic
    except OSError:
        return False


def compile_section(stage0, work):
    rows = []
    work_selfhost = work / "selfhost_src"
    if not work_selfhost.exists():
        shutil.copytree(SELFHOST_DIR, work_selfhost)
    files = sorted(work_selfhost.glob("*.pn"))
    if len(files) != EXPECTED_FILES:
        rows.append({
            "file": "selfhost/*.pn",
            "target": "-",
            "status": "FAIL",
            "bytes": None,
            "secs": 0.0,
            "detail": "expected " + str(EXPECTED_FILES) + " files, found " + str(len(files)),
        })
    outdir = work / "compile"
    outdir.mkdir(parents=True, exist_ok=True)
    for f in files:
        for tname, flag, magic in TARGETS:
            out = outdir / (f.stem + "." + tname)
            r = run([stage0, flag, f, out], EMIT_TIMEOUT, cwd=outdir)
            size = size_of(out) if r["rc"] == 0 else None
            if r["rc"] != 0 or not size:
                status, detail = "FAIL", describe(r) or "no output"
            elif not check_magic(out, magic):
                status, detail = "FAIL", "bad header magic"
            else:
                status, detail = "PASS", ""
            rows.append({
                "file": f.name,
                "target": tname,
                "status": status,
                "bytes": size,
                "secs": round(r["secs"], 2),
                "detail": detail,
            })
    return rows


def diff_summary(native, oracle):
    nl = native.splitlines()
    ol = oracle.splitlines()
    for i in range(max(len(nl), len(ol))):
        a = nl[i] if i < len(nl) else "<EOF>"
        b = ol[i] if i < len(ol) else "<EOF>"
        if a != b:
            return "line " + str(i + 1) + " native=" + repr(a[:60]) + " oracle=" + repr(b[:60])
    return "outputs differ"


def parity_section(stage0, compiler, host, work):
    rows = []
    outdir = work / "parity"
    outdir.mkdir(parents=True, exist_ok=True)
    for name, template, args in PARITY_CASES:
        src = outdir / (name + ".pn")
        src.write_text(template.replace("@WORK@", str(outdir)))
        row = {"case": name, "status": "FAIL", "bytes": None, "secs": 0.0, "detail": ""}
        if not host["native_arm64_macho"]:
            row["status"] = "SKIP"
            row["detail"] = "host is not Apple Silicon macOS"
            rows.append(row)
            continue
        native = outdir / (name + ".native")
        e = run([stage0, "--emit-arm64", src, native], EMIT_TIMEOUT)
        if e["rc"] != 0 or not native.is_file():
            row["detail"] = "emit: " + describe(e)
            rows.append(row)
            continue
        make_executable(native)
        row["bytes"] = size_of(native)
        io_file = outdir / "io_probe.txt"
        if io_file.exists():
            io_file.unlink()
        o = run([compiler, "run", src] + args, EMIT_TIMEOUT)
        if io_file.exists():
            io_file.unlink()
        n = run([native] + args, NATIVE_TIMEOUT)
        row["secs"] = round(n["secs"], 2)
        if o["rc"] != 0:
            row["detail"] = "oracle: " + describe(o)
        elif n["timeout"]:
            row["detail"] = "native run hung (" + format(n["secs"], ".0f") + "s)"
        elif n["rc"] != 0:
            row["detail"] = "native " + describe(n)
        elif n["out"] != o["out"]:
            row["detail"] = diff_summary(n["out"], o["out"])
        else:
            row["status"] = "PASS"
            row["detail"] = str(len(o["out"].splitlines())) + " lines match"
        rows.append(row)
    return rows


def undefined_calls(compiler, src):
    r = run([compiler, "--dump-ir", src], EMIT_TIMEOUT, cwd=Path(src).parent)
    if r["rc"] != 0:
        return None
    defined = set(re.findall(r"^fn @(\S+?)\(", r["out"], re.M))
    called = set(re.findall(r"call @(\S+?)\(", r["out"]))
    return sorted(called - defined)


def link_note(compiler, src):
    missing = undefined_calls(compiler, src)
    if not missing:
        return ""
    return "; " + str(len(missing)) + " calls into imported modules have no definition in a single-file compile (" + ", ".join(missing[:4]) + ", ...)"


def stage_row(name, path, status, detail, secs=0.0, producer=""):
    exists = path is not None and Path(path).is_file()
    return {
        "stage": name,
        "producer": producer,
        "status": status,
        "bytes": size_of(path) if exists else None,
        "sha256": sha256_file(path) if exists else None,
        "secs": round(secs, 2),
        "detail": detail,
    }


def bootstrap_section(stage0_path, host, work):
    outdir = work / "bootstrap"
    outdir.mkdir(parents=True, exist_ok=True)
    stages = []
    stages.append(stage_row("stage0", stage0_path, "PASS", "built by the Rust compiler", producer="rust"))
    result = {"stages": stages, "stage2_sha256": None, "stage3_sha256": None, "fixed_point": None}
    if not host["native_arm64_macho"]:
        for name in ("stage1", "stage2", "stage3"):
            stages.append(stage_row(name, None, "SKIP", "host is not Apple Silicon macOS"))
        return result
    work_selfhost = work / "selfhost_src"
    if not work_selfhost.exists():
        shutil.copytree(SELFHOST_DIR, work_selfhost)
    work_main = work_selfhost / "main.pn"
    probe_src = outdir / "probe.pn"
    probe_src.write_text(PROBE_SRC)
    reference = outdir / "probe.reference"
    ref = run([stage0_path, "--emit-arm64", probe_src, reference], EMIT_TIMEOUT, cwd=outdir)
    if ref["rc"] != 0:
        stages.append(stage_row("stage1", None, "FAIL", "stage0 cannot emit the probe: " + describe(ref)))
        return result
    prev_name, prev_path = "stage0", Path(stage0_path)
    blocked_reason = ""
    for name in ("stage1", "stage2", "stage3"):
        if blocked_reason:
            stages.append(stage_row(name, None, "BLOCKED", blocked_reason))
            continue
        out = outdir / name
        e = run([prev_path, "--emit-arm64", work_main, out], BUILD_TIMEOUT, cwd=outdir)
        if e["rc"] != 0 or not out.is_file():
            stages.append(stage_row(name, None, "FAIL", "emit: " + describe(e), e["secs"], prev_name))
            blocked_reason = name + " was not produced"
            continue
        make_executable(out)
        probe_out = outdir / (name + ".probe")
        if probe_out.exists():
            probe_out.unlink()
        p = run([out, "--emit-arm64", probe_src, probe_out], PROBE_TIMEOUT, cwd=outdir)
        if p["timeout"]:
            status, detail = "FAIL", "built, but running it hangs (no output after " + format(p["secs"], ".0f") + "s)"
        elif p["rc"] != 0:
            status, detail = "FAIL", "built, but running it fails: " + describe(p) + link_note(prev_path, work_main)
        elif not probe_out.is_file() or probe_out.read_bytes() != Path(reference).read_bytes():
            status, detail = "FAIL", "built, but its output differs from stage0 on the probe program"
        else:
            status, detail = "PASS", "built and emits byte-identical probe output"
        stages.append(stage_row(name, out, status, detail, e["secs"], prev_name))
        if status != "PASS":
            blocked_reason = name + " is not a working compiler"
        prev_name, prev_path = name, out
    by_name = {s["stage"]: s for s in stages}
    result["stage2_sha256"] = by_name["stage2"]["sha256"]
    result["stage3_sha256"] = by_name["stage3"]["sha256"]
    if result["stage2_sha256"] and result["stage3_sha256"]:
        result["fixed_point"] = result["stage2_sha256"] == result["stage3_sha256"]
    return result


def pad_table(headers, rows):
    widths = [len(h) for h in headers]
    for r in rows:
        for i, c in enumerate(r):
            widths[i] = max(widths[i], len(c))
    lines = ["  ".join(h.ljust(widths[i]) for i, h in enumerate(headers))]
    lines.append("  ".join("-" * w for w in widths))
    for r in rows:
        lines.append("  ".join(c.ljust(widths[i]) for i, c in enumerate(r)))
    return "\n".join(lines)


def cell(v):
    return "-" if v is None else str(v)


def render_tables(report):
    parts = []
    comp = report["compiler"]
    parts.append("Rust compiler: " + str(comp["used"]) + (" (fallback)" if comp["fallback_used"] else ""))
    for a in comp["attempts"]:
        parts.append("  build selfhost with " + a["compiler"] + ": " + ("ok" if a["ok"] else "FAILED (" + str(a["errors"]) + " errors) " + a["detail"]))
    parts.append("")
    parts.append("(a) selfhost compile coverage")
    parts.append(pad_table(
        ["file", "target", "status", "bytes", "secs", "detail"],
        [[r["file"], r["target"], r["status"], cell(r["bytes"]), cell(r["secs"]), r["detail"]] for r in report["compile"]],
    ))
    parts.append("")
    parts.append("(b) native execution parity (selfhost arm64 Mach-O vs Rust oracle)")
    parts.append(pad_table(
        ["case", "status", "bytes", "secs", "detail"],
        [[r["case"], r["status"], cell(r["bytes"]), cell(r["secs"]), r["detail"]] for r in report["parity"]],
    ))
    parts.append("")
    parts.append("(c) bootstrap stages")
    parts.append(pad_table(
        ["stage", "built by", "status", "bytes", "sha256", "detail"],
        [[s["stage"], s["producer"] or "-", s["status"], cell(s["bytes"]), (s["sha256"] or "-")[:16], s["detail"]] for s in report["bootstrap"]["stages"]],
    ))
    fp = report["bootstrap"]["fixed_point"]
    parts.append("sha256(stage2) == sha256(stage3): " + ("not checked" if fp is None else ("YES" if fp else "NO")))
    parts.append("")
    s = report["summary"]
    parts.append("compile " + str(s["compile_pass"]) + "/" + str(s["compile_total"])
                 + "  parity " + str(s["parity_pass"]) + "/" + str(s["parity_total"])
                 + "  bootstrap stages " + str(s["bootstrap_pass"]) + "/" + str(s["bootstrap_total"])
                 + "  self-hosting fixed point: " + ("ACHIEVED" if s["fixed_point"] else "NOT ACHIEVED"))
    return "\n".join(parts)


def summarize(report):
    comp = report["compile"]
    par = report["parity"]
    stages = report["bootstrap"]["stages"]
    return {
        "compile_pass": sum(1 for r in comp if r["status"] == "PASS"),
        "compile_total": len(comp),
        "parity_pass": sum(1 for r in par if r["status"] == "PASS"),
        "parity_total": len(par),
        "bootstrap_pass": sum(1 for s in stages if s["status"] == "PASS"),
        "bootstrap_total": len(stages),
        "fixed_point": report["bootstrap"]["fixed_point"] is True,
    }


def all_green(summary):
    return (
        summary["compile_pass"] == summary["compile_total"]
        and summary["parity_pass"] == summary["parity_total"]
        and summary["bootstrap_pass"] == summary["bootstrap_total"]
        and summary["fixed_point"]
    )


def parse_args(argv):
    p = argparse.ArgumentParser(prog="selfhost_bootstrap.py")
    p.add_argument("--compiler", help="Rust pranish binary to try first")
    p.add_argument("--json", dest="json_path", help="also write the JSON report to this file")
    p.add_argument("--json-only", action="store_true", help="print only the JSON report")
    p.add_argument("--strict", action="store_true", help="exit 1 unless every check passes")
    p.add_argument("--keep", action="store_true", help="keep the work directory")
    p.add_argument("--workdir", help="use this empty directory instead of a temporary one")
    return p.parse_args(argv)


def main(argv):
    args = parse_args(argv)
    candidates = []
    if args.compiler:
        candidates.append(Path(args.compiler))
    for c in (PRIMARY_COMPILER, LOCAL_COMPILER):
        if c not in candidates:
            candidates.append(c)
    if args.workdir:
        work = Path(args.workdir)
        work.mkdir(parents=True, exist_ok=True)
    else:
        work = Path(tempfile.mkdtemp(prefix="pranish_selfhost_bootstrap_", dir="/tmp"))
    try:
        host = host_info()
        stage0 = work / "stage0"
        compiler, attempts = choose_compiler(candidates, stage0)
        if compiler is None:
            sys.stderr.write("no Rust compiler could build selfhost/main.pn\n")
            for a in attempts:
                sys.stderr.write("  " + a["compiler"] + ": " + a["detail"] + "\n")
            return 2
        report = {
            "host": host,
            "compiler": {
                "used": str(compiler),
                "preferred": str(candidates[0]),
                "fallback_used": compiler != candidates[0],
                "attempts": attempts,
            },
            "compile": compile_section(stage0, work),
            "parity": parity_section(stage0, compiler, host, work),
            "bootstrap": bootstrap_section(stage0, host, work),
        }
        report["summary"] = summarize(report)
        report["summary"]["all_green"] = all_green(report["summary"])
        text = json.dumps(report, indent=2)
        if args.json_path:
            Path(args.json_path).write_text(text + "\n")
        if args.json_only:
            print(text)
        else:
            print(render_tables(report))
            print("")
            print(text)
        if args.strict and not report["summary"]["all_green"]:
            return 1
        return 0
    finally:
        if not args.keep and not args.workdir:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
