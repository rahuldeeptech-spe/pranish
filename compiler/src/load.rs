use crate::ast::*;
use crate::check::{MODULES, PRELUDE};
use crate::diag::{closest, Diag, Source, Span};
use crate::{msg, package, parser, words};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const STD: &[(&str, &str)] = &[
    ("algo", include_str!("../std/algo.pn")),
    ("archive", include_str!("../std/archive.pn")),
    ("async_io", include_str!("../std/async_io.pn")),
    ("audio", include_str!("../std/audio.pn")),
    ("autograd", include_str!("../std/autograd.pn")),
    ("bigint", include_str!("../std/bigint.pn")),
    ("cache", include_str!("../std/cache.pn")),
    ("dns", include_str!("../std/dns.pn")),
    ("markdown", include_str!("../std/markdown.pn")),
    ("mqtt", include_str!("../std/mqtt.pn")),
    ("redis", include_str!("../std/redis.pn")),
    ("cli", include_str!("../std/cli.pn")),
    ("otp", include_str!("../std/otp.pn")),
    ("template", include_str!("../std/template.pn")),
    ("uuid", include_str!("../std/uuid.pn")),
    ("mime", include_str!("../std/mime.pn")),
    ("diff", include_str!("../std/diff.pn")),
    ("ini", include_str!("../std/ini.pn")),
    ("fsm", include_str!("../std/fsm.pn")),
    ("oauth", include_str!("../std/oauth.pn")),
    ("collections", include_str!("../std/collections.pn")),
    ("complex", include_str!("../std/complex.pn")),
    ("decimal", include_str!("../std/decimal.pn")),
    ("compress", include_str!("../std/compress.pn")),
    ("cron", include_str!("../std/cron.pn")),
    ("crypto", include_str!("../std/crypto.pn")),
    ("regex", include_str!("../std/regex.pn")),
    ("semver", include_str!("../std/semver.pn")),
    ("simd", include_str!("../std/simd.pn")),
    ("csv", include_str!("../std/csv.pn")),
    ("dataframe", include_str!("../std/dataframe.pn")),
    ("db", include_str!("../std/db.pn")),
    ("device", include_str!("../std/device.pn")),
    ("fetch", include_str!("../std/fetch.pn")),
    ("gpu", include_str!("../std/gpu.pn")),
    ("ffi", include_str!("../std/ffi.pn")),
    ("gguf", include_str!("../std/gguf.pn")),
    ("ws", include_str!("../std/ws.pn")),
    ("graph", include_str!("../std/graph.pn")),
    ("graphql", include_str!("../std/graphql.pn")),
    ("http", include_str!("../std/http.pn")),
    ("http2", include_str!("../std/http2.pn")),
    ("hw", include_str!("../std/hw.pn")),
    ("image", include_str!("../std/image.pn")),
    ("json", include_str!("../std/json.pn")),
    ("jwt", include_str!("../std/jwt.pn")),
    ("linear", include_str!("../std/linear.pn")),
    ("list", include_str!("../std/list.pn")),
    ("mysql", include_str!("../std/mysql.pn")),
    ("net", include_str!("../std/net.pn")),
    ("nn", include_str!("../std/nn.pn")),
    ("ode", include_str!("../std/ode.pn")),
    ("path", include_str!("../std/path.pn")),
    ("pdf", include_str!("../std/pdf.pn")),
    ("pg", include_str!("../std/pg.pn")),
    ("plot", include_str!("../std/plot.pn")),
    ("pranishdb", include_str!("../std/pranishdb.pn")),
    ("process", include_str!("../std/process.pn")),
    ("protobuf", include_str!("../std/protobuf.pn")),
    ("quic", include_str!("../std/quic.pn")),
    ("rag", include_str!("../std/rag.pn")),
    ("random", include_str!("../std/random.pn")),
    ("socket", include_str!("../std/socket.pn")),
    ("stats", include_str!("../std/stats.pn")),
    ("tensor", include_str!("../std/tensor.pn")),
    ("text", include_str!("../std/text.pn")),
    ("time", include_str!("../std/time.pn")),
    ("tls", include_str!("../std/tls.pn")),
    ("tokenizer", include_str!("../std/tokenizer.pn")),
    ("toml", include_str!("../std/toml.pn")),
    ("tz", include_str!("../std/tz.pn")),
    ("units", include_str!("../std/units.pn")),
    ("vector", include_str!("../std/vector.pn")),
    ("draft", include_str!("../std/draft.pn")),
    ("ui", include_str!("../std/ui.pn")),
    ("web", include_str!("../std/web.pn")),
    ("xml", include_str!("../std/xml.pn")),
    ("yaml", include_str!("../std/yaml.pn")),
    ("chart", include_str!("../std/chart.pn")),
    ("office.xlsx", include_str!("../std/office/xlsx.pn")),
    ("office.docx", include_str!("../std/office/docx.pn")),
    ("office.pptx", include_str!("../std/office/pptx.pn")),
    ("filetype", include_str!("../std/filetype.pn")),
    ("zip", include_str!("../std/zip.pn")),
];

pub struct Loader<'a> {
    ds: &'a mut Vec<Diag>,
    src: Source,
    units: Vec<Unit>,
    next: Id,
    public: HashSet<Id>,
    known: HashMap<String, usize>,
    root: PathBuf,
    names: (HashSet<String>, HashSet<String>),
    graph: package::Graph,
}
impl<'a> Loader<'a> {
    pub fn new(main: &str, ds: &'a mut Vec<Diag>) -> Loader<'a> {
        let root = package::root_of(main);
        let graph = package::open(&root);
        let mut l = Loader { ds, src: Source::default(), units: vec![], next: 0, public: HashSet::new(), known: HashMap::new(), root, names: Default::default(), graph };
        l.file("<built in>", PRELUDE.into(), true, PathBuf::new());
        l
    }
    pub fn main(&mut self, name: &str, text: String) {
        self.known.insert(package::key(Path::new(name)), 1);
        let anchor = self.root.clone();
        self.declare(&text, &mut HashSet::new(), &anchor);
        self.file(name, text, false, anchor);
        if let Some(f) = self.graph.take_fault() {
            let base = self.units[1].base;
            self.ds.push(f.diag(Span::new(base, base)));
        }
    }
    fn declare(&mut self, text: &str, seen: &mut HashSet<PathBuf>, anchor: &Path) {
        words::declare(text, &mut self.names.0, &mut self.names.1);
        for line in text.lines() {
            let Some(path) = import_word(line) else { continue };
            let plain = words::plain(path);
            let module = module_part(&plain);
            let (file, next) = if self.graph.dep(anchor, first_part(module)).is_some() {
                self.locate(module, anchor)
            } else {
                let base = self.base(anchor);
                (base.join(plain.replace('.', "/")).with_extension("pn"), base.to_path_buf())
            };
            if seen.len() < 1000 && seen.insert(file.clone()) {
                if let Ok(t) = std::fs::read_to_string(&file) {
                    let t = t.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(t);
                    self.declare(&t, seen, &next);
                }
            }
        }
    }
    pub fn done(self) -> (Vec<Unit>, Source, HashSet<Id>) {
        (self.units, self.src, self.public)
    }
    pub fn packages(&self) -> Vec<(String, String, String)> {
        self.graph.packages().into_iter().map(|(n, v, r)| (n.to_string(), v.to_string(), r.to_string())).collect()
    }
    fn file(&mut self, name: &str, text: String, std: bool, anchor: PathBuf) -> usize {
        let base = self.src.files.last().map(|f| f.base + f.text.len() + 1).unwrap_or(0);
        let mut items = parser::parse(&text, base, &mut self.next, &mut self.public, &self.names, self.ds);
        self.c_files(name, &mut items);
        self.src.add(name, text);
        let u = self.units.len();
        self.units.push(Unit { items, base, std, links: HashMap::new() });
        let imports: Vec<(String, Option<Ident>, Span)> =
            self.units[u].items.iter().filter_map(|i| if let Item::Import(p, a, s) = i { Some((p.clone(), a.clone(), *s)) } else { None }).collect();
        for (path, alias, span) in imports {
            let Some(link) = self.find(&path, span, std, &anchor) else { continue };
            let last = path.rsplit('.').next().unwrap().to_string();
            let name = alias.map(|a| a.name).unwrap_or(last);
            if self.units[u].links.insert(name.clone(), link).is_some() {
                self.ds.push(Diag::new("E0106", span, msg!("`{name}` is imported twice", "`{name}` दो बार इंपोर्ट हुआ है"))
                    .help(msg!("give one of them another name: `import a.{name} as other`", "एक को दूसरा नाम दें: `import a.{name} as other`")));
            }
        }
        u
    }
    fn c_files(&mut self, name: &str, items: &mut [Item]) {
        let folder = Path::new(name).parent().unwrap_or(Path::new(""));
        for item in items {
            let Item::Extern(uses) = item else { continue };
            for (kind, text, span) in uses {
                let beside = folder.join(&*text);
                let full = std::path::absolute(&beside).ok().filter(|_| beside.is_file()).map(|p| p.display().to_string());
                let simple = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "_+-./".contains(c)) && !text.starts_with(['-', '.']);
                let made = match *kind {
                    "header" => match full {
                        Some(f) => (!f.contains(['"', '\n'])).then(|| format!("\"{f}\"")),
                        None => simple.then(|| format!("<{text}>")),
                    },
                    "source" => full.filter(|_| text.ends_with(".c")),
                    _ => (simple && !text.contains('/')).then(|| format!("-l{text}")),
                };
                match made {
                    Some(m) => *text = m,
                    None => self.ds.push(Diag::new("E0136", *span, msg!("the C {kind} `{text}` cannot be used", "C का {kind} `{text}` इस्तेमाल नहीं हो सकता"))
                        .help(msg!("a `source` is a .c file beside your program; `header` and `library` are plain names", "`source` आपके प्रोग्राम के पास की .c फ़ाइल है; `header` और `library` सादे नाम हैं"))),
                }
            }
        }
    }
    fn find(&mut self, path: &str, span: Span, inside_std: bool, anchor: &Path) -> Option<Link> {
        let (module, ty) = match path.rsplit_once('.') {
            Some((m, t)) if t.starts_with(|c: char| c.is_ascii_uppercase()) => (m, Some(t.to_string())),
            _ => (path, None),
        };
        let made = |u: usize| Some(ty.clone().map(|t| Link::Type(u, t)).unwrap_or(Link::Module(u)));
        if let Some(n) = module.strip_prefix("std.") {
            if ty.is_none() && MODULES.iter().any(|m| m.0 == n && (n != "sys" || inside_std)) {
                return Some(Link::Builtin(n.into()));
            }
            if let Some(&u) = self.known.get(module) {
                return made(u);
            }
            if let Some(s) = STD.iter().find(|s| s.0 == n) {
                self.known.insert(module.into(), self.units.len());
                return made(self.file(&format!("<std>/{n}.pn"), s.1.into(), true, PathBuf::new()));
            }
        } else if !inside_std {
            let (file, next) = self.locate(module, anchor);
            let key = package::key(&file);
            if let Some(&u) = self.known.get(&key) {
                return made(u);
            }
            if self.units.len() >= 1000 {
                self.ds.push(Diag::new("E0109", span, msg!("a program can have at most 1000 files", "एक प्रोग्राम में ज़्यादा से ज़्यादा 1000 फ़ाइलें हो सकती हैं")));
                return None;
            }
            if let Ok(b) = std::fs::read(&file) {
                let shown = file.display().to_string();
                let Ok(t) = String::from_utf8(b) else {
                    self.ds.push(Diag::new("E0109", span, msg!("`{shown}` is not UTF-8 text", "`{shown}` UTF-8 टेक्स्ट नहीं है")));
                    return None;
                };
                self.known.insert(key, self.units.len());
                return made(self.file(&shown, t.strip_prefix('\u{feff}').map(String::from).unwrap_or(t), false, next));
            }
            let shown = file.display().to_string();
            let names: Vec<String> = MODULES.iter().map(|m| m.0).chain(STD.iter().map(|s| s.0)).filter(|n| *n != "sys").map(|n| format!("std.{n}")).collect();
            let d = Diag::new("E0109", span, msg!("module `{module}` was not found", "मॉड्यूल `{module}` नहीं मिला"));
            let near = closest(module, names.iter().map(|s| s.as_str())).or_else(|| names.iter().find(|n| n[4..] == *module).cloned());
            let list = names.join(", ");
            self.ds.push(match near {
                Some(g) => d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")),
                None if module.starts_with("std.") => d.help(msg!("the standard modules are: {list}", "स्टैंडर्ड मॉड्यूल ये हैं: {list}")),
                None => d.help(msg!("looked for the file `{shown}`", "यह फ़ाइल ढूँढी: `{shown}`")),
            });
            return None;
        }
        let names: Vec<String> = MODULES.iter().map(|m| m.0).chain(STD.iter().map(|s| s.0)).filter(|n| *n != "sys").map(|n| format!("std.{n}")).collect();
        let d = Diag::new("E0109", span, msg!("module `{module}` was not found", "मॉड्यूल `{module}` नहीं मिला"));
        let near = closest(module, names.iter().map(|s| s.as_str())).or_else(|| names.iter().find(|n| n[4..] == *module).cloned());
        let list = names.join(", ");
        self.ds.push(match near {
            Some(g) => d.help(msg!("did you mean `{g}`?", "क्या आप `{g}` लिखना चाहते थे?")),
            None if module.starts_with("std.") => d.help(msg!("the standard modules are: {list}", "स्टैंडर्ड मॉड्यूल ये हैं: {list}")),
            None => {
                let f = self.base(anchor).join(module.replace('.', "/")).with_extension("pn").display().to_string();
                d.help(msg!("looked for the file `{f}`", "यह फ़ाइल ढूँढी: `{f}`"))
            }
        });
        None
    }
    fn locate(&self, module: &str, anchor: &Path) -> (PathBuf, PathBuf) {
        let plain = words::plain(module);
        if let Some(dir) = self.graph.dep(anchor, first_part(&plain)) {
            let file = match plain.split_once('.') {
                None => dir.join("lib.pn"),
                Some((_, rest)) => dir.join(rest.replace('.', "/")).with_extension("pn"),
            };
            return (file, dir.to_path_buf());
        }
        let base = self.base(anchor);
        (base.join(plain.replace('.', "/")).with_extension("pn"), base.to_path_buf())
    }
    fn base<'b>(&'b self, anchor: &'b Path) -> &'b Path {
        if self.graph.owns(anchor) { anchor } else { &self.root }
    }
}

fn import_word(line: &str) -> Option<&str> {
    let mut parts = line.split_whitespace();
    if !parts.next().is_some_and(crate::words::is_import) {
        return None;
    }
    parts.next()
}
fn module_part(path: &str) -> &str {
    match path.rsplit_once('.') {
        Some((m, t)) if t.starts_with(|c: char| c.is_ascii_uppercase()) => m,
        _ => path,
    }
}
fn first_part(path: &str) -> &str {
    path.split('.').next().unwrap_or(path)
}
