# Decisions

One row per decision. Newer rows win if they conflict.

| Date | Decision | Reason |
|------|----------|--------|
| 2026-12-24 | Repository is public MIT open source | Owner request |
| 2026-12-24 | GitHub Releases are the distribution channel for Mac and Windows builds | Owner request; no release exists yet |
| 2026-12-24 | Product rewrite is Rust | Owner request; current JS prototype is local only |
| 2026-12-24 | JS prototype stays gitignored and unpublished | Prototype has machine-specific identifiers and unsafe credential storage |
| 2026-12-24 | Desktop UI stack is undecided (Tauri, native GUI, or CLI) | Owner deferred the choice |
| 2026-12-24 | First GitHub push is docs and OSS hygiene only | Avoid publishing the prototype; keep history clean for the rewrite |
