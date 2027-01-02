#!/usr/bin/env python3
import os
import pathlib
import re
import sys
import tempfile

import pranish_test_process
from selfhost_dogfood import ensure_stage2

REPO = pathlib.Path(__file__).resolve().parent.parent
STD = REPO / "compiler/std"
RUST = REPO / "compiler/target/release/pranish"
ENV = {**os.environ, "TMPDIR": "/tmp"}


def toml(name, deps=()):
    text = f'[package]\nname = "{name}"\nversion = "1.0.0"\n'
    if deps:
        text += "\n[dependencies]\n" + "".join(f'{dep} = {{ path = "{path}" }}\n' for dep, path in deps)
    return text


def project():
    return {
        "app/pranish.toml": toml("app", [("money", "../money"), ("tax", "../tax")]),
        "app/main.pn": "import money\nimport money.coins\nimport tax\n\nfn main() {\n  let p = money.Price { paise: 250 }\n  print(money.show(p))\n  print(coins.count(250))\n  print(tax.with_tax(1000))\n  print(money.name(), tax.name())\n}\n",
        "money/pranish.toml": toml("money"),
        "money/lib.pn": 'pub struct Price { pub paise: i64 }\n\npub fn show(p: Price) -> str {\n  return "Rs ${p.paise}"\n}\n\npub fn name() -> str {\n  return "money"\n}\n',
        "money/coins.pn": "pub fn count(n: i64) -> i64 {\n  return n / 100\n}\n",
        "tax/pranish.toml": toml("tax", [("rate", "../rate")]),
        "tax/lib.pn": 'import rate\n\npub fn with_tax(n: i64) -> i64 {\n  return n + n * rate.percent() / 100\n}\n\npub fn name() -> str {\n  return "tax"\n}\n',
        "rate/pranish.toml": toml("rate"),
        "rate/lib.pn": "pub fn percent() -> i64 {\n  return 18\n}\n",
    }


def write(folder, files):
    for name, text in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


def run(command, folder):
    return pranish_test_process.run([str(part) for part in command], cwd=str(folder), env=ENV, capture_output=True, text=True, timeout=300)


def codes(result):
    return sorted(set(re.findall(r"E\d{4}", result.stdout + result.stderr)))


def rust(app):
    return run([RUST, "run", "main.pn"], app)


def own(stage2, app):
    program = app.parent / "out.bin"
    program.unlink(missing_ok=True)
    built = run([stage2, "--std", STD, "--emit-arm64", "main.pn", program], app)
    if built.returncode != 0:
        return built
    program.chmod(0o755)
    return run([program], app)


def change(name, text):
    def apply(folder):
        write(folder, {name: text})
    return apply


def main():
    stage2 = ensure_stage2()[0]
    problems = []
    cases = 0

    def same(label, before=None, after=None, locked=False, refused=None):
        nonlocal cases
        cases += 1
        with tempfile.TemporaryDirectory(prefix="pn_pkg_", dir="/tmp") as made:
            folder = pathlib.Path(made).resolve()
            write(folder, project())
            app = folder / "app"
            if before:
                before(folder)
            if locked:
                run([RUST, "lock", "main.pn"], app)
            if after:
                after(folder)
            want, got = rust(app), own(stage2, app)
            if refused is None:
                if want.returncode != 0 or got.returncode != 0 or want.stdout != got.stdout:
                    problems.append(f"{label}: rust {want.returncode} {want.stdout!r} self {got.returncode} {(got.stdout + got.stderr)[:300]!r}")
            elif want.returncode == 0 or got.returncode == 0 or refused not in codes(want) or refused not in codes(got):
                problems.append(f"{label}: expected {refused}, rust {want.returncode} {codes(want)} self {got.returncode} {codes(got)} {(got.stdout + got.stderr)[:200]!r}")

    same("use packages")
    same("with a lock file", locked=True)
    same("changed file", after=change("rate/lib.pn", "pub fn percent() -> i64 {\n  return 5\n}\n"), locked=True, refused="E0163")
    same("new file in a package", after=change("money/more.pn", "pub fn x() -> i64 {\n  return 1\n}\n"), locked=True, refused="E0163")
    same("broken lock file", after=change("app/pranish.lock", "nonsense\n"), locked=True, refused="E0163")
    same("wrong name", before=change("rate/pranish.toml", toml("other")), refused="E0161")
    same("circle", before=change("rate/pranish.toml", toml("rate", [("tax", "../tax")])), refused="E0162")
    same("missing folder", before=change("tax/pranish.toml", toml("tax", [("rate", "../nowhere")])), refused="E0161")
    same("download address", before=change("tax/pranish.toml", toml("tax", [("rate", "https://example.com/rate")])), refused="E0161")
    same("not a listed dependency", before=change("app/main.pn", "import rate\n\nfn main() {\n  print(rate.percent())\n}\n"), refused="E0109")

    cases += 1
    with tempfile.TemporaryDirectory(prefix="pn_pkg_", dir="/tmp") as made:
        folder = pathlib.Path(made).resolve()
        write(folder, project())
        app = folder / "app"
        lock = app / "pranish.lock"
        run([RUST, "lock", "main.pn"], app)
        want = lock.read_text()
        lock.unlink()
        made_lock = run([stage2, "--std", STD, "lock", "main.pn"], app)
        got = lock.read_text() if lock.exists() else ""
        if made_lock.returncode != 0 or got != want:
            problems.append(f"lock files differ: rc={made_lock.returncode} {(made_lock.stdout + made_lock.stderr)[:200]!r}\nrust:\n{want}\nself:\n{got}")

    for line in problems:
        print("FAIL", line)
    print(f"packages: {cases} cases, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
