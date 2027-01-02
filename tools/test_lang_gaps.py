import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent

CASES = {
    "slice": ('fn main() {\n  let xs = [1, 2, 3, 4, 5]\n  let part = xs[1..3]\n  print(part, part.len())\n  print(xs[0..0], xs[3..5])\n}\n', "[2, 3] 2\n[] [4, 5]\n"),
    "if_let": ('fn main() {\n  var xs = [1, 2, 3]\n  if let v = xs.pop() { print("last", v) }\n  while let v = xs.pop() { print(v) }\n  if let v = xs.pop() { print(v) } else { print("empty") }\n}\n', "last 3\n2\n1\nempty\n"),
    "match_range": ('fn name(n: i64) -> str {\n  return match n {\n    0..5 => "low"\n    5..10 => "mid"\n    _ => "high"\n  }\n}\n\nfn main() {\n  print(name(0), name(4), name(5), name(9), name(10), name(-1))\n}\n', "low low mid mid high high\n"),
}


def check(name):
    source, expected = CASES[name]
    binary = ROOT / "compiler/target/release/pranish"
    with tempfile.TemporaryDirectory(prefix="pn_gap_", dir="/tmp") as folder:
        path = os.path.join(folder, name + ".pn")
        pathlib.Path(path).write_text(source)
        r = subprocess.run([binary, "run", path], cwd=folder, capture_output=True, text=True, errors="replace", timeout=120)
    if r.returncode == 0 and r.stdout == expected:
        print("ok " + name)
        return 0
    print("FAIL %s rc=%d\n%s%s" % (name, r.returncode, r.stdout[-600:], r.stderr[-600:]))
    return 1


if __name__ == "__main__":
    names = sys.argv[1:] or list(CASES)
    sys.exit(max(check(n) for n in names))
