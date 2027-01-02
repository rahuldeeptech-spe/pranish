#!/usr/bin/env python3
import os
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import pranish_test_process
from selfhost_dogfood import ENV, ensure_stage2

PARSE = '''fn show(text: str) {
  let v = f64.parse(text) catch _e {
    print("bad ${text}")
    return
  }
  print(v)
}

fn main() {
  show("-0")
  show("0")
  show("-0.0e5")
  show("-2.5")
  show("abc")
  show("1e999")
  print(f64.parse("-0") ?? 9.0)
  print(f64.parse("x") ?? 9.0)
}
'''

OPTIONS = '''fn main() {
  let a: f64? = -0.0
  print(a ?? 9.0)
  let b: i64? = -9223372036854775807 - 1
  print(b ?? 5)
  var c: [f64] = [-0.0]
  print(c.pop() ?? 7.0)
}
'''

CASES = [
    ('parse_signed_zero', False, PARSE, "-0.0\n0.0\n-0.0\n-2.5\nbad abc\nbad 1e999\n-0.0\n9.0\n"),
    ('optional_edge_values', False, OPTIONS, "-0.0\n-9223372036854775808\n-0.0\n"),
    ('values', True, r"""struct Hh { a: f64?, b: i64? }

enum En { Fl(f64?), It(i64?), Nn }

fn low() -> i64 { return 0 - 9223372036854775807 - 1 }

fn nz() -> f64 { return f64.parse("-0.0") ?? 1.0 }

fn pf(v: f64) -> f64? { return v }
fn pi(v: i64) -> i64? { return v }
fn none_i() -> i64? { return .None }
fn taker(x: i64?, y: f64?) {
  print(x)
  print(y)
}

fn sf(x: f64?) {
  match x {
    .Some(v) => print("some ${v}")
    .None => print("none")
  }
}

fn si(x: i64?) {
  match x {
    .Some(v) => print("some ${v}")
    .None => print("none")
  }
}

fn main() {
  let a: f64? = nz()
  let b: i64? = low()
  print(a)
  print(b)
  print("${a} ${b}")
  sf(a)
  si(b)
  print(a ?? 5.0)
  print(b ?? 5)
  let same0 = a == .None
  print("${same0}")
  let same1 = b != .None
  print("${same1}")
  taker(b, a)
  taker(low(), nz())
  print(pf(nz()))
  print(pi(low()))
  print(none_i())
  var xs: [f64] = [1.5, nz()]
  print(xs.pop())
  print(xs.pop())
  print(xs.pop())
  var ys: [i64] = [low(), low()]
  let p = ys.pop()
  print(p)
  si(ys.pop())
  si(ys.pop())
  var zs: [i64] = [low()]
  print(zs.pop() ?? 3)
  let g: [i64] = [low()]
  print(g.get(0))
  print(g.get(1))
  si(g.get(0))
  var h = Hh { a: nz(), b: low() }
  print(h)
  print(h.a)
  print(h.b)
  sf(h.a)
  si(h.b)
  let same2 = h == h.clone()
  print("${same2}")
  let k = Hh { a: nz(), b: low() }
  let same3 = h == k
  print("${same3}")
  h.a = .None
  h.b = 4
  print(h)
  h.b = low()
  print(h)
  var v: i64? = .None
  print(v)
  v = low()
  print(v)
  let e = En.Fl(nz())
  print(e)
  let same4 = e == En.Fl(nz())
  print("${same4}")
  print(En.It(low()))
  match En.It(low()) {
    .It(w) => si(w)
    _ => print("other")
  }
  var m: Map<str, i64> = Map.new()
  m["a"] = low()
  print(m.get("a"))
  print(m.get("a") ?? 2)
  si(m.get("a"))
  si(m.get("b"))
  let r = m.remove("a")
  print(r)
  si(m.remove("a"))
  var mf: Map<str, f64> = Map.new()
  mf["a"] = nz()
  print(mf.get("a"))
  print(mf.remove("a"))
  print(i64.from(low()) ?? 9)
  print(f64.parse("-0.0") ?? 9.0)
  let got = pi(low()) else { return }
  print(got)
  let c = if true { 1 } else { 2 }
  print(c)
  let q = match b {
    .Some(t) => t
    .None => 0
  }
  print(q)
  let some: i64? = .Some(low())
  print(some)
  for i in 0..3 {
    let t = pi(low() + i)
    print(t)
  }
}
""", '-0.0\n-9223372036854775808\n-0.0 -9223372036854775808\nsome -0.0\nsome -9223372036854775808\n-0.0\n-9223372036854775808\nfalse\ntrue\n-9223372036854775808\n-0.0\n-9223372036854775808\n-0.0\n-0.0\n-9223372036854775808\nNone\n-0.0\n1.5\nNone\n-9223372036854775808\nsome -9223372036854775808\nnone\n-9223372036854775808\n-9223372036854775808\nNone\nsome -9223372036854775808\nHh { a: -0.0, b: -9223372036854775808 }\n-0.0\n-9223372036854775808\nsome -0.0\nsome -9223372036854775808\ntrue\ntrue\nHh { a: None, b: 4 }\nHh { a: None, b: -9223372036854775808 }\nNone\n-9223372036854775808\nFl(-0.0)\ntrue\nIt(-9223372036854775808)\nsome -9223372036854775808\n-9223372036854775808\n-9223372036854775808\nsome -9223372036854775808\nnone\n-9223372036854775808\nnone\n-0.0\n-0.0\n-9223372036854775808\n-0.0\n-9223372036854775808\n1\n-9223372036854775808\n-9223372036854775808\n-9223372036854775808\n-9223372036854775807\n-9223372036854775806\n'),
    ('failing_calls', True, r"""
enum Bad { Oops }

fn low() -> i64 { return 0 - 9223372036854775807 - 1 }

fn risky(v: i64) -> i64? fails Bad {
  if v == 0 { return .None }
  return v
}

fn outer() -> i64? fails Bad {
  let a = risky(low())?
  print(a)
  return a
}

fn main() {
  let x = risky(low()) catch e { return }
  print(x)
  let y = risky(0) catch e { return }
  print(y)
  let z = outer() catch e { return }
  print(z)
  let xs: [i64?] = [.Some(1), .None]
  print(xs.len())
}
""", '-9223372036854775808\nNone\n-9223372036854775808\n-9223372036854775808\n2\n'),
    ('failing_chains', True, r"""enum Bad { Oops }

fn low() -> i64 { return 0 - 9223372036854775807 - 1 }

fn risky(v: i64) -> i64? fails Bad {
  if v == 1 { fail .Oops }
  if v == 0 { return .None }
  return v
}

fn mid(v: i64) -> i64? fails Bad {
  let a = risky(v)?
  print(a)
  return a
}

fn main() {
  let a = risky(low()) ?? 5
  print(a)
  let b = risky(0) ?? 5
  print(b)
  let c = risky(1) ?? 5
  print(c)
  let z = mid(low()) catch e { return }
  print(z)
  print(mid(0) ?? 6)
  print(f64.parse("-0.0") ?? 7.0)
  print(f64.parse("zz") ?? 7.0)
  let p = f64.parse("-0.0") catch e { return }
  print(p)
}
""", '-9223372036854775808\nNone\n5\n-9223372036854775808\n-9223372036854775808\nNone\nNone\n-0.0\n7.0\n-0.0\n'),
    ('boundaries', True, r"""struct Pair { x: i64?, y: f64? }

fn low() -> i64 { return 0 - 9223372036854775807 - 1 }

fn pi(v: i64) -> i64? { return v }
fn pf(v: f64) -> f64? { return v }
fn show(v: i64?) -> i64? {
  print(v)
  return v
}

fn apply(f: fn(i64) -> i64, v: i64) -> i64 { return f(v) }

fn main() {
  let edges = [low(), low() + 1, low() + 281474976710655, low() + 281474976710656, low() + 281474976710657, -1, 0, 1, 9223372036854775807]
  for e in edges {
    let a = pi(e)
    print(a)
    print(a ?? 42)
    var xs: [i64] = [e]
    print(xs.pop() ?? 42)
    let p = Pair { x: pi(e), y: .None }
    print(p)
    let same = p == Pair { x: pi(e), y: .None }
    print("${same}")
    match show(pi(e)) {
      .Some(v) => print(v)
      .None => print("none")
    }
  }
  let floats = [f64.parse("-0.0") ?? 1.0, 0.0, 1.5]
  for f in floats {
    let a = pf(f)
    print(a)
    print(a ?? 42.0)
    let p = Pair { x: .None, y: pf(f) }
    print(p)
    var xs: [f64] = [f]
    print(xs.pop())
  }
  var many: [i64] = []
  for i in 0..20000 { many.push(low() + (i % 3)) }
  var sum = 0
  while many.len() > 0 {
    match many.pop() {
      .Some(v) => { sum += v - low() }
      .None => {}
    }
  }
  print(sum)
  var ns: [i64] = [7, low()]
  print(ns.find(fn(x) => x < 0))
  print(ns.find(fn(x) => x > 100))
  var m: Map<str, f64> = Map.new()
  m["a"] = 0.0
  match m.get("a") {
    .Some(v) => print(v)
    .None => print("none")
  }
  let g = show
  let _r = g(low())
}
""", '-9223372036854775808\n-9223372036854775808\n-9223372036854775808\nPair { x: -9223372036854775808, y: None }\ntrue\n-9223372036854775808\n-9223372036854775808\n-9223372036854775807\n-9223372036854775807\n-9223372036854775807\nPair { x: -9223372036854775807, y: None }\ntrue\n-9223372036854775807\n-9223372036854775807\n-9223090561878065153\n-9223090561878065153\n-9223090561878065153\nPair { x: -9223090561878065153, y: None }\ntrue\n-9223090561878065153\n-9223090561878065153\n-9223090561878065152\n-9223090561878065152\n-9223090561878065152\nPair { x: -9223090561878065152, y: None }\ntrue\n-9223090561878065152\n-9223090561878065152\n-9223090561878065151\n-9223090561878065151\n-9223090561878065151\nPair { x: -9223090561878065151, y: None }\ntrue\n-9223090561878065151\n-9223090561878065151\n-1\n-1\n-1\nPair { x: -1, y: None }\ntrue\n-1\n-1\n0\n0\n0\nPair { x: 0, y: None }\ntrue\n0\n0\n1\n1\n1\nPair { x: 1, y: None }\ntrue\n1\n1\n9223372036854775807\n9223372036854775807\n9223372036854775807\nPair { x: 9223372036854775807, y: None }\ntrue\n9223372036854775807\n9223372036854775807\n-0.0\n-0.0\nPair { x: None, y: -0.0 }\n-0.0\n0.0\n0.0\nPair { x: None, y: 0.0 }\n0.0\n1.5\n1.5\nPair { x: None, y: 1.5 }\n1.5\n19999\n-9223372036854775808\nNone\n0.0\n-9223372036854775808\n'),
    ('channel', False, r"""fn low() -> i64 { return 0 - 9223372036854775807 - 1 }

fn main() {
  let c: Channel<i64> = Channel.new(4)
  c.send(low())
  c.send(0)
  c.close()
  for i in 0..3 {
    match c.recv() {
      .Some(v) => print(v)
      .None => print("none")
    }
  }
}
""", '-9223372036854775808\n0\nnone\n'),
    ('float_arithmetic', False, r"""import std.math

fn pf(v: f64) -> f64? { return v }

fn main() {
  let z = 0.0
  let a = pf(-z)
  print(a)
  print(a ?? 5.0)
  var xs: [f64] = [-z]
  print(xs.pop())
  print(-0.0 == 0.0)
  print(math.sin(-0.0))
  print(f64.from(-z) ?? 1.0)
  print(i64.from(-9223372036854775808.0) ?? 1)
  print(i64.from(-z) ?? 1)
}
""", '-0.0\n-0.0\n-0.0\ntrue\n-0.0\n-0.0\n-9223372036854775808\n0\n'),
]

WASM_SOURCE = """fn low() -> i64 { return 0 - 9223372036854775807 - 1 }

fn pi(v: i64) -> i64? { return v }
fn pf(v: f64) -> f64? { return v }
fn none_i() -> i64? { return .None }

fn main() -> i64 {
  var n = 0
  match pi(low()) {
    .Some(v) => { if v == low() { n += 1 } }
    .None => {}
  }
  var xs: [i64] = [low(), 5]
  if (xs.pop() ?? 3) == 5 { n += 2 }
  match xs.pop() {
    .Some(v) => { if v == low() { n += 4 } }
    .None => {}
  }
  if (pi(low()) ?? 4) == low() { n += 8 }
  if pi(low()) != .None { n += 16 }
  if none_i() == .None { n += 32 }
  if (xs.pop() ?? 3) == 3 { n += 64 }
  let z = 0.0
  match pf(-z) {
    .Some(v) => { n += 128 }
    .None => {}
  }
  var fs: [f64] = [-z]
  match fs.pop() {
    .Some(v) => { n += 256 }
    .None => {}
  }
  return n
}
"""
WASM_EXPECTED = "511"
WASM_RUNNER = 'require("fs").readFile(process.argv[1],(e,b)=>WebAssembly.instantiate(b).then(r=>process.stdout.write(String(r.instance.exports.main()))))'
MACHO_HOSTS = ("arm64",)
STEP_LIMIT_US = 60000000


def align(value):
    return (value + 0xFFF) & ~0xFFF


class Machine:
    def __init__(self):
        import unicorn
        self.u = unicorn
        self.mu = unicorn.Uc(unicorn.UC_ARCH_X86, unicorn.UC_MODE_64)
        self.out = bytearray()
        self.code = None
        self.heap = 0x200000000
        self.heap_top = self.heap
        self.mapped = set()
        self.mu.hook_add(unicorn.UC_HOOK_MEM_UNMAPPED, self.fault)
        self.mu.mem_map(0x7F0000000000, 0x800000)
        self.mu.reg_write(unicorn.x86_const.UC_X86_REG_RSP, 0x7F0000700000)

    def fault(self, mu, access, address, size, value, data):
        if not self.heap <= address < self.heap_top:
            return False
        page = address & ~0xFFFFF
        if page not in self.mapped:
            mu.mem_map(page, 0x100000)
            self.mapped.add(page)
        return True

    def reserve(self, size):
        at = self.heap_top
        self.heap_top += align(size)
        return at

    def load(self, address, blob, size):
        base = address & ~0xFFF
        self.mu.mem_map(base, align(address + size) - base)
        self.mu.mem_write(address, blob)

    def reg(self, name):
        return self.mu.reg_read(getattr(self.u.x86_const, "UC_X86_REG_" + name))

    def set_reg(self, name, value):
        self.mu.reg_write(getattr(self.u.x86_const, "UC_X86_REG_" + name), value & 0xFFFFFFFFFFFFFFFF)

    def stop(self, code):
        self.code = code & 0xFF
        self.mu.emu_stop()

    def start(self, entry):
        self.mu.emu_start(entry, 0, STEP_LIMIT_US)
        return self.code, self.out.decode("utf-8", "replace")


def run_elf(path):
    blob = pathlib.Path(path).read_bytes()
    entry, table = struct.unpack_from("<QQ", blob, 24)
    size, count = struct.unpack_from("<HH", blob, 54)
    m = Machine()
    for i in range(count):
        kind, _, offset, vaddr, _, filesz, memsz, _ = struct.unpack_from("<IIQQQQQQ", blob, table + i * size)
        if kind == 1:
            m.load(vaddr, blob[offset:offset + filesz], memsz)

    def syscall(mu, data):
        number = m.reg("RAX")
        if number == 1:
            m.out += mu.mem_read(m.reg("RSI"), m.reg("RDX"))
            m.set_reg("RAX", m.reg("RDX"))
        elif number == 9:
            m.set_reg("RAX", m.reserve(m.reg("RSI")))
        elif number in (60, 231):
            m.stop(m.reg("RDI"))
        else:
            raise RuntimeError("unknown system call %d" % number)

    m.mu.hook_add(m.u.UC_HOOK_INSN, syscall, None, 1, 0, m.u.x86_const.UC_X86_INS_SYSCALL)
    return m.start(entry)


def run_pe(path):
    blob = pathlib.Path(path).read_bytes()
    head = struct.unpack_from("<I", blob, 60)[0]
    sections = struct.unpack_from("<H", blob, head + 6)[0]
    optional = struct.unpack_from("<H", blob, head + 20)[0]
    opt = head + 24
    entry = struct.unpack_from("<I", blob, opt + 16)[0]
    base = struct.unpack_from("<Q", blob, opt + 24)[0]
    image = struct.unpack_from("<I", blob, opt + 56)[0]
    imports = struct.unpack_from("<I", blob, opt + 120)[0]
    m = Machine()
    m.mu.mem_map(base, align(image))
    headers = struct.unpack_from("<I", blob, opt + 60)[0]
    m.mu.mem_write(base, blob[:headers])
    for i in range(sections):
        virtual, address, raw, offset = struct.unpack_from("<IIII", blob, opt + optional + i * 40 + 8)
        m.mu.mem_write(base + address, blob[offset:offset + min(raw, align(virtual or raw))])
    stubs = 0x10000000
    m.load(stubs, b"\xc3" * 4096, 4096)
    names = []

    def text(address):
        return bytes(m.mu.mem_read(address, 64)).split(b"\0")[0].decode()

    def word(address, width):
        return int.from_bytes(m.mu.mem_read(address, width), "little")

    at = base + imports
    while word(at + 16, 4):
        lookup = base + (word(at, 4) or word(at + 16, 4))
        slot = base + word(at + 16, 4)
        i = 0
        while word(lookup + i * 8, 8):
            m.mu.mem_write(slot + i * 8, (stubs + len(names)).to_bytes(8, "little"))
            names.append(text(base + word(lookup + i * 8, 8) + 2))
            i += 1
        at += 20

    def call(mu, address, size, data):
        name = names[address - stubs]
        if name == "GetStdHandle":
            m.set_reg("RAX", 1)
        elif name == "VirtualAlloc":
            m.set_reg("RAX", m.reg("RCX") or m.reserve(m.reg("RDX")))
        elif name == "WriteFile":
            length = m.reg("R8") & 0xFFFFFFFF
            m.out += mu.mem_read(m.reg("RDX"), length)
            if m.reg("R9"):
                mu.mem_write(m.reg("R9"), length.to_bytes(4, "little"))
            m.set_reg("RAX", 1)
        elif name == "ExitProcess":
            m.stop(m.reg("RCX"))
        else:
            raise RuntimeError("unknown import " + name)

    m.mu.hook_add(m.u.UC_HOOK_CODE, call, None, stubs, stubs + 4095)
    return m.start(base + entry)


def emulate(kind, path):
    code, out = (run_elf if kind == "x86_64" else run_pe)(path)
    sys.stdout.write(out)
    return 0 if code == 0 else 1


def emulator_python():
    seen = [sys.executable]
    for folder in os.environ.get("PATH", "").split(os.pathsep):
        for name in ("python3.13", "python3", "python3.12"):
            found = os.path.join(folder, name)
            if os.path.exists(found):
                seen.append(found)
    for python in seen:
        if subprocess.run([python, "-c", "import unicorn"], capture_output=True).returncode == 0:
            return python
    return None


def execute(command, folder):
    return pranish_test_process.run(command, cwd=folder, env=ENV, capture_output=True, text=True, errors="replace", timeout=180)


def check(results, label, ran, expected):
    ok = ran.returncode == 0 and ran.stdout == expected
    results.append(ok)
    print("%s %s" % ("PASS" if ok else "FAIL", label))
    if not ok:
        got = ran.stdout.splitlines()
        want = expected.splitlines()
        first = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
        print("  rc=%d line %d: got %r want %r %s" % (ran.returncode, first + 1, got[first:first + 1], want[first:first + 1], ran.stderr[-300:]))


def main():
    if len(sys.argv) == 3 and sys.argv[1] in ("x86_64", "pe64"):
        return emulate(sys.argv[1], sys.argv[2])
    stage2, _ = ensure_stage2()
    python = emulator_python()
    node = shutil.which(os.environ.get("NODE_BIN", "node"))
    results = []
    skipped = []
    with tempfile.TemporaryDirectory(prefix="sh_edge_", dir="/tmp") as folder:
        wanted = sys.argv[1:]
        for name, every, source, expected in CASES:
            if wanted and name not in wanted:
                continue
            path = os.path.join(folder, name + ".pn")
            pathlib.Path(path).write_text(source)
            for kind in ("arm64", "x86_64", "pe64"):
                label = "%s %s" % (kind, name)
                if kind not in MACHO_HOSTS and not every:
                    continue
                if kind not in MACHO_HOSTS and python is None:
                    skipped.append(label + " (no Python with unicorn)")
                    continue
                program = os.path.join(folder, name + "." + kind)
                built = execute([stage2, "--emit-" + kind, path, program], folder)
                if built.returncode != 0:
                    results.append(False)
                    print("FAIL %s not built: %s" % (label, (built.stdout + built.stderr)[-300:]))
                    continue
                os.chmod(program, 0o755)
                command = [program] if kind in MACHO_HOSTS else [python, os.path.abspath(__file__), kind, program]
                check(results, label, execute(command, folder), expected)
        if wanted and "wasm32" not in wanted:
            pass
        elif node is None:
            skipped.append("wasm32 (no node)")
        else:
            path = os.path.join(folder, "w.pn")
            program = os.path.join(folder, "w.wasm")
            pathlib.Path(path).write_text(WASM_SOURCE)
            built = execute([stage2, "--emit-wasm", path, program], folder)
            if built.returncode != 0:
                results.append(False)
                print("FAIL wasm32 not built: %s" % (built.stdout + built.stderr)[-300:])
            else:
                check(results, "wasm32 optionals", execute([node, "-e", WASM_RUNNER, program], folder), WASM_EXPECTED)
    for label in skipped:
        print("SKIP " + label)
    print("%d/%d passed, %d skipped" % (sum(results), len(results), len(skipped)))
    return 0 if results and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
