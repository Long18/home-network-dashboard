# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
