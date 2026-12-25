# Huawei HG8041X6-12 endpoint inventory

Status on 2026-12-25: read-only login succeeded. The modem identified itself as `HG8041X6-12`. 83 menu pages answered. No configuration form was submitted. Page bodies used for fixtures were redacted.

| Path | Method | Auth | Kind | Purpose | Firmware | Used by |
|---|---|---|---|---|---|---|
| `/` | GET | no | read | Product name, login lock counters | Verified | Detect, login |
| `/asp/GetRandCount.asp` | POST | language cookie | read | Login token | Verified | Login |
| `/login.cgi` | POST | language cookie | session | Start admin session | Verified | Login |
| `/html/ssmp/deviceinfo/deviceinfo.asp` | GET | session | read | CPU, memory, uptime, device identity | Verified | Login check, status |
| `/frame.asp` | GET | session | read | Menu frame | Verified | Capability probe |
| `/html/bbsp/common/GetLanUserDevInfo.asp` | POST | session | read | Connected device table | Known, used by app | Devices |
| `/html/bbsp/userdevinfo/userdevinfo.asp` | GET | session | read | Host names | Verified | Devices |
| `/html/bbsp/macfilter/macfilter.asp` | GET | session | read | MAC filter | Verified | Block list |
| `/html/bbsp/qossmart/qossmart.asp` | GET | session | read | DSCP classification | Verified | QoS |
| `/html/bbsp/common/get_wan_list_ipwanstat.asp` | GET | session | read | IP WAN byte counters | Known, used by app | Traffic |
| `/html/bbsp/common/wan_list_cache_wan.asp` | GET | session | read | Internet WAN, gateway, DNS, VLAN, MTU, uptime | Verified | WAN |
| `/html/bbsp/waninfo/waninfo.asp` | GET | session | read | WAN status and LAN IPv6 | Verified | WAN |
| `/html/amp/wlaninfo/wlaninfo.asp` | GET | session | read | SSID, channel, per-SSID packet counters | Verified | Wi-Fi, SSID traffic |
| `/html/amp/wlaninfo/getassociateddeviceinfo.asp` | GET | session | read | Station signal, SNR, PHY rate | Verified | Devices, Wi-Fi |
| `/html/amp/wlanbasic/WlanGuestWifiConfig.asp` | GET | session | read | Guest SSID | Verified | Guest |
| `/html/amp/wlaninfo/easymeshTopo.asp` | GET | session | read | EasyMesh enable flag and topology rows | Verified | Mesh |
| `/html/amp/wificoverinfo/wlancoverinfo.asp` | GET | session | read | Wi-Fi cover device table | Verified, not used as live mesh map | Mesh research |
| `/html/amp/ethinfo/ethinfo.asp` | GET | session | read | LAN link, speed, error counters | Verified | Status |
| `/html/amp/opticinfo/opticinfo.asp` | GET | session | read | Link, TX, RX, voltage, temperature, bias | Verified | Status, Internet |
| `/html/bbsp/dhcpinfo/dhcpinfo.asp` | GET | session | read | DHCP pools | Verified | DHCP |
| `/html/bbsp/dhcpstatic/dhcpstatic.asp` | GET | session | read | Static reservations | Verified | DHCP |
| `/html/bbsp/firewalllevel/firewalllevelviettela2.asp` | GET | session | read | Firewall level | Verified | Firewall |
| `/html/bbsp/portmapping/portmapping.asp` | GET | session | read | Port-forward shell | Verified, short page | Firewall |
| `/html/bbsp/upnp/upnp.asp` | GET | session | read | UPnP mappings | Verified, empty this session | Firewall |
| `/html/bbsp/dmz/dmz.asp` | GET | session | read | DMZ host | Verified | Firewall |
| `/html/bbsp/alg/alg.asp` | GET | session | read | ALG toggles | Verified | Firewall |
| `/html/bbsp/parentalctrl/parentalctrlstatus.asp` | GET | session | read | Parental control on/off | Verified | Parental |
| `/html/ssmp/userlog/logview.asp` | GET | session | read | Modem user log | Verified | System log |
| `/html/bbsp/ddns/ddns.asp` | GET | session | read | DDNS | Verified | WAN |
| `/html/ssmp/sntp/sntp.asp` | GET | session | read | NTP | Verified | WAN |
| `/html/bbsp/arp/arp.asp` | GET | session | read | ARP hosts | Verified, not a destination table | Research |
| `/html/bbsp/maintenance/diagnosecommon.asp` | GET | session | read | Ping and traceroute form | Verified, not executed | Diagnostics research |

Write endpoints stay unused until the owner approves a supervised change.

Not present as a readable session, DNS, or conntrack table: destination history stays unsupported.
