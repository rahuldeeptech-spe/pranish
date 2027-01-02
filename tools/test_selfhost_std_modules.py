#!/usr/bin/env python3
import concurrent.futures
import os
import pathlib
import sys
import tempfile

import pranish_test_process
from selfhost_dogfood import ensure_stage2

STD = pathlib.Path(__file__).resolve().parent.parent / "compiler/std"


def main():
    stage2 = ensure_stage2()[0]
    modules = sorted(str(f.relative_to(STD))[:-3].replace("/", ".") for f in STD.rglob("*.pn") if "native" not in f.parts)
    env = {**os.environ, "TMPDIR": "/tmp"}
    with tempfile.TemporaryDirectory(prefix="pn_std_", dir="/tmp") as made:
        folder = pathlib.Path(made).resolve()

        def one(module):
            source = folder / (module.replace(".", "_") + "_use.pn")
            source.write_text(f"import std.{module}\n\nfn main() {{\n  print(1)\n}}\n")
            program = source.with_suffix("")
            built = pranish_test_process.run([stage2, "--std", str(STD), "--emit-arm64", str(source), str(program)], cwd=str(folder), env=env, capture_output=True, text=True, timeout=300)
            if built.returncode != 0:
                lines = (built.stdout + built.stderr).strip().splitlines()
                return f"std.{module}: not built: {lines[0].replace(str(folder) + '/', '')[:150] if lines else built.returncode}"
            ran = pranish_test_process.run([str(program)], cwd=str(folder), env=env, capture_output=True, text=True, timeout=60)
            if ran.returncode != 0 or ran.stdout != "1\n":
                return f"std.{module}: rc={ran.returncode} printed {ran.stdout[:60]!r}"
            return ""

        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            problems = [line for line in pool.map(one, modules) if line]
    for line in problems:
        print("FAIL", line)
    print(f"library modules: {len(modules)} imported, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
