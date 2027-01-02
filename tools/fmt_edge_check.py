#!/usr/bin/env python3
import shutil
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DIR = ROOT / "examples" / "fmt_edge"
BIN = "pranish"


def run(*args):
    return pranish_test_process.run([BIN, *args], capture_output=True, text=True)


def check(path):
    with tempfile.TemporaryDirectory(dir=DIR, prefix=".check_") as tmp:
        work = Path(tmp) / path.name
        first = Path(tmp) / ("first_" + path.name)
        second = Path(tmp) / ("second_" + path.name)
        shutil.copyfile(path, work)
        r1 = run("fmt", str(work))
        if r1.returncode != 0:
            return False, f"fmt failed: {r1.stderr.strip() or r1.stdout.strip()}"
        shutil.copyfile(work, first)
        r2 = run("fmt", str(work))
        if r2.returncode != 0:
            return False, f"second fmt failed: {r2.stderr.strip() or r2.stdout.strip()}"
        if first.read_bytes() != work.read_bytes():
            return False, "not idempotent: second fmt changed bytes"
        shutil.copyfile(work, second)
        a0 = run("dump-ast", str(path))
        a1 = run("dump-ast", str(second))
        if a0.returncode != 0 or a1.returncode != 0:
            return False, f"dump-ast failed: {a0.stderr.strip() or a1.stderr.strip()}"
        if a0.stdout != a1.stdout:
            return False, "dump-ast differs before and after fmt"
        r3 = run("fmt", "--check", str(second))
        if r3.returncode != 0:
            return False, f"fmt --check failed: {r3.stderr.strip() or r3.stdout.strip()}"
    return True, "ok"


def main():
    files = sorted(DIR.glob("*.pn"))
    if not files:
        print("FAIL no .pn files in examples/fmt_edge")
        return 1
    bad = 0
    for f in files:
        ok, why = check(f)
        print(f"{'ok' if ok else 'FAIL'} {f.name} ({why})")
        if not ok:
            bad += 1
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
