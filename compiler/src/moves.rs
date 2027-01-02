use crate::ast::*;
use crate::check::{Callee, Info, Res, Ty};
use crate::diag::{Diag, Span};
use crate::msg;
use std::collections::{BTreeMap, HashSet};

type State = Option<BTreeMap<usize, Span>>;

struct Mv<'a> {
    x: &'a Info,
    ds: &'a mut Vec<Diag>,
    st: State,
    loops: Vec<(Vec<State>, Vec<State>)>,
    locks: Vec<(usize, Span)>,
    seen: HashSet<(&'static str, usize)>,
    defers: Vec<Block>,
    marks: Vec<usize>,
}

pub fn check<'i>(items: impl Iterator<Item = &'i Item>, x: &Info, ds: &mut Vec<Diag>) {
    let mut m = Mv { x, ds, st: None, loops: vec![], locks: vec![], seen: HashSet::new(), defers: vec![], marks: vec![] };
    for it in items {
        match it {
            Item::Fn(Func { body, .. }) | Item::Test(_, body) => {
                m.st = Some(BTreeMap::new());
                m.block(body);
            }
            Item::Const(_, _, e, _) => {
                m.st = Some(BTreeMap::new());
                m.expr(e, true);
            }
            _ => {}
        }
    }
}

fn join(a: State, b: State) -> State {
    match (a, b) {
        (Some(mut a), Some(b)) => {
            for (k, v) in b {
                a.entry(k).or_insert(v);
            }
            Some(a)
        }
        (a, b) => a.or(b),
    }
}

impl Mv<'_> {
    fn report(&mut self, d: Diag) {
        if self.seen.insert((d.code, d.span.lo)) {
            self.ds.push(d);
        }
    }
    fn block(&mut self, b: &Block) {
        let mark = self.defers.len();
        for s in &b.stmts {
            self.stmt(s);
        }
        self.run_defers(mark);
        self.defers.truncate(mark);
    }
    fn run_defers(&mut self, mark: usize) {
        if self.st.is_none() {
            return;
        }
        for i in (mark..self.defers.len()).rev() {
            let b = self.defers[i].clone();
            let kept = self.defers.split_off(i);
            self.block(&b);
            self.defers.extend(kept);
        }
    }
    fn fresh(&mut self, id: Id) {
        if let (Some(v), Some(s)) = (self.x.binders.get(&id), &mut self.st) {
            s.remove(v);
        }
    }
    fn fresh_target(&mut self, t: &Target) {
        match t {
            Target::One(n) => self.fresh(n.id),
            Target::Tuple(items, _) => items.iter().for_each(|i| self.fresh_target(i)),
        }
    }
    fn branch(&mut self, f: impl FnOnce(&mut Self)) {
        let before = self.st.clone();
        f(self);
        let after = std::mem::replace(&mut self.st, None);
        self.st = join(before, after);
    }
    fn looped(&mut self, forever: bool, body: impl Fn(&mut Self)) {
        let head = self.st.clone();
        let mut exits = vec![];
        for _ in 0..2 {
            let head_len = self.st.as_ref().map(|s| s.len());
            self.loops.push((vec![], vec![]));
            body(self);
            let (br, co) = self.loops.pop().unwrap();
            exits.extend(br);
            let end = co.into_iter().fold(self.st.take(), join);
            let next = join(head.clone(), end);
            let same = next.as_ref().map(|s| s.len()) == head_len;
            self.st = next;
            if same {
                break;
            }
        }
        let start = if forever { None } else { self.st.take() };
        self.st = exits.into_iter().fold(start, join);
    }
    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            SK::Let { target, value, handler, .. } => {
                self.expr(value, true);
                if let Some(Handler::Catch(_, b) | Handler::Else(b)) = handler {
                    self.branch(|m| {
                        m.block(b);
                        m.st = None;
                    });
                }
                self.fresh_target(target);
            }
            SK::Try(value, _, b) => {
                self.expr(value, false);
                self.branch(|m| {
                    m.block(b);
                });
            }
            SK::Assign(l, op, r) => {
                self.expr(r, true);
                match (&l.kind, self.x.names.get(&l.id)) {
                    (EK::Name(_), Some(Res::Local(v))) if op.is_none() => {
                        self.locked(*v, l.span);
                        if let Some(s) = &mut self.st {
                            s.remove(v);
                        }
                    }
                    _ => self.change(l),
                }
            }
            SK::Expr(e) => self.expr(e, false),
            SK::Return(e) => {
                if let Some(e) = e {
                    self.expr(e, true);
                }
                self.run_defers(0);
                self.st = None;
            }
            SK::Fail(e) => {
                self.expr(e, true);
                self.run_defers(0);
                self.st = None;
            }
            SK::Defer(b) => self.defers.push(b.clone()),
            SK::Break | SK::Continue => {
                self.run_defers(self.marks.last().copied().unwrap_or(0));
                let st = self.st.take();
                if let Some(l) = self.loops.last_mut() {
                    if matches!(s.kind, SK::Break) { l.0.push(st) } else { l.1.push(st) }
                }
            }
            SK::If(c, b, e) => {
                self.expr(c, false);
                let before = self.st.clone();
                self.block(b);
                let then = std::mem::replace(&mut self.st, before);
                if let Some(e) = e {
                    self.stmt(e);
                }
                self.st = join(then, self.st.take());
            }
            SK::Block(b) | SK::Unsafe(b) | SK::Scope(b) => self.block(b),
            SK::Arena(name, b) => {
                self.fresh(name.id);
                self.block(b);
            }
            SK::While(c, b) if self.marks.last() != Some(&self.defers.len()) => {
                self.marks.push(self.defers.len());
                self.stmt(s);
                self.marks.pop();
            }
            SK::While(c, b) => self.looped(matches!(c.kind, EK::Bool(true)), |m| {
                m.expr(c, false);
                m.block(b);
            }),
            SK::For(..) if self.marks.last() != Some(&self.defers.len()) => {
                self.marks.push(self.defers.len());
                self.stmt(s);
                self.marks.pop();
            }
            SK::For(n, second, e, b) => {
                let n_locks = self.locks.len();
                if let EK::Range(a, z) = &e.kind {
                    self.expr(a, false);
                    self.expr(z, false);
                } else {
                    self.expr(e, false);
                    if let Some(Res::Local(v)) = self.x.root(e) {
                        self.locks.push((v, e.span));
                    }
                }
                self.looped(false, |m| {
                    for name in std::iter::once(n).chain(second) {
                        m.fresh(name.id);
                    }
                    m.block(b);
                });
                self.locks.truncate(n_locks);
            }
            SK::Assert(e, _) => self.expr(e, false),
        }
    }
    fn locked(&mut self, v: usize, s: Span) {
        if let Some((_, at)) = self.locks.iter().find(|l| l.0 == v).copied() {
            let n = &self.x.vars[v].name;
            self.report(Diag::new("E0303", s, msg!("`{n}` cannot be changed or moved while it is being read", "`{n}` को पढ़ते समय बदला या दिया नहीं जा सकता"))
                .note(at, msg!("it is being read here", "इसे यहाँ पढ़ा जा रहा है"))
                .help(msg!("work on a copy: `{n}.clone()`", "कॉपी पर काम करें: `{n}.clone()`")));
        }
    }
    fn change(&mut self, e: &Expr) {
        self.expr(e, false);
        if let Some(Res::Local(v)) = self.x.root(e) {
            self.locked(v, e.span);
        }
    }
    fn args(&mut self, items: &[(&Expr, Mode)]) {
        for (e, m) in items {
            match m {
                Mode::Mut => self.change(e),
                m => self.expr(e, *m == Mode::Take),
            }
        }
        for (i, (e, m)) in items.iter().enumerate() {
            let Some(Res::Local(v)) = self.x.root(e).filter(|_| *m == Mode::Mut) else { continue };
            for (j, (o, om)) in items.iter().enumerate() {
                let direct = self.x.root(o) == Some(Res::Local(v)) && (*om == Mode::Mut || !self.x.copy(&self.x.types[&o.id]));
                if i != j && (direct && (j > i || *om != Mode::Mut) || self.changes(o, v)) {
                    let n = &self.x.vars[v].name;
                    self.report(Diag::new("E0303", o.span, msg!("`{n}` is used here while the same call changes it", "`{n}` यहाँ भी है, जबकि यही कॉल उसे बदल रही है"))
                        .note(e.span, msg!("changed here", "यहाँ बदला जा रहा है"))
                        .help(msg!("pass a copy: `{n}.clone()`", "कॉपी भेजें: `{n}.clone()`")));
                }
            }
        }
        for (i, (e, m)) in items.iter().enumerate() {
            let Some(Res::Local(v)) = self.x.root(e).filter(|_| *m == Mode::Read && !self.x.copy(&self.x.types[&e.id])) else { continue };
            let later: Vec<&Expr> = items.iter().skip(i + 1).filter(|(o, m)| self.changes(o, v) || *m == Mode::Take && self.gives(o, v)).map(|x| x.0).collect();
            for o in later {
                self.report(Diag::new("E0303", o.span, msg!("this changes a value that the same call is reading", "यह उस वैल्यू को बदलता है जिसे यही कॉल पढ़ रही है"))
                    .note(e.span, msg!("read here", "यहाँ पढ़ा जा रहा है")));
            }
        }
    }
    fn gives(&self, e: &Expr, v: usize) -> bool {
        match &e.kind {
            EK::Name(_) => self.x.root(e) == Some(Res::Local(v)) && !self.x.copy(&self.x.vars[v].ty),
            EK::Coalesce(a, b) => self.gives(a, v) || self.gives(b, v),
            EK::Match(_, arms) => arms.iter().any(|a| matches!(&a.body, ArmBody::Expr(e) if self.gives(e, v))),
            _ => false,
        }
    }
    fn changes(&self, e: &Expr, v: usize) -> bool {
        let hit = |e: &Expr| self.x.root(e) == Some(Res::Local(v));
        let mut found = false;
        if let EK::Call(f, a) = &e.kind {
            found |= a.iter().any(|a| a.mode != Mode::Read && hit(&a.expr));
            if let EK::Field(r, _) = &f.kind {
                let m = match self.x.callee.get(&e.id) {
                    Some(Callee::Fn(k, true)) => self.x.sigs[*k].params[0].0 != Mode::Read,
                    Some(Callee::Method(_, c)) => *c,
                    _ => false,
                };
                found |= m && hit(r);
            }
        }
        let builds = match &e.kind {
            EK::Struct(..) | EK::Tuple(_) | EK::Variant(..) | EK::List(_) | EK::MapOf(_) => true,
            EK::Call(..) => match self.x.callee.get(&e.id) {
                Some(Callee::Method(n, c)) => *c || n == "set",
                Some(Callee::Builtin(n)) => n == "shared.new",
                _ => false,
            },
            _ => false,
        };
        children(e, &mut |c| found |= self.changes(c, v) || builds && self.gives(c, v));
        found
    }
    fn expr(&mut self, e: &Expr, take: bool) {
        if self.x.folded.contains_key(&e.id) {
            return;
        }
        let ty = self.x.types.get(&e.id).cloned().unwrap_or(Ty::Bad);
        let moves = take && !self.x.copy(&ty);
        match &e.kind {
            EK::Comptime(body) => {
                match &**body {
                    ArmBody::Block(b) => self.block(b),
                    ArmBody::Expr(x) => self.expr(x, take),
                }
            }
            EK::Lambda(params, _, body) => {
                for v in self.x.captures.get(&e.id).into_iter().flatten() {
                    if let Some(at) = self.st.as_ref().and_then(|s| s.get(v)).copied() {
                        let n = &self.x.vars[*v].name;
                        let d = Diag::new("E0301", e.span, msg!("`{n}` was given away and cannot be used here", "`{n}` पहले ही दे दिया गया है, यहाँ इस्तेमाल नहीं हो सकता"));
                        self.report(d.note(at, msg!("ownership was given away here", "ओनरशिप यहाँ दी गई थी")));
                    }
                }
                let state = self.st.replace(BTreeMap::new());
                let loops = std::mem::take(&mut self.loops);
                let locks = std::mem::take(&mut self.locks);
                let defers = std::mem::take(&mut self.defers);
                let marks = std::mem::take(&mut self.marks);
                for p in params {
                    self.fresh(p.0.id);
                }
                match &**body {
                    ArmBody::Block(b) => self.block(b),
                    ArmBody::Expr(x) => self.expr(x, true),
                }
                (self.st, self.loops, self.locks) = (state, loops, locks);
                (self.defers, self.marks) = (defers, marks);
            }
            EK::Spawn(task) => match &task.kind {
                EK::Call(f, a) => {
                    let mut items: Vec<(&Expr, Mode)> = vec![];
                    let callee = self.x.callee.get(&task.id);
                    if let (EK::Field(r, _), Some(Callee::Fn(k, true))) = (&f.kind, callee) {
                        items.push((r, self.x.sigs[*k].params[0].0));
                    }
                    for (i, a) in a.iter().enumerate() {
                        let m = match callee {
                            Some(Callee::Fn(k, r)) => self.x.sigs[*k].params.get(i + *r as usize).map(|p| p.0).unwrap_or(Mode::Read),
                            _ => Mode::Read,
                        };
                        items.push((&a.expr, m));
                    }
                    self.args(&items);
                }
                _ => self.expr(task, false),
            },
            EK::With(m, value, body) => {
                self.expr(m, false);
                self.fresh(value.id);
                match &**body {
                    ArmBody::Block(b) => self.block(b),
                    ArmBody::Expr(x) => self.expr(x, false),
                }
            }
            EK::Name(n) => match self.x.names.get(&e.id) {
                Some(Res::Local(v)) => {
                    let var = &self.x.vars[*v];
                    if let Some(at) = self.st.as_ref().and_then(|s| s.get(v)).copied() {
                        let mut d = Diag::new("E0301", e.span, msg!("`{n}` was given away and cannot be used here", "`{n}` पहले ही दे दिया गया है, यहाँ इस्तेमाल नहीं हो सकता"));
                        d = if at == e.span {
                            d.help(msg!("the loop gives it away again on the next round; use `{n}.clone()`", "लूप अगली बार इसे फिर से दे देगा; `{n}.clone()` लिखें"))
                        } else {
                            d.note(at, msg!("ownership was given away here", "ओनरशिप यहाँ दी गई थी")).help(msg!("give away a copy instead: `{n}.clone()`", "इसकी जगह कॉपी दें: `{n}.clone()`"))
                        };
                        self.report(d.fix(Span::new(at.hi, at.hi), ".clone()"));
                    } else if moves && !var.owned {
                        self.report(Diag::new("E0302", e.span, msg!("`{n}` is only borrowed here, so it cannot be given away", "`{n}` यहाँ सिर्फ़ उधार है, इसलिए इसे दिया नहीं जा सकता"))
                            .help(msg!("use a copy: `{n}.clone()`", "कॉपी इस्तेमाल करें: `{n}.clone()`")).fix(Span::new(e.span.hi, e.span.hi), ".clone()"));
                    } else if moves {
                        self.locked(*v, e.span);
                        if let Some(s) = &mut self.st {
                            s.insert(*v, e.span);
                        }
                    }
                }
                Some(Res::Const(_)) if moves => {
                    self.report(Diag::new("E0302", e.span, msg!("the constant `{n}` cannot be given away", "कॉन्स्टेंट `{n}` को दिया नहीं जा सकता"))
                        .help(msg!("use a copy: `{n}.clone()`", "कॉपी इस्तेमाल करें: `{n}.clone()`")).fix(Span::new(e.span.hi, e.span.hi), ".clone()"));
                }
                _ => {}
            },
            EK::Field(_, n) if self.x.names.contains_key(&e.id) => {
                if moves {
                    let n = &n.name;
                    self.report(Diag::new("E0302", e.span, msg!("the constant `{n}` cannot be given away", "कॉन्स्टेंट `{n}` को दिया नहीं जा सकता"))
                        .help(msg!("use a copy: `{n}.clone()`", "कॉपी इस्तेमाल करें: `{n}.clone()`")).fix(Span::new(e.span.hi, e.span.hi), ".clone()"));
                }
            }
            EK::Index(b, i) if matches!(i.kind, EK::Range(..)) => {
                self.args(&[(b, Mode::Read), (i, Mode::Read)]);
            }
            EK::Field(b, _) | EK::Index(b, _) => {
                if let EK::Index(_, i) = &e.kind {
                    self.args(&[(b, Mode::Read), (i, Mode::Read)]);
                } else {
                    self.expr(b, false);
                }
                if moves && self.x.root(e).is_some() {
                    self.report(Diag::new("E0302", e.span, msg!("a part cannot be moved out of a larger value", "बड़ी वैल्यू में से एक हिस्सा निकालकर नहीं दिया जा सकता"))
                        .help(msg!("copy the part with `.clone()`", "`.clone()` से उस हिस्से की कॉपी लें")).fix(Span::new(e.span.hi, e.span.hi), ".clone()"));
                }
            }
            EK::Call(f, a) => {
                let mut items: Vec<(&Expr, Mode)> = vec![];
                let callee = self.x.callee.get(&e.id);
                if let (EK::Field(r, _), Some(Callee::Fn(_, true) | Callee::Method(..))) = (&f.kind, callee) {
                    let m = match callee {
                        Some(Callee::Fn(k, _)) => self.x.sigs[*k].params[0].0,
                        Some(Callee::Method(_, true)) => Mode::Mut,
                        _ => Mode::Read,
                    };
                    items.push((r, m));
                }
                for (i, a) in a.iter().enumerate() {
                    let m = match callee {
                        Some(Callee::Fn(k, r)) => self.x.sigs[*k].params.get(i + *r as usize).map(|p| p.0).unwrap_or(Mode::Read),
                        Some(Callee::Method(n, _)) if matches!(n.as_str(), "push" | "insert" | "set" | "send" | "add") => Mode::Take,
                        Some(Callee::Builtin(n)) if n == "shared.new" => Mode::Take,
                        _ => Mode::Read,
                    };
                    items.push((&a.expr, m));
                }
                self.args(&items);
            }
            EK::Struct(_, fs) => fs.iter().for_each(|f| self.expr(&f.1, true)),
            EK::Tuple(es) => es.iter().for_each(|e| self.expr(e, true)),
            EK::Variant(_, _, a) => a.iter().flatten().for_each(|a| self.expr(&a.expr, true)),
            EK::List(v) => v.iter().for_each(|e| self.expr(e, true)),
            EK::Repeat(val, count) => {
                self.expr(val, true);
                self.expr(count, false);
            }
            EK::MapOf(v) => v.iter().for_each(|(k, v)| {
                self.expr(k, true);
                self.expr(v, true);
            }),
            EK::And(a, b) | EK::Or(a, b) => {
                self.expr(a, false);
                self.branch(|m| m.expr(b, false));
            }
            EK::Coalesce(a, b) => {
                self.expr(a, take);
                self.branch(|m| m.expr(b, take));
            }
            EK::Try(i) => {
                self.expr(i, take);
                let before = self.st.clone();
                self.run_defers(0);
                self.st = before;
            }
            EK::Match(s, arms) => {
                self.expr(s, false);
                let n = self.locks.len();
                if let Some(Res::Local(v)) = self.x.root(s) {
                    if !self.x.copy(&self.x.types[&s.id]) {
                        self.locks.push((v, s.span));
                    }
                }
                let mut before = self.st.clone();
                let mut out: State = None;
                for a in arms {
                    self.st = before.clone();
                    a.pats.iter().for_each(|p| self.fresh_pat(p));
                    if let Some(g) = &a.guard {
                        let n = self.locks.len();
                        a.pats.iter().for_each(|p| self.lock_pat(p));
                        self.expr(g, false);
                        self.locks.truncate(n);
                        before = join(before, self.st.clone());
                    }
                    match &a.body {
                        ArmBody::Expr(e) => {
                            self.expr(e, take);
                            if self.x.types.get(&e.id) == Some(&Ty::Never) {
                                self.st = None;
                            }
                        }
                        ArmBody::Block(b) => self.block(b),
                    }
                    out = join(out, self.st.take());
                }
                self.st = out;
                self.locks.truncate(n);
            }
            EK::Str(ps) | EK::Sql(ps) | EK::Html(ps) => {
                let v: Vec<(&Expr, Mode)> = ps.iter().filter_map(|p| if let Part::Expr(e) = p { Some((e, Mode::Read)) } else { None }).collect();
                self.args(&v);
            }
            EK::Bin(_, a, b) => self.args(&[(a, Mode::Read), (b, Mode::Read)]),
            _ => {
                let mut kids: Vec<&Expr> = vec![];
                children(e, &mut |c| kids.push(c));
                kids.into_iter().for_each(|k| self.expr(k, false));
            }
        }
        if ty == Ty::Never {
            self.st = None;
        }
    }
    fn lock_pat(&mut self, p: &Pat) {
        match &p.kind {
            PK::Bind(n) => {
                if let Some(v) = self.x.binders.get(&n.id) {
                    self.locks.push((*v, n.span));
                }
            }
            PK::Variant(_, _, ps) => ps.iter().for_each(|p| self.lock_pat(p)),
            _ => {}
        }
    }
    fn fresh_pat(&mut self, p: &Pat) {
        match &p.kind {
            PK::Bind(n) => self.fresh(n.id),
            PK::Variant(_, _, ps) => ps.iter().for_each(|p| self.fresh_pat(p)),
            _ => {}
        }
    }
}

pub fn children<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    match &e.kind {
        EK::Str(ps) | EK::Sql(ps) | EK::Html(ps) => ps.iter().for_each(|p| if let Part::Expr(e) = p { f(e) }),
        EK::List(v) => v.iter().for_each(f),
        EK::Repeat(a, b) => {
            f(a);
            f(b);
        }
        EK::MapOf(v) => v.iter().for_each(|(k, v)| {
            f(k);
            f(v);
        }),
        EK::Struct(_, fs) => fs.iter().for_each(|x| f(&x.1)),
        EK::Tuple(es) => es.iter().for_each(f),
        EK::Variant(_, _, Some(a)) => a.iter().for_each(|a| f(&a.expr)),
        EK::Call(c, a) => {
            f(c);
            a.iter().for_each(|a| f(&a.expr));
        }
        EK::Index(a, b) | EK::Bin(_, a, b) | EK::And(a, b) | EK::Or(a, b) | EK::Coalesce(a, b) | EK::Range(a, b) => {
            f(a);
            f(b);
        }
        EK::Field(a, _) | EK::Try(a) | EK::Neg(a) | EK::BitNot(a) | EK::Not(a) | EK::Cast(a, _) | EK::Spawn(a) | EK::With(a, _, _) => f(a),
        EK::Match(s, arms) => {
            f(s);
            for a in arms {
                if let Some(g) = &a.guard {
                    f(g);
                }
                if let ArmBody::Expr(e) = &a.body {
                    f(e);
                }
            }
        }
        _ => {}
    }
}
