use crate::ast::*;
use crate::diag::{closest, Diag, Span};
use crate::lexer::{lex, lex_as, Tok, Token, KEYWORDS};
use crate::{msg, words};
use std::collections::HashSet;

pub struct Parser<'a> {
    toks: Vec<Token>,
    i: usize,
    pub next_id: Id,
    pub ds: &'a mut Vec<Diag>,
    depth: usize,
    loops: usize,
    public: HashSet<Id>,
    scope: Vec<String>,
    text: &'a str,
    base: usize,
    types: &'a HashSet<String>,
    roman: bool,
}
struct Stop;
type R<T> = Result<T, Stop>;
const MAX_DEPTH: usize = 120;
const MAX_LOOPS: usize = 10;
const MAX_CHAIN: usize = 500;

pub fn parse(src: &str, base: usize, next: &mut Id, public: &mut HashSet<Id>, names: &(HashSet<String>, HashSet<String>), ds: &mut Vec<Diag>) -> Vec<Item> {
    let mut toks = lex(src, base, ds);
    let swallowed = ds.iter().any(|d| d.code == "E0003" && d.span.hi == base + src.len());
    for i in 0..toks.len() {
        let Tok::Name(n) = &toks[i].t else { continue };
        let typed = matches!(toks.get(i + 1).map(|t| &t.t), Some(Tok::P(":")));
        if names.0.contains(n) && !typed {
            toks[i].t = Tok::Type(n.clone());
        } else if names.1.contains(n) {
            toks[i].t = Tok::Const(n.clone());
        }
    }
    let lexed = ds.len();
    let mut p = Parser { toks, i: 0, next_id: *next, ds, depth: 0, loops: 0, public: std::mem::take(public), scope: vec![], text: src, base, types: &names.0, roman: words::roman_mark(src).is_some() };
    let items = p.module();
    *next = p.next_id;
    *public = p.public;
    if swallowed {
        p.ds.truncate(lexed);
    }
    items
}

fn show(t: &Tok) -> String {
    match t {
        Tok::Name(s) | Tok::Type(s) | Tok::Const(s) => format!("`{s}`"),
        Tok::Int(n) => format!("`{n}`"),
        Tok::Float(n) => format!("`{n}`"),
        Tok::Str(..) | Tok::MStr(..) => "a text value".into(),
        Tok::Kw(k) | Tok::P(k) => format!("`{k}`"),
        Tok::Nl => "end of line".into(),
        Tok::Eof => "end of file".into(),
    }
}
fn show_hi(t: &Tok) -> String {
    match t {
        Tok::Str(..) | Tok::MStr(..) => "टेक्स्ट".into(),
        Tok::Nl => "लाइन का अंत".into(),
        Tok::Eof => "फ़ाइल का अंत".into(),
        t => show(t),
    }
}

impl<'a> Parser<'a> {
    fn t(&self) -> &Tok {
        &self.toks[self.i].t
    }
    fn at(&self, n: usize) -> &Tok {
        &self.toks[(self.i + n).min(self.toks.len() - 1)].t
    }
    fn span(&self) -> Span {
        self.toks[self.i].span
    }
    fn prev(&self) -> Span {
        self.toks[self.i.saturating_sub(1)].span
    }
    fn bump(&mut self) -> Token {
        let t = self.toks[self.i].clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }
    fn id(&mut self) -> Id {
        self.next_id += 1;
        self.next_id - 1
    }
    fn is(&self, p: &str) -> bool {
        matches!(self.t(), Tok::P(q) | Tok::Kw(q) if *q == p)
    }
    fn is_name(&self, w: &str) -> bool {
        matches!(self.t(), Tok::Name(n) if n == w)
    }
    fn eat(&mut self, p: &str) -> bool {
        let y = self.is(p);
        if y {
            self.bump();
        }
        y
    }
    fn unexpected<T>(&mut self, en: &str, hi: &str) -> R<T> {
        let (a, b) = (show(self.t()), show_hi(self.t()));
        let s = self.span();
        self.ds.push(Diag::new("E0010", s, msg!("expected {en}, found {a}", "यहाँ {hi} चाहिए था, मिला {b}")));
        Err(Stop)
    }
    fn declared(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for w in self.toks.windows(2) {
            if let (Tok::Kw("struct" | "enum" | "interface"), Tok::Type(n)) = (&w[0].t, &w[1].t) {
                out.insert(n.clone());
            }
        }
        out
    }
    fn on_new_line(&self) -> bool {
        let (a, b) = (self.prev().hi.saturating_sub(self.base), self.span().lo.saturating_sub(self.base));
        a <= b && self.text.get(a..b).is_some_and(|gap| gap.contains('\n'))
    }
    fn close(&mut self, open: Span, p: &'static str, items: bool) -> R<Span> {
        if self.is(p) {
            return Ok(self.bump().span);
        }
        let (a, b) = (show(self.t()), show_hi(self.t()));
        let s = self.span();
        let o = match p {
            ")" => "(",
            "]" => "[",
            _ => "{",
        };
        let mut d = Diag::new("E0010", s, msg!("expected `{p}`, found {a}", "यहाँ `{p}` चाहिए था, मिला {b}"));
        let value = matches!(self.t(), Tok::Name(_) | Tok::Type(_) | Tok::Const(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(..) | Tok::MStr(..));
        let fresh = matches!(self.t(), Tok::Kw("let" | "var" | "if" | "for" | "while" | "return" | "match" | "fn" | "fail" | "break" | "continue" | "else")) || *self.t() == Tok::Eof;
        let at = self.prev().hi;
        let lines = self.on_new_line() && (value || fresh);
        let comma = !lines && value && items && !matches!(self.toks[self.i.saturating_sub(1)].t, Tok::P(","));
        d = if lines || (!comma && !self.is(",")) {
            d.note(open, msg!("this `{o}` is never closed", "यह `{o}` बंद नहीं हुआ"))
        } else {
            d.note(open, msg!("this `{o}` starts here", "यह `{o}` यहाँ शुरू होता है"))
        };
        if lines {
            d = d.help(msg!("add `{p}` after the last item, before this line", "आख़िरी आइटम के बाद, इस लाइन से पहले `{p}` लगाएँ"));
        } else if comma {
            d = d.help(msg!("separate items with `,`", "आइटम `,` से अलग करें")).fix(Span::new(at, at), ",");
        }
        self.ds.push(d);
        Err(Stop)
    }
    fn expect(&mut self, p: &'static str) -> R<Span> {
        if self.is(p) {
            return Ok(self.bump().span);
        }
        self.unexpected(&format!("`{p}`"), &format!("`{p}`"))
    }
    fn mk(&mut self, span: Span, kind: EK) -> Expr {
        Expr { id: self.id(), span, kind }
    }
    fn deeper(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return self.too_deep();
        }
        Ok(())
    }
    fn body(&mut self) -> R<Block> {
        self.loops += 1;
        let r = if self.loops > MAX_LOOPS { self.too_deep() } else { self.block() };
        self.loops -= 1;
        r
    }
    fn chain(&mut self, n: &mut usize) -> R<()> {
        *n += 1;
        if *n > MAX_CHAIN { self.too_deep() } else { Ok(()) }
    }
    fn too_deep<T>(&mut self) -> R<T> {
        let s = self.span();
        if !self.ds.iter().any(|d| d.code == "E0008") {
            self.ds.push(Diag::new("E0008", s, msg!("this code is nested too deeply", "यह कोड बहुत ज़्यादा नेस्टेड है"))
                .help(msg!("move part of it into a separate function", "इसका कुछ हिस्सा अलग फ़ंक्शन में रखें")));
        }
        Err(Stop)
    }
    fn name(&mut self) -> R<Ident> {
        if let Tok::Name(n) = self.t().clone() {
            let span = self.bump().span;
            return Ok(Ident { name: n, span, id: self.id() });
        }
        if let Tok::Kw(k) = self.t().clone() {
            let s = self.span();
            self.ds.push(Diag::new("E0007", s, msg!("`{k}` is a reserved word and cannot be a name", "`{k}` आरक्षित शब्द है, इसे नाम नहीं बना सकते"))
                .help(msg!("try `{k}_`; `{k}` may be a keyword in English, Hindi, Sanskrit or Roman, see `pranish words --all`", "`{k}_` जैसा नाम रखें; `{k}` English, हिंदी, संस्कृत या Roman का keyword हो सकता है, देखें `pranish words --all`")));
            return Err(Stop);
        }
        self.unexpected("a lower_case name", "lower_case नाम")
    }
    fn type_name(&mut self) -> R<Ident> {
        match self.t().clone() {
            Tok::Type(n) => {
                let span = self.bump().span;
                Ok(Ident { name: n, span, id: self.id() })
            }
            Tok::Name(n) => {
                let s = self.bump().span;
                let camel: String = n.split('_').flat_map(|w| {
                    let mut letters = w.chars();
                    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters)
                }).collect();
                if camel != n {
                    self.ds.push(Diag::new("E0006", s, msg!("type names start with a capital letter: `{n}`", "टाइप का नाम बड़े अक्षर से शुरू होता है: `{n}`"))
                        .help(msg!("write `{camel}`", "`{camel}` लिखें")).fix(s, camel.clone()));
                }
                Ok(Ident { name: camel, span: s, id: self.id() })
            }
            Tok::Const(n) => {
                let s = self.bump().span;
                self.const_type(&n, s);
                Err(Stop)
            }
            _ => self.unexpected("a type name such as `User`", "`User` जैसा टाइप का नाम"),
        }
    }

    fn const_type(&mut self, n: &str, s: Span) {
        if !self.ds.iter().any(|d| d.code == "E0020") {
            self.ds.push(Diag::new("E0020", s, msg!("`{n}` looks like a constant, not a type", "`{n}` कॉन्स्टेंट जैसा दिखता है, टाइप जैसा नहीं"))
                .help(msg!("a type name needs a small letter too, like `Node` or `HttpError`", "टाइप के नाम में छोटा अक्षर भी चाहिए, जैसे `Node` या `HttpError`")));
        }
    }

    fn module(&mut self) -> Vec<Item> {
        let mut out = vec![];
        loop {
            while *self.t() == Tok::Nl {
                self.bump();
            }
            if *self.t() == Tok::Eof {
                return out;
            }
            self.depth = 0;
            self.scope.clear();
            let start = self.i;
            match self.item(&mut out) {
                Ok(()) => {
                    if !matches!(self.t(), Tok::Nl | Tok::Eof) {
                        let _: R<()> = self.unexpected("a new line after the declaration", "डिक्लेरेशन के बाद नई लाइन");
                        self.skip_item(start);
                    }
                }
                Err(Stop) => self.skip_item(start),
            }
        }
    }
    fn skip_item(&mut self, start: usize) {
        if self.i == start {
            self.bump();
        }
        loop {
            match self.t() {
                Tok::Eof => return,
                Tok::Nl if matches!(self.at(1), Tok::Kw("fn" | "struct" | "enum" | "const" | "test" | "import" | "impl" | "pub" | "interface" | "extern") | Tok::P("@")) => return,
                _ => {
                    self.bump();
                }
            }
        }
    }
    fn later(&mut self, s: Span, what: &str, ver: &str) {
        self.ds.push(Diag::new("E0900", s, msg!("{what} is part of the design but arrives in {ver}", "{what} डिज़ाइन में है, पर {ver} में आएगा")));
    }
    fn text(&mut self) -> R<(String, Span)> {
        let Tok::Str(_, s, _) = self.t().clone() else {
            let span = self.span();
            self.ds.push(Diag::new("E0010", span, msg!("expected text in double quotes here", "यहाँ \" \" के अंदर टेक्स्ट चाहिए")));
            return Err(Stop);
        };
        Ok((s, self.bump().span))
    }
    fn external(&mut self, out: &mut Vec<Item>) -> R<()> {
        self.bump();
        let (lang, at) = self.text()?;
        if lang != "C" {
            self.ds.push(Diag::new("E0010", at, msg!("only `extern \"C\"` is supported", "सिर्फ़ `extern \"C\"` चलता है")));
            return Err(Stop);
        }
        self.expect("{")?;
        let mut uses = vec![];
        loop {
            while *self.t() == Tok::Nl {
                self.bump();
            }
            if self.is("}") {
                break;
            }
            let kind = match self.t() {
                Tok::Name(n) if n == "header" => "header",
                Tok::Name(n) if n == "library" => "library",
                Tok::Name(n) if n == "source" => "source",
                _ => "",
            };
            if kind.is_empty() {
                let mut f = self.signature()?;
                f.c = true;
                out.push(Item::Fn(f));
            } else {
                self.bump();
                let (text, span) = self.text()?;
                uses.push((kind, text, span));
            }
        }
        self.expect("}")?;
        out.push(Item::Extern(uses));
        Ok(())
    }
    fn attrs(&mut self) -> R<Vec<Attr>> {
        let mut out = vec![];
        while self.is("@") {
            out.push(self.attr()?);
            while *self.t() == Tok::Nl {
                self.bump();
            }
        }
        Ok(out)
    }
    fn attr(&mut self) -> R<Attr> {
        let lo = self.expect("@")?;
        let name = self.name()?;
        let kind = match name.name.as_str() {
            "packed" => {
                if self.is("(") {
                    let s = self.span();
                    self.ds.push(Diag::new("E0164", s, msg!("`@packed` takes no arguments", "`@packed` में कोई आर्ग्युमेंट नहीं आता")));
                    return Err(Stop);
                }
                AttrKind::Packed
            }
            "bitfield" => {
                if self.is("(") {
                    let s = self.span();
                    self.ds.push(Diag::new("E0164", s, msg!("`@bitfield` takes no arguments", "`@bitfield` में कोई आर्ग्युमेंट नहीं आता")));
                    return Err(Stop);
                }
                AttrKind::Bitfield
            }
            "interrupt" => {
                if self.is("(") {
                    let s = self.span();
                    self.ds.push(Diag::new("E0164", s, msg!("`@interrupt` takes no arguments", "`@interrupt` में कोई आर्ग्युमेंट नहीं आता")));
                    return Err(Stop);
                }
                AttrKind::Interrupt
            }
            "no_mangle" => {
                if self.is("(") {
                    let s = self.span();
                    self.ds.push(Diag::new("E0164", s, msg!("`@no_mangle` takes no arguments", "`@no_mangle` में कोई आर्ग्युमेंट नहीं आता")));
                    return Err(Stop);
                }
                AttrKind::NoMangle
            }
            "align" => {
                self.expect("(")?;
                let n_span = self.span();
                let Tok::Int(n) = *self.t() else {
                    return self.unexpected("a power-of-two positive integer", "2 की घात वाला धनात्मक पूर्णांक");
                };
                self.bump();
                self.expect(")")?;
                if n == 0 || !n.is_power_of_two() {
                    self.ds.push(Diag::new("E0164", n_span, msg!("`@align` requires a positive power of 2, not `{n}`", "`@align` में 2 की घात वाला धनात्मक पूर्णांक चाहिए, `{n}` नहीं")));
                }
                AttrKind::Align(n)
            }
            "section" => {
                self.expect("(")?;
                let (s, sp) = self.text()?;
                self.expect(")")?;
                if s.is_empty() || s.contains('"') || s.contains('\\') || s.contains("${") || !s.is_ascii() {
                    self.ds.push(Diag::new("E0164", sp, msg!("`@section` needs a non-empty ASCII section name", "`@section` में खाली न होने वाला ASCII सेक्शन नाम चाहिए")));
                }
                AttrKind::Section(s)
            }
            other => {
                self.ds.push(Diag::new("E0164", name.span, msg!("unknown attribute `@{other}`", "अनजान एट्रिब्यूट `@{other}`"))
                    .help(msg!("known attributes: `@packed`, `@align(N)`, `@section(\"...\")`, `@interrupt`, `@no_mangle`", "मान्य एट्रिब्यूट: `@packed`, `@align(N)`, `@section(\"...\")`, `@interrupt`, `@no_mangle`")));
                if self.is("(") {
                    let _ = self.args();
                }
                return Err(Stop);
            }
        };
        Ok(Attr { kind, span: lo.to(self.prev()) })
    }
    fn item(&mut self, out: &mut Vec<Item>) -> R<()> {
        let mut attrs = self.attrs()?;
        let vis = self.eat("pub");
        attrs.extend(self.attrs()?);
        let from = out.len();
        self.decl(out, attrs)?;
        if vis {
            for it in &out[from..] {
                if let Item::Const(n, ..) | Item::Alias(n, ..) | Item::Struct(n, ..) | Item::Enum(n, ..) | Item::Interface(n, ..) | Item::Fn(Func { name: n, owner: None, .. }) = it {
                    self.public.insert(n.id);
                }
            }
        }
        Ok(())
    }
    fn decl(&mut self, out: &mut Vec<Item>, attrs: Vec<Attr>) -> R<()> {
        if !attrs.is_empty() && !matches!(self.t(), Tok::Kw("const" | "struct" | "fn")) {
            self.ds.push(Diag::new("E0164", attrs[0].span, msg!("attributes are only valid on `struct`, `fn` and `const`", "एट्रिब्यूट सिर्फ़ `struct`, `fn` और `const` पर लगते हैं")));
        }
        match self.t().clone() {
            Tok::Kw("import") => {
                let s = self.bump().span;
                let mut path = self.name()?.name;
                while self.eat(".") {
                    path += ".";
                    if let Tok::Type(n) = self.t().clone() {
                        self.bump();
                        path += &n;
                        break;
                    }
                    path += &self.name()?.name;
                }
                let s = s.to(self.prev());
                let alias = if self.eat("as") { Some(self.name()?) } else { None };
                out.push(Item::Import(path, alias, s));
            }
            Tok::Kw("const") => {
                self.bump();
                if self.is("fn") {
                    let mut f = self.func(None, &[])?;
                    f.is_const = true;
                    f.attrs = attrs;
                    self.scope.clear();
                    out.push(Item::Fn(f));
                    return Ok(());
                }
                let name = match self.t().clone() {
                    Tok::Const(n) => {
                        let span = self.bump().span;
                        Ident { name: n, span, id: self.id() }
                    }
                    Tok::Name(n) | Tok::Type(n) => {
                        let s = self.bump().span;
                        let u = n.to_uppercase();
                        self.ds.push(Diag::new("E0006", s, msg!("constants use UPPER_CASE: `{n}`", "कॉन्स्टेंट का नाम UPPER_CASE में लिखें: `{n}`"))
                            .help(msg!("write `{u}`", "`{u}` लिखें")).fix(s, u.clone()));
                        Ident { name: u, span: s, id: self.id() }
                    }
                    _ => return self.unexpected("an UPPER_CASE name", "UPPER_CASE नाम"),
                };
                self.expect(":")?;
                let ty = self.ty()?;
                self.expect("=")?;
                let e = self.expr()?;
                out.push(Item::Const(name, ty, e, attrs));
            }
            Tok::Kw("struct") => {
                self.bump();
                let name = self.type_name()?;
                let generics = self.generics()?;
                self.expect("{")?;
                let mut fs = vec![];
                while !self.is("}") {
                    let vis = self.eat("pub");
                    let n = self.name()?;
                    if vis {
                        self.public.insert(n.id);
                    }
                    self.expect(":")?;
                    fs.push((n, self.ty()?));
                    if !self.sep() {
                        break;
                    }
                }
                self.expect("}")?;
                out.push(Item::Struct(name, generics, fs, attrs));
            }
            Tok::Kw("enum") => {
                self.bump();
                let name = self.type_name()?;
                let generics = self.generics()?;
                self.expect("{")?;
                let mut vs = vec![];
                while !self.is("}") {
                    let n = self.type_name()?;
                    let mut ts = vec![];
                    if self.eat("(") {
                        ts.push(self.ty()?);
                        while self.eat(",") {
                            ts.push(self.ty()?);
                        }
                        self.expect(")")?;
                    }
                    vs.push((n, ts));
                    if !self.sep() {
                        break;
                    }
                }
                self.expect("}")?;
                out.push(Item::Enum(name, generics, vs));
            }
            Tok::Kw("impl") => {
                self.bump();
                let mut owner = match self.qualified() {
                    Some(n) => {
                        let span = self.bump().span;
                        Ident { name: n, span, id: self.id() }
                    }
                    None => self.type_name()?,
                };
                let mut iface = None;
                if self.eat("for") {
                    iface = Some(owner);
                    owner = self.type_name()?;
                }
                let args: Vec<Ident> = self.generics()?.into_iter().map(|g| g.name).collect();
                self.expect("{")?;
                let mut names = vec![];
                let mut assocs = vec![];
                while !self.is("}") {
                    while *self.t() == Tok::Nl {
                        self.bump();
                    }
                    if self.is("}") {
                        break;
                    }
                    if self.is_name("type") {
                        self.bump();
                        let aname = self.type_name()?;
                        self.expect("=")?;
                        let aty = self.ty()?;
                        assocs.push((aname, aty));
                        if *self.t() == Tok::Nl {
                            self.bump();
                        }
                        continue;
                    }
                    let mut fattrs = self.attrs()?;
                    let vis = self.eat("pub");
                    fattrs.extend(self.attrs()?);
                    let is_const = self.is("const") && matches!(self.at(1), Tok::Kw("fn"));
                    if is_const {
                        self.bump();
                    }
                    let mut f = self.func(Some(owner.clone()), &args)?;
                    f.is_const = is_const;
                    f.attrs = fattrs;
                    if vis || iface.is_some() {
                        self.public.insert(f.name.id);
                    }
                    names.push(f.name.clone());
                    out.push(Item::Fn(f));
                    if *self.t() == Tok::Nl {
                        self.bump();
                    }
                }
                self.expect("}")?;
                self.scope.clear();
                if let Some(iface) = iface {
                    out.push(Item::Impl(iface, owner, names, assocs));
                }
            }
            Tok::Kw("fn") => {
                let mut f = self.func(None, &[])?;
                f.attrs = attrs;
                self.scope.clear();
                out.push(Item::Fn(f));
            }
            Tok::Kw("test") => {
                self.bump();
                let Tok::Str(_, name, _) = self.t().clone() else {
                    return self.unexpected("the name of the test in quotes", "कोट में टेस्ट का नाम");
                };
                self.bump();
                let b = self.block()?;
                out.push(Item::Test(name, b));
            }
            Tok::Kw("interface") => {
                self.bump();
                let name = self.type_name()?;
                self.no_generics()?;
                self.expect("{")?;
                let mut assocs = vec![];
                let mut fs = vec![];
                loop {
                    while *self.t() == Tok::Nl {
                        self.bump();
                    }
                    if self.is("}") {
                        break;
                    }
                    if self.is_name("type") {
                        self.bump();
                        let aname = self.type_name()?;
                        assocs.push(aname);
                        continue;
                    }
                    let mut f = self.signature()?;
                    f.owner = Some(name.clone());
                    fs.push(f);
                }
                self.expect("}")?;
                out.push(Item::Interface(name, assocs, fs));
            }
            Tok::Kw("extern") => self.external(out)?,
            Tok::Name(n) if n == "type" && matches!(self.at(1), Tok::Type(_)) => {
                self.bump();
                let name = self.type_name()?;
                self.expect("=")?;
                let target = self.ty()?;
                out.push(Item::Alias(name, target));
            }
            Tok::Name(n) => {
                let s = self.span();
                let good = match n.as_str() {
                    "def" | "function" | "func" | "fun" | "void" => Some("fn".to_string()),
                    "class" | "type" => Some("struct".into()),
                    "use" | "include" | "from" | "using" => Some("import".into()),
                    _ => closest(&n, ["fn", "struct", "enum", "const", "test", "import", "impl"]),
                };
                let mut d = Diag::new("E0011", s, msg!("`{n}` cannot start a declaration", "`{n}` से कोई डिक्लेरेशन शुरू नहीं होता"));
                d = match good {
                    Some(g) => d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")).fix(s, g),
                    None => d.help(msg!("code that runs belongs inside `fn main() {{ ... }}`", "चलने वाला कोड `fn main() {{ ... }}` के अंदर लिखें")),
                };
                self.ds.push(d);
                return Err(Stop);
            }
            _ => {
                return self.unexpected("a declaration such as `fn` or `struct`", "`fn` या `struct` जैसा डिक्लेरेशन");
            }
        }
        Ok(())
    }
    fn sep(&mut self) -> bool {
        if *self.t() == Tok::Nl || self.is(",") {
            self.bump();
            return true;
        }
        false
    }
    fn no_generics(&mut self) -> R<()> {
        if self.is("<") {
            let s = self.span();
            self.later(s, "a generic type parameter", "v0.3");
            return Err(Stop);
        }
        Ok(())
    }
    fn generics(&mut self) -> R<Vec<Generic>> {
        let mut out = vec![];
        if !self.eat("<") {
            return Ok(out);
        }
        loop {
            let name = match self.t().clone() {
                Tok::Name(n) if words::native(&n) => {
                    let span = self.bump().span;
                    Ident { name: n, span, id: self.id() }
                }
                Tok::Const(n) | Tok::Type(n) => {
                    let span = self.bump().span;
                    Ident { name: n, span, id: self.id() }
                }
                _ => return self.unexpected("a type parameter such as `T`", "`T` जैसा टाइप पैरामीटर"),
            };
            self.scope.push(name.name.clone());
            let mut bounds = vec![];
            if self.eat(":") {
                loop {
                    bounds.push(match self.qualified() {
                        Some(n) => {
                            let span = self.bump().span;
                            Ident { name: n, span, id: self.id() }
                        }
                        None => self.type_name()?,
                    });
                    if !self.eat("+") {
                        break;
                    }
                }
            }
            out.push(Generic { name, bounds });
            if !self.eat(",") {
                break;
            }
        }
        self.close_angle()?;
        Ok(out)
    }
    fn close_angle(&mut self) -> R<()> {
        if self.is(">>") {
            let i = self.i;
            self.toks[i].t = Tok::P(">");
            self.toks[i].span.lo += 1;
        } else {
            self.expect(">")?;
        }
        Ok(())
    }
    fn func(&mut self, owner: Option<Ident>, owner_args: &[Ident]) -> R<Func> {
        self.scope = owner_args.iter().map(|a| a.name.clone()).collect();
        let mut f = self.signature()?;
        f.owner = owner;
        f.owner_args = owner_args.to_vec();
        f.body = self.block()?;
        Ok(f)
    }
    fn signature(&mut self) -> R<Func> {
        self.expect("fn")?;
        let name = self.name()?;
        let generics = self.generics()?;
        let open = self.expect("(")?;
        let mut params = vec![];
        while !self.is(")") {
            let mode = self.mode();
            if self.is("self") {
                let span = self.bump().span;
                let id = self.id();
                params.push(Param { mode, name: Ident { name: "self".into(), span, id }, ty: None });
            } else {
                let n = self.name()?;
                if !self.is(":") {
                    let s = n.span;
                    self.ds.push(Diag::new("E0012", s, msg!("parameter `{0}` needs a type", "पैरामीटर `{0}` का टाइप लिखना ज़रूरी है", n.name))
                        .help(msg!("for example `{0}: i64`", "जैसे `{0}: i64`", n.name)));
                    return Err(Stop);
                }
                self.bump();
                let ty = self.ty()?;
                params.push(Param { mode, name: n, ty: Some(ty) });
            }
            if !self.eat(",") {
                break;
            }
        }
        self.close(open, ")", true)?;
        let ret = if self.eat("->") {
            Some(self.ty()?)
        } else {
            if self.is(":") || (!self.is_name("needs") && matches!(self.t(), Tok::Name(_) | Tok::Type(_))) {
                let s = self.span();
                self.ds.push(Diag::new("E0010", s, msg!("write the return type after `->`", "रिटर्न टाइप `->` के बाद लिखें")).fix(Span::new(s.lo, s.lo), "-> "));
                self.eat(":");
                Some(self.ty()?)
            } else {
                None
            }
        };
        let mut fails = Fails::No;
        if self.is("fails") {
            let s = self.bump().span;
            if matches!((self.t(), self.at(1)), (Tok::Type(_), _) | (Tok::Name(_), Tok::P("."))) {
                let mut v = vec![self.ty()?];
                while self.eat("|") {
                    v.push(self.ty()?);
                }
                fails = Fails::Set(v);
            } else {
                fails = Fails::Any(s);
            }
        }
        let mut needs = None;
        if self.is_name("needs") {
            self.bump();
            let mut caps = vec![];
            loop {
                let cap = match self.t().clone() {
                    Tok::Type(n) | Tok::Name(n) => {
                        let span = self.bump().span;
                        if !matches!(n.as_str(), "Fs" | "Net" | "Env" | "Proc" | "Ffi" | "Pure") {
                            self.ds.push(Diag::new("E0170", span, msg!("unknown capability `{n}`", "अनजान क्षमता `{n}`"))
                                .help(msg!("valid capabilities are `Fs`, `Net`, `Env`, `Proc`, `Ffi`, `Pure`", "मान्य क्षमताएँ हैं: `Fs`, `Net`, `Env`, `Proc`, `Ffi`, `Pure`")));
                        }
                        Ident { name: n, span, id: self.id() }
                    }
                    _ => return self.unexpected("a capability such as `Fs`, `Net`, `Env`, `Proc`, or `Pure`", "`Fs`, `Net`, `Env`, `Proc`, या `Pure` जैसी क्षमता"),
                };
                caps.push(cap);
                if !self.eat(",") {
                    break;
                }
            }
            if caps.len() > 1 {
                if let Some(pure) = caps.iter().find(|c| c.name == "Pure") {
                    self.ds.push(Diag::new("E0170", pure.span, msg!("`Pure` cannot be combined with other capabilities", "`Pure` को अन्य क्षमताओं के साथ नहीं लिखा जा सकता"))
                        .help(msg!("use `needs Pure` alone, or list only the needed capabilities", "अकेले `needs Pure` लिखें, या केवल ज़रूरी क्षमताएँ लिखें")));
                }
            }
            needs = Some(caps);
        }
        let body = Block { stmts: vec![], span: name.span };
        Ok(Func { name, owner: None, owner_args: vec![], generics, params, ret, fails, needs, body, c: false, is_const: false, attrs: vec![] })
    }
    fn mode(&mut self) -> Mode {
        if self.eat("mut") {
            Mode::Mut
        } else if self.eat("take") {
            Mode::Take
        } else {
            Mode::Read
        }
    }
    fn ty(&mut self) -> R<TyExpr> {
        self.deeper()?;
        let mut t = match self.t().clone() {
            Tok::P("[") => {
                self.bump();
                let t = self.ty()?;
                if self.eat(";") {
                    let n_span = self.span();
                    let neg = self.eat("-");
                    let Tok::Int(n) = *self.t() else {
                        return self.unexpected("a whole number from 1 to 4096", "1 से 4096 तक की पूरी संख्या");
                    };
                    let n_hi = self.bump().span;
                    self.expect("]")?;
                    let count = if neg { -(n as i128) } else { n as i128 };
                    TyExpr::Array(Box::new(t), count, n_span.to(n_hi))
                } else {
                    self.expect("]")?;
                    TyExpr::List(Box::new(t))
                }
            }
            Tok::Name(n) | Tok::Type(n) => {
                let mut s = self.bump().span;
                if n == "Map" && self.eat("<") {
                    let k = self.ty()?;
                    self.expect(",")?;
                    let v = self.ty()?;
                    if self.is(">>") {
                        let i = self.i;
                        self.toks[i].t = Tok::P(">");
                        self.toks[i].span.lo += 1;
                    } else {
                        self.expect(">")?;
                    }
                    TyExpr::Map(Box::new(k), Box::new(v), s.to(self.prev()))
                } else if n != "Map" && self.eat("<") {
                    let mut args = vec![self.ty()?];
                    while self.eat(",") {
                        args.push(self.ty()?);
                    }
                    self.close_angle()?;
                    TyExpr::Of(n, args, s.to(self.prev()))
                } else {
                    let mut n = n;
                    if let (true, Tok::Type(t)) = (self.is("."), self.at(1).clone()) {
                        self.bump();
                        s = s.to(self.bump().span);
                        n = format!("{n}.{t}");
                    }
                    if self.eat("<") {
                        let mut args = vec![self.ty()?];
                        while self.eat(",") {
                            args.push(self.ty()?);
                        }
                        self.close_angle()?;
                        TyExpr::Of(n, args, s.to(self.prev()))
                    } else {
                        TyExpr::Name(n, s)
                    }
                }
            }
            Tok::Const(n) => {
                let mut s = self.bump().span;
                if !self.scope.contains(&n) {
                    self.const_type(&n, s);
                }
                let mut n = n;
                if let (true, Tok::Type(t)) = (self.is("."), self.at(1).clone()) {
                    self.bump();
                    s = s.to(self.bump().span);
                    n = format!("{n}.{t}");
                }
                TyExpr::Name(n, s)
            }
            Tok::Kw("fn") => {
                self.bump();
                self.expect("(")?;
                let mut params = vec![];
                while !self.is(")") {
                    params.push(self.ty()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
                let ret = if self.eat("->") { Some(Box::new(self.ty()?)) } else { None };
                TyExpr::Fn(params, ret)
            }
            Tok::P("*") => {
                let s = self.span();
                self.later(s, "the type form `*...`", "v0.3");
                return Err(Stop);
            }
            Tok::P("(") => {
                let s = self.bump().span;
                let mut ts = vec![];
                if !self.is(")") {
                    ts.push(self.ty()?);
                    while self.eat(",") {
                        ts.push(self.ty()?);
                    }
                }
                let hi = self.expect(")")?;
                let span = s.to(hi);
                if ts.len() < 2 {
                    self.ds.push(Diag::new("E0123", span, msg!("a tuple type needs at least two types, like `(i64, str)`", "टपल टाइप में कम से कम दो टाइप चाहिए, जैसे `(i64, str)`")));
                }
                TyExpr::Tuple(ts)
            }
            _ => return self.unexpected("a type such as `i64` or `str`", "`i64` या `str` जैसा टाइप"),
        };
        if self.eat("?") {
            t = TyExpr::Opt(Box::new(t));
        }
        self.depth -= 1;
        Ok(t)
    }

    fn block(&mut self) -> R<Block> {
        self.deeper()?;
        let lo = self.expect("{")?;
        let mut stmts = vec![];
        loop {
            while *self.t() == Tok::Nl {
                self.bump();
            }
            if self.is("}") {
                let hi = self.bump().span;
                self.depth -= 1;
                return Ok(Block { stmts, span: lo.to(hi) });
            }
            if *self.t() == Tok::Eof {
                let s = self.span();
                self.ds.push(Diag::new("E0009", s, msg!("a `}}` is missing", "एक `}}` कम है"))
                    .note(lo, msg!("this block was never closed", "यह ब्लॉक बंद नहीं हुआ")));
                return Err(Stop);
            }
            let (start, depth) = (self.i, self.depth);
            let r = self.stmt();
            let bad = match r {
                Ok(s) => {
                    stmts.push(s);
                    let ok = matches!(self.t(), Tok::Nl | Tok::Eof) || self.is("}");
                    if !ok {
                        self.junk_after_stmt();
                    }
                    !ok
                }
                Err(Stop) => true,
            };
            if bad {
                self.depth = depth;
                self.skip_stmt(start);
                if *self.t() == Tok::Eof {
                    return Err(Stop);
                }
            }
        }
    }
    fn junk_after_stmt(&mut self) {
        let s = self.span();
        let prev_name = match &self.toks[self.i - 1].t {
            Tok::Name(n) => Some(n.clone()),
            _ => None,
        };
        if let Some(n) = prev_name {
            let g = match n.as_str() {
                "elif" | "elsif" => Some("else if".to_string()),
                "const" | "auto" | "int" | "string" => Some("let".into()),
                "function" | "def" => Some("fn".into()),
                "throw" | "raise" => Some("fail".into()),
                _ => closest(&n, KEYWORDS.iter().copied()),
            };
            if let Some(g) = g {
                let ps = self.toks[self.i - 1].span;
                self.ds.push(Diag::new("E0011", ps, msg!("`{n}` is not valid at this position", "`{n}` यहाँ समझ नहीं आया"))
                    .help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")).fix(ps, g));
                return;
            }
        }
        if self.is("<") || matches!(self.t(), Tok::P("==" | "!=" | ">" | "<=" | ">=")) {
            self.ds.push(Diag::new("E0013", s, msg!("comparisons cannot be chained", "तुलनाओं को एक साथ नहीं जोड़ सकते"))
                .help(msg!("write `a < b and b < c`", "`a < b and b < c` लिखें")));
            return;
        }
        let _: R<()> = self.unexpected("a new line", "नई लाइन");
    }
    fn skip_stmt(&mut self, start: usize) {
        let mut depth = 0i32;
        for k in start..self.i {
            match self.toks[k].t {
                Tok::P("{") => depth += 1,
                Tok::P("}") => depth -= 1,
                _ => {}
            }
        }
        loop {
            match self.t() {
                Tok::Eof => return,
                Tok::Nl if depth <= 0 => return,
                Tok::P("}") if depth <= 0 => return,
                Tok::P("{") => depth += 1,
                Tok::P("}") => depth -= 1,
                _ => {}
            }
            self.bump();
        }
    }
    fn stmt(&mut self) -> R<Stmt> {
        let lo = self.span();
        let kind = match self.t().clone() {
            Tok::Kw(k @ ("let" | "var")) => {
                self.bump();
                if self.is("mut") {
                    let s = self.span();
                    self.ds.push(Diag::new("E0011", s, msg!("use `var` for a variable that changes", "बदलने वाले वेरिएबल के लिए `var` लिखें")).fix(lo.to(s), "var"));
                    self.bump();
                }
                let target = self.target()?;
                let ty = if self.eat(":") { Some(self.ty()?) } else { None };
                if !self.is("=") && matches!(self.t(), Tok::Nl) {
                    let s = target.span();
                    let n = match &target {
                        Target::One(n) => n.name.clone(),
                        Target::Tuple(..) => "(a, b)".into(),
                    };
                    self.ds.push(Diag::new("E0014", s, msg!("`{n}` needs a starting value", "`{n}` को शुरुआती वैल्यू देनी होगी"))
                        .help(msg!("for example `{k} {n} = 0`", "जैसे `{k} {n} = 0`")));
                    return Err(Stop);
                }
                self.expect("=")?;
                let value = self.expr()?;
                let handler = if self.eat("catch") {
                    let n = self.name()?;
                    Some(Handler::Catch(n, self.block()?))
                } else if self.eat("else") {
                    Some(Handler::Else(self.block()?))
                } else {
                    None
                };
                SK::Let { mutable: k == "var", target, ty, value, handler }
            }
            Tok::Kw("return") => {
                self.bump();
                if matches!(self.t(), Tok::Nl | Tok::Eof) || self.is("}") {
                    SK::Return(None)
                } else {
                    SK::Return(Some(self.expr()?))
                }
            }
            Tok::Kw("fail") => {
                self.bump();
                SK::Fail(self.expr()?)
            }
            Tok::Kw("break") => {
                self.bump();
                SK::Break
            }
            Tok::Kw("continue") => {
                self.bump();
                SK::Continue
            }
            Tok::Kw("if") => return self.if_stmt(),
            Tok::Kw("while") => {
                self.bump();
                if self.eat("let") {
                    let (name, value) = self.let_some()?;
                    let some = self.body()?;
                    let span = some.span;
                    let stop = Block { stmts: vec![Stmt { span, kind: SK::Break }], span };
                    let pick = self.some_or(name, value, some, stop);
                    let always = self.mk(span, EK::Bool(true));
                    SK::While(always, Block { stmts: vec![pick], span })
                } else {
                    let c = self.expr()?;
                    SK::While(c, self.body()?)
                }
            }
            Tok::Kw("for") => {
                self.bump();
                let n = self.name()?;
                let second = if self.eat(",") { Some(self.name()?) } else { None };
                self.expect("in")?;
                let e = self.expr()?;
                SK::For(n, second, e, self.body()?)
            }
            Tok::Kw("assert") => {
                self.bump();
                let e = self.expr()?;
                let p = if self.eat("fails") { Some(self.pat()?) } else { None };
                SK::Assert(e, p)
            }
            Tok::Kw("unsafe") => {
                self.bump();
                SK::Unsafe(self.body()?)
            }
            Tok::Kw("scope") => {
                self.bump();
                SK::Scope(self.body()?)
            }
            Tok::Kw("arena") => {
                self.bump();
                let n = self.name()?;
                SK::Arena(n, self.body()?)
            }
            Tok::Kw("defer") => {
                self.bump();
                if self.is("{") {
                    SK::Defer(self.block()?)
                } else {
                    let s = self.stmt()?;
                    let span = s.span;
                    SK::Defer(Block { stmts: vec![s], span })
                }
            }
            _ => {
                let e = self.expr()?;
                let op = match self.t() {
                    Tok::P("=") => Some(None),
                    Tok::P("+=") => Some(Some("+")),
                    Tok::P("-=") => Some(Some("-")),
                    Tok::P("*=") => Some(Some("*")),
                    Tok::P("/=") => Some(Some("/")),
                    _ => None,
                };
                if let Some(op) = op {
                    self.bump();
                    SK::Assign(e, op, self.expr()?)
                } else {
                    if self.is(":") && matches!(self.at(1), Tok::P("=")) {
                        let s = self.span();
                        self.ds.push(Diag::new("E0011", s, msg!("use `let name = value` to make a variable", "वेरिएबल बनाने के लिए `let name = value` लिखें")));
                        return Err(Stop);
                    }
                    if self.eat("catch") {
                        let n = self.name()?;
                        SK::Try(e, n, self.body()?)
                    } else {
                        SK::Expr(e)
                    }
                }
            }
        };
        Ok(Stmt { span: lo.to(self.prev()), kind })
    }
    fn if_stmt(&mut self) -> R<Stmt> {
        self.deeper()?;
        let lo = self.expect("if")?;
        if self.eat("let") {
            return self.if_let(lo);
        }
        let mut c = self.expr()?;
        if self.is("=") {
            let s = self.span();
            self.ds.push(Diag::new("E0016", s, msg!("`=` sets a value; use `==` to compare", "`=` वैल्यू रखता है; तुलना के लिए `==` लिखें")).fix(s, "=="));
            self.bump();
            let r = self.expr()?;
            c = self.mk(c.span.to(r.span), EK::Bin("==", Box::new(c), Box::new(r)));
        }
        let b = self.block()?;
        if *self.t() == Tok::Nl && matches!(self.at(1), Tok::Kw("else")) {
            let s = self.toks[self.i + 1].span;
            self.ds.push(Diag::new("E0017", s, msg!("`else` must be on the same line as `}}`", "`else` उसी लाइन में लिखें जिसमें `}}` है")).fix(Span::new(b.span.hi, s.hi), " else"));
            self.bump();
        }
        let e = if self.eat("else") {
            if self.is("if") {
                Some(Box::new(self.if_stmt()?))
            } else {
                let b = self.block()?;
                Some(Box::new(Stmt { span: b.span, kind: SK::Block(b) }))
            }
        } else {
            None
        };
        self.depth -= 1;
        Ok(Stmt { span: lo.to(self.prev()), kind: SK::If(c, b, e) })
    }

    fn let_some(&mut self) -> R<(Ident, Expr)> {
        let n = self.name()?;
        self.expect("=")?;
        Ok((n, self.expr()?))
    }

    fn some_or(&mut self, name: Ident, value: Expr, some: Block, none: Block) -> Stmt {
        let span = value.span;
        let arm = |kind: PK, body: Block| Arm { pats: vec![Pat { span: name.span, kind }], guard: None, span: body.span, body: ArmBody::Block(body) };
        let word = Ident { name: "Some".into(), span: name.span, id: self.id() };
        let bound = Pat { span: name.span, kind: PK::Bind(name.clone()) };
        let arms = vec![arm(PK::Variant(None, word, vec![bound]), some), arm(PK::Any, none)];
        let m = self.mk(span, EK::Match(Box::new(value), arms));
        Stmt { span, kind: SK::Expr(m) }
    }

    fn if_let(&mut self, lo: Span) -> R<Stmt> {
        let (name, value) = self.let_some()?;
        let some = self.block()?;
        let none = if !self.eat("else") {
            Block { stmts: vec![], span: some.span }
        } else if self.is("if") {
            let s = self.if_stmt()?;
            Block { span: s.span, stmts: vec![s] }
        } else {
            self.block()?
        };
        self.depth -= 1;
        let mut s = self.some_or(name, value, some, none);
        s.span = lo.to(self.prev());
        Ok(s)
    }

    fn if_value(&mut self) -> R<EK> {
        self.deeper()?;
        self.expect("if")?;
        let cond = self.expr()?;
        let yes = self.branch()?;
        if !self.eat("else") {
            return self.unexpected("`else`, because this `if` must give a value", "`else`, क्योंकि इस `if` को वैल्यू देनी है");
        }
        let no = if self.is("if") {
            let s = self.span();
            let k = self.if_value()?;
            self.mk(s.to(self.prev()), k)
        } else {
            self.branch()?
        };
        self.depth -= 1;
        let test = cond.span;
        let arm = |kind, body: Expr| Arm { pats: vec![Pat { span: test, kind }], guard: None, span: body.span, body: ArmBody::Expr(body) };
        Ok(EK::Match(Box::new(cond), vec![arm(PK::Then, yes), arm(PK::Any, no)]))
    }
    fn branch(&mut self) -> R<Expr> {
        self.expect("{")?;
        while *self.t() == Tok::Nl {
            self.bump();
        }
        let value = self.expr()?;
        while *self.t() == Tok::Nl {
            self.bump();
        }
        self.expect("}")?;
        Ok(value)
    }

    fn expr(&mut self) -> R<Expr> {
        self.deeper()?;
        let e = match self.t() {
            Tok::Kw("spawn") => {
                let s = self.bump().span;
                let task = if self.is("{") {
                    let body = self.body()?;
                    let span = s.to(body.span);
                    self.mk(span, EK::Lambda(vec![], None, Box::new(ArmBody::Block(body))))
                } else {
                    self.or()?
                };
                Ok(self.mk(s.to(task.span), EK::Spawn(Box::new(task))))
            }
            _ => self.or(),
        }?;
        self.depth -= 1;
        Ok(e)
    }
    fn or(&mut self) -> R<Expr> {
        let (mut l, mut n) = (self.and()?, 0);
        while self.eat("or") {
            self.chain(&mut n)?;
            let r = self.and()?;
            l = self.mk(l.span.to(r.span), EK::Or(Box::new(l), Box::new(r)));
        }
        Ok(l)
    }
    fn and(&mut self) -> R<Expr> {
        let (mut l, mut n) = (self.not()?, 0);
        while self.eat("and") {
            self.chain(&mut n)?;
            let r = self.not()?;
            l = self.mk(l.span.to(r.span), EK::And(Box::new(l), Box::new(r)));
        }
        Ok(l)
    }
    fn not(&mut self) -> R<Expr> {
        if self.is("not") {
            self.deeper()?;
            let s = self.bump().span;
            let e = self.not()?;
            self.depth -= 1;
            return Ok(self.mk(s.to(e.span), EK::Not(Box::new(e))));
        }
        let l = self.coalesce()?;
        if let Tok::P(op @ ("==" | "!=" | "<" | "<=" | ">" | ">=")) = self.t().clone() {
            self.bump();
            let r = self.coalesce()?;
            return Ok(self.mk(l.span.to(r.span), EK::Bin(op, Box::new(l), Box::new(r))));
        }
        Ok(l)
    }
    fn coalesce(&mut self) -> R<Expr> {
        let l = self.range()?;
        if self.eat("??") {
            self.deeper()?;
            let r = self.coalesce()?;
            self.depth -= 1;
            return Ok(self.mk(l.span.to(r.span), EK::Coalesce(Box::new(l), Box::new(r))));
        }
        Ok(l)
    }
    fn range(&mut self) -> R<Expr> {
        let l = self.sum()?;
        if self.eat("..") {
            let r = self.sum()?;
            return Ok(self.mk(l.span.to(r.span), EK::Range(Box::new(l), Box::new(r))));
        }
        Ok(l)
    }
    fn sum(&mut self) -> R<Expr> {
        let (mut l, mut n) = (self.product()?, 0);
        while let Tok::P(op @ ("+" | "-" | "+%" | "-%" | "+|" | "-|" | "|" | "^")) = self.t().clone() {
            self.chain(&mut n)?;
            let s = self.bump().span;
            if matches!((op, self.t()), ("+", Tok::P("+"))) {
                self.ds.push(Diag::new("E0011", s, msg!("Pranish has no `++`", "Pranish में `++` नहीं है")).help(msg!("write `x += 1`", "`x += 1` लिखें")));
                return Err(Stop);
            }
            let r = self.product()?;
            l = self.mk(l.span.to(r.span), EK::Bin(op, Box::new(l), Box::new(r)));
        }
        Ok(l)
    }
    fn product(&mut self) -> R<Expr> {
        let (mut l, mut n) = (self.cast()?, 0);
        while let Tok::P(op @ ("*" | "/" | "%" | "*%" | "&" | "<<" | ">>")) = self.t().clone() {
            self.chain(&mut n)?;
            self.bump();
            let r = self.cast()?;
            l = self.mk(l.span.to(r.span), EK::Bin(op, Box::new(l), Box::new(r)));
        }
        Ok(l)
    }
    fn cast(&mut self) -> R<Expr> {
        let (mut e, mut n) = (self.unary()?, 0);
        while self.eat("as") {
            self.chain(&mut n)?;
            let t = self.name()?;
            e = self.mk(e.span.to(t.span), EK::Cast(Box::new(e), t.name));
        }
        Ok(e)
    }
    fn unary(&mut self) -> R<Expr> {
        if self.is("-") || self.is("~") {
            self.deeper()?;
            let t = self.bump();
            let e = self.unary()?;
            self.depth -= 1;
            let s = t.span.to(e.span);
            let k = if t.t == Tok::P("-") { EK::Neg(Box::new(e)) } else { EK::BitNot(Box::new(e)) };
            return Ok(self.mk(s, k));
        }
        self.postfix()
    }
    fn args(&mut self) -> R<Vec<Arg>> {
        let open = self.expect("(")?;
        let mut v = vec![];
        while !self.is(")") {
            if matches!(self.t(), Tok::Name(_)) && matches!(self.at(1), Tok::P(":")) {
                let s = self.span();
                self.later(s, "a named argument", "v0.3");
                return Err(Stop);
            }
            let mode = self.mode();
            let expr = self.expr()?;
            v.push(Arg { mode, expr });
            if !self.eat(",") {
                break;
            }
        }
        self.close(open, ")", true)?;
        Ok(v)
    }
    fn looks_like_ty_call(&self) -> bool {
        if !self.is("<") {
            return false;
        }
        let mut depth = 1i32;
        let mut j = self.i + 1;
        while j < self.toks.len() {
            match &self.toks[j].t {
                Tok::P("<") => depth += 1,
                Tok::P(">") => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(self.toks.get(j + 1).map(|t| &t.t), Some(Tok::P("(")));
                    }
                }
                Tok::P(">>") => {
                    depth -= 2;
                    if depth <= 0 {
                        return depth == 0 && matches!(self.toks.get(j + 1).map(|t| &t.t), Some(Tok::P("(")));
                    }
                }
                Tok::Name(_) | Tok::Type(_) | Tok::Const(_) | Tok::Int(_) | Tok::Kw("fn") => {}
                Tok::P(p) if matches!(*p, "[" | "]" | "(" | ")" | "," | ":" | "+" | "." | "?" | ";" | "->") => {}
                _ => return false,
            }
            j += 1;
        }
        false
    }
    fn asm_call(&mut self, e: Expr) -> R<Expr> {
        self.bump();
        if self.is(")") {
            let hi = self.bump().span;
            return Ok(self.mk(e.span.to(hi), EK::Call(Box::new(e), vec![])));
        }
        let mode = self.mode();
        let first = self.expr()?;
        if !self.eat(",") {
            let hi = self.expect(")")?;
            return Ok(self.mk(e.span.to(hi), EK::Call(Box::new(e), vec![Arg { mode, expr: first }])));
        }
        let mut ops = vec![];
        while !self.is(")") {
            let (op_lo, kind) = match self.t().clone() {
                Tok::Kw("in") => (self.bump().span, AsmKind::In),
                Tok::Name(ref n) if n == "out" => (self.bump().span, AsmKind::Out),
                Tok::Name(ref n) if n == "inout" => (self.bump().span, AsmKind::InOut),
                Tok::Name(ref n) if n == "clobber" => (self.bump().span, AsmKind::Clobber),
                _ => return self.unexpected("`in`, `out`, `inout`, or `clobber`", "`in`, `out`, `inout`, या `clobber`"),
            };
            self.expect("(")?;
            let reg = self.expr()?;
            let expr = if kind == AsmKind::Clobber {
                None
            } else {
                self.expect(",")?;
                Some(self.expr()?)
            };
            let op_hi = self.expect(")")?;
            ops.push(AsmOp { kind, reg, expr, span: op_lo.to(op_hi) });
            if !self.eat(",") {
                break;
            }
        }
        let hi = self.expect(")")?;
        Ok(self.mk(e.span.to(hi), EK::Asm(Box::new(first), ops)))
    }
    fn postfix(&mut self) -> R<Expr> {
        let (mut e, mut links) = (self.primary()?, 0);
        loop {
            self.chain(&mut links)?;
            match self.t() {
                Tok::P("<") if matches!(e.kind, EK::Name(_) | EK::Field(..) | EK::Static(..)) && self.looks_like_ty_call() => {
                    self.bump();
                    let mut targs = vec![self.ty()?];
                    while self.eat(",") {
                        targs.push(self.ty()?);
                    }
                    self.close_angle()?;
                    let a = self.args()?;
                    let s = e.span.to(self.prev());
                    e = self.mk(s, EK::TyCall(Box::new(e), targs, a));
                }
                Tok::P("(") => {
                    if let EK::Name(ref n) = e.kind {
                        let is_lit_next = matches!(self.at(1), Tok::Int(_) | Tok::Float(_) | Tok::Str(..) | Tok::MStr(..) | Tok::Kw("true" | "false"));
                        if n == "asm" {
                            e = self.asm_call(e)?;
                            continue;
                        }
                        if n == "offset_of" && !matches!(self.at(1), Tok::P(")")) && !is_lit_next {
                            self.bump();
                            let t = self.ty()?;
                            self.expect(",")?;
                            let f = self.expr()?;
                            let hi = self.expect(")")?;
                            e = self.mk(e.span.to(hi), EK::TyCall(Box::new(e), vec![t], vec![Arg { mode: Mode::Read, expr: f }]));
                            continue;
                        }
                        if matches!(n.as_str(), "size_of" | "align_of") && !matches!(self.at(1), Tok::P(")")) && !is_lit_next {
                            self.bump();
                            let t = self.ty()?;
                            let hi = self.expect(")")?;
                            e = self.mk(e.span.to(hi), EK::TyCall(Box::new(e), vec![t], vec![]));
                            continue;
                        }
                    }
                    let a = self.args()?;
                    let s = e.span.to(self.prev());
                    e = match e.kind {
                        EK::Variant(t, n, None) => self.mk(s, EK::Variant(t, n, Some(a))),
                        _ => self.mk(s, EK::Call(Box::new(e), a)),
                    };
                }
                Tok::P("[") => {
                    let open = self.bump().span;
                    let i = self.expr()?;
                    let hi = self.close(open, "]", false)?;
                    e = self.mk(e.span.to(hi), EK::Index(Box::new(e), Box::new(i)));
                }
                Tok::P(".") => {
                    self.bump();
                    let n = if let Tok::Kw(k) = self.t().clone() {
                        let span = self.bump().span;
                        Ident { name: k.into(), span, id: self.id() }
                    } else if let Tok::Const(c) = self.t().clone() {
                        let span = self.bump().span;
                        Ident { name: c, span, id: self.id() }
                    } else if let Tok::Int(i) = *self.t() {
                        let span = self.bump().span;
                        Ident { name: i.to_string(), span, id: self.id() }
                    } else {
                        self.name()?
                    };
                    if n.name == "with" && self.is("(") && matches!(self.at(1), Tok::Kw("fn")) && matches!(self.at(2), Tok::P("(")) && matches!(self.at(3), Tok::Kw("mut")) {
                        for _ in 0..4 {
                            self.bump();
                        }
                        let value = self.name()?;
                        self.expect(")")?;
                        let body = if self.eat("=>") && !self.is("{") { ArmBody::Expr(self.expr()?) } else { ArmBody::Block(self.body()?) };
                        let hi = self.expect(")")?;
                        e = self.mk(e.span.to(hi), EK::With(Box::new(e), value, Box::new(body)));
                        continue;
                    }
                    e = self.mk(e.span.to(n.span), EK::Field(Box::new(e), n));
                }
                Tok::P("?") => {
                    let s = self.bump().span;
                    e = self.mk(e.span.to(s), EK::Try(Box::new(e)));
                }
                _ => return Ok(e),
            }
        }
    }
    fn qualified(&mut self) -> Option<String> {
        let (Tok::Name(m), Tok::P("."), Tok::Type(t)) = (self.t().clone(), self.at(1).clone(), self.at(2).clone()) else { return None };
        self.bump();
        self.bump();
        Some(format!("{m}.{t}"))
    }
    fn primary(&mut self) -> R<Expr> {
        let mut s = self.span();
        let mut first = self.t().clone();
        if let Some(n) = self.qualified() {
            s = s.to(self.span());
            first = Tok::Type(n);
        }
        let k = match first {
            Tok::Int(n) => {
                self.bump();
                EK::Int(n)
            }
            Tok::Float(n) => {
                self.bump();
                EK::Float(n)
            }
            Tok::Kw(k @ ("true" | "false")) => {
                self.bump();
                EK::Bool(k == "true")
            }
            Tok::Kw("self") => {
                self.bump();
                EK::Name("self".into())
            }
            Tok::Str(pre, raw, at) => {
                self.bump();
                if !pre.is_empty() && pre != "sql" && pre != "html" {
                    self.later(s, &format!("`{pre}\"...\"` text"), "v0.3");
                    return Err(Stop);
                }
                let parts = self.parts(&raw, at);
                if pre == "sql" { EK::Sql(parts) } else if pre == "html" { EK::Html(parts) } else { EK::Str(parts) }
            }
            Tok::MStr(pre, segs) => {
                self.bump();
                if !pre.is_empty() && pre != "sql" && pre != "html" {
                    self.later(s, &format!("`{pre}\"...\"` text"), "v0.3");
                    return Err(Stop);
                }
                let parts = self.parts_multi(&segs);
                if pre == "sql" { EK::Sql(parts) } else if pre == "html" { EK::Html(parts) } else { EK::Str(parts) }
            }
            Tok::Name(n) => {
                self.bump();
                if matches!(n.as_str(), "null" | "nil" | "none" | "undefined") {
                    self.ds.push(Diag::new("E0011", s, msg!("Pranish has no `{n}`", "Pranish में `{n}` नहीं है"))
                        .help(msg!("use `.None` with a type such as `User?`", "`User?` जैसे टाइप के साथ `.None` लिखें")).fix(s, ".None"));
                    let nm = Ident { name: "None".into(), span: s, id: self.id() };
                    EK::Variant(None, nm, None)
                } else {
                    EK::Name(n)
                }
            }
            Tok::Const(n) => {
                self.bump();
                if self.is(".") && matches!(self.at(1), Tok::Type(_)) {
                    self.const_type(&n, s);
                    return Err(Stop);
                }
                EK::Name(n)
            }
            Tok::P(".") => {
                self.bump();
                let n = self.type_name()?;
                let sp = s.to(n.span);
                return Ok(self.mk(sp, EK::Variant(None, n, None)));
            }
            Tok::Type(n) => {
                self.bump();
                let t = Ident { name: n.clone(), span: s, id: self.id() };
                if matches!((n.as_str(), self.t()), ("True" | "False" | "None", x) if *x != Tok::P(".") && *x != Tok::P("{")) {
                    let g = if n == "None" { ".None".to_string() } else { n.to_lowercase() };
                    self.ds.push(Diag::new("E0011", s, msg!("write `{g}` instead of `{n}`", "`{n}` की जगह `{g}` लिखें")).fix(s, g));
                    EK::Bad
                } else if self.eat(".") {
                    if matches!(self.t(), Tok::Type(_)) {
                        let v = self.type_name()?;
                        EK::Variant(Some(t), v, None)
                    } else {
                        let v = self.name()?;
                        EK::Static(t, v)
                    }
                } else if self.eat("{") {
                    let mut fs = vec![];
                    while !self.is("}") {
                        let f = self.name()?;
                        self.expect(":")?;
                        let e = self.expr()?;
                        fs.push((f, e));
                        if !self.sep() {
                            break;
                        }
                    }
                    self.expect("}")?;
                    EK::Struct(t, fs)
                } else {
                    let d = Diag::new("E0018", s, msg!("`{n}` is a type, not a value", "`{n}` एक टाइप है, वैल्यू नहीं"));
                    let declared = self.declared();
                    let known = declared.contains(&n) || self.types.contains(&n);
                    let near = if known { None } else { closest(&n, declared.iter().chain(self.types.iter()).map(|t| t.as_str())) };
                    self.ds.push(match near {
                        Some(g) => d.help(msg!("no type `{n}` is declared; did you mean `{g}`?", "`{n}` नाम का कोई टाइप घोषित नहीं है; क्या आप `{g}` लिखना चाहते थे?")).fix(s, g),
                        None if !known => d.help(msg!("no type `{n}` is declared here; a value or function name starts with a small letter", "`{n}` नाम का कोई टाइप यहाँ घोषित नहीं है; वैल्यू या फ़ंक्शन का नाम छोटे अक्षर से शुरू होता है")),
                        None => d.help(msg!("make a value with `{n} {{ ... }}`", "`{n} {{ ... }}` से वैल्यू बनाएँ")),
                    });
                    if self.is("(") {
                        self.args()?;
                    }
                    EK::Bad
                }
            }
            Tok::P("(") => {
                self.bump();
                let e = self.expr()?;
                if self.eat(",") {
                    let mut es = vec![e];
                    es.push(self.expr()?);
                    while self.eat(",") {
                        es.push(self.expr()?);
                    }
                    self.close(s, ")", true)?;
                    EK::Tuple(es)
                } else {
                    let hi = self.close(s, ")", false)?;
                    return Ok(Expr { span: s.to(hi), ..e });
                }
            }
            Tok::P("[") => {
                self.bump();
                if self.is("]") {
                    self.bump();
                    EK::List(vec![])
                } else {
                    let first = self.expr()?;
                    if self.eat(";") {
                        let count = self.expr()?;
                        self.close(s, "]", false)?;
                        EK::Repeat(Box::new(first), Box::new(count))
                    } else {
                        let mut v = vec![first];
                        while self.eat(",") {
                            if self.is("]") {
                                break;
                            }
                            v.push(self.expr()?);
                        }
                        self.close(s, "]", true)?;
                        EK::List(v)
                    }
                }
            }
            Tok::Kw("fn") => {
                self.bump();
                let open = self.expect("(")?;
                let mut params = vec![];
                while !self.is(")") {
                    let name = self.name()?;
                    let t = if self.eat(":") { Some(self.ty()?) } else { None };
                    params.push((name, t));
                    if !self.eat(",") {
                        break;
                    }
                }
                self.close(open, ")", true)?;
                let ret = if self.eat("->") { Some(self.ty()?) } else { None };
                let body = if self.eat("=>") && !self.is("{") { ArmBody::Expr(self.expr()?) } else { ArmBody::Block(self.body()?) };
                EK::Lambda(params, ret, Box::new(body))
            }
            Tok::P("{") => {
                self.bump();
                let mut pairs = vec![];
                loop {
                    while *self.t() == Tok::Nl {
                        self.bump();
                    }
                    if self.is("}") {
                        break;
                    }
                    let key = self.expr()?;
                    self.expect(":")?;
                    pairs.push((key, self.expr()?));
                    while *self.t() == Tok::Nl {
                        self.bump();
                    }
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("}")?;
                EK::MapOf(pairs)
            }
            Tok::Kw("if") => self.if_value()?,
            Tok::Kw("comptime") => {
                self.bump();
                let body = if self.is("{") { ArmBody::Block(self.body()?) } else { ArmBody::Expr(self.expr()?) };
                EK::Comptime(Box::new(body))
            }
            Tok::Kw("match") => {
                self.bump();
                let e = self.expr()?;
                self.expect("{")?;
                let mut arms = vec![];
                loop {
                    while *self.t() == Tok::Nl {
                        self.bump();
                    }
                    if self.is("}") {
                        break;
                    }
                    let lo = self.span();
                    let mut pats = vec![self.pat()?];
                    while self.eat("|") {
                        pats.push(self.pat()?);
                    }
                    let guard = if self.eat("if") { Some(self.expr()?) } else { None };
                    self.expect("=>")?;
                    let body = if self.is("{") {
                        ArmBody::Block(self.block()?)
                    } else if matches!(self.t(), Tok::Kw("return" | "fail" | "break" | "continue")) {
                        let st = self.stmt()?;
                        ArmBody::Block(Block { span: st.span, stmts: vec![st] })
                    } else {
                        ArmBody::Expr(self.expr()?)
                    };
                    arms.push(Arm { pats, guard, body, span: lo.to(self.prev()) });
                    if self.is(",") {
                        let s = self.span();
                        self.ds.push(Diag::new("E0004", s, msg!("put each `match` case on its own line, without a comma", "`match` का हर केस अलग लाइन में, बिना कॉमा के लिखें")).fix(s, ""));
                        self.bump();
                    } else if *self.t() != Tok::Nl && !self.is("}") {
                        return self.unexpected("a new line after this case", "इस केस के बाद नई लाइन");
                    }
                }
                self.expect("}")?;
                EK::Match(Box::new(e), arms)
            }
            _ => return self.unexpected("a value", "कोई वैल्यू"),
        };
        let sp = s.to(self.prev());
        Ok(self.mk(sp, k))
    }
    fn target(&mut self) -> R<Target> {
        if !self.is("(") {
            return Ok(Target::One(self.name()?));
        }
        let lo = self.bump().span;
        let mut items = vec![];
        if !self.is(")") {
            items.push(self.target()?);
            while self.eat(",") {
                items.push(self.target()?);
            }
        }
        let hi = self.expect(")")?;
        let span = lo.to(hi);
        if items.len() < 2 {
            self.ds.push(Diag::new("E0123", span, msg!("a tuple pattern needs at least two names, like `(a, b)`", "टपल पैटर्न में कम से कम दो नाम चाहिए, जैसे `(a, b)`")));
            return Err(Stop);
        }
        Ok(Target::Tuple(items, span))
    }
    fn signed(&mut self) -> R<i128> {
        let sign = if self.eat("-") { -1 } else { 1 };
        let Tok::Int(n) = *self.t() else { return self.unexpected("a number", "संख्या") };
        self.bump();
        Ok(sign * n as i128)
    }

    fn pat(&mut self) -> R<Pat> {
        self.deeper()?;
        let s = self.span();
        let long = self.qualified();
        let kind = match self.t().clone() {
            Tok::Name(n) => {
                self.bump();
                if n == "_" { PK::Any } else { PK::Bind(Ident { name: n, span: s, id: self.id() }) }
            }
            Tok::P("-") | Tok::Int(_) => {
                let from = self.signed()?;
                if self.eat("..") {
                    PK::Range(from, self.signed()?)
                } else {
                    PK::Int(from)
                }
            }
            Tok::Str(_, raw, at) => {
                self.bump();
                let mut o = String::new();
                for p in self.parts(&raw, at) {
                    match p {
                        Part::Text(t) => o += &t,
                        Part::Expr(e) => self.ds.push(Diag::new("E0010", e.span, msg!("a pattern cannot contain `${{...}}`", "पैटर्न में `${{...}}` नहीं आ सकता"))),
                    }
                }
                PK::Str(o)
            }
            Tok::MStr(_, segs) => {
                self.bump();
                let mut o = String::new();
                for p in self.parts_multi(&segs) {
                    match p {
                        Part::Text(t) => o += &t,
                        Part::Expr(e) => self.ds.push(Diag::new("E0010", e.span, msg!("a pattern cannot contain `${{...}}`", "पैटर्न में `${{...}}` नहीं आ सकता"))),
                    }
                }
                PK::Str(o)
            }
            Tok::Kw(k @ ("true" | "false")) => {
                self.bump();
                PK::Bool(k == "true")
            }
            Tok::P(".") | Tok::Type(_) => {
                let mut t = if self.is(".") { None } else { Some(self.type_name()?) };
                if let (Some(t), Some(n)) = (&mut t, long) {
                    t.name = n;
                    t.span = s.to(t.span);
                }
                if let Some(t) = &t {
                    if !self.is(".") && (matches!(self.t(), Tok::P("(" | "=>" | "|" | ",")) || self.is("if")) {
                        let (n, at) = (t.name.clone(), Span::new(t.span.lo, t.span.lo));
                        let sp = self.span();
                        self.ds.push(Diag::new("E0010", sp, msg!("a case pattern starts with a dot", "केस पैटर्न की शुरुआत बिंदु से होती है"))
                            .help(msg!("write `.{n}` (or `Type.{n}`)", "`.{n}` (या `Type.{n}`) लिखें")).fix(at, "."));
                        return Err(Stop);
                    }
                }
                self.expect(".")?;
                let v = self.type_name()?;
                let mut ps = vec![];
                if self.eat("(") {
                    ps.push(self.pat()?);
                    while self.eat(",") {
                        ps.push(self.pat()?);
                    }
                    self.expect(")")?;
                }
                PK::Variant(t, v, ps)
            }
            _ => return self.unexpected("a pattern", "पैटर्न"),
        };
        self.depth -= 1;
        Ok(Pat { span: s.to(self.prev()), kind })
    }

    fn parts(&mut self, raw: &str, at: usize) -> Vec<Part> {
        self.parts_from(&[(raw, at)])
    }

    fn parts_multi(&mut self, segs: &[(String, usize)]) -> Vec<Part> {
        let refs: Vec<(&str, usize)> = segs.iter().map(|(s, a)| (s.as_str(), *a)).collect();
        self.parts_from(&refs)
    }

    fn parts_from(&mut self, segs: &[(&str, usize)]) -> Vec<Part> {
        let mut flat = String::new();
        let mut offs = Vec::new();
        for &(s, at) in segs {
            flat.push_str(s);
            offs.extend((0..s.len()).map(|j| at + j));
        }
        let mut out = vec![];
        let mut text = String::new();
        let mut it = flat.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if c == '\\' {
                let e = it.next().map(|x| x.1);
                match e {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some('r') => text.push('\r'),
                    Some('0') => text.push('\0'),
                    Some(q @ ('"' | '\\' | '$')) => text.push(q),
                    _ => {
                        let w = e.map(String::from).unwrap_or_default();
                        self.ds.push(Diag::new("E0005", Span::new(offs[i], offs[i] + 1 + w.len()), msg!("unknown escape `\\{w}`", "अनजान एस्केप `\\{w}`"))
                            .help(msg!("known escapes: \\n \\t \\r \\0 \\\" \\\\ \\$", "मान्य एस्केप: \\n \\t \\r \\0 \\\" \\\\ \\$")));
                    }
                }
            } else if c == '$' && it.peek().map(|x| x.1) == Some('{') {
                it.next();
                let st = i + 2;
                let mut depth = 1;
                let mut end = None;
                let mut quoted = false;
                while let Some((j, d)) = it.next() {
                    match d {
                        '\\' => {
                            it.next();
                        }
                        '"' => quoted = !quoted,
                        '{' if !quoted => depth += 1,
                        '}' if !quoted => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                let Some(end) = end else {
                    let hi = offs.last().map(|x| x + 1).unwrap_or(offs[i]);
                    self.ds.push(Diag::new("E0009", Span::new(offs[i], hi), msg!("`${{` is not closed", "`${{` बंद नहीं हुआ")).help(msg!("add `}}`", "`}}` लगाएँ")));
                    break;
                };
                if !text.is_empty() {
                    out.push(Part::Text(std::mem::take(&mut text)));
                }
                let map_pos = |pos: usize| {
                    if st == end {
                        offs[end]
                    } else if pos == 0 {
                        offs[st]
                    } else if st + pos < end {
                        offs[st + pos]
                    } else {
                        offs[end - 1] + 1
                    }
                };
                let map_span = |s: Span| Span::new(map_pos(s.lo), map_pos(s.hi));
                let mut lds = vec![];
                let mut toks = lex_as(&flat[st..end], 0, &mut lds, self.roman);
                for mut d in lds {
                    d.span = map_span(d.span);
                    for n in &mut d.notes {
                        n.0 = map_span(n.0);
                    }
                    if let Some(f) = &mut d.fix {
                        f.span = map_span(f.span);
                    }
                    self.ds.push(d);
                }
                for t in &mut toks {
                    t.span = map_span(t.span);
                }
                let mut p = Parser { toks, i: 0, next_id: self.next_id, ds: self.ds, depth: self.depth + 1, loops: self.loops, public: HashSet::new(), scope: self.scope.clone(), text: "", base: 0, types: self.types, roman: self.roman };
                let r = p.expr();
                if r.is_ok() && *p.t() != Tok::Eof {
                    let _: R<()> = p.unexpected("`}`", "`}`");
                }
                self.next_id = p.next_id;
                if let Ok(e) = r {
                    out.push(Part::Expr(e));
                }
            } else {
                text.push(c);
            }
        }
        if !text.is_empty() {
            out.push(Part::Text(text));
        }
        out
    }
}
