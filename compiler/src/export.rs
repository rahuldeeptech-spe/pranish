use crate::check::{Errs, Info, Ty};
use crate::diag::Lang;
use crate::ast::Mode;
use std::fmt::Write;

pub struct Api {
    pub name: String,
    pub given: Vec<usize>,
    pub skipped: Vec<(String, &'static str, &'static str)>,
}

pub fn api(x: &Info, stem: &str) -> Api {
    let mut name: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let taken = matches!(name.as_str(), "pn" | "drop" | "show" | "clone" | "eq") || name.starts_with("pn_") || name.strip_prefix('f').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if taken || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name = format!("lib_{name}");
    }
    let (mut given, mut skipped) = (vec![], vec![]);
    for (k, s) in x.sigs.iter().enumerate() {
        if s.unit != 1 || !s.public || s.owner.is_some() || s.c || s.proto {
            continue;
        }
        let why = if !s.generics.is_empty() {
            Some(("it is generic", "यह generic है"))
        } else if s.errs != Errs::No {
            Some(("it can fail", "यह फ़ेल हो सकता है"))
        } else if s.params.iter().any(|p| p.0 == Mode::Mut || c_type(&p.2).is_none()) || (s.ret != Ty::Unit && c_type(&s.ret).is_none()) {
            Some(("only numbers, `bool` and `str` can cross", "सिर्फ़ संख्या, `bool` और `str` बाहर जा सकते हैं"))
        } else if matches!(s.name.as_str(), "free" | "error") {
            Some(("the library already has this name", "यह नाम library के पास पहले से है"))
        } else {
            None
        };
        match why {
            Some((en, hi)) => skipped.push((s.name.clone(), en, hi)),
            None => given.push(k),
        }
    }
    Api { name, given, skipped }
}

impl Api {
    pub fn left_out(&self, lang: Lang) -> Vec<String> {
        self.skipped.iter().map(|(n, en, hi)| if lang == Lang::Hi { format!("`{n}` बाहर नहीं गया: {hi}") } else { format!("`{n}` is not exported: {en}") }).collect()
    }

    fn params(&self, x: &Info, k: usize) -> String {
        let list: Vec<String> = x.sigs[k].params.iter().enumerate().map(|(i, p)| format!("{} a{i}", if p.2 == Ty::Str { "const char *" } else { c_type(&p.2).unwrap_or("int") })).collect();
        if list.is_empty() { "void".into() } else { list.join(", ") }
    }

    fn declaration(&self, x: &Info, k: usize) -> String {
        let s = &x.sigs[k];
        let ret = match s.ret {
            Ty::Unit => "void",
            Ty::Str => "char *",
            ref t => c_type(t).unwrap_or("int"),
        };
        format!("{ret} {}_{}({})", self.name, s.name, self.params(x, k))
    }

    pub fn header(&self, x: &Info) -> String {
        let n = &self.name;
        let guard = format!("{}_H", n.to_ascii_uppercase());
        let mut o = format!("#ifndef {guard}\n#define {guard}\n#include <stdbool.h>\n#include <stdint.h>\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\n");
        for &k in &self.given {
            let _ = writeln!(o, "{};", self.declaration(x, k));
        }
        let _ = write!(o, "const char *{n}_error(void);\nvoid {n}_free(char *text);\n#ifdef __cplusplus\n}}\n#endif\n#endif\n");
        o
    }

    pub fn wrappers(&self, x: &Info) -> String {
        let n = &self.name;
        let mut o = String::from("#ifdef _WIN32\n#define PN_API __declspec(dllexport)\n#else\n#define PN_API __attribute__((visibility(\"default\")))\n#endif\n");
        o += "#ifdef _WIN32\nstatic INIT_ONCE pn_once = INIT_ONCE_STATIC_INIT;\nstatic BOOL CALLBACK pn_net_start(PINIT_ONCE once, PVOID given, PVOID *kept) { WSADATA wsa; (void)once; (void)given; (void)kept; return WSAStartup(MAKEWORD(2, 2), &wsa) == 0; }\n#define pn_library_enter() InitOnceExecuteOnce(&pn_once, pn_net_start, NULL, NULL)\n#else\n#define pn_library_enter() ((void)0)\n#endif\n";
        o += "__attribute__((constructor)) static void pn_library_start(void) {\n  pn_seed();\n  pn_consts();\n}\n";
        let _ = writeln!(o, "PN_API const char *{n}_error(void) {{ return pn_test_msg[0] ? pn_test_msg : NULL; }}");
        let _ = writeln!(o, "PN_API void {n}_free(char *text) {{ free(text); }}");
        for &k in &self.given {
            let s = &x.sigs[k];
            let _ = writeln!(o, "PN_API {} {{", self.declaration(x, k));
            if s.ret != Ty::Unit {
                let _ = writeln!(o, "  {} volatile out = 0;", if s.ret == Ty::Str { "char *" } else { c_type(&s.ret).unwrap_or("int") });
            }
            o += "  pn_library_enter();\n  pn_test_msg[0] = 0;\n  pn_testing = true;\n  if (setjmp(pn_test_jump) == 0) {\n";
            let mut args = vec![];
            for (i, p) in s.params.iter().enumerate() {
                if p.2 == Ty::Str {
                    let _ = writeln!(o, "    if (!a{i} || !pn_valid((pn_str){{a{i}, (int64_t)strlen(a{i}), NULL}})) pn_panic(0, \"a text given to the library is not UTF-8\");");
                }
            }
            for (i, (_, _, t)) in s.params.iter().enumerate() {
                if *t == Ty::Str {
                    let _ = writeln!(o, "    pn_str t{i} = pn_outside(a{i}, (int64_t)strlen(a{i}));");
                    args.push(format!("t{i}"));
                } else {
                    args.push(format!("a{i}"));
                }
            }
            let call = format!("{}({})", crate::cgen::fn_symbol(s, k), args.join(", "));
            match s.ret {
                Ty::Unit => {
                    let _ = writeln!(o, "    {call};");
                }
                Ty::Str => {
                    let _ = writeln!(o, "    pn_str r = {call};\n    out = pn_cstr(r);\n    drop_str(&r);");
                }
                _ => {
                    let _ = writeln!(o, "    out = {call};");
                }
            }
            for (i, (mode, _, t)) in s.params.iter().enumerate() {
                if *t == Ty::Str && *mode == Mode::Read {
                    let _ = writeln!(o, "    drop_str(&t{i});");
                }
            }
            o += "    fflush(stdout);\n  }\n  pn_testing = false;\n";
            if s.ret != Ty::Unit {
                o += "  return out;\n";
            }
            o += "}\n";
        }
        o
    }
}

fn c_type(t: &Ty) -> Option<&'static str> {
    Some(match t {
        Ty::Int("i8") => "int8_t",
        Ty::Int("i16") => "int16_t",
        Ty::Int("i32") => "int32_t",
        Ty::Int("i64") => "int64_t",
        Ty::Int("u8") => "uint8_t",
        Ty::Int("u16") => "uint16_t",
        Ty::Int("u32") => "uint32_t",
        Ty::Int("u64" | "usize") => "uint64_t",
        Ty::F32 => "float",
        Ty::F64 => "double",
        Ty::Bool => "bool",
        Ty::Str => "str",
        _ => return None,
    })
}
