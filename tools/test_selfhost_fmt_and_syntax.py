import os
import shutil
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PRANISH = ROOT / "compiler" / "target" / "release" / "pranish"
SELFHOST = ROOT / "selfhost"


def run(args, env):
    return pranish_test_process.run(
        [str(PRANISH), *[str(a) for a in args]],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
    )


def show_failure(label, done):
    print(f"FAIL {label}", file=sys.stderr)
    if done.stdout:
        print(done.stdout.rstrip(), file=sys.stderr)
    if done.stderr:
        print(done.stderr.rstrip(), file=sys.stderr)


def main():
    if not PRANISH.exists():
        print(f"FAIL missing binary: {PRANISH}", file=sys.stderr)
        return 1
    failures = 0
    with tempfile.TemporaryDirectory(prefix="pranish_fmt_syntax_") as raw:
        temp = Path(raw)
        home = temp / "home"
        home.mkdir()
        env = os.environ.copy()
        env["PRANISH_HOME"] = str(home)
        env["PRANISH_LANG"] = "en"
        source_files = sorted(SELFHOST.glob("*.pn"))
        if len(source_files) != 12:
            print(f"FAIL expected 12 selfhost/*.pn files, found {len(source_files)}", file=sys.stderr)
            return 1
        copied = temp / "selfhost"
        shutil.copytree(SELFHOST, copied)
        for source in source_files:
            name = source.name
            target = copied / name
            before = run(["dump-ast", source], env)
            if before.returncode != 0:
                show_failure(f"fmt {name}: original dump-ast", before)
                failures += 1
                continue
            first = run(["fmt", target], env)
            if first.returncode != 0:
                show_failure(f"fmt {name}: first format", first)
                failures += 1
                continue
            formatted_once = target.read_text()
            second = run(["fmt", target], env)
            if second.returncode != 0:
                show_failure(f"fmt {name}: second format", second)
                failures += 1
                continue
            formatted_twice = target.read_text()
            if formatted_once != formatted_twice:
                print(f"FAIL fmt {name}: fmt(fmt(x)) differs from fmt(x)", file=sys.stderr)
                failures += 1
                continue
            check = run(["fmt", "--check", target], env)
            if check.returncode != 0:
                show_failure(f"fmt {name}: --check after format", check)
                failures += 1
                continue
            after = run(["dump-ast", target], env)
            if after.returncode != 0:
                show_failure(f"fmt {name}: formatted dump-ast", after)
                failures += 1
                continue
            if after.stdout != before.stdout:
                print(f"FAIL fmt {name}: parsed AST changed after formatting", file=sys.stderr)
                failures += 1
                continue
            print(f"ok   fmt {name}")
        checked = sorted((ROOT / "examples").glob("native_*.pn")) + [SELFHOST / "ir.pn"]
        if not any((ROOT / "examples").glob("native_*.pn")):
            print("FAIL no examples/native_*.pn files found", file=sys.stderr)
            failures += 1
        for source in checked:
            done = run(["check", source], env)
            if done.returncode != 0:
                show_failure(f"check {source.relative_to(ROOT)}", done)
                failures += 1
                continue
            print(f"ok   check {source.relative_to(ROOT)}")
    if failures:
        print(f"{failures} failure(s)", file=sys.stderr)
        return 1
    print("all selfhost fmt and syntax checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
