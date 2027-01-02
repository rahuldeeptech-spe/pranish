import pathlib
import json
import os
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
from pathlib import Path

PRANISH = os.environ.get("PRANISH_BIN", str(pathlib.Path(__file__).resolve().parent.parent / "compiler/target/release/pranish"))
ROOT = Path(__file__).resolve().parent.parent
SELFHOST = ROOT / "selfhost"

CHECK_FILES = [
    ("check_token_table", SELFHOST / "words.pn"),
    ("check_lexer", SELFHOST / "lexer.pn"),
    ("check_ast", SELFHOST / "ast.pn"),
]

EXPECTED_TESTS = [
    "lexer basic and hindi",
    "lexer multiline string and comments",
    "lexer devanagari identifiers",
    "lexer string escapes",
    "lexer escaped quote does not close string",
    "words plain and lookup",
]


def make_env():
    env = os.environ.copy()
    env["TMPDIR"] = "/tmp"
    env["PRANISH_LANG"] = "en"
    return env


def run_cli(args, timeout=120):
    return pranish_test_process.run(
        [PRANISH] + args,
        cwd="/tmp",
        env=make_env(),
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def case_check(path):
    errors = []
    if not path.is_file():
        return [f"file not found: {path}"]
    proc = run_cli(["check", str(path), "--json"])
    if proc.returncode != 0:
        errors.append(f"check --json rc {proc.returncode} != 0")
    try:
        payload = json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        errors.append(f"check --json output is not JSON: {exc}: {proc.stdout!r}")
        return errors
    if payload.get("version") != 1:
        errors.append(f"version {payload.get('version')} != 1")
    diags = payload.get("diagnostics")
    if diags != []:
        errors.append(f"diagnostics not empty: {diags!r}")
    text = run_cli(["check", str(path)])
    if text.returncode != 0:
        errors.append(f"check rc {text.returncode} != 0")
    combined = text.stdout + text.stderr
    if "no mistakes found" not in combined:
        errors.append(f"check text missing 'no mistakes found': {combined!r}")
    if "error" in combined.lower() or "त्रुटि" in combined:
        errors.append(f"check text has an error: {combined!r}")
    return errors


def case_test_lexer():
    errors = []
    path = SELFHOST / "lexer.pn"
    if not path.is_file():
        return [f"file not found: {path}"]
    proc = run_cli(["test", str(path)])
    if proc.returncode != 0:
        errors.append(f"test rc {proc.returncode} != 0")
    combined = proc.stdout + proc.stderr
    lines = [line.strip() for line in combined.splitlines() if line.strip()]
    ok_lines = [line for line in lines if line.startswith("ok ")]
    got_names = [line.split(None, 1)[1] for line in ok_lines]
    if got_names != EXPECTED_TESTS:
        errors.append(f"test names {got_names!r} != {EXPECTED_TESTS!r}")
    summary = "6 passed, 0 failed"
    if summary not in combined:
        errors.append(f"test summary missing {summary!r}: {combined!r}")
    if "failed" in combined and summary not in combined:
        errors.append(f"test output reports failure: {combined!r}")
    json_proc = run_cli(["test", str(path), "--json"])
    if json_proc.returncode != 0:
        errors.append(f"test --json rc {json_proc.returncode} != 0")
    try:
        payload = json.loads(json_proc.stdout)
    except json.JSONDecodeError as exc:
        errors.append(f"test --json output is not JSON: {exc}: {json_proc.stdout!r}")
    else:
        if payload.get("diagnostics") != []:
            errors.append(f"test --json diagnostics not empty: {payload.get('diagnostics')!r}")
    return errors


def main():
    if not Path(PRANISH).is_file():
        print(f"binary not found: {PRANISH}")
        return 2
    if not SELFHOST.is_dir():
        print(f"selfhost dir not found: {SELFHOST}")
        return 2
    cases = [(name, lambda p=path: case_check(p)) for name, path in CHECK_FILES]
    cases.append(("test_lexer", case_test_lexer))
    passed = 0
    failed = 0
    for name, fn in cases:
        errors = fn()
        if errors:
            failed += 1
            print(f"FAIL {name}")
            for err in errors:
                print(f"  - {err}")
        else:
            passed += 1
            print(f"PASS {name}")
    print(f"{passed}/{len(cases)} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
