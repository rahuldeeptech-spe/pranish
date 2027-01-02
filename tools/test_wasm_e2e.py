import os
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRANISH = os.path.join(ROOT, "compiler", "target", "release", "pranish")
SELFHOST = os.path.join(ROOT, "selfhost", "main.pn")
NODE = os.environ.get("NODE_BIN", "node")

CASES = [
    (
        "arith_and_loop",
        "fn add(a: i64, b: i64) -> i64 {\n  return a + b\n}\nfn main() -> i64 {\n  var s = 0\n  for i in 1..11 {\n    s = add(s, i)\n  }\n  return s\n}\n",
        "55",
    ),
    (
        "bitwise_and_bitnot",
        "fn main() -> i64 {\n  let a = (15 << 4) | 10\n  let b = a ^ 255\n  let c = (~0) & 7\n  return a + b + c\n}\n",
        "262",
    ),
    (
        "native_array_for_in",
        "fn main() -> i64 {\n  var a = [10, 20, 30, 40]\n  a[1] = 25\n  var total = 0\n  for x in a {\n    total += x\n  }\n  return total + a.len()\n}\n",
        "109",
    ),
    (
        "native_byte_at_lexer",
        "fn main() -> i64 {\n  let s = \"fn main() 42\"\n  var digits = 0\n  for i in 0..s.byte_len() {\n    let b = s.byte_at(i)\n    if b >= 48 and b <= 57 {\n      digits += 1\n    }\n  }\n  return digits * 100 + s.byte_len()\n}\n",
        "212",
    ),
]

JS_RUNNER = """const fs = require("fs");
const bytes = fs.readFileSync(process.argv[2]);
WebAssembly.instantiate(bytes).then(({ instance }) => {
  const res = instance.exports.main();
  process.stdout.write(String(res));
}).catch((err) => {
  console.error(err);
  process.exit(1);
});
"""

def main():
    with tempfile.TemporaryDirectory(prefix="pranish_wasm_e2e_") as td:
        selfhost_bin = os.path.join(td, "selfhost_bin")
        b = pranish_test_process.run(
            [PRANISH, "build", SELFHOST, "-o", selfhost_bin],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if b.returncode != 0:
            print(f"FAIL build selfhost: {b.stdout}{b.stderr}", file=sys.stderr)
            sys.exit(1)
        runner_js = os.path.join(td, "run_wasm.js")
        with open(runner_js, "w") as f:
            f.write(JS_RUNNER)
        for name, src, expected in CASES:
            src_path = os.path.join(td, f"{name}.pn")
            wasm_path = os.path.join(td, f"{name}.wasm")
            with open(src_path, "w") as f:
                f.write(src)
            r = pranish_test_process.run(
                [selfhost_bin, "--emit-wasm", src_path, wasm_path],
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            if r.returncode != 0:
                print(f"FAIL emit {name}: {r.stdout}{r.stderr}", file=sys.stderr)
                sys.exit(1)
            r2 = pranish_test_process.run(
                [NODE, runner_js, wasm_path],
                capture_output=True,
                text=True,
            )
            if r2.returncode != 0 or r2.stdout.strip() != expected:
                print(
                    f"FAIL exec {name}: rc={r2.returncode} got={r2.stdout!r} expected={expected!r} err={r2.stderr}",
                    file=sys.stderr,
                )
                sys.exit(1)
            print(f"PASS wasm32 e2e: {name} -> {r2.stdout.strip()} ({os.path.getsize(wasm_path)} bytes)")
    print(f"ALL {len(CASES)} WASM32 LIVE V8 E2E TESTS PASSED!")

if __name__ == "__main__":
    main()
