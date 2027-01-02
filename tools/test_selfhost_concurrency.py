import os
import sys
import tempfile

__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRANISH = os.path.join(ROOT, "compiler", "target", "release", "pranish")
SELFHOST = os.path.join(ROOT, "selfhost", "main.pn")
RUN = os.path.join(ROOT, "compiler", "tests", "run")
CASES = ["tasks", "task_errors", "cancel", "concurrency_parity"]
REPEATS = 20
PANIC = """fn main() {
  let m = Mutex.new(0)
  m.with(fn(mut a) => {
    m.set(a)
  })
}
"""


def run(cmd):
    return pranish_test_process.run(cmd, cwd="/tmp", env={**os.environ, "TMPDIR": "/tmp", "CI": "1", "PRANISH_NO_BROWSER": "1"}, capture_output=True, text=True, timeout=300)


def main():
    if sys.platform != "darwin" or os.uname().machine != "arm64":
        print("skip: needs arm64 macOS")
        return 0
    bad = []
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        stage = os.path.join(tmp, "selfhost")
        built = run([PRANISH, "build", SELFHOST, "-o", stage])
        if built.returncode != 0:
            print(built.stdout + built.stderr)
            return 1
        for name in CASES:
            out = os.path.join(tmp, name)
            emitted = run([stage, "--emit-arm64", os.path.join(RUN, name + ".pn"), out])
            if emitted.returncode != 0:
                bad.append(name + ": " + emitted.stderr[:300])
                continue
            os.chmod(out, 0o755)
            with open(os.path.join(RUN, name + ".out"), encoding="utf-8") as f:
                want = f.read()
            for _ in range(REPEATS):
                got = run([out])
                if got.returncode != 0 or got.stdout != want:
                    bad.append(f"{name}: rc={got.returncode} {got.stdout[:300]!r}")
                    break
        source = os.path.join(tmp, "twice.pn")
        with open(source, "w", encoding="utf-8") as f:
            f.write(PANIC)
        out = os.path.join(tmp, "twice")
        if run([stage, "--emit-arm64", source, out]).returncode != 0:
            bad.append("twice: emit failed")
        else:
            os.chmod(out, 0o755)
            got = run([out])
            if got.returncode != 101 or "already holds this `Mutex`" not in got.stderr:
                bad.append(f"twice: rc={got.returncode} {got.stderr[:300]!r}")
        for flag in ["--emit-x86_64", "--emit-pe64", "--emit-wasm"]:
            got = run([stage, flag, os.path.join(RUN, "tasks.pn"), os.path.join(tmp, "other")])
            if got.returncode != 1 or "arm64 macOS" not in got.stdout + got.stderr:
                bad.append(f"{flag}: rc={got.returncode}")
    for line in bad:
        print("FAIL", line)
    print("concurrency: ok" if not bad else f"concurrency: {len(bad)} failed")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
