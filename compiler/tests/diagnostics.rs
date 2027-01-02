use std::path::PathBuf;
use std::process::Command;

struct Run {
    ok: bool,
    text: String,
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pranish-diag-{}-{}", std::process::id(), tag));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(tag: &str, src: &str, extra: &[&str], lang: Option<&str>) -> Run {
    let dir = scratch(tag);
    let file = dir.join("t.pn");
    std::fs::write(&file, src).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_pranish"));
    c.env("PRANISH_NO_BROWSER", "1").env("CI", "1");
    c.arg("check").arg(&file).args(extra).env("PRANISH_HOME", dir.join("home"));
    match lang {
        Some(l) => c.env("PRANISH_LANG", l),
        None => c.env_remove("PRANISH_LANG"),
    };
    let o = c.output().unwrap();
    std::fs::remove_dir_all(&dir).ok();
    Run { ok: o.status.success(), text: String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }
}

fn check(tag: &str, src: &str) -> Run {
    run(tag, src, &[], None)
}

fn json(tag: &str, src: &str) -> String {
    run(tag, src, &["--json"], None).text
}

fn count(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

#[test]
fn a_clean_program_has_no_diagnostics() {
    let r = check("clean", "fn main() {\n    print(1)\n}\n");
    assert!(r.ok, "{}", r.text);
    assert!(r.text.contains("no mistakes found"), "{}", r.text);
    let j = json("clean_json", "fn main() {\n    print(1)\n}\n");
    assert!(j.contains("\"diagnostics\":[]"), "{j}");
}

#[test]
fn a_misspelled_builtin_type_suggests_the_closest_one() {
    let r = check("type_typo", "fn main() {\n    let x: Strng = \"a\"\n    print(x)\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0104"), "{}", r.text);
    assert!(r.text.contains("there is no type named `Strng`"), "{}", r.text);
    assert!(r.text.contains("did you mean `str`?"), "{}", r.text);
    assert!(r.text.contains(".pn:2:12"), "{}", r.text);
    assert!(r.text.contains("^^^^^"), "{}", r.text);
}

#[test]
fn a_type_typo_carries_a_machine_fix_with_the_exact_span() {
    let j = json("type_fix", "fn main() {\n    let x: Strng = \"a\"\n    print(x)\n}\n");
    assert!(j.contains("\"code\":\"E0104\""), "{j}");
    assert!(j.contains("\"line\":2,\"column\":12,\"end_line\":2,\"end_column\":17"), "{j}");
    assert!(j.contains("\"fix\":{\"line\":2,\"column\":12,\"end_line\":2,\"end_column\":17,\"text\":\"str\"}"), "{j}");
    assert!(j.contains("\"severity\":\"error\""), "{j}");
}

#[test]
fn foreign_container_names_point_to_the_pranish_spelling() {
    let cases = [
        ("Vec<i64>", "write a list type as `[T]`, like `[i64]`"),
        ("List<i64>", "write a list type as `[T]`, like `[i64]`"),
        ("Option<i64>", "write an optional type as `T?`, like `i64?`"),
        ("Nullable<i64>", "write an optional type as `T?`, like `i64?`"),
        ("HashMap<str, i64>", "write a map type as `Map<str, i64>`"),
        ("Dictionary<str, i64>", "write a map type as `Map<str, i64>`"),
    ];
    for (i, (ty, help)) in cases.iter().enumerate() {
        let r = check(&format!("foreign{i}"), &format!("fn main() {{\n    let x: {ty} = 1\n}}\n"));
        assert!(!r.ok, "{ty}: {}", r.text);
        assert!(r.text.contains("E0104"), "{ty}: {}", r.text);
        assert!(r.text.contains(help), "{ty}: {}", r.text);
    }
}

#[test]
fn a_far_off_type_name_gets_no_guess() {
    let r = check("far_type", "fn main() {\n    let x: Zzzzzzzzzz = 1\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0104"), "{}", r.text);
    assert!(!r.text.contains("did you mean"), "{}", r.text);
}

#[test]
fn a_misspelled_function_suggests_the_closest_name() {
    let r = check("fn_typo", "fn compute(a: i64) -> i64 {\n    return a\n}\nfn main() {\n    print(compote(1))\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0100"), "{}", r.text);
    assert!(r.text.contains("`compote` is not defined"), "{}", r.text);
    assert!(r.text.contains("did you mean `compute`?"), "{}", r.text);
    assert!(r.text.contains(".pn:5:11"), "{}", r.text);
}

#[test]
fn an_unrelated_name_is_not_guessed() {
    let r = check("fn_far", "fn compute(a: i64) -> i64 {\n    return a\n}\nfn main() {\n    print(qqqqqqqq(1))\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0100"), "{}", r.text);
    assert!(!r.text.contains("did you mean `compute`"), "{}", r.text);
}

#[test]
fn a_bang_macro_is_recovered_with_a_replacement_and_a_fix() {
    let r = check("macro_print", "fn main() {\n    println!(\"hi\")\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0002"), "{}", r.text);
    assert!(r.text.contains("Pranish has no macros: write `println(...)` without `!`"), "{}", r.text);
    assert!(r.text.contains("`print(...)` already ends the line"), "{}", r.text);
    assert!(r.text.contains(".pn:2:12"), "{}", r.text);
    let j = json("macro_json", "fn main() {\n    println!(\"hi\")\n}\n");
    assert!(j.contains("\"code\":\"E0002\""), "{j}");
    assert!(j.contains("\"fix\":{\"line\":2,\"column\":12,\"end_line\":2,\"end_column\":13,\"text\":\"\"}"), "{j}");
}

#[test]
fn each_known_macro_gets_its_own_hint_and_every_one_is_reported() {
    let src = "fn main() {\n    let a = vec![1, 2]\n    println!(\"x\")\n    let s = format!(\"y\")\n}\n";
    let r = check("macro_many", src);
    assert!(!r.ok, "{}", r.text);
    assert_eq!(count(&r.text, "error E0002"), 3, "{}", r.text);
    assert!(r.text.contains("this `[` starts here"), "{}", r.text);
    assert!(!r.text.contains("never closed"), "{}", r.text);
    assert!(r.text.contains("write a list directly: `[1, 2, 3]`"), "{}", r.text);
    assert!(r.text.contains("`print(...)` already ends the line"), "{}", r.text);
    assert!(r.text.contains("put the values inside the text"), "{}", r.text);
    assert!(r.text.contains(".pn:2:16"), "{}", r.text);
    assert!(r.text.contains(".pn:3:12"), "{}", r.text);
    assert!(r.text.contains(".pn:4:19"), "{}", r.text);
}

#[test]
fn an_unclosed_paren_points_at_the_opener_and_the_next_line() {
    let r = check("open_paren", "fn main() {\n    print(1\n    let y = 2\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0010"), "{}", r.text);
    assert!(r.text.contains("expected `)`, found"), "{}", r.text);
    assert!(r.text.contains("this `(` is never closed"), "{}", r.text);
    assert!(r.text.contains("add `)` after the last item, before this line"), "{}", r.text);
    assert!(r.text.contains(".pn:3:5"), "{}", r.text);
    assert!(r.text.contains("2 |     print(1"), "{}", r.text);
}

#[test]
fn an_unclosed_bracket_names_the_bracket() {
    let r = check("open_bracket", "fn main() {\n    let a = [1, 2\n    let y = 2\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("expected `]`, found"), "{}", r.text);
    assert!(r.text.contains("this `[` is never closed"), "{}", r.text);
    assert!(r.text.contains("add `]` after the last item, before this line"), "{}", r.text);
}

#[test]
fn a_missing_comma_between_arguments_offers_an_insertion_fix() {
    let src = "fn f(a: i64, b: i64) -> i64 {\n    return a\n}\nfn main() {\n    print(f(1 2))\n}\n";
    let r = check("comma", src);
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("separate items with `,`"), "{}", r.text);
    assert!(r.text.contains("this `(` starts here"), "{}", r.text);
    assert!(!r.text.contains("never closed"), "{}", r.text);
    let j = json("comma_json", src);
    assert!(j.contains("\"fix\":{\"line\":5,\"column\":14,\"end_line\":5,\"end_column\":14,\"text\":\",\"}"), "{j}");
}

#[test]
fn a_case_pattern_without_a_dot_is_explained_and_fixed() {
    let src = "enum Color { Red, Blue }\nfn main() {\n    let c = Color.Red\n    match c {\n        Red => print(1)\n        Blue => print(2)\n    }\n}\n";
    let r = check("pattern", src);
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("a case pattern starts with a dot"), "{}", r.text);
    assert!(r.text.contains("write `.Red` (or `Type.Red`)"), "{}", r.text);
    let j = json("pattern_json", src);
    assert!(j.contains("\"text\":\".\""), "{j}");
}

#[test]
fn a_misspelled_type_used_as_a_value_suggests_the_declared_type() {
    let src = "struct Point {\n    x: i64\n}\nfn main() {\n    let p = Pint\n    print(p)\n}\n";
    let r = check("tyval", src);
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0018"), "{}", r.text);
    assert!(r.text.contains("`Pint` is a type, not a value"), "{}", r.text);
    assert!(r.text.contains("no type `Pint` is declared; did you mean `Point`?"), "{}", r.text);
    let j = json("tyval_json", src);
    assert!(j.contains("\"text\":\"Point\""), "{j}");
}

#[test]
fn an_undeclared_capitalised_name_explains_the_naming_rule() {
    let r = check("tyval_far", "fn main() {\n    let p = Foo\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0018"), "{}", r.text);
    assert!(r.text.contains("no type `Foo` is declared here"), "{}", r.text);
    assert!(!r.text.contains("did you mean"), "{}", r.text);
}

#[test]
fn a_declared_type_used_as_a_value_still_gets_the_constructor_hint() {
    let r = check("tyval_known", "struct Point {\n    x: i64\n}\nfn main() {\n    let p = Point\n    print(p)\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0018"), "{}", r.text);
    assert!(r.text.contains("make a value with `Point { ... }`"), "{}", r.text);
}

#[test]
fn a_missing_static_function_lists_the_available_ones() {
    let src = "struct Cfg {\n    n: i64\n}\nimpl Cfg {\n    fn make() -> Cfg {\n        return Cfg { n: 1 }\n    }\n    fn size() -> i64 {\n        return 1\n    }\n}\nfn main() {\n    let c = Cfg.zzzzzzzz()\n}\n";
    let r = check("static_fn", src);
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0100"), "{}", r.text);
    assert!(r.text.contains("`Cfg` has no function `zzzzzzzz`"), "{}", r.text);
    assert!(r.text.contains("its functions are: make, size"), "{}", r.text);
}

#[test]
fn a_misspelled_static_function_prefers_a_close_guess() {
    let src = "struct Cfg {\n    n: i64\n}\nimpl Cfg {\n    fn make() -> Cfg {\n        return Cfg { n: 1 }\n    }\n}\nfn main() {\n    let c = Cfg.mak()\n}\n";
    let r = check("static_typo", src);
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("did you mean `make`?"), "{}", r.text);
    assert!(!r.text.contains("its functions are"), "{}", r.text);
}

#[test]
fn an_unterminated_string_is_reported_at_its_opening_quote() {
    let r = check("unterminated", "fn main() {\n    let s = \"abc\n    print(s)\n}\n");
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("E0003"), "{}", r.text);
    assert!(r.text.contains("this text has no closing quote"), "{}", r.text);
    assert!(r.text.contains(".pn:2:13"), "{}", r.text);
    assert!(r.text.contains("add `\"` at the end of the text"), "{}", r.text);
}

#[test]
fn hindi_output_carries_the_new_messages_and_hints() {
    let r = run("hindi", "fn main() {\n    let x: Strng = \"a\"\n}\n", &["--lang", "hi"], None);
    assert!(!r.ok, "{}", r.text);
    assert!(r.text.contains("`Strng` नाम का कोई टाइप नहीं है"), "{}", r.text);
    assert!(r.text.contains("क्या आप `str` लिखना चाहते थे?"), "{}", r.text);
    let m = run("hindi_macro", "fn main() {\n    println!(\"hi\")\n}\n", &[], Some("hi"));
    assert!(m.text.contains("Pranish में मैक्रो नहीं हैं: `!` के बिना `println(...)` लिखें"), "{}", m.text);
    let p = run("hindi_paren", "fn main() {\n    print(1\n    let y = 2\n}\n", &[], Some("hi"));
    assert!(p.text.contains("यह `(` बंद नहीं हुआ"), "{}", p.text);
}

#[test]
fn json_carries_both_languages_and_a_note_for_unclosed_delimiters() {
    let j = json("json_both", "fn main() {\n    print(1\n    let y = 2\n}\n");
    assert!(j.starts_with("{\"version\":1,\"diagnostics\":["), "{j}");
    assert!(j.contains("\"code\":\"E0010\""), "{j}");
    assert!(j.contains("\"en\":\"expected `)`, found"), "{j}");
    assert!(j.contains("\"hi\":\"यहाँ `)` चाहिए था"), "{j}");
    assert!(j.contains("this `(` is never closed"), "{j}");
    assert!(j.contains("\"line\":3,\"column\":5"), "{j}");
}

#[test]
fn closest_is_deterministic_across_runs() {
    let src = "fn main() {\n    let x: Strng = \"a\"\n    let y: Strng = \"b\"\n}\n";
    let first = check("det1", src).text;
    for i in 0..4 {
        let again = check(&format!("det_again{i}"), src).text;
        assert_eq!(count(&again, "did you mean `str`?"), 2, "{again}");
        assert_eq!(again.lines().next(), first.lines().next());
    }
}
