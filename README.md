<p align="center">
  <img src="docs/images/banner.png" alt="Overview with the download rate, internet, devices, and router" width="100%">
</p>

# Home Network Dashboard

[![Latest release](https://img.shields.io/github/v/release/Long18/home-network-dashboard)](https://github.com/Long18/home-network-dashboard/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

A local macOS and Windows app for monitoring your home modem, routers, and connected devices. Supports Huawei, OpenWrt, and ZTE H196A routers.

**[Download the latest release](https://github.com/Long18/home-network-dashboard/releases/latest)**

## Screenshots

### Whole-home network

![Whole-home network map with multiple routers and devices](docs/images/whole-home.png)

### Overview

![Overview in the Space style](docs/images/overview.png)

### Traffic

![Traffic page in light mode](docs/images/traffic.png)

Screenshots use sample data.

## What it does

- Automatically scan the LAN for supported routers
- Optionally save your password in the OS keychain and sign in automatically
- Load tab data in the background after signing in
- Install updates from inside the app and restart automatically
- List devices, with local nicknames
- Block or unblock by MAC on Huawei denylist firmware, with confirmation and read-back
- Temporarily disconnect a device when the firmware exposes kick
- Protect the machine running the app from kick or block
- Read WAN traffic from counters
- Show destinations only when the adapter can read conntrack, DNS, or a session table
- Apply Huawei QoS DSCP marking when the firmware exposes it
- OpenWrt: DHCP, wireless, firewall, and port forward when ubus can read them
- Combine multiple routers into one visual network map and a device list merged by MAC
- History, alerts, and step diagnosis while the app is open
- System notifications when a device joins for the first time, the internet drops, or a device you watch goes offline
- A connection check every minute that says whether trouble is at home, on the line, or at the provider, with a report to copy
- A QR code guests scan to join a Wi-Fi network. You type the password once and it stays in the OS keychain
- Blocking hours for a device, on Huawei denylist firmware. The app has to be running and signed in at those times
- Three styles, five colours, light and dark, with blur and window opacity
- English by default, with Vietnamese in Settings

Unsupported capabilities stay labeled Unsupported. DSCP is not a per-device Mbps cap. The app does not invent numbers the router does not provide.

## Whole-home monitoring

Sign in to the main router and open **Network** (**Mạng** in Vietnamese). Select **Add router**: the app scans the local network and lists the routers it finds. Choose a router and enter its username and password. You can also enter an address manually or add another router in ping-only mode. Adding a ZTE Mesh Controller also reads its mesh agents. The computer must be able to reach each router address.

This page only reads router data and does not change routing, Wi-Fi, or guest-network isolation. Scanning does not send login credentials. Secondary router passwords are stored in the OS keychain if you choose to save them. The app logs out of secondary routers after each read and refreshes every 30 seconds while the page is open. If a login is rejected or the router is busy, automatic reads pause; open the router and select **Edit connection** to try again.

## Download

| Platform | Download |
| --- | --- |
| macOS, Apple Silicon | `Home.Network.Dashboard_<version>_aarch64.dmg` |
| macOS, Intel | `Home.Network.Dashboard_<version>_x64.dmg` |
| Windows | `Home.Network.Dashboard_<version>_x64-setup.exe` |

Get these files from [GitHub Releases](https://github.com/Long18/home-network-dashboard/releases/latest). Builds are unsigned unless signing secrets are present in CI. Check `SHA256SUMS.txt`.

macOS may require right-click → Open for an unsigned app. Windows SmartScreen may warn on an unsigned installer.

To update, select **Update** in the app. It downloads and verifies the new version, installs it, and restarts.

## Getting started

1. Connect your computer to your home network and open the app.
2. Enter the router username and password. If the default router address does not respond, the app scans for another router.
3. Select **Save password** to sign in automatically the next time you open the app. You can save or remove the password later in **Settings**. Signing out removes the saved main-router password.

To explore without a router, use one of the demo buttons on the login screen.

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
- [Verification](docs/verification.md)
- [Security](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- Agent rules: [AGENTS.md](AGENTS.md)

## License

[MIT](LICENSE)
