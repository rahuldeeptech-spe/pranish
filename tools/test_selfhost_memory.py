import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import pranish_test_process
from selfhost_dogfood import ENV, ensure_stage2

SOURCE = 'fn fill() -> i64 {\n  var xs: [i64] = []\n  for j in 0..128 { xs.push(j) }\n  return xs.len()\n}\n\nfn main() {\n  var total = 0\n  for i in 0..100000 { total += fill() }\n  print(total)\n}\n'
LIMIT_MB = 50


def main():
    stage2, _ = ensure_stage2()
    with tempfile.TemporaryDirectory(prefix="sh_mem_", dir="/tmp") as folder:
        source = os.path.join(folder, "m.pn")
        program = os.path.join(folder, "m")
        pathlib.Path(source).write_text(SOURCE)
        built = pranish_test_process.run([stage2, "--emit-arm64", source, program], cwd=folder, env=ENV, capture_output=True, text=True, errors="replace", timeout=120)
        if built.returncode != 0:
            print("FAIL the program was not built: " + built.stderr[-300:])
            return 1
        ran = subprocess.run(["/usr/bin/time", "-l", program], cwd=folder, capture_output=True, text=True, errors="replace", timeout=60)
    peak = next(int(line.split()[0]) for line in ran.stderr.splitlines() if "maximum resident set size" in line) // 1048576
    if ran.returncode != 0 or ran.stdout != "12800000\n":
        print("FAIL rc=%d output %r" % (ran.returncode, ran.stdout[:80]))
        return 1
    if peak > LIMIT_MB:
        print("FAIL memory is not given back: peak %d MB, limit %d MB" % (peak, LIMIT_MB))
        return 1
    print("ok peak %d MB" % peak)
    return 0


if __name__ == "__main__":
    sys.exit(main())
