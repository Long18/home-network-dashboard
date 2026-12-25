# Huawei HG8041X6-12 endpoint inventory

Status on 2026-12-25: the modem answered at `https://192.168.1.1` and identified itself as `HG8041X6-12`. One admin login was attempted with the account in `.env` and was rejected. The public login page still showed `LoginTimes = 0` and `LockLeftTime = 0`. No further login was attempted.

The rows below are the pages the app already reads. They are **not** a fresh crawl of this firmware. A row stays unverified until a successful read-only login.

| Path | Method | Auth | Kind | Purpose | Firmware this session | Used by |
|---|---|---|---|---|---|---|
| `/` | GET | no | read | Product name, login lock counters | Verified, no login | Detect, login |
| `/asp/GetRandCount.asp` | POST | language cookie | read | Login token | Not retried after the rejected login | Login |
| `/login.cgi` | POST | language cookie | session | Start admin session | Rejected once | Login |
| `/logout.cgi?RequestFile=html/logout.html` | POST | session | session | End admin session | Unverified | Logout |
| `/frame.asp` | GET | session | read | Menu frame | Unverified | Login, capability probe |
| `/html/bbsp/common/GetLanUserDevInfo.asp` | POST | session | read | Connected device table | Unverified | Devices, DHCP clients |
| `/html/bbsp/userdevinfo/userdevinfo.asp` | GET | session | read | Host names | Unverified | Devices |
| `/html/bbsp/macfilter/macfilter.asp` | GET | session | read | MAC filter mode and entries | Unverified | Block list |
| `/html/bbsp/macfilter/add.cgi` | POST | session | write | Add denylist entry | Not called | Block |
| `/html/bbsp/macfilter/del.cgi` | POST | session | write | Remove denylist entry | Not called | Unblock |
| `/html/bbsp/macfilter/set.cgi` | POST | session | write | Enable denylist | Not called | Block |
| `/html/bbsp/qossmart/qossmart.asp` | GET | session | read | DSCP classification | Unverified | QoS |
| `/html/bbsp/qossmart/add.cgi` | POST | session | write | Add DSCP rule | Not called | QoS |
| `/html/bbsp/qossmart/del.cgi` | POST | session | write | Delete app-created rule | Not called | QoS |
| `/html/bbsp/common/get_wan_list_ipwanstat.asp` | GET | session | read | IP WAN byte counters | Unverified | Traffic |
| `/html/bbsp/common/get_wan_list_pppwanstat.asp` | GET | session | read | PPPoE WAN byte counters | Unverified | Traffic |
| `/html/bbsp/common/wan_list_cache_wan.asp` | GET | session | read | Internet WAN address, gateway, DNS | Unverified | WAN |
| `/html/bbsp/waninfo/waninfo.asp` | GET | session | read | WAN status page | Unverified | WAN |
| `/html/bbsp/wan/wan.asp` | GET | session | read | WAN configuration page | Unverified | WAN |
| `/html/ssmp/deviceinfo/deviceinfo.asp` | GET | session | read | CPU, memory, uptime | Unverified | Overview, status |
| `/html/amp/wlaninfo/wlaninfo.asp` | GET | session | read | SSID, channel, security | Unverified | Wi-Fi |
| `/html/amp/wlaninfo/getassociateddeviceinfo.asp` | GET | session | read | Wi-Fi station signal and PHY rate | Unverified | Devices, Wi-Fi |
| `/html/amp/wlanbasic/WlanGuestWifiConfig.asp` | GET | session | read | Guest SSID | Unverified | Guest |
| `/html/amp/wlaninfo/easymeshTopo.asp` | GET | session | read | EasyMesh page presence | Unverified | Mesh |
| `/html/amp/ethinfo/ethinfo.asp` | GET | session | read | Ethernet port link and speed | Unverified | Status |
| `/html/amp/opticinfo/opticinfo.asp` | GET | session | read | Optical link, TX, RX, temperature | Unverified | Status |
| `/html/bbsp/dhcpinfo/dhcpinfo.asp` | GET | session | read | DHCP pools | Unverified | DHCP |
| `/html/bbsp/dhcpstatic/dhcpstatic.asp` | GET | session | read | Static reservations | Unverified | DHCP |
| `/html/bbsp/firewalllevel/firewalllevelviettela2.asp` | GET | session | read | Firewall level | Unverified | Firewall |
| `/html/bbsp/portmapping/portmapping.asp` | GET | session | read | Port forwards | Unverified | Firewall |
| `/html/bbsp/upnp/upnp.asp` | GET | session | read | UPnP mappings | Unverified | Firewall |
| `/html/bbsp/dmz/dmz.asp` | GET | session | read | DMZ host | Unverified | Firewall |
| `/html/bbsp/parentalctrl/parentalctrlstatus.asp` | GET | session | read | Parental control on/off | Unverified | Parental |
| `/html/ssmp/userlog/logview.asp` | GET | session | read | Modem user log | Unverified | System log |
| `/html/bbsp/ddns/ddns.asp` | GET | session | read | DDNS | Unverified | WAN |
| `/html/ssmp/sntp/sntp.asp` | GET | session | read | NTP servers | Unverified | WAN |

Write endpoints stay unused until the owner approves a supervised change on the modem.

Pages still to confirm after a successful login: EasyMesh topology contents, IPv6, LAN address, DHCP lease time, port error counters, per-SSID byte counters, and any session or DNS table.
