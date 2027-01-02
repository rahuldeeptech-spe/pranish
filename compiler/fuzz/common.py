import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PRANISH = ROOT / "compiler/target/release/pranish"
WORK = Path(tempfile.mkdtemp(prefix="pranish-fuzz-"))
BAD = ROOT / "compiler/fuzz/found"
STRICT = "-Wall -Wextra -Werror -Wno-unknown-warning-option -Wno-infinite-recursion -Wno-parentheses-equality -Wno-unused-label -Wno-unused-value -Wno-unused-function"


def options():
    seconds = float(sys.argv[1]) if len(sys.argv) > 1 else 30
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else int.from_bytes(os.urandom(3), "big")
    return seconds, seed


def save(name, source):
    BAD.mkdir(exist_ok=True)
    path = BAD / f"{name}.pn"
    path.write_text(source)
    return path


def run(*args, sanitize=False):
    env = dict(os.environ, PRANISH_HOME=str(WORK / "home"))
    if sanitize:
        leaks = int(sys.platform == "linux")
        env["PRANISH_CFLAGS"] = STRICT + " -fsanitize=undefined,address -fno-sanitize-recover=all"
        env["ASAN_OPTIONS"] = f"handle_segv=0:detect_leaks={leaks}:detect_stack_use_after_return=0"
    return subprocess.run([PRANISH, *map(str, args)], capture_output=True, text=True, timeout=60, env=env)
