const assert = require('assert')
const fs = require('fs')
const Module = require('module')
const os = require('os')
const path = require('path')
const { pathToFileURL } = require('url')
const { session } = require('./debug_session')

const listeners = {}
const sets = new Map()
let actions

const made = {}
let box = ''

class Range {
  constructor(line, character, endLine, endCharacter) {
    this.start = { line, character }
    this.end = { line: endLine, character: endCharacter }
  }
}

const document = (file) => {
  const lines = fs.readFileSync(file, 'utf8').split('\n')
  return { languageId: 'pranish', version: 1, uri: { scheme: 'file', fsPath: file, toString: () => pathToFileURL(file).href }, lineCount: lines.length, lineAt: (n) => ({ text: lines[n] }), getText: () => lines.join('\n'), save: async () => true }
}

const settings = { path: process.argv[2], messages: 'hi', words: 'hi' }
const commands = {}
const edits = []

const vscode = {
  Range,
  Diagnostic: class {
    constructor(range, message, severity) {
      Object.assign(this, { range, message, severity })
    }
  },
  DiagnosticSeverity: { Error: 0, Warning: 1 },
  CodeAction: class {
    constructor(title) {
      this.title = title
    }
  },
  CodeActionKind: { QuickFix: 'quickfix' },
  WorkspaceEdit: class {
    all = []
    replace(uri, range, text) {
      this.all.push({ uri, range, text })
      Object.assign(this, { range, text })
    }
  },
  CompletionItem: class {
    constructor(label, kind) {
      Object.assign(this, { label, kind })
    }
  },
  Hover: class {
    constructor(contents) {
      this.contents = contents
    }
  },
  Location: class {
    constructor(uri, range) {
      Object.assign(this, { uri, range })
    }
  },
  Uri: { file: (fsPath) => ({ scheme: 'file', fsPath }), parse: (text) => ({ toString: () => text }) },
  workspace: {
    textDocuments: [],
    getConfiguration: () => ({ get: (key) => settings[key], update: async (key, value) => (settings[key] = value) }),
    openTextDocument: async (uri) => document(uri.fsPath),
    onDidOpenTextDocument: (f) => (listeners.open = f),
    onDidSaveTextDocument: (f) => (listeners.save = f),
    onDidChangeConfiguration: () => ({}),
    onDidChangeTextDocument: (f) => (listeners.change = f),
    applyEdit: async (edit) => edits.push(edit)
  },
  window: {
    createOutputChannel: (name) =>
      name === 'Pranish Output' ? { clear: () => (box = ''), show: () => {}, append: (t) => (box += t), appendLine: (t) => (box += `${t}\n`) } : { appendLine: (t) => assert.fail(t) },
    showQuickPick: async (items) => items[1]
  },
  commands: { registerCommand: (name, f) => (commands[name] = f) },
  debug: {
    registerDebugConfigurationProvider: (_, provider) => (made.launch = provider),
    registerDebugAdapterDescriptorFactory: (_, factory) => (made.adapter = factory)
  },
  DebugAdapterExecutable: class {
    constructor(command) {
      this.command = command
    }
  },
  languages: {
    registerCompletionItemProvider: (_, provider) => (made.completion = provider),
    registerHoverProvider: (_, provider) => (made.hover = provider),
    registerDefinitionProvider: (_, provider) => (made.definition = provider),
    registerRenameProvider: (_, provider) => (made.rename = provider),
    createDiagnosticCollection: () => ({ set: (uri, list) => sets.set(uri.fsPath, list), delete: (uri) => sets.delete(uri.fsPath) }),
    registerCodeActionsProvider: (_, provider) => (actions = provider)
  }
}

const load = Module._load
Module._load = (request, ...rest) => (request === 'vscode' ? vscode : load(request, ...rest))

async function stuck(folder) {
  if (process.platform === 'win32') return
  const adapter = path.join(folder, 'stuck-adapter')
  const note = path.join(folder, 'child')
  fs.writeFileSync(adapter, `#!/bin/sh\nsleep 60 &\necho $! > "${note}"\nwait\n`, { mode: 0o755 })
  const client = session(adapter, 2000)
  try {
    const answer = client.send('initialize', {})
    await assert.rejects(client.event('initialized'), /did not answer/)
    await assert.rejects(answer, /did not answer/)
  } finally {
    client.close()
  }
  const child = Number(fs.readFileSync(note, 'utf8'))
  const alive = () => {
    try {
      return process.kill(child, 0)
    } catch {
      return false
    }
  }
  for (let round = 0; round < 50 && alive(); round++) await new Promise((resolve) => setTimeout(resolve, 100))
  assert.ok(!alive(), 'the child of a stuck debugger is still running')
}

async function breakpoint(folder) {
  const source = path.join(folder, 'd.pn')
  fs.writeFileSync(source, 'fn add(a: i64, b: i64) -> i64 {\n  let sum = a + b\n  return sum\n}\n\nfn main() {\n  let name = "pranish"\n  var list = [1, 2, 3]\n  list.push(add(2, 3))\n  print(name, list)\n}\n')
  const { adapter } = require('./debug')
  if (!adapter()) return 'debugger not checked: no lldb-dap'
  const config = await made.launch.resolveDebugConfigurationWithSubstitutedVariables(undefined, { source })
  const client = session(made.adapter.createDebugAdapterDescriptor().command)
  try {
    await client.send('initialize', { adapterID: 'pranish', linesStartAt1: true, columnsStartAt1: true, pathFormat: 'path' })
    const launched = client.send('launch', config)
    await client.event('initialized')
    await client.send('setBreakpoints', { source: { path: source }, breakpoints: [{ line: 10 }] })
    await client.send('configurationDone', {})
    await launched
    const stopped = await client.event('stopped')
    const { stackFrames } = await client.send('stackTrace', { threadId: stopped.threadId })
    assert.strictEqual(stackFrames[0].line, 10)
    assert.strictEqual(stackFrames[0].source.name, 'd.pn')
    const { scopes } = await client.send('scopes', { frameId: stackFrames[0].id })
    const { variables } = await client.send('variables', { variablesReference: scopes[0].variablesReference })
    const name = variables.find((v) => v.name.startsWith('name_'))
    assert.ok(`${name.value} ${name.summary || ''}`.includes('"pranish"'), JSON.stringify(name))
    const list = variables.find((v) => v.name.startsWith('list_'))
    const items = await client.send('variables', { variablesReference: list.variablesReference })
    assert.deepStrictEqual(items.variables.map((v) => v.value), ['1', '2', '3', '5'])
    await client.send('disconnect', { terminateDebuggee: true })
  } finally {
    client.close()
    fs.rmSync(path.dirname(config.program), { recursive: true, force: true })
  }
  return 'breakpoint and values'
}

async function main() {
  const context = { subscriptions: [] }
  require('./extension.js').activate(context)
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'pranish-ext-'))
  const file = path.join(folder, 'a.pn')
  try {
    fs.writeFileSync(file, 'fn main() {\n  let name = "न😀"; prin(name)\n}\n'.replace('; ', '\n  '))
    await listeners.open(document(file))
    const [problem] = sets.get(file)
    assert.strictEqual(problem.severity, 0)
    assert.strictEqual(problem.range.start.line, 2)
    assert.strictEqual(problem.range.start.character, 2)
    assert.match(problem.message, /[ऀ-ॿ]/)
    const [fix] = actions.provideCodeActions(document(file), null, { diagnostics: [problem] })
    assert.strictEqual(fix.edit.text, 'print')
    fs.writeFileSync(file, 'fn main() {\n  print("ok")\n}\n')
    await listeners.save(document(file))
    assert.deepStrictEqual(sets.get(file), [])
    const type = async (line, column, text, reason) => {
      edits.length = 0
      fs.writeFileSync(file, line)
      await listeners.change({ document: document(file), reason, contentChanges: [{ text, range: new Range(0, column, 0, column) }] })
      return edits.map((edit) => edit.text)
    }
    assert.deepStrictEqual(await type('fn ', 2, ' '), ['फलन'])
    assert.deepStrictEqual(await type('  print()', 7, '()'), ['लिखो'])
    assert.deepStrictEqual(await type('  print("if ")', 11, ' '), [])
    assert.deepStrictEqual(await type('// if ', 5, ' '), [])
    assert.deepStrictEqual(await type('iffy ', 4, ' '), [])
    assert.deepStrictEqual(await type('fn ', 2, ' ', 1), [])
    settings.words = 'sa'
    assert.deepStrictEqual(await type('return ', 6, ' '), ['प्रतिदेहि'])
    fs.writeFileSync(file, 'fn main() {}\n')
    vscode.window.activeTextEditor = { document: document(file) }
    edits.length = 0
    await commands['pranish.words']()
    assert.strictEqual(settings.words, 'hi')
    assert.strictEqual(edits[0].text, 'फलन main() {}\n')
    const code = 'struct Point { x: i64 }\n\nfn twice(n: i64) -> i64 {\n  return n * 2\n}\n\nfn main() {\n  let p = Point { x: 1 }\n  print("न😀", twice(p.x))\n}\n'
    fs.writeFileSync(file, code)
    const open = document(file)
    const call = { line: 8, character: code.split('\n')[8].indexOf('twice') + 1 }
    const hover = await made.hover.provideHover(open, call)
    assert.strictEqual(hover.contents.value, 'fn twice(n: i64) -> i64')
    const there = await made.definition.provideDefinition(open, call)
    assert.deepStrictEqual([there.range.start.line, there.range.start.character], [2, 3])
    const members = await made.completion.provideCompletionItems(open, { line: 8, character: code.split('\n')[8].indexOf('p.x') + 2 })
    assert.ok(members.some((item) => item.label === 'x'))
    const renamed = await made.rename.provideRenameEdits(open, call, 'double')
    assert.deepStrictEqual(renamed.all.map((e) => [e.range.start.line, e.range.start.character, e.text]).sort(), [[2, 3, 'double'], [8, call.character - 1, 'double']])
    settings.output = 'box'
    vscode.workspace.isTrusted = true
    vscode.window.activeTextEditor = { document: open }
    assert.strictEqual(await commands['pranish.run'](), 0)
    assert.strictEqual(box, 'न😀 2\n[a.pn: ended with 0]\n')
    await stuck(folder)
    const debugged = await breakpoint(folder)
    for (const item of context.subscriptions) item && item.dispose && item.dispose()
    console.log(`extension: errors, fixes, Hindi typing, completion, hover, definition, rename, output box, ${debugged} checked, 0 bad`)
  } finally {
    fs.rmSync(folder, { recursive: true, force: true })
  }
}

main().catch((error) => {
  console.error(error)
  process.exit(1)
})
