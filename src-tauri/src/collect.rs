use crate::adapter::RouterAdapter;
use crate::history::{HistoryStore, mbps, now_secs};
use crate::models::*;
use crate::{AppState, Backend, apply_local};
use std::sync::atomic::Ordering;
use std::time::Duration;

pub fn adapter_of(backend: &Backend) -> RouterAdapter {
    match backend {
        Backend::None => RouterAdapter::None,
        Backend::Mock(_) => RouterAdapter::Demo,
        Backend::Huawei(_) => RouterAdapter::Huawei,
        Backend::OpenWrt(_) => RouterAdapter::OpenWrt,
    }
}

pub async fn collect_once(state: &AppState) {
    if state
        .collecting
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let _ = sample(state).await;
    state.collecting.store(false, Ordering::SeqCst);
}

async fn sample(state: &AppState) {
    let kind = {
        let inner = state.inner.lock().await;
        adapter_of(&inner.backend)
    };
    if kind == RouterAdapter::None {
        return;
    }
    let traffic = read_traffic(state, kind).await;
    let devices = read_devices(state, kind).await.ok();
    let wan = read_wan(state, kind).await;
    let optic = read_optic(state, kind).await;
    let system = read_system(state, kind).await;
    let stations = read_stations(state, kind).await.unwrap_or_default();
    let ssid = read_ssid(state, kind).await.unwrap_or_default();
    let ports = read_eth(state, kind).await.unwrap_or_default();

    let mut alerts = Vec::new();
    let mut history = state.history.lock().await;
    if let Ok(sample) = &traffic
        && !sample.warmup
    {
        history.push_sample(now_secs(), sample.download_mbps, sample.upload_mbps);
    }
    let now = now_secs();
    let ssid_rates = ssid_link_rates(&history, &ssid, now);
    let lan_rates = lan_link_rates(&history, &ports, now);
    history.attach_links(now, ssid_rates, lan_rates);
    if let Some(devices) = &devices {
        note_devices(&mut history, devices);
    }
    note_wan(&mut history, wan.as_ref().ok(), &mut alerts);
    note_uptime(
        &mut history,
        system.as_ref().ok().and_then(|s| s.uptime_secs),
        &mut alerts,
    );
    for station in &stations {
        if station.rssi.is_some_and(|rssi| rssi < -75) {
            alerts.push(AlertItem {
                kind: "weak-wifi".into(),
                severity: "warn".into(),
                message: format!("Sóng yếu trên {}", station.mac),
                mac: Some(station.mac.clone()),
            });
        }
    }
    if let Ok(optic) = &optic
        && let Ok(rx) = optic.rx_power.parse::<f64>()
        && !(-27.0..=-8.0).contains(&rx)
    {
        alerts.push(AlertItem {
            kind: "optic".into(),
            severity: "warn".into(),
            message: format!("Công suất quang thu {rx} dBm ngoài khoảng −27…−8"),
            mac: None,
        });
    }
    note_ssid(&mut history, &ssid);
    note_lan(&mut history, &ports);
    history.primed = true;
    drop(history);
    if kind != RouterAdapter::Demo {
        crate::watch::review(state, devices.as_deref(), wan.as_ref().ok(), &mut alerts).await;
    }
    *state.alerts.lock().await = alerts;
}

fn note_devices(history: &mut HistoryStore, devices: &[Device]) {
    let online: Vec<String> = devices
        .iter()
        .filter(|d| d.online)
        .map(|d| d.mac.clone())
        .collect();
    if !history.seen_macs.is_empty() {
        for mac in &online {
            if !history.seen_macs.iter().any(|seen| seen == mac) {
                history.push_event("join", &format!("Thiết bị vào mạng {mac}"));
            }
        }
        let previous = history.seen_macs.clone();
        for mac in previous {
            if !online.iter().any(|now| now == &mac) {
                history.push_event("leave", &format!("Thiết bị rời mạng {mac}"));
            }
        }
    }
    if !online.is_empty() {
        history.seen_macs = online;
    }
}

fn note_wan(history: &mut HistoryStore, wan: Option<&WanStatus>, alerts: &mut Vec<AlertItem>) {
    let Some(wan) = wan else { return };
    if history.primed {
        if history.wan_up == Some(true) && !wan.connected {
            history.push_event("wan-down", "Mất kết nối Internet");
        }
        if let (Some(prev), Some(next)) = (&history.wan_ip, &wan.ip)
            && prev != next
        {
            history.push_event("wan-ip", &format!("WAN đổi IP từ {prev} sang {next}"));
        }
    }
    if !wan.connected {
        alerts.push(AlertItem {
            kind: "wan-down".into(),
            severity: "bad".into(),
            message: "Internet đang mất kết nối".into(),
            mac: None,
        });
    }
    history.wan_up = Some(wan.connected);
    history.wan_ip = wan.ip.clone();
}

fn note_uptime(history: &mut HistoryStore, uptime: Option<u64>, alerts: &mut Vec<AlertItem>) {
    if let (Some(prev), Some(next)) = (history.uptime, uptime)
        && next + 30 < prev
    {
        history.push_event("reboot", "Modem vừa khởi động lại");
        alerts.push(AlertItem {
            kind: "reboot".into(),
            severity: "warn".into(),
            message: "Modem vừa khởi động lại".into(),
            mac: None,
        });
    }
    if uptime.is_some() {
        history.uptime = uptime;
    }
}

fn note_ssid(history: &mut HistoryStore, rows: &[SsidTraffic]) {
    let now = now_secs();
    for row in rows {
        if let Some((sent, recv, _)) = history.ssid_prev.get(&row.index).copied()
            && (row.sent < sent || row.received < recv)
        {
            history.push_event("counter-reset", &format!("Bộ đếm {} bị reset", row.ssid));
        }
        history
            .ssid_prev
            .insert(row.index, (row.sent, row.received, now));
    }
}

fn note_lan(history: &mut HistoryStore, ports: &[EthPort]) {
    let now = now_secs();
    for port in ports {
        let (Some(rx), Some(tx)) = (port.rx_bytes, port.tx_bytes) else {
            continue;
        };
        history.lan_prev.insert(port.port, (tx, rx, now));
    }
}

fn ssid_link_rates(
    history: &HistoryStore,
    rows: &[SsidTraffic],
    now: u64,
) -> Vec<(String, Option<f64>, Option<f64>)> {
    rows.iter()
        .map(|row| {
            let (down, up) = history
                .ssid_prev
                .get(&row.index)
                .map(|(sent, recv, at)| {
                    let secs = now.saturating_sub(*at) as f64;
                    (mbps(*recv, row.received, secs), mbps(*sent, row.sent, secs))
                })
                .unwrap_or((None, None));
            (row.ssid.clone(), down, up)
        })
        .collect()
}

fn lan_link_rates(
    history: &HistoryStore,
    ports: &[EthPort],
    now: u64,
) -> Vec<(String, Option<f64>, Option<f64>)> {
    ports
        .iter()
        .map(|port| {
            let (down, up) = match (
                history.lan_prev.get(&port.port).copied(),
                port.rx_bytes,
                port.tx_bytes,
            ) {
                (Some((tx, rx, at)), Some(next_rx), Some(next_tx)) => {
                    let secs = now.saturating_sub(at) as f64;
                    (mbps(rx, next_rx, secs), mbps(tx, next_tx, secs))
                }
                _ => (None, None),
            };
            (format!("LAN{}", port.port), down, up)
        })
        .collect()
}

pub async fn ssid_rates(state: &AppState) -> Result<Vec<SsidTraffic>, String> {
    let kind = adapter_of(&state.inner.lock().await.backend);
    let mut rows = read_ssid(state, kind).await?;
    let history = state.history.lock().await;
    let now = now_secs();
    for row in &mut rows {
        if let Some((sent, recv, at)) = history.ssid_prev.get(&row.index).copied() {
            let secs = now.saturating_sub(at) as f64;
            row.upload_mbps = mbps(sent, row.sent, secs);
            row.download_mbps = mbps(recv, row.received, secs);
        }
    }
    Ok(rows)
}

pub(crate) async fn read_traffic(
    state: &AppState,
    kind: RouterAdapter,
) -> Result<TrafficSample, String> {
    match kind {
        RouterAdapter::Demo => {
            let mut inner = state.inner.lock().await;
            match &mut inner.backend {
                Backend::Mock(m) => m.traffic().map_err(|e| e.message),
                _ => Err("demo".into()),
            }
        }
        RouterAdapter::Huawei => {
            let h = huawei(state).await?;
            let mut h = h.lock().await;
            h.traffic().await.map_err(|e| e.message)
        }
        RouterAdapter::OpenWrt => {
            let o = openwrt(state).await?;
            let mut o = o.lock().await;
            o.traffic().await.map_err(|e| e.message)
        }
        RouterAdapter::None => Err("offline".into()),
    }
}

pub(crate) async fn read_devices(
    state: &AppState,
    kind: RouterAdapter,
) -> Result<Vec<Device>, String> {
    let devices = match kind {
        RouterAdapter::Demo => {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::Mock(m) => m.devices().map_err(|e| e.message)?,
                _ => return Err("demo".into()),
            }
        }
        RouterAdapter::Huawei => huawei(state)
            .await?
            .lock()
            .await
            .devices()
            .await
            .map_err(|e| e.message)?,
        RouterAdapter::OpenWrt => openwrt(state)
            .await?
            .lock()
            .await
            .devices()
            .await
            .map_err(|e| e.message)?,
        RouterAdapter::None => return Err("offline".into()),
    };
    let inner = state.inner.lock().await;
    Ok(apply_local(&inner, devices))
}

pub(crate) async fn read_wan(state: &AppState, kind: RouterAdapter) -> Result<WanStatus, String> {
    match kind {
        RouterAdapter::Huawei => huawei(state)
            .await?
            .lock()
            .await
            .wan()
            .await
            .map_err(|e| e.message),
        RouterAdapter::OpenWrt => openwrt(state)
            .await?
            .lock()
            .await
            .wan()
            .await
            .map_err(|e| e.message),
        RouterAdapter::Demo => Ok(WanStatus {
            ip: Some("192.0.2.1".into()),
            gateway: Some("192.0.2.254".into()),
            connected: true,
            dns: Some("192.0.2.53".into()),
            ddns: None,
            ntp: None,
            mode: Some("PPPoE".into()),
            vlan: Some(35),
            mtu: Some(1492),
            uptime_secs: Some(3600),
            ipv6: None,
            ipv6_dns: None,
        }),
        RouterAdapter::None => Err("offline".into()),
    }
}

async fn read_optic(state: &AppState, kind: RouterAdapter) -> Result<OpticStatus, String> {
    match kind {
        RouterAdapter::Huawei => huawei(state)
            .await?
            .lock()
            .await
            .optic()
            .await
            .map_err(|e| e.message),
        RouterAdapter::Demo => Ok(OpticStatus {
            link: "Up".into(),
            tx_power: "2.0".into(),
            rx_power: "-18.0".into(),
            temperature: "40".into(),
            voltage: Some("3300".into()),
            bias: Some("12".into()),
        }),
        _ => Err("unsupported".into()),
    }
}

pub(crate) async fn read_system(
    state: &AppState,
    kind: RouterAdapter,
) -> Result<SystemStatus, String> {
    match kind {
        RouterAdapter::Huawei => huawei(state)
            .await?
            .lock()
            .await
            .system()
            .await
            .map_err(|e| e.message),
        RouterAdapter::OpenWrt => openwrt(state)
            .await?
            .lock()
            .await
            .system()
            .await
            .map_err(|e| e.message),
        RouterAdapter::Demo => Ok(SystemStatus {
            cpu_percent: Some(18),
            uptime_secs: Some(90_061),
            memory_percent: Some(35),
            memory_used_kb: Some(180_000),
            memory_total_kb: Some(512_000),
            ..SystemStatus::default()
        }),
        RouterAdapter::None => Err("offline".into()),
    }
}

pub(crate) async fn read_stations(
    state: &AppState,
    kind: RouterAdapter,
) -> Result<Vec<WlanStation>, String> {
    match kind {
        RouterAdapter::Huawei => huawei(state)
            .await?
            .lock()
            .await
            .stations()
            .await
            .map_err(|e| e.message),
        RouterAdapter::Demo => Ok(vec![WlanStation {
            mac: "02:00:00:00:00:02".into(),
            rssi: Some(-55),
            tx_rate: Some(144),
            rx_rate: Some(130),
            noise: Some(-90),
            snr: Some(35),
            mode: Some("11ax".into()),
        }]),
        _ => Err("unsupported".into()),
    }
}

async fn read_ssid(state: &AppState, kind: RouterAdapter) -> Result<Vec<SsidTraffic>, String> {
    match kind {
        RouterAdapter::Huawei => huawei(state)
            .await?
            .lock()
            .await
            .ssid_traffic()
            .await
            .map_err(|e| e.message),
        RouterAdapter::Demo => {
            let tick = now_secs();
            Ok(vec![
                SsidTraffic {
                    index: 1,
                    ssid: "Home".into(),
                    sent: 1_000_000 + tick * 80_000,
                    received: 4_000_000 + tick * 240_000,
                    upload_mbps: None,
                    download_mbps: None,
                },
                SsidTraffic {
                    index: 2,
                    ssid: "Guest".into(),
                    sent: 200_000 + tick * 20_000,
                    received: 800_000 + tick * 40_000,
                    upload_mbps: None,
                    download_mbps: None,
                },
            ])
        }
        RouterAdapter::OpenWrt => {
            Err("OpenWrt ubus trong app này chưa đọc bộ đếm theo SSID.".into())
        }
        RouterAdapter::None => Err("Chưa kết nối.".into()),
    }
}

pub(crate) async fn read_eth(
    state: &AppState,
    kind: RouterAdapter,
) -> Result<Vec<EthPort>, String> {
    match kind {
        RouterAdapter::Huawei => huawei(state)
            .await?
            .lock()
            .await
            .eth_ports()
            .await
            .map_err(|e| e.message),
        RouterAdapter::Demo => {
            let tick = now_secs();
            Ok(vec![
                EthPort {
                    port: 1,
                    link: "Up".into(),
                    speed: "1000 Mbit/s".into(),
                    duplex: "Full-duplex".into(),
                    rx_errors: Some(0),
                    tx_errors: Some(0),
                    rx_bytes: Some(1_200_000_000 + tick * 120_000),
                    tx_bytes: Some(800_000_000 + tick * 40_000),
                },
                EthPort {
                    port: 2,
                    link: "Down".into(),
                    speed: "--".into(),
                    duplex: "--".into(),
                    rx_errors: Some(0),
                    tx_errors: Some(0),
                    rx_bytes: Some(0),
                    tx_bytes: Some(0),
                },
            ])
        }
        _ => Err("unsupported".into()),
    }
}

async fn huawei(
    state: &AppState,
) -> Result<std::sync::Arc<tokio::sync::Mutex<crate::huawei::HuaweiState>>, String> {
    match &state.inner.lock().await.backend {
        Backend::Huawei(h) => Ok(h.clone()),
        _ => Err("Không phải Huawei.".into()),
    }
}

async fn openwrt(
    state: &AppState,
) -> Result<std::sync::Arc<tokio::sync::Mutex<crate::openwrt::OpenWrtState>>, String> {
    match &state.inner.lock().await.backend {
        Backend::OpenWrt(o) => Ok(o.clone()),
        _ => Err("Không phải OpenWrt.".into()),
    }
}

pub async fn overview(state: &AppState) -> Result<OverviewReadings, String> {
    let at = now_secs().to_string();
    let kind = adapter_of(&state.inner.lock().await.backend);
    let source = if kind == RouterAdapter::Demo {
        "computed"
    } else {
        "router"
    };
    Ok(OverviewReadings {
        traffic: wrap(read_traffic(state, kind).await, source, &at),
        wan: wrap(read_wan(state, kind).await, source, &at),
        system: wrap(read_system(state, kind).await, source, &at),
        optic: wrap(read_optic(state, kind).await, source, &at),
    })
}

fn wrap<T>(result: Result<T, String>, source: &str, at: &str) -> Reading<T> {
    match result {
        Ok(value) => Reading {
            value: Some(value),
            source: source.into(),
            at: at.into(),
            reason: None,
        },
        Err(reason) => Reading::missing(
            if reason.to_lowercase().contains("unsupported") || reason.contains("không") {
                "unsupported"
            } else {
                "unread"
            },
            reason,
            at.into(),
        ),
    }
}

pub async fn diagnose(state: &AppState) -> DiagnoseReport {
    let mut steps = Vec::new();
    let computer = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .ok();
    let computer_ok = if let Some(client) = computer {
        client
            .get("https://connectivitycheck.gstatic.com/generate_204")
            .send()
            .await
            .map(|res| res.status().as_u16() == 204 || res.status().is_success())
            .unwrap_or(false)
    } else {
        false
    };
    steps.push(DiagnoseStep {
        id: "computer".into(),
        ok: computer_ok,
        detail: if computer_ok {
            "Máy này ra được Internet.".into()
        } else {
            "Máy này không ra được Internet.".into()
        },
    });

    let (reachable, authenticated) = {
        let snap_router = state.inner.lock().await.router.reachable;
        let auth = match &state.inner.lock().await.backend {
            Backend::Mock(m) => m.authenticated,
            Backend::Huawei(h) => h.lock().await.session.is_some(),
            Backend::OpenWrt(o) => o.lock().await.token.is_some(),
            Backend::None => false,
        };
        (snap_router, auth)
    };
    steps.push(DiagnoseStep {
        id: "modem".into(),
        ok: reachable && authenticated,
        detail: if reachable && authenticated {
            "Đã đăng nhập modem.".into()
        } else if reachable {
            "Modem trả lời nhưng chưa đăng nhập.".into()
        } else {
            "Không thấy modem trên LAN.".into()
        },
    });

    let dns_ok = tokio::task::spawn_blocking(|| {
        std::net::ToSocketAddrs::to_socket_addrs(&("example.com", 80)).is_ok()
    })
    .await
    .unwrap_or(false);
    steps.push(DiagnoseStep {
        id: "dns".into(),
        ok: dns_ok,
        detail: if dns_ok {
            "Phân giải được example.com.".into()
        } else {
            "Không phân giải được tên miền.".into()
        },
    });

    let kind = adapter_of(&state.inner.lock().await.backend);
    let wan_ok = read_wan(state, kind)
        .await
        .map(|w| w.connected)
        .unwrap_or(false);
    steps.push(DiagnoseStep {
        id: "internet".into(),
        ok: wan_ok,
        detail: if wan_ok {
            "WAN đang có địa chỉ Internet.".into()
        } else {
            "WAN chưa có địa chỉ Internet.".into()
        },
    });

    let failed = steps.iter().find(|s| !s.ok).map(|s| s.id.clone());
    DiagnoseReport { steps, failed }
}
