const vscode = require('vscode')
const { execFile, spawn } = require('child_process')
const fs = require('fs')
const os = require('os')
const path = require('path')
const { connect } = require('./client')
const { debugging } = require('./debug')

function compiler() {
  const chosen = vscode.workspace.getConfiguration('pranish').get('path')
  if (chosen) return chosen
  const installed = path.join(os.homedir(), '.cargo', 'bin', process.platform === 'win32' ? 'pranish.exe' : 'pranish')
  return fs.existsSync(installed) ? installed : 'pranish'
}

function language() {
  return vscode.workspace.getConfiguration('pranish').get('messages') === 'hi' ? 'hi' : 'en'
}

function column(document, line, count) {
  if (line >= document.lineCount) return 0
  return Array.from(document.lineAt(line).text).slice(0, count).join('').length
}

function range(document, at) {
  const first = at.line - 1
  const last = at.end_line - 1
  const start = column(document, first, at.column - 1)
  let end = column(document, last, at.end_column - 1)
  if (first === last && end <= start) end = start + 1
  return new vscode.Range(first, start, last, end)
}

function check(file) {
  return new Promise((resolve, reject) => {
    execFile(compiler(), ['check', '--json', file], { timeout: 20000, maxBuffer: 8 << 20 }, (error, stdout, stderr) => {
      try {
        resolve(JSON.parse(stdout).diagnostics)
      } catch {
        reject(new Error(stderr.trim() || (error && error.message) || 'no answer from the compiler'))
      }
    })
  })
}

function ask(args) {
  return new Promise((resolve, reject) => {
    execFile(compiler(), args, { timeout: 20000, maxBuffer: 8 << 20 }, (error, stdout, stderr) => {
      if (error) reject(new Error(stderr.trim() || error.message))
      else resolve(stdout)
    })
  })
}

function wording() {
  const chosen = vscode.workspace.getConfiguration('pranish').get('words')
  return chosen === 'hi' ? 1 : chosen === 'sa' ? 2 : 0
}

function outsideText(before) {
  let quoted = false
  for (let i = 0; i < before.length; i++) {
    if (quoted && before[i] === '\\') i++
    else if (before[i] === '"') quoted = !quoted
    else if (!quoted && before.startsWith('//', i)) return false
  }
  return !quoted
}

function typedWord(document, change) {
  if (!/^[\s(){}\[\]<>.,:=]/.test(change.text)) return null
  const line = change.range.start.line
  const end = change.range.start.character
  const before = document.lineAt(line).text.slice(0, end)
  const found = /(?<![\p{L}\p{M}\p{N}_])[A-Za-z_][A-Za-z0-9_]*$/u.exec(before)
  if (!found || !outsideText(before.slice(0, found.index))) return null
  return { word: found[0], range: new vscode.Range(line, found.index, line, end) }
}

function place(range) {
  return new vscode.Range(range.start.line, range.start.character, range.end.line, range.end.character)
}

function smart(context, output) {
  let server
  let spoken

  function ask(method, document, position, extra) {
    const now = `${compiler()} ${language()}`
    if (!server || !server.alive || spoken !== now) {
      if (server) server.close()
      spoken = now
      server = connect(compiler(), language(), (reason) => output.appendLine(reason))
    }
    return server.ask(method, document, { position: { line: position.line, character: position.character }, ...extra })
  }

  context.subscriptions.push(
    { dispose: () => server && server.close() },
    vscode.languages.registerCompletionItemProvider(
      'pranish',
      {
        async provideCompletionItems(document, position) {
          const found = await ask('textDocument/completion', document, position)
          const items = Array.isArray(found) ? found : (found && found.items) || []
          return items.map((item) => Object.assign(new vscode.CompletionItem(item.label, item.kind - 1), { detail: item.detail }))
        }
      },
      '.'
    ),
    vscode.languages.registerHoverProvider('pranish', {
      async provideHover(document, position) {
        const found = await ask('textDocument/hover', document, position)
        return found ? new vscode.Hover({ language: 'pranish', value: found.contents.value }) : null
      }
    }),
    vscode.languages.registerDefinitionProvider('pranish', {
      async provideDefinition(document, position) {
        const found = await ask('textDocument/definition', document, position)
        return found ? new vscode.Location(vscode.Uri.parse(found.uri), place(found.range)) : null
      }
    }),
    vscode.languages.registerRenameProvider('pranish', {
      async provideRenameEdits(document, position, newName) {
        const found = await ask('textDocument/rename', document, position, { newName })
        if (!found) return null
        const edit = new vscode.WorkspaceEdit()
        for (const [uri, changes] of Object.entries(found.changes)) {
          for (const change of changes) edit.replace(vscode.Uri.parse(uri), place(change.range), change.newText)
        }
        return edit
      }
    })
  )
}

function panel(context) {
  let channel
  let running

  function stop() {
    if (running) running.kill()
    running = undefined
  }

  context.subscriptions.push({ dispose: stop }, vscode.commands.registerCommand('pranish.stop', stop))

  return (command, file) => {
    stop()
    channel = channel || vscode.window.createOutputChannel('Pranish Output')
    channel.clear()
    channel.show(true)
    const child = spawn(compiler(), [command, '--lang', language(), file], { cwd: path.dirname(file), stdio: ['ignore', 'pipe', 'pipe'] })
    running = child
    for (const stream of [child.stdout, child.stderr]) {
      stream.setEncoding('utf8')
      stream.on('data', (text) => channel.append(text))
    }
    return new Promise((resolve) => {
      child.on('error', (error) => channel.appendLine(error.message))
      child.on('close', (code) => {
        if (running === child) {
          running = undefined
          channel.appendLine(`[${path.basename(file)}: ${code === null ? 'stopped' : `ended with ${code}`}]`)
        }
        resolve(code)
      })
    })
  }
}

async function open(file) {
  const there = vscode.workspace.textDocuments.find((d) => d.uri.fsPath === file)
  return there || vscode.workspace.openTextDocument(vscode.Uri.file(file))
}

function activate(context) {
  const problems = vscode.languages.createDiagnosticCollection('pranish')
  const output = vscode.window.createOutputChannel('Pranish')
  const shown = new Map()
  const fixes = new Map()
  const latest = new Map()
  const inBox = panel(context)
  smart(context, output)
  debugging(context, compiler, language)

  async function refresh(document) {
    if (document.languageId !== 'pranish' || document.uri.scheme !== 'file') return
    const main = document.uri.fsPath
    const turn = (latest.get(main) || 0) + 1
    latest.set(main, turn)
    let found
    try {
      found = await check(main)
    } catch (error) {
      output.appendLine(`${main}: ${error.message}`)
      return
    }
    const lang = language()
    const byFile = new Map([[main, []]])
    for (const item of found) {
      const file = path.resolve(path.dirname(main), item.file)
      const target = await open(file)
      const text = item.help ? `${item.message[lang]}\n${item.help[lang]}` : item.message[lang]
      const problem = new vscode.Diagnostic(
        range(target, item),
        text,
        item.severity === 'error' ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning
      )
      problem.code = item.code
      problem.source = 'pranish'
      if (item.fix) fixes.set(`${file}:${item.code}:${problem.range.start.line}:${problem.range.start.character}`, { range: range(target, item.fix), text: item.fix.text })
      if (!byFile.has(file)) byFile.set(file, [])
      byFile.get(file).push(problem)
    }
    if (latest.get(main) !== turn) return
    for (const file of shown.get(main) || []) problems.delete(vscode.Uri.file(file))
    for (const [file, list] of byFile) problems.set(vscode.Uri.file(file), list)
    shown.set(main, [...byFile.keys()])
  }

  let table

  function words() {
    table =
      table ||
      ask(['words'])
        .then((text) => new Map(text.trim().split('\n').map((row) => [row.split(' ')[0], row.split(' ')])))
        .catch((error) => {
          output.appendLine(error.message)
          table = undefined
          return new Map()
        })
    return table
  }

  async function typed(event) {
    const to = wording()
    if (!to || event.reason || event.document.languageId !== 'pranish' || event.contentChanges.length !== 1) return
    const found = typedWord(event.document, event.contentChanges[0])
    if (!found) return
    const row = (await words()).get(found.word)
    const { line, character } = found.range.start
    if (!row || event.document.lineAt(line).text.slice(character, found.range.end.character) !== found.word) return
    const edit = new vscode.WorkspaceEdit()
    edit.replace(event.document.uri, found.range, row[to])
    await vscode.workspace.applyEdit(edit)
  }

  async function convert(lang) {
    const document = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document
    if (!document || document.languageId !== 'pranish') return
    await document.save()
    let text
    try {
      text = await ask(['translate', '--to', lang, document.uri.fsPath])
    } catch (error) {
      vscode.window.showErrorMessage(error.message)
      return
    }
    if (text === document.getText()) return
    const edit = new vscode.WorkspaceEdit()
    edit.replace(document.uri, new vscode.Range(0, 0, document.lineCount, 0), text)
    await vscode.workspace.applyEdit(edit)
  }

  async function choose() {
    const picked = await vscode.window.showQuickPick(
      [
        { label: 'English', lang: 'en' },
        { label: 'हिन्दी', lang: 'hi' },
        { label: 'संस्कृत', lang: 'sa' }
      ],
      { placeHolder: 'Language of the words in your code. You keep typing in English' }
    )
    if (!picked) return
    await vscode.workspace.getConfiguration('pranish').update('words', picked.lang, true)
    await convert(picked.lang)
  }

  async function start(command) {
    const document = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document
    if (!document || document.languageId !== 'pranish') return
    if (!vscode.workspace.isTrusted) {
      vscode.window.showWarningMessage('Trust this folder before running its programs.')
      return
    }
    await document.save()
    if (vscode.workspace.getConfiguration('pranish').get('output') === 'box') return inBox(command, document.uri.fsPath)
    const task = new vscode.Task(
      { type: 'pranish' },
      vscode.TaskScope.Workspace,
      `${command} ${path.basename(document.uri.fsPath)}`,
      'pranish',
      new vscode.ProcessExecution(compiler(), [command, '--lang', language(), document.uri.fsPath], { cwd: path.dirname(document.uri.fsPath) })
    )
    await vscode.tasks.executeTask(task)
  }

  const quickFix = {
    provideCodeActions(document, _, around) {
      const actions = []
      for (const problem of around.diagnostics) {
        const fix = fixes.get(`${document.uri.fsPath}:${problem.code}:${problem.range.start.line}:${problem.range.start.character}`)
        if (!fix) continue
        const action = new vscode.CodeAction(`Pranish: ${fix.text ? `use \`${fix.text}\`` : 'remove this'}`, vscode.CodeActionKind.QuickFix)
        action.edit = new vscode.WorkspaceEdit()
        action.edit.replace(document.uri, fix.range, fix.text)
        action.diagnostics = [problem]
        actions.push(action)
      }
      return actions
    }
  }

  context.subscriptions.push(
    problems,
    output,
    vscode.workspace.onDidOpenTextDocument(refresh),
    vscode.workspace.onDidSaveTextDocument(refresh),
    vscode.workspace.onDidChangeTextDocument(typed),
    vscode.commands.registerCommand('pranish.words', choose),
    vscode.workspace.onDidChangeConfiguration((change) => {
      if (change.affectsConfiguration('pranish')) vscode.workspace.textDocuments.forEach(refresh)
    }),
    vscode.commands.registerCommand('pranish.run', () => start('run')),
    vscode.commands.registerCommand('pranish.test', () => start('test')),
    vscode.languages.registerCodeActionsProvider('pranish', quickFix, { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] })
  )
  vscode.workspace.textDocuments.forEach(refresh)
}

module.exports = { activate }
