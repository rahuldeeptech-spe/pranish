import argparse
import concurrent.futures
import json
import os
import pathlib
import random
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from selfhost_dogfood import ensure_stage2, RUST_BIN, ENV

FAIL_DIR = pathlib.Path("/tmp/selfhost_fuzz_failures")

def gen_expr(rng, vars_i64, depth=0):
    if depth >= 2 or (vars_i64 and rng.random() < 0.35):
        if vars_i64 and rng.random() < 0.65:
            return rng.choice(vars_i64)
        return str(rng.randint(-50, 100))
    kind = rng.choice(["arith", "bit", "cmp_if", "paren"])
    if kind == "arith":
        a = gen_expr(rng, vars_i64, depth + 1)
        b = gen_expr(rng, vars_i64, depth + 1)
        op = rng.choice(["+", "-", "*", "/", "%"])
        if op in ("/", "%"):
            d = rng.choice([1, 2, 3, 5, 7, 11, -3, -7])
            return f"({a} {op} {d})"
        return f"({a} {op} {b})"
    if kind == "bit":
        a = gen_expr(rng, vars_i64, depth + 1)
        op = rng.choice(["&", "|", "^", "<<", ">>"])
        if op in ("<<", ">>"):
            s = rng.randint(0, 5)
            return f"(({a} & 1023) {op} {s})"
        b = gen_expr(rng, vars_i64, depth + 1)
        return f"({a} {op} {b})"
    if kind == "cmp_if":
        a = gen_expr(rng, vars_i64, depth + 1)
        b = gen_expr(rng, vars_i64, depth + 1)
        op = rng.choice(["==", "!=", "<", "<=", ">", ">="])
        t = gen_expr(rng, vars_i64, depth + 1)
        e = gen_expr(rng, vars_i64, depth + 1)
        return f"(if {a} {op} {b} {{ {t} }} else {{ {e} }})"
    return f"({gen_expr(rng, vars_i64, depth + 1)})"

def gen_program(seed):
    rng = random.Random(seed)
    lines = []
    use_struct = rng.random() < 0.5
    use_enum = rng.random() < 0.4
    use_opt = rng.random() < 0.4
    if use_struct:
        lines += [
            "struct BoxVal {",
            "  a: i64",
            "  b: i64",
            "}",
            "impl BoxVal {",
            "  fn sum(self) -> i64 {",
            "    return self.a + self.b",
            "  }",
            "}",
        ]
    if use_enum:
        lines += [
            "enum Kind {",
            "  Zero",
            "  One(i64)",
            "  Two(i64, i64)",
            "}",
            "fn eval_kind(k: Kind) -> i64 {",
            "  return match k {",
            "    .Zero => 0",
            "    .One(x) => x + 1",
            "    .Two(x, y) => x * 2 + y",
            "  }",
            "}",
        ]
    if use_opt:
        lines += [
            "fn pick_opt(n: i64) -> i64? {",
            "  if n % 2 == 0 { return Some(n) }",
            "  return None",
            "}",
        ]
    c1 = rng.randint(-10, 20)
    c2 = rng.randint(1, 9)
    lines += [
        "fn helper(x: i64, y: i64) -> i64 {",
        f"  var acc = (x + {c1}) * {c2} - y",
        "  if acc < 0 { acc = -acc }",
        "  return acc % 10000",
        "}",
        "fn main() {",
    ]
    vars_i64 = []
    for i in range(rng.randint(2, 4)):
        vn = f"v{i}"
        lines.append(f"  var {vn} = {rng.randint(-40, 80)}")
        vars_i64.append(vn)
    for _ in range(rng.randint(3, 6)):
        stmt_kind = rng.choice(["assign", "if", "while", "helper", "vec"])
        target = rng.choice(vars_i64)
        if stmt_kind == "assign":
            lines.append(f"  {target} = ({gen_expr(rng, vars_i64, 0)}) % 100000")
        elif stmt_kind == "if":
            cond_op = rng.choice(["<", ">", "==", "!="])
            v2 = rng.choice(vars_i64)
            lines.append(f"  if {target} {cond_op} {v2} {{")
            lines.append(f"    {target} = {target} + {rng.randint(1, 15)}")
            lines.append("  } else {")
            lines.append(f"    {target} = {target} - {rng.randint(1, 15)}")
            lines.append("  }")
        elif stmt_kind == "while":
            lim = rng.randint(2, 8)
            lines += [
                "  var wi = 0",
                f"  while wi < {lim} {{",
                f"    {target} = ({target} + wi * {rng.randint(1, 5)}) % 100000",
                "    wi = wi + 1",
                "  }",
            ]
        elif stmt_kind == "helper":
            v2 = rng.choice(vars_i64)
            lines.append(f"  {target} = helper({target}, {v2})")
        elif stmt_kind == "vec":
            lines += [
                "  var xs: [i64] = []",
                f"  xs.push({target})",
                f"  xs.push({rng.randint(1, 25)})",
                f"  {target} = xs[0] + xs[1] + xs.len()",
            ]
    if use_struct:
        lines += [
            f"  var bx = BoxVal {{ a: {vars_i64[0]}, b: {vars_i64[-1]} }}",
            "  bx.a = bx.a + 3",
            "  print(bx.sum())",
        ]
    if use_enum:
        lines += [
            f"  let k1 = Kind.One({vars_i64[0]})",
            f"  let k2 = Kind.Two({vars_i64[0]}, {vars_i64[-1]})",
            "  print(eval_kind(k1) + eval_kind(k2))",
        ]
    if use_opt:
        lines += [
            f"  let o1 = pick_opt({vars_i64[0]}) ?? -99",
            f"  let o2 = pick_opt({vars_i64[0]} + 1) ?? -77",
            "  print(o1 + o2)",
        ]
    for vn in vars_i64:
        lines.append(f"  print({vn})")
    lines.append("}")
    return "\n".join(lines) + "\n"

def test_one(stage2, src):
    with tempfile.TemporaryDirectory(prefix="sh_fz_", dir="/tmp") as td:
        p = os.path.join(td, "prog.pn")
        b = os.path.join(td, "prog.bin")
        pathlib.Path(p).write_text(src)
        try:
            rr = pranish_test_process.run([RUST_BIN, "run", p], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=35)
        except Exception as e:
            return ("RUST_FAIL", str(e)[:120])
        if rr.returncode != 0:
            return ("RUST_FAIL", rr.stderr[:200])
        ec = pranish_test_process.run([stage2, "--emit-arm64", p, b], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=30)
        if ec.returncode != 0:
            return ("SH_COMPILE_FAIL", (ec.stderr + " " + ec.stdout).strip()[:200])
        os.chmod(b, 0o755)
        sr = pranish_test_process.run([b], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=15)
        if sr.returncode != 0:
            return ("SH_CRASH", f"rc={sr.returncode} {sr.stderr[:120]}")
        if sr.stdout != rr.stdout:
            return ("MISMATCH", f"rust={rr.stdout.strip()!r} sh={sr.stdout.strip()!r}")
        return ("PASS", "")

def minimize(stage2, src, kind):
    lines = src.splitlines()
    changed = True
    while changed and len(lines) > 6:
        changed = False
        for i in range(len(lines) - 1, -1, -1):
            if lines[i].strip() in ("fn main() {", "}"):
                continue
            cand = "\n".join(lines[:i] + lines[i + 1:]) + "\n"
            k, _ = test_one(stage2, cand)
            if k == kind:
                lines = lines[:i] + lines[i + 1:]
                changed = True
                break
    return "\n".join(lines) + "\n"

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--count", type=int, default=200)
    ap.add_argument("--seed", type=int, default=20261231)
    ap.add_argument("--workers", type=int, default=4)
    args = ap.parse_args()
    t0 = time.time()
    stage2, sh_hash = ensure_stage2()
    FAIL_DIR.mkdir(parents=True, exist_ok=True)
    counts = {"PASS": 0, "RUST_FAIL": 0, "SH_COMPILE_FAIL": 0, "SH_CRASH": 0, "MISMATCH": 0}
    failures = []

    def worker(idx):
        s = args.seed + idx
        src = gen_program(s)
        k, d = test_one(stage2, src)
        return (s, k, d, src)

    with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as ex:
        for s, k, d, src in ex.map(worker, range(args.count)):
            counts[k] = counts.get(k, 0) + 1
            if k in ("SH_COMPILE_FAIL", "SH_CRASH", "MISMATCH") and len(failures) < 10:
                min_src = minimize(stage2, src, k)
                out_f = FAIL_DIR / f"fuzz_{k.lower()}_{s}.pn"
                out_f.write_text(min_src)
                failures.append({"seed": s, "kind": k, "detail": d[:140], "file": str(out_f)})

    out = {
        "selfhost_hash": sh_hash,
        "count": args.count,
        "elapsed_s": round(time.time() - t0, 1),
        "counts": counts,
        "failures": failures,
    }
    print(json.dumps(out, indent=2))

if __name__ == "__main__":
    main()
