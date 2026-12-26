# Product notes

Local Mac and Windows dashboard for the person who administers the home network. Latest builds come from GitHub Releases.

Capability is detected at runtime, not assumed from the model name.

## Session

- Talk to the router over the LAN only
- Log in with the owner's router account
- Keep the session cookie or ubus token in memory
- After a successful login, keep the modem username and password in the OS keychain so the next launch can sign in once. Logout clears that entry. Never write the password to settings, logs, docs, or Git
- Huawei firmware locks login after a small number of failed attempts (observed: 3). Surface remaining lock time. Post the password once as base64. Do not retry other encodings
- UI never stores the password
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
- Kick is a temporary disconnect, not a MAC block. If the firmware has no kick operation, say so
- Protect the administering machine from kick or block. Protection uses local interface MACs plus a local list, not a hardcoded address in source
- Huawei QoS: classify by IP and remark DSCP when exposed. DSCP does not guarantee higher throughput
- Only delete QoS rules this app created in the current session, unless the owner explicitly manages a named rule

## Adapters

- Huawei HG8041X6-class firmware
- OpenWrt ubus
- Anything else: Unsupported screen, no fake numbers

## UX

- Vietnamese is the default language, with an English toggle
- Sidebar pages: Overview, Whole home, Network Map, Devices, Traffic, Blocked, Parental, Guest, Wi-Fi, Internet, DHCP, Firewall, QoS, Status, Mesh, Log, Settings
- Status header with CPU, RAM, WAN rate, and uptime when those readings exist
- Light/dark/auto, collapsible sidebar, command palette, login card
- Layout follows the width of the page area: tables become labelled cards when narrow, phones get a bottom bar, and tablets a drawer
- Shared cards, rows, badges, tables, charts, and dialogs live in `ui/src/parts.tsx`; spacing and colors come from `tokens.css`
- Destructive actions need a clear confirm
- Status is text, not color alone
- Empty, error, and unsupported-capability states are visible
- CPU and uptime are shown when the Huawei status page exposes them
- RAM shows the modem memory percent when deviceinfo reports `memUsed`
- Wireless, guest, WAN, DHCP, firewall, parental, status, mesh, and system log are linked when the adapter can read those modem pages
- Wi-Fi signal and PHY link rate come from the associated-station table when that page answers
- Per-device internet traffic stays unsupported. Usage history is recorded while the app process is running; closing the window hides it. Per-SSID and per-LAN-port trends use the modem counters when those pages expose them
- EasyMesh node names stay unsupported unless a later crawl confirms the page
