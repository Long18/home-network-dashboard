# Feature matrix

Compared against the app, UniWRT / UnTangled, and what this Huawei firmware is known to expose. Modem rows marked unverified were not re-read on 2026-12-25 because admin login was rejected once.

| Feature | App | Router | Plan |
|---|---|---|---|
| Internet and WAN address | Partial | Supported, unverified | Keep and show source |
| CPU, memory, uptime | Implemented | Supported, unverified | Keep |
| Connected devices | Implemented | Supported, unverified | Keep |
| Wi-Fi SSID, channel, station signal | Implemented | Supported, unverified | Keep |
| WAN upload and download rate | Implemented | Supported, unverified | Keep |
| Per-SSID traffic | Missing | Likely, from `wlaninfo.asp` counters | Confirm after login |
| Usage history | Missing | App records samples while open | Implement locally |
| Alerts and device join/leave | Missing | Derived from repeated reads | Implement |
| Step diagnosis | Missing | Local checks plus modem reads | Implement |
| Destinations and websites | Unsupported unless a table exists | Not shown by current firmware notes | Stay unsupported with the reason |
| Per-device internet rate | Unsupported | Firmware does not provide it | Stay unsupported |
| VPN, Smart Queue, ad blocking | Unsupported | Needs an OpenWrt router | Defer |
| Guest, firewall, port forward, DMZ, QoS read | Partial | Supported, unverified | Keep read-only until confirmed |
| New configuration writes | Not added | Needs a supervised test | Keep disabled |

Reference projects that need OpenWrt packages are not features of this modem.
