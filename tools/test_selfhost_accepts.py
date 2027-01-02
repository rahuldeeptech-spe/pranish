#!/usr/bin/env python3
import os
import pathlib
import sys
import tempfile

import pranish_test_process
from selfhost_dogfood import ensure_stage2

CATCH = '''fn pick(s: str) -> [i64] {
  var found: [i64] = []
  let n = i64.parse(s) catch _e { return found }
  found.push(n)
  return found
}

fn main() {
  print(pick("7"))
  print(pick("x"))
}
'''

OTHERWISE = '''fn pick(s: str) -> [i64] {
  var found: [i64] = []
  let at = s.find("a") else { return found }
  found.push(at)
  return found
}

fn main() {
  print(pick("ba"))
  print(pick("x"))
}
'''

CASES = {"return_in_catch": (CATCH, "[7]\n[]\n"), "return_in_else": (OTHERWISE, "[1]\n[]\n")}


def main():
    stage2 = ensure_stage2()[0]
    problems = []
    env = {**os.environ, "TMPDIR": "/tmp"}
    with tempfile.TemporaryDirectory(prefix="pn_accepts_", dir="/tmp") as made:
        folder = pathlib.Path(made).resolve()
        for name, (text, wanted) in CASES.items():
            source = folder / f"{name}.pn"
            source.write_text(text)
            program = folder / name
            built = pranish_test_process.run([stage2, "--emit-arm64", str(source), str(program)], cwd=str(folder), env=env, capture_output=True, text=True, timeout=120)
            if built.returncode != 0:
                problems.append(f"{name}: not built: {(built.stdout + built.stderr).strip()[:200]}")
                continue
            ran = pranish_test_process.run([str(program)], cwd=str(folder), env=env, capture_output=True, text=True, timeout=60)
            if ran.returncode != 0 or ran.stdout != wanted:
                problems.append(f"{name}: rc={ran.returncode} printed {ran.stdout[:80]!r}")
    for line in problems:
        print("FAIL", line)
    print(f"right programs built: {len(CASES)} cases, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
