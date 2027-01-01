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
| 2026-12-24 | Desktop stack is Tauri 2 with a Rust backend and Vite UI | Owner chose Tauri for Mac and Windows |
| 2026-12-24 | First adapter is Huawei; OpenWrt ubus is the second adapter | Keep the home modem, and avoid locking the app to one vendor |
| 2026-12-24 | Destinations require conntrack, DNS, or a session table | Do not scrape the local machine or invent website lists |
| 2026-12-24 | Unsigned Releases are allowed when signing certs are absent | Ship artifacts plus SHA256 rather than blocking the first release |
| 2026-12-25 | Release workflow creates one GitHub Release, then builds Windows and Mac sequentially for Mac targets | Two macos-latest jobs contended for runners and were cancelled before SHA256SUMS |
| 2026-12-25 | v0.1.0 is published on GitHub Releases | First Mac and Windows artifacts shipped unsigned with SHA256SUMS |
| 2026-12-25 | Release Mac jobs use macos-15 | v0.1.1 macos-aarch64 queued 15 minutes with no runner and was cancelled, so Intel was skipped and SHA256SUMS never uploaded |
| 2026-12-25 | UI moved to React 19 with goey-toast and Motion | The previous full-page redraw lost focus and scroll; goey-toast requires React |
| 2026-12-25 | Default language is Vietnamese | Owner approved the 0.2.0 plan |
| 2026-12-25 | History stays in hourly JSON for 30 days | Enough for 24h/7d/30d without adding SQLite |
| 2026-12-25 | New modem writes stay disabled | Plan allows only confirmed existing writes until a supervised test |
| 2026-12-25 | Live modem crawl is still unverified | One admin login was rejected; the Wi-Fi-labeled secret was not retried |
| 2026-12-25 | Remember modem login in the OS keychain | Owner asked to sign in once across app restarts; cookies stay in memory |
| 2026-12-25 | In-app updates download GitHub Release assets and relaunch | Owner asked to update inside the app without a manual reinstall |
| 2026-12-26 | History is averaged into at most about 720 points per range; peaks and totals use the raw samples | The 30-day view sent every sample to the UI on each refresh |
| 2026-12-26 | Traffic totals are labelled as estimates | They add up recorded WAN rates and skip time when the app was not running |
| 2026-12-26 | Enable native keyring backends on macOS and Windows; saving passwords is optional | keyring 3 defaults to a mock store, so saved passwords did not persist across launches |
| 2026-12-26 | Adding a router starts an unauthenticated LAN scan | The user only needs to enter a username and password; credentials go only to the selected router |
| 2027-01-01 | UI follows the Dotfiles app: centred dock, no sidebar or side panel, details in dialogs, three styles | Owner asked to apply what was learned there to this app |
| 2027-01-01 | 17 pages became 6; router readings share one page | Most pages held one or two readings |
| 2027-01-01 | `@mdi/js` (Apache-2.0) and JetBrains Mono (OFL-1.1) added | Icons and font come from packages |
| 2027-01-01 | goey-toast keeps its shape and movement, and takes its colours from the active style | Owner wants Goey Toast, in the Dotfiles look |
| 2027-01-01 | Blocking hours run in the app and only lift their own block | The firmware page for timed rules is not mapped, and the owner approved this write |
| 2027-01-01 | A device is new only if the app never met it on this router | Every phone that came back was reported as unknown |
| 2027-01-01 | The window is transparent, which needs Tauri's `macos-private-api` | Blur and opacity settings. This rules out the Mac App Store, which the app does not use |
| 2027-01-01 | English is the default; only a language chosen in Settings is kept | Owner request. Older versions saved Vietnamese without asking |
| 2027-01-01 | Never wait for a router while holding the shared state lock | An expired modem session froze every command |
| 2027-01-01 | macOS notifications use `mac-usernotifications` (MIT or Apache-2.0); the Tauri plugin stays for Windows and Linux | The plugin reports success through an interface current macOS ignores |
| 2027-01-01 | No Disconnect on Huawei | Measured on a phone in use: the command does nothing but hide the row |
| 2027-01-01 | Sign in again at most every five minutes after losing the session | The modem allows one admin; fighting for it would lock the owner out of the web page |
