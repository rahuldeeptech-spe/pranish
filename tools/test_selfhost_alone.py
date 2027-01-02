#!/usr/bin/env python3
import os
import pathlib
import shutil
import sys
import tempfile

import pranish_test_process
from selfhost_dogfood import ensure_stage2

REPO = pathlib.Path(__file__).resolve().parent.parent

ALGO = """import std.algo

fn main() {
  var xs = [3, 1, 2]
  print(algo.sort_by(xs, fn(a: i64) -> i64 { return a }))
}
"""

SHADOW = """import std.path

fn starts(path: str) -> bool { return path.starts_with("a") }

fn joined() -> str { return path.join(["a", "b"]) }

fn main() {
  let path = "abc"
  print(path.starts_with("a"))
  print(starts("xyz"))
  print(joined())
}
"""

MODULES = """import std.chart
import std.filetype
import std.zip
import std.office.docx
import std.office.pptx
import std.office.xlsx

fn main() {
  let bytes: [u8] = [97, 98, 99]
  print(zip.crc32(bytes))
  let head: [u8] = [80, 75, 3, 4]
  print(filetype.is_image(filetype.detect(head)))
  let svg = chart.bar_svg(["a", "b"], [1.0, 2.0], chart.default_config("t"))
  print(svg.byte_len())
  var d = docx.new("T")
  docx.add_paragraph(mut d, "hello")
  print(docx.to_bytes(d).len())
  var p = pptx.new("T")
  pptx.add_slide(mut p, "one", ["x"])
  print(pptx.to_bytes(p).len())
  var w = xlsx.new()
  let s = xlsx.add_sheet(mut w, "S")
  xlsx.set_str(mut w, s, 1, 1, "v")
  print(xlsx.to_bytes(w).len())
}
"""

BILL = "pub fn total(a: i64) -> i64 { return a * 2 }\n"

SHOP = "import bill\n\nfn main() {\n  print(bill.total(21))\n}\n"

UNKNOWN = """import std.uuid

fn main() {
  print(uuid.v4().byte_len())
}
"""


def run(command, folder, extra):
    env = {"HOME": str(folder / "home"), "TMPDIR": "/tmp", **extra}
    return pranish_test_process.run(command, cwd=str(folder), env=env, capture_output=True, text=True, timeout=120)


def main():
    stage2 = ensure_stage2()[0]
    problems = []

    def expect(ok, what, result):
        if not ok:
            problems.append(f"{what}: rc={result.returncode} {(result.stdout + result.stderr).strip()[:200]!r}")

    with tempfile.TemporaryDirectory(prefix="pn_alone_", dir="/tmp") as made:
        folder = pathlib.Path(made).resolve()
        (folder / "home").mkdir()
        compiler = folder / "pranish-self"
        shutil.copy2(stage2, compiler)
        for name, text in (("algo", ALGO), ("shadow", SHADOW), ("unknown", UNKNOWN), ("modules", MODULES)):
            (folder / f"{name}.pn").write_text(text)
        algo = str(folder / "algo.pn")
        out = folder / "out"
        std = []

        def build(source, extra):
            out.unlink(missing_ok=True)
            return run([str(compiler), *std, "build", str(source), "-o", str(out)], folder, extra)

        def built_prints(source, extra, wanted, what):
            made_it = build(source, extra)
            expect(made_it.returncode == 0 and out.exists(), f"{what}: build", made_it)
            if out.exists():
                ran = run([str(out)], folder, {})
                expect(ran.returncode == 0 and ran.stdout == wanted, f"{what}: run", ran)

        lost = build(algo, {})
        expect(lost.returncode != 0 and "E0109" in lost.stderr + lost.stdout and not out.exists(), "no library: must refuse", lost)

        library = folder / "std"
        shutil.copytree(REPO / "compiler/std", library)
        std.extend(["--std", str(library)])
        built_prints(algo, {}, "[1, 2, 3]\n", "library given with --std")

        (folder / "bill.pn").write_text(BILL)
        (folder / "shop.pn").write_text(SHOP)
        (folder / "wrong_shop.pn").write_text(SHOP.replace("bill.total(21)", 'bill.total("x")'))
        built_prints(folder / "shop.pn", {}, "42\n", "two files")
        for flag in ("check", "--check"):
            wrong_type = run([str(compiler), *std, flag, str(folder / "wrong_shop.pn")], folder, {})
            expect(wrong_type.returncode != 0 and "E0101" in wrong_type.stderr + wrong_type.stdout, f"{flag}: wrong type given to another file", wrong_type)
        built_prints(folder / "shadow.pn", {}, "true\nfalse\na/b\n", "a variable named like a module")
        built_prints(folder / "modules.pn", {}, "891568578\nfalse\n756\n2355\n6270\n2280\n", "zip, file type, chart and office modules")

        wrong = build(folder / "unknown.pn", {})
        expect(wrong.returncode != 0 and "E0100" in wrong.stderr + wrong.stdout and not out.exists(), "unknown name in a module: must refuse", wrong)
        checked = run([str(compiler), *std, "check", str(folder / "unknown.pn")], folder, {})
        expect(checked.returncode != 0 and "E0100" in checked.stderr + checked.stdout, "check: unknown name in a module", checked)
        clean = run([str(compiler), *std, "check", algo], folder, {})
        expect(clean.returncode == 0, "check: a good program", clean)

    for line in problems:
        print("FAIL", line)
    print(f"self-host on its own: {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    os.environ.setdefault("TMPDIR", "/tmp")
    sys.exit(main())
