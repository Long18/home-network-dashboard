# Verification

What was tried on 2027-01-01, and how. "Modem" means the real HG8041X6-12 (V5R022C10S530), driven through the real app window and Rust backend on macOS. "Browser" means the built UI with mock answers. Nothing here was checked on Windows.

| Feature | Result | Evidence |
|---|---|---|
| Sign in, sign out | Works | Modem, 4.5 to 5 s |
| Overview, status, LAN ports, WAN, fiber | Works | Modem |
| Devices, search, filters, network per device | Works | Modem, 33 devices |
| Wi-Fi networks, stations, guest network | Works | Modem, after fixing the missing bands and guest lookup |
| DHCP, firewall, DMZ, ALG, port forwarding, parental, EasyMesh, QoS reading | Works | Modem |
| Modem log | Works | Modem, after fixing the parser |
| Live rate, history, SSID and LAN trends | Works | Modem; the swapped SSID direction was fixed from the page's own field names and is covered by a test |
| Destinations | Not available | This firmware has no session, DNS, or conntrack table |
| Block and unblock | Works | Modem, on a phone that was offline at the start |
| Unblock a device the modem forgot | Works | Modem, after a fix |
| Disconnect | Partly checked | The modem accepted it for a blocked, offline device. Not tried on one in use |
| Blocking hours | Works | Modem: blocked after about 8 s, lifted at the end, lifted on removal |
| Protected devices | Works | Modem: block and hours are both refused |
| QoS priority | Browser only | Writing it turns QoS on for the whole house |
| Alert for a watched device | Works | Modem, in the app after 64 s |
| New device and lost internet | Unit tests only | The rules are tested; neither event was caused on purpose |
| System notification | Not confirmed | macOS refused permission while the screen was locked. Settings has a test button |
| Network check | Works | Modem |
| Connection quality | Works | Real pings to the router, provider, and 1.1.1.1 |
| Wi-Fi QR code | Works | Browser; macOS decoded the code to the right network and password |
| Saved passwords | In-memory store only | Save, read, and forget. The OS keychain code did not change except for the Wi-Fi entry |
| Scan, add, read, and remove a ping-only router | Works | Modem network |
| Add a ZTE, Huawei, or OpenWrt router with a password | Browser only | No such second router answered on this network |
| Nickname, icon, watch, settings, search | Works | Browser; nickname and watch also on the modem |
| English and Vietnamese | Works | Every page read on the modem and in both demos. A Rust test requires English for every message |
| Huawei and OpenWrt demos | Works | Real app |
| Update check | Works | Real GitHub answer |
| Install an update | Not tried | A development build refuses; needs a newer release |
| Status bar menu, reopening from the Dock | Not tried by hand | Needs an unlocked screen |
| Styles, sizes, button states | Works | Browser: three styles at three widths, 36 kinds of button |
