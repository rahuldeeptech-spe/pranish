import re
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PRANISH = ROOT / "compiler/target/release/pranish"
blocks = re.findall(r"```pn( waits)?\n(.*?)```", (ROOT / "docs/LANGUAGE.md").read_text(), re.S)
failed = 0
with tempfile.TemporaryDirectory() as folder:
    for n, (waits, text) in enumerate(blocks, 1):
        path = Path(folder) / f"block{n}.pn"
        path.write_text(text)
        if waits:
            command = ["build", path, "-o", Path(folder) / f"block{n}"]
        else:
            command = ["test" if '\ntest "' in text else "run", path]
        try:
            done = pranish_test_process.run([PRANISH, *command], capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired:
            failed += 1
            print(f"block {n}: still running after 60 seconds; mark a program that waits for a person as ```pn waits")
            continue
        if done.returncode or "warning" in done.stderr:
            failed += 1
            print(f"block {n}:\n{done.stdout}{done.stderr}")
print(f"{len(blocks)} blocks, {failed} bad")
sys.exit(failed > 0)
