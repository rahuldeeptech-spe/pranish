import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def run_cmd(cmd):
    return pranish_test_process.run(cmd, capture_output=True, text=True)


def main():
    rust_bin = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "compiler" / "target" / "release" / "pranish"
    selfhost_bin = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "selfhost" / "pranish_m1"
    if not rust_bin.is_file():
        print(f"missing rust binary: {rust_bin}", file=sys.stderr)
        sys.exit(2)
    if not selfhost_bin.is_file():
        print(f"missing selfhost binary: {selfhost_bin}", file=sys.stderr)
        sys.exit(2)

    pn_files = sorted(
        p for p in ROOT.rglob("*.pn")
        if ".venv" not in p.parts and "target" not in p.parts and ".git" not in p.parts
    )
    valid_total = 0
    valid_pass = 0
    fail_files = 0
    fail_both_err = 0
    mismatches = []

    for p in pn_files:
        rel = p.relative_to(ROOT)
        r = run_cmd([str(rust_bin), "dump-ast", str(p)])
        s = run_cmd([str(selfhost_bin), "--dump-ast", str(p)])
        if r.returncode != 0:
            fail_files += 1
            if s.returncode != 0:
                fail_both_err += 1
            continue
        valid_total += 1
        if s.returncode == 0 and r.stdout == s.stdout:
            valid_pass += 1
        else:
            mismatches.append((str(rel), s.returncode, r.stdout, s.stdout, s.stderr))

    print(f"M1 parity: {valid_pass}/{valid_total} valid .pn files match identically")
    print(f"Syntax-error .pn files: {fail_both_err}/{fail_files} also rejected by selfhost")
    for rel, sc, ro, so, se in mismatches[:20]:
        print(f"MISMATCH {rel} (selfhost rc={sc})")
        if se.strip():
            print("  stderr:", se.strip().splitlines()[0][:180])
        r_lines = ro.splitlines()
        s_lines = so.splitlines()
        for idx in range(max(len(r_lines), len(s_lines))):
            rl = r_lines[idx] if idx < len(r_lines) else "<EOF>"
            sl = s_lines[idx] if idx < len(s_lines) else "<EOF>"
            if rl != sl:
                print(f"  line {idx+1} rust:     {rl[:160]}")
                print(f"  line {idx+1} selfhost: {sl[:160]}")
                break
    sys.exit(0 if valid_pass == valid_total else 1)


if __name__ == "__main__":
    main()
