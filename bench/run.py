import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
NAMES = ["primes", "chains", "objects", "words"]


def measure(command, required=True):
    best, memory, output = None, 0, ""
    for _ in range(3):
        with tempfile.TemporaryFile() as out:
            start = time.perf_counter()
            process = subprocess.Popen(command, stdout=out)
            _, status, usage = os.wait4(process.pid, 0)
            seconds = time.perf_counter() - start
            process.returncode = os.waitstatus_to_exitcode(status)
            if process.returncode != 0:
                if not required:
                    return None, usage.ru_maxrss / (1024 * 1024 if sys.platform == "darwin" else 1024), f"failed with {process.returncode}"
                sys.exit(f"{command} failed with {process.returncode}")
            out.seek(0)
            output = out.read().decode().strip()
        best = seconds if best is None else min(best, seconds)
        memory = max(memory, usage.ru_maxrss)
    unit = 1024 * 1024 if sys.platform == "darwin" else 1024
    return best, memory / unit, output


def main():
    pranish = os.environ.get("PRANISH", "pranish")
    builds = {
        "Pranish": lambda n, out: [pranish, "build", str(HERE / f"{n}.pn"), "--release", "-o", out],
        "C": lambda n, out: ["cc", "-O3", str(HERE / f"{n}.c"), "-o", out],
    }
    if shutil.which("rustc"):
        builds["Rust"] = lambda n, out: ["rustc", "-C", "opt-level=3", "-C", "overflow-checks=on", str(HERE / f"{n}.rs"), "-o", out]
    if shutil.which("go"):
        builds["Go"] = lambda n, out: ["go", "build", "-o", out, str(HERE / f"{n}.go")]
    print("| program | language | seconds | peak memory MB |")
    print("|---|---|---|---|")
    with tempfile.TemporaryDirectory() as folder:
        for name in NAMES:
            answers = set()
            runs = {}
            for language, build in builds.items():
                out = os.path.join(folder, f"{name}-{language}")
                built = subprocess.run(build(name, out), capture_output=True, text=True)
                if built.returncode != 0:
                    sys.exit(f"{language} could not build {name}:\n{built.stdout}{built.stderr}")
                runs[language] = [out]
            runs["Python"] = [sys.executable, str(HERE / f"{name}.py")]
            own = os.environ.get("PRANISH_SELF")
            if own:
                out = os.path.join(folder, f"{name}-self")
                built = subprocess.run([own, "--emit-arm64", str(HERE / f"{name}.pn"), out], capture_output=True, text=True)
                if built.returncode == 0:
                    runs["Pranish self-host"] = [out]
                else:
                    print(f"| {name} | Pranish self-host | did not build | |", flush=True)
            for language, command in runs.items():
                seconds, memory, output = measure(command, language != "Pranish self-host")
                if seconds is not None:
                    answers.add(output)
                shown = output if seconds is None else f"{seconds:.2f}"
                print(f"| {name} | {language} | {shown} | {memory:.1f} |", flush=True)
            if len(answers) != 1:
                sys.exit(f"{name}: the answers differ: {answers}")


if __name__ == "__main__":
    main()
