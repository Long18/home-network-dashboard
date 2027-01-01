# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.0] - 2027-01-01

- Redesign the whole interface: a centred dock with six pages replaces the sidebar with seventeen
- Open router and device details in a dialog instead of a side panel
- Add Modern, Space, and TUI styles, five colours, blur, and window opacity
- Copy any reading by pressing it, and open a device from every place it appears
- Keep a refused change on screen with the router's reason
- Search devices behind every router, and show their rates on the map
- New app icon
- Notify when a device joins for the first time, and when the internet drops for more than 40 seconds
- Watch a device, such as a camera, and get a notification when it drops and when it returns
- Measure the connection every minute and say whether trouble is at home, on the line, or at the provider, with a report to copy
- Show a QR code guests scan to join a Wi-Fi network
- Block a device during chosen hours and days
- English by default, with every message from the router side translated; Vietnamese stays in Settings
- Add a button that sends a test notification

### Removed

- Disconnect on Huawei modems. It only removed the device from the list and never dropped it

### Fixed

- The app no longer freezes when the modem session expires during a reading
- A blocked device that the modem forgot stays in the list and can be unblocked
- The modem log shows the log instead of menu code
- Both bands of a Wi-Fi network are listed, with their real security name
- Wi-Fi download and upload were swapped
- Devices show the Wi-Fi network they are on, and nameless ones show their address
- The guest network is found by its number, whatever its name is
- Notifications are delivered on current macOS
- QoS priority works on the HG8041X6-12, can be removed after a restart, and leaves QoS as it was
- The app notices when another sign-in takes the modem session, and signs in again by itself
- The MAC filter goes off again after the last blocked device is released
- Show the status bar icon, and bring the hidden window back from the Dock on macOS

## [1.0.1] - 2026-12-26

- Hide console windows on Windows and reuse local network addresses to speed up loading
- Prevent overlapping periodic refreshes and pause them while the window is hidden

## [1.0.0] - 2026-12-26

- First stable release with a redesigned responsive interface
- Combine Huawei, OpenWrt, and ZTE H196A routers into a whole-home network map
- Automatically scan for routers when adding one; only username and password are needed
- Save or forget passwords in the native macOS Keychain or Windows Credential Manager
- Prefetch data for all available tabs after signing in
- Improve in-app updates and automatic restart on macOS and Windows

## [0.3.0] - 2026-12-25

- Restore the full sidebar and live Huawei pages after the React rewrite
- Filter Devices by online or offline, then multi-select to disconnect or block
- Record WAN, SSID, and LAN-port trends while the process is running; closing the window hides the app
- Remember a successful modem login in the OS keychain and restore it on the next launch
- Install a newer GitHub Release from Settings, then relaunch

## [0.2.0] - 2026-12-25

- Replace the full-page UI with a React shell, Vietnamese default, and eight destinations
- Keep modem sessions locked across overlapping reads and clear an expired Huawei session
- Record WAN samples while the app is open and show gaps instead of inventing history
- Show per-SSID counters only when wlaninfo exposes stPacketInfo
- Add join/leave events, optic and signal alerts, and a four-step network diagnosis
- Stop showing demo WAN, optic, and guest readings when no live session exists

## [0.1.1] - 2026-12-25

- Serialize macOS release jobs and create the GitHub Release once so both Mac targets and SHA256SUMS can finish
- Skip Apple codesign when APPLE_CERTIFICATE is empty so unsigned Mac bundles can finish
- Refuse Huawei allowlist writes, surface login lock time, and sample OpenWrt WAN counters after warmup
- Show Destinations as Unsupported unless conntrack, DNS, or a session table is readable
- Keep OpenWrt capability screens visible, including Unsupported states
- Fall back to the GitHub Releases page when the update API returns 403
- Read host MACs via `/sbin/ifconfig` and leave Demo after logout
- Show Huawei CPU, uptime, wireless, guest, WAN, optical, firewall, parental, and log pages when the modem exposes them
- Read Huawei memory percent, Internet WAN IP/DNS, Wi-Fi station signal, and Ethernet port status from the live status pages

## [0.1.0] - 2026-12-24

- Tauri 2 desktop app for Mac and Windows
- Huawei and OpenWrt adapters with capability degrade
- Device list, MAC block, kick, WAN traffic, QoS DSCP where the firmware allows it
- Destinations only when conntrack, DNS, or a session table is readable
- In-app update check against GitHub Releases
- GitHub Actions CI and tagged Mac/Windows release workflow
