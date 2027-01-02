const vscode = require("vscode");
const cp = require("child_process");

let lspProc = null;
let lspBuffer = Buffer.alloc(0);
let nextReqId = 1;
const pending = new Map();
let diagCollection = null;

function getBin() {
  const cfg = vscode.workspace.getConfiguration("pranish");
  return cfg.get("path", "pranish") || "pranish";
}

function sendLsp(msg) {
  if (!lspProc || !lspProc.stdin || lspProc.killed) return;
  const body = Buffer.from(JSON.stringify(msg), "utf8");
  const header = Buffer.from("Content-Length: " + body.length + "\r\n\r\n", "utf8");
  lspProc.stdin.write(Buffer.concat([header, body]));
}

function requestLsp(method, params) {
  return new Promise((resolve) => {
    if (!lspProc || lspProc.killed) return resolve(null);
    const id = nextReqId++;
    pending.set(id, resolve);
    sendLsp({ jsonrpc: "2.0", id, method, params });
    setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        resolve(null);
      }
    }, 3000);
  });
}

function handleLspMessage(msg) {
  if (msg.id && pending.has(msg.id)) {
    const fn = pending.get(msg.id);
    pending.delete(msg.id);
    fn(msg.result || null);
    return;
  }
  if (msg.method === "textDocument/publishDiagnostics" && msg.params && diagCollection) {
    const uri = vscode.Uri.parse(msg.params.uri);
    const items = (msg.params.diagnostics || []).map((d) => {
      const r = new vscode.Range(
        d.range.start.line,
        d.range.start.character,
        d.range.end.line,
        d.range.end.character
      );
      const sev = d.severity === 2 ? vscode.DiagnosticSeverity.Warning : vscode.DiagnosticSeverity.Error;
      return new vscode.Diagnostic(r, d.message || "", sev);
    });
    diagCollection.set(uri, items);
  }
}

function drainLspBuffer() {
  while (true) {
    const sep = lspBuffer.indexOf("\r\n\r\n");
    if (sep < 0) return;
    const header = lspBuffer.slice(0, sep).toString("utf8");
    const m = /Content-Length:\s*(\d+)/i.exec(header);
    if (!m) {
      lspBuffer = lspBuffer.slice(sep + 4);
      continue;
    }
    const len = parseInt(m[1], 10);
    const total = sep + 4 + len;
    if (lspBuffer.length < total) return;
    const raw = lspBuffer.slice(sep + 4, total).toString("utf8");
    lspBuffer = lspBuffer.slice(total);
    try {
      handleLspMessage(JSON.parse(raw));
    } catch (_e) {}
  }
}

function startLsp() {
  try {
    lspProc = cp.spawn(getBin(), ["lsp"], { stdio: ["pipe", "pipe", "ignore"] });
    lspProc.stdout.on("data", (chunk) => {
      lspBuffer = Buffer.concat([lspBuffer, chunk]);
      drainLspBuffer();
    });
    lspProc.on("exit", () => {
      lspProc = null;
    });
    requestLsp("initialize", {
      processId: process.pid,
      rootUri: null,
      capabilities: {}
    }).then(() => {
      sendLsp({ jsonrpc: "2.0", method: "initialized", params: {} });
    });
  } catch (_e) {
    lspProc = null;
  }
}

function runInTerminal(args) {
  const term = vscode.window.createTerminal("Pranish");
  term.show();
  term.sendText(getBin() + " " + args.join(" "));
}

function activeFile() {
  const ed = vscode.window.activeTextEditor;
  if (!ed) {
    vscode.window.showWarningMessage("Open a .pn file first.");
    return null;
  }
  return ed.document.fileName;
}

function activate(context) {
  diagCollection = vscode.languages.createDiagnosticCollection("pranish");
  context.subscriptions.push(diagCollection);
  startLsp();

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (doc.languageId === "pranish") {
        sendLsp({
          jsonrpc: "2.0",
          method: "textDocument/didOpen",
          params: {
            textDocument: {
              uri: doc.uri.toString(),
              languageId: "pranish",
              version: doc.version,
              text: doc.getText()
            }
          }
        });
      }
    }),
    vscode.workspace.onDidChangeTextDocument((ev) => {
      const doc = ev.document;
      if (doc.languageId === "pranish") {
        sendLsp({
          jsonrpc: "2.0",
          method: "textDocument/didChange",
          params: {
            textDocument: { uri: doc.uri.toString(), version: doc.version },
            contentChanges: [{ text: doc.getText() }]
          }
        });
      }
    }),
    vscode.languages.registerHoverProvider("pranish", {
      async provideHover(doc, pos) {
        const res = await requestLsp("textDocument/hover", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character }
        });
        if (!res || !res.contents) return null;
        const val = typeof res.contents === "string" ? res.contents : (res.contents.value || "");
        return val ? new vscode.Hover(val) : null;
      }
    }),
    vscode.commands.registerCommand("pranish.runFile", () => {
      const f = activeFile();
      if (f) runInTerminal(["run", JSON.stringify(f)]);
    }),
    vscode.commands.registerCommand("pranish.testFile", () => {
      const f = activeFile();
      if (f) runInTerminal(["test", JSON.stringify(f)]);
    }),
    vscode.commands.registerCommand("pranish.checkFile", () => {
      const f = activeFile();
      if (f) runInTerminal(["check", JSON.stringify(f)]);
    }),
    vscode.commands.registerCommand("pranish.formatFile", () => {
      const f = activeFile();
      if (f) runInTerminal(["fmt", JSON.stringify(f)]);
    }),
    vscode.commands.registerCommand("pranish.openRepl", () => {
      runInTerminal(["repl"]);
    }),
    vscode.commands.registerCommand("pranish.debugFile", () => {
      const f = activeFile();
      if (f) runInTerminal(["debug", JSON.stringify(f)]);
    }),
    vscode.commands.registerCommand("pranish.lintFile", () => {
      const f = activeFile();
      if (f) runInTerminal(["lint", JSON.stringify(f)]);
    }),
    vscode.commands.registerCommand("pranish.testFilter", async () => {
      const f = activeFile();
      if (!f) return;
      const flt = await vscode.window.showInputBox({ prompt: "Test name filter substring" });
      if (flt !== undefined) runInTerminal(["test", JSON.stringify(f), "--filter", JSON.stringify(flt)]);
    }),
    vscode.commands.registerCommand("pranish.docStdlib", () => {
      runInTerminal(["doc", "--stdlib", "pranish-stdlib-docs"]);
    })
  );
}

function deactivate() {
  if (lspProc && !lspProc.killed) {
    lspProc.kill();
  }
}

module.exports = { activate, deactivate };
