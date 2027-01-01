# Product notes

Local Mac and Windows dashboard for the person who administers the home network. Latest builds come from GitHub Releases.

Capability is detected at runtime, not assumed from the model name.

## Session

- Talk to the router over the LAN only
- Outside the LAN the app reaches GitHub for updates and a connectivity check page when the owner runs the network check, and pings 1.1.1.1 and the provider's first router once a minute unless that is turned off in Settings
- Log in with the owner's router account
- Keep the session cookie or ubus token in memory
- After a successful login, keep the modem username and password in the OS keychain so the next launch can sign in once. Logout clears that entry. Never write the password to settings, logs, docs, or Git
- Huawei firmware locks login after a small number of failed attempts (observed: 3). Surface remaining lock time. Post the password once as base64. Do not retry other encodings
- The modem keeps one admin session. When another sign-in takes it, the app says so and tries again at most every five minutes with the password held in memory. A refused password is dropped, so the app never locks the modem
- UI never stores the password
- A Wi-Fi password typed for a guest QR code is kept in the OS keychain under that network name, and can be forgotten from the same dialog
- Check GitHub Releases for a newer version. An installed build can download the matching asset, verify SHA256SUMS.txt, replace itself, and relaunch

## Reads

- Device list: name, IP, MAC, port type, online/offline
- Huawei status: CPU percent, memory percent, and uptime when deviceinfo exposes them
- Huawei wireless SSIDs, associated station signal and PHY link rate, Ethernet port link/speed, guest SSID, DHCP pools, static reservations, firewall level, parental on/off, Internet WAN IP/gateway/DNS, DDNS, NTP, optical power, DMZ, and the user log page when those pages answer
- Huawei MAC filter: enabled flag, allowlist vs denylist, current entries
- Huawei QoS state and classification rules
- WAN byte counters, sampled over time to estimate upload/download Mbps
- Destinations only from conntrack, DNS, or a session table the adapter can read
- Per-device internet rate from Huawei firmware is not usable. Do not show fake rates. Wi-Fi PHY link rate may appear when the station table exposes it

## Writes

Every mutation needs confirmation, then a read-back of router state.

- Block / unblock by MAC when Huawei filter is in denylist mode
- If the filter is in allowlist mode, refuse the change. Do not flip the modem to denylist
- Blocking keeps the device on Wi-Fi. When the last entry goes, the app turns the MAC filter off
- Kick is a temporary disconnect, not a MAC block. If the firmware has no kick operation, say so. The HG8041X6-12 has none: its command only removes the row from the device list
- Protect the administering machine from kick or block. Protection uses local interface MACs plus a local list, not a hardcoded address in source
- Huawei QoS: classify by IP and remark DSCP when exposed. DSCP does not guarantee higher throughput
- Only delete QoS rules this app created, unless the owner explicitly manages a named rule. The app remembers its rules between launches and checks a rule is still its own before deleting. If it turned QoS on, it turns QoS off after its last rule

- Blocking hours: saving them is the confirmation. The app blocks and unblocks at those times while it runs, keeps the read-back, and only lifts a block it made itself. Protected devices are refused. After a failure it waits five minutes

## Adapters

- Huawei HG8041X6-class firmware
- OpenWrt ubus
- Anything else: Unsupported screen, no fake numbers

## UX

- English is the default language, with Vietnamese in Settings. The Rust side writes messages in Vietnamese and `ui/src/lib/english.json` translates them; a Rust test fails when one is missing
- Six pages on a centred dock: Overview, Network, Devices, Traffic, Router, Settings. `⌘1` to `⌘6` open them, `⌘K` searches pages, devices, and parts of the router
- Router holds everything the main router reports, in parts: Status, Internet, Wi-Fi (with guest and mesh), DHCP, Security (firewall, port forwarding, DMZ, ALG, parental), QoS, Log. A part shows only when the router can answer it
- No sidebar or side panel. Device and router details open in a dialog in the middle of the window, and one device has the same dialog everywhere
- Everything hangs on one centre line: title, column, map, and dock. Cards go from four columns to two to one
- Everything on screen can be used: a reading copies its value, a name opens its details. Buttons have hover, press, focus, working, and blocked states, and a blocked one says why
- Three styles (Modern, Space, TUI), five colours, light/dark/auto, blur, and window opacity. Text keeps a backing when the window is clear
- On the network map a solid line is a cable and a dashed line is Wi-Fi
- Icons come from `@mdi/js` at build time. None are drawn or stored here
- Code: `ui/src/design` (tokens, shared look, styles), `components`, `pages`, and `lib`
- Destructive actions need a clear confirm
- Status is text, not color alone
- Empty, error, and unsupported-capability states are visible
- CPU and uptime are shown when the Huawei status page exposes them
- RAM shows the modem memory percent when deviceinfo reports `memUsed`
- Wireless, guest, WAN, DHCP, firewall, parental, status, mesh, and system log are linked when the adapter can read those modem pages
- Wi-Fi signal and PHY link rate come from the associated-station table when that page answers
- Per-device internet traffic stays unsupported. Usage history is recorded while the app process is running; closing the window hides it. Per-SSID and per-LAN-port trends use the modem counters when those pages expose them
- EasyMesh node names stay unsupported unless a later crawl confirms the page
