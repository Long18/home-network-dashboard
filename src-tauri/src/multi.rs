use crate::adapter::RouterAdapter;
use crate::error::{AppError, AppResult};
use crate::history::{mbps, now_secs};
use crate::models::*;
use crate::parse::{norm_mac, poor_name, valid_mac};
use crate::{AppState, Backend, collect, huawei::HuaweiState, openwrt::OpenWrtState, vault, zte};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};
use tauri::State;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RouterConfig {
    pub id: String,
    pub name: String,
    pub url: String,
    pub kind: String,
    pub username: String,
    pub parent: String,
    pub mac: String,
    pub session_only: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Port {
    pub name: String,
    pub up: bool,
    pub speed: String,
    pub down_bytes: Option<u64>,
    pub up_bytes: Option<u64>,
    pub down_mbps: Option<f64>,
    pub up_mbps: Option<f64>,
    pub errors: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wifi {
    pub id: String,
    pub ssid: String,
    pub enabled: bool,
    pub channel: Option<u32>,
    pub band: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub down: f64,
    pub up: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub parent: String,
    pub source: String,
    pub name: String,
    pub kind: String,
    pub role: String,
    pub ip: String,
    pub mac: String,
    pub model: String,
    pub firmware: String,
    pub status: String,
    pub error: String,
    pub warnings: Vec<String>,
    pub updated_at: Option<u64>,
    pub cpu: String,
    pub memory: Option<u32>,
    pub uptime: Option<u64>,
    pub connection: String,
    pub rssi: Option<i32>,
    pub link_speed: String,
    pub latency_ms: Option<u64>,
    pub download_mbps: Option<f64>,
    pub upload_mbps: Option<f64>,
    pub ports: Vec<Port>,
    pub wireless: Vec<Wifi>,
    pub history: Vec<Sample>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub mac: String,
    pub name: String,
    pub ip: String,
    pub ips: Vec<String>,
    pub parent: String,
    pub connection: String,
    pub ssid: String,
    pub online: bool,
    pub stale: bool,
    pub rssi: Option<i32>,
    pub download_mbps: Option<f64>,
    pub upload_mbps: Option<f64>,
    pub connected_secs: Option<u64>,
    pub mode: String,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub nodes: Vec<Node>,
    pub clients: Vec<Client>,
    pub at: Option<Instant>,
}

#[derive(Default)]
struct Entry {
    reading: Option<Reading>,
    error: String,
    paused: bool,
    checked: Option<Instant>,
}

#[derive(Default)]
pub struct MultiState {
    configs: Option<Vec<RouterConfig>>,
    credentials: HashMap<String, (String, String)>,
    entries: HashMap<String, Entry>,
    primary: Entry,
    primary_key: String,
    demo: Option<Reading>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unified {
    nodes: Vec<Node>,
    clients: Vec<Client>,
    routers: Vec<RouterConfig>,
}

pub fn host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|s| s.trim_matches(['[', ']']).to_string()))
        .unwrap_or_default()
}

fn normalize(raw: &str, kind: &str) -> Result<String, String> {
    let raw = raw.trim();
    let value = if raw.contains("://") {
        raw.to_string()
    } else {
        format!(
            "{}://{raw}",
            if kind == "openwrt" || kind == "ping" {
                "http"
            } else {
                "https"
            }
        )
    };
    let u = crate::lan::assert_lan_url(&value).map_err(|e| e.message)?;
    if !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || u.path() != "/"
    {
        return Err("Chỉ nhập địa chỉ IP hoặc URL gốc của router.".into());
    }
    Ok(u.origin().ascii_serialization())
}

fn load_configs(dir: &Path) -> Result<Vec<RouterConfig>, String> {
    match std::fs::read_to_string(dir.join("routers.json")) {
        Ok(s) => serde_json::from_str(&s).map_err(|_| "Không đọc được routers.json.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.to_string()),
    }
}

fn save_configs(dir: &Path, configs: &[RouterConfig]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let data = serde_json::to_vec_pretty(configs).map_err(|e| e.to_string())?;
    let tmp = dir.join("routers.json.tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("routers.json")).map_err(|e| e.to_string())
}

fn system(n: &mut Node, s: SystemStatus) {
    n.cpu = s.cpu_percent.map(|v| format!("{v}%")).unwrap_or_default();
    n.memory = s.memory_percent.or_else(|| {
        s.memory_used_kb
            .zip(s.memory_total_kb)
            .filter(|(_, total)| *total > 0)
            .map(|(used, total)| (used * 100 / total) as u32)
    });
    n.uptime = s.uptime_secs;
    if let Some(v) = s.software_version {
        n.firmware = v;
    }
}

fn wifi(rows: Vec<WirelessRadio>) -> Vec<Wifi> {
    rows.into_iter()
        .map(|r| Wifi {
            id: r.id,
            ssid: r.ssid,
            enabled: r.enabled,
            channel: r.channel,
            band: String::new(),
        })
        .collect()
}

fn eth(rows: Vec<EthPort>) -> Vec<Port> {
    rows.into_iter()
        .map(|p| Port {
            name: format!("LAN{}", p.port),
            up: p.link.eq_ignore_ascii_case("up"),
            speed: if p.link.eq_ignore_ascii_case("up") {
                p.speed
            } else {
                String::new()
            },
            // LAN ports send toward the connected devices.
            down_bytes: p.tx_bytes,
            up_bytes: p.rx_bytes,
            errors: match (p.rx_errors, p.tx_errors) {
                (None, None) => None,
                (a, b) => Some(a.unwrap_or(0) + b.unwrap_or(0)),
            },
            ..Port::default()
        })
        .collect()
}

fn clients(id: &str, devices: Vec<Device>, stations: &[WlanStation]) -> Vec<Client> {
    devices
        .into_iter()
        .map(|d| {
            let mac = norm_mac(&d.mac);
            let st = stations.iter().find(|s| norm_mac(&s.mac) == mac);
            let wireless = d.port_type.to_lowercase().contains("wifi")
                || d.port_type.to_lowercase().contains("wlan")
                || d.ssid.as_ref().is_some_and(|s| !s.is_empty());
            let connection = if wireless {
                "Wi-Fi".into()
            } else if !d.port.is_empty() {
                d.port.clone()
            } else {
                d.port_type.clone()
            };
            Client {
                mac,
                name: if poor_name(&d.name) {
                    d.hostname
                } else {
                    d.name
                },
                ips: if d.ip.is_empty() {
                    vec![]
                } else {
                    vec![d.ip.clone()]
                },
                ip: d.ip,
                parent: id.into(),
                connection,
                ssid: d.ssid.unwrap_or_default(),
                online: d.online,
                rssi: st.and_then(|s| s.rssi),
                mode: st.and_then(|s| s.mode.clone()).unwrap_or_default(),
                ..Client::default()
            }
        })
        .collect()
}

async fn primary(state: &AppState) -> AppResult<Reading> {
    let (kind, router) = {
        let inner = state.inner.lock().await;
        (collect::adapter_of(&inner.backend), inner.router.clone())
    };
    let devices = collect::read_devices(state, kind).await;
    let sys = collect::read_system(state, kind).await;
    if devices.is_err() && sys.is_err() {
        return Err(AppError::new(
            "PRIMARY_UNAVAILABLE",
            devices
                .err()
                .unwrap_or_else(|| "Không đọc được router chính.".into()),
        ));
    }
    let mut n = Node {
        id: "main".into(),
        name: router
            .model
            .clone()
            .filter(|m| m != "Demo")
            .unwrap_or_else(|| "Router".into()),
        kind: router.provider.clone(),
        role: "main".into(),
        ip: if kind == RouterAdapter::Demo {
            "192.168.1.1".into()
        } else {
            host(&router.url)
        },
        model: router.model.unwrap_or_default(),
        firmware: router.version.unwrap_or_default(),
        status: "online".into(),
        ..Node::default()
    };
    match sys {
        Ok(s) => system(&mut n, s),
        Err(_) => n.warnings.push("CPU/RAM".into()),
    }
    if devices.is_err() {
        n.warnings.push("devices".into());
    }
    let stations = collect::read_stations(state, kind)
        .await
        .unwrap_or_default();
    if let Ok(ports) = collect::read_eth(state, kind).await {
        n.ports = eth(ports);
    }
    let radios = {
        let backend = {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::Huawei(h) => Some((Some(h.clone()), None)),
                Backend::OpenWrt(o) => Some((None, Some(o.clone()))),
                _ => None,
            }
        };
        match backend {
            Some((Some(h), _)) => h.lock().await.wireless().await.unwrap_or_default(),
            Some((_, Some(o))) => o.lock().await.wireless().await.unwrap_or_default(),
            _ if kind == RouterAdapter::Demo => vec![
                WirelessRadio {
                    id: "1".into(),
                    ssid: "Home".into(),
                    enabled: true,
                    channel: Some(6),
                    encryption: None,
                },
                WirelessRadio {
                    id: "2".into(),
                    ssid: "Guest".into(),
                    enabled: true,
                    channel: Some(6),
                    encryption: None,
                },
            ],
            _ => vec![],
        }
    };
    n.wireless = wifi(radios);
    if let Ok(t) = collect::read_traffic(state, kind).await {
        n.download_mbps = t.download_mbps;
        n.upload_mbps = t.upload_mbps;
        n.ports.insert(
            0,
            Port {
                name: "WAN".into(),
                up: collect::read_wan(state, kind)
                    .await
                    .map(|w| w.connected)
                    .unwrap_or(false),
                down_bytes: Some(t.received),
                up_bytes: Some(t.sent),
                down_mbps: t.download_mbps,
                up_mbps: t.upload_mbps,
                ..Port::default()
            },
        );
    }
    Ok(Reading {
        nodes: vec![n],
        clients: clients("main", devices.unwrap_or_default(), &stations),
        at: Some(Instant::now()),
    })
}

async fn secondary(c: RouterConfig, password: String) -> AppResult<Reading> {
    let mut result = match c.kind.as_str() {
        "zte" => zte::read(&c.id, &c.url, &c.username, &password).await?,
        "huawei" => {
            let mut h = HuaweiState::new(c.url.clone())?;
            h.login(&c.username, &password).await?;
            let devices = h.devices().await;
            let sys = h.system().await;
            let stations = h.stations().await.unwrap_or_default();
            let ports = h.eth_ports().await;
            let radios = h.wireless().await;
            h.logout().await;
            let mut n = base_node(&c);
            if devices.is_err() && sys.is_err() {
                return Err(devices.err().unwrap());
            }
            if let Ok(s) = sys {
                system(&mut n, s);
            } else {
                n.warnings.push("CPU/RAM".into());
            }
            if let Ok(p) = ports {
                n.ports = eth(p);
            }
            n.wireless = wifi(radios.unwrap_or_default());
            if devices.is_err() {
                n.warnings.push("devices".into());
            }
            Reading {
                nodes: vec![n],
                clients: clients(&c.id, devices.unwrap_or_default(), &stations),
                at: None,
            }
        }
        "openwrt" => {
            let mut o = OpenWrtState::new(c.url.clone())?;
            o.login(&c.username, &password).await?;
            let devices = o.devices().await;
            let sys = o.system().await;
            let radios = o.wireless().await;
            o.logout().await;
            let mut n = base_node(&c);
            if devices.is_err() && sys.is_err() {
                return Err(devices.err().unwrap());
            }
            if let Ok(s) = sys {
                system(&mut n, s);
            } else {
                n.warnings.push("CPU/RAM".into());
            }
            n.wireless = wifi(radios.unwrap_or_default());
            if devices.is_err() {
                n.warnings.push("devices".into());
            }
            Reading {
                nodes: vec![n],
                clients: clients(&c.id, devices.unwrap_or_default(), &[]),
                at: None,
            }
        }
        "ping" => {
            let ip = host(&c.url);
            let target = ip.clone();
            let result = tauri::async_runtime::spawn_blocking(move || {
                let mut cmd = std::process::Command::new("ping");
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.args(["-n", "1", "-w", "2000", &target]);
                    cmd.creation_flags(0x08000000);
                }
                #[cfg(target_os = "macos")]
                cmd.args(["-c", "1", "-W", "2000", &target]);
                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                cmd.args(["-c", "1", "-W", "2", &target]);
                let start = Instant::now();
                let out = cmd.output().map_err(|e| e.to_string())?;
                Ok::<_, String>((out.status.success(), start.elapsed().as_millis() as u64))
            })
            .await
            .map_err(|e| AppError::new("PING", e.to_string()))?
            .map_err(|e| AppError::new("PING", e))?;
            if !result.0 {
                return Err(AppError::new(
                    "ROUTER_UNREACHABLE",
                    "Router không phản hồi ping.",
                ));
            }
            let mut n = base_node(&c);
            n.latency_ms = Some(result.1);
            n.warnings.push("ping".into());
            Reading {
                nodes: vec![n],
                ..Reading::default()
            }
        }
        _ => {
            return Err(AppError::new(
                "UNSUPPORTED_DEVICE",
                "Loại router không được hỗ trợ.",
            ));
        }
    };
    let n = &mut result.nodes[0];
    if !c.mac.is_empty() && !n.mac.is_empty() && c.mac != n.mac {
        return Err(AppError::new(
            "ROUTER_CHANGED",
            format!(
                "Địa chỉ này đang thuộc một router khác ({}). MAC đã lưu: {}.",
                n.mac, c.mac
            ),
        ));
    }
    n.name = c.name.clone();
    result.at = Some(Instant::now());
    Ok(result)
}

fn base_node(c: &RouterConfig) -> Node {
    Node {
        id: c.id.clone(),
        parent: c.parent.clone(),
        source: c.id.clone(),
        name: c.name.clone(),
        kind: c.kind.clone(),
        role: "secondary".into(),
        ip: host(&c.url),
        mac: c.mac.clone(),
        status: "online".into(),
        ..Node::default()
    }
}

fn record(entry: &mut Entry, result: AppResult<Reading>) {
    entry.checked = Some(Instant::now());
    match result {
        Ok(mut r) => {
            let now = now_secs();
            let at = r.at.unwrap_or_else(Instant::now);
            for n in &mut r.nodes {
                n.updated_at = Some(now);
                let prev_node = entry
                    .reading
                    .as_ref()
                    .and_then(|p| p.nodes.iter().find(|p| p.id == n.id));
                if let Some(prev) = prev_node {
                    n.history = prev.history.clone();
                    let secs = entry
                        .reading
                        .as_ref()
                        .and_then(|p| p.at)
                        .map(|t| at.saturating_duration_since(t).as_secs_f64())
                        .unwrap_or(0.0);
                    if secs > 0.0 && secs <= 180.0 {
                        for p in &mut n.ports {
                            if let Some(old) = prev.ports.iter().find(|o| o.name == p.name) {
                                if p.down_mbps.is_none() {
                                    p.down_mbps = old
                                        .down_bytes
                                        .zip(p.down_bytes)
                                        .and_then(|(a, b)| mbps(a, b, secs));
                                }
                                if p.up_mbps.is_none() {
                                    p.up_mbps = old
                                        .up_bytes
                                        .zip(p.up_bytes)
                                        .and_then(|(a, b)| mbps(a, b, secs));
                                }
                            }
                        }
                    }
                }
                if n.download_mbps.is_none()
                    && let Some(w) = n.ports.iter().find(|p| p.name == "WAN")
                {
                    n.download_mbps = w.down_mbps;
                    n.upload_mbps = w.up_mbps;
                }
                if let (Some(down), Some(up)) = (n.download_mbps, n.upload_mbps) {
                    n.history.push(Sample { down, up });
                    if n.history.len() > 30 {
                        n.history.remove(0);
                    }
                }
            }
            entry.reading = Some(r);
            entry.error.clear();
            entry.paused = false;
        }
        Err(e) => {
            entry.paused = matches!(
                e.code.as_str(),
                "LOGIN_REJECTED"
                    | "ROUTER_LOCKED"
                    | "ROUTER_CHANGED"
                    | "ZTE_BUSY"
                    | "UNAUTHENTICATED"
            );
            entry.error = e.message;
        }
    }
}

fn append(entry: &Entry, fallback: Node, out: &mut Reading) {
    if let Some(r) = &entry.reading {
        let mut r = r.clone();
        for n in &mut r.nodes {
            n.source = fallback.source.clone();
            if n.id == fallback.id {
                n.parent = fallback.parent.clone();
                if !fallback.name.is_empty() {
                    n.name = fallback.name.clone();
                }
            }
            if !entry.error.is_empty() {
                n.status = "stale".into();
                n.error = entry.error.clone();
                n.download_mbps = None;
                n.upload_mbps = None;
            }
        }
        let names: HashMap<_, _> = r
            .nodes
            .iter()
            .map(|n| (n.id.clone(), n.name.clone()))
            .collect();
        for c in &mut r.clients {
            c.stale = !entry.error.is_empty();
            c.sources = vec![
                names
                    .get(&c.parent)
                    .cloned()
                    .unwrap_or_else(|| fallback.name.clone()),
            ];
        }
        out.nodes.extend(r.nodes);
        out.clients.extend(r.clients);
    } else {
        let mut n = fallback;
        n.status = if entry.paused {
            "paused"
        } else if !entry.error.is_empty() {
            "offline"
        } else {
            "unknown"
        }
        .into();
        n.error = entry.error.clone();
        out.nodes.push(n);
    }
}

fn priority(c: &Client) -> u8 {
    match (c.stale, c.online) {
        (false, true) => 3,
        (true, true) => 2,
        (false, false) => 1,
        (true, false) => 0,
    }
}

fn merge(mut r: Reading, nicknames: &BTreeMap<String, String>) -> Reading {
    // A mesh agent may also have been added as a separate router.
    let mut aliases: HashMap<String, String> = HashMap::new();
    let mut nodes: Vec<Node> = vec![];
    for n in r.nodes.drain(..) {
        let existing = nodes
            .iter_mut()
            .find(|o| valid_mac(&n.mac) && o.mac == n.mac);
        if let Some(o) = existing {
            aliases.insert(n.id.clone(), o.id.clone());
            if o.ports.is_empty() && !n.ports.is_empty() {
                let id = o.id.clone();
                let parent = o.parent.clone();
                let connection = o.connection.clone();
                let rssi = o.rssi;
                let link = o.link_speed.clone();
                *o = n;
                o.id = id;
                o.parent = parent;
                o.connection = connection;
                o.rssi = rssi;
                o.link_speed = link;
            }
        } else {
            nodes.push(n);
        }
    }
    for n in &mut nodes {
        if let Some(p) = aliases.get(&n.parent) {
            n.parent = p.clone();
        }
        if let Some(nick) = nicknames.get(&n.mac)
            && n.role == "agent"
        {
            n.name = nick.clone();
        }
    }

    // Use the upstream router's device list to show the physical uplink.
    for n in nodes.iter_mut().skip(1) {
        let upstream = r.clients.iter().find(|c| {
            c.parent == n.parent
                && ((!n.mac.is_empty() && c.mac == n.mac)
                    || (n.mac.is_empty() && !n.ip.is_empty() && c.ip == n.ip))
        });
        if let Some(c) = upstream {
            if n.mac.is_empty() {
                n.mac = c.mac.clone();
            }
            if n.connection.is_empty() {
                n.connection = c.connection.clone();
            }
            if n.rssi.is_none() {
                n.rssi = c.rssi;
            }
        }
    }
    let port_info: Vec<_> = nodes
        .iter()
        .map(|n| (n.id.clone(), n.ports.clone()))
        .collect();
    for n in nodes.iter_mut().skip(1) {
        if n.link_speed.is_empty()
            && let Some((_, ports)) = port_info.iter().find(|(id, _)| *id == n.parent)
            && let Some(p) = ports.iter().find(|p| p.name == n.connection && p.up)
        {
            n.link_speed = p.speed.clone();
        }
        if n.kind == "ping" && n.connection.is_empty() {
            n.connection = String::new();
        }
    }

    let router_macs: HashSet<String> = nodes
        .iter()
        .filter(|n| valid_mac(&n.mac))
        .map(|n| n.mac.clone())
        .collect();
    let mut merged: Vec<Client> = vec![];
    let mut index: HashMap<String, usize> = HashMap::new();
    for mut c in r.clients {
        if let Some(p) = aliases.get(&c.parent) {
            c.parent = p.clone();
        }
        c.mac = norm_mac(&c.mac);
        if router_macs.contains(&c.mac) {
            continue;
        }
        let key = if valid_mac(&c.mac) && c.mac != "00:00:00:00:00:00" {
            c.mac.clone()
        } else {
            format!("{}:{}:{}", c.parent, c.ip, c.name)
        };
        if let Some(&i) = index.get(&key) {
            let old = merged[i].clone();
            let (mut chosen, other) = if priority(&c) >= priority(&old) {
                (c, old)
            } else {
                (old, c)
            };
            if (poor_name(&chosen.name) || chosen.name == "Chưa đặt tên") && !other.name.is_empty()
            {
                chosen.name = other.name.clone();
            }
            for ip in other.ips {
                if !chosen.ips.contains(&ip) {
                    chosen.ips.push(ip);
                }
            }
            for s in other.sources {
                if !chosen.sources.contains(&s) {
                    chosen.sources.push(s);
                }
            }
            merged[i] = chosen;
        } else {
            index.insert(key, merged.len());
            merged.push(c);
        }
    }
    for c in &mut merged {
        if let Some(nick) = nicknames.get(&c.mac) {
            c.name = nick.clone();
        }
        if c.name == "Chưa đặt tên" {
            c.name.clear();
        }
    }
    merged.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then(a.mac.cmp(&b.mac))
    });
    Reading {
        nodes,
        clients: merged,
        at: None,
    }
}

struct Context {
    demo: bool,
    dir: std::path::PathBuf,
    router: RouterInfo,
    nicknames: BTreeMap<String, String>,
}

async fn context(state: &AppState) -> Result<Context, String> {
    if !crate::snapshot(state).await.authenticated {
        return Err("Cần đăng nhập router chính.".into());
    }
    let inner = state.inner.lock().await;
    Ok(Context {
        demo: matches!(inner.backend, Backend::Mock(_)),
        dir: inner.config_dir.clone(),
        router: inner.router.clone(),
        nicknames: inner.store.nicknames.clone(),
    })
}

fn prepare(m: &mut MultiState, ctx: &Context) -> Result<(), String> {
    let key = format!("{}|{}", ctx.demo, ctx.router.url);
    if m.primary_key != key {
        *m = MultiState {
            primary_key: key,
            ..MultiState::default()
        };
    }
    if !ctx.demo && m.configs.is_none() {
        m.configs = Some(load_configs(&ctx.dir)?);
    }
    Ok(())
}

fn output(m: &MultiState, ctx: &Context) -> Unified {
    let mut r = Reading::default();
    let mut main = Node {
        id: "main".into(),
        name: ctx.router.model.clone().unwrap_or_else(|| "Router".into()),
        role: "main".into(),
        ip: host(&ctx.router.url),
        ..Node::default()
    };
    if let Some(n) = m.primary.reading.as_ref().and_then(|r| r.nodes.first()) {
        main.name = n.name.clone();
    }
    append(&m.primary, main, &mut r);
    if ctx.demo {
        if let Some(d) = &m.demo {
            let mut d = d.clone();
            for c in &mut d.clients {
                if c.sources.is_empty() {
                    c.sources = vec![
                        d.nodes
                            .iter()
                            .find(|n| n.id == c.parent)
                            .map(|n| n.name.clone())
                            .unwrap_or_default(),
                    ];
                }
            }
            r.nodes.extend(d.nodes);
            r.clients.extend(d.clients);
        }
    } else {
        for c in m.configs.as_deref().unwrap_or_default() {
            let empty = Entry::default();
            append(m.entries.get(&c.id).unwrap_or(&empty), base_node(c), &mut r);
        }
    }
    let r = merge(r, &ctx.nicknames);
    Unified {
        nodes: r.nodes,
        clients: r.clients,
        routers: if ctx.demo {
            vec![]
        } else {
            m.configs.clone().unwrap_or_default()
        },
    }
}

fn fresh(e: &Entry) -> bool {
    e.checked
        .is_some_and(|t| t.elapsed() < Duration::from_secs(25))
}

#[tauri::command]
pub async fn get_unified_network(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<Unified, String> {
    let mut m = state.multi.lock().await;
    let ctx = context(&state).await?;
    prepare(&mut m, &ctx)?;
    let force = force.unwrap_or(false);
    let mut tasks = vec![];
    if !ctx.demo {
        for c in m.configs.clone().unwrap_or_default() {
            let e = m.entries.entry(c.id.clone()).or_default();
            if e.paused || (!force && fresh(e)) {
                continue;
            }
            let password = if c.kind == "ping" {
                String::new()
            } else {
                if !c.session_only
                    && !m.credentials.contains_key(&c.id)
                    && let Some(saved) = vault::load_secondary(&c.id)
                {
                    m.credentials.insert(c.id.clone(), saved);
                }
                match m.credentials.get(&c.id) {
                    Some((_, p)) => p.clone(),
                    None => {
                        record(
                            m.entries.get_mut(&c.id).unwrap(),
                            Err(AppError::new(
                                "UNAUTHENTICATED",
                                "Nhập mật khẩu để kết nối router này.",
                            )),
                        );
                        continue;
                    }
                }
            };
            let id = c.id.clone();
            tasks.push((
                id,
                tauri::async_runtime::spawn(async move { secondary(c, password).await }),
            ));
        }
    }
    if force || !fresh(&m.primary) {
        let p = primary(&state).await;
        record(&mut m.primary, p);
    }
    if ctx.demo {
        m.demo = Some(demo());
    }
    for (id, task) in tasks {
        let result = task
            .await
            .unwrap_or_else(|e| Err(AppError::new("READ_FAILED", e.to_string())));
        if let Ok(r) = &result
            && let Some(configs) = m.configs.as_mut()
            && let Some(c) = configs.iter_mut().find(|c| c.id == id)
            && c.mac.is_empty()
            && valid_mac(&r.nodes[0].mac)
        {
            c.mac = r.nodes[0].mac.clone();
            let _ = save_configs(&ctx.dir, configs);
        }
        record(m.entries.entry(id).or_default(), result);
    }
    Ok(output(&m, &ctx))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    router: RouterConfig,
    password: String,
    remember: Option<bool>,
}

fn source_id(id: &str) -> &str {
    id.split('/').next().unwrap_or(id)
}

fn validate_parent(
    c: &RouterConfig,
    configs: &[RouterConfig],
    m: &MultiState,
) -> Result<(), String> {
    let mut parent = c.parent.as_str();
    let mut seen = HashSet::from([c.id.as_str()]);
    let mut first = true;
    while parent != "main" {
        let source = source_id(parent);
        if !seen.insert(source) {
            return Err("Không thể tạo vòng lặp giữa các router.".into());
        }
        let Some(p) = configs.iter().find(|p| p.id == source) else {
            return Err("Router phía trên không còn tồn tại.".into());
        };
        if first && parent.contains('/') {
            let exists = m
                .entries
                .get(source)
                .and_then(|e| e.reading.as_ref())
                .is_some_and(|r| r.nodes.iter().any(|n| n.id == parent));
            if !exists {
                return Err("Không tìm thấy điểm Mesh phía trên.".into());
            }
        }
        first = false;
        parent = &p.parent;
    }
    Ok(())
}

#[tauri::command]
pub async fn save_secondary_router(
    state: State<'_, AppState>,
    input: SaveInput,
) -> Result<Unified, String> {
    let mut m = state.multi.lock().await;
    let ctx = context(&state).await?;
    prepare(&mut m, &ctx)?;
    if ctx.demo {
        return Err("Chế độ Demo không kết nối router thật.".into());
    }
    let mut c = input.router;
    if !matches!(c.kind.as_str(), "zte" | "huawei" | "openwrt" | "ping") {
        return Err("Loại router không được hỗ trợ.".into());
    }
    c.url = normalize(&c.url, &c.kind)?;
    c.name = c.name.trim().chars().take(80).collect();
    if c.name.is_empty() {
        c.name = host(&c.url);
    }
    c.username = c.username.trim().into();
    if c.parent.is_empty() {
        c.parent = "main".into();
    }
    let mut configs = m.configs.clone().unwrap_or_default();
    let old = if c.id.is_empty() {
        None
    } else {
        Some(
            configs
                .iter()
                .find(|o| o.id == c.id)
                .cloned()
                .ok_or("Không tìm thấy router.")?,
        )
    };
    if old.is_none() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        c.id = format!("r{stamp:x}");
    }
    if host(&ctx.router.url) == host(&c.url)
        || configs
            .iter()
            .any(|o| o.id != c.id && host(&o.url) == host(&c.url))
    {
        return Err("Router này đã có trong danh sách.".into());
    }
    validate_parent(&c, &configs, &m)?;
    c.mac = old
        .as_ref()
        .filter(|o| o.kind == c.kind)
        .map(|o| o.mac.clone())
        .unwrap_or_default();

    let mut password = input.password;
    if c.kind == "ping" {
        c.username.clear();
        password.clear();
    } else {
        if c.username.is_empty() {
            return Err("Nhập tên đăng nhập.".into());
        }
        if password.is_empty()
            && let Some(o) = &old
            && o.url == c.url
            && o.kind == c.kind
            && o.username == c.username
        {
            password = m
                .credentials
                .get(&c.id)
                .cloned()
                .or_else(|| {
                    if old.as_ref().is_some_and(|o| o.session_only) {
                        None
                    } else {
                        vault::load_secondary(&c.id)
                    }
                })
                .map(|(_, p)| p)
                .unwrap_or_default();
        }
        if password.is_empty() {
            return Err("Nhập mật khẩu router.".into());
        }
    }

    let result = secondary(c.clone(), password.clone()).await;
    if c.kind != "ping"
        && let Err(e) = &result
    {
        return Err(e.message.clone());
    }
    if let Ok(r) = &result {
        let mac = &r.nodes[0].mac;
        if valid_mac(mac) {
            if configs.iter().any(|o| o.id != c.id && &o.mac == mac) {
                return Err("Router có MAC này đã được thêm bằng một địa chỉ khác.".into());
            }
            c.mac = mac.clone();
        }
    }
    configs.retain(|o| o.id != c.id);
    if let Some(o) = &old {
        let pos = m
            .configs
            .as_ref()
            .and_then(|v| v.iter().position(|x| x.id == o.id))
            .unwrap_or(configs.len());
        configs.insert(pos.min(configs.len()), c.clone());
    } else {
        configs.push(c.clone());
    }

    let remember = input
        .remember
        .unwrap_or_else(|| !old.as_ref().is_some_and(|o| o.session_only));
    c.session_only = c.kind != "ping" && !remember;
    if let Some(saved) = configs.iter_mut().find(|o| o.id == c.id) {
        saved.session_only = c.session_only;
    }
    let mut keychain_warning = false;
    if c.kind != "ping" {
        keychain_warning = if remember {
            vault::save_secondary(&c.id, &c.username, &password).is_err()
        } else {
            vault::clear_secondary(&c.id).is_err()
        };
    }
    if let Err(e) = save_configs(&ctx.dir, &configs) {
        // Restore the previous credential if the configuration could not be saved.
        if old.as_ref().is_some_and(|o| o.session_only) {
            let _ = vault::clear_secondary(&c.id);
        } else if let Some((u, p)) = old.as_ref().and_then(|o| m.credentials.get(&o.id).cloned()) {
            let _ = vault::save_secondary(&c.id, &u, &p);
        } else if old.is_none() && c.kind != "ping" {
            let _ = vault::clear_secondary(&c.id);
        }
        return Err(e);
    }
    if c.kind == "ping" {
        m.credentials.remove(&c.id);
        if old.as_ref().is_some_and(|o| o.kind != "ping") {
            let _ = vault::clear_secondary(&c.id);
        }
    } else {
        m.credentials
            .insert(c.id.clone(), (c.username.clone(), password));
    }
    let mut entry = Entry::default();
    let mut result = result;
    if keychain_warning && let Ok(r) = &mut result {
        r.nodes[0].warnings.push("keychain".into());
    }
    record(&mut entry, result);
    m.entries.insert(c.id.clone(), entry);
    m.configs = Some(configs);
    Ok(output(&m, &ctx))
}

#[tauri::command]
pub async fn scan_secondary_routers(
    state: State<'_, AppState>,
) -> Result<Vec<crate::scan::Found>, String> {
    let (known, excluded, links, routers) = {
        let m = state.multi.lock().await;
        let ctx = context(&state).await?;
        if ctx.demo {
            return Ok(vec![crate::scan::Found {
                ip: "192.168.3.1".into(),
                url: "https://192.168.3.1".into(),
                kind: "zte".into(),
                name: "ZTE H196A".into(),
                parent: "main".into(),
            }]);
        }
        let configs = match &m.configs {
            Some(c) => c.clone(),
            None => load_configs(&ctx.dir)?,
        };
        let mut known = vec![host(&ctx.router.url)];
        let mut excluded: HashSet<String> = known.iter().cloned().collect();
        for c in &configs {
            known.push(host(&c.url));
            excluded.insert(host(&c.url));
        }
        let mut links: Vec<(String, String, String)> = Vec::new();
        let readings = std::iter::once(&m.primary).chain(m.entries.values());
        for e in readings {
            if let Some(r) = &e.reading {
                for n in &r.nodes {
                    if !n.ip.is_empty() {
                        excluded.insert(n.ip.clone());
                    }
                }
                for c in &r.clients {
                    if c.online && !c.ip.is_empty() {
                        known.push(c.ip.clone());
                        links.push((c.ip.clone(), c.parent.clone(), c.name.clone()));
                    }
                }
            }
        }
        let routers: Vec<(String, String)> = configs
            .iter()
            .map(|c| (c.id.clone(), host(&c.url)))
            .collect();
        (known, excluded, links, routers)
    };
    let ips = tauri::async_runtime::spawn_blocking(move || {
        crate::scan::candidates(&known, &crate::lan::local_ipv4s(), true)
    })
    .await
    .map_err(|e| e.to_string())?;
    let ips = ips
        .into_iter()
        .filter(|ip| !excluded.contains(&ip.to_string()))
        .collect();
    let mut found = crate::scan::scan(ips).await?;
    for (ip, parent, name) in &links {
        let lower = name.to_lowercase();
        if !excluded.contains(ip)
            && !found.iter().any(|f| &f.ip == ip)
            && [
                "xiaomi", "miwifi", "router", "redmi", "tp-link", "tplink", "zte", "openwrt",
            ]
            .iter()
            .any(|k| lower.contains(k))
        {
            found.push(crate::scan::Found {
                ip: ip.clone(),
                url: format!("http://{ip}"),
                kind: "ping".into(),
                name: name.clone(),
                parent: parent.clone(),
            });
        }
    }
    let same_subnet = |a: &str, b: &str| {
        a.rsplit_once('.')
            .zip(b.rsplit_once('.'))
            .is_some_and(|((x, _), (y, _))| x == y)
    };
    for f in &mut found {
        if let Some((_, parent, _)) = links.iter().find(|(ip, _, _)| ip == &f.ip) {
            f.parent = parent.clone();
        } else if let Some((id, _)) = routers.iter().find(|(_, ip)| same_subnet(ip, &f.ip)) {
            f.parent = id.clone();
        }
    }
    found.sort_by_key(|f| f.kind == "ping");
    Ok(found)
}

#[tauri::command]
pub async fn remove_secondary_router(
    state: State<'_, AppState>,
    id: String,
) -> Result<Unified, String> {
    let mut m = state.multi.lock().await;
    let ctx = context(&state).await?;
    prepare(&mut m, &ctx)?;
    if ctx.demo {
        return Err("Chế độ Demo không thay đổi cấu hình.".into());
    }
    let mut configs = m.configs.clone().unwrap_or_default();
    let removed = configs
        .iter()
        .find(|c| c.id == id)
        .cloned()
        .ok_or("Không tìm thấy router.")?;
    configs.retain(|c| c.id != id);
    for c in &mut configs {
        if source_id(&c.parent) == id {
            c.parent = removed.parent.clone();
        }
    }
    save_configs(&ctx.dir, &configs)?;
    m.configs = Some(configs);
    m.entries.remove(&id);
    m.credentials.remove(&id);
    if removed.kind != "ping" {
        vault::clear_secondary(&id)?;
    }
    Ok(output(&m, &ctx))
}

fn demo() -> Reading {
    let now = now_secs();
    let history: Vec<Sample> = (0..20)
        .map(|i| Sample {
            down: 12.0 + ((i * 7) % 11) as f64,
            up: 2.0 + ((i * 3) % 5) as f64,
        })
        .collect();
    let controller = Node {
        id: "demo-zte".into(),
        parent: "main".into(),
        name: "ZTE Controller".into(),
        kind: "zte".into(),
        role: "controller".into(),
        ip: "192.168.2.253".into(),
        mac: "02:00:00:00:01:01".into(),
        model: "ZTE H196A".into(),
        firmware: "Demo".into(),
        status: "online".into(),
        updated_at: Some(now),
        cpu: "8% / 12%".into(),
        memory: Some(48),
        uptime: Some(86400),
        connection: "LAN1".into(),
        link_speed: "1000 Mbps".into(),
        download_mbps: Some(18.4),
        upload_mbps: Some(3.2),
        history: history.clone(),
        ports: vec![
            Port {
                name: "WAN".into(),
                up: true,
                speed: "1000 Mbps".into(),
                down_bytes: Some(4_200_000_000),
                up_bytes: Some(820_000_000),
                down_mbps: Some(18.4),
                up_mbps: Some(3.2),
                errors: None,
            },
            Port {
                name: "LAN1".into(),
                ..Port::default()
            },
            Port {
                name: "LAN2".into(),
                up: true,
                speed: "1000 Mbps".into(),
                down_bytes: Some(1_200_000_000),
                up_bytes: Some(240_000_000),
                down_mbps: Some(6.1),
                up_mbps: Some(1.2),
                errors: None,
            },
        ],
        wireless: vec![
            Wifi {
                id: "SSID1".into(),
                ssid: "Home".into(),
                enabled: true,
                channel: Some(3),
                band: "2.4GHz".into(),
            },
            Wifi {
                id: "SSID5".into(),
                ssid: "Home".into(),
                enabled: true,
                channel: Some(48),
                band: "5GHz".into(),
            },
        ],
        ..Node::default()
    };
    let agent = Node {
        id: "demo-zte/02:00:00:00:01:02".into(),
        parent: "demo-zte".into(),
        name: "ZTE Mesh".into(),
        kind: "zte".into(),
        role: "agent".into(),
        ip: "192.168.2.2".into(),
        mac: "02:00:00:00:01:02".into(),
        model: "ZTE H196A".into(),
        status: "online".into(),
        updated_at: Some(now),
        connection: "5 GHz".into(),
        rssi: Some(-67),
        link_speed: "867 Mbps".into(),
        ..Node::default()
    };
    let xiaomi = Node {
        id: "demo-xiaomi".into(),
        parent: "main".into(),
        name: "Xiaomi R4AC".into(),
        kind: "ping".into(),
        role: "secondary".into(),
        ip: "192.168.1.2".into(),
        status: "online".into(),
        updated_at: Some(now),
        connection: "LAN2".into(),
        link_speed: "100 Mbps".into(),
        latency_ms: Some(3),
        warnings: vec!["ping".into()],
        ..Node::default()
    };
    let clients = [
        (
            "02:00:00:00:01:11",
            "192.168.2.8",
            "iPhone",
            "demo-zte",
            "5 GHz",
            Some(-52),
            4.2,
        ),
        (
            "02:00:00:00:01:12",
            "192.168.2.9",
            "Work-Laptop",
            "demo-zte",
            "5 GHz",
            Some(-46),
            8.1,
        ),
        (
            "02:00:00:00:01:13",
            "192.168.2.10",
            "Bedroom-TV",
            "demo-zte/02:00:00:00:01:02",
            "5 GHz",
            Some(-78),
            3.6,
        ),
        (
            "02:00:00:00:01:14",
            "192.168.2.11",
            "Tablet",
            "demo-zte/02:00:00:00:01:02",
            "2.4 GHz",
            Some(-61),
            1.1,
        ),
        (
            "02:00:00:00:00:04",
            "192.168.2.12",
            "MacBook-Pro",
            "demo-zte",
            "5 GHz",
            Some(-55),
            2.0,
        ),
    ]
    .into_iter()
    .map(|(mac, ip, name, parent, conn, rssi, down)| Client {
        mac: mac.into(),
        name: name.into(),
        ip: ip.into(),
        ips: vec![ip.into()],
        parent: parent.into(),
        connection: conn.into(),
        ssid: "Home".into(),
        online: true,
        rssi,
        download_mbps: Some(down),
        upload_mbps: Some(down / 5.0),
        connected_secs: Some(3600),
        mode: "802.11ac".into(),
        ..Client::default()
    })
    .collect();
    Reading {
        nodes: vec![controller, agent, xiaomi],
        clients,
        at: Some(Instant::now()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_devices_by_mac_and_keeps_router_links() {
        let mut r = demo();
        let main = Node {
            id: "main".into(),
            name: "Main".into(),
            ports: vec![Port {
                name: "LAN1".into(),
                up: true,
                speed: "1000 Mbps".into(),
                ..Port::default()
            }],
            ..Node::default()
        };
        r.nodes.insert(0, main);
        r.clients.insert(
            0,
            Client {
                mac: "02:00:00:00:00:04".into(),
                name: "MacBook-Pro".into(),
                ip: "192.168.1.20".into(),
                ips: vec!["192.168.1.20".into()],
                parent: "main".into(),
                online: false,
                sources: vec!["Main".into()],
                ..Client::default()
            },
        );
        r.clients.push(Client {
            mac: "02:00:00:00:01:01".into(),
            parent: "main".into(),
            online: true,
            ..Client::default()
        });
        let nicks = BTreeMap::from([("02:00:00:00:00:04".into(), "Laptop".into())]);
        let merged = merge(r, &nicks);
        assert_eq!(merged.clients.len(), 5);
        let c = merged
            .clients
            .iter()
            .find(|c| c.mac == "02:00:00:00:00:04")
            .unwrap();
        assert_eq!(c.parent, "demo-zte");
        assert_eq!(c.name, "Laptop");
        assert_eq!(c.ips, vec!["192.168.2.12", "192.168.1.20"]);
    }

    #[test]
    fn retains_stale_data_and_stops_after_rejected_login() {
        let mut e = Entry::default();
        record(&mut e, Ok(demo()));
        record(&mut e, Err(AppError::new("LOGIN_REJECTED", "rejected")));
        assert!(e.paused);
        let mut out = Reading::default();
        append(
            &e,
            Node {
                id: "demo-zte".into(),
                ..Node::default()
            },
            &mut out,
        );
        assert!(out.nodes.iter().all(|n| n.status == "stale"));
        assert!(out.clients.iter().all(|c| c.stale));
    }

    #[test]
    fn validates_addresses_and_parent_cycles() {
        assert_eq!(
            normalize("192.168.2.253", "zte").unwrap(),
            "https://192.168.2.253"
        );
        assert!(normalize("https://example.com", "zte").is_err());
        assert!(normalize("https://user:pass@192.168.1.2", "zte").is_err());
        let a = RouterConfig {
            id: "a".into(),
            parent: "b".into(),
            ..RouterConfig::default()
        };
        let b = RouterConfig {
            id: "b".into(),
            parent: "a".into(),
            ..RouterConfig::default()
        };
        assert!(validate_parent(&a, &[a.clone(), b], &MultiState::default()).is_err());
    }
}
