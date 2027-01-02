import json
import pathlib
import re
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process

ROOT = pathlib.Path(__file__).resolve().parent.parent
TS_DIR = ROOT / "editors" / "tree-sitter-pranish"


def check_json(path):
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise SystemExit(f"invalid json object: {path}")
    return data


def check_scm_balance(path):
    text = path.read_text(encoding="utf-8")
    depth_paren = 0
    depth_brack = 0
    in_str = False
    esc = False
    for ch in text:
        if in_str:
            if esc:
                esc = False
            elif ch == chr(92):
                esc = True
            elif ch == '"':
                in_str = False
            continue
        if ch == '"':
            in_str = True
        elif ch == "(":
            depth_paren += 1
        elif ch == ")":
            depth_paren -= 1
        elif ch == "[":
            depth_brack += 1
        elif ch == "]":
            depth_brack -= 1
        if depth_paren < 0 or depth_brack < 0:
            raise SystemExit(f"unbalanced query delimiters in {path}")
    if in_str or depth_paren != 0 or depth_brack != 0:
        raise SystemExit(f"unclosed delimiter in {path}")


def check_words_coverage():
    words_rs = (ROOT / "compiler" / "src" / "words.rs").read_text(encoding="utf-8")
    grammar_js = (TS_DIR / "grammar.js").read_text(encoding="utf-8")
    words_body = words_rs[words_rs.index("pub const WORDS"):]
    rows = re.findall(r'\["([^"]+)",\s*"([^"]+)",\s*"([^"]+)"\]', words_body)
    if len(rows) < 50:
        raise SystemExit(f"unexpectedly few WORDS rows: {len(rows)}")
    missing = []
    for en, hi, sa in rows:
        for w in (en, hi, sa):
            if f'"{w}"' not in grammar_js:
                missing.append((en, w))
    if missing:
        raise SystemExit(f"missing words in grammar.js: {missing[:10]}")
    return len(rows)


def check_grammar_with_node():
    harness = r"""
function mk(kind, args) { return { kind, args }; }
global.grammar = (spec) => spec;
global.seq = (...a) => mk("seq", a);
global.choice = (...a) => mk("choice", a);
global.repeat = (x) => mk("repeat", [x]);
global.repeat1 = (x) => mk("repeat1", [x]);
global.optional = (x) => mk("optional", [x]);
global.field = (n, x) => mk("field", [n, x]);
global.prec = Object.assign((p, x) => mk("prec", [p, x]), {
  left: (p, x) => mk("prec.left", [p, x]),
  right: (p, x) => mk("prec.right", [p, x]),
  dynamic: (p, x) => mk("prec.dynamic", [p, x]),
});
global.token = Object.assign((x) => mk("token", [x]), {
  immediate: (x) => mk("token.immediate", [x]),
});
const spec = require(process.argv[1]);
if (!spec || spec.name !== "pranish" || !spec.rules) {
  throw new Error("invalid grammar export");
}
const ruleNames = new Set(Object.keys(spec.rules));
const refs = new Set();
const proxy = new Proxy({}, {
  get(_, prop) {
    refs.add(String(prop));
    return { ref: String(prop) };
  },
});
for (const [name, fn] of Object.entries(spec.rules)) {
  if (typeof fn !== "function") throw new Error("rule not function: " + name);
  fn(proxy);
}
if (typeof spec.extras === "function") spec.extras(proxy);
if (typeof spec.word === "function") spec.word(proxy);
if (typeof spec.conflicts === "function") spec.conflicts(proxy);
const unknown = [...refs].filter((r) => !ruleNames.has(r));
if (unknown.length > 0) {
  throw new Error("unknown rule references: " + unknown.join(", "));
}
console.log("GRAMMAR_OK rules=" + ruleNames.size + " refs=" + refs.size);
"""
    proc = pranish_test_process.run(
        ["node", "-e", harness, str(TS_DIR / "grammar.js")],
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise SystemExit("node grammar check failed: " + proc.stderr + proc.stdout)
    return proc.stdout.strip()


def check_corpus():
    corpus_files = sorted((TS_DIR / "test" / "corpus").glob("*.txt"))
    if not corpus_files:
        raise SystemExit("no corpus test files found")
    total = 0
    for f in corpus_files:
        blocks = re.findall(r"={5,}\n([^\n]+)\n={5,}\n(.*?)\n---\n(.*?)(?=\n={5,}|\Z)", f.read_text(encoding="utf-8"), re.S)
        if not blocks:
            raise SystemExit(f"no valid corpus cases in {f}")
        total += len(blocks)
    return total


def main():
    check_json(TS_DIR / "package.json")
    check_json(TS_DIR / "tree-sitter.json")
    for q in ("highlights.scm", "locals.scm", "folds.scm"):
        check_scm_balance(TS_DIR / "queries" / q)
    words_count = check_words_coverage()
    node_out = check_grammar_with_node()
    cases = check_corpus()
    print(f"tree-sitter check OK: {node_out}, words={words_count}x3, corpus_cases={cases}")


if __name__ == "__main__":
    main()
