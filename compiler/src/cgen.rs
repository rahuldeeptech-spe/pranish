use crate::ast::*;
use crate::export::Api;
use crate::check::{int_range, int_bits, Callee, ConstVal, DefKind, Errs, Info, Res, Ty, Sig};
use crate::diag::{Source, Span};
use std::collections::HashMap;
use std::fmt::Write;

pub const RUNTIME: &str = include_str!("../runtime/pranish.h");
const BARE: &str = include_str!("../runtime/bare.h");

pub fn runtime_headers() -> usize {
    let all = [
        RUNTIME,
        BARE,
        include_str!("../runtime/threads.h"),
        include_str!("../runtime/dynamic.h"),
        include_str!("../runtime/sqlite.h"),
        include_str!("../runtime/gpu.h"),
        include_str!("../runtime/tls.h"),
    ];
    all.iter().filter(|h| !h.is_empty()).count()
}

#[derive(PartialEq, Clone, Copy)]
enum Ctx {
    Plain,
    Fails,
    Test,
}
enum V {
    Plain(String),
    Ref(String),
    Own(String),
}
struct Gen<'a> {
    x: &'a Info,
    src: &'a Source,
    out: String,
    db: bool,
    gpu: bool,
    tls: bool,
    n: usize,
    types: Vec<Ty>,
    rets: Vec<Ty>,
    ctx: Ctx,
    ret: Ty,
    line_marks: bool,
    debug: bool,
    owned: usize,
    busy: bool,
    map: HashMap<usize, Ty>,
    copy: usize,
    lambdas: String,
    thunks: std::collections::HashSet<usize>,
    threads: bool,
    scopes: Vec<String>,
    sending: bool,
    defers: Vec<Block>,
    marks: Vec<usize>,
}
macro_rules! e {
    ($g:expr, $($a:tt)*) => {{ let s = format!($($a)*); $g.emit(&s) }};
}

fn ascii(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let (mut quote, mut escaped) = (None, false);
    for c in code.chars() {
        match quote {
            Some(q) => {
                if !escaped && c == q {
                    quote = None;
                }
                escaped = !escaped && c == '\\';
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None if !c.is_ascii() => {
                let _ = write!(out, "_u{:04x}", c as u32);
                continue;
            }
            None => {}
        }
        out.push(c);
    }
    out
}

pub fn generate(units: &[Unit], x: &Info, src: &Source, tests: bool, line_marks: bool, library: Option<&Api>, debug: bool) -> String {
    emit(units, x, src, tests, line_marks, library, false, debug, None, false).0
}

pub fn bare(units: &[Unit], x: &Info, src: &Source) -> Result<String, Vec<String>> {
    let (code, missing) = emit(units, x, src, false, false, None, true, false, None, false);
    if missing.is_empty() { Ok(code) } else { Err(missing) }
}

pub fn freestanding(units: &[Unit], x: &Info, src: &Source, entry: Option<&str>) -> Result<String, Vec<String>> {
    let (code, missing) = emit(units, x, src, false, false, None, true, false, entry, true);
    if missing.is_empty() { Ok(code) } else { Err(missing) }
}

pub fn fn_symbol(s: &Sig, n: usize) -> String {
    if s.attrs.iter().any(|a| matches!(a.kind, AttrKind::NoMangle)) {
        s.name.clone()
    } else {
        format!("f{n}_{}", s.name)
    }
}

fn macho_section(sec: &str, is_const: bool) -> String {
    let seg = if is_const || sec.starts_with(".data") || sec.starts_with(".bss") { "__DATA" } else { "__TEXT" };
    let mut name = String::from("__");
    for ch in sec.trim_start_matches('.').chars() {
        if name.len() >= 16 {
            break;
        }
        name.push(if ch.is_ascii_alphanumeric() { ch } else { '_' });
    }
    if name == "__" {
        name.push_str("sec");
    }
    format!("{seg},{name}")
}

fn section_attr(sec: &str, is_const: bool) -> String {
    if sec.contains(',') {
        return format!("__attribute__((section({}))) ", lit(sec));
    }
    let macho = macho_section(sec, is_const);
    format!("\n#if defined(__APPLE__)\n__attribute__((section({})))\n#else\n__attribute__((section({})))\n#endif\n", lit(&macho), lit(sec))
}

fn emit(units: &[Unit], x: &Info, src: &Source, tests: bool, line_marks: bool, library: Option<&Api>, bare: bool, debug: bool, entry: Option<&str>, freestanding: bool) -> (String, Vec<String>) {
    let mut g = Gen { x, src, out: String::new(), db: false, gpu: false, tls: false, n: 0, types: vec![], rets: vec![], ctx: Ctx::Plain, ret: Ty::Unit, line_marks, owned: 0, busy: false, map: HashMap::new(), copy: usize::MAX, lambdas: String::new(), thunks: Default::default(), threads: false, scopes: vec![], sending: false, defers: vec![], marks: vec![], debug };
    let items = || units.iter().enumerate().flat_map(|(u, x)| x.items.iter().map(move |i| (u, i)));
    if !bare {
        for d in 0..x.defs.len() {
            if !x.open(&Ty::User(d)) {
                g.cty(&Ty::User(d));
            }
        }
        g.cty(&Ty::List(Box::new(Ty::Str)));
        g.cty(&Ty::List(Box::new(Ty::Int("u8"))));
        g.cty(&Ty::Opt(Box::new(Ty::Int("i64"))));
        g.rty(&Ty::Unit);
    } else {
        for d in 0..x.defs.len() {
            if x.defs[d].unit >= 1 && !x.defs[d].attrs.is_empty() && !x.open(&Ty::User(d)) && !x.holds(&Ty::User(d)) {
                g.cty(&Ty::User(d));
            }
        }
    }
    let mut protos = String::new();
    for (i, c) in x.consts.iter().enumerate() {
        let t = g.cty(&c.1);
        let mut sec = String::new();
        if let Some(attrs) = x.const_attrs.get(i) {
            for a in attrs {
                if let AttrKind::Section(s) = &a.kind {
                    sec.push_str(&section_attr(s, true));
                }
            }
        }
        let _ = writeln!(protos, "static __attribute__((used)) {sec}{t} C{i};");
    }
    let live: Vec<usize> = (0..x.copies.len()).filter(|n| !x.sigs[x.copies[*n].0].proto && (*n >= x.sigs.len() || x.sigs[*n].generics.is_empty()) && !x.sigs[x.copies[*n].0].c).collect();
    for &n in &live {
        g.enter(n);
        let h = g.header(None);
        let _ = writeln!(protos, "{h};");
    }
    g.leave();
    g.emit("PN_FN void pn_consts(void) {");
    let mut ci = 0;
    for (_, it) in items() {
        if let Item::Const(_, _, e, _) = it {
            g.mark(e.span);
            g.busy = false;
            g.emit("{");
            let v = g.own(e);
            e!(g, "C{ci} = {v}; }}");
            ci += 1;
        }
    }
    g.emit("}\n");
    let find_fn = |name: &str| x.sigs.iter().position(|s| s.name == name && s.owner.is_none() && s.unit == 1 && !s.c && !s.proto);
    let has_start = find_fn("_start").is_some();
    let bodies: Vec<&Func> = items().filter_map(|(_, it)| if let Item::Fn(f) = it { Some(f) } else { None }).collect();
    for &n in &live {
        g.enter(n);
        let k = x.copies[n].0;
        let (f, s) = (bodies[k], &x.sigs[k]);
        let h = g.header(Some(f));
        g.ctx = if s.errs == Errs::No { Ctx::Plain } else { Ctx::Fails };
        g.ret = g.at(&s.ret);
        e!(g, "{h} {{");
        let is_no_mangle = s.attrs.iter().any(|a| matches!(a.kind, AttrKind::NoMangle));
        let is_interrupt = s.attrs.iter().any(|a| matches!(a.kind, AttrKind::Interrupt));
        let is_fs_entry = freestanding && !x.consts.is_empty() && is_no_mangle && !is_interrupt && s.unit == 1 && s.owner.is_none() && s.params.is_empty() && match entry {
            Some(name) => s.name == name,
            None => s.name == "_start" || (s.name == "main" && !has_start),
        };
        if is_fs_entry {
            g.emit("pn_consts();");
        }
        for (p, (mode, _, t)) in f.params.iter().zip(&s.params) {
            if *mode == Mode::Take && x.holds(&g.at(t)) {
                let v = g.var(x.binders[&p.name.id]);
                g.declare(p.name.id, &format!("p_{v}"), true);
            }
        }
        g.block(&f.body);
        g.mark(Span::new(f.body.span.hi - 1, f.body.span.hi));
        match (&g.ret, g.ctx) {
            (Ty::Unit, Ctx::Fails) => g.emit("return (R_unit){.ok = true};"),
            (Ty::Unit, _) => {}
            _ => g.emit("pn_unreachable();"),
        }
        g.emit("}\n");
    }
    g.leave();
    let mut tn = vec![];
    for (u, it) in items() {
        if let Item::Test(name, b) = it {
            if tests && u >= 1 && !units[u].std {
                g.ctx = Ctx::Test;
                e!(g, "static void test_{}(void) {{", tn.len());
                g.block(b);
                g.emit("}\n");
                tn.push(name.clone());
            }
        }
    }
    let main = find_fn("main");
    if bare && !freestanding {
        let m = main.expect("checked");
        let sym = fn_symbol(&x.sigs[m], m);
        e!(g, "void pn_kernel(void) {{ pn_consts(); {sym}(); }}\n");
    } else if freestanding {
        let is_no_mangle = |k: usize| x.sigs[k].attrs.iter().any(|a| matches!(a.kind, AttrKind::NoMangle));
        if let Some(target_entry) = entry {
            if let Some(k) = find_fn(target_entry) {
                if !is_no_mangle(k) {
                    let sym = fn_symbol(&x.sigs[k], k);
                    e!(g, "void {target_entry}(void) {{ pn_consts(); {sym}(); }}\n");
                }
            } else if let Some(m) = main.or_else(|| find_fn("_start")) {
                let sym = fn_symbol(&x.sigs[m], m);
                e!(g, "void {target_entry}(void) {{ pn_consts(); {sym}(); }}\n");
            }
        } else if let Some(k) = find_fn("_start") {
            if !is_no_mangle(k) {
                let sym = fn_symbol(&x.sigs[k], k);
                e!(g, "void _start(void) {{ pn_consts(); {sym}(); }}\n");
            }
        } else if let Some(m) = main {
            if !is_no_mangle(m) {
                let sym = fn_symbol(&x.sigs[m], m);
                e!(g, "void _start(void) {{ pn_consts(); {sym}(); }}\n");
            }
        }
    } else if let Some(api) = library {
        g.threads = true;
        g.out += &api.wrappers(x);
    } else {
    g.emit("int main(int argc, char **argv) { pn_start(argc, argv); pn_consts();");
    if tests {
        g.emit("const char *pn_flt = getenv(\"PRANISH_TEST_FILTER\"); (void)pn_flt;");
        for (i, n) in tn.iter().enumerate() {
            e!(g, "if (!pn_flt || strstr({}, pn_flt)) pn_run_test({}, test_{i});", lit(n), lit(n));
        }
        g.emit("printf(\"%d passed, %d failed\\n\", pn_passed, pn_failed); return pn_failed != 0; }\n");
    } else {
        let m = main.expect("checked");
        let sym = fn_symbol(&x.sigs[m], m);
        if x.sigs[m].errs == Errs::No {
            e!(g, "{sym}(); fflush(stdout); return 0; }}\n");
        } else {
            e!(g, "R_unit r = {sym}(); fflush(stdout); if (r.ok) return 0;");
            g.emit("pn_buf b = {0}; show_err(&b, r.e, false); pn_str s = pn_done(&b); fprintf(stderr, \"error: %.*s\\n\", (int)s.n, s.p); drop_str(&s); drop_err(&r.e); return 1; }\n");
        }
    }
    }
    let defs = if bare { g.plain_defs(freestanding) } else { g.type_defs() };
    let files: Vec<String> = src.files.iter().map(|f| lit(&f.name)).collect();
    let headers: String = items()
        .filter_map(|(_, it)| if let Item::Extern(uses) = it { Some(uses) } else { None })
        .flatten()
        .filter(|u| u.0 == "header")
        .map(|u| format!("#include {}\n", u.1))
        .collect();
    let (mut before, mut threads) = (String::new(), "");
    if g.threads {
        before += "#define PN_THREADS 1\n";
        threads = include_str!("../runtime/threads.h");
    }
    if library.is_some() {
        before += "#define PN_LIBRARY 1\n";
    }
    let body = format!("{defs}\n{protos}\n{}\n{}", g.lambdas, g.out);
    if bare {
        let missing = g.gaps(&body, x.sigs.iter().any(|s| s.errs != Errs::No && s.unit == 1), freestanding);
        return (ascii(&format!("{BARE}{headers}{body}")), missing);
    }
    (ascii(&format!("{before}{RUNTIME}\n{threads}{headers}const char *const pn_files[] = {{{}}};\n{body}", files.join(", "))), vec![])
}

fn sql_value(t: &Ty, v: &str, kinds: &str, sql: &str) -> String {
    let (kind, value) = match t {
        Ty::Str => ('t', format!("clone_str({v})")),
        Ty::F32 | Ty::F64 => ('f', format!("pn_sql_real((double)({v}))")),
        _ => ('i', format!("pn_sql_whole((int64_t)({v}))")),
    };
    format!("pn_add(&{kinds}, \"{kind}\", 1); L_str_push(&{sql}.m_values, {value});")
}

fn lit(s: &str) -> String {
    let mut o = String::from("\"");
    for b in s.bytes() {
        match b {
            b'"' | b'\\' | b'?' => {
                o.push('\\');
                o.push(b as char);
            }
            32..=126 => o.push(b as char),
            _ => {
                let _ = write!(o, "\\{b:03o}");
            }
        }
    }
    o + "\""
}

impl Gen<'_> {
    fn emit(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push(if self.line_marks { ' ' } else { '\n' });
    }
    fn mark(&mut self, s: Span) {
        if self.line_marks {
            let (l, f) = (self.src.pos(s.lo).0, &self.src.files[self.src.file(s.lo)].name);
            let _ = write!(self.out, "\n#line {l} {}\n", lit(f));
        }
    }
    fn line(&self, s: Span) -> usize {
        self.src.file(s.lo) << 20 | self.src.pos(s.lo).0.min(0xFFFFF)
    }
    fn tmp(&mut self) -> String {
        self.n += 1;
        format!("t{}", self.n)
    }
    fn put(&mut self, t: &Ty, v: &str) -> String {
        let (c, n) = (self.cty(t), self.tmp());
        e!(self, "{c} {n} = {v};");
        n
    }
    fn owner(&mut self, t: &Ty, n: &str) -> String {
        let c = self.cty(t);
        if !self.x.holds(t) {
            return format!("{c} {n}");
        }
        self.owned += 1;
        format!("{c} {n} PN_OWN(drop_{})", self.mangle(t))
    }
    fn keep(&mut self, t: &Ty, v: &str) -> V {
        let n = self.tmp();
        let d = self.owner(t, &n);
        e!(self, "{d} = {v};");
        if self.x.holds(t) { V::Own(n) } else { V::Plain(n) }
    }
    fn slot(&mut self, t: &Ty) -> String {
        let n = self.tmp();
        let d = self.owner(t, &n);
        if self.x.holds(t) {
            e!(self, "{d} = {{0}};");
        } else {
            e!(self, "{d};");
        }
        n
    }
    fn filled(&self, t: &Ty, n: String) -> V {
        if self.x.holds(t) { V::Own(n) } else { V::Plain(n) }
    }
    fn ty(&self, e: &Expr) -> Ty {
        self.at(&self.x.types[&e.id])
    }
    fn at(&self, t: &Ty) -> Ty {
        self.x.applied(t, &self.map)
    }
    fn enter(&mut self, n: usize) {
        let (k, args) = &self.x.copies[n];
        self.map = self.x.sigs[*k].generics.iter().copied().zip(args.iter().cloned()).collect();
        self.copy = n;
    }
    fn leave(&mut self) {
        self.map.clear();
        self.copy = usize::MAX;
    }

    fn mangle(&self, t: &Ty) -> String {
        match t {
            Ty::Int(n) => n.to_string(),
            Ty::F32 => "f32".into(),
            Ty::F64 => "f64".into(),
            Ty::Bool => "bool".into(),
            Ty::Str => "str".into(),
            Ty::List(t) => format!("L_{}", self.mangle(t)),
            Ty::Array(t, n) => format!("A{n}_{}", self.mangle(t)),
            Ty::Map(k, v) => format!("M_{}_{}", self.mangle(k), self.mangle(v)),
            Ty::Opt(t) => format!("O_{}", self.mangle(t)),
            Ty::Fn(p, r) => format!("F{}_{}_{}", p.len(), p.iter().map(|t| self.mangle(t)).collect::<Vec<_>>().join("_"), self.mangle(r)),
            Ty::User(d) => format!("T{d}_{}", self.x.defs[*d].name),
            Ty::AnyErr => "err".into(),
            Ty::Unit | Ty::Never | Ty::Bad | Ty::Param(_) | Ty::Assoc(..) => "unit".into(),
            Ty::Task(t, e) => format!("K{}_{}", if **e == Errs::No { "" } else { "F" }, self.mangle(t)),
            Ty::Mutex(t) => format!("U_{}", self.mangle(t)),
            Ty::Channel(t) => format!("C_{}", self.mangle(t)),
            Ty::Atomic => "At".into(),
            Ty::Arena(t) => format!("A_{}", self.mangle(t)),
            Ty::Handle(t) => format!("H_{}", self.mangle(t)),
            Ty::Shared(t) => format!("Sh_{}", self.mangle(t)),
            Ty::Weak(t) => format!("Wk_{}", self.mangle(t)),
        }
    }
    fn cty(&mut self, t: &Ty) -> String {
        let t = &plain(t);
        match t {
            Ty::Int("usize") => "uint64_t".into(),
            Ty::Int(n) => format!("{}int{}_t", if n.starts_with('u') { "u" } else { "" }, int_bits(n).0),
            Ty::F32 => "float".into(),
            Ty::F64 => "double".into(),
            Ty::Bool => "bool".into(),
            Ty::Str => "pn_str".into(),
            Ty::AnyErr => "pn_err".into(),
            Ty::Unit => "void".into(),
            Ty::Never | Ty::Bad | Ty::Param(_) | Ty::Assoc(..) => "int".into(),
            Ty::List(i) | Ty::Array(i, _) | Ty::Opt(i) | Ty::Handle(i) => {
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    self.cty(i);
                }
                self.mangle(t)
            }
            Ty::Arena(i) => {
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    if **i != Ty::Unit {
                        self.cty(i);
                        self.cty(&Ty::Handle(i.clone()));
                    }
                }
                self.mangle(t)
            }
            Ty::Fn(p, r) => {
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    p.iter().for_each(|t| {
                        self.cty(t);
                    });
                    self.cty(r);
                }
                self.mangle(t)
            }
            Ty::Map(k, v) => {
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    self.cty(&Ty::List(k.clone()));
                    self.cty(&Ty::List(v.clone()));
                }
                self.mangle(t)
            }
            Ty::Task(i, errs) => {
                self.threads = true;
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    if **errs == Errs::No {
                        self.cty(i);
                    } else {
                        self.rty(i);
                    }
                }
                self.mangle(t)
            }
            Ty::Mutex(i) | Ty::Channel(i) => {
                self.threads = true;
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    self.cty(i);
                    if let Ty::Channel(_) = t {
                        self.cty(&Ty::Opt(i.clone()));
                    }
                }
                self.mangle(t)
            }
            Ty::Atomic => {
                self.threads = true;
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                }
                self.mangle(t)
            }
            Ty::Shared(i) => {
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    self.cty(i);
                    self.cty(&Ty::Weak(i.clone()));
                }
                self.mangle(t)
            }
            Ty::Weak(i) => {
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    self.cty(&Ty::Shared(i.clone()));
                    self.cty(&Ty::Opt(Box::new(Ty::Shared(i.clone()))));
                }
                self.mangle(t)
            }
            Ty::User(d) => {
                if !self.types.contains(t) {
                    self.types.push(t.clone());
                    let inner: Vec<Ty> = match &self.x.defs[*d].kind {
                        DefKind::Struct(f) => f.iter().map(|f| f.1.clone()).collect(),
                        DefKind::Enum(v) => v.iter().flat_map(|v| v.1.clone()).collect(),
                    };
                    inner.iter().for_each(|t| {
                        self.cty(t);
                    });
                }
                self.mangle(t)
            }
        }
    }
    fn rty(&mut self, t: &Ty) -> String {
        let t = &plain(t);
        self.cty(t);
        if !self.rets.contains(t) {
            self.rets.push(t.clone());
        }
        format!("R_{}", self.mangle(t))
    }
    fn plain_defs(&mut self, freestanding: bool) -> String {
        let types = self.types.clone();
        let mut o = String::new();
        for t in &types {
            let m = self.mangle(t);
            if matches!(t, Ty::Opt(_) | Ty::User(_)) || (freestanding && matches!(t, Ty::List(_) | Ty::Array(..))) {
                let _ = writeln!(o, "typedef struct {m} {m};");
            }
        }
        if freestanding {
            for t in &types {
                match t {
                    Ty::List(i) => {
                        let (m, c) = (self.mangle(t), self.cty(i));
                        let _ = writeln!(o, "struct {m} {{ {c} *p; int64_t n, cap; }};");
                    }
                    Ty::Array(i, _) => {
                        let (m, c) = (self.mangle(t), self.cty(i));
                        let _ = writeln!(o, "struct {m} {{ {c} *p; int64_t n, cap; }};");
                    }
                    _ => {}
                }
            }
        }
        let mut done: Vec<Ty> = vec![];
        for t in &types {
            self.define(t, &mut done, &mut o);
        }
        if freestanding {
            for t in &types {
                if matches!(t, Ty::Opt(_) | Ty::User(_) | Ty::List(_) | Ty::Array(..)) {
                    let m = self.mangle(t);
                    let _ = writeln!(o, "PN_FN void show_{m}(pn_buf *b, {m} v, bool q);
PN_FN bool eq_{m}({m} a, {m} b);
PN_FN {m} clone_{m}({m} v);
PN_FN void drop_{m}({m} *v);");
                }
            }
            for lists in [true, false] {
                for t in types.iter().filter(|t| matches!(t, Ty::Opt(_) | Ty::User(_) | Ty::List(_) | Ty::Array(..)) && matches!(t, Ty::List(_)) == lists) {
                    self.helpers(t, &mut o);
                }
            }
        }
        o
    }
    fn gaps(&mut self, body: &str, fails: bool, freestanding: bool) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        if fails {
            out.push("fails".into());
        }
        for t in &self.types.clone() {
            out.extend(match t {
                Ty::List(_) | Ty::Array(..) if !freestanding => Some("[T]".into()),
                Ty::Map(..) => Some("Map".into()),
                Ty::Arena(_) => Some("arena".into()),
                Ty::Fn(..) => Some("fn".into()),
                Ty::Task(..) | Ty::Mutex(_) | Ty::Channel(_) | Ty::Atomic => Some("Task".into()),
                Ty::Shared(_) | Ty::Weak(_) => Some("Shared".into()),
                Ty::User(_) if !freestanding && self.x.holds(t) => Some("struct + str".into()),
                _ => None,
            });
        }
        let mut rest = body;
        while let Some(at) = rest.find("pn_") {
            let start = at == 0 || !rest.as_bytes()[at - 1].is_ascii_alphanumeric() && rest.as_bytes()[at - 1] != b'_';
            rest = &rest[at..];
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if start && rest[name.len()..].starts_with('(') && name != "pn_consts" && !BARE.contains(&format!(" {name}(")) {
                out.push(name[3..].trim_end_matches("_start").to_string());
            }
            rest = &rest[name.len()..];
        }
        out.sort();
        out.dedup();
        out
    }
    fn type_defs(&mut self) -> String {
        let types = self.types.clone();
        let mut o = String::new();
        for t in &types {
            let m = self.mangle(t);
            let _ = writeln!(o, "typedef struct {m} {m};");
        }
        for t in &types {
            if let Ty::Fn(p, r) = t {
                let (m, c) = (self.mangle(t), self.cty(r));
                let p: String = p.iter().map(|t| format!(", {}", self.cty(t))).collect();
                let _ = writeln!(o, "struct {m} {{ {c} (*call)(pn_env *{p}); pn_env *env; }};");
            }
            if let Ty::Task(..) | Ty::Mutex(_) | Ty::Channel(_) | Ty::Atomic = t {
                let m = self.mangle(t);
                let held = match t {
                    Ty::Task(..) => "pn_task".to_string(),
                    Ty::Mutex(_) => format!("struct {m}_box"),
                    Ty::Atomic => "pn_atomic".to_string(),
                    _ => "pn_chan".to_string(),
                };
                let _ = writeln!(o, "struct {m} {{ {held} *h; }};");
            }
            if let Ty::List(i) | Ty::Array(i, _) = t {
                let (m, c) = (self.mangle(t), self.cty(i));
                let _ = writeln!(o, "struct {m} {{ {c} *p; int64_t n, cap; }};");
            }
            if let Ty::Arena(i) = t {
                let (m, c) = (self.mangle(t), if **i == Ty::Unit { "int".into() } else { self.cty(i) });
                let _ = writeln!(o, "struct {m} {{ {c} *p; int64_t n, cap; uint64_t id; }};");
            }
            if let Ty::Handle(_) = t {
                let m = self.mangle(t);
                let _ = writeln!(o, "struct {m} {{ uint64_t arena; int64_t i; }};");
            }
            if let Ty::Shared(_) = t {
                let m = self.mangle(t);
                let _ = writeln!(o, "struct {m}_box;\nstruct {m} {{ struct {m}_box *h; }};");
            }
            if let Ty::Weak(i) = t {
                let (m, sm) = (self.mangle(t), self.mangle(&Ty::Shared(i.clone())));
                let _ = writeln!(o, "struct {sm}_box;\nstruct {m} {{ struct {sm}_box *h; }};");
            }
            if let Ty::Map(k, v) = t {
                let (m, k, v) = (self.mangle(t), self.cty(k), self.cty(v));
                let _ = writeln!(o, "struct {m} {{ {k} *k; {v} *v; uint32_t *h, *ix; int64_t n, used, cap; uint64_t mask; }};");
            }
        }
        let mut done: Vec<Ty> = vec![];
        for t in &types {
            self.define(t, &mut done, &mut o);
        }
        for t in &types {
            if let Ty::Shared(i) = t {
                let (m, c) = (self.mangle(t), self.cty(i));
                let _ = writeln!(o, "struct {m}_box {{ int64_t strong, weak; bool lent; {c} v; }};");
            }
        }
        for t in &self.rets.clone() {
            let (m, c) = (self.mangle(t), self.cty(t));
            let v = if *t == Ty::Unit { String::new() } else { format!("{c} v; ") };
            let _ = writeln!(o, "typedef struct {{ bool ok; {v}pn_err e; }} R_{m};");
        }
        o += "PN_FN void show_err(pn_buf *b, pn_err e, bool q);\nPN_FN bool eq_err(pn_err a, pn_err b);\nPN_FN void drop_err(pn_err *e);\n";
        for t in &types {
            let m = self.mangle(t);
            let _ = writeln!(o, "PN_FN void show_{m}(pn_buf *b, {m} v, bool q);\nPN_FN bool eq_{m}({m} a, {m} b);\nPN_FN {m} clone_{m}({m} v);\nPN_FN void drop_{m}({m} *v);");
        }
        for lists in [true, false] {
            for t in types.iter().filter(|t| matches!(t, Ty::List(_)) == lists) {
                self.helpers(t, &mut o);
            }
        }
        let (mut show, mut eq, mut dr) = (String::new(), String::new(), String::new());
        for (d, def) in self.x.defs.iter().enumerate() {
            if matches!(def.kind, DefKind::Enum(_)) && !self.x.open(&Ty::User(d)) {
                let m = self.mangle(&Ty::User(d));
                let _ = write!(show, "case {d}: show_{m}(b, *(const {m} *)e.p, q); break; ");
                let _ = write!(eq, "case {d}: return eq_{m}(*(const {m} *)a.p, *(const {m} *)b.p); ");
                let _ = write!(dr, "case {d}: drop_{m}(({m} *)e->p); break; ");
            }
        }
        let _ = writeln!(o, "PN_FN void show_err(pn_buf *b, pn_err e, bool q) {{ switch (e.type) {{ {show} default: break; }} }}");
        let _ = writeln!(o, "PN_FN bool eq_err(pn_err a, pn_err b) {{ if (a.type != b.type) return false; switch (a.type) {{ {eq} default: return false; }} }}");
        let _ = writeln!(o, "PN_FN void drop_err(pn_err *e) {{ if (!e->p || PN_DOWN(PN_BOX_COUNT(e->p))) return; switch (e->type) {{ {dr} default: break; }} free((char *)e->p - 16); }}");
        for (d, def) in self.x.defs.iter().enumerate() {
            if matches!(def.kind, DefKind::Enum(_)) && !self.x.open(&Ty::User(d)) {
                let m = self.mangle(&Ty::User(d));
                let _ = writeln!(o, "PN_FN {m} open_{m}(pn_err *e) {{ {m} v = PN_NOW(PN_BOX_COUNT(e->p)) == 1 ? PN_TAKE(*({m} *)e->p) : clone_{m}(*({m} *)e->p); drop_err(e); e->p = NULL; return v; }}");
            }
        }
        for t in &self.rets.clone() {
            let m = self.mangle(t);
            let v = if self.x.holds(t) { format!("if (r->ok) drop_{m}(&r->v); else ") } else { "if (!r->ok) ".into() };
            let _ = writeln!(o, "PN_FN void dropr_{m}(R_{m} *r) {{ {v}drop_err(&r->e); }}");
        }
        o += r#"#define PN_ERR(ID, T, ...) ((pn_err){ID, pn_box(&(T)__VA_ARGS__, sizeof(T))})
PN_COLD pn_err pn_io_err(int e, pn_str path) {
  if (e == ENOENT) return PN_ERR(0, T0_IoError, {.tag = 0, .u.c0 = {clone_str(path)}});
  if (e == EACCES || e == EPERM) return PN_ERR(0, T0_IoError, {.tag = 1, .u.c1 = {clone_str(path)}});
  const char *m = e == EILSEQ ? "the file is not UTF-8 text" : strerror(e);
  pn_buf b = {0};
  pn_add(&b, path.p, path.n);
  PN_ADDS(&b, ": ");
  pn_add(&b, m, (int64_t)strlen(m));
  return PN_ERR(0, T0_IoError, {.tag = 2, .u.c2 = {pn_done(&b)}});
}
PN_FN O_i64 pn_find_opt(pn_str s, pn_str t) {
  int64_t i = pn_find(s, t, 0);
  return (O_i64){i >= 0, i < 0 ? 0 : i};
}
PN_FN L_str pn_split(pn_str s, pn_str t) {
  L_str l = {0};
  int64_t i = 0, j;
  if (!t.n) { while (i < s.n) { j = pn_char(s, i); L_str_push(&l, pn_sub(s, i, j)); i = j; } return l; }
  while ((j = pn_find(s, t, i)) >= 0) { L_str_push(&l, pn_sub(s, i, j)); i = j + t.n; }
  L_str_push(&l, pn_sub(s, i, s.n));
  return l;
}
PN_FN L_str pn_lines(pn_str s) {
  L_str l = pn_split(s, PN_S("\n"));
  if (l.p[l.n - 1].n == 0) l.n--;
  for (int64_t i = 0; i < l.n; i++) if (l.p[i].n && l.p[i].p[l.p[i].n - 1] == '\r') l.p[i].n--;
  return l;
}
PN_FN pn_str pn_join(L_str l, pn_str t) {
  pn_buf b = {0};
  for (int64_t i = 0; i < l.n; i++) { if (i) pn_add(&b, t.p, t.n); pn_add(&b, l.p[i].p, l.p[i].n); }
  return pn_done(&b);
}
PN_FN int pn_run_list(L_str a, pn_str in, L_str *out) {
  char **argv = pn_alloc(pn_size(a.n + 1, sizeof(char *)));
  pn_str r[3] = {{0}};
  int64_t code = 0;
  for (int64_t i = 0; i < a.n; i++) argv[i] = pn_cstr(a.p[i]);
  argv[a.n] = NULL;
  int e = pn_run(argv, in, &code, &r[1], &r[2]);
  for (int64_t i = 0; i < a.n; i++) free(argv[i]);
  free(argv);
  if (e) return e;
  pn_buf b = {0};
  show_i64(&b, code, false);
  r[0] = pn_done(&b);
  for (int i = 0; i < 3; i++) L_str_push(out, r[i]);
  return 0;
}
PN_FN int pn_accept_list(int64_t f, L_str *out) {
  pn_str r[4] = {{0}};
  int64_t c = pn_accept(f, r);
  if (c < 0) return (int)-c;
  pn_buf b = {0};
  show_i64(&b, c, false);
  L_str_push(out, pn_done(&b));
  for (int i = 0; i < 4; i++) L_str_push(out, r[i]);
  return 0;
}
PN_FN int pn_receive_list(int64_t id, bool line, L_str *out) {
  pn_str r;
  bool got;
  int e = pn_net_take(id, line, &r, &got);
  if (!e && got) L_str_push(out, r);
  return e;
}
PN_FN int pn_send_bytes_list(int64_t id, L_u8 data) {
  return pn_net_send_raw(id, data.p, data.n);
}
PN_FN int pn_recv_bytes_list(int64_t id, int64_t max, L_u8 *out) {
  if (max <= 0) return 0;
  int64_t cap = max > 65536 ? 65536 : max;
  uint8_t *buf = pn_alloc((size_t)cap);
  int64_t got = 0;
  int e = pn_net_recv_raw(id, cap, buf, cap, &got);
  if (!e && got > 0) {
    out->p = buf;
    out->n = got;
    out->cap = cap;
  } else {
    free(buf);
  }
  return e;
}
PN_FN int pn_read_file_bytes(pn_str path, L_u8 *out) {
  if (memchr(path.p, 0, (size_t)path.n)) return EINVAL;
  FILE *f = pn_open(path, "rb");
  if (!f) return errno;
  int64_t cap = 4096, n = 0;
  uint8_t *buf = pn_alloc((size_t)cap);
  for (;;) {
    if (n + 65536 > cap) {
      while (n + 65536 > cap) cap *= 2;
      buf = realloc(buf, (size_t)cap);
      if (!buf) { fclose(f); return ENOMEM; }
    }
    size_t k = fread(buf + n, 1, 65536, f);
    n += (int64_t)k;
    if (k < 65536) break;
  }
  int e = ferror(f) ? (errno ? errno : EIO) : 0;
  fclose(f);
  if (e) { free(buf); *out = (L_u8){0}; return e; }
  out->p = buf;
  out->n = n;
  out->cap = cap;
  return 0;
}
PN_FN bool pn_bytes_to_str(L_u8 bytes, pn_str *out) {
  if (!pn_valid((pn_str){(const char *)bytes.p, bytes.n, NULL})) return false;
  char *p;
  *out = pn_room(bytes.n, &p);
  if (bytes.n) memcpy(p, bytes.p, (size_t)bytes.n);
  return true;
}
PN_FN int pn_from_list(int64_t id, int64_t wait, L_str *out) {
  pn_str r[3];
  bool got;
  int e = pn_receive_from(id, wait, r, &got);
  if (!e && got) for (int i = 0; i < 3; i++) L_str_push(out, r[i]);
  return e;
}
PN_FN int pn_resolve_list(pn_str host, L_str *out) {
  struct addrinfo *all;
  int e = pn_find_host(host, 0, SOCK_STREAM, &all);
  if (e) return e;
  for (struct addrinfo *a = all; a; a = a->ai_next) {
    char t[64] = {0};
    if (a->ai_family == AF_INET) {
      if (!inet_ntop(AF_INET, &((struct sockaddr_in *)a->ai_addr)->sin_addr, t, sizeof t)) continue;
    } else if (a->ai_family == AF_INET6) {
      if (!inet_ntop(AF_INET6, &((struct sockaddr_in6 *)a->ai_addr)->sin6_addr, t, sizeof t)) continue;
    } else {
      continue;
    }
    int64_t n = (int64_t)strlen(t);
    if (!n) continue;
    bool seen = false;
    for (int64_t i = 0; i < out->n; i++) {
      if (out->p[i].n == n && memcmp(out->p[i].p, t, (size_t)n) == 0) { seen = true; break; }
    }
    if (!seen) L_str_push(out, pn_outside(t, n));
  }
  freeaddrinfo(all);
  return 0;
}
PN_FN L_str pn_args(void) {
  L_str l = {0};
  for (int i = 1; i < pn_argc; i++) L_str_push(&l, pn_outside(pn_argv[i], (int64_t)strlen(pn_argv[i])));
  return l;
}
"#;
        if self.db || self.gpu || self.tls {
            o += include_str!("../runtime/dynamic.h");
            o += "PN_COLD pn_err pn_other_err(pn_str why) { return PN_ERR(0, T0_IoError, {.tag = 2, .u.c2 = {why}}); }\n";
        }
        if self.db {
            o += include_str!("../runtime/sqlite.h");
        }
        if self.gpu {
            o += include_str!("../runtime/gpu.h");
        }
        if self.tls {
            o += include_str!("../runtime/tls.h");
        }
        o
    }
    fn define(&mut self, t: &Ty, done: &mut Vec<Ty>, o: &mut String) {
        if done.contains(t) || !matches!(t, Ty::Opt(_) | Ty::User(_)) {
            return;
        }
        done.push(t.clone());
        let m = self.mangle(t);
        let mut body = String::new();
        match t {
            Ty::Opt(i) => {
                self.define(i, done, o);
                body = format!("bool some; {} v;", self.cty(i));
            }
            Ty::User(d) => match &self.x.defs[*d].kind {
                DefKind::Struct(fs) => {
                    if fs.is_empty() {
                        body = "char none;".into();
                    }
                    for (n, t) in fs {
                        self.define(t, done, o);
                        let _ = write!(body, "{} m_{n}; ", self.cty(t));
                    }
                }
                DefKind::Enum(vs) => {
                    let mut u = String::new();
                    for (i, (_, ts)) in vs.iter().enumerate().filter(|v| !v.1 .1.is_empty()) {
                        u += "struct { ";
                        for (j, t) in ts.iter().enumerate() {
                            self.define(t, done, o);
                            let _ = write!(u, "{} f{j}; ", self.cty(t));
                        }
                        let _ = write!(u, "}} c{i}; ");
                    }
                    body = "int32_t tag; ".into();
                    if !u.is_empty() {
                        let _ = write!(body, "union {{ {u}}} u;");
                    }
                }
            },
            _ => {}
        }
        let mut attrs = String::new();
        if let Ty::User(d) = t {
            for a in &self.x.defs[*d].attrs {
                match a.kind {
                    AttrKind::Packed | AttrKind::Bitfield => attrs.push_str("__attribute__((packed)) "),
                    AttrKind::Align(n) => {
                        let _ = write!(attrs, "__attribute__((aligned({n}))) ");
                    }
                    _ => {}
                }
            }
        }
        let _ = writeln!(o, "struct {attrs}{m} {{ {body} }};");
    }
    fn eq(&self, t: &Ty, a: &str, b: &str) -> String {
        match t {
            Ty::Int(_) | Ty::F32 | Ty::F64 | Ty::Bool => format!("({a} == {b})"),
            _ => format!("eq_{}({a}, {b})", self.mangle(t)),
        }
    }
    fn clone(&self, t: &Ty, a: &str) -> String {
        if self.x.holds(t) { format!("clone_{}({a})", self.mangle(t)) } else { a.into() }
    }
    fn drop(&self, t: &Ty, a: &str) -> String {
        if self.x.holds(t) { format!("drop_{}(&{a});", self.mangle(t)) } else { String::new() }
    }
    fn show(&self, t: &Ty, b: &str, v: &str, q: &str) -> String {
        format!("show_{}({b}, {v}, {q});", self.mangle(t))
    }
    fn raw_html(&self, t: &Ty) -> bool {
        matches!(t, Ty::User(d) if self.x.defs[*d].name == "RawHtml" && self.x.defs[*d].unit == 0)
    }
    fn helpers(&mut self, t: &Ty, o: &mut String) {
        let m = self.mangle(t);
        let (mut show, mut eq, mut cl, mut dr);
        match t {
            Ty::List(i) => {
                let c = self.cty(i);
                let d = if self.x.holds(i) { format!("drop_{}", self.mangle(i)) } else { "PN_KEEP".into() };
                let _ = writeln!(o, "PN_LIST({m}, {c}, {d})");
                let less = match **i {
                    Ty::Int(_) => "PN_LESS_N",
                    Ty::F32 | Ty::F64 => "PN_LESS_F",
                    Ty::Str => "PN_LESS_S",
                    _ => "",
                };
                if !less.is_empty() {
                    let _ = writeln!(o, "PN_SORT({m}, {c}, {less})");
                }
                show = format!("(void)q; PN_ADDS(b, \"[\"); for (int64_t i = 0; i < v.n; i++) {{ if (i) PN_ADDS(b, \", \"); {} }} PN_ADDS(b, \"]\");", self.show(i, "b", "v.p[i]", "true"));
                eq = format!("if (a.n != b.n) return false; for (int64_t i = 0; i < a.n; i++) if (!{}) return false; return true;", self.eq(i, "a.p[i]", "b.p[i]"));
                cl = format!("{m} r = {{pn_alloc(pn_size(v.n, sizeof({c}))), v.n, v.n}}; for (int64_t i = 0; i < v.n; i++) r.p[i] = {}; return r;", self.clone(i, "v.p[i]"));
                dr = format!("{m}_clear(v); pn_free(v->p);");
            }
            Ty::Array(i, _) => {
                let c = self.cty(i);
                let each = if self.x.holds(i) {
                    format!("for (int64_t i = 0; i < v->n; i++) {} ", self.drop(i, "v->p[i]"))
                } else {
                    String::new()
                };
                show = format!("(void)q; PN_ADDS(b, \"[\"); for (int64_t i = 0; i < v.n; i++) {{ if (i) PN_ADDS(b, \", \"); {} }} PN_ADDS(b, \"]\");", self.show(i, "b", "v.p[i]", "true"));
                eq = format!("if (a.n != b.n) return false; for (int64_t i = 0; i < a.n; i++) if (!{}) return false; return true;", self.eq(i, "a.p[i]", "b.p[i]"));
                cl = format!("{m} r = {{pn_alloc(pn_size(v.n, sizeof({c}))), v.n, v.n}}; for (int64_t i = 0; i < v.n; i++) r.p[i] = {}; return r;", self.clone(i, "v.p[i]"));
                dr = format!("{each}pn_free(v->p);");
            }
            Ty::Map(k, i) => {
                let (ck, cv, mk, mv) = (self.cty(k), self.cty(i), self.mangle(k), self.mangle(i));
                let d = |t: &Ty, m: &str| if self.x.holds(t) { format!("drop_{m}") } else { "PN_KEEP".into() };
                let c = |t: &Ty, m: &str| if self.x.holds(t) { format!("clone_{m}") } else { String::new() };
                let hash = if **k == Ty::Str { "hash_str(x)" } else { "hash_num((uint64_t)x)" };
                let _ = writeln!(o, "#define {m}_HASH(x) {hash}");
                let _ = writeln!(o, "#define {m}_EQ(a, b) {}", self.eq(k, "a", "b"));
                let _ = writeln!(o, "PN_MAP({m}, {ck}, {cv}, L_{mk}, L_{mv}, {}, {}, {}, {}, show_{mk})", d(k, &mk), d(i, &mv), c(k, &mk), c(i, &mv));
                show = format!("(void)q; bool c = false; PN_ADDS(b, \"{{\"); for (int64_t i = 0; i < v.used; i++) if (v.h[i]) {{ if (c) PN_ADDS(b, \", \"); c = true; {} PN_ADDS(b, \": \"); {} }} PN_ADDS(b, \"}}\");", self.show(k, "b", "v.k[i]", "true"), self.show(i, "b", "v.v[i]", "true"));
                eq = format!("if (a.n != b.n) return false; for (int64_t i = 0; i < a.used; i++) if (a.h[i]) {{ int64_t j = {m}_find(b, a.k[i]); if (j < 0 || !{}) return false; }} return true;", self.eq(i, "a.v[i]", "b.v[j]"));
                cl = format!("{m} r = {{0}}; for (int64_t i = 0; i < v.used; i++) if (v.h[i]) {m}_set(&r, {}, {}); return r;", self.clone(k, "v.k[i]"), self.clone(i, "v.v[i]"));
                dr = format!("{m}_clear(v); free(v->k); free(v->v); free(v->h); free(v->ix);");
            }
            Ty::Task(i, errs) => {
                let c = self.cty(i);
                if *errs.as_ref() != Errs::No {
                    let r = self.rty(i);
                    let good = if **i == Ty::Unit { String::new() } else { format!("r.v = {};", self.clone(i, "s.v")) };
                    let _ = writeln!(o, "PN_FN {r} {m}_wait({m} k) {{ pn_wait(k.h); const {r} *held = k.h->out; {r} s = *held; {r} r = {{.ok = s.ok}}; if (s.ok) {{ {good} }} else r.e = clone_err(s.e); return r; }}");
                } else if **i != Ty::Unit {
                    let _ = writeln!(o, "PN_FN {c} {m}_wait({m} k) {{ pn_wait(k.h); return {}; }}", self.clone(i, &format!("(*({c} *)k.h->out)")));
                } else {
                    let _ = writeln!(o, "PN_FN void {m}_wait({m} k) {{ pn_wait(k.h); }}");
                }
                show = "(void)v; (void)q; PN_ADDS(b, \"task\");".into();
                eq = "return a.h == b.h;".into();
                cl = "if (v.h) PN_UP(v.h->rc); return v;".into();
                dr = "pn_task_release(v->h);".into();
            }
            Ty::Mutex(i) => {
                let c = self.cty(i);
                let inside = if self.x.holds(i) { self.drop(i, "v->h->v") } else { String::new() };
                let old = if self.x.holds(i) { self.drop(i, "old") } else { "(void)old;".into() };
                let copy = self.clone(i, "m.h->v");
                let _ = writeln!(o, "struct {m}_box {{ pn_mutex head; {c} v; }};");
                let _ = writeln!(o, "PN_FN {m} {m}_new({c} v) {{ struct {m}_box *h = pn_alloc(sizeof *h); h->head = (pn_mutex){{.rc = 1}}; pn_lock_init(&h->head.lock); h->v = v; return ({m}){{h}}; }}");
                let _ = writeln!(o, "PN_FN {c} {m}_get(int line, {m} m) {{ pn_mutex_take(line, &m.h->head); {c} v = {copy}; pn_mutex_give(&m.h->head); return v; }}");
                let _ = writeln!(o, "PN_FN void {m}_set(int line, {m} m, {c} v) {{ pn_mutex_take(line, &m.h->head); {c} old = m.h->v; m.h->v = v; pn_mutex_give(&m.h->head); {old} }}");
                show = "(void)v; (void)q; PN_ADDS(b, \"mutex\");".into();
                eq = "return a.h == b.h;".into();
                cl = "if (v.h) PN_UP(v.h->head.rc); return v;".into();
                dr = format!("if (!v->h || PN_DOWN(v->h->head.rc)) return; {inside} pn_lock_end(&v->h->head.lock); free(v->h);");
            }
            Ty::Channel(i) => {
                let c = self.cty(i);
                let maybe = Ty::Opt(i.clone());
                let o_t = self.cty(&maybe);
                let inside = if self.x.holds(i) { format!("for (int64_t i = 0; i < v->h->n; i++) {{ {c} *at = pn_chan_at(v->h, i); {} }}", self.drop(i, "(*at)")) } else { String::new() };
                let drop_v = if self.x.holds(i) { self.drop(i, "v") } else { String::new() };
                let send_body = if drop_v.is_empty() { "(void)pn_chan_send(line, m.h, &v);".into() } else { format!("if (!pn_chan_send(line, m.h, &v)) {{ {drop_v} }}") };
                let _ = writeln!(o, "PN_FN {m} {m}_new(int line, int64_t cap) {{ return ({m}){{pn_chan_new(line, cap, sizeof({c}))}}; }}");
                let _ = writeln!(o, "PN_FN void {m}_send(int line, {m} m, {c} v) {{ {send_body} }}");
                let _ = writeln!(o, "PN_FN {o_t} {m}_recv({m} m) {{ {o_t} r = {{0}}; r.some = pn_chan_recv(m.h, &r.v); return r; }}");
                show = "(void)v; (void)q; PN_ADDS(b, \"channel\");".into();
                eq = "return a.h == b.h;".into();
                cl = "if (v.h) PN_UP(v.h->rc); return v;".into();
                dr = format!("if (!v->h || PN_DOWN(v->h->rc)) return; {inside} pn_chan_end(v->h);");
            }
            Ty::Atomic => {
                show = "(void)v; (void)q; PN_ADDS(b, \"atomic\");".into();
                eq = "return a.h == b.h;".into();
                cl = "if (v.h) PN_UP(v.h->rc); return v;".into();
                dr = "pn_atomic_release(v->h);".into();
            }
            Ty::Handle(_) => {
                show = "(void)v; (void)q; PN_ADDS(b, \"handle\");".into();
                eq = "return a.arena == b.arena && a.i == b.i;".into();
                cl = "return v;".into();
                dr = "(void)v;".into();
            }
            Ty::Shared(i) => {
                let c = self.cty(i);
                let wm = self.mangle(&Ty::Weak(i.clone()));
                let inside = if self.x.holds(i) { self.drop(i, "h->v") } else { String::new() };
                let old = if self.x.holds(i) { self.drop(i, "old") } else { "(void)old;".into() };
                let copy = self.clone(i, "s.h->v");
                let _ = writeln!(o, "PN_FN {m} {m}_new({c} v) {{ struct {m}_box *h = pn_alloc(sizeof *h); *h = (struct {m}_box){{.strong = 1, .weak = 1, .lent = false, .v = v}}; return ({m}){{h}}; }}");
                let _ = writeln!(o, "PN_FN {c} {m}_get(int line, {m} s) {{ if (PN_RARE(s.h->lent)) pn_panic(line, \"this `Shared` value is already borrowed by `with`\"); return {copy}; }}");
                let _ = writeln!(o, "PN_FN void {m}_set(int line, {m} s, {c} v) {{ if (PN_RARE(s.h->lent)) pn_panic(line, \"this `Shared` value is already borrowed by `with`\"); {c} old = s.h->v; s.h->v = v; {old} }}");
                let _ = writeln!(o, "PN_FN {wm} {m}_weak({m} s) {{ if (s.h) PN_UP(s.h->weak); return ({wm}){{s.h}}; }}");
                show = format!(
                    "(void)q; if (!v.h) {{ PN_ADDS(b, \"Shared(<empty>)\"); return; }} if (pn_show_seen(v.h)) {{ PN_ADDS(b, \"Shared(<cycle>)\"); return; }} if (v.h->lent) {{ PN_ADDS(b, \"Shared(<borrowed>)\"); return; }} pn_show_push(v.h); PN_ADDS(b, \"Shared(\"); {} PN_ADDS(b, \")\"); pn_show_pop();",
                    self.show(i, "b", "v.h->v", "true")
                );
                eq = if self.x.has_shared_cycle(t) {
                    "return a.h == b.h;".into()
                } else {
                    format!("if (a.h == b.h) return true; if (!a.h || !b.h) return false; return {};", self.eq(i, "a.h->v", "b.h->v"))
                };
                cl = "if (v.h) PN_UP(v.h->strong); return v;".into();
                dr = format!("struct {m}_box *h = v->h; v->h = NULL; if (!h || PN_DOWN(h->strong)) return; {inside} if (PN_DOWN(h->weak) == 0) free(h);");
            }
            Ty::Weak(i) => {
                let sm = self.mangle(&Ty::Shared(i.clone()));
                let om = self.mangle(&Ty::Opt(Box::new(Ty::Shared(i.clone()))));
                let _ = writeln!(o, "PN_FN {om} {m}_upgrade({m} w) {{ {om} r = {{0}}; if (w.h && PN_NOW(w.h->strong) > 0) {{ PN_UP(w.h->strong); r.some = true; r.v = ({sm}){{w.h}}; }} return r; }}");
                show = "(void)q; if (v.h && PN_NOW(v.h->strong) > 0) PN_ADDS(b, \"weak\"); else PN_ADDS(b, \"weak(gone)\");".into();
                eq = "return a.h == b.h;".into();
                cl = "if (v.h) PN_UP(v.h->weak); return v;".into();
                dr = format!("struct {sm}_box *h = v->h; v->h = NULL; if (!h || PN_DOWN(h->weak)) return; free(h);");
            }
            Ty::Arena(i) => {
                if **i != Ty::Unit {
                    let (c, hm) = (self.cty(i), self.cty(&Ty::Handle(i.clone())));
                    let _ = writeln!(o, "PN_FN {hm} {m}_add({m} *a, {c} v) {{ if (a->n == a->cap) a->p = pn_grow(a->p, &a->cap, sizeof({c})); int64_t i = a->n++; a->p[i] = v; return ({hm}){{a->id, i}}; }}");
                }
                let each = if **i != Ty::Unit && self.x.holds(i) {
                    format!("for (int64_t i = 0; i < v->n; i++) {} ", self.drop(i, "v->p[i]"))
                } else {
                    String::new()
                };
                show = "(void)v; (void)q; PN_ADDS(b, \"arena\");".into();
                eq = "return a.id == b.id;".into();
                cl = "return v;".into();
                dr = format!("{each}free(v->p);");
            }
            Ty::Fn(..) => {
                show = "(void)v; (void)q; PN_ADDS(b, \"fn\");".into();
                eq = "return a.call == b.call && a.env == b.env;".into();
                cl = "if (v.env) PN_UP(v.env->rc); return v;".into();
                dr = "if (v->env && PN_DOWN(v->env->rc) == 0) v->env->drop(v->env);".into();
            }
            Ty::Opt(i) => {
                show = format!("if (v.some) {{ {} }} else PN_ADDS(b, \"None\");", self.show(i, "b", "v.v", "q"));
                eq = format!("return a.some == b.some && (!a.some || {});", self.eq(i, "a.v", "b.v"));
                cl = format!("if (v.some) v.v = {}; return v;", self.clone(i, "v.v"));
                dr = format!("(void)v; {}", if self.x.holds(i) { format!("if (v->some) {}", self.drop(i, "v->v")) } else { String::new() });
            }
            Ty::User(d) => match &self.x.defs[*d].kind {
                DefKind::Struct(fs) => {
                    let tup = self.x.defs[*d].tuple;
                    let open = if tup { "(".into() } else { format!("{} {{", self.x.defs[*d].name) };
                    let close = if tup { ")" } else { " }" };
                    show = format!("(void)q; (void)v; PN_ADDS(b, \"{open}\");");
                    eq = "(void)a; (void)b; return true".into();
                    cl = String::new();
                    dr = "(void)v; ".into();
                    for (i, (n, t)) in fs.iter().enumerate() {
                        let sep = if tup { if i > 0 { ", " } else { "" }.into() } else { format!("{} {n}: ", if i > 0 { "," } else { "" }) };
                        let add = if sep.is_empty() { String::new() } else { format!(" PN_ADDS(b, \"{sep}\");") };
                        let _ = write!(show, "{add} {}", self.show(t, "b", &format!("v.m_{n}"), "true"));
                        let _ = write!(eq, " && {}", self.eq(t, &format!("a.m_{n}"), &format!("b.m_{n}")));
                        let _ = write!(cl, "v.m_{n} = {}; ", self.clone(t, &format!("v.m_{n}")));
                        dr += &self.drop(t, &format!("v->m_{n}"));
                    }
                    let _ = write!(show, " PN_ADDS(b, \"{close}\");");
                    eq += ";";
                    cl += "return v;";
                }
                DefKind::Enum(vs) => {
                    show = "(void)q; switch (v.tag) {".into();
                    eq = "if (a.tag != b.tag) return false; switch (a.tag) {".into();
                    cl = "switch (v.tag) {".into();
                    dr = "switch (v->tag) {".into();
                    for (i, (n, ts)) in vs.iter().enumerate() {
                        let _ = write!(show, " case {i}: PN_ADDS(b, \"{n}\");");
                        if !ts.is_empty() {
                            show += " PN_ADDS(b, \"(\");";
                            let _ = write!(eq, " case {i}: return true");
                            let _ = write!(cl, " case {i}:");
                            let _ = write!(dr, " case {i}:");
                            for (j, t) in ts.iter().enumerate() {
                                let f = format!("u.c{i}.f{j}");
                                if j > 0 {
                                    show += " PN_ADDS(b, \", \");";
                                }
                                let _ = write!(show, " {}", self.show(t, "b", &format!("v.{f}"), "true"));
                                let _ = write!(eq, " && {}", self.eq(t, &format!("a.{f}"), &format!("b.{f}")));
                                let _ = write!(cl, " v.{f} = {};", self.clone(t, &format!("v.{f}")));
                                dr += &self.drop(t, &format!("v->{f}"));
                            }
                            show += " PN_ADDS(b, \")\");";
                            eq += ";";
                            cl += " break;";
                            dr += " break;";
                        }
                        show += " break;";
                    }
                    show += " default: break; }";
                    eq += " default: return true; }";
                    cl += " default: break; } return v;";
                    dr += " default: break; }";
                }
            },
            _ => return,
        }
        let _ = writeln!(o, "PN_FN void show_{m}(pn_buf *b, {m} v, bool q) {{ {show} }}\nPN_FN bool eq_{m}({m} a, {m} b) {{ {eq} }}\nPN_FN {m} clone_{m}({m} v) {{ {cl} }}\nPN_FN void drop_{m}({m} *v) {{ {dr} }}");
    }
    fn header(&mut self, f: Option<&Func>) -> String {
        let (n, x) = (self.copy, self.x);
        let s = &x.sigs[x.copies[n].0];
        let ps: Vec<String> = s
            .params
            .iter()
            .enumerate()
            .map(|(i, (m, _, t))| {
                let t = &self.at(t);
                let c = self.cty(t);
                let n = f.map(|f| self.var(self.x.binders[&f.params[i].name.id])).unwrap_or_default();
                let p = if *m == Mode::Mut { "*" } else if f.is_some() && *m == Mode::Take && self.x.holds(t) { "p_" } else { "" };
                format!("{c} {p}{n}{}", if f.is_some() { " __attribute__((unused))" } else { "" })
            })
            .collect();
        let ret = self.at(&s.ret);
        let r = if s.errs == Errs::No { self.cty(&ret) } else { self.rty(&ret) };
        let no_mangle = s.attrs.iter().any(|a| matches!(a.kind, AttrKind::NoMangle));
        let mut attr_str = String::new();
        for a in &s.attrs {
            match &a.kind {
                AttrKind::Align(al) => {
                    let _ = write!(attr_str, "__attribute__((aligned({al}))) ");
                }
                AttrKind::Interrupt => attr_str.push_str("PN_INTERRUPT "),
                AttrKind::Section(sec) => attr_str.push_str(&section_attr(sec, false)),
                _ => {}
            }
        }
        let prefix = if no_mangle { "" } else { "PN_FN " };
        let sym = fn_symbol(s, n);
        let is_isr = s.attrs.iter().any(|a| matches!(a.kind, AttrKind::Interrupt));
        format!("{attr_str}{prefix}{r} {sym}({})", if ps.is_empty() { if is_isr { "PN_ISR_VOID".into() } else { "void".into() } } else { ps.join(", ") })
    }
    fn var(&self, v: usize) -> String {
        let name = &self.x.vars[v].name;
        if self.debug { format!("{name}_{v}") } else { format!("v{v}_{name}") }
    }
    fn declare(&mut self, id: Id, val: &str, owned: bool) {
        let v = self.x.binders[&id];
        let t = self.x.vars[v].ty.clone();
        if t == Ty::Bad {
            return;
        }
        let t = self.at(&t);
        let n = self.var(v);
        let d = if owned { self.owner(&t, &n) } else { format!("{} {n}", self.cty(&t)) };
        e!(self, "{d} = {val}; (void){n};");
    }
    fn close(&mut self, from: usize, owned: usize, before: &str, after: &str) -> bool {
        if self.owned == owned {
            return false;
        }
        self.out.insert_str(from, &format!("{before}{{ "));
        e!(self, "{after}}}");
        true
    }
    fn simple(&mut self, e: &Expr) -> String {
        let (from, owned, t) = (self.out.len(), self.owned, self.full(e));
        self.busy = self.busy(e);
        let v = self.expr(e);
        if self.x.never_as.contains_key(&e.id) || self.owned == owned {
            return v;
        }
        let (c, n) = (self.cty(&t), self.tmp());
        self.close(from, owned, &format!("{c} {n}; "), &format!("{n} = {v}; "));
        n
    }
    fn busy(&self, e: &Expr) -> bool {
        let gives = |e: &Expr| matches!(e.kind, EK::Name(_)) && self.x.types.get(&e.id).is_some_and(|t| !self.x.copy(&self.at(t)));
        let mut y = match &e.kind {
            EK::Call(..) => match self.x.callee.get(&e.id) {
                Some(Callee::Fn(k, _)) => self.x.sigs[*k].params.iter().any(|p| p.0 != Mode::Read),
                Some(Callee::Method(n, c)) => *c || n == "set",
                Some(Callee::Builtin(n)) => n == "shared.new",
                _ => false,
            },
            EK::Match(_, arms) => arms.iter().any(|a| match &a.body {
                ArmBody::Block(_) => true,
                ArmBody::Expr(e) => gives(e),
            }),
            EK::Struct(_, fs) => fs.iter().any(|f| gives(&f.1)),
            EK::Tuple(es) => es.iter().any(gives),
            EK::Variant(_, _, Some(a)) => a.iter().any(|a| gives(&a.expr)),
            EK::List(v) => v.iter().any(gives),
            EK::Repeat(v, _) => gives(v),
            EK::MapOf(v) => v.iter().any(|(k, v)| gives(k) || gives(v)),
            _ => false,
        };
        crate::moves::children(e, &mut |c| y = y || self.busy(c));
        y
    }

    fn collect_target(&self, target: &Target, t: &Ty, path: String, out: &mut Vec<(Id, String, Ty)>) {
        match target {
            Target::One(n) => out.push((n.id, path, t.clone())),
            Target::Tuple(items, _) => {
                let fs = match t {
                    Ty::User(d) => match &self.x.defs[*d].kind {
                        DefKind::Struct(fs) => Some(fs),
                        _ => None,
                    },
                    _ => None,
                };
                for (i, item) in items.iter().enumerate() {
                    let ft = fs.and_then(|fs| fs.get(i)).map(|f| f.1.clone()).unwrap_or(Ty::Bad);
                    self.collect_target(item, &ft, format!("{path}.m_{i}"), out);
                }
            }
        }
    }
    fn stmts(&mut self, b: &Block) {
        let mark = self.defers.len();
        for s in &b.stmts {
            self.stmt(s);
        }
        self.run_defers(mark);
        self.defers.truncate(mark);
    }
    fn run_defers(&mut self, mark: usize) {
        for i in (mark..self.defers.len()).rev() {
            let b = self.defers[i].clone();
            let kept = self.defers.split_off(i);
            let busy = self.busy;
            self.block(&b);
            self.busy = busy;
            self.defers.extend(kept);
        }
    }
    fn give_back(&mut self, value: &str) {
        if self.defers.is_empty() {
            e!(self, "return {value};");
            return;
        }
        let held = self.tmp();
        e!(self, "{{ __auto_type {held} = {value};");
        self.run_defers(0);
        e!(self, "return {held}; }}");
    }
    fn block(&mut self, b: &Block) {
        self.emit("{");
        self.stmts(b);
        if self.debug {
            self.mark(Span::new(b.span.hi - 1, b.span.hi));
        }
        self.emit("}");
    }
    fn fail_with(&mut self, err: &str, s: Span) {
        self.emit("{");
        if self.ctx == Ctx::Test {
            for sc in self.scopes.clone().iter().rev() {
                e!(self, "pn_scope_cancel(&{sc}); pn_scope_end(&{sc});");
            }
            let l = self.line(s);
            e!(self, "{{ pn_buf b = {{0}}; show_err(&b, {err}, false); pn_str s = pn_done(&b); pn_panic({l}, \"failed with error: %.*s\", (int)s.n, s.p); }}");
        } else {
            for sc in self.scopes.clone().iter().rev() {
                e!(self, "pn_scope_cancel(&{sc});");
            }
            let t = self.ret.clone();
            let r = self.rty(&t);
            self.give_back(&format!("({r}){{.ok = false, .e = {err}}}"));
        }
        self.emit("}");
    }
    fn unbox(&mut self, id: Id, r: &str) {
        let t = self.at(&self.x.vars[self.x.binders[&id]].ty);
        let v = if let Ty::User(_) = t { format!("open_{}(&{r}.e)", self.cty(&t)) } else { format!("PN_TAKE({r}.e)") };
        self.declare(id, &v, true);
    }
    fn stmt(&mut self, s: &Stmt) {
        if !matches!(s.kind, SK::Block(_) | SK::Unsafe(_) | SK::Scope(_)) {
            self.mark(s.span);
        }
        match &s.kind {
            SK::Let { target, value, handler, .. } => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = self.busy(value);
                let t = match handler {
                    None => self.full(value),
                    Some(Handler::Catch(..)) => self.ty(value),
                    Some(Handler::Else(_)) => match self.ty(value) {
                        Ty::Opt(t) => *t,
                        t => t,
                    },
                };
                let v = match handler {
                    None => self.own(value),
                    Some(Handler::Catch(n, b)) => {
                        let r = self.raw(value);
                        e!(self, "if (PN_RARE(!{r}.ok)) {{");
                        self.unbox(n.id, &r);
                        self.block(b);
                        self.emit("}");
                        self.taken(&t, &format!("{r}.v"))
                    }
                    Some(Handler::Else(b)) => {
                        let o = self.full(value);
                        let v = self.own(value);
                        let v = self.keep(&o, &v);
                        let v = self.text(v);
                        e!(self, "if (!{v}.some)");
                        self.block(b);
                        self.taken(&t, &format!("{v}.v"))
                    }
                };
                if t == Ty::Never {
                    self.close(from, owned, "", "");
                    return;
                }
                match target {
                    Target::One(name) => {
                        let var = self.x.binders[&name.id];
                        if self.x.vars[var].ty == Ty::Bad {
                            self.close(from, owned, "", "");
                            return;
                        }
                        let n = self.var(var);
                        if self.owned == owned {
                            self.declare(name.id, &v, true);
                        } else {
                            let d = self.owner(&t, &n);
                            let zero = if self.x.holds(&t) { " = {0}" } else { "" };
                            self.close(from, owned, &format!("{d}{zero}; "), &format!("{n} = {v}; "));
                            e!(self, "(void){n};");
                        }
                    }
                    Target::Tuple(..) => {
                        let mut leaves = vec![];
                        self.collect_target(target, &t, String::new(), &mut leaves);
                        let kept = self.keep(&t, &v);
                        let tmp = self.text(kept);
                        if self.owned == owned {
                            for (id, path, _) in leaves {
                                self.declare(id, &format!("{tmp}{path}"), true);
                            }
                        } else {
                            let mut before = String::new();
                            let mut after = String::new();
                            let mut names = vec![];
                            for (id, path, ft) in leaves {
                                let var = self.x.binders[&id];
                                if self.x.vars[var].ty == Ty::Bad {
                                    continue;
                                }
                                let n = self.var(var);
                                let d = self.owner(&ft, &n);
                                let zero = if self.x.holds(&ft) { " = {0}" } else { "" };
                                let _ = write!(before, "{d}{zero}; ");
                                let val = self.taken(&ft, &format!("{tmp}{path}"));
                                let _ = write!(after, "{n} = {val}; ");
                                names.push(n);
                            }
                            self.close(from, owned, &before, &after);
                            for n in names {
                                e!(self, "(void){n};");
                            }
                        }
                    }
                }
            }
            SK::Try(value, n, b) => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = self.busy(value);
                let r = self.raw(value);
                e!(self, "if (PN_RARE(!{r}.ok)) {{");
                self.unbox(n.id, &r);
                self.block(b);
                self.emit("}");
                self.close(from, owned, "", "");
            }
            SK::Assign(l, op, r) => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = self.busy(r) || self.busy(l);
                let t = self.ty(l);
                let v = self.own(r);
                if let (EK::Index(b, k), None) = (&l.kind, op) {
                    if let mt @ Ty::Map(kt, _) = &self.ty(b) {
                        let (v, m) = (self.settle(&t, &v), self.place(b));
                        let k = self.own(k);
                        let k = self.settle(kt, &k);
                        let (v, k) = (self.taken(&t, &v), self.taken(kt, &k));
                        e!(self, "{}_set(&{m}, {k}, {v});", self.mangle(mt));
                        self.close(from, owned, "", "");
                        return;
                    }
                }
                match op {
                    None if self.x.holds(&t) => {
                        let v = self.settle(&t, &v);
                        let p = self.place(l);
                        let d = self.drop(&t, &p);
                        e!(self, "{d} {p} = PN_TAKE({v});");
                    }
                    None => {
                        let p = self.place(l);
                        e!(self, "{p} = {v};");
                    }
                    Some(op) => {
                        let p = self.place(l);
                        let a = self.put(&t, &p);
                        let n = self.arith(op, &t, &a, &v, &t, s.span);
                        e!(self, "{p} = {n};");
                    }
                }
                self.close(from, owned, "", "");
            }
            SK::Expr(e) => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = self.busy(e);
                if self.x.errs.contains_key(&e.id) {
                    let v = self.raw(e);
                    e!(self, "(void){v};");
                } else {
                    let v = self.expr(e);
                    if !v.is_empty() {
                        e!(self, "(void){v};");
                    }
                }
                self.close(from, owned, "", "");
            }
            SK::Return(e) => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = e.as_ref().is_some_and(|e| self.busy(e));
                let v = e.as_ref().map(|e| self.own(e));
                match (self.ctx, v) {
                    (Ctx::Fails, v) => {
                        let t = self.ret.clone();
                        let r = self.rty(&t);
                        self.give_back(&format!("({r}){{.ok = true{}}}", v.map(|v| format!(", .v = {v}")).unwrap_or_default()));
                    }
                    (_, Some(v)) => self.give_back(&v),
                    _ => {
                        self.run_defers(0);
                        self.emit("return;");
                    }
                }
                self.close(from, owned, "", "");
            }
            SK::Fail(e) => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = self.busy(e);
                let v = self.own(e);
                let r = match self.ty(e) {
                    Ty::User(d) => {
                        let v = self.put(&Ty::User(d), &v);
                        format!("((pn_err){{{d}, pn_box(&{v}, sizeof {v})}})")
                    }
                    _ => v,
                };
                self.fail_with(&r, s.span);
                self.close(from, owned, "", "");
            }
            SK::Break | SK::Continue => {
                let mark = self.marks.last().copied().unwrap_or(0);
                self.run_defers(mark);
                self.emit(if matches!(s.kind, SK::Break) { "break;" } else { "continue;" });
            }
            SK::Defer(b) => self.defers.push(b.clone()),
            SK::While(..) | SK::For(..) if self.marks.last() != Some(&self.defers.len()) => {
                self.marks.push(self.defers.len());
                self.stmt(s);
                self.marks.pop();
            }
            SK::If(c, b, el) => {
                let c = self.simple(c);
                e!(self, "if ({c})");
                self.block(b);
                if let Some(el) = el {
                    self.emit("else {");
                    self.stmt(el);
                    self.emit("}");
                }
            }
            SK::Block(b) | SK::Unsafe(b) => self.block(b),
            SK::Scope(b) => {
                let scope = self.tmp();
                self.threads = true;
                self.emit("{");
                e!(self, "pn_scope {scope} PN_OWN(pn_scope_end) = {{0}}; pn_scope_begin(&{scope});");
                self.scopes.push(scope);
                self.stmts(b);
                self.scopes.pop();
                self.emit("}");
            }
            SK::Arena(name, b) => {
                let v = self.x.binders[&name.id];
                let t = self.at(&self.x.vars[v].ty);
                let (c, m, vn) = (self.cty(&t), self.mangle(&t), self.var(v));
                self.emit("{");
                e!(self, "{c} {vn} PN_OWN(drop_{m}) = {{.id = pn_arena_id()}}; (void){vn};");
                self.stmts(b);
                self.emit("}");
            }
            SK::While(c, b) => {
                self.emit("while (true) {");
                let c = self.simple(c);
                e!(self, "if (!{c}) break;");
                self.block(b);
                self.emit("}");
            }
            SK::For(n, second, e, b) => {
                let i = self.tmp();
                let (from, owned) = (self.out.len(), self.owned);
                if let EK::Range(a, z) = &e.kind {
                    let t = self.at(&self.x.vars[self.x.binders[&n.id]].ty);
                    let c = self.cty(&t);
                    let a = self.simple(a);
                    let z = self.simple(z);
                    e!(self, "for ({c} {i} = {a}; {i} < {z}; {i}++) {{");
                    self.declare(n.id, &i, false);
                } else {
                    self.busy = self.busy(e);
                    let v = self.lower(e, false);
                    let held = matches!(v, V::Own(_));
                    let lt = self.ty(e);
                    let l = match v {
                        V::Ref(l) => self.put(&lt, &l),
                        v => self.text(v),
                    };
                    let mut names: Vec<(Id, String)> = vec![];
                    if let Ty::Map(..) = lt {
                        e!(self, "for (int64_t {i} = 0; {i} < {l}.used; {i}++) {{");
                        e!(self, "if (!{l}.h[{i}]) continue;");
                        names.push((n.id, format!("{l}.k[{i}]")));
                        names.extend(second.iter().map(|s| (s.id, format!("{l}.v[{i}]"))));
                    } else {
                        e!(self, "for (int64_t {i} = 0; {i} < {l}.n; {i}++) {{");
                        if let Some(s) = second {
                            self.declare(n.id, &i, false);
                            names.push((s.id, format!("{l}.p[{i}]")));
                        } else {
                            names.push((n.id, format!("{l}.p[{i}]")));
                        }
                    }
                    for (id, x) in names {
                        let var = self.x.binders[&id];
                        if held && self.x.vars[var].owned {
                            let it = self.at(&self.x.vars[var].ty);
                            let x = self.taken(&it, &x);
                            self.declare(id, &x, true);
                        } else {
                            self.declare(id, &x, false);
                        }
                    }
                }
                self.block(b);
                self.emit("}");
                self.close(from, owned, "", "");
            }
            SK::Assert(e, None) => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = self.busy(e);
                let l = self.line(s.span);
                let text = lit(&format!("assert failed: {}", self.src.slice(e.span).split_whitespace().collect::<Vec<_>>().join(" ")));
                if let EK::Bin(op @ ("==" | "!=" | "<" | "<=" | ">" | ">="), a, b) = &e.kind {
                    let (va, vb) = (self.expr(a), self.expr(b));
                    let t = self.full(a);
                    let c = self.compare(op, &t, &va, &vb);
                    let (sa, sb) = (self.show(&t, "&b", &va, "true"), self.show(&t, "&b", &vb, "true"));
                    e!(self, "if (PN_RARE(!{c})) {{ pn_buf b = {{0}}; PN_ADDS(&b, {text} \"\\n      left:  \"); {sa} PN_ADDS(&b, \"\\n      right: \"); {sb} pn_str s = pn_done(&b); pn_panic({l}, \"%.*s\", (int)s.n, s.p); }}");
                } else {
                    let v = self.expr(e);
                    e!(self, "if (PN_RARE(!{v})) pn_panic({l}, \"%s\", {text});");
                }
                self.close(from, owned, "", "");
            }
            SK::Assert(e, Some(p)) => {
                let (from, owned) = (self.out.len(), self.owned);
                self.busy = self.busy(e);
                let l = self.line(s.span);
                let r = self.raw(e);
                e!(self, "if ({r}.ok) pn_panic({l}, \"this call was expected to fail, but it succeeded\");");
                let (mut tests, mut binds) = (vec![], vec![]);
                self.pat(p, &format!("{r}.e"), &Ty::AnyErr, &mut tests, &mut binds);
                if !tests.is_empty() {
                    e!(self, "if (!({})) {{ pn_buf b = {{0}}; show_err(&b, {r}.e, false); pn_str s = pn_done(&b); pn_panic({l}, \"it failed with a different error: %.*s\", (int)s.n, s.p); }}", tests.join(" && "));
                }
                self.close(from, owned, "", "");
            }
        }
    }

    fn full(&self, e: &Expr) -> Ty {
        let t = self.ty(e);
        if self.x.wrap.contains(&e.id) { Ty::Opt(Box::new(t)) } else { t }
    }
    fn text(&self, v: V) -> String {
        match v {
            V::Plain(s) | V::Ref(s) | V::Own(s) => s,
        }
    }
    fn settle(&mut self, t: &Ty, v: &str) -> String {
        let v = self.keep(t, v);
        self.text(v)
    }
    fn taken(&self, t: &Ty, v: &str) -> String {
        if self.x.holds(t) { format!("PN_TAKE({v})") } else { v.into() }
    }
    fn expr(&mut self, e: &Expr) -> String {
        let t = self.ty(e);
        let v = self.lower(e, false);
        if let Some(t) = self.x.never_as.get(&e.id) {
            let t = self.at(t);
            return if t == Ty::Unit { String::new() } else { format!("(({}){{0}})", self.cty(&t)) };
        }
        let v = self.text(v);
        if self.x.wrap.contains(&e.id) {
            return format!("(({}){{true, {v}}})", self.cty(&Ty::Opt(Box::new(t))));
        }
        v
    }
    fn own(&mut self, e: &Expr) -> String {
        self.given(e, true)
    }
    fn given(&mut self, e: &Expr, take: bool) -> String {
        let t = self.ty(e);
        let v = self.lower(e, take);
        if let Some(t) = self.x.never_as.get(&e.id) {
            let t = self.at(t);
            return if t == Ty::Unit { String::new() } else { format!("(({}){{0}})", self.cty(&t)) };
        }
        let v = match v {
            V::Plain(s) => s,
            V::Own(s) => format!("PN_TAKE({s})"),
            V::Ref(s) => {
                let name = matches!(e.kind, EK::Name(_)) && matches!(self.x.names.get(&e.id), Some(Res::Local(_)));
                let v = if take && name && !self.x.copy(&t) { format!("PN_TAKE({s})") } else { self.clone(&t, &s) };
                if self.busy {
                    let v = self.settle(&t, &v);
                    format!("PN_TAKE({v})")
                } else {
                    v
                }
            }
        };
        if self.x.wrap.contains(&e.id) {
            return format!("(({}){{true, {v}}})", self.cty(&Ty::Opt(Box::new(t))));
        }
        v
    }
    fn place(&mut self, e: &Expr) -> String {
        if let Some(Res::Const(c)) = self.x.names.get(&e.id) {
            return format!("C{c}");
        }
        match &e.kind {
            EK::Name(_) => match self.x.names[&e.id] {
                Res::Local(v) if self.x.vars[v].by_ref => format!("(*{})", self.var(v)),
                Res::Local(v) => self.var(v),
                Res::Const(c) => format!("C{c}"),
            },
            EK::Field(b, f) => format!("{}.m_{}", self.place(b), f.name),
            EK::Index(b, i) if !matches!(i.kind, EK::Range(..)) => {
                let l = self.place(b);
                let n = self.line(e.span);
                if let t @ Ty::Map(..) = self.ty(b) {
                    let k = self.expr(i);
                    let m = self.mangle(&t);
                    let i = self.put(&Ty::Int("i64"), &format!("{m}_at({n}, {l}, {k})"));
                    return format!("{l}.v[{i}]");
                }
                if let Ty::Arena(_) = self.ty(b) {
                    let h = self.expr(i);
                    let ht = self.ty(i);
                    let h = self.put(&ht, &h);
                    let idx = self.put(&Ty::Int("i64"), &format!("pn_arena_at({n}, {l}.id, {l}.n, {h}.arena, {h}.i)"));
                    return format!("{l}.p[{idx}]");
                }
                let i = self.expr(i);
                let i = self.put(&Ty::Int("i64"), &format!("(int64_t){i}"));
                e!(self, "if (PN_RARE((uint64_t){i} >= (uint64_t){l}.n)) pn_bounds({n}, {i}, {l}.n);");
                format!("{l}.p[{i}]")
            }
            _ => {
                let t = self.full(e);
                let v = self.expr(e);
                if self.x.holds(&t) { v } else { self.put(&t, &v) }
            }
        }
    }
    fn number(&mut self, n: i128, t: &Ty) -> String {
        match t {
            Ty::F32 | Ty::F64 => format!("({}){n}.0", self.cty(t)),
            _ if n == i64::MIN as i128 => "INT64_MIN".into(),
            _ => {
                let c = self.cty(t);
                format!("(({c}){n}{})", if n > i64::MAX as i128 { "ULL" } else { "LL" })
            }
        }
    }
    fn lower(&mut self, e: &Expr, take: bool) -> V {
        let ty = self.ty(e);
        if let Some(cv) = self.x.folded.get(&e.id) {
            return V::Plain(match cv {
                ConstVal::Int(n) => self.number(*n, &ty),
                ConstVal::Float(f) => if f.is_nan() {
                    format!("({})NAN", self.cty(&ty))
                } else if f.is_infinite() {
                    format!("({}){}INFINITY", self.cty(&ty), if f.is_sign_negative() { "-" } else { "" })
                } else {
                    format!("({}){f:?}", self.cty(&ty))
                },
                ConstVal::Bool(b) => b.to_string(),
                ConstVal::Str(s) => format!("PN_S({})", lit(s)),
                ConstVal::Unit => String::new(),
            });
        }
        let holds = self.x.holds(&ty);
        if let Some(&k) = self.x.fnrefs.get(&e.id) {
            return self.thunk(k, &ty);
        }
        V::Plain(match &e.kind {
            EK::Lambda(params, _, body) => return self.lambda(e, params, body, &ty),
            EK::Spawn(task) => return self.spawn(e, task, &ty),
            EK::With(m, value, body) => return self.with(e, m, value, body),
            EK::Int(n) => self.number(*n as i128, &ty),
            EK::Float(f) => format!("({}){f:?}", self.cty(&ty)),
            EK::Bool(b) => b.to_string(),
            EK::Index(b, i) if matches!(i.kind, EK::Range(..)) => {
                let EK::Range(a, z) = &i.kind else { unreachable!() };
                let l = self.place(b);
                let line = self.line(e.span);
                let a = self.expr(a);
                let a = self.put(&Ty::Int("i64"), &a);
                let z = self.expr(z);
                let z = self.put(&Ty::Int("i64"), &z);
                e!(self, "if (PN_RARE((uint64_t){z} > (uint64_t){l}.n || (uint64_t){a} > (uint64_t){z})) pn_slice_bounds({line}, {a}, {z}, {l}.n);");
                let m = self.mangle(&ty);
                return self.keep(&ty, &format!("clone_{m}(({m}){{{l}.p + {a}, {z} - {a}, 0}})"));
            }
            EK::Name(_) | EK::Field(..) | EK::Index(..) => {
                let p = self.place(e);
                let root = self.x.root(e);
                let fixed = matches!((&e.kind, root), (EK::Name(_), Some(Res::Local(v))) if !self.x.vars[v].mutable) || matches!(root, Some(Res::Const(_)));
                if !holds {
                    if fixed { p } else { self.put(&ty, &p) }
                } else if root.is_none() {
                    return V::Own(p);
                } else if self.busy && !fixed && self.x.copy(&ty) {
                    let v = self.clone(&ty, &p);
                    return self.keep(&ty, &v);
                } else {
                    return V::Ref(p);
                }
            }
            EK::Str(ps) => {
                if let [] = &ps[..] {
                    return V::Plain("PN_S(\"\")".into());
                }
                if let [Part::Text(t)] = &ps[..] {
                    return V::Plain(format!("PN_S({})", lit(t)));
                }
                let vals: Vec<(Ty, String)> = ps
                    .iter()
                    .map(|p| match p {
                        Part::Text(t) => (Ty::Str, format!("PN_S({})", lit(t))),
                        Part::Expr(e) => (self.full(e), self.expr(e)),
                    })
                    .collect();
                let b = self.tmp();
                let rest = if vals[0].0 == Ty::Str {
                    e!(self, "pn_buf {b} = pn_from({});", vals[0].1);
                    &vals[1..]
                } else {
                    e!(self, "pn_buf {b} = {{0}};");
                    &vals[..]
                };
                for (t, v) in rest {
                    let s = self.show(t, &format!("&{b}"), v, "false");
                    self.emit(&s);
                }
                return self.keep(&Ty::Str, &format!("pn_done(&{b})"));
            }
            EK::Html(ps) => {
                if let [] = &ps[..] {
                    return V::Plain("PN_S(\"\")".into());
                }
                if let [Part::Text(t)] = &ps[..] {
                    return V::Plain(format!("PN_S({})", lit(t)));
                }
                let b = self.tmp();
                e!(self, "pn_buf {b} = {{0}};");
                for p in ps {
                    match p {
                        Part::Text(t) => {
                            let s = self.tmp();
                            e!(self, "pn_str {s} = PN_S({}); pn_add(&{b}, {s}.p, {s}.n);", lit(t));
                        }
                        Part::Expr(x) => {
                            let ty = self.full(x);
                            let v = self.expr(x);
                            if self.raw_html(&ty) {
                                let h = self.put(&ty, &v);
                                e!(self, "pn_add(&{b}, {h}.m_text.p, {h}.m_text.n);");
                            } else {
                                let tmp = self.tmp();
                                e!(self, "pn_buf {tmp} = {{0}};");
                                let show = self.show(&ty, &format!("&{tmp}"), &v, "false");
                                self.emit(&show);
                                let shown = self.tmp();
                                let esc = self.tmp();
                                e!(self, "pn_str {shown} = pn_done(&{tmp}); pn_str {esc} = pn_html_escape({shown}); drop_str(&{shown}); pn_add(&{b}, {esc}.p, {esc}.n); drop_str(&{esc});");
                            }
                        }
                    }
                }
                return self.keep(&Ty::Str, &format!("pn_done(&{b})"));
            }
            EK::List(v) => {
                let (Ty::List(i) | Ty::Array(i, _)) = &ty else { unreachable!() };
                let ic = self.cty(i);
                let vals: Vec<String> = v.iter().map(|x| self.own(x)).collect();
                let n = vals.len();
                if n == 0 {
                    return V::Plain(format!("(({}){{0}})", self.cty(&ty)));
                }
                let t = self.keep(&ty, &format!("{{pn_alloc({n} * sizeof({ic})), {n}, {n}}}"));
                let t = self.text(t);
                for (i, v) in vals.iter().enumerate() {
                    e!(self, "{t}.p[{i}] = {v};");
                }
                return V::Own(t);
            }
            EK::Repeat(v, _) => {
                if ty == Ty::Never {
                    self.expr(v);
                    return V::Plain(String::new());
                }
                let Ty::Array(i, n) = &ty else { unreachable!() };
                let ic = self.cty(i);
                let val = self.own(v);
                let held = self.settle(i, &val);
                let t = self.keep(&ty, &format!("{{pn_alloc({n} * sizeof({ic})), {n}, {n}}}"));
                let t = self.text(t);
                if *n == 1 {
                    let elem = self.taken(i, &held);
                    e!(self, "{t}.p[0] = {elem};");
                } else {
                    let idx = self.tmp();
                    let elem = self.clone(i, &held);
                    e!(self, "for (int64_t {idx} = 0; {idx} < {n}; {idx}++) {t}.p[{idx}] = {elem};");
                }
                return V::Own(t);
            }
            EK::Sql(parts) => {
                let t = self.keep(&ty, "{0}");
                let t = self.text(t);
                let kinds = self.tmp();
                e!(self, "pn_buf {kinds} = {{0}};");
                let mut text = String::new();
                for part in parts {
                    match part {
                        Part::Text(s) => text += s,
                        Part::Expr(x) => {
                            text.push('?');
                            let et = self.ty(x);
                            let v = self.expr(x);
                            if let Ty::Opt(inner) = &et {
                                let held = self.put(&et, &v);
                                let some = sql_value(inner, &format!("{held}.v"), &kinds, &t);
                                e!(self, "if ({held}.some) {{ {some} }} else {{ pn_add(&{kinds}, \"n\", 1); L_str_push(&{t}.m_values, PN_S(\"\")); }}");
                            } else {
                                let code = sql_value(&et, &v, &kinds, &t);
                                self.emit(&code);
                            }
                        }
                    }
                }
                e!(self, "{t}.m_text = PN_S({}); {t}.m_kinds = pn_done(&{kinds});", lit(&text));
                return V::Own(t);
            }
            EK::MapOf(pairs) => {
                let m = self.cty(&ty);
                let t = self.keep(&ty, "{0}");
                let t = self.text(t);
                for (k, v) in pairs {
                    let k = self.own(k);
                    let v = self.own(v);
                    e!(self, "{m}_set(&{t}, {k}, {v});");
                }
                return V::Own(t);
            }
            EK::Struct(_, fs) => {
                let vals: Vec<String> = fs.iter().map(|(f, x)| format!(".m_{} = {}", f.name, self.own(x))).collect();
                let c = self.cty(&ty);
                return self.keep(&ty, &format!("({c}){{{}}}", if vals.is_empty() { "0".into() } else { vals.join(", ") }));
            }
            EK::Tuple(es) => {
                let vals: Vec<String> = es.iter().enumerate().map(|(i, x)| format!(".m_{i} = {}", self.own(x))).collect();
                let c = self.cty(&ty);
                return self.keep(&ty, &format!("({c}){{{}}}", vals.join(", ")));
            }
            EK::Variant(_, v, args) => {
                let vals: Vec<String> = args.iter().flatten().map(|a| self.own(&a.expr)).collect();
                let c = self.cty(&ty);
                match &ty {
                    Ty::Opt(_) if vals.is_empty() => format!("(({c}){{0}})"),
                    Ty::Opt(_) => return self.keep(&ty, &format!("({c}){{true, {}}}", vals[0])),
                    Ty::User(d) => {
                        let i = self.tag(*d, &v.name);
                        if vals.is_empty() {
                            format!("(({c}){{.tag = {i}}})")
                        } else {
                            return self.keep(&ty, &format!("({c}){{.tag = {i}, .u.c{i} = {{{}}}}}", vals.join(", ")));
                        }
                    }
                    _ => unreachable!(),
                }
            }
            EK::Call(..) => {
                let v = self.raw(e);
                return self.filled(&ty, v);
            }
            EK::Try(i) => {
                let r = self.raw(i);
                e!(self, "if (PN_RARE(!{r}.ok))");
                self.fail_with(&format!("PN_TAKE({r}.e)"), e.span);
                if ty == Ty::Unit { String::new() } else { return self.filled(&ty, format!("{r}.v")) }
            }
            EK::Neg(i) => {
                if let EK::Int(n) = i.kind {
                    return V::Plain(self.number(-(n as i128), &ty));
                }
                let v = self.expr(i);
                match ty {
                    Ty::Int(_) => self.arith("-", &ty, "0", &v, &ty, e.span),
                    _ => self.put(&ty, &format!("-{v}")),
                }
            }
            EK::BitNot(i) => {
                let v = self.expr(i);
                let c = self.cty(&ty);
                self.put(&ty, &format!("({c})~{v}"))
            }
            EK::Not(i) => {
                let v = self.expr(i);
                format!("(!{v})")
            }
            EK::And(a, b) | EK::Or(a, b) => {
                let v = self.expr(a);
                let t = self.put(&Ty::Bool, &v);
                e!(self, "if ({}{t}) {{", if matches!(e.kind, EK::And(..)) { "" } else { "!" });
                let v = self.expr(b);
                e!(self, "{t} = {v}; }}");
                t
            }
            EK::Bin(op, a, b) => {
                let (va, vb) = (self.expr(a), self.expr(b));
                if matches!(*op, "==" | "!=" | "<" | "<=" | ">" | ">=") {
                    let c = self.compare(op, &self.full(a), &va, &vb);
                    return V::Plain(self.put(&Ty::Bool, &c));
                }
                self.arith(op, &ty, &va, &vb, &self.ty(b), e.span)
            }
            EK::Coalesce(a, b) => {
                let t = self.slot(&ty);
                let (test, val) = if self.x.errs.contains_key(&a.id) {
                    let r = self.raw(a);
                    (format!("{r}.ok"), self.taken(&ty, &format!("{r}.v")))
                } else {
                    let at = self.full(a);
                    let v = self.given(a, take);
                    let v = self.settle(&at, &v);
                    (format!("{v}.some"), self.taken(&ty, &if at == ty { v } else { format!("{v}.v") }))
                };
                e!(self, "if ({test}) {t} = {val}; else {{");
                let v = self.given(b, take);
                e!(self, "{t} = {v}; }}");
                return self.filled(&ty, t);
            }
            EK::Cast(i, _) => {
                let v = self.expr(i);
                let c = self.cty(&ty);
                format!("(({c}){v})")
            }
            EK::Match(s, arms) => return self.matching(s, arms, &ty, take),
            EK::TyCall(_, _, args) => {
                let Callee::Builtin(n) = self.x.callee[&e.id].clone() else { unreachable!("checked") };
                let t = self.at(&self.x.type_at[&e.id]);
                let ct = self.cty(&t);
                let out_ty = self.full(e);
                match n.as_str() {
                    "size_of" => self.put(&out_ty, &format!("(uint64_t)sizeof({ct})")),
                    "align_of" => self.put(&out_ty, &format!("(uint64_t)_Alignof({ct})")),
                    "offset_of" => {
                        let fname: String = match &args[0].expr.kind {
                            EK::Str(ps) => ps.iter().filter_map(|p| match p { Part::Text(s) => Some(s.as_str()), _ => None }).collect(),
                            _ => unreachable!("checked"),
                        };
                        self.put(&out_ty, &format!("(uint64_t)offsetof({ct}, m_{fname})"))
                    }
                    "ptr_from" => {
                        let pc = self.cty(&out_ty);
                        let addr = self.expr(&args[0].expr);
                        self.put(&out_ty, &format!("(({pc}){{.m_addr = {addr}}})"))
                    }
                    "ptr_of" => {
                        let pc = self.cty(&out_ty);
                        let p = self.place(&args[0].expr);
                        self.put(&out_ty, &format!("(({pc}){{.m_addr = (uint64_t)(uintptr_t)&{p}}})"))
                    }
                    "ptr_addr" => {
                        let pv = self.expr(&args[0].expr);
                        self.put(&out_ty, &format!("({pv}).m_addr"))
                    }
                    "ptr_offset" => {
                        let pc = self.cty(&out_ty);
                        let pv = self.expr(&args[0].expr);
                        let off = self.expr(&args[1].expr);
                        self.put(&out_ty, &format!("(({pc}){{.m_addr = (uint64_t)((int64_t)({pv}).m_addr + (int64_t)({off}) * (int64_t)sizeof({ct}))}})"))
                    }
                    "ptr_read" => {
                        let pv = self.expr(&args[0].expr);
                        let v = self.clone(&t, &format!("(*({ct} *)(uintptr_t)({pv}).m_addr)"));
                        self.settle(&out_ty, &v)
                    }
                    "ptr_read_volatile" => {
                        let pv = self.expr(&args[0].expr);
                        let v = self.clone(&t, &format!("(*(volatile {ct} *)(uintptr_t)({pv}).m_addr)"));
                        self.settle(&out_ty, &v)
                    }
                    "ptr_write" => {
                        let pv = self.expr(&args[0].expr);
                        let val = self.expr(&args[1].expr);
                        e!(self, "*({ct} *)(uintptr_t)({pv}).m_addr = {val};");
                        String::new()
                    }
                    "ptr_write_volatile" => {
                        let pv = self.expr(&args[0].expr);
                        let val = self.expr(&args[1].expr);
                        e!(self, "*(volatile {ct} *)(uintptr_t)({pv}).m_addr = {val};");
                        String::new()
                    }
                    _ => unreachable!("checked"),
                }
            }
            EK::Asm(tmpl, ops) => {
                let s: String = match &tmpl.kind {
                    EK::Str(ps) => ps.iter().filter_map(|p| match p { Part::Text(t) => Some(t.as_str()), _ => None }).collect(),
                    _ => unreachable!("checked"),
                };
                let mut outs: Vec<String> = vec![];
                let mut ins: Vec<String> = vec![];
                let mut clobs: Vec<String> = vec![];
                for op in ops {
                    let r: String = match &op.reg.kind {
                        EK::Str(ps) => ps.iter().filter_map(|p| match p { Part::Text(t) => Some(t.as_str()), _ => None }).collect(),
                        _ => unreachable!("checked"),
                    };
                    match op.kind {
                        AsmKind::Out | AsmKind::InOut => {
                            let p = self.place(op.expr.as_ref().expect("checked"));
                            outs.push(format!("{} ({p})", lit(&r)));
                        }
                        AsmKind::In => {
                            let v = self.expr(op.expr.as_ref().expect("checked"));
                            ins.push(format!("{} ({v})", lit(&r)));
                        }
                        AsmKind::Clobber => { clobs.push(lit(&r)); }
                    }
                }
                e!(self, "__asm__ __volatile__({} : {} : {} : {});", lit(&s), outs.join(", "), ins.join(", "), clobs.join(", "));
                String::new()
            }
            EK::Comptime(_) | EK::Range(..) | EK::Static(..) | EK::Bad => unreachable!("rejected by the checker"),
        })
    }

    fn tag(&self, d: usize, v: &str) -> usize {
        let DefKind::Enum(vs) = &self.x.defs[d].kind else { unreachable!() };
        vs.iter().position(|x| x.0 == v).unwrap()
    }
    fn compare(&mut self, op: &str, t: &Ty, a: &str, b: &str) -> String {
        match (op, t) {
            ("==", _) => self.eq(t, a, b),
            ("!=", _) => format!("(!{})", self.eq(t, a, b)),
            (_, Ty::Str) => format!("(pn_cmp({a}, {b}) {op} 0)"),
            _ => format!("({a} {op} {b})"),
        }
    }
    fn arith(&mut self, op: &str, t: &Ty, a: &str, b: &str, bt: &Ty, s: Span) -> String {
        let c = self.cty(t);
        let Ty::Int(n) = t else { return self.put(t, &format!("({c})({a} {op} {b})")) };
        let (bits, signed) = int_bits(n);
        let (l, u) = (self.line(s), if signed { "i" } else { "u" });
        let r = self.tmp();
        let name = &op[..1];
        match op {
            "+" | "-" | "*" => {
                let f = match op {
                    "+" => "add",
                    "-" => "sub",
                    _ => "mul",
                };
                e!(self, "{c} {r}; if (PN_RARE(__builtin_{f}_overflow({a}, {b}, &{r}))) pn_overflow_{u}({l}, \"{op}\", \"{n}\", {a}, {b});");
            }
            "+%" | "-%" | "*%" => e!(self, "{c} {r} = ({c})((uint64_t){a} {name} (uint64_t){b});"),
            "+|" | "-|" => {
                let f = if op == "+|" { "add" } else { "sub" };
                let (max, min) = if signed { (format!("INT{bits}_MAX"), format!("INT{bits}_MIN")) } else { (format!("UINT{bits}_MAX"), "0".into()) };
                let up = match (op, signed) {
                    ("+|", true) => format!("{b} > 0"),
                    ("-|", true) => format!("{b} < 0"),
                    ("+|", false) => "true".into(),
                    _ => "false".into(),
                };
                e!(self, "{c} {r}; if (__builtin_{f}_overflow({a}, {b}, &{r})) {r} = {up} ? {max} : {min};");
            }
            "/" | "%" => {
                e!(self, "if (PN_RARE({b} == 0)) pn_panic({l}, \"division by zero\");");
                let b = if signed {
                    e!(self, "{c} {r}_d = {b};");
                    format!("{r}_d")
                } else {
                    b.to_string()
                };
                if signed && op == "/" {
                    e!(self, "{c} {r}_n; if (PN_RARE({b} == -1 && __builtin_sub_overflow(({c})0, {a}, &{r}_n))) pn_overflow_i({l}, \"/\", \"{n}\", {a}, {b});");
                }
                if signed && op == "%" {
                    e!(self, "{c} {r} = {b} == -1 ? 0 : ({c})({a} % {b});");
                } else {
                    e!(self, "{c} {r} = ({c})({a} {op} {b});");
                }
            }
            "<<" | ">>" => {
                let Ty::Int(bn) = bt else { unreachable!() };
                let neg = if int_bits(bn).1 {
                    e!(self, "int64_t {r}_s = (int64_t){b};");
                    format!("{r}_s < 0 || ")
                } else {
                    String::new()
                };
                e!(self, "if (PN_RARE({neg}{b} >= {bits})) pn_panic({l}, \"a `{n}` can only be shifted by 0 to {}\");", bits - 1);
                if op == "<<" {
                    e!(self, "{c} {r} = ({c})((uint64_t){a} << {b});");
                } else {
                    e!(self, "{c} {r} = ({c})({a} >> {b});");
                }
            }
            _ => e!(self, "{c} {r} = ({c})({a} {op} {b});"),
        }
        r
    }
    fn pat(&mut self, p: &Pat, v: &str, t: &Ty, tests: &mut Vec<String>, binds: &mut Vec<(Id, String)>) {
        match &p.kind {
            PK::Any => {}
            PK::Bind(n) => binds.push((n.id, v.into())),
            PK::Int(n) => {
                let n = self.number(*n, t);
                tests.push(format!("{v} == {n}"));
            }
            PK::Range(a, z) => {
                let (a, z) = (self.number(*a, t), self.number(*z - 1, t));
                tests.push(format!("({v} >= {a} && {v} <= {z})"));
            }
            PK::Str(s) => tests.push(format!("eq_str({v}, PN_S({}))", lit(s))),
            PK::Bool(b) => tests.push(format!("{v} == {b}")),
            PK::Then => tests.push(v.to_string()),
            PK::Variant(_, n, ps) => {
                let real = if *t == Ty::AnyErr { self.at(&self.x.pat_ty[&p.span.lo]) } else { t.clone() };
                match &real {
                    Ty::Opt(i) => {
                        tests.push(format!("{}{v}.some", if n.name == "Some" { "" } else { "!" }));
                        for q in ps {
                            self.pat(q, &format!("{v}.v"), i, tests, binds);
                        }
                    }
                    Ty::User(d) => {
                        let i = self.tag(*d, &n.name);
                        let v = if *t == Ty::AnyErr {
                            tests.push(format!("{v}.type == {d}"));
                            format!("(*({} *){v}.p)", self.cty(&real))
                        } else {
                            v.to_string()
                        };
                        tests.push(format!("{v}.tag == {i}"));
                        let DefKind::Enum(vs) = &self.x.defs[*d].kind else { unreachable!() };
                        for (j, q) in ps.iter().enumerate() {
                            self.pat(q, &format!("{v}.u.c{i}.f{j}"), &vs[i].1[j], tests, binds);
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
    fn matching(&mut self, s: &Expr, arms: &[Arm], ty: &Ty, take: bool) -> V {
        let st = self.ty(s);
        let v = self.lower(s, false);
        if st == Ty::Never {
            return V::Plain(String::new());
        }
        let mine = matches!(v, V::Own(_)) && st != Ty::AnyErr;
        let v = match v {
            V::Ref(v) | V::Plain(v) => self.put(&st, &v),
            v => self.text(v),
        };
        e!(self, "(void){v};");
        let filled = !matches!(ty, Ty::Unit | Ty::Never);
        let m = if filled { self.slot(ty) } else { self.tmp() };
        let busy = self.busy;
        for (k, a) in arms.iter().enumerate() {
            let mut any = vec![];
            let mut binds = vec![];
            for p in &a.pats {
                let mut tests = vec![];
                self.pat(p, &v, &st, &mut tests, &mut binds);
                any.push(if tests.is_empty() { "true".into() } else { format!("({})", tests.join(" && ")) });
            }
            self.mark(a.span);
            e!(self, "if ({}) {{", any.join(" || "));
            if let Some(g) = &a.guard {
                self.emit("{");
                for (id, p) in &binds {
                    self.declare(*id, p, false);
                }
                let g = self.expr(g);
                e!(self, "if (!{g}) goto {m}_{k}; }}");
            }
            for (id, p) in binds {
                let var = &self.x.vars[self.x.binders[&id]];
                let (t, owned) = (var.ty.clone(), var.owned);
                if mine {
                    let p = self.taken(&t, &p);
                    self.declare(id, &p, true);
                } else if owned {
                    let p = self.clone(&t, &p);
                    self.declare(id, &p, true);
                } else {
                    self.declare(id, &p, false);
                }
            }
            match &a.body {
                ArmBody::Expr(b) => {
                    if filled {
                        let r = self.given(b, take);
                        e!(self, "{m} = {r};");
                    } else {
                        let r = self.expr(b);
                        if !r.is_empty() {
                            e!(self, "(void){r};");
                        }
                    }
                }
                ArmBody::Block(b) => self.block(b),
            }
            self.busy = busy;
            e!(self, "goto {m}_end; }}");
            if a.guard.is_some() {
                e!(self, "{m}_{k}:;");
            }
        }
        e!(self, "pn_unreachable(); {m}_end:;");
        if filled { self.filled(ty, m) } else { V::Plain(String::new()) }
    }

    fn raw(&mut self, e: &Expr) -> String {
        let EK::Call(f, args) = &e.kind else { return self.expr(e) };
        let ty = self.ty(e);
        let line = self.line(e.span);
        match self.x.callee[&e.id].clone() {
            Callee::Fn(k, recv) => {
                let x = self.x;
                let n = x.calls.get(&(self.copy, e.id)).copied().unwrap_or(k);
                let s = &x.sigs[x.copies[n].0];
                let map: HashMap<usize, Ty> = s.generics.iter().copied().zip(x.copies[n].1.iter().cloned()).collect();
                let mut all: Vec<&Expr> = vec![];
                if let (true, EK::Field(r, _)) = (recv, &f.kind) {
                    all.push(r);
                }
                all.extend(args.iter().map(|a| &a.expr));
                if s.c {
                    return self.external(s, &all, &ty);
                }
                let mut vals = vec![];
                for (a, p) in all.iter().zip(&s.params) {
                    vals.push(match p.0 {
                        Mode::Mut => format!("&{}", self.place(a)),
                        Mode::Take => self.own(a),
                        Mode::Read => self.expr(a),
                    });
                }
                let call = format!("{}({})", fn_symbol(s, n), vals.join(", "));
                if s.errs != Errs::No {
                    let t = self.result(&x.applied(&s.ret, &map));
                    e!(self, "{t} = {call};");
                    return t;
                }
                if matches!(ty, Ty::Unit | Ty::Never) {
                    e!(self, "{call};");
                    return String::new();
                }
                self.settle(&ty, &call)
            }
            Callee::Builtin(n) => self.builtin(e, &n, args, &ty, line),
            Callee::Value => {
                let ft = self.ty(f);
                let (c, t, v) = (self.cty(&ft), self.tmp(), self.expr(f));
                e!(self, "{c} {t} = {v};");
                let vals: String = args.iter().map(|a| format!(", {}", self.expr(&a.expr))).collect();
                let call = format!("{t}.call({t}.env{vals})");
                if matches!(ty, Ty::Unit | Ty::Never) {
                    e!(self, "{call};");
                    return String::new();
                }
                self.settle(&ty, &call)
            }
            Callee::Method(n, _) => {
                let EK::Field(r, _) = &f.kind else { unreachable!() };
                let rt = self.ty(r);
                let p = if self.busy && self.x.copy(&rt) { self.expr(r) } else { self.place(r) };
                let kept = matches!(n.as_str(), "push" | "insert" | "set" | "send" | "add");
                let a: Vec<String> = args.iter().map(|a| if kept { self.own(&a.expr) } else { self.expr(&a.expr) }).collect();
                self.method(&rt, &n, &p, &a, &ty, line)
            }
        }
    }
    fn external(&mut self, s: &Sig, all: &[&Expr], ty: &Ty) -> String {
        let (mut vals, mut after) = (vec![], vec![]);
        for (a, (mode, _, t)) in all.iter().zip(&s.params) {
            let v = if *mode == Mode::Mut { self.place(a) } else { self.expr(a) };
            vals.push(match t {
                Ty::Str => {
                    let n = self.tmp();
                    e!(self, "char *{n} = pn_cstr({v});");
                    after.push(format!("free({n});"));
                    n
                }
                Ty::List(_) => format!("(void *){v}.p"),
                t if self.x.pointer(t) && *mode == Mode::Mut => {
                    let n = self.tmp();
                    e!(self, "void *{n} = (void *)(uintptr_t){v}.m_address;");
                    after.push(format!("{v}.m_address = (uint64_t)(uintptr_t){n};"));
                    format!("(void *)&{n}")
                }
                t if self.x.pointer(t) => format!("(void *)(uintptr_t){v}.m_address"),
                _ if *mode == Mode::Mut => format!("(void *)&{v}"),
                _ => v,
            });
        }
        let call = format!("{}({})", s.name, vals.join(", "));
        let call = match ty {
            Ty::Unit => {
                e!(self, "{call};");
                String::new()
            }
            Ty::Opt(_) => {
                let (t, raw) = (self.cty(ty), self.tmp());
                e!(self, "const char *{raw} = (const char *)({call});");
                self.settle(ty, &format!("{raw} ? ({t}){{true, pn_outside({raw}, (int64_t)strlen({raw}))}} : ({t}){{0}}"))
            }
            t if self.x.pointer(t) => {
                let t = self.cty(ty);
                self.settle(ty, &format!("({t}){{(uint64_t)(uintptr_t)({call})}}"))
            }
            _ => {
                let t = self.cty(ty);
                self.settle(ty, &format!("({t})({call})"))
            }
        };
        for line in after {
            self.emit(&line);
        }
        call
    }
    fn thunk(&mut self, k: usize, ty: &Ty) -> V {
        let c = self.cty(ty);
        if self.thunks.insert(k) {
            let s = &self.x.sigs[k];
            let ret = self.cty(&s.ret);
            let params: String = s.params.iter().enumerate().map(|(i, p)| format!(", {} a{i}", self.cty(&p.2))).collect();
            let args: Vec<String> = (0..s.params.len()).map(|i| format!("a{i}")).collect();
            let give = if s.ret == Ty::Unit { "" } else { "return " };
            let _ = writeln!(self.lambdas, "static {ret} thunk{k}(pn_env *env_{params}) {{ (void)env_; {give}{}({}); }}", fn_symbol(s, k), args.join(", "));
        }
        self.keep(ty, &format!("({c}){{thunk{k}, NULL}}"))
    }
    fn lambda(&mut self, e: &Expr, params: &[(Ident, Option<TyExpr>)], body: &ArmBody, ty: &Ty) -> V {
        let Ty::Fn(types, ret) = ty.clone() else { unreachable!("checked") };
        let (c, n) = (self.cty(ty), self.n);
        self.n += 1;
        let sending = std::mem::take(&mut self.sending);
        let used = self.x.captures[&e.id].clone();
        let held: Vec<(Ty, String, bool)> = used.iter().map(|&v| (self.at(&self.x.vars[v].ty), self.var(v), self.x.vars[v].by_ref)).collect();
        let outer = (std::mem::take(&mut self.out), self.ret.clone(), self.ctx, self.busy, self.owned);
        let later = (std::mem::take(&mut self.defers), std::mem::take(&mut self.marks));
        (self.ret, self.ctx, self.busy) = ((*ret).clone(), Ctx::Plain, false);
        let give = self.cty(&ret);
        let list: String = params.iter().zip(&types).map(|(p, t)| format!(", {} {} __attribute__((unused))", self.cty(t), self.var(self.x.binders[&p.0.id]))).collect();
        e!(self, "static {give} L{n}(pn_env *env_{list}) {{");
        self.emit("(void)env_;");
        if !held.is_empty() {
            e!(self, "struct E{n} *held = (struct E{n} *)env_;");
        }
        for (i, (t, name, by_ref)) in held.iter().enumerate() {
            let own = sending && self.x.holds(t);
            let taken = if own && !*by_ref { Some(self.owner(t, name)) } else { None };
            let t = self.cty(t);
            if *by_ref {
                e!(self, "{t} *{name} = &held->c{i}; (void){name};");
            } else if let Some(d) = taken {
                e!(self, "{d} = PN_TAKE(held->c{i}); (void){name};");
            } else {
                e!(self, "{t} {name} = held->c{i}; (void){name};");
            }
        }
        match body {
            ArmBody::Block(b) => {
                self.block(b);
                if *ret != Ty::Unit {
                    self.emit("pn_unreachable();");
                }
            }
            ArmBody::Expr(x) => {
                let x = x.clone();
                let span = x.span;
                let kind = if *ret == Ty::Unit { SK::Expr(x) } else { SK::Return(Some(x)) };
                self.stmt(&Stmt { span, kind });
            }
        }
        self.emit("}");
        let code = std::mem::replace(&mut self.out, outer.0);
        (self.ret, self.ctx, self.busy, self.owned) = (outer.1, outer.2, outer.3, outer.4);
        (self.defers, self.marks) = later;
        if !held.is_empty() {
            let fields: String = held.iter().enumerate().map(|(i, h)| format!(" {} c{i};", self.cty(&h.0))).collect();
            let drops: String = held.iter().enumerate().map(|(i, h)| self.drop(&h.0, &format!("held->c{i}"))).collect();
            let _ = writeln!(self.lambdas, "struct E{n} {{ pn_env head;{fields} }};\nstatic void D{n}(pn_env *env_) {{ struct E{n} *held = (struct E{n} *)env_; {drops} free(held); }}");
        }
        self.lambdas += &code;
        self.lambdas.push('\n');
        if held.is_empty() {
            return self.keep(ty, &format!("({c}){{L{n}, NULL}}"));
        }
        let env = self.tmp();
        e!(self, "struct E{n} *{env} = pn_alloc(sizeof *{env});");
        e!(self, "{env}->head = (pn_env){{1, D{n}}};");
        for (i, (t, name, by_ref)) in held.iter().enumerate() {
            let from = if *by_ref { format!("(*{name})") } else { name.clone() };
            let v = self.clone(t, &from);
            e!(self, "{env}->c{i} = {v};");
        }
        self.keep(ty, &format!("({c}){{L{n}, &{env}->head}}"))
    }
    fn spawn(&mut self, e: &Expr, task: &Expr, ty: &Ty) -> V {
        let id = self.n;
        self.n += 1;
        let line = self.line(e.span);
        let scope = self.scopes.last().cloned().expect("checked");
        let handle = self.cty(ty);
        let Ty::Task(ret, errs) = ty.clone() else { unreachable!("checked") };
        let fails = *errs != Errs::No;
        let mut given: Vec<(Ty, String)> = vec![];
        let call = match &task.kind {
            EK::Call(f, args) => {
                let Callee::Fn(k, recv) = self.x.callee[&task.id].clone() else { unreachable!("checked") };
                let x = self.x;
                let n = x.calls.get(&(self.copy, task.id)).copied().unwrap_or(k);
                let s = &x.sigs[x.copies[n].0];
                let map: HashMap<usize, Ty> = s.generics.iter().copied().zip(x.copies[n].1.iter().cloned()).collect();
                let mut all: Vec<&Expr> = vec![];
                if let (true, EK::Field(r, _)) = (recv, &f.kind) {
                    all.push(r);
                }
                all.extend(args.iter().map(|a| &a.expr));
                let mut vals = vec![];
                for (i, (a, p)) in all.iter().zip(&s.params).enumerate() {
                    let t = x.applied(&p.2, &map);
                    let v = if p.0 == Mode::Take {
                        self.own(a)
                    } else {
                        let v = self.expr(a);
                        self.clone(&t, &v)
                    };
                    vals.push(if p.0 == Mode::Take && self.x.holds(&t) { format!("PN_TAKE(j->c{i})") } else { format!("j->c{i}") });
                    given.push((t, v));
                }
                format!("{}({})", fn_symbol(s, n), vals.join(", "))
            }
            _ => {
                self.sending = true;
                let t = self.ty(task);
                let v = self.own(task);
                given.push((t, v));
                "j->c0.call(j->c0.env)".to_string()
            }
        };
        let out = if fails {
            Some(self.rty(&ret))
        } else if *ret == Ty::Unit {
            None
        } else {
            Some(self.cty(&ret))
        };
        let mut fields = out.as_ref().map(|c| format!(" {c} out;")).unwrap_or_default();
        let mut drops = String::new();
        if out.is_some() {
            if fails {
                let _ = write!(drops, "dropr_{}(&j->out); ", self.mangle(&plain(&ret)));
            } else if self.x.holds(&ret) {
                drops += &self.drop(&ret, "j->out");
            }
        }
        for (i, (t, _)) in given.iter().enumerate() {
            let c = self.cty(t);
            let _ = write!(fields, " {c} c{i};");
            if self.x.holds(t) {
                drops += &self.drop(t, &format!("j->c{i}"));
            }
        }
        let run = if out.is_some() {
            if fails {
                format!("j->out = {call}; if (!j->out.ok) t->failed = true;")
            } else {
                format!("j->out = {call};")
            }
        } else {
            format!("{call};")
        };
        let _ = writeln!(self.lambdas, "struct S{id} {{ pn_task head;{fields} }};\nstatic void Run{id}(pn_task *t) {{ struct S{id} *j = (struct S{id} *)t; (void)j; {run} }}\nstatic void Drop{id}(pn_task *t) {{ struct S{id} *j = (struct S{id} *)t; {drops} free(j); }}");
        let job = self.tmp();
        e!(self, "struct S{id} *{job} = pn_alloc(sizeof *{job});");
        e!(self, "memset({job}, 0, sizeof *{job});");
        for (i, (_, v)) in given.iter().enumerate() {
            e!(self, "{job}->c{i} = {v};");
        }
        e!(self, "{job}->head.run = Run{id};");
        e!(self, "{job}->head.drop = Drop{id};");
        if out.is_some() {
            e!(self, "{job}->head.out = &{job}->out;");
        }
        e!(self, "pn_spawn({line}, &{scope}, &{job}->head);");
        self.keep(ty, &format!("({handle}){{&{job}->head}}"))
    }
    fn with(&mut self, e: &Expr, m: &Expr, value: &Ident, body: &ArmBody) -> V {
        let mt = self.ty(m);
        let (inner, mutex) = match mt.clone() {
            Ty::Mutex(t) => (*t, true),
            Ty::Shared(t) => (*t, false),
            _ => unreachable!("checked"),
        };
        let line = self.line(e.span);
        self.emit("{");
        let v = self.expr(m);
        let copy = self.clone(&mt, &v);
        let held = self.tmp();
        let d = self.owner(&mt, &held);
        e!(self, "{d} = {copy};");
        if mutex {
            e!(self, "pn_mutex_take({line}, &{held}.h->head);");
        } else {
            let guard = self.tmp();
            e!(self, "if (PN_RARE({held}.h->lent)) pn_panic({line}, \"this `Shared` value is already borrowed by `with`\");");
            e!(self, "{held}.h->lent = true;");
            e!(self, "pn_lend_guard {guard} PN_OWN(pn_lend_end) = {{&{held}.h->lent}}; (void){guard};");
        }
        let c = self.cty(&inner);
        let name = self.var(self.x.binders[&value.id]);
        e!(self, "{c} *{name} = &{held}.h->v; (void){name};");
        self.emit("{");
        match body {
            ArmBody::Block(b) => self.block(b),
            ArmBody::Expr(x) => self.stmt(&Stmt { span: x.span, kind: SK::Expr(x.clone()) }),
        }
        self.emit("}");
        if mutex {
            e!(self, "pn_mutex_give(&{held}.h->head);");
        }
        self.emit("}");
        V::Plain(String::new())
    }
    fn list_fn(&mut self, rt: &Ty, item: &Ty, n: &str, p: &str, a: &[String], ty: &Ty) -> String {
        let (l, f, i) = (self.tmp(), self.tmp(), self.tmp());
        let lt = self.cty(rt);
        let func = a.last().cloned().unwrap_or_default();
        e!(self, "{lt} {l} = {p};");
        e!(self, "__typeof__({func}) {f} = {func};");
        let x = format!("{l}.p[{i}]");
        let call = format!("{f}.call({f}.env, {x})");
        let each = format!("for (int64_t {i} = 0; {i} < {l}.n; {i}++)");
        match n {
            "map" | "filter" => {
                let Ty::List(made) = ty else { unreachable!("checked") };
                let (out, c) = (self.slot(ty), self.cty(made));
                e!(self, "{out}.p = pn_alloc(pn_size({l}.n, sizeof({c}))); {out}.cap = {l}.n;");
                if n == "map" {
                    e!(self, "{each} {{ {out}.p[{i}] = {call}; {out}.n = {i} + 1; }}");
                } else {
                    let kept = self.clone(item, &x);
                    e!(self, "{each} {{ if ({call}) {{ {out}.p[{out}.n] = {kept}; {out}.n++; }} }}");
                }
                out
            }
            "fold" => {
                let (out, next, c) = (self.slot(ty), self.tmp(), self.cty(ty));
                let start = self.clone(ty, &a[0]);
                let old = self.drop(ty, &out);
                e!(self, "{out} = {start};");
                e!(self, "{each} {{ {c} {next} = {f}.call({f}.env, {out}, {x}); {old} {out} = {next}; }}");
                out
            }
            "find" => {
                let (out, c) = (self.slot(ty), self.cty(ty));
                let kept = self.clone(item, &x);
                e!(self, "{out} = ({c}){{0}};");
                e!(self, "{each} {{ if ({call}) {{ {out} = ({c}){{true, {kept}}}; break; }} }}");
                out
            }
            _ => {
                let out = self.tmp();
                let all = n == "all";
                e!(self, "bool {out} = {all};");
                let stop = if all { format!("!{call}") } else { call };
                e!(self, "{each} {{ if ({stop}) {{ {out} = {}; break; }} }}", !all);
                out
            }
        }
    }
    fn result(&mut self, t: &Ty) -> String {
        let (r, n) = (self.rty(t), self.tmp());
        self.owned += 1;
        e!(self, "{r} {n} PN_OWN(dropr_{}) = {{0}};", self.mangle(t));
        n
    }
    fn method(&mut self, rt: &Ty, n: &str, p: &str, a: &[String], ty: &Ty, line: usize) -> String {
        if n == "clone" {
            let v = self.clone(rt, p);
            return self.settle(ty, &v);
        }
        if let Ty::List(item) = rt {
            if matches!(n, "map" | "filter" | "fold" | "any" | "all" | "find") {
                return self.list_fn(rt, item, n, p, a, ty);
            }
        }
        if let Ty::Task(i, errs) = rt {
            let m = self.cty(rt);
            if **errs != Errs::No {
                let t = self.result(i);
                e!(self, "{t} = {m}_wait({p});");
                return t;
            }
            if **i == Ty::Unit {
                e!(self, "{m}_wait({p});");
                return String::new();
            }
            return self.settle(ty, &format!("{m}_wait({p})"));
        }
        if let Ty::Mutex(_) = rt {
            let m = self.cty(rt);
            if n == "get" {
                return self.settle(ty, &format!("{m}_get({line}, {p})"));
            }
            e!(self, "{m}_set({line}, {p}, {});", a[0]);
            return String::new();
        }
        if let Ty::Shared(_) = rt {
            let m = self.cty(rt);
            return match n {
                "get" => self.settle(ty, &format!("{m}_get({line}, {p})")),
                "weak" => self.settle(ty, &format!("{m}_weak({p})")),
                _ => {
                    e!(self, "{m}_set({line}, {p}, {});", a[0]);
                    String::new()
                }
            };
        }
        if let Ty::Weak(_) = rt {
            let m = self.cty(rt);
            return self.settle(ty, &format!("{m}_upgrade({p})"));
        }
        if let Ty::Channel(_) = rt {
            let m = self.cty(rt);
            match n {
                "len" => return self.put(ty, &format!("pn_chan_len({p}.h)")),
                "recv" => return self.settle(ty, &format!("{m}_recv({p})")),
                "send" => e!(self, "{m}_send({line}, {p}, {});", a[0]),
                _ => e!(self, "pn_chan_close({p}.h);"),
            }
            return String::new();
        }
        if let Ty::Atomic = rt {
            return match n {
                "load" => self.put(ty, &format!("pn_atomic_load({p}.h)")),
                "store" => {
                    e!(self, "pn_atomic_store({p}.h, {});", a[0]);
                    String::new()
                }
                "add" => self.put(ty, &format!("pn_atomic_add({line}, {p}.h, {})", a[0])),
                _ => self.put(ty, &format!("pn_atomic_swap_if({p}.h, {}, {})", a[0], a[1])),
            };
        }
        if n == "fixed" {
            return self.settle(ty, &format!("pn_fixed((double)({p}), {})", a[0]));
        }
        if n == "to_f64" {
            return self.settle(ty, &format!("(double)({p})"));
        }
        if let Ty::Str = rt {
            let v = match n {
                "len" => format!("pn_len({p})"),
                "byte_len" => format!("{p}.n"),
                "is_empty" => format!("{p}.n == 0"),
                "trim" => format!("pn_trim({p})"),
                "upper" => format!("pn_case({p}, 'a', 'z')"),
                "lower" => format!("pn_case({p}, 'A', 'Z')"),
                "contains" => format!("pn_find({p}, {}, 0) >= 0", a[0]),
                "starts_with" => format!("pn_starts({p}, {})", a[0]),
                "ends_with" => format!("pn_ends({p}, {})", a[0]),
                "split" => format!("pn_split({p}, {})", a[0]),
                "lines" => format!("pn_lines({p})"),
                "chars" => format!("pn_split({p}, PN_S(\"\"))"),
                "find" => format!("pn_find_opt({p}, {})", a[0]),
                "slice" => format!("pn_slice({line}, {p}, {}, {})", a[0], a[1]),
                "byte_at" => format!("pn_byte({line}, {p}, {})", a[0]),
                "replace" => format!("pn_replace({p}, {}, {})", a[0], a[1]),
                _ => format!("pn_repeat({line}, {p}, {})", a[0]),
            };
            return self.settle(ty, &v);
        }
        if let Ty::Map(..) = rt {
            let m = self.mangle(rt);
            let v = match n {
                "len" => format!("{p}.n"),
                "is_empty" => format!("{p}.n == 0"),
                "has" => format!("{m}_find({p}, {}) >= 0", a[0]),
                "keys" | "values" => format!("{m}_{n}({p})"),
                "get" => {
                    let (Ty::Opt(v), i, t) = (ty, self.tmp(), self.slot(ty)) else { unreachable!() };
                    let c = self.clone(v, &format!("{p}.v[{i}]"));
                    let o = self.cty(ty);
                    e!(self, "int64_t {i} = {m}_find({p}, {}); {t} = {i} >= 0 ? ({o}){{true, {c}}} : ({o}){{0}};", a[0]);
                    return t;
                }
                "remove" => {
                    let t = self.slot(ty);
                    e!(self, "{t}.some = {m}_remove(&{p}, {}, &{t}.v);", a[0]);
                    return t;
                }
                _ => {
                    e!(self, "{m}_{n}(&{p}{});", if n == "set" { format!(", {}, {}", a[0], a[1]) } else { String::new() });
                    return String::new();
                }
            };
            return self.settle(ty, &v);
        }
        if let Ty::Arena(_) = rt {
            let m = self.mangle(rt);
            return match n {
                "len" => self.put(ty, &format!("{p}.n")),
                "add" => self.settle(ty, &format!("{m}_add(&{p}, {})", a[0])),
                _ => unreachable!(),
            };
        }
        if let Ty::Array(..) = rt {
            return match n {
                "len" => self.put(ty, &format!("{p}.n")),
                _ => unreachable!(),
            };
        }
        let Ty::List(item) = rt else { unreachable!() };
        let l = self.mangle(rt);
        match n {
            "len" => self.put(ty, &format!("{p}.n")),
            "is_empty" => self.put(ty, &format!("{p}.n == 0")),
            "join" => self.settle(ty, &format!("pn_join({p}, {})", a[0])),
            "remove" => self.settle(ty, &format!("{l}_remove({line}, &{p}, {})", a[0])),
            "pop" => {
                let v = self.keep(ty, "{0}");
                let t = self.text(v);
                e!(self, "if ({p}.n) {{ {t}.some = true; {t}.v = {p}.p[--{p}.n]; }}");
                t
            }
            "get" => {
                let v = self.keep(ty, "{0}");
                let t = self.text(v);
                let x = self.clone(item, &format!("{p}.p[{}]", a[0]));
                e!(self, "if ((uint64_t){0} < (uint64_t){p}.n) {{ {t}.some = true; {t}.v = {x}; }}", a[0]);
                t
            }
            "contains" => {
                let (t, i) = (self.tmp(), self.tmp());
                let eq = self.eq(item, &format!("{p}.p[{i}]"), &a[0]);
                e!(self, "bool {t} = false; for (int64_t {i} = 0; {i} < {p}.n && !{t}; {i}++) {t} = {eq};");
                t
            }
            _ => {
                match n {
                    "push" => e!(self, "{l}_push(&{p}, {});", a[0]),
                    "insert" => e!(self, "{l}_insert({line}, &{p}, {}, {});", a[0], a[1]),
                    "clear" => e!(self, "{l}_clear(&{p});"),
                    "reverse" | "sort" => e!(self, "{l}_{n}(&{p});"),
                    _ => unreachable!(),
                }
                String::new()
            }
        }
    }
    fn atomic_order_expr(&self, e: &Expr, fallback: &str) -> String {
        if let EK::Str(ps) = &e.kind {
            if ps.iter().all(|p| matches!(p, Part::Text(_))) {
                let s: String = ps.iter().filter_map(|p| match p { Part::Text(t) => Some(t.as_str()), _ => None }).collect();
                return match s.as_str() {
                    "relaxed" => "0".into(),
                    "acquire" => "1".into(),
                    "release" => "2".into(),
                    "acq_rel" => "3".into(),
                    _ => "4".into(),
                };
            }
        }
        format!("(int)({fallback})")
    }
    fn builtin(&mut self, e: &Expr, n: &str, args: &[Arg], ty: &Ty, line: usize) -> String {
        if n == "shared.new" {
            let m = self.cty(ty);
            let val = self.own(&args[0].expr);
            return self.settle(ty, &format!("{m}_new({val})"));
        }
        if n == "html_raw" {
            let v = self.own(&args[0].expr);
            let m = self.cty(ty);
            return self.settle(ty, &format!("({m}){{.m_text = {v}}}"));
        }
        if n == "asm" {
            let s = match &args[0].expr.kind {
                EK::Str(ps) => ps.iter().filter_map(|p| match p { Part::Text(t) => Some(t.as_str()), _ => None }).collect::<String>(),
                _ => unreachable!("checked"),
            };
            e!(self, "__asm__ __volatile__({} ::: \"memory\");", lit(&s));
            return String::new();
        }
        if n == "addr_of" {
            let p = self.place(&args[0].expr);
            return self.put(ty, &format!("(uint64_t)(uintptr_t)&{p}"));
        }
        if n == "set_allocator" {
            if let (Some(&ka), Some(&kf)) = (self.x.fnrefs.get(&args[0].expr.id), self.x.fnrefs.get(&args[1].expr.id)) {
                let id = self.n;
                self.n += 1;
                let sa = fn_symbol(&self.x.sigs[ka], ka);
                let sf = fn_symbol(&self.x.sigs[kf], kf);
                let _ = writeln!(self.lambdas, "static void *ua_tramp_{id}(size_t n) {{ return (void *)(uintptr_t){sa}((uint64_t)n); }}");
                let _ = writeln!(self.lambdas, "static void uf_tramp_{id}(void *p) {{ {sf}((uint64_t)(uintptr_t)p); }}");
                e!(self, "pn_set_allocator(ua_tramp_{id}, uf_tramp_{id});");
                return String::new();
            }
        }
        let a: Vec<String> = args.iter().map(|a| self.expr(&a.expr)).collect();
        let num = |g: &mut Self, x: i128| g.number(x, ty);
        let range = |t: &Ty| match t {
            Ty::Int(n) => {
                let (b, s) = int_bits(n);
                if s { (format!("INT{b}_MIN"), format!("INT{b}_MAX")) } else { ("0".into(), format!("UINT{b}_MAX")) }
            }
            _ => (String::new(), String::new()),
        };
        match n {
            "mutex.new" => {
                let Ty::Mutex(i) = ty else { unreachable!("checked") };
                let (m, v) = (self.cty(ty), self.clone(i, &a[0]));
                self.settle(ty, &format!("{m}_new({v})"))
            }
            "channel.new" => {
                let m = self.cty(ty);
                self.settle(ty, &format!("{m}_new({line}, {})", a[0]))
            }
            "atomic.new" => self.settle(ty, &format!("((At){{pn_atomic_new({})}})", a[0])),
            "task.cancelled" => self.put(ty, "pn_cancelled()"),
            "print" => {
                let b = self.tmp();
                e!(self, "pn_buf *{b} = pn_print_start();");
                for (i, (v, x)) in a.iter().zip(args).enumerate() {
                    if i > 0 {
                        e!(self, "PN_ADDS({b}, \" \");");
                    }
                    let s = self.show(&self.full(&x.expr), &b, v, "false");
                    self.emit(&s);
                }
                e!(self, "PN_ADDS({b}, \"\\n\"); pn_print({b});");
                String::new()
            }
            "panic" => {
                let s = self.put(&Ty::Str, &a[0]);
                e!(self, "pn_panic({line}, \"%.*s\", (int){s}.n, {s}.p);");
                String::new()
            }
            "sys.exit" => {
                e!(self, "pn_exit({});", a[0]);
                String::new()
            }
            "atomic_load_u32" | "atomic_load_u64" => {
                let ord = self.atomic_order_expr(&args[1].expr, &a[1]);
                self.put(ty, &format!("pn_{n}({}, {ord})", a[0]))
            }
            "atomic_store_u32" | "atomic_store_u64" => {
                let ord = self.atomic_order_expr(&args[2].expr, &a[2]);
                e!(self, "pn_{n}({}, {}, {ord});", a[0], a[1]);
                String::new()
            }
            "atomic_cas_u32" | "atomic_cas_u64" => {
                let ord = self.atomic_order_expr(&args[3].expr, &a[3]);
                self.put(ty, &format!("pn_{n}({}, {}, {}, {ord})", a[0], a[1], a[2]))
            }
            "atomic_fetch_add_u32" | "atomic_fetch_add_u64" => {
                let ord = self.atomic_order_expr(&args[2].expr, &a[2]);
                self.put(ty, &format!("pn_{n}({}, {}, {ord})", a[0], a[1]))
            }
            "atomic_fence" => {
                let ord = self.atomic_order_expr(&args[0].expr, &a[0]);
                e!(self, "pn_atomic_fence({ord});");
                String::new()
            }
            "alloc_bytes" => self.put(ty, &format!("pn_alloc_bytes({})", a[0])),
            "free_bytes" => { e!(self, "pn_free_bytes({});", a[0]); String::new() }
            "reset_allocator" => { e!(self, "pn_set_allocator(NULL, NULL);"); String::new() }
            "set_allocator" => {
                let id = self.n;
                self.n += 1;
                if let (Some(&ka), Some(&kf)) = (self.x.fnrefs.get(&args[0].expr.id), self.x.fnrefs.get(&args[1].expr.id)) {
                    let sa = fn_symbol(&self.x.sigs[ka], ka);
                    let sf = fn_symbol(&self.x.sigs[kf], kf);
                    let _ = writeln!(self.lambdas, "static void *ua_tramp_{id}(size_t n) {{ return (void *)(uintptr_t){sa}((uint64_t)n); }}");
                    let _ = writeln!(self.lambdas, "static void uf_tramp_{id}(void *p) {{ {sf}((uint64_t)(uintptr_t)p); }}");
                    e!(self, "pn_set_allocator(ua_tramp_{id}, uf_tramp_{id});");
                } else {
                    let fa = self.cty(&self.full(&args[0].expr));
                    let ff = self.cty(&self.full(&args[1].expr));
                    let _ = writeln!(self.lambdas, "static {fa} ua_fn_{id}; static {ff} uf_fn_{id};");
                    let _ = writeln!(self.lambdas, "static void *ua_tramp_{id}(size_t n) {{ return (void *)(uintptr_t)ua_fn_{id}.call(ua_fn_{id}.env, (uint64_t)n); }}");
                    let _ = writeln!(self.lambdas, "static void uf_tramp_{id}(void *p) {{ uf_fn_{id}.call(uf_fn_{id}.env, (uint64_t)(uintptr_t)p); }}");
                    e!(self, "ua_fn_{id} = {}; uf_fn_{id} = {}; pn_set_allocator(ua_tramp_{id}, uf_tramp_{id});", a[0], a[1]);
                }
                String::new()
            }
            "volatile_read_u8" | "volatile_read_u16" | "volatile_read_u32" | "volatile_read_u64" | "ptr_read_u8" | "ptr_read_u64" => self.put(ty, &format!("pn_{n}({})", a[0])),
            "volatile_write_u8" | "volatile_write_u16" | "volatile_write_u32" | "volatile_write_u64" | "ptr_write_u8" | "ptr_write_u64" => {
                e!(self, "pn_{n}({}, {});", a[0], a[1]);
                String::new()
            }
            "max_value" | "min_value" => {
                let Ty::Int(k) = ty else { unreachable!() };
                let (b, s) = int_bits(k);
                let v = match (n, s) {
                    ("max_value", true) => (1i128 << (b - 1)) - 1,
                    ("max_value", false) => (1i128 << b) - 1,
                    (_, true) => -(1i128 << (b - 1)),
                    _ => 0,
                };
                num(self, v)
            }
            "map.new" => format!("(({}){{0}})", self.cty(ty)),
            "parse" => {
                let (t, x) = (self.result(ty), self.tmp());
                let c = self.cty(ty);
                let s = self.put(&Ty::Str, &a[0]);
                if let Ty::Int(_) = ty {
                    let (lo, hi) = range(ty);
                    e!(self, "__int128 {x} = 0; {t}.ok = pn_parse_int({s}, {lo}, {hi}, &{x}); {t}.v = ({c}){x};");
                } else {
                    let fin = if *ty == Ty::F32 { format!(" && fabs({x}) <= FLT_MAX") } else { String::new() };
                    e!(self, "double {x} = 0; {t}.ok = pn_parse_float({s}, &{x}){fin}; if ({t}.ok) {t}.v = ({c}){x};");
                }
                e!(self, "if (!{t}.ok) {t}.e = PN_ERR(1, T1_ParseError, {{.tag = 0, .u.c0 = {{clone_str({s})}}}});");
                t
            }
            "from" => {
                let (t, c) = (self.result(ty), self.cty(ty));
                let at = self.ty(&args[0].expr);
                let x = self.put(&at, &a[0]);
                let ok = match (&at, ty) {
                    (Ty::Int(from), Ty::Int(to)) => {
                        let ((low, high), (least, most)) = (int_range(from), int_range(to));
                        let (lo, hi) = range(ty);
                        let mut checks = vec![];
                        if low < least {
                            checks.push(format!("(__int128){x} >= (__int128){lo}"));
                        }
                        if high > most {
                            checks.push(format!("(__int128){x} <= (__int128){hi}"));
                        }
                        if checks.is_empty() { "true".into() } else { checks.join(" && ") }
                    }
                    (Ty::Int(_), _) => format!("(__int128)({c}){x} == (__int128){x}"),
                    (_, Ty::Int(k)) => {
                        let (b, s) = int_bits(k);
                        let hi = 2f64.powi(b as i32 - s as i32);
                        format!("{x} >= {:?} && {x} < {hi:?} && trunc({x}) == {x}", if s { -hi } else { 0.0 })
                    }
                    (Ty::F64, Ty::F32) => format!("!(fabs({x}) > FLT_MAX) || isinf({x})"),
                    _ => "true".into(),
                };
                e!(self, "{t}.ok = {ok}; if ({t}.ok) {t}.v = ({c}){x}; else {t}.e = PN_ERR(2, T2_RangeError, {{.tag = 0}});");
                t
            }
            "fs.read_text" | "fs.read_bytes" | "fs.write_text" | "fs.write_bytes" | "sys.save_file" | "sys.move_file" | "sys.run" | "sys.accept" | "sys.receive" | "sys.recv_bytes" | "sys.from" | "sys.resolve" | "sys.send" | "sys.send_bytes" | "sys.send_to" => {
                let (t, x) = (self.result(ty), self.tmp());
                let (call, about) = match n {
                    "fs.read_text" => (format!("pn_read_file({}, &{t}.v)", a[0]), a[0].clone()),
                    "fs.read_bytes" => (format!("pn_read_file_bytes({}, &{t}.v)", a[0]), a[0].clone()),
                    "fs.write_text" => (format!("pn_write_file({}, {})", a[0], a[1]), a[0].clone()),
                    "fs.write_bytes" => (format!("pn_write_file({}, (pn_str){{(const char *)({}).p, ({}).n, false}})", a[0], a[1], a[1]), a[0].clone()),
                    "sys.save_file" => (format!("pn_save_file({}, {})", a[0], a[1]), a[0].clone()),
                    "sys.move_file" => (format!("pn_move_file({}, {})", a[0], a[1]), a[0].clone()),
                    "sys.run" => (format!("pn_run_list({}, {}, &{t}.v)", a[0], a[1]), format!("{}.p[0]", a[0])),
                    "sys.receive" => (format!("pn_receive_list({}, {}, &{t}.v)", a[0], a[1]), "PN_S(\"the connection\")".into()),
                    "sys.recv_bytes" => (format!("pn_recv_bytes_list({}, {}, &{t}.v)", a[0], a[1]), "PN_S(\"the connection\")".into()),
                    "sys.send" => (format!("pn_net_send({}, {})", a[0], a[1]), "PN_S(\"the connection\")".into()),
                    "sys.send_bytes" => (format!("pn_send_bytes_list({}, {})", a[0], a[1]), "PN_S(\"the connection\")".into()),
                    "sys.send_to" => (format!("pn_send_to({}, {}, {}, {})", a[0], a[1], a[2], a[3]), a[1].clone()),
                    "sys.from" => (format!("pn_from_list({}, {}, &{t}.v)", a[0], a[1]), "PN_S(\"the socket\")".into()),
                    "sys.resolve" => (format!("pn_resolve_list({}, &{t}.v)", a[0]), a[0].clone()),
                    _ => (format!("pn_accept_list({}, &{t}.v)", a[0]), "PN_S(\"the server\")".into()),
                };
                e!(self, "int {x} = {call}; {t}.ok = {x} == 0; if ({x}) {t}.e = pn_io_err({x}, {about});");
                t
            }
            "sys.bytes_to_str" => {
                let t = self.result(ty);
                e!(self, "{t}.ok = pn_bytes_to_str({}, &{t}.v); if (!{t}.ok) {t}.e = PN_ERR(1, T1_ParseError, {{.tag = 0, .u.c0 = {{PN_S(\"bytes are not valid UTF-8\")}}}});", a[0]);
                t
            }
            "sys.db_open" | "sys.db_run" | "sys.gpu_name" | "sys.gpu_run" => {
                self.db |= n.starts_with("sys.db_");
                self.gpu |= n.starts_with("sys.gpu_");
                let (t, why) = (self.result(ty), self.tmp());
                let mut args = a.clone();
                args.push(format!("&{t}.v"));
                args.push(format!("&{why}"));
                e!(self, "pn_str {why} = {{0}}; {t}.ok = pn_{}({}); if (!{t}.ok) {t}.e = pn_other_err({why});", &n[4..], args.join(", "));
                t
            }
            "sys.metal_available" => self.put(ty, "pn_metal_available()"),
            "sys.metal_device_name" => self.settle(ty, "pn_metal_device_name()"),
            "sys.metal_matmul" => {
                let slot = self.slot(ty);
                e!(self, "{{ L_f64 _a = {0}, _b = {1}; int64_t _m = {2}, _k = {3}, _n = {4}; if (_m > 0 && _k > 0 && _n > 0 && _m <= INT64_MAX / _k && _k <= INT64_MAX / _n && _m <= INT64_MAX / _n && _a.n == _m * _k && _b.n == _k * _n) {{ double *_p = pn_alloc(pn_size(_m * _n, sizeof(double))); if (pn_metal_matmul(_a.p, _b.p, _m, _k, _n, _p)) {{ {slot} = (L_f64){{_p, _m * _n, _m * _n}}; }} else {{ pn_free(_p); }} }} }}", a[0], a[1], a[2], a[3], a[4]);
                slot
            }
            "sys.secure" => {
                self.tls = true;
                let (t, why) = (self.result(ty), self.tmp());
                e!(self, "pn_str {why} = {{0}}; {t}.ok = pn_secure({}, {}, &{why}); if (!{t}.ok) {t}.e = pn_other_err({why});", a[0], a[1]);
                t
            }
            "sys.db_close" => {
                e!(self, "pn_db_close({});", a[0]);
                String::new()
            }
            "sys.random" => {
                let (t, x) = (self.result(ty), self.tmp());
                e!(self, "int {x} = pn_random(&{t}.v); {t}.ok = {x} == 0; if (!{t}.ok) {t}.e = pn_io_err({x}, PN_S(\"system random source\"));");
                t
            }
            "sys.platform" => self.settle(ty, "pn_platform()"),
            "sys.serve" | "sys.udp" | "sys.connect" | "sys.connection" | "sys.upgrade" => {
                let t = self.result(ty);
                let about = if matches!(n, "sys.connection" | "sys.upgrade") { "PN_S(\"the server\")".into() } else { a[0].clone() };
                e!(self, "{t}.v = pn_{}({}); {t}.ok = {t}.v >= 0; if (!{t}.ok) {t}.e = pn_io_err((int)-{t}.v, {about});", &n[4..], a.join(", "));
                t
            }
            "fs.exists" => self.put(ty, &format!("pn_exists({})", a[0])),
            "io.read_line" | "env.get" => {
                let v = self.keep(ty, "{0}");
                let t = self.text(v);
                let call = if n == "env.get" { format!("pn_getenv({}, &{t}.v)", a[0]) } else { format!("pn_read_line(&{t}.v)") };
                e!(self, "{t}.some = {call};");
                t
            }
            "env.args" => self.settle(ty, "pn_args()"),
            "sys.ev_create" => self.put(ty, "pn_ev_create()"),
            "sys.ev_add" => self.put(ty, &format!("pn_ev_add({})", a.join(", "))),
            "sys.ev_del" => self.put(ty, &format!("pn_ev_del({})", a.join(", "))),
            "sys.ev_close" => {
                e!(self, "pn_ev_close({});", a[0]);
                String::new()
            }
            "sys.fd_write_u8" => self.put(ty, &format!("pn_fd_write_u8({})", a.join(", "))),
            "sys.fd_read_u8" => self.put(ty, &format!("pn_fd_read_u8({})", a[0])),
            "sys.simd_isa" => self.settle(ty, "pn_simd_isa()"),
            "sys.simd_dot_f64" => self.put(ty, &format!("pn_simd_dot_f64({0}.p, {0}.n, {1}.p, {1}.n)", a[0], a[1])),
            "sys.simd_add_f64" | "sys.simd_mul_f64" => {
                let slot = self.slot(ty);
                let fn_name = if n == "sys.simd_add_f64" { "pn_simd_add_f64" } else { "pn_simd_mul_f64" };
                e!(self, "{{ pn_f64s _pn_src = {fn_name}({0}.p, {0}.n, {1}.p, {1}.n); char _pn_sz[(sizeof(pn_f64s) == sizeof {slot}) ? 1 : -1]; (void)_pn_sz; memcpy(&{slot}, &_pn_src, sizeof {slot}); }}", a[0], a[1]);
                slot
            }
            "sys.simd_axpy_f64" => {
                let slot = self.slot(ty);
                e!(self, "{{ pn_f64s _pn_src = pn_simd_axpy_f64({0}, {1}.p, {1}.n, {2}.p, {2}.n); char _pn_sz[(sizeof(pn_f64s) == sizeof {slot}) ? 1 : -1]; (void)_pn_sz; memcpy(&{slot}, &_pn_src, sizeof {slot}); }}", a[0], a[1], a[2]);
                slot
            }
            "sys.simd_xor_bytes" => {
                let slot = self.slot(ty);
                e!(self, "{{ pn_u8s _pn_src = pn_simd_xor_bytes({0}.p, {0}.n, {1}.p, {1}.n); char _pn_sz[(sizeof(pn_u8s) == sizeof {slot}) ? 1 : -1]; (void)_pn_sz; memcpy(&{slot}, &_pn_src, sizeof {slot}); }}", a[0], a[1]);
                slot
            }
            "sys.ev_wait" | "sys.pipe_pair" => {
                let slot = self.slot(ty);
                let call = if n == "sys.ev_wait" { format!("pn_ev_wait({}, {})", a[0], a[1]) } else { "pn_pipe_pair()".to_string() };
                e!(self, "{{ pn_i64s _pn_src = {call}; char _pn_sz[(sizeof(pn_i64s) == sizeof {slot}) ? 1 : -1]; (void)_pn_sz; memcpy(&{slot}, &_pn_src, sizeof {slot}); }}");
                slot
            }
            "sys.now_ms" => self.put(ty, "pn_now_ms()"),
            "sys.mono_ns" => self.put(ty, "pn_mono_ns()"),
            "sys.local_offset_s" => self.put(ty, &format!("pn_local_offset_s({})", a[0])),
            "sys.local_port" => self.put(ty, &format!("pn_local_port({})", a[0])),
            "sys.close" => {
                e!(self, "pn_net_close({});", a[0]);
                String::new()
            }
            "sys.url_decode" | "sys.quote" | "sys.from_code" => self.settle(ty, &format!("pn_{}({})", &n[4..], a.join(", "))),
            "sys.sleep_ms" | "sys.reply" => {
                let f = n.split_once('.').unwrap().1;
                e!(self, "pn_{f}({});", a.join(", "));
                String::new()
            }
            "log.info" | "log.error" => {
                e!(self, "pn_log(\"{}\", {});", &n[4..], a[0]);
                String::new()
            }
            "math.abs" | "math.min" | "math.max" => {
                let real = matches!(ty, Ty::F32 | Ty::F64);
                let x = self.put(ty, &a[0]);
                let v = match (n, a.get(1)) {
                    ("math.abs", _) if real => format!("fabs({x})"),
                    ("math.abs", _) => {
                        if let Ty::Int(k) = ty {
                            let (bits, signed) = int_bits(k);
                            if signed {
                                e!(self, "if (PN_RARE({x} == INT{bits}_MIN)) pn_panic({line}, \"this number has no positive form in {k}\");");
                                format!("{x} < 0 ? -{x} : {x}")
                            } else {
                                x
                            }
                        } else {
                            x
                        }
                    }
                    (_, Some(second)) => {
                        let y = self.put(ty, second);
                        let f = if n == "math.min" { "min" } else { "max" };
                        let less = if n == "math.min" { "<" } else { ">" };
                        if real { format!("f{f}({x}, {y})") } else { format!("{x} {less} {y} ? {x} : {y}") }
                    }
                    _ => x,
                };
                self.put(ty, &v)
            }
            "math.pi" => self.put(ty, "3.14159265358979323846"),
            "math.e" => self.put(ty, "2.71828182845904523536"),
            "math.is_nan" => self.put(ty, &format!("isnan({}) != 0", a[0])),
            "math.is_finite" => self.put(ty, &format!("isfinite({}) != 0", a[0])),
            _ => {
                let _ = e;
                self.put(ty, &format!("{}({})", &n[5..], a.join(", ")))
            }
        }
    }
}

fn plain(t: &Ty) -> Ty {
    let inner = |t: &Ty| Box::new(plain(t));
    match t {
        Ty::Task(t, e) => Ty::Task(inner(t), Box::new(if **e == Errs::No { Errs::No } else { Errs::Any })),
        Ty::Mutex(t) => Ty::Mutex(inner(t)),
        Ty::Channel(t) => Ty::Channel(inner(t)),
        Ty::Arena(t) => Ty::Arena(inner(t)),
        Ty::Handle(t) => Ty::Handle(inner(t)),
        Ty::Shared(t) => Ty::Shared(inner(t)),
        Ty::Weak(t) => Ty::Weak(inner(t)),
        Ty::List(t) => Ty::List(inner(t)),
        Ty::Array(t, n) => Ty::Array(inner(t), *n),
        Ty::Opt(t) => Ty::Opt(inner(t)),
        Ty::Map(k, v) => Ty::Map(inner(k), inner(v)),
        Ty::Fn(p, r) => Ty::Fn(p.iter().map(plain).collect(), inner(r)),
        _ => t.clone(),
    }
}
