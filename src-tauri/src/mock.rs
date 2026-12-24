use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::parse::norm_mac;

pub struct MockState {
    pub kind: String,
    pub authenticated: bool,
    pub username: Option<String>,
    pub devices: Vec<Device>,
    pub blocked: Vec<String>,
    pub qos: QosState,
    pub traffic_tick: u64,
}

impl MockState {
    pub fn huawei() -> Self {
        Self::new("mock-huawei")
    }

    pub fn openwrt() -> Self {
        let mut s = Self::new("mock-openwrt");
        s.devices[0].port_type = "wifi".into();
        s.devices[0].ssid = Some("Home".into());
        s
    }

    fn new(kind: &str) -> Self {
        Self {
            kind: kind.into(),
            authenticated: false,
            username: None,
            devices: vec![
                demo_device(
                    "02:00:00:00:00:01",
                    "192.0.2.10",
                    "lab-pc",
                    "ETH",
                    true,
                    None,
                ),
                demo_device(
                    "02:00:00:00:00:02",
                    "192.0.2.11",
                    "lab-phone",
                    "WIFI",
                    true,
                    Some("Home"),
                ),
                demo_device(
                    "02:00:00:00:00:03",
                    "192.0.2.12",
                    "lab-tv",
                    "ETH",
                    false,
                    None,
                ),
                demo_device(
                    "02:00:00:00:00:04",
                    "192.0.2.13",
                    "MacBook-Pro",
                    "WIFI",
                    true,
                    Some("Home"),
                ),
                demo_device(
                    "02:00:00:00:00:05",
                    "192.0.2.14",
                    "iPhone-15",
                    "WIFI",
                    true,
                    Some("Home"),
                ),
                demo_device(
                    "02:00:00:00:00:06",
                    "192.0.2.15",
                    "Kitchen-Camera",
                    "WIFI",
                    true,
                    Some("Home"),
                ),
                demo_device(
                    "02:00:00:00:00:07",
                    "192.0.2.16",
                    "Office-Printer",
                    "ETH",
                    true,
                    None,
                ),
                demo_device(
                    "02:00:00:00:00:08",
                    "192.0.2.17",
                    "Guest-Pixel",
                    "WIFI",
                    true,
                    Some("Guest"),
                ),
                demo_device(
                    "02:00:00:00:00:09",
                    "192.0.2.18",
                    "Living-TV",
                    "WIFI",
                    true,
                    Some("Home"),
                ),
                demo_device(
                    "02:00:00:00:00:0a",
                    "192.0.2.19",
                    "Home-NAS",
                    "ETH",
                    true,
                    None,
                ),
            ],
            blocked: vec![],
            qos: QosState {
                enabled: false,
                cfg_mode: "COMMON".into(),
                rules: vec![],
                managed_macs: vec![],
                device_rate_limit: false,
                ip_classification: true,
            },
            traffic_tick: 0,
        }
    }

    pub fn capabilities(&self) -> Capabilities {
        if self.kind == "mock-openwrt" {
            let mut c = Capabilities::openwrt_base();
            c.devices = Cap::Available;
            c.kick = Cap::Available;
            c.wan_traffic = Cap::Available;
            c.destinations = Cap::Available;
            c.wireless = Cap::Available;
            c.dhcp = Cap::Available;
            c.firewall = Cap::Available;
            c.port_forward = Cap::Available;
            c.system_log = Cap::Available;
            c.qos_sqm = Cap::Available;
            c.mac_filter = Cap::Unsupported;
            c.qos_dscp = Cap::Unsupported;
            c
        } else {
            let mut c = Capabilities::huawei_base();
            c.kick = Cap::Available;
            c.destinations = Cap::Unsupported;
            c.wireless = Cap::Available;
            c.dhcp = Cap::Available;
            c.parental = Cap::Available;
            c.firewall = Cap::Available;
            c.guest = Cap::Available;
            c.port_forward = Cap::Available;
            c.wan_traffic = Cap::Available;
            c.system_log = Cap::Available;
            c.mesh = Cap::Available;
            c
        }
    }

    pub fn login(&mut self, username: &str, password: &str) -> AppResult<()> {
        if username.is_empty() || password.is_empty() {
            return Err(AppError::new(
                "VALIDATION_ERROR",
                "Nhập tài khoản và mật khẩu.",
            ));
        }
        if password == "wrong" {
            return Err(AppError::new(
                "LOGIN_REJECTED",
                "Sai tài khoản hoặc mật khẩu demo.",
            ));
        }
        self.authenticated = true;
        self.username = Some(username.into());
        Ok(())
    }

    pub fn devices(&self) -> AppResult<Vec<Device>> {
        self.require()?;
        Ok(self
            .devices
            .iter()
            .cloned()
            .map(|mut d| {
                d.blocked = self.blocked.contains(&d.mac);
                d
            })
            .collect())
    }

    pub fn mac_filter(&self) -> AppResult<MacFilter> {
        self.require()?;
        if self.kind == "mock-openwrt" {
            return Err(AppError::new(
                "UNSUPPORTED",
                "OpenWrt mock không có MAC filter Huawei.",
            ));
        }
        Ok(MacFilter {
            enabled: !self.blocked.is_empty(),
            mode: Some("blacklist".into()),
            entries: self
                .blocked
                .iter()
                .map(|mac| MacFilterEntry {
                    domain: format!("InternetGatewayDevice.X_HW_Security.MacFilter.{mac}"),
                    mac: mac.clone(),
                    alias: String::new(),
                })
                .collect(),
        })
    }

    pub fn set_block(&mut self, mac: &str, block: bool, protected: &[String]) -> AppResult<bool> {
        self.require()?;
        let mac = norm_mac(mac);
        if block && protected.contains(&mac) {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị chặn.",
            ));
        }
        if block
            && self
                .devices
                .iter()
                .any(|d| d.mac == mac && crate::lan::is_host_identity(&d.mac, &d.ip))
        {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị chặn.",
            ));
        }
        if self.kind == "mock-openwrt" {
            return Err(AppError::new(
                "UNSUPPORTED",
                "MAC filter không có trên OpenWrt mock.",
            ));
        }
        if block && !self.blocked.contains(&mac) {
            self.blocked.push(mac.clone());
        }
        if !block {
            self.blocked.retain(|m| m != &mac);
        }
        Ok(self.blocked.contains(&mac))
    }

    pub fn kick(&mut self, mac: &str, protected: &[String]) -> AppResult<()> {
        self.require()?;
        let mac = norm_mac(mac);
        if protected.contains(&mac) {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị kick.",
            ));
        }
        if self
            .devices
            .iter()
            .any(|d| d.mac == mac && crate::lan::is_host_identity(&d.mac, &d.ip))
        {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị kick.",
            ));
        }
        if let Some(dev) = self.devices.iter_mut().find(|d| d.mac == mac) {
            dev.online = false;
            dev.status = "Offline".into();
            Ok(())
        } else {
            Err(AppError::new("DEVICE_NOT_FOUND", "Không thấy thiết bị."))
        }
    }

    pub fn traffic(&mut self) -> AppResult<TrafficSample> {
        self.require()?;
        self.traffic_tick += 1;
        let warmup = self.traffic_tick < 2;
        Ok(TrafficSample {
            kind: if self.kind == "mock-openwrt" {
                "OpenWrt WAN".into()
            } else {
                "PPPoE".into()
            },
            upload_mbps: if warmup {
                None
            } else {
                Some(1.1 + ((self.traffic_tick % 5) as f64) * 0.15)
            },
            download_mbps: if warmup {
                None
            } else {
                Some(7.2 + ((self.traffic_tick % 7) as f64) * 0.35)
            },
            warmup,
            window_seconds: if warmup { None } else { Some(2.0) },
            sent: 1000 * self.traffic_tick,
            received: 4000 * self.traffic_tick,
        })
    }

    pub fn destinations(&self) -> AppResult<Destinations> {
        self.require()?;
        if self.kind == "mock-huawei" {
            return Ok(Destinations {
                capability: Cap::Unsupported,
                source: None,
                items: vec![],
                message: Some(
                    "Firmware không lộ bảng phiên, DNS hoặc conntrack. Destinations = Unsupported."
                        .into(),
                ),
            });
        }
        Ok(Destinations {
            capability: Cap::Available,
            source: Some("fixture".into()),
            items: vec![
                Destination {
                    host: "example.com".into(),
                    ip: "203.0.113.10".into(),
                    device: Some("192.0.2.10".into()),
                    proto: Some("tcp".into()),
                },
                Destination {
                    host: "dns.example".into(),
                    ip: "198.51.100.20".into(),
                    device: Some("192.0.2.11".into()),
                    proto: Some("udp".into()),
                },
            ],
            message: None,
        })
    }

    fn require(&self) -> AppResult<()> {
        if self.authenticated {
            Ok(())
        } else {
            Err(AppError::new("UNAUTHENTICATED", "Cần đăng nhập."))
        }
    }
}

fn demo_device(
    mac: &str,
    ip: &str,
    name: &str,
    port: &str,
    online: bool,
    ssid: Option<&str>,
) -> Device {
    Device {
        id: mac.into(),
        ip: ip.into(),
        mac: mac.into(),
        port: port.into(),
        device_type: "demo".into(),
        status: if online {
            "Online".into()
        } else {
            "Offline".into()
        },
        port_type: port.into(),
        last_seen: String::new(),
        name: name.into(),
        hostname: name.into(),
        ssid: ssid.map(str::to_string),
        online,
        blocked: false,
        protected: false,
        domain: format!("InternetGatewayDevice.LANDevice.1.Hosts.Host.{mac}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_login_lists_devices() {
        let mut mock = MockState::huawei();
        mock.login("demo", "demo").unwrap();
        let devices = mock.devices().unwrap();
        assert_eq!(devices.len(), 10);
        assert!(devices.iter().any(|d| d.mac == "02:00:00:00:00:01"));
        let dest = mock.destinations().unwrap();
        assert_eq!(dest.capability, Cap::Unsupported);
        assert!(dest.items.is_empty());
        let mut ow = MockState::openwrt();
        ow.login("demo", "demo").unwrap();
        let dest = ow.destinations().unwrap();
        assert_eq!(dest.capability, Cap::Available);
        assert!(!dest.items.is_empty());
    }
}
