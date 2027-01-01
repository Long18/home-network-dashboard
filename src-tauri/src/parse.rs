use crate::models::{
    Destination, Device, DhcpLease, FirewallRule, LoginLock, MacFilter, MacFilterEntry,
    PortForward, QosRule, QosState, SystemStatus, TrafficSample, WirelessRadio,
};
use regex::Regex;
use std::sync::OnceLock;

fn re(pat: &'static str) -> Regex {
    Regex::new(pat).expect("static regex")
}

pub fn decode_js(s: &str) -> String {
    let mut out = String::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X')
            && let Ok(v) = u8::from_str_radix(&s[i + 2..i + 4], 16)
        {
            out.push(v as char);
            i += 4;
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

pub fn js_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote = None;
    for ch in s.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == ',' => {
                out.push(decode_js(cur.trim()));
                cur.clear();
            }
            None => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(decode_js(cur.trim()));
    }
    out
}

pub fn valid_mac(mac: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| re(r"(?i)^([0-9a-f]{2}:){5}[0-9a-f]{2}$"))
        .is_match(mac)
}

pub fn norm_mac(mac: &str) -> String {
    mac.trim().to_lowercase().replace('-', ":")
}

/// Byte offsets that stay on UTF-8 boundaries when slicing modem pages.
pub fn char_window(body: &str, start: usize, end: usize) -> &str {
    let mut start = start.min(body.len());
    let mut end = end.min(body.len()).max(start);
    while start > 0 && !body.is_char_boundary(start) {
        start -= 1;
    }
    while end < body.len() && !body.is_char_boundary(end) {
        end += 1;
    }
    &body[start..end]
}

pub fn valid_ipv4(ip: &str) -> bool {
    let parts: Vec<_> = ip.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| p.parse::<u8>().is_ok() && (p == &"0" || !p.starts_with('0') || p.len() == 1))
}

pub fn parse_login_page(body: &str) -> LoginLock {
    let num = |k: &str| -> u32 {
        let pat = format!(r"var {k}\s*=\s*'([^']*)'");
        Regex::new(&pat)
            .ok()
            .and_then(|r| r.captures(body))
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0)
    };
    let lock_after = num("errloginlockNum");
    LoginLock {
        fail_stat: num("FailStat"),
        login_times: num("LoginTimes"),
        lock_left: num("LockLeftTime"),
        lock_after: if lock_after == 0 { 3 } else { lock_after },
    }
}

pub fn parse_product(body: &str) -> (Option<String>, Option<String>) {
    let grab = |k: &str| {
        let pat = format!(r"{k}\s*=\s*'([^']+)");
        Regex::new(&pat)
            .ok()
            .and_then(|r| r.captures(body))
            .map(|c| decode_js(&c[1]))
    };
    (grab("ProductName"), grab("APPVersion"))
}

pub fn looks_like_huawei(body: &str) -> bool {
    body.contains("ProductName") || body.contains("login.cgi") || body.contains("txt_Password")
}

pub fn parse_devices(body: &str) -> Vec<Device> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| re(r"new USERDevice\(([^)]*)\)"));
    let mut out = Vec::new();
    for cap in re.captures_iter(body) {
        let a = js_args(&cap[1]);
        if a.len() < 10 {
            continue;
        }
        let status = a[6].clone();
        out.push(Device {
            id: a[0].clone(),
            ip: a[1].clone(),
            mac: norm_mac(&a[2]),
            port: a[3].clone(),
            device_type: a[5].clone(),
            status: status.clone(),
            port_type: a[7].clone(),
            last_seen: a[8].clone(),
            name: if !a[9].is_empty() {
                a[9].clone()
            } else {
                a.get(13)
                    .cloned()
                    .unwrap_or_else(|| "Unknown device".into())
            },
            hostname: String::new(),
            ssid: None,
            online: status.eq_ignore_ascii_case("online"),
            blocked: false,
            protected: false,
            domain: a[0].clone(),
        });
    }
    out
}

pub fn poor_name(name: &str) -> bool {
    let s = name.trim();
    s.is_empty()
        || matches!(
            s.to_ascii_lowercase().as_str(),
            "unknown" | "unknown device" | "--" | "-" | "n/a"
        )
        || valid_mac(&norm_mac(s))
}

pub fn page_token(body: &str) -> Option<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| {
        re(r#"(?is)<input\b[^>]*(?:id=["']hwonttoken["']|name=["']onttoken["'])[^>]*>"#)
    });
    let input = re.find(body)?.as_str();
    static V: OnceLock<Regex> = OnceLock::new();
    let vr = V
        .get_or_init(|| Regex::new(r#"(?i)\bvalue=["']([0-9a-f]{64})["']"#).expect("static regex"));
    vr.captures(input).map(|c| c[1].to_string())
}

pub fn parse_mac_filter(body: &str) -> MacFilter {
    let enabled = body
        .split("var enableFilter")
        .nth(1)
        .and_then(|s| s.split('\'').nth(1))
        .unwrap_or("");
    let mode_raw = body
        .split("var Mode")
        .nth(1)
        .and_then(|s| s.split('\'').nth(1))
        .unwrap_or("");
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| re(r"new stMacFilter\(([^)]*)\)"));
    let mut entries = Vec::new();
    for cap in re.captures_iter(body) {
        let a = js_args(&cap[1]);
        if a.len() >= 2 && a[0].starts_with("InternetGatewayDevice.") && valid_mac(&a[1]) {
            entries.push(MacFilterEntry {
                domain: a[0].clone(),
                mac: norm_mac(&a[1]),
                alias: a.get(2).cloned().unwrap_or_default(),
            });
        }
    }
    MacFilter {
        enabled: enabled == "1",
        mode: match mode_raw {
            "1" => Some("whitelist".into()),
            "0" => Some("blacklist".into()),
            _ => None,
        },
        entries,
    }
}

pub fn mac_filter_valid(body: &str) -> bool {
    let f = parse_mac_filter(body);
    page_token(body).is_some() && f.mode.is_some()
}

pub fn parse_qos(body: &str) -> QosState {
    static EN: OnceLock<Regex> = OnceLock::new();
    let en = EN.get_or_init(|| {
        re(r#"var QosSmartEnable\s*=\s*new Array\(new QosSmartEnableInfo\("[^"]+","([01])"\)"#)
    });
    let enabled = en.captures(body).map(|c| &c[1] == "1").unwrap_or(false);
    let cfg_mode = body
        .split("var CfgModeWord")
        .nth(1)
        .and_then(|s| s.split('\'').nth(1))
        .unwrap_or("")
        .to_string();
    let mut rules = Vec::new();
    if let Some(list) = body.split("var QosSmartList").nth(1) {
        static RR: OnceLock<Regex> = OnceLock::new();
        let rr = RR.get_or_init(|| re(r"new QosSmartItem\(([^)]*)\)"));
        for cap in rr.captures_iter(list) {
            let a = js_args(&cap[1]);
            // The page's own code builds empty items too.
            if a.len() >= 17 && !(a[0].is_empty() && a[5].is_empty()) {
                rules.push(QosRule {
                    domain: a[0].clone(),
                    name: a[2].clone(),
                    dest_ip: a[3].clone(),
                    dest_mask: a[4].clone(),
                    source_ip: a[5].clone(),
                    source_mask: a[6].clone(),
                    dscp: a[12].clone(),
                });
            }
        }
    }
    QosState {
        enabled,
        cfg_mode,
        rules,
        managed_macs: vec![],
        device_rate_limit: false,
        ip_classification: body.contains("_SourceIP") && body.contains("x.SourceIP"),
    }
}

#[derive(Debug, Clone)]
pub struct WanCounter {
    pub sent: u64,
    pub received: u64,
}

pub fn parse_wan_counters(body: &str) -> Vec<WanCounter> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| re(r#"new WaninfoStats\("([^"]+)"\s*,\s*"(\d+)"\s*,\s*"(\d+)""#));
    re.captures_iter(body)
        .filter_map(|c| {
            Some(WanCounter {
                sent: c[2].parse().ok()?,
                received: c[3].parse().ok()?,
            })
        })
        .collect()
}

pub fn counter_delta(current: u64, previous: u64) -> Option<u64> {
    if current >= previous {
        return Some(current - previous);
    }
    if previous > 3_800_000_000 {
        Some(current.wrapping_add(4_294_967_296).wrapping_sub(previous))
    } else {
        None
    }
}

pub fn mbps(bytes: u64, seconds: f64) -> f64 {
    ((bytes as f64) * 8.0 / seconds / 1_000_000.0 * 1000.0).round() / 1000.0
}

pub fn wan_sample(
    kind: &str,
    sent: u64,
    received: u64,
    now_ms: u128,
    prev: Option<&(String, u128, u64, u64)>,
) -> TrafficSample {
    let mut sample = TrafficSample {
        kind: kind.into(),
        upload_mbps: None,
        download_mbps: None,
        warmup: true,
        window_seconds: None,
        sent,
        received,
    };
    if let Some((prev_kind, prev_at, prev_sent, prev_received)) = prev
        && prev_kind == kind
        && now_ms > *prev_at
    {
        let seconds = (now_ms - *prev_at) as f64 / 1000.0;
        if (0.5..=60.0).contains(&seconds)
            && let (Some(up), Some(down)) = (
                counter_delta(sent, *prev_sent),
                counter_delta(received, *prev_received),
            )
        {
            sample.upload_mbps = Some(mbps(up, seconds));
            sample.download_mbps = Some(mbps(down, seconds));
            sample.window_seconds = Some((seconds * 10.0).round() / 10.0);
            sample.warmup = false;
        }
    }
    sample
}

pub fn filter_marks_blocked(filter: &MacFilter, mac: &str) -> bool {
    filter.enabled
        && filter.mode.as_deref() == Some("blacklist")
        && filter.entries.iter().any(|e| e.mac == mac)
}

/// Marks the blocked devices, and adds back those the modem no longer lists, so they can be unblocked.
pub fn with_blocked(mut devices: Vec<Device>, filter: Option<&MacFilter>) -> Vec<Device> {
    let Some(filter) = filter else {
        return devices;
    };
    for d in &mut devices {
        d.blocked = filter_marks_blocked(filter, &d.mac);
    }
    for entry in &filter.entries {
        if filter_marks_blocked(filter, &entry.mac) && !devices.iter().any(|d| d.mac == entry.mac) {
            devices.push(Device {
                mac: entry.mac.clone(),
                name: entry.alias.clone(),
                blocked: true,
                ..Device::default()
            });
        }
    }
    devices
}

pub fn parse_conntrack(body: &str) -> Vec<Destination> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| re(r"(?i)\b(tcp|udp|icmp)\b.*?\bsrc=([0-9.]+).*?\bdst=([0-9.]+)"));
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for cap in re.captures_iter(body) {
        let dst = cap[3].to_string();
        if !seen.insert(dst.clone()) {
            continue;
        }
        out.push(Destination {
            host: dst.clone(),
            ip: dst,
            device: Some(cap[2].to_string()),
            proto: Some(cap[1].to_lowercase()),
        });
    }
    out
}

pub fn destination_source(body: &str) -> Option<&'static str> {
    if !parse_conntrack(body).is_empty() {
        return Some("conntrack");
    }
    let lower = body.to_ascii_lowercase();
    let session = lower.contains("nf_conntrack")
        || lower.contains("natsession")
        || lower.contains("session table")
        || (body.contains("src=") && body.contains("dst="));
    if session && !parse_session_destinations(body).is_empty() {
        return Some("session");
    }
    let dns = lower.contains("dnsquery") || lower.contains("dns_query") || lower.contains("qname");
    if dns && !parse_dns_hosts(body).is_empty() {
        return Some("dns");
    }
    None
}

pub fn parse_system(body: &str) -> SystemStatus {
    let cpu = Regex::new(r#"var cpuUsed\s*=\s*['"](\d+)\s*%['"]"#)
        .ok()
        .and_then(|r| r.captures(body))
        .and_then(|c| c[1].parse().ok());
    let uptime = Regex::new(r#"var dev_uptime\s*=\s*['"](\d+)['"]"#)
        .ok()
        .and_then(|r| {
            r.captures_iter(body)
                .find_map(|c| c[1].parse::<u64>().ok().filter(|n| *n > 0))
        });
    let memory_percent = Regex::new(r#"var memUsed\s*=\s*['"](\d+)\s*%['"]"#)
        .ok()
        .and_then(|r| r.captures(body))
        .and_then(|c| c[1].parse().ok());
    let mut status = SystemStatus {
        cpu_percent: cpu,
        uptime_secs: uptime,
        memory_percent,
        memory_used_kb: None,
        memory_total_kb: None,
        ..SystemStatus::default()
    };
    fill_identity(body, &mut status);
    status
}

fn first_ctor(body: &str, name: &str) -> Option<Vec<String>> {
    let re = Regex::new(&format!(r"new {name}\(([^)]*)\)")).ok()?;
    re.captures(body).map(|c| js_args(&c[1]))
}

fn fill_identity(body: &str, status: &mut SystemStatus) {
    let body = decode_js(body);
    if let Some(a) = first_ctor(&body, "stDeviceInfo").filter(|a| a.len() >= 7) {
        status.serial = nonempty(&a[1]);
        status.hardware_version = nonempty(&a[2]);
        status.software_version = nonempty(&a[3]);
        status.vendor = nonempty(&a[5]);
        status.release_time = nonempty(&a[6]);
    }
    if let Some(a) = first_ctor(&body, "ONTInfo").filter(|a| a.len() >= 3) {
        status.ont_id = nonempty(&a[1]);
        status.ont_status = nonempty(&a[2]);
    }
    status.pon_mode = Regex::new(r"var ontPonMode\s*=\s*'([^']+)'")
        .ok()
        .and_then(|r| r.captures(&body))
        .and_then(|c| nonempty(&c[1]));
}

fn nonempty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub fn parse_internet_wan(body: &str) -> Option<(String, Option<String>, Option<String>)> {
    let body = decode_js(body);
    let re = Regex::new(r"new WanPPP\(([^)]*)\)").ok()?;
    for cap in re.captures_iter(&body) {
        let a = js_args(&cap[1]);
        if a.len() < 19 {
            continue;
        }
        let internet = [
            &a[8],
            a.get(27).unwrap_or(&String::new()),
            a.get(28).unwrap_or(&String::new()),
        ]
        .iter()
        .any(|s| s.to_ascii_uppercase().contains("INTERNET"));
        if !internet || !valid_ipv4(&a[14]) || a[14].starts_with("192.168.") || a[14] == "0.0.0.0" {
            continue;
        }
        let gateway = valid_ipv4(&a[15]).then(|| a[15].clone());
        let dns: Vec<_> = [a.get(18), a.get(19)]
            .into_iter()
            .flatten()
            .flat_map(|s| s.split([',', ' ']))
            .map(str::trim)
            .filter(|s| valid_ipv4(s))
            .map(str::to_string)
            .collect();
        return Some((
            a[14].clone(),
            gateway,
            (!dns.is_empty()).then(|| dns.join(", ")),
        ));
    }
    None
}

pub fn parse_wlan_stations(body: &str) -> Vec<crate::models::WlanStation> {
    let body = decode_js(body);
    let mut out = Vec::new();
    for cap in Regex::new(r"new stAssociatedDevice\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(&body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 6 || !valid_mac(&a[1]) {
            continue;
        }
        out.push(crate::models::WlanStation {
            mac: norm_mac(&a[1]),
            rx_rate: a[3].parse().ok(),
            tx_rate: a[4].parse().ok(),
            rssi: a[5].parse().ok(),
            noise: a.get(6).and_then(|v| v.parse().ok()),
            snr: a.get(7).and_then(|v| v.parse().ok()),
            mode: a.get(9).filter(|v| !v.is_empty()).cloned(),
        });
    }
    out
}

pub fn parse_eth_ports(body: &str) -> Vec<crate::models::EthPort> {
    let mut out = Vec::new();
    let port_re = Regex::new(r"LANPort\.(\d+)").expect("static regex");
    for cap in Regex::new(r"new GEInfo\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 4 {
            continue;
        }
        let Some(port) = port_re.captures(&a[0]).and_then(|c| c[1].parse().ok()) else {
            continue;
        };
        let duplex = match a[1].as_str() {
            "1" => "Full-duplex",
            "0" => "Half-duplex",
            _ => "--",
        };
        let speed = match a[2].as_str() {
            "0" => "10 Mbit/s",
            "1" => "100 Mbit/s",
            "2" => "1000 Mbit/s",
            "3" => "2500 Mbit/s",
            _ => "--",
        };
        let errors = eth_errors(body, port);
        let bytes = lan_bytes(body, port);
        out.push(crate::models::EthPort {
            port,
            duplex: duplex.into(),
            speed: if a[3] == "1" {
                speed.into()
            } else {
                "--".into()
            },
            link: if a[3] == "1" {
                "Up".into()
            } else {
                "Down".into()
            },
            rx_errors: errors.0,
            tx_errors: errors.1,
            rx_bytes: bytes.0,
            tx_bytes: bytes.1,
        });
    }
    out
}

fn lan_bytes(body: &str, port: u32) -> (Option<u64>, Option<u64>) {
    for cap in Regex::new(r"new LANStats\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 11 || !a[0].contains(&format!("LANPort.{port}")) {
            continue;
        }
        return (pair_u64(&a, 9, 10), pair_u64(&a, 3, 4));
    }
    (None, None)
}

fn pair_u64(args: &[String], lo: usize, hi: usize) -> Option<u64> {
    let low = args.get(lo)?.parse::<u64>().ok()?;
    let high = args.get(hi)?.parse::<u64>().ok()?;
    Some(low.saturating_add(high << 32))
}

fn eth_errors(body: &str, port: u32) -> (Option<u64>, Option<u64>) {
    for cap in Regex::new(r"new IncorrectStats\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 11 || !a[0].contains(&format!("LANPort.{port}")) {
            continue;
        }
        let sum = |from: usize, to: usize| {
            a[from..to]
                .iter()
                .filter_map(|v| v.parse::<u64>().ok())
                .sum::<u64>()
        };
        return (Some(sum(1, 9)), a[10].parse().ok());
    }
    (None, None)
}

pub fn parse_ssid_traffic(body: &str) -> Vec<crate::models::SsidTraffic> {
    let mut names = std::collections::BTreeMap::new();
    let radios = parse_wlan(body);
    for radio in &radios {
        if let Some(index) = wlan_index(&radio.id) {
            // One name on two bands would otherwise mix two counters in the history.
            let twice = radios.iter().filter(|r| r.ssid == radio.ssid).count() > 1;
            let name = match radio.channel {
                Some(channel) if twice => {
                    format!(
                        "{} {}",
                        radio.ssid,
                        if channel > 14 { "5 GHz" } else { "2.4 GHz" }
                    )
                }
                _ => radio.ssid.clone(),
            };
            names.insert(index, name);
        }
    }
    let mut out = Vec::new();
    for cap in Regex::new(r"new stPacketInfo\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 5 {
            continue;
        }
        let Some(index) = wlan_index(&a[0]) else {
            continue;
        };
        // The modem counts from its own side: what it sent is what the devices downloaded.
        let Ok(received) = a[1].parse::<u64>() else {
            continue;
        };
        let Ok(sent) = a[3].parse::<u64>() else {
            continue;
        };
        out.push(crate::models::SsidTraffic {
            index,
            ssid: names
                .get(&index)
                .cloned()
                .unwrap_or_else(|| format!("WLAN{index}")),
            sent,
            received,
            upload_mbps: None,
            download_mbps: None,
        });
    }
    out
}

fn wlan_index(id: &str) -> Option<u32> {
    let re = Regex::new(r"(?i)(?:WLANConfiguration|WLAN)\.?(\d+)").ok()?;
    re.captures(id)?.get(1)?.as_str().parse().ok()
}

/// The modem uses the names of the standards. People know the other ones.
fn security_name(beacon: &str) -> Option<String> {
    Some(
        match beacon {
            "" => return None,
            "11i" => "WPA2",
            "WPAand11i" => "WPA/WPA2",
            "WPA3" => "WPA3",
            "WPA2/WPA3" | "11iandWPA3" => "WPA2/WPA3",
            "None" | "Basic" => "Open",
            other => other,
        }
        .into(),
    )
}

/// Network numbers and names, as in the port name `SSID5`.
pub fn wlan_names(body: &str) -> std::collections::BTreeMap<u32, String> {
    parse_wlan(body)
        .into_iter()
        .filter_map(|r| Some((wlan_index(&r.id)?, r.ssid)))
        .collect()
}

pub fn parse_wlan(body: &str) -> Vec<WirelessRadio> {
    let mut out = Vec::new();
    for cap in Regex::new(r"new stWlan\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 14 {
            continue;
        }
        let ssid = a[3].clone();
        if ssid.is_empty() {
            continue;
        }
        let enabled = !matches!(
            a[1].to_ascii_lowercase().as_str(),
            "0" | "false" | "disable" | "disabled" | "off"
        );
        out.push(WirelessRadio {
            id: if a[0].is_empty() {
                ssid.clone()
            } else {
                a[0].clone()
            },
            ssid,
            enabled,
            channel: a[13].parse().ok(),
            encryption: security_name(&a[4]),
        });
    }
    out
}

pub fn parse_dhcp_pools(body: &str) -> Vec<DhcpLease> {
    let mut out = Vec::new();
    for cap in Regex::new(r"new MainDhcpInfo\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 4 {
            continue;
        }
        out.push(DhcpLease {
            mac: String::new(),
            ip: format!("{} – {}", a[2], a[3]),
            hostname: "DHCP pool".into(),
            expires: None,
        });
    }
    out
}

pub fn parse_static_dhcp(body: &str) -> Vec<DhcpLease> {
    let mut out = Vec::new();
    for cap in Regex::new(r"new stDhcp\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 4 || !valid_mac(&norm_mac(&a[3])) || !valid_ipv4(&a[2]) {
            continue;
        }
        out.push(DhcpLease {
            mac: norm_mac(&a[3]),
            ip: a[2].clone(),
            hostname: "Reserved".into(),
            expires: None,
        });
    }
    out
}

pub fn parse_upnp_maps(body: &str) -> Vec<PortForward> {
    let mut out = Vec::new();
    for cap in Regex::new(r"new stUpnpPortMapping\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 7 {
            continue;
        }
        out.push(PortForward {
            name: a.get(7).cloned().unwrap_or_else(|| "UPnP".into()),
            proto: a[5].clone(),
            src_dport: a[3].clone(),
            dest_ip: a[6].clone(),
            dest_port: a[4].clone(),
            enabled: !matches!(a[0].as_str(), "0" | "false"),
        });
    }
    out
}

pub struct OpticReading {
    pub link: String,
    pub tx: String,
    pub rx: String,
    pub temperature: String,
    pub voltage: Option<String>,
    pub bias: Option<String>,
}

pub fn parse_optic(body: &str) -> Option<OpticReading> {
    let body = decode_js(body);
    let cap = Regex::new(r"new stOpticInfo\(([^)]*)\)")
        .ok()?
        .captures(&body)?;
    let a = js_args(&cap[1]);
    if a.len() < 6 {
        return None;
    }
    Some(OpticReading {
        link: a[1].clone(),
        tx: a[2].trim().to_string(),
        rx: a[3].trim().to_string(),
        temperature: a[5].trim().to_string(),
        voltage: a
            .get(4)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
        bias: a
            .get(6)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
    })
}

pub fn parse_wan_detail(body: &str) -> (Option<String>, Option<u32>, Option<u32>, Option<u64>) {
    let body = decode_js(body);
    let Some(cap) = Regex::new(r"new WanPPP\(([^)]*)\)").ok().and_then(|re| {
        re.captures_iter(&body).find(|c| {
            let a = js_args(&c[1]);
            a.get(27)
                .is_some_and(|s| s.to_ascii_uppercase().contains("INTERNET"))
        })
    }) else {
        return (None, None, None, None);
    };
    let a = js_args(&cap[1]);
    (
        a.get(13).filter(|v| !v.is_empty()).cloned(),
        a.get(23).and_then(|v| v.parse().ok()),
        a.get(37).and_then(|v| v.parse().ok()),
        a.get(40).and_then(|v| v.parse().ok()),
    )
}

pub fn parse_ipv6(body: &str) -> Option<String> {
    let body = decode_js(body);
    let mut link_local = None;
    for cap in Regex::new(r"new Br0IPv6AddrClass\(([^)]*)\)")
        .ok()?
        .captures_iter(&body)
    {
        let a = js_args(&cap[1]);
        let Some(addr) = a.get(2).filter(|v| v.contains(':') && *v != "::") else {
            continue;
        };
        if addr.to_ascii_lowercase().starts_with("fe80:") {
            link_local.get_or_insert_with(|| addr.clone());
        } else {
            return Some(addr.clone());
        }
    }
    link_local
}

pub fn parse_ipv6_dns(body: &str) -> Option<String> {
    let body = decode_js(body);
    let start = body.find("new IPv6DNSConfigClass(")?;
    let chunk = body.get(start..)?.split(')').next()?;
    let quote = if chunk.contains('"') { '"' } else { '\'' };
    let dns = chunk.rsplit(quote).nth(1)?;
    dns.contains(':')
        .then(|| dns.replace("%2c", ",").replace("%2C", ","))
}

pub fn parse_mesh(body: &str) -> (bool, u32) {
    let enabled = Regex::new(r#"emEnableValue\s*=\s*['"]?(\d+)"#)
        .ok()
        .and_then(|re| re.captures(body))
        .is_some_and(|c| &c[1] != "0");
    let aps = Regex::new(r"new StEasymeshInfo\(")
        .ok()
        .map(|re| re.find_iter(body).count() as u32)
        .unwrap_or(0);
    (enabled, aps)
}

pub fn parse_alg(body: &str) -> Vec<crate::models::AlgToggle> {
    let Some(cap) = Regex::new(r"new stAlg\(([^)]*)\)")
        .ok()
        .and_then(|re| re.captures(body))
    else {
        return vec![];
    };
    let a = js_args(&cap[1]);
    let names = [
        "FTP", "TFTP", "H323", "PPTP", "L2TP", "IPSec", "SIP", "RTSP", "RTCP",
    ];
    names
        .iter()
        .enumerate()
        .filter_map(|(i, name)| {
            a.get(i + 1).map(|v| crate::models::AlgToggle {
                name: (*name).into(),
                enabled: !matches!(v.as_str(), "0" | "false" | "off"),
            })
        })
        .collect()
}

/// The page lists which network numbers are for guests, whatever their names are.
pub fn parse_guest_ssid(body: &str) -> Option<(String, bool)> {
    static ROW: OnceLock<Regex> = OnceLock::new();
    let row = ROW.get_or_init(|| re(r"new stGuestWifi\(([^)]*)\)"));
    let guests: Vec<u32> = row
        .captures_iter(body)
        .filter_map(|c| js_args(&c[1]).get(1)?.parse().ok())
        .collect();
    static WLAN: OnceLock<Regex> = OnceLock::new();
    let wlan = WLAN.get_or_init(|| re(r"new stWlan\(([^)]*)\)"));
    let by_number = wlan.captures_iter(body).find_map(|c| {
        let a = js_args(&c[1]);
        let index = wlan_index(a.first()?)?;
        (guests.contains(&index) && !a.get(3)?.is_empty()).then(|| (a[3].clone(), a[2] == "1"))
    });
    by_number.or_else(|| {
        parse_wlan(body)
            .into_iter()
            .find(|r| r.ssid.to_ascii_lowercase().contains("guest"))
            .map(|r| (r.ssid, r.enabled))
    })
}

/// Internet WAN is up when a public address is present. Do not search the page
/// for "connected": "Disconnected" contains that word, and other WAN rows can
/// say Disconnected while the internet session is up.
pub fn wan_link_up(ip: Option<&str>) -> bool {
    ip.is_some_and(|ip| valid_ipv4(ip) && ip != "0.0.0.0" && !ip.starts_with("192.168."))
}

pub fn parse_wan_ip(body: &str) -> Option<String> {
    let body = decode_js(body);
    let body = body.as_str();
    let re = Regex::new(
        r#"(?:ExternalIPAddress|IPv4IPAddress|wanIp|WANIPAddress)\s*={1,3}\s*['"](\d{1,3}(?:\.\d{1,3}){3})['"]"#,
    )
    .ok()?;
    let mut fallback = None;
    for cap in re.captures_iter(body) {
        let ip = cap[1].to_string();
        if ip == "0.0.0.0" || !valid_ipv4(&ip) {
            continue;
        }
        let at = cap.get(0)?.start();
        let window = char_window(body, at.saturating_sub(500), at + 240);
        if window.contains("INTERNET") {
            return Some(ip);
        }
        if fallback.is_none() {
            fallback = Some(ip);
        }
    }
    fallback
}

pub fn parse_wan_dns(body: &str) -> Option<String> {
    let body = decode_js(body);
    let re = Regex::new(r#"DNSServers\s*={1,3}\s*['"]([^'"]+)['"]"#).ok()?;
    re.captures_iter(&body).find_map(|c| {
        let dns = c[1].to_string();
        dns.split([',', ' ']).any(valid_ipv4).then_some(dns)
    })
}

pub fn parse_ddns(body: &str) -> Option<(bool, String)> {
    let cap = Regex::new(r"new stDdns\(([^)]*)\)").ok()?.captures(body)?;
    let a = js_args(&cap[1]);
    if a.len() < 3 {
        return None;
    }
    Some((!matches!(a[1].as_str(), "0" | "" | "false"), a[2].clone()))
}

pub fn parse_ntp(body: &str) -> Option<String> {
    let cap = Regex::new(r"new stTimeInfo\(([^)]*)\)")
        .ok()?
        .captures(body)?;
    let a = js_args(&cap[1]);
    let servers: Vec<_> = a
        .into_iter()
        .skip(2)
        .take(4)
        .filter(|v| v.contains('.') && !v.starts_with("InternetGatewayDevice"))
        .collect();
    (!servers.is_empty()).then(|| servers.join(", "))
}

pub fn parse_dmz_host(body: &str) -> Option<String> {
    let cap = Regex::new(r"new stDMZInfo\(([^)]*)\)")
        .ok()?
        .captures(body)?;
    let a = js_args(&cap[1]);
    a.into_iter().find(|v| valid_ipv4(v))
}

/// Newest first. The page fills its text box from a script, so the box itself is empty.
pub fn parse_log_lines(body: &str) -> Vec<String> {
    static BOX: OnceLock<Regex> = OnceLock::new();
    static DATED: OnceLock<Regex> = OnceLock::new();
    let script = BOX.get_or_init(|| re(r#"logarea["']\)\.value\s*=\s*'([^']*)'"#));
    let dated = DATED.get_or_init(|| re(r"^\d{4}-\d{2}-\d{2}\s"));
    let text = match script.captures(body) {
        Some(c) => decode_js(&c[1]),
        None => body
            .split_once("<textarea")
            .and_then(|(_, rest)| rest.split_once('>'))
            .and_then(|(_, rest)| rest.split_once("</textarea>"))
            .map(|(inner, _)| decode_js(inner))
            .unwrap_or_default(),
    };
    // The lines before the log name the modem and its serial number.
    let mut lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| dated.is_match(l))
        .map(Into::into)
        .collect();
    lines.reverse();
    lines.truncate(500);
    lines
}

pub fn parse_parental_enabled(body: &str) -> Option<bool> {
    let re = Regex::new(r"var parentCtrlEnable\s*=\s*'([^']*)'").ok()?;
    let value = re.captures(body)?.get(1)?.as_str();
    Some(matches!(value, "1" | "true" | "TRUE" | "Enable"))
}

pub fn parse_firewall_level(body: &str) -> Option<FirewallRule> {
    let re = Regex::new(
        r#"(?:var\s+)?(?:FltsecLevel|firewallLevel|WebDisplayLevel|FltsecLevelx)\s*=\s*['"]?([A-Za-z0-9_-]+)"#,
    )
    .ok()?;
    let level = re.captures(body)?.get(1)?.as_str().to_string();
    if level.is_empty() {
        return None;
    }
    Some(FirewallRule {
        name: "Firewall level".into(),
        target: level,
        enabled: true,
    })
}

pub fn parse_port_maps(body: &str) -> Vec<PortForward> {
    let mut out = Vec::new();
    for cap in Regex::new(r"new (?:stPortMap|PortMapping|stPortMapping)\(([^)]*)\)")
        .expect("static regex")
        .captures_iter(body)
    {
        let a = js_args(&cap[1]);
        if a.len() < 4 {
            continue;
        }
        out.push(PortForward {
            name: a.first().cloned().unwrap_or_default(),
            proto: a.get(1).cloned().unwrap_or_default(),
            src_dport: a.get(2).cloned().unwrap_or_default(),
            dest_ip: a.get(3).cloned().unwrap_or_default(),
            dest_port: a.get(4).cloned().unwrap_or_default(),
            enabled: true,
        });
    }
    out
}

pub fn parse_destination_source(body: &str) -> Vec<Destination> {
    match destination_source(body) {
        Some("conntrack") => parse_conntrack(body),
        Some("session") => parse_session_destinations(body),
        Some("dns") => parse_dns_hosts(body),
        _ => vec![],
    }
}

fn parse_session_destinations(body: &str) -> Vec<Destination> {
    let conntrack = parse_conntrack(body);
    if !conntrack.is_empty() {
        return conntrack;
    }
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| re(r"(?i)\bsrc=([0-9.]+).*?\bdst=([0-9.]+)"));
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for cap in re.captures_iter(body) {
        let dst = cap[2].to_string();
        if !seen.insert(dst.clone()) {
            continue;
        }
        out.push(Destination {
            host: dst.clone(),
            ip: dst,
            device: Some(cap[1].to_string()),
            proto: None,
        });
    }
    out
}

fn parse_dns_hosts(body: &str) -> Vec<Destination> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| re(r"(?i)\b((?:[a-z0-9-]+\.)+[a-z]{2,})\b"));
    let mut items = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for cap in re.captures_iter(body) {
        let host = cap[1].to_lowercase();
        if host.ends_with(".asp")
            || host.ends_with(".js")
            || host.ends_with(".css")
            || host.contains("huawei")
        {
            continue;
        }
        if seen.insert(host.clone()) {
            items.push(Destination {
                host: host.clone(),
                ip: String::new(),
                device: None,
                proto: None,
            });
        }
        if items.len() >= 200 {
            break;
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICES: &str = include_str!("../fixtures/devices.js");
    const LOGIN: &str = include_str!("../fixtures/login.html");
    const FILTER: &str = include_str!("../fixtures/macfilter.asp");
    const QOS: &str = include_str!("../fixtures/qossmart.asp");
    const WAN: &str = include_str!("../fixtures/wanstat.asp");
    const CONNTRACK: &str = include_str!("../fixtures/conntrack.txt");
    const WLANINFO: &str = include_str!("../fixtures/wlaninfo.asp");

    #[test]
    fn reads_the_log_from_the_script_that_fills_the_box() {
        let page = r#"<textarea name="logarea" id="logarea"></textarea><script>
            document.getElementById("logarea").value='Manufacturer\x3aHuawei\x3b\x0d\x0aSerialNumber\x3aABC123\x3b\x0d\x0a\x0d\x0a2026\x2d12\x2d25\x2007\x3a06\x3a27\x20\x5bError\x5d\x20first\x0d\x0a2026\x2d12\x2d25\x2007\x3a06\x3a28\x20\x5bNotice\x5d\x20second\x0d\x0a';
            var menu = {name: "LAN", url: "html/bbsp/layer3/layer3.asp"};</script>"#;
        assert_eq!(
            parse_log_lines(page),
            [
                "2026-12-25 07:06:28 [Notice] second",
                "2026-12-25 07:06:27 [Error] first"
            ]
        );
        assert!(parse_log_lines("<script>{name: \"LAN\", id: \"1:2\"}</script>").is_empty());
    }

    #[test]
    fn keeps_both_bands_of_one_network_apart() {
        let wlan = |n: u32, ssid: &str, channel: u32| {
            format!(
                r#"new stWlan("InternetGatewayDevice\x2eLANDevice\x2e1\x2eWLANConfiguration\x2e{n}","1","ath0","{ssid}","11i","None","None","T","P","A","P","B","P","{channel}","R","11ax","VN")"#
            )
        };
        let packet = |n: u32| {
            format!(
                r#"new stPacketInfo("InternetGatewayDevice\x2eLANDevice\x2e1\x2eWLANConfiguration\x2e{n}","10","1","20","1")"#
            )
        };
        let page = [
            wlan(1, "Home", 3),
            wlan(5, "Home", 40),
            wlan(4, "Visitors", 3),
            packet(1),
            packet(5),
            packet(4),
        ]
        .join(",");
        let names: Vec<_> = parse_ssid_traffic(&page)
            .into_iter()
            .map(|r| r.ssid)
            .collect();
        assert_eq!(names, ["Home 2.4 GHz", "Home 5 GHz", "Visitors"]);
        let first = &parse_ssid_traffic(&page)[0];
        assert_eq!((first.received, first.sent), (10, 20));
        assert_eq!(wlan_names(&page)[&5], "Home");
        assert_eq!(parse_wlan(&page)[0].encryption.as_deref(), Some("WPA2"));
    }

    #[test]
    fn finds_the_guest_network_by_its_number() {
        let page = r#"new stGuestWifi("InternetGatewayDevice.LANDevice.1.X_HW_WLANForGuest.1","4","1","0","0","0","0"),null);
            new stWlan("InternetGatewayDevice.LANDevice.1.WLANConfiguration.1","ath0","1","Home","1","64","1","11i","None","None","1","104","T","P","A","P"),
            new stWlan("InternetGatewayDevice.LANDevice.1.WLANConfiguration.4","ath1","1","Visitors","1","64","1","11i","None","None","1","104","T","P","A","P")"#;
        assert_eq!(parse_guest_ssid(page), Some(("Visitors".into(), true)));
    }

    #[test]
    fn a_blocked_device_stays_in_the_list_after_the_modem_forgets_it() {
        let filter = MacFilter {
            enabled: true,
            mode: Some("blacklist".into()),
            entries: vec![MacFilterEntry {
                domain: String::new(),
                mac: "02:00:00:00:00:07".into(),
                alias: "Old phone".into(),
            }],
        };
        let list = with_blocked(vec![], Some(&filter));
        assert_eq!(
            (list.len(), list[0].blocked, list[0].online),
            (1, true, false)
        );
        assert_eq!(list[0].name, "Old phone");
        assert_eq!(with_blocked(list, Some(&filter)).len(), 1);
    }

    #[test]
    fn parses_redacted_devices() {
        let devices = parse_devices(DEVICES);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].mac, "02:00:00:00:00:01");
        assert_eq!(devices[0].ip, "192.0.2.10");
        assert!(devices[0].online);
        assert!(!devices[1].online);
    }

    #[test]
    fn parses_login_lock_and_product() {
        let lock = parse_login_page(LOGIN);
        assert_eq!(lock.lock_after, 3);
        assert_eq!(lock.lock_left, 0);
        let (model, version) = parse_product(LOGIN);
        assert_eq!(model.as_deref(), Some("HG8041X6-12"));
        assert_eq!(version.as_deref(), Some("1.1.1.1"));
        assert!(looks_like_huawei(LOGIN));
    }

    #[test]
    fn parses_mac_filter_denylist() {
        let filter = parse_mac_filter(FILTER);
        assert!(filter.enabled);
        assert_eq!(filter.mode.as_deref(), Some("blacklist"));
        assert_eq!(filter.entries[0].mac, "02:00:00:00:00:02");
        assert!(mac_filter_valid(FILTER));
    }

    #[test]
    fn parses_qos_without_rate_limit() {
        let qos = parse_qos(QOS);
        assert!(qos.enabled);
        assert!(qos.ip_classification);
        assert!(!qos.device_rate_limit);
        assert_eq!(qos.rules[0].dscp, "46");
    }

    #[test]
    fn parses_wan_and_wraps_counter() {
        let rows = parse_wan_counters(WAN);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sent, 1000);
        assert_eq!(counter_delta(50, 4_294_967_290), Some(56));
        assert_eq!(counter_delta(10, 20), None);
        assert_eq!(mbps(1_250_000, 1.0), 10.0);
    }

    #[test]
    fn parses_conntrack_destinations() {
        let items = parse_conntrack(CONNTRACK);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].ip, "203.0.113.10");
    }

    #[test]
    fn decodes_huawei_hex_escape() {
        assert_eq!(decode_js(r"HG8041X6\x2d12"), "HG8041X6-12");
    }

    #[test]
    fn login_refuses_when_locked() {
        let locked = "var FailStat = '1'\nvar LoginTimes = '3'\nvar LockLeftTime = '42'\nvar errloginlockNum = '3'\n";
        let lock = parse_login_page(locked);
        assert_eq!(lock.lock_left, 42);
        assert!(lock.lock_left > 0);
    }

    #[test]
    fn parses_mac_filter_allowlist() {
        let body = "var enableFilter = '1';\nvar Mode = '1';\nnew stMacFilter('InternetGatewayDevice.X_HW_Security.MacFilter.1','02:00:00:00:00:02','lab-phone');\n<input id=\"hwonttoken\" value=\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\" />";
        let filter = parse_mac_filter(body);
        assert!(filter.enabled);
        assert_eq!(filter.mode.as_deref(), Some("whitelist"));
        assert!(!filter_marks_blocked(&filter, "02:00:00:00:00:02"));
        assert!(mac_filter_valid(body));
    }

    #[test]
    fn denylist_marks_listed_mac_blocked() {
        let filter = parse_mac_filter(FILTER);
        assert!(filter_marks_blocked(&filter, "02:00:00:00:00:02"));
        assert!(!filter_marks_blocked(&filter, "02:00:00:00:00:01"));
    }

    #[test]
    fn destinations_ignore_generic_huawei_html() {
        let html = "<html><script>var ProductName='HG8041X6';</script><a href='waninfo.asp'>status.asp</a> example.com</html>";
        assert!(destination_source(html).is_none());
        assert!(parse_destination_source(html).is_empty());
        let wan = "WAN DNS domain example.com dns server 192.0.2.1";
        assert!(destination_source(wan).is_none());
    }

    #[test]
    fn destinations_accept_conntrack_and_dns() {
        assert_eq!(destination_source(CONNTRACK), Some("conntrack"));
        let dns = "DNS query log\nqname example.com from 192.0.2.10\n";
        assert_eq!(destination_source(dns), Some("dns"));
        assert!(
            parse_destination_source(dns)
                .iter()
                .any(|d| d.host == "example.com")
        );
    }

    #[test]
    fn parses_system_cpu_and_uptime() {
        let body = "var cpuUsed = '48%';\nvar dev_uptime = '206338';\nvar dev_uptime = '';\n";
        let sys = parse_system(body);
        assert_eq!(sys.cpu_percent, Some(48));
        assert_eq!(sys.uptime_secs, Some(206338));
        assert!(sys.memory_total_kb.is_none());
        let mem =
            parse_system("var cpuUsed = '5%';\nvar memUsed = '28%';\nvar dev_uptime = '10';\n");
        assert_eq!(mem.memory_percent, Some(28));
    }

    #[test]
    fn parses_internet_wan_stations_and_eth() {
        let wan = parse_internet_wan(
            "new WanPPP('wan','0','0','AlwaysOn','02:00:00:00:00:01','Connected','ERROR_NONE','','1_TR069_R_VID_2501','1','','','Connected','IP_Routed','192.0.2.8','192.0.2.1','1','','','','','','','','','','','TR069','TR069'),new WanPPP('wan2','0','0','AlwaysOn','02:00:00:00:00:02','Connected','ERROR_NONE','','OLT_C_INTERNET_PPPOE_WAN','1','','','Connected','IP_Routed','192.0.2.20','192.0.2.1','1','','192.0.2.53','192.0.2.54','','','','','','','','INTERNET','INTERNET')",
        )
        .unwrap();
        assert_eq!(wan.0, "192.0.2.20");
        assert_eq!(wan.1.as_deref(), Some("192.0.2.1"));
        assert_eq!(wan.2.as_deref(), Some("192.0.2.53, 192.0.2.54"));
        let detail = parse_wan_detail(
            "new WanPPP('wan','0','0','AlwaysOn','02:00:00:00:00:02','Connected','ERROR_NONE','','OLT_C_INTERNET_PPPOE_WAN','1','','','Connected','IP_Routed','192.0.2.20','192.0.2.1','1','0','192.0.2.53,192.0.2.54','user','pass','AlwaysOn','1','35','1','0','0','INTERNET','','0','180','2','1','1','-1','Specified','0','1492','x','y','40')",
        );
        assert_eq!(detail.0.as_deref(), Some("IP_Routed"));
        assert_eq!(detail.1, Some(35));
        assert_eq!(detail.2, Some(1492));
        assert_eq!(detail.3, Some(40));
        assert_eq!(
            parse_ntp("new stTimeInfo('InternetGatewayDevice.Time','1','clock.example','clock2.example','','','+07:00','Zone','360','wan1.2.ppp1')").as_deref(),
            Some("clock.example, clock2.example")
        );
        let sta = parse_wlan_stations(
            "new stAssociatedDevice('wlan.1','02:00:00:00:00:03','100','10','20','-60','-90','30','30')",
        );
        assert_eq!(sta[0].rssi, Some(-60));
        assert_eq!(sta[0].tx_rate, Some(20));
        let ports = parse_eth_ports(
            "new GEInfo('InternetGatewayDevice.X_HW_DEBUG.AMP.LANPort.1.CommonConfig','1','2','1'),new GEInfo('InternetGatewayDevice.X_HW_DEBUG.AMP.LANPort.4.CommonConfig','0','0','0')",
        );
        assert_eq!(ports[0].speed, "1000 Mbit/s");
        assert_eq!(ports[1].link, "Down");
        let ports = parse_eth_ports(
            "new GEInfo('InternetGatewayDevice.X_HW_DEBUG.AMP.LANPort.1.CommonConfig','1','2','1'),new LANStats('InternetGatewayDevice.X_HW_DEBUG.AMP.LANPort.1.Statistics','1','0','100','1','0','0','1','0','50','0','0','0')",
        );
        assert_eq!(ports[0].tx_bytes, Some(100 + (1 << 32)));
        assert_eq!(ports[0].rx_bytes, Some(50));
    }

    #[test]
    fn parses_device_identity_and_ipv6_dns() {
        let sys = parse_system(
            "var cpuUsed = '9%';\nvar memUsed = '20%';\nvar dev_uptime = '30';\nvar ontPonMode = 'gpon';\nnew ONTInfo('x','17','O5');\nnew stDeviceInfo('d','4857544300000001','320D.D','V5R022C10S000','HG8041X6-12','HWTC','2025-01-01','02:00:00:00:00:01','Demo','','','');",
        );
        assert_eq!(sys.hardware_version.as_deref(), Some("320D.D"));
        assert_eq!(sys.software_version.as_deref(), Some("V5R022C10S000"));
        assert_eq!(sys.ont_status.as_deref(), Some("O5"));
        assert_eq!(sys.pon_mode.as_deref(), Some("gpon"));
        assert_eq!(
            parse_ipv6("new Br0IPv6AddrClass('a','br0','fe80::1'),new Br0IPv6AddrClass('b','br0','2001:db8::1')").as_deref(),
            Some("2001:db8::1")
        );
        assert_eq!(
            parse_ipv6_dns(
                "new IPv6DNSConfigClass('a','','WAN','wan1','2001:db8::53,2001:db8::54')"
            )
            .as_deref(),
            Some("2001:db8::53,2001:db8::54")
        );
    }

    #[test]
    fn parses_redacted_wlan_and_dhcp_pool() {
        let wlan = "WlanInfo = new Array(new stWlan('IGD.WLAN1','1','Home','Home','WPA','','','AES','PSK','','','','','6','','11n','','','100','1','0','1','3','1'),null);";
        let radios = parse_wlan(wlan);
        assert_eq!(radios.len(), 1);
        assert_eq!(radios[0].ssid, "Home");
        assert_eq!(radios[0].channel, Some(6));
        assert!(radios[0].enabled);
        let counters = parse_ssid_traffic(WLANINFO);
        assert_eq!(counters[0].ssid, "Home");
        assert_eq!(counters[0].received, 1200);
        assert_eq!(counters[0].sent, 3400);
        let dhcp = "var MainDhcpInfos = new Array(new MainDhcpInfo('LAN','1','192.0.2.2','192.0.2.254'),null);";
        let pools = parse_dhcp_pools(dhcp);
        assert_eq!(pools[0].ip, "192.0.2.2 – 192.0.2.254");
        assert_eq!(
            parse_parental_enabled("var parentCtrlEnable = '0';"),
            Some(false)
        );
        assert_eq!(
            parse_firewall_level("var FltsecLevel = 'High';").map(|r| r.target),
            Some("High".into())
        );
        let reserved = parse_static_dhcp("new stDhcp('LAN','1','192.0.2.10','02:00:00:00:00:01')");
        assert_eq!(reserved[0].ip, "192.0.2.10");
        let optic = parse_optic("new stOpticInfo('PON','Up','2.1','-18.4','3.3','42')").unwrap();
        assert_eq!(optic.rx, "-18.4");
        let live = parse_optic(
            "new stOpticInfo('PON','ok','2.28','-19.91','3300','42','12','','','','','','','','','')",
        )
        .unwrap();
        assert_eq!(live.voltage.as_deref(), Some("3300"));
        assert_eq!(live.bias.as_deref(), Some("12"));
        assert_eq!(
            parse_alg("new stAlg('x','1','0','1','0','0','0','1','0','0','0')")[0].name,
            "FTP"
        );
        assert!(parse_mesh("var emEnableValue = '1'; new StEasymeshInfo('a','1')").0);
        assert_eq!(
            parse_wan_ip("var ExternalIPAddress = '192.0.2.8';").as_deref(),
            Some("192.0.2.8")
        );
        assert_eq!(
            parse_wan_ip(
                "if (Wan.ServiceList === 'INTERNET' && Wan.IPv4IPAddress === '192.0.2.9') {}"
            )
            .as_deref(),
            Some("192.0.2.9")
        );
        assert_eq!(
            parse_wan_ip(
                r"Wan.IPv4IPAddress === '192\x2e0\x2e2\x2e11' && Wan.ServiceList === 'INTERNET'"
            )
            .as_deref(),
            Some("192.0.2.11")
        );
        assert_eq!(
            parse_ddns("new stDdns('','0','dyndns','','80','','members.dyndns.org');"),
            Some((false, "dyndns".into()))
        );
    }

    #[test]
    fn guest_ssid_ignores_the_home_network() {
        let home = "new stWlan('IGD.WLAN1','1','Home','Home','WPA','','','AES','PSK','','','','','6','','11n','','','100','1','0','1','3','1')";
        assert!(parse_guest_ssid(home).is_none());
        let guest = "new stWlan('IGD.WLAN2','1','GuestNet','GuestNet','WPA','','','AES','PSK','','','','','6','','11n','','','100','1','0','1','3','1')";
        assert_eq!(parse_guest_ssid(guest), Some(("GuestNet".into(), true)));
    }

    #[test]
    fn wan_disconnected_is_not_treated_as_up() {
        assert!(!wan_link_up(None));
        assert!(!wan_link_up(Some("192.168.1.1")));
        assert!(wan_link_up(Some("192.0.2.8")));
    }

    #[test]
    fn char_window_keeps_vietnamese_names_intact() {
        let body = "Máy của Long 02:00:00:00:00:01 HostName='Phòng khách'";
        let at = body.find("02:00").unwrap();
        let window = char_window(body, at.saturating_sub(8), at + 12);
        assert!(window.contains("02:00"));
        assert!(std::str::from_utf8(window.as_bytes()).is_ok());
    }

    #[test]
    fn wan_sample_warms_up_then_rates() {
        let first = wan_sample("PPPoE", 1000, 2000, 1_000, None);
        assert!(first.warmup);
        assert!(first.download_mbps.is_none());
        let prev = ("PPPoE".into(), 1_000, 1000, 2000);
        let second = wan_sample(
            "PPPoE",
            1000 + 125_000,
            2000 + 1_250_000,
            2_000,
            Some(&prev),
        );
        assert!(!second.warmup);
        assert_eq!(second.upload_mbps, Some(1.0));
        assert_eq!(second.download_mbps, Some(10.0));
    }
}
