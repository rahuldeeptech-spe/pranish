use crate::diag::Lang;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct ProgramFeatures {
    pub functions: usize,
    pub loops: usize,
    pub branches: usize,
    pub arithmetic: usize,
    pub array_ops: usize,
    pub recursion: bool,
    pub workload_class: String,
}

pub fn extract_features(src: &str) -> ProgramFeatures {
    let functions = count_word(src, "fn");
    let loops = count_word(src, "while") + count_word(src, "for") + count_word(src, "loop");
    let branches = count_word(src, "if") + count_word(src, "match") + count_word(src, "else");
    let arithmetic = src.bytes().filter(|b| *b == b'+' || *b == b'-' || *b == b'*' || *b == b'/' || *b == b'%').count();
    let array_ops = src.bytes().filter(|b| *b == b'[').count();
    let names = function_names(src);
    let recursion = names.iter().any(|n| count_occurrences(src, n) > 1);
    let workload_class = classify(functions, loops, branches, arithmetic, array_ops);
    ProgramFeatures { functions, loops, branches, arithmetic, array_ops, recursion, workload_class }
}

fn count_word(src: &str, word: &str) -> usize {
    let bytes = src.as_bytes();
    let w = word.as_bytes();
    let mut n = 0usize;
    let mut i = 0usize;
    while i + w.len() <= bytes.len() {
        if bytes[i..].starts_with(w) {
            let prev_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
            let next = i + w.len();
            let next_ok = next == bytes.len() || !is_ident_byte(bytes[next]);
            if prev_ok && next_ok {
                n += 1;
            }
            i += w.len();
        } else {
            i += 1;
        }
    }
    n
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn function_names(src: &str) -> Vec<String> {
    let bytes = src.as_bytes();
    let mut names = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"fn") {
            let prev_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
            let next = i + 2;
            let next_ok = next == bytes.len() || !is_ident_byte(bytes[next]);
            if prev_ok && next_ok {
                let mut j = next;
                while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t' || bytes[j] == b'\n' || bytes[j] == b'\r') {
                    j += 1;
                }
                let start = j;
                while j < bytes.len() && is_ident_byte(bytes[j]) {
                    j += 1;
                }
                if j > start {
                    names.push(String::from_utf8_lossy(&bytes[start..j]).to_string());
                }
            }
        }
        i += 1;
    }
    names
}

fn count_occurrences(src: &str, needle: &str) -> usize {
    let mut n = 0usize;
    let mut start = 0usize;
    while let Some(pos) = src[start..].find(needle) {
        n += 1;
        start += pos + needle.len().max(1);
    }
    n
}

fn classify(_functions: usize, loops: usize, branches: usize, arithmetic: usize, array_ops: usize) -> String {
    if loops >= 1 && (arithmetic >= loops.saturating_mul(2) || arithmetic >= 8) && loops >= branches {
        return "compute_loop".to_string();
    }
    if branches > loops && branches >= 3 {
        return "control_heavy".to_string();
    }
    if array_ops >= 3 && array_ops >= loops {
        return "data_heavy".to_string();
    }
    if loops >= 1 {
        return "compute_loop".to_string();
    }
    "general".to_string()
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct OptArm {
    pub name: &'static str,
    pub flags: Vec<String>,
    pub pgo: bool,
}

impl OptArm {
    pub fn all() -> Vec<OptArm> {
        vec![
            OptArm { name: "balanced_o2", flags: vec!["-O2".to_string()], pgo: true },
            OptArm { name: "aggr_o3", flags: vec!["-O3".to_string()], pgo: true },
            OptArm { name: "o3_unroll", flags: vec!["-O3".to_string(), "-funroll-loops".to_string()], pgo: true },
            OptArm { name: "o3_lto_native", flags: vec!["-O3".to_string(), "-flto".to_string(), "-march=native".to_string()], pgo: true },
            OptArm { name: "size_os", flags: vec!["-Os".to_string()], pgo: true },
        ]
    }
}

#[derive(Clone, Debug)]
pub struct ArmStats {
    pub workload_class: String,
    pub arm: String,
    pub pulls: u32,
    pub mean_ms: f64,
    pub best_ms: f64,
}

#[derive(Clone, Debug, Default)]
pub struct BrainState {
    pub entries: Vec<ArmStats>,
}

impl BrainState {
    pub fn load(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        if text.trim().is_empty() {
            return Self::default();
        }
        parse_state(&text).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = self.to_json();
        let tmp = path.with_extension("tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn record(&mut self, class: &str, arm: &str, ms: f64) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.workload_class == class && e.arm == arm) {
            let n = e.pulls as f64;
            e.mean_ms = (e.mean_ms * n + ms) / (n + 1.0);
            e.pulls += 1;
            if e.pulls == 1 {
                e.best_ms = ms;
            } else if ms < e.best_ms {
                e.best_ms = ms;
            }
        } else {
            self.entries.push(ArmStats {
                workload_class: class.to_string(),
                arm: arm.to_string(),
                pulls: 1,
                mean_ms: ms,
                best_ms: ms,
            });
        }
    }

    pub fn recommend_arm(&self, class: &str) -> String {
        let arms = OptArm::all();
        let total: u32 = self.entries.iter().filter(|e| e.workload_class == class).map(|e| e.pulls).sum();
        for arm in &arms {
            let pulls = self.entries.iter().find(|e| e.workload_class == class && e.arm == arm.name).map(|e| e.pulls).unwrap_or(0);
            if pulls == 0 {
                return arm.name.to_string();
            }
        }
        let mut best_name = arms[0].name.to_string();
        let mut best_score = f64::MAX;
        for arm in &arms {
            let e = self.entries.iter().find(|e| e.workload_class == class && e.arm == arm.name).unwrap();
            let exploration = if total > 0 {
                (2.0 * (total as f64).ln() / e.pulls as f64).sqrt()
            } else {
                0.0
            };
            let score = e.mean_ms - exploration;
            if score < best_score {
                best_score = score;
                best_name = arm.name.to_string();
            }
        }
        best_name
    }

    pub fn best_arm(&self, class: &str) -> Option<String> {
        self.entries.iter().filter(|e| e.workload_class == class && e.pulls > 0)
            .min_by(|a, b| a.best_ms.partial_cmp(&b.best_ms).unwrap_or(std::cmp::Ordering::Equal))
            .map(|e| e.arm.clone())
    }

    pub fn to_json(&self) -> String {
        let mut s = String::from("{\n  \"entries\": [");
        for (i, e) in self.entries.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!("\n    {{\"workload_class\":\"{}\",\"arm\":\"{}\",\"pulls\":{},\"mean_ms\":{},\"best_ms\":{}}}",
                esc(&e.workload_class), esc(&e.arm), e.pulls, fmt_f64(e.mean_ms), fmt_f64(e.best_ms)));
        }
        if !self.entries.is_empty() {
            s.push('\n');
            s.push_str("  ");
        }
        s.push_str("]\n}\n");
        s
    }
}

pub(crate) fn fmt_f64(v: f64) -> String {
    format!("{:.6}", v)
}

pub(crate) fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn parse_state(text: &str) -> Option<BrainState> {
    let v = parse_json(text)?;
    let obj = as_obj(&v)?;
    let entries_val = get(obj, "entries")?;
    let arr = as_arr(entries_val)?;
    let mut entries = Vec::new();
    for item in arr {
        let o = as_obj(item)?;
        let workload_class = get_str(o, "workload_class")?;
        let arm = get_str(o, "arm")?;
        let pulls = get_num(o, "pulls").unwrap_or(0.0) as u32;
        let mean_ms = get_num(o, "mean_ms").unwrap_or(0.0);
        let best_ms = get_num(o, "best_ms").unwrap_or(0.0);
        entries.push(ArmStats { workload_class, arm, pulls, mean_ms, best_ms });
    }
    Some(BrainState { entries })
}

#[allow(dead_code)]
pub(crate) enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

pub(crate) fn parse_json(s: &str) -> Option<JsonValue> {
    let mut p = Parser { bytes: s.as_bytes(), pos: 0 };
    let v = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return None;
    }
    Some(v)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && (self.bytes[self.pos] == b' ' || self.bytes[self.pos] == b'\n' || self.bytes[self.pos] == b'\r' || self.bytes[self.pos] == b'\t') {
            self.pos += 1;
        }
    }
    fn parse_value(&mut self) -> Option<JsonValue> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return None;
        }
        match self.bytes[self.pos] {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(JsonValue::Str),
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Some(JsonValue::Bool(true))
                } else {
                    None
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Some(JsonValue::Bool(false))
                } else {
                    None
                }
            }
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Some(JsonValue::Null)
                } else {
                    None
                }
            }
            _ => self.parse_num(),
        }
    }
    fn parse_obj(&mut self) -> Option<JsonValue> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'}' {
            self.pos += 1;
            return Some(JsonValue::Object(items));
        }
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'"' {
                return None;
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b':' {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            items.push((key, val));
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return None;
            }
            if self.bytes[self.pos] == b',' {
                self.pos += 1;
                continue;
            }
            if self.bytes[self.pos] == b'}' {
                self.pos += 1;
                break;
            }
            return None;
        }
        Some(JsonValue::Object(items))
    }
    fn parse_arr(&mut self) -> Option<JsonValue> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b']' {
            self.pos += 1;
            return Some(JsonValue::Array(items));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return None;
            }
            if self.bytes[self.pos] == b',' {
                self.pos += 1;
                continue;
            }
            if self.bytes[self.pos] == b']' {
                self.pos += 1;
                break;
            }
            return None;
        }
        Some(JsonValue::Array(items))
    }
    fn parse_str(&mut self) -> Option<String> {
        if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return None;
                }
                let e = self.bytes[self.pos];
                match e {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b't' => out.push('\t'),
                    b'r' => out.push('\r'),
                    _ => return None,
                }
                self.pos += 1;
            } else {
                out.push(b as char);
                self.pos += 1;
            }
        }
        None
    }
    fn parse_num(&mut self) -> Option<JsonValue> {
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'-' || b == b'+' || b == b'.' || b == b'e' || b == b'E' || b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return None;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        let n: f64 = s.parse().ok()?;
        Some(JsonValue::Number(n))
    }
}

pub(crate) fn as_obj(v: &JsonValue) -> Option<&Vec<(String, JsonValue)>> {
    match v {
        JsonValue::Object(o) => Some(o),
        _ => None,
    }
}

pub(crate) fn as_arr(v: &JsonValue) -> Option<&Vec<JsonValue>> {
    match v {
        JsonValue::Array(a) => Some(a),
        _ => None,
    }
}

pub(crate) fn get<'a>(obj: &'a Vec<(String, JsonValue)>, key: &str) -> Option<&'a JsonValue> {
    obj.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub(crate) fn get_str(obj: &Vec<(String, JsonValue)>, key: &str) -> Option<String> {
    match get(obj, key)? {
        JsonValue::Str(s) => Some(s.clone()),
        _ => None,
    }
}

pub(crate) fn get_num(obj: &Vec<(String, JsonValue)>, key: &str) -> Option<f64> {
    match get(obj, key)? {
        JsonValue::Number(n) => Some(*n),
        _ => None,
    }
}

pub(crate) fn get_bool(obj: &Vec<(String, JsonValue)>, key: &str) -> Option<bool> {
    match get(obj, key)? {
        JsonValue::Bool(b) => Some(*b),
        _ => None,
    }
}

pub fn brain_dir() -> PathBuf {
    std::env::var_os("PRANISH_BRAIN_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".pranish"))
}

pub fn brain_path() -> PathBuf {
    brain_dir().join("brain.json")
}

pub fn compile_arm(c_code: &str, out: &Path, arm: &OptArm, pgo: bool, parts: &(Vec<String>, bool)) -> Result<(), String> {
    let w = crate::Work::new();
    let c = w.0.join("program.c");
    std::fs::write(&c, c_code).map_err(|e| format!("cannot write the C code: {e}"))?;
    let (names, from_env) = crate::compilers();
    let mut last_err = None;
    for cc in &names {
        let mut cmd = if Path::new(cc).is_file() {
            Command::new(cc)
        } else {
            let mut parts_cc = cc.split_whitespace();
            let Some(prog) = parts_cc.next() else { continue };
            let mut cmd = Command::new(prog);
            cmd.args(parts_cc);
            cmd
        };
        cmd.args(["-std=gnu11", "-g", "-fno-strict-aliasing", "-ffp-contract=off"]);
        for f in &arm.flags {
            cmd.arg(f);
        }
        if let Ok(f) = std::env::var("PRANISH_CFLAGS") {
            cmd.args(f.split_whitespace());
        } else {
            cmd.arg("-w");
        }
        if pgo || arm.pgo {
            cmd.arg("-fprofile-generate");
        }
        cmd.arg("-o").arg(out).arg(&c).args(&parts.0).arg("-lm");
        if cfg!(windows) {
            cmd.args(["-lws2_32", "-lbcrypt"]);
        }
        if c_code.contains("#define PN_LIBRARY") {
            cmd.args(["-shared", "-fPIC", "-fvisibility=hidden"]);
        }
        if !cfg!(windows) && c_code.contains("#define PN_THREADS") {
            cmd.arg("-pthread");
        }
        if cfg!(target_os = "linux") && c_code.contains("pn_library") {
            cmd.arg("-ldl");
        }
        match cmd.output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                if parts.1 {
                    return Err(format!("the C compiler found a mistake. Check your `extern` functions, and that each header and library is installed:\n{err}"));
                }
                return Err(format!("the C compiler refused the generated code; this is a Pranish bug, please report it:\n{err}"));
            }
            Err(e) => last_err = Some((cc.clone(), e)),
        }
    }
    if from_env {
        if let Some((cc, e)) = last_err {
            return Err(format!("no C compiler found: cannot run `{cc}` from CC ({e})"));
        }
    }
    Err(crate::missing_cc(Lang::En))
}

const DEFAULT_TRIPS: f64 = 16.0;
const TRIP_CAP: f64 = 1.0e6;
const WEIGHT_CAP: f64 = 1.0e9;

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub class: String,
    pub loops: usize,
    pub max_depth: usize,
    pub trip_weight: f64,
    pub hot_arith: f64,
    pub hot_branch: f64,
    pub hot_call: f64,
    pub calls: usize,
    pub size_units: usize,
    pub pressure: f64,
    pub recursive: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Word(String),
    Num(f64),
    Lit,
    Mark(u8),
}

fn pieces(src: &str) -> Vec<Piece> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            out.push(Piece::Lit);
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c.is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                i += 1;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                    i += 1;
                }
            }
            let text: String = String::from_utf8_lossy(&b[start..i]).chars().filter(|c| *c != '_').collect();
            out.push(Piece::Num(text.parse::<f64>().unwrap_or(DEFAULT_TRIPS)));
        } else if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80) {
                i += 1;
            }
            out.push(Piece::Word(String::from_utf8_lossy(&b[start..i]).to_string()));
        } else {
            out.push(Piece::Mark(c));
            i += 1;
        }
    }
    out
}

fn trip_guess(p: &[Piece], at: usize) -> f64 {
    let Some(Piece::Word(kw)) = p.get(at) else { return DEFAULT_TRIPS };
    let end = (at + 64).min(p.len());
    let mut j = at + 1;
    let mut found = None;
    while j < end {
        if p[j] == Piece::Mark(b'{') {
            break;
        }
        if kw == "for" && p[j] == Piece::Mark(b'.') && p.get(j + 1) == Some(&Piece::Mark(b'.')) {
            let mut k = j + 2;
            let inclusive = p.get(k) == Some(&Piece::Mark(b'='));
            if inclusive {
                k += 1;
            }
            if let Some(Piece::Num(hi)) = p.get(k) {
                let lo = match j.checked_sub(1).and_then(|x| p.get(x)) {
                    Some(Piece::Num(lo)) => *lo,
                    _ => 0.0,
                };
                found = Some(hi - lo + if inclusive { 1.0 } else { 0.0 });
            }
            break;
        }
        if kw == "while" && p[j] == Piece::Mark(b'<') {
            let mut k = j + 1;
            if p.get(k) == Some(&Piece::Mark(b'=')) {
                k += 1;
            }
            if let Some(Piece::Num(hi)) = p.get(k) {
                found = Some(*hi);
                break;
            }
        }
        j += 1;
    }
    found.unwrap_or(DEFAULT_TRIPS).clamp(1.0, TRIP_CAP)
}

struct LoopScope {
    open: usize,
    trip: f64,
    names: std::collections::HashSet<String>,
}

struct FnScope {
    open: usize,
    name: String,
    names: std::collections::HashSet<String>,
}

fn weight_of(loops: &[LoopScope]) -> f64 {
    loops.iter().fold(1.0, |acc, l| (acc * l.trip).min(WEIGHT_CAP))
}

pub fn profile_source(src: &str) -> Profile {
    let text = crate::words::translate(src, "en");
    let class = extract_features(&text).workload_class;
    let p = pieces(&text);
    let mut out = Profile { class, loops: 0, max_depth: 0, trip_weight: 1.0, hot_arith: 0.0, hot_branch: 0.0, hot_call: 0.0, calls: 0, size_units: p.len(), pressure: 0.0, recursive: false };
    let mut depth = 0usize;
    let mut loops: Vec<LoopScope> = Vec::new();
    let mut fns: Vec<FnScope> = Vec::new();
    let mut pending_loop: Option<f64> = None;
    let mut pending_fn: Option<String> = None;
    let mut header: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut loop_pressure = 0usize;
    let mut fn_pressure = 0usize;
    for (i, piece) in p.iter().enumerate() {
        match piece {
            Piece::Word(w) => {
                let after_fn = i > 0 && p[i - 1] == Piece::Word("fn".into());
                if after_fn {
                    pending_fn = Some(w.clone());
                    continue;
                }
                match w.as_str() {
                    "for" | "while" | "loop" => {
                        pending_loop = Some(if w == "loop" { DEFAULT_TRIPS } else { trip_guess(&p, i) });
                        header.clear();
                        out.loops += 1;
                    }
                    "if" | "match" | "else" => out.hot_branch += weight_of(&loops),
                    _ => {
                        let keyword = crate::lexer::KEYWORDS.contains(&w.as_str());
                        let call = p.get(i + 1) == Some(&Piece::Mark(b'(')) && !keyword;
                        if call {
                            out.calls += 1;
                            out.hot_call += weight_of(&loops);
                            if fns.last().is_some_and(|f| f.name == *w) {
                                out.recursive = true;
                            }
                        } else if !keyword {
                            for l in loops.iter_mut() {
                                l.names.insert(w.clone());
                            }
                            for f in fns.iter_mut() {
                                f.names.insert(w.clone());
                            }
                            if pending_loop.is_some() {
                                header.insert(w.clone());
                            }
                        }
                    }
                }
            }
            Piece::Mark(b'{') => {
                depth += 1;
                if let Some(trip) = pending_loop.take() {
                    loops.push(LoopScope { open: depth, trip, names: std::mem::take(&mut header) });
                    out.max_depth = out.max_depth.max(loops.len());
                    out.trip_weight = out.trip_weight.max(weight_of(&loops));
                }
                if let Some(name) = pending_fn.take() {
                    fns.push(FnScope { open: depth, name, names: Default::default() });
                }
            }
            Piece::Mark(b'}') => {
                if loops.last().is_some_and(|l| l.open == depth) {
                    if let Some(l) = loops.pop() {
                        loop_pressure = loop_pressure.max(l.names.len());
                    }
                }
                if fns.last().is_some_and(|f| f.open == depth) {
                    if let Some(f) = fns.pop() {
                        fn_pressure = fn_pressure.max(f.names.len());
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Piece::Mark(m @ (b'+' | b'-' | b'*' | b'/' | b'%')) => {
                let arrow = *m == b'-' && p.get(i + 1) == Some(&Piece::Mark(b'>'));
                if !arrow {
                    out.hot_arith += weight_of(&loops);
                }
            }
            _ => {}
        }
    }
    out.pressure = if out.loops > 0 { loop_pressure as f64 } else { fn_pressure as f64 * 0.5 };
    out
}

impl Profile {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"class\":\"{}\",\"loops\":{},\"max_depth\":{},\"trip_weight\":{},\"hot_arith\":{},\"hot_branch\":{},\"hot_call\":{},\"calls\":{},\"size_units\":{},\"pressure\":{},\"recursive\":{}}}",
            esc(&self.class), self.loops, self.max_depth, fmt_f64(self.trip_weight), fmt_f64(self.hot_arith), fmt_f64(self.hot_branch), fmt_f64(self.hot_call), self.calls, self.size_units, fmt_f64(self.pressure), self.recursive
        )
    }

    pub(crate) fn from_obj(o: &Vec<(String, JsonValue)>) -> Option<Profile> {
        let n = |k: &str| get_num(o, k).filter(|v| v.is_finite() && *v >= 0.0);
        Some(Profile {
            class: get_str(o, "class")?,
            loops: n("loops")? as usize,
            max_depth: n("max_depth")? as usize,
            trip_weight: n("trip_weight")?,
            hot_arith: n("hot_arith")?,
            hot_branch: n("hot_branch")?,
            hot_call: n("hot_call")?,
            calls: n("calls")? as usize,
            size_units: n("size_units")? as usize,
            pressure: n("pressure")?,
            recursive: get_bool(o, "recursive")?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Arm64M1,
    X86_64,
    Generic,
}

#[derive(Clone, Copy, Debug)]
pub struct TargetTraits {
    pub gprs: f64,
    pub vector_bits: f64,
    pub icache_units: f64,
    pub unroll_room: f64,
    pub native_bonus: f64,
}

impl Target {
    pub fn detect() -> Target {
        if cfg!(target_arch = "aarch64") {
            Target::Arm64M1
        } else if cfg!(target_arch = "x86_64") {
            Target::X86_64
        } else {
            Target::Generic
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Target::Arm64M1 => "arm64-m1",
            Target::X86_64 => "x86_64",
            Target::Generic => "generic",
        }
    }

    pub fn parse(s: &str) -> Option<Target> {
        match s {
            "arm64" | "aarch64" | "m1" | "arm64-m1" => Some(Target::Arm64M1),
            "x86_64" | "x86-64" | "amd64" => Some(Target::X86_64),
            "generic" => Some(Target::Generic),
            _ => None,
        }
    }

    pub fn traits(self) -> TargetTraits {
        match self {
            Target::Arm64M1 => TargetTraits { gprs: 28.0, vector_bits: 128.0, icache_units: 4000.0, unroll_room: 1.0, native_bonus: 0.05 },
            Target::X86_64 => TargetTraits { gprs: 14.0, vector_bits: 256.0, icache_units: 1500.0, unroll_room: 0.8, native_bonus: 0.04 },
            Target::Generic => TargetTraits { gprs: 14.0, vector_bits: 128.0, icache_units: 1500.0, unroll_room: 0.7, native_bonus: 0.0 },
        }
    }
}

pub const W_MIN: f64 = 0.25;
pub const W_MAX: f64 = 4.0;
pub const WEIGHT_NAMES: [&str; 6] = ["loops", "branches", "calls", "size", "spill", "tune"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CostWeights {
    pub loops: f64,
    pub branches: f64,
    pub calls: f64,
    pub size: f64,
    pub spill: f64,
    pub tune: f64,
}

impl Default for CostWeights {
    fn default() -> Self {
        CostWeights { loops: 1.0, branches: 1.0, calls: 1.0, size: 1.0, spill: 1.0, tune: 1.0 }
    }
}

impl CostWeights {
    pub fn to_array(&self) -> [f64; 6] {
        [self.loops, self.branches, self.calls, self.size, self.spill, self.tune]
    }

    pub fn from_array(a: [f64; 6]) -> CostWeights {
        CostWeights { loops: a[0], branches: a[1], calls: a[2], size: a[3], spill: a[4], tune: a[5] }
    }

    pub fn clamped(&self) -> CostWeights {
        let mut a = self.to_array();
        for v in a.iter_mut() {
            *v = if v.is_finite() { v.clamp(W_MIN, W_MAX) } else { 1.0 };
        }
        CostWeights::from_array(a)
    }

    pub fn to_json(&self) -> String {
        let a = self.to_array();
        let items: Vec<String> = WEIGHT_NAMES.iter().zip(a.iter()).map(|(k, v)| format!("\"{}\":{}", k, fmt_f64(*v))).collect();
        format!("{{{}}}", items.join(","))
    }

    pub(crate) fn from_obj(o: &Vec<(String, JsonValue)>) -> CostWeights {
        let mut a = [1.0; 6];
        for (i, k) in WEIGHT_NAMES.iter().enumerate() {
            a[i] = get_num(o, k).unwrap_or(1.0);
        }
        CostWeights::from_array(a).clamped()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArmTraits {
    pub loop_opt: f64,
    pub unroll_bonus: f64,
    pub unroll: f64,
    pub inline: f64,
    pub branch_opt: f64,
    pub growth: f64,
    pub native: bool,
}

pub fn arm_traits(arm: &OptArm) -> ArmTraits {
    let has = |f: &str| arm.flags.iter().any(|x| x == f);
    let (loop_opt, mut inline, branch_opt, mut growth) = if has("-Os") {
        (0.30, 0.15, 0.40, 0.70)
    } else if has("-O3") {
        (0.65, 0.70, 0.55, 1.25)
    } else if has("-O2") {
        (0.50, 0.45, 0.50, 1.00)
    } else {
        (0.45, 0.35, 0.45, 1.00)
    };
    let (mut unroll_bonus, mut unroll) = (0.0, 1.0);
    if has("-funroll-loops") {
        unroll_bonus = 0.07;
        unroll = 4.0;
        growth *= 1.3;
    }
    if has("-flto") {
        inline = (inline + 0.30f64).min(1.0);
        growth *= 1.1;
    }
    ArmTraits { loop_opt, unroll_bonus, unroll, inline, branch_opt, growth, native: has("-march=native") }
}

#[derive(Clone, Copy, Debug)]
pub struct CostBreakdown {
    pub loop_gain: f64,
    pub branch_gain: f64,
    pub call_gain: f64,
    pub size_penalty: f64,
    pub spill_penalty: f64,
    pub tune_gain: f64,
    pub total: f64,
}

fn share(x: f64, k: f64) -> f64 {
    let x = x.max(0.0);
    x / (x + k)
}

pub fn predict(profile: &Profile, target: Target, arm: &OptArm, w: &CostWeights, pgo: bool) -> CostBreakdown {
    let t = target.traits();
    let a = arm_traits(arm);
    let arith = share(profile.hot_arith, 48.0);
    let loop_share = if profile.loops > 0 { arith } else { 0.15 * arith };
    let depth_boost = 1.0 + 0.15 * (profile.max_depth.saturating_sub(1).min(3) as f64);
    let vector = if a.native { 1.0 + 0.15 * (t.vector_bits / 128.0 - 1.0) } else { 1.0 };
    let loop_gain = loop_share * (a.loop_opt + a.unroll_bonus * t.unroll_room) * depth_boost * vector;
    let lift = if pgo { 1.3 } else { 1.0 };
    let branch_gain = (share(profile.hot_branch, 24.0) * a.branch_opt * lift).min(1.0);
    let recursion = if profile.recursive { 0.6 } else { 1.0 };
    let call_gain = (share(profile.hot_call, 24.0) * a.inline * recursion * lift).min(1.0);
    let footprint = profile.size_units as f64 * a.growth * (1.0 + 0.5 * call_gain);
    let x = (footprint / t.icache_units).min(2.0);
    let size_penalty = (0.25 * x * x).min(0.6);
    let live = profile.pressure * (1.0 + 0.35 * (a.unroll - 1.0));
    let spill_penalty = 0.3 * (live / t.gprs - 0.75).clamp(0.0, 1.5) * (0.3 + 0.7 * loop_share);
    let tune_gain = if a.native { t.native_bonus * (0.5 + loop_share) } else { 0.0 };
    let gain = w.loops * loop_gain * 0.25 + w.branches * branch_gain * 0.10 + w.calls * call_gain * 0.12 + w.tune * tune_gain;
    let total = (1.0 - gain + w.size * size_penalty + w.spill * spill_penalty).clamp(0.05, 4.0);
    CostBreakdown { loop_gain, branch_gain, call_gain, size_penalty, spill_penalty, tune_gain, total }
}

pub fn baseline_arm() -> OptArm {
    OptArm::all().remove(0)
}

pub fn predict_relative(profile: &Profile, target: Target, arm: &OptArm, w: &CostWeights, pgo: bool) -> f64 {
    predict(profile, target, arm, w, pgo).total / predict(profile, target, &baseline_arm(), w, pgo).total
}

pub fn rank_arms(profile: &Profile, target: Target, w: &CostWeights, pgo: bool) -> Vec<(OptArm, CostBreakdown)> {
    let mut ranked: Vec<(OptArm, CostBreakdown)> = OptArm::all().into_iter().map(|a| {
        let b = predict(profile, target, &a, w, pgo);
        (a, b)
    }).collect();
    ranked.sort_by(|x, y| x.1.total.partial_cmp(&y.1.total).unwrap_or(std::cmp::Ordering::Equal));
    ranked
}

pub fn choose_arm(text: &str, state: &BrainState, w: &CostWeights, target: Target, pgo: bool) -> OptArm {
    let profile = profile_source(text);
    if let Some(name) = state.best_arm(&profile.class) {
        if let Some(arm) = OptArm::all().into_iter().find(|a| a.name == name) {
            return arm;
        }
    }
    rank_arms(&profile, target, w, pgo).remove(0).0
}

#[derive(Clone, Debug)]
pub struct Measure {
    pub arm: String,
    pub compile_ms: f64,
    pub run_ms: f64,
    pub size_bytes: u64,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn model_path(dir: &Path) -> PathBuf {
    dir.join(crate::learn::MODEL_FILE)
}

pub fn ledger_path(dir: &Path) -> PathBuf {
    dir.join(crate::learn::LEDGER_FILE)
}

pub fn learn_from_measurements(dir: &Path, profile: &Profile, target: Target, measures: &[Measure], params: &crate::learn::Params, stamp: u64) -> Result<crate::learn::StepReport, String> {
    let base = baseline_arm();
    let Some(base_ms) = measures.iter().find(|m| m.arm == base.name).map(|m| m.run_ms) else {
        return Err(format!("the baseline arm `{}` was not measured", base.name));
    };
    let mut ledger = crate::learn::Ledger::load(&ledger_path(dir));
    let mut model = crate::learn::ModelFile::load(&model_path(dir));
    let batch = ledger.next_batch();
    let usable = base_ms >= params.min_signal_ms && base_ms.is_finite();
    for m in measures {
        let rel = if usable && m.run_ms.is_finite() { m.run_ms / base_ms } else { 0.0 };
        ledger.outcomes.push(crate::learn::Outcome {
            batch,
            stamp,
            target: target.name().to_string(),
            arm: m.arm.clone(),
            compile_ms: m.compile_ms,
            run_ms: m.run_ms,
            rel_run: rel,
            size_bytes: m.size_bytes,
            usable,
            profile: profile.clone(),
        });
    }
    let report = if usable {
        let fresh: Vec<crate::learn::Batch> = ledger.batch_of(batch).into_iter().collect();
        let past = ledger.recent_batches(batch, params.history);
        crate::learn::step(&mut model, &fresh, &past, params)
    } else {
        crate::learn::StepReport::skipped(model.generation, "the baseline ran too fast to measure; use a longer program or --min-ms")
    };
    ledger.note(batch, stamp, &report, model.generation);
    ledger.trim();
    ledger.save(&ledger_path(dir)).map_err(|e| format!("cannot write the ledger: {e}"))?;
    model.save(&model_path(dir)).map_err(|e| format!("cannot write the model: {e}"))?;
    Ok(report)
}

fn median(v: &mut Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if v.is_empty() {
        return 0.0;
    }
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub fn learn_run(file_path: &str, runs: usize, min_ms: Option<f64>, cpu: Option<&str>) -> i32 {
    let target = match cpu {
        Some(c) => match Target::parse(c) {
            Some(t) => t,
            None => {
                eprintln!("unknown cpu `{c}`; use arm64, x86_64 or generic");
                return 1;
            }
        },
        None => Target::detect(),
    };
    let (name, text) = crate::load(file_path);
    let c = crate::compile(&name, text.clone(), false);
    if !c.ok() {
        crate::report(&c, Lang::En);
        return 1;
    }
    let info = c.info.as_ref().unwrap();
    let code = crate::cgen::generate(&c.units, info, &c.src, false, true, None, false);
    let profile = profile_source(&text);
    let parts = crate::c_parts(&c.units);
    let work = std::env::temp_dir().join(format!("pranish-learn-{}", std::process::id()));
    let _ = fs::create_dir_all(&work);
    let mut measures = Vec::new();
    for arm in OptArm::all() {
        let out = work.join(arm.name);
        let plain = OptArm { pgo: false, ..arm.clone() };
        let started = Instant::now();
        if let Err(e) = compile_arm(&code, &out, &plain, false, &parts) {
            eprintln!("{e}");
            let _ = fs::remove_dir_all(&work);
            return 1;
        }
        let compile_ms = started.elapsed().as_secs_f64() * 1000.0;
        let mut times = Vec::new();
        for _ in 0..runs.max(1) {
            let t0 = Instant::now();
            let status = Command::new(&out).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            if status.is_err() {
                eprintln!("cannot run {}", out.display());
                let _ = fs::remove_dir_all(&work);
                return 1;
            }
            times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let size_bytes = fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
        measures.push(Measure { arm: arm.name.to_string(), compile_ms, run_ms: median(&mut times), size_bytes });
    }
    let _ = fs::remove_dir_all(&work);
    let mut params = crate::learn::Params::default();
    if let Some(ms) = min_ms {
        params.min_signal_ms = ms;
    }
    let model = crate::learn::ModelFile::load(&model_path(&brain_dir()));
    let base_ms = measures.first().map(|m| m.run_ms).unwrap_or(1.0).max(1e-9);
    println!("target {}   class {}   loops {}   depth {}", target.name(), profile.class, profile.loops, profile.max_depth);
    println!("{:<16} {:>11} {:>9} {:>9} {:>9} {:>9}", "arm", "compile_ms", "run_ms", "observed", "model", "bytes");
    for m in &measures {
        let arm = OptArm::all().into_iter().find(|a| a.name == m.arm).unwrap_or_else(baseline_arm);
        let pred = predict_relative(&profile, target, &arm, &model.weights, false);
        println!("{:<16} {:>11.2} {:>9.3} {:>9.3} {:>9.3} {:>9}", m.arm, m.compile_ms, m.run_ms, m.run_ms / base_ms, pred, m.size_bytes);
    }
    match learn_from_measurements(&brain_dir(), &profile, target, &measures, &params, now_secs()) {
        Ok(report) => {
            println!("{}", report.describe());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

pub fn score_file(file_path: &str, cpu: Option<&str>) -> i32 {
    let target = match cpu {
        Some(c) => match Target::parse(c) {
            Some(t) => t,
            None => {
                eprintln!("unknown cpu `{c}`; use arm64, x86_64 or generic");
                return 1;
            }
        },
        None => Target::detect(),
    };
    let (_, text) = crate::load(file_path);
    let profile = profile_source(&text);
    let model = crate::learn::ModelFile::load(&model_path(&brain_dir()));
    println!("target {}   class {}   generation {}", target.name(), profile.class, model.generation);
    println!("loops {}  depth {}  trips {:.0}  hot arith {:.0}  hot branch {:.0}  hot call {:.0}  size {}  pressure {:.1}  recursive {}", profile.loops, profile.max_depth, profile.trip_weight, profile.hot_arith, profile.hot_branch, profile.hot_call, profile.size_units, profile.pressure, profile.recursive);
    println!("{:<16} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}", "arm", "loop", "branch", "call", "size", "spill", "tune", "cost");
    for (arm, b) in rank_arms(&profile, target, &model.weights, false) {
        println!("{:<16} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8.3}", arm.name, b.loop_gain, b.branch_gain, b.call_gain, b.size_penalty, b.spill_penalty, b.tune_gain, b.total);
    }
    0
}

pub fn model_status() -> i32 {
    let model = crate::learn::ModelFile::load(&model_path(&brain_dir()));
    println!("generation {}   snapshots kept {}", model.generation, model.history.len());
    for (k, v) in WEIGHT_NAMES.iter().zip(model.weights.to_array().iter()) {
        println!("  {:<9} {:.4}", k, v);
    }
    0
}

pub fn rollback_cmd() -> i32 {
    let path = model_path(&brain_dir());
    let mut model = crate::learn::ModelFile::load(&path);
    match model.rollback() {
        Some(gen) => match model.save(&path) {
            Ok(()) => {
                println!("rolled back to the weights of generation {gen}");
                0
            }
            Err(e) => {
                eprintln!("cannot write the model: {e}");
                1
            }
        },
        None => {
            println!("nothing to roll back to");
            0
        }
    }
}

pub fn ledger_cmd() -> i32 {
    let ledger = crate::learn::Ledger::load(&ledger_path(&brain_dir()));
    if ledger.outcomes.is_empty() && ledger.updates.is_empty() {
        println!("ledger: no outcomes yet");
        return 0;
    }
    println!("{:>5} {:<10} {:<16} {:>10} {:>9} {:>9} {:>7}", "batch", "target", "arm", "compile_ms", "run_ms", "observed", "usable");
    let from = ledger.outcomes.len().saturating_sub(20);
    for o in &ledger.outcomes[from..] {
        println!("{:>5} {:<10} {:<16} {:>10.2} {:>9.3} {:>9.3} {:>7}", o.batch, o.target, o.arm, o.compile_ms, o.run_ms, o.rel_run, o.usable);
    }
    for u in ledger.updates.iter().rev().take(5).rev() {
        println!("batch {} {} (generation {}, loss {:.5} -> {:.5}): {}", u.batch, if u.accepted { "accepted" } else { "kept" }, u.generation, u.loss_before, u.loss_after, u.reason);
    }
    0
}

pub fn forget_cmd() -> i32 {
    let dir = brain_dir();
    for p in [model_path(&dir), ledger_path(&dir)] {
        if p.exists() {
            if let Err(e) = fs::remove_file(&p) {
                eprintln!("cannot remove {}: {e}", p.display());
                return 1;
            }
        }
    }
    println!("model and ledger forgotten");
    0
}

pub fn learn_command(args: &[String], runs: usize, min_ms: Option<f64>, cpu: Option<String>) -> i32 {
    match args.get(1).map(|s| s.as_str()) {
        Some("learn") => match args.get(2) {
            Some(f) => learn_run(f, runs, min_ms, cpu.as_deref()),
            None => {
                eprintln!("usage: pranish brain learn <file.pn> [--runs N] [--min-ms X] [--cpu arm64|x86_64|generic]");
                1
            }
        },
        Some("score") => match args.get(2) {
            Some(f) => score_file(f, cpu.as_deref()),
            None => {
                eprintln!("usage: pranish brain score <file.pn> [--cpu arm64|x86_64|generic]");
                1
            }
        },
        Some("model") => model_status(),
        Some("rollback") => rollback_cmd(),
        Some("ledger") => ledger_cmd(),
        Some("forget") => forget_cmd(),
        _ => {
            eprintln!("usage: pranish brain tune <file.pn> [--runs N] | status | score <file.pn> | learn <file.pn> | model | ledger | rollback | forget");
            1
        }
    }
}

pub fn tune(file_path: &str, runs: usize) -> i32 {
    let (name, text) = crate::load(file_path);
    let c = crate::compile(&name, text.clone(), false);
    if !c.ok() {
        crate::report(&c, Lang::En);
        return 1;
    }
    let info = c.info.as_ref().unwrap();
    let code = crate::cgen::generate(&c.units, info, &c.src, false, true, None, false);
    let features = extract_features(&text);
    let class = features.workload_class.clone();
    let parts = crate::c_parts(&c.units);

    let mut results: Vec<(String, Vec<f64>)> = Vec::new();
    for arm in OptArm::all() {
        let dir = std::env::temp_dir().join(format!("pranish-brain-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let out = dir.join(arm.name);
        if let Err(e) = compile_arm(&code, &out, &arm, false, &parts) {
            eprintln!("{e}");
            return 1;
        }
        let mut times = Vec::new();
        for _ in 0..runs.max(1) {
            let start = Instant::now();
            let status = Command::new(&out).stdout(Stdio::null()).stderr(Stdio::null()).status();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            if status.is_err() {
                eprintln!("cannot run {}", out.display());
                return 1;
            }
            times.push(ms);
        }
        let mut state = BrainState::load(&brain_path());
        for ms in &times {
            state.record(&class, arm.name, *ms);
        }
        let _ = state.save(&brain_path());
        results.push((arm.name.to_string(), times));
    }

    let baseline_avg = results.first().map(|r| r.1.iter().sum::<f64>() / r.1.len().max(1) as f64).unwrap_or(1.0);
    println!("{:<18} {:>10} {:>12}", "arm", "avg_ms", "speedup");
    for (name, times) in &results {
        let avg = times.iter().sum::<f64>() / times.len().max(1) as f64;
        let speedup = if avg > 0.0 { baseline_avg / avg } else { 1.0 };
        println!("{:<18} {:>10.2} {:>11.2}x", name, avg, speedup);
    }
    let state = BrainState::load(&brain_path());
    let winner = state.best_arm(&class).unwrap_or_else(|| state.recommend_arm(&class));
    println!("selected winner: {}", winner);
    0
}

pub fn status() -> i32 {
    let state = BrainState::load(&brain_path());
    if state.entries.is_empty() {
        println!("brain: no data yet");
        return 0;
    }
    println!("{:<16} {:<18} {:>6} {:>10} {:>10}", "class", "arm", "pulls", "mean_ms", "best_ms");
    for e in &state.entries {
        println!("{:<16} {:<18} {:>6} {:>10.2} {:>10.2}", e.workload_class, e.arm, e.pulls, e.mean_ms, e.best_ms);
    }
    let mut classes: BTreeMap<String, String> = BTreeMap::new();
    for e in &state.entries {
        if !classes.contains_key(&e.workload_class) {
            let b = state.best_arm(&e.workload_class).unwrap_or_else(|| state.recommend_arm(&e.workload_class));
            classes.insert(e.workload_class.clone(), b);
        }
    }
    for (cls, arm) in &classes {
        println!("best {} -> {}", cls, arm);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_basic() {
        let src = "fn f() {\n  for i in 0..10 {\n    if i % 2 == 0 { x = x + i }\n  }\n}\n";
        let f = extract_features(src);
        assert!(f.functions >= 1);
        assert!(f.loops >= 1);
        assert!(f.branches >= 1);
        assert!(f.arithmetic >= 1);
    }

    #[test]
    fn classify_compute() {
        let src = "fn f() {\n  for i in 0..100 {\n    a = a + i * 2\n    b = b + i\n  }\n}\n";
        let f = extract_features(src);
        assert_eq!(f.workload_class, "compute_loop");
    }

    #[test]
    fn json_roundtrip() {
        let mut st = BrainState::default();
        st.record("general", "balanced_o2", 5.0);
        st.record("general", "balanced_o2", 7.0);
        st.record("general", "aggr_o3", 3.0);
        let path = std::env::temp_dir().join("brain_test.json");
        st.save(&path).unwrap();
        let loaded = BrainState::load(&path);
        assert_eq!(loaded.entries.len(), 2);
        let e = loaded.entries.iter().find(|x| x.arm == "balanced_o2").unwrap();
        assert_eq!(e.pulls, 2);
        assert!((e.mean_ms - 6.0).abs() < 1e-9);
        assert!((e.best_ms - 5.0).abs() < 1e-9);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn ucb_converges() {
        let mut st = BrainState::default();
        for _ in 0..20 {
            st.record("compute_loop", "balanced_o2", 10.0);
            st.record("compute_loop", "aggr_o3", 5.0);
            st.record("compute_loop", "o3_unroll", 8.0);
            st.record("compute_loop", "o3_lto_native", 6.0);
            st.record("compute_loop", "size_os", 12.0);
        }
        let pick = st.recommend_arm("compute_loop");
        assert_eq!(pick, "aggr_o3");
        let best = st.best_arm("compute_loop").unwrap();
        assert_eq!(best, "aggr_o3");
    }

    #[test]
    fn untried_first() {
        let st = BrainState::default();
        let pick = st.recommend_arm("general");
        assert_eq!(pick, "balanced_o2");
    }

    fn prof(loops: usize, depth: usize, arith: f64, branch: f64, call: f64, size: usize, pressure: f64, recursive: bool) -> Profile {
        Profile { class: "compute_loop".into(), loops, max_depth: depth, trip_weight: 1000.0, hot_arith: arith, hot_branch: branch, hot_call: call, calls: call as usize, size_units: size, pressure, recursive }
    }

    fn arm(name: &str) -> OptArm {
        OptArm::all().into_iter().find(|a| a.name == name).unwrap()
    }

    fn total(p: &Profile, t: Target, name: &str) -> f64 {
        predict(p, t, &arm(name), &CostWeights::default(), false).total
    }

    #[test]
    fn profile_weights_nested_loops_by_trip_count() {
        let src = "fn main() {\n  var s = 0\n  for i in 0..10 {\n    for j in 0..100 {\n      s = s + i * j\n    }\n  }\n}\n";
        let p = profile_source(src);
        assert_eq!(p.loops, 2);
        assert_eq!(p.max_depth, 2);
        assert!((p.trip_weight - 1000.0).abs() < 1e-9);
        assert!(p.hot_arith >= 2000.0, "{}", p.hot_arith);
    }

    #[test]
    fn profile_reads_literal_bounds() {
        let w = profile_source("fn main() {\n  var i = 0\n  while i < 500 {\n    i = i + 1\n  }\n}\n");
        assert!((w.trip_weight - 500.0).abs() < 1e-9);
        let f = profile_source("fn main() {\n  for i in 0..=9 {\n    print(i)\n  }\n}\n");
        assert!((f.trip_weight - 10.0).abs() < 1e-9);
        let unknown = profile_source("fn main() {\n  let n = 7\n  for i in 0..n {\n    print(i)\n  }\n}\n");
        assert!((unknown.trip_weight - 16.0).abs() < 1e-9);
    }

    #[test]
    fn hot_branches_and_calls_outweigh_cold_ones() {
        let cold = profile_source("fn f(x: i64) -> i64 {\n  return x\n}\nfn main() {\n  if 1 < 2 {\n    print(f(1))\n  }\n}\n");
        let hot = profile_source("fn f(x: i64) -> i64 {\n  return x\n}\nfn main() {\n  var i = 0\n  while i < 1000 {\n    if i < 2 {\n      print(f(i))\n    }\n    i = i + 1\n  }\n}\n");
        assert!(hot.hot_branch >= 1000.0 && cold.hot_branch < 5.0);
        assert!(hot.hot_call >= 1000.0 && cold.hot_call < 5.0);
        assert_eq!(hot.calls, cold.calls);
    }

    #[test]
    fn recursion_is_found_inside_the_function_only() {
        let rec = profile_source("fn fact(n: i64) -> i64 {\n  if n < 2 {\n    return 1\n  }\n  return n * fact(n - 1)\n}\nfn main() {\n  print(fact(5))\n}\n");
        let plain = profile_source("fn one() -> i64 {\n  return 1\n}\nfn main() {\n  print(one())\n}\n");
        assert!(rec.recursive);
        assert!(!plain.recursive);
    }

    #[test]
    fn profile_is_the_same_in_hindi_words() {
        let src = "fn main() {\n  var s = 0\n  for i in 0..50 {\n    if i % 2 == 0 {\n      s = s + i\n    }\n  }\n  print(s)\n}\n";
        let hindi = crate::words::translate(src, "hi");
        assert_ne!(hindi, src);
        assert_eq!(profile_source(&hindi), profile_source(src));
    }

    #[test]
    fn pressure_grows_with_live_names_in_the_loop() {
        let few = profile_source("fn main() {\n  var a = 0\n  for i in 0..10 {\n    a = a + i\n  }\n}\n");
        let many = profile_source("fn main() {\n  var a = 0\n  var b = 1\n  var c = 2\n  var d = 3\n  var e = 4\n  for i in 0..10 {\n    a = a + b * c - d + e + i\n  }\n}\n");
        assert!(many.pressure > few.pressure + 3.0, "{} {}", many.pressure, few.pressure);
    }

    #[test]
    fn profile_survives_odd_input() {
        for src in ["", "{", "}}}}", "fn", "for", "\"open string", "while < {", "fn f( {{ for 0.. {"] {
            let p = profile_source(src);
            assert!(p.hot_arith.is_finite() && p.trip_weight >= 1.0);
        }
    }

    #[test]
    fn hot_loops_favour_the_aggressive_arms() {
        let p = prof(2, 2, 5.0e6, 1.0e6, 1.0e6, 120, 4.0, false);
        let ranked = rank_arms(&p, Target::Arm64M1, &CostWeights::default(), false);
        assert_ne!(ranked[0].0.name, "size_os");
        assert!(total(&p, Target::Arm64M1, "aggr_o3") < total(&p, Target::Arm64M1, "balanced_o2"));
        assert!(total(&p, Target::Arm64M1, "balanced_o2") < total(&p, Target::Arm64M1, "size_os"));
        assert!(ranked.windows(2).all(|w| w[0].1.total <= w[1].1.total));
    }

    #[test]
    fn code_size_penalty_follows_the_instruction_cache() {
        let big = prof(1, 1, 400.0, 50.0, 200.0, 800, 4.0, false);
        let arm_pen = predict(&big, Target::Arm64M1, &arm("o3_unroll"), &CostWeights::default(), false).size_penalty;
        let x86_pen = predict(&big, Target::X86_64, &arm("o3_unroll"), &CostWeights::default(), false).size_penalty;
        assert!(x86_pen > arm_pen * 2.0, "{x86_pen} {arm_pen}");
        let small = predict(&big, Target::X86_64, &arm("size_os"), &CostWeights::default(), false).size_penalty;
        assert!(small < x86_pen);
    }

    #[test]
    fn register_pressure_hurts_unrolling_more_on_x86() {
        let p = prof(1, 1, 1.0e6, 10.0, 10.0, 100, 12.0, false);
        let arm64 = predict(&p, Target::Arm64M1, &arm("o3_unroll"), &CostWeights::default(), false).spill_penalty;
        let x86 = predict(&p, Target::X86_64, &arm("o3_unroll"), &CostWeights::default(), false).spill_penalty;
        let plain = predict(&p, Target::X86_64, &arm("aggr_o3"), &CostWeights::default(), false).spill_penalty;
        assert!(arm64 < x86 && plain < x86, "{arm64} {x86} {plain}");
        let calm = prof(1, 1, 1.0e6, 10.0, 10.0, 100, 3.0, false);
        assert_eq!(predict(&calm, Target::X86_64, &arm("o3_unroll"), &CostWeights::default(), false).spill_penalty, 0.0);
    }

    #[test]
    fn native_tuning_is_hardware_aware() {
        let p = prof(1, 1, 1.0e6, 10.0, 10.0, 100, 4.0, false);
        let w = CostWeights::default();
        let m1 = predict(&p, Target::Arm64M1, &arm("o3_lto_native"), &w, false);
        let generic = predict(&p, Target::Generic, &arm("o3_lto_native"), &w, false);
        let x86 = predict(&p, Target::X86_64, &arm("o3_lto_native"), &w, false);
        assert!(m1.tune_gain > 0.0 && generic.tune_gain == 0.0);
        assert!(x86.loop_gain > m1.loop_gain);
        assert_eq!(predict(&p, Target::Arm64M1, &arm("aggr_o3"), &w, false).tune_gain, 0.0);
    }

    #[test]
    fn profile_data_lifts_branch_and_call_gain_and_recursion_lowers_it() {
        let w = CostWeights::default();
        let p = prof(1, 1, 100.0, 500.0, 500.0, 100, 3.0, false);
        let plain = predict(&p, Target::Arm64M1, &arm("aggr_o3"), &w, false);
        let guided = predict(&p, Target::Arm64M1, &arm("aggr_o3"), &w, true);
        assert!(guided.branch_gain > plain.branch_gain && guided.call_gain > plain.call_gain && guided.total < plain.total);
        let rec = Profile { recursive: true, ..p.clone() };
        assert!(predict(&rec, Target::Arm64M1, &arm("aggr_o3"), &w, false).call_gain < plain.call_gain);
    }

    #[test]
    fn weights_scale_the_terms_and_totals_stay_bounded() {
        let p = prof(2, 2, 5.0e6, 1.0e6, 1.0e6, 120, 4.0, false);
        let lo = CostWeights { loops: 0.25, ..CostWeights::default() };
        let hi = CostWeights { loops: 4.0, ..CostWeights::default() };
        let a = arm("aggr_o3");
        assert!(predict(&p, Target::Arm64M1, &a, &hi, false).total < predict(&p, Target::Arm64M1, &a, &lo, false).total);
        let wild = CostWeights { loops: 1.0e9, branches: -5.0, calls: f64::NAN, size: 1.0e9, spill: 1.0e9, tune: 1.0e9 };
        for name in ["balanced_o2", "aggr_o3", "o3_unroll", "o3_lto_native", "size_os"] {
            let t = predict(&p, Target::X86_64, &arm(name), &wild.clamped(), false).total;
            assert!((0.05..=4.0).contains(&t), "{name} {t}");
        }
        assert!((predict_relative(&p, Target::Arm64M1, &baseline_arm(), &CostWeights::default(), false) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn weights_and_profiles_survive_json() {
        let w = CostWeights { loops: 0.5, branches: 1.25, calls: 2.0, size: 3.5, spill: 0.75, tune: 1.0 };
        let v = parse_json(&w.to_json()).unwrap();
        let back = CostWeights::from_obj(as_obj(&v).unwrap());
        for (x, y) in w.to_array().iter().zip(back.to_array().iter()) {
            assert!((x - y).abs() < 1e-6);
        }
        let out = CostWeights { loops: 99.0, branches: -1.0, ..w };
        assert_eq!(out.clamped().loops, W_MAX);
        assert_eq!(out.clamped().branches, W_MIN);
        let p = prof(3, 2, 123.5, 7.0, 9.0, 321, 6.5, true);
        let v = parse_json(&p.to_json()).unwrap();
        assert_eq!(Profile::from_obj(as_obj(&v).unwrap()).unwrap(), p);
    }

    #[test]
    fn targets_parse_and_describe_themselves() {
        assert_eq!(Target::parse("m1"), Some(Target::Arm64M1));
        assert_eq!(Target::parse("amd64"), Some(Target::X86_64));
        assert_eq!(Target::parse("generic"), Some(Target::Generic));
        assert_eq!(Target::parse("riscv"), None);
        assert_eq!(Target::parse(Target::X86_64.name()), Some(Target::X86_64));
        assert_eq!(Target::parse(Target::Arm64M1.name()), Some(Target::Arm64M1));
        let _ = Target::detect();
        assert!(Target::Arm64M1.traits().gprs > Target::X86_64.traits().gprs);
        assert!(Target::Arm64M1.traits().icache_units > Target::X86_64.traits().icache_units);
    }

    #[test]
    fn choose_arm_trusts_measurements_then_the_model() {
        let src = "fn main() {\n  var s = 0\n  for i in 0..100000 {\n    s = s + i * 3\n  }\n  print(s)\n}\n";
        let empty = BrainState::default();
        let w = CostWeights::default();
        let modelled = choose_arm(src, &empty, &w, Target::Arm64M1, false);
        let p = profile_source(src);
        assert_eq!(modelled.name, rank_arms(&p, Target::Arm64M1, &w, false)[0].0.name);
        let mut measured = BrainState::default();
        measured.record(&p.class, "size_os", 1.0);
        measured.record(&p.class, "aggr_o3", 9.0);
        assert_eq!(choose_arm(src, &measured, &w, Target::Arm64M1, false).name, "size_os");
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pranish-brain-unit-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn measures(base: f64, rest: f64) -> Vec<Measure> {
        OptArm::all().into_iter().map(|a| Measure { arm: a.name.to_string(), compile_ms: 10.0, run_ms: if a.name == "balanced_o2" { base } else { rest }, size_bytes: 1000 }).collect()
    }

    #[test]
    fn measured_runs_land_in_the_ledger_and_move_the_model() {
        let dir = scratch("land");
        let p = prof(2, 2, 5.0e6, 1.0e6, 1.0e6, 120, 4.0, false);
        let params = crate::learn::Params::default();
        let report = learn_from_measurements(&dir, &p, Target::Arm64M1, &measures(50.0, 55.0), &params, 100).unwrap();
        assert!(report.accepted, "{}", report.reason);
        let ledger = crate::learn::Ledger::load(&ledger_path(&dir));
        assert_eq!(ledger.outcomes.len(), 5);
        assert!(ledger.outcomes.iter().all(|o| o.batch == 1 && o.usable && o.stamp == 100));
        assert_eq!(ledger.updates.len(), 1);
        let model = crate::learn::ModelFile::load(&model_path(&dir));
        assert_eq!(model.generation, 1);
        assert_ne!(model.weights, CostWeights::default());
        let again = learn_from_measurements(&dir, &p, Target::Arm64M1, &measures(50.0, 55.0), &params, 101).unwrap();
        assert!(again.generation >= 1);
        let ledger = crate::learn::Ledger::load(&ledger_path(&dir));
        assert_eq!(ledger.outcomes.len(), 10);
        assert_eq!(ledger.next_batch(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn too_fast_runs_are_recorded_but_never_learned_from() {
        let dir = scratch("fast");
        let p = prof(1, 1, 100.0, 10.0, 10.0, 50, 3.0, false);
        let params = crate::learn::Params::default();
        let report = learn_from_measurements(&dir, &p, Target::Arm64M1, &measures(0.2, 0.1), &params, 5).unwrap();
        assert!(!report.accepted);
        let ledger = crate::learn::Ledger::load(&ledger_path(&dir));
        assert_eq!(ledger.outcomes.len(), 5);
        assert!(ledger.outcomes.iter().all(|o| !o.usable));
        let model = crate::learn::ModelFile::load(&model_path(&dir));
        assert_eq!(model, crate::learn::ModelFile::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn learning_needs_the_baseline_arm() {
        let dir = scratch("nobase");
        let p = prof(1, 1, 100.0, 10.0, 10.0, 50, 3.0, false);
        let only: Vec<Measure> = measures(10.0, 9.0).into_iter().filter(|m| m.arm != "balanced_o2").collect();
        assert!(learn_from_measurements(&dir, &p, Target::Generic, &only, &crate::learn::Params::default(), 1).is_err());
        assert!(!ledger_path(&dir).exists() && !model_path(&dir).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn brain_dir_follows_the_environment_default() {
        assert!(brain_path().ends_with("brain.json"));
        assert!(model_path(Path::new("x")).ends_with("brain_model.json"));
        assert!(ledger_path(Path::new("x")).ends_with("brain_ledger.json"));
    }
}
