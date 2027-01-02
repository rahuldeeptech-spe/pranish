import random, shutil, sys, time
from common import WORK, options, run, save

T = {
    "i8": (-128, 127),
    "i16": (-(2**15), 2**15 - 1),
    "i32": (-(2**31), 2**31 - 1),
    "i64": (-(2**63), 2**63 - 1),
    "u8": (0, 255),
    "u16": (0, 65535),
    "u32": (0, 2**32 - 1),
    "u64": (0, 2**64 - 1),
}


class Panic(Exception):
    pass


def wrap(v, t):
    lo, hi = T[t]
    return (v - lo) % (hi - lo + 1) + lo


def ev(op, a, b, t):
    lo, hi = T[t]
    if op in ("/", "%"):
        if b == 0:
            raise Panic
        q = abs(a) // abs(b)
        q = -q if (a < 0) != (b < 0) else q
        v = q if op == "/" else a - q * b
    elif op in ("<<", ">>"):
        if b < 0 or b >= (hi - lo + 1).bit_length() - 1:
            raise Panic
        return wrap(a << b, t) if op == "<<" else a >> b
    else:
        o = op[0]
        v = {"+": a + b, "-": a - b, "*": a * b, "&": a & b, "|": a | b, "^": a ^ b}[o]
        if len(op) == 2:
            return wrap(v, t) if op[1] == "%" else max(lo, min(hi, v))
    if not lo <= v <= hi:
        raise Panic
    return v


def gen(r, vars, t, d):
    if d == 0 or r.random() < 0.2:
        if vars and r.random() < 0.7:
            n = r.choice(vars)
            return n, lambda e: e[n]
        lo, hi = T[t]
        v = r.choice([lo, hi, 0, 1, 2, 3, 7, r.randint(lo, hi), r.randint(max(lo, -9), 9)])
        return (f"{v}" if v >= 0 else f"({v})"), lambda e: v
    op = r.choice(["+", "-", "*", "/", "%", "+%", "-%", "*%", "+|", "-|", "&", "|", "^", "<<", ">>"])
    a, fa = gen(r, vars, t, d - 1)
    b, fb = gen(r, vars, t, d - 1)
    if op in ("/", "%") and b == "0":
        b = "1"
        fb = lambda e: 1
    return f"({a} {op} {b})", lambda e: (lambda x: ev(op, x, fb(e), t))(fa(e))


seconds, seed = options()
end = time.time() + seconds
done = bad = pan = 0
while time.time() < end and bad < 4:
    done += 1
    r = random.Random(seed * 100000 + done)
    t = r.choice(list(T))
    src = "fn main() {\n"
    env = {}
    vs = []
    out = []
    died = False
    for i in range(12):
        for tries in range(30):
            e, f = gen(r, vs, t, 3)
            try:
                v = f(env)
            except Panic:
                v = None
            if v is not None or (i > 7 and tries == 0 and r.random() < 0.3):
                break
        if v is None and i <= 7:
            continue
        src += f"  var v{i}: {t} = {e}\n  print(v{i})\n"
        if v is None:
            died = True
            break
        env[f"v{i}"] = v
        out.append(str(v))
        vs.append(f"v{i}")
    src += "}\n"
    p = WORK / "n.pn"
    p.write_text(src)
    o = run("run", p)
    pan += died
    if o.stdout.split() != out or o.returncode != (101 if died else 0):
        bad += 1
        print("BAD", save(f"numbers_{seed}_{done}", src), o.returncode, o.stderr[:300])
shutil.rmtree(WORK)
print(f"numbers: seed {seed}, {done} programs, {pan} with a panic, {bad} bad")
sys.exit(bad > 0)
