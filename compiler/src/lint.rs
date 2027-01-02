use crate::ast::*;
use crate::diag::{self, Diag, Lang, Source, Span};
use crate::{load, moves, msg, Checked};
use std::collections::HashSet;
use std::io::IsTerminal;

pub fn run_lint(name: &str, text: String, lang: Lang, json: bool) -> i32 {
    let mut ds = vec![];
    let mut loader = load::Loader::new(name, &mut ds);
    loader.main(name, text);
    let (units, src, public) = loader.done();
    if ds.iter().any(Diag::is_error) {
        if json {
            println!("{}", diag::to_json(&ds, &src));
        } else {
            crate::report(&Checked { units, src, info: None, diags: ds, public }, lang);
        }
        return 1;
    }
    let mut findings = lint_units(&units, &src);
    let main_file = units.get(1).map(|u| src.file(u.base)).unwrap_or(0);
    findings.sort_by_key(|d| (src.file(d.span.lo) != main_file, src.file(d.span.lo), d.span.lo, d.code));
    findings.dedup_by(|a, b| a.code == b.code && a.span == b.span);
    if json {
        println!("{}", diag::to_json(&findings, &src));
        return i32::from(!findings.is_empty());
    }
    if findings.is_empty() {
        eprintln!("{}", if lang == Lang::Hi { "कोई लिंट समस्या नहीं मिली" } else { "no lint issues found" });
        return 0;
    }
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in &findings {
        eprintln!("{}", diag::render(d, &src, lang, color));
    }
    1
}

pub fn run_audit(name: &str, text: String, lang: Lang) -> i32 {
    let mut ds = vec![];
    let mut loader = load::Loader::new(name, &mut ds);
    loader.main(name, text);
    let packages = loader.packages();
    let (units, src, public) = loader.done();
    if ds.iter().any(Diag::is_error) {
        crate::report(&Checked { units, src, info: None, diags: ds, public }, lang);
        return 1;
    }
    let mut entries: Vec<(Span, String)> = vec![];
    for unit in units.iter().filter(|u| !u.std) {
        for item in &unit.items {
            match item {
                Item::Extern(uses) => {
                    for (kind, text, span) in uses {
                        entries.push((*span, format!("extern \"C\" {kind} {text}")));
                    }
                }
                Item::Fn(f) if f.c => {
                    entries.push((f.name.span, format!("extern \"C\" fn {}", f.name.name)));
                }
                Item::Fn(f) => audit_block(&f.body, lang, &mut entries),
                Item::Test(_, body) => audit_block(body, lang, &mut entries),
                Item::Const(_, _, expr, _) => audit_expr(expr, lang, &mut entries),
                _ => {}
            }
        }
    }
    entries.sort_by_key(|(s, _)| (src.file(s.lo), s.lo));
    for (span, desc) in &entries {
        let file = &src.files[src.file(span.lo)].name;
        let (line, _) = src.pos(span.lo);
        println!("{file}:{line}: {desc}");
    }
    for (pkg, version, rel) in &packages {
        match lang {
            Lang::En => println!("package {pkg} {version} ({rel})"),
            Lang::Hi => println!("पैकेज {pkg} {version} ({rel})"),
        }
    }
    if entries.is_empty() && packages.is_empty() {
        println!(
            "{}",
            match lang {
                Lang::En => "no unsafe blocks, extern \"C\" items, or local packages",
                Lang::Hi => "कोई unsafe ब्लॉक, extern \"C\" आइटम या स्थानीय पैकेज नहीं मिला",
            }
        );
    }
    0
}

fn audit_block(b: &Block, lang: Lang, out: &mut Vec<(Span, String)>) {
    for s in &b.stmts {
        audit_stmt(s, lang, out);
    }
}

fn audit_stmt(s: &Stmt, lang: Lang, out: &mut Vec<(Span, String)>) {
    match &s.kind {
        SK::Defer(b) => audit_block(b, lang, out),
        SK::Unsafe(b) => {
            let label = if lang == Lang::Hi { "unsafe ब्लॉक" } else { "unsafe" };
            out.push((s.span, label.into()));
            audit_block(b, lang, out);
        }
        SK::Let { value, handler, .. } => {
            audit_expr(value, lang, out);
            if let Some(Handler::Catch(_, b) | Handler::Else(b)) = handler {
                audit_block(b, lang, out);
            }
        }
        SK::Assign(l, _, r) => {
            audit_expr(l, lang, out);
            audit_expr(r, lang, out);
        }
        SK::Expr(e) | SK::Fail(e) | SK::Assert(e, _) => audit_expr(e, lang, out),
        SK::Return(Some(e)) => audit_expr(e, lang, out),
        SK::If(c, b, e) => {
            audit_expr(c, lang, out);
            audit_block(b, lang, out);
            if let Some(e) = e {
                audit_stmt(e, lang, out);
            }
        }
        SK::Block(b) | SK::Scope(b) | SK::Arena(_, b) => audit_block(b, lang, out),
        SK::While(c, b) => {
            audit_expr(c, lang, out);
            audit_block(b, lang, out);
        }
        SK::For(_, _, e, b) | SK::Try(e, _, b) => {
            audit_expr(e, lang, out);
            audit_block(b, lang, out);
        }
        SK::Return(None) | SK::Break | SK::Continue => {}
    }
}

fn audit_arm_body(b: &ArmBody, lang: Lang, out: &mut Vec<(Span, String)>) {
    match b {
        ArmBody::Expr(e) => audit_expr(e, lang, out),
        ArmBody::Block(b) => audit_block(b, lang, out),
    }
}

fn audit_expr(e: &Expr, lang: Lang, out: &mut Vec<(Span, String)>) {
    match &e.kind {
        EK::Match(scrut, arms) => {
            audit_expr(scrut, lang, out);
            for a in arms {
                if let Some(g) = &a.guard {
                    audit_expr(g, lang, out);
                }
                audit_arm_body(&a.body, lang, out);
            }
        }
        EK::Lambda(_, _, body) | EK::Comptime(body) => audit_arm_body(body, lang, out),
        EK::With(target, _, body) => {
            audit_expr(target, lang, out);
            audit_arm_body(body, lang, out);
        }
        _ => moves::children(e, &mut |c| audit_expr(c, lang, out)),
    }
}

fn lint_units(units: &[Unit], src: &Source) -> Vec<Diag> {
    let mut l = Linter { src, ds: vec![], chained: false };
    for u in units.iter().filter(|u| !u.std) {
        let mut seen_imports: HashSet<&str> = HashSet::new();
        for item in &u.items {
            if let Item::Import(path, _, span) = item {
                if !seen_imports.insert(path.as_str()) {
                    let name = path.clone();
                    l.ds.push(
                        Diag::new(
                            "L0009",
                            *span,
                            msg!(
                                "module `{name}` is imported more than once in this file",
                                "मॉड्यूल `{name}` इस फ़ाइल में एक से ज़्यादा बार इंपोर्ट हुआ है"
                            ),
                        )
                        .help(msg!(
                            "remove the duplicate import line",
                            "दोहराई गई import लाइन हटा दें"
                        )),
                    );
                }
            }
        }
        for item in &u.items {
            match item {
                Item::Fn(f) if !f.c => l.func(f),
                Item::Test(_, b) => l.block(b),
                Item::Const(_, _, e, _) => l.expr(e),
                _ => {}
            }
        }
    }
    l.ds
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_import_and_empty_blocks_warn() {
        let src_text = "import std.list as a\nimport std.list as b\n\nfn main() {\n  if true {\n  }\n  var n = 0\n  while n < 1 {\n  }\n  print(n, a.len([1]), b.len([1]))\n}\n";
        let mut ds = vec![];
        let mut loader = crate::load::Loader::new("t.pn", &mut ds);
        loader.main("t.pn", src_text.to_string());
        let (units, source, _public) = loader.done();
        assert!(!ds.iter().any(Diag::is_error));
        let findings = lint_units(&units, &source);
        assert!(findings.iter().any(|d| d.code == "L0009"), "{:?}", findings);
        assert!(findings.iter().any(|d| d.code == "L0003"), "{:?}", findings);
    }
}

struct Linter<'a> {
    src: &'a Source,
    ds: Vec<Diag>,
    chained: bool,
}

impl Linter<'_> {
    fn func(&mut self, f: &Func) {
        let name = &f.name.name;
        let param_count = f.params.iter().filter(|p| p.name.name != "self").count();
        if param_count > 6 {
            self.ds.push(
                Diag::new(
                    "L0008",
                    f.name.span,
                    msg!(
                        "function `{name}` has {param_count} parameters (limit is 6)",
                        "फ़ंक्शन `{name}` में {param_count} पैरामीटर हैं (सीमा 6 है)"
                    ),
                )
                .help(msg!(
                    "group related parameters into a `struct`",
                    "मिलते-जुलते पैरामीटर को एक `struct` में रखें"
                )),
            );
        }
        let start = self.src.pos(f.body.span.lo).0;
        let end = self.src.pos(f.body.span.hi.saturating_sub(1).max(f.body.span.lo)).0;
        let lines = end.saturating_sub(start + 1);
        if lines > 80 {
            self.ds.push(
                Diag::new(
                    "L0007",
                    f.name.span,
                    msg!(
                        "function `{name}` has a body of {lines} lines (limit is 80)",
                        "फ़ंक्शन `{name}` का शरीर {lines} लाइनों का है (सीमा 80 है)"
                    ),
                )
                .help(msg!(
                    "split part of it into smaller helper functions",
                    "इसका कुछ हिस्सा छोटे सहायक फ़ंक्शनों में बाँटें"
                )),
            );
        }
        self.block(&f.body);
    }

    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn empty_block(&mut self, span: Span, en: &'static str, hi: &'static str) {
        self.ds.push(
            Diag::new(
                "L0003",
                span,
                msg!("this `{en}` block is empty", "यह `{hi}` ब्लॉक खाली है"),
            )
            .help(msg!(
                "add statements to the block or remove it",
                "ब्लॉक में स्टेटमेंट लिखें या इसे हटा दें"
            )),
        );
    }

    fn empty_catch(&mut self, span: Span, name: &str) {
        self.ds.push(
            Diag::new(
                "L0004",
                span,
                msg!(
                    "this `catch` block is empty and silently drops the error",
                    "यह `catch` ब्लॉक खाली है और एरर को चुपचाप छोड़ देता है"
                ),
            )
            .help(msg!(
                "handle the error, or rename `{name}` to `_{name}` to ignore it on purpose",
                "एरर को संभालें, या जानबूझकर अनदेखा करने के लिए `{name}` को `_{name}` लिखें"
            )),
        );
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            SK::Let { value, handler, .. } => {
                self.expr(value);
                if let Some(h) = handler {
                    match h {
                        Handler::Catch(err, b) => {
                            if b.stmts.is_empty() && !err.name.starts_with('_') {
                                self.empty_catch(b.span, &err.name);
                            }
                            self.block(b);
                        }
                        Handler::Else(b) => self.block(b),
                    }
                }
            }
            SK::Assign(l, _, r) => {
                self.expr(l);
                self.expr(r);
            }
            SK::Expr(e) | SK::Fail(e) | SK::Assert(e, _) => self.expr(e),
            SK::Return(Some(e)) => self.expr(e),
            SK::Return(None) | SK::Break | SK::Continue => {}
            SK::If(c, tb, eb) => {
                let chained = std::mem::take(&mut self.chained);
                if let Some(es) = eb.as_ref().filter(|_| !chained) {
                    if let SK::Block(eblock) = &es.kind {
                        if let (Some(b1), Some(b2)) = (only_bool_return(tb), only_bool_return(eblock)) {
                            if b1 != b2 {
                                let help = if b1 {
                                    msg!("return the condition directly: `return ...`", "सीधे शर्त लौटाएँ: `return ...`")
                                } else {
                                    msg!("return the negated condition: `return not (...)`", "उलटी शर्त लौटाएँ: `return not (...)`")
                                };
                                self.ds.push(
                                    Diag::new(
                                        "L0002",
                                        s.span,
                                        msg!(
                                            "this `if` just returns `true` or `false`",
                                            "यह `if` सिर्फ़ `true` या `false` लौटाता है"
                                        ),
                                    )
                                    .help(help),
                                );
                            }
                        }
                    }
                }
                if tb.stmts.is_empty() {
                    self.empty_block(tb.span, "if", "if");
                }
                self.expr(c);
                self.block(tb);
                if let Some(es) = eb {
                    if let SK::Block(eblock) = &es.kind {
                        if eblock.stmts.is_empty() {
                            self.empty_block(eblock.span, "else", "else");
                        }
                    }
                    self.chained = matches!(es.kind, SK::If(..));
                    self.stmt(es);
                }
            }
            SK::Block(b) | SK::Unsafe(b) | SK::Scope(b) | SK::Defer(b) | SK::Arena(_, b) => self.block(b),
            SK::While(c, b) => {
                if b.stmts.is_empty() {
                    self.empty_block(b.span, "while", "while");
                }
                self.expr(c);
                self.block(b);
            }
            SK::For(idx, second, iter, b) => {
                if b.stmts.is_empty() {
                    self.empty_block(b.span, "for", "for");
                } else if second.is_none() && !idx.name.starts_with('_') {
                    if let Some(target) = len_target(iter) {
                        let mut scan = IndexScan { idx: &idx.name, target: &target, hits: 0, bad: false, shadowed: HashSet::new() };
                        scan.scan_block(b);
                        if !scan.bad && scan.hits > 0 {
                            let i_name = &idx.name;
                            let xs_name = target.join(".");
                            self.ds.push(
                                Diag::new(
                                    "L0005",
                                    s.span,
                                    msg!(
                                        "`{i_name}` is only used to index `{xs_name}`",
                                        "`{i_name}` का उपयोग सिर्फ़ `{xs_name}` के इंडेक्स के लिए हुआ है"
                                    ),
                                )
                                .help(msg!(
                                    "iterate over the items directly: `for item in {xs_name} {{ ... }}`",
                                    "सीधे आइटम पर लूप चलाएँ: `for item in {xs_name} {{ ... }}`"
                                )),
                            );
                        }
                    }
                }
                self.expr(iter);
                self.block(b);
            }
            SK::Try(e, err, b) => {
                self.expr(e);
                if b.stmts.is_empty() && !err.name.starts_with('_') {
                    self.empty_catch(b.span, &err.name);
                }
                self.block(b);
            }
        }
    }

    fn arm_body(&mut self, b: &ArmBody) {
        match b {
            ArmBody::Expr(e) => self.expr(e),
            ArmBody::Block(b) => self.block(b),
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            EK::Bin(op, lhs, rhs) if matches!(*op, "==" | "!=") => {
                let same = same_pure(lhs, rhs);
                if (is_bool_lit(lhs) || is_bool_lit(rhs)) && !same {
                    let negated = matches!(
                        (*op, &lhs.kind, &rhs.kind),
                        ("==", &EK::Bool(false), _) | ("==", _, &EK::Bool(false)) | ("!=", &EK::Bool(true), _) | ("!=", _, &EK::Bool(true))
                    );
                    let help = if negated {
                        msg!("use `not ...` instead of comparing with a boolean", "बूलियन से तुलना करने के बजाय `not ...` लिखें")
                    } else {
                        msg!("use the boolean expression directly", "बूलियन एक्सप्रेशन को सीधे लिखें")
                    };
                    self.ds.push(
                        Diag::new(
                            "L0001",
                            e.span,
                            msg!(
                                "comparing with `true` or `false` is redundant",
                                "`true` या `false` से तुलना करने की ज़रूरत नहीं है"
                            ),
                        )
                        .help(help),
                    );
                }
                if same {
                    self.dup_cond(e.span, op);
                }
                self.expr(lhs);
                self.expr(rhs);
            }
            EK::And(lhs, rhs) => {
                if same_pure(lhs, rhs) {
                    self.dup_cond(e.span, "and");
                }
                self.expr(lhs);
                self.expr(rhs);
            }
            EK::Or(lhs, rhs) => {
                if same_pure(lhs, rhs) {
                    self.dup_cond(e.span, "or");
                }
                self.expr(lhs);
                self.expr(rhs);
            }
            EK::Match(scrut, arms) => {
                if arms.len() == 2
                    && matches!(arms[0].pats.as_slice(), [Pat { kind: PK::Then, .. }])
                    && matches!(arms[1].pats.as_slice(), [Pat { kind: PK::Any, .. }])
                    && arms[0].guard.is_none()
                    && arms[1].guard.is_none()
                {
                    if let (ArmBody::Expr(Expr { kind: EK::Bool(b1), .. }), ArmBody::Expr(Expr { kind: EK::Bool(b2), .. })) = (&arms[0].body, &arms[1].body) {
                        if b1 != b2 {
                            let help = if *b1 {
                                msg!("use the condition directly instead of `if ... {{ true }} else {{ false }}`", "`if ... {{ true }} else {{ false }}` के बजाय सीधे शर्त लिखें")
                            } else {
                                msg!("use `not (...)` instead of `if ... {{ false }} else {{ true }}`", "`if ... {{ false }} else {{ true }}` के बजाय `not (...)` लिखें")
                            };
                            self.ds.push(
                                Diag::new(
                                    "L0002",
                                    e.span,
                                    msg!(
                                        "this `if` just returns `true` or `false`",
                                        "यह `if` सिर्फ़ `true` या `false` लौटाता है"
                                    ),
                                )
                                .help(help),
                            );
                        }
                    }
                }
                self.expr(scrut);
                for a in arms {
                    if let Some(g) = &a.guard {
                        self.expr(g);
                    }
                    self.arm_body(&a.body);
                }
            }
            EK::Lambda(_, _, body) | EK::Comptime(body) => self.arm_body(body),
            EK::With(target, _, body) => {
                self.expr(target);
                self.arm_body(body);
            }
            _ => moves::children(e, &mut |c| self.expr(c)),
        }
    }

    fn dup_cond(&mut self, span: Span, op: &str) {
        self.ds.push(
            Diag::new(
                "L0006",
                span,
                msg!(
                    "both sides of `{op}` are the same",
                    "`{op}` के दोनों तरफ़ एक ही शर्त है"
                ),
            )
            .help(if op == "!=" || op == "==" {
                msg!(
                    "compare two different values; to test for NaN write `math.is_nan(x)`",
                    "दो अलग मान मिलाएँ; NaN जाँचने के लिए `math.is_nan(x)` लिखें"
                )
            } else {
                msg!("remove the duplicate condition or fix one side", "दोहराई गई शर्त हटाएँ या एक तरफ़ सुधारें")
            }),
        );
    }
}

fn only_bool_return(b: &Block) -> Option<bool> {
    if b.stmts.len() != 1 {
        return None;
    }
    if let SK::Return(Some(Expr { kind: EK::Bool(v), .. })) = &b.stmts[0].kind {
        Some(*v)
    } else {
        None
    }
}

fn is_bool_lit(e: &Expr) -> bool {
    matches!(e.kind, EK::Bool(_))
}

fn is_pure(e: &Expr) -> bool {
    match &e.kind {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Name(_) | EK::Static(..) => true,
        EK::Str(ps) | EK::Html(ps) => ps.iter().all(|p| match p {
            Part::Text(_) => true,
            Part::Expr(x) => is_pure(x),
        }),
        EK::List(es) | EK::Tuple(es) => es.iter().all(is_pure),
        EK::Repeat(a, b) | EK::Index(a, b) | EK::Bin(_, a, b) | EK::And(a, b) | EK::Or(a, b) | EK::Coalesce(a, b) | EK::Range(a, b) => {
            is_pure(a) && is_pure(b)
        }
        EK::MapOf(ps) => ps.iter().all(|(k, v)| is_pure(k) && is_pure(v)),
        EK::Struct(_, fs) => fs.iter().all(|(_, v)| is_pure(v)),
        EK::Variant(_, _, args) => args.iter().flatten().all(|a| a.mode == Mode::Read && is_pure(&a.expr)),
        EK::Field(a, _) | EK::Neg(a) | EK::BitNot(a) | EK::Not(a) | EK::Cast(a, _) => is_pure(a),
        EK::Sql(_) | EK::Call(..) | EK::TyCall(..) | EK::Asm(..) | EK::Try(_) | EK::Match(..) | EK::Lambda(..) | EK::Comptime(_) | EK::Spawn(_) | EK::With(..) | EK::Bad => false,
    }
}

fn same_expr(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (EK::Int(x), EK::Int(y)) => x == y,
        (EK::Float(x), EK::Float(y)) => x.to_bits() == y.to_bits(),
        (EK::Bool(x), EK::Bool(y)) => x == y,
        (EK::Name(x), EK::Name(y)) => x == y,
        (EK::Static(t1, m1), EK::Static(t2, m2)) => t1.name == t2.name && m1.name == m2.name,
        (EK::Str(p1), EK::Str(p2)) | (EK::Html(p1), EK::Html(p2)) => {
            p1.len() == p2.len()
                && p1.iter().zip(p2).all(|(x, y)| match (x, y) {
                    (Part::Text(a), Part::Text(b)) => a == b,
                    (Part::Expr(a), Part::Expr(b)) => same_expr(a, b),
                    _ => false,
                })
        }
        (EK::List(a), EK::List(b)) | (EK::Tuple(a), EK::Tuple(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_expr(x, y)),
        (EK::Repeat(a1, a2), EK::Repeat(b1, b2))
        | (EK::Index(a1, a2), EK::Index(b1, b2))
        | (EK::And(a1, a2), EK::And(b1, b2))
        | (EK::Or(a1, a2), EK::Or(b1, b2))
        | (EK::Coalesce(a1, a2), EK::Coalesce(b1, b2))
        | (EK::Range(a1, a2), EK::Range(b1, b2)) => same_expr(a1, b1) && same_expr(a2, b2),
        (EK::Bin(o1, a1, a2), EK::Bin(o2, b1, b2)) => o1 == o2 && same_expr(a1, b1) && same_expr(a2, b2),
        (EK::MapOf(a), EK::MapOf(b)) => a.len() == b.len() && a.iter().zip(b).all(|((k1, v1), (k2, v2))| same_expr(k1, k2) && same_expr(v1, v2)),
        (EK::Struct(t1, f1), EK::Struct(t2, f2)) => {
            t1.name == t2.name && f1.len() == f2.len() && f1.iter().zip(f2).all(|((n1, v1), (n2, v2))| n1.name == n2.name && same_expr(v1, v2))
        }
        (EK::Variant(t1, v1, a1), EK::Variant(t2, v2, a2)) => {
            t1.as_ref().map(|t| &t.name) == t2.as_ref().map(|t| &t.name)
                && v1.name == v2.name
                && match (a1, a2) {
                    (None, None) => true,
                    (Some(x), Some(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.mode == q.mode && same_expr(&p.expr, &q.expr)),
                    _ => false,
                }
        }
        (EK::Field(a, f1), EK::Field(b, f2)) => f1.name == f2.name && same_expr(a, b),
        (EK::Neg(a), EK::Neg(b)) | (EK::BitNot(a), EK::BitNot(b)) | (EK::Not(a), EK::Not(b)) => same_expr(a, b),
        (EK::Cast(a, t1), EK::Cast(b, t2)) => t1 == t2 && same_expr(a, b),
        _ => false,
    }
}

fn same_pure(a: &Expr, b: &Expr) -> bool {
    is_pure(a) && is_pure(b) && same_expr(a, b)
}

fn path_of(e: &Expr) -> Option<Vec<String>> {
    match &e.kind {
        EK::Name(n) => Some(vec![n.clone()]),
        EK::Field(base, f) => {
            let mut p = path_of(base)?;
            p.push(f.name.clone());
            Some(p)
        }
        _ => None,
    }
}

fn len_target(e: &Expr) -> Option<Vec<String>> {
    let EK::Range(start, end) = &e.kind else { return None };
    if !matches!(start.kind, EK::Int(0)) {
        return None;
    }
    let EK::Call(callee, args) = &end.kind else { return None };
    if !args.is_empty() {
        return None;
    }
    let EK::Field(recv, method) = &callee.kind else { return None };
    if method.name != "len" {
        return None;
    }
    path_of(recv)
}

fn is_readonly_method(name: &str) -> bool {
    matches!(
        name,
        "len"
            | "is_empty"
            | "byte_len"
            | "clone"
            | "trim"
            | "upper"
            | "lower"
            | "contains"
            | "starts_with"
            | "ends_with"
            | "split"
            | "lines"
            | "chars"
            | "replace"
            | "repeat"
            | "find"
            | "slice"
            | "byte_at"
            | "get"
            | "has"
            | "keys"
            | "values"
            | "join"
            | "to_f64"
            | "fixed"
    )
}

struct IndexScan<'a> {
    idx: &'a str,
    target: &'a [String],
    hits: usize,
    bad: bool,
    shadowed: HashSet<String>,
}

impl IndexScan<'_> {
    fn target_root(&self) -> &str {
        &self.target[0]
    }
    fn is_shadowed(&self, name: &str) -> bool {
        self.shadowed.contains(name)
    }
    fn shadow_target(&mut self, t: &Target) {
        match t {
            Target::One(n) => {
                self.shadowed.insert(n.name.clone());
            }
            Target::Tuple(items, _) => items.iter().for_each(|i| self.shadow_target(i)),
        }
    }
    fn shadow_pat(&mut self, p: &Pat) {
        match &p.kind {
            PK::Bind(n) => {
                self.shadowed.insert(n.name.clone());
            }
            PK::Variant(_, _, ps) => ps.iter().for_each(|p| self.shadow_pat(p)),
            _ => {}
        }
    }
    fn is_indexed_target(&self, e: &Expr) -> bool {
        if self.is_shadowed(self.idx) || self.is_shadowed(self.target_root()) {
            return false;
        }
        if let EK::Index(arr, idx_expr) = &e.kind {
            return matches!(&idx_expr.kind, EK::Name(n) if n == self.idx) && path_of(arr).as_deref() == Some(self.target);
        }
        false
    }
    fn is_target_expr(&self, e: &Expr) -> bool {
        !self.is_shadowed(self.target_root())
            && path_of(e).is_some_and(|p| !self.is_shadowed(&p[0]) && self.target.starts_with(&p))
    }
    fn touches_index_or_target(&self, mut e: &Expr) -> bool {
        loop {
            if self.is_indexed_target(e) || self.is_target_expr(e) {
                return true;
            }
            match &e.kind {
                EK::Field(base, _) | EK::Index(base, _) => e = base,
                _ => return false,
            }
        }
    }
    fn scan_block(&mut self, b: &Block) {
        let saved = self.shadowed.clone();
        for s in &b.stmts {
            if self.bad {
                break;
            }
            self.scan_stmt(s);
        }
        self.shadowed = saved;
    }
    fn scan_stmt(&mut self, s: &Stmt) {
        if self.bad {
            return;
        }
        match &s.kind {
            SK::Let { target, value, handler, .. } => {
                self.scan_expr(value);
                if let Some(h) = handler {
                    match h {
                        Handler::Catch(err, b) => {
                            let saved = self.shadowed.clone();
                            self.shadowed.insert(err.name.clone());
                            self.scan_block(b);
                            self.shadowed = saved;
                        }
                        Handler::Else(b) => self.scan_block(b),
                    }
                }
                self.shadow_target(target);
            }
            SK::Assign(lhs, _, rhs) => {
                self.scan_expr(rhs);
                if self.touches_index_or_target(lhs) {
                    self.bad = true;
                    return;
                }
                self.scan_expr(lhs);
            }
            SK::Expr(e) | SK::Fail(e) | SK::Assert(e, _) => self.scan_expr(e),
            SK::Return(Some(e)) => self.scan_expr(e),
            SK::Return(None) | SK::Break | SK::Continue => {}
            SK::If(c, tb, eb) => {
                self.scan_expr(c);
                self.scan_block(tb);
                if let Some(es) = eb {
                    self.scan_stmt(es);
                }
            }
            SK::Block(b) | SK::Unsafe(b) | SK::Scope(b) | SK::Defer(b) => self.scan_block(b),
            SK::Arena(n, b) => {
                let saved = self.shadowed.clone();
                self.shadowed.insert(n.name.clone());
                self.scan_block(b);
                self.shadowed = saved;
            }
            SK::While(c, b) => {
                self.scan_expr(c);
                self.scan_block(b);
            }
            SK::For(n, sec, e, b) => {
                self.scan_expr(e);
                let saved = self.shadowed.clone();
                self.shadowed.insert(n.name.clone());
                if let Some(s2) = sec {
                    self.shadowed.insert(s2.name.clone());
                }
                self.scan_block(b);
                self.shadowed = saved;
            }
            SK::Try(e, err, b) => {
                self.scan_expr(e);
                let saved = self.shadowed.clone();
                self.shadowed.insert(err.name.clone());
                self.scan_block(b);
                self.shadowed = saved;
            }
        }
    }
    fn scan_arm_body(&mut self, b: &ArmBody) {
        match b {
            ArmBody::Expr(e) => self.scan_expr(e),
            ArmBody::Block(b) => self.scan_block(b),
        }
    }
    fn scan_expr(&mut self, e: &Expr) {
        if self.bad {
            return;
        }
        if self.is_indexed_target(e) {
            self.hits += 1;
            return;
        }
        match &e.kind {
            EK::Name(n) => {
                if n == self.idx && !self.is_shadowed(self.idx) {
                    self.bad = true;
                }
            }
            EK::Call(callee, args) => {
                for a in args {
                    if a.mode != Mode::Read && self.touches_index_or_target(&a.expr) {
                        self.bad = true;
                        return;
                    }
                    self.scan_expr(&a.expr);
                }
                if let EK::Field(recv, method) = &callee.kind {
                    if (self.is_target_expr(recv) || self.is_indexed_target(recv)) && !is_readonly_method(&method.name) {
                        self.bad = true;
                        return;
                    }
                    self.scan_expr(recv);
                } else {
                    self.scan_expr(callee);
                }
            }
            EK::Match(scrut, arms) => {
                self.scan_expr(scrut);
                for a in arms {
                    let saved = self.shadowed.clone();
                    for p in &a.pats {
                        self.shadow_pat(p);
                    }
                    if let Some(g) = &a.guard {
                        self.scan_expr(g);
                    }
                    self.scan_arm_body(&a.body);
                    self.shadowed = saved;
                }
            }
            EK::Lambda(params, _, body) => {
                let saved = self.shadowed.clone();
                for (p, _) in params {
                    self.shadowed.insert(p.name.clone());
                }
                self.scan_arm_body(body);
                self.shadowed = saved;
            }
            EK::Comptime(body) => self.scan_arm_body(body),
            EK::With(target, param, body) => {
                if self.touches_index_or_target(target) {
                    self.bad = true;
                    return;
                }
                self.scan_expr(target);
                let saved = self.shadowed.clone();
                self.shadowed.insert(param.name.clone());
                self.scan_arm_body(body);
                self.shadowed = saved;
            }
            _ => moves::children(e, &mut |c| self.scan_expr(c)),
        }
    }
}
