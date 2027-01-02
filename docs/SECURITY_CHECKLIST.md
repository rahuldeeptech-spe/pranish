# Pranish Security Checklist

## Bounds Checks
- **DNS**: Validate query lengths and label sizes; reject responses exceeding protocol limits.
- **MQTT**: Enforce packet size and topic name length limits; drop malformed packets early.
- **Archive**: Verify archive entry offsets and sizes; prevent integer overflows during extraction.
- **Crypto**: Use constant‑time operations; validate key sizes and nonce lengths before use.
- **Cache**: Sanitize cache keys; enforce maximum entry size to avoid buffer overruns.

## Zero‑Comment Hygiene
- Remove all explanatory comments from production code before merge.
- Keep documentation in separate markdown files or inline docstrings, not in the source logic.
- Run a pre‑commit hook that flags any `/*` or `//` comments in compiled binaries.

## Local‑Only Git Policy
- Enforce that all repository clones are on machines with full‑disk encryption.
- Disallow pushes from non‑trusted networks; require VPN or corporate bastion access.
- Use signed commits (GPG) and restrict branch protection to approved CI pipelines.
- Audit repository history weekly for accidental credential leaks or private keys.

## Internal‑Disk /tmp Execution for Native Binaries
- Mount `/tmp` with `noexec,nosuid,nodev` options on all production hosts.
- Deploy native binaries only to encrypted internal storage; never to world‑writable directories.
- Verify binary signatures before execution; reject any unsigned or tampered binaries.
- Implement SELinux/AppArmor policies that restrict execution of binaries to approved paths only.