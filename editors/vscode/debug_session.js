const { spawn, spawnSync } = require('child_process')

function tree(root) {
  const { stdout } = spawnSync('ps', ['-axo', 'pid=,ppid='], { encoding: 'utf8', timeout: 5000 })
  const table = (stdout || '').trim().split('\n').map((line) => line.trim().split(/\s+/).map(Number))
  const found = [root]
  for (let at = 0; at < found.length; at++) found.push(...table.filter((p) => p[1] === found[at]).map((p) => p[0]))
  return found
}

function session(adapter, limit = 90000) {
  const child = spawn(adapter, [], { stdio: ['pipe', 'pipe', 'ignore'] })
  const waiting = new Map()
  const events = []
  const listeners = []
  let buffer = Buffer.alloc(0)
  let seq = 0
  let lost = null
  const stop = () => {
    if (child.pid === undefined || child.exitCode !== null || child.signalCode !== null) return
    for (const pid of tree(child.pid)) {
      try {
        process.kill(pid, 'SIGKILL')
      } catch {}
    }
  }
  const fail = (reason) => {
    if (lost) return
    lost = new Error(reason)
    stop()
    for (const answer of waiting.values()) answer.reject(lost)
    waiting.clear()
    listeners.splice(0).forEach((again) => again())
  }
  const timer = setTimeout(() => fail(`the debugger did not answer in ${limit / 1000} s. On a Mac it may be waiting at the password window for Developer Tools Access: answer it, or run \`sudo DevToolsSecurity -enable\` once`), limit)
  child.on('error', (error) => fail(`the debugger did not start: ${error.message}`))
  child.on('close', () => fail('the debugger stopped'))
  child.stdin.on('error', () => {})
  child.stdout.on('data', (data) => {
    buffer = Buffer.concat([buffer, data])
    for (;;) {
      const head = buffer.indexOf('\r\n\r\n')
      if (head < 0) return
      const size = Number(/Content-Length: (\d+)/.exec(buffer.subarray(0, head).toString())[1])
      if (buffer.length < head + 4 + size) return
      const message = JSON.parse(buffer.subarray(head + 4, head + 4 + size).toString())
      buffer = buffer.subarray(head + 4 + size)
      if (message.type === 'response') {
        const answer = waiting.get(message.request_seq)
        waiting.delete(message.request_seq)
        if (answer) answer.settle(message)
      }
      else if (message.type === 'event') {
        events.push(message)
        listeners.splice(0).forEach((again) => again())
      }
    }
  })
  return {
    send(command, args) {
      const text = JSON.stringify({ seq: ++seq, type: 'request', command, arguments: args })
      child.stdin.write(`Content-Length: ${Buffer.byteLength(text)}\r\n\r\n${text}`)
      const answered = new Promise((resolve, reject) => {
        if (lost) return reject(lost)
        waiting.set(seq, { reject, settle: (message) => (message.success ? resolve(message.body) : reject(new Error(`${command}: ${message.message}`))) })
      })
      answered.catch(() => {})
      return answered
    },
    event(name) {
      return new Promise((resolve, reject) => {
        const look = () => {
          const at = events.findIndex((event) => event.event === name)
          if (at >= 0) resolve(events.splice(at, 1)[0].body)
          else if (lost) reject(lost)
          else listeners.push(look)
        }
        look()
      })
    },
    close: () => {
      clearTimeout(timer)
      stop()
    }
  }
}

module.exports = { session }
