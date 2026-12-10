# Security policy

AURORA moves files, so we treat these as security issues:

- anything that could make AURORA move a protected or personal file without the user explicitly choosing it;
- anything that could make AURORA delete permanently;
- anything that could make it touch files outside what was shown.

## Reporting

Please **don't open a public issue** for these. Use GitHub's private vulnerability reporting instead: **Security → Report a vulnerability** on this repository.

Include the macOS version, the path involved (or a pattern), and what AURORA showed or did. We aim to reply within a few days.

## Scope

The Rust safety policy (`core/crates/aurora-core/src/safety.rs`), cleanup execution (`cleanup.rs`), the Swift `Trasher`, and the release builds published on the Releases page.
