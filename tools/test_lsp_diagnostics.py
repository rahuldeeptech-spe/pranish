#!/usr/bin/env python3
import json
import os
import pathlib
import queue
import subprocess
import sys
import tempfile
import threading

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import pranish_test_process

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = os.environ.get("PRANISH_BIN", str(ROOT / "compiler" / "target" / "release" / "pranish"))
GOOD = "fn main() {\n  print(1)\n}\n"
BAD = "fn main() {\n  print(nope)\n}\n"


class Editor:
    def __init__(self, folder):
        self.folder = pathlib.Path(folder)
        self.inbox = queue.Queue()
        self.proc = pranish_test_process.popen([BIN, "lsp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, cwd=str(self.folder))
        threading.Thread(target=self.read, daemon=True).start()
        self.ids = 0
        assert self.request("initialize", {"capabilities": {}})["capabilities"]["textDocumentSync"] == 1

    def read(self):
        stream = self.proc.stdout
        while True:
            size = None
            while True:
                line = stream.readline()
                if not line:
                    return
                if line in (b"\r\n", b"\n"):
                    break
                name, _, value = line.partition(b":")
                if name.lower() == b"content-length":
                    size = int(value)
            self.inbox.put(json.loads(stream.read(size)))

    def send(self, message):
        body = json.dumps(dict(message, jsonrpc="2.0")).encode()
        self.proc.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.proc.stdin.flush()

    def receive(self):
        return self.inbox.get(timeout=30)

    def request(self, method, params):
        self.ids += 1
        self.send({"id": self.ids, "method": method, "params": params})
        answer = self.receive()
        assert answer.get("id") == self.ids, answer
        return answer["result"]

    def uri(self, name):
        return (self.folder / name).as_uri()

    def published(self, name):
        message = self.receive()
        assert message.get("method") == "textDocument/publishDiagnostics", message
        assert message["params"]["uri"] == self.uri(name), message
        return message["params"]["diagnostics"]

    def open(self, name, text):
        item = {"uri": self.uri(name), "languageId": "pranish", "version": 1, "text": text}
        self.send({"method": "textDocument/didOpen", "params": {"textDocument": item}})
        return self.published(name)

    def change(self, name, changes):
        params = {"textDocument": {"uri": self.uri(name), "version": 2}, "contentChanges": changes}
        self.send({"method": "textDocument/didChange", "params": params})
        return self.published(name)

    def close(self, name):
        self.send({"method": "textDocument/didClose", "params": {"textDocument": {"uri": self.uri(name)}}})
        return self.published(name)


def span(a, b, c, d):
    return {"start": {"line": a, "character": b}, "end": {"line": c, "character": d}}


def brief(found):
    return [(d["code"], d["severity"], d["range"]) for d in found]


def hindi(text):
    return any("\u0900" <= c <= "\u097f" for c in text)


def check_open_and_fix(editor):
    found = editor.open("a.pn", BAD)
    assert brief(found) == [("E0100", 1, span(1, 8, 1, 12))], found
    assert found[0]["source"] == "pranish", found
    lines = found[0]["message"].split("\n")
    assert "nope" in lines[0] and not hindi(lines[0]), lines
    assert "nope" in lines[1] and hindi(lines[1]), lines
    assert editor.change("a.pn", [{"text": GOOD}]) == []
    assert brief(editor.change("a.pn", [{"text": BAD}])) == [("E0100", 1, span(1, 8, 1, 12))]
    assert editor.close("a.pn") == []


def check_incremental_change(editor):
    assert editor.open("b.pn", GOOD) == []
    found = editor.change("b.pn", [{"range": span(1, 8, 1, 9), "text": "nope"}])
    assert brief(found) == [("E0100", 1, span(1, 8, 1, 12))], found
    assert editor.change("b.pn", [{"range": span(1, 8, 1, 12), "text": "2"}]) == []


def check_matches_the_compiler(editor):
    text = 'fn main() {\n  let s = "\U0001f600" + nope\n}\n'
    (editor.folder / "c.pn").write_text(text, encoding="utf-8")
    found = editor.open("c.pn", text)
    run = pranish_test_process.run([BIN, "check", "--json", "c.pn"], cwd=str(editor.folder), capture_output=True, text=True, timeout=60)
    real = json.loads(run.stdout)["diagnostics"]
    assert [d["code"] for d in found] == [d["code"] for d in real], (found, real)
    for shown, known in zip(found, real):
        assert shown["message"].startswith(known["message"]["en"] + "\n" + known["message"]["hi"]), (shown, known)
    assert found[-1]["range"] == span(1, 17, 1, 21), found


def check_warning_and_line_ends(editor):
    found = editor.open("d.pn", "fn main() {\r\n  let q = 1\r\n}\r\n")
    assert brief(found) == [("W0001", 2, span(1, 6, 1, 7))], found


def check_byte_order_mark(editor):
    assert editor.open("e.pn", "\ufeff" + GOOD) == []
    found = editor.change("e.pn", [{"text": "\ufeff" + BAD}])
    assert brief(found) == [("E0100", 1, span(1, 8, 1, 12))], found


def check_imported_file(editor):
    (editor.folder / "deep.pn").write_text("pub fn f() -> i64 {\n  return nope\n}\n")
    (editor.folder / "mid.pn").write_text("import deep\n\npub fn g() -> i64 {\n  return deep.f()\n}\n")
    for name, used, call in (("f.pn", "deep", "deep.f()"), ("g.pn", "mid", "mid.g()")):
        text = "import std.fs\nimport " + used + "\n\nfn main() {\n  print(" + call + ")\n}\n"
        found = editor.open(name, text)
        assert [d["code"] for d in found] == ["E0100"], found
        assert found[0]["range"]["start"]["line"] == 1, found
        message = found[0]["message"]
        assert "nope" in message and hindi(message), message
        assert "deep.pn:2:10" in message, message
        assert editor.change(name, [{"text": GOOD}]) == []


def check_other_features(editor):
    text = "fn twice(n: i64) -> i64 {\n  return n * 2\n}\n\nfn main() {\n  print(twice(2))\n}\n"
    assert editor.open("h.pn", text) == []
    at = {"textDocument": {"uri": editor.uri("h.pn")}, "position": {"line": 5, "character": 9}}
    assert "fn twice(n: i64) -> i64" in json.dumps(editor.request("textDocument/hover", at))
    assert editor.request("textDocument/definition", at)["range"]["start"] == {"line": 0, "character": 3}


def main():
    checks = [
        check_open_and_fix,
        check_incremental_change,
        check_matches_the_compiler,
        check_warning_and_line_ends,
        check_byte_order_mark,
        check_imported_file,
        check_other_features,
    ]
    failed = 0
    for check in checks:
        with tempfile.TemporaryDirectory(dir="/tmp" if os.name == "posix" else None) as folder:
            editor = None
            try:
                editor = Editor(pathlib.Path(folder).resolve())
                check(editor)
                editor.request("shutdown", None)
                editor.send({"method": "exit"})
                assert editor.proc.wait(timeout=10) == 0
                print("ok   " + check.__name__)
            except Exception as error:
                failed += 1
                print("FAIL " + check.__name__ + ": " + repr(error))
            finally:
                if editor is not None:
                    pranish_test_process.cleanup(editor.proc)
    print(f"{len(checks) - failed} good, {failed} bad")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
