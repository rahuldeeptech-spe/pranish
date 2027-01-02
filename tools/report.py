import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
from pathlib import Path

import markdown

CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
STYLE = """
@page { size: A4; margin: 16mm 14mm; }
body { font: 10.5pt/1.5 -apple-system, "Kohinoor Devanagari", sans-serif; color: #1c1c1c; }
h1 { font-size: 18pt; border-bottom: 2px solid #1f4e79; color: #1f4e79; padding-bottom: 3pt; }
h2 { font-size: 13pt; color: #1f4e79; margin-top: 14pt; }
h3 { font-size: 11pt; }
h1, h2, h3 { break-after: avoid; }
section + section { break-before: page; }
table { border-collapse: collapse; width: 100%; font-size: 9pt; }
th, td { border: 1px solid #bbb; padding: 3pt 5pt; vertical-align: top; text-align: left; }
th { background: #e8eef5; }
tr { break-inside: avoid; }
code, pre { font-family: Menlo, "Kohinoor Devanagari", monospace; font-size: 8.5pt; }
pre { background: #f4f4f4; padding: 7pt; white-space: pre-wrap; break-inside: avoid; }
"""


def main() -> None:
    target = Path(sys.argv[1]).resolve()
    parts = [markdown.markdown(Path(name).read_text(), extensions=["tables", "fenced_code", "sane_lists"]) for name in sys.argv[2:]]
    page = f'<!doctype html><meta charset="utf-8"><style>{STYLE}</style>' + "".join(f"<section>{part}</section>" for part in parts)
    page = page.replace("[ ]", "&#9744;").replace("[x]", "&#9745;")
    with tempfile.TemporaryDirectory() as work:
        source = Path(work) / "report.html"
        source.write_text(page)
        pranish_test_process.run(
            [CHROME, "--headless", "--disable-gpu", "--no-pdf-header-footer", f"--user-data-dir={work}/profile", f"--print-to-pdf={target}", source.as_uri()],
            check=True,
            capture_output=True,
            timeout=180,
        )
    print(f"wrote {target}")


if __name__ == "__main__":
    main()
