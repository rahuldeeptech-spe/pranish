#!/usr/bin/env python3
import os
import pathlib
import sys
import tempfile

import pranish_test_process
from selfhost_dogfood import ensure_stage2

REPO = pathlib.Path(__file__).resolve().parent.parent
RUST = REPO / "compiler/target/release/pranish"
P = "struct P {\n  x: i64\n}\n\n"
E = "enum Color {\n  Red\n  Green\n}\n\n"
def m(body, before=""):
    return before + "fn main() {\n" + "".join("  " + line + "\n" for line in body.split(";")) + "}\n"
CASES = {
    "str_plus_str": m('print("a" + "b")'),
    "str_minus": m('print("a" - "b")'),
    "bool_plus": m("print(true + true)"),
    "list_plus": m("print([1] + [2])"),
    "str_times": m('print("a" * 3)'),
    "int_plus_str": m('print(1 + "a")'),
    "neg_str": m('print(-"a")'),
    "not_int": m("print(not 1)"),
    "if_int": m("if 1 { print(1) }"),
    "while_str": m('while "x" { break }'),
    "let_type": m('let x: i64 = "a";print(x)'),
    "return_type": 'fn f() -> i64 { return "a" }\n' + m("print(f())"),
    "arg_type": "fn f(a: i64) -> i64 { return a }\n" + m('print(f("a"))'),
    "field_type": m('let p = P { x: "a" };print(p.x)', P),
    "field_missing": m("let p = P { };print(p.x)", P),
    "field_unknown": m("let p = P { x: 1 };print(p.y)", P),
    "assign_let": m("let a = 1;a = 2;print(a)"),
    "index_str": m('let l = [1, 2];print(l["a"])'),
    "for_int": m("for x in 5 { print(x) }"),
    "eq_mixed": m('print(1 == "a")'),
    "and_int": m("print(1 and 2)"),
    "match_missing": m("let c = Color.Red;match c {;.Red => print(1);}", E),
    "moved": "fn eat(take l: [i64]) { print(l.len()) }\n" + m("var l = [1];eat(take l);print(l.len())"),
    "no_return": "fn f(a: i64) -> i64 {\n  if a > 0 { return 1 }\n}\n" + m("print(f(0))"),
    "too_many": "fn f(a: i64) -> i64 { return a }\n" + m("print(f(1, 2))"),
    "break_outside": m("break"),
    "unknown_variant": m("let c = Color.Blue;print(1)", E),
    "fail_plain": "enum Bad {\n  No\n}\n\nfn f() { fail Bad.No }\n" + m("f()"),
    "unhandled_fail": "enum Bad {\n  No\n}\n\nfn f() fails Bad { fail Bad.No }\n" + m("f()"),
    "unknown_method": m("let a = 1;print(a.nothing())"),
    "push_wrong": m('var l = [1];l.push("a");print(l.len())'),
    "push_let": m("let l = [1];l.push(2);print(l.len())"),
    "change_borrow": "fn f(l: [i64]) { l.push(1) }\n" + m("var l = [1];f(l);print(l.len())"),
    "change_field_borrow": P + "fn f(p: P) { p.x = 2 }\n" + m("var p = P { x: 1 };f(p);print(p.x)"),
    "opt_unwrapped": m('let n = i64.parse("1");print(n + 1)'),
    "str_index": m('let s = "ab";print(s[0])'),
    "map_key": m('var d: Map<str, i64> = Map.new();d.set(1, 2);print(d.len())'),
    "unit_value": m("let x = print(1);print(x)"),
    "generic_bound": "fn top<T>(a: T, b: T) -> T {\n  if a < b { return b }\n  return a\n}\n" + m("print(top(1, 2))"),
    "none_to_int": m("let x: i64 = None;print(x)"),
    "str_method": m('print("a".nothing())'),
    "push_two": m("var l = [1];l.push(2, 3);print(l.len())"),
    "join_two": m('print(["a"].join(",", 1))'),
    "repeat_text": m('print("ab".repeat("x"))'),
    "replace_one": m('print("ab".replace("a"))'),
    "get_two": m("let l = [1];print(l.get(0, 1))"),
    "map_set_one": m('var d: Map<str, i64> = Map.new();d.set("a");print(d.len())'),
    "struct_method": m("let p = P { x: 1 };print(p.nothing())", P),
}


def main():
    stage2 = ensure_stage2()[0]
    problems = []
    env = {**os.environ, "TMPDIR": "/tmp"}
    with tempfile.TemporaryDirectory(prefix="pn_types_", dir="/tmp") as made:
        folder = pathlib.Path(made).resolve()
        for name, text in CASES.items():
            path = folder / f"{name}.pn"
            path.write_text(text)
            for binary, flag, who in ((RUST, "check", "rust"), (stage2, "--check", "self-host")):
                result = pranish_test_process.run([str(binary), flag, str(path)], cwd=str(folder), env=env, capture_output=True, text=True, timeout=120)
                if result.returncode <= 0:
                    problems.append(f"{name}: {who} let a wrong program through, rc={result.returncode}")
    for line in problems:
        print("FAIL", line)
    print(f"wrong programs refused: {len(CASES)} cases, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
