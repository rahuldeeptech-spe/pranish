use crate::ast::*;
use crate::diag::{Diag, Source};
use crate::{parser, words};
use std::collections::HashSet;

pub fn dump_file(name: &str, text: String) -> (String, Vec<Diag>, Source) {
    let mut ds = vec![];
    let mut next: Id = 0;
    let mut public = HashSet::new();
    let mut names = (HashSet::new(), HashSet::new());
    words::declare(&text, &mut names.0, &mut names.1);
    let items = parser::parse(&text, 0, &mut next, &mut public, &names, &mut ds);
    let mut src = Source::default();
    src.add(name, text);
    let mut out = String::new();
    dump_items(&items, &public, &mut out);
    (out, ds, src)
}

pub fn dump_items(items: &[Item], public: &HashSet<Id>, out: &mut String) {
    out.push_str("(module");
    for item in items {
        out.push('\n');
        out.push_str("  ");
        dump_item(item, public, out);
    }
    out.push_str(")\n");
}

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn norm_float(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v.is_sign_negative() { "-inf".into() } else { "inf".into() };
    }
    let s = format!("{v:?}");
    let mut out = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        out.push(b[i] as char);
        if b[i] == b'e' || b[i] == b'E' {
            i += 1;
            if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
                if b[i] == b'-' {
                    out.push('-');
                }
                i += 1;
            }
            while i + 1 < b.len() && b[i] == b'0' {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    out
}

fn mode_str(m: Mode) -> &'static str {
    match m {
        Mode::Read => "read",
        Mode::Mut => "mut",
        Mode::Take => "take",
    }
}

fn dump_generics(gs: &[Generic], out: &mut String) {
    out.push('(');
    for (i, g) in gs.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str("(gen ");
        out.push_str(&g.name.name);
        out.push_str(" (");
        for (j, b) in g.bounds.iter().enumerate() {
            if j > 0 {
                out.push(' ');
            }
            out.push_str(&b.name);
        }
        out.push_str("))");
    }
    out.push(')');
}

fn dump_ty(t: &TyExpr, out: &mut String) {
    match t {
        TyExpr::Name(s, _) => {
            out.push_str("(ty ");
            out.push_str(s);
            out.push(')');
        }
        TyExpr::List(a) => {
            out.push_str("(list-ty ");
            dump_ty(a, out);
            out.push(')');
        }
        TyExpr::Array(a, n, _) => {
            out.push_str("(arr-ty ");
            dump_ty(a, out);
            out.push(' ');
            out.push_str(&n.to_string());
            out.push(')');
        }
        TyExpr::Map(k, v, _) => {
            out.push_str("(map-ty ");
            dump_ty(k, out);
            out.push(' ');
            dump_ty(v, out);
            out.push(')');
        }
        TyExpr::Opt(a) => {
            out.push_str("(opt-ty ");
            dump_ty(a, out);
            out.push(')');
        }
        TyExpr::Of(n, args, _) => {
            out.push_str("(of-ty ");
            out.push_str(n);
            for a in args {
                out.push(' ');
                dump_ty(a, out);
            }
            out.push(')');
        }
        TyExpr::Tuple(ts) => {
            out.push_str("(tuple-ty");
            for a in ts {
                out.push(' ');
                dump_ty(a, out);
            }
            out.push(')');
        }
        TyExpr::Fn(ps, r) => {
            out.push_str("(fn-ty (");
            for (i, p) in ps.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                dump_ty(p, out);
            }
            out.push_str(") ");
            match r {
                Some(t) => dump_ty(t, out),
                None => out.push('_'),
            }
            out.push(')');
        }
    }
}

fn dump_fails(f: &Fails, out: &mut String) {
    match f {
        Fails::No => out.push_str("no"),
        Fails::Any(_) => out.push_str("any"),
        Fails::Set(ts) => {
            out.push_str("(set");
            for t in ts {
                out.push(' ');
                dump_ty(t, out);
            }
            out.push(')');
        }
    }
}

fn dump_attrs(attrs: &[Attr], out: &mut String) {
    for a in attrs {
        out.push_str("(attr ");
        match &a.kind {
            AttrKind::Packed => out.push_str("packed"),
            AttrKind::Bitfield => out.push_str("bitfield"),
            AttrKind::Align(n) => {
                out.push_str("align ");
                out.push_str(&n.to_string());
            }
            AttrKind::Section(s) => {
                out.push_str("section ");
                quote(s, out);
            }
            AttrKind::Interrupt => out.push_str("interrupt"),
            AttrKind::NoMangle => out.push_str("no_mangle"),
        }
        out.push_str(") ");
    }
}

fn dump_func(f: &Func, public: &HashSet<Id>, out: &mut String) {
    dump_attrs(&f.attrs, out);
    out.push_str("(fn ");
    out.push_str(if public.contains(&f.name.id) { "pub" } else { "priv" });
    out.push(' ');
    out.push_str(if f.c { "c" } else if f.is_const { "const" } else { "pn" });
    out.push(' ');
    match &f.owner {
        Some(o) => out.push_str(&o.name),
        None => out.push('_'),
    }
    out.push_str(" (");
    for (i, a) in f.owner_args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&a.name);
    }
    out.push_str(") ");
    out.push_str(&f.name.name);
    out.push(' ');
    dump_generics(&f.generics, out);
    out.push_str(" (");
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str("(param ");
        out.push_str(mode_str(p.mode));
        out.push(' ');
        out.push_str(&p.name.name);
        out.push(' ');
        match &p.ty {
            Some(t) => dump_ty(t, out),
            None => out.push('_'),
        }
        out.push(')');
    }
    out.push_str(") ");
    match &f.ret {
        Some(t) => dump_ty(t, out),
        None => out.push('_'),
    }
    out.push(' ');
    dump_fails(&f.fails, out);
    if let Some(caps) = &f.needs {
        out.push_str(" (needs");
        for c in caps {
            out.push(' ');
            out.push_str(&c.name);
        }
        out.push(')');
    }
    out.push(' ');
    dump_block(&f.body, out);
    out.push(')');
}

fn dump_item(item: &Item, public: &HashSet<Id>, out: &mut String) {
    match item {
        Item::Import(path, alias, _) => {
            out.push_str("(import ");
            quote(path, out);
            out.push(' ');
            match alias {
                Some(a) => out.push_str(&a.name),
                None => out.push('_'),
            }
            out.push(')');
        }
        Item::Alias(n, ty) => {
            out.push_str("(alias ");
            out.push_str(&n.name);
            out.push(' ');
            dump_ty(ty, out);
            out.push(')');
        }
        Item::Const(n, ty, e, attrs) => {
            dump_attrs(attrs, out);
            out.push_str("(const ");
            out.push_str(if public.contains(&n.id) { "pub " } else { "priv " });
            out.push_str(&n.name);
            out.push(' ');
            dump_ty(ty, out);
            out.push(' ');
            dump_expr(e, out);
            out.push(')');
        }
        Item::Struct(n, gs, fields, attrs) => {
            dump_attrs(attrs, out);
            out.push_str("(struct ");
            out.push_str(if public.contains(&n.id) { "pub " } else { "priv " });
            out.push_str(&n.name);
            out.push(' ');
            dump_generics(gs, out);
            out.push_str(" (");
            for (i, (fnm, fty)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push('(');
                out.push_str(if public.contains(&fnm.id) { "pub " } else { "priv " });
                out.push_str(&fnm.name);
                out.push(' ');
                dump_ty(fty, out);
                out.push(')');
            }
            out.push_str("))");
        }
        Item::Enum(n, gs, vars) => {
            out.push_str("(enum ");
            out.push_str(if public.contains(&n.id) { "pub " } else { "priv " });
            out.push_str(&n.name);
            out.push(' ');
            dump_generics(gs, out);
            out.push_str(" (");
            for (i, (vn, ts)) in vars.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push('(');
                out.push_str(&vn.name);
                for t in ts {
                    out.push(' ');
                    dump_ty(t, out);
                }
                out.push(')');
            }
            out.push_str("))");
        }
        Item::Interface(n, assocs, fns) => {
            out.push_str("(interface ");
            out.push_str(if public.contains(&n.id) { "pub " } else { "priv " });
            out.push_str(&n.name);
            if !assocs.is_empty() {
                out.push_str(" (");
                for (i, a) in assocs.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    out.push_str("(type ");
                    out.push_str(&a.name);
                    out.push(')');
                }
                out.push(')');
            }
            out.push_str(" (");
            for (i, f) in fns.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                dump_func(f, public, out);
            }
            out.push_str("))");
        }
        Item::Impl(ty, iface, args, assocs) => {
            out.push_str("(impl ");
            out.push_str(&ty.name);
            out.push(' ');
            out.push_str(&iface.name);
            out.push_str(" (");
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(&a.name);
            }
            out.push(')');
            if !assocs.is_empty() {
                out.push_str(" (");
                for (i, (an, at)) in assocs.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    out.push_str("(type ");
                    out.push_str(&an.name);
                    out.push(' ');
                    dump_ty(at, out);
                    out.push(')');
                }
                out.push(')');
            }
            out.push(')');
        }
        Item::Fn(f) => dump_func(f, public, out),
        Item::Test(name, b) => {
            out.push_str("(test ");
            quote(name, out);
            out.push(' ');
            dump_block(b, out);
            out.push(')');
        }
        Item::Extern(uses) => {
            out.push_str("(extern (");
            for (i, (k, t, _)) in uses.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push('(');
                out.push_str(k);
                out.push(' ');
                quote(t, out);
                out.push(')');
            }
            out.push_str("))");
        }
    }
}

fn dump_block(b: &Block, out: &mut String) {
    out.push_str("(block");
    for s in &b.stmts {
        out.push(' ');
        dump_stmt(s, out);
    }
    out.push(')');
}

fn dump_target(t: &Target, out: &mut String) {
    match t {
        Target::One(id) => out.push_str(&id.name),
        Target::Tuple(ts, _) => {
            out.push_str("(tuple-pat");
            for x in ts {
                out.push(' ');
                dump_target(x, out);
            }
            out.push(')');
        }
    }
}

fn dump_handler(h: &Handler, out: &mut String) {
    match h {
        Handler::Catch(id, b) => {
            out.push_str("(catch ");
            out.push_str(&id.name);
            out.push(' ');
            dump_block(b, out);
            out.push(')');
        }
        Handler::Else(b) => {
            out.push_str("(else ");
            dump_block(b, out);
            out.push(')');
        }
    }
}

fn dump_stmt(s: &Stmt, out: &mut String) {
    match &s.kind {
        SK::Let { mutable, target, ty, value, handler } => {
            out.push_str(if *mutable { "(var " } else { "(let " });
            dump_target(target, out);
            out.push(' ');
            match ty {
                Some(t) => dump_ty(t, out),
                None => out.push('_'),
            }
            out.push(' ');
            dump_expr(value, out);
            out.push(' ');
            match handler {
                Some(h) => dump_handler(h, out),
                None => out.push('_'),
            }
            out.push(')');
        }
        SK::Assign(l, op, r) => {
            out.push_str("(assign ");
            out.push_str(op.unwrap_or("="));
            out.push(' ');
            dump_expr(l, out);
            out.push(' ');
            dump_expr(r, out);
            out.push(')');
        }
        SK::Expr(e) => {
            out.push_str("(expr ");
            dump_expr(e, out);
            out.push(')');
        }
        SK::Return(e) => {
            out.push_str("(return ");
            match e {
                Some(x) => dump_expr(x, out),
                None => out.push('_'),
            }
            out.push(')');
        }
        SK::Fail(e) => {
            out.push_str("(fail ");
            dump_expr(e, out);
            out.push(')');
        }
        SK::Break => out.push_str("(break)"),
        SK::Continue => out.push_str("(continue)"),
        SK::If(c, t, e) => {
            out.push_str("(if ");
            dump_expr(c, out);
            out.push(' ');
            dump_block(t, out);
            out.push(' ');
            match e {
                Some(st) => dump_stmt(st, out),
                None => out.push('_'),
            }
            out.push(')');
        }
        SK::Block(b) => {
            out.push_str("(stmt-block ");
            dump_block(b, out);
            out.push(')');
        }
        SK::While(c, b) => {
            out.push_str("(while ");
            dump_expr(c, out);
            out.push(' ');
            dump_block(b, out);
            out.push(')');
        }
        SK::For(v, k, it, b) => {
            out.push_str("(for ");
            out.push_str(&v.name);
            out.push(' ');
            match k {
                Some(id) => out.push_str(&id.name),
                None => out.push('_'),
            }
            out.push(' ');
            dump_expr(it, out);
            out.push(' ');
            dump_block(b, out);
            out.push(')');
        }
        SK::Assert(e, p) => {
            out.push_str("(assert ");
            dump_expr(e, out);
            out.push(' ');
            match p {
                Some(pat) => dump_pat(pat, out),
                None => out.push('_'),
            }
            out.push(')');
        }
        SK::Defer(b) => {
            out.push_str("(defer ");
            dump_block(b, out);
            out.push(')');
        }
        SK::Unsafe(b) => {
            out.push_str("(unsafe ");
            dump_block(b, out);
            out.push(')');
        }
        SK::Scope(b) => {
            out.push_str("(scope ");
            dump_block(b, out);
            out.push(')');
        }
        SK::Arena(n, b) => {
            out.push_str("(arena ");
            out.push_str(&n.name);
            out.push(' ');
            dump_block(b, out);
            out.push(')');
        }
        SK::Try(e, v, b) => {
            out.push_str("(try ");
            dump_expr(e, out);
            out.push(' ');
            out.push_str(&v.name);
            out.push(' ');
            dump_block(b, out);
            out.push(')');
        }
    }
}

fn dump_parts(parts: &[Part], out: &mut String) {
    for p in parts {
        out.push(' ');
        match p {
            Part::Text(s) => quote(s, out),
            Part::Expr(e) => {
                out.push_str("(interp ");
                dump_expr(e, out);
                out.push(')');
            }
        }
    }
}

fn dump_args(args: &[Arg], out: &mut String) {
    out.push('(');
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str("(arg ");
        out.push_str(mode_str(a.mode));
        out.push(' ');
        dump_expr(&a.expr, out);
        out.push(')');
    }
    out.push(')');
}

fn dump_arm_body(b: &ArmBody, out: &mut String) {
    match b {
        ArmBody::Expr(e) => dump_expr(e, out),
        ArmBody::Block(bl) => dump_block(bl, out),
    }
}

fn dump_pat(p: &Pat, out: &mut String) {
    match &p.kind {
        PK::Any => out.push('_'),
        PK::Bind(id) => {
            out.push_str("(bind ");
            out.push_str(&id.name);
            out.push(')');
        }
        PK::Int(n) => {
            out.push_str("(pat-int ");
            out.push_str(&n.to_string());
            out.push(')');
        }
        PK::Range(a, z) => {
            out.push_str(&format!("(pat-range {a} {z})"));
        }
        PK::Str(s) => {
            out.push_str("(pat-str ");
            quote(s, out);
            out.push(')');
        }
        PK::Bool(b) => {
            out.push_str(if *b { "(pat-bool true)" } else { "(pat-bool false)" });
        }
        PK::Then => out.push_str("(then)"),
        PK::Variant(en, v, ps) => {
            out.push_str("(pat-variant ");
            match en {
                Some(e) => out.push_str(&e.name),
                None => out.push('_'),
            }
            out.push(' ');
            out.push_str(&v.name);
            out.push_str(" (");
            for (i, x) in ps.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                dump_pat(x, out);
            }
            out.push_str("))");
        }
    }
}

fn dump_expr(e: &Expr, out: &mut String) {
    match &e.kind {
        EK::Int(n) => {
            out.push_str("(int ");
            out.push_str(&n.to_string());
            out.push(')');
        }
        EK::Float(f) => {
            out.push_str("(float ");
            out.push_str(&norm_float(*f));
            out.push(')');
        }
        EK::Str(ps) => {
            out.push_str("(str");
            dump_parts(ps, out);
            out.push(')');
        }
        EK::Sql(ps) => {
            out.push_str("(sql");
            dump_parts(ps, out);
            out.push(')');
        }
        EK::Html(ps) => {
            out.push_str("(html");
            dump_parts(ps, out);
            out.push(')');
        }
        EK::Bool(b) => out.push_str(if *b { "(bool true)" } else { "(bool false)" }),
        EK::Name(s) => {
            out.push_str("(name ");
            out.push_str(s);
            out.push(')');
        }
        EK::List(es) => {
            out.push_str("(list");
            for x in es {
                out.push(' ');
                dump_expr(x, out);
            }
            out.push(')');
        }
        EK::Repeat(a, b) => {
            out.push_str("(repeat ");
            dump_expr(a, out);
            out.push(' ');
            dump_expr(b, out);
            out.push(')');
        }
        EK::MapOf(pairs) => {
            out.push_str("(map");
            for (k, v) in pairs {
                out.push_str(" (");
                dump_expr(k, out);
                out.push(' ');
                dump_expr(v, out);
                out.push(')');
            }
            out.push(')');
        }
        EK::Struct(n, fs) => {
            out.push_str("(struct-lit ");
            out.push_str(&n.name);
            out.push_str(" (");
            for (i, (fnm, fe)) in fs.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push('(');
                out.push_str(&fnm.name);
                out.push(' ');
                dump_expr(fe, out);
                out.push(')');
            }
            out.push_str("))");
        }
        EK::Tuple(es) => {
            out.push_str("(tuple");
            for x in es {
                out.push(' ');
                dump_expr(x, out);
            }
            out.push(')');
        }
        EK::Variant(en, v, args) => {
            out.push_str("(variant ");
            match en {
                Some(id) => out.push_str(&id.name),
                None => out.push('_'),
            }
            out.push(' ');
            out.push_str(&v.name);
            out.push(' ');
            match args {
                Some(a) => dump_args(a, out),
                None => out.push('_'),
            }
            out.push(')');
        }
        EK::Static(t, m) => {
            out.push_str("(static ");
            out.push_str(&t.name);
            out.push(' ');
            out.push_str(&m.name);
            out.push(')');
        }
        EK::Call(f, args) => {
            out.push_str("(call ");
            dump_expr(f, out);
            out.push(' ');
            dump_args(args, out);
            out.push(')');
        }
        EK::TyCall(f, targs, args) => {
            out.push_str("(ty-call ");
            dump_expr(f, out);
            out.push_str(" (");
            for (i, t) in targs.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                dump_ty(t, out);
            }
            out.push_str(") ");
            dump_args(args, out);
            out.push(')');
        }
        EK::Asm(tmpl, ops) => {
            out.push_str("(asm ");
            dump_expr(tmpl, out);
            out.push_str(" (");
            for (i, op) in ops.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push('(');
                out.push_str(match op.kind {
                    AsmKind::In => "in",
                    AsmKind::Out => "out",
                    AsmKind::InOut => "inout",
                    AsmKind::Clobber => "clobber",
                });
                out.push(' ');
                dump_expr(&op.reg, out);
                if let Some(ex) = &op.expr {
                    out.push(' ');
                    dump_expr(ex, out);
                }
                out.push(')');
            }
            out.push_str("))");
        }
        EK::Index(a, b) => {
            out.push_str("(index ");
            dump_expr(a, out);
            out.push(' ');
            dump_expr(b, out);
            out.push(')');
        }
        EK::Field(a, f) => {
            out.push_str("(field ");
            dump_expr(a, out);
            out.push(' ');
            out.push_str(&f.name);
            out.push(')');
        }
        EK::Try(a) => {
            out.push_str("(try-op ");
            dump_expr(a, out);
            out.push(')');
        }
        EK::Neg(a) => {
            out.push_str("(neg ");
            dump_expr(a, out);
            out.push(')');
        }
        EK::BitNot(a) => {
            out.push_str("(bitnot ");
            dump_expr(a, out);
            out.push(')');
        }
        EK::Not(a) => {
            out.push_str("(not ");
            dump_expr(a, out);
            out.push(')');
        }
        EK::Bin(op, a, b) => {
            out.push_str("(bin ");
            out.push_str(op);
            out.push(' ');
            dump_expr(a, out);
            out.push(' ');
            dump_expr(b, out);
            out.push(')');
        }
        EK::And(a, b) => {
            out.push_str("(and ");
            dump_expr(a, out);
            out.push(' ');
            dump_expr(b, out);
            out.push(')');
        }
        EK::Or(a, b) => {
            out.push_str("(or ");
            dump_expr(a, out);
            out.push(' ');
            dump_expr(b, out);
            out.push(')');
        }
        EK::Coalesce(a, b) => {
            out.push_str("(coalesce ");
            dump_expr(a, out);
            out.push(' ');
            dump_expr(b, out);
            out.push(')');
        }
        EK::Range(a, b) => {
            out.push_str("(range ");
            dump_expr(a, out);
            out.push(' ');
            dump_expr(b, out);
            out.push(')');
        }
        EK::Cast(a, t) => {
            out.push_str("(cast ");
            dump_expr(a, out);
            out.push(' ');
            out.push_str(t);
            out.push(')');
        }
        EK::Match(e, arms) => {
            out.push_str("(match ");
            dump_expr(e, out);
            out.push_str(" (");
            for (i, a) in arms.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str("(arm (");
                for (j, p) in a.pats.iter().enumerate() {
                    if j > 0 {
                        out.push(' ');
                    }
                    dump_pat(p, out);
                }
                out.push_str(") ");
                match &a.guard {
                    Some(g) => dump_expr(g, out),
                    None => out.push('_'),
                }
                out.push(' ');
                dump_arm_body(&a.body, out);
                out.push(')');
            }
            out.push_str("))");
        }
        EK::Lambda(ps, r, body) => {
            out.push_str("(lambda (");
            for (i, (n, ty)) in ps.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push('(');
                out.push_str(&n.name);
                out.push(' ');
                match ty {
                    Some(t) => dump_ty(t, out),
                    None => out.push('_'),
                }
                out.push(')');
            }
            out.push_str(") ");
            match r {
                Some(t) => dump_ty(t, out),
                None => out.push('_'),
            }
            out.push(' ');
            dump_arm_body(body, out);
            out.push(')');
        }
        EK::Comptime(body) => {
            out.push_str("(comptime ");
            dump_arm_body(body, out);
            out.push(')');
        }
        EK::Spawn(a) => {
            out.push_str("(spawn ");
            dump_expr(a, out);
            out.push(')');
        }
        EK::With(a, v, body) => {
            out.push_str("(with ");
            dump_expr(a, out);
            out.push(' ');
            out.push_str(&v.name);
            out.push(' ');
            dump_arm_body(body, out);
            out.push(')');
        }
        EK::Bad => out.push_str("(bad)"),
    }
}
