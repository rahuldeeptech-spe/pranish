import pathlib
import os
import stat
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
from pathlib import Path

PRANISH = os.environ.get("PRANISH_BIN", str(pathlib.Path(__file__).resolve().parent.parent / "compiler/target/release/pranish"))
ROOT = Path(os.environ.get("PRANISH_ROOT", str(pathlib.Path(__file__).resolve().parent.parent)))
MAIN = ROOT / "selfhost" / "main.pn"
HELLO = ROOT / "examples" / "hello.pn"
BIN = Path("/tmp/fb1_sh0")

INVALID = {
    "inv1": "fn main() {\n  let x = 1\n",
    "inv2": "fn main() {\n  print(nope)\n}\n",
    "inv3": "fn a() {}\nfn a() {}\nfn main() {}\n",
    "inv4": "fn main() {\n  let x: i64 = \"hi\"\n}\n",
    "inv5": "fn main() {\n  foo(1)\n}\n",
}


def make_env():
    env = os.environ.copy()
    env["TMPDIR"] = "/tmp"
    env["PRANISH_LANG"] = "en"
    return env


def run_cmd(args):
    return pranish_test_process.run(
        args,
        cwd="/tmp",
        env=make_env(),
        capture_output=True,
        text=True,
        timeout=240,
    )


def main():
    if not Path(PRANISH).is_file():
        print(f"binary not found: {PRANISH}")
        return 2
    if not MAIN.is_file():
        print(f"file not found: {MAIN}")
        return 2
    if not HELLO.is_file():
        print(f"file not found: {HELLO}")
        return 2
    if BIN.exists():
        BIN.unlink()
    build = run_cmd([PRANISH, "build", str(MAIN), "-o", str(BIN)])
    if build.returncode != 0 or not BIN.is_file():
        print(f"FAIL build rc={build.returncode}")
        output = (build.stdout + build.stderr).strip()
        if output:
            for line in output.splitlines():
                print(f"  {line}")
        return 1
    BIN.chmod(BIN.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    passed = 0
    failed = 0
    for name, text in INVALID.items():
        path = Path("/tmp") / f"fb1_sh_{name}.pn"
        path.write_text(text)
        try:
            proc = run_cmd([str(BIN), "--check", str(path)])
        finally:
            path.unlink(missing_ok=True)
        if proc.returncode != 0:
            passed += 1
            print(f"PASS {name} rc={proc.returncode}")
        else:
            failed += 1
            print(f"FAIL {name} rc=0")
    proc = run_cmd([str(BIN), "--check", str(HELLO)])
    if proc.returncode == 0:
        passed += 1
        print("PASS hello.pn rc=0")
    else:
        failed += 1
        print(f"FAIL hello.pn rc={proc.returncode}")
        output = (proc.stdout + proc.stderr).strip()
        if output:
            for line in output.splitlines():
                print(f"  {line}")
    total = len(INVALID) + 1
    print(f"{passed}/{total} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
