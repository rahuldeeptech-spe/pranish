import os
import shutil
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pranish_test_process

ROOT = Path(__file__).resolve().parents[1]
PRANISH = Path(os.environ.get("PRANISH_BIN", str(ROOT / "compiler" / "target" / "release" / "pranish")))

CASES = [
    {
        "name": "messy_operators",
        "src": "fn main(){\n\n\n  let a=1+2*3\n  let b=(4-1)*2\n  let c=a+b\n  print(a,b,c,-c,~c,c<<1)\n}\n",
    },
    {
        "name": "comments_and_blanks",
        "src": "// top\nfn main() {\n// inside\n  let x = 1 // trail\n\n\n  // after blank\n  print(x)\n}\n// end without newline",
    },
    {
        "name": "nested_generics",
        "src": "struct Box<T>{items:[T]}\n\nimpl Box<T>{\n fn new()->Box<T>{return Box{items:[]}}\n fn put(mut self,take x:T){self.items.push(take x)}\n}\n\nfn main(){\n var m:Map<str,Box<Map<str,i64>>> =Map.new()\n var inner:Map<str,i64> ={\"a\":1}\n m[\"k\"]=Box{items:[inner]}\n let boxed:Box<Box<i64>> =Box{items:[Box{items:[7]}]}\n print(m[\"k\"].items[0][\"a\"],boxed.items[0].items[0])\n}\n",
    },
    {
        "name": "multiline_text",
        "src": "fn card(name:str)->str{\n  return \"\"\"\n    Hello, \"${name}\"!\n      Welcome.\n    \"\"\"\n}\n\nfn main(){\n  print(card(\"Asha\").len())\n}\n",
    },
    {
        "name": "unary_and_ranges",
        "src": "fn main(){\n  let a=5+-3\n  let b=(-4)*-2\n  var sum=0\n  for i in 1..6{\n    sum+=i\n  }\n  print(a,b,sum,1<<2)\n}\n",
    },
    {
        "name": "crlf_and_tabs",
        "src": "fn main() {\r\n\tlet x = 1\r\n\tprint(x)\r\n}\r\n",
    },
    {
        "name": "closures_and_maps",
        "src": "fn main(){\n  let xs=[1,2,3]\n  let ys=xs.map(fn(x)=>x*2)\n  let m={\"a\":[1,2],\"b\":[3]}\n  print(ys[2],m[\"a\"][1])\n}\n",
    },
    {
        "name": "devanagari_style",
        "src": "ढाँचा बिंदु{x:पूर्णांक,y:पूर्णांक}\n\nफलन दूरी(b:बिंदु)->पूर्णांक{\n  लौटाओ b.x*b.x+b.y*b.y\n}\n\nफलन main(){\n  मान b=बिंदु{x:३,y:४}\n  लिखो(दूरी(b))\n}\n",
    },
]


def make_env(home):
    env = os.environ.copy()
    env["TMPDIR"] = "/tmp"
    env["PRANISH_NO_BROWSER"] = "1"
    env["CI"] = "1"
    env["PRANISH_LANG"] = "en"
    env["PRANISH_HOME"] = str(home)
    return env


def run(args, env):
    return pranish_test_process.run(
        [str(PRANISH), *[str(a) for a in args]],
        cwd="/tmp",
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )


def failure_text(done):
    return (done.stderr or done.stdout).strip()


def verify_file(path, env, expect_format_change):
    before_dump = run(["dump-ast", path], env)
    if before_dump.returncode != 0:
        return [f"dump-ast before fmt failed: {failure_text(before_dump)}"]
    before_run = run(["run", path], env)
    if before_run.returncode != 0:
        return [f"run before fmt failed: {failure_text(before_run)}"]
    original = path.read_text(encoding="utf-8")
    first = run(["fmt", path], env)
    if first.returncode != 0:
        return [f"first fmt failed: {failure_text(first)}"]
    once = path.read_text(encoding="utf-8")
    if expect_format_change and once == original:
        return ["first fmt did not normalize the input"]
    second = run(["fmt", path], env)
    if second.returncode != 0:
        return [f"second fmt failed: {failure_text(second)}"]
    twice = path.read_text(encoding="utf-8")
    if once != twice:
        return ["fmt is not idempotent"]
    check = run(["fmt", "--check", path], env)
    if check.returncode != 0:
        return [f"fmt --check failed: {failure_text(check)}"]
    after_dump = run(["dump-ast", path], env)
    if after_dump.returncode != 0:
        return [f"dump-ast after fmt failed: {failure_text(after_dump)}"]
    if after_dump.stdout != before_dump.stdout:
        return ["parsed AST changed after fmt"]
    after_run = run(["run", path], env)
    if after_run.returncode != 0:
        return [f"run after fmt failed: {failure_text(after_run)}"]
    if after_run.stdout != before_run.stdout:
        return [f"run output changed after fmt: {before_run.stdout!r} -> {after_run.stdout!r}"]
    return []


def check_example(path, env, root):
    check = run(["fmt", "--check", path], env)
    if check.returncode != 0:
        return [f"example is not already formatted: {failure_text(check)}"]
    work = root / path.name
    shutil.copyfile(path, work)
    return verify_file(work, env, False)


def main():
    if not PRANISH.is_file():
        print(f"FAIL missing binary: {PRANISH}")
        return 1
    passed = 0
    failed = 0
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="fb_003_fmt_") as raw:
        root = Path(raw)
        home = root / "home"
        home.mkdir()
        env = make_env(home)
        examples = sorted(ROOT.glob("examples/fb_003_*.pn"))
        if not examples:
            print("FAIL no examples/fb_003_*.pn files found")
            return 1
        for path in examples:
            fails = check_example(path, env, root)
            if fails:
                failed += 1
                print(f"FAIL {path.name}: {'; '.join(fails)}")
            else:
                passed += 1
                print(f"ok   {path.name}")
        for case in CASES:
            path = root / f"{case['name']}.pn"
            path.write_text(case["src"], encoding="utf-8", newline="")
            fails = verify_file(path, env, True)
            if fails:
                failed += 1
                print(f"FAIL {case['name']}: {'; '.join(fails)}")
            else:
                passed += 1
                print(f"ok   {case['name']}")
    total = passed + failed
    print(f"{passed}/{total} passed, {failed} failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
