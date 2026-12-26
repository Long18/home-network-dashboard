# AGENTS.md

Guidance for coding agents in this repository. `CLAUDE.md` is a symlink to this file.

## Status

Public MIT app: Tauri 2 + Rust backend, Vite/TypeScript UI in `ui/`. Mac and Windows builds ship on GitHub Releases.

Adapters: Huawei (HG8041X6-class ASP firmware), OpenWrt ubus, and ZTE H196A (secondary router). Unknown devices show Unsupported. Do not fake metrics.

## Commands

- `pnpm install`
- `pnpm tauri dev`
- `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check`
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
- `cargo test --manifest-path src-tauri/Cargo.toml`
- `pnpm tauri build`

Definition of done for code: fmt, clippy `-D warnings`, and `cargo test`.

## Do not touch without explicit approval

| Area | Why |
|------|-----|
| Modem credentials, cookies, session tokens | Secret. Cookies and tokens stay in memory. Password may live in the OS keychain after login-once. Never write secrets to settings, logs, docs, or Git |
| Router mutations (block, kick, QoS writes) | Can drop household devices off the network |
| Code signing keys, notarization secrets, GitHub release tokens | Supply-chain / distribution |
| Cutting a GitHub Release | Owner action after a real Mac/Windows build exists |

## Validation

- Docs-only change: required OSS files exist; no secrets in the diff
- Code change: scoped `cargo test` for the crate you touched; full clippy/fmt before claiming done
- Never weaken or skip a failing test to make a gate pass
- Parser fixtures in `src-tauri/fixtures/` must stay redacted

## Git

Do not commit, push, amend, or skip hooks unless the owner explicitly asks.

- Conventional Commits: `type(scope): description`
- Stage named paths. Never `git add -A` at the root
- Never commit `.cursor/`, `.env`, `node_modules/`, `target/`, or runtime logs
- No Co-Authored-By or sign-off trailers on this personal repo
