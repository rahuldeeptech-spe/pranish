import pathlib
import os
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
from pathlib import Path

PRANISH = os.environ.get("PRANISH_BIN", str(pathlib.Path(__file__).resolve().parent.parent / "compiler/target/release/pranish"))
ROOT = Path(__file__).resolve().parent.parent
SELFHOST = ROOT / "selfhost"

FILES = [
    ("test_token_table", SELFHOST / "words.pn"),
    ("test_lexer", SELFHOST / "lexer.pn"),
    ("test_parser", SELFHOST / "parser.pn"),
    ("test_ir", SELFHOST / "ir.pn"),
]


def make_env():
    env = os.environ.copy()
    env["TMPDIR"] = "/tmp"
    env["PRANISH_LANG"] = "en"
    return env


def run_test(path):
    return pranish_test_process.run(
        [PRANISH, "test", str(path)],
        cwd="/tmp",
        env=make_env(),
        capture_output=True,
        text=True,
        timeout=180,
    )


def case_test(path):
    errors = []
    if not path.is_file():
        return [f"file not found: {path}"]
    proc = run_test(path)
    if proc.returncode != 0:
        errors.append(f"test rc {proc.returncode} != 0")
    combined = proc.stdout + proc.stderr
    if "0 failed" not in combined:
        errors.append(f"test output missing '0 failed': {combined[-400:]!r}")
    if "FAIL" in proc.stdout or "FAILED" in proc.stdout:
        errors.append(f"test output reports failure: {proc.stdout[-400:]!r}")
    return errors


def main():
    if not Path(PRANISH).is_file():
        print(f"binary not found: {PRANISH}")
        return 2
    if not SELFHOST.is_dir():
        print(f"selfhost dir not found: {SELFHOST}")
        return 2
    passed = 0
    failed = 0
    for name, path in FILES:
        errors = case_test(path)
        if errors:
            failed += 1
            print(f"FAIL {name}")
            for err in errors:
                print(f"  - {err}")
        else:
            passed += 1
            print(f"PASS {name}")
    print(f"{passed}/{len(FILES)} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
