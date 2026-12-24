# AGENTS.md

Guidance for coding agents in this repository. `CLAUDE.md` is a symlink to this file.

## Status

Public OSS scaffold. Product rewrite in Rust for Mac and Windows is not started. Desktop UI is undecided. Latest user-facing builds will come from GitHub Releases.

A local JS prototype may exist on the owner's machine. It is gitignored. Do not commit it, quote secrets from it, or treat it as the shipping app.

## Commands

There is no Rust crate yet. Until `Cargo.toml` exists:

- Docs check: required files listed in `.github/workflows/docs.yml` must exist
- Do not invent `cargo` commands

When the rewrite lands, replace this section with the real `cargo fmt`, `cargo clippy`, and `cargo test` commands, and run those as the definition of done.

## Do not touch without explicit approval

| Area | Why |
|------|-----|
| Modem credentials, cookies, session tokens | Secret. Memory only. Never write to disk or logs |
| Router mutations (block, kick, QoS writes) | Can drop household devices off the network |
| Code signing keys, notarization secrets, GitHub release tokens | Supply-chain / distribution |
| Publishing the gitignored prototype | Contains local machine identifiers and unsafe credential storage |
| Cutting a GitHub Release | Owner action after a real Mac/Windows build exists |

## Validation

- Docs-only change: required OSS files exist; no secrets in the diff
- After Rust lands: scoped `cargo test` for the crate you touched; full `clippy`/`fmt` before claiming done
- Never weaken or skip a failing test to make a gate pass

## Git

Do not commit, push, amend, or skip hooks unless the owner explicitly asks.

- Conventional Commits: `type(scope): description`
- Stage named paths. Never `git add -A` at the root
- Never commit `.cursor/`, prototype files, `.env`, or runtime logs
- No Co-Authored-By or sign-off trailers on this personal repo
