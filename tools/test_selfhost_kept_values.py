#!/usr/bin/env python3
import os
import pathlib
import sys
import tempfile

import pranish_test_process
from selfhost_dogfood import ensure_stage2

CASES = {
    'assigned_outside': ('fn main() {\n  var best = ""\n  var history = [0]\n  for i in 0..3000 {\n    let candidate = "c${i}"\n    if i == 12 { best = candidate }\n    history = [i, i + 1]\n  }\n  for i in 0..500 { let noise = "q${i}" }\n  print(best, history)\n}\n', 'c12 [2999, 3000]\n'),
    'closure_keeps': ('fn maker(tag: str) -> fn() -> str {\n  return fn() => tag\n}\n\nfn main() {\n  var made: [str] = []\n  var last = maker("none")\n  for i in 0..2000 {\n    let tag = "t${i}"\n    if i % 900 == 0 { last = maker(tag) }\n  }\n  for j in 0..500 { let noise = "z${j}" }\n  made.push(last())\n  print(made)\n}\n', '["t1800"]\n'),
    'in_struct_and_enum': ('struct Item {\n  name: str\n  tags: [str]\n}\n\nenum Note {\n  Empty\n  Text(str)\n}\n\nfn main() {\n  var items: [Item] = []\n  var note = Note.Empty\n  for i in 0..1200 {\n    if i % 500 == 0 {\n      items.push(Item { name: "it${i}", tags: ["a${i}"] })\n      note = .Text("note ${i}")\n    }\n    let noise = Item { name: "x${i}", tags: [] }\n  }\n  for it in items { print(it.name, it.tags) }\n  match note {\n    .Text(s) => print(s)\n    .Empty => print("none")\n  }\n}\n', 'it0 ["a0"]\nit500 ["a500"]\nit1000 ["a1000"]\nnote 1000\n'),
    'into_field': ('struct Holder {\n  name: str\n  parts: [str]\n}\n\nfn main() {\n  var h = Holder { name: "", parts: [] }\n  for i in 0..2000 {\n    if i == 7 {\n      h.name = "n${i}"\n      h.parts = ["a${i}", "b${i}"]\n    }\n    let noise = "noise-${i}-${i * 3}"\n  }\n  print(h.name, h.parts)\n}\n', 'n7 ["a7", "b7"]\n'),
    'into_list': ('fn main() {\n  var kept: [str] = []\n  for i in 0..2000 {\n    let label = "item-${i}"\n    if i % 500 == 0 { kept.push(label) }\n  }\n  print(kept)\n}\n', '["item-0", "item-500", "item-1000", "item-1500"]\n'),
    'into_map': ('fn main() {\n  var seen: Map<str, str> = Map.new()\n  for i in 0..2000 {\n    let key = "k${i % 3}"\n    seen.set(key, "v${i}")\n  }\n  print(seen["k0"], seen["k1"], seen["k2"])\n}\n', 'v1998 v1999 v1997\n'),
    'nested_loops': ('fn main() {\n  var totals: [str] = []\n  for i in 0..60 {\n    var row = ""\n    for j in 0..60 {\n      let cell = "${j}"\n      if j < 3 { row = "${row}${cell}" }\n    }\n    if i % 29 == 0 { totals.push("${i}:${row}") }\n  }\n  print(totals)\n}\n', '["0:012", "29:012", "58:012"]\n'),
    'returned_from_loop': ('fn find_name(at: i64) -> str {\n  for i in 0..2000 {\n    let label = "row-${i}"\n    if i == at { return label }\n  }\n  return ""\n}\n\nfn main() {\n  let first = find_name(3)\n  let second = find_name(1999)\n  for i in 0..500 { let noise = "z${i}" }\n  print(first, second)\n}\n', 'row-3 row-1999\n'),
    'through_method': ('struct Log {\n  lines: [str]\n}\n\nimpl Log {\n  fn note(mut self, n: i64) {\n    self.lines.push("line ${n}")\n  }\n}\n\nfn main() {\n  var book = Log { lines: [] }\n  for i in 0..1500 {\n    if i % 700 == 0 { book.note(i) }\n    let noise = "x${i}y${i}"\n  }\n  print(book.lines)\n}\n', '["line 0", "line 700", "line 1400"]\n'),
    'through_mut_param': ('fn add(mut out: [[i64]], n: i64) {\n  var row: [i64] = []\n  for j in 0..4 { row.push(n + j) }\n  out.push(row)\n}\n\nfn main() {\n  var grid: [[i64]] = []\n  for i in 0..1000 {\n    if i % 400 == 0 { add(mut grid, i) }\n    let noise = [i, i, i, i]\n  }\n  print(grid)\n}\n', '[[0, 1, 2, 3], [400, 401, 402, 403], [800, 801, 802, 803]]\n'),
}


def main():
    stage2 = ensure_stage2()[0]
    problems = []
    env = {**os.environ, "TMPDIR": "/tmp"}
    with tempfile.TemporaryDirectory(prefix="pn_kept_", dir="/tmp") as made:
        folder = pathlib.Path(made).resolve()
        for name, (text, wanted) in CASES.items():
            source = folder / f"{name}.pn"
            source.write_text(text)
            program = folder / name
            built = pranish_test_process.run([stage2, "--emit-arm64", str(source), str(program)], cwd=str(folder), env=env, capture_output=True, text=True, timeout=120)
            if built.returncode != 0:
                problems.append(f"{name}: not built: {(built.stdout + built.stderr).strip()[:160]}")
                continue
            ran = pranish_test_process.run([str(program)], cwd=str(folder), env=env, capture_output=True, text=True, timeout=60)
            if ran.returncode != 0 or ran.stdout != wanted:
                problems.append(f"{name}: rc={ran.returncode} printed {ran.stdout[:120]!r}")
    for line in problems:
        print("FAIL", line)
    print(f"kept values stay right: {len(CASES)} cases, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
