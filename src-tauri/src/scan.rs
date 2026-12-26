use serde::Serialize;
use std::collections::HashSet;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub ip: String,
    pub url: String,
    pub kind: String,
    pub name: String,
    pub parent: String,
}

fn private(ip: Ipv4Addr) -> bool {
    ip.is_private()
}

fn subnet(ip: Ipv4Addr) -> [u8; 3] {
    let o = ip.octets();
    [o[0], o[1], o[2]]
}

fn command(program: &str, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// Private gateways and routed networks known to the operating system.
fn routes() -> (Vec<Ipv4Addr>, Vec<Ipv4Addr>) {
    let text = if cfg!(target_os = "macos") {
        command("/usr/sbin/netstat", &["-rn", "-f", "inet"])
    } else if cfg!(windows) {
        command("route", &["PRINT", "-4"])
    } else {
        command("ip", &["-4", "route"])
    };
    parse_routes(&text)
}

fn parse_routes(text: &str) -> (Vec<Ipv4Addr>, Vec<Ipv4Addr>) {
    let mut gateways = Vec::new();
    let mut networks = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        let Some(first) = cols.first().copied() else {
            continue;
        };
        if first == "default" || first == "0.0.0.0" {
            for c in cols.iter().skip(1) {
                if let Ok(ip) = c.parse::<Ipv4Addr>()
                    && private(ip)
                {
                    gateways.push(ip);
                    break;
                }
            }
            continue;
        }
        let (addr, prefix) = first
            .split_once('/')
            .map(|(a, p)| (a, p.parse::<u32>().ok()))
            .unwrap_or((first, None));
        let parts: Vec<&str> = addr.split('.').collect();
        let mut ip = addr.parse::<Ipv4Addr>().ok();
        let mut bits = prefix;
        // macOS abbreviates 192.168.2.0/24 as 192.168.2.
        if ip.is_none() && parts.len() == 3 {
            ip = format!("{addr}.0").parse().ok();
            bits = bits.or(Some(24));
        }
        let Some(ip) = ip.filter(|ip| private(*ip)) else {
            continue;
        };
        if cfg!(windows)
            && let Some(mask) = cols.get(1).and_then(|m| m.parse::<Ipv4Addr>().ok())
        {
            bits = Some(u32::from(mask).count_ones());
        }
        if bits.is_some_and(|b| (16..=30).contains(&b)) {
            networks.push(ip);
        }
    }
    (gateways, networks)
}

pub fn candidates(known: &[String], local: &[String], routed: bool) -> Vec<Ipv4Addr> {
    let (gateways, networks) = if routed { routes() } else { (vec![], vec![]) };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let own: HashSet<Ipv4Addr> = local.iter().filter_map(|s| s.parse().ok()).collect();
    let mut add = |ip: Ipv4Addr| {
        if private(ip) && !own.contains(&ip) && seen.insert(ip) {
            out.push(ip);
        }
    };
    let known: Vec<Ipv4Addr> = known
        .iter()
        .filter_map(|s| s.parse::<Ipv4Addr>().ok())
        .filter(|ip| private(*ip))
        .collect();
    for ip in gateways.iter().chain(known.iter()) {
        add(*ip);
    }
    let mut subnets = Vec::new();
    for ip in known
        .iter()
        .take(1)
        .copied()
        .chain(local.iter().filter_map(|s| s.parse().ok()))
        .chain(known.iter().copied())
        .chain(networks)
    {
        if private(ip) && !subnets.contains(&subnet(ip)) && subnets.len() < 4 {
            subnets.push(subnet(ip));
        }
    }
    for [a, b, c] in &subnets {
        for d in 1..=254 {
            add(Ipv4Addr::new(*a, *b, *c, d));
        }
    }
    // Downstream routers often use a neighboring subnet with their own gateway address.
    let mut extra = vec![0, 1, 2, 3, 4, 8, 10, 31, 50, 68, 88, 100];
    for [a, b, c] in &subnets {
        if *a == 192 && *b == 168 {
            extra.push(c.saturating_sub(1));
            extra.push(c.saturating_add(1));
        }
    }
    for c in extra {
        for d in [1, 253, 254] {
            add(Ipv4Addr::new(192, 168, c, d));
        }
    }
    for ip in [[10, 0, 0, 1], [10, 0, 1, 1], [172, 16, 0, 1]] {
        add(Ipv4Addr::from(ip));
    }
    out
}

fn classify(body: &str, location: &str) -> Option<(&'static str, String)> {
    let lower = body.to_ascii_lowercase();
    let loc = location.to_ascii_lowercase();
    if body.contains("_type=loginData") && body.contains("_type=menuView") {
        return Some(("zte", "ZTE H196A".into()));
    }
    if (body.contains("ProductName")
        && (body.contains("login.cgi") || body.contains("txt_Password")))
        || (lower.contains("huawei")
            && (body.contains("login.cgi") || body.contains("txt_Password")))
    {
        let model = crate::parse::parse_product(body).0;
        return Some((
            "huawei",
            model
                .map(|m| {
                    if m.to_ascii_lowercase().contains("huawei") {
                        m
                    } else {
                        format!("Huawei {m}")
                    }
                })
                .unwrap_or_else(|| "Huawei".into()),
        ));
    }
    if lower.contains("openwrt") || lower.contains("/luci") || loc.contains("/luci") {
        return Some(("openwrt", "OpenWrt".into()));
    }
    None
}

fn other_router(body: &str, location: &str) -> Option<String> {
    let lower = format!("{body} {location}").to_ascii_lowercase();
    for (marker, name) in [
        ("miwifi", "Xiaomi"),
        ("xiaomi", "Xiaomi"),
        ("tp-link", "TP-Link"),
        ("tplink", "TP-Link"),
        ("asuswrt", "ASUS"),
        ("tenda", "Tenda"),
        ("netgear", "NETGEAR"),
        ("d-link", "D-Link"),
        ("mikrotik", "MikroTik"),
        ("zte", "ZTE"),
    ] {
        if lower.contains(marker) {
            return Some(name.into());
        }
    }
    None
}

async fn open(ip: Ipv4Addr, port: u16) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_millis(500),
            tokio::net::TcpStream::connect((ip, port))
        )
        .await,
        Ok(Ok(_))
    )
}

async fn identify(client: &reqwest::Client, ip: Ipv4Addr) -> Option<Found> {
    let (https, http) = tokio::join!(open(ip, 443), open(ip, 80));
    let mut fallback = None;
    for (is_open, scheme) in [(https, "https"), (http, "http")] {
        if !is_open {
            continue;
        }
        let url = format!("{scheme}://{ip}");
        let Ok(res) = client.get(format!("{url}/")).send().await else {
            continue;
        };
        let location = res
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = res.text().await.unwrap_or_default();
        let found = |kind: &str, name: String| Found {
            ip: ip.to_string(),
            url: url.clone(),
            kind: kind.into(),
            name,
            parent: "main".into(),
        };
        if let Some((kind, name)) = classify(&body, &location) {
            return Some(found(kind, name));
        }
        if let Some(name) = other_router(&body, &location) {
            fallback.get_or_insert_with(|| found("ping", name));
            continue;
        }
        // OpenWrt may serve an empty root page while exposing ubus.
        let probe = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"list","params":["00000000000000000000000000000000"]});
        if let Ok(res) = client.post(format!("{url}/ubus")).json(&probe).send().await
            && res.status().is_success()
            && let Ok(v) = res.json::<serde_json::Value>().await
            && v.get("jsonrpc").and_then(|x| x.as_str()) == Some("2.0")
            && (v.get("result").is_some()
                || v.pointer("/error/message")
                    .and_then(|x| x.as_str())
                    .is_some_and(|m| m.to_ascii_lowercase().contains("access denied")))
        {
            return Some(found("openwrt", "OpenWrt".into()));
        }
    }
    fallback
}

/// Unauthenticated discovery. Credentials are never sent during a scan.
pub async fn scan(ips: Vec<Ipv4Addr>) -> Result<Vec<Found>, String> {
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .connect_timeout(Duration::from_millis(800))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let queue = Arc::new(Mutex::new(ips.into_iter()));
    let results = Arc::new(Mutex::new(Vec::new()));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<()>(64);
    let mut workers = Vec::new();
    for _ in 0..64 {
        let queue = queue.clone();
        let results = results.clone();
        let client = client.clone();
        let tx = tx.clone();
        workers.push(tauri::async_runtime::spawn(async move {
            loop {
                let next = queue.lock().ok().and_then(|mut q| q.next());
                let Some(ip) = next else { break };
                if let Some(found) = identify(&client, ip).await
                    && let Ok(mut r) = results.lock()
                {
                    r.push(found);
                }
            }
            let _ = tx.send(()).await;
        }));
    }
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(20), async {
        while rx.recv().await.is_some() {}
    })
    .await;
    for w in workers {
        w.abort();
    }
    let mut found = results.lock().map(|r| r.clone()).unwrap_or_default();
    found.sort_by_key(|f| (f.kind == "ping", f.ip.parse::<Ipv4Addr>().ok()));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_router_login_pages() {
        let huawei = include_str!("../fixtures/login.html");
        assert_eq!(classify(huawei, "").unwrap().0, "huawei");
        assert_eq!(
            classify(
                r#""/?_type=loginData&_tag=login_entry" "/?_type=menuView&_tag=""#,
                ""
            )
            .unwrap()
            .0,
            "zte"
        );
        assert_eq!(classify("", "/cgi-bin/luci/").unwrap().0, "openwrt");
        assert!(classify("<html>printer</html>", "").is_none());
    }

    #[test]
    fn scans_only_private_addresses() {
        let ips = candidates(
            &["192.168.1.1".into(), "8.8.8.8".into()],
            &["192.168.1.10".into()],
            false,
        );
        assert!(ips.iter().all(|ip| ip.is_private()));
        assert!(ips.contains(&"192.168.2.253".parse().unwrap()));
        assert!(!ips.contains(&"192.168.1.10".parse().unwrap()));
        assert_eq!(ips.len(), ips.iter().collect::<HashSet<_>>().len());
        let (gateways, networks) =
            parse_routes("default 192.168.1.1 UGScg en0\n192.168.2 192.168.1.3 UGSc en0\n");
        assert_eq!(gateways, vec![Ipv4Addr::new(192, 168, 1, 1)]);
        assert_eq!(networks, vec![Ipv4Addr::new(192, 168, 2, 0)]);
    }
}
