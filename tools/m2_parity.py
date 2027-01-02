import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def run_cmd(cmd):
    return pranish_test_process.run(cmd, capture_output=True, text=True)


def first_code(text):
    for line in text.splitlines():
        parts = line.split(":")
        for part in parts:
            piece = part.strip()
            if len(piece) >= 2 and piece[0] == "E" and piece[1].isdigit():
                return piece.split()[0]
    return ""


def main():
    rust_bin = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(str(ROOT / "compiler" / "target" / "release" / "pranish"))
    selfhost_bin = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "selfhost" / "pranish_m2"
    if not rust_bin.is_file():
        print(f"missing rust binary: {rust_bin}", file=sys.stderr)
        sys.exit(2)
    built = run_cmd([str(rust_bin), "build", str(ROOT / "selfhost" / "main.pn"), "-o", str(selfhost_bin)])
    if built.returncode != 0:
        sys.stderr.write(built.stderr)
        sys.stderr.write(built.stdout)
        sys.exit(built.returncode)
    run_files = sorted((ROOT / "compiler" / "tests" / "run").glob("*.pn"))
    fail_files = sorted((ROOT / "compiler" / "tests" / "fail").glob("*.pn"))
    run_ok = 0
    for path in run_files:
        got = run_cmd([str(selfhost_bin), "--check", str(path)])
        if got.returncode == 0:
            run_ok += 1
        else:
            rel = path.relative_to(ROOT)
            print(f"RUN REJECT {rel}")
            err = got.stderr.strip().splitlines()
            if err:
                print(f"  {err[0][:200]}")
    print(f"M2 run: {run_ok}/{len(run_files)} compiler/tests/run/*.pn accepted")
    both_reject = 0
    both_accept = 0
    rust_only = 0
    self_only = 0
    same_code = 0
    for path in fail_files:
        rust = run_cmd([str(rust_bin), "check", str(path)])
        got = run_cmd([str(selfhost_bin), "--check", str(path)])
        rust_bad = rust.returncode != 0
        self_bad = got.returncode != 0
        if rust_bad and self_bad:
            both_reject += 1
        elif not rust_bad and not self_bad:
            both_accept += 1
        elif rust_bad:
            rust_only += 1
        else:
            self_only += 1
            rel = path.relative_to(ROOT)
            print(f"FAIL EXTRA {rel}")
        rust_code = first_code(rust.stderr)
        self_code = first_code(got.stderr)
        if rust_code != "" and rust_code == self_code:
            same_code += 1
    total = len(fail_files)
    print(f"M2 fail: {total} compiler/tests/fail/*.pn")
    print(f"M2 fail both reject: {both_reject}/{total}")
    print(f"M2 fail both accept: {both_accept}/{total}")
    print(f"M2 fail rust only: {rust_only}/{total}")
    print(f"M2 fail selfhost only: {self_only}/{total}")
    print(f"M2 fail same first code: {same_code}/{total}")
    if run_ok != len(run_files) or self_only != 0:
        sys.exit(1)


if __name__ == "__main__":
    main()
