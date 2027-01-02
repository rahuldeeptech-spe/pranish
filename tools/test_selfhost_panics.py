import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import pranish_test_process
from selfhost_dogfood import ENV, ensure_stage2


def run_one(stage2, source):
    want = source.with_suffix(".err").read_text().strip()
    with tempfile.TemporaryDirectory(prefix="sh_panic_", dir="/tmp") as folder:
        program = os.path.join(folder, "prog")
        try:
            built = pranish_test_process.run([stage2, "--emit-arm64", str(source), program], cwd="/tmp", env=ENV, capture_output=True, text=True, errors="replace", timeout=60)
            if built.returncode != 0:
                return "does not build: " + (built.stderr or built.stdout).strip()[:90]
            os.chmod(program, 0o755)
            done = pranish_test_process.run([program], cwd=folder, env=ENV, capture_output=True, text=True, errors="replace", timeout=30)
        except subprocess.TimeoutExpired:
            return "timed out"
    if done.returncode != 101:
        return "exit code %d, wanted 101" % done.returncode
    if want not in done.stderr:
        return "message is missing: " + want[:70]
    return ""


def main(names=()):
    stage2, _ = ensure_stage2()
    sources = sorted((ROOT / "compiler/tests/panic").glob("*.pn"))
    if names:
        sources = [x for x in sources if x.stem in names]
        if len(sources) != len(names):
            print("a named panic program is missing")
            return 1
    bad = 0
    for source in sources:
        problem = run_one(stage2, source)
        if problem:
            bad += 1
        print("%-4s %-24s %s" % ("FAIL" if problem else "ok", source.stem, problem))
    print("%d of %d panic programs behave like the Rust compiler" % (len(sources) - bad, len(sources)))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
