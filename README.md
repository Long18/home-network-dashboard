# Home Network Dashboard

Local app to inspect and manage a home modem from Mac and Windows. Latest builds will ship on [GitHub Releases](https://github.com/Long18/home-network-dashboard/releases). There is no release yet.

## Status

This repository is an open-source scaffold. The current local prototype is a Node connector plus a browser dashboard; it stays off GitHub. The next product is a Rust rewrite for Mac and Windows. Desktop UI (Tauri, native GUI, or CLI) is not chosen yet.

## What it is for

- See devices on the home network
- Block or unblock a device by MAC, with confirmation
- Temporarily disconnect a device when the firmware supports it
- Protect the machine that runs the app from kick or block
- Read WAN traffic from modem counters
- Apply QoS DSCP marking when the firmware exposes it

Firmware limits stay honest: DSCP is not a per-device Mbps cap. The app must not invent numbers the modem does not provide.

## Download

Until the first Rust release, there is nothing to install from this repo. Watch Releases for Mac and Windows artifacts.

## Develop

Rust is not in the tree yet. After the rewrite, this section will list `cargo` commands.

Do not commit modem passwords, cookies, MAC addresses, or the local prototype files listed in `.gitignore`.

## Docs

- [Product notes](docs/product.md)
- [Decisions](docs/decisions.md)
- [Security](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- Agent rules: [AGENTS.md](AGENTS.md)

## License

[MIT](LICENSE)
