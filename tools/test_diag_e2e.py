import pathlib
import json
import os
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
from pathlib import Path

PRANISH = os.environ.get("PRANISH_BIN", str(pathlib.Path(__file__).resolve().parent.parent / "compiler/target/release/pranish"))

CASES = [
    {
        "name": "undefined_var_typo_suggestion",
        "src": """fn main() {
    let counter = 1
    return countr
}
""",
        "lang": "en",
        "expect": [
            {
                "code": "E0100",
                "line": 3,
                "column": 12,
                "end_line": 3,
                "end_column": 18,
                "message_en": "`countr` is not defined",
                "message_hi": "`countr` कहीं बनाया नहीं गया",
                "help_en": "did you mean `counter`?",
                "help_hi": "क्या आप `counter` लिखना चाहते थे?",
                "fix_text": "counter",
                "fix_line": 3,
                "fix_column": 12,
                "fix_end_line": 3,
                "fix_end_column": 18,
                "notes": [],
            }
        ],
    },
    {
        "name": "unclosed_paren_brace_span",
        "src": """fn main() {
    print((1 + 2)
}
""",
        "lang": "en",
        "expect": [
            {
                "code": "E0010",
                "line": 3,
                "column": 1,
                "end_line": 3,
                "end_column": 2,
                "message_en": "expected `)`, found `}`",
                "message_hi": "यहाँ `)` चाहिए था, मिला `}`",
                "help_en": None,
                "help_hi": None,
                "fix_text": None,
                "notes": [
                    {
                        "line": 2,
                        "column": 10,
                        "end_line": 2,
                        "end_column": 11,
                        "message_en": "this `(` is never closed",
                        "message_hi": "यह `(` बंद नहीं हुआ",
                    }
                ],
            }
        ],
    },
    {
        "name": "type_mismatch",
        "src": """fn main() {
    let x: i64 = "hello"
    print(x)
}
""",
        "lang": "en",
        "expect": [
            {
                "code": "E0101",
                "line": 2,
                "column": 18,
                "end_line": 2,
                "end_column": 25,
                "message_en": "expected `i64`, found `str`",
                "message_hi": "यहाँ `i64` चाहिए था, मिला `str`",
                "help_en": "turn text into a number with `i64.parse(...)`",
                "help_hi": "टेक्स्ट को संख्या बनाने के लिए `i64.parse(...)` लिखें",
                "fix_text": None,
                "notes": [],
            }
        ],
    },
    {
        "name": "unknown_field",
        "src": """struct Point { x: i64, y: i64 }
fn main() {
    let p = Point { x: 1, y: 2 }
    print(p.z)
}
""",
        "lang": "en",
        "expect": [
            {
                "code": "E0120",
                "line": 4,
                "column": 13,
                "end_line": 4,
                "end_column": 14,
                "message_en": "`Point` has no field `z`",
                "message_hi": "`Point` में `z` नाम का फ़ील्ड नहीं है",
                "help_en": "its fields are: x, y",
                "help_hi": "इसके फ़ील्ड हैं: x, y",
                "fix_text": None,
                "notes": [],
            }
        ],
    },
    {
        "name": "duplicate_fn",
        "src": """fn foo() -> i64 { return 1 }
fn foo() -> i64 { return 2 }
fn main() { print(foo()) }
""",
        "lang": "en",
        "expect": [
            {
                "code": "E0106",
                "line": 2,
                "column": 4,
                "end_line": 2,
                "end_column": 7,
                "message_en": "`foo` is defined twice",
                "message_hi": "`foo` दो बार बनाया गया है",
                "help_en": None,
                "help_hi": None,
                "fix_text": None,
                "notes": [],
            }
        ],
    },
    {
        "name": "hindi_diagnostic_output",
        "src": """fn main() {
    let counter = 1
    return countr
}
""",
        "lang": "hi",
        "text_checks": [
            "त्रुटि E0100",
            "`countr` कहीं बनाया नहीं गया",
            "सुझाव: क्या आप `counter` लिखना चाहते थे?",
        ],
        "forbid_text": [
            "error E0100",
            "countr` is not defined",
        ],
        "expect": [
            {
                "code": "E0100",
                "line": 3,
                "column": 12,
                "end_line": 3,
                "end_column": 18,
                "message_en": "`countr` is not defined",
                "message_hi": "`countr` कहीं बनाया नहीं गया",
                "help_en": "did you mean `counter`?",
                "help_hi": "क्या आप `counter` लिखना चाहते थे?",
                "fix_text": "counter",
                "fix_line": 3,
                "fix_column": 12,
                "fix_end_line": 3,
                "fix_end_column": 18,
                "notes": [],
            }
        ],
    },
]


def has_devanagari(text):
    return any("\u0900" <= ch <= "\u097f" for ch in text)


def run_check(binary, path, home, lang, as_json, timeout=30):
    env = os.environ.copy()
    env["PRANISH_HOME"] = str(home)
    env["PRANISH_LANG"] = lang
    cmd = [binary, "check", str(path)]
    if as_json:
        cmd.append("--json")
    return pranish_test_process.run(cmd, capture_output=True, text=True, env=env, timeout=timeout)


def verify_diagnostic(actual, expected, errors, label):
    if actual.get("code") != expected["code"]:
        errors.append(f"{label}: code {actual.get('code')} != {expected['code']}")
    if actual.get("severity") != "error":
        errors.append(f"{label}: severity {actual.get('severity')} != error")
    for field in ("line", "column", "end_line", "end_column"):
        if field in expected and actual.get(field) != expected[field]:
            errors.append(f"{label}: {field} {actual.get(field)} != {expected[field]}")
    if actual.get("end_line", 0) < actual.get("line", 0):
        errors.append(f"{label}: span end_line before line")
    msg = actual.get("message") or {}
    if msg.get("en") != expected["message_en"]:
        errors.append(f"{label}: message.en {msg.get('en')!r} != {expected['message_en']!r}")
    if msg.get("hi") != expected["message_hi"]:
        errors.append(f"{label}: message.hi {msg.get('hi')!r} != {expected['message_hi']!r}")
    if not has_devanagari(msg.get("hi", "")):
        errors.append(f"{label}: message.hi has no Devanagari text")
    help_obj = actual.get("help")
    if expected["help_en"] is None:
        if help_obj is not None:
            errors.append(f"{label}: help should be null, got {help_obj!r}")
    else:
        if not isinstance(help_obj, dict):
            errors.append(f"{label}: help missing")
        else:
            if help_obj.get("en") != expected["help_en"]:
                errors.append(f"{label}: help.en {help_obj.get('en')!r} != {expected['help_en']!r}")
            if help_obj.get("hi") != expected["help_hi"]:
                errors.append(f"{label}: help.hi {help_obj.get('hi')!r} != {expected['help_hi']!r}")
    fix = actual.get("fix")
    if expected["fix_text"] is None:
        if fix is not None:
            errors.append(f"{label}: fix should be null, got {fix!r}")
    else:
        if not isinstance(fix, dict):
            errors.append(f"{label}: fix missing")
        else:
            for field in ("text", "line", "column", "end_line", "end_column"):
                if fix.get(field) != expected[f"fix_{field}"]:
                    errors.append(f"{label}: fix.{field} {fix.get(field)!r} != {expected[f'fix_{field}']!r}")
    notes = actual.get("notes") or []
    if len(notes) != len(expected["notes"]):
        errors.append(f"{label}: note count {len(notes)} != {len(expected['notes'])}")
    else:
        for i, (note, want) in enumerate(zip(notes, expected["notes"])):
            nlabel = f"{label} note[{i}]"
            for field in ("line", "column", "end_line", "end_column"):
                if note.get(field) != want[field]:
                    errors.append(f"{nlabel}: {field} {note.get(field)} != {want[field]}")
            nmsg = note.get("message") or {}
            if nmsg.get("en") != want["message_en"]:
                errors.append(f"{nlabel}: message.en {nmsg.get('en')!r} != {want['message_en']!r}")
            if nmsg.get("hi") != want["message_hi"]:
                errors.append(f"{nlabel}: message.hi {nmsg.get('hi')!r} != {want['message_hi']!r}")


def run_case(case, binary, workdir):
    errors = []
    src_path = workdir / f"{case['name']}.pn"
    src_path.write_text(case["src"], encoding="utf-8")
    home = workdir / f"home_{case['name']}"
    home.mkdir(parents=True, exist_ok=True)
    proc = run_check(binary, src_path, home, case["lang"], True)
    if proc.returncode != 1:
        errors.append(f"check --json rc {proc.returncode} != 1")
    try:
        payload = json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        errors.append(f"check --json output is not JSON: {exc}: {proc.stdout!r}")
        return errors
    if payload.get("version") != 1:
        errors.append(f"version {payload.get('version')} != 1")
    diags = payload.get("diagnostics") or []
    if len(diags) != len(case["expect"]):
        errors.append(f"diagnostic count {len(diags)} != {len(case['expect'])}")
    else:
        for i, (actual, expected) in enumerate(zip(diags, case["expect"])):
            if actual.get("file") != str(src_path):
                errors.append(f"diag[{i}]: file {actual.get('file')} != {src_path}")
            verify_diagnostic(actual, expected, errors, f"diag[{i}]")
    if "text_checks" in case:
        text_proc = run_check(binary, src_path, home, case["lang"], False)
        combined = text_proc.stdout + text_proc.stderr
        if text_proc.returncode != 1:
            errors.append(f"text check rc {text_proc.returncode} != 1")
        for needle in case["text_checks"]:
            if needle not in combined:
                errors.append(f"text output missing {needle!r}")
        for needle in case.get("forbid_text", []):
            if needle in combined:
                errors.append(f"text output should not contain {needle!r}")
    return errors


def main():
    binary = PRANISH
    if not Path(binary).is_file():
        print(f"binary not found: {binary}")
        return 2
    passed = 0
    failed = 0
    with tempfile.TemporaryDirectory(prefix="pranish_diag_e2e_", dir="/tmp") as tmp:
        workdir = Path(tmp)
        for case in CASES:
            errors = run_case(case, binary, workdir)
            if errors:
                failed += 1
                print(f"FAIL {case['name']}")
                for err in errors:
                    print(f"  - {err}")
            else:
                passed += 1
                print(f"PASS {case['name']}")
    print(f"{passed}/{len(CASES)} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
