use crate::error::{AppError, AppResult};
use crate::lan::{LanClient, join_url};
use crate::models::*;
use crate::parse::{norm_mac, parse_conntrack, valid_mac, wan_sample};
use serde_json::{Value, json};

pub struct OpenWrtState {
    pub client: LanClient,
    pub url: String,
    pub token: Option<String>,
    pub username: Option<String>,
    pub capabilities: Capabilities,
    pub traffic: Option<(String, u128, u64, u64)>,
}

impl OpenWrtState {
    pub fn new(url: String) -> AppResult<Self> {
        Ok(Self {
            client: LanClient::new()?,
            url,
            token: None,
            username: None,
            capabilities: Capabilities::openwrt_base(),
            traffic: None,
        })
    }

    pub async fn probe(url: &str) -> AppResult<RouterInfo> {
        let client = LanClient::new()?;
        let res = client
            .request(
                &ubus_url(url),
                reqwest::Method::POST,
                None,
                None,
                None,
                Some(&json!({"jsonrpc":"2.0","id":1,"method":"list","params":["00000000000000000000000000000000"]})),
            )
            .await?;
        if res.status >= 400 || !res.body.contains("jsonrpc") && !res.body.contains("ubus") {
            let luci = client.get(&join_url(url, "/cgi-bin/luci"), None).await.ok();
            if luci
                .as_ref()
                .map(|r| r.body.to_ascii_lowercase().contains("luci"))
                .unwrap_or(false)
            {
                return Ok(RouterInfo {
                    reachable: true,
                    provider: "openwrt".into(),
                    model: Some("OpenWrt".into()),
                    version: None,
                    url: url.into(),
                });
            }
            return Err(AppError::new(
                "NOT_OPENWRT",
                "Không nhận diện được OpenWrt ubus.",
            ));
        }
        Ok(RouterInfo {
            reachable: true,
            provider: "openwrt".into(),
            model: Some("OpenWrt".into()),
            version: None,
            url: url.into(),
        })
    }

    async fn ubus(&self, object: &str, method: &str, args: Value) -> AppResult<Value> {
        let sid = self
            .token
            .clone()
            .unwrap_or_else(|| "00000000000000000000000000000000".into());
        let res = self
            .client
            .request(
                &ubus_url(&self.url),
                reqwest::Method::POST,
                None,
                None,
                None,
                Some(&json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "call",
                    "params": [sid, object, method, args]
                })),
            )
            .await?;
        let value: Value = serde_json::from_str(&res.body)
            .map_err(|_| AppError::new("OPENWRT_BAD_RESPONSE", "ubus không trả JSON."))?;
        if let Some(err) = value.get("error") {
            return Err(AppError::new("OPENWRT_UBUS", err.to_string()));
        }
        Ok(value.get("result").cloned().unwrap_or(Value::Null))
    }

    pub async fn login(&mut self, username: &str, password: &str) -> AppResult<()> {
        let result = self
            .ubus(
                "session",
                "login",
                json!({"username": username, "password": password, "timeout": 300}),
            )
            .await?;
        let token = result
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.get("ubus_rpc_session"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::new("LOGIN_REJECTED", "OpenWrt từ chối đăng nhập."))?
            .to_string();
        self.token = Some(token);
        self.username = Some(username.into());
        self.refresh_caps().await;
        Ok(())
    }

    pub async fn logout(&mut self) {
        if self.token.is_some() {
            let _ = self.ubus("session", "destroy", json!({})).await;
        }
        self.token = None;
        self.username = None;
        self.capabilities = Capabilities::openwrt_base();
        self.traffic = None;
    }

    async fn refresh_caps(&mut self) {
        self.capabilities.devices = Cap::Available;
        self.capabilities.dhcp = if self
            .ubus("luci-rpc", "getDHCPLeases", json!({}))
            .await
            .is_ok()
        {
            Cap::Available
        } else {
            Cap::Unknown
        };
        self.capabilities.wireless = if self
            .wireless()
            .await
            .map(|w| !w.is_empty())
            .unwrap_or(false)
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.destinations = match self.destinations().await.capability {
            Cap::Available => Cap::Available,
            _ => Cap::Unsupported,
        };
        self.capabilities.wan_traffic = Cap::Available;
        self.capabilities.system_log = if self.system_log().await.is_ok() {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.port_forward = if self.port_forwards().await.is_ok() {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.firewall = if self.firewall().await.is_ok() {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.qos_sqm = if self
            .ubus("uci", "get", json!({"config":"sqm"}))
            .await
            .is_ok()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.kick = Cap::Unknown;
        self.capabilities.mac_filter = Cap::Unsupported;
        self.capabilities.qos_dscp = Cap::Unsupported;
        self.capabilities.guest = Cap::Unsupported;
        self.capabilities.parental = Cap::Unsupported;
        self.capabilities.mesh = Cap::Unsupported;
        self.capabilities.vpn = Cap::Unsupported;
        self.capabilities.firmware = Cap::Unsupported;
    }

    pub async fn devices(&self) -> AppResult<Vec<Device>> {
        let hints = self
            .ubus("luci-rpc", "getHostHints", json!({}))
            .await
            .unwrap_or(Value::Null);
        let leases = self
            .ubus("luci-rpc", "getDHCPLeases", json!({}))
            .await
            .unwrap_or(Value::Null);
        let mut devices = Vec::new();
        if let Some(map) = hints
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.as_object())
        {
            for (mac, info) in map {
                let mac = norm_mac(mac);
                if !valid_mac(&mac) {
                    continue;
                }
                let ip = info
                    .get("ipaddrs")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .or_else(|| info.get("ipv4").and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .to_string();
                let name = info
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Chưa đặt tên")
                    .to_string();
                devices.push(Device {
                    id: mac.clone(),
                    ip,
                    mac,
                    port: String::new(),
                    device_type: String::new(),
                    status: "Online".into(),
                    port_type: String::new(),
                    last_seen: String::new(),
                    name: name.clone(),
                    hostname: name,
                    ssid: None,
                    online: true,
                    blocked: false,
                    protected: false,
                    domain: String::new(),
                });
            }
        }
        if devices.is_empty()
            && let Some(list) = leases
                .as_array()
                .and_then(|a| a.get(1))
                .and_then(|v| v.get("dhcp_leases"))
                .and_then(|v| v.as_array())
        {
            for lease in list {
                let mac = norm_mac(lease.get("macaddr").and_then(|v| v.as_str()).unwrap_or(""));
                if !valid_mac(&mac) {
                    continue;
                }
                let name = lease
                    .get("hostname")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Chưa đặt tên");
                devices.push(Device {
                    id: mac.clone(),
                    ip: lease
                        .get("ipaddr")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .into(),
                    mac,
                    port: String::new(),
                    device_type: String::new(),
                    status: "Online".into(),
                    port_type: "dhcp".into(),
                    last_seen: String::new(),
                    name: name.into(),
                    hostname: name.into(),
                    ssid: None,
                    online: true,
                    blocked: false,
                    protected: false,
                    domain: String::new(),
                });
            }
        }
        if devices.is_empty() {
            return Err(AppError::new(
                "DEVICE_DATA_UNAVAILABLE",
                "OpenWrt không trả host hints hoặc DHCP leases.",
            ));
        }
        Ok(devices)
    }

    pub async fn traffic(&mut self) -> AppResult<TrafficSample> {
        let dump = self.ubus("network.interface", "dump", json!({})).await?;
        let mut sent = 0u64;
        let mut received = 0u64;
        if let Some(ifaces) = dump
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.get("interface"))
            .and_then(|v| v.as_array())
        {
            for iface in ifaces {
                let name = iface
                    .get("interface")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if name.contains("wan") {
                    sent += iface
                        .pointer("/stats/tx_bytes")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    received += iface
                        .pointer("/stats/rx_bytes")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                }
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let sample = wan_sample("OpenWrt WAN", sent, received, now, self.traffic.as_ref());
        self.traffic = Some(("OpenWrt WAN".into(), now, sent, received));
        Ok(sample)
    }

    pub async fn destinations(&self) -> Destinations {
        if let Ok(file) = self
            .ubus("file", "read", json!({"path": "/proc/net/nf_conntrack"}))
            .await
            && let Some(body) = file
                .as_array()
                .and_then(|a| a.get(1))
                .and_then(|v| v.get("data"))
                .and_then(|v| v.as_str())
        {
            return Destinations {
                capability: Cap::Available,
                source: Some("nf_conntrack".into()),
                items: parse_conntrack(body),
                message: None,
            };
        }
        Destinations {
            capability: Cap::Unsupported,
            source: None,
            items: vec![],
            message: Some(
                "OpenWrt không cho đọc conntrack/nlbw. Destinations = Unsupported.".into(),
            ),
        }
    }

    pub async fn wireless(&self) -> AppResult<Vec<WirelessRadio>> {
        let dump = self.ubus("network.wireless", "status", json!({})).await?;
        let mut radios = Vec::new();
        if let Some(map) = dump
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.as_object())
        {
            for (id, radio) in map {
                let ssid = radio
                    .pointer("/interfaces/0/config/ssid")
                    .and_then(|v| v.as_str())
                    .unwrap_or(id)
                    .to_string();
                let enabled = !radio
                    .get("disabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                radios.push(WirelessRadio {
                    id: id.clone(),
                    ssid,
                    enabled,
                    channel: radio
                        .pointer("/config/channel")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32),
                    encryption: radio
                        .pointer("/interfaces/0/config/encryption")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                });
            }
        }
        Ok(radios)
    }

    pub async fn dhcp(&self) -> AppResult<Vec<DhcpLease>> {
        let leases = self.ubus("luci-rpc", "getDHCPLeases", json!({})).await?;
        let mut out = Vec::new();
        if let Some(list) = leases
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.get("dhcp_leases"))
            .and_then(|v| v.as_array())
        {
            for lease in list {
                out.push(DhcpLease {
                    mac: norm_mac(lease.get("macaddr").and_then(|v| v.as_str()).unwrap_or("")),
                    ip: lease
                        .get("ipaddr")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .into(),
                    hostname: lease
                        .get("hostname")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .into(),
                    expires: lease.get("expires").and_then(|v| v.as_u64()),
                });
            }
        }
        Ok(out)
    }

    pub async fn firewall(&self) -> AppResult<Vec<FirewallRule>> {
        let uci = self
            .ubus("uci", "get", json!({"config":"firewall"}))
            .await?;
        let mut out = Vec::new();
        if let Some(values) = uci
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.get("values"))
            .and_then(|v| v.as_object())
        {
            for (name, item) in values {
                if item.get(".type").and_then(|v| v.as_str()) == Some("rule") {
                    out.push(FirewallRule {
                        name: item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(name)
                            .into(),
                        target: item
                            .get("target")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .into(),
                        enabled: item.get("enabled").and_then(|v| v.as_str()) != Some("0"),
                    });
                }
            }
        }
        Ok(out)
    }

    pub async fn port_forwards(&self) -> AppResult<Vec<PortForward>> {
        let uci = self
            .ubus("uci", "get", json!({"config":"firewall"}))
            .await?;
        let mut out = Vec::new();
        if let Some(values) = uci
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.get("values"))
            .and_then(|v| v.as_object())
        {
            for (name, item) in values {
                if item.get(".type").and_then(|v| v.as_str()) == Some("redirect") {
                    out.push(PortForward {
                        name: item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(name)
                            .into(),
                        proto: item
                            .get("proto")
                            .and_then(|v| v.as_str())
                            .unwrap_or("tcp")
                            .into(),
                        src_dport: item
                            .get("src_dport")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .into(),
                        dest_ip: item
                            .get("dest_ip")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .into(),
                        dest_port: item
                            .get("dest_port")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .into(),
                        enabled: item.get("enabled").and_then(|v| v.as_str()) != Some("0"),
                    });
                }
            }
        }
        Ok(out)
    }

    pub async fn system(&self) -> AppResult<SystemStatus> {
        let info = self.ubus("system", "info", json!({})).await?;
        let row = info.as_array().and_then(|a| a.get(1)).unwrap_or(&info);
        Ok(SystemStatus {
            cpu_percent: None,
            uptime_secs: row.get("uptime").and_then(|v| v.as_u64()),
            memory_percent: None,
            memory_used_kb: row
                .pointer("/memory/total")
                .and_then(|v| v.as_u64())
                .zip(row.pointer("/memory/free").and_then(|v| v.as_u64()))
                .map(|(total, free)| total.saturating_sub(free) / 1024),
            memory_total_kb: row
                .pointer("/memory/total")
                .and_then(|v| v.as_u64())
                .map(|n| n / 1024),
            ..SystemStatus::default()
        })
    }

    pub async fn wan(&self) -> AppResult<WanStatus> {
        let dump = self.ubus("network.interface", "dump", json!({})).await?;
        let mut ip = None;
        let mut dns = None;
        if let Some(ifaces) = dump
            .as_array()
            .and_then(|a| a.get(1))
            .and_then(|v| v.get("interface"))
            .and_then(|v| v.as_array())
        {
            for iface in ifaces {
                let name = iface
                    .get("interface")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !name.contains("wan") {
                    continue;
                }
                if ip.is_none() {
                    ip = iface
                        .pointer("/ipv4-address/0/address")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                }
                if dns.is_none() {
                    dns = iface
                        .get("dns-server")
                        .and_then(|v| v.as_array())
                        .map(|rows| {
                            rows.iter()
                                .filter_map(|v| v.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .filter(|s| !s.is_empty());
                }
            }
        }
        Ok(WanStatus {
            connected: ip.is_some(),
            ip,
            gateway: None,
            dns,
            ddns: None,
            ntp: None,
            mode: None,
            vlan: None,
            mtu: None,
            uptime_secs: None,
            ipv6: None,
            ipv6_dns: None,
        })
    }

    pub async fn system_log(&self) -> AppResult<Vec<String>> {
        let log = self
            .ubus("luci-rpc", "getSystemLog", json!({}))
            .await
            .or(self
                .ubus("log", "read", json!({"lines": 80, "stream": false}))
                .await)?;
        let text = log
            .as_array()
            .and_then(|a| a.get(1))
            .map(|v| v.to_string())
            .unwrap_or_default();
        Ok(text.lines().take(80).map(|s| s.to_string()).collect())
    }

    pub async fn kick(&mut self, mac: &str, protected: &[String]) -> AppResult<()> {
        let mac = norm_mac(mac);
        if protected.iter().any(|m| m == &mac) {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị kick.",
            ));
        }
        if let Ok(devices) = self.devices().await
            && devices
                .iter()
                .any(|d| d.mac == mac && crate::lan::is_host_identity(&d.mac, &d.ip))
        {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị kick.",
            ));
        }
        let radios = self.wireless().await.unwrap_or_default();
        for radio in radios {
            let obj = format!("hostapd.{}", radio.id);
            if self
                .ubus(
                    &obj,
                    "del_client",
                    json!({"addr": mac, "reason": 5, "deauth": true, "ban_time": 0}),
                )
                .await
                .is_ok()
            {
                self.capabilities.kick = Cap::Available;
                return Ok(());
            }
        }
        self.capabilities.kick = Cap::Unsupported;
        Err(AppError::new(
            "KICK_UNSUPPORTED",
            "OpenWrt không lộ hostapd del_client.",
        ))
    }
}

fn ubus_url(base: &str) -> String {
    join_url(base, "/ubus")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ubus_path() {
        assert_eq!(ubus_url("http://192.168.1.1"), "http://192.168.1.1/ubus");
    }
}
