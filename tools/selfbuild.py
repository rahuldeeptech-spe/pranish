#!/usr/bin/env python3
import argparse
import os
import pathlib
import shutil
import sys
import tempfile

import pranish_test_process

REPO = pathlib.Path(__file__).resolve().parent.parent
MAIN = REPO / "selfhost/main.pn"
RUST = REPO / "compiler/target/release/pranish"
FRONT = '#!/bin/sh\nhere=$(cd "$(dirname "$0")/.." && pwd)\nexec "$here/bin/pranish-self-core" --std "${PRANISH_STD:-$here/std}" "$@"\n'
HELLO = 'fn main() {\n  print("ok ${6 * 7}")\n}\n'


def run(command, folder):
    env = {**os.environ, "TMPDIR": "/tmp"}
    result = pranish_test_process.run([str(part) for part in command], cwd=str(folder), env=env, capture_output=True, text=True, timeout=600)
    if result.returncode != 0:
        sys.exit(f"{command[0]} failed with {result.returncode}\n{(result.stdout + result.stderr)[-2000:]}")
    return result.stdout


def built_by(compiler, folder, name):
    out = folder / name
    run([compiler, "--emit-arm64", MAIN, out], folder)
    out.chmod(0o755)
    return out


def from_itself(seed, folder):
    first = built_by(seed, folder, "first")
    second = built_by(first, folder, "second")
    if first.read_bytes() == second.read_bytes():
        return second
    third = built_by(second, folder, "third")
    if second.read_bytes() != third.read_bytes():
        sys.exit("the compiler does not rebuild itself to the same bytes, nothing was installed\nकंपाइलर खुद को एक जैसा दोबारा नहीं बना पाया, कुछ भी install नहीं हुआ")
    return third


def main():
    options = argparse.ArgumentParser()
    options.add_argument("--seed")
    options.add_argument("--prefix", default=str(pathlib.Path.home() / ".pranish"))
    chosen = options.parse_args()
    prefix = pathlib.Path(chosen.prefix).expanduser().resolve()
    installed = prefix / "bin/pranish-self-core"
    with tempfile.TemporaryDirectory(prefix="pn_selfbuild_", dir="/tmp") as made:
        folder = pathlib.Path(made).resolve()
        if chosen.seed:
            seed = pathlib.Path(chosen.seed).resolve()
        elif installed.exists():
            seed = installed
        else:
            seed = folder / "seed"
            run([RUST, "build", MAIN, "-o", seed], folder)
        final = from_itself(seed, folder)
        hello = folder / "hello.pn"
        hello.write_text(HELLO)
        program = folder / "hello"
        run([final, "--emit-arm64", hello, program], folder)
        program.chmod(0o755)
        if run([program], folder) != "ok 42\n":
            sys.exit("the new compiler builds a wrong program, nothing was installed\nनया कंपाइलर गलत प्रोग्राम बनाता है, कुछ भी install नहीं हुआ")
        installed.parent.mkdir(parents=True, exist_ok=True)
        if installed.exists():
            shutil.copy2(installed, installed.with_name("pranish-self-core.prev"))
        staged = installed.with_name("pranish-self-core.new")
        shutil.copy2(final, staged)
        staged.replace(installed)
        library = prefix / "std"
        fresh = prefix / "std.new"
        old = prefix / "std.prev"
        shutil.rmtree(fresh, ignore_errors=True)
        shutil.copytree(REPO / "compiler/std", fresh)
        if library.exists():
            shutil.rmtree(old, ignore_errors=True)
            library.replace(old)
        fresh.replace(library)
    front = prefix / "bin/pranish-self"
    front.write_text(FRONT)
    front.chmod(0o755)
    print(f"installed {front}\ninstall हो गया: {front}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
