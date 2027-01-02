const { spawn } = require('child_process')

function connect(program, lang, report) {
  const server = spawn(program, ['lsp', '--lang', lang], { stdio: ['pipe', 'pipe', 'ignore'] })
  const waiting = new Map()
  const sent = new Map()
  let buffer = Buffer.alloc(0)
  let number = 0
  let alive = true

  function stop(reason) {
    if (!alive) return
    alive = false
    if (reason) report(reason)
    for (const done of waiting.values()) done(null)
    waiting.clear()
    server.kill()
  }

  function send(message) {
    const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', ...message }), 'utf8')
    server.stdin.write(`Content-Length: ${body.length}\r\n\r\n`)
    server.stdin.write(body)
  }

  function request(method, params) {
    if (!alive) return Promise.resolve(null)
    const id = ++number
    return new Promise((resolve) => {
      const timer = setTimeout(() => stop('the language server did not answer'), 10000)
      waiting.set(id, (result) => {
        clearTimeout(timer)
        resolve(result)
      })
      send({ id, method, params })
    })
  }

  server.on('error', (error) => stop(error.message))
  server.on('exit', () => stop())
  server.stdin.on('error', (error) => stop(error.message))
  server.stdout.on('data', (chunk) => {
    buffer = Buffer.concat([buffer, chunk])
    for (;;) {
      const head = buffer.indexOf('\r\n\r\n')
      if (head < 0) return
      const size = Number(/content-length:\s*(\d+)/i.exec(buffer.slice(0, head).toString())?.[1])
      if (!Number.isFinite(size)) return stop('the language server sent a broken message')
      if (buffer.length < head + 4 + size) return
      const message = JSON.parse(buffer.slice(head + 4, head + 4 + size).toString('utf8'))
      buffer = buffer.slice(head + 4 + size)
      const done = waiting.get(message.id)
      if (done) {
        waiting.delete(message.id)
        done(message.result ?? null)
      }
    }
  })

  const ready = request('initialize', { capabilities: {} })

  return {
    get alive() {
      return alive
    },
    async ask(method, document, extra) {
      await ready
      if (!alive) return null
      const uri = document.uri.toString()
      const text = document.getText()
      if (!sent.has(uri)) send({ method: 'textDocument/didOpen', params: { textDocument: { uri, languageId: 'pranish', version: document.version, text } } })
      else if (sent.get(uri) !== text) send({ method: 'textDocument/didChange', params: { textDocument: { uri, version: document.version }, contentChanges: [{ text }] } })
      sent.set(uri, text)
      return request(method, { textDocument: { uri }, ...extra })
    },
    close: () => stop()
  }
}

module.exports = { connect }
