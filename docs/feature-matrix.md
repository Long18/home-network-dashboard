# Feature matrix

Compared against the app, UniWRT / UnTangled, and a read-only crawl of this HG8041X6-12 on 2026-12-25.

| Feature | App | Router | Notes |
|---|---|---|---|
| Internet and WAN address | Implemented | Verified | IP, gateway, DNS, mode, VLAN, MTU, uptime |
| LAN IPv6 and IPv6 DNS | Implemented | Verified | Prefer a global address over `fe80::` |
| CPU, memory, uptime, hardware, software, ONT state | Implemented | Verified | `deviceinfo.asp` |
| LAN port byte counters | Implemented | Verified | `LANStats` on `ethinfo.asp` |
| Connected devices, rename, block | Implemented | Verified | Multi-select plus online/offline filter; block stays confirmed. A blocked device stays on Wi-Fi |
| Disconnect a device | Unsupported on Huawei | No effect | The command only removes the row from the list |
| QoS priority for a device | Implemented | Verified | Added and removed on the HG8041X6-12; speed under load not measured |
| Wi-Fi SSID, channel, station signal, SNR | Implemented | Verified | Passwords are never shown |
| WAN upload and download rate | Implemented | Known | From WAN byte counters |
| Per-SSID traffic | Implemented | Verified | `stPacketInfo` on `wlaninfo.asp`; includes local traffic, excludes wired clients. Trend uses the same counters |
| LAN port traffic trend | Implemented | Verified | From `LANStats` byte counters; per port, not per device |
| Usage history, alerts, diagnosis | Implemented | Local | WAN, SSID, and LAN-port trends for 24h / 7d / 30d; closing the window hides the app so recording continues |
| Fiber RX, TX, temperature, voltage, bias | Implemented | Verified | `opticinfo.asp` |
| LAN ports and error counters | Implemented | Verified | `ethinfo.asp` |
| Guest, parental, DHCP, firewall, ALG, DMZ, QoS read | Implemented | Verified | New writes stay off |
| EasyMesh | Implemented | Verified | Enable flag and topology row count |
| Data used per range | Implemented | Local estimate | Sums recorded WAN rates; gaps are not counted |
| Destinations and websites | Unsupported on Huawei | No session or DNS table found | ARP is not browsing history. The Traffic page lists and searches them when an adapter reports conntrack or DNS |
| Per-device internet rate | Unsupported on Huawei | Huawei firmware does not provide it | ZTE H196A reports per-client rates in the device dialog |
| Whole-home monitoring | Implemented | ZTE verified | Secondary ZTE H196A, Huawei, OpenWrt, or ping-only routers; read-only topology and devices merged by MAC |
| New device, lost internet, and watched device notifications | Implemented | Local | Sent by the app while it runs. Watching covers devices on the main router |
| Connection quality and place of trouble | Implemented | Local | Pings the router, the provider's first router, and 1.1.1.1 |
| Guest Wi-Fi QR code | Implemented | Not read | The owner types the password; the router is not asked |
| Blocking hours | Implemented | Verified | Runs in the app, not on the router. Block, unblock at the end, and removal tried on the HG8041X6-12 |
| VPN, Smart Queue, ad blocking | Unsupported | Needs OpenWrt | This ONT cannot run OpenWrt |
| Root, firmware unlock, config upload | Not done | Research repos describe these | Out of scope |

Reference projects that need OpenWrt packages are not features of this modem.
