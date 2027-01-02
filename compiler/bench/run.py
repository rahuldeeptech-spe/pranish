"""Compare Pranish with plain C. Usage: python3 bench/run.py (after cargo build --release)"""

import subprocess, sys, tempfile, time
from pathlib import Path

here = Path(__file__).parent
pranish = here.parent / "target/release/pranish"
with tempfile.TemporaryDirectory() as t:
    for src in sorted(here.glob("*.pn")):
        p, c = f"{t}/{src.stem}_pn", f"{t}/{src.stem}_c"
        subprocess.run([pranish, "build", src, "--release", "-o", p], check=True, capture_output=True)
        subprocess.run(["gcc", "-O3", src.with_suffix(".c"), "-o", c], check=True)
        best, out = {p: 9e9, c: 9e9}, {}
        for _ in range(7):
            for exe in (p, c):
                s = time.perf_counter()
                out[exe] = subprocess.run([exe], check=True, capture_output=True, text=True).stdout
                best[exe] = min(best[exe], time.perf_counter() - s)
        if out[p] != out[c]:
            sys.exit(f"{src.stem}: different output: {out[p]!r} and {out[c]!r}")
        print(f"{src.stem:10} Pranish {best[p]:.3f} s   C {best[c]:.3f} s   {best[p] / best[c]:.2f}x   same output")
