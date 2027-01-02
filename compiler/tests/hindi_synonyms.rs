use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn pranish(args: &[&str]) -> (bool, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_pranish")).args(args).current_dir(root()).output().unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string())
}

fn example(name: &str) -> String {
    format!("examples/synonyms/{name}.pn")
}

#[test]
fn every_synonym_style_prints_the_same_output() {
    let (ok, want, err) = pranish(&["run", &example("english")]);
    assert!(ok, "{err}");
    assert!(want.contains("FizzBuzz 15"), "{want}");
    for name in ["spoken", "shuddh", "mixed"] {
        let (ok, got, err) = pranish(&["run", &example(name)]);
        assert!(ok, "{name}: {err}");
        assert_eq!(got, want, "{name}");
    }
    let (ok, got, err) = pranish(&["run", &example("spellings")]);
    assert!(ok && got == "42\n", "{got} {err}");
}

#[test]
fn synonyms_translate_to_the_same_english_program() {
    let (_, want, _) = pranish(&["translate", "--to", "en", &example("english")]);
    for name in ["spoken", "shuddh", "mixed"] {
        let (ok, got, err) = pranish(&["translate", "--to", "en", &example(name)]);
        assert!(ok, "{name}: {err}");
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn fmt_to_a_language_normalizes_synonyms() {
    let dir = std::env::temp_dir().join(format!("pranish-synonyms-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("spoken.pn");
    std::fs::copy(root().join(example("spoken")), &file).unwrap();
    let f = file.to_str().unwrap().to_string();
    let (ok, _, err) = pranish(&["fmt", "--to", "hi", &f]);
    assert!(ok, "{err}");
    let text = std::fs::read_to_string(&file).unwrap();
    for w in ["जो", "वापस", "लौटा", "सच", "झूठ", "बस", "अगला", "छापो", "बताओ", "प्रत्येक", "फ़ंक्शन"] {
        assert!(!text.split(|c: char| !(c.is_alphanumeric() || ('\u{900}'..='\u{97f}').contains(&c))).any(|t| t == w), "{w} still in:\n{text}");
    }
    assert!(text.contains("अगर") && text.contains("लौटाओ") && text.contains("लिखो"), "{text}");
    let (ok, got, err) = pranish(&["run", &f]);
    let (_, want, _) = pranish(&["run", &example("english")]);
    assert!(ok && got == want, "{err}");
    let (ok, _, _) = pranish(&["fmt", "--check", "--to", "hi", &f]);
    assert!(ok);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn words_all_lists_synonyms_and_plain_words_keeps_three_columns() {
    let (ok, all, _) = pranish(&["words", "--all"]);
    assert!(ok);
    let if_line = all.lines().find(|l| l.starts_with("if ")).unwrap();
    assert!(if_line.split_whitespace().any(|w| w == "जो"), "{if_line}");
    let (_, plain, _) = pranish(&["words"]);
    assert!(plain.lines().all(|l| l.split_whitespace().count() == 3), "{plain}");
    assert!(!all.contains("जांच "), "{all}");
}

#[test]
fn kept_spelling_stays_a_name_and_dikhao_stays_a_name() {
    let dir = std::env::temp_dir().join(format!("pranish-kept-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("kept.pn");
    std::fs::write(&file, "fn जांच(x: i64) -> i64 {\n  return x\n}\n\nfn दिखाओ(x: i64) -> i64 {\n  return x + 1\n}\n\nfn main() {\n  print(जांच(1), दिखाओ(1))\n}\n").unwrap();
    let (ok, got, err) = pranish(&["run", file.to_str().unwrap()]);
    assert!(ok && got == "1 2\n", "{got} {err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn second_roman_spellings_work() {
    let dir = std::env::temp_dir().join(format!("pranish-roman-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("r.pn");
    std::fs::write(&file, "bhasha roman\n\nfalan bada(n: poornank) -> tark {\n  agar n > 10 { wapas sahi } varna { wapas galat }\n}\n\nfalan main() {\n  agar nahin bada(3) { chhapo(\"chhota\") }\n  batao(\"${varna_jaanch()}\")\n}\n\nfalan varna_jaanch() -> poornank {\n  wapas 7\n}\n").unwrap();
    let (ok, got, err) = pranish(&["run", file.to_str().unwrap()]);
    assert!(ok && got == "chhota\n7\n", "{got} {err}");
    let _ = std::fs::remove_dir_all(&dir);
}
