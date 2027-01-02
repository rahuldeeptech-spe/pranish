# Security

Please report security problems privately through **Security > Report a vulnerability** on this repository, not in a public issue. The target for a first reply is three working days.

`std.http` serves plain HTTP, one request at a time. Do not put it on the internet without a reverse proxy that adds HTTPS.

*(Update 30 Dec 2026: `std.http` now handles concurrent connections with OS threads; it still serves plain HTTP and should sit behind a reverse proxy for HTTPS.)*
