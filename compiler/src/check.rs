fn intrinsic(n: &str) -> bool {
    matches!(
        n,
        "print" | "panic" | "html_raw" | "asm" | "addr_of"
            | "volatile_read_u8" | "volatile_read_u16" | "volatile_read_u32" | "volatile_read_u64"
            | "volatile_write_u8" | "volatile_write_u16" | "volatile_write_u32" | "volatile_write_u64"
            | "ptr_read_u8" | "ptr_read_u64" | "ptr_write_u8" | "ptr_write_u64"
            | "atomic_load_u32" | "atomic_load_u64" | "atomic_store_u32" | "atomic_store_u64"
            | "atomic_cas_u32" | "atomic_cas_u64" | "atomic_fetch_add_u32" | "atomic_fetch_add_u64" | "atomic_fence"
            | "size_of" | "align_of" | "offset_of"
            | "ptr_from" | "ptr_of" | "ptr_addr" | "ptr_offset" | "ptr_read" | "ptr_write"
            | "ptr_read_volatile" | "ptr_write_volatile"
            | "set_allocator" | "reset_allocator" | "alloc_bytes" | "free_bytes"
    )
}
use crate::ast::*;
use crate::diag::{closest, Diag, Span};
use crate::msg;
use std::collections::{HashMap, HashSet};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    Int(&'static str),
    F32,
    F64,
    Bool,
    Str,
    Unit,
    Never,
    List(Box<Ty>),
    Array(Box<Ty>, usize),
    Map(Box<Ty>, Box<Ty>),
    Opt(Box<Ty>),
    User(usize),
    Param(usize),
    Assoc(usize, usize, String),
    Fn(Vec<Ty>, Box<Ty>),
    Task(Box<Ty>, Box<Errs>),
    Mutex(Box<Ty>),
    Channel(Box<Ty>),
    Atomic,
    Arena(Box<Ty>),
    Handle(Box<Ty>),
    Shared(Box<Ty>),
    Weak(Box<Ty>),
    AnyErr,
    Bad,
}
pub const INTS: &[&str] = &["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize"];
pub fn int_bits(n: &str) -> (u32, bool) {
    match n {
        "usize" => (64, false),
        _ => (n[1..].parse().unwrap(), n.starts_with('i')),
    }
}
pub fn int_range(n: &str) -> (i128, i128) {
    let (b, s) = int_bits(n);
    if s { (-(1i128 << (b - 1)), (1i128 << (b - 1)) - 1) } else { (0, (1i128 << b) - 1) }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Caps(u8);
impl Caps {
    pub const NONE: Caps = Caps(0);
    pub const FS: Caps = Caps(1);
    pub const NET: Caps = Caps(2);
    pub const ENV: Caps = Caps(4);
    pub const PROC: Caps = Caps(8);
    pub const FFI: Caps = Caps(16);
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn union(self, o: Caps) -> Caps {
        Caps(self.0 | o.0)
    }
    pub fn missing(self, allowed: Caps) -> Caps {
        Caps(self.0 & !allowed.0)
    }
    pub fn show(self) -> String {
        if self.0 == 0 {
            return "Pure".into();
        }
        let mut out = vec![];
        if self.0 & Self::FS.0 != 0 { out.push("Fs"); }
        if self.0 & Self::NET.0 != 0 { out.push("Net"); }
        if self.0 & Self::ENV.0 != 0 { out.push("Env"); }
        if self.0 & Self::PROC.0 != 0 { out.push("Proc"); }
        if self.0 & Self::FFI.0 != 0 { out.push("Ffi"); }
        out.join(", ")
    }
}
fn parse_caps(needs: &Option<Vec<Ident>>) -> Option<Caps> {
    let list = needs.as_ref()?;
    let mut c = Caps::NONE;
    for id in list {
        match id.name.as_str() {
            "Fs" => c = c.union(Caps::FS),
            "Net" => c = c.union(Caps::NET),
            "Env" => c = c.union(Caps::ENV),
            "Proc" => c = c.union(Caps::PROC),
            "Ffi" => c = c.union(Caps::FFI),
            _ => {}
        }
    }
    Some(c)
}
fn builtin_cap(full: &str) -> Caps {
    if full.starts_with("fs.")
        || matches!(full, "sys.save_file" | "sys.move_file" | "sys.db_open" | "sys.db_run" | "sys.db_close")
    {
        return Caps::FS;
    }
    if full.starts_with("env.") {
        return Caps::ENV;
    }
    if matches!(full, "sys.run" | "sys.exit") {
        return Caps::PROC;
    }
    if matches!(
        full,
        "sys.serve" | "sys.accept" | "sys.reply" | "sys.upgrade" | "sys.connect"
            | "sys.secure" | "sys.connection" | "sys.send" | "sys.send_bytes"
            | "sys.receive" | "sys.recv_bytes" | "sys.close" | "sys.resolve"
            | "sys.udp" | "sys.send_to" | "sys.from" | "sys.local_port"
    ) {
        return Caps::NET;
    }
    Caps::NONE
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Errs {
    No,
    Any,
    Set(Vec<Ty>),
}
#[derive(Clone)]
pub enum DefKind {
    Struct(Vec<(String, Ty)>),
    Enum(Vec<(String, Vec<Ty>)>),
}
pub struct Def {
    pub name: String,
    pub span: Span,
    pub kind: DefKind,
    pub unit: usize,
    hidden: HashSet<String>,
    pub params: Vec<usize>,
    pub base: usize,
    pub args: Vec<Ty>,
    pub tuple: bool,
    pub attrs: Vec<Attr>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Bound {
    Ord,
    Key,
    Iface(usize),
}
pub struct TParam {
    pub name: String,
    pub bounds: Vec<Bound>,
}
pub struct Method {
    pub name: String,
    pub span: Span,
    pub params: Vec<(Mode, String, Ty)>,
    pub ret: Ty,
    pub errs: Errs,
    pub needs: Option<Caps>,
}
pub struct Iface {
    pub name: String,
    pub span: Span,
    pub unit: usize,
    me: usize,
    public: bool,
    pub assoc: Vec<(String, Span)>,
    methods: Vec<Method>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ConstVal {
    Int(i128),
    Float(f64),
    Bool(bool),
    Str(String),
    Unit,
}
#[derive(Clone)]
pub struct Sig {
    pub name: String,
    pub owner: Option<usize>,
    pub span: Span,
    pub params: Vec<(Mode, String, Ty)>,
    pub has_self: bool,
    pub ret: Ty,
    pub errs: Errs,
    pub needs: Option<Caps>,
    pub unit: usize,
    pub public: bool,
    pub generics: Vec<usize>,
    pub proto: bool,
    pub c: bool,
    pub is_const: bool,
    pub attrs: Vec<Attr>,
}
pub struct Var {
    pub name: String,
    pub span: Span,
    pub ty: Ty,
    pub mutable: bool,
    pub owned: bool,
    pub by_ref: bool,
    unit: usize,
    used: bool,
    changed: bool,
    local: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Res {
    Local(usize),
    Const(usize),
}
#[derive(Clone, PartialEq, Debug)]
pub enum Callee {
    Fn(usize, bool),
    Builtin(String),
    Method(String, bool),
    Value,
}
#[derive(Default)]
pub struct Info {
    pub defs: Vec<Def>,
    pub std_types: HashSet<usize>,
    pub fnrefs: HashMap<Id, usize>,
    pub captures: HashMap<Id, Vec<usize>>,
    pub sigs: Vec<Sig>,
    pub consts: Vec<(String, Ty)>,
    pub const_attrs: Vec<Vec<Attr>>,
    pub vars: Vec<Var>,
    pub types: HashMap<Id, Ty>,
    pub wrap: HashSet<Id>,
    pub never_as: HashMap<Id, Ty>,
    pub names: HashMap<Id, Res>,
    pub callee: HashMap<Id, Callee>,
    pub binders: HashMap<Id, usize>,
    pub errs: HashMap<Id, Errs>,
    pub pat_ty: HashMap<usize, Ty>,
    pub params: Vec<TParam>,
    pub methods: HashMap<(usize, String), usize>,
    pub ifaces: Vec<Iface>,
    pub assoc_types: HashMap<(usize, usize, String), Ty>,
    pub folded: HashMap<Id, ConstVal>,
    pub endless: Option<usize>,
    pub copies: Vec<(usize, Vec<Ty>)>,
    pub calls: HashMap<(usize, Id), usize>,
    pub type_at: HashMap<Id, Ty>,
    impls: HashSet<(usize, usize)>,
    made: HashMap<(usize, Vec<Ty>), usize>,
    tuples: HashMap<usize, usize>,
    waiting: Vec<usize>,
    ready: bool,
}
const MAX_NEST: usize = 16;
const MAX_TYPES: usize = 3000;
const MAX_COMPTIME_STEPS: usize = 10_000;
enum ComptimeFail {
    StepLimit,
    NotConst(Span),
    DivZero(Span),
    Overflow(Span),
    Returned(ConstVal),
    Break,
    Continue,
}
impl Info {
    pub fn pointer(&self, t: &Ty) -> bool {
        matches!(t, Ty::User(d) if self.std_types.contains(d) && self.defs[*d].name == "Ptr")
    }
    pub fn raw_ptr(&self, t: &Ty) -> bool {
        let Ty::User(d) = t else { return false };
        let b = self.defs[*d].base;
        let base = &self.defs[b];
        base.name == "Ptr" && base.unit == 0 && base.params.len() == 1 && !base.tuple && !self.std_types.contains(&b)
    }
    pub fn open(&self, t: &Ty) -> bool {
        match t {
            Ty::Param(_) | Ty::Assoc(..) => true,
            Ty::List(t) | Ty::Array(t, _) | Ty::Opt(t) | Ty::Task(t, _) | Ty::Mutex(t) | Ty::Channel(t) | Ty::Arena(t) | Ty::Handle(t) | Ty::Shared(t) | Ty::Weak(t) => self.open(t),
            Ty::Map(k, v) => self.open(k) || self.open(v),
            Ty::Fn(p, r) => p.iter().any(|t| self.open(t)) || self.open(r),
            Ty::User(d) => self.defs[*d].args.iter().any(|t| self.open(t)),
            _ => false,
        }
    }
    pub fn nesting(&self, t: &Ty) -> usize {
        match t {
            Ty::List(t) | Ty::Array(t, _) | Ty::Opt(t) | Ty::Task(t, _) | Ty::Mutex(t) | Ty::Channel(t) | Ty::Arena(t) | Ty::Handle(t) | Ty::Shared(t) | Ty::Weak(t) => 1 + self.nesting(t),
            Ty::Map(k, v) => 1 + self.nesting(k).max(self.nesting(v)),
            Ty::Fn(p, r) => 1 + p.iter().map(|t| self.nesting(t)).max().unwrap_or(0).max(self.nesting(r)),
            Ty::User(d) => self.defs[*d].args.iter().map(|t| 1 + self.nesting(t)).max().unwrap_or(0),
            Ty::Assoc(..) => 1,
            _ => 0,
        }
    }
    pub fn base(&self, d: usize) -> usize {
        self.defs[d].base
    }
    pub fn subst(&mut self, t: &Ty, map: &HashMap<usize, Ty>) -> Ty {
        if map.is_empty() {
            return t.clone();
        }
        match t {
            Ty::Param(p) => map.get(p).cloned().unwrap_or(Ty::Param(*p)),
            Ty::Assoc(p, iface, name) => match map.get(p) {
                Some(Ty::Param(q)) => Ty::Assoc(*q, *iface, name.clone()),
                Some(Ty::User(d)) => {
                    let base = self.base(*d);
                    if let Some(raw) = self.assoc_types.get(&(*iface, base, name.clone())).cloned() {
                        if self.defs[*d].args.is_empty() {
                            raw
                        } else {
                            let imap: HashMap<usize, Ty> = self.defs[base].params.iter().copied().zip(self.defs[*d].args.iter().cloned()).collect();
                            self.subst(&raw, &imap)
                        }
                    } else {
                        Ty::Bad
                    }
                }
                Some(_) => Ty::Bad,
                None => Ty::Assoc(*p, *iface, name.clone()),
            },
            Ty::List(t) => Ty::List(Box::new(self.subst(t, map))),
            Ty::Array(t, n) => Ty::Array(Box::new(self.subst(t, map)), *n),
            Ty::Opt(t) => Ty::Opt(Box::new(self.subst(t, map))),
            Ty::Task(t, e) => Ty::Task(Box::new(self.subst(t, map)), e.clone()),
            Ty::Mutex(t) => Ty::Mutex(Box::new(self.subst(t, map))),
            Ty::Channel(t) => Ty::Channel(Box::new(self.subst(t, map))),
            Ty::Arena(t) => Ty::Arena(Box::new(self.subst(t, map))),
            Ty::Handle(t) => Ty::Handle(Box::new(self.subst(t, map))),
            Ty::Shared(t) => Ty::Shared(Box::new(self.subst(t, map))),
            Ty::Weak(t) => Ty::Weak(Box::new(self.subst(t, map))),
            Ty::Map(k, v) => Ty::Map(Box::new(self.subst(k, map)), Box::new(self.subst(v, map))),
            Ty::Fn(p, r) => Ty::Fn(p.iter().map(|t| self.subst(t, map)).collect(), Box::new(self.subst(r, map))),
            Ty::User(d) if !self.defs[*d].args.is_empty() => {
                let (base, args) = (self.defs[*d].base, self.defs[*d].args.clone());
                let args = args.iter().map(|a| self.subst(a, map)).collect();
                Ty::User(self.instance(base, args))
            }
            t => t.clone(),
        }
    }
    pub fn resolve_assoc(&self, d: usize, iface: usize, name: &str) -> Option<Ty> {
        let base = self.base(d);
        let raw = self.assoc_types.get(&(iface, base, name.to_string()))?;
        if self.defs[d].args.is_empty() {
            Some(raw.clone())
        } else {
            let map: HashMap<usize, Ty> = self.defs[base].params.iter().copied().zip(self.defs[d].args.iter().cloned()).collect();
            Some(self.applied(raw, &map))
        }
    }
    pub fn applied(&self, t: &Ty, map: &HashMap<usize, Ty>) -> Ty {
        if map.is_empty() {
            return t.clone();
        }
        match t {
            Ty::Param(p) => map.get(p).cloned().unwrap_or(Ty::Param(*p)),
            Ty::Assoc(p, iface, name) => match map.get(p) {
                Some(Ty::Param(q)) => Ty::Assoc(*q, *iface, name.clone()),
                Some(Ty::User(d)) => self.resolve_assoc(*d, *iface, name).unwrap_or(Ty::Bad),
                Some(_) => Ty::Bad,
                None => Ty::Assoc(*p, *iface, name.clone()),
            },
            Ty::List(t) => Ty::List(Box::new(self.applied(t, map))),
            Ty::Array(t, n) => Ty::Array(Box::new(self.applied(t, map)), *n),
            Ty::Opt(t) => Ty::Opt(Box::new(self.applied(t, map))),
            Ty::Task(t, e) => Ty::Task(Box::new(self.applied(t, map)), e.clone()),
            Ty::Mutex(t) => Ty::Mutex(Box::new(self.applied(t, map))),
            Ty::Channel(t) => Ty::Channel(Box::new(self.applied(t, map))),
            Ty::Arena(t) => Ty::Arena(Box::new(self.applied(t, map))),
            Ty::Handle(t) => Ty::Handle(Box::new(self.applied(t, map))),
            Ty::Shared(t) => Ty::Shared(Box::new(self.applied(t, map))),
            Ty::Weak(t) => Ty::Weak(Box::new(self.applied(t, map))),
            Ty::Map(k, v) => Ty::Map(Box::new(self.applied(k, map)), Box::new(self.applied(v, map))),
            Ty::Fn(p, r) => Ty::Fn(p.iter().map(|t| self.applied(t, map)).collect(), Box::new(self.applied(r, map))),
            Ty::User(d) if !self.defs[*d].args.is_empty() => {
                let args = self.defs[*d].args.iter().map(|a| self.applied(a, map)).collect();
                Ty::User(self.made.get(&(self.defs[*d].base, args)).copied().unwrap_or(*d))
            }
            t => t.clone(),
        }
    }
    pub fn instance(&mut self, base: usize, args: Vec<Ty>) -> usize {
        if let Some(&d) = self.made.get(&(base, args.clone())) {
            return d;
        }
        let d = self.defs.len();
        self.made.insert((base, args.clone()), d);
        let endless = d > MAX_TYPES || args.iter().any(|a| self.nesting(a) > MAX_NEST);
        let b = &self.defs[base];
        let kind = match &b.kind {
            DefKind::Struct(_) => DefKind::Struct(vec![]),
            DefKind::Enum(_) => DefKind::Enum(vec![]),
        };
        let def = Def { name: b.name.clone(), span: b.span, kind, unit: b.unit, hidden: b.hidden.clone(), params: vec![], base, args, tuple: b.tuple, attrs: b.attrs.clone() };
        self.defs.push(def);
        if endless {
            self.endless.get_or_insert(base);
        } else if self.ready {
            self.fill(d);
        } else {
            self.waiting.push(d);
        }
        d
    }
    fn fill(&mut self, d: usize) {
        let base = self.defs[d].base;
        let map: HashMap<usize, Ty> = self.defs[base].params.iter().copied().zip(self.defs[d].args.iter().cloned()).collect();
        let kind = match &self.defs[base].kind {
            DefKind::Struct(f) => {
                let f = f.clone();
                DefKind::Struct(f.into_iter().map(|(n, t)| (n, self.subst(&t, &map))).collect())
            }
            DefKind::Enum(v) => {
                let v = v.clone();
                DefKind::Enum(v.into_iter().map(|(n, ts)| (n, ts.iter().map(|t| self.subst(t, &map)).collect())).collect())
            }
        };
        self.defs[d].kind = kind;
    }
    fn tuple_base(&mut self, arity: usize) -> usize {
        if let Some(&d) = self.tuples.get(&arity) {
            return d;
        }
        let d = self.defs.len();
        let params: Vec<usize> = (0..arity)
            .map(|i| {
                self.params.push(TParam { name: format!("T{i}"), bounds: vec![] });
                self.params.len() - 1
            })
            .collect();
        let args: Vec<Ty> = params.iter().map(|p| Ty::Param(*p)).collect();
        let fields: Vec<(String, Ty)> = args.iter().enumerate().map(|(i, t)| (i.to_string(), t.clone())).collect();
        self.made.insert((d, args.clone()), d);
        self.tuples.insert(arity, d);
        self.defs.push(Def {
            name: format!("Tuple{arity}"),
            span: Span::default(),
            kind: DefKind::Struct(fields),
            unit: 0,
            hidden: HashSet::new(),
            params,
            base: d,
            args,
            tuple: true,
            attrs: vec![],
        });
        d
    }
    fn ptr_base(&mut self) -> usize {
        if let Some(d) = self.defs.iter().position(|d| d.name == "Ptr" && d.unit == 0 && d.params.len() == 1 && !d.tuple && !self.std_types.contains(&d.base) && d.base == d.base) {
            if self.defs[d].base == d {
                return d;
            }
        }
        let d = self.defs.len();
        self.params.push(TParam { name: "T".into(), bounds: vec![] });
        let p = self.params.len() - 1;
        let args = vec![Ty::Param(p)];
        self.made.insert((d, args.clone()), d);
        self.defs.push(Def {
            name: "Ptr".into(),
            span: Span::default(),
            kind: DefKind::Struct(vec![("addr".into(), Ty::Int("u64"))]),
            unit: 0,
            hidden: HashSet::new(),
            params: vec![p],
            base: d,
            args,
            tuple: false,
            attrs: vec![],
        });
        d
    }
    pub fn raw_ptr_of(&mut self, t: Ty) -> Ty {
        let base = self.ptr_base();
        Ty::User(self.instance(base, vec![t]))
    }
    pub fn tuple(&mut self, ts: Vec<Ty>) -> Ty {
        let base = self.tuple_base(ts.len());
        Ty::User(self.instance(base, ts))
    }
    pub fn copy(&self, t: &Ty) -> bool {
        match t {
            Ty::List(_) | Ty::Array(..) | Ty::Map(..) | Ty::Param(_) | Ty::Assoc(..) | Ty::Arena(_) | Ty::Shared(_) | Ty::Weak(_) => false,
            Ty::Opt(t) => self.copy(t),
            Ty::User(d) => {
                if self.raw_ptr(t) {
                    return true;
                }
                match &self.defs[*d].kind {
                    DefKind::Struct(_) => false,
                    DefKind::Enum(v) => v.iter().all(|x| x.1.is_empty()),
                }
            }
            _ => true,
        }
    }
    pub fn holds(&self, t: &Ty) -> bool {
        match t {
            Ty::Str | Ty::AnyErr | Ty::List(_) | Ty::Array(..) | Ty::Map(..) | Ty::Param(_) | Ty::Assoc(..) | Ty::Fn(..) | Ty::Task(..) | Ty::Mutex(_) | Ty::Channel(_) | Ty::Atomic | Ty::Arena(_) | Ty::Shared(_) | Ty::Weak(_) => true,
            Ty::Opt(t) => self.holds(t),
            Ty::User(d) => match &self.defs[*d].kind {
                DefKind::Struct(f) => f.iter().any(|f| self.holds(&f.1)),
                DefKind::Enum(v) => v.iter().flat_map(|v| &v.1).any(|t| self.holds(t)),
            },
            _ => false,
        }
    }
    fn user_in_shared_cycle(&self, start: usize) -> bool {
        fn step(info: &Info, t: &Ty, start: usize, via_shared: bool, seen: &mut HashSet<(usize, bool)>) -> bool {
            match t {
                Ty::List(u) | Ty::Array(u, _) | Ty::Opt(u) => step(info, u, start, via_shared, seen),
                Ty::Map(k, v) => step(info, k, start, via_shared, seen) || step(info, v, start, via_shared, seen),
                Ty::Shared(u) => step(info, u, start, true, seen),
                Ty::User(d) => {
                    if *d == start && via_shared {
                        return true;
                    }
                    if !seen.insert((*d, via_shared)) {
                        return false;
                    }
                    match &info.defs[*d].kind {
                        DefKind::Struct(fs) => fs.iter().any(|f| step(info, &f.1, start, via_shared, seen)),
                        DefKind::Enum(vs) => vs.iter().flat_map(|v| &v.1).any(|u| step(info, u, start, via_shared, seen)),
                    }
                }
                _ => false,
            }
        }
        let mut seen = HashSet::new();
        match &self.defs[start].kind {
            DefKind::Struct(fs) => fs.iter().any(|f| step(self, &f.1, start, false, &mut seen)),
            DefKind::Enum(vs) => vs.iter().flat_map(|v| &v.1).any(|u| step(self, u, start, false, &mut seen)),
        }
    }
    pub fn has_shared_cycle(&self, t: &Ty) -> bool {
        fn walk(info: &Info, t: &Ty, seen: &mut HashSet<usize>) -> bool {
            match t {
                Ty::List(u) | Ty::Array(u, _) | Ty::Opt(u) | Ty::Shared(u) => walk(info, u, seen),
                Ty::Map(k, v) => walk(info, k, seen) || walk(info, v, seen),
                Ty::User(d) => {
                    if info.user_in_shared_cycle(*d) {
                        return true;
                    }
                    if !seen.insert(*d) {
                        return false;
                    }
                    match &info.defs[*d].kind {
                        DefKind::Struct(fs) => fs.iter().any(|f| walk(info, &f.1, seen)),
                        DefKind::Enum(vs) => vs.iter().flat_map(|v| &v.1).any(|u| walk(info, u, seen)),
                    }
                }
                _ => false,
            }
        }
        walk(self, t, &mut HashSet::new())
    }
    pub fn show(&self, t: &Ty) -> String {
        match t {
            Ty::Int(n) => n.to_string(),
            Ty::F32 => "f32".into(),
            Ty::F64 => "f64".into(),
            Ty::Bool => "bool".into(),
            Ty::Str => "str".into(),
            Ty::Unit => "nothing".into(),
            Ty::Never => "never".into(),
            Ty::List(t) => format!("[{}]", self.show(t)),
            Ty::Array(t, n) => format!("[{}; {n}]", self.show(t)),
            Ty::Map(k, v) => format!("Map<{}, {}>", self.show(k), self.show(v)),
            Ty::Task(t, errs) => format!("Task<{}>{}", self.show(t), if **errs == Errs::No { "" } else { " that can fail" }),
            Ty::Mutex(t) => format!("Mutex<{}>", self.show(t)),
            Ty::Channel(t) => format!("Channel<{}>", self.show(t)),
            Ty::Atomic => "Atomic".into(),
            Ty::Arena(t) => if **t == Ty::Unit { "Arena".into() } else { format!("Arena<{}>", self.show(t)) },
            Ty::Handle(t) => format!("Handle<{}>", self.show(t)),
            Ty::Shared(t) => format!("Shared<{}>", self.show(t)),
            Ty::Weak(t) => format!("Weak<{}>", self.show(t)),
            Ty::Fn(p, r) => {
                let p = p.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ");
                if **r == Ty::Unit { format!("fn({p})") } else { format!("fn({p}) -> {}", self.show(r)) }
            }
            Ty::Opt(t) => format!("{}?", self.show(t)),
            Ty::User(d) if self.defs[*d].tuple => format!("({})", self.defs[*d].args.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ")),
            Ty::User(d) if self.defs[*d].args.is_empty() => self.defs[*d].name.clone(),
            Ty::User(d) => format!("{}<{}>", self.defs[*d].name, self.defs[*d].args.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ")),
            Ty::Param(p) => self.params[*p].name.clone(),
            Ty::Assoc(p, _, n) => format!("{}.{n}", self.params[*p].name),
            Ty::AnyErr => "any error".into(),
            Ty::Bad => "?".into(),
        }
    }
    pub fn show_errs(&self, e: &Errs) -> String {
        match e {
            Errs::Set(v) => v.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(" | "),
            _ => String::new(),
        }
    }
    pub fn root(&self, e: &Expr) -> Option<Res> {
        match &e.kind {
            EK::Name(_) => self.names.get(&e.id).copied(),
            EK::Index(_, i) if matches!(i.kind, EK::Range(..)) => None,
            EK::Field(b, _) | EK::Index(b, _) => self.names.get(&e.id).copied().or_else(|| self.root(b)),
            _ => None,
        }
    }
}

pub const PRELUDE: &str = "enum IoError { NotFound(str), Denied(str), Other(str) }\nenum ParseError { Invalid(str) }\nenum RangeError { OutOfRange }\nstruct RawHtml { text: str }\n";
pub const MODULES: &[(&str, &[&str])] = &[
    ("fs", &["read_text", "read_bytes", "write_text", "write_bytes", "exists"]),
    ("io", &["read_line"]),
    ("env", &["args", "get"]),
    ("log", &["info", "error"]),
    ("task", &["cancelled"]),
    ("math", &["sqrt", "pow", "floor", "ceil", "abs", "sin", "cos", "min", "max", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "exp", "log", "log10", "log2", "cbrt", "hypot", "round", "trunc", "pi", "e", "is_nan", "is_finite"]),
    ("sys", &["db_open", "db_run", "db_close", "gpu_name", "gpu_run", "metal_available", "metal_device_name", "metal_matmul", "exit", "run", "listen", "port", "accept", "reply", "upgrade", "url_decode", "quote", "from_code", "bytes_to_str", "connect", "secure", "serve", "local_port", "connection", "send", "send_bytes", "receive", "recv_bytes", "close", "resolve", "udp", "send_to", "from", "random", "platform", "now_ms", "sleep_ms", "mono_ns", "local_offset_s", "ev_create", "ev_add", "ev_del", "ev_wait", "ev_close", "pipe_pair", "fd_write_u8", "fd_read_u8", "simd_isa", "simd_dot_f64", "simd_add_f64", "simd_mul_f64", "simd_axpy_f64", "simd_xor_bytes"]),
];

struct Ck<'a> {
    x: Info,
    ds: &'a mut Vec<Diag>,
    units: &'a [Unit],
    public: &'a HashSet<Id>,
    cur: usize,
    types: HashMap<(usize, String), usize>,
    aliases: HashMap<(usize, String), (TyExpr, bool)>,
    opening: Vec<(usize, String)>,
    fns: HashMap<(usize, String), usize>,
    methods: HashMap<(usize, String), usize>,
    consts: HashMap<(usize, String), usize>,
    ifaces: HashMap<(usize, String), usize>,
    contexts: Vec<(HashMap<String, usize>, Option<Ty>)>,
    tscope: HashMap<String, usize>,
    me: Option<Ty>,
    cur_iface: Option<usize>,
    method_iface: HashMap<(usize, String), usize>,
    protos: HashMap<(usize, usize, String), usize>,
    current: usize,
    uses: HashMap<usize, Vec<(Id, usize, Vec<Ty>)>>,
    opens: HashMap<usize, Vec<Ty>>,
    open_types: HashSet<usize>,
    open_consts: HashSet<usize>,
    scopes: Vec<HashMap<String, usize>>,
    ret: Ty,
    errs: Errs,
    fn_name: Option<Span>,
    loops: Vec<bool>,
    raw: usize,
    frames: Vec<(usize, Vec<usize>)>,
    fail_ok: bool,
    scoped: usize,
    held: bool,
    sending: bool,
    tasks: Vec<usize>,
    const_ints: HashMap<usize, i128>,
    const_vals: HashMap<usize, ConstVal>,
    const_item_locs: HashMap<usize, (usize, usize)>,
    const_fn_locs: HashMap<usize, (usize, usize)>,
    eval_const_stack: HashSet<usize>,
    in_const_fn: bool,
    in_defer: bool,
    in_comptime: usize,
    eq_checks: HashMap<usize, Vec<(Span, &'static str, Ty)>>,
    cap_uses: HashMap<usize, Caps>,
    cap_builtin_sites: HashMap<usize, Vec<(Span, Caps, String)>>,
    cap_calls: HashMap<usize, Vec<(usize, Span)>>,
}

pub fn check(units: &[Unit], public: &HashSet<Id>, is_test: bool, ds: &mut Vec<Diag>) -> Info {
    let mut c = Ck {
        x: Info::default(),
        ds,
        units,
        public,
        cur: 0,
        types: HashMap::new(),
        aliases: HashMap::new(),
        opening: Vec::new(),
        fns: HashMap::new(),
        methods: HashMap::new(),
        consts: HashMap::new(),
        ifaces: HashMap::new(),
        contexts: vec![],
        tscope: HashMap::new(),
        me: None,
        cur_iface: None,
        method_iface: HashMap::new(),
        protos: HashMap::new(),
        current: usize::MAX,
        uses: HashMap::new(),
        opens: HashMap::new(),
        open_types: HashSet::new(),
        open_consts: HashSet::new(),
        scopes: vec![],
        ret: Ty::Unit,
        errs: Errs::No,
        fn_name: None,
        loops: vec![],
        raw: 0,
        frames: vec![],
        fail_ok: false,
        scoped: 0,
        held: false,
        sending: false,
        tasks: vec![],
        const_ints: HashMap::new(),
        const_vals: HashMap::new(),
        const_item_locs: HashMap::new(),
        const_fn_locs: HashMap::new(),
        eval_const_stack: HashSet::new(),
        in_const_fn: false,
        in_defer: false,
        in_comptime: 0,
        eq_checks: HashMap::new(),
        cap_uses: HashMap::new(),
        cap_builtin_sites: HashMap::new(),
        cap_calls: HashMap::new(),
    };
    c.program(is_test);
    c.x.methods = c.methods;
    c.x
}
#[derive(Default)]
struct SqlText {
    quote: Option<char>,
    line: bool,
    block: bool,
    ended: bool,
}

impl SqlText {
    fn inside(&self) -> bool {
        self.quote.is_some() || self.line || self.block
    }
    fn read(&mut self, text: &str) -> Option<&'static str> {
        let mut wrong = None;
        let mut it = text.chars().peekable();
        while let Some(c) = it.next() {
            let next = it.peek().copied();
            if let Some(q) = self.quote {
                if c == q {
                    self.quote = None;
                }
            } else if self.line {
                self.line = c != '\n';
            } else if self.block {
                if c == '*' && next == Some('/') {
                    it.next();
                    self.block = false;
                }
            } else if c == '-' && next == Some('-') {
                it.next();
                self.line = true;
            } else if c == '/' && next == Some('*') {
                it.next();
                self.block = true;
            } else {
                if self.ended && !c.is_whitespace() && c != ';' {
                    wrong = Some(";");
                }
                match c {
                    '\'' | '"' | '`' => self.quote = Some(c),
                    '[' => self.quote = Some(']'),
                    ';' => self.ended = true,
                    '?' => wrong = Some("?"),
                    ':' | '@' | '$' if next.is_some_and(|n| n.is_alphanumeric() || n == '_') => wrong = Some(if c == ':' { ":" } else if c == '@' { "@" } else { "$" }),
                    _ => {}
                }
            }
        }
        wrong
    }
}

fn is_soft(e: &Expr) -> bool {
    is_lit(e)
        || matches!(e.kind, EK::Variant(None, ..))
        || matches!(&e.kind, EK::List(v) if v.is_empty())
        || matches!(&e.kind, EK::MapOf(v) if v.is_empty())
        || matches!(&e.kind, EK::Tuple(v) if v.iter().all(is_soft))
}

fn is_lit(e: &Expr) -> bool {
    match &e.kind {
        EK::Int(_) => true,
        EK::Neg(e) => is_lit(e),
        EK::Bin(op, a, b) => !matches!(*op, "==" | "!=" | "<" | "<=" | ">" | ">=") && is_lit(a) && is_lit(b),
        _ => false,
    }
}

impl Ck<'_> {
    fn err(&mut self, d: Diag) {
        self.ds.push(d);
    }
    fn program(&mut self, is_test: bool) {
        let units = self.units;
        let items = || units.iter().enumerate().flat_map(|(u, x)| x.items.iter().map(move |i| (u, i)));
        for (u, it) in items() {
            if let Item::Alias(n, target) = it {
                let taken = Self::prim(&n.name).is_some()
                    || matches!(n.name.as_str(), "Map" | "Mutex" | "Channel" | "Task" | "Atomic" | "Arena" | "Handle" | "Shared" | "Weak")
                    || self.aliases.insert((u, n.name.clone()), (target.clone(), self.public.contains(&n.id))).is_some()
                    || items().any(|(v, other)| v == u && matches!(other, Item::Struct(m, ..) | Item::Enum(m, ..) | Item::Interface(m, ..) if m.name == n.name));
                if taken {
                    let nm = &n.name;
                    self.err(Diag::new("E0106", n.span, msg!("the type `{nm}` is defined twice", "टाइप `{nm}` दो बार बनाया गया है")));
                }
            }
        }
        for (u, it) in items() {
            let (n, generics, kind, attrs) = match it {
                Item::Struct(n, g, _, a) => (n, g, DefKind::Struct(vec![]), a.clone()),
                Item::Enum(n, g, _) => (n, g, DefKind::Enum(vec![]), vec![]),
                _ => continue,
            };
            let old = self.types.get(&(u, n.name.clone())).or(self.types.get(&(0, n.name.clone()))).copied();
            if old.is_some() || matches!(n.name.as_str(), "Map" | "Mutex" | "Channel" | "Task" | "Atomic" | "Arena" | "Handle" | "Shared" | "Weak") {
                let nm = &n.name;
                let e = Diag::new("E0106", n.span, msg!("the type `{nm}` is defined twice", "टाइप `{nm}` दो बार बनाया गया है"));
                let e = match old.map(|d| &self.x.defs[d]) {
                    Some(d) if d.unit > 0 => e.note(d.span, msg!("first defined here", "पहली बार यहाँ")),
                    _ => e.help(msg!("`{nm}` is built in; choose another name", "`{nm}` पहले से मौजूद है; दूसरा नाम रखें")),
                };
                self.err(e);
            } else {
                self.types.insert((u, n.name.clone()), self.x.defs.len());
            }
            if self.public.contains(&n.id) {
                self.open_types.insert(self.x.defs.len());
            }
            let d = self.x.defs.len();
            let params: Vec<usize> = generics.iter().map(|g| self.new_param(&g.name.name)).collect();
            let args: Vec<Ty> = params.iter().map(|p| Ty::Param(*p)).collect();
            if !args.is_empty() {
                self.x.made.insert((d, args.clone()), d);
            }
            if self.units[u].std {
                self.x.std_types.insert(d);
            }
            self.x.defs.push(Def { name: n.name.clone(), span: n.span, kind, unit: u, hidden: HashSet::new(), params, base: d, args, tuple: false, attrs });
        }
        for (u, it) in items() {
            let Item::Interface(n, assocs, _) = it else { continue };
            let taken = self.types.contains_key(&(u, n.name.clone())) || self.types.contains_key(&(0, n.name.clone()));
            self.twice(taken || self.ifaces.contains_key(&(u, n.name.clone())) || matches!(n.name.as_str(), "Ord" | "Eq" | "Clone" | "Key"), n);
            self.ifaces.insert((u, n.name.clone()), self.x.ifaces.len());
            let me = self.new_param("Self");
            let public = self.public.contains(&n.id);
            let mut assoc = vec![];
            for a in assocs {
                self.twice(assoc.iter().any(|x: &(String, Span)| x.0 == a.name), a);
                assoc.push((a.name.clone(), a.span));
            }
            self.x.ifaces.push(Iface { name: n.name.clone(), span: n.span, unit: u, me, public, assoc, methods: vec![] });
        }
        for (u, x) in units.iter().enumerate() {
            self.cur = u;
            for l in x.links.values() {
                let Link::Type(m, n) = l else { continue };
                if self.ifaces.contains_key(&(*m, n.clone())) {
                    continue;
                }
                let s = x.items.iter().find_map(|i| if let Item::Import(p, _, s) = i { p.ends_with(&format!(".{n}")).then_some(*s) } else { None }).unwrap_or_default();
                self.type_in(*m, n, s);
            }
        }
        let mut d = 0;
        for (u, it) in items() {
            self.cur = u;
            let (Item::Struct(_, g, _, _) | Item::Enum(_, g, _)) = it else { continue };
            let params = self.x.defs[d].params.clone();
            self.bounds(g, &params);
            d += 1;
        }
        for (u, it) in items() {
            self.cur = u;
            let Item::Impl(iface, owner, names, _) = it else { continue };
            let Some(i) = self.find_iface(&iface.name) else {
                let n = &iface.name;
                self.err(Diag::new("E0104", iface.span, msg!("there is no interface named `{n}`", "`{n}` नाम का कोई interface नहीं है")));
                continue;
            };
            match self.types.get(&(u, owner.name.clone())).copied() {
                Some(d) => {
                    let again = !self.x.impls.insert((i, d));
                    self.twice(again, iface);
                    for nm in names {
                        self.method_iface.insert((d, nm.name.clone()), i);
                    }
                }
                None => {
                    self.ty(&TyExpr::Name(owner.name.clone(), owner.span));
                }
            }
        }
        d = 0;
        for (u, it) in items() {
            self.cur = u;
            if let Item::Struct(_, g, _, _) | Item::Enum(_, g, _) = it {
                self.tscope = g.iter().map(|g| g.name.name.clone()).zip(self.x.defs[d].params.iter().copied()).collect();
            }
            match it {
                Item::Struct(_, _, fs, attrs) => {
                    self.check_attrs(attrs, "struct", None);
                    let mut v: Vec<(String, Ty)> = vec![];
                    for (n, t) in fs {
                        self.twice(v.iter().any(|f| f.0 == n.name), n);
                        let t = self.ty(t);
                        if self.has_arena(&t) {
                            self.no_store(n.span);
                        }
                        v.push((n.name.clone(), t));
                        if !self.public.contains(&n.id) {
                            self.x.defs[d].hidden.insert(n.name.clone());
                        }
                    }
                    self.x.defs[d].kind = DefKind::Struct(v);
                    d += 1;
                }
                Item::Enum(_, _, vs) => {
                    let mut v: Vec<(String, Vec<Ty>)> = vec![];
                    for (n, ts) in vs {
                        self.twice(v.iter().any(|f| f.0 == n.name), n);
                        let ts: Vec<Ty> = ts.iter().map(|t| self.ty(t)).collect();
                        if ts.iter().any(|t| self.has_arena(t)) {
                            self.no_store(n.span);
                        }
                        v.push((n.name.clone(), ts));
                    }
                    self.x.defs[d].kind = DefKind::Enum(v);
                    d += 1;
                }
                _ => {}
            }
        }
        self.tscope.clear();
        self.x.ready = true;
        for d in std::mem::take(&mut self.x.waiting) {
            self.x.fill(d);
        }
        for i in 0..self.x.defs.len() {
            if self.x.defs[i].base == i && self.contains(&Ty::User(i), i, &mut HashSet::new(), true) {
                let n = self.x.defs[i].name.clone();
                self.err(Diag::new("E0107", self.x.defs[i].span, msg!("`{n}` contains itself, so its size would be infinite", "`{n}` के अंदर वही `{n}` है, इसलिए इसका आकार अनंत होगा"))
                    .help(msg!("store the inner values in a list: `[{n}]`", "अंदर की वैल्यू लिस्ट में रखें: `[{n}]`")));
            }
        }
        for (u, it) in items() {
            self.cur = u;
            let Item::Impl(iface, owner, _, assocs) = it else { continue };
            let (Some(i), Some(d)) = (self.find_iface(&iface.name), self.types.get(&(u, owner.name.clone())).copied()) else { continue };
            self.tscope.clear();
            let params = self.x.defs[d].params.clone();
            for p in &params {
                let pn = self.x.params[*p].name.clone();
                self.tscope.insert(pn, *p);
            }
            self.me = Some(Ty::User(d));
            self.cur_iface = Some(i);
            let mut seen_assoc = HashSet::new();
            for (aname, aty) in assocs {
                self.twice(!seen_assoc.insert(aname.name.clone()), aname);
                if !self.x.ifaces[i].assoc.iter().any(|a| a.0 == aname.name) {
                    let (an, itn) = (&aname.name, &self.x.ifaces[i].name);
                    self.err(Diag::new("E0133", aname.span, msg!("`{itn}` has no associated type `{an}`", "`{itn}` में `{an}` नाम का associated टाइप नहीं है")));
                }
                let resolved = self.ty(aty);
                self.x.assoc_types.insert((i, d, aname.name.clone()), resolved);
            }
            for (req_name, req_span) in self.x.ifaces[i].assoc.clone() {
                if !seen_assoc.contains(&req_name) {
                    let (on, itn) = (&owner.name, &self.x.ifaces[i].name);
                    self.err(Diag::new("E0133", iface.span, msg!("`{on}` still needs `type {req_name}` to be `{itn}`", "`{on}` को `{itn}` बनने के लिए `type {req_name}` भी चाहिए"))
                        .note(req_span, msg!("the associated type", "यह associated टाइप")));
                }
            }
            self.cur_iface = None;
            self.me = None;
            self.tscope.clear();
        }
        let mut i = 0;
        for (u, it) in items() {
            self.cur = u;
            let Item::Interface(_, _, fs) = it else { continue };
            self.interface(i, fs);
            i += 1;
        }
        for (u, idx) in units.iter().enumerate().flat_map(|(u, x)| (0..x.items.len()).map(move |idx| (u, idx))) {
            self.cur = u;
            if let Item::Fn(f) = &units[u].items[idx] {
                let k = self.x.sigs.len();
                if f.is_const {
                    self.const_fn_locs.insert(k, (u, idx));
                }
                self.sig(f);
            }
        }
        for (u, it) in items() {
            self.cur = u;
            if let Item::Impl(iface, owner, names, _) = it {
                self.implements(iface, owner, names);
            }
        }
        self.endless();
        let bad_size = self.ds.iter().any(|d| d.code == "E0107");
        if bad_size {
            return;
        }
        let mut const_idx_list = vec![];
        for (u, idx) in units.iter().enumerate().flat_map(|(u, x)| (0..x.items.len()).map(move |idx| (u, idx))) {
            self.cur = u;
            if let Item::Const(n, t, _, attrs) = &units[u].items[idx] {
                self.check_attrs(attrs, "const", None);
                let t = self.ty(t);
                if self.has_arena(&t) {
                    self.no_store(n.span);
                }
                self.twice(self.consts.contains_key(&(u, n.name.clone())), n);
                let cidx = self.x.consts.len();
                if self.public.contains(&n.id) {
                    self.open_consts.insert(cidx);
                }
                self.consts.insert((u, n.name.clone()), cidx);
                self.const_item_locs.insert(cidx, (u, idx));
                self.x.consts.push((n.name.clone(), t));
                self.x.const_attrs.push(attrs.clone());
                const_idx_list.push((cidx, u, idx));
            }
        }
        let mut k = 0;
        let mut main = None;
        for (u, it) in items() {
            self.cur = u;
            if let Item::Fn(f) = it {
                if u == 1 && f.name.name == "main" && f.owner.is_none() {
                    main = Some(k);
                }
                if f.is_const && !f.c {
                    self.current = k;
                    self.func(f, k);
                    self.current = usize::MAX;
                    self.tscope.clear();
                    self.me = None;
                }
                k += 1;
            }
        }
        for (cidx, u, idx) in const_idx_list {
            self.cur = u;
            let Item::Const(_, _, e, _) = &units[u].items[idx] else { continue };
            let t = self.x.consts[cidx].1.clone();
            self.scopes = vec![HashMap::new()];
            if let Some(s) = self.not_const(e) {
                self.err(Diag::new("E0127", s, msg!("a constant can only use simple values and other constants", "कॉन्स्टेंट में सिर्फ़ साधारण वैल्यू और दूसरे कॉन्स्टेंट आ सकते हैं"))
                    .help(msg!("compute this inside a function instead", "इसे किसी फ़ंक्शन के अंदर निकालें")));
                self.want(e, &t);
            } else {
                self.want(e, &t);
                if !self.has_bad(&t) {
                    if let Some(cv) = self.x.folded.get(&e.id).cloned() {
                        if let ConstVal::Int(v) = cv {
                            self.const_ints.insert(cidx, v);
                        }
                        self.const_vals.insert(cidx, cv);
                    } else if let Some(v) = self.const_int(e) {
                        self.const_ints.insert(cidx, v);
                        self.const_vals.insert(cidx, ConstVal::Int(v));
                    } else {
                        match self.eval_const_by_idx(cidx, &mut 0) {
                            Ok(cv) => {
                                if cv != ConstVal::Unit {
                                    self.x.folded.insert(e.id, cv.clone());
                                }
                                if let ConstVal::Int(v) = cv {
                                    self.const_ints.insert(cidx, v);
                                }
                                self.const_vals.insert(cidx, cv);
                            }
                            Err(ComptimeFail::StepLimit) => {
                                self.err(Diag::new("E0127", e.span, msg!("compile-time evaluation exceeded 10000 steps", "संकलन-समय मूल्यांकन 10000 चरणों से अधिक हो गया")));
                            }
                            Err(ComptimeFail::DivZero(sp)) => {
                                self.err(Diag::new("E0127", sp, msg!("division by zero during compile-time evaluation", "संकलन-समय मूल्यांकन के दौरान शून्य से भाग")));
                            }
                            Err(ComptimeFail::Overflow(sp)) => {
                                self.err(Diag::new("E0127", sp, msg!("arithmetic overflow during compile-time evaluation", "संकलन-समय मूल्यांकन के दौरान अंकगणितीय ओवरफ़्लो")));
                            }
                            Err(ComptimeFail::NotConst(sp)) => {
                                if !Self::is_composite_const(e) && !self.ds.iter().any(|d| d.code == "E0127") {
                                    self.err(Diag::new("E0127", sp, msg!("a constant can only use simple values and other constants", "कॉन्स्टेंट में सिर्फ़ साधारण वैल्यू और दूसरे कॉन्स्टेंट आ सकते हैं")));
                                }
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
        }
        k = 0;
        for (u, it) in items() {
            self.cur = u;
            match it {
                Item::Fn(f) => {
                    if !f.is_const && !f.c {
                        self.current = k;
                        self.func(f, k);
                        self.current = usize::MAX;
                        self.tscope.clear();
                        self.me = None;
                    }
                    k += 1;
                }
                Item::Test(_, b) => {
                    self.ret = Ty::Unit;
                    self.errs = Errs::Any;
                    self.fn_name = None;
                    self.scopes = vec![HashMap::new()];
                    self.block(b);
                }
                _ => {}
            }
        }
        self.expand();
        self.endless();
        self.check_caps(main);
        let has_entry = self.x.sigs.iter().any(|s| s.unit == 1 && s.owner.is_none() && (s.name == "_start" || s.attrs.iter().any(|a| matches!(a.kind, AttrKind::NoMangle))));
        match main {
            Some(m) => {
                let s = &self.x.sigs[m];
                if !s.params.is_empty() || s.ret != Ty::Unit || !s.generics.is_empty() {
                    let sp = s.span;
                    self.err(Diag::new("E0114", sp, msg!("`main` takes no parameters and returns nothing", "`main` कोई पैरामीटर नहीं लेता और कुछ लौटाता नहीं"))
                        .help(msg!("read arguments with `env.args()`", "आर्ग्युमेंट `env.args()` से पढ़ें")));
                }
            }
            None if !is_test && !has_entry => {
                self.err(Diag::new("E0115", Span::new(units[1].base, units[1].base), msg!("this program has no `fn main()`", "इस प्रोग्राम में `fn main()` नहीं है"))
                    .help(msg!("add `fn main() {{ }}`, where the program starts", "`fn main() {{ }}` जोड़ें, प्रोग्राम वहीं से शुरू होता है")));
            }
            _ => {}
        }
        if self.ds.iter().any(|d| d.is_error()) {
            return;
        }
        for i in 0..self.x.vars.len() {
            let v = &self.x.vars[i];
            if v.local && !v.used && matches!(&v.ty, Ty::Task(_, errs) if **errs != Errs::No) {
                let s = v.span;
                self.lost(s);
                continue;
            }
            if !v.local || self.units[v.unit].std || v.name.starts_with('_') || v.ty == Ty::Bad {
                continue;
            }
            let (n, s) = (v.name.clone(), v.span);
            if !v.used {
                self.err(Diag::new("W0001", s, msg!("`{n}` is never used", "`{n}` का कहीं इस्तेमाल नहीं हुआ"))
                    .help(msg!("remove it, or name it `_{n}`", "इसे हटा दें, या नाम `_{n}` रखें")).fix(s, format!("_{n}")));
            } else if v.mutable && !v.changed && !matches!(v.ty, Ty::Arena(_)) {
                self.err(Diag::new("W0002", s, msg!("`{n}` never changes", "`{n}` कभी बदलता नहीं")).help(msg!("use `let` instead of `var`", "`var` की जगह `let` लिखें")));
            }
        }
    }
    fn expand(&mut self) {
        let mut copies: Vec<(usize, Vec<Ty>)> = self.x.sigs.iter().enumerate().map(|(k, s)| (k, s.generics.iter().map(|p| Ty::Param(*p)).collect())).collect();
        let mut made = HashMap::new();
        let mut queue: Vec<usize> = (0..copies.len()).filter(|k| self.x.sigs[*k].generics.is_empty() && !self.x.sigs[*k].proto).collect();
        queue.push(usize::MAX);
        while let Some(c) = queue.pop() {
            let (k, args) = copies.get(c).cloned().unwrap_or((usize::MAX, vec![]));
            let map: HashMap<usize, Ty> = self.x.sigs.get(k).map(|s| s.generics.iter().copied().zip(args).collect()).unwrap_or_default();
            if !map.is_empty() {
                let mut used = self.opens.get(&k).cloned().unwrap_or_default();
                used.extend(self.x.sigs[k].params.iter().map(|p| p.2.clone()));
                used.push(self.x.sigs[k].ret.clone());
                for t in used {
                    self.x.subst(&t, &map);
                }
                for (span, op, ty) in self.eq_checks.get(&k).cloned().unwrap_or_default() {
                    let concrete = self.x.subst(&ty, &map);
                    if self.x.has_shared_cycle(&concrete) {
                        self.bad_eq_cycle(span, op, &concrete);
                    }
                }
            }
            for (id, callee, targs) in self.uses.get(&k).cloned().unwrap_or_default() {
                let mut targs: Vec<Ty> = targs.iter().map(|t| self.x.subst(t, &map)).collect();
                let mut target = callee;
                if self.x.sigs[callee].proto {
                    let me = self.x.sigs[callee].params[0].2.clone();
                    let Ty::User(d) = self.x.subst(&me, &map) else { continue };
                    let Some(&m) = self.methods.get(&(self.x.base(d), self.x.sigs[callee].name.clone())) else { continue };
                    target = m;
                    targs = self.x.defs[d].args.clone();
                }
                let n = if targs.is_empty() {
                    target
                } else {
                    let deep = copies.len() > MAX_TYPES || targs.iter().any(|t| self.x.nesting(t) > MAX_NEST);
                    if deep {
                        let (name, at) = (self.x.sigs[target].name.clone(), self.x.sigs[target].span);
                        self.err(Diag::new("E0107", at, msg!("`{name}` asks for a new type inside itself, without end", "`{name}` अपने अंदर हर बार एक नया टाइप माँगता है, जो कभी खत्म नहीं होगा")));
                        return;
                    }
                    *made.entry((target, targs.clone())).or_insert_with(|| {
                        copies.push((target, targs));
                        queue.push(copies.len() - 1);
                        copies.len() - 1
                    })
                };
                self.x.calls.insert((c, id), n);
            }
        }
        self.x.copies = copies;
    }
    fn unbound(&self, t: &Ty, vars: &[usize], map: &HashMap<usize, Ty>) -> bool {
        match t {
            Ty::Param(p) | Ty::Assoc(p, ..) => vars.contains(p) && !map.contains_key(p),
            Ty::List(t) | Ty::Array(t, _) | Ty::Opt(t) | Ty::Task(t, _) | Ty::Mutex(t) | Ty::Channel(t) | Ty::Arena(t) | Ty::Handle(t) | Ty::Shared(t) | Ty::Weak(t) => self.unbound(t, vars, map),
            Ty::Map(k, v) => self.unbound(k, vars, map) || self.unbound(v, vars, map),
            Ty::Fn(p, r) => p.iter().any(|t| self.unbound(t, vars, map)) || self.unbound(r, vars, map),
            Ty::User(d) => self.x.defs[*d].args.iter().any(|t| self.unbound(t, vars, map)),
            _ => false,
        }
    }
    fn unify(&self, want: &Ty, got: &Ty, vars: &[usize], map: &mut HashMap<usize, Ty>) {
        match (want, got) {
            (_, Ty::Bad | Ty::Never | Ty::Unit) => {}
            (Ty::Param(p), g) if vars.contains(p) => {
                map.entry(*p).or_insert_with(|| g.clone());
            }
            (Ty::Array(a, n), Ty::Array(b, m)) if n == m => self.unify(a, b, vars, map),
            (Ty::Opt(a), Ty::Opt(b)) | (Ty::List(a), Ty::List(b)) | (Ty::Mutex(a), Ty::Mutex(b)) | (Ty::Channel(a), Ty::Channel(b)) | (Ty::Handle(a), Ty::Handle(b)) | (Ty::Shared(a), Ty::Shared(b)) | (Ty::Weak(a), Ty::Weak(b)) | (Ty::Task(a, _), Ty::Task(b, _)) => self.unify(a, b, vars, map),
            (Ty::Arena(a), Ty::Arena(b)) if **b != Ty::Unit => self.unify(a, b, vars, map),
            (Ty::Fn(a, r), Ty::Fn(b, s)) => {
                a.iter().zip(b).for_each(|(x, y)| self.unify(x, y, vars, map));
                self.unify(r, s, vars, map);
            }
            (Ty::Map(a, b), Ty::Map(c, d)) => {
                self.unify(a, c, vars, map);
                self.unify(b, d, vars, map);
            }
            (Ty::User(a), Ty::User(b)) if self.x.base(*a) == self.x.base(*b) => {
                for (a, b) in self.x.defs[*a].args.iter().zip(&self.x.defs[*b].args) {
                    self.unify(a, b, vars, map);
                }
            }
            (Ty::Opt(a), g) => self.unify(a, g, vars, map),
            (w, Ty::Opt(g)) => self.unify(w, g, vars, map),
            _ => {}
        }
    }
    fn solve(&mut self, vars: &[usize], want: &[Ty], got: &[&Expr], ret: &Ty, hint: Option<&Ty>, map: &mut HashMap<usize, Ty>) {
        let mut likely = map.clone();
        if let Some(h) = hint {
            self.unify(ret, h, vars, &mut likely);
        }
        let (mut soft, mut seen, mut closures) = (vec![], vec![], vec![]);
        for (w, &e) in want.iter().zip(got) {
            if !self.unbound(w, vars, map) {
                let w = self.x.subst(w, map);
                self.want(e, &w);
            } else if matches!(e.kind, EK::Lambda(..)) {
                closures.push((w, e));
            } else if is_soft(e) {
                soft.push((w, e));
            } else {
                let guess = if self.unbound(w, vars, &likely) { None } else { Some(self.x.subst(w, &likely)) };
                let t = self.expr(e, guess.as_ref());
                self.unify(w, &t, vars, map);
                seen.push((w, e, t));
            }
        }
        if let Some(h) = hint {
            self.unify(ret, h, vars, map);
        }
        for (w, e) in soft {
            if !self.unbound(w, vars, map) {
                let w = self.x.subst(w, map);
                self.want(e, &w);
            } else {
                let t = self.expr(e, None);
                self.unify(w, &t, vars, map);
                seen.push((w, e, t));
            }
        }
        for (w, e) in closures {
            let guess = match w {
                Ty::Fn(ps, r) if ps.iter().all(|p| !self.unbound(p, vars, map)) => {
                    let ps = ps.iter().map(|p| self.x.subst(p, map)).collect();
                    let r = if self.unbound(r, vars, map) { Ty::Bad } else { self.x.subst(r, map) };
                    Some(Ty::Fn(ps, Box::new(r)))
                }
                _ => None,
            };
            let t = self.expr(e, guess.as_ref());
            self.unify(w, &t, vars, map);
            seen.push((w, e, t));
        }
        for (w, e, t) in seen {
            if !self.unbound(w, vars, map) {
                let w = self.x.subst(w, map);
                self.fit(e, &w, &t);
            }
        }
    }
    fn chosen(&mut self, vars: &[usize], map: &HashMap<usize, Ty>, s: Span) -> Option<Vec<Ty>> {
        let args: Vec<Ty> = vars.iter().filter_map(|p| map.get(p).cloned()).collect();
        if args.len() < vars.len() {
            let n = vars.iter().filter(|p| !map.contains_key(p)).map(|p| self.x.params[*p].name.clone()).collect::<Vec<_>>().join(", ");
            if !self.ds.iter().any(|d| d.code.starts_with('E')) {
                self.err(Diag::new("E0117", s, msg!("which type is `{n}` here?", "यहाँ `{n}` कौन सा टाइप है?"))
                    .help(msg!("write the type: `let x: Stack<i64> = Stack.new()`", "टाइप लिखें: `let x: Stack<i64> = Stack.new()`")));
            }
            return None;
        }
        if args.iter().any(|t| self.has_bad(t)) {
            return None;
        }
        if args.iter().any(|t| self.has_arena(t)) {
            self.no_store(s);
            return None;
        }
        self.check_bounds(vars, &args, s);
        Some(args)
    }
    fn endless(&mut self) {
        let Some(d) = self.x.endless else { return };
        if self.ds.iter().any(|d| d.code == "E0107") {
            return;
        }
        let (n, at) = (self.x.defs[d].name.clone(), self.x.defs[d].span);
        self.err(Diag::new("E0107", at, msg!("`{n}` asks for a new type inside itself, without end", "`{n}` अपने अंदर हर बार एक नया टाइप माँगता है, जो कभी खत्म नहीं होगा")));
    }
    fn new_param(&mut self, name: &str) -> usize {
        self.x.params.push(TParam { name: name.into(), bounds: vec![] });
        self.x.params.len() - 1
    }
    fn find_iface(&self, n: &str) -> Option<usize> {
        if let Some((m, t)) = n.split_once('.') {
            let Some(Link::Module(u)) = self.link(m) else { return None };
            return self.ifaces.get(&(*u, t.to_string())).copied().filter(|i| self.x.ifaces[*i].public);
        }
        if let Some(i) = self.ifaces.get(&(self.cur, n.to_string())) {
            return Some(*i);
        }
        let Some(Link::Type(u, t)) = self.link(n) else { return None };
        self.ifaces.get(&(*u, t.clone())).copied().filter(|i| self.x.ifaces[*i].public)
    }
    fn bounds(&mut self, generics: &[Generic], params: &[usize]) {
        for (g, &p) in generics.iter().zip(params) {
            for b in &g.bounds {
                let bound = match b.name.as_str() {
                    "Ord" => Some(Bound::Ord),
                    "Key" => Some(Bound::Key),
                    "Eq" | "Clone" => None,
                    n => match self.find_iface(n) {
                        Some(i) => Some(Bound::Iface(i)),
                        None => {
                            self.err(Diag::new("E0104", b.span, msg!("there is no interface named `{n}`", "`{n}` नाम का कोई interface नहीं है"))
                                .help(msg!("built in: `Ord`, `Key`, `Eq`, `Clone`", "पहले से मौजूद: `Ord`, `Key`, `Eq`, `Clone`")));
                            None
                        }
                    },
                };
                self.x.params[p].bounds.extend(bound);
            }
        }
    }
    fn ordered(&self, t: &Ty) -> bool {
        match t {
            Ty::Int(_) | Ty::F32 | Ty::F64 | Ty::Str => true,
            Ty::Param(p) => self.x.params[*p].bounds.contains(&Bound::Ord),
            _ => false,
        }
    }
    fn keyable(&self, t: &Ty) -> bool {
        match t {
            Ty::Int(_) | Ty::Str | Ty::Bool => true,
            Ty::Param(p) => self.x.params[*p].bounds.contains(&Bound::Key),
            _ => false,
        }
    }
    fn satisfies(&self, t: &Ty, b: Bound) -> bool {
        match (t, b) {
            (Ty::Bad, _) => true,
            (t, Bound::Ord) => self.ordered(t),
            (t, Bound::Key) => self.keyable(t),
            (Ty::User(d), Bound::Iface(i)) => self.x.impls.contains(&(i, self.x.base(*d))),
            (Ty::Param(p), b) => self.x.params[*p].bounds.contains(&b),
            _ => false,
        }
    }
    fn check_bounds(&mut self, params: &[usize], args: &[Ty], s: Span) {
        for (&p, t) in params.iter().zip(args) {
            for b in self.x.params[p].bounds.clone() {
                if self.satisfies(t, b) {
                    continue;
                }
                let kind = t.clone();
                let (t, n) = (self.x.show(t), self.x.params[p].name.clone());
                let need = match b {
                    Bound::Ord => "Ord".to_string(),
                    Bound::Key => "Key".to_string(),
                    Bound::Iface(i) => self.x.ifaces[i].name.clone(),
                };
                let d = Diag::new("E0132", s, msg!("`{t}` is not `{need}`, which `{n}` needs", "`{t}`, `{need}` नहीं है, जबकि `{n}` को यह चाहिए"));
                self.err(match b {
                    Bound::Ord => d.help(msg!("numbers and text have an order", "क्रम सिर्फ़ संख्या और टेक्स्ट में होता है")),
                    Bound::Key => d.help(msg!("keys are `str`, whole numbers or `bool`", "कुंजी `str`, पूरी संख्या या `bool` होती है")),
                    Bound::Iface(_) => d.help(match kind {
                        Ty::User(u) if !self.x.defs[u].tuple => msg!("write `impl {need} for {t}`", "`impl {need} for {t}` लिखें"),
                        Ty::Param(_) => msg!("add the bound `{t}: {need}`", "`{t}: {need}` लिखें"),
                        _ => msg!("only a struct or enum can have `impl`; put the value in a struct", "`impl` सिर्फ़ struct या enum पर लगता है; वैल्यू को struct में रखें"),
                    }),
                });
            }
        }
    }
    fn interface(&mut self, i: usize, fs: &[Func]) {
        let me = self.x.ifaces[i].me;
        self.x.params[me].bounds = vec![Bound::Iface(i)];
        let mut out: Vec<Method> = vec![];
        for f in fs {
            self.me = Some(Ty::Param(me));
            self.twice(out.iter().any(|m| m.name == f.name.name), &f.name);
            if !f.generics.is_empty() {
                self.err(Diag::new("E0900", f.name.span, msg!("a generic function inside an interface is part of the design but arrives later", "interface के अंदर generic फ़ंक्शन अभी नहीं है, बाद में आएगा")));
            }
            if f.params.first().is_none_or(|p| p.ty.is_some()) {
                let n = &f.name.name;
                self.err(Diag::new("E0133", f.name.span, msg!("`{n}` must take `self` as its first parameter", "`{n}` का पहला पैरामीटर `self` होना चाहिए")));
                continue;
            }
            let params: Vec<(Mode, String, Ty)> = f.params.iter().map(|p| (p.mode, p.name.name.clone(), p.ty.as_ref().map(|t| self.ty(t)).unwrap_or(Ty::Param(me)))).collect();
            let ret = f.ret.as_ref().map(|t| self.ty(t)).unwrap_or(Ty::Unit);
            for ((mode, _, t), p) in params.iter().zip(&f.params) {
                self.check_arena_param(*mode, t, p.name.span);
            }
            if self.has_arena(&ret) {
                self.no_return(f.name.span);
            }
            let errs = self.fails(f);
            let needs = parse_caps(&f.needs);
            out.push(Method { name: f.name.name.clone(), span: f.name.span, params, ret, errs, needs });
        }
        self.me = None;
        self.x.ifaces[i].methods = out;
    }
    fn implements(&mut self, iface: &Ident, owner: &Ident, names: &[Ident]) {
        let (Some(i), Some(d)) = (self.find_iface(&iface.name), self.types.get(&(self.cur, owner.name.clone())).copied()) else { return };
        let (it, on) = (self.x.ifaces[i].name.clone(), owner.name.clone());
        let map: HashMap<usize, Ty> = [(self.x.ifaces[i].me, Ty::User(d))].into();
        let mut missing = vec![];
        for j in 0..self.x.ifaces[i].methods.len() {
            let m = &self.x.ifaces[i].methods[j];
            let (n, at, params, ret, errs, needs) = (m.name.clone(), m.span, m.params.clone(), m.ret.clone(), m.errs.clone(), m.needs);
            if !names.iter().any(|x| x.name == n) {
                missing.push(n);
                continue;
            }
            let Some(&k) = self.methods.get(&(d, n.clone())) else { continue };
            let s = self.x.sigs[k].clone();
            let params: Vec<(Mode, Ty)> = params.iter().map(|p| (p.0, self.x.subst(&p.2, &map))).collect();
            let ret = self.x.subst(&ret, &map);
            let same = s.has_self && s.ret == ret && s.errs == errs && s.needs == needs && s.generics == self.x.defs[d].params && s.params.iter().map(|p| (p.0, p.2.clone())).eq(params);
            if !same {
                self.err(Diag::new("E0133", s.span, msg!("`{n}` does not match the one in `{it}`", "`{n}`, `{it}` वाले से मेल नहीं खाता"))
                    .note(at, msg!("it is declared here", "यहाँ बताया गया है")));
            }
        }
        if !missing.is_empty() {
            let m = missing.join(", ");
            self.err(Diag::new("E0133", iface.span, msg!("`{on}` still needs `{m}` to be `{it}`", "`{on}` को `{it}` बनने के लिए `{m}` भी चाहिए"))
                .note(self.x.ifaces[i].span, msg!("the interface", "यह interface")));
        }
        for x in names {
            if !self.x.ifaces[i].methods.iter().any(|m| m.name == x.name) {
                let n = &x.name;
                self.err(Diag::new("E0133", x.span, msg!("`{it}` has no function `{n}`", "`{it}` में `{n}` नाम का फ़ंक्शन नहीं है"))
                    .help(msg!("move it into `impl {on}`", "इसे `impl {on}` में रखें")));
            }
        }
    }
    fn proto(&mut self, p: usize, name: &str) -> Option<usize> {
        for b in self.x.params[p].bounds.clone() {
            let Bound::Iface(i) = b else { continue };
            let Some(j) = self.x.ifaces[i].methods.iter().position(|m| m.name == name) else { continue };
            if let Some(&k) = self.protos.get(&(p, i, name.to_string())) {
                return Some(k);
            }
            let map: HashMap<usize, Ty> = [(self.x.ifaces[i].me, Ty::Param(p))].into();
            let m = &self.x.ifaces[i].methods[j];
            let (span, params, ret, errs, needs, unit) = (m.span, m.params.clone(), m.ret.clone(), m.errs.clone(), m.needs, self.x.ifaces[i].unit);
            let params = params.into_iter().map(|q| (q.0, q.1, self.x.subst(&q.2, &map))).collect();
            let ret = self.x.subst(&ret, &map);
            let k = self.x.sigs.len();
            self.x.sigs.push(Sig { name: name.into(), owner: None, span, params, has_self: true, ret, errs, needs, unit, public: true, generics: vec![], proto: true, c: false, attrs: vec![], is_const: false });
            self.contexts.push((HashMap::new(), None));
            self.protos.insert((p, i, name.to_string()), k);
            return Some(k);
        }
        None
    }
    fn is_composite_const(e: &Expr) -> bool {
        match &e.kind {
            EK::List(_) | EK::Repeat(..) | EK::Tuple(_) | EK::Struct(..) | EK::Variant(..) => true,
            EK::TyCall(f, _, _) => matches!(&f.kind, EK::Name(n) if matches!(n.as_str(), "size_of" | "align_of" | "offset_of")),
            _ => false,
        }
    }
    fn not_const(&self, e: &Expr) -> Option<Span> {
        if matches!(e.kind, EK::Comptime(_)) {
            return None;
        }
        let bad = match &e.kind {
            EK::Try(_) | EK::Match(..) | EK::Lambda(..) | EK::MapOf(..) | EK::Sql(..) | EK::Asm(..) => true,
            EK::Call(f, _) => match &f.kind {
                EK::Field(b, _) => matches!(&b.kind, EK::Name(m) if !matches!(self.link(m), Some(Link::Builtin(b)) if b == "math")),
                EK::Name(n) => !self.fns.get(&(self.cur, n.clone())).is_some_and(|&k| self.x.sigs[k].is_const),
                _ => true,
            },
            EK::TyCall(f, _, _) => !matches!(&f.kind, EK::Name(n) if matches!(n.as_str(), "size_of" | "align_of" | "offset_of")),
            _ => false,
        };
        let mut found = bad.then_some(e.span);
        crate::moves::children(e, &mut |c| found = found.or_else(|| self.not_const(c)));
        found
    }
    fn twice(&mut self, dup: bool, n: &Ident) {
        if dup {
            let m = &n.name;
            self.err(Diag::new("E0106", n.span, msg!("`{m}` is defined twice", "`{m}` दो बार बनाया गया है")));
        }
    }
    fn contains(&self, t: &Ty, d: usize, seen: &mut HashSet<usize>, top: bool) -> bool {
        match t {
            Ty::User(i) if *i == d && !top => true,
            Ty::User(i) => {
                if !seen.insert(*i) {
                    return false;
                }
                match &self.x.defs[*i].kind {
                    DefKind::Struct(f) => f.iter().any(|f| self.contains(&f.1, d, seen, false)),
                    DefKind::Enum(v) => v.iter().flat_map(|v| &v.1).any(|t| self.contains(t, d, seen, false)),
                }
            }
            Ty::Opt(t) => self.contains(t, d, seen, false),
            _ => false,
        }
    }
    fn link(&self, n: &str) -> Option<&Link> {
        self.units[self.cur].links.get(n)
    }
    fn type_in(&mut self, m: usize, n: &str, s: Span) -> Ty {
        match self.types.get(&(m, n.to_string())).copied() {
            Some(d) => {
                if !self.open_types.contains(&d) {
                    self.private(n, s, self.x.defs[d].span);
                }
                Ty::User(d)
            }
            None => {
                let names: Vec<String> = self.types.keys().filter(|k| k.0 == m).map(|k| k.1.clone()).collect();
                let mut d = Diag::new("E0104", s, msg!("there is no type named `{n}` in that module", "उस मॉड्यूल में `{n}` नाम का टाइप नहीं है"));
                if let Some(g) = closest(n, names.iter().map(|s| s.as_str())) {
                    d = d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?"));
                }
                self.err(d);
                Ty::Bad
            }
        }
    }
    fn private(&mut self, n: &str, s: Span, at: Span) {
        let mut d = Diag::new("E0131", s, msg!("`{n}` is private to its own file", "`{n}` सिर्फ़ अपनी फ़ाइल के अंदर चलता है"));
        if !self.units[self.x.defs.iter().find(|x| x.span == at).map(|d| d.unit).unwrap_or(0)].std {
            d = d.note(at, msg!("write `pub` here to share it", "बाँटने के लिए यहाँ `pub` लिखें"));
        }
        self.err(d);
    }
    fn prim(n: &str) -> Option<Ty> {
        Some(match n {
            "f32" => Ty::F32,
            "f64" => Ty::F64,
            "bool" => Ty::Bool,
            "str" => Ty::Str,
            "never" => Ty::Never,
            _ => Ty::Int(INTS.iter().find(|i| **i == n)?),
        })
    }
    fn generic(&self, n: &str) -> Option<usize> {
        if self.tscope.contains_key(n) || Self::prim(n).is_some() {
            return None;
        }
        self.find_type(n).filter(|d| !self.x.defs[*d].params.is_empty())
    }
    fn ty(&mut self, t: &TyExpr) -> Ty {
        match t {
            TyExpr::Of(n, args, s) => {
                if n == "Atomic" {
                    self.err(Diag::new("E0123", *s, msg!("`Atomic` holds `i64` and takes no type arguments", "`Atomic` में `i64` रहता है, इसमें टाइप आर्ग्युमेंट नहीं लिखते")));
                    return Ty::Bad;
                }
                let args: Vec<Ty> = args.iter().map(|a| self.ty(a)).collect();
                if matches!(n.as_str(), "Mutex" | "Channel" | "Task" | "Arena" | "Handle" | "Shared" | "Weak") {
                    if args.len() != 1 {
                        let b = args.len();
                        self.err(Diag::new("E0123", *s, msg!("`{n}` takes 1 type(s), but {b} given", "`{n}` में 1 टाइप आते हैं, पर {b} दिए गए")));
                        return Ty::Bad;
                    }
                    let held = Box::new(args[0].clone());
                    if n == "Arena" && self.has_arena(&held) {
                        self.no_store(*s);
                        return Ty::Bad;
                    }
                    return match n.as_str() {
                        "Mutex" => Ty::Mutex(held),
                        "Channel" => Ty::Channel(held),
                        "Arena" => Ty::Arena(held),
                        "Handle" => Ty::Handle(held),
                        "Shared" => Ty::Shared(held),
                        "Weak" => Ty::Weak(held),
                        _ => Ty::Task(held, Box::new(Errs::No)),
                    };
                }
                if n == "Ptr" && self.find_type(n).is_none() {
                    if args.len() != 1 {
                        let b = args.len();
                        self.err(Diag::new("E0123", *s, msg!("`Ptr` takes 1 type, but {b} given", "`Ptr` में 1 टाइप आता है, पर {b} दिए गए")));
                        return Ty::Bad;
                    }
                    if self.has_arena(&args[0]) {
                        self.no_store(*s);
                        return Ty::Bad;
                    }
                    return self.ptr_ty(args[0].clone());
                }
                let Ty::User(d) = self.ty_name(n, *s, true) else { return Ty::Bad };
                let params = self.x.defs[d].params.clone();
                if params.len() != args.len() {
                    let (a, b) = (params.len(), args.len());
                    self.err(Diag::new("E0123", *s, msg!("`{n}` takes {a} type(s), but {b} given", "`{n}` में {a} टाइप आते हैं, पर {b} दिए गए")));
                    return Ty::Bad;
                }
                self.check_bounds(&params, &args, *s);
                Ty::User(self.x.instance(d, args))
            }
            TyExpr::List(t) => Ty::List(Box::new(self.ty(t))),
            TyExpr::Array(t, n, s) => {
                let inner = self.ty(t);
                if !(1..=4096).contains(n) {
                    self.err(Diag::new("E0157", *s, msg!("a fixed array size must be a whole number from 1 to 4096, not `{n}`", "फिक्स्ड ऐरे का आकार 1 से 4096 के बीच की पूरी संख्या होनी चाहिए, `{n}` नहीं"))
                        .help(msg!("use a list `[{0}]` if the size is dynamic or larger", "अगर आकार बदलता है या बड़ा है तो लिस्ट `[{0}]` लिखें", self.x.show(&inner))));
                    return Ty::Bad;
                }
                Ty::Array(Box::new(inner), *n as usize)
            }
            TyExpr::Tuple(ts) => {
                let ts: Vec<Ty> = ts.iter().map(|t| self.ty(t)).collect();
                if ts.len() < 2 { Ty::Bad } else { self.x.tuple(ts) }
            }
            TyExpr::Fn(p, r) => {
                let p = p.iter().map(|t| self.ty(t)).collect();
                let r = r.as_ref().map_or(Ty::Unit, |t| self.ty(t));
                Ty::Fn(p, Box::new(r))
            }
            TyExpr::Opt(t) => Ty::Opt(Box::new(self.ty(t))),
            TyExpr::Map(k, v, s) => {
                let (k, v) = (self.ty(k), self.ty(v));
                if !self.keyable(&k) && k != Ty::Bad {
                    let n = self.x.show(&k);
                    let generic = matches!(k, Ty::Param(_));
                    self.err(Diag::new("E0129", *s, msg!("`{n}` cannot be the key of a map", "`{n}` मैप की कुंजी नहीं बन सकता"))
                        .help(if generic { msg!("add the bound `{n}: Key`", "`{n}: Key` लिखें") } else { msg!("keys are `str`, whole numbers or `bool`", "कुंजी `str`, पूरी संख्या या `bool` होती है") }));
                }
                Ty::Map(Box::new(k), Box::new(v))
            }
            TyExpr::Name(n, s) => self.ty_name(n, *s, false),
        }
    }
    fn alias(&mut self, n: &str, s: Span) -> Option<Ty> {
        let (unit, name) = match n.split_once('.') {
            Some((m, t)) => match self.link(m) {
                Some(Link::Module(u)) => (*u, t.to_string()),
                _ => return None,
            },
            None if self.aliases.contains_key(&(self.cur, n.to_string())) => (self.cur, n.to_string()),
            None if self.aliases.contains_key(&(0, n.to_string())) => (0, n.to_string()),
            None => match self.link(n) {
                Some(Link::Type(u, t)) => (*u, t.clone()),
                _ => return None,
            },
        };
        let (target, open) = self.aliases.get(&(unit, name.clone()))?.clone();
        if unit != self.cur && unit != 0 && !open {
            self.err(Diag::new("E0131", s, msg!("`{n}` is private to its own file", "`{n}` सिर्फ़ अपनी फ़ाइल के अंदर चलता है")));
        }
        let key = (unit, name);
        if self.opening.contains(&key) {
            self.err(Diag::new("E0104", s, msg!("the type `{n}` is made from itself", "टाइप `{n}` अपने ही से बना है")));
            return Some(Ty::Bad);
        }
        self.opening.push(key);
        let here = std::mem::replace(&mut self.cur, unit);
        let found = self.ty(&target);
        self.cur = here;
        self.opening.pop();
        Some(found)
    }
    fn ty_name(&mut self, n: &String, s: Span, with_args: bool) -> Ty {
                if !with_args && !self.tscope.contains_key(n) {
                    if let Some(found) = self.alias(n, s) {
                        return found;
                    }
                }
                if let Some(&p) = self.tscope.get(n) {
                    return Ty::Param(p);
                }
                if let (true, Some(t)) = (n == "Self", self.me.clone()) {
                    return t;
                }
                if let Some(d) = self.generic(n).filter(|_| !with_args) {
                    let c = self.x.defs[d].params.iter().map(|p| self.x.params[*p].name.clone()).collect::<Vec<_>>().join(", ");
                    self.err(Diag::new("E0123", s, msg!("write which types `{n}` holds: `{n}<{c}>`", "`{n}` में कौन से टाइप हैं, लिखें: `{n}<{c}>`")));
                    return Ty::Bad;
                }
                if self.find_iface(n).is_some() {
                    self.err(Diag::new("E0104", s, msg!("`{n}` is an interface, not a type", "`{n}` एक interface है, टाइप नहीं"))
                        .help(msg!("use it as a bound: `fn f<T: {n}>(x: T)`", "इसे bound की तरह लिखें: `fn f<T: {n}>(x: T)`")));
                    return Ty::Bad;
                }
                if let Some(t) = Self::prim(n) {
                    return t;
                }
                if let Some((base, assoc)) = n.split_once('.') {
                    if base == "Self" {
                        match self.me.clone() {
                            Some(Ty::Param(p)) => {
                                for b in &self.x.params[p].bounds {
                                    if let Bound::Iface(i) = b {
                                        if self.x.ifaces[*i].assoc.iter().any(|a| a.0 == assoc) {
                                            return Ty::Assoc(p, *i, assoc.to_string());
                                        }
                                    }
                                }
                            }
                            Some(Ty::User(d)) => {
                                let bd = self.x.base(d);
                                if let Some(i) = self.cur_iface {
                                    if let Some(t) = self.x.resolve_assoc(d, i, assoc) {
                                        return t;
                                    }
                                }
                                let hits: Vec<usize> = self.x.assoc_types.keys().filter(|(_, def_d, nm)| *def_d == bd && nm == assoc).map(|(i, _, _)| *i).collect();
                                if hits.len() == 1 {
                                    if let Some(t) = self.x.resolve_assoc(d, hits[0], assoc) {
                                        return t;
                                    }
                                }
                            }
                            _ => {}
                        }
                        self.err(Diag::new("E0104", s, msg!("there is no associated type `{n}`", "`{n}` नाम का कोई associated टाइप नहीं है")));
                        return Ty::Bad;
                    }
                    if let Some(&p) = self.tscope.get(base) {
                        for b in &self.x.params[p].bounds {
                            if let Bound::Iface(i) = b {
                                if self.x.ifaces[*i].assoc.iter().any(|a| a.0 == assoc) {
                                    return Ty::Assoc(p, *i, assoc.to_string());
                                }
                            }
                        }
                        self.err(Diag::new("E0104", s, msg!("`{base}` has no associated type `{assoc}`", "`{base}` में `{assoc}` नाम का associated टाइप नहीं है")));
                        return Ty::Bad;
                    }
                    if let Some(d) = self.types.get(&(self.cur, base.to_string())).or(self.types.get(&(0, base.to_string()))).copied() {
                        let bd = self.x.base(d);
                        let hits: Vec<usize> = self.x.assoc_types.keys().filter(|(_, def_d, nm)| *def_d == bd && nm == assoc).map(|(i, _, _)| *i).collect();
                        if hits.len() == 1 {
                            if let Some(t) = self.x.resolve_assoc(d, hits[0], assoc) {
                                return t;
                            }
                        }
                    }
                    if let Some(Link::Module(u)) = self.link(base) {
                        return self.type_in(*u, assoc, s);
                    }
                    self.unknown(base, Span::new(s.lo, s.lo + base.len()), false);
                    return Ty::Bad;
                }
                if let Some(d) = self.types.get(&(self.cur, n.clone())).or(self.types.get(&(0, n.clone()))) {
                    return Ty::User(*d);
                }
                if let Some(Link::Type(m, t)) = self.link(n) {
                    return self.types.get(&(*m, t.clone())).map(|d| Ty::User(*d)).unwrap_or(Ty::Bad);
                }
                if n == "Atomic" {
                    return Ty::Atomic;
                }
                if matches!(n.as_str(), "Mutex" | "Channel" | "Task" | "Arena" | "Handle" | "Shared" | "Weak") {
                    self.err(Diag::new("E0123", s, msg!("write which type `{n}` holds: `{n}<i64>`", "`{n}` में कौन सा टाइप है, लिखें: `{n}<i64>`")));
                    return Ty::Bad;
                }
                if n == "Ptr" && self.find_type(n).is_none() {
                    self.err(Diag::new("E0123", s, msg!("write which type `Ptr` holds: `Ptr<u64>`", "`Ptr` में कौन सा टाइप है, लिखें: `Ptr<u64>`")));
                    return Ty::Bad;
                }
                if n == "Map" {
                    self.err(Diag::new("E0117", s, msg!("what does this map hold?", "इस मैप में क्या रहेगा?")).help(msg!("write both types: `Map<str, i64>`", "दोनों टाइप लिखें: `Map<str, i64>`")));
                    return Ty::Bad;
                }
                let known = match n.as_str() {
                    "int" | "integer" | "Int" | "Integer" | "long" => Some("i64".to_string()),
                    "string" | "String" | "text" | "Str" => Some("str".into()),
                    "float" | "double" | "Float" | "number" => Some("f64".into()),
                    "boolean" | "Bool" | "Boolean" => Some("bool".into()),
                    "byte" | "char" => Some("u8".into()),
                    _ => closest(n, self.types.keys().filter(|k| k.0 == 0 || k.0 == self.cur).map(|k| k.1.as_str()).chain(INTS.iter().copied()).chain(["str", "bool", "f64", "f32", "Map", "Atomic", "Arena", "Handle", "Shared", "Weak", "Ptr"])),
                };
                let mut d = Diag::new("E0104", s, msg!("there is no type named `{n}`", "`{n}` नाम का कोई टाइप नहीं है"));
                if let Some(k) = known {
                    d = d.help(msg!("did you mean `{k}`?", "क्या आप `{k}` लिखना चाहते थे?")).fix(s, k);
                } else {
                    match n.as_str() {
                        "Vec" | "List" | "Array" | "ArrayList" => d = d.help(msg!("write a list type as `[T]`, like `[i64]`", "लिस्ट का टाइप `[T]` लिखें, जैसे `[i64]`")),
                        "Option" | "Maybe" | "Nullable" => d = d.help(msg!("write an optional type as `T?`, like `i64?`", "वैकल्पिक टाइप `T?` लिखें, जैसे `i64?`")),
                        "HashMap" | "BTreeMap" | "Dict" | "Dictionary" => d = d.help(msg!("write a map type as `Map<str, i64>`", "मैप का टाइप `Map<str, i64>` लिखें")),
                        _ => {}
                    }
                }
                self.err(d);
                Ty::Bad
    }
    fn check_attrs(&mut self, attrs: &[Attr], target: &str, f: Option<&Func>) {
        for a in attrs {
            match (&a.kind, target) {
                (AttrKind::Packed, "struct") | (AttrKind::Bitfield, "struct") | (AttrKind::Align(_), "struct" | "fn") | (AttrKind::Section(_), "fn" | "const") => {}
                (AttrKind::Interrupt, "fn") => {
                    if let Some(f) = f {
                        if !f.generics.is_empty() || !matches!(f.fails, Fails::No) {
                            self.err(Diag::new("E0164", a.span, msg!("`@interrupt` cannot be used on a generic or failing function", "`@interrupt` generic या `fails` वाले फ़ंक्शन पर नहीं लगता")));
                        }
                    }
                }
                (AttrKind::NoMangle, "fn") => {
                    if let Some(f) = f {
                        if !f.generics.is_empty() || f.owner.is_some() || f.c {
                            self.err(Diag::new("E0164", a.span, msg!("`@no_mangle` only applies to top-level Pranish functions without generics", "`@no_mangle` सिर्फ़ बिना generics वाले टॉप-लेवल Pranish फ़ंक्शन पर लगता है")));
                        }
                    }
                }
                (AttrKind::Packed, _) => {
                    self.err(Diag::new("E0164", a.span, msg!("`@packed` is only allowed on a `struct`", "`@packed` सिर्फ़ `struct` पर लगता है")));
                }
                (AttrKind::Bitfield, _) => {
                    self.err(Diag::new("E0164", a.span, msg!("`@bitfield` is only allowed on a `struct`", "`@bitfield` सिर्फ़ `struct` पर लगता है")));
                }
                (AttrKind::Align(_), _) => {
                    self.err(Diag::new("E0164", a.span, msg!("`@align` is only allowed on a `struct` or `fn`", "`@align` सिर्फ़ `struct` या `fn` पर लगता है")));
                }
                (AttrKind::Section(_), _) => {
                    self.err(Diag::new("E0164", a.span, msg!("`@section` is only allowed on a `fn` or `const`", "`@section` सिर्फ़ `fn` या `const` पर लगता है")));
                }
                (AttrKind::Interrupt, _) => {
                    self.err(Diag::new("E0164", a.span, msg!("`@interrupt` is only allowed on a `fn`", "`@interrupt` सिर्फ़ `fn` पर लगता है")));
                }
                (AttrKind::NoMangle, _) => {
                    self.err(Diag::new("E0164", a.span, msg!("`@no_mangle` is only allowed on a `fn`", "`@no_mangle` सिर्फ़ `fn` पर लगता है")));
                }
            }
        }
    }
    fn sig(&mut self, f: &Func) {
        self.check_attrs(&f.attrs, "fn", Some(f));
        let owner = match &f.owner {
            Some(o) => match self.types.get(&(self.cur, o.name.clone())) {
                Some(d) => Some(*d),
                None => {
                    self.ty(&TyExpr::Name(o.name.clone(), o.span));
                    None
                }
            },
            None => None,
        };
        let mut generics = owner.map(|d| self.x.defs[d].params.clone()).unwrap_or_default();
        self.tscope.clear();
        if !f.owner_args.is_empty() {
            let (a, b) = (generics.len(), f.owner_args.len());
            if owner.is_some() && a != b {
                let s = f.owner_args[0].span;
                self.err(Diag::new("E0123", s, msg!("this type takes {a} type(s), but {b} given", "इस टाइप में {a} टाइप आते हैं, पर {b} दिए गए")));
            }
            for (n, p) in f.owner_args.iter().zip(&generics) {
                self.tscope.insert(n.name.clone(), *p);
            }
        }
        self.me = owner.map(|d| Ty::User(d));
        self.cur_iface = owner.and_then(|d| self.method_iface.get(&(d, f.name.name.clone())).copied());
        let own: Vec<usize> = f.generics.iter().map(|g| self.new_param(&g.name.name)).collect();
        for (g, p) in f.generics.iter().zip(&own) {
            let taken = self.tscope.insert(g.name.name.clone(), *p).is_some() || self.find_type(&g.name.name).is_some();
            self.twice(taken, &g.name);
        }
        self.bounds(&f.generics, &own);
        generics.extend(own);
        let mut params: Vec<(Mode, String, Ty)> = vec![];
        let mut has_self = false;
        for (i, p) in f.params.iter().enumerate() {
            let t = match &p.ty {
                Some(t) => self.ty(t),
                None => {
                    if i > 0 || f.owner.is_none() {
                        self.err(Diag::new("E0116", p.name.span, msg!("`self` can only be the first parameter inside `impl`", "`self` सिर्फ़ `impl` के अंदर पहला पैरामीटर हो सकता है")));
                    }
                    has_self = i == 0;
                    self.me.clone().unwrap_or(Ty::Bad)
                }
            };
            self.twice(params.iter().any(|q| q.1 == p.name.name), &p.name);
            self.check_arena_param(p.mode, &t, p.name.span);
            params.push((p.mode, p.name.name.clone(), t));
        }
        let ret = f.ret.as_ref().map(|t| self.ty(t)).unwrap_or(Ty::Unit);
        if self.has_arena(&ret) {
            self.no_return(f.name.span);
        }
        let errs = self.fails(f);
        let needs = parse_caps(&f.needs);
        let k = self.x.sigs.len();
        let n = &f.name.name;
        let dup = match owner {
            Some(d) => self.methods.insert((d, n.clone()), k).is_some(),
            None if f.owner.is_none() => self.fns.insert((self.cur, n.clone()), k).is_some(),
            None => false,
        };
        self.twice(dup, &f.name);
        if f.owner.is_none() && matches!(n.as_str(), "print" | "panic" | "html_raw") {
            self.err(Diag::new("E0106", f.name.span, msg!("`{n}` is built in; choose another name", "`{n}` पहले से मौजूद है; दूसरा नाम रखें")));
        }
        if f.is_const && (!matches!(errs, Errs::No) || needs.is_some() || !generics.is_empty() || f.c) {
            self.err(Diag::new("E0127", f.name.span, msg!("a `const fn` cannot use generics, `fails`, `needs`, or `extern \"C\"`", "`const fn` में generics, `fails`, `needs`, या `extern \"C\"` नहीं आते")));
        }
        self.x.sigs.push(Sig { name: n.clone(), owner, span: f.name.span, params, has_self, ret, errs, needs, unit: self.cur, public: self.public.contains(&f.name.id), generics, proto: false, c: f.c, is_const: f.is_const, attrs: f.attrs.clone() });
        if f.c {
            self.c_types(f);
        }
        self.cur_iface = None;
        self.contexts.push((std::mem::take(&mut self.tscope), self.me.take()));
    }
    fn check_caps(&mut self, main: Option<usize>) {
        let n = self.x.sigs.len();
        let mut declared_trans = vec![Caps::NONE; n];
        let mut effective = vec![Caps::NONE; n];
        for (k, s) in self.x.sigs.iter().enumerate() {
            let d = s.needs.unwrap_or(Caps::NONE);
            declared_trans[k] = d;
            effective[k] = d.union(self.cap_uses.get(&k).copied().unwrap_or(Caps::NONE));
            if s.c {
                effective[k] = effective[k].union(Caps::FFI);
            }
        }
        loop {
            let mut changed = false;
            for (&k, calls) in &self.cap_calls {
                for &(callee, _) in calls {
                    let next_d = declared_trans[k].union(declared_trans[callee]);
                    if next_d != declared_trans[k] {
                        declared_trans[k] = next_d;
                        changed = true;
                    }
                    let next_e = effective[k].union(effective[callee]);
                    if next_e != effective[k] {
                        effective[k] = next_e;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for k in 0..n {
            let (fn_name, allowed_opt, proto, is_c) = {
                let s = &self.x.sigs[k];
                (s.name.clone(), s.needs, s.proto, s.c)
            };
            if proto || is_c {
                continue;
            }
            if let Some(allowed) = allowed_opt {
                if let Some(sites) = self.cap_builtin_sites.get(&k).cloned() {
                    for (sp, req, bname) in sites {
                        let miss = req.missing(allowed);
                        if !miss.is_empty() {
                            let ms = miss.show();
                            let need = allowed.show();
                            self.err(Diag::new("E0170", sp, msg!("`{fn_name}` cannot call `{bname}`: missing capability `{ms}`", "`{fn_name}` `{bname}` को कॉल नहीं कर सकता: क्षमता `{ms}` नहीं है"))
                                .help(msg!("`{fn_name}` declares `needs {need}`; add `{ms}` to its `needs` list", "`{fn_name}` में `needs {need}` लिखा है; इसकी `needs` सूची में `{ms}` जोड़ें")));
                        }
                    }
                }
                if let Some(calls) = self.cap_calls.get(&k).cloned() {
                    for (callee, sp) in calls {
                        let req = effective[callee];
                        let miss = req.missing(allowed);
                        if !miss.is_empty() {
                            let ms = miss.show();
                            let need = allowed.show();
                            let cname = self.x.sigs[callee].name.clone();
                            self.err(Diag::new("E0170", sp, msg!("`{fn_name}` cannot call `{cname}`: missing capability `{ms}`", "`{fn_name}` `{cname}` को कॉल नहीं कर सकता: क्षमता `{ms}` नहीं है"))
                                .help(msg!("`{fn_name}` declares `needs {need}`; add `{ms}` to its `needs` list", "`{fn_name}` में `needs {need}` लिखा है; इसकी `needs` सूची में `{ms}` जोड़ें")));
                        }
                    }
                }
            } else if Some(k) != main {
                if let Some(calls) = self.cap_calls.get(&k).cloned() {
                    for (callee, sp) in calls {
                        let req = declared_trans[callee];
                        if !req.is_empty() {
                            let rs = req.show();
                            let cname = self.x.sigs[callee].name.clone();
                            self.err(Diag::new("E0170", sp, msg!("`{fn_name}` calls `{cname}` which requires `{rs}`", "`{fn_name}` `{cname}` को कॉल करता है जिसे `{rs}` चाहिए"))
                                .help(msg!("add `needs {rs}` to `{fn_name}`", "`{fn_name}` में `needs {rs}` जोड़ें")));
                        }
                    }
                }
            }
        }
    }
    fn fails(&mut self, f: &Func) -> Errs {
        match &f.fails {
            Fails::No => Errs::No,
            Fails::Any(s) => {
                if f.name.name != "main" || f.owner.is_some() {
                    self.err(Diag::new("E0206", *s, msg!("name the error type after `fails`", "`fails` के बाद एरर का टाइप लिखें"))
                        .help(msg!("plain `fails` is allowed only on `main`; write for example `fails IoError`", "सिर्फ़ `fails` केवल `main` पर चलता है; जैसे `fails IoError` लिखें")));
                }
                Errs::Any
            }
            Fails::Set(v) => {
                let mut o = vec![];
                for t in v {
                    let r = self.ty(t);
                    match &r {
                        Ty::User(d) if matches!(self.x.defs[*d].kind, DefKind::Enum(_)) && self.x.defs[*d].args.is_empty() => o.push(r),
                        Ty::Bad => {}
                        _ => {
                            let s = if let TyExpr::Name(_, s) = t { *s } else { f.name.span };
                            self.err(Diag::new("E0206", s, msg!("an error type must be a plain `enum`", "एरर का टाइप सादा `enum` होना चाहिए")));
                        }
                    }
                }
                if o.is_empty() { Errs::Any } else { Errs::Set(o) }
            }
        }
    }
    fn c_value(&self, t: &Ty) -> bool {
        matches!(t, Ty::Int(_) | Ty::F32 | Ty::F64 | Ty::Bool) || self.x.pointer(t)
    }
    fn c_types(&mut self, f: &Func) {
        let s = self.x.sigs.last().unwrap().clone();
        let n = &s.name;
        let plain = !n.starts_with("pn_") && n != "main" && n.is_ascii() && f.generics.is_empty() && matches!(s.errs, Errs::No);
        if !plain {
            self.err(Diag::new("E0135", s.span, msg!("`{n}` cannot be a C function: use the plain C name, without generics or `fails`", "`{n}` C का फ़ंक्शन नहीं हो सकता: सादा C नाम लिखें, बिना generics और `fails` के")));
        }
        for (mode, name, t) in &s.params {
            let fine = match t {
                Ty::Str => *mode == Mode::Read,
                Ty::List(e) => **e == Ty::Int("u8") && *mode != Mode::Take,
                _ => *mode != Mode::Take && self.c_value(t),
            };
            if !fine && *t != Ty::Bad {
                let t = self.x.show(t);
                self.err(Diag::new("E0135", s.span, msg!("`{name}: {t}` cannot be given to a C function", "`{name}: {t}` C के फ़ंक्शन को नहीं दिया जा सकता"))
                    .help(msg!("C takes numbers, `bool`, `str`, `[u8]` and `ffi.Ptr`", "C को संख्या, `bool`, `str`, `[u8]` और `ffi.Ptr` दे सकते हैं")));
            }
        }
        let fine = match &s.ret {
            Ty::Unit | Ty::Bad => true,
            Ty::Opt(t) => **t == Ty::Str,
            t => self.c_value(t),
        };
        if !fine {
            let t = self.x.show(&s.ret);
            self.err(Diag::new("E0135", s.span, msg!("a C function cannot return `{t}`", "C का फ़ंक्शन `{t}` नहीं लौटा सकता"))
                .help(msg!("C returns numbers, `bool`, `ffi.Ptr`, `str?` or nothing", "C से संख्या, `bool`, `ffi.Ptr`, `str?` या कुछ नहीं लौटता है")));
        }
    }
    fn func(&mut self, f: &Func, k: usize) {
        let s = self.x.sigs[k].clone();
        (self.tscope, self.me) = self.contexts[k].clone();
        self.cur_iface = s.owner.and_then(|d| self.method_iface.get(&(d, f.name.name.clone())).copied());
        let prev_cf = std::mem::replace(&mut self.in_const_fn, f.is_const);
        self.ret = s.ret.clone();
        self.errs = s.errs.clone();
        self.fn_name = Some(s.span);
        self.scopes = vec![HashMap::new()];
        self.loops.clear();
        for (p, (mode, _, t)) in f.params.iter().zip(&s.params) {
            let v = self.bind(&p.name, t.clone(), *mode == Mode::Mut, *mode == Mode::Take, false);
            self.x.vars[v].by_ref = *mode == Mode::Mut;
        }
        let div = self.block(&f.body);
        self.in_const_fn = prev_cf;
        self.cur_iface = None;
        if !div && !matches!(s.ret, Ty::Unit | Ty::Bad) {
            let (n, t) = (&s.name, self.x.show(&s.ret));
            let end = Span::new(f.body.span.hi - 1, f.body.span.hi);
            self.err(Diag::new("E0110", end, msg!("`{n}` can reach its end without returning a value", "`{n}` बिना वैल्यू लौटाए खत्म हो सकता है"))
                .note(s.span, msg!("it promises to return `{t}`", "इसे `{t}` लौटाना है"))
                .help(msg!("add a `return` for every path", "हर रास्ते पर `return` लिखें")));
        }
    }
    fn bind(&mut self, n: &Ident, ty: Ty, mutable: bool, owned: bool, local: bool) -> usize {
        self.note_open(&ty);
        let v = self.x.vars.len();
        self.x.vars.push(Var { name: n.name.clone(), span: n.span, ty, mutable, owned, by_ref: false, unit: self.cur, used: false, changed: false, local });
        self.scopes.last_mut().unwrap().insert(n.name.clone(), v);
        self.x.binders.insert(n.id, v);
        v
    }

    fn block(&mut self, b: &Block) -> bool {
        self.scopes.push(HashMap::new());
        let (mut div, mut told) = (false, false);
        for s in &b.stmts {
            if div && !told {
                self.err(Diag::new("W0003", s.span, msg!("this code can never run", "यह कोड कभी नहीं चलेगा")));
                told = true;
            }
            div |= self.stmt(s);
        }
        self.scopes.pop();
        div
    }
    fn cond(&mut self, e: &Expr) {
        self.want(e, &Ty::Bool);
    }
    fn stays_in_defer(&mut self, span: Span, what: &str) {
        if self.in_defer {
            self.err(Diag::new("E0172", span, msg!("`{what}` cannot be used inside `defer`", "`defer` के अंदर `{what}` नहीं चलता"))
                .help(msg!("deferred code must run to its end; handle errors inside it with `??` or `catch`", "defer वाला कोड आखिर तक चलना चाहिए; गलती को अंदर ही `??` या `catch` से संभालें")));
        }
    }
    fn stmt(&mut self, s: &Stmt) -> bool {
        match &s.kind {
            SK::Defer(b) => {
                self.stays_in_defer(s.span, "defer");
                let outer = std::mem::replace(&mut self.in_defer, true);
                let loops = std::mem::take(&mut self.loops);
                self.block(b);
                self.loops = loops;
                self.in_defer = outer;
                false
            }
            SK::Let { mutable, target, ty, value, handler } => {
                let want = ty.as_ref().map(|t| self.ty(t));
                let mut t = match handler {
                    None => match &want {
                        Some(w) => {
                            self.want(value, w);
                            w.clone()
                        }
                        None => self.expr(value, None),
                    },
                    Some(Handler::Catch(e, b)) => {
                        let t = self.fallible(value, want.as_ref());
                        match self.x.errs.get(&value.id).cloned() {
                            Some(errs) => {
                                let et = match errs {
                                    Errs::Set(v) if v.len() == 1 => v[0].clone(),
                                    _ => Ty::AnyErr,
                                };
                                self.scopes.push(HashMap::new());
                                self.bind(e, et, false, true, true);
                                let d = self.block(b);
                                self.scopes.pop();
                                self.must_leave(d, b.span, "catch");
                            }
                            None => {
                                if t != Ty::Bad {
                                    self.err(Diag::new("E0203", value.span, msg!("this cannot fail, so `catch` has nothing to do", "यह फ़ेल नहीं हो सकता, इसलिए `catch` की ज़रूरत नहीं")));
                                }
                                self.scopes.push(HashMap::new());
                                self.bind(e, Ty::Bad, false, true, false);
                                self.block(b);
                                self.scopes.pop();
                            }
                        }
                        t
                    }
                    Some(Handler::Else(b)) => {
                        let hint = want.clone().map(|w| Ty::Opt(Box::new(w)));
                        let t = self.expr(value, hint.as_ref());
                        let d = self.block(b);
                        self.must_leave(d, b.span, "else");
                        match t {
                            Ty::Opt(t) => *t,
                            Ty::Bad => Ty::Bad,
                            t => {
                                let n = self.x.show(&t);
                                self.err(Diag::new("E0203", value.span, msg!("`else` needs a value that can be missing, but this is `{n}`", "`else` के लिए ऐसी वैल्यू चाहिए जो न भी हो, पर यह `{n}` है")));
                                t
                            }
                        }
                    }
                };
                if let (Some(w), true) = (&want, handler.is_some()) {
                    self.same(value.span, w, &t);
                    t = w.clone();
                }
                if t == Ty::Unit {
                    self.err(Diag::new("E0101", value.span, msg!("this gives no value to store", "इससे रखने के लिए कोई वैल्यू नहीं मिलती")));
                    t = Ty::Bad;
                }
                if want.as_ref().is_some_and(|w| self.has_arena(w)) {
                    self.no_store(target.span());
                    t = Ty::Bad;
                } else if self.has_arena(&t) {
                    self.no_store(value.span);
                    t = Ty::Bad;
                }
                let never = t == Ty::Never;
                if never {
                    t = Ty::Bad;
                }
                self.bind_target(target, t, *mutable, &mut vec![]);
                never
            }
            SK::Try(value, e, b) => {
                let t = self.fallible(value, None);
                let et = match self.x.errs.get(&value.id).cloned() {
                    Some(Errs::Set(v)) if v.len() == 1 => v[0].clone(),
                    Some(_) => Ty::AnyErr,
                    None => {
                        if t != Ty::Bad {
                            self.err(Diag::new("E0203", value.span, msg!("this cannot fail, so `catch` has nothing to do", "यह फ़ेल नहीं हो सकता, इसलिए `catch` की ज़रूरत नहीं")));
                        }
                        Ty::Bad
                    }
                };
                if !matches!(t, Ty::Unit | Ty::Never | Ty::Bad) {
                    self.err(Diag::new("E0015", value.span, msg!("this gives a value, so write `let name = ... catch`", "इससे वैल्यू मिलती है, इसलिए `let name = ... catch` लिखें")));
                }
                self.scopes.push(HashMap::new());
                self.bind(e, et, false, true, true);
                self.block(b);
                self.scopes.pop();
                t == Ty::Never
            }
            SK::Assign(l, op, r) => {
                if matches!(&l.kind, EK::Index(_, i) if matches!(i.kind, EK::Range(..))) {
                    self.err(Diag::new("E0113", l.span, msg!("a slice is a copy and cannot be assigned to", "slice एक कॉपी है, उसमें वैल्यू नहीं रखी जा सकती")));
                }
                let t = self.expr(l, None);
                if matches!(t, Ty::Arena(_)) {
                    self.err(Diag::new("E0156", l.span, msg!("an arena cannot be replaced", "अखाड़ा बदला नहीं जा सकता")));
                    self.expr(r, None);
                    return false;
                }
                self.need_mut(l, "E0105");
                match op {
                    None => self.want(r, &t),
                    Some(op) => {
                        self.arith(op, &t, l.span);
                        self.want(r, &t);
                    }
                }
                false
            }
            SK::Expr(e) => {
                if let EK::Match(s, arms) = &e.kind {
                    let t = self.matching(e, s, arms, None, true);
                    self.x.types.insert(e.id, t.clone());
                    return t == Ty::Never;
                }
                let t = self.expr(e, None);
                if matches!(&t, Ty::Task(_, errs) if **errs != Errs::No) && matches!(e.kind, EK::Spawn(_)) {
                    self.lost(e.span);
                }
                if !matches!(e.kind, EK::Call(..) | EK::TyCall(..) | EK::Asm(..) | EK::Try(_) | EK::Coalesce(..) | EK::Spawn(_) | EK::With(..) | EK::Bad) && t != Ty::Bad {
                    self.err(Diag::new("W0004", e.span, msg!("this value is not used", "इस वैल्यू का इस्तेमाल नहीं हुआ")));
                }
                t == Ty::Never
            }
            SK::Return(e) => {
                self.stays_in_defer(s.span, "return");
                if self.held {
                    self.stays(s.span);
                }
                let r = self.ret.clone();
                match (e, &r) {
                    (Some(e), Ty::Unit) => {
                        if self.expr(e, None) != Ty::Bad {
                            let t = self.x.types.get(&e.id).cloned().unwrap_or(Ty::Bad);
                            if self.has_arena(&t) {
                                self.no_return(e.span);
                            } else {
                                let n = self.x.show(&t);
                                self.err(Diag::new("E0111", e.span, msg!("this function returns nothing", "यह फ़ंक्शन कुछ नहीं लौटाता"))
                                    .help(msg!("add `-> {n}` after the parameters", "पैरामीटर के बाद `-> {n}` लिखें")));
                            }
                        }
                    }
                    (Some(e), t) => {
                        let got = self.expr(e, Some(t));
                        if self.has_arena(&got) {
                            if !self.has_arena(t) {
                                self.no_return(e.span);
                            }
                        } else {
                            self.fit(e, t, &got);
                        }
                    }
                    (None, Ty::Unit | Ty::Bad) => {}
                    (None, t) => {
                        let n = self.x.show(t);
                        self.err(Diag::new("E0111", s.span, msg!("`return` needs a value of type `{n}`", "`return` के साथ `{n}` टाइप की वैल्यू चाहिए")));
                    }
                }
                true
            }
            SK::Fail(e) => {
                self.stays_in_defer(s.span, "fail");
                if self.held {
                    self.stays(s.span);
                }
                self.fail(e, s.span);
                true
            }
            SK::Break | SK::Continue => {
                self.stays_in_defer(s.span, "break` or `continue");
                if self.held && self.loops.is_empty() {
                    self.stays(s.span);
                    return true;
                }
                match self.loops.last_mut() {
                    Some(b) => *b |= matches!(s.kind, SK::Break),
                    None => self.err(Diag::new("E0112", s.span, msg!("this only works inside a loop", "यह सिर्फ़ लूप के अंदर चलता है"))),
                }
                true
            }
            SK::If(c, b, e) => {
                self.cond(c);
                let d = self.block(b);
                match e {
                    Some(e) => self.stmt(e) && d,
                    None => false,
                }
            }
            SK::Block(b) => self.block(b),
            SK::Scope(b) => {
                if self.in_const_fn {
                    self.err(Diag::new("E0127", s.span, msg!("`scope` cannot be used inside `const fn`", "`const fn` के अंदर `scope` नहीं चलता")));
                }
                if self.held {
                    self.stays(s.span);
                }
                self.scoped += 1;
                let ends = self.block(b);
                self.scoped -= 1;
                ends
            }
            SK::Arena(name, b) => {
                if self.in_const_fn {
                    self.err(Diag::new("E0127", s.span, msg!("`arena` cannot be used inside `const fn`", "`const fn` के अंदर `arena` नहीं चलता")));
                }
                self.scopes.push(HashMap::new());
                self.bind(name, Ty::Arena(Box::new(Ty::Unit)), true, true, true);
                let ends = self.block(b);
                self.scopes.pop();
                ends
            }
            SK::Unsafe(b) => {
                if self.in_const_fn {
                    self.err(Diag::new("E0127", s.span, msg!("`unsafe` cannot be used inside `const fn`", "`const fn` के अंदर `unsafe` नहीं चलता")));
                }
                self.raw += 1;
                let ends = self.block(b);
                self.raw -= 1;
                ends
            }
            SK::While(c, b) => {
                self.cond(c);
                self.loops.push(false);
                self.block(b);
                let broke = self.loops.pop().unwrap();
                matches!(c.kind, EK::Bool(true)) && !broke
            }
            SK::For(n, second, e, b) => {
                let (t, owned) = if let EK::Range(a, z) = &e.kind {
                    let t = self.pair(a, z, None);
                    if !matches!(t, Ty::Int(_) | Ty::Bad) {
                        let n = self.x.show(&t);
                        self.err(Diag::new("E0113", e.span, msg!("a range counts whole numbers, not `{n}`", "रेंज पूरी संख्याओं पर चलती है, `{n}` पर नहीं")));
                    }
                    if second.is_some() {
                        self.err(Diag::new("E0113", e.span, msg!("a range gives one value, so write one name", "रेंज से एक वैल्यू मिलती है, इसलिए एक ही नाम लिखें")));
                    }
                    (vec![t.clone(), t], true)
                } else {
                    let t = self.expr(e, None);
                    let owned = self.x.root(e).is_none();
                    match t {
                        Ty::List(t) | Ty::Array(t, _) => (if second.is_some() { vec![Ty::Int("i64"), *t] } else { vec![*t] }, owned),
                        Ty::Map(k, v) if second.is_some() => (vec![*k, *v], owned),
                        Ty::Bad => (vec![Ty::Bad, Ty::Bad], true),
                        t => {
                            let n = self.x.show(&t);
                            let mut d = Diag::new("E0113", e.span, msg!("cannot loop over `{n}`", "`{n}` पर लूप नहीं चल सकता"));
                            d = match t {
                                Ty::Int(_) => d.help(msg!("to count, write `0..n`", "गिनने के लिए `0..n` लिखें")),
                                Ty::Map(..) => d.help(msg!("write `for key, value in ...`, or loop over `.keys()`", "`for key, value in ...` लिखें, या `.keys()` पर लूप चलाएँ")),
                                Ty::Str => d.help(msg!("loop over `.chars()`", "`.chars()` पर लूप चलाएँ")),
                                _ => d,
                            };
                            self.err(d);
                            (vec![Ty::Bad, Ty::Bad], true)
                        }
                    }
                };
                self.scopes.push(HashMap::new());
                for (name, t) in std::iter::once(n).chain(second).zip(t) {
                    self.bind(name, t, false, owned, true);
                }
                self.loops.push(false);
                self.block(b);
                self.loops.pop();
                self.scopes.pop();
                false
            }
            SK::Assert(e, None) => {
                self.cond(e);
                false
            }
            SK::Assert(e, Some(p)) => {
                let t = self.fallible(e, None);
                match self.x.errs.get(&e.id).cloned() {
                    Some(Errs::Set(v)) => {
                        if let PK::Variant(t, n, _) = &p.kind {
                            self.one_owner(t, n, &v);
                        }
                        let t = self.err_type_of(&p.kind, &v).unwrap_or(v[0].clone());
                        self.scopes.push(HashMap::new());
                        self.pat(p, &t, true);
                        self.scopes.pop();
                    }
                    _ if t != Ty::Bad => {
                        self.err(Diag::new("E0203", e.span, msg!("this call cannot fail", "यह कॉल फ़ेल नहीं हो सकती")));
                    }
                    _ => {}
                }
                false
            }
        }
    }
    fn bind_target(&mut self, target: &Target, t: Ty, mutable: bool, seen: &mut Vec<String>) {
        match target {
            Target::One(name) => {
                let dup = name.name != "_" && seen.contains(&name.name);
                self.twice(dup, name);
                if !dup && name.name != "_" {
                    seen.push(name.name.clone());
                }
                self.bind(name, t, mutable, true, true);
            }
            Target::Tuple(items, span) => {
                let fs = match &t {
                    Ty::Bad => None,
                    Ty::User(d) if self.x.defs[*d].tuple => match self.x.defs[*d].kind.clone() {
                        DefKind::Struct(fs) => {
                            if fs.len() != items.len() {
                                let (a, b) = (fs.len(), items.len());
                                self.err(Diag::new("E0123", *span, msg!("this tuple has {a} part(s), but the pattern has {b}", "इस टपल में {a} हिस्से हैं, पर पैटर्न में {b}")));
                            }
                            Some(fs)
                        }
                        _ => None,
                    },
                    _ => {
                        let (b, tn) = (items.len(), self.x.show(&t));
                        self.err(Diag::new("E0101", *span, msg!("expected a tuple with {b} part(s), found `{tn}`", "यहाँ {b} हिस्सों वाला टपल चाहिए था, मिला `{tn}`")));
                        None
                    }
                };
                for (i, item) in items.iter().enumerate() {
                    let ft = fs.as_ref().and_then(|fs| fs.get(i)).map(|f| f.1.clone()).unwrap_or(Ty::Bad);
                    self.bind_target(item, ft, mutable, seen);
                }
            }
        }
    }
    fn must_leave(&mut self, div: bool, s: Span, w: &str) {
        if !div {
            self.err(Diag::new("E0204", s, msg!("this `{w}` block must leave: use `return`, `fail`, `break` or `continue`", "इस `{w}` ब्लॉक से बाहर निकलना ज़रूरी है: `return`, `fail`, `break` या `continue` लिखें"))
                .help(msg!("otherwise the variable would have no value; for a default value use `??`", "वरना वेरिएबल में कोई वैल्यू नहीं होगी; डिफ़ॉल्ट वैल्यू के लिए `??` लिखें")));
        }
    }
    fn err_type_of(&self, k: &PK, set: &[Ty]) -> Option<Ty> {
        let PK::Variant(t, v, _) = k else { return None };
        self.pick(t.as_ref().map(|t| &t.name), &v.name, set)
    }
    fn find_type(&self, n: &str) -> Option<usize> {
        if let Some((m, t)) = n.split_once('.') {
            let Some(Link::Module(u)) = self.link(m) else { return None };
            return self.types.get(&(*u, t.to_string())).copied();
        }
        if let Some(d) = self.types.get(&(self.cur, n.to_string())).or(self.types.get(&(0, n.to_string()))) {
            return Some(*d);
        }
        let Some(Link::Type(u, t)) = self.link(n) else { return None };
        self.types.get(&(*u, t.clone())).copied()
    }
    fn pick(&self, t: Option<&String>, v: &str, set: &[Ty]) -> Option<Ty> {
        let named = t.map(|t| self.find_type(t));
        set.iter()
            .find(|ty| {
                let Ty::User(d) = ty else { return false };
                match named {
                    Some(n) => n == Some(*d),
                    None => matches!(&self.x.defs[*d].kind, DefKind::Enum(vs) if vs.iter().any(|x| x.0 == v)),
                }
            })
            .cloned()
    }
    fn one_owner(&mut self, t: &Option<Ident>, v: &Ident, set: &[Ty]) {
        if t.is_some() {
            return;
        }
        let n = &v.name;
        let all: Vec<String> = set.iter().filter(|t| self.pick(None, n, std::slice::from_ref(t)).is_some()).map(|t| self.x.show(t)).collect();
        if all.len() > 1 {
            let (l, g) = (all.join(", "), &all[0]);
            self.err(Diag::new("E0121", v.span, msg!("`.{n}` exists in more than one error type: {l}", "`.{n}` एक से ज़्यादा एरर टाइप में है: {l}"))
                .help(msg!("write the type too, for example `{g}.{n}`", "टाइप भी लिखें, जैसे `{g}.{n}`")));
        }
    }
    fn fail(&mut self, e: &Expr, s: Span) {
        let errs = self.errs.clone();
        if let (Errs::Set(v), EK::Variant(t, n, _)) = (&errs, &e.kind) {
            self.one_owner(t, n, v);
        }
        let hint = match (&errs, &e.kind) {
            (Errs::Set(v), EK::Variant(t, n, _)) => self.pick(t.as_ref().map(|t| &t.name), &n.name, v).or(Some(v[0].clone()).filter(|_| t.is_none())),
            _ => None,
        };
        let t = self.expr(e, hint.as_ref());
        if t == Ty::Bad {
            return;
        }
        let n = self.x.show(&t);
        if !matches!(&t, Ty::User(d) if matches!(self.x.defs[*d].kind, DefKind::Enum(_)) && self.x.defs[*d].args.is_empty()) && t != Ty::AnyErr {
            self.err(Diag::new("E0206", e.span, msg!("`fail` needs an error `enum`, not `{n}`", "`fail` के साथ एरर `enum` चाहिए, `{n}` नहीं"))
                .help(msg!("define one, for example `enum AppError {{ BadInput(str) }}`", "जैसे `enum AppError {{ BadInput(str) }}` बनाएँ")));
            return;
        }
        self.may_fail(&if t == Ty::AnyErr { Errs::Any } else { Errs::Set(vec![t]) }, s);
    }
    fn may_fail(&mut self, inner: &Errs, s: Span) {
        let names = self.x.show_errs(inner);
        match (&self.errs, inner) {
            (Errs::Any, _) => {}
            (Errs::No, _) => {
                let mut d = Diag::new("E0202", s, msg!("this function does not say that it can fail", "इस फ़ंक्शन में नहीं लिखा कि यह फ़ेल हो सकता है"));
                if let Some(f) = self.fn_name {
                    d = d.note(f, msg!("add `fails {names}` to this function", "इस फ़ंक्शन में `fails {names}` जोड़ें"));
                }
                self.err(d.help(msg!("or handle the error here with `??` or `catch`", "या एरर को यहीं `??` या `catch` से संभालें")));
            }
            (Errs::Set(o), Errs::Set(i)) => {
                let missing: Vec<String> = i.iter().filter(|t| !o.contains(t)).map(|t| self.x.show(t)).collect();
                if !missing.is_empty() {
                    let m = missing.join(" | ");
                    let mut d = Diag::new("E0202", s, msg!("this can fail with `{m}`, which the function does not list", "यह `{m}` से फ़ेल हो सकता है, जो फ़ंक्शन में नहीं लिखा"));
                    if let Some(f) = self.fn_name {
                        d = d.note(f, msg!("add `| {m}` to its `fails` list", "इसकी `fails` लिस्ट में `| {m}` जोड़ें"));
                    }
                    self.err(d);
                }
            }
            (Errs::Set(_), _) => {
                self.err(Diag::new("E0202", s, msg!("this can fail with any error, but the function lists only some", "यह किसी भी एरर से फ़ेल हो सकता है, पर फ़ंक्शन में सिर्फ़ कुछ लिखे हैं")));
            }
        }
    }

    fn fallible(&mut self, e: &Expr, hint: Option<&Ty>) -> Ty {
        self.fail_ok = true;
        let t = self.expr(e, hint);
        self.fail_ok = false;
        t
    }
    fn same(&mut self, s: Span, want: &Ty, got: &Ty) {
        if want == got || matches!((want, got), (Ty::Bad, _) | (_, Ty::Bad | Ty::Never)) || self.has_bad(want) || self.has_bad(got) {
            return;
        }
        let (w, g) = (self.x.show(want), self.x.show(got));
        if let (Ty::User(wd), Ty::User(gd)) = (want, got) {
            if self.x.defs[*wd].tuple && self.x.defs[*gd].tuple && self.x.defs[*wd].args.len() != self.x.defs[*gd].args.len() {
                let (a, b) = (self.x.defs[*wd].args.len(), self.x.defs[*gd].args.len());
                self.err(Diag::new("E0123", s, msg!("expected a tuple with {a} part(s), found `{g}` with {b}", "यहाँ {a} हिस्सों वाला टपल चाहिए था, मिला {b} हिस्सों वाला `{g}`")));
                return;
            }
        }
        let mut d = Diag::new("E0101", s, msg!("expected `{w}`, found `{g}`", "यहाँ `{w}` चाहिए था, मिला `{g}`"));
        d = match (want, got) {
            (Ty::Int(a), Ty::Int(b)) => {
                let ((l, h), (l2, h2)) = (int_range(a), int_range(b));
                if l <= l2 && h2 <= h {
                    d.help(msg!("convert it with `as {a}`", "`as {a}` से बदलें")).fix(Span::new(s.hi, s.hi), format!(" as {a}"))
                } else {
                    d.help(msg!("it may not fit; use `{a}.from(...)`, which can fail", "शायद यह न समाए; `{a}.from(...)` लिखें, जो फ़ेल हो सकता है"))
                }
            }
            (Ty::F64 | Ty::F32, Ty::Int(_)) => d.help(msg!("convert it with `{w}.from(...)`", "`{w}.from(...)` से बदलें")),
            (Ty::Int(_), Ty::Str) => d.help(msg!("turn text into a number with `{w}.parse(...)`", "टेक्स्ट को संख्या बनाने के लिए `{w}.parse(...)` लिखें")),
            (Ty::Str, Ty::Int(_) | Ty::F64 | Ty::F32 | Ty::Bool) => d.help(msg!("put it inside text: `\"${{...}}\"`", "इसे टेक्स्ट के अंदर रखें: `\"${{...}}\"`")),
            (w, Ty::Opt(g)) if **g == *w => d.help(msg!("the value may be missing; give a default with `??`", "वैल्यू शायद न हो; `??` से डिफ़ॉल्ट दें")),
            _ => d,
        };
        self.err(d);
    }
    fn has_arena(&self, t: &Ty) -> bool {
        match t {
            Ty::Arena(_) => true,
            Ty::List(t) | Ty::Array(t, _) | Ty::Opt(t) | Ty::Handle(t) | Ty::Task(t, _) | Ty::Mutex(t) | Ty::Channel(t) | Ty::Shared(t) | Ty::Weak(t) => self.has_arena(t),
            Ty::Map(k, v) => self.has_arena(k) || self.has_arena(v),
            Ty::Fn(p, r) => p.iter().any(|t| self.has_arena(t)) || self.has_arena(r),
            Ty::User(d) => self.x.defs[*d].args.iter().any(|t| self.has_arena(t)),
            _ => false,
        }
    }
    fn no_store(&mut self, s: Span) {
        self.err(Diag::new("E0156", s, msg!("an arena cannot be stored; pass it as `mut name: Arena<...>` or store a `Handle<...>`", "अखाड़ा कहीं रखा नहीं जा सकता; इसे `mut name: Arena<...>` की तरह भेजें या `Handle<...>` रखें")));
    }
    fn no_return(&mut self, s: Span) {
        self.err(Diag::new("E0156", s, msg!("an arena cannot be returned; return a `Handle<...>` or values from it instead", "अखाड़ा लौटाया नहीं जा सकता; इसकी जगह `Handle<...>` या अंदर की वैल्यू लौटाएँ")));
    }
    fn check_arena_param(&mut self, mode: Mode, t: &Ty, s: Span) {
        if matches!(t, Ty::Arena(i) if self.has_arena(i)) || (!matches!(t, Ty::Arena(_)) && self.has_arena(t)) {
            self.no_store(s);
        } else if matches!(t, Ty::Arena(_)) && mode == Mode::Take {
            self.err(Diag::new("E0156", s, msg!("an arena cannot be moved with `take`; use `mut` to add to it", "अखाड़ा `take` से नहीं भेजा जा सकता; इसमें जोड़ने के लिए `mut` लिखें")));
        }
    }
    fn resolve_arena(&mut self, e: &Expr, elem: Ty) {
        if matches!(elem, Ty::Unit | Ty::Bad | Ty::Never) {
            return;
        }
        if self.has_arena(&elem) {
            self.no_store(e.span);
            return;
        }
        if let Some(Res::Local(v)) = self.x.names.get(&e.id).copied() {
            if matches!(&self.x.vars[v].ty, Ty::Arena(t) if **t == Ty::Unit) {
                let at = Ty::Arena(Box::new(elem));
                self.x.vars[v].ty = at.clone();
                self.x.types.insert(e.id, at.clone());
                self.note_open(&at);
            }
        }
    }
    fn has_bad(&self, t: &Ty) -> bool {
        match t {
            Ty::Bad => true,
            Ty::List(t) | Ty::Array(t, _) | Ty::Opt(t) | Ty::Task(t, _) | Ty::Mutex(t) | Ty::Channel(t) | Ty::Arena(t) | Ty::Handle(t) | Ty::Shared(t) | Ty::Weak(t) => self.has_bad(t),
            Ty::Map(k, v) => self.has_bad(k) || self.has_bad(v),
            Ty::Fn(p, r) => p.iter().any(|t| self.has_bad(t)) || self.has_bad(r),
            Ty::User(d) => self.x.defs[*d].args.iter().any(|t| self.has_bad(t)),
            _ => false,
        }
    }
    fn want(&mut self, e: &Expr, w: &Ty) {
        let t = self.expr(e, Some(w));
        self.fit(e, w, &t);
    }
    fn fit(&mut self, e: &Expr, w: &Ty, t: &Ty) {
        if *t == Ty::Never {
            self.x.never_as.insert(e.id, w.clone());
        } else if let (Ty::Arena(we), Ty::Arena(te)) = (w, t) {
            if **te == Ty::Unit && **we != Ty::Unit {
                self.resolve_arena(e, (**we).clone());
            } else {
                self.same(e.span, w, t);
            }
        } else if matches!(w, Ty::Opt(i) if **i == *t) {
            self.x.wrap.insert(e.id);
        } else {
            self.same(e.span, w, t);
        }
    }
    fn expr(&mut self, e: &Expr, hint: Option<&Ty>) -> Ty {
        let ok = std::mem::replace(&mut self.fail_ok, false);
        let t = self.infer(e, hint);
        self.x.types.insert(e.id, t.clone());
        self.note_open(&t);
        if !ok && self.x.errs.contains_key(&e.id) {
            let n = self.x.show_errs(&self.x.errs[&e.id]);
            let mut d = Diag::new("E0201", e.span, msg!("this call can fail with `{n}`, and nothing handles it", "यह कॉल `{n}` से फ़ेल हो सकती है, और इसे कोई नहीं संभाल रहा"))
                .help(msg!("add `?` to pass the error up, `?? value` for a default, or `catch`", "एरर आगे भेजने के लिए `?`, डिफ़ॉल्ट के लिए `?? value`, या `catch` लिखें"));
            if self.errs != Errs::No {
                d = d.fix(Span::new(e.span.hi, e.span.hi), "?");
            }
            self.err(d);
        }
        t
    }
    fn note_open(&mut self, t: &Ty) {
        if self.x.open(t) {
            self.opens.entry(self.current).or_default().push(t.clone());
        }
    }
    fn pair(&mut self, a: &Expr, b: &Expr, hint: Option<&Ty>) -> Ty {
        if is_lit(a) && !is_lit(b) {
            let t = self.expr(b, hint);
            self.want_plain(a, &t);
            return t;
        }
        let dot = |e: &Expr| matches!(e.kind, EK::Variant(None, ..)) || matches!(&e.kind, EK::List(v) if v.is_empty());
        if dot(a) && !dot(b) {
            let t = self.expr(b, hint);
            self.want(a, &t);
            return t;
        }
        if matches!(a.kind, EK::List(_)) && !dot(b) && !matches!(b.kind, EK::List(_)) {
            let t = self.expr(b, hint);
            self.want_plain(a, &t);
            return t;
        }
        let t = self.expr(a, hint);
        if let Ty::Opt(_) = t { self.want(b, &t) } else { self.want_plain(b, &t) }
        t
    }
    fn want_plain(&mut self, e: &Expr, w: &Ty) {
        let t = self.expr(e, Some(w));
        if t == Ty::Never {
            self.x.never_as.insert(e.id, w.clone());
        }
        self.same(e.span, w, &t);
    }
    fn arith(&mut self, op: &str, t: &Ty, s: Span) {
        let ok = match t {
            Ty::Int(_) | Ty::Bad | Ty::Never => true,
            Ty::F32 | Ty::F64 => matches!(op, "+" | "-" | "*" | "/"),
            _ => false,
        };
        if !ok {
            let n = self.x.show(t);
            let mut d = Diag::new("E0102", s, msg!("`{op}` does not work on `{n}`", "`{op}`, `{n}` पर नहीं चलता"));
            if *t == Ty::Str && op == "+" {
                d = d.help(msg!("join text like this: `\"${{a}}${{b}}\"`", "टेक्स्ट ऐसे जोड़ें: `\"${{a}}${{b}}\"`"));
            }
            self.err(d);
        }
    }
    fn local(&self, n: &str) -> Option<usize> {
        self.scopes.iter().rev().find_map(|s| s.get(n).copied())
    }
    fn infer(&mut self, e: &Expr, hint: Option<&Ty>) -> Ty {
        let inner = match hint {
            Some(Ty::Opt(t)) => Some(&**t),
            h => h,
        };
        match &e.kind {
            EK::Bad => Ty::Bad,
            EK::Bool(_) => Ty::Bool,
            EK::Int(n) => self.int(*n as i128, inner, e.span),
            EK::Float(_) => if inner == Some(&Ty::F32) { Ty::F32 } else { Ty::F64 },
            EK::Str(ps) | EK::Html(ps) => {
                for p in ps {
                    if let Part::Expr(e) = p {
                        if self.expr(e, None) == Ty::Unit {
                            self.err(Diag::new("E0101", e.span, msg!("this gives no value to show", "इसमें दिखाने के लिए कोई वैल्यू नहीं है")));
                        }
                    }
                }
                Ty::Str
            }
            EK::Name(n) => self.name(e, n, inner),
            EK::Lambda(params, ret, body) => self.lambda(e, params, ret, body, inner),
            EK::Comptime(body) => self.comptime_expr(e, body, inner),
            EK::Spawn(task) => self.spawn(e, task),
            EK::With(m, value, body) => self.with(e, m, value, body),
            EK::List(v) => {
                if let Some(Ty::Array(t, len)) = inner {
                    let t = (**t).clone();
                    v.iter().for_each(|x| self.want(x, &t));
                    if v.len() != *len {
                        let (tn, got) = (self.x.show(&Ty::Array(Box::new(t.clone()), *len)), v.len());
                        self.err(Diag::new("E0123", e.span, msg!("expected {len} item(s) for `{tn}`, found {got}", "`{tn}` के लिए {len} आइटम चाहिए थे, पर {got} मिले")));
                    }
                    if self.has_arena(&t) {
                        self.no_store(e.span);
                        return Ty::Bad;
                    }
                    return Ty::Array(Box::new(t), *len);
                }
                let el = match inner {
                    Some(Ty::List(t)) => Some((**t).clone()),
                    Some(Ty::Bad) => return Ty::Bad,
                    _ => None,
                };
                let el = match (el, v.first()) {
                    (Some(t), _) => {
                        v.iter().for_each(|x| self.want(x, &t));
                        t
                    }
                    (None, Some(f)) => {
                        let t = self.expr(f, None);
                        v[1..].iter().for_each(|x| self.want(x, &t));
                        t
                    }
                    (None, None) => {
                        self.err(Diag::new("E0117", e.span, msg!("what does this empty list hold?", "इस खाली लिस्ट में क्या रहेगा?"))
                            .help(msg!("write the type: `var items: [str] = []`", "टाइप लिखें: `var items: [str] = []`")));
                        Ty::Bad
                    }
                };
                if self.has_arena(&el) {
                    self.no_store(e.span);
                    return Ty::Bad;
                }
                Ty::List(Box::new(el))
            }
            EK::Repeat(val, count) => {
                let elem_hint = match inner {
                    Some(Ty::Array(t, _)) | Some(Ty::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                let elem = match elem_hint {
                    Some(w) => {
                        self.want(val, &w);
                        w
                    }
                    None => self.expr(val, None),
                };
                let ct = self.expr(count, Some(&Ty::Int("i64")));
                if !matches!(ct, Ty::Int(_) | Ty::Bad) {
                    self.same(count.span, &Ty::Int("i64"), &ct);
                }
                let len = match count.kind {
                    EK::Int(n) if (1..=4096).contains(&n) => n as usize,
                    _ => {
                        self.err(Diag::new("E0157", count.span, msg!("a fixed array size must be a whole number from 1 to 4096", "फिक्स्ड ऐरे का आकार 1 से 4096 तक की पूरी संख्या होनी चाहिए")));
                        return Ty::Bad;
                    }
                };
                if elem == Ty::Never {
                    return Ty::Never;
                }
                if self.has_arena(&elem) {
                    self.no_store(e.span);
                    return Ty::Bad;
                }
                Ty::Array(Box::new(elem), len)
            }
            EK::Sql(parts) => self.sql(e, parts),
            EK::MapOf(pairs) => self.map_lit(e, pairs, inner),
            EK::Struct(n, fs) => self.struct_lit(n, fs, inner),
            EK::Tuple(es) => {
                let want = match inner {
                    Some(Ty::User(d)) if self.x.defs[*d].tuple => match &self.x.defs[*d].kind {
                        DefKind::Struct(fs) if fs.len() == es.len() => Some(fs.iter().map(|f| f.1.clone()).collect::<Vec<_>>()),
                        _ => None,
                    },
                    _ => None,
                };
                let ts: Vec<Ty> = match want {
                    Some(ws) => {
                        for (x, w) in es.iter().zip(&ws) {
                            self.want(x, w);
                        }
                        ws
                    }
                    None => es.iter().map(|x| self.expr(x, None)).collect(),
                };
                if ts.iter().any(|t| self.has_arena(t)) {
                    self.no_store(e.span);
                    return Ty::Bad;
                }
                self.x.tuple(ts)
            }
            EK::Variant(t, v, args) => self.variant(e, t.as_ref(), v, args.as_deref(), hint),
            EK::Static(t, f) => {
                self.ty(&TyExpr::Name(t.name.clone(), t.span));
                let (a, b) = (&t.name, &f.name);
                self.err(Diag::new("E0118", e.span, msg!("`{a}.{b}` must be called: `{a}.{b}(...)`", "`{a}.{b}` को कॉल करें: `{a}.{b}(...)`")));
                Ty::Bad
            }
            EK::Call(f, args) => self.call(e, f, args, hint),
            EK::TyCall(f, targs, args) => self.ty_call(e, f, targs, args, hint),
            EK::Asm(tmpl, ops) => self.asm_expr(e, tmpl, ops),
            EK::Index(b, i) => {
                let t = self.expr(b, None);
                if let Ty::Map(k, v) = t {
                    self.want(i, &k);
                    return *v;
                }
                if let Ty::Arena(elem) = t {
                    if *elem == Ty::Unit {
                        let it = self.expr(i, None);
                        return match it {
                            Ty::Handle(inner) => {
                                self.resolve_arena(b, (*inner).clone());
                                *inner
                            }
                            Ty::Bad => Ty::Bad,
                            other => {
                                let n = self.x.show(&other);
                                self.err(Diag::new("E0101", i.span, msg!("expected a `Handle<...>`, found `{n}`", "यहाँ `Handle<...>` चाहिए था, मिला `{n}`")));
                                Ty::Bad
                            }
                        };
                    }
                    self.want(i, &Ty::Handle(elem.clone()));
                    return *elem;
                }
                if let EK::Range(a, z) = &i.kind {
                    if matches!(t, Ty::List(_) | Ty::Bad) {
                        self.want(a, &Ty::Int("i64"));
                        self.want(z, &Ty::Int("i64"));
                        return t;
                    }
                }
                let it = self.expr(i, Some(&Ty::Int("i64")));
                if !matches!(it, Ty::Int(_) | Ty::Bad) {
                    self.same(i.span, &Ty::Int("i64"), &it);
                }
                match t {
                    Ty::List(t) => *t,
                    Ty::Array(t, n) => {
                        self.const_index(i, n);
                        *t
                    }
                    Ty::Bad => Ty::Bad,
                    t => {
                        let n = self.x.show(&t);
                        let mut d = Diag::new("E0102", b.span, msg!("`[ ]` does not work on `{n}`", "`[ ]`, `{n}` पर नहीं चलता"));
                        if t == Ty::Str {
                            d = d.help(msg!("use `.chars()` to get the characters", "अक्षर पाने के लिए `.chars()` लिखें"));
                        }
                        self.err(d);
                        Ty::Bad
                    }
                }
            }
            EK::Field(b, f) => {
                if let EK::Name(m) = &b.kind {
                    if self.local(m).is_none() && self.link(m).is_some() {
                        let n = &f.name;
                        if let Some(Link::Module(u)) = self.link(m) {
                            if let Some(&c) = self.consts.get(&(*u, n.clone())) {
                                if !self.open_consts.contains(&c) {
                                    self.err(Diag::new("E0131", f.span, msg!("`{n}` is private to its own file", "`{n}` सिर्फ़ अपनी फ़ाइल के अंदर चलता है")));
                                }
                                self.x.names.insert(e.id, Res::Const(c));
                                return self.x.consts[c].1.clone();
                            }
                        }
                        self.err(Diag::new("E0118", e.span, msg!("`{m}.{n}` must be called: `{m}.{n}(...)`", "`{m}.{n}` को कॉल करें: `{m}.{n}(...)`")));
                        return Ty::Bad;
                    }
                }
                let t = self.expr(b, None);
                self.field(&t, f)
            }
            EK::Try(i) => {
                self.stays_in_defer(e.span, "?");
                if self.held {
                    self.stays(e.span);
                }
                let t = self.fallible(i, hint);
                match self.x.errs.get(&i.id).cloned() {
                    Some(errs) => self.may_fail(&errs, e.span),
                    None if matches!(t, Ty::Opt(_)) => {
                        self.err(Diag::new("E0205", e.span, msg!("`?` passes on errors, but this value is only missing or present", "`?` एरर आगे भेजता है, पर यह वैल्यू सिर्फ़ है या नहीं है"))
                            .help(msg!("use `??` for a default, or `let x = ... else {{ ... }}`", "डिफ़ॉल्ट के लिए `??`, या `let x = ... else {{ ... }}` लिखें")));
                        return Ty::Bad;
                    }
                    None if t != Ty::Bad => self.err(Diag::new("E0205", e.span, msg!("this cannot fail, so `?` is not needed", "यह फ़ेल नहीं हो सकता, इसलिए `?` की ज़रूरत नहीं"))
                        .fix(Span::new(e.span.hi - 1, e.span.hi), "")),
                    None => {}
                }
                t
            }
            EK::Neg(i) => {
                if let EK::Int(n) = i.kind {
                    let t = self.int(-(n as i128), inner, e.span);
                    self.x.types.insert(i.id, t.clone());
                    return t;
                }
                let t = self.expr(i, inner);
                match &t {
                    Ty::Int(n) if int_bits(n).1 => {}
                    Ty::F32 | Ty::F64 | Ty::Bad => {}
                    _ => {
                        let n = self.x.show(&t);
                        self.err(Diag::new("E0102", e.span, msg!("`-` does not work on `{n}`", "`-`, `{n}` पर नहीं चलता")));
                    }
                }
                t
            }
            EK::BitNot(i) => {
                let t = self.expr(i, inner);
                if !matches!(t, Ty::Int(_) | Ty::Bad) {
                    let n = self.x.show(&t);
                    self.err(Diag::new("E0102", e.span, msg!("`~` does not work on `{n}`", "`~`, `{n}` पर नहीं चलता")));
                }
                t
            }
            EK::Not(i) => {
                self.cond(i);
                Ty::Bool
            }
            EK::And(a, b) | EK::Or(a, b) => {
                self.cond(a);
                self.cond(b);
                Ty::Bool
            }
            EK::Bin(op, a, b) => match *op {
                "==" | "!=" => {
                    let t = self.pair(a, b, None);
                    let none_check = matches!(t, Ty::Opt(_)) && (matches!(&a.kind, EK::Variant(_, v, None) if v.name == "None") || matches!(&b.kind, EK::Variant(_, v, None) if v.name == "None"));
                    if !none_check {
                        self.check_eq_cycle(&t, e.span, op);
                    }
                    Ty::Bool
                }
                "<" | "<=" | ">" | ">=" => {
                    let t = self.pair(a, b, None);
                    if !self.ordered(&t) && t != Ty::Bad {
                        let n = self.x.show(&t);
                        let mut d = Diag::new("E0102", e.span, msg!("values of type `{n}` have no order", "`{n}` टाइप की वैल्यू में छोटा-बड़ा नहीं होता"));
                        if let Ty::Param(_) = t {
                            d = d.help(msg!("add the bound `{n}: Ord`", "`{n}: Ord` लिखें"));
                        }
                        self.err(d);
                    }
                    Ty::Bool
                }
                "<<" | ">>" => {
                    let t = self.expr(a, inner);
                    self.arith(op, &t, a.span);
                    let r = self.expr(b, Some(&t));
                    if !matches!(r, Ty::Int(_) | Ty::Bad) {
                        self.arith(op, &r, b.span);
                    }
                    t
                }
                _ => {
                    let t = self.pair(a, b, inner);
                    self.arith(op, &t, e.span);
                    if matches!((*op, &b.kind, &t), ("/" | "%", EK::Int(0), Ty::Int(_))) {
                        self.err(Diag::new("E0128", b.span, msg!("this always divides by zero", "यह हमेशा शून्य से भाग देगा")));
                    }
                    t
                }
            },
            EK::Coalesce(a, b) => {
                let t = self.fallible(a, hint);
                if self.x.errs.contains_key(&a.id) {
                    if t == Ty::Unit {
                        self.err(Diag::new("E0205", e.span, msg!("this call gives no value, so `??` cannot replace it", "यह कॉल कोई वैल्यू नहीं देती, इसलिए `??` नहीं चलेगा")));
                        return Ty::Bad;
                    }
                    self.want(b, &t);
                    return t;
                }
                match t {
                    Ty::Opt(i) => {
                        let r = self.expr(b, Some(&i));
                        if self.has_arena(&r) {
                            self.no_store(b.span);
                            return Ty::Bad;
                        }
                        if r == Ty::Opt(i.clone()) {
                            return r;
                        }
                        self.fit(b, &i, &r);
                        *i
                    }
                    Ty::Bad => {
                        self.expr(b, hint);
                        Ty::Bad
                    }
                    t => {
                        self.expr(b, Some(&t));
                        let n = self.x.show(&t);
                        self.err(Diag::new("E0205", a.span, msg!("this is always a `{n}`, so `??` is not needed", "यह हमेशा `{n}` ही है, इसलिए `??` की ज़रूरत नहीं")));
                        if self.has_arena(&t) { Ty::Bad } else { t }
                    }
                }
            }
            EK::Range(a, b) => {
                self.pair(a, b, None);
                self.err(Diag::new("E0113", e.span, msg!("a range works only in `for x in a..b`", "रेंज सिर्फ़ `for x in a..b` में चलती है")));
                Ty::Bad
            }
            EK::Cast(i, n) => {
                let Some(to) = Self::prim(n) else {
                    self.ty(&TyExpr::Name(n.clone(), e.span));
                    self.expr(i, None);
                    return Ty::Bad;
                };
                let t = self.expr(i, if is_lit(i) { Some(&to) } else { None });
                let ok = match (&t, &to) {
                    (Ty::Bad, _) => true,
                    (Ty::Int(a), Ty::Int(b)) => int_range(b).0 <= int_range(a).0 && int_range(a).1 <= int_range(b).1,
                    (Ty::Int(a), Ty::F64) => int_bits(a).0 <= 32,
                    (Ty::Int(a), Ty::F32) => int_bits(a).0 <= 16,
                    (Ty::F32, Ty::F64) => true,
                    (a, b) => a == b,
                };
                if !ok {
                    let f = self.x.show(&t);
                    self.err(Diag::new("E0119", e.span, msg!("`as` cannot turn `{f}` into `{n}` without losing information", "`as` से `{f}` को `{n}` बनाने में जानकारी खो सकती है"))
                        .help(msg!("use `{n}.from(...)`, which checks the value and can fail", "`{n}.from(...)` लिखें, जो वैल्यू जाँचता है और फ़ेल हो सकता है")));
                }
                to
            }
            EK::Match(s, arms) => self.matching(e, s, arms, hint, false),
        }
    }
    fn int(&mut self, n: i128, hint: Option<&Ty>, s: Span) -> Ty {
        let t = match hint {
            Some(t @ (Ty::Int(_) | Ty::F32 | Ty::F64)) => t.clone(),
            _ => Ty::Int("i64"),
        };
        if let Ty::Int(k) = &t {
            let (l, h) = int_range(k);
            if n < l || n > h {
                self.err(Diag::new("E0103", s, msg!("`{n}` does not fit in `{k}` ({l} to {h})", "`{n}`, `{k}` में नहीं आएगा ({l} से {h})")));
            }
        }
        t
    }
    fn name(&mut self, e: &Expr, n: &str, hint: Option<&Ty>) -> Ty {
        if let Some(v) = self.local(n) {
            self.x.vars[v].used = true;
            self.x.names.insert(e.id, Res::Local(v));
            let at = self.scopes.iter().rposition(|s| s.get(n) == Some(&v)).unwrap_or(0);
            for frame in &mut self.frames {
                if at < frame.0 && !frame.1.contains(&v) {
                    frame.1.push(v);
                }
            }
            if matches!(&self.x.vars[v].ty, Ty::Arena(t) if **t == Ty::Unit) {
                if let Some(Ty::Arena(want)) = hint {
                    if **want != Ty::Unit {
                        self.resolve_arena(e, (**want).clone());
                    }
                }
            }
            return self.x.vars[v].ty.clone();
        }
        if let Some(&c) = self.consts.get(&(self.cur, n.to_string())) {
            self.x.names.insert(e.id, Res::Const(c));
            return self.x.consts[c].1.clone();
        }
        if let Some(&k) = self.fns.get(&(self.cur, n.to_string())) {
            return self.function_value(e, k);
        }
        if intrinsic(n) {
            self.err(Diag::new("E0118", e.span, msg!("`{n}` is a function; call it with `{n}(...)`", "`{n}` एक फ़ंक्शन है; इसे `{n}(...)` से कॉल करें")));
            return Ty::Bad;
        }
        self.unknown(n, e.span, false);
        Ty::Bad
    }
    fn unknown(&mut self, n: &str, s: Span, call: bool) {
        let mut d = Diag::new("E0100", s, msg!("`{n}` is not defined", "`{n}` कहीं बनाया नहीं गया"));
        let std = MODULES.iter().map(|m| m.0).chain(crate::load::STD.iter().map(|m| m.0)).find(|m| *m == n && n != "sys" && self.link(n).is_none());
        let habit = match n {
            "println" | "printf" | "echo" | "puts" | "console" if call => Some("print".to_string()),
            "this" => Some("self".into()),
            _ => None,
        };
        let vars = self.scopes.iter().flat_map(|s| s.keys()).chain(self.consts.keys().filter(|k| k.0 == self.cur).map(|k| &k.1)).map(|s| s.as_str());
        let fns = self.fns.keys().filter(|k| k.0 == self.cur).map(|k| k.1.as_str()).chain(["print", "panic", "html_raw"]);
        let guess = habit.or_else(|| if call { closest(n, fns) } else { closest(n, vars) });
        if std.is_some() {
            d = d.help(msg!("add `import std.{n}` at the top of the file", "फ़ाइल के ऊपर `import std.{n}` लिखें")).fix(Span::new(self.units[self.cur].base, self.units[self.cur].base), format!("import std.{n}\n"));
        } else if let Some(g) = guess {
            d = d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")).fix(s, g);
        } else if !call {
            d = d.help(msg!("create it first with `let {n} = ...`", "पहले `let {n} = ...` से बनाएँ"));
        }
        self.err(d);
    }
    fn field(&mut self, t: &Ty, f: &Ident) -> Ty {
        let n = &f.name;
        if let Ty::User(d) = t {
            if let DefKind::Struct(fs) = &self.x.defs[*d].kind {
                if let Some(x) = fs.iter().find(|x| x.0 == *n) {
                    let t = x.1.clone();
                    let def = &self.x.defs[*d];
                    if def.unit != self.cur && def.hidden.contains(n) {
                        let (at, home) = (def.span, &def.name);
                        let mut d = Diag::new("E0131", f.span, msg!("the field `{n}` of `{home}` is private to its own file", "`{home}` का फ़ील्ड `{n}` सिर्फ़ अपनी फ़ाइल के अंदर चलता है"));
                        if !self.units[def.unit].std {
                            d = d.note(at, msg!("write `pub {n}` in this type to share it", "बाँटने के लिए इस टाइप में `pub {n}` लिखें"));
                        }
                        self.err(d);
                    }
                    return t;
                }
            }
        }
        if *t == Ty::Bad {
            return Ty::Bad;
        }
        let tn = self.x.show(t);
        let mut d = Diag::new("E0120", f.span, msg!("`{tn}` has no field `{n}`", "`{tn}` में `{n}` नाम का फ़ील्ड नहीं है"));
        let method = self.method(t, n).is_some() || matches!(t, Ty::User(u) if self.methods.contains_key(&(*u, n.clone())));
        if method {
            d = d.help(msg!("`{n}` is a function; write `.{n}()`", "`{n}` एक फ़ंक्शन है; `.{n}()` लिखें")).fix(Span::new(f.span.hi, f.span.hi), "()");
        } else if let Ty::Opt(_) = t {
            d = d.help(msg!("the value may be missing; unwrap it with `??` or `let ... else`", "वैल्यू शायद न हो; पहले `??` या `let ... else` से निकालें"));
        } else if let Ty::User(u) = t {
            if self.x.defs[*u].tuple {
                if let DefKind::Struct(fs) = &self.x.defs[*u].kind {
                    let (len, last) = (fs.len(), fs.len() - 1);
                    d = if n.bytes().all(|b| b.is_ascii_digit()) {
                        Diag::new("E0120", f.span, msg!("`{tn}` has {len} part(s), so `.{n}` is out of range", "`{tn}` में {len} हिस्से हैं, इसलिए `.{n}` सीमा से बाहर है"))
                            .help(msg!("parts are numbered `.0` to `.{last}`", "हिस्से `.0` से `.{last}` तक गिने जाते हैं"))
                    } else {
                        d.help(msg!("read tuple parts by position: `.0` to `.{last}`", "टपल के हिस्से स्थान से पढ़ें: `.0` से `.{last}` तक"))
                    };
                }
            } else if let DefKind::Struct(fs) = &self.x.defs[*u].kind {
                if let Some(g) = closest(n, fs.iter().map(|f| f.0.as_str())) {
                    d = d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")).fix(f.span, g);
                } else {
                    let l = fs.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ");
                    d = d.help(msg!("its fields are: {l}", "इसके फ़ील्ड हैं: {l}"));
                }
            }
        }
        self.err(d);
        Ty::Bad
    }
    fn generic_lit(&mut self, base: usize, n: &Ident, fs: &[(Ident, Expr)], hint: Option<&Ty>) -> Ty {
        let DefKind::Struct(def) = self.x.defs[base].kind.clone() else { return Ty::Bad };
        let vars = self.x.defs[base].params.clone();
        let (mut want, mut got) = (vec![], vec![]);
        for (f, e) in fs {
            match def.iter().find(|d| d.0 == f.name) {
                Some(d) => {
                    want.push(d.1.clone());
                    got.push(e);
                }
                None => {
                    self.field(&Ty::User(base), f);
                    self.expr(e, None);
                }
            }
        }
        let mut map = HashMap::new();
        self.solve(&vars, &want, &got, &Ty::User(base), hint, &mut map);
        let Some(args) = self.chosen(&vars, &map, n.span) else { return Ty::Bad };
        let d = self.x.instance(base, args);
        self.complete(d, &def, n, fs)
    }
    fn complete(&mut self, d: usize, def: &[(String, Ty)], n: &Ident, fs: &[(Ident, Expr)]) -> Ty {
        let t = Ty::User(d);
        let mut seen: Vec<&str> = vec![];
        for (f, _) in fs {
            self.twice(seen.contains(&f.name.as_str()), f);
            seen.push(&f.name);
        }
        let home = &self.x.defs[d];
        if home.unit != self.cur && fs.iter().all(|f| !home.hidden.contains(&f.0.name)) && !home.hidden.is_empty() {
            let m = &n.name;
            self.err(Diag::new("E0131", n.span, msg!("`{m}` has private fields, so only its own file can build it", "`{m}` में निजी फ़ील्ड हैं, इसलिए इसे सिर्फ़ उसकी अपनी फ़ाइल बना सकती है"))
                .help(msg!("call a function that returns it", "ऐसा फ़ंक्शन कॉल करें जो इसे लौटाए")));
            return t;
        }
        let miss: Vec<&str> = def.iter().map(|f| f.0.as_str()).filter(|f| !seen.contains(f)).collect();
        if !miss.is_empty() {
            let (l, m) = (miss.join(", "), &n.name);
            self.err(Diag::new("E0122", n.span, msg!("`{m}` also needs: {l}", "`{m}` में यह भी चाहिए: {l}")));
        }
        t
    }
    fn sql(&mut self, e: &Expr, parts: &[Part]) -> Ty {
        let found = (0..self.x.defs.len()).find(|&d| self.x.std_types.contains(&d) && self.x.defs[d].name == "Sql");
        let mut at = SqlText::default();
        for part in parts {
            match part {
                Part::Text(t) => {
                    if let Some(wrong) = at.read(t) {
                        let help = if wrong == ";" {
                            msg!("send one statement in each call", "हर कॉल में एक ही statement भेजें")
                        } else {
                            msg!("write a value as `${{...}}`, for example `sql\"... = ${{age}}\"`", "वैल्यू `${{...}}` से लिखें, जैसे `sql\"... = ${{age}}\"`")
                        };
                        self.err(Diag::new("E0141", e.span, msg!("sql text cannot use `{wrong}` here", "sql टेक्स्ट में `{wrong}` यहाँ नहीं आ सकता")).help(help));
                    }
                }
                Part::Expr(x) => {
                    if at.inside() {
                        self.err(Diag::new("E0140", x.span, msg!("this value is inside quotes or a comment of the sql text", "यह वैल्यू sql के कोट या comment के अंदर है"))
                            .help(msg!("remove the quotes around `${{...}}`; the value is sent to the database by itself", "`${{...}}` के आसपास के कोट हटा दें; वैल्यू database को अलग से जाती है")));
                    }
                    let t = self.expr(x, None);
                    let simple = |t: &Ty| matches!(t, Ty::Str | Ty::Bool | Ty::F32 | Ty::F64 | Ty::Int("i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32"));
                    let fine = match &t {
                        Ty::Opt(t) => simple(t),
                        t => simple(t) || *t == Ty::Bad,
                    };
                    if !fine {
                        let t = self.x.show(&t);
                        self.err(Diag::new("E0101", x.span, msg!("a `{t}` cannot be sent to the database", "`{t}` database को नहीं भेजा जा सकता"))
                            .help(msg!("send a number up to i64, `bool`, `str`, or one of these with `?`", "i64 तक की संख्या, `bool`, `str` या इनका `?` वाला रूप भेजें")));
                    }
                }
            }
        }
        match found {
            Some(d) => Ty::User(d),
            None => {
                self.err(Diag::new("E0100", e.span, msg!("`sql\"...\"` needs `import std.db`", "`sql\"...\"` के लिए `import std.db` लिखें")));
                Ty::Bad
            }
        }
    }
    fn map_lit(&mut self, e: &Expr, pairs: &[(Expr, Expr)], hint: Option<&Ty>) -> Ty {
        let (key, value) = match (hint, pairs.first()) {
            (Some(Ty::Map(k, v)), _) => {
                let (k, v) = ((**k).clone(), (**v).clone());
                for (a, b) in pairs {
                    self.want(a, &k);
                    self.want(b, &v);
                }
                (k, v)
            }
            (_, Some((a, b))) => {
                let k = self.expr(a, None);
                let v = self.expr(b, None);
                for (a, b) in &pairs[1..] {
                    self.want(a, &k);
                    self.want(b, &v);
                }
                if !self.keyable(&k) && k != Ty::Bad {
                    let n = self.x.show(&k);
                    self.err(Diag::new("E0129", a.span, msg!("`{n}` cannot be the key of a map", "`{n}` मैप की कुंजी नहीं बन सकता"))
                        .help(msg!("keys are `str`, whole numbers or `bool`", "कुंजी `str`, पूरी संख्या या `bool` होती है")));
                }
                (k, v)
            }
            (_, None) => {
                self.err(Diag::new("E0117", e.span, msg!("what does this empty map hold?", "इस खाली map में क्या रहेगा?"))
                    .help(msg!("write the type: `var seen: Map<str, i64> = {{}}`", "टाइप लिखें: `var seen: Map<str, i64> = {{}}`")));
                return Ty::Bad;
            }
        };
        let mut seen: Vec<String> = vec![];
        for (a, _) in pairs {
            let text = match &a.kind {
                EK::Int(n) => n.to_string(),
                EK::Bool(b) => b.to_string(),
                EK::Str(parts) => match &parts[..] {
                    [] => "\"".into(),
                    [Part::Text(t)] => format!("\"{t}"),
                    _ => continue,
                },
                _ => continue,
            };
            if seen.contains(&text) {
                self.err(Diag::new("E0106", a.span, msg!("this key is written twice", "यह कुंजी दो बार लिखी है")));
            }
            seen.push(text);
        }
        if self.has_arena(&key) || self.has_arena(&value) {
            self.no_store(e.span);
            return Ty::Bad;
        }
        Ty::Map(Box::new(key), Box::new(value))
    }
    fn struct_lit(&mut self, n: &Ident, fs: &[(Ident, Expr)], hint: Option<&Ty>) -> Ty {
        let t = match (self.generic(&n.name), hint) {
            (Some(b), Some(Ty::User(h))) if self.x.base(*h) == b => Ty::User(*h),
            (Some(b), _) => return self.generic_lit(b, n, fs, hint),
            _ => self.ty(&TyExpr::Name(n.name.clone(), n.span)),
        };
        let def = match &t {
            Ty::User(d) => match &self.x.defs[*d].kind {
                DefKind::Struct(f) => Some(f.clone()),
                _ => None,
            },
            _ => None,
        };
        let Some(def) = def else {
            if t != Ty::Bad {
                let m = &n.name;
                self.err(Diag::new("E0121", n.span, msg!("`{m}` is an enum; write one of its cases, like `{m}.Case`", "`{m}` एक enum है; उसका कोई केस लिखें, जैसे `{m}.Case`")));
            }
            for f in fs {
                self.expr(&f.1, None);
            }
            return Ty::Bad;
        };
        for (f, e) in fs {
            let ft = self.field(&t, f);
            self.want(e, &ft);
        }
        if fs.iter().any(|(_, ex)| self.x.types.get(&ex.id).is_some_and(|t| self.has_arena(t))) {
            self.no_store(n.span);
            return Ty::Bad;
        }
        let Ty::User(d) = t else { return t };
        self.complete(d, &def, n, fs)
    }
    fn variant(&mut self, e: &Expr, t: Option<&Ident>, v: &Ident, args: Option<&[Arg]>, hint: Option<&Ty>) -> Ty {
        let args = args.unwrap_or(&[]);
        let n = &v.name;
        let bad_args = |c: &mut Self| {
            for a in args {
                c.expr(&a.expr, None);
            }
            Ty::Bad
        };
        if t.is_none() && matches!(n.as_str(), "None" | "Some") && !matches!(hint, Some(Ty::User(_))) {
            let inner = match hint {
                Some(Ty::Opt(i)) => Some((**i).clone()),
                _ => None,
            };
            if n == "Some" && args.len() == 1 {
                let t = match inner {
                    Some(i) => {
                        self.want(&args[0].expr, &i);
                        i
                    }
                    None => self.expr(&args[0].expr, None),
                };
                if self.has_arena(&t) {
                    self.no_store(args[0].expr.span);
                    return Ty::Bad;
                }
                return Ty::Opt(Box::new(t));
            }
            if n == "None" && args.is_empty() {
                return match (inner, hint) {
                    (Some(i), _) => Ty::Opt(Box::new(i)),
                    (_, Some(Ty::Bad)) => Ty::Bad,
                    (_, Some(h)) => {
                        let h = self.x.show(h);
                        self.err(Diag::new("E0101", e.span, msg!("this must be a `{h}`; it cannot be missing", "यहाँ `{h}` होना ज़रूरी है; यह खाली नहीं हो सकता"))
                            .help(msg!("use the type `{h}?` if it may be missing", "अगर वैल्यू न भी हो सकती है तो टाइप `{h}?` लिखें")));
                        Ty::Bad
                    }
                    _ => {
                        self.err(Diag::new("E0117", e.span, msg!("what type is missing here?", "यहाँ किस टाइप की वैल्यू नहीं है?")).help(msg!("write the type: `let x: i64? = .None`", "टाइप लिखें: `let x: i64? = .None`")));
                        Ty::Bad
                    }
                };
            }
        }
        let ty = match (t, hint) {
            (Some(t), _) => match (self.generic(&t.name), hint) {
                (Some(b), Some(Ty::User(h))) if self.x.base(*h) == b => Ty::User(*h),
                (Some(b), Some(Ty::Opt(i))) if matches!(**i, Ty::User(h) if self.x.base(h) == b) => (**i).clone(),
                (Some(b), _) => return self.generic_variant(b, e.span, v, args, hint),
                _ => self.ty(&TyExpr::Name(t.name.clone(), t.span)),
            },
            (None, Some(Ty::Opt(i))) => (**i).clone(),
            (None, Some(h)) => h.clone(),
            (None, None) => {
                self.err(Diag::new("E0117", e.span, msg!("which enum does `.{n}` belong to?", "`.{n}` किस enum का है?")).help(msg!("write the full name, like `Shape.{n}`", "पूरा नाम लिखें, जैसे `Shape.{n}`")));
                return bad_args(self);
            }
        };
        let Some(ps) = self.payload(&ty, v) else { return bad_args(self) };
        if ps.len() != args.len() {
            let (a, b) = (ps.len(), args.len());
            self.err(Diag::new("E0123", e.span, msg!("`.{n}` holds {a} value(s), but {b} given", "`.{n}` में {a} वैल्यू आती हैं, पर {b} दी गईं")));
            return bad_args(self);
        }
        for (a, p) in args.iter().zip(&ps) {
            self.want(&a.expr, p);
        }
        if args.iter().any(|a| self.x.types.get(&a.expr.id).is_some_and(|t| self.has_arena(t))) {
            self.no_store(e.span);
            return Ty::Bad;
        }
        ty
    }
    fn generic_variant(&mut self, base: usize, s: Span, v: &Ident, args: &[Arg], hint: Option<&Ty>) -> Ty {
        let got: Vec<&Expr> = args.iter().map(|a| &a.expr).collect();
        let Some(ps) = self.payload(&Ty::User(base), v).filter(|ps| ps.len() == args.len()) else {
            if let Some(ps) = self.payload(&Ty::User(base), v) {
                let (a, b, n) = (ps.len(), args.len(), &v.name);
                self.err(Diag::new("E0123", s, msg!("`.{n}` holds {a} value(s), but {b} given", "`.{n}` में {a} वैल्यू आती हैं, पर {b} दी गईं")));
            }
            for e in got {
                self.expr(e, None);
            }
            return Ty::Bad;
        };
        let vars = self.x.defs[base].params.clone();
        let mut map = HashMap::new();
        self.solve(&vars, &ps, &got, &Ty::User(base), hint, &mut map);
        match self.chosen(&vars, &map, s) {
            Some(args) => Ty::User(self.x.instance(base, args)),
            None => Ty::Bad,
        }
    }
    fn payload(&mut self, ty: &Ty, v: &Ident) -> Option<Vec<Ty>> {
        let n = &v.name;
        match ty {
            Ty::Bad => return None,
            Ty::Opt(i) if n == "Some" => return Some(vec![(**i).clone()]),
            Ty::Opt(_) if n == "None" => return Some(vec![]),
            _ => {}
        }
        let tn = self.x.show(ty);
        let mut d = Diag::new("E0121", v.span, msg!("`{tn}` has no case `.{n}`", "`{tn}` में `.{n}` नाम का केस नहीं है"));
        if let Ty::User(u) = ty {
            if let DefKind::Enum(vs) = &self.x.defs[*u].kind {
                if let Some(x) = vs.iter().find(|x| x.0 == *n) {
                    return Some(x.1.clone());
                }
                if let Some(g) = closest(n, vs.iter().map(|v| v.0.as_str())) {
                    d = d.help(msg!("did you mean `.{g}`?", "क्या आप `.{g}` लिखना चाहते थे?")).fix(v.span, g);
                } else {
                    let l = vs.iter().map(|v| format!(".{}", v.0)).collect::<Vec<_>>().join(", ");
                    d = d.help(msg!("its cases are: {l}", "इसके केस हैं: {l}"));
                }
            }
        }
        if *ty == Ty::AnyErr {
            d = d.help(msg!("write the type too, for example `IoError.{n}`", "टाइप भी लिखें, जैसे `IoError.{n}`"));
        }
        self.err(d);
        None
    }

    fn need_unsafe(&mut self, s: Span, n: &str) {
        if self.raw == 0 {
            self.err(Diag::new("E0134", s, msg!("`{n}` must be called inside an `unsafe {{ }}` block", "`{n}` को सिर्फ़ `unsafe {{ }}` ब्लॉक के अंदर बुला सकते हैं"))
                .help(msg!("wrap the call in `unsafe {{ ... }}`", "इस कॉल को `unsafe {{ ... }}` में लिखें")));
        }
    }

    fn ptr_ty(&mut self, t: Ty) -> Ty {
        self.x.raw_ptr_of(t)
    }
    fn check_atomic_order(&mut self, a: &Arg) {
        self.read_only(a);
        match &a.expr.kind {
            EK::Str(ps) if ps.iter().all(|p| matches!(p, Part::Text(_))) => {
                let s: String = ps.iter().filter_map(|p| match p { Part::Text(t) => Some(t.as_str()), _ => None }).collect();
                self.expr(&a.expr, Some(&Ty::Str));
                if !matches!(s.as_str(), "relaxed" | "acquire" | "release" | "acq_rel" | "seq_cst") {
                    self.err(Diag::new("E0165", a.expr.span, msg!("atomic ordering must be relaxed, acquire, release, acq_rel, or seq_cst", "atomic ordering गलत है")));
                }
            }
            _ => { self.want(&a.expr, &Ty::Int("i64")); }
        }
    }
    fn uses_asm(&mut self, span: Span) {
        if self.current != usize::MAX {
            let cur = self.cap_uses.entry(self.current).or_default();
            *cur = cur.union(Caps::FFI);
            self.cap_builtin_sites.entry(self.current).or_default().push((span, Caps::FFI, "asm".into()));
        }
    }
    fn asm_expr(&mut self, e: &Expr, tmpl: &Expr, ops: &[AsmOp]) -> Ty {
        self.need_unsafe(e.span, "asm");
        self.uses_asm(e.span);
        self.want(tmpl, &Ty::Str);
        let lit_tmpl = matches!(&tmpl.kind, EK::Str(ps) if ps.iter().all(|p| matches!(p, Part::Text(_))));
        if !lit_tmpl && self.x.types.get(&tmpl.id) != Some(&Ty::Bad) {
            self.err(Diag::new("E0165", tmpl.span, msg!("asm template must be a plain text literal", "asm टेम्पलेट सादा टेक्स्ट होना चाहिए")));
        }
        for op in ops {
            self.want(&op.reg, &Ty::Str);
            let lit_reg = matches!(&op.reg.kind, EK::Str(ps) if ps.iter().all(|p| matches!(p, Part::Text(_))));
            if !lit_reg && self.x.types.get(&op.reg.id) != Some(&Ty::Bad) {
                self.err(Diag::new("E0165", op.span, msg!("asm constraint must be a plain text literal", "asm ऑपरेंड सादा टेक्स्ट होना चाहिए")));
            }
            if let Some(val) = &op.expr {
                let t = self.expr(val, None);
                if matches!(op.kind, AsmKind::Out | AsmKind::InOut) && t != Ty::Bad {
                    match self.x.root(val) {
                        Some(Res::Local(v)) => {
                            if !self.x.vars[v].mutable {
                                self.err(Diag::new("E0115", val.span, msg!("asm output needs a var binding", "asm आउटपुट के लिए var चाहिए")));
                            }
                            self.x.vars[v].changed = true;
                        }
                        _ => {
                            self.err(Diag::new("E0165", val.span, msg!("asm output must be a variable", "asm आउटपुट वेरिएबल होना चाहिए")));
                        }
                    }
                }
            }
        }
        Ty::Unit
    }
    fn ty_call(&mut self, e: &Expr, f: &Expr, targs: &[TyExpr], args: &[Arg], _hint: Option<&Ty>) -> Ty {
        let EK::Name(n) = &f.kind else {
            self.err(Diag::new("E0165", f.span, msg!("type arguments are only supported on layout and pointer intrinsics", "टाइप आर्ग्युमेंट सिर्फ़ layout और pointer intrinsics पर चलते हैं")));
            return Ty::Bad;
        };
        let resolved: Vec<Ty> = targs.iter().map(|t| self.ty(t)).collect();
        match n.as_str() {
            "size_of" | "align_of" => {
                if resolved.len() != 1 {
                    self.err(Diag::new("E0123", e.span, msg!("{n} takes 1 type argument", "{n} में 1 टाइप आर्ग्युमेंट चाहिए")));
                    return Ty::Bad;
                }
                self.count(e.span, 0, args.len());
                for a in args { self.expr(&a.expr, None); }
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin(n.clone()));
                Ty::Int("u64")
            }
            "offset_of" => {
                if resolved.len() != 1 {
                    self.err(Diag::new("E0123", e.span, msg!("offset_of takes 1 struct type argument", "offset_of में 1 struct टाइप चाहिए")));
                    return Ty::Bad;
                }
                if self.count(e.span, 1, args.len()) {
                    self.read_only(&args[0]);
                    self.want(&args[0].expr, &Ty::Str);
                    let fname = match &args[0].expr.kind {
                        EK::Str(ps) if ps.iter().all(|p| matches!(p, Part::Text(_))) => {
                            Some(ps.iter().filter_map(|p| match p { Part::Text(t) => Some(t.as_str()), _ => None }).collect::<String>())
                        }
                        _ => None,
                    };
                    if let Some(fname) = fname {
                        match &resolved[0] {
                            Ty::User(d) => match &self.x.defs[*d].kind {
                                DefKind::Struct(fs) if fs.iter().any(|(k, _)| k == &fname) => {}
                                DefKind::Struct(_) => {
                                    self.err(Diag::new("E0105", args[0].expr.span, msg!("no field named {fname} on that struct", "उस struct में {fname} फ़ील्ड नहीं है")));
                                }
                                _ => { self.err(Diag::new("E0165", e.span, msg!("offset_of requires a struct type", "offset_of के लिए struct टाइप चाहिए"))); }
                            },
                            Ty::Bad => {}
                            _ => { self.err(Diag::new("E0165", e.span, msg!("offset_of requires a struct type", "offset_of के लिए struct टाइप चाहिए"))); }
                        }
                    } else {
                        self.err(Diag::new("E0165", args[0].expr.span, msg!("offset_of field name must be a plain text literal", "offset_of फ़ील्ड नाम सादा टेक्स्ट होना चाहिए")));
                    }
                } else {
                    for a in args { self.expr(&a.expr, None); }
                }
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin("offset_of".into()));
                Ty::Int("u64")
            }
            "ptr_from" => {
                self.need_unsafe(e.span, n);
                if resolved.len() != 1 { return Ty::Bad; }
                if self.count(e.span, 1, args.len()) { self.read_only(&args[0]); self.want(&args[0].expr, &Ty::Int("u64")); } else { for a in args { self.expr(&a.expr, None); } }
                let pty = self.ptr_ty(resolved[0].clone());
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin("ptr_from".into()));
                pty
            }
            "ptr_of" => {
                self.need_unsafe(e.span, n);
                if resolved.len() != 1 { return Ty::Bad; }
                if self.count(e.span, 1, args.len()) {
                    self.read_only(&args[0]);
                    self.want(&args[0].expr, &resolved[0]);
                    match self.x.root(&args[0].expr) {
                        Some(Res::Local(v)) => { self.x.vars[v].changed = true; }
                        Some(Res::Const(_)) => {}
                        None => { self.err(Diag::new("E0165", args[0].expr.span, msg!("ptr_of needs a variable, field or element", "ptr_of को वेरिएबल चाहिए"))); }
                    }
                } else { for a in args { self.expr(&a.expr, None); } }
                let pty = self.ptr_ty(resolved[0].clone());
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin("ptr_of".into()));
                pty
            }
            "ptr_addr" => {
                self.need_unsafe(e.span, n);
                if resolved.len() != 1 { return Ty::Bad; }
                let pty = self.ptr_ty(resolved[0].clone());
                if self.count(e.span, 1, args.len()) { self.read_only(&args[0]); self.want(&args[0].expr, &pty); } else { for a in args { self.expr(&a.expr, None); } }
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin("ptr_addr".into()));
                Ty::Int("u64")
            }
            "ptr_offset" => {
                self.need_unsafe(e.span, n);
                if resolved.len() != 1 { return Ty::Bad; }
                let pty = self.ptr_ty(resolved[0].clone());
                if self.count(e.span, 2, args.len()) { self.read_only(&args[0]); self.read_only(&args[1]); self.want(&args[0].expr, &pty); self.want(&args[1].expr, &Ty::Int("i64")); } else { for a in args { self.expr(&a.expr, None); } }
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin("ptr_offset".into()));
                pty
            }
            "ptr_read" | "ptr_read_volatile" => {
                self.need_unsafe(e.span, n);
                if resolved.len() != 1 { return Ty::Bad; }
                let pty = self.ptr_ty(resolved[0].clone());
                if self.count(e.span, 1, args.len()) { self.read_only(&args[0]); self.want(&args[0].expr, &pty); } else { for a in args { self.expr(&a.expr, None); } }
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin(n.to_string()));
                resolved[0].clone()
            }
            "ptr_write" | "ptr_write_volatile" => {
                self.need_unsafe(e.span, n);
                if resolved.len() != 1 { return Ty::Bad; }
                let pty = self.ptr_ty(resolved[0].clone());
                if self.count(e.span, 2, args.len()) { self.read_only(&args[0]); self.read_only(&args[1]); self.want(&args[0].expr, &pty); self.want(&args[1].expr, &resolved[0]); } else { for a in args { self.expr(&a.expr, None); } }
                self.x.type_at.insert(e.id, resolved[0].clone());
                self.x.callee.insert(e.id, Callee::Builtin(n.to_string()));
                Ty::Unit
            }
            _ => { self.unknown(n, f.span, true); Ty::Bad }
        }
    }
    fn call(&mut self, e: &Expr, f: &Expr, args: &[Arg], hint: Option<&Ty>) -> Ty {
        match &f.kind {
            EK::Name(n) if self.local(n).is_none() => {
                if let Some(&k) = self.fns.get(&(self.cur, n.clone())) {
                    return self.user_call(e, k, None, args, hint);
                }
                match n.as_str() {
                    "print" => {
                        self.x.callee.insert(e.id, Callee::Builtin("print".into()));
                        for a in args {
                            self.read_only(a);
                            if self.expr(&a.expr, None) == Ty::Unit {
                                self.err(Diag::new("E0101", a.expr.span, msg!("this gives no value to print", "इसमें प्रिंट करने के लिए कोई वैल्यू नहीं है")));
                            }
                        }
                        return Ty::Unit;
                    }
                    "panic" => return self.builtin(e, "panic", &[Ty::Str], Ty::Never, Errs::No, args),
                    "html_raw" => return self.builtin(e, "html_raw", &[Ty::Str], self.raw_html_ty(), Errs::No, args),
                    "asm" => {
                        self.need_unsafe(e.span, n);
                        if self.count(e.span, 1, args.len()) {
                            self.read_only(&args[0]);
                            self.want(&args[0].expr, &Ty::Str);
                            let literal = matches!(&args[0].expr.kind, EK::Str(ps) if ps.iter().all(|p| matches!(p, Part::Text(_))));
                            if !literal && self.x.types.get(&args[0].expr.id) != Some(&Ty::Bad) {
                                self.err(Diag::new("E0165", args[0].expr.span, msg!("`asm` needs a plain text literal, without `${{...}}`", "`asm` में बिना `${{...}}` वाला सादा टेक्स्ट लिटरल चाहिए")));
                            }
                        } else {
                            for a in args {
                                self.expr(&a.expr, None);
                            }
                        }
                        self.uses_asm(e.span);
                        self.x.callee.insert(e.id, Callee::Builtin("asm".into()));
                        return Ty::Unit;
                    }
                    "addr_of" => {
                        self.need_unsafe(e.span, n);
                        if self.count(e.span, 1, args.len()) {
                            self.read_only(&args[0]);
                            let t = self.expr(&args[0].expr, None);
                            if t != Ty::Bad {
                                match self.x.root(&args[0].expr) {
                                    Some(Res::Local(v)) => {
                                        self.x.vars[v].changed = true;
                                    }
                                    Some(Res::Const(_)) => {}
                                    None => {
                                        self.err(Diag::new("E0165", args[0].expr.span, msg!("`addr_of` needs a variable, field or element", "`addr_of` को वेरिएबल, फ़ील्ड या एलिमेंट चाहिए")));
                                    }
                                }
                            }
                        } else {
                            for a in args {
                                self.expr(&a.expr, None);
                            }
                        }
                        self.x.callee.insert(e.id, Callee::Builtin("addr_of".into()));
                        return Ty::Int("u64");
                    }
                    "volatile_read_u8" | "volatile_read_u16" | "volatile_read_u32" | "volatile_read_u64" | "ptr_read_u8" | "ptr_read_u64" => {
                        self.need_unsafe(e.span, n);
                        let ret_ty = match n.as_str() {
                            "volatile_read_u8" | "ptr_read_u8" => Ty::Int("u8"),
                            "volatile_read_u16" => Ty::Int("u16"),
                            "volatile_read_u32" => Ty::Int("u32"),
                            _ => Ty::Int("u64"),
                        };
                        return self.builtin(e, n, &[Ty::Int("u64")], ret_ty, Errs::No, args);
                    }
                    "volatile_write_u8" | "volatile_write_u16" | "volatile_write_u32" | "volatile_write_u64" | "ptr_write_u8" | "ptr_write_u64" => {
                        self.need_unsafe(e.span, n);
                        let val_ty = match n.as_str() {
                            "volatile_write_u8" | "ptr_write_u8" => Ty::Int("u8"),
                            "volatile_write_u16" => Ty::Int("u16"),
                            "volatile_write_u32" => Ty::Int("u32"),
                            _ => Ty::Int("u64"),
                        };
                        return self.builtin(e, n, &[Ty::Int("u64"), val_ty], Ty::Unit, Errs::No, args);
                    }
                    "atomic_load_u32" | "atomic_load_u64" => {
                        self.need_unsafe(e.span, n);
                        let ret_ty = if n == "atomic_load_u32" { Ty::Int("u32") } else { Ty::Int("u64") };
                        if self.count(e.span, 2, args.len()) { self.read_only(&args[0]); self.want(&args[0].expr, &Ty::Int("u64")); self.check_atomic_order(&args[1]); } else { for a in args { self.expr(&a.expr, None); } }
                        self.x.callee.insert(e.id, Callee::Builtin(n.clone()));
                        return ret_ty;
                    }
                    "atomic_store_u32" | "atomic_store_u64" => {
                        self.need_unsafe(e.span, n);
                        let val_ty = if n == "atomic_store_u32" { Ty::Int("u32") } else { Ty::Int("u64") };
                        if self.count(e.span, 3, args.len()) { self.read_only(&args[0]); self.read_only(&args[1]); self.want(&args[0].expr, &Ty::Int("u64")); self.want(&args[1].expr, &val_ty); self.check_atomic_order(&args[2]); } else { for a in args { self.expr(&a.expr, None); } }
                        self.x.callee.insert(e.id, Callee::Builtin(n.clone()));
                        return Ty::Unit;
                    }
                    "atomic_cas_u32" | "atomic_cas_u64" => {
                        self.need_unsafe(e.span, n);
                        let val_ty = if n == "atomic_cas_u32" { Ty::Int("u32") } else { Ty::Int("u64") };
                        if self.count(e.span, 4, args.len()) { self.read_only(&args[0]); self.read_only(&args[1]); self.read_only(&args[2]); self.want(&args[0].expr, &Ty::Int("u64")); self.want(&args[1].expr, &val_ty); self.want(&args[2].expr, &val_ty); self.check_atomic_order(&args[3]); } else { for a in args { self.expr(&a.expr, None); } }
                        self.x.callee.insert(e.id, Callee::Builtin(n.clone()));
                        return Ty::Bool;
                    }
                    "atomic_fetch_add_u32" | "atomic_fetch_add_u64" => {
                        self.need_unsafe(e.span, n);
                        let val_ty = if n == "atomic_fetch_add_u32" { Ty::Int("u32") } else { Ty::Int("u64") };
                        if self.count(e.span, 3, args.len()) { self.read_only(&args[0]); self.read_only(&args[1]); self.want(&args[0].expr, &Ty::Int("u64")); self.want(&args[1].expr, &val_ty); self.check_atomic_order(&args[2]); } else { for a in args { self.expr(&a.expr, None); } }
                        self.x.callee.insert(e.id, Callee::Builtin(n.clone()));
                        return val_ty;
                    }
                    "atomic_fence" => {
                        self.need_unsafe(e.span, n);
                        if self.count(e.span, 1, args.len()) { self.check_atomic_order(&args[0]); } else { for a in args { self.expr(&a.expr, None); } }
                        self.x.callee.insert(e.id, Callee::Builtin(n.clone()));
                        return Ty::Unit;
                    }
                    "alloc_bytes" => { self.need_unsafe(e.span, n); return self.builtin(e, n, &[Ty::Int("u64")], Ty::Int("u64"), Errs::No, args); }
                    "free_bytes" => { self.need_unsafe(e.span, n); return self.builtin(e, n, &[Ty::Int("u64")], Ty::Unit, Errs::No, args); }
                    "reset_allocator" => { self.need_unsafe(e.span, n); return self.builtin(e, n, &[], Ty::Unit, Errs::No, args); }
                    "set_allocator" => {
                        self.need_unsafe(e.span, n);
                        if self.count(e.span, 2, args.len()) {
                            self.read_only(&args[0]); self.read_only(&args[1]);
                            self.want(&args[0].expr, &Ty::Fn(vec![Ty::Int("u64")], Box::new(Ty::Int("u64"))));
                            self.want(&args[1].expr, &Ty::Fn(vec![Ty::Int("u64")], Box::new(Ty::Unit)));
                        } else { for a in args { self.expr(&a.expr, None); } }
                        self.x.callee.insert(e.id, Callee::Builtin("set_allocator".into()));
                        return Ty::Unit;
                    }
                    _ => self.unknown(n, f.span, true),
                }
            }
            EK::Static(t, m) if t.name == "Map" && m.name == "new" => {
                self.count(e.span, 0, args.len());
                args.iter().for_each(|a| {
                    self.expr(&a.expr, None);
                });
                self.x.callee.insert(e.id, Callee::Builtin("map.new".into()));
                let h = match hint {
                    Some(Ty::Opt(t)) => Some(&**t),
                    h => h,
                };
                if let Some(t @ (Ty::Map(..) | Ty::Bad)) = h {
                    return t.clone();
                }
                self.err(Diag::new("E0117", e.span, msg!("what does this map hold?", "इस मैप में क्या रहेगा?"))
                    .help(msg!("write the type: `var ages: Map<str, i64> = Map.new()`", "टाइप लिखें: `var ages: Map<str, i64> = Map.new()`")));
                return Ty::Bad;
            }
            EK::Static(t, m) if t.name == "Atomic" && m.name == "new" => {
                if !self.count(e.span, 1, args.len()) {
                    args.iter().for_each(|a| {
                        self.expr(&a.expr, None);
                    });
                    return Ty::Atomic;
                }
                self.read_only(&args[0]);
                self.want(&args[0].expr, &Ty::Int("i64"));
                self.x.callee.insert(e.id, Callee::Builtin("atomic.new".into()));
                return Ty::Atomic;
            }
            EK::Static(t, m) if t.name == "Atomic" => {
                args.iter().for_each(|a| {
                    self.expr(&a.expr, None);
                });
                let b = &m.name;
                self.err(Diag::new("E0100", m.span, msg!("`Atomic` has no function `{b}`", "`Atomic` में `{b}` नाम का फ़ंक्शन नहीं है"))
                    .help(msg!("make an `Atomic` with `Atomic.new(n)`", "`Atomic.new(n)` से `Atomic` बनाएँ")));
                return Ty::Bad;
            }
            EK::Static(t, m) if matches!(t.name.as_str(), "Mutex" | "Channel") && m.name == "new" => {
                let h = match hint {
                    Some(Ty::Opt(t)) => Some(&**t),
                    h => h,
                };
                if !self.count(e.span, 1, args.len()) {
                    args.iter().for_each(|a| {
                        self.expr(&a.expr, None);
                    });
                    return Ty::Bad;
                }
                self.read_only(&args[0]);
                if t.name == "Mutex" {
                    let want = match h {
                        Some(Ty::Mutex(t)) => Some((**t).clone()),
                        _ => None,
                    };
                    let held = self.expr(&args[0].expr, want.as_ref());
                    if held == Ty::Unit {
                        self.err(Diag::new("E0101", args[0].expr.span, msg!("this gives no value to store", "इससे रखने के लिए कोई वैल्यू नहीं मिलती")));
                        return Ty::Bad;
                    }
                    self.must_send(&held, args[0].expr.span);
                    self.x.callee.insert(e.id, Callee::Builtin("mutex.new".into()));
                    return Ty::Mutex(Box::new(held));
                }
                self.want(&args[0].expr, &Ty::Int("i64"));
                self.x.callee.insert(e.id, Callee::Builtin("channel.new".into()));
                if let Some(Ty::Channel(t)) = h {
                    let t = t.clone();
                    self.must_send(&t, e.span);
                    return Ty::Channel(t);
                }
                self.err(Diag::new("E0117", e.span, msg!("what goes through this channel?", "इस channel से क्या जाएगा?"))
                    .help(msg!("write the type: `let jobs: Channel<str> = Channel.new(8)`", "टाइप लिखें: `let jobs: Channel<str> = Channel.new(8)`")));
                return Ty::Bad;
            }
            EK::Static(t, m) if t.name == "Shared" && m.name == "new" => {
                let h = match hint {
                    Some(Ty::Opt(t)) => Some(&**t),
                    h => h,
                };
                if !self.count(e.span, 1, args.len()) {
                    args.iter().for_each(|a| {
                        self.expr(&a.expr, None);
                    });
                    return Ty::Bad;
                }
                let want = match h {
                    Some(Ty::Shared(t)) => Some((**t).clone()),
                    _ => None,
                };
                let held = self.expr(&args[0].expr, want.as_ref());
                if held == Ty::Unit {
                    self.err(Diag::new("E0101", args[0].expr.span, msg!("this gives no value to store", "इससे रखने के लिए कोई वैल्यू नहीं मिलती")));
                    return Ty::Bad;
                }
                if self.has_arena(&held) {
                    self.no_store(args[0].expr.span);
                    return Ty::Bad;
                }
                if held == Ty::Bad || held == Ty::Never {
                    return Ty::Bad;
                }
                if self.x.copy(&held) || args[0].mode == Mode::Mut {
                    self.read_only(&args[0]);
                }
                self.x.callee.insert(e.id, Callee::Builtin("shared.new".into()));
                return Ty::Shared(Box::new(held));
            }
            EK::Static(t, m) if matches!(t.name.as_str(), "Shared" | "Weak") => {
                args.iter().for_each(|a| {
                    self.expr(&a.expr, None);
                });
                let (a, b) = (&t.name, &m.name);
                let help = if a == "Shared" {
                    msg!("make a `Shared` with `Shared.new(value)`", "`Shared.new(value)` से `Shared` बनाएँ")
                } else {
                    msg!("make a `Weak` from a `Shared` with `s.weak()`", "`Shared` से `s.weak()` के ज़रिए `Weak` बनाएँ")
                };
                self.err(Diag::new("E0100", m.span, msg!("`{a}` has no function `{b}`", "`{a}` में `{b}` नाम का फ़ंक्शन नहीं है")).help(help));
                return Ty::Bad;
            }
            EK::Static(t, m) if matches!(t.name.as_str(), "Arena" | "Handle") => {
                args.iter().for_each(|a| {
                    self.expr(&a.expr, None);
                });
                let (a, b) = (&t.name, &m.name);
                self.err(Diag::new("E0100", m.span, msg!("`{a}` has no function `{b}`", "`{a}` में `{b}` नाम का फ़ंक्शन नहीं है"))
                    .help(msg!("make an arena with `arena name {{ ... }}` and add items with `name.add(value)`", "`arena name {{ ... }}` से अखाड़ा बनाएँ और `name.add(value)` से जोड़ें")));
                return Ty::Bad;
            }
            EK::Static(t, m) => {
                let ty = match self.generic(&t.name) {
                    Some(d) => Ty::User(d),
                    None => self.ty(&TyExpr::Name(t.name.clone(), t.span)),
                };
                if let Ty::User(d) = ty {
                    let d = self.x.base(d);
                    if let Some(&k) = self.methods.get(&(d, m.name.clone())) {
                        if !self.x.sigs[k].has_self {
                            self.reach(k, m);
                            return self.user_call(e, k, None, args, hint);
                        }
                    }
                    let (a, b) = (&t.name, &m.name);
                    let mut g = Diag::new("E0100", m.span, msg!("`{a}` has no function `{b}`", "`{a}` में `{b}` नाम का फ़ंक्शन नहीं है"));
                    let names: Vec<String> = self.methods.keys().filter(|k| k.0 == d).map(|k| k.1.clone()).collect();
                    if let Some(c) = closest(b, names.iter().map(|s| s.as_str())) {
                        g = g.help(msg!("did you mean `{c}`?", "क्या आप `{c}` लिखना चाहते थे?"));
                    } else if b == "new" {
                        g = g.help(msg!("make a value with `{a} {{ ... }}`", "`{a} {{ ... }}` से वैल्यू बनाएँ"));
                    } else if !names.is_empty() {
                        let mut all = names.clone();
                        all.sort();
                        let l = all.join(", ");
                        g = g.help(msg!("its functions are: {l}", "इसके फ़ंक्शन हैं: {l}"));
                    }
                    self.err(g);
                }
            }
            EK::Field(b, m) => {
                if let EK::Name(q) = &b.kind {
                    if self.local(q).is_none() {
                        if let Some(p) = Self::prim(q) {
                            return self.prim_fn(e, p, m, args);
                        }
                        match self.link(q).cloned() {
                            Some(Link::Builtin(n)) => {
                                let md = MODULES.iter().find(|x| x.0 == n).unwrap();
                                return self.module_fn(e, md, m, args);
                            }
                            Some(Link::Module(u)) => {
                                if let Some(&k) = self.fns.get(&(u, m.name.clone())) {
                                    self.reach(k, m);
                                    return self.user_call(e, k, None, args, hint);
                                }
                                let names: Vec<String> = self.fns.iter().filter(|(k, v)| k.0 == u && self.x.sigs[**v].public).map(|(k, _)| k.1.clone()).collect();
                                self.no_member(q, m, &names, args);
                                return Ty::Bad;
                            }
                            _ => {}
                        }
                    }
                }
                let t = self.expr(b, None);
                if let Ty::Arena(elem) = &t {
                    if m.name == "add" {
                        self.need_mut(b, "E0105");
                        self.x.callee.insert(e.id, Callee::Method("add".into(), true));
                        if !self.count(e.span, 1, args.len()) {
                            for a in args {
                                self.expr(&a.expr, None);
                            }
                            return if **elem == Ty::Unit { Ty::Bad } else { Ty::Handle(elem.clone()) };
                        }
                        if **elem == Ty::Unit {
                            let inner_hint = match hint {
                                Some(Ty::Handle(h)) => Some((**h).clone()),
                                Some(Ty::Opt(o)) => match &**o {
                                    Ty::Handle(h) => Some((**h).clone()),
                                    _ => None,
                                },
                                _ => None,
                            };
                            let et = self.expr(&args[0].expr, inner_hint.as_ref());
                            if et == Ty::Unit {
                                self.err(Diag::new("E0101", args[0].expr.span, msg!("this gives no value to store", "इससे रखने के लिए कोई वैल्यू नहीं मिलती")));
                                return Ty::Bad;
                            }
                            if self.has_arena(&et) {
                                self.no_store(args[0].expr.span);
                                return Ty::Bad;
                            }
                            if et == Ty::Bad || et == Ty::Never {
                                return Ty::Bad;
                            }
                            if self.x.copy(&et) || args[0].mode == Mode::Mut {
                                self.read_only(&args[0]);
                            }
                            self.resolve_arena(b, et.clone());
                            return Ty::Handle(Box::new(et));
                        }
                        if self.x.copy(elem) || args[0].mode == Mode::Mut {
                            self.read_only(&args[0]);
                        }
                        self.want(&args[0].expr, elem);
                        return Ty::Handle(elem.clone());
                    }
                    if m.name == "clone" {
                        args.iter().for_each(|a| {
                            self.expr(&a.expr, None);
                        });
                        self.err(Diag::new("E0156", e.span, msg!("an arena cannot be copied", "अखाड़े की कॉपी नहीं बन सकती")));
                        return Ty::Bad;
                    }
                }
                if let Ty::User(d) = t {
                    if let Some(&k) = self.methods.get(&(self.x.base(d), m.name.clone())) {
                        if self.x.sigs[k].has_self {
                            self.reach(k, m);
                            return self.user_call(e, k, Some(b), args, hint);
                        }
                    }
                }
                if let Ty::Param(p) = t {
                    if let Some(k) = self.proto(p, &m.name) {
                        return self.user_call(e, k, Some(b), args, hint);
                    }
                }
                if let Ty::List(item) = &t {
                    if matches!(m.name.as_str(), "map" | "filter" | "fold" | "any" | "all" | "find") {
                        return self.list_fn(e, (**item).clone(), m, args, hint);
                    }
                }
                if let Ty::User(d) = t {
                    let field = match &self.x.defs[d].kind {
                        DefKind::Struct(fs) => fs.iter().find(|x| x.0 == m.name && matches!(x.1, Ty::Fn(..))).map(|x| x.1.clone()),
                        DefKind::Enum(_) => None,
                    };
                    if field.is_some() {
                        let t = self.expr(f, None);
                        return self.value_call(e, t, args);
                    }
                }
                if let Some((ps, ret, changes)) = self.method(&t, &m.name) {
                    if changes {
                        self.need_mut(b, "E0105");
                    }
                    if let (Ty::Task(_, errs), "wait") = (&t, m.name.as_str()) {
                        if **errs != Errs::No {
                            self.x.errs.insert(e.id, (**errs).clone());
                        }
                    }
                    if matches!(m.name.as_str(), "get") && !matches!(t, Ty::Mutex(_) | Ty::Shared(_)) && !self.x.copy(&ret) {
                        self.err(Diag::new("E0302", e.span, msg!("`.get` hands out copies, so it works only for simple values", "`.get` कॉपी देता है, इसलिए यह सिर्फ़ साधारण वैल्यू पर चलता है"))
                            .help(msg!("check first with `.len()` or `.has(key)`, then use `[ ]`", "पहले `.len()` या `.has(key)` से जाँचें, फिर `[ ]` लिखें")));
                    }
                    if let (Ty::List(item), "contains") = (&t, m.name.as_str()) {
                        self.check_eq_cycle(item, e.span, "contains");
                    }
                    self.builtin(e, "", &ps, ret.clone(), Errs::No, args);
                    self.x.callee.insert(e.id, Callee::Method(m.name.clone(), changes));
                    return ret;
                }
                if t != Ty::Bad {
                    if let Ty::Array(elem, _) = &t {
                        if matches!(m.name.as_str(), "push" | "pop" | "insert" | "remove" | "clear") {
                            let (tn, n, en) = (self.x.show(&t), &m.name, self.x.show(elem));
                            self.err(Diag::new("E0100", m.span, msg!("fixed array `{tn}` has a fixed size and no `{n}`; use a list", "फिक्स्ड ऐरे `{tn}` का आकार तय है और इसमें `{n}` नहीं होता; लिस्ट लिखें"))
                                .help(msg!("use `[{en}]` instead of `{tn}` if items are added or removed", "अगर आइटम जोड़ने या हटाने हैं तो `{tn}` की जगह `[{en}]` लिखें")));
                            for a in args {
                                self.expr(&a.expr, None);
                            }
                            return Ty::Bad;
                        }
                    }
                    let (tn, n) = (self.x.show(&t), &m.name);
                    let mut names: Vec<String> = METHODS.iter().filter(|x| self.method(&t, x).is_some()).map(|s| s.to_string()).collect();
                    if let Ty::User(d) = t {
                        names.extend(self.methods.keys().filter(|k| k.0 == self.x.base(d)).map(|k| k.1.clone()));
                    }
                    let habit = match n.as_str() {
                        "length" | "size" | "count" => Some("len".to_string()),
                        "append" | "add" => Some("push".into()),
                        "copy" => Some("clone".into()),
                        "to_uppercase" | "to_upper" => Some("upper".into()),
                        "to_lowercase" | "to_lower" => Some("lower".into()),
                        "strip" => Some("trim".into()),
                        "includes" => Some("contains".into()),
                        "has" | "contains_key" | "exists" => Some(if matches!(t, Ty::Map(..)) { "has" } else { "contains" }.into()),
                        "put" | "add_key" => Some("set".into()),
                        "delete" => Some("remove".into()),
                        _ => None,
                    };
                    let g = habit.filter(|h| names.contains(h)).or_else(|| closest(n, names.iter().map(|s| s.as_str())));
                    let mut d = Diag::new("E0100", m.span, msg!("`{tn}` has no function `{n}`", "`{tn}` में `{n}` नाम का फ़ंक्शन नहीं है"));
                    if let Some(g) = g {
                        d = d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")).fix(m.span, g);
                    } else if let Ty::Opt(_) = t {
                        d = d.help(msg!("the value may be missing; unwrap it with `??` or `let ... else`", "वैल्यू शायद न हो; पहले `??` या `let ... else` से निकालें"));
                    } else if let Ty::Param(_) = t {
                        d = d.help(msg!("add an interface that has `{n}` as a bound of `{tn}`", "`{tn}` पर ऐसा interface लगाएँ जिसमें `{n}` हो"));
                    }
                    self.err(d);
                }
            }
            _ => match self.expr(f, None) {
                t @ Ty::Fn(..) => return self.value_call(e, t, args),
                Ty::Bad => {}
                _ => self.err(Diag::new("E0118", f.span, msg!("this value is not a function, so it cannot be called", "यह फ़ंक्शन नहीं है"))),
            },
        }
        let _ = hint;
        for a in args {
            self.expr(&a.expr, None);
        }
        Ty::Bad
    }
    fn count(&mut self, s: Span, want: usize, got: usize) -> bool {
        if want != got {
            self.err(Diag::new("E0123", s, msg!("this needs {want} argument(s), but {got} given", "इसमें {want} आर्ग्युमेंट चाहिए, पर {got} दिए गए")));
        }
        want == got
    }
    fn read_only(&mut self, a: &Arg) {
        if a.mode != Mode::Read {
            self.err(Diag::new("E0304", a.expr.span, msg!("this function only reads the value; remove `mut` or `take`", "यह फ़ंक्शन वैल्यू सिर्फ़ पढ़ता है; `mut` या `take` हटाएँ")));
        }
    }
    fn same_number(&mut self, e: &Expr, name: &str, args: &[Arg]) -> Ty {
        self.x.callee.insert(e.id, Callee::Builtin(name.into()));
        let want = if name == "math.abs" { 1 } else { 2 };
        if !self.count(e.span, want, args.len()) {
            for a in args {
                self.expr(&a.expr, None);
            }
            return Ty::Bad;
        }
        let t = match args {
            [a, b] => self.pair(&a.expr, &b.expr, None),
            _ => self.expr(&args[0].expr, None),
        };
        if !matches!(t, Ty::Int(_) | Ty::F32 | Ty::F64 | Ty::Bad) {
            let n = self.x.show(&t);
            self.err(Diag::new("E0101", args[0].expr.span, msg!("expected a number, found `{n}`", "यहाँ संख्या चाहिए थी, मिला `{n}`")));
            return Ty::Bad;
        }
        t
    }
    fn value_call(&mut self, e: &Expr, f: Ty, args: &[Arg]) -> Ty {
        let Ty::Fn(ps, ret) = f else { return Ty::Bad };
        if self.count(e.span, ps.len(), args.len()) {
            for (a, p) in args.iter().zip(&ps) {
                self.read_only(a);
                self.want(&a.expr, p);
            }
        } else {
            for a in args {
                self.expr(&a.expr, None);
            }
        }
        self.x.callee.insert(e.id, Callee::Value);
        *ret
    }
    fn function_value(&mut self, e: &Expr, k: usize) -> Ty {
        let s = &self.x.sigs[k];
        let plain = s.generics.is_empty() && s.errs == Errs::No && !s.c && s.params.iter().all(|p| p.0 == Mode::Read);
        let (n, params, ret) = (s.name.clone(), s.params.iter().map(|p| p.2.clone()).collect(), s.ret.clone());
        if !plain {
            self.err(Diag::new("E0139", e.span, msg!("`{n}` cannot be used as a value", "`{n}` को वैल्यू की तरह इस्तेमाल नहीं कर सकते"))
                .help(msg!("only a function without generics, `fails`, `mut`, `take` or `extern` can; or wrap it: `fn(x) => {n}(x)`", "सिर्फ़ बिना generics, `fails`, `mut`, `take` और `extern` वाला फ़ंक्शन चलता है; या लपेटें: `fn(x) => {n}(x)`")));
            return Ty::Bad;
        }
        self.x.fnrefs.insert(e.id, k);
        Ty::Fn(params, Box::new(ret))
    }
    fn list_fn(&mut self, e: &Expr, item: Ty, m: &Ident, args: &[Arg], hint: Option<&Ty>) -> Ty {
        let want = if m.name == "fold" { 2 } else { 1 };
        if !self.count(m.span, want, args.len()) {
            for a in args {
                self.expr(&a.expr, None);
            }
            return Ty::Bad;
        }
        args.iter().for_each(|a| self.read_only(a));
        self.x.callee.insert(e.id, Callee::Method(m.name.clone(), false));
        match m.name.as_str() {
            "map" => {
                let f = &args[0].expr;
                let guess = matches!(f.kind, EK::Lambda(..)).then(|| Ty::Fn(vec![item.clone()], Box::new(Ty::Bad)));
                match self.expr(f, guess.as_ref()) {
                    Ty::Fn(p, r) if p.len() == 1 && p[0] == item && *r != Ty::Unit => Ty::List(r),
                    Ty::Bad => Ty::Bad,
                    t => {
                        let (i, g) = (self.x.show(&item), self.x.show(&t));
                        self.err(Diag::new("E0101", f.span, msg!("`map` needs a function from `{i}` to a value, found `{g}`", "`map` को `{i}` से वैल्यू देने वाला फ़ंक्शन चाहिए, मिला `{g}`")));
                        Ty::Bad
                    }
                }
            }
            "fold" => {
                let start = self.expr(&args[0].expr, hint);
                let f = Ty::Fn(vec![start.clone(), item], Box::new(start.clone()));
                self.want(&args[1].expr, &f);
                start
            }
            name => {
                self.want(&args[0].expr, &Ty::Fn(vec![item.clone()], Box::new(Ty::Bool)));
                match name {
                    "filter" => Ty::List(Box::new(item)),
                    "find" => Ty::Opt(Box::new(item)),
                    _ => Ty::Bool,
                }
            }
        }
    }
    fn lambda(&mut self, e: &Expr, params: &[(Ident, Option<TyExpr>)], ret: &Option<TyExpr>, body: &ArmBody, hint: Option<&Ty>) -> Ty {
        let (mut want, mut given) = (vec![], None);
        if let Some(Ty::Fn(p, r)) = hint {
            if !self.count(e.span, p.len(), params.len()) {
                return Ty::Bad;
            }
            want = p.clone();
            given = (**r != Ty::Bad).then(|| (**r).clone());
        }
        let mut types = vec![];
        for (i, (name, t)) in params.iter().enumerate() {
            types.push(match (t, want.get(i)) {
                (Some(t), _) => self.ty(t),
                (None, Some(w)) => w.clone(),
                (None, None) => {
                    let n = &name.name;
                    self.err(Diag::new("E0138", name.span, msg!("what type is `{n}`?", "`{n}` किस टाइप का है?"))
                        .help(msg!("write it: `fn({n}: i64) => ...`", "लिखें: `fn({n}: i64) => ...`")));
                    Ty::Bad
                }
            });
        }
        let declared = ret.as_ref().map(|t| self.ty(t)).or(given);
        let out = declared.or_else(|| matches!(body, ArmBody::Block(_)).then_some(Ty::Unit));
        let sending = std::mem::take(&mut self.sending);
        let inside = (std::mem::take(&mut self.scoped), std::mem::take(&mut self.held));
        let outer = (std::mem::replace(&mut self.ret, out.clone().unwrap_or(Ty::Bad)), std::mem::replace(&mut self.errs, Errs::No), self.fn_name.take(), std::mem::take(&mut self.loops));
        self.frames.push((self.scopes.len(), vec![]));
        if sending {
            self.tasks.push(self.frames.len());
        }
        self.scopes.push(HashMap::new());
        for (i, ((name, _), t)) in params.iter().zip(&types).enumerate() {
            self.twice(params[..i].iter().any(|p| p.0.name == name.name), name);
            self.bind(name, t.clone(), false, false, false);
        }
        let out = match (body, out) {
            (ArmBody::Block(b), out) => {
                let out = out.unwrap_or(Ty::Unit);
                if !self.block(b) && !matches!(out, Ty::Unit | Ty::Bad) {
                    let t = self.x.show(&out);
                    self.err(Diag::new("E0110", Span::new(b.span.hi - 1, b.span.hi), msg!("this function can reach its end without returning `{t}`", "यह फ़ंक्शन `{t}` लौटाए बिना खत्म हो सकता है")));
                }
                out
            }
            (ArmBody::Expr(x), Some(w)) => {
                self.want(x, &w);
                w
            }
            (ArmBody::Expr(x), None) => match self.expr(x, None) {
                Ty::Never => Ty::Unit,
                t => t,
            },
        };
        self.scopes.pop();
        if sending {
            self.tasks.pop();
        }
        let used = self.frames.pop().map(|f| f.1).unwrap_or_default();
        (self.ret, self.errs, self.fn_name, self.loops) = outer;
        (self.scoped, self.held) = inside;
        for &v in &used {
            if sending {
                let (t, n) = (self.x.vars[v].ty.clone(), self.x.vars[v].name.clone());
                if !self.sendable(&t, &mut HashSet::new()) {
                    let tn = self.x.show(&t);
                    let help = if self.has_shared(&t, &mut HashSet::new()) {
                        msg!("use `Mutex` or `Channel` to share data between tasks", "tasks के बीच डेटा साझा करने के लिए `Mutex` या `Channel` का इस्तेमाल करें")
                    } else {
                        msg!("open or make it inside the task", "इसे task के अंदर ही खोलें या बनाएँ")
                    };
                    self.err(Diag::new("E0151", e.span, msg!("`{n}` is a `{tn}`, which cannot be given to a task", "`{n}` एक `{tn}` है, इसे task को नहीं दिया जा सकता"))
                        .note(self.x.vars[v].span, msg!("it is made here", "यह यहाँ बना है"))
                        .help(help));
                }
                continue;
            }
            let var = &self.x.vars[v];
            let kept = match &var.ty {
                Ty::Param(p) => !self.x.params[*p].bounds.is_empty() && self.x.params[*p].bounds.iter().all(|b| matches!(b, Bound::Ord | Bound::Key)),
                t => self.x.copy(t) || *t == Ty::Bad,
            };
            if !kept {
                let (n, s) = (var.name.clone(), var.span);
                self.err(Diag::new("E0137", e.span, msg!("`{n}` cannot be kept inside a function value", "`{n}` को फ़ंक्शन वैल्यू के अंदर नहीं रख सकते"))
                    .note(s, msg!("only numbers, `bool`, text and functions are copied in", "अंदर सिर्फ़ संख्या, `bool`, text और फ़ंक्शन की कॉपी जाती है"))
                    .help(msg!("pass `{n}` as a parameter, or keep a simple value taken from it", "`{n}` को पैरामीटर से भेजें, या उससे निकली कोई सादी वैल्यू रखें")));
            }
        }
        for ((name, _), t) in params.iter().zip(&types) {
            if self.has_arena(t) {
                self.no_store(name.span);
            }
        }
        if self.has_arena(&out) {
            self.no_return(e.span);
        }
        self.x.captures.insert(e.id, used);
        Ty::Fn(types, Box::new(out))
    }
    fn lost(&mut self, s: Span) {
        self.err(Diag::new("E0153", s, msg!("this task can fail, and nothing waits for it, so the error would be lost", "यह task फ़ेल हो सकता है, और कोई इसका इंतज़ार नहीं करता, इसलिए एरर खो जाएगा"))
            .help(msg!("keep it: `let t = spawn ...`, then `t.wait()?`", "इसे रखें: `let t = spawn ...`, फिर `t.wait()?`")));
    }
    fn stays(&mut self, s: Span) {
        self.err(Diag::new("E0154", s, msg!("the lock is held here, so this cannot leave or start tasks", "यहाँ ताला लगा है, इसलिए यहाँ से बाहर नहीं जा सकते और task शुरू नहीं कर सकते"))
            .help(msg!("keep the value and act on it after the `with` block", "वैल्यू रख लें और `with` के बाद काम करें")));
    }
    fn bad_eq_cycle(&mut self, s: Span, op: &str, t: &Ty) {
        let n = self.x.show(t);
        self.err(Diag::new("E0102", s, msg!("`{n}` can hold a cycle through `Shared`, so `{op}` cannot compare it", "`{n}` में `Shared` का चक्र हो सकता है, इसलिए `{op}` से इसकी तुलना नहीं हो सकती"))
            .help(msg!("compare a simple field inside it instead", "इसके अंदर के किसी साधारण फ़ील्ड की तुलना करें")));
    }
    fn check_eq_cycle(&mut self, t: &Ty, s: Span, op: &'static str) {
        if self.x.open(t) {
            self.eq_checks.entry(self.current).or_default().push((s, op, t.clone()));
        } else if self.x.has_shared_cycle(t) {
            self.bad_eq_cycle(s, op, t);
        }
    }
    fn has_shared(&self, t: &Ty, seen: &mut HashSet<usize>) -> bool {
        match t {
            Ty::Shared(_) | Ty::Weak(_) => true,
            Ty::List(t) | Ty::Array(t, _) | Ty::Opt(t) | Ty::Handle(t) | Ty::Task(t, _) | Ty::Mutex(t) | Ty::Channel(t) => self.has_shared(t, seen),
            Ty::Map(k, v) => self.has_shared(k, seen) || self.has_shared(v, seen),
            Ty::User(d) => {
                if !seen.insert(*d) {
                    return false;
                }
                match &self.x.defs[*d].kind {
                    DefKind::Struct(f) => f.iter().any(|f| self.has_shared(&f.1, seen)),
                    DefKind::Enum(v) => v.iter().flat_map(|v| &v.1).any(|t| self.has_shared(t, seen)),
                }
            }
            _ => false,
        }
    }
    fn sendable(&self, t: &Ty, seen: &mut HashSet<usize>) -> bool {
        match t {
            Ty::Param(_) | Ty::Assoc(..) | Ty::Arena(_) | Ty::Shared(_) | Ty::Weak(_) => false,
            Ty::List(t) | Ty::Array(t, _) | Ty::Opt(t) | Ty::Handle(t) | Ty::Task(t, _) | Ty::Mutex(t) | Ty::Channel(t) => self.sendable(t, seen),
            Ty::Map(k, v) => self.sendable(k, seen) && self.sendable(v, seen),
            Ty::User(d) => {
                if !seen.insert(*d) {
                    return true;
                }
                let def = &self.x.defs[*d];
                if self.x.pointer(t) || self.x.std_types.contains(&self.x.base(*d)) && matches!(def.name.as_str(), "Db" | "Request" | "Window") {
                    return false;
                }
                match &def.kind {
                    DefKind::Struct(f) => f.iter().all(|f| self.sendable(&f.1, seen)),
                    DefKind::Enum(v) => v.iter().flat_map(|v| &v.1).all(|t| self.sendable(t, seen)),
                }
            }
            _ => true,
        }
    }
    fn must_send(&mut self, t: &Ty, s: Span) {
        if *t != Ty::Bad && !self.sendable(t, &mut HashSet::new()) {
            let n = self.x.show(t);
            let help = if self.has_shared(t, &mut HashSet::new()) {
                msg!("use `Mutex` or `Channel` to share data between tasks", "tasks के बीच डेटा साझा करने के लिए `Mutex` या `Channel` का इस्तेमाल करें")
            } else {
                msg!("open or make it inside the task", "इसे task के अंदर ही खोलें या बनाएँ")
            };
            self.err(Diag::new("E0151", s, msg!("a `{n}` cannot be given to a task", "`{n}` को task को नहीं दिया जा सकता")).help(help));
        }
    }
    fn spawn(&mut self, e: &Expr, task: &Expr) -> Ty {
        if self.held {
            self.stays(e.span);
        }
        if self.scoped == 0 {
            self.err(Diag::new("E0150", e.span, msg!("`spawn` works only inside `scope {{ }}`", "`spawn` सिर्फ़ `scope {{ }}` के अंदर चलता है"))
                .help(msg!("write `scope {{ ... }}` around it; the block waits for every task", "इसके चारों ओर `scope {{ ... }}` लिखें; वह हर task का इंतज़ार करता है")));
        }
        if let EK::Lambda(params, ret, _) = &task.kind {
            if !params.is_empty() || ret.is_some() {
                self.expr(task, None);
                self.err(Diag::new("E0155", task.span, msg!("`spawn` needs a call of your function, or a block", "`spawn` के बाद आपके फ़ंक्शन की कॉल या block चाहिए"))
                    .help(msg!("write `spawn work(x)` or `spawn {{ ... }}`", "`spawn work(x)` या `spawn {{ ... }}` लिखें")));
                return Ty::Bad;
            }
            self.sending = true;
            self.expr(task, None);
            return Ty::Task(Box::new(Ty::Unit), Box::new(Errs::No));
        }
        let ret = self.fallible(task, None);
        let EK::Call(f, args) = &task.kind else {
            self.err(Diag::new("E0155", task.span, msg!("`spawn` needs a call of your function, or a block", "`spawn` के बाद आपके फ़ंक्शन की कॉल या block चाहिए"))
                .help(msg!("write `spawn work(x)` or `spawn {{ ... }}`", "`spawn work(x)` या `spawn {{ ... }}` लिखें")));
            return Ty::Bad;
        };
        let (k, recv) = match self.x.callee.get(&task.id) {
            Some(Callee::Fn(k, recv)) if !self.x.sigs[*k].c => (*k, *recv),
            _ => {
                if ret != Ty::Bad {
                    self.err(Diag::new("E0155", task.span, msg!("only a function written in Pranish can start a task", "task सिर्फ़ Pranish में लिखे फ़ंक्शन से शुरू होता है"))
                        .help(msg!("wrap it: `spawn {{ ... }}`", "इसे लपेटें: `spawn {{ ... }}`")));
                }
                return Ty::Bad;
            }
        };
        if let Some((_, name, _)) = self.x.sigs[k].params.iter().find(|p| p.0 == Mode::Mut) {
            let name = name.clone();
            self.err(Diag::new("E0152", task.span, msg!("this call changes `{name}`, but a task has its own copy, so the change is lost", "यह कॉल `{name}` को बदलती है, पर task के पास अपनी कॉपी है, इसलिए बदलाव खो जाएगा"))
                .help(msg!("share it through `Mutex.new(...)`, or return the result", "इसे `Mutex.new(...)` से साझा करें, या नतीजा लौटाएँ")));
        }
        let mut given: Vec<&Expr> = args.iter().map(|a| &a.expr).collect();
        if let (true, EK::Field(r, _)) = (recv, &f.kind) {
            given.push(r);
        }
        for a in given {
            let t = self.x.types.get(&a.id).cloned().unwrap_or(Ty::Bad);
            self.must_send(&t, a.span);
        }
        self.must_send(&ret, task.span);
        let errs = self.x.errs.get(&task.id).cloned().unwrap_or(Errs::No);
        Ty::Task(Box::new(ret), Box::new(errs))
    }
    fn with(&mut self, e: &Expr, m: &Expr, value: &Ident, body: &ArmBody) -> Ty {
        let t = self.expr(m, None);
        let inner = match &t {
            Ty::Mutex(t) | Ty::Shared(t) => (**t).clone(),
            t => {
                if *t != Ty::Bad {
                    let n = self.x.show(t);
                    self.err(Diag::new("E0100", e.span, msg!("`with(fn(mut x) => ...)` belongs to a `Mutex` or `Shared`, not `{n}`", "`with(fn(mut x) => ...)` सिर्फ़ `Mutex` या `Shared` में होता है, `{n}` में नहीं")));
                }
                Ty::Bad
            }
        };
        self.scopes.push(HashMap::new());
        let v = self.bind(value, inner, true, false, true);
        self.x.vars[v].by_ref = true;
        self.x.vars[v].changed = true;
        let outer = (std::mem::replace(&mut self.held, true), std::mem::replace(&mut self.errs, Errs::No), std::mem::take(&mut self.loops));
        match body {
            ArmBody::Block(b) => {
                self.block(b);
            }
            ArmBody::Expr(x) => {
                self.expr(x, None);
            }
        }
        (self.held, self.errs, self.loops) = outer;
        self.scopes.pop();
        Ty::Unit
    }
    fn raw_html_ty(&self) -> Ty {
        self.x.defs.iter().position(|d| d.unit == 0 && d.name == "RawHtml").map(Ty::User).unwrap_or(Ty::Bad)
    }
    fn builtin(&mut self, e: &Expr, name: &str, ps: &[Ty], ret: Ty, errs: Errs, args: &[Arg]) -> Ty {
        if self.count(e.span, ps.len(), args.len()) {
            for (a, p) in args.iter().zip(ps) {
                if self.x.copy(p) {
                    self.read_only(a);
                }
                self.want(&a.expr, p);
            }
        } else {
            for a in args {
                self.expr(&a.expr, None);
            }
        }
        if !name.is_empty() {
            self.x.callee.insert(e.id, Callee::Builtin(name.into()));
        }
        if errs != Errs::No {
            self.x.errs.insert(e.id, errs);
        }
        ret
    }
    fn std_err(&self, n: &str) -> Errs {
        Errs::Set(vec![Ty::User(["IoError", "ParseError", "RangeError"].iter().position(|x| *x == n).unwrap())])
    }
    fn prim_fn(&mut self, e: &Expr, p: Ty, m: &Ident, args: &[Arg]) -> Ty {
        let pn = self.x.show(&p);
        let num = matches!(p, Ty::Int(_) | Ty::F32 | Ty::F64);
        match m.name.as_str() {
            "parse" if num => self.builtin(e, "parse", &[Ty::Str], p, self.std_err("ParseError"), args),
            "max_value" | "min_value" if matches!(p, Ty::Int(_)) => self.builtin(e, &m.name, &[], p, Errs::No, args),
            "from" if num => {
                self.x.callee.insert(e.id, Callee::Builtin("from".into()));
                self.x.errs.insert(e.id, self.std_err("RangeError"));
                if self.count(e.span, 1, args.len()) {
                    let t = self.expr(&args[0].expr, None);
                    if !matches!(t, Ty::Int(_) | Ty::F32 | Ty::F64 | Ty::Bad) {
                        let t = self.x.show(&t);
                        self.err(Diag::new("E0101", args[0].expr.span, msg!("expected a number, found `{t}`", "यहाँ संख्या चाहिए थी, मिला `{t}`"))
                            .help(msg!("text becomes a number with `{pn}.parse(...)`", "टेक्स्ट से संख्या `{pn}.parse(...)` से बनती है")));
                    }
                }
                p
            }
            n => {
                self.err(Diag::new("E0100", m.span, msg!("`{pn}` has no function `{n}`", "`{pn}` में `{n}` नाम का फ़ंक्शन नहीं है")));
                for a in args {
                    self.expr(&a.expr, None);
                }
                Ty::Bad
            }
        }
    }
    fn reach(&mut self, k: usize, m: &Ident) {
        let s = &self.x.sigs[k];
        if s.unit != self.cur && !s.public {
            let (n, at, std) = (&m.name, s.span, self.units[s.unit].std);
            let mut d = Diag::new("E0131", m.span, msg!("`{n}` is private to its own file", "`{n}` सिर्फ़ अपनी फ़ाइल के अंदर चलता है"));
            if !std {
                d = d.note(at, msg!("write `pub fn` here to share it", "बाँटने के लिए यहाँ `pub fn` लिखें"));
            }
            self.err(d);
        }
    }
    fn no_member(&mut self, q: &str, m: &Ident, names: &[String], args: &[Arg]) {
        let n = &m.name;
        let mut names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        names.sort();
        let l = names.join(", ");
        let d = Diag::new("E0100", m.span, msg!("`{q}` has no function `{n}`", "`{q}` में `{n}` नाम का फ़ंक्शन नहीं है"));
        let d = match closest(n, names.iter().copied()) {
            Some(g) => d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")).fix(m.span, g),
            None => d.help(msg!("it has: {l}", "इसमें ये हैं: {l}")),
        };
        self.err(d);
        for a in args {
            self.expr(&a.expr, None);
        }
    }
    fn module_fn(&mut self, e: &Expr, md: &(&str, &[&str]), m: &Ident, args: &[Arg]) -> Ty {
        let q = md.0;
        let full = format!("{q}.{}", m.name);
        let io = || self.std_err("IoError");
        let (ps, ret, errs) = match full.as_str() {
            "fs.read_text" => (vec![Ty::Str], Ty::Str, io()),
            "fs.read_bytes" => (vec![Ty::Str], Ty::List(Box::new(Ty::Int("u8"))), io()),
            "fs.write_text" | "sys.save_file" | "sys.move_file" => (vec![Ty::Str, Ty::Str], Ty::Unit, io()),
            "fs.write_bytes" => (vec![Ty::Str, Ty::List(Box::new(Ty::Int("u8")))], Ty::Unit, io()),
            "fs.exists" => (vec![Ty::Str], Ty::Bool, Errs::No),
            "io.read_line" => (vec![], Ty::Opt(Box::new(Ty::Str)), Errs::No),
            "env.args" => (vec![], Ty::List(Box::new(Ty::Str)), Errs::No),
            "log.info" | "log.error" => (vec![Ty::Str], Ty::Unit, Errs::No),
            "task.cancelled" => (vec![], Ty::Bool, Errs::No),
            "env.get" => (vec![Ty::Str], Ty::Opt(Box::new(Ty::Str)), Errs::No),
            "sys.now_ms" => (vec![], Ty::Int("i64"), Errs::No),
            "sys.sleep_ms" => (vec![Ty::Int("i64")], Ty::Unit, Errs::No),
            "sys.mono_ns" => (vec![], Ty::Int("i64"), Errs::No),
            "sys.local_offset_s" => (vec![Ty::Int("i64")], Ty::Int("i64"), Errs::No),
            "sys.ev_create" | "sys.pipe_pair" => (vec![], if full == "sys.pipe_pair" { Ty::List(Box::new(Ty::Int("i64"))) } else { Ty::Int("i64") }, Errs::No),
            "sys.ev_add" => (vec![Ty::Int("i64"), Ty::Int("i64"), Ty::Int("i64"), Ty::Int("i64")], Ty::Int("i64"), Errs::No),
            "sys.ev_del" => (vec![Ty::Int("i64"), Ty::Int("i64")], Ty::Int("i64"), Errs::No),
            "sys.ev_wait" => (vec![Ty::Int("i64"), Ty::Int("i64")], Ty::List(Box::new(Ty::Int("i64"))), Errs::No),
            "sys.ev_close" => (vec![Ty::Int("i64")], Ty::Unit, Errs::No),
            "sys.fd_write_u8" => (vec![Ty::Int("i64"), Ty::Int("u8")], Ty::Int("i64"), Errs::No),
            "sys.fd_read_u8" => (vec![Ty::Int("i64")], Ty::Int("i64"), Errs::No),
            "sys.simd_isa" => (vec![], Ty::Str, Errs::No),
            "sys.simd_dot_f64" => (vec![Ty::List(Box::new(Ty::F64)), Ty::List(Box::new(Ty::F64))], Ty::F64, Errs::No),
            "sys.simd_add_f64" | "sys.simd_mul_f64" => (vec![Ty::List(Box::new(Ty::F64)), Ty::List(Box::new(Ty::F64))], Ty::List(Box::new(Ty::F64)), Errs::No),
            "sys.simd_axpy_f64" => (vec![Ty::F64, Ty::List(Box::new(Ty::F64)), Ty::List(Box::new(Ty::F64))], Ty::List(Box::new(Ty::F64)), Errs::No),
            "sys.simd_xor_bytes" => (vec![Ty::List(Box::new(Ty::Int("u8"))), Ty::List(Box::new(Ty::Int("u8")))], Ty::List(Box::new(Ty::Int("u8"))), Errs::No),
            "sys.exit" => (vec![Ty::Int("i32")], Ty::Never, Errs::No),
            "sys.run" => (vec![Ty::List(Box::new(Ty::Str)), Ty::Str], Ty::List(Box::new(Ty::Str)), io()),
            "sys.accept" => (vec![Ty::Int("i64")], Ty::List(Box::new(Ty::Str)), io()),
            "sys.reply" => (vec![Ty::Int("i64"), Ty::Str, Ty::Str], Ty::Unit, Errs::No),
            "sys.upgrade" => (vec![Ty::Int("i64"), Ty::Str], Ty::Int("i64"), io()),
            "sys.url_decode" => (vec![Ty::Str, Ty::Bool], Ty::Str, Errs::No),
            "sys.db_open" => (vec![Ty::Str], Ty::Int("i64"), io()),
            "sys.db_run" => (vec![Ty::Int("i64"), Ty::Str, Ty::Str, Ty::List(Box::new(Ty::Str))], Ty::List(Box::new(Ty::Str)), io()),
            "sys.db_close" => (vec![Ty::Int("i64")], Ty::Unit, Errs::No),
            "sys.gpu_name" => (vec![], Ty::Str, io()),
            "sys.gpu_run" => (vec![Ty::Str, Ty::Str, Ty::List(Box::new(Ty::F32)), Ty::List(Box::new(Ty::Int("i64"))), Ty::Int("i64")], Ty::List(Box::new(Ty::F32)), io()),
            "sys.metal_available" => (vec![], Ty::Bool, Errs::No),
            "sys.metal_device_name" => (vec![], Ty::Str, Errs::No),
            "sys.metal_matmul" => (vec![Ty::List(Box::new(Ty::F64)), Ty::List(Box::new(Ty::F64)), Ty::Int("i64"), Ty::Int("i64"), Ty::Int("i64")], Ty::List(Box::new(Ty::F64)), Errs::No),
            "sys.secure" => (vec![Ty::Int("i64"), Ty::Str], Ty::Unit, io()),
            "sys.connect" => (vec![Ty::Str, Ty::Int("i64"), Ty::Int("i64")], Ty::Int("i64"), io()),
            "sys.serve" | "sys.udp" => (vec![Ty::Str, Ty::Int("i64")], Ty::Int("i64"), io()),
            "sys.local_port" => (vec![Ty::Int("i64")], Ty::Int("i64"), Errs::No),
            "sys.connection" => (vec![Ty::Int("i64")], Ty::Int("i64"), io()),
            "sys.send" => (vec![Ty::Int("i64"), Ty::Str], Ty::Unit, io()),
            "sys.send_bytes" => (vec![Ty::Int("i64"), Ty::List(Box::new(Ty::Int("u8")))], Ty::Unit, io()),
            "sys.receive" => (vec![Ty::Int("i64"), Ty::Bool], Ty::List(Box::new(Ty::Str)), io()),
            "sys.recv_bytes" => (vec![Ty::Int("i64"), Ty::Int("i64")], Ty::List(Box::new(Ty::Int("u8"))), io()),
            "sys.close" => (vec![Ty::Int("i64")], Ty::Unit, Errs::No),
            "sys.resolve" => (vec![Ty::Str], Ty::List(Box::new(Ty::Str)), io()),
            "sys.send_to" => (vec![Ty::Int("i64"), Ty::Str, Ty::Int("i64"), Ty::Str], Ty::Unit, io()),
            "sys.from" => (vec![Ty::Int("i64"), Ty::Int("i64")], Ty::List(Box::new(Ty::Str)), io()),
            "sys.quote" => (vec![Ty::Str], Ty::Str, Errs::No),
            "sys.from_code" => (vec![Ty::Int("i64")], Ty::Str, Errs::No),
            "sys.bytes_to_str" => (vec![Ty::List(Box::new(Ty::Int("u8")))], Ty::Str, self.std_err("ParseError")),
            "sys.random" => (vec![], Ty::Str, io()),
            "sys.platform" => (vec![], Ty::Str, Errs::No),
            "math.abs" | "math.min" | "math.max" => return self.same_number(e, &full, args),
            "math.pow" | "math.atan2" | "math.hypot" => (vec![Ty::F64, Ty::F64], Ty::F64, Errs::No),
            "math.pi" | "math.e" => (vec![], Ty::F64, Errs::No),
            "math.is_nan" | "math.is_finite" => (vec![Ty::F64], Ty::Bool, Errs::No),
            _ if md.1.contains(&m.name.as_str()) => (vec![Ty::F64], Ty::F64, Errs::No),
            _ => {
                let names: Vec<String> = md.1.iter().map(|s| s.to_string()).collect();
                self.no_member(q, m, &names, args);
                return Ty::Bad;
            }
        };
        let req = builtin_cap(&full);
        if self.in_const_fn && q != "math" {
            self.err(Diag::new("E0127", e.span, msg!("`{full}` cannot be called inside `const fn`", "`const fn` के अंदर `{full}` को कॉल नहीं कर सकते")));
        }
        if !req.is_empty() && self.current != usize::MAX {
            let cur = self.cap_uses.entry(self.current).or_default();
            *cur = cur.union(req);
            self.cap_builtin_sites.entry(self.current).or_default().push((e.span, req, full.clone()));
        }
        self.builtin(e, &full, &ps, ret, errs, args)
    }
    fn method(&self, t: &Ty, n: &str) -> Option<(Vec<Ty>, Ty, bool)> {
        let int = Ty::Int("i64");
        let opt = |t: &Ty| Ty::Opt(Box::new(t.clone()));
        if n == "clone" && !matches!(t, Ty::Bad | Ty::Unit | Ty::Never | Ty::Arena(_)) {
            return Some((vec![], t.clone(), false));
        }
        Some(match (t, n) {
            (Ty::Arena(_), "len") => (vec![], int, false),
            (Ty::Mutex(t), "get") => (vec![], (**t).clone(), false),
            (Ty::Mutex(t), "set") => (vec![(**t).clone()], Ty::Unit, false),
            (Ty::Shared(t), "get") => (vec![], (**t).clone(), false),
            (Ty::Shared(t), "set") => (vec![(**t).clone()], Ty::Unit, false),
            (Ty::Shared(t), "weak") => (vec![], Ty::Weak(t.clone()), false),
            (Ty::Weak(t), "upgrade") => (vec![], Ty::Opt(Box::new(Ty::Shared(t.clone()))), false),
            (Ty::Channel(t), "send") => (vec![(**t).clone()], Ty::Unit, false),
            (Ty::Channel(t), "recv") => (vec![], opt(t), false),
            (Ty::Channel(_), "close") => (vec![], Ty::Unit, false),
            (Ty::Channel(_), "len") => (vec![], int, false),
            (Ty::Atomic, "load") => (vec![], int, false),
            (Ty::Atomic, "store") => (vec![int], Ty::Unit, false),
            (Ty::Atomic, "add") => (vec![int.clone()], int, false),
            (Ty::Atomic, "swap_if") => (vec![int.clone(), int], Ty::Bool, false),
            (Ty::Task(t, _), "wait") => (vec![], (**t).clone(), false),
            (Ty::Map(..), "len") => (vec![], int, false),
            (Ty::Map(..), "is_empty") => (vec![], Ty::Bool, false),
            (Ty::Map(k, _), "has") => (vec![(**k).clone()], Ty::Bool, false),
            (Ty::Map(k, v), "get") => (vec![(**k).clone()], opt(v), false),
            (Ty::Map(k, v), "set") => (vec![(**k).clone(), (**v).clone()], Ty::Unit, true),
            (Ty::Map(k, v), "remove") => (vec![(**k).clone()], opt(v), true),
            (Ty::Map(k, _), "keys") => (vec![], Ty::List(k.clone()), false),
            (Ty::Map(_, v), "values") => (vec![], Ty::List(v.clone()), false),
            (Ty::Map(..), "clear") => (vec![], Ty::Unit, true),
            (Ty::Str, "find") => (vec![Ty::Str], Ty::Opt(Box::new(int)), false),
            (Ty::Str, "slice") => (vec![int.clone(), int], Ty::Str, false),
            (Ty::Str, "byte_at") => (vec![int], Ty::Int("u8"), false),
            (Ty::Int(_), "to_f64") => (vec![], Ty::F64, false),
            (Ty::F32 | Ty::F64, "fixed") => (vec![int], Ty::Str, false),
            (Ty::Str | Ty::List(_) | Ty::Array(..), "len") => (vec![], int, false),
            (Ty::Str | Ty::List(_), "is_empty") => (vec![], Ty::Bool, false),
            (Ty::Str, "byte_len") => (vec![], int, false),
            (Ty::Str, "trim" | "upper" | "lower") => (vec![], Ty::Str, false),
            (Ty::Str, "contains" | "starts_with" | "ends_with") => (vec![Ty::Str], Ty::Bool, false),
            (Ty::Str, "split") => (vec![Ty::Str], Ty::List(Box::new(Ty::Str)), false),
            (Ty::Str, "lines" | "chars") => (vec![], Ty::List(Box::new(Ty::Str)), false),
            (Ty::Str, "replace") => (vec![Ty::Str, Ty::Str], Ty::Str, false),
            (Ty::Str, "repeat") => (vec![int], Ty::Str, false),
            (Ty::List(e), "push") => (vec![(**e).clone()], Ty::Unit, true),
            (Ty::List(e), "pop") => (vec![], opt(e), true),
            (Ty::List(e), "get") => (vec![int], opt(e), false),
            (Ty::List(e), "insert") => (vec![int, (**e).clone()], Ty::Unit, true),
            (Ty::List(e), "remove") => (vec![int], (**e).clone(), true),
            (Ty::List(_), "clear" | "reverse") => (vec![], Ty::Unit, true),
            (Ty::List(e), "sort") if self.ordered(e) => (vec![], Ty::Unit, true),
            (Ty::List(e), "contains") => (vec![(**e).clone()], Ty::Bool, false),
            (Ty::List(e), "join") if **e == Ty::Str => (vec![Ty::Str], Ty::Str, false),
            _ => return None,
        })
    }
    fn user_call(&mut self, e: &Expr, k: usize, recv: Option<&Expr>, args: &[Arg], hint: Option<&Ty>) -> Ty {
        if self.current != usize::MAX {
            self.cap_calls.entry(self.current).or_default().push((k, e.span));
        }
        let mut s = self.x.sigs[k].clone();
        self.x.callee.insert(e.id, Callee::Fn(k, recv.is_some()));
        if self.in_const_fn && !s.is_const {
            let n = &s.name;
            self.err(Diag::new("E0127", e.span, msg!("`const fn` can only call other `const fn` functions, not `{n}`", "`const fn` सिर्फ़ दूसरे `const fn` को ही कॉल कर सकता है, `{n}` को नहीं")));
        }
        if s.c && self.raw == 0 {
            let n = &s.name;
            self.err(Diag::new("E0134", e.span, msg!("`{n}` is a C function, so call it inside `unsafe {{ }}`", "`{n}` C का फ़ंक्शन है, इसलिए इसे `unsafe {{ }}` के अंदर बुलाएँ"))
                .help(msg!("Pranish cannot check what C code does", "Pranish यह जाँच नहीं सकता कि C का कोड क्या करता है")));
        }
        if s.errs != Errs::No {
            self.x.errs.insert(e.id, s.errs.clone());
        }
        let skip = usize::from(recv.is_some());
        if let Some(r) = recv {
            if s.params[0].0 == Mode::Mut {
                self.need_mut(r, "E0105");
            }
        }
        if !self.count(e.span, s.params.len() - skip, args.len()) {
            for a in args {
                self.expr(&a.expr, None);
            }
            return if s.generics.is_empty() { s.ret } else { Ty::Bad };
        }
        if s.generics.is_empty() {
            for (a, p) in args.iter().zip(&s.params[skip..]) {
                self.want(&a.expr, &p.2);
            }
            if s.proto {
                self.uses.entry(self.current).or_default().push((e.id, k, vec![]));
            }
        } else {
            let mut map = HashMap::new();
            if let Some(t) = recv.and_then(|r| self.x.types.get(&r.id).cloned()) {
                self.unify(&s.params[0].2, &t, &s.generics, &mut map);
            }
            let want: Vec<Ty> = s.params[skip..].iter().map(|p| p.2.clone()).collect();
            let got: Vec<&Expr> = args.iter().map(|a| &a.expr).collect();
            self.solve(&s.generics, &want, &got, &s.ret, hint, &mut map);
            let Some(targs) = self.chosen(&s.generics, &map, e.span) else { return Ty::Bad };
            self.uses.entry(self.current).or_default().push((e.id, k, targs));
            for p in &mut s.params {
                p.2 = self.x.subst(&p.2, &map);
            }
            s.ret = self.x.subst(&s.ret, &map);
        }
        for (a, (mode, pn, t)) in args.iter().zip(&s.params[skip..]) {
            let place = self.x.root(&a.expr).is_some();
            let need = match mode {
                Mode::Mut => true,
                Mode::Take => place && !self.x.copy(t),
                Mode::Read => false,
            };
            let w = match mode {
                Mode::Mut => "mut",
                _ => "take",
            };
            let at = Span::new(a.expr.span.lo, a.expr.span.lo);
            if need && a.mode != *mode {
                let d = if *mode == Mode::Mut {
                    Diag::new("E0304", a.expr.span, msg!("`{pn}` will be changed by this call, so write `mut` here", "यह कॉल `{pn}` को बदलेगी, इसलिए यहाँ `mut` लिखें"))
                } else {
                    Diag::new("E0304", a.expr.span, msg!("this call takes ownership of `{pn}`, so write `take` here", "यह कॉल `{pn}` की ओनरशिप ले लेगी, इसलिए यहाँ `take` लिखें"))
                };
                self.err(d.help(msg!("write `{w} ...`, or pass a copy with `.clone()`", "`{w} ...` लिखें, या `.clone()` से कॉपी भेजें")).fix(at, format!("{w} ")));
            } else if a.mode != Mode::Read && a.mode != *mode {
                self.read_only(a);
            }
            if *mode == Mode::Mut {
                self.need_mut(&a.expr, "E0105");
            }
        }
        if s.is_const && self.in_comptime == 0 && !self.in_const_fn && s.generics.is_empty() && s.owner.is_none() {
            if let Ok(val) = self.eval_expr(e, &mut vec![], &mut 0) {
                if val != ConstVal::Unit {
                    self.x.folded.insert(e.id, val);
                }
            }
        }
        s.ret
    }
    fn const_int(&self, e: &Expr) -> Option<i128> {
        if let Some(ConstVal::Int(v)) = self.x.folded.get(&e.id) {
            return Some(*v);
        }
        match &e.kind {
            EK::Int(n) => Some(*n as i128),
            EK::Neg(x) => self.const_int(x).and_then(|v| v.checked_neg()),
            EK::Name(_) => match self.x.names.get(&e.id) {
                Some(Res::Const(c)) => self.const_ints.get(c).copied(),
                _ => None,
            },
            EK::Bin(op, a, b) => {
                let (x, y) = (self.const_int(a)?, self.const_int(b)?);
                match *op {
                    "+" => x.checked_add(y),
                    "-" => x.checked_sub(y),
                    "*" => x.checked_mul(y),
                    "/" if y != 0 => x.checked_div(y),
                    "%" if y != 0 => x.checked_rem(y),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    fn const_index(&mut self, i: &Expr, n: usize) {
        if !matches!(self.x.types.get(&i.id), Some(Ty::Int(_))) {
            return;
        }
        if let Some(idx) = self.const_int(i) {
            if idx < 0 || idx >= n as i128 {
                self.err(Diag::new("E0158", i.span, msg!("index `{idx}` is outside `0..{n}` for this fixed array", "इंडेक्स `{idx}` इस फिक्स्ड ऐरे की सीमा `0..{n}` से बाहर है"))
                    .help(msg!("valid indices are `0` to `{}`", "सही इंडेक्स `0` से `{}` तक हैं", n - 1)));
            }
        }
    }
    fn comptime_expr(&mut self, e: &Expr, body: &ArmBody, hint: Option<&Ty>) -> Ty {
        self.in_comptime += 1;
        let prev_ret = std::mem::replace(&mut self.ret, hint.cloned().unwrap_or(Ty::Bad));
        let prev_errs = std::mem::replace(&mut self.errs, Errs::No);
        let prev_loops = std::mem::take(&mut self.loops);
        let ty = match body {
            ArmBody::Expr(inner) => self.expr(inner, hint),
            ArmBody::Block(b) => {
                self.scopes.push(HashMap::new());
                let len = b.stmts.len();
                let mut res_ty = Ty::Unit;
                for (idx, st) in b.stmts.iter().enumerate() {
                    if idx + 1 == len {
                        match &st.kind {
                            SK::Expr(last_e) => res_ty = self.expr(last_e, hint),
                            SK::Return(Some(last_e)) => res_ty = self.expr(last_e, hint),
                            _ => {
                                self.stmt(st);
                            }
                        }
                    } else {
                        self.stmt(st);
                    }
                }
                self.scopes.pop();
                res_ty
            }
        };
        (self.ret, self.errs, self.loops) = (prev_ret, prev_errs, prev_loops);
        self.in_comptime -= 1;
        if ty == Ty::Bad {
            return Ty::Bad;
        }
        let mut steps = 0usize;
        match self.eval_arm_body(body, &mut vec![], &mut steps) {
            Ok(val) | Err(ComptimeFail::Returned(val)) => {
                if val != ConstVal::Unit {
                    self.x.folded.insert(e.id, val);
                }
            }
            Err(ComptimeFail::StepLimit) => {
                self.err(Diag::new("E0127", e.span, msg!("compile-time evaluation exceeded 10000 steps", "संकलन-समय मूल्यांकन 10000 चरणों से अधिक हो गया")));
            }
            Err(ComptimeFail::DivZero(sp)) => {
                self.err(Diag::new("E0127", sp, msg!("division by zero during compile-time evaluation", "संकलन-समय मूल्यांकन के दौरान शून्य से भाग")));
            }
            Err(ComptimeFail::Overflow(sp)) => {
                self.err(Diag::new("E0127", sp, msg!("arithmetic overflow during compile-time evaluation", "संकलन-समय मूल्यांकन के दौरान अंकगणितीय ओवरफ़्लो")));
            }
            Err(ComptimeFail::NotConst(sp)) => {
                self.err(Diag::new("E0127", sp, msg!("expression in `comptime` cannot be evaluated at compile time", "`comptime` के अंदर का एक्सप्रेशन संकलन-समय पर हल नहीं हो सकता")));
            }
            Err(ComptimeFail::Break | ComptimeFail::Continue) => {
                self.err(Diag::new("E0112", e.span, msg!("this only works inside a loop", "यह सिर्फ़ लूप के अंदर चलता है")));
            }
        }
        ty
    }
    fn step_ct(steps: &mut usize) -> Result<(), ComptimeFail> {
        if *steps >= MAX_COMPTIME_STEPS {
            return Err(ComptimeFail::StepLimit);
        }
        *steps += 1;
        Ok(())
    }
    fn ct_int_check(v: i128, ty: Option<&Ty>, sp: Span) -> Result<i128, ComptimeFail> {
        let k = match ty {
            Some(Ty::Int(k)) => *k,
            _ => "i64",
        };
        let (lo, hi) = int_range(k);
        if v < lo || v > hi {
            return Err(ComptimeFail::Overflow(sp));
        }
        Ok(v)
    }
    fn ct_int_wrap(v: i128, ty: Option<&Ty>) -> i128 {
        let k = match ty {
            Some(Ty::Int(k)) => *k,
            _ => "i64",
        };
        let (b, signed) = int_bits(k);
        let mask = if b == 64 { u64::MAX } else { (1u64 << b) - 1 };
        let raw = (v as u64) & mask;
        if signed && b < 64 && (raw & (1u64 << (b - 1))) != 0 {
            (raw | !mask) as i64 as i128
        } else if signed && b == 64 {
            raw as i64 as i128
        } else {
            raw as i128
        }
    }
    fn ct_show(v: &ConstVal) -> String {
        match v {
            ConstVal::Int(n) => n.to_string(),
            ConstVal::Float(f) => format!("{f}"),
            ConstVal::Bool(b) => if *b { "true".into() } else { "false".into() },
            ConstVal::Str(s) => s.clone(),
            ConstVal::Unit => String::new(),
        }
    }
    fn eval_const_by_idx(&mut self, c: usize, steps: &mut usize) -> Result<ConstVal, ComptimeFail> {
        if let Some(v) = self.const_vals.get(&c) {
            return Ok(v.clone());
        }
        let Some(&(u, idx)) = self.const_item_locs.get(&c) else {
            return Err(ComptimeFail::NotConst(Span::default()));
        };
        let Item::Const(_, _, expr, _) = &self.units[u].items[idx] else {
            return Err(ComptimeFail::NotConst(Span::default()));
        };
        if !self.eval_const_stack.insert(c) {
            return Err(ComptimeFail::NotConst(expr.span));
        }
        let prev_cur = std::mem::replace(&mut self.cur, u);
        let res = self.eval_expr(expr, &mut vec![], steps);
        self.cur = prev_cur;
        self.eval_const_stack.remove(&c);
        if let Ok(ref v) = res {
            self.const_vals.insert(c, v.clone());
            if let ConstVal::Int(n) = v {
                self.const_ints.insert(c, *n);
            }
        }
        res
    }
    fn eval_arm_body(&mut self, body: &ArmBody, env: &mut Vec<HashMap<String, ConstVal>>, steps: &mut usize) -> Result<ConstVal, ComptimeFail> {
        match body {
            ArmBody::Expr(e) => self.eval_expr(e, env, steps),
            ArmBody::Block(b) => self.eval_block(b, env, steps, true),
        }
    }
    fn eval_block(&mut self, b: &Block, env: &mut Vec<HashMap<String, ConstVal>>, steps: &mut usize, tail: bool) -> Result<ConstVal, ComptimeFail> {
        env.push(HashMap::new());
        let len = b.stmts.len();
        let mut out = ConstVal::Unit;
        for (i, st) in b.stmts.iter().enumerate() {
            let is_last = tail && i + 1 == len;
            match self.eval_stmt(st, env, steps, is_last) {
                Ok(v) => {
                    if is_last {
                        out = v;
                    }
                }
                Err(e) => {
                    env.pop();
                    return Err(e);
                }
            }
        }
        env.pop();
        Ok(out)
    }
    fn eval_stmt(&mut self, s: &Stmt, env: &mut Vec<HashMap<String, ConstVal>>, steps: &mut usize, tail: bool) -> Result<ConstVal, ComptimeFail> {
        Self::step_ct(steps)?;
        match &s.kind {
            SK::Let { target: Target::One(id), value, handler: None, .. } => {
                let v = self.eval_expr(value, env, steps)?;
                env.last_mut().unwrap().insert(id.name.clone(), v);
                Ok(ConstVal::Unit)
            }
            SK::Assign(l, op, r) => {
                let EK::Name(name) = &l.kind else {
                    return Err(ComptimeFail::NotConst(l.span));
                };
                let rv = self.eval_expr(r, env, steps)?;
                let Some(cur) = env.iter().rev().find_map(|m| m.get(name)).cloned() else {
                    return Err(ComptimeFail::NotConst(l.span));
                };
                let ty = self.x.types.get(&l.id).cloned();
                let next = match op {
                    None => rv,
                    Some(op) => match (cur, rv) {
                        (ConstVal::Int(a), ConstVal::Int(b)) => {
                            let res = match *op {
                                "+" => a.checked_add(b).ok_or(ComptimeFail::Overflow(s.span))?,
                                "-" => a.checked_sub(b).ok_or(ComptimeFail::Overflow(s.span))?,
                                "*" => a.checked_mul(b).ok_or(ComptimeFail::Overflow(s.span))?,
                                "/" => {
                                    if b == 0 {
                                        return Err(ComptimeFail::DivZero(s.span));
                                    }
                                    a.checked_div(b).ok_or(ComptimeFail::Overflow(s.span))?
                                }
                                _ => return Err(ComptimeFail::NotConst(s.span)),
                            };
                            ConstVal::Int(Self::ct_int_check(res, ty.as_ref(), s.span)?)
                        }
                        (ConstVal::Float(a), ConstVal::Float(b)) => ConstVal::Float(match *op {
                            "+" => a + b,
                            "-" => a - b,
                            "*" => a * b,
                            "/" => a / b,
                            _ => return Err(ComptimeFail::NotConst(s.span)),
                        }),
                        _ => return Err(ComptimeFail::NotConst(s.span)),
                    },
                };
                for m in env.iter_mut().rev() {
                    if let Some(slot) = m.get_mut(name) {
                        *slot = next;
                        break;
                    }
                }
                Ok(ConstVal::Unit)
            }
            SK::Expr(e) => {
                let v = self.eval_expr(e, env, steps)?;
                Ok(if tail { v } else { ConstVal::Unit })
            }
            SK::Return(Some(e)) => {
                let v = self.eval_expr(e, env, steps)?;
                Err(ComptimeFail::Returned(v))
            }
            SK::Return(None) => Err(ComptimeFail::Returned(ConstVal::Unit)),
            SK::Break => Err(ComptimeFail::Break),
            SK::Continue => Err(ComptimeFail::Continue),
            SK::If(cond, then_b, else_s) => {
                let ConstVal::Bool(c) = self.eval_expr(cond, env, steps)? else {
                    return Err(ComptimeFail::NotConst(cond.span));
                };
                if c {
                    self.eval_block(then_b, env, steps, false)
                } else if let Some(es) = else_s {
                    self.eval_stmt(es, env, steps, false)
                } else {
                    Ok(ConstVal::Unit)
                }
            }
            SK::Block(b) => self.eval_block(b, env, steps, false),
            SK::While(cond, body) => {
                loop {
                    Self::step_ct(steps)?;
                    let ConstVal::Bool(c) = self.eval_expr(cond, env, steps)? else {
                        return Err(ComptimeFail::NotConst(cond.span));
                    };
                    if !c {
                        break;
                    }
                    match self.eval_block(body, env, steps, false) {
                        Ok(_) => {}
                        Err(ComptimeFail::Continue) => continue,
                        Err(ComptimeFail::Break) => break,
                        Err(e) => return Err(e),
                    }
                }
                Ok(ConstVal::Unit)
            }
            SK::For(var, None, range_expr, body) => {
                let EK::Range(a, z) = &range_expr.kind else {
                    return Err(ComptimeFail::NotConst(range_expr.span));
                };
                let (ConstVal::Int(lo), ConstVal::Int(hi)) = (self.eval_expr(a, env, steps)?, self.eval_expr(z, env, steps)?) else {
                    return Err(ComptimeFail::NotConst(range_expr.span));
                };
                let mut cur = lo;
                while cur < hi {
                    Self::step_ct(steps)?;
                    env.push([(var.name.clone(), ConstVal::Int(cur))].into());
                    let res = self.eval_block(body, env, steps, false);
                    env.pop();
                    match res {
                        Ok(_) => {}
                        Err(ComptimeFail::Continue) => {}
                        Err(ComptimeFail::Break) => break,
                        Err(e) => return Err(e),
                    }
                    cur += 1;
                }
                Ok(ConstVal::Unit)
            }
            _ => Err(ComptimeFail::NotConst(s.span)),
        }
    }
    fn eval_expr(&mut self, e: &Expr, env: &mut Vec<HashMap<String, ConstVal>>, steps: &mut usize) -> Result<ConstVal, ComptimeFail> {
        Self::step_ct(steps)?;
        if let Some(cv) = self.x.folded.get(&e.id) {
            return Ok(cv.clone());
        }
        let ty = self.x.types.get(&e.id).cloned();
        match &e.kind {
            EK::Int(n) => Ok(ConstVal::Int(*n as i128)),
            EK::Float(f) => Ok(ConstVal::Float(*f)),
            EK::Bool(b) => Ok(ConstVal::Bool(*b)),
            EK::Str(ps) => {
                let mut out = String::new();
                for p in ps {
                    match p {
                        Part::Text(s) => out.push_str(s),
                        Part::Expr(x) => {
                            let v = self.eval_expr(x, env, steps)?;
                            out.push_str(&Self::ct_show(&v));
                        }
                    }
                }
                Ok(ConstVal::Str(out))
            }
            EK::Name(n) => {
                if let Some(v) = env.iter().rev().find_map(|m| m.get(n)).cloned() {
                    return Ok(v);
                }
                if let Some(Res::Const(c)) = self.x.names.get(&e.id).copied() {
                    return self.eval_const_by_idx(c, steps);
                }
                Err(ComptimeFail::NotConst(e.span))
            }
            EK::Field(..) => {
                if let Some(Res::Const(c)) = self.x.names.get(&e.id).copied() {
                    return self.eval_const_by_idx(c, steps);
                }
                Err(ComptimeFail::NotConst(e.span))
            }
            EK::Comptime(body) => self.eval_arm_body(body, env, steps),
            EK::Neg(x) => {
                if let EK::Int(n) = x.kind {
                    return Ok(ConstVal::Int(Self::ct_int_check(-(n as i128), ty.as_ref(), e.span)?));
                }
                match self.eval_expr(x, env, steps)? {
                    ConstVal::Int(v) => {
                        let neg = v.checked_neg().ok_or(ComptimeFail::Overflow(e.span))?;
                        Ok(ConstVal::Int(Self::ct_int_check(neg, ty.as_ref(), e.span)?))
                    }
                    ConstVal::Float(f) => Ok(ConstVal::Float(-f)),
                    _ => Err(ComptimeFail::NotConst(e.span)),
                }
            }
            EK::BitNot(x) => match self.eval_expr(x, env, steps)? {
                ConstVal::Int(v) => Ok(ConstVal::Int(Self::ct_int_wrap(!v, ty.as_ref()))),
                _ => Err(ComptimeFail::NotConst(e.span)),
            },
            EK::Not(x) => match self.eval_expr(x, env, steps)? {
                ConstVal::Bool(b) => Ok(ConstVal::Bool(!b)),
                _ => Err(ComptimeFail::NotConst(e.span)),
            },
            EK::And(a, b) => match self.eval_expr(a, env, steps)? {
                ConstVal::Bool(false) => Ok(ConstVal::Bool(false)),
                ConstVal::Bool(true) => self.eval_expr(b, env, steps),
                _ => Err(ComptimeFail::NotConst(e.span)),
            },
            EK::Or(a, b) => match self.eval_expr(a, env, steps)? {
                ConstVal::Bool(true) => Ok(ConstVal::Bool(true)),
                ConstVal::Bool(false) => self.eval_expr(b, env, steps),
                _ => Err(ComptimeFail::NotConst(e.span)),
            },
            EK::Cast(x, _) => {
                let v = self.eval_expr(x, env, steps)?;
                match (v, ty.as_ref()) {
                    (ConstVal::Int(n), Some(Ty::Int(_))) => Ok(ConstVal::Int(Self::ct_int_wrap(n, ty.as_ref()))),
                    (ConstVal::Int(n), Some(Ty::F32 | Ty::F64)) => Ok(ConstVal::Float(n as f64)),
                    (ConstVal::Float(f), Some(Ty::Int(_))) => Ok(ConstVal::Int(Self::ct_int_wrap(f as i128, ty.as_ref()))),
                    (ConstVal::Float(f), Some(Ty::F32 | Ty::F64)) => Ok(ConstVal::Float(f)),
                    (ConstVal::Bool(b), Some(Ty::Int(_))) => Ok(ConstVal::Int(i128::from(b))),
                    _ => Err(ComptimeFail::NotConst(e.span)),
                }
            }
            EK::Bin(op, a, b) => {
                let va = self.eval_expr(a, env, steps)?;
                let vb = self.eval_expr(b, env, steps)?;
                match (va, vb) {
                    (ConstVal::Int(x), ConstVal::Int(y)) => match *op {
                        "+" => Ok(ConstVal::Int(Self::ct_int_check(x.checked_add(y).ok_or(ComptimeFail::Overflow(e.span))?, ty.as_ref(), e.span)?)),
                        "-" => Ok(ConstVal::Int(Self::ct_int_check(x.checked_sub(y).ok_or(ComptimeFail::Overflow(e.span))?, ty.as_ref(), e.span)?)),
                        "*" => Ok(ConstVal::Int(Self::ct_int_check(x.checked_mul(y).ok_or(ComptimeFail::Overflow(e.span))?, ty.as_ref(), e.span)?)),
                        "/" => {
                            if y == 0 {
                                return Err(ComptimeFail::DivZero(e.span));
                            }
                            Ok(ConstVal::Int(Self::ct_int_check(x.checked_div(y).ok_or(ComptimeFail::Overflow(e.span))?, ty.as_ref(), e.span)?))
                        }
                        "%" => {
                            if y == 0 {
                                return Err(ComptimeFail::DivZero(e.span));
                            }
                            Ok(ConstVal::Int(Self::ct_int_check(x.checked_rem(y).ok_or(ComptimeFail::Overflow(e.span))?, ty.as_ref(), e.span)?))
                        }
                        "+%" => Ok(ConstVal::Int(Self::ct_int_wrap(x.wrapping_add(y), ty.as_ref()))),
                        "-%" => Ok(ConstVal::Int(Self::ct_int_wrap(x.wrapping_sub(y), ty.as_ref()))),
                        "*%" => Ok(ConstVal::Int(Self::ct_int_wrap(x.wrapping_mul(y), ty.as_ref()))),
                        "+|" | "-|" => {
                            let k = match ty.as_ref() {
                                Some(Ty::Int(k)) => *k,
                                _ => "i64",
                            };
                            let (lo, hi) = int_range(k);
                            let res = if *op == "+|" { x + y } else { x - y };
                            Ok(ConstVal::Int(res.clamp(lo, hi)))
                        }
                        "&" => Ok(ConstVal::Int(Self::ct_int_wrap(x & y, ty.as_ref()))),
                        "|" => Ok(ConstVal::Int(Self::ct_int_wrap(x | y, ty.as_ref()))),
                        "^" => Ok(ConstVal::Int(Self::ct_int_wrap(x ^ y, ty.as_ref()))),
                        "<<" | ">>" => {
                            let k = match ty.as_ref() {
                                Some(Ty::Int(k)) => *k,
                                _ => "i64",
                            };
                            let (bits, _) = int_bits(k);
                            if y < 0 || y >= bits as i128 {
                                return Err(ComptimeFail::Overflow(e.span));
                            }
                            let res = if *op == "<<" { x << (y as u32) } else { x >> (y as u32) };
                            Ok(ConstVal::Int(Self::ct_int_wrap(res, ty.as_ref())))
                        }
                        "==" => Ok(ConstVal::Bool(x == y)),
                        "!=" => Ok(ConstVal::Bool(x != y)),
                        "<" => Ok(ConstVal::Bool(x < y)),
                        "<=" => Ok(ConstVal::Bool(x <= y)),
                        ">" => Ok(ConstVal::Bool(x > y)),
                        ">=" => Ok(ConstVal::Bool(x >= y)),
                        _ => Err(ComptimeFail::NotConst(e.span)),
                    },
                    (ConstVal::Float(x), ConstVal::Float(y)) => match *op {
                        "+" => Ok(ConstVal::Float(x + y)),
                        "-" => Ok(ConstVal::Float(x - y)),
                        "*" => Ok(ConstVal::Float(x * y)),
                        "/" => Ok(ConstVal::Float(x / y)),
                        "==" => Ok(ConstVal::Bool(x == y)),
                        "!=" => Ok(ConstVal::Bool(x != y)),
                        "<" => Ok(ConstVal::Bool(x < y)),
                        "<=" => Ok(ConstVal::Bool(x <= y)),
                        ">" => Ok(ConstVal::Bool(x > y)),
                        ">=" => Ok(ConstVal::Bool(x >= y)),
                        _ => Err(ComptimeFail::NotConst(e.span)),
                    },
                    (ConstVal::Bool(x), ConstVal::Bool(y)) => match *op {
                        "==" => Ok(ConstVal::Bool(x == y)),
                        "!=" => Ok(ConstVal::Bool(x != y)),
                        _ => Err(ComptimeFail::NotConst(e.span)),
                    },
                    (ConstVal::Str(x), ConstVal::Str(y)) => match *op {
                        "==" => Ok(ConstVal::Bool(x == y)),
                        "!=" => Ok(ConstVal::Bool(x != y)),
                        "<" => Ok(ConstVal::Bool(x < y)),
                        "<=" => Ok(ConstVal::Bool(x <= y)),
                        ">" => Ok(ConstVal::Bool(x > y)),
                        ">=" => Ok(ConstVal::Bool(x >= y)),
                        _ => Err(ComptimeFail::NotConst(e.span)),
                    },
                    _ => Err(ComptimeFail::NotConst(e.span)),
                }
            }
            EK::Match(scrut, arms) => {
                let sv = self.eval_expr(scrut, env, steps)?;
                for arm in arms {
                    for pat in &arm.pats {
                        let mut binds = HashMap::new();
                        let matched = match &pat.kind {
                            PK::Any => true,
                            PK::Then => sv == ConstVal::Bool(true),
                            PK::Bind(id) => {
                                binds.insert(id.name.clone(), sv.clone());
                                true
                            }
                            PK::Int(n) => sv == ConstVal::Int(*n),
                            PK::Range(a, z) => matches!(sv, ConstVal::Int(v) if v >= *a && v < *z),
                            PK::Bool(b) => sv == ConstVal::Bool(*b),
                            PK::Str(s) => matches!(&sv, ConstVal::Str(v) if v == s),
                            PK::Variant(..) => false,
                        };
                        if !matched {
                            continue;
                        }
                        env.push(binds);
                        let guard_ok = match &arm.guard {
                            Some(g) => match self.eval_expr(g, env, steps) {
                                Ok(ConstVal::Bool(b)) => b,
                                Ok(_) => {
                                    env.pop();
                                    return Err(ComptimeFail::NotConst(g.span));
                                }
                                Err(err) => {
                                    env.pop();
                                    return Err(err);
                                }
                            },
                            None => true,
                        };
                        if guard_ok {
                            let res = self.eval_arm_body(&arm.body, env, steps);
                            env.pop();
                            return res;
                        }
                        env.pop();
                    }
                }
                Err(ComptimeFail::NotConst(e.span))
            }
            EK::Call(f, args) => {
                match self.x.callee.get(&e.id).cloned() {
                    Some(Callee::Fn(k, false)) => {
                        let Some(&(u, idx)) = self.const_fn_locs.get(&k) else {
                            return Err(ComptimeFail::NotConst(e.span));
                        };
                        let mut arg_vals = Vec::with_capacity(args.len());
                        for a in args {
                            arg_vals.push(self.eval_expr(&a.expr, env, steps)?);
                        }
                        let Item::Fn(func) = &self.units[u].items[idx] else {
                            return Err(ComptimeFail::NotConst(e.span));
                        };
                        let mut frame = HashMap::new();
                        for (p, val) in func.params.iter().zip(arg_vals) {
                            frame.insert(p.name.name.clone(), val);
                        }
                        let mut fn_env = vec![frame];
                        match self.eval_block(&func.body, &mut fn_env, steps, false) {
                            Ok(v) | Err(ComptimeFail::Returned(v)) => Ok(v),
                            Err(err) => Err(err),
                        }
                    }
                    Some(Callee::Builtin(b)) => {
                        if b == "min_value" || b == "max_value" {
                            if let Some(Ty::Int(k)) = ty {
                                let (lo, hi) = int_range(k);
                                return Ok(ConstVal::Int(if b == "min_value" { lo } else { hi }));
                            }
                        }
                        if b == "math.pi" {
                            return Ok(ConstVal::Float(std::f64::consts::PI));
                        }
                        if b == "math.e" {
                            return Ok(ConstVal::Float(std::f64::consts::E));
                        }
                        if b.starts_with("math.") {
                            let mut vals = Vec::with_capacity(args.len());
                            for a in args {
                                vals.push(self.eval_expr(&a.expr, env, steps)?);
                            }
                            return match (b.as_str(), vals.as_slice()) {
                                ("math.abs", [ConstVal::Int(x)]) => Ok(ConstVal::Int(Self::ct_int_check(x.checked_abs().ok_or(ComptimeFail::Overflow(e.span))?, ty.as_ref(), e.span)?)),
                                ("math.abs", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.abs())),
                                ("math.min", [ConstVal::Int(a), ConstVal::Int(b)]) => Ok(ConstVal::Int((*a).min(*b))),
                                ("math.max", [ConstVal::Int(a), ConstVal::Int(b)]) => Ok(ConstVal::Int((*a).max(*b))),
                                ("math.min", [ConstVal::Float(a), ConstVal::Float(b)]) => Ok(ConstVal::Float(a.min(*b))),
                                ("math.max", [ConstVal::Float(a), ConstVal::Float(b)]) => Ok(ConstVal::Float(a.max(*b))),
                                ("math.sqrt", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.sqrt())),
                                ("math.floor", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.floor())),
                                ("math.ceil", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.ceil())),
                                ("math.round", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.round())),
                                ("math.trunc", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.trunc())),
                                ("math.sin", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.sin())),
                                ("math.cos", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.cos())),
                                ("math.tan", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.tan())),
                                ("math.pow", [ConstVal::Float(a), ConstVal::Float(b)]) => Ok(ConstVal::Float(a.powf(*b))),
                                ("math.exp", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.exp())),
                                ("math.log", [ConstVal::Float(x)]) => Ok(ConstVal::Float(x.ln())),
                                ("math.is_nan", [ConstVal::Float(x)]) => Ok(ConstVal::Bool(x.is_nan())),
                                ("math.is_finite", [ConstVal::Float(x)]) => Ok(ConstVal::Bool(x.is_finite())),
                                _ => Err(ComptimeFail::NotConst(e.span)),
                            };
                        }
                        Err(ComptimeFail::NotConst(e.span))
                    }
                    Some(Callee::Method(m, false)) => {
                        let EK::Field(recv, _) = &f.kind else {
                            return Err(ComptimeFail::NotConst(e.span));
                        };
                        let rv = self.eval_expr(recv, env, steps)?;
                        match (rv, m.as_str()) {
                            (ConstVal::Str(s), "len") if args.is_empty() => Ok(ConstVal::Int(s.chars().count() as i128)),
                            (ConstVal::Str(s), "byte_len") if args.is_empty() => Ok(ConstVal::Int(s.len() as i128)),
                            (ConstVal::Str(s), "is_empty") if args.is_empty() => Ok(ConstVal::Bool(s.is_empty())),
                            _ => Err(ComptimeFail::NotConst(e.span)),
                        }
                    }
                    _ => Err(ComptimeFail::NotConst(e.span)),
                }
            }
            _ => Err(ComptimeFail::NotConst(e.span)),
        }
    }
    fn need_mut(&mut self, e: &Expr, code: &'static str) {
        match self.x.root(e) {
            Some(Res::Local(v)) => {
                if self.tasks.last() == Some(&self.frames.len()) && self.frames.last().is_some_and(|f| f.1.contains(&v)) {
                    let n = self.x.vars[v].name.clone();
                    self.x.vars[v].changed = true;
                    self.err(Diag::new("E0152", e.span, msg!("a task has its own copy of `{n}`, so changing it here is lost", "task के पास `{n}` की अपनी कॉपी है, इसलिए यहाँ का बदलाव खो जाएगा"))
                        .note(self.x.vars[v].span, msg!("`{n}` is made here", "`{n}` यहाँ बना है"))
                        .help(msg!("share it through `Mutex.new(...)`, or send results back with a `Channel`", "इसे `Mutex.new(...)` से साझा करें, या नतीजा `Channel` से भेजें")));
                    return;
                }
                if self.frames.last().is_some_and(|f| f.1.contains(&v)) {
                    let n = self.x.vars[v].name.clone();
                    self.x.vars[v].changed = true;
                    self.err(Diag::new(code, e.span, msg!("`{n}` is a copy inside this function value, so changing it would do nothing", "इस फ़ंक्शन वैल्यू के अंदर `{n}` एक कॉपी है, इसलिए उसे बदलने का कोई असर नहीं होगा")));
                    return;
                }
                self.x.vars[v].changed = true;
                let var = &self.x.vars[v];
                if !var.mutable && var.ty != Ty::Bad {
                    let (n, s, local, owned) = (var.name.clone(), var.span, var.local, var.owned);
                    let d = Diag::new(code, e.span, msg!("`{n}` is read-only, so it cannot be changed here", "`{n}` को बदला नहीं जा सकता"));
                    self.err(if local && owned {
                        d.note(s, msg!("it was created with `let`", "इसे `let` से बनाया गया था")).help(msg!("use `var {n} = ...` to allow changes", "बदलने के लिए `var {n} = ...` लिखें"))
                    } else if local {
                        d.help(msg!("it is borrowed; make your own copy with `.clone()`", "यह उधार ली हुई वैल्यू है; `.clone()` से अपनी कॉपी बनाएँ"))
                    } else {
                        d.note(s, msg!("parameters are read-only", "पैरामीटर सिर्फ़ पढ़ने के लिए होते हैं")).help(msg!("write `mut {n}` in the parameter list to change the caller's value", "कॉल करने वाले की वैल्यू बदलने के लिए पैरामीटर में `mut {n}` लिखें"))
                    });
                }
            }
            Some(Res::Const(c)) => {
                let n = self.x.consts[c].0.clone();
                self.err(Diag::new(code, e.span, msg!("`{n}` is a constant and cannot be changed", "`{n}` कॉन्स्टेंट है, इसे बदला नहीं जा सकता")));
            }
            None => {
                if self.x.types.get(&e.id) != Some(&Ty::Bad) {
                    self.err(Diag::new(code, e.span, msg!("only a variable can be changed here", "यहाँ सिर्फ़ वेरिएबल को बदला जा सकता है"))
                        .help(msg!("store it first: `var x = ...`", "पहले इसे रखें: `var x = ...`")));
                }
            }
        }
    }

    fn matching(&mut self, e: &Expr, s: &Expr, arms: &[Arm], hint: Option<&Ty>, stmt: bool) -> Ty {
        let st = self.expr(s, None);
        let owned = self.x.root(s).is_none();
        let mut res: Option<Ty> = match hint {
            Some(t @ Ty::Opt(_)) => Some(t.clone()),
            _ => None,
        };
        let mut all_leave = true;
        let mut rows: Vec<Vec<Pat>> = vec![];
        for a in arms {
            self.scopes.push(HashMap::new());
            for p in &a.pats {
                let before = self.x.vars.len();
                self.pat(p, &st, owned);
                if a.pats.len() > 1 && self.x.vars.len() > before {
                    self.err(Diag::new("E0124", p.span, msg!("a case with `|` cannot create names", "`|` वाले केस में नाम नहीं बना सकते")).help(msg!("use `_`, or write separate cases", "`_` लिखें, या अलग-अलग केस बनाएँ")));
                }
                if !matches!(st, Ty::Bad | Ty::AnyErr) && !self.useful(&rows, std::slice::from_ref(p), std::slice::from_ref(&st)) {
                    self.err(Diag::new("W0005", p.span, msg!("an earlier case already covers this", "ऊपर वाला केस इसे पहले ही संभाल लेता है")));
                }
                if a.guard.is_none() {
                    rows.push(vec![p.clone()]);
                }
            }
            if let Some(g) = &a.guard {
                self.cond(g);
            }
            match &a.body {
                ArmBody::Block(b) => {
                    let leaves = self.block(b);
                    all_leave &= leaves;
                    if !stmt && !leaves {
                        self.err(Diag::new("E0125", b.span, msg!("this case gives no value", "यह केस कोई वैल्यू नहीं देता")).help(msg!("write a value after `=>`, or leave with `return`", "`=>` के बाद वैल्यू लिखें, या `return` से निकलें")));
                    }
                }
                ArmBody::Expr(b) if stmt => {
                    let t = if let EK::Match(s2, a2) = &b.kind {
                        let t = self.matching(b, s2, a2, None, true);
                        self.x.types.insert(b.id, t.clone());
                        t
                    } else {
                        self.expr(b, None)
                    };
                    all_leave &= t == Ty::Never;
                }
                ArmBody::Expr(b) => match &res {
                    Some(r) => {
                        let r = r.clone();
                        self.want(b, &r);
                        all_leave &= self.x.types[&b.id] == Ty::Never;
                    }
                    None => {
                        let t = self.expr(b, hint);
                        if t != Ty::Never {
                            all_leave = false;
                            res = Some(t);
                        }
                    }
                },
            }
            self.scopes.pop();
        }
        if !self.has_bad(&st) {
            if let Some(m) = self.missing(&rows, std::slice::from_ref(&st)) {
                let m = &m[0];
                self.err(Diag::new("E0126", s.span, msg!("this `match` does not cover `{m}`", "इस `match` में `{m}` का केस नहीं है"))
                    .help(if m == "_" {
                        msg!("add `_ => ...` for everything else", "बाकी सब के लिए `_ => ...` जोड़ें")
                    } else {
                        msg!("add `{m} => ...`, or `_ => ...` for everything else", "`{m} => ...` जोड़ें, या बाकी सब के लिए `_ => ...`")
                    })
                    .fix(Span::new(e.span.hi - 1, e.span.hi - 1), format!("{m} => panic(\"todo\")\n")));
            }
        }
        if all_leave && !arms.is_empty() {
            Ty::Never
        } else if stmt {
            Ty::Unit
        } else {
            let r = res.unwrap_or(Ty::Bad);
            if r == Ty::Unit {
                self.err(Diag::new("E0125", e.span, msg!("the cases of this `match` give no value", "इस `match` के केस कोई वैल्यू नहीं देते")));
                return Ty::Bad;
            }
            if self.has_arena(&r) {
                self.no_store(e.span);
                return Ty::Bad;
            }
            r
        }
    }
    fn pat(&mut self, p: &Pat, t: &Ty, owned: bool) {
        let mism = |c: &mut Self, w: Ty| c.same(p.span, t, &w);
        match &p.kind {
            PK::Any => {}
            PK::Bind(n) => {
                self.bind(n, t.clone(), false, owned, true);
            }
            PK::Int(n) => match t {
                Ty::Int(_) => {
                    self.int(*n, Some(t), p.span);
                }
                _ => mism(self, Ty::Int("i64")),
            },
            PK::Range(a, z) => {
                match t {
                    Ty::Int(_) => {
                        self.int(*a, Some(t), p.span);
                        self.int(*z - 1, Some(t), p.span);
                    }
                    _ => mism(self, Ty::Int("i64")),
                }
                if a >= z {
                    self.ds.push(Diag::new("E0113", p.span, msg!("this range holds no number: {a}..{z}", "इस range में कोई संख्या नहीं: {a}..{z}")));
                }
            }
            PK::Str(_) if *t == Ty::Str => {}
            PK::Str(_) => mism(self, Ty::Str),
            PK::Bool(_) if *t == Ty::Bool => {}
            PK::Bool(_) => mism(self, Ty::Bool),
            PK::Then => {
                if !matches!(t, Ty::Bool | Ty::Bad) {
                    let found = self.x.show(t);
                    self.err(Diag::new("E0101", p.span, msg!("expected `bool`, found `{found}`", "यहाँ `bool` चाहिए था, मिला `{found}`")));
                }
            }
            PK::Variant(tn, v, ps) => {
                let ty = match tn {
                    Some(n) => {
                        let u = match (self.generic(&n.name), t) {
                            (Some(b), Ty::User(h)) if self.x.base(*h) == b => t.clone(),
                            (Some(b), _) => Ty::User(b),
                            _ => self.ty(&TyExpr::Name(n.name.clone(), n.span)),
                        };
                        if *t != Ty::AnyErr || !matches!(u, Ty::User(_)) {
                            self.same(n.span, t, &u);
                        }
                        u
                    }
                    None => t.clone(),
                };
                self.x.pat_ty.insert(p.span.lo, ty.clone());
                self.note_open(&ty);
                match self.payload(&ty, v) {
                    Some(ts) => {
                        if ts.len() != ps.len() {
                            let (n, a, b) = (&v.name, ts.len(), ps.len());
                            self.err(Diag::new("E0123", p.span, msg!("`.{n}` holds {a} value(s), but the pattern has {b}", "`.{n}` में {a} वैल्यू हैं, पर पैटर्न में {b}")));
                        }
                        for (i, q) in ps.iter().enumerate() {
                            self.pat(q, ts.get(i).unwrap_or(&Ty::Bad), owned);
                        }
                    }
                    None => ps.iter().for_each(|q| self.pat(q, &Ty::Bad, owned)),
                }
            }
        }
    }
    fn ctors(&self, t: &Ty) -> Option<Vec<(String, Vec<Ty>)>> {
        match t {
            Ty::Bool => Some(vec![("true".into(), vec![]), ("false".into(), vec![])]),
            Ty::Opt(i) => Some(vec![("None".into(), vec![]), ("Some".into(), vec![(**i).clone()])]),
            Ty::User(d) => match &self.x.defs[*d].kind {
                DefKind::Enum(v) => Some(v.clone()),
                _ => None,
            },
            _ => None,
        }
    }
    fn key(p: &Pat) -> Option<(String, &[Pat])> {
        match &p.kind {
            PK::Any | PK::Bind(_) => None,
            PK::Int(n) => Some((n.to_string(), &[])),
            PK::Range(a, z) => Some((format!("{a}..{z}"), &[])),
            PK::Str(s) => Some((s.clone(), &[])),
            PK::Bool(b) => Some((b.to_string(), &[])),
            PK::Then => Some(("true".into(), &[])),
            PK::Variant(_, v, ps) => Some((v.name.clone(), ps)),
        }
    }
    fn specialize(rows: &[Vec<Pat>], k: &str, n: usize) -> Vec<Vec<Pat>> {
        rows.iter()
            .filter_map(|r| {
                let mut v = match Self::key(&r[0]) {
                    None => vec![Pat { span: r[0].span, kind: PK::Any }; n],
                    Some((q, ps)) if q == k && ps.len() == n => ps.to_vec(),
                    _ => return None,
                };
                v.extend_from_slice(&r[1..]);
                Some(v)
            })
            .collect()
    }
    fn missing(&self, rows: &[Vec<Pat>], ts: &[Ty]) -> Option<Vec<String>> {
        let Some(t) = ts.first() else {
            return if rows.is_empty() { Some(vec![]) } else { None };
        };
        if let Some(cs) = self.ctors(t) {
            for (n, ps) in cs {
                let mut sub = ps.clone();
                sub.extend_from_slice(&ts[1..]);
                if let Some(m) = self.missing(&Self::specialize(rows, &n, ps.len()), &sub) {
                    let head = if *t == Ty::Bool {
                        n
                    } else if ps.is_empty() {
                        format!(".{n}")
                    } else {
                        format!(".{n}({})", m[..ps.len()].join(", "))
                    };
                    let mut o = vec![head];
                    o.extend_from_slice(&m[ps.len()..]);
                    return Some(o);
                }
            }
            return None;
        }
        let rest: Vec<Vec<Pat>> = rows.iter().filter(|r| Self::key(&r[0]).is_none()).map(|r| r[1..].to_vec()).collect();
        self.missing(&rest, &ts[1..]).map(|m| {
            let mut o = vec!["_".to_string()];
            o.extend(m);
            o
        })
    }
    fn useful(&self, rows: &[Vec<Pat>], q: &[Pat], ts: &[Ty]) -> bool {
        let Some(p) = q.first() else { return rows.is_empty() };
        let tail = |ps: &[Pat]| [ps, &q[1..]].concat();
        match Self::key(p) {
            Some((k, ps)) => {
                let sub = self.ctors(&ts[0]).and_then(|c| c.into_iter().find(|c| c.0 == k)).map(|c| c.1).unwrap_or_default();
                if sub.len() != ps.len() {
                    return true;
                }
                let t2 = [&sub[..], &ts[1..]].concat();
                self.useful(&Self::specialize(rows, &k, ps.len()), &tail(ps), &t2)
            }
            None => match self.ctors(&ts[0]) {
                Some(cs) => cs.iter().any(|(n, ps)| {
                    let any = vec![Pat { span: p.span, kind: PK::Any }; ps.len()];
                    let t2 = [&ps[..], &ts[1..]].concat();
                    self.useful(&Self::specialize(rows, n, ps.len()), &tail(&any), &t2)
                }),
                None => {
                    let rest: Vec<Vec<Pat>> = rows.iter().filter(|r| Self::key(&r[0]).is_none()).map(|r| r[1..].to_vec()).collect();
                    self.useful(&rest, &q[1..], &ts[1..])
                }
            },
        }
    }
}

const METHODS: &[&str] = &[
    "len", "is_empty", "byte_len", "trim", "upper", "lower", "contains", "starts_with", "ends_with", "split", "lines",
    "chars", "replace", "repeat", "push", "pop", "get", "insert", "remove", "clear", "reverse", "sort", "join", "clone",
    "has", "set", "keys", "values", "find", "slice", "byte_at", "add", "weak", "upgrade", "load", "store", "swap_if",
];
