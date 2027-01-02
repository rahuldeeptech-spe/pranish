"""Check .pn files against the Pranish grammar.

Usage: python spec/check.py            check every .pn file of the project and tests/invalid/
       python spec/check.py file.pn    check your own files
"""

import re, sys, unicodedata
from pathlib import Path
from lark import Lark
from lark.exceptions import UnexpectedInput

g = (Path(__file__).parent / "pranish.lark").read_text()
MULTI = re.compile(r'(?:sql|html|b)?"""\r?\n(?:(?![ \t]*""")(?:[^\n\\]|\\.)*\r?\n)*[ \t]*"""')
TOK = re.compile(
    r'(?P<c>//[^\n]*)|(?P<n>\n)|(?P<w>[ \t\r]+)|(?P<o>\?\?|->|=>|\.\.|[-+*]%|[-+]\||==|!=|<=|>=|<<|>>|[-+*/]=|[A-Za-z_0-9\u0900-\u097F]+|.)'
)
QUOTE = re.compile(r'(?:sql|html|b)?"')
ALIAS_ROW = re.compile(r'Synonym \{ word: "([^"]+)", en: "([^"]+)" \}')
WORD_ROW = re.compile(r'WordRow \{ en: "([^"]+)", hi: "([^"]+)", sa: "([^"]+)" \}')


NASALS = (
    ("\u0919", "\u0915\u0916\u0917\u0918"),
    ("\u091e", "\u091a\u091b\u091c\u091d"),
    ("\u0923", "\u091f\u0920\u0921\u0922"),
    ("\u0928", "\u0924\u0925\u0926\u0927"),
    ("\u092e", "\u092a\u092b\u092c\u092d"),
)


def fold(word):
    plain = unicodedata.normalize("NFD", word)
    plain = plain.replace("\u200c", "").replace("\u200d", "").replace("\u093c", "").replace("\u0901", "\u0902")
    for nasal, after in NASALS:
        plain = re.sub(f"{nasal}\u094d(?=[{after}])", "\u0902", plain)
    return plain


def english_words():
    table = (Path(__file__).parent.parent / "selfhost/words.pn").read_text(encoding="utf-8")
    known = {}
    for word, en in ALIAS_ROW.findall(table):
        known[fold(word)] = en
    for en, hi, sa in WORD_ROW.findall(table):
        known[fold(hi)] = en
        known[fold(sa)] = en
    return known


def roman_words():
    text = (Path(__file__).parent.parent / "compiler/src/words.rs").read_text(encoding="utf-8")
    known = {}
    for name in ("ROMAN", "ROMAN_SYNONYMS"):
        block = re.search(name + r": &\[\(&str, &str\)\] = &\[(.*?)\];", text, re.S).group(1)
        known.update(re.findall(r'\("(\w+)", "(\w+)"\)', block))
    return known


ROMAN = roman_words()
ROMAN_MARK = re.compile(r"\A(?:[ \t]*(?://[^\n]*)?\n)*[ \t]*bhasha[ \t]+roman[ \t]*(?://[^\n]*)?(?=\n|\Z)")
ENGLISH = english_words()
DEVANAGARI = re.compile(r"[\u0900-\u097F]")
DIGITS = str.maketrans("\u0966\u0967\u0968\u0969\u096a\u096b\u096c\u096d\u096e\u096f", "0123456789")


def latin(tokens):
    forms = {}
    before = None
    earlier = None
    generic = False
    enum_open = None
    depth = 0
    starts_item = False
    for kind, text in tokens:
        if kind in ("c", "w"):
            continue
        if kind == "n":
            starts_item = True
            continue
        if text == "<" and earlier in ("fn", "struct", "enum", "interface"):
            generic = True
        elif text == ">":
            generic = False
        if DEVANAGARI.match(text):
            if before in ("struct", "enum", "interface") or (generic and before in ("<", ",")):
                forms[text] = "type"
            elif before == "const":
                forms[text] = "const"
            elif enum_open == depth and starts_item:
                forms[text] = "type"
        if before == "enum":
            enum_open = depth + 1
        depth += {"{": 1, "(": 1, "}": -1, ")": -1}.get(text, 0)
        if enum_open is not None and text == "}" and depth < enum_open:
            enum_open = None
        starts_item = text in ("{", ",")
        earlier, before = before, text
    numbered = {}
    for kind, text in tokens:
        if kind == "o" and DEVANAGARI.match(text):
            if text.translate(DIGITS).isdigit():
                yield kind, text.translate(DIGITS)
                continue
            number = numbered.setdefault(text, len(numbered))
            yield kind, {"type": f"Dvx{number}", "const": f"DV{number}"}.get(forms.get(text), f"dv{number}")
        else:
            yield kind, text


def string_end(src, at):
    at += 1
    while at < len(src) and src[at] not in '"\n':
        if src[at] == "\\":
            at += 2
        elif src.startswith("${", at):
            at = braces_end(src, at + 2)
        else:
            at += 1
    return at + 1 if at < len(src) and src[at] == '"' else -1


def braces_end(src, at):
    depth = 1
    while at < len(src) and depth:
        if src[at] == '"':
            closed = string_end(src, at)
            if closed < 0:
                return len(src)
            at = closed
            continue
        depth += {"{": 1, "}": -1}.get(src[at], 0)
        at += 1
    return at


def pieces(src):
    mark = ROMAN_MARK.match(src)
    known = ROMAN if mark else {}
    if mark:
        src = src[mark.end():]
    at = 0
    while at < len(src):
        multi = MULTI.match(src, at)
        if multi:
            yield "s", multi.group()
            at = multi.end()
            continue
        quote = QUOTE.match(src, at)
        closed = string_end(src, quote.end() - 1) if quote else -1
        if closed >= 0:
            yield "s", '"s"'
            at = closed
            continue
        found = TOK.match(src, at)
        text = found.group()
        if found.lastgroup == "o":
            if DEVANAGARI.match(text):
                text = ENGLISH.get(fold(text), text)
            text = known.get(text, text)
        yield found.lastgroup, text
        at = found.end()


CONT = {
    "{",
    "(",
    "[",
    ",",
    "=",
    "=>",
    "->",
    "??",
    "..",
    "+",
    "-",
    "*",
    "/",
    "%",
    "&",
    "|",
    "^",
    "<<",
    "==",
    "!=",
    "<=",
    ">=",
    "<",
    "and",
    "or",
    "not",
    "+%",
    "-%",
    "*%",
    "+|",
    "-|",
    "+=",
    "-=",
    "*=",
    "/=",
    ".",
    ":",
}


def newlines(src):
    out = []
    st = []
    last = None
    pend = False
    for k, t in latin(list(pieces(src))):
        if k in ("c",):
            continue
        if k == "w":
            out.append(" ")
            continue
        if k == "n":
            out.append(" ")
            if last is not None and last not in CONT and not (st and st[-1] in "(["):
                pend = True
            continue
        if pend and t != "}":
            out.append("\n")
        pend = False
        if t in "([{" and k == "o":
            st.append(t)
        if t in ")]}" and k == "o" and st:
            st.pop()
        out.append(t)
        last = t if k == "o" else "str"
    return "".join(out)


PARSER = Lark(g, start="module", parser="lalr", lexer="contextual")


def error_in(path):
    try:
        PARSER.parse(newlines(Path(path).read_text(encoding="utf-8")))
        return None
    except UnexpectedInput as e:
        return str(e).splitlines()[0]


def main():
    root = Path(__file__).parent.parent
    files = sys.argv[1:]
    failed = 0
    every = [f for part in ("examples", "compiler/std", "compiler/tests/run", "selfhost") for f in sorted((root / part).rglob("*.pn"))]
    for f in files or every:
        err = error_in(f)
        failed += err is not None
        print("ok   " if err is None else "FAIL ", f, err or "")
    if not files:
        for f in sorted((root / "tests/invalid").glob("*.pn")):
            err = error_in(f)
            failed += err is None
            print("ok   " if err else "FAIL ", f, "(rejected)" if err else "should have been rejected")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
