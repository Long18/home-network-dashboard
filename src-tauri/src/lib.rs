mod error;
mod huawei;
mod lan;
mod mock;
mod models;
mod openwrt;
mod parse;
mod store;
mod update;

use crate::error::{AppError, AppResult};
use crate::huawei::HuaweiState;
use crate::lan::{is_host_identity, local_macs};
use crate::mock::MockState;
use crate::models::*;
use crate::openwrt::OpenWrtState;
use crate::store::LocalStore;
use std::path::PathBuf;
use tauri::{Manager, State};
use tokio::sync::Mutex;

enum Backend {
    None,
    Mock(MockState),
    Huawei(HuaweiState),
    OpenWrt(OpenWrtState),
}

struct Inner {
    store: LocalStore,
    config_dir: PathBuf,
    backend: Backend,
    router: RouterInfo,
    lock: Option<LoginLock>,
    capabilities: Capabilities,
}

pub struct AppState {
    inner: Mutex<Inner>,
}

fn map_err(err: AppError) -> String {
    serde_json::to_string(&err).unwrap_or(err.message)
}

fn persist(inner: &Inner) {
    inner.store.save(inner.config_dir.clone());
}

fn protected_macs(inner: &Inner) -> Vec<String> {
    let mut macs = inner.store.protected.clone();
    for mac in local_macs() {
        if !macs.contains(&mac) {
            macs.push(mac);
        }
    }
    macs
}

fn apply_local(inner: &Inner, mut devices: Vec<Device>) -> Vec<Device> {
    let protected = protected_macs(inner);
    for d in &mut devices {
        if let Some(nick) = inner.store.nicknames.get(&d.mac) {
            d.name = nick.clone();
        }
        d.protected = protected.iter().any(|m| m == &d.mac) || is_host_identity(&d.mac, &d.ip);
    }
    devices
}

fn snapshot(inner: &Inner) -> Snapshot {
    let (authenticated, username, provider, demo) = match &inner.backend {
        Backend::None => (false, None, inner.router.provider.clone(), false),
        Backend::Mock(m) => (m.authenticated, m.username.clone(), m.kind.clone(), true),
        Backend::Huawei(h) => (
            h.session.is_some(),
            h.session.as_ref().map(|s| s.username.clone()),
            "huawei".into(),
            false,
        ),
        Backend::OpenWrt(o) => (
            o.token.is_some(),
            o.username.clone(),
            "openwrt".into(),
            false,
        ),
    };
    Snapshot {
        authenticated,
        username,
        provider,
        demo,
        router: inner.router.clone(),
        lock: inner.lock.clone(),
        capabilities: inner.capabilities.clone(),
        local_macs: local_macs(),
        protected: protected_macs(inner),
        theme: inner.store.theme.clone(),
    }
}

#[tauri::command]
async fn get_snapshot(state: State<'_, AppState>) -> Result<Snapshot, String> {
    Ok(snapshot(&*state.inner.lock().await))
}

#[tauri::command]
async fn save_settings(
    state: State<'_, AppState>,
    router_url: String,
    provider: String,
    theme: String,
) -> Result<Snapshot, String> {
    crate::lan::assert_lan_url(&router_url).map_err(map_err)?;
    let mut inner = state.inner.lock().await;
    inner.store.router_url = router_url;
    inner.store.provider = provider;
    inner.store.theme = theme;
    persist(&inner);
    Ok(snapshot(&inner))
}

#[tauri::command]
async fn set_nickname(
    state: State<'_, AppState>,
    mac: String,
    name: String,
) -> Result<Snapshot, String> {
    let mut inner = state.inner.lock().await;
    inner
        .store
        .nicknames
        .insert(crate::parse::norm_mac(&mac), name);
    persist(&inner);
    Ok(snapshot(&inner))
}

#[tauri::command]
async fn set_protected(
    state: State<'_, AppState>,
    mac: String,
    on: bool,
) -> Result<Snapshot, String> {
    let mut inner = state.inner.lock().await;
    inner.store.protect(&mac, on);
    persist(&inner);
    Ok(snapshot(&inner))
}

#[tauri::command]
async fn get_log(state: State<'_, AppState>) -> Result<Vec<LogEntry>, String> {
    Ok(state.inner.lock().await.store.log.clone())
}

#[tauri::command]
async fn detect_router(
    state: State<'_, AppState>,
    demo: Option<String>,
) -> Result<Snapshot, String> {
    if let Some(kind) = demo {
        let mut inner = state.inner.lock().await;
        inner.backend = if kind == "openwrt" {
            Backend::Mock(MockState::openwrt())
        } else {
            Backend::Mock(MockState::huawei())
        };
        inner.router = RouterInfo {
            reachable: true,
            provider: kind_provider(&inner),
            model: Some("Demo".into()),
            version: Some("fixture".into()),
            url: "demo://local".into(),
        };
        inner.capabilities = match &inner.backend {
            Backend::Mock(m) => m.capabilities(),
            _ => Capabilities::unknown(),
        };
        inner.lock = None;
        return Ok(snapshot(&inner));
    }
    let url = {
        let inner = state.inner.lock().await;
        inner.store.router_url.clone()
    };
    let prefer = {
        let inner = state.inner.lock().await;
        inner.store.provider.clone()
    };
    let detected = detect(&url, &prefer).await;
    let mut inner = state.inner.lock().await;
    match detected {
        Ok((info, backend, caps)) => {
            inner.router = info;
            inner.backend = backend;
            inner.capabilities = caps;
            inner.lock = None;
            Ok(snapshot(&inner))
        }
        Err(err) => {
            inner.router = RouterInfo {
                reachable: false,
                provider: "unsupported".into(),
                model: None,
                version: None,
                url,
            };
            inner.backend = Backend::None;
            inner.capabilities = Capabilities::unsupported();
            Err(map_err(err))
        }
    }
}

fn kind_provider(inner: &Inner) -> String {
    match &inner.backend {
        Backend::Mock(m) if m.kind == "mock-openwrt" => "mock-openwrt".into(),
        Backend::Mock(_) => "mock-huawei".into(),
        _ => inner.router.provider.clone(),
    }
}

async fn detect(url: &str, prefer: &str) -> AppResult<(RouterInfo, Backend, Capabilities)> {
    if (prefer == "huawei" || prefer == "auto")
        && let Ok(info) = HuaweiState::probe(url).await
    {
        let state = HuaweiState::new(url.into())?;
        let caps = state.capabilities.clone();
        return Ok((info, Backend::Huawei(state), caps));
    }
    if prefer == "openwrt" || prefer == "auto" {
        let http_url = if url.starts_with("https://") {
            url.replacen("https://", "http://", 1)
        } else {
            url.to_string()
        };
        for candidate in [url.to_string(), http_url] {
            if let Ok(info) = OpenWrtState::probe(&candidate).await {
                let state = OpenWrtState::new(candidate)?;
                let caps = state.capabilities.clone();
                return Ok((info, Backend::OpenWrt(state), caps));
            }
        }
    }
    Err(AppError::new(
        "UNSUPPORTED_DEVICE",
        "Không nhận diện được Huawei hay OpenWrt tại địa chỉ này.",
    ))
}

#[tauri::command]
async fn login(
    state: State<'_, AppState>,
    username: String,
    password: String,
) -> Result<Snapshot, String> {
    enum Kind {
        Mock,
        Huawei,
        OpenWrt,
        None,
    }
    let kind = {
        let inner = state.inner.lock().await;
        match &inner.backend {
            Backend::Mock(_) => Kind::Mock,
            Backend::Huawei(_) => Kind::Huawei,
            Backend::OpenWrt(_) => Kind::OpenWrt,
            Backend::None => Kind::None,
        }
    };
    match kind {
        Kind::None => Err(map_err(AppError::new(
            "UNSUPPORTED_DEVICE",
            "Chưa nhận diện router.",
        ))),
        Kind::Mock => {
            let mut inner = state.inner.lock().await;
            if let Backend::Mock(mock) = &mut inner.backend {
                mock.login(&username, &password).map_err(map_err)?;
                inner.capabilities = mock.capabilities();
                inner.store.push_log("login", &username, true, "demo");
                persist(&inner);
                Ok(snapshot(&inner))
            } else {
                unreachable!()
            }
        }
        Kind::Huawei => {
            let mut hw = {
                let mut inner = state.inner.lock().await;
                match std::mem::replace(&mut inner.backend, Backend::None) {
                    Backend::Huawei(h) => h,
                    other => {
                        inner.backend = other;
                        return Err(map_err(AppError::new(
                            "UNSUPPORTED_DEVICE",
                            "Không phải Huawei.",
                        )));
                    }
                }
            };
            let result = hw.login(&username, &password).await;
            let mut inner = state.inner.lock().await;
            match result {
                Ok(()) => {
                    inner.capabilities = hw.capabilities.clone();
                    inner.lock = None;
                    inner.store.push_log("login", &username, true, "huawei");
                    inner.backend = Backend::Huawei(hw);
                    persist(&inner);
                    Ok(snapshot(&inner))
                }
                Err(err) => {
                    inner.lock = hw.login_lock.clone();
                    inner.store.push_log("login", &username, false, &err.code);
                    inner.backend = Backend::Huawei(hw);
                    persist(&inner);
                    Err(map_err(err))
                }
            }
        }
        Kind::OpenWrt => {
            let mut ow = {
                let mut inner = state.inner.lock().await;
                match std::mem::replace(&mut inner.backend, Backend::None) {
                    Backend::OpenWrt(o) => o,
                    other => {
                        inner.backend = other;
                        return Err(map_err(AppError::new(
                            "UNSUPPORTED_DEVICE",
                            "Không phải OpenWrt.",
                        )));
                    }
                }
            };
            let result = ow.login(&username, &password).await;
            let mut inner = state.inner.lock().await;
            match result {
                Ok(()) => {
                    inner.capabilities = ow.capabilities.clone();
                    inner.store.push_log("login", &username, true, "openwrt");
                    inner.backend = Backend::OpenWrt(ow);
                    persist(&inner);
                    Ok(snapshot(&inner))
                }
                Err(err) => {
                    inner.store.push_log("login", &username, false, &err.code);
                    inner.backend = Backend::OpenWrt(ow);
                    persist(&inner);
                    Err(map_err(err))
                }
            }
        }
    }
}

#[tauri::command]
async fn logout(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let backend = {
        let mut inner = state.inner.lock().await;
        std::mem::replace(&mut inner.backend, Backend::None)
    };
    let backend = match backend {
        Backend::Huawei(mut h) => {
            h.logout().await;
            Backend::Huawei(h)
        }
        Backend::OpenWrt(mut o) => {
            o.logout().await;
            Backend::OpenWrt(o)
        }
        Backend::Mock(_) => Backend::None,
        Backend::None => Backend::None,
    };
    let mut inner = state.inner.lock().await;
    if matches!(backend, Backend::None) {
        inner.router = RouterInfo {
            reachable: false,
            provider: "unknown".into(),
            model: None,
            version: None,
            url: inner.store.router_url.clone(),
        };
        inner.capabilities = Capabilities::unknown();
    }
    inner.backend = backend;
    inner.store.push_log("logout", "session", true, "");
    persist(&inner);
    Ok(snapshot(&inner))
}

#[tauri::command]
async fn list_devices(state: State<'_, AppState>) -> Result<Vec<Device>, String> {
    enum Kind {
        Mock,
        Huawei,
        OpenWrt,
        None,
    }
    let kind = match &state.inner.lock().await.backend {
        Backend::Mock(_) => Kind::Mock,
        Backend::Huawei(_) => Kind::Huawei,
        Backend::OpenWrt(_) => Kind::OpenWrt,
        Backend::None => Kind::None,
    };
    let devices = match kind {
        Kind::None => {
            return Err(map_err(AppError::new(
                "UNSUPPORTED_DEVICE",
                "Chưa kết nối.",
            )));
        }
        Kind::Mock => {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::Mock(m) => m.devices().map_err(map_err)?,
                _ => unreachable!(),
            }
        }
        Kind::Huawei => {
            let hw_devices = {
                let inner = state.inner.lock().await;
                match &inner.backend {
                    Backend::Huawei(h) => h.devices().await.map_err(map_err)?,
                    _ => unreachable!(),
                }
            };
            let filter = {
                let inner = state.inner.lock().await;
                match &inner.backend {
                    Backend::Huawei(h) => h.mac_filter().await.ok(),
                    _ => None,
                }
            };
            hw_devices
                .into_iter()
                .map(|mut d| {
                    d.blocked = filter
                        .as_ref()
                        .map(|f| crate::parse::filter_marks_blocked(f, &d.mac))
                        .unwrap_or(false);
                    d
                })
                .collect()
        }
        Kind::OpenWrt => {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::OpenWrt(o) => o.devices().await.map_err(map_err)?,
                _ => unreachable!(),
            }
        }
    };
    let inner = state.inner.lock().await;
    Ok(apply_local(&inner, devices))
}

#[tauri::command]
async fn get_mac_filter(state: State<'_, AppState>) -> Result<MacFilter, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) => m.mac_filter().map_err(map_err),
        Backend::Huawei(h) => h.mac_filter().await.map_err(map_err),
        Backend::OpenWrt(_) => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "MAC filter Huawei không có trên OpenWrt.",
        ))),
        Backend::None => Err(map_err(AppError::new("UNAUTHENTICATED", "Chưa kết nối."))),
    }
}

#[tauri::command]
async fn set_block(state: State<'_, AppState>, mac: String, block: bool) -> Result<bool, String> {
    let protected = protected_macs(&*state.inner.lock().await);
    enum Kind {
        Mock,
        Huawei,
        Other,
    }
    let kind = match &state.inner.lock().await.backend {
        Backend::Mock(_) => Kind::Mock,
        Backend::Huawei(_) => Kind::Huawei,
        _ => Kind::Other,
    };
    let result = match kind {
        Kind::Mock => {
            let mut inner = state.inner.lock().await;
            match &mut inner.backend {
                Backend::Mock(m) => m.set_block(&mac, block, &protected).map_err(map_err),
                _ => unreachable!(),
            }
        }
        Kind::Huawei => {
            let mut hw = take_huawei(&state).await?;
            let result = hw.set_block(&mac, block, &protected).await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        Kind::Other => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "Không hỗ trợ chặn MAC.",
        ))),
    };
    let mut inner = state.inner.lock().await;
    inner.store.push_log(
        if block { "block" } else { "unblock" },
        &mac,
        result.is_ok(),
        "",
    );
    persist(&inner);
    result
}

#[tauri::command]
async fn kick_device(state: State<'_, AppState>, mac: String) -> Result<(), String> {
    let protected = protected_macs(&*state.inner.lock().await);
    enum Kind {
        Mock,
        Huawei,
        OpenWrt,
        None,
    }
    let kind = match &state.inner.lock().await.backend {
        Backend::Mock(_) => Kind::Mock,
        Backend::Huawei(_) => Kind::Huawei,
        Backend::OpenWrt(_) => Kind::OpenWrt,
        Backend::None => Kind::None,
    };
    let result = match kind {
        Kind::Mock => {
            let mut inner = state.inner.lock().await;
            match &mut inner.backend {
                Backend::Mock(m) => m.kick(&mac, &protected).map_err(map_err),
                _ => unreachable!(),
            }
        }
        Kind::Huawei => {
            let mut hw = take_huawei(&state).await?;
            let result = hw.kick(&mac, &protected).await.map_err(map_err);
            let caps = hw.capabilities.clone();
            put_huawei(&state, hw).await;
            state.inner.lock().await.capabilities = caps;
            result
        }
        Kind::OpenWrt => {
            let mut ow = take_openwrt(&state).await?;
            let result = ow.kick(&mac, &protected).await.map_err(map_err);
            let caps = ow.capabilities.clone();
            put_openwrt(&state, ow).await;
            state.inner.lock().await.capabilities = caps;
            result
        }
        Kind::None => Err(map_err(AppError::new("UNAUTHENTICATED", "Chưa kết nối."))),
    };
    let mut inner = state.inner.lock().await;
    inner.store.push_log("kick", &mac, result.is_ok(), "");
    persist(&inner);
    result
}

async fn take_huawei(state: &State<'_, AppState>) -> Result<HuaweiState, String> {
    let mut inner = state.inner.lock().await;
    match std::mem::replace(&mut inner.backend, Backend::None) {
        Backend::Huawei(h) => Ok(h),
        other => {
            inner.backend = other;
            Err(map_err(AppError::new(
                "UNSUPPORTED_DEVICE",
                "Không phải Huawei.",
            )))
        }
    }
}

async fn put_huawei(state: &State<'_, AppState>, hw: HuaweiState) {
    state.inner.lock().await.backend = Backend::Huawei(hw);
}

async fn take_openwrt(state: &State<'_, AppState>) -> Result<OpenWrtState, String> {
    let mut inner = state.inner.lock().await;
    match std::mem::replace(&mut inner.backend, Backend::None) {
        Backend::OpenWrt(o) => Ok(o),
        other => {
            inner.backend = other;
            Err(map_err(AppError::new(
                "UNSUPPORTED_DEVICE",
                "Không phải OpenWrt.",
            )))
        }
    }
}

async fn put_openwrt(state: &State<'_, AppState>, ow: OpenWrtState) {
    state.inner.lock().await.backend = Backend::OpenWrt(ow);
}

#[tauri::command]
async fn get_qos(state: State<'_, AppState>) -> Result<QosState, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) => {
            if m.kind == "mock-openwrt" {
                Err(map_err(AppError::new(
                    "UNSUPPORTED",
                    "DSCP Huawei không có trên OpenWrt mock.",
                )))
            } else {
                m.require_qos()
            }
        }
        Backend::Huawei(h) => h.qos().await.map_err(map_err),
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "QoS DSCP không khả dụng.",
        ))),
    }
}

impl MockState {
    fn require_qos(&self) -> Result<QosState, String> {
        if self.authenticated {
            Ok(self.qos.clone())
        } else {
            Err(map_err(AppError::new("UNAUTHENTICATED", "Cần đăng nhập.")))
        }
    }
}

#[tauri::command]
async fn set_qos(
    state: State<'_, AppState>,
    mac: String,
    dscp: u8,
    enabled: bool,
) -> Result<QosState, String> {
    enum Kind {
        Mock,
        Huawei,
        Other,
    }
    let kind = match &state.inner.lock().await.backend {
        Backend::Mock(_) => Kind::Mock,
        Backend::Huawei(_) => Kind::Huawei,
        _ => Kind::Other,
    };
    match kind {
        Kind::Mock => {
            let mut inner = state.inner.lock().await;
            match &mut inner.backend {
                Backend::Mock(m) => {
                    if !m.authenticated {
                        return Err(map_err(AppError::new("UNAUTHENTICATED", "Cần đăng nhập.")));
                    }
                    m.qos.enabled = enabled;
                    if enabled {
                        if !m.qos.managed_macs.contains(&mac) {
                            m.qos.managed_macs.push(mac);
                        }
                    } else {
                        m.qos.managed_macs.retain(|x| x != &mac);
                    }
                    Ok(m.qos.clone())
                }
                _ => unreachable!(),
            }
        }
        Kind::Huawei => {
            let mut hw = take_huawei(&state).await?;
            let result = hw.set_qos(&mac, dscp, enabled).await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        Kind::Other => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "QoS DSCP không khả dụng.",
        ))),
    }
}

#[tauri::command]
async fn get_traffic(state: State<'_, AppState>) -> Result<TrafficSample, String> {
    enum Kind {
        Mock,
        Huawei,
        OpenWrt,
        None,
    }
    let kind = match &state.inner.lock().await.backend {
        Backend::Mock(_) => Kind::Mock,
        Backend::Huawei(_) => Kind::Huawei,
        Backend::OpenWrt(_) => Kind::OpenWrt,
        Backend::None => Kind::None,
    };
    match kind {
        Kind::Mock => {
            let mut inner = state.inner.lock().await;
            match &mut inner.backend {
                Backend::Mock(m) => m.traffic().map_err(map_err),
                _ => unreachable!(),
            }
        }
        Kind::Huawei => {
            let mut hw = take_huawei(&state).await?;
            let result = hw.traffic().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        Kind::OpenWrt => {
            let mut ow = take_openwrt(&state).await?;
            let result = ow.traffic().await.map_err(map_err);
            put_openwrt(&state, ow).await;
            result
        }
        Kind::None => Err(map_err(AppError::new("UNAUTHENTICATED", "Chưa kết nối."))),
    }
}

#[tauri::command]
async fn get_destinations(state: State<'_, AppState>) -> Result<Destinations, String> {
    enum Kind {
        Mock,
        Huawei,
        OpenWrt,
        None,
    }
    let kind = match &state.inner.lock().await.backend {
        Backend::Mock(_) => Kind::Mock,
        Backend::Huawei(_) => Kind::Huawei,
        Backend::OpenWrt(_) => Kind::OpenWrt,
        Backend::None => Kind::None,
    };
    match kind {
        Kind::Mock => {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::Mock(m) => m.destinations().map_err(map_err),
                _ => unreachable!(),
            }
        }
        Kind::Huawei => {
            let mut hw = take_huawei(&state).await?;
            let dest = hw.destinations().await;
            let caps = hw.capabilities.clone();
            put_huawei(&state, hw).await;
            state.inner.lock().await.capabilities.destinations = caps.destinations;
            Ok(dest)
        }
        Kind::OpenWrt => {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::OpenWrt(o) => Ok(o.destinations().await),
                _ => unreachable!(),
            }
        }
        Kind::None => Ok(Destinations {
            capability: Cap::Unknown,
            source: None,
            items: vec![],
            message: Some("Chưa kết nối.".into()),
        }),
    }
}

#[tauri::command]
async fn get_system(state: State<'_, AppState>) -> Result<SystemStatus, String> {
    let kind = {
        let inner = state.inner.lock().await;
        match &inner.backend {
            Backend::Huawei(h) if h.session.is_some() => 1,
            Backend::Mock(m) if m.authenticated => 0,
            Backend::OpenWrt(o) if o.token.is_some() => 2,
            _ => 3,
        }
    };
    match kind {
        1 => {
            let hw = take_huawei(&state).await?;
            let result = hw.system().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        0 => Ok(SystemStatus {
            cpu_percent: Some(18),
            uptime_secs: Some(90_061),
            memory_percent: Some(35),
            memory_used_kb: Some(180_000),
            memory_total_kb: Some(512_000),
        }),
        2 => {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::OpenWrt(o) => o.system().await.map_err(map_err),
                _ => Ok(SystemStatus::default()),
            }
        }
        _ => Ok(SystemStatus::default()),
    }
}

#[tauri::command]
async fn get_parental(state: State<'_, AppState>) -> Result<ParentalState, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) if m.kind == "mock-huawei" && m.authenticated => {
            Ok(ParentalState { enabled: false })
        }
        Backend::Huawei(_) => {
            drop(inner);
            let hw = take_huawei(&state).await?;
            let result = hw.parental().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "Parental control is not available.",
        ))),
    }
}

#[tauri::command]
async fn get_static_dhcp(state: State<'_, AppState>) -> Result<Vec<DhcpLease>, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.static_dhcp().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(vec![DhcpLease {
            mac: "02:00:00:00:00:04".into(),
            ip: "192.0.2.13".into(),
            hostname: "MacBook-Pro".into(),
            expires: None,
        }]);
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc IP cố định.",
    )))
}

#[tauri::command]
async fn get_wan(state: State<'_, AppState>) -> Result<WanStatus, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.wan().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let openwrt = matches!(
        &state.inner.lock().await.backend,
        Backend::OpenWrt(o) if o.token.is_some()
    );
    if openwrt {
        let inner = state.inner.lock().await;
        return match &inner.backend {
            Backend::OpenWrt(o) => o.wan().await.map_err(map_err),
            _ => unreachable!(),
        };
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(WanStatus {
            ip: Some("192.0.2.1".into()),
            gateway: Some("192.0.2.254".into()),
            connected: true,
            dns: Some("192.0.2.53".into()),
            ddns: Some("off · demo".into()),
            ntp: Some("time.example".into()),
        });
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc WAN.",
    )))
}

#[tauri::command]
async fn get_dmz(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.dmz().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(None);
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc DMZ.",
    )))
}

#[tauri::command]
async fn get_stations(state: State<'_, AppState>) -> Result<Vec<WlanStation>, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.stations().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(vec![WlanStation {
            mac: "02:00:00:00:00:02".into(),
            rssi: Some(-55),
            tx_rate: Some(144),
            rx_rate: Some(130),
        }]);
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc máy Wi-Fi.",
    )))
}

#[tauri::command]
async fn get_eth_ports(state: State<'_, AppState>) -> Result<Vec<EthPort>, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.eth_ports().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(vec![
            EthPort {
                port: 1,
                link: "Up".into(),
                speed: "1000 Mbit/s".into(),
                duplex: "Full-duplex".into(),
            },
            EthPort {
                port: 2,
                link: "Down".into(),
                speed: "--".into(),
                duplex: "--".into(),
            },
        ]);
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc cổng LAN.",
    )))
}

#[tauri::command]
async fn get_optic(state: State<'_, AppState>) -> Result<OpticStatus, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.optic().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(OpticStatus {
            link: "Up".into(),
            tx_power: "2.0".into(),
            rx_power: "-18.0".into(),
            temperature: "40".into(),
        });
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc tín hiệu quang.",
    )))
}

#[tauri::command]
async fn get_guest(state: State<'_, AppState>) -> Result<GuestStatus, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.guest().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(GuestStatus {
            ssid: "Guest".into(),
            enabled: true,
        });
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc Wi-Fi khách.",
    )))
}

#[tauri::command]
async fn get_wireless(state: State<'_, AppState>) -> Result<Vec<WirelessRadio>, String> {
    let kind = {
        let inner = state.inner.lock().await;
        match &inner.backend {
            Backend::Mock(m) if m.authenticated => 0,
            Backend::Huawei(h) if h.session.is_some() => 1,
            Backend::OpenWrt(_) => 2,
            _ => 3,
        }
    };
    match kind {
        0 => Ok(vec![
            WirelessRadio {
                id: "wlan-home".into(),
                ssid: "Home".into(),
                enabled: true,
                channel: Some(6),
                encryption: Some("WPA2".into()),
            },
            WirelessRadio {
                id: "wlan-guest".into(),
                ssid: "Guest".into(),
                enabled: true,
                channel: Some(36),
                encryption: Some("WPA2".into()),
            },
        ]),
        1 => {
            let hw = take_huawei(&state).await?;
            let result = hw.wireless().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        2 => {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::OpenWrt(o) => o.wireless().await.map_err(map_err),
                _ => unreachable!(),
            }
        }
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "Wireless is not available.",
        ))),
    }
}

#[tauri::command]
async fn get_dhcp_pools(state: State<'_, AppState>) -> Result<Vec<DhcpLease>, String> {
    let live = matches!(
        &state.inner.lock().await.backend,
        Backend::Huawei(h) if h.session.is_some()
    );
    if live {
        let hw = take_huawei(&state).await?;
        let result = hw.dhcp_pools().await.map_err(map_err);
        put_huawei(&state, hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(vec![DhcpLease {
            mac: String::new(),
            ip: "192.0.2.2 – 192.0.2.254".into(),
            hostname: "DHCP pool".into(),
            expires: None,
        }]);
    }
    Err(map_err(AppError::new(
        "UNSUPPORTED",
        "DHCP pools are not available.",
    )))
}

#[tauri::command]
async fn get_dhcp(state: State<'_, AppState>) -> Result<Vec<DhcpLease>, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) if m.authenticated => Ok(m
            .devices
            .iter()
            .map(|d| DhcpLease {
                mac: d.mac.clone(),
                ip: d.ip.clone(),
                hostname: d.hostname.clone(),
                expires: None,
            })
            .collect()),
        Backend::Huawei(_) => {
            drop(inner);
            let hw = take_huawei(&state).await?;
            let result = hw.dhcp().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        Backend::OpenWrt(o) => o.dhcp().await.map_err(map_err),
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "DHCP is not available.",
        ))),
    }
}

#[tauri::command]
async fn get_firewall(state: State<'_, AppState>) -> Result<Vec<FirewallRule>, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) if m.authenticated && m.kind == "mock-openwrt" => Ok(vec![FirewallRule {
            name: "Allow-DHCP".into(),
            target: "ACCEPT".into(),
            enabled: true,
        }]),
        Backend::Mock(m) if m.authenticated => Ok(vec![FirewallRule {
            name: "Firewall level".into(),
            target: "Demo".into(),
            enabled: true,
        }]),
        Backend::Huawei(_) => {
            drop(inner);
            let hw = take_huawei(&state).await?;
            let result = hw.firewall().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        Backend::OpenWrt(o) => o.firewall().await.map_err(map_err),
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "Firewall is not available.",
        ))),
    }
}

#[tauri::command]
async fn get_port_forwards(state: State<'_, AppState>) -> Result<Vec<PortForward>, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) if m.authenticated => Ok(vec![]),
        Backend::Huawei(_) => {
            drop(inner);
            let hw = take_huawei(&state).await?;
            let result = hw.port_forwards().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        Backend::OpenWrt(o) => o.port_forwards().await.map_err(map_err),
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "Port forward is not available.",
        ))),
    }
}

#[tauri::command]
async fn get_system_log(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) if m.authenticated => Ok(vec!["demo: session log line".into()]),
        Backend::Huawei(_) => {
            drop(inner);
            let hw = take_huawei(&state).await?;
            let result = hw.system_log().await.map_err(map_err);
            put_huawei(&state, hw).await;
            result
        }
        Backend::OpenWrt(o) => o.system_log().await.map_err(map_err),
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "System log không khả dụng.",
        ))),
    }
}

#[tauri::command]
async fn check_internet(state: State<'_, AppState>) -> Result<TrafficSample, String> {
    let demo = matches!(state.inner.lock().await.backend, Backend::Mock(_));
    if !demo {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .map_err(|e| map_err(AppError::new("INTERNET_CHECK_FAILED", e.to_string())))?;
        match client
            .get("https://connectivitycheck.gstatic.com/generate_204")
            .send()
            .await
        {
            Ok(res) if res.status().as_u16() == 204 || res.status().is_success() => {}
            Ok(res) => {
                return Err(map_err(AppError::new(
                    "INTERNET_UNREACHABLE",
                    format!("Máy này không ra Internet (HTTP {}).", res.status()),
                )));
            }
            Err(err) => {
                return Err(map_err(AppError::new(
                    "INTERNET_UNREACHABLE",
                    format!("Máy này không ra Internet: {err}"),
                )));
            }
        }
    }
    get_traffic(state).await
}

#[tauri::command]
async fn check_update() -> Result<UpdateInfo, String> {
    update::check_update().await.map_err(map_err)
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let store = LocalStore::load(dir.clone());
            app.manage(AppState {
                inner: Mutex::new(Inner {
                    router: RouterInfo {
                        reachable: false,
                        provider: "unknown".into(),
                        model: None,
                        version: None,
                        url: store.router_url.clone(),
                    },
                    store,
                    config_dir: dir,
                    backend: Backend::None,
                    lock: None,
                    capabilities: Capabilities::unknown(),
                }),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_settings,
            set_nickname,
            set_protected,
            get_log,
            detect_router,
            login,
            logout,
            list_devices,
            get_mac_filter,
            set_block,
            kick_device,
            get_qos,
            set_qos,
            get_traffic,
            get_destinations,
            get_system,
            get_parental,
            get_static_dhcp,
            get_wan,
            get_optic,
            get_stations,
            get_eth_ports,
            get_guest,
            get_dmz,
            get_wireless,
            get_dhcp,
            get_dhcp_pools,
            get_firewall,
            get_port_forwards,
            get_system_log,
            check_internet,
            check_update,
            app_version
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn lan_url_rejects_public_host() {
        assert!(crate::lan::assert_lan_url("https://example.com").is_err());
        assert!(crate::lan::assert_lan_url("https://192.168.1.1").is_ok());
    }

    #[tokio::test]
    #[ignore = "calls the modem on this LAN; run with --ignored on the owner's machine"]
    async fn live_huawei_probe_when_modem_answers() {
        let info = crate::huawei::HuaweiState::probe("https://192.168.1.1")
            .await
            .expect("modem answers");
        assert_eq!(info.provider, "huawei");
        assert!(info.model.unwrap_or_default().contains("HG8041"));
    }
}
