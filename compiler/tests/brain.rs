use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAM: &str = "fn mix(a: i64, b: i64) -> i64 {\n  return (a * 31 + b) % 1000003\n}\n\nfn main() {\n  var acc = 1\n  var i = 0\n  while i < 3000 {\n    var j = 0\n    while j < 1000 {\n      if j % 3 == 0 {\n        acc = mix(acc, j + i)\n      } else {\n        acc = acc + j * 2\n      }\n      j = j + 1\n    }\n    i = i + 1\n  }\n  print(acc)\n}\n\ntest \"mix stays small\" {\n  assert mix(5, 7) == 162\n}\n";

struct Lab {
    root: PathBuf,
    brain: PathBuf,
}

impl Lab {
    fn new(name: &str) -> Lab {
        let root = std::env::temp_dir().join(format!("pranish-brain-it-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("hot.pn"), PROGRAM).unwrap();
        let brain = root.join("brain-home");
        Lab { root, brain }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pranish"))
            .args(args)
            .current_dir(&self.root)
            .env("PRANISH_BRAIN_DIR", &self.brain)
            .env("PRANISH_HOME", self.root.join("home"))
            .env_remove("PRANISH_LANG")
            .env_remove("PRANISH_CFLAGS")
            .output()
            .unwrap()
    }

    fn model(&self) -> PathBuf {
        self.brain.join("brain_model.json")
    }

    fn ledger(&self) -> PathBuf {
        self.brain.join("brain_ledger.json")
    }

    fn stray(&self) -> bool {
        self.root.join(".pranish").exists() || self.brain.exists()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)
}

fn count(path: &Path, needle: &str) -> usize {
    std::fs::read_to_string(path).unwrap().matches(needle).count()
}

#[test]
fn normal_commands_never_learn() {
    let lab = Lab::new("never");
    for args in [
        vec!["check", "hot.pn"],
        vec!["run", "hot.pn"],
        vec!["test", "hot.pn"],
        vec!["build", "hot.pn", "-o", "plain"],
        vec!["build", "--release", "hot.pn", "-o", "fast"],
        vec!["build", "hot.pn", "--brain", "-o", "brained"],
        vec!["build", "hot.pn", "--brain", "--pgo", "-o", "brained_pgo"],
        vec!["fmt", "--check", "hot.pn"],
        vec!["lint", "hot.pn"],
    ] {
        let o = lab.run(&args);
        assert!(o.status.success() || args[0] == "fmt" || args[0] == "lint", "{args:?}: {}", text(&o));
        assert!(!lab.stray(), "{args:?} wrote learning files");
    }
    assert!(lab.root.join("brained").exists());
    let ran = Command::new(lab.root.join("brained")).current_dir(&lab.root).output().unwrap();
    let plain = Command::new(lab.root.join("plain")).current_dir(&lab.root).output().unwrap();
    assert_eq!(ran.stdout, plain.stdout);
}

#[test]
fn a_brain_build_only_reads_what_was_learned() {
    let lab = Lab::new("reads");
    let o = lab.run(&["brain", "learn", "hot.pn", "--runs", "1", "--min-ms", "0"]);
    assert!(o.status.success(), "{}", text(&o));
    let model = std::fs::read(lab.model()).unwrap();
    let ledger = std::fs::read(lab.ledger()).unwrap();
    for args in [vec!["build", "hot.pn", "--brain", "-o", "a"], vec!["run", "hot.pn"], vec!["check", "hot.pn"]] {
        assert!(lab.run(&args).status.success());
    }
    assert_eq!(std::fs::read(lab.model()).unwrap(), model);
    assert_eq!(std::fs::read(lab.ledger()).unwrap(), ledger);
}

#[test]
fn the_learn_command_records_and_persists_when_asked() {
    let lab = Lab::new("asked");
    let first = lab.run(&["brain", "learn", "hot.pn", "--runs", "1", "--min-ms", "0"]);
    let out = text(&first);
    assert!(first.status.success(), "{out}");
    assert!(out.contains("balanced_o2") && out.contains("size_os"), "{out}");
    assert!(out.contains("model updated") || out.contains("model kept"), "{out}");
    assert_eq!(count(&lab.ledger(), "\"arm\""), 5);
    assert_eq!(count(&lab.ledger(), "\"usable\":true"), 5);
    let second = lab.run(&["brain", "learn", "hot.pn", "--runs", "1", "--min-ms", "0"]);
    assert!(second.status.success(), "{}", text(&second));
    assert_eq!(count(&lab.ledger(), "\"arm\""), 10);
    let ledger = lab.run(&["brain", "ledger"]);
    assert!(text(&ledger).contains("aggr_o3"), "{}", text(&ledger));
    let model = lab.run(&["brain", "model"]);
    let shown = text(&model);
    assert!(model.status.success() && shown.contains("generation") && shown.contains("loops"), "{shown}");
}

#[test]
fn too_fast_programs_are_recorded_but_do_not_change_the_model() {
    let lab = Lab::new("fast");
    std::fs::write(lab.root.join("tiny.pn"), "fn main() {\n  print(1)\n}\n").unwrap();
    let o = lab.run(&["brain", "learn", "tiny.pn", "--runs", "1", "--min-ms", "100000"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("model kept"), "{}", text(&o));
    assert_eq!(count(&lab.ledger(), "\"usable\":false"), 5);
    assert!(std::fs::read_to_string(lab.model()).unwrap().contains("\"generation\":0"));
}

#[test]
fn rollback_and_forget_are_explicit_too() {
    let lab = Lab::new("undo");
    let none = lab.run(&["brain", "rollback"]);
    assert!(none.status.success() && text(&none).contains("nothing to roll back"), "{}", text(&none));
    assert!(!lab.stray(), "rollback with nothing to undo must not create files");
    std::fs::create_dir_all(&lab.brain).unwrap();
    std::fs::write(lab.model(), "{\"generation\":2,\"weights\":{\"loops\":2.0,\"branches\":1.0,\"calls\":1.0,\"size\":1.0,\"spill\":1.0,\"tune\":1.0},\"history\":[{\"generation\":1,\"weights\":{\"loops\":1.5,\"branches\":1.0,\"calls\":1.0,\"size\":1.0,\"spill\":1.0,\"tune\":1.0}}]}").unwrap();
    let back = lab.run(&["brain", "rollback"]);
    assert!(back.status.success() && text(&back).contains("generation 1"), "{}", text(&back));
    let shown = text(&lab.run(&["brain", "model"]));
    assert!(shown.contains("generation 1") && shown.contains("1.5000"), "{shown}");
    let gone = lab.run(&["brain", "forget"]);
    assert!(gone.status.success());
    assert!(!lab.model().exists() && !lab.ledger().exists());
}

#[test]
fn score_is_read_only_and_follows_the_cpu() {
    let lab = Lab::new("score");
    let m1 = text(&lab.run(&["brain", "score", "hot.pn", "--cpu", "arm64"]));
    let x86 = text(&lab.run(&["brain", "score", "hot.pn", "--cpu", "x86_64"]));
    assert!(m1.contains("target arm64-m1") && x86.contains("target x86_64"), "{m1}{x86}");
    assert!(m1.contains("o3_unroll") && m1.contains("loops 2  depth 2"), "{m1}");
    assert_ne!(m1, x86);
    assert!(!lab.stray());
}

#[test]
fn bad_brain_commands_fail_cleanly() {
    let lab = Lab::new("bad");
    for args in [
        vec!["brain"],
        vec!["brain", "learn"],
        vec!["brain", "score"],
        vec!["brain", "learn", "hot.pn", "--cpu", "vax"],
        vec!["brain", "learn", "hot.pn", "--runs", "many"],
        vec!["brain", "dance"],
        vec!["brain", "learn", "missing.pn"],
    ] {
        let o = lab.run(&args);
        assert!(!o.status.success(), "{args:?}: {}", text(&o));
    }
    assert!(!lab.stray());
}

#[test]
fn tune_still_works_with_its_runs_option() {
    let lab = Lab::new("tune");
    let o = lab.run(&["brain", "tune", "hot.pn", "--runs", "1"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("selected winner"), "{}", text(&o));
    assert!(lab.brain.join("brain.json").exists());
    assert!(!lab.model().exists() && !lab.ledger().exists());
}
