use crate::diag::{Diag, Msg, Span};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub struct Graph {
    root: PathBuf,
    packs: Vec<One>,
    root_deps: Vec<String>,
    fault: Option<Fault>,
}
struct One {
    name: String,
    version: String,
    dir: PathBuf,
    rel: String,
    deps: Vec<String>,
}
pub struct Fault {
    code: &'static str,
    msg: Msg,
    help: Option<Msg>,
}
impl Fault {
    pub fn diag(self, span: Span) -> Diag {
        let d = match self.code {
            "E0161" => Diag::new("E0161", span, self.msg),
            "E0162" => Diag::new("E0162", span, self.msg),
            "E0163" => Diag::new("E0163", span, self.msg),
            _ => Diag::new("E0160", span, self.msg),
        };
        match self.help {
            Some(h) => d.help(h),
            None => d,
        }
    }
}
struct Meta {
    name: String,
    version: String,
    deps: Vec<(String, String)>,
}


pub fn workspace_members(root: &Path) -> Result<Vec<PathBuf>, Fault> {
    let manifest = root.join("pranish.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|_| Fault {
        code: "E0160",
        msg: Msg { en: "cannot read workspace pranish.toml".into(), hi: "workspace pranish.toml पढ़ा नहीं जा सका".into() },
        help: None,
    })?;
    let mut in_ws = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_ws = t == "[workspace]";
            continue;
        }
        if in_ws && t.starts_with("members") {
            if let Some((_, rhs)) = t.split_once('=') {
                let inner = rhs.trim().trim_start_matches('[').trim_end_matches(']');
                for item in inner.split(',') {
                    let name = item.trim().trim_matches('"').trim();
                    if !name.is_empty() {
                        let member_dir = root.join(name);
                        if !member_dir.join("pranish.toml").is_file() {
                            return Err(Fault {
                                code: "E0161",
                                msg: Msg { en: format!("workspace member `{name}` has no pranish.toml"), hi: format!("workspace सदस्य `{name}` में pranish.toml नहीं है") },
                                help: None,
                            });
                        }
                        out.push(member_dir);
                    }
                }
            }
        }
    }
    Ok(out)
}

pub fn root_of(main: &str) -> PathBuf {
    match Path::new(main).parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder.to_path_buf(),
        _ => PathBuf::from("."),
    }
}
pub fn key(path: &Path) -> String {
    match std::fs::canonicalize(path) {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}
pub fn open(root: &Path) -> Graph {
    match read_graph(root) {
        Ok(mut g) => {
            if let Err(f) = g.check_lock() {
                g.fault = Some(f);
            }
            g
        }
        Err(f) => Graph { root: root.to_path_buf(), packs: vec![], root_deps: vec![], fault: Some(f) },
    }
}
pub fn write(main: &str) -> Result<PathBuf, Diag> {
    let root = root_of(main);
    let g = read_graph(&root).map_err(|f| f.diag(Span::default()))?;
    let text = g.lock_text().map_err(|f| f.diag(Span::default()))?;
    let path = root.join("pranish.lock");
    std::fs::write(&path, text).map_err(|_| cannot_write(&path).diag(Span::default()))?;
    Ok(path)
}
pub fn verify(main: &str) -> Result<PathBuf, Diag> {
    let root = root_of(main);
    let g = read_graph(&root).map_err(|f| f.diag(Span::default()))?;
    let path = root.join("pranish.lock");
    if !path.is_file() {
        return Err(lock_fault(true).diag(Span::default()));
    }
    g.check_lock().map_err(|f| f.diag(Span::default()))?;
    Ok(path)
}

pub fn fetch_git(main: &str, dep_name: &str, url: &str) -> Result<PathBuf, Diag> {
    let valid_name = !dep_name.is_empty() && dep_name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !valid_name {
        return Err(Diag::new("E0160", Span::default(), Msg { en: "invalid dependency name".into(), hi: "अमान्य निर्भरता नाम".into() }));
    }
    let allowed_scheme = url.starts_with("https://") || url.starts_with("http://") || url.starts_with("git://") || url.starts_with("ssh://") || url.starts_with("file://");
    if !allowed_scheme || url.contains('\n') || url.contains('\r') {
        return Err(Diag::new("E0160", Span::default(), Msg { en: "invalid git URL".into(), hi: "अमान्य git URL".into() }));
    }
    let root = root_of(main);
    let deps_dir = root.join(".pranish").join("deps");
    std::fs::create_dir_all(&deps_dir).map_err(|_| cannot_write(&deps_dir).diag(Span::default()))?;
    let dest = deps_dir.join(dep_name);
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    let out = std::process::Command::new("git")
        .arg("clone")
        .arg("--depth")
        .arg("1")
        .arg("--")
        .arg(url)
        .arg(&dest)
        .output()
        .map_err(|_| Diag::new("E0160", Span::default(), Msg { en: "failed to invoke git".into(), hi: "git चलाने में विफल".into() }))?;
    if !out.status.success() {
        return Err(Diag::new("E0160", Span::default(), Msg { en: "git clone failed".into(), hi: "git clone विफल".into() }));
    }
    if !dest.join("pranish.toml").is_file() {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(Diag::new("E0160", Span::default(), Msg { en: "fetched repository is missing pranish.toml".into(), hi: "डाउनलोड रिपॉजिटरी में pranish.toml नहीं मिला".into() }));
    }
    let manifest_path = root.join("pranish.toml");
    let rel_dep = format!(".pranish/deps/{dep_name}");
    let entry_line = format!("{dep_name} = {{ path = \"{rel_dep}\" }}");
    let mut manifest = if manifest_path.is_file() {
        std::fs::read_to_string(&manifest_path).unwrap_or_default()
    } else {
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\n".to_string()
    };
    let mut lines: Vec<String> = manifest.lines().map(|l| l.to_string()).collect();
    let mut in_deps = false;
    let mut replaced = false;
    let mut deps_idx = None;
    for (idx, line) in lines.iter_mut().enumerate() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_deps = t == "[dependencies]";
            if in_deps {
                deps_idx = Some(idx);
            }
            continue;
        }
        if in_deps {
            if let Some((k, _)) = t.split_once('=') {
                if k.trim() == dep_name {
                    *line = entry_line.clone();
                    replaced = true;
                    break;
                }
            }
        }
    }
    if !replaced {
        if let Some(idx) = deps_idx {
            lines.insert(idx + 1, entry_line);
        } else {
            if !lines.is_empty() && !lines.last().map(|s| s.is_empty()).unwrap_or(true) {
                lines.push(String::new());
            }
            lines.push("[dependencies]".to_string());
            lines.push(entry_line);
        }
    }
    manifest = lines.join("\n") + "\n";
    std::fs::write(&manifest_path, manifest).map_err(|_| cannot_write(&manifest_path).diag(Span::default()))?;
    write(main)
}

pub fn registry_resolve(name: &str) -> Result<String, Diag> {
    let path = match std::env::var("PRANISH_REGISTRY") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => return Err(Diag::new("E0160", Span::default(), Msg { en: "PRANISH_REGISTRY is not set".into(), hi: "PRANISH_REGISTRY सेट नहीं है".into() })),
    };
    registry_resolve_file(Path::new(&path), name)
}
pub fn registry_resolve_file(path: &Path, name: &str) -> Result<String, Diag> {
    let text = std::fs::read_to_string(path).map_err(|_| Diag::new("E0160", Span::default(), Msg { en: "cannot read registry index".into(), hi: "registry index पढ़ा नहीं जा सका".into() }))?;
    registry_resolve_text(&text, name)
}
pub fn registry_resolve_text(text: &str, name: &str) -> Result<String, Diag> {
    let map = parse_registry(text);
    match map.get(name) {
        Some(v) => Ok(v.clone()),
        None => Err(Diag::new("E0160", Span::default(), Msg { en: format!("package `{name}` not found in registry"), hi: format!("पैकेज `{name}` registry में नहीं मिला") })),
    }
}
fn parse_registry(text: &str) -> HashMap<String, String> {
    let t = text.trim();
    if t.starts_with('{') {
        parse_json_registry(t)
    } else {
        parse_toml_registry(t)
    }
}
fn parse_json_registry(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let (key, next) = parse_json_string(text, i);
            if let Some(k) = key {
                let mut j = skip_ws(text, next);
                if j < bytes.len() && bytes[j] == b':' {
                    j = skip_ws(text, j + 1);
                    if j < bytes.len() && bytes[j] == b'"' {
                        let (val, _) = parse_json_string(text, j);
                        if let Some(v) = val {
                            out.insert(k, v);
                        }
                    }
                }
                i = next;
                continue;
            }
        }
        i += 1;
    }
    out
}
fn parse_json_string(text: &str, start: usize) -> (Option<String>, usize) {
    let bytes = text.as_bytes();
    if start >= bytes.len() || bytes[start] != b'"' {
        return (None, start);
    }
    let mut out = String::new();
    let mut i = start + 1;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            return (Some(out), i + 1);
        }
        if c == b'\\' {
            if i + 1 >= bytes.len() {
                return (None, start);
            }
            match bytes[i + 1] {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'n' => out.push('\n'),
                b't' => out.push('\t'),
                b'r' => out.push('\r'),
                _ => return (None, start),
            }
            i += 2;
            continue;
        }
        if c < 0x20 {
            return (None, start);
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (None, start)
}
fn skip_ws(text: &str, mut i: usize) -> usize {
    let bytes = text.as_bytes();
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n' || bytes[i] == b'\r') {
        i += 1;
    }
    i
}
fn parse_toml_registry(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for raw in text.lines() {
        let line = strip_hash(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = split_eq(line) else { continue };
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        if let Ok(val) = quoted(v.trim()) {
            out.insert(key.to_string(), val);
        }
    }
    out
}
pub fn fetch_source(main: &str, dep_name: &str, source: &str) -> Result<PathBuf, Diag> {
    let valid_name = !dep_name.is_empty() && dep_name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !valid_name {
        return Err(Diag::new("E0160", Span::default(), Msg { en: "invalid dependency name".into(), hi: "अमान्य निर्भरता नाम".into() }));
    }
    let source = source.trim();
    if source.contains('\n') || source.contains('\r') {
        return Err(Diag::new("E0160", Span::default(), Msg { en: "invalid package source".into(), hi: "अमान्य पैकेज स्रोत".into() }));
    }
    let allowed_scheme = source.starts_with("https://") || source.starts_with("http://") || source.starts_with("git://") || source.starts_with("ssh://") || source.starts_with("file://");
    if allowed_scheme {
        return fetch_git(main, dep_name, source);
    }
    fetch_local(main, dep_name, source)
}
pub fn fetch_local(main: &str, dep_name: &str, path: &str) -> Result<PathBuf, Diag> {
    let valid_name = !dep_name.is_empty() && dep_name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !valid_name {
        return Err(Diag::new("E0160", Span::default(), Msg { en: "invalid dependency name".into(), hi: "अमान्य निर्भरता नाम".into() }));
    }
    let root = root_of(main);
    let src = Path::new(path);
    let src = if src.is_absolute() { src.to_path_buf() } else { root.join(src) };
    let src_dir = std::fs::canonicalize(&src).map_err(|_| Diag::new("E0160", Span::default(), Msg { en: "package source not found".into(), hi: "पैकेज स्रोत नहीं मिला".into() }))?;
    if !src_dir.join("pranish.toml").is_file() {
        return Err(Diag::new("E0160", Span::default(), Msg { en: "package source is missing pranish.toml".into(), hi: "पैकेज स्रोत में pranish.toml नहीं मिला".into() }));
    }
    let deps_dir = root.join(".pranish").join("deps");
    std::fs::create_dir_all(&deps_dir).map_err(|_| cannot_write(&deps_dir).diag(Span::default()))?;
    let dest = deps_dir.join(dep_name);
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    copy_dir(&src_dir, &dest).map_err(|_| Diag::new("E0160", Span::default(), Msg { en: "failed to copy package".into(), hi: "पैकेज कॉपी करने में विफल".into() }))?;
    if !dest.join("pranish.toml").is_file() {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(Diag::new("E0160", Span::default(), Msg { en: "fetched repository is missing pranish.toml".into(), hi: "डाउनलोड रिपॉजिटरी में pranish.toml नहीं मिला".into() }));
    }
    let manifest_path = root.join("pranish.toml");
    let rel_dep = format!(".pranish/deps/{dep_name}");
    let entry_line = format!("{dep_name} = {{ path = \"{rel_dep}\" }}");
    let mut manifest = if manifest_path.is_file() {
        std::fs::read_to_string(&manifest_path).unwrap_or_default()
    } else {
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\n".to_string()
    };
    let mut lines: Vec<String> = manifest.lines().map(|l| l.to_string()).collect();
    let mut in_deps = false;
    let mut replaced = false;
    let mut deps_idx = None;
    for (idx, line) in lines.iter_mut().enumerate() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_deps = t == "[dependencies]";
            if in_deps {
                deps_idx = Some(idx);
            }
            continue;
        }
        if in_deps {
            if let Some((k, _)) = t.split_once('=') {
                if k.trim() == dep_name {
                    *line = entry_line.clone();
                    replaced = true;
                    break;
                }
            }
        }
    }
    if !replaced {
        if let Some(idx) = deps_idx {
            lines.insert(idx + 1, entry_line);
        } else {
            if !lines.is_empty() && !lines.last().map(|s| s.is_empty()).unwrap_or(true) {
                lines.push(String::new());
            }
            lines.push("[dependencies]".to_string());
            lines.push(entry_line);
        }
    }
    manifest = lines.join("\n") + "\n";
    std::fs::write(&manifest_path, manifest).map_err(|_| cannot_write(&manifest_path).diag(Span::default()))?;
    write(main)
}
fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        let ft = entry.file_type()?;
        if ft.is_dir() {
            copy_dir(&path, &target)?;
        } else if ft.is_file() {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

impl Graph {
    pub fn dep(&self, anchor: &Path, name: &str) -> Option<&Path> {
        let deps: &[String] = if anchor == &self.root {
            &self.root_deps
        } else if let Some(p) = self.packs.iter().find(|p| p.dir == anchor) {
            &p.deps
        } else {
            return None;
        };
        if !deps.iter().any(|d| d == name) {
            return None;
        }
        self.packs.iter().find(|p| p.name == name).map(|p| p.dir.as_path())
    }
    pub fn owns(&self, anchor: &Path) -> bool {
        self.packs.iter().any(|p| p.dir == anchor)
    }
    pub fn take_fault(&mut self) -> Option<Fault> {
        self.fault.take()
    }
    pub fn packages(&self) -> Vec<(&str, &str, &str)> {
        let mut rows: Vec<(&str, &str, &str)> = self.packs.iter().map(|p| (p.name.as_str(), p.version.as_str(), p.rel.as_str())).collect();
        rows.sort();
        rows
    }
    fn check_lock(&self) -> Result<(), Fault> {
        let path = self.root.join("pranish.lock");
        if !path.is_file() {
            return Ok(());
        }
        let got = std::fs::read_to_string(&path).map_err(|_| lock_fault(true))?;
        let mut parsed = parse_lock(&got).map_err(|_| lock_fault(false))?;
        let mut want = self.lock_entries()?;
        parsed.sort();
        want.sort();
        if parsed != want {
            return Err(lock_fault(false));
        }
        Ok(())
    }
    fn lock_entries(&self) -> Result<Vec<LockEntry>, Fault> {
        let mut rows: Vec<&One> = self.packs.iter().collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.rel.cmp(&b.rel)));
        let mut out = Vec::with_capacity(rows.len());
        for p in rows {
            out.push(LockEntry {
                name: p.name.clone(),
                version: p.version.clone(),
                path: p.rel.clone(),
                sha256: hash_dir(&p.dir)?,
            });
        }
        Ok(out)
    }
    fn lock_text(&self) -> Result<String, Fault> {
        let mut out = String::new();
        for p in self.lock_entries()? {
            out.push_str("[[package]]\n");
            out.push_str(&format!("name = \"{}\"\n", esc(&p.name)));
            out.push_str(&format!("version = \"{}\"\n", esc(&p.version)));
            out.push_str(&format!("path = \"{}\"\n", esc(&p.path)));
            out.push_str(&format!("sha256 = \"{}\"\n", p.sha256));
        }
        Ok(out)
    }
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LockEntry {
    name: String,
    version: String,
    path: String,
    sha256: String,
}
fn parse_lock(text: &str) -> Result<Vec<LockEntry>, ()> {
    let mut entries = Vec::new();
    let mut cur: Option<(Option<String>, Option<String>, Option<String>, Option<String>)> = None;
    let finish = |c: Option<(Option<String>, Option<String>, Option<String>, Option<String>)>, out: &mut Vec<LockEntry>| -> Result<(), ()> {
        let Some((name, version, path, sha256)) = c else { return Ok(()) };
        let (Some(name), Some(version), Some(path), Some(sha256)) = (name, version, path, sha256) else {
            return Err(());
        };
        if !is_sha256_hex(&sha256) {
            return Err(());
        }
        if out.iter().any(|e| e.name == name && e.path == path) {
            return Err(());
        }
        out.push(LockEntry { name, version, path, sha256 });
        Ok(())
    };
    for raw in text.lines() {
        let line = strip_hash(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[package]]" {
            finish(cur.take(), &mut entries)?;
            cur = Some((None, None, None, None));
            continue;
        }
        let Some((ref mut name, ref mut version, ref mut path, ref mut sha256)) = cur else {
            return Err(());
        };
        let (k, v) = split_eq(line).ok_or(())?;
        let val = quoted(v)?;
        match k {
            "name" if name.is_none() => *name = Some(val),
            "version" if version.is_none() => *version = Some(val),
            "path" if path.is_none() => *path = Some(val),
            "sha256" if sha256.is_none() => *sha256 = Some(val),
            _ => return Err(()),
        }
    }
    finish(cur.take(), &mut entries)?;
    Ok(entries)
}
fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn read_graph(root: &Path) -> Result<Graph, Fault> {
    let toml = root.join("pranish.toml");
    if !toml.is_file() {
        return Ok(Graph { root: root.to_path_buf(), packs: vec![], root_deps: vec![], fault: None });
    }
    let root_c = std::fs::canonicalize(root).map_err(|_| cannot_read(root))?;
    let mut walk = Walk { root_c, stack: vec![], names: vec![], done: HashSet::new(), packs: vec![], root_deps: vec![], root_name: String::new() };
    let start = walk.root_c.clone();
    walk.go(start, None)?;
    Ok(Graph { root: root.to_path_buf(), packs: walk.packs, root_deps: walk.root_deps, fault: None })
}
struct Walk {
    root_c: PathBuf,
    stack: Vec<PathBuf>,
    names: Vec<String>,
    done: HashSet<PathBuf>,
    packs: Vec<One>,
    root_deps: Vec<String>,
    root_name: String,
}
impl Walk {
    fn go(&mut self, dir: PathBuf, expected: Option<&str>) -> Result<(), Fault> {
        if let Some(i) = self.stack.iter().position(|d| d == &dir) {
            let mut chain: Vec<&str> = self.names[i..].iter().map(|s| s.as_str()).collect();
            chain.push(self.names[i].as_str());
            return Err(circle(&chain.join(" -> ")));
        }
        if self.done.contains(&dir) {
            if let Some(want) = expected {
                let got = self.stored(&dir).unwrap_or("").to_string();
                if got != want {
                    return Err(wrong_name(&dir, &got, want));
                }
            }
            return Ok(());
        }
        let meta = read_meta(&dir)?;
        if let Some(want) = expected {
            if meta.name != want {
                return Err(wrong_name(&dir, &meta.name, want));
            }
        }
        self.stack.push(dir.clone());
        self.names.push(meta.name.clone());
        let mut dep_names = vec![];
        for (dep_name, dep_path) in &meta.deps {
            let child = join_path(&dir, dep_path, dep_name)?;
            self.go(child, Some(dep_name))?;
            dep_names.push(dep_name.clone());
        }
        self.stack.pop();
        self.names.pop();
        self.done.insert(dir.clone());
        if dir == self.root_c {
            self.root_name = meta.name;
            self.root_deps = dep_names;
            return Ok(());
        }
        if self.packs.iter().any(|p| p.name == meta.name && p.dir != dir) {
            let name = meta.name.clone();
            return Err(Fault {
                code: "E0161",
                msg: Msg { en: format!("package `{name}` is listed in two folders"), hi: format!("पैकेज `{name}` दो फ़ोल्डरों में है") },
                help: None,
            });
        }
        let rel = rel_between(&self.root_c, &dir)?;
        self.packs.push(One { name: meta.name, version: meta.version, dir, rel, deps: dep_names });
        Ok(())
    }
    fn stored(&self, dir: &Path) -> Option<&str> {
        if dir == self.root_c {
            return Some(self.root_name.as_str());
        }
        self.packs.iter().find(|p| p.dir == dir).map(|p| p.name.as_str())
    }
}

fn read_meta(dir: &Path) -> Result<Meta, Fault> {
    let path = dir.join("pranish.toml");
    if !path.is_file() {
        let path = path.display().to_string();
        return Err(Fault {
            code: "E0161",
            msg: Msg { en: format!("`{path}` has no pranish.toml"), hi: format!("`{path}` में pranish.toml नहीं है") },
            help: Some(form_help()),
        });
    }
    let text = read_utf8(&path, "E0160")?;
    parse_meta(&path, &text)
}
fn parse_meta(file: &Path, text: &str) -> Result<Meta, Fault> {
    let shown = file.display().to_string();
    let mut section = String::new();
    let mut name = None;
    let mut version = None;
    let mut deps = vec![];
    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = strip_hash(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if line.starts_with("[[") || !line.ends_with(']') || line.len() < 3 {
                return Err(bad_line(&shown, line_no));
            }
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        if section != "package" && section != "dependencies" {
            if section.is_empty() {
                return Err(bad_line(&shown, line_no));
            }
            continue;
        }
        let Some((k, v)) = split_eq(line) else { return Err(bad_line(&shown, line_no)) };
        if section == "package" {
            if k == "name" {
                if name.is_some() {
                    return Err(twice(&shown, line_no, k));
                }
                let s = quoted(v).map_err(|_| bad_line(&shown, line_no))?;
                if !pkg_name(&s) {
                    return Err(bad_name(&shown, line_no, &s));
                }
                name = Some(s);
            } else if k == "version" {
                if version.is_some() {
                    return Err(twice(&shown, line_no, k));
                }
                let s = quoted(v).map_err(|_| bad_line(&shown, line_no))?;
                if s.is_empty() || s.chars().any(|c| c.is_control()) {
                    return Err(bad_line(&shown, line_no));
                }
                version = Some(s);
            }
        } else {
            if deps.iter().any(|(n, _)| n == k) {
                return Err(twice(&shown, line_no, k));
            }
            if !pkg_name(k) {
                return Err(bad_name(&shown, line_no, k));
            }
            let path = path_table(v).map_err(|_| dep_form(&shown, line_no, k))?;
            if remote(&path) {
                return Err(not_local(&path));
            }
            deps.push((k.to_string(), path));
        }
    }
    let Some(name) = name else { return Err(needs(&shown)) };
    let Some(version) = version else { return Err(needs(&shown)) };
    Ok(Meta { name, version, deps })
}
fn join_path(base: &Path, raw: &str, name: &str) -> Result<PathBuf, Fault> {
    if remote(raw) {
        return Err(not_local(raw));
    }
    let p = Path::new(raw);
    let full = if p.is_absolute() { p.to_path_buf() } else { base.join(p) };
    match std::fs::canonicalize(&full) {
        Ok(c) if c.is_dir() => Ok(c),
        Ok(c) => {
            let c = c.display().to_string();
            Err(Fault { code: "E0161", msg: Msg { en: format!("`{c}` is not a folder"), hi: format!("`{c}` फ़ोल्डर नहीं है") }, help: None })
        }
        Err(_) => {
            Err(Fault {
                code: "E0161",
                msg: Msg { en: format!("the folder `{raw}` for package `{name}` was not found"), hi: format!("पैकेज `{name}` का फ़ोल्डर `{raw}` नहीं मिला") },
                help: None,
            })
        }
    }
}
fn remote(path: &str) -> bool {
    let p = path.trim();
    p.is_empty() || p.contains("://") || p.starts_with("git@") || p.starts_with("git+") || p.contains('\0')
}
fn rel_between(from: &Path, to: &Path) -> Result<String, Fault> {
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let mut i = 0;
    while i < a.len() && i < b.len() && a[i] == b[i] {
        i += 1;
    }
    let mut parts = vec![];
    for _ in i..a.len() {
        parts.push("..".to_string());
    }
    for c in &b[i..] {
        let Some(s) = c.as_os_str().to_str() else {
            return Err(cannot_read(to));
        };
        parts.push(s.to_string());
    }
    if parts.is_empty() {
        return Ok(".".into());
    }
    Ok(parts.join("/"))
}
fn hash_dir(dir: &Path) -> Result<String, Fault> {
    let mut files = vec![];
    collect(dir, dir, &mut files)?;
    files.sort();
    let mut sha = Sha::new();
    for (rel, path) in files {
        let bytes = std::fs::read(&path).map_err(|_| cannot_read(&path))?;
        sha.update(&(rel.len() as u64).to_be_bytes());
        sha.update(rel.as_bytes());
        sha.update(&(bytes.len() as u64).to_be_bytes());
        sha.update(&bytes);
    }
    Ok(hex(&sha.finish()))
}
fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), Fault> {
    let rd = std::fs::read_dir(dir).map_err(|_| cannot_read(dir))?;
    for e in rd {
        let e = e.map_err(|_| cannot_read(dir))?;
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        let path = e.path();
        let ft = e.file_type().map_err(|_| cannot_read(&path))?;
        if ft.is_symlink() && path.is_dir() {
            continue;
        }
        if path.is_dir() {
            collect(root, &path, out)?;
        } else if path.is_file() && (name.ends_with(".pn") || path == root.join("pranish.toml")) {
            let rel = path.strip_prefix(root).map_err(|_| cannot_read(&path))?;
            let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            out.push((rel, path));
        }
    }
    Ok(())
}
fn read_utf8(path: &Path, code: &'static str) -> Result<String, Fault> {
    let b = std::fs::read(path).map_err(|_| cannot_read(path))?;
    let t = String::from_utf8(b).map_err(|_| {
        let path = path.display().to_string();
        Fault { code, msg: Msg { en: format!("`{path}` is not UTF-8 text"), hi: format!("`{path}` UTF-8 टेक्स्ट नहीं है") }, help: None }
    })?;
    Ok(t.strip_prefix('\u{feff}').map(|s| s.to_string()).unwrap_or(t))
}
fn strip_hash(s: &str) -> &str {
    let b = s.as_bytes();
    let (mut i, mut q, mut esc) = (0, false, false);
    while i < b.len() {
        let c = b[i];
        if esc {
            esc = false;
        } else if q && c == b'\\' {
            esc = true;
        } else if c == b'"' {
            q = !q;
        } else if c == b'#' && !q {
            return &s[..i];
        }
        i += 1;
    }
    s
}
fn split_eq(line: &str) -> Option<(&str, &str)> {
    let i = line.find('=')?;
    Some((line[..i].trim(), line[i + 1..].trim()))
}
fn quoted(s: &str) -> Result<String, ()> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 2 || b[0] != b'"' || b[b.len() - 1] != b'"' {
        return Err(());
    }
    let mut out = String::new();
    let mut i = 1;
    while i < b.len() - 1 {
        if b[i] == b'\\' {
            if i + 1 >= b.len() - 1 {
                return Err(());
            }
            match b[i + 1] {
                b'\\' => out.push('\\'),
                b'"' => out.push('"'),
                _ => return Err(()),
            }
            i += 2;
            continue;
        }
        if b[i] == b'"' || b[i] == b'\n' || b[i] == b'\r' {
            return Err(());
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}
fn path_table(v: &str) -> Result<String, ()> {
    let v = v.trim();
    if !v.starts_with('{') || !v.ends_with('}') {
        return Err(());
    }
    let inner = v[1..v.len() - 1].trim();
    let (k, rest) = split_eq(inner).ok_or(())?;
    if k != "path" {
        return Err(());
    }
    quoted(rest)
}
fn pkg_name(s: &str) -> bool {
    let mut cs = s.chars();
    match cs.next() {
        Some(c) if c.is_ascii_lowercase() || c == '_' => {}
        _ => return false,
    }
    s != "std" && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}
fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o
}
fn form_help() -> Msg {
    Msg {
        en: "write [package] with name and version, and a dependency as name = { path = \"../folder\" }".into(),
        hi: "[package] में name और version लिखें, और निर्भरता ऐसे: name = { path = \"../folder\" }".into(),
    }
}
fn bad_line(file: &str, line: usize) -> Fault {
    Fault {
        code: "E0160",
        msg: Msg { en: format!("{file}:{line}: this line is not a valid package line"), hi: format!("{file}:{line}: यह पंक्ति सही पैकेज पंक्ति नहीं है") },
        help: Some(form_help()),
    }
}
fn needs(file: &str) -> Fault {
    Fault {
        code: "E0160",
        msg: Msg { en: format!("`{file}` needs [package] with name and version"), hi: format!("`{file}` में [package] का name और version चाहिए") },
        help: Some(form_help()),
    }
}
fn twice(file: &str, line: usize, name: &str) -> Fault {
    Fault {
        code: "E0160",
        msg: Msg { en: format!("{file}:{line}: `{name}` is listed twice"), hi: format!("{file}:{line}: `{name}` दो बार लिखा है") },
        help: Some(form_help()),
    }
}
fn bad_name(file: &str, line: usize, name: &str) -> Fault {
    Fault {
        code: "E0160",
        msg: Msg { en: format!("{file}:{line}: `{name}` cannot be a package name"), hi: format!("{file}:{line}: `{name}` पैकेज का नाम नहीं हो सकता") },
        help: Some(form_help()),
    }
}
fn dep_form(file: &str, line: usize, name: &str) -> Fault {
    Fault {
        code: "E0160",
        msg: Msg {
            en: format!("{file}:{line}: write {name} = {{ path = \"folder\" }}"),
            hi: format!("{file}:{line}: ऐसे लिखें: {name} = {{ path = \"folder\" }}"),
        },
        help: Some(form_help()),
    }
}
fn not_local(path: &str) -> Fault {
    Fault {
        code: "E0161",
        msg: Msg {
            en: format!("`{path}` is not a local folder. Packages stay on this computer and nothing is downloaded"),
            hi: format!("`{path}` स्थानीय फ़ोल्डर नहीं है। पैकेज इसी कंप्यूटर पर रहते हैं और कुछ डाउनलोड नहीं होता"),
        },
        help: None,
    }
}
fn wrong_name(path: &Path, got: &str, want: &str) -> Fault {
    let path = path.display().to_string();
    Fault {
        code: "E0161",
        msg: Msg { en: format!("`{path}` is package `{got}`, not `{want}`"), hi: format!("`{path}` पैकेज `{got}` है, `{want}` नहीं") },
        help: None,
    }
}
fn circle(chain: &str) -> Fault {
    Fault {
        code: "E0162",
        msg: Msg { en: format!("packages depend on each other in a circle: {chain}"), hi: format!("पैकेज एक चक्र में एक दूसरे पर निर्भर हैं: {chain}") },
        help: Some(Msg { en: "remove one dependency so the chain does not come back".into(), hi: "एक निर्भरता हटाएँ ताकि सिलसिला वापस न आए".into() }),
    }
}
fn lock_fault(unread: bool) -> Fault {
    let msg = if unread {
        Msg { en: "`pranish.lock` cannot be read. Run `pranish lock` again.".into(), hi: "`pranish.lock` पढ़ी नहीं जा सकी। फिर से `pranish lock` चलाएँ।".into() }
    } else {
        Msg { en: "`pranish.lock` does not match the packages. Run `pranish lock` again.".into(), hi: "`pranish.lock` पैकेजों से मेल नहीं खाता। फिर से `pranish lock` चलाएँ।".into() }
    };
    Fault {
        code: "E0163",
        msg,
        help: Some(Msg {
            en: "a package file changed, or a dependency was added or removed".into(),
            hi: "किसी पैकेज की फ़ाइल बदली है, या कोई निर्भरता जुड़ी या हटी है".into(),
        }),
    }
}
fn cannot_read(path: &Path) -> Fault {
    let path = path.display().to_string();
    Fault { code: "E0161", msg: Msg { en: format!("`{path}` cannot be read"), hi: format!("`{path}` पढ़ी नहीं जा सकी") }, help: None }
}
fn cannot_write(path: &Path) -> Fault {
    let path = path.display().to_string();
    Fault { code: "E0161", msg: Msg { en: format!("`{path}` cannot be written"), hi: format!("`{path}` लिखी नहीं जा सकी") }, help: None }
}

struct Sha {
    h: [u32; 8],
    buf: [u8; 64],
    n: usize,
    len: u64,
}
impl Sha {
    fn new() -> Sha {
        Sha {
            h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buf: [0; 64],
            n: 0,
            len: 0,
        }
    }
    fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        if self.n > 0 {
            let k = (64 - self.n).min(data.len());
            self.buf[self.n..self.n + k].copy_from_slice(&data[..k]);
            self.n += k;
            data = &data[k..];
            if self.n == 64 {
                self.block();
                self.n = 0;
            }
        }
        while data.len() >= 64 {
            self.buf.copy_from_slice(&data[..64]);
            self.block();
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.n = data.len();
        }
    }
    fn block(&mut self) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7,
            0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
            0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
            0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
            0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([self.buf[i * 4], self.buf[i * 4 + 1], self.buf[i * 4 + 2], self.buf[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d) = (self.h[0], self.h[1], self.h[2], self.h[3]);
        let (mut e, mut f, mut g, mut h) = (self.h[4], self.h[5], self.h[6], self.h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }
    fn finish(mut self) -> [u8; 32] {
        let bits = self.len * 8;
        self.buf[self.n] = 0x80;
        self.n += 1;
        if self.n > 56 {
            while self.n < 64 {
                self.buf[self.n] = 0;
                self.n += 1;
            }
            self.block();
            self.n = 0;
        }
        while self.n < 56 {
            self.buf[self.n] = 0;
            self.n += 1;
        }
        self.buf[56..].copy_from_slice(&bits.to_be_bytes());
        self.block();
        let mut out = [0u8; 32];
        for (i, v) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }
}
#[cfg(test)]
fn sha256(data: &[u8]) -> String {
    let mut s = Sha::new();
    s.update(data);
    hex(&s.finish())
}
fn hex(d: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(d.len() * 2);
    for b in d {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn sha256_matches_known_values() {
        assert_eq!(super::sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(super::sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(super::sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    }

    #[test]
    fn lockfile_generation_and_verification_is_deterministic() {
        let dir = std::env::temp_dir().join(format!("pranish-pkg-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = dir.join("app");
        let dep = dir.join("dep");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&dep).unwrap();
        std::fs::write(dep.join("pranish.toml"), "[package]\nname = \"dep\"\nversion = \"0.1.0\"\n").unwrap();
        std::fs::write(dep.join("lib.pn"), "pub fn val() -> i64 { return 7 }\n").unwrap();
        std::fs::write(app.join("pranish.toml"), "[package]\nname = \"app\"\nversion = \"1.0.0\"\n\n[dependencies]\ndep = { path = \"../dep\" }\n").unwrap();
        let main = app.join("main.pn");
        std::fs::write(&main, "import dep\n\nfn main() { print(dep.val()) }\n").unwrap();
        let main_s = main.to_str().unwrap();

        assert!(super::verify(main_s).is_err());

        let lock_path = super::write(main_s).unwrap();
        let first = std::fs::read_to_string(&lock_path).unwrap();
        super::write(main_s).unwrap();
        let second = std::fs::read_to_string(&lock_path).unwrap();
        assert_eq!(first, second);
        assert!(super::open(&app).take_fault().is_none());
        assert!(super::verify(main_s).is_ok());

        let crlf = first.replace('\n', "\r\n");
        std::fs::write(&lock_path, &crlf).unwrap();
        assert!(super::open(&app).take_fault().is_none());
        assert!(super::verify(main_s).is_ok());

        let bad_sum = first.replace("sha256 = \"", "sha256 = \"0").replacen("0", "", 0);
        let tampered = if let Some(idx) = first.find("sha256 = \"") {
            let mut s = first.clone();
            let pos = idx + 10;
            let flip = if &s[pos..pos + 1] == "0" { "1" } else { "0" };
            s.replace_range(pos..pos + 1, flip);
            s
        } else {
            bad_sum
        };
        std::fs::write(&lock_path, tampered).unwrap();
        let f = super::open(&app).take_fault().unwrap();
        assert_eq!(f.code, "E0163");
        assert!(super::verify(main_s).is_err());

        std::fs::write(&lock_path, format!("{first}[[package]]\nname = \"extra\"\nversion = \"0.1.0\"\npath = \"../extra\"\nsha256 = \"{}\"\n", super::sha256(b"x"))).unwrap();
        assert_eq!(super::open(&app).take_fault().unwrap().code, "E0163");

        super::write(main_s).unwrap();
        std::fs::write(dep.join("lib.pn"), "pub fn val() -> i64 { return 8 }\n").unwrap();
        assert_eq!(super::open(&app).take_fault().unwrap().code, "E0163");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_url_fetch_and_lock_verify() {
        let dir = std::env::temp_dir().join(format!("pranish-git-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let remote = dir.join("remote_dep");
        let app = dir.join("app");
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(remote.join("pranish.toml"), "[package]\nname = \"gdep\"\nversion = \"0.2.0\"\n").unwrap();
        std::fs::write(remote.join("lib.pn"), "pub fn answer() -> i64 { return 42 }\n").unwrap();
        let run_git = |cwd: &std::path::Path, args: &[&str]| {
            let st = std::process::Command::new("git")
                .current_dir(cwd)
                .args(args)
                .env("GIT_AUTHOR_NAME", "Test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "Test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .status()
                .unwrap();
            assert!(st.success(), "git {:?} failed", args);
        };
        run_git(&remote, &["init"]);
        run_git(&remote, &["add", "."]);
        run_git(&remote, &["commit", "-m", "init"]);
        std::fs::write(app.join("pranish.toml"), "[package]\nname = \"app\"\nversion = \"1.0.0\"\n").unwrap();
        let main = app.join("main.pn");
        std::fs::write(&main, "import gdep\n\nfn main() { print(gdep.answer()) }\n").unwrap();
        let url = format!("file://{}", remote.display());
        let lock_path = super::fetch_git(main.to_str().unwrap(), "gdep", &url).unwrap();
        assert!(lock_path.is_file());
        assert!(super::verify(main.to_str().unwrap()).is_ok());
        let fetched_lib = app.join(".pranish").join("deps").join("gdep").join("lib.pn");
        std::fs::write(&fetched_lib, "pub fn answer() -> i64 { return 99 }\n").unwrap();
        assert!(super::verify(main.to_str().unwrap()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn workspace_members_parse_and_resolve() {
        let dir = std::env::temp_dir().join(format!("pranish-ws-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("core")).unwrap();
        std::fs::create_dir_all(dir.join("cli")).unwrap();
        std::fs::write(dir.join("pranish.toml"), "[workspace]\nmembers = [\"core\", \"cli\"]\n").unwrap();
        std::fs::write(dir.join("core").join("pranish.toml"), "[package]\nname = \"core\"\nversion = \"0.1.0\"\n").unwrap();
        std::fs::write(dir.join("cli").join("pranish.toml"), "[package]\nname = \"cli\"\nversion = \"0.1.0\"\n").unwrap();
        let ms = super::workspace_members(&dir).ok().unwrap();
        assert_eq!(ms.len(), 2);
        assert!(ms[0].ends_with("core"));
        assert!(ms[1].ends_with("cli"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn registry_lookup_and_manifest_resolution() {
        let dir = std::env::temp_dir().join(format!("pranish-reg-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dep = dir.join("dep");
        let app = dir.join("app");
        std::fs::create_dir_all(&dep).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(dep.join("pranish.toml"), "[package]\nname = \"rdep\"\nversion = \"0.3.0\"\n").unwrap();
        std::fs::write(dep.join("lib.pn"), "pub fn ans() -> i64 { return 7 }\n").unwrap();
        std::fs::write(app.join("pranish.toml"), "[package]\nname = \"app\"\nversion = \"1.0.0\"\n").unwrap();
        let main = app.join("main.pn");
        std::fs::write(&main, "import rdep\n\nfn main() { print(rdep.ans()) }\n").unwrap();
        let main_s = main.to_str().unwrap();
        let reg = dir.join("registry.json");
        let escaped = dep.display().to_string().replace('\\', "\\\\");
        let reg_text = format!(r#"{{ "rdep": "{escaped}" }}"#);
        std::fs::write(&reg, reg_text).unwrap();
        let resolved = super::registry_resolve_file(&reg, "rdep").unwrap();
        assert_eq!(resolved, dep.display().to_string());
        let lock_path = super::fetch_source(main_s, "rdep", &resolved).unwrap();
        assert!(lock_path.is_file());
        assert!(super::verify(main_s).is_ok());
        let manifest = std::fs::read_to_string(app.join("pranish.toml")).unwrap();
        assert!(manifest.contains("rdep = { path = \".pranish/deps/rdep\" }"));
        let reg2 = dir.join("registry.toml");
        std::fs::write(&reg2, format!("rdep = \"{escaped}\"\n")).unwrap();
        assert_eq!(super::registry_resolve_file(&reg2, "rdep").unwrap(), dep.display().to_string());
        let missing = super::registry_resolve_file(&reg2, "nope");
        assert!(missing.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
