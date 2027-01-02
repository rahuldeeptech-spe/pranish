# Roadmap

Each release starts only after the gate of the one before it has passed.

| Release | Contents | Gate |
|---|---|---|
| v0.1 Core | Single-file programs, typed errors, ownership check, messages in English and Hindi | Done on Linux |
| **v0.2 Safety** | Memory released by ownership, several files, maps, JSON, small web server | Done on Linux. macOS and CI open |
| v0.3 Language | Generics, interfaces, function values, tasks, `arena`, `Shared`, C interop | Programs with data races are refused, sanitizers clean |
| v0.4 Tools | Formatter, language server, debugging, packages | RDCode answers in 200 ms on 10,000 lines |
| v0.5 Apps | SQLite, forms, Windows, app packages | A billing app ships as one file on macOS and Windows |
| v0.6 Web | HTTPS, PostgreSQL, templates, WebAssembly | A public site runs 30 days without a crash or memory growth |
| v1.0 Stable | Specification, security review, speed report | Old code keeps compiling from here on |
| after 1.0 | OS and boards, matrix library, LLVM, compiler in Pranish | A kernel boots in QEMU |
