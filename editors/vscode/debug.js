const vscode = require('vscode')
const { execFile, execFileSync, spawnSync } = require('child_process')
const fs = require('fs')
const os = require('os')
const path = require('path')

function adapter() {
  const chosen = vscode.workspace.getConfiguration('pranish').get('lldbDap')
  if (chosen) return chosen
  if (process.platform === 'darwin') {
    try {
      return execFileSync('xcrun', ['-f', 'lldb-dap'], { stdio: ['ignore', 'pipe', 'ignore'] }).toString().trim()
    } catch {
      return null
    }
  }
  const names = ['lldb-dap', 'lldb-dap-22', 'lldb-dap-21', 'lldb-dap-20', 'lldb-dap-19', 'lldb-dap-18', 'lldb-vscode']
  return names.find((name) => !spawnSync(name, ['--help'], { timeout: 5000 }).error) || null
}

function build(compiler, language, source, program) {
  return new Promise((resolve, reject) => {
    execFile(compiler, ['build', '--debug', '--lang', language, source, '-o', program], { timeout: 120000, maxBuffer: 8 << 20 }, (error, stdout, stderr) => {
      if (error) reject(new Error(stderr.trim() || error.message))
      else resolve()
    })
  })
}

function debugging(context, compiler, language) {
  const provider = {
    async resolveDebugConfigurationWithSubstitutedVariables(folder, config) {
      const active = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document
      const source = config.source || (active && active.languageId === 'pranish' ? active.uri.fsPath : undefined)
      if (!source) {
        vscode.window.showErrorMessage('Open a .pn file first.')
        return undefined
      }
      if (!vscode.workspace.isTrusted) {
        vscode.window.showWarningMessage('Trust this folder before running its programs.')
        return undefined
      }
      if (active && active.uri.fsPath === source) await active.save()
      const program = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'pranish-debug-')), process.platform === 'win32' ? 'program.exe' : 'program')
      try {
        await build(compiler(), language(), source, program)
      } catch (error) {
        vscode.window.showErrorMessage(error.message)
        return undefined
      }
      const script = path.join(__dirname, 'pranish_lldb.py')
      return {
        ...config,
        type: 'pranish',
        request: 'launch',
        name: config.name || `Debug ${path.basename(source)}`,
        source,
        program,
        args: config.args || [],
        cwd: config.cwd || path.dirname(source),
        initCommands: [`command script import "${script}"`]
      }
    }
  }
  const factory = {
    createDebugAdapterDescriptor() {
      const found = adapter()
      if (!found) throw new Error('lldb-dap was not found. Install the Xcode command line tools or LLDB, or set pranish.lldbDap.')
      return new vscode.DebugAdapterExecutable(found)
    }
  }
  context.subscriptions.push(
    vscode.debug.registerDebugConfigurationProvider('pranish', provider),
    vscode.debug.registerDebugAdapterDescriptorFactory('pranish', factory),
    vscode.commands.registerCommand('pranish.debug', () => vscode.debug.startDebugging(undefined, { type: 'pranish', request: 'launch', name: 'Debug this file' }))
  )
}

module.exports = { debugging, adapter }
