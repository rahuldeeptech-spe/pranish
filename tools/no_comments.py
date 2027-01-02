import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKIP = re.compile(r'r(#*)".*?"\1|b?"(?:[^"\\]|\\.)*"|b?\'(?:[^\'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.))\'', re.S)
SKIP_JS = re.compile(r'"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)*\'|`(?:[^`\\]|\\.)*`', re.S)
FILES = ["editors/vscode/*.js", "compiler/src/*.rs", "compiler/tests/*.rs", "compiler/runtime/*.h", "compiler/std/*.pn", "examples/**/*.pn", "selfhost/*.pn"]
found = 0
for pattern in FILES:
    for path in sorted(ROOT.glob(pattern)):
        skip = SKIP_JS if path.suffix == ".js" else SKIP
        text = skip.sub(lambda m: '""' + "\n" * m.group().count("\n"), path.read_text())
        for n, line in enumerate(text.split("\n"), 1):
            if "//" in line or "/*" in line:
                print(f"{path.relative_to(ROOT)}:{n}: move this comment to docs/CODE_GUIDE.md")
                found += 1
sys.exit(found > 0)
