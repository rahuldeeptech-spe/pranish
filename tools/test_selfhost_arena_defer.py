import os
import sys
import tempfile

__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRANISH = os.path.join(ROOT, "compiler", "target", "release", "pranish")
SELFHOST = os.path.join(ROOT, "selfhost", "main.pn")

EXITS = """enum Bad { Oops }

fn may(x: bool) -> i64 fails Bad {
  if x { fail Bad.Oops }
  return 7
}

fn order() {
  defer print("first registered")
  defer print("second registered")
  print("body")
}

fn ret(early: bool) -> i64 {
  var n = 1
  defer print("ret cleanup ${n}")
  if early {
    n = 2
    defer print("inner")
    return n
  }
  n = 3
  return n
}

fn failing(x: bool) -> i64 fails Bad {
  defer print("fail cleanup ${may(false) ?? 0}")
  if x { fail Bad.Oops }
  return 5
}

fn tried(x: bool) -> i64 fails Bad {
  defer print("try cleanup ${may(true) ?? 9}")
  let v = may(x)?
  return v
}

fn loops() {
  var i = 0
  while i < 4 {
    i += 1
    let tag = i * 10
    defer print("loop end", tag)
    if i == 2 { continue }
    if i == 3 { break }
    print("loop body", tag)
  }
  for k in 0..2 {
    defer print("for end", k)
    if k == 0 { continue }
  }
}

fn shadow() {
  let name = "outer"
  defer print(name)
  if true {
    let name = "inner"
    print(name)
    return
  }
}

fn in_arena(stop: bool) -> str {
  arena a {
    let h = a.add("kept")
    defer print("defer in arena ${a[h]}")
    if stop { return a[h] }
  }
  return "fell through"
}

fn main() {
  order()
  print(ret(true), ret(false))
  print(failing(false) ?? 0 - 1)
  print(failing(true) ?? 0 - 1)
  print(tried(false) ?? 0 - 1)
  print(tried(true) ?? 0 - 1)
  loops()
  shadow()
  print(in_arena(true))
  print(in_arena(false))
  print(__rt_heap_live())
  बादमें print("hindi defer")
}
"""

MAIN_FAIL = """enum Bad { Oops }

fn main() fails Bad {
  defer print("main cleanup")
  arena a {
    let h = a.add("s")
    defer print("inner", a[h])
    fail Bad.Oops
  }
}
"""

FOREIGN = """fn main() {
  arena a {
    let h = a.add(1)
    arena b {
      let g = b.add(2)
      print(a[h], b[g])
      print(a[g])
    }
  }
}
"""

CASES = [
    ("defer_exits", EXITS, 0, """body
second registered
first registered
inner
ret cleanup 2
ret cleanup 3
2 3
fail cleanup 7
5
fail cleanup 7
-1
try cleanup 9
7
try cleanup 9
-1
loop body 10
loop end 10
loop end 20
loop end 30
for end 0
for end 1
inner
outer
defer in arena kept
kept
defer in arena kept
fell through
0
hindi defer
"""),
    ("defer_main_fail", MAIN_FAIL, 1, "inner s\nmain cleanup\n"),
    ("arena_foreign_handle", FOREIGN, 101, "1 2\n"),
]


def run(args, td):
    env = pranish_test_process.test_env()
    env["TMPDIR"] = "/tmp"
    return pranish_test_process.run(args, cwd=td, env=env, capture_output=True, text=True, timeout=300)


def main():
    with tempfile.TemporaryDirectory(prefix="pranish_arena_defer_", dir="/tmp") as td:
        selfhost_bin = os.path.join(td, "selfhost_bin")
        b = run([PRANISH, "build", SELFHOST, "-o", selfhost_bin], td)
        if b.returncode != 0:
            print(f"FAIL build selfhost: {b.stdout}{b.stderr}", file=sys.stderr)
            sys.exit(1)
        failed = 0
        for name, src, code, expected in CASES:
            src_path = os.path.join(td, f"{name}.pn")
            prog = os.path.join(td, name)
            with open(src_path, "w") as f:
                f.write(src)
            r = run([selfhost_bin, "--emit-arm64", src_path, prog], td)
            if r.returncode != 0:
                print(f"FAIL emit {name}: {r.stdout}{r.stderr}", file=sys.stderr)
                failed += 1
                continue
            os.chmod(prog, 0o755)
            r = run([prog], td)
            if r.returncode != code or r.stdout != expected:
                print(f"FAIL exec {name}: rc={r.returncode} got={r.stdout!r} expected={expected!r}", file=sys.stderr)
                failed += 1
                continue
            print(f"PASS arm64 e2e: {name}")
        sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
