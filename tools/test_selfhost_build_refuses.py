import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import pranish_test_process
from selfhost_dogfood import ENV, ensure_stage2

INVALID = {
    "wrong_argument": 'fn twice(n: i64) -> i64 {\n  return n * 2\n}\n\nfn main() {\n  print(twice(2 < 0))\n}\n',
    "name_in_text": 'fn main() {\n  print("${missing}")\n}\n',
    "fail_without_fails": "enum Bad { No }\n\nfn f() {\n  fail Bad.No\n}\n\nfn main() {\n  f()\n}\n",
    "unknown_method": "fn main() {\n  var xs: [bool] = []\n  xs.pushs.push(true)\n  print(xs)\n}\n",
    "unknown_type": "fn one() -> i664 {\n  return 1\n}\n\nfn main() {\n  print(one())\n}\n",
}
VALID = 'fn main() {\n  print("ok ${2 + 2}")\n}\n'


def call(args, folder, seconds):
    try:
        return pranish_test_process.run(args, cwd=folder, env=ENV, capture_output=True, text=True, errors="replace", timeout=seconds)
    except subprocess.TimeoutExpired:
        return None


def main():
    stage2, _ = ensure_stage2()
    bad = []
    with tempfile.TemporaryDirectory(prefix="sh_refuse_", dir="/tmp") as folder:
        own = call([stage2, "--check", str(ROOT / "selfhost/main.pn")], folder, 120)
        if own is None or own.returncode != 0:
            bad.append("--check selfhost/main.pn fails: " + ("timed out" if own is None else "rc=%d" % own.returncode))
        for name, text in [*INVALID.items(), ("valid", VALID)]:
            source = os.path.join(folder, name + ".pn")
            program = os.path.join(folder, name)
            pathlib.Path(source).write_text(text)
            built = call([stage2, "--emit-arm64", source, program], folder, 60)
            if built is None:
                bad.append(name + ": the build timed out")
            elif name == "valid" and built.returncode != 0:
                bad.append("a valid program is refused: " + (built.stderr or built.stdout).strip()[:90])
            elif name != "valid" and built.returncode == 0:
                bad.append(name + ": an invalid program was built")
    for line in bad:
        print("FAIL " + line)
    print("%d problems" % len(bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
