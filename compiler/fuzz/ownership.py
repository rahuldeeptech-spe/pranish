import concurrent.futures, copy, os, random, re, shutil, sys, time
from common import WORK, options, run, save

HELPERS = """struct Box { name: str, items: [str], best: str? }
enum Shape { Empty, One(str), Many([str], i64) }
enum Bad { Oops(str, [str]) }
fn same(s: str) -> str { return s }
fn add(mut xs: [str], take s: str) -> i64 { xs.push(s)
 return xs.len() }
fn both(take a: [str], b: [str]) -> [str] { var r = a
 for x in b { r.push(x) }
 return r }
fn eat(take xs: [str]) -> i64 { return xs.len() }
fn eat2(take xs: [str], keep: bool) -> [str] { if keep { return xs }
 let ys = xs
 return [ys.join("+")] }
fn wrap(take xs: [str], n: str) -> Box { return Box { name: n, items: xs, best: n } }
fn unwrap(take b: Box) -> [str] { let c = b
 return c.items.clone() }
fn rename(mut b: Box, s: str) { b.name = s
 b.best = .None
 b.items[0] = "${s}${b.items[0]}" }
fn shape(take xs: [str]) -> Shape { if xs.is_empty() { return .Empty }
 if xs.len() == 1 { return .One(xs[0]) }
 let n = xs.len()
 return .Many(xs, n) }
fn j(xs: [str]) -> str { return xs.join("") }
fn flat(s: Shape) -> str { return match s { .Empty => "none"
 .One(x) => x
 .Many(xs, n) => "${n}:${j(xs)}" } }
fn risky(take xs: [str], bad: bool) -> [str] fails Bad { if bad { fail .Oops("no", xs) }
 return xs }
fn chain(take xs: [str], bad: bool) -> str fails Bad { let ys = risky(take xs, bad)?
 let t = ys.join("-")
 return "<${t}>" }"""


class Program:
    def __init__(s, seed):
        s.r = random.Random(seed)
        s.o = []
        s.v = {}
        s.k = 0
        s.out = []
        s.ind = 1

    def e(s, l):
        s.o.append("  " * s.ind + l)

    def new(s, p):
        s.k += 1
        return f"{p}{s.k}"

    def pickv(s, t):
        c = [n for n, (ty, _) in s.v.items() if ty == t]
        return s.r.choice(c) if c else None

    def lit(s):
        w = "".join(s.r.choice("abcxyz") for _ in range(s.r.randint(0, 4)))
        return f'"{w}"', w

    def st(s):
        r = s.r
        k = r.randint(0, 6)
        n = s.pickv("s")
        l = s.pickv("l")
        m = s.pickv("m")
        if k <= 1 or not n:
            return s.lit()
        nv = s.v[n][1]
        if k == 2:
            return n, nv
        if k == 3:
            return f'"${{{n}}}q"', nv + "q"
        if k == 4 and l and s.v[l][1]:
            i = r.randrange(len(s.v[l][1]))
            return f"{l}[{i}]", s.v[l][1][i]
        if k == 5 and m and s.v[m][1]:
            q = r.choice(list(s.v[m][1]))
            return f'{m}["{q}"]', s.v[m][1][q]
        if k == 6:
            return f"same({n})", nv
        return f"{n}.upper()", nv.upper()

    def li(s):
        r = s.r
        l = s.pickv("l")
        k = r.randint(0, 5)
        if l and k == 0:
            v = s.v.pop(l)[1]
            return l, v
        if l and k == 1:
            return f"{l}.clone()", list(s.v[l][1])
        if l and k == 2:
            a = s.v.pop(l)[1]
            m = s.pickv("l")
            if m:
                return f"both(take {l}, {m})", a + s.v[m][1]
            return f"eat2(take {l}, true)", a
        if l and k == 3:
            a = s.v.pop(l)[1]
            return f"eat2(take {l}, false)", ["+".join(a)]
        x = [s.st() for _ in range(r.randint(1, 3))]
        return "[" + ", ".join(a for a, _ in x) + "]", [b for _, b in x]

    def stmt(s, d):
        r = s.r
        k = r.randint(0, 21)
        l = s.pickv("l")
        m = s.pickv("m")
        b = s.pickv("b")
        n = s.pickv("s")
        sh = s.pickv("h")
        if k <= 2:
            a, v = s.st()
            x = s.new("s")
            s.e(f"var {x} = {a}")
            s.v[x] = ("s", v)
        elif k <= 4:
            a, v = s.li()
            x = s.new("l")
            s.e(f"var {x}: [str] = {a}")
            s.v[x] = ("l", v)
        elif k == 5 and l:
            a, v = s.st()
            s.e(f"{l}.push({a})")
            s.v[l][1].append(v)
        elif k == 6 and l:
            a, v = s.st()
            x = s.new("n")
            s.e(f"let {x} = add(mut {l}, {a})")
            s.v[l][1].append(v)
            s.e(f"print({x})")
            s.out.append(str(len(s.v[l][1])))
        elif k == 7 and n:
            a, v = s.st()
            s.e(f"{n} = {a}")
            s.v[n] = ("s", v)
        elif k == 8 and l:
            keep = s.v[l][1]
            a, v = s.li()
            s.e(f"{l} = {a}")
            s.v[l] = ("l", v)
        elif k == 9:
            x = s.new("m")
            s.e(f"var {x}: Map<str, str> = Map.new()")
            s.v[x] = ("m", {})
        elif k == 10 and m:
            for _ in range(r.randint(1, 9)):
                a, v = s.st()
                q = r.choice("pqrstuvw")
                s.e(f'{m}["{q}"] = {a}')
                s.v[m][1][q] = v
        elif k == 11 and m:
            q = r.choice("pqrstuvw")
            x = s.new("o")
            s.e(f'let {x} = {m}.remove("{q}") ?? "nil"')
            v = s.v[m][1].pop(q, "nil")
            s.v[x] = ("c", v)
        elif k == 12:
            a, v = s.li()
            c, w = s.st()
            x = s.new("b")
            s.e(f"let {x}l: [str] = {a}")
            s.e(f"var {x} = wrap(take {x}l, {c})")
            s.v[x] = ("b", [w, v, w])
        elif k == 13 and b and s.v[b][1][1]:
            a, v = s.st()
            s.e(f"rename(mut {b}, {a})")
            q = s.v[b][1]
            q[0] = v
            q[2] = None
            q[1][0] = v + q[1][0]
        elif k == 14 and b:
            v = s.v.pop(b)[1]
            x = s.new("l")
            s.e(f"var {x} = unwrap(take {b})")
            s.v[x] = ("l", list(v[1]))
        elif k == 15:
            a, v = s.li()
            x = s.new("h")
            s.e(f"let {x}l: [str] = {a}")
            s.e(f"var {x} = shape(take {x}l)")
            s.v[x] = ("h", v)
        elif k == 16 and sh:
            v = s.v[sh][1]
            s.e(f"print(flat({sh}))")
            s.out.append("none" if not v else v[0] if len(v) == 1 else f"{len(v)}:" + "".join(v))
        elif k == 17:
            a, v = s.li()
            bad = r.random() < 0.5
            x = s.new("c")
            s.e(f"let {x}l: [str] = {a}")
            s.e(f'let {x} = chain(take {x}l, {str(bad).lower()}) ?? "dflt"')
            s.v[x] = ("c", "dflt" if bad else "<" + "-".join(v) + ">")
        elif k == 18:
            a, v = s.li()
            bad = r.random() < 0.5
            s.e(f"let e{s.k}l: [str] = {a}")
            y = s.k
            s.k += 1
            s.e(f"while true {{")
            s.e(f"  let t = chain(take e{y}l, {str(bad).lower()}) catch e {{ print(e)")
            s.e("    break }")
            s.e("  print(t)")
            s.e("  break }")
            s.out.append(('Oops("no", [' + ", ".join(f'"{q}"' for q in v) + "])") if bad else "<" + "-".join(v) + ">")
        elif k == 19 and d < 3:
            c = r.random() < 0.5
            s.e(f"if {str(c).lower()} {{")
            s.ind += 1
            save = copy.deepcopy(s.v)
            o = list(s.out)
            for _ in range(r.randint(1, 4)):
                s.stmt(d + 1)
            s.ind -= 1
            s.e("}")
            gone = [x for x in save if x not in s.v]
            if c:
                s.v = {x: y for x, y in s.v.items() if x in save}
            else:
                s.v = {x: y for x, y in save.items() if x not in gone}
                s.out = o
        elif k == 20 and l and d < 3:
            y = s.new("i")
            x = s.new("s")
            s.e(f'var {x} = ""')
            s.e(f'for {y} in {l} {{ {x} = "${{{x}}}${{{y}}}" }}')
            s.v[x] = ("s", "".join(s.v[l][1]))
        elif k == 21 and l and s.v[l][1]:
            x = s.new("s")
            s.e(f"var {x} = match {l}.pop() {{")
            s.e("  .Some(z) => z")
            s.e('  .None => "e"')
            s.e("}")
            s.v[x] = ("s", s.v[l][1].pop())

    def prog(s):
        for _ in range(s.r.randint(8, 30)):
            s.stmt(0)
        q = lambda x: '"' + x + '"'
        L = lambda v: "[" + ", ".join(map(q, v)) + "]"
        for x, (t, v) in s.v.items():
            s.e(f"print({x})")
            s.out.append(
                v
                if t in "sc"
                else (
                    L(v)
                    if t == "l"
                    else (
                        "{" + ", ".join(f"{q(a)}: {q(b)}" for a, b in v.items()) + "}"
                        if t == "m"
                        else (
                            f'Box {{ name: {q(v[0])}, items: {L(v[1])}, best: {q(v[2]) if v[2] is not None else "None"} }}'
                            if t == "b"
                            else "Empty" if not v else f"One({q(v[0])})" if len(v) == 1 else f"Many({L(v)}, {len(v)})"
                        )
                    )
                )
            )
        return HELPERS + "\nfn main() {\n" + "\n".join(s.o) + "\n}\n", "".join(line + "\n" for line in s.out)


def one(seed):
    src, want = Program(seed).prog()
    p = WORK / f"{seed}.pn"
    p.write_text(src)
    r = run("run", p, sanitize=True)
    p.unlink()
    if r.returncode == 0 and r.stdout == want:
        return "ok"
    codes = re.findall(r"^error (E\d+)", r.stderr, re.M)
    if codes and all(c in ("E0301", "E0302", "E0303") for c in codes):
        return "rejected"
    print("BAD", save(f"ownership_{seed}", src), r.stderr[:700])
    return "bad"


seconds, seed = options()
end = time.time() + seconds
count = {"ok": 0, "rejected": 0, "bad": 0}
with concurrent.futures.ThreadPoolExecutor(max(1, (os.cpu_count() or 2) // 2)) as pool:
    at = seed * 100000
    while time.time() < end and count["bad"] < 4:
        for r in pool.map(one, range(at, at + 16)):
            count[r] += 1
        at += 16
shutil.rmtree(WORK)
print(f"ownership: seed {seed}, {count['ok']} programs right, {count['rejected']} rejected, {count['bad']} bad")
sys.exit(count["bad"] > 0)
