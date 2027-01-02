use crate::brain::{self, CostWeights, OptArm, Profile, Target};
use crate::diag::Lang;
use crate::explain;
use std::path::{Path, PathBuf};

const OFTEN: u32 = 3;

#[derive(Default)]
struct Book {
    on: bool,
    seen: Vec<(String, u32)>,
}

fn file() -> Option<PathBuf> {
    let home = std::env::var_os("PRANISH_HOME").map(PathBuf::from).or_else(|| {
        let user = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(PathBuf::from(user).join(".pranish"))
    })?;
    Some(home.join("learned"))
}

fn read() -> Book {
    let text = file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut book = Book { on: text.lines().next() == Some("on"), seen: vec![] };
    for line in text.lines().skip(1) {
        if let Some((code, count)) = line.split_once(' ') {
            if explain::explain(code, Lang::En).is_some() {
                book.seen.push((code.to_string(), count.parse().unwrap_or(0)));
            }
        }
    }
    book
}

fn write(book: &Book) -> std::io::Result<()> {
    let Some(path) = file() else { return Ok(()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = String::from(if book.on { "on\n" } else { "off\n" });
    for (code, count) in &book.seen {
        text += &format!("{code} {count}\n");
    }
    let next = path.with_extension(std::process::id().to_string());
    std::fs::write(&next, text)?;
    std::fs::rename(next, path)
}

pub fn note(codes: &[&str], lang: Lang) -> Option<String> {
    let mut book = read();
    if !book.on {
        return None;
    }
    let mut lesson = None;
    let mut done: Vec<&str> = vec![];
    for &code in codes {
        if done.contains(&code) {
            continue;
        }
        done.push(code);
        let at = book.seen.iter().position(|s| s.0 == code).unwrap_or_else(|| {
            book.seen.push((code.to_string(), 0));
            book.seen.len() - 1
        });
        let count = book.seen[at].1.saturating_add(1);
        book.seen[at].1 = count;
        if lesson.is_none() && count % OFTEN == 0 {
            let head = match lang {
                Lang::En => format!("You have met this {count} times."),
                Lang::Hi => format!("यह गलती {count} बार हो चुकी है।"),
            };
            lesson = explain::explain(code, lang).map(|more| format!("\n{head}\n{more}"));
        }
    }
    write(&book).ok()?;
    lesson
}

pub fn command(what: Option<&str>, lang: Lang) -> Result<String, String> {
    let hindi = lang == Lang::Hi;
    let cannot = |e: std::io::Error| if hindi { format!("याद रखने वाली फ़ाइल लिखी नहीं जा सकी: {e}") } else { format!("cannot write the learning file: {e}") };
    match what {
        Some("on" | "off") => {
            let mut book = read();
            book.on = what == Some("on");
            write(&book).map_err(cannot)?;
            Ok(match (book.on, hindi) {
                (true, false) => "Learning is on. Only message codes and counts are kept, on this computer.\n".into(),
                (true, true) => "सीखना चालू है। सिर्फ़ गलती के कोड और गिनती इसी कंप्यूटर पर रखी जाती है।\n".into(),
                (false, false) => "Learning is off.\n".into(),
                (false, true) => "सीखना बंद है।\n".into(),
            })
        }
        Some("forget") => {
            if let Some(path) = file() {
                if path.exists() {
                    std::fs::remove_file(path).map_err(cannot)?;
                }
            }
            Ok(if hindi { "सब भुला दिया।\n".into() } else { "All forgotten.\n".into() })
        }
        None => Ok(list(lang)),
        Some(other) => Err(if hindi { format!("`{other}` नहीं पता; `on`, `off` या `forget` लिखें") } else { format!("unknown word `{other}`; use `on`, `off` or `forget`") }),
    }
}

fn list(lang: Lang) -> String {
    let hindi = lang == Lang::Hi;
    let mut book = read();
    let mut out = String::new();
    book.seen.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if !book.seen.is_empty() {
        out += if hindi { "आपकी सबसे आम गलतियाँ:\n" } else { "Your most common mistakes:\n" };
        for (code, count) in book.seen.iter().take(5) {
            let about = explain::explain(code, lang).unwrap_or_default();
            out += &format!("  {count} × {}\n", about.lines().next().unwrap_or(code));
        }
    }
    if !book.on {
        out += if hindi { "सीखना बंद है। चालू करें: pranish learn on\n" } else { "Learning is off. Turn it on: pranish learn on\n" };
    } else if out.is_empty() {
        out += if hindi { "अभी कोई गलती दर्ज नहीं है।\n" } else { "No mistakes noted yet.\n" };
    }
    out
}

pub const MODEL_FILE: &str = "brain_model.json";
pub const LEDGER_FILE: &str = "brain_ledger.json";
const MAX_OUTCOMES: usize = 2000;
const MAX_UPDATES: usize = 200;
const MAX_SNAPSHOTS: usize = 8;
const BACKOFF: [f64; 4] = [1.0, 0.5, 0.25, 0.125];

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub max_step: f64,
    pub damping: f64,
    pub grad_scale: f64,
    pub tolerance: f64,
    pub history: usize,
    pub min_signal_ms: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params { max_step: 0.2, damping: 0.5, grad_scale: 0.01, tolerance: 0.02, history: 8, min_signal_ms: 1.0 }
    }
}

#[derive(Clone, Debug)]
pub struct Batch {
    pub profile: Profile,
    pub target: Target,
    pub arms: Vec<(String, f64)>,
}

fn arm_named(name: &str) -> Option<OptArm> {
    OptArm::all().into_iter().find(|a| a.name == name)
}

fn valid(obs: f64) -> bool {
    obs.is_finite() && obs > 0.0
}

pub fn loss(batches: &[Batch], w: &CostWeights) -> f64 {
    let base = brain::baseline_arm();
    let (mut sum, mut n) = (0.0, 0usize);
    for b in batches {
        let (mut s, mut k) = (0.0, 0usize);
        for (name, obs) in &b.arms {
            if name == base.name || !valid(*obs) {
                continue;
            }
            let Some(arm) = arm_named(name) else { continue };
            let d = brain::predict_relative(&b.profile, b.target, &arm, w, false).ln() - obs.clamp(0.05, 20.0).ln();
            s += d * d;
            k += 1;
        }
        if k > 0 {
            sum += s / k as f64;
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

pub fn regret(batches: &[Batch], w: &CostWeights) -> f64 {
    let (mut sum, mut n) = (0.0, 0usize);
    for b in batches {
        let mut pick: Option<(f64, f64)> = None;
        let mut best = f64::MAX;
        let mut seen = 0usize;
        for (name, obs) in &b.arms {
            let Some(arm) = arm_named(name) else { continue };
            if !valid(*obs) {
                continue;
            }
            seen += 1;
            best = best.min(*obs);
            let cost = brain::predict(&b.profile, b.target, &arm, w, false).total;
            if pick.map_or(true, |(c, _)| cost < c) {
                pick = Some((cost, *obs));
            }
        }
        if let (Some((_, got)), true) = (pick, seen >= 2) {
            sum += got - best;
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

fn gradient(batches: &[Batch], w: &CostWeights) -> [f64; 6] {
    let base = w.to_array();
    let eps = 1e-3;
    let mut g = [0.0; 6];
    for (i, slot) in g.iter_mut().enumerate() {
        let (mut hi, mut lo) = (base, base);
        hi[i] += eps;
        lo[i] -= eps;
        *slot = (loss(batches, &CostWeights::from_array(hi)) - loss(batches, &CostWeights::from_array(lo))) / (2.0 * eps);
    }
    g
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelFile {
    pub generation: u32,
    pub weights: CostWeights,
    pub history: Vec<(u32, CostWeights)>,
}

impl Default for ModelFile {
    fn default() -> Self {
        ModelFile { generation: 0, weights: CostWeights::default(), history: Vec::new() }
    }
}

impl ModelFile {
    pub fn load(path: &Path) -> ModelFile {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        Self::parse(&text).unwrap_or_default()
    }

    fn parse(text: &str) -> Option<ModelFile> {
        let v = brain::parse_json(text)?;
        let o = brain::as_obj(&v)?;
        let generation = brain::get_num(o, "generation").filter(|g| g.is_finite() && *g >= 0.0)? as u32;
        let weights = CostWeights::from_obj(brain::as_obj(brain::get(o, "weights")?)?);
        let mut history = Vec::new();
        if let Some(items) = brain::get(o, "history").and_then(brain::as_arr) {
            for item in items {
                let Some(h) = brain::as_obj(item) else { continue };
                let (Some(g), Some(w)) = (brain::get_num(h, "generation"), brain::get(h, "weights").and_then(brain::as_obj)) else { continue };
                if g.is_finite() && g >= 0.0 {
                    history.push((g as u32, CostWeights::from_obj(w)));
                }
            }
        }
        Some(ModelFile { generation, weights, history })
    }

    pub fn to_json(&self) -> String {
        let past: Vec<String> = self.history.iter().map(|(g, w)| format!("{{\"generation\":{},\"weights\":{}}}", g, w.to_json())).collect();
        format!("{{\n  \"version\":1,\n  \"generation\":{},\n  \"weights\":{},\n  \"history\":[{}]\n}}\n", self.generation, self.weights.to_json(), past.join(","))
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_atomic(path, &self.to_json())
    }

    pub fn rollback(&mut self) -> Option<u32> {
        let (gen, w) = self.history.pop()?;
        self.weights = w;
        self.generation = gen;
        Some(gen)
    }
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

#[derive(Clone, Debug)]
pub struct StepReport {
    pub accepted: bool,
    pub rolled_back: Option<u32>,
    pub reason: String,
    pub generation: u32,
    pub loss_before: f64,
    pub loss_after: f64,
    pub regret_before: f64,
    pub regret_after: f64,
}

impl StepReport {
    pub fn skipped(generation: u32, reason: &str) -> StepReport {
        StepReport { accepted: false, rolled_back: None, reason: reason.to_string(), generation, loss_before: 0.0, loss_after: 0.0, regret_before: 0.0, regret_after: 0.0 }
    }

    pub fn describe(&self) -> String {
        let mut out = String::new();
        if let Some(g) = self.rolled_back {
            out += &format!("the newest weights did worse than generation {g} on this run; rolled back to it\n");
        }
        if self.accepted {
            out += &format!("model updated to generation {} (loss {:.5} -> {:.5}, regret {:.4} -> {:.4})", self.generation, self.loss_before, self.loss_after, self.regret_before, self.regret_after);
        } else {
            out += &format!("model kept at generation {}: {}", self.generation, self.reason);
        }
        out
    }
}

pub fn step(model: &mut ModelFile, fresh: &[Batch], past: &[Batch], p: &Params) -> StepReport {
    let mut rolled_back = None;
    if let Some((gen, prev)) = model.history.last().copied() {
        let worse_loss = loss(fresh, &model.weights) > loss(fresh, &prev) * (1.0 + p.tolerance) + 1e-9;
        let worse_pick = regret(fresh, &model.weights) > regret(fresh, &prev) + 1e-9;
        if worse_loss && worse_pick {
            model.rollback();
            rolled_back = Some(gen);
        }
    }
    let now = model.weights;
    let report = |accepted: bool, reason: &str, lb: f64, la: f64, rb: f64, ra: f64, generation: u32| StepReport {
        accepted, rolled_back, reason: reason.to_string(), generation, loss_before: lb, loss_after: la, regret_before: rb, regret_after: ra,
    };
    if !fresh.iter().any(|b| b.arms.len() >= 2) {
        return report(false, "not enough measured arms to learn from", 0.0, 0.0, 0.0, 0.0, model.generation);
    }
    let everything: Vec<Batch> = fresh.iter().chain(past.iter()).cloned().collect();
    let loss_before = loss(fresh, &now);
    let past_before = loss(past, &now);
    let regret_before = regret(&everything, &now);
    let grad = gradient(fresh, &now);
    let damp = p.damping / (1.0 + model.generation as f64 / 16.0);
    let mut why = "weights already fit the data";
    for factor in BACKOFF {
        let mut a = now.to_array();
        let mut moved = 0.0f64;
        for (i, slot) in a.iter_mut().enumerate() {
            let delta = -p.max_step * (grad[i] / p.grad_scale).tanh() * damp * factor;
            let next = (*slot + delta).clamp(brain::W_MIN, brain::W_MAX);
            moved = moved.max((next - *slot).abs());
            *slot = next;
        }
        if moved < 1e-9 {
            break;
        }
        let cand = CostWeights::from_array(a);
        let loss_after = loss(fresh, &cand);
        if !(loss_after < loss_before) {
            why = "the step did not lower the loss on the new run";
            continue;
        }
        if loss(past, &cand) > past_before * (1.0 + p.tolerance) + 1e-9 {
            why = "the step would do worse on earlier runs";
            continue;
        }
        let regret_after = regret(&everything, &cand);
        if regret_after > regret_before + 1e-9 {
            why = "the step would pick a slower arm";
            continue;
        }
        model.history.push((model.generation, now));
        while model.history.len() > MAX_SNAPSHOTS {
            model.history.remove(0);
        }
        model.generation += 1;
        model.weights = cand;
        return report(true, "accepted", loss_before, loss_after, regret_before, regret_after, model.generation);
    }
    report(false, why, loss_before, loss_before, regret_before, regret_before, model.generation)
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub batch: u64,
    pub stamp: u64,
    pub target: String,
    pub arm: String,
    pub compile_ms: f64,
    pub run_ms: f64,
    pub rel_run: f64,
    pub size_bytes: u64,
    pub usable: bool,
    pub profile: Profile,
}

#[derive(Clone, Debug)]
pub struct UpdateNote {
    pub batch: u64,
    pub stamp: u64,
    pub accepted: bool,
    pub reason: String,
    pub generation: u32,
    pub loss_before: f64,
    pub loss_after: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Ledger {
    pub outcomes: Vec<Outcome>,
    pub updates: Vec<UpdateNote>,
}

impl Ledger {
    pub fn load(path: &Path) -> Ledger {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        Self::parse(&text).unwrap_or_default()
    }

    fn parse(text: &str) -> Option<Ledger> {
        let v = brain::parse_json(text)?;
        let o = brain::as_obj(&v)?;
        let mut ledger = Ledger::default();
        for item in brain::get(o, "outcomes").and_then(brain::as_arr)? {
            let Some(x) = brain::as_obj(item) else { continue };
            let n = |k: &str| brain::get_num(x, k).filter(|v| v.is_finite() && *v >= 0.0);
            let parsed = (|| {
                Some(Outcome {
                    batch: n("batch")? as u64,
                    stamp: n("stamp")? as u64,
                    target: brain::get_str(x, "target")?,
                    arm: brain::get_str(x, "arm")?,
                    compile_ms: n("compile_ms")?,
                    run_ms: n("run_ms")?,
                    rel_run: n("rel_run")?,
                    size_bytes: n("size_bytes")? as u64,
                    usable: brain::get_bool(x, "usable")?,
                    profile: Profile::from_obj(brain::as_obj(brain::get(x, "profile")?)?)?,
                })
            })();
            if let Some(out) = parsed {
                ledger.outcomes.push(out);
            }
        }
        if let Some(items) = brain::get(o, "updates").and_then(brain::as_arr) {
            for item in items {
                let Some(x) = brain::as_obj(item) else { continue };
                let n = |k: &str| brain::get_num(x, k).filter(|v| v.is_finite() && *v >= 0.0);
                let parsed = (|| {
                    Some(UpdateNote {
                        batch: n("batch")? as u64,
                        stamp: n("stamp")? as u64,
                        accepted: brain::get_bool(x, "accepted")?,
                        reason: brain::get_str(x, "reason")?,
                        generation: n("generation")? as u32,
                        loss_before: n("loss_before")?,
                        loss_after: n("loss_after")?,
                    })
                })();
                if let Some(u) = parsed {
                    ledger.updates.push(u);
                }
            }
        }
        Some(ledger)
    }

    pub fn to_json(&self) -> String {
        let outs: Vec<String> = self.outcomes.iter().map(|o| {
            format!(
                "\n    {{\"batch\":{},\"stamp\":{},\"target\":\"{}\",\"arm\":\"{}\",\"compile_ms\":{},\"run_ms\":{},\"rel_run\":{},\"size_bytes\":{},\"usable\":{},\"profile\":{}}}",
                o.batch, o.stamp, brain::esc(&o.target), brain::esc(&o.arm), brain::fmt_f64(o.compile_ms), brain::fmt_f64(o.run_ms), brain::fmt_f64(o.rel_run), o.size_bytes, o.usable, o.profile.to_json()
            )
        }).collect();
        let ups: Vec<String> = self.updates.iter().map(|u| {
            format!(
                "\n    {{\"batch\":{},\"stamp\":{},\"accepted\":{},\"reason\":\"{}\",\"generation\":{},\"loss_before\":{},\"loss_after\":{}}}",
                u.batch, u.stamp, u.accepted, brain::esc(&u.reason), u.generation, brain::fmt_f64(u.loss_before), brain::fmt_f64(u.loss_after)
            )
        }).collect();
        format!("{{\n  \"version\":1,\n  \"outcomes\":[{}\n  ],\n  \"updates\":[{}\n  ]\n}}\n", outs.join(","), ups.join(","))
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_atomic(path, &self.to_json())
    }

    pub fn next_batch(&self) -> u64 {
        self.outcomes.iter().map(|o| o.batch).chain(self.updates.iter().map(|u| u.batch)).max().map_or(1, |m| m + 1)
    }

    fn assemble(&self, id: u64) -> Option<Batch> {
        let rows: Vec<&Outcome> = self.outcomes.iter().filter(|o| o.batch == id && o.usable && valid(o.rel_run)).collect();
        let first = rows.first()?;
        Some(Batch { profile: first.profile.clone(), target: Target::parse(&first.target).unwrap_or(Target::Generic), arms: rows.iter().map(|o| (o.arm.clone(), o.rel_run)).collect() })
    }

    pub fn batch_of(&self, id: u64) -> Option<Batch> {
        self.assemble(id)
    }

    pub fn recent_batches(&self, exclude: u64, n: usize) -> Vec<Batch> {
        let mut ids: Vec<u64> = self.outcomes.iter().filter(|o| o.usable && o.batch != exclude).map(|o| o.batch).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.iter().rev().take(n).filter_map(|id| self.assemble(*id)).collect()
    }

    pub fn note(&mut self, batch: u64, stamp: u64, report: &StepReport, generation: u32) {
        self.updates.push(UpdateNote { batch, stamp, accepted: report.accepted, reason: report.reason.clone(), generation, loss_before: report.loss_before, loss_after: report.loss_after });
    }

    pub fn trim(&mut self) {
        while self.outcomes.len() > MAX_OUTCOMES {
            let oldest = self.outcomes[0].batch;
            self.outcomes.retain(|o| o.batch != oldest);
        }
        if self.updates.len() > MAX_UPDATES {
            let extra = self.updates.len() - MAX_UPDATES;
            self.updates.drain(..extra);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prof(arith: f64, branch: f64, call: f64, size: usize, pressure: f64, recursive: bool) -> Profile {
        Profile { class: "compute_loop".into(), loops: 1, max_depth: 2, trip_weight: 1000.0, hot_arith: arith, hot_branch: branch, hot_call: call, calls: 4, size_units: size, pressure, recursive }
    }

    fn profiles() -> Vec<Profile> {
        vec![
            prof(5.0e6, 1.0e3, 1.0e3, 120, 4.0, false),
            prof(100.0, 5.0e5, 10.0, 200, 6.0, false),
            prof(300.0, 100.0, 4.0e5, 300, 5.0, true),
            prof(2.0e5, 50.0, 50.0, 3000, 30.0, false),
            prof(1.0e6, 2.0e3, 3.0e3, 1500, 14.0, false),
        ]
    }

    fn truth() -> CostWeights {
        CostWeights { loops: 0.5, branches: 1.6, calls: 0.7, size: 1.5, spill: 1.8, tune: 1.4 }
    }

    fn synth(w: &CostWeights, targets: &[Target]) -> Vec<Batch> {
        let mut out = Vec::new();
        for p in profiles() {
            for t in targets {
                let arms = OptArm::all().into_iter().map(|a| (a.name.to_string(), brain::predict_relative(&p, *t, &a, w, false))).collect();
                out.push(Batch { profile: p.clone(), target: *t, arms });
            }
        }
        out
    }

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pranish-learn-unit-{name}-{}", std::process::id()))
    }

    #[test]
    fn loss_is_zero_on_the_truth_and_positive_elsewhere() {
        let data = synth(&truth(), &[Target::Arm64M1, Target::X86_64]);
        assert!(loss(&data, &truth()) < 1e-18);
        assert!(loss(&data, &CostWeights::default()) > 1e-4);
        assert_eq!(loss(&[], &truth()), 0.0);
        assert_eq!(regret(&[], &truth()), 0.0);
        assert!(regret(&data, &truth()) < 1e-12);
    }

    #[test]
    fn one_update_is_bounded_and_damped() {
        let p = Params::default();
        let mut skewed = synth(&truth(), &[Target::Arm64M1]);
        for b in skewed.iter_mut() {
            for (name, v) in b.arms.iter_mut() {
                if name != "balanced_o2" {
                    *v *= 3.0;
                }
            }
        }
        let mut model = ModelFile::default();
        let before = model.weights;
        let r = step(&mut model, &skewed, &[], &p);
        let bound = p.max_step * p.damping + 1e-12;
        for (a, b) in before.to_array().iter().zip(model.weights.to_array().iter()) {
            assert!((a - b).abs() <= bound, "{a} {b}");
            assert!((brain::W_MIN..=brain::W_MAX).contains(b));
        }
        if r.accepted {
            assert_eq!(model.generation, 1);
            assert_eq!(model.history.len(), 1);
            assert!(r.loss_after < r.loss_before);
        } else {
            assert_eq!(model.weights, before);
        }
    }

    #[test]
    fn repeated_updates_converge_toward_the_truth_without_regret() {
        let data = synth(&truth(), &[Target::Arm64M1, Target::X86_64]);
        let p = Params::default();
        let mut model = ModelFile::default();
        let start = loss(&data, &model.weights);
        let mut last = start;
        let mut accepted = 0;
        for _ in 0..400 {
            let r = step(&mut model, &data, &[], &p);
            let now = loss(&data, &model.weights);
            assert!(now <= last + 1e-12, "loss rose {last} -> {now}");
            if r.accepted {
                accepted += 1;
                assert!(r.regret_after <= r.regret_before + 1e-9);
            }
            last = now;
        }
        assert!(accepted >= 5, "only {accepted} accepted");
        assert!(last < start * 0.5, "{start} -> {last}");
        assert!(model.history.len() <= MAX_SNAPSHOTS);
        assert!(model.weights.to_array().iter().all(|w| (brain::W_MIN..=brain::W_MAX).contains(w)));
    }

    #[test]
    fn updates_need_at_least_two_measured_arms() {
        let mut model = ModelFile::default();
        let lone = vec![Batch { profile: profiles().remove(0), target: Target::Arm64M1, arms: vec![("balanced_o2".into(), 1.0)] }];
        let r = step(&mut model, &lone, &[], &Params::default());
        assert!(!r.accepted);
        assert_eq!(model, ModelFile::default());
        let r = step(&mut model, &[], &[], &Params::default());
        assert!(!r.accepted);
    }

    #[test]
    fn a_perfect_model_does_not_move() {
        let data = synth(&CostWeights::default(), &[Target::Arm64M1]);
        let mut model = ModelFile::default();
        let r = step(&mut model, &data, &[], &Params::default());
        assert!(!r.accepted);
        assert_eq!(model.generation, 0);
        assert!(model.history.is_empty());
    }

    #[test]
    fn a_step_that_hurts_earlier_runs_is_refused() {
        let earlier = synth(&CostWeights::default(), &[Target::Arm64M1, Target::X86_64]);
        let fresh = synth(&truth(), &[Target::Arm64M1]);
        let mut model = ModelFile::default();
        let r = step(&mut model, &fresh, &earlier, &Params::default());
        assert!(!r.accepted, "{}", r.reason);
        assert!(r.reason.contains("earlier"), "{}", r.reason);
        assert_eq!(model.weights, CostWeights::default());
        assert_eq!(model.generation, 0);
    }

    #[test]
    fn a_step_that_picks_a_slower_arm_is_refused() {
        let data = synth(&truth(), &[Target::Arm64M1, Target::X86_64]);
        let mut model = ModelFile::default();
        let p = Params { tolerance: 1.0e9, ..Params::default() };
        let strict_before = regret(&data, &model.weights);
        let mut worst = strict_before;
        for _ in 0..200 {
            let r = step(&mut model, &data, &[], &p);
            let now = regret(&data, &model.weights);
            assert!(now <= worst + 1e-9, "regret rose {worst} -> {now} ({})", r.reason);
            worst = worst.min(now);
        }
    }

    #[test]
    fn regret_counts_the_extra_time_of_the_pick() {
        let p = profiles().remove(0);
        let w = CostWeights::default();
        let ranked = brain::rank_arms(&p, Target::Arm64M1, &w, false);
        let picked = ranked[0].0.name;
        let arms: Vec<(String, f64)> = OptArm::all().into_iter().map(|a| (a.name.to_string(), if a.name == picked { 1.4 } else { 1.0 })).collect();
        let b = Batch { profile: p, target: Target::Arm64M1, arms };
        assert!((regret(&[b], &w) - 0.4).abs() < 1e-9);
    }

    #[test]
    fn a_model_that_got_worse_is_rolled_back_automatically() {
        let good = truth();
        let bad = CostWeights { loops: 3.5, branches: 0.3, calls: 3.0, size: 0.3, spill: 0.3, tune: 3.0 };
        let data = synth(&good, &[Target::Arm64M1, Target::X86_64]);
        assert!(regret(&data, &bad) > regret(&data, &good) || loss(&data, &bad) > loss(&data, &good));
        let mut model = ModelFile { generation: 4, weights: bad, history: vec![(3, good)] };
        let r = step(&mut model, &data, &[], &Params::default());
        assert_eq!(r.rolled_back, Some(3));
        assert_eq!(model.generation, 3);
        assert_eq!(model.weights, good);
        assert!(model.history.is_empty());
        assert!(r.describe().contains("rolled back"));
    }

    #[test]
    fn a_model_that_is_still_fine_is_not_rolled_back() {
        let data = synth(&truth(), &[Target::Arm64M1]);
        let mut model = ModelFile { generation: 2, weights: truth(), history: vec![(1, CostWeights::default())] };
        let r = step(&mut model, &data, &[], &Params::default());
        assert_eq!(r.rolled_back, None);
        assert_eq!(model.weights, truth());
        assert_eq!(model.generation, 2);
    }

    #[test]
    fn explicit_rollback_walks_back_one_snapshot_at_a_time() {
        let a = CostWeights { loops: 2.0, ..CostWeights::default() };
        let b = CostWeights { loops: 3.0, ..CostWeights::default() };
        let mut model = ModelFile { generation: 3, weights: CostWeights { loops: 4.0, ..CostWeights::default() }, history: vec![(1, a), (2, b)] };
        assert_eq!(model.rollback(), Some(2));
        assert_eq!(model.weights, b);
        assert_eq!(model.rollback(), Some(1));
        assert_eq!(model.weights, a);
        assert_eq!(model.generation, 1);
        assert_eq!(model.rollback(), None);
        assert_eq!(model.weights, a);
    }

    #[test]
    fn snapshots_are_capped() {
        let data = synth(&truth(), &[Target::Arm64M1, Target::X86_64]);
        let mut model = ModelFile::default();
        for g in 0..20u32 {
            model.history.push((g, CostWeights::default()));
        }
        model.generation = 20;
        let r = step(&mut model, &data, &[], &Params::default());
        if r.accepted {
            assert!(model.history.len() <= MAX_SNAPSHOTS);
        }
    }

    #[test]
    fn the_model_file_survives_a_round_trip() {
        let dir = tmp("model");
        let path = dir.join(MODEL_FILE);
        let m = ModelFile { generation: 7, weights: truth(), history: vec![(5, CostWeights::default()), (6, CostWeights { size: 2.5, ..CostWeights::default() })] };
        m.save(&path).unwrap();
        let back = ModelFile::load(&path);
        assert_eq!(back.generation, 7);
        assert_eq!(back.history.len(), 2);
        assert_eq!(back.history[1].0, 6);
        for (x, y) in m.weights.to_array().iter().zip(back.weights.to_array().iter()) {
            assert!((x - y).abs() < 1e-6);
        }
        assert!(!dir.join(format!("brain_model.{}.tmp", std::process::id())).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_or_hostile_model_files_fall_back_safely() {
        let dir = tmp("hostile");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(MODEL_FILE);
        assert_eq!(ModelFile::load(&path), ModelFile::default());
        for junk in ["", "not json", "{", "[]", "{\"generation\":1}", "{\"generation\":-3,\"weights\":{}}"] {
            std::fs::write(&path, junk).unwrap();
            assert_eq!(ModelFile::load(&path), ModelFile::default(), "{junk}");
        }
        std::fs::write(&path, "{\"generation\":2,\"weights\":{\"loops\":1000,\"branches\":-9,\"calls\":0,\"size\":1.5},\"history\":[{\"generation\":1},7]}").unwrap();
        let m = ModelFile::load(&path);
        assert_eq!(m.generation, 2);
        assert_eq!(m.weights.loops, brain::W_MAX);
        assert_eq!(m.weights.branches, brain::W_MIN);
        assert_eq!(m.weights.calls, brain::W_MIN);
        assert_eq!(m.weights.spill, 1.0);
        assert!(m.history.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn outcome(batch: u64, arm: &str, rel: f64, usable: bool) -> Outcome {
        Outcome { batch, stamp: 9, target: "arm64-m1".into(), arm: arm.into(), compile_ms: 12.5, run_ms: 3.25, rel_run: rel, size_bytes: 4096, usable, profile: profiles().remove(0) }
    }

    #[test]
    fn the_ledger_survives_a_round_trip() {
        let dir = tmp("ledger");
        let path = dir.join(LEDGER_FILE);
        let mut l = Ledger::default();
        l.outcomes.push(outcome(1, "balanced_o2", 1.0, true));
        l.outcomes.push(outcome(1, "aggr_o3", 0.9, true));
        l.note(1, 9, &StepReport::skipped(0, "because"), 0);
        l.save(&path).unwrap();
        let back = Ledger::load(&path);
        assert_eq!(back.outcomes.len(), 2);
        assert_eq!(back.outcomes[1].arm, "aggr_o3");
        assert!((back.outcomes[1].rel_run - 0.9).abs() < 1e-6);
        assert_eq!(back.outcomes[0].profile, profiles().remove(0));
        assert_eq!(back.updates.len(), 1);
        assert_eq!(back.updates[0].reason, "because");
        assert!(!back.updates[0].accepted);
        assert_eq!(back.next_batch(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_ledger_skips_bad_entries_and_bad_files() {
        let dir = tmp("badledger");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(LEDGER_FILE);
        assert_eq!(Ledger::load(&path).outcomes.len(), 0);
        std::fs::write(&path, "garbage").unwrap();
        assert_eq!(Ledger::load(&path).outcomes.len(), 0);
        std::fs::write(&path, "{\"outcomes\":[{\"batch\":1},3,\"x\"],\"updates\":[{}]}").unwrap();
        let l = Ledger::load(&path);
        assert!(l.outcomes.is_empty() && l.updates.is_empty());
        assert_eq!(l.next_batch(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn batches_use_only_usable_outcomes_and_skip_the_excluded_one() {
        let mut l = Ledger::default();
        for b in 1..=4u64 {
            l.outcomes.push(outcome(b, "balanced_o2", 1.0, b != 2));
            l.outcomes.push(outcome(b, "aggr_o3", 0.8, b != 2));
        }
        assert!(l.batch_of(2).is_none());
        assert_eq!(l.batch_of(3).unwrap().arms.len(), 2);
        let recent = l.recent_batches(4, 8);
        assert_eq!(recent.len(), 2);
        assert_eq!(l.recent_batches(4, 1).len(), 1);
        assert_eq!(l.next_batch(), 5);
    }

    #[test]
    fn the_ledger_is_trimmed_by_whole_batches() {
        let mut l = Ledger::default();
        for b in 1..=(MAX_OUTCOMES as u64 / 4 + 20) {
            for arm in ["a", "b", "c", "d"] {
                l.outcomes.push(outcome(b, arm, 1.0, true));
            }
        }
        for i in 0..(MAX_UPDATES + 10) {
            l.note(i as u64, 0, &StepReport::skipped(0, "x"), 0);
        }
        l.trim();
        assert!(l.outcomes.len() <= MAX_OUTCOMES);
        assert_eq!(l.outcomes.len() % 4, 0);
        assert!(l.outcomes.iter().all(|o| o.batch > 20));
        assert_eq!(l.updates.len(), MAX_UPDATES);
    }
}
