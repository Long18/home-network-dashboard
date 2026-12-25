# Home Network Dashboard

Local Mac and Windows app for a home modem or OpenWrt router. Latest builds ship on [GitHub Releases](https://github.com/Long18/home-network-dashboard/releases).

## What it does

- Detect Huawei or OpenWrt on the LAN
- List devices, with local nicknames
- Block or unblock by MAC on Huawei denylist firmware, with confirmation and read-back
- Temporarily disconnect a device when the firmware exposes kick
- Protect the machine running the app from kick or block
- Read WAN traffic from counters
- Show destinations only when the adapter can read conntrack, DNS, or a session table
- Apply Huawei QoS DSCP marking when the firmware exposes it
- OpenWrt: DHCP, wireless, firewall, and port forward when ubus can read them
- History, alerts, and step diagnosis while the app is open
- Vietnamese by default, with an English toggle

Unsupported capabilities stay labeled Unsupported. DSCP is not a per-device Mbps cap. The app does not invent numbers the router does not provide.

## Download

Install from GitHub Releases. Builds are unsigned unless signing secrets are present in CI. Check `SHA256SUMS.txt`.

macOS may require right-click → Open for an unsigned app. Windows SmartScreen may warn on an unsigned installer.

## Develop

```bash
pnpm install
pnpm tauri dev
```

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
pnpm tauri build
```

Demo mode on the login screen uses redacted fixtures and does not talk to a modem.

Do not commit modem passwords, cookies, or real device inventories. Session credentials stay in memory.

## Docs

- [Product notes](docs/product.md)
- [Decisions](docs/decisions.md)
- [Endpoints](docs/endpoints.md)
- [Feature matrix](docs/feature-matrix.md)
- [Security](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- Agent rules: [AGENTS.md](AGENTS.md)

## License

[MIT](LICENSE)
