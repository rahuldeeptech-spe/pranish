import random, re, shutil, subprocess, sys, time
from common import ROOT, STRICT, WORK, options, run, save

seconds, seed = options()
r = random.Random(seed)
src = [p.read_text() for d in ("compiler/tests", "compiler/std", "examples") for p in sorted((ROOT / d).rglob("*.pn"))]
tk = re.compile(r'"(?:[^"\\\n]|\\.)*"|[\w\u0900-\u097f]+|\s+|[^\w\s]')
toks = [tk.findall(s) for s in src]
pool = [t for x in toks for t in x]
n = ok = bad = 0
end = time.time() + seconds
while time.time() < end and bad < 5:
    t = list(r.choice(toks))
    for _ in range(r.choice([1, 1, 1, 2, 3, 8])):
        i = r.randrange(len(t))
        k = r.random()
        if k < 0.3:
            del t[i]
        elif k < 0.6:
            t[i] = r.choice(pool)
        elif k < 0.75:
            t.insert(i, r.choice(pool))
        elif k < 0.9:
            j = r.randrange(len(t))
            t[i], t[j] = t[j], t[i]
        else:
            j = min(len(t), i + r.randrange(12))
            t[i:i] = t[i:j]
        if not t:
            break
    s = "".join(t)
    if r.random() < 0.05:
        s = s[: r.randrange(len(s) + 1)]
    f = WORK / "m.pn"
    f.write_text(s)
    n += 1
    why = None
    try:
        o = run("build", f, "--emit-c", "-o", WORK / "m.c")
        if o.returncode not in (0, 1):
            why = "crash " + o.stderr[-500:]
        elif o.returncode == 0:
            ok += 1
            c = subprocess.run(["cc", "-std=gnu11", "-fsyntax-only", *STRICT.split(), "-I", ROOT / "examples/kernel", WORK / "m.c"], capture_output=True, text=True)
            if c.returncode:
                why = "bad C " + c.stderr[:500]
    except subprocess.TimeoutExpired:
        why = "hang"
    if why:
        bad += 1
        print("BAD", save(f"broken_{seed}_{n}", s), why)
shutil.rmtree(WORK)
print(f"broken: seed {seed}, {n} damaged programs, {ok} still valid, {bad} bad")
sys.exit(bad > 0)
