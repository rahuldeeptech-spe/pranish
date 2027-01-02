import concurrent.futures
import hashlib
import json
import os
import pathlib
import re
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
import time
from collections import Counter
from datetime import datetime, timezone

REPO = pathlib.Path(__file__).resolve().parents[1]
RUST_BIN = str(REPO / "compiler/target/release/pranish")
CACHE_ROOT = pathlib.Path("/tmp/sh_dogfood_cache")
TREND_FILE = REPO / "docs/SELFHOST_PARITY_TREND.jsonl"
PARITY_MD = REPO / "docs/SELFHOST_PARITY.md"
ENV = {**os.environ, "TMPDIR": "/tmp"}
CODE_RE = re.compile(r"\b([A-Z][0-9]{4})\b")

def selfhost_hash():
    h = hashlib.sha256()
    for p in sorted((REPO / "selfhost").glob("*.pn")):
        h.update(p.name.encode())
        h.update(p.read_bytes())
    return h.hexdigest()[:16]

def ensure_stage2():
    sh_hash = selfhost_hash()
    cdir = CACHE_ROOT / sh_hash
    stage2 = cdir / "stage2"
    if stage2.exists() and os.access(stage2, os.X_OK):
        return str(stage2), sh_hash
    cdir.mkdir(parents=True, exist_ok=True)
    stage0 = cdir / "stage0"
    stage1 = cdir / "stage1"
    main_pn = str(REPO / "selfhost/main.pn")
    if not (stage0.exists() and os.access(stage0, os.X_OK)):
        r0 = pranish_test_process.run([RUST_BIN, "build", main_pn, "-o", str(stage0)], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=300)
        if r0.returncode != 0:
            raise RuntimeError("stage0 build failed: " + (r0.stderr or r0.stdout)[:400])
    r1 = pranish_test_process.run([str(stage0), "--emit-arm64", main_pn, str(stage1)], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=120)
    if r1.returncode != 0:
        raise RuntimeError("stage1 emit failed: " + (r1.stderr or r1.stdout)[:400])
    os.chmod(stage1, 0o755)
    r2 = pranish_test_process.run([str(stage1), "--emit-arm64", main_pn, str(stage2)], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=120)
    if r2.returncode != 0:
        raise RuntimeError("stage2 emit failed: " + (r2.stderr or r2.stdout)[:400])
    os.chmod(stage2, 0o755)
    return str(stage2), sh_hash

def classify_err(msg):
    low = msg.lower()
    if "import" in low or "module" in low or "std." in low:
        return "import_or_std"
    if "generic" in low or "type param" in low or "E0123" in msg or "E0132" in msg:
        return "generics_or_bounds"
    if "interface" in low or "impl" in low:
        return "interfaces_or_impl"
    if "closure" in low or "lambda" in low or "fn(" in low:
        return "closures_or_fn_val"
    if "spawn" in low or "channel" in low or "scope" in low or "mutex" in low or "atomic" in low:
        return "concurrency"
    if "arena" in low or "defer" in low:
        return "arena_or_defer"
    if "extern" in low or "ffi" in low:
        return "extern_ffi"
    if "P0" in msg or "L0" in msg or "expected" in low or "unexpected" in low:
        return "parse_or_lex"
    if "E0" in msg:
        return "typecheck_error"
    if "ir" in low or "lower" in low or "unsupported" in low:
        return "ir_or_codegen"
    return "other_compile_error"

def run_oracle_and_selfhost(stage2, pn_path, use_out_file=True):
    pn = pathlib.Path(pn_path)
    out_file = pn.with_suffix(".out")
    if use_out_file and out_file.exists():
        expected_out = out_file.read_text(errors="ignore")
        oracle_ok = True
    else:
        try:
            with tempfile.TemporaryDirectory(prefix="sh_or_", dir="/tmp") as od:
                ro = pranish_test_process.run([RUST_BIN, "run", str(pn)], cwd=od, env=ENV, capture_output=True, text=True, timeout=20)
            oracle_ok = ro.returncode == 0
            expected_out = ro.stdout
        except Exception as e:
            return {"file": pn.name, "status": "ORACLE_SKIP", "bucket": "oracle_skip", "detail": str(e)[-120:]}
    if not oracle_ok:
        return {"file": pn.name, "status": "ORACLE_SKIP", "bucket": "oracle_skip", "detail": "rust oracle rc!=0"}

    with tempfile.TemporaryDirectory(prefix="sh_df_", dir="/tmp") as td:
        bin_path = os.path.join(td, "prog")
        try:
            ec = pranish_test_process.run([stage2, "--emit-arm64", str(pn), bin_path], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=15)
        except subprocess.TimeoutExpired:
            return {"file": pn.name, "status": "FAIL", "bucket": "compile_timeout", "detail": "stage2 emit timeout"}
        if ec.returncode != 0:
            msg = (ec.stderr + "\n" + ec.stdout).strip()
            first = msg.splitlines()[0][:160] if msg else f"rc={ec.returncode}"
            return {"file": pn.name, "status": "FAIL", "bucket": classify_err(msg), "detail": first}
        os.chmod(bin_path, 0o755)
        try:
            rr = pranish_test_process.run([bin_path], cwd=td, env=ENV, capture_output=True, text=True, timeout=10)
        except subprocess.TimeoutExpired:
            return {"file": pn.name, "status": "FAIL", "bucket": "runtime_timeout", "detail": "native run timeout"}
        if rr.returncode != 0:
            return {"file": pn.name, "status": "FAIL", "bucket": "runtime_crash", "detail": f"rc={rr.returncode} {(rr.stderr or rr.stdout).strip()[:120]}"}
        if rr.stdout.strip() == expected_out.strip():
            return {"file": pn.name, "status": "PASS", "bucket": "pass", "detail": ""}
        return {
            "file": pn.name,
            "status": "FAIL",
            "bucket": "output_mismatch",
            "detail": f"got={rr.stdout.strip()[:60]!r} exp={expected_out.strip()[:60]!r}",
        }

def check_fail_parity(stage2, pn_path):
    pn = pathlib.Path(pn_path)
    err_file = pn.with_suffix(".err")
    expected_codes = []
    if err_file.exists():
        expected_codes = CODE_RE.findall(err_file.read_text(errors="ignore"))
    if not expected_codes:
        try:
            rc = pranish_test_process.run([RUST_BIN, "check", str(pn)], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=15)
            expected_codes = CODE_RE.findall(rc.stderr + " " + rc.stdout)
        except Exception:
            expected_codes = []
    try:
        sc = pranish_test_process.run([stage2, "--check", str(pn)], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=15)
    except subprocess.TimeoutExpired:
        return {"file": pn.name, "expected": expected_codes, "got": [], "rejected": False, "exact": False, "detail": "timeout"}
    got_codes = CODE_RE.findall(sc.stderr + " " + sc.stdout)
    rejected = sc.returncode != 0
    exact = rejected and bool(expected_codes) and any(c in got_codes for c in expected_codes)
    return {
        "file": pn.name,
        "expected": expected_codes,
        "got": got_codes,
        "rejected": rejected,
        "exact": exact,
        "detail": (sc.stderr + " " + sc.stdout).strip().splitlines()[0][:120] if (sc.stderr or sc.stdout).strip() else f"rc={sc.returncode}",
    }

def check_stdlib_test(stage2, pn_path):
    pn = pathlib.Path(pn_path)
    try:
        sc = pranish_test_process.run([stage2, "--check", str(pn)], cwd="/tmp", env=ENV, capture_output=True, text=True, timeout=15)
        ok = sc.returncode == 0
        detail = "" if ok else ((sc.stderr + " " + sc.stdout).strip().splitlines()[0][:140] if (sc.stderr or sc.stdout).strip() else f"rc={sc.returncode}")
        return {"file": pn.name, "status": "PASS" if ok else "FAIL", "detail": detail}
    except subprocess.TimeoutExpired:
        return {"file": pn.name, "status": "FAIL", "detail": "timeout"}

def git_head():
    r = pranish_test_process.run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"], capture_output=True, text=True)
    return r.stdout.strip() or "unknown"

def write_parity_md(summary, run_res, ex_res, fail_res, std_res, trend_rows):
    run_pass = summary["run_pass"]
    run_tot = summary["run_total"]
    run_pct = summary["run_pct"]
    ex_pass = summary["examples_pass"]
    ex_tot = summary["examples_total"]
    ex_pct = summary["examples_pct"]
    fail_rej = summary["fail_rejected"]
    fail_exact = summary["fail_exact"]
    fail_tot = summary["fail_total"]
    fail_exact_pct = summary["fail_exact_pct"]
    fail_rej_pct = summary["fail_rejected_pct"]
    std_pass = summary["stdlib_check_pass"]
    std_tot = summary["stdlib_check_total"]

    buckets = Counter(r["bucket"] for r in run_res if r["status"] == "FAIL")
    ex_buckets = Counter(r["bucket"] for r in ex_res if r["status"] == "FAIL")

    def feat_status(names, exact_list=None):
        subset = [r for r in run_res if any(k in r["file"] for k in names)]
        if not subset:
            return "Not yet measured"
        p = sum(1 for r in subset if r["status"] == "PASS")
        return f"{p}/{len(subset)} pass"

    lines = [
        "# Self-Hosted Compiler Full-Language Parity Matrix",
        "",
        f"Updated: {summary['ts']} | Commit: `{summary['commit']}` | Selfhost hash: `{summary['selfhost_hash']}`",
        "",
        "## Current Scorecard",
        "",
        "| Suite | Passed / Total | Pass % | Notes |",
        "|---|---:|---:|---|",
        f"| `compiler/tests/run/*.pn` (native parity vs Rust) | {run_pass}/{run_tot} | **{run_pct:.1f}%** | Stage2 ARM64 Mach-O vs Rust oracle |",
        f"| `examples/*.pn` (native parity vs Rust) | {ex_pass}/{ex_tot} | **{ex_pct:.1f}%** | Stage2 ARM64 Mach-O vs Rust oracle |",
        f"| `compiler/tests/fail/*.pn` (exact error code) | {fail_exact}/{fail_tot} | **{fail_exact_pct:.1f}%** | Rejected: {fail_rej}/{fail_tot} ({fail_rej_pct:.1f}%) |",
        f"| `tools/test_stdlib_*.pn` (selfhost `--check`) | {std_pass}/{std_tot} | **{(100.0*std_pass/std_tot if std_tot else 0.0):.1f}%** | Stdlib test files typecheck |",
        "",
        "## Pass % Trend",
        "",
        "| Time (UTC) | Commit | Run Parity | Examples Parity | Fail Exact Code | Fail Reject |",
        "|---|---|---:|---:|---:|---:|",
    ]
    for row in trend_rows[-15:]:
        lines.append(
            f"| {row['ts']} | `{row['commit']}` | {row['run_pass']}/{row['run_total']} ({row['run_pct']:.1f}%) | "
            f"{row['examples_pass']}/{row['examples_total']} ({row['examples_pct']:.1f}%) | "
            f"{row['fail_exact']}/{row['fail_total']} ({row['fail_exact_pct']:.1f}%) | "
            f"{row['fail_rejected']}/{row['fail_total']} ({row['fail_rejected_pct']:.1f}%) |"
        )

    lines += [
        "",
        "## Feature-by-Feature Gap Matrix (Rust Compiler vs Selfhost Compiler)",
        "",
        "| Feature Area | Selfhost Status | Empirical Run Suite Signal | Key Gaps to Close |",
        "|---|---|---|---|",
        f"| Core control flow, arithmetic, bitwise, structs, methods | Working | {feat_status(['arith', 'struct', 'method', 'bit', 'loop', 'while', 'for'])} | Edge cases in div/mod, mutating methods, tuple returns |",
        f"| Generics & type bounds | Partial (functions and structs monomorphized) | {feat_status(['generic', 'poly', 'bound'])} | Generic enum payloads, methods with their own type parameters, generic functions used as values |",
        f"| Interfaces & `impl Interface for Type` | Partial (parser/check) | {feat_status(['iface', 'interface', 'trait', 'impl'])} | Interface method dispatch and default impls in IR/codegen |",
        f"| Closures & function values | Working (core) | {feat_status(['closure', 'lambda', 'hof', 'fn_val', 'func'])} | Generic functions used as values; std helpers that take functions are not verified |",
        f"| `Option<T>`, `?`, `catch`, `fails` | Partial | {feat_status(['opt', 'option', 'fail', 'catch', 'err', 'result'])} | Full `Result`/`fails` propagation (`?`), `catch` bindings, generic Option<T> |",
        f"| `match` forms (literals, ranges, guards, nested, enums) | Partial | {feat_status(['match', 'enum', 'pattern'])} | Exhaustiveness checks, nested destructuring, range/or patterns |",
        f"| Maps, Lists, Tuples, Collections | Partial | {feat_status(['map', 'list', 'vec', 'tuple', 'set', 'slice'])} | Map iteration, nested generic collections, tuple destructuring |",
        f"| String interpolation & formatting | Partial | {feat_status(['str', 'interp', 'fmt', 'text'])} | `f32` values, `None` inside `[i64?]`, `[f64?]` and `[bool?]` |",
        f"| Concurrency (`scope`, `spawn`, `Channel`, `Mutex`, `Atomic`) | Working on arm64 macOS | {feat_status(['spawn', 'scope', 'chan', 'mutex', 'atomic', 'task', 'race'])} | x86_64, pe64 and wasm refuse; `Shared` and socket/web tasks are not lowered; send/sync checks |",
        f"| `arena` & `defer` | Working (`defer` is selfhost only) | {feat_status(['arena', 'defer'])} | Arenas on `pe64`, freeing item values; Rust compiler refuses `defer` (E0900) |",
        f"| Imports & `std.*` library | Partial | {feat_status(['import', 'std', 'mod', 'pkg'])} | `std.sys` sockets, database, GPU, SIMD and event loop; unsigned and narrow integer semantics used by std code |",
        f"| `extern` / FFI / C interop | Gap | {feat_status(['extern', 'ffi', 'c_', 'libc'])} | Dynamic symbol linking (dlsym/Mach-O stubs) and C ABI marshalling |",
        f"| en / hi / sa keywords (mirroring `words.rs`) | Working | {feat_status(['hindi', 'sanskrit', 'hi_', 'sa_', 'devanagari', 'lang'])} | Mirror exact `compiler/src/words.rs` table + Devanagari digit/id edge cases |",
        f"| Error parity (`compiler/tests/fail/*.pn`) | {fail_exact}/{fail_tot} exact | {fail_rej}/{fail_tot} rejected | Missing E03xx borrow/move checks, E015x arena/task checks, E01xx type checks |",
        "",
        "## Failure Breakdown: `compiler/tests/run/*.pn`",
        "",
        "| Failure Bucket | Count |",
        "|---|---:|",
    ]
    for b, c in buckets.most_common():
        lines.append(f"| `{b}` | {c} |")

    lines += [
        "",
        "### Sample Failures in `compiler/tests/run/*.pn` (first 30)",
        "",
        "| File | Bucket | Detail |",
        "|---|---|---|",
    ]
    for r in [x for x in run_res if x["status"] == "FAIL"][:30]:
        det = r["detail"].replace("|", "/").replace("\n", " ")
        lines.append(f"| `{r['file']}` | `{r['bucket']}` | {det} |")

    lines += [
        "",
        "## Failure Breakdown: `examples/*.pn`",
        "",
        "| Failure Bucket | Count |",
        "|---|---:|",
    ]
    for b, c in ex_buckets.most_common():
        lines.append(f"| `{b}` | {c} |")

    lines += [
        "",
        "### Sample Failures in `examples/*.pn` (first 25)",
        "",
        "| File | Bucket | Detail |",
        "|---|---|---|",
    ]
    for r in [x for x in ex_res if x["status"] == "FAIL"][:25]:
        det = r["detail"].replace("|", "/").replace("\n", " ")
        lines.append(f"| `{r['file']}` | `{r['bucket']}` | {det} |")

    missing_codes = Counter()
    for r in fail_res:
        if not r["exact"]:
            for c in r["expected"]:
                missing_codes[c] += 1
    lines += [
        "",
        "## Error Parity: Top Missing Error Codes in `compiler/tests/fail/*.pn`",
        "",
        "| Expected Error Code | Miss Count |",
        "|---|---:|",
    ]
    for c, n in missing_codes.most_common(20):
        lines.append(f"| `{c}` | {n} |")

    PARITY_MD.write_text("\n".join(lines) + "\n")

def main():
    t0 = time.time()
    stage2, sh_hash = ensure_stage2()
    run_files = sorted((REPO / "compiler/tests/run").glob("*.pn"))
    ex_files = sorted((REPO / "examples").glob("*.pn"))
    fail_files = sorted((REPO / "compiler/tests/fail").glob("*.pn"))
    std_files = sorted((REPO / "tools").glob("test_stdlib_*.pn"))

    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as ex:
        run_res = list(ex.map(lambda p: run_oracle_and_selfhost(stage2, p, True), run_files))
        ex_res = list(ex.map(lambda p: run_oracle_and_selfhost(stage2, p, False), ex_files))
        fail_res = list(ex.map(lambda p: check_fail_parity(stage2, p), fail_files))
        std_res = list(ex.map(lambda p: check_stdlib_test(stage2, p), std_files))

    run_valid = [r for r in run_res if r["status"] != "ORACLE_SKIP"]
    ex_valid = [r for r in ex_res if r["status"] != "ORACLE_SKIP"]
    run_pass = sum(1 for r in run_valid if r["status"] == "PASS")
    ex_pass = sum(1 for r in ex_valid if r["status"] == "PASS")
    fail_rej = sum(1 for r in fail_res if r["rejected"])
    fail_exact = sum(1 for r in fail_res if r["exact"])
    std_pass = sum(1 for r in std_res if r["status"] == "PASS")

    summary = {
        "ts": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "commit": git_head(),
        "selfhost_hash": sh_hash,
        "elapsed_s": round(time.time() - t0, 1),
        "run_pass": run_pass,
        "run_total": len(run_valid),
        "run_pct": round(100.0 * run_pass / len(run_valid), 1) if run_valid else 0.0,
        "examples_pass": ex_pass,
        "examples_total": len(ex_valid),
        "examples_pct": round(100.0 * ex_pass / len(ex_valid), 1) if ex_valid else 0.0,
        "fail_rejected": fail_rej,
        "fail_exact": fail_exact,
        "fail_total": len(fail_res),
        "fail_rejected_pct": round(100.0 * fail_rej / len(fail_res), 1) if fail_res else 0.0,
        "fail_exact_pct": round(100.0 * fail_exact / len(fail_res), 1) if fail_res else 0.0,
        "stdlib_check_pass": std_pass,
        "stdlib_check_total": len(std_res),
    }

    trend_rows = []
    if TREND_FILE.exists():
        for line in TREND_FILE.read_text().splitlines():
            if line.strip():
                try:
                    trend_rows.append(json.loads(line))
                except Exception:
                    pass
    trend_rows.append(summary)
    with open(TREND_FILE, "a") as f:
        f.write(json.dumps(summary) + "\n")

    write_parity_md(summary, run_valid, ex_valid, fail_res, std_res, trend_rows)
    print(json.dumps(summary, indent=2))
    print("RUN_FAIL_BUCKETS:", dict(Counter(r["bucket"] for r in run_valid if r["status"] == "FAIL").most_common()))
    print("EX_FAIL_BUCKETS:", dict(Counter(r["bucket"] for r in ex_valid if r["status"] == "FAIL").most_common()))

if __name__ == "__main__":
    main()
