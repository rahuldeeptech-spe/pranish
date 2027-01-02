use crate::lexer::{lex, lex_as, Tok, KEYWORDS};

pub const LANGS: [&str; 3] = ["en", "hi", "sa"];
pub const ROMAN_MARK: &str = "bhasha roman";
pub const ROMAN: &[(&str, &str)] = &[
    ("lao", "import"),
    ("jaise", "as"),
    ("khula", "pub"),
    ("sthir", "const"),
    ("sankalankaal", "comptime"),
    ("prakar", "type"),
    ("dhancha", "struct"),
    ("vikalp", "enum"),
    ("anubandh", "interface"),
    ("laagu", "impl"),
    ("har", "for"),
    ("bahari", "extern"),
    ("falan", "fn"),
    ("jaanch", "test"),
    ("vifalta", "fails"),
    ("zarurat", "needs"),
    ("maan", "let"),
    ("char", "var"),
    ("pakdo", "catch"),
    ("warna", "else"),
    ("lautao", "return"),
    ("vifal", "fail"),
    ("ruko", "break"),
    ("aage", "continue"),
    ("agar", "if"),
    ("mein", "in"),
    ("jabtak", "while"),
    ("dayra", "scope"),
    ("akhada", "arena"),
    ("kachcha", "unsafe"),
    ("baadmein", "defer"),
    ("pakka", "assert"),
    ("shuru", "spawn"),
    ("milao", "match"),
    ("aur", "and"),
    ("ya", "or"),
    ("nahi", "not"),
    ("sahi", "true"),
    ("galat", "false"),
    ("khud", "self"),
    ("badal", "mut"),
    ("saumpo", "take"),
    ("likho", "print"),
    ("ghabrao", "panic"),
    ("naya", "new"),
    ("poorn8", "i8"),
    ("poorn16", "i16"),
    ("poorn32", "i32"),
    ("poornank", "i64"),
    ("dhan8", "u8"),
    ("dhan16", "u16"),
    ("dhan32", "u32"),
    ("dhan64", "u64"),
    ("suchkank", "usize"),
    ("dashamlav32", "f32"),
    ("dashamlav", "f64"),
    ("tark", "bool"),
    ("paath", "str"),
    ("kosh", "Map"),
    ("khudprakar", "Self"),
    ("kuchnahin", "None"),
    ("kuch", "Some"),
    ("kramyogya", "Ord"),
    ("kunjiyogya", "Key"),
];
pub const ROMAN_SYNONYMS: &[(&str, &str)] = &[
    ("varna", "else"),
    ("nahin", "not"),
    ("wapas", "return"),
    ("chhapo", "print"),
    ("batao", "print"),
    ("jarurat", "needs"),
];

pub const WORDS: &[[&str; 3]] = &[
    ["import", "लाओ", "आनय"],
    ["as", "जैसे", "इव"],
    ["pub", "खुला", "प्रकट"],
    ["const", "स्थिर", "नित्य"],
    ["comptime", "संकलनकाल", "सङ्कलनकाल"],
    ["type", "प्रकार", "प्रकारः"],
    ["struct", "ढाँचा", "रचना"],
    ["enum", "विकल्प", "विकल्प"],
    ["interface", "अनुबंध", "सन्धि"],
    ["impl", "लागू", "साधय"],
    ["for", "हर", "प्रति"],
    ["extern", "बाहरी", "बाह्य"],
    ["fn", "फलन", "विधि"],
    ["test", "जाँच", "परीक्षा"],
    ["fails", "विफलता", "स्खलति"],
    ["needs", "ज़रूरत", "अपेक्षा"],
    ["let", "मान", "अस्तु"],
    ["var", "चर", "चल"],
    ["catch", "पकड़ो", "गृहाण"],
    ["else", "वरना", "अन्यथा"],
    ["return", "लौटाओ", "प्रतिदेहि"],
    ["fail", "विफल", "स्खल"],
    ["break", "रुको", "विरम"],
    ["continue", "आगे", "अनुवर्त"],
    ["if", "अगर", "यदि"],
    ["in", "में", "अन्तः"],
    ["while", "जबतक", "यावत्"],
    ["scope", "दायरा", "क्षेत्र"],
    ["arena", "अखाड़ा", "रङ्ग"],
    ["unsafe", "कच्चा", "असुरक्षित"],
    ["defer", "बादमें", "पश्चात्"],
    ["assert", "पक्का", "प्रतिज्ञा"],
    ["spawn", "शुरू", "सृज"],
    ["match", "मिलाओ", "अन्वय"],
    ["and", "और", "तथा"],
    ["or", "या", "अथवा"],
    ["not", "नहीं", "नहि"],
    ["true", "सही", "सत्य"],
    ["false", "गलत", "असत्य"],
    ["self", "खुद", "स्व"],
    ["mut", "बदल", "विकार्य"],
    ["take", "सौंपो", "आदान"],
    ["print", "लिखो", "मुद्रय"],
    ["panic", "घबराओ", "त्रस्य"],
    ["new", "नया", "नव"],
    ["i8", "पूर्ण8", "अङ्क8"],
    ["i16", "पूर्ण16", "अङ्क16"],
    ["i32", "पूर्ण32", "अङ्क32"],
    ["i64", "पूर्णांक", "पूर्णाङ्क"],
    ["u8", "धन8", "धनाङ्क8"],
    ["u16", "धन16", "धनाङ्क16"],
    ["u32", "धन32", "धनाङ्क32"],
    ["u64", "धन64", "धनाङ्क64"],
    ["usize", "सूचकांक", "सूचकाङ्क"],
    ["f32", "दशमलव32", "दशांश32"],
    ["f64", "दशमलव", "दशांश"],
    ["bool", "तर्क", "तार्किक"],
    ["str", "पाठ", "वाक्य"],
    ["Map", "कोश", "कोश"],
    ["Self", "खुदप्रकार", "स्वप्रकार"],
    ["None", "कुछनहीं", "रिक्त"],
    ["Some", "कुछ", "किञ्चित्"],
    ["Ord", "क्रमयोग्य", "क्रमार्ह"],
    ["Key", "कुंजीयोग्य", "कुञ्चिकार्ह"],
];

pub const SYNONYMS: &[(&str, &str)] = &[
    ("आयात", "import"),
    ("बतौर", "as"),
    ("सार्वजनिक", "pub"),
    ("अचर", "const"),
    ("किस्म", "type"),
    ("संरचना", "struct"),
    ("समझौता", "interface"),
    ("कार्यान्वयन", "impl"),
    ("प्रत्येक", "for"),
    ("फ़ंक्शन", "fn"),
    ("परीक्षण", "test"),
    ("परख", "test"),
    ("असफलता", "fails"),
    ("आवश्यकता", "needs"),
    ("पकड़", "catch"),
    ("वापस", "return"),
    ("लौटा", "return"),
    ("चूक", "fail"),
    ("असफल", "fail"),
    ("बस", "break"),
    ("रोक", "break"),
    ("अगला", "continue"),
    ("जारी", "continue"),
    ("जो", "if"),
    ("भीतर", "in"),
    ("सुनिश्चित", "assert"),
    ("आरंभ", "spawn"),
    ("मिलान", "match"),
    ("एवं", "and"),
    ("सच", "true"),
    ("झूठ", "false"),
    ("स्वयं", "self"),
    ("छापो", "print"),
    ("बताओ", "print"),
    ("नवीन", "new"),
];

pub const KEEP_AS_NAME: &[&str] = &["जांच"];

pub fn starts(c: char) -> bool {
    matches!(c as u32, 0x0904..=0x0939 | 0x093D | 0x0950 | 0x0958..=0x0961 | 0x0972..=0x097F)
}

pub fn goes_on(c: char) -> bool {
    starts(c) || mark(c) || matches!(c as u32, 0x0903 | 0x0966..=0x096F | 0x200C | 0x200D) || c == '_' || c.is_ascii_digit()
}

pub fn mark(c: char) -> bool {
    matches!(c as u32, 0x0900..=0x0902 | 0x093A | 0x093C | 0x0941..=0x0948 | 0x094D | 0x0951..=0x0957 | 0x0962..=0x0963)
        || matches!(c as u32, 0x093B | 0x093E..=0x0940 | 0x0949..=0x094C | 0x094E..=0x094F)
}

pub fn digit(c: char) -> Option<char> {
    matches!(c as u32, 0x0966..=0x096F).then(|| char::from(b'0' + (c as u32 - 0x0966) as u8))
}

fn homorganic(nasal: char, next: char) -> bool {
    match nasal {
        'ङ' => matches!(next, 'क' | 'ख' | 'ग' | 'घ'),
        'ञ' => matches!(next, 'च' | 'छ' | 'ज' | 'झ'),
        'ण' => matches!(next, 'ट' | 'ठ' | 'ड' | 'ढ'),
        'न' => matches!(next, 'त' | 'थ' | 'द' | 'ध'),
        'म' => matches!(next, 'प' | 'फ' | 'ब' | 'भ'),
        _ => false,
    }
}

pub fn fold(word: &str) -> String {
    let p = plain(word);
    if KEEP_AS_NAME.contains(&p.as_str()) {
        return p;
    }
    let cs: Vec<char> = p.chars().filter(|c| !matches!(*c, '\u{200C}' | '\u{200D}' | '\u{93C}')).collect();
    let mut out = String::with_capacity(p.len());
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '\u{901}' {
            out.push('\u{902}');
        } else if cs.get(i + 1) == Some(&'\u{94D}') && cs.get(i + 2).is_some_and(|n| homorganic(c, *n)) {
            out.push('\u{902}');
            i += 1;
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

pub fn spellings(word: &str) -> Vec<String> {
    let w = plain(word);
    let mut out = vec![w.clone()];
    let mut add = |v: String| {
        if !out.contains(&v) {
            out.push(v);
        }
    };
    if w.contains('\u{901}') {
        add(w.replace('\u{901}', "\u{902}"));
    }
    if w.contains('\u{902}') {
        add(w.replace('\u{902}', "\u{901}"));
        let cs: Vec<char> = w.chars().collect();
        for (k, c) in cs.iter().enumerate() {
            if *c == '\u{902}' {
                if let Some(n) = cs.get(k + 1) {
                    for m in ['ङ', 'ञ', 'ण', 'न', 'म'] {
                        if homorganic(m, *n) {
                            let mut v = cs.clone();
                            v[k] = m;
                            v.insert(k + 1, '\u{94D}');
                            add(v.into_iter().collect());
                        }
                    }
                }
            }
        }
    }
    let cs: Vec<char> = w.chars().collect();
    for k in 0..cs.len() {
        if cs.get(k + 1) == Some(&'\u{94D}') && cs.get(k + 2).is_some_and(|n| homorganic(cs[k], *n)) {
            let mut v = cs.clone();
            v[k] = '\u{902}';
            v.remove(k + 1);
            add(v.into_iter().collect());
        }
    }
    if w.contains('\u{93C}') {
        add(w.replace('\u{93C}', ""));
    }
    out.retain(|v| !KEEP_AS_NAME.contains(&v.as_str()));
    out
}

pub fn native(word: &str) -> bool {
    word.chars().next().is_some_and(starts)
}

pub fn plain(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in word.chars() {
        match c as u32 {
            0x0958..=0x095F => {
                out.push(['क', 'ख', 'ग', 'ज', 'ड', 'ढ', 'फ', 'य'][(c as u32 - 0x0958) as usize]);
                out.push('\u{93C}');
            }
            _ => out.push(digit(c).unwrap_or(c)),
        }
    }
    out
}

pub fn spellings_of(en: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(r) = WORDS.iter().find(|r| r[0] == en) {
        for x in r {
            for v in spellings(x) {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
        }
    }
    for (w, e) in SYNONYMS {
        if *e == en {
            for v in spellings(w) {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
        }
    }
    out
}

fn row(word: &str) -> Option<&'static [&'static str; 3]> {
    let w = plain(word);
    if let Some(r) = WORDS.iter().find(|r| r.iter().any(|x| plain(x) == w)) {
        return Some(r);
    }
    if KEEP_AS_NAME.contains(&w.as_str()) {
        return None;
    }
    let f = fold(word);
    if let Some(r) = WORDS.iter().find(|r| r.iter().any(|x| fold(x) == f)) {
        return Some(r);
    }
    let en = SYNONYMS.iter().find(|(x, _)| plain(x) == w || fold(x) == f).map(|(_, e)| *e)?;
    WORDS.iter().find(|r| r[0] == en)
}

pub fn roman_mark(src: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    for line in src.split_inclusive('\n') {
        let text = line.split("//").next().unwrap_or("").trim();
        if !text.is_empty() {
            return text.split_whitespace().eq(ROMAN_MARK.split(' ')).then_some((at, at + line.trim_end_matches('\n').len()));
        }
        at += line.len();
    }
    None
}

pub fn roman_english(word: &str) -> Option<&'static str> {
    ROMAN.iter().chain(ROMAN_SYNONYMS).find(|(r, _)| *r == word).map(|(_, e)| *e)
}

pub fn english(word: &str) -> Option<&'static str> {
    row(word).map(|r| r[0])
}

pub fn is_import(word: &str) -> bool {
    english(word) == Some("import")
}

pub fn token(word: &str) -> Tok {
    let Some(r) = row(word) else { return Tok::Name(plain(word)) };
    let en = r[0];
    match KEYWORDS.iter().find(|k| **k == en) {
        Some(k) => Tok::Kw(k),
        None if en.starts_with(|c: char| c.is_ascii_uppercase()) => Tok::Type(en.into()),
        None => Tok::Name(en.into()),
    }
}

fn word(en: &str, lang: &str) -> Option<&'static str> {
    if lang == "roman" {
        return ROMAN.iter().find(|(_, e)| *e == en).map(|(r, _)| *r);
    }
    let to = LANGS.iter().position(|l| *l == lang).unwrap_or(0);
    WORDS.iter().find(|r| r[0] == en).map(|r| r[to])
}

fn rewrite(src: &str, lang: &str, roman: bool) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for t in lex_as(src, 0, &mut vec![], roman) {
        let (lo, hi) = (t.span.lo, t.span.hi);
        if lo < at || hi > src.len() {
            continue;
        }
        let new = match t.t {
            Tok::Name(_) | Tok::Type(_) | Tok::Kw(_) => {
                let found = roman.then(|| roman_english(&src[lo..hi])).flatten().or_else(|| row(&src[lo..hi]).map(|r| r[0]));
                found.and_then(|en| word(en, lang)).map(String::from)
            }
            Tok::Str(..) | Tok::MStr(..) if roman => Some(inside(&src[lo..hi], lang)),
            _ => None,
        };
        if let Some(new) = new {
            out += &src[at..lo];
            out += &new;
            at = hi;
        }
    }
    out + &src[at..]
}

fn inside(text: &str, lang: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(open) = rest.find("${") {
        let code = &rest[open + 2..];
        let mut depth = 1;
        let close = code.char_indices().find(|(_, c)| {
            depth += match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            depth == 0
        });
        let Some((end, _)) = close else { break };
        out += &rest[..open + 2];
        out += &rewrite(&code[..end], lang, true);
        rest = &code[end..];
    }
    out + rest
}

pub fn translate(src: &str, lang: &str) -> String {
    let mark = roman_mark(src);
    match (mark, lang) {
        (Some(_), "roman") => rewrite(src, lang, true),
        (Some((lo, hi)), _) => {
            let body = rewrite(src, lang, true);
            let rest = body[hi..].trim_start_matches(['\r', '\n']);
            format!("{}{rest}", &body[..lo])
        }
        (None, "roman") => format!("{ROMAN_MARK}\n\n{}", rewrite(src, lang, true)),
        (None, _) => rewrite(src, lang, false),
    }
}

pub fn taken_in_roman(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if roman_mark(src).is_some() {
        return out;
    }
    for t in lex(src, 0, &mut vec![]) {
        let (lo, hi) = (t.span.lo, t.span.hi);
        if hi > src.len() || !matches!(t.t, Tok::Name(_)) {
            continue;
        }
        let name = &src[lo..hi];
        if roman_english(name).is_some() && !out.iter().any(|n| n == name) {
            out.push(name.into());
        }
    }
    out
}

pub fn declare(src: &str, types: &mut std::collections::HashSet<String>, consts: &mut std::collections::HashSet<String>) {
    let toks = lex(src, 0, &mut vec![]);
    let (mut depth, mut inside, mut first) = (0, false, false);
    for (i, t) in toks.iter().enumerate() {
        let after = match i.checked_sub(1).map(|j| &toks[j].t) {
            Some(Tok::Kw(k)) => *k,
            _ => "",
        };
        match &t.t {
            Tok::Name(n) if native(n) => match after {
                "struct" | "enum" | "interface" => {
                    types.insert(n.clone());
                }
                "const" => {
                    consts.insert(n.clone());
                }
                _ => {
                    if inside && depth == 1 && first {
                        types.insert(n.clone());
                    }
                }
            },
            _ => {}
        }
        match &t.t {
            Tok::Kw("enum") => inside = true,
            Tok::P("{" | "(" | "[") if inside => depth += 1,
            Tok::P("}" | ")" | "]") if inside => {
                depth -= 1;
                inside = depth > 0;
            }
            _ => {}
        }
        first = matches!(t.t, Tok::P("{" | ",") | Tok::Nl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn owner_map() -> HashMap<String, &'static str> {
        let mut m: HashMap<String, &'static str> = HashMap::new();
        for r in WORDS {
            for x in r {
                for v in spellings(x) {
                    if let Some(prev) = m.insert(fold(&v), r[0]) {
                        assert_eq!(prev, r[0], "'{v}' is listed for both '{prev}' and '{}'", r[0]);
                    }
                }
            }
        }
        for (w, en) in SYNONYMS {
            assert!(WORDS.iter().any(|r| r[0] == *en), "synonym '{w}' names unknown keyword '{en}'");
            for v in spellings(w) {
                if let Some(prev) = m.insert(fold(&v), en) {
                    assert_eq!(prev, *en, "'{v}' is listed for both '{prev}' and '{en}'");
                }
            }
        }
        m
    }

    #[test]
    fn no_spelling_belongs_to_two_keywords() {
        let m = owner_map();
        assert!(m.len() > 150);
        for (w, en) in &m {
            if KEEP_AS_NAME.contains(&w.as_str()) {
                continue;
            }
            assert_eq!(english(w), Some(*en), "'{w}'");
        }
    }

    #[test]
    fn synonyms_and_spelling_variants_map_to_their_keyword() {
        let cases = [
            ("जो", "if"), ("अगर", "if"), ("यदि", "if"),
            ("छापो", "print"), ("बताओ", "print"), ("लिखो", "print"), ("मुद्रय", "print"),
            ("वापस", "return"), ("लौटा", "return"), ("लौटाओ", "return"), ("प्रतिदेहि", "return"),
            ("जबतक", "while"), ("यावत्", "while"),
            ("सच", "true"), ("सही", "true"), ("सत्य", "true"),
            ("झूठ", "false"), ("गलत", "false"), ("असत्य", "false"),
            ("बस", "break"), ("रोक", "break"), ("रुको", "break"), ("विरम", "break"),
            ("अगला", "continue"), ("जारी", "continue"), ("आगे", "continue"), ("अनुवर्त", "continue"),
            ("ढांचा", "struct"), ("ढाँचा", "struct"),
            ("जरूरत", "needs"), ("ज़रूरत", "needs"), ("\u{95B}रूरत", "needs"),
            ("पूर्णाङ्क", "i64"), ("पूर्णाँक", "i64"),
            ("फंक्शन", "fn"), ("आरम्भ", "spawn"), ("संधि", "interface"),
            ("पकडो", "catch"), ("अखाडा", "arena"),
        ];
        for (w, en) in cases {
            assert_eq!(english(w), Some(en), "'{w}'");
        }
        assert_eq!(english("जांच"), None);
        assert_eq!(english("नाम"), None);
        assert_eq!(english("दिखाओ"), None);
    }

    #[test]
    fn every_keyword_has_one_roman_word() {
        for r in WORDS {
            assert!(ROMAN.iter().any(|(_, e)| *e == r[0]), "{}", r[0]);
        }
        let mut seen = std::collections::HashSet::new();
        for (w, en) in ROMAN.iter().chain(ROMAN_SYNONYMS) {
            assert!(WORDS.iter().any(|r| r[0] == *en), "{w}");
            assert!(seen.insert(*w), "{w}");
            assert!(english(w).is_none(), "{w}");
        }
    }

    #[test]
    fn roman_words_come_back_unchanged() {
        let en = "fn main() {\n  var x = 1\n  if x > 0 and true { print(\"${x}\") }\n}\n";
        let roman = translate(en, "roman");
        assert!(roman.starts_with("bhasha roman\n\nfalan main()"), "{roman}");
        assert_eq!(translate(&roman, "en"), en);
    }

    #[test]
    fn kept_names_are_not_listed_as_spellings() {
        for r in WORDS {
            for v in spellings_of(r[0]) {
                assert!(!KEEP_AS_NAME.contains(&v.as_str()), "'{v}'");
            }
        }
    }
}
