mod adapter;
mod collect;
pub mod discover;
mod error;
mod history;
mod huawei;
mod lan;
mod mock;
mod models;
mod multi;
mod openwrt;
mod parse;
mod quality;
mod scan;
mod schedule;
mod store;
mod update;
mod vault;
mod watch;
mod zte;

pub use discover::{DiscoverReport, run as discover_router};

use crate::error::{AppError, AppResult};
use crate::huawei::HuaweiState;
use crate::lan::{cached_local_ipv4s, cached_local_macs, local_macs};
use crate::mock::MockState;
use crate::models::*;
use crate::openwrt::OpenWrtState;
use crate::store::LocalStore;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{
    Manager, State,
    menu::{Menu, MenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
};
use tokio::sync::{Mutex, OwnedMutexGuard};

pub(crate) enum Backend {
    None,
    Mock(MockState),
    Huawei(Arc<Mutex<HuaweiState>>),
    OpenWrt(Arc<Mutex<OpenWrtState>>),
}

pub(crate) struct Inner {
    pub(crate) store: LocalStore,
    pub(crate) config_dir: PathBuf,
    pub(crate) backend: Backend,
    pub(crate) router: RouterInfo,
    pub(crate) lock: Option<LoginLock>,
    pub(crate) capabilities: Capabilities,
    pub(crate) session_expired: bool,
}

pub struct AppState {
    pub(crate) inner: Mutex<Inner>,
    pub(crate) history: Mutex<history::HistoryStore>,
    pub(crate) collecting: std::sync::atomic::AtomicBool,
    pub(crate) alerts: Mutex<Vec<AlertItem>>,
    pub(crate) restore_tried: std::sync::atomic::AtomicBool,
    last_login: std::sync::atomic::AtomicU64,
    pub(crate) multi: Mutex<multi::MultiState>,
    pub(crate) watch: Mutex<watch::Watch>,
    pub(crate) schedule_retry: Mutex<schedule::Retry>,
    pub(crate) quality: Mutex<quality::QualityStore>,
    pub(crate) app: tauri::AppHandle,
    credentials: std::sync::Mutex<Option<(String, String)>>,
}

fn remember_login(
    state: &AppState,
    username: &str,
    password: &str,
    remember: bool,
) -> Result<(), String> {
    if let Ok(mut c) = state.credentials.lock() {
        *c = Some((username.into(), password.into()));
    }
    state
        .last_login
        .store(history::now_secs(), std::sync::atomic::Ordering::SeqCst);
    let result = if remember {
        vault::save(username, password)
    } else {
        vault::forget()
    };
    state
        .restore_tried
        .store(false, std::sync::atomic::Ordering::SeqCst);
    result.map_err(|e| {
        map_err(AppError::new(
            "KEYCHAIN",
            format!(
                "Đã đăng nhập, nhưng không cập nhật được mật khẩu trong keychain: {}",
                e.message
            ),
        ))
    })
}

fn map_err(err: AppError) -> String {
    serde_json::to_string(&err).unwrap_or(err.message)
}

pub(crate) fn persist(inner: &Inner) {
    inner.store.save(inner.config_dir.clone());
}

fn protected_macs(inner: &Inner) -> Vec<String> {
    protected_with(inner, &local_macs())
}

fn protected_with(inner: &Inner, local: &[String]) -> Vec<String> {
    let mut macs = inner.store.protected.clone();
    for mac in local {
        if !macs.contains(mac) {
            macs.push(mac.clone());
        }
    }
    macs
}

fn apply_local(inner: &Inner, mut devices: Vec<Device>) -> Vec<Device> {
    let protected = protected_with(inner, &cached_local_macs());
    let ips = if devices.is_empty() {
        Vec::new()
    } else {
        cached_local_ipv4s()
    };
    for d in &mut devices {
        if let Some(nick) = inner.store.nicknames.get(&d.mac) {
            d.name = nick.clone();
        }
        d.protected = protected.contains(&d.mac) || ips.contains(&d.ip);
    }
    devices
}

pub(crate) async fn snapshot(state: &AppState) -> Snapshot {
    let (backend, router, lock, capabilities, store, session_expired, protected, local) = {
        let inner = state.inner.lock().await;
        let backend = match &inner.backend {
            Backend::None => None,
            Backend::Mock(m) => Some((
                m.authenticated,
                m.username.clone(),
                m.kind.clone(),
                true,
                None,
                None,
            )),
            Backend::Huawei(h) => {
                Some((false, None, "huawei".into(), false, Some(h.clone()), None))
            }
            Backend::OpenWrt(o) => {
                Some((false, None, "openwrt".into(), false, None, Some(o.clone())))
            }
        };
        let local = cached_local_macs();
        (
            backend,
            inner.router.clone(),
            inner.lock.clone(),
            inner.capabilities.clone(),
            (
                inner.store.theme.clone(),
                inner.store.language.clone(),
                inner.store.notify.clone(),
                inner.store.newcomers.iter().cloned().collect(),
                inner.store.watched.iter().cloned().collect(),
                inner.store.measure_quality,
                inner.store.schedules.clone(),
            ),
            inner.session_expired,
            protected_with(&inner, &local),
            local,
        )
    };
    let (authenticated, username, provider, demo) = match backend {
        None => (false, None, router.provider.clone(), false),
        Some((auth, user, provider, demo, huawei, openwrt)) => {
            if let Some(h) = huawei {
                let h = h.lock().await;
                (
                    h.session.is_some(),
                    h.session.as_ref().map(|s| s.username.clone()),
                    provider,
                    demo,
                )
            } else if let Some(o) = openwrt {
                let o = o.lock().await;
                (o.token.is_some(), o.username.clone(), provider, demo)
            } else {
                (auth, user, provider, demo)
            }
        }
    };
    let (theme, language, notify, newcomers, watched, measure_quality, schedules) = store;
    Snapshot {
        authenticated,
        username,
        provider,
        demo,
        router,
        lock,
        capabilities,
        local_macs: local,
        protected,
        theme,
        language,
        session_expired,
        notify,
        newcomers,
        watched,
        measure_quality,
        schedules,
    }
}

#[tauri::command]
async fn get_snapshot(state: State<'_, AppState>) -> Result<Snapshot, String> {
    Ok(snapshot(&state).await)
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
    drop(inner);
    Ok(snapshot(&state).await)
}

#[tauri::command]
async fn set_nickname(
    state: State<'_, AppState>,
    mac: String,
    name: String,
) -> Result<Snapshot, String> {
    let mut inner = state.inner.lock().await;
    let mac = crate::parse::norm_mac(&mac);
    let name = name.trim();
    if name.is_empty() {
        inner.store.nicknames.remove(&mac);
    } else {
        inner.store.nicknames.insert(mac, name.into());
    }
    persist(&inner);
    drop(inner);
    Ok(snapshot(&state).await)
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
    drop(inner);
    Ok(snapshot(&state).await)
}

#[tauri::command]
async fn accept_device(state: State<'_, AppState>, mac: String) -> Result<Snapshot, String> {
    let mut inner = state.inner.lock().await;
    inner.store.accept(&mac);
    persist(&inner);
    drop(inner);
    let mac = crate::parse::norm_mac(&mac);
    state
        .alerts
        .lock()
        .await
        .retain(|a| a.kind != "unknown-device" || a.mac.as_ref() != Some(&mac));
    Ok(snapshot(&state).await)
}

#[tauri::command]
async fn set_watched(
    state: State<'_, AppState>,
    mac: String,
    on: bool,
) -> Result<Snapshot, String> {
    let mut inner = state.inner.lock().await;
    let mac = crate::parse::norm_mac(&mac);
    if on {
        inner.store.watched.insert(mac);
    } else {
        inner.store.watched.remove(&mac);
    }
    persist(&inner);
    drop(inner);
    Ok(snapshot(&state).await)
}

#[tauri::command]
async fn set_measure_quality(state: State<'_, AppState>, on: bool) -> Result<Snapshot, String> {
    let mut inner = state.inner.lock().await;
    inner.store.measure_quality = on;
    persist(&inner);
    drop(inner);
    Ok(snapshot(&state).await)
}

#[tauri::command]
async fn get_quality(state: State<'_, AppState>, hours: u32) -> Result<quality::Report, String> {
    Ok(state.quality.lock().await.report(hours))
}

#[tauri::command]
async fn set_notify(state: State<'_, AppState>, notify: store::Notify) -> Result<Snapshot, String> {
    let mut inner = state.inner.lock().await;
    inner.store.notify = notify;
    persist(&inner);
    drop(inner);
    Ok(snapshot(&state).await)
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
        drop(inner);
        return Ok(snapshot(&state).await);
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
            drop(inner);
            Ok(snapshot(&state).await)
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

#[tauri::command]
async fn scan_main_routers(state: State<'_, AppState>) -> Result<Vec<scan::Found>, String> {
    let url = state.inner.lock().await.store.router_url.clone();
    let ips = tauri::async_runtime::spawn_blocking(move || {
        scan::candidates(&[multi::host(&url)], &lan::local_ipv4s(), true)
    })
    .await
    .map_err(|e| e.to_string())?;
    let mut found = scan::scan(ips).await?;
    found.retain(|f| f.kind == "huawei" || f.kind == "openwrt");
    Ok(found)
}

#[tauri::command]
async fn select_main_router(state: State<'_, AppState>, url: String) -> Result<Snapshot, String> {
    crate::lan::assert_lan_url(&url).map_err(map_err)?;
    if snapshot(&state).await.authenticated {
        return Err(map_err(AppError::new(
            "AUTHENTICATED",
            "Hãy đăng xuất trước khi đổi router.",
        )));
    }
    let (info, backend, caps) = detect(&url, "auto").await.map_err(map_err)?;
    {
        let mut inner = state.inner.lock().await;
        inner.router = info;
        inner.backend = backend;
        inner.capabilities = caps;
        inner.lock = None;
    }
    // A different router must not receive the previously saved password automatically.
    forget_login(&state);
    state
        .restore_tried
        .store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(snapshot(&state).await)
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
        return Ok((info, Backend::Huawei(Arc::new(Mutex::new(state))), caps));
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
                return Ok((info, Backend::OpenWrt(Arc::new(Mutex::new(state))), caps));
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
    remember: Option<bool>,
) -> Result<Snapshot, String> {
    let remember = remember.unwrap_or(true);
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
                drop(inner);
                Ok(snapshot(&state).await)
            } else {
                unreachable!()
            }
        }
        Kind::Huawei => {
            let own_qos = state.inner.lock().await.store.own_qos.clone();
            let mut hw = lock_huawei(&state).await?;
            hw.own_qos = own_qos;
            let result = hw.login(&username, &password).await;
            let caps = hw.capabilities.clone();
            let lock = hw.login_lock.clone();
            drop(hw);
            let mut inner = state.inner.lock().await;
            match result {
                Ok(()) => {
                    inner.capabilities = caps;
                    inner.lock = None;
                    inner.session_expired = false;
                    inner.store.router_url = inner.router.url.clone();
                    inner.store.push_log("login", &username, true, "huawei");
                    persist(&inner);
                    drop(inner);
                    remember_login(&state, &username, &password, remember)?;
                    Ok(snapshot(&state).await)
                }
                Err(err) => {
                    inner.lock = lock;
                    inner.store.push_log("login", &username, false, &err.code);
                    persist(&inner);
                    if err.code == "LOGIN_REJECTED" {
                        vault::clear();
                    }
                    Err(map_err(err))
                }
            }
        }
        Kind::OpenWrt => {
            let mut ow = lock_openwrt(&state).await?;
            let result = ow.login(&username, &password).await;
            let caps = ow.capabilities.clone();
            drop(ow);
            let mut inner = state.inner.lock().await;
            match result {
                Ok(()) => {
                    inner.capabilities = caps;
                    inner.store.router_url = inner.router.url.clone();
                    inner.store.push_log("login", &username, true, "openwrt");
                    persist(&inner);
                    drop(inner);
                    remember_login(&state, &username, &password, remember)?;
                    Ok(snapshot(&state).await)
                }
                Err(err) => {
                    inner.store.push_log("login", &username, false, &err.code);
                    persist(&inner);
                    if err.code == "LOGIN_REJECTED" {
                        vault::clear();
                    }
                    Err(map_err(err))
                }
            }
        }
    }
}

#[tauri::command]
async fn logout(state: State<'_, AppState>) -> Result<Snapshot, String> {
    forget_login(&state);
    let backend = {
        let inner = state.inner.lock().await;
        match &inner.backend {
            Backend::Huawei(h) => Some(h.clone()),
            Backend::OpenWrt(o) => {
                let o = o.clone();
                drop(inner);
                o.lock().await.logout().await;
                return finish_logout(&state, true).await;
            }
            Backend::Mock(_) | Backend::None => None,
        }
    };
    if let Some(h) = backend {
        h.lock().await.logout().await;
        return finish_logout(&state, true).await;
    }
    finish_logout(&state, false).await
}

fn forget_login(state: &AppState) {
    if let Ok(mut c) = state.credentials.lock() {
        *c = None;
    }
}

async fn finish_logout(state: &AppState, keep_backend: bool) -> Result<Snapshot, String> {
    {
        let mut multi = state.multi.lock().await;
        *multi = multi::MultiState::default();
    }
    {
        let mut inner = state.inner.lock().await;
        if !keep_backend {
            inner.backend = Backend::None;
            inner.router = RouterInfo {
                reachable: false,
                provider: "unknown".into(),
                model: None,
                version: None,
                url: inner.store.router_url.clone(),
            };
            inner.capabilities = Capabilities::unknown();
        }
        inner.store.push_log("logout", "session", true, "");
        persist(&inner);
    }
    vault::clear();
    Ok(snapshot(state).await)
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
            let mut hw = lock_huawei(&state).await?;
            let found = hw.devices().await.map_err(map_err);
            let filter = hw.mac_filter().await.ok();
            note_huawei_expiry(&state, &mut hw).await;
            drop(hw);
            let hw_devices = found?;
            crate::parse::with_blocked(hw_devices, filter.as_ref())
        }
        Kind::OpenWrt => lock_openwrt(&state)
            .await?
            .devices()
            .await
            .map_err(map_err)?,
    };
    let inner = state.inner.lock().await;
    Ok(apply_local(&inner, devices))
}

#[tauri::command]
async fn get_mac_filter(state: State<'_, AppState>) -> Result<MacFilter, String> {
    let inner = state.inner.lock().await;
    match &inner.backend {
        Backend::Mock(m) => m.mac_filter().map_err(map_err),
        Backend::Huawei(_) => {
            drop(inner);
            lock_huawei(&state)
                .await?
                .mac_filter()
                .await
                .map_err(map_err)
        }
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.set_block(&mac, block, &protected).await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.kick(&mac, &protected).await.map_err(map_err);
            let caps = hw.capabilities.clone();
            note_huawei_expiry(&state, &mut hw).await;
            drop(hw);
            state.inner.lock().await.capabilities = caps;
            result
        }
        Kind::OpenWrt => {
            let mut ow = lock_openwrt(&state).await?;
            let result = ow.kick(&mac, &protected).await.map_err(map_err);
            let caps = ow.capabilities.clone();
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

/// 0 demo, 1 Huawei, 2 OpenWrt, 3 nobody. Like everything here, it lets go of `inner` before it waits
/// for a router: a reading that finds its session expired holds the router and waits for `inner`.
async fn signed_in(state: &AppState) -> u8 {
    let snap = snapshot(state).await;
    match (snap.authenticated, snap.demo, snap.provider.as_str()) {
        (true, true, _) => 0,
        (true, _, "huawei") => 1,
        (true, _, "openwrt") => 2,
        _ => 3,
    }
}

async fn lock_huawei(state: &State<'_, AppState>) -> Result<OwnedMutexGuard<HuaweiState>, String> {
    let arc = {
        let inner = state.inner.lock().await;
        match &inner.backend {
            Backend::Huawei(h) => h.clone(),
            _ => {
                return Err(map_err(AppError::new(
                    "UNSUPPORTED_DEVICE",
                    "Không phải Huawei.",
                )));
            }
        }
    };
    Ok(arc.lock_owned().await)
}

async fn lock_openwrt(
    state: &State<'_, AppState>,
) -> Result<OwnedMutexGuard<OpenWrtState>, String> {
    let arc = {
        let inner = state.inner.lock().await;
        match &inner.backend {
            Backend::OpenWrt(o) => o.clone(),
            _ => {
                return Err(map_err(AppError::new(
                    "UNSUPPORTED_DEVICE",
                    "Không phải OpenWrt.",
                )));
            }
        }
    };
    Ok(arc.lock_owned().await)
}

/// Alerts have to survive a lost session while the window is closed. Five minutes leave room for the
/// owner to use the modem's own page, which takes the same single session.
const SIGN_IN_AGAIN_SECS: u64 = 300;

async fn sign_in_again(state: State<'_, AppState>) {
    use std::sync::atomic::Ordering::SeqCst;
    let Ok(mut hw) = lock_huawei(&state).await else {
        return;
    };
    note_huawei_expiry(&state, &mut hw).await;
    let login = state.credentials.lock().ok().and_then(|c| c.clone());
    let Some((username, password)) = login else {
        return;
    };
    let waited = history::now_secs().saturating_sub(state.last_login.load(SeqCst));
    if hw.session.is_some() || waited < SIGN_IN_AGAIN_SECS {
        return;
    }
    state.last_login.store(history::now_secs(), SeqCst);
    let result = hw.login(&username, &password).await;
    drop(hw);
    match result {
        Ok(()) => {
            state.restore_tried.store(false, SeqCst);
            state.inner.lock().await.session_expired = false;
        }
        // A changed password would otherwise lock the modem after three tries.
        Err(e) if e.code != "ROUTER_UNREACHABLE" => {
            if let Ok(mut c) = state.credentials.lock() {
                *c = None;
            }
        }
        Err(_) => {}
    }
}

async fn note_huawei_expiry(state: &State<'_, AppState>, hw: &mut HuaweiState) {
    if !hw.take_expired().await {
        return;
    }
    hw.session = None;
    let mut inner = state.inner.lock().await;
    inner.session_expired = true;
    inner
        .store
        .push_log("session", "modem", false, "SESSION_EXPIRED");
    persist(&inner);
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
        Backend::Huawei(_) => {
            drop(inner);
            lock_huawei(&state).await?.qos().await.map_err(map_err)
        }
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.set_qos(&mac, dscp, enabled).await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            let own_qos = hw.own_qos.clone();
            drop(hw);
            // Also after a failure: part of it may be on the modem already.
            let mut inner = state.inner.lock().await;
            inner.store.own_qos = own_qos;
            persist(&inner);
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
    let sample = match kind {
        Kind::Mock => {
            let mut inner = state.inner.lock().await;
            match &mut inner.backend {
                Backend::Mock(m) => m.traffic().map_err(map_err),
                _ => unreachable!(),
            }
        }
        Kind::Huawei => {
            let mut hw = lock_huawei(&state).await?;
            let result = hw.traffic().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            result
        }
        Kind::OpenWrt => {
            let mut ow = lock_openwrt(&state).await?;
            ow.traffic().await.map_err(map_err)
        }
        Kind::None => Err(map_err(AppError::new("UNAUTHENTICATED", "Chưa kết nối."))),
    }?;
    if !sample.warmup {
        state.history.lock().await.push_sample(
            history::now_secs(),
            sample.download_mbps,
            sample.upload_mbps,
        );
    }
    Ok(sample)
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
            let mut hw = lock_huawei(&state).await?;
            let dest = hw.destinations().await;
            let caps = hw.capabilities.clone();
            note_huawei_expiry(&state, &mut hw).await;
            state.inner.lock().await.capabilities.destinations = caps.destinations;
            Ok(dest)
        }
        Kind::OpenWrt => Ok(lock_openwrt(&state).await?.destinations().await),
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
    let kind = signed_in(&state).await;
    match kind {
        1 => {
            let mut hw = lock_huawei(&state).await?;
            let result = hw.system().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            result
        }
        0 => Ok(SystemStatus {
            cpu_percent: Some(18),
            uptime_secs: Some(90_061),
            memory_percent: Some(35),
            memory_used_kb: Some(180_000),
            memory_total_kb: Some(512_000),
            hardware_version: Some("demo".into()),
            software_version: Some("demo".into()),
            vendor: Some("Huawei".into()),
            ont_status: Some("O5".into()),
            pon_mode: Some("gpon".into()),
            ..SystemStatus::default()
        }),
        2 => lock_openwrt(&state).await?.system().await.map_err(map_err),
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.parental().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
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
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.static_dhcp().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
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
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.wan().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
        return result;
    }
    let openwrt = matches!(&state.inner.lock().await.backend, Backend::OpenWrt(_));
    if openwrt {
        return lock_openwrt(&state).await?.wan().await.map_err(map_err);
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
            mode: Some("PPPoE".into()),
            vlan: Some(35),
            mtu: Some(1492),
            uptime_secs: Some(3600),
            ipv6: None,
            ipv6_dns: None,
        });
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc WAN.",
    )))
}

#[tauri::command]
async fn get_dmz(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.dmz().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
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
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.stations().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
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
            noise: Some(-90),
            snr: Some(35),
            mode: Some("11ax".into()),
        }]);
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc máy Wi-Fi.",
    )))
}

#[tauri::command]
async fn get_eth_ports(state: State<'_, AppState>) -> Result<Vec<EthPort>, String> {
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.eth_ports().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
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
                rx_errors: Some(0),
                tx_errors: Some(0),
                rx_bytes: Some(1_200_000_000),
                tx_bytes: Some(800_000_000),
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
        ]);
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc cổng LAN.",
    )))
}

#[tauri::command]
async fn get_optic(state: State<'_, AppState>) -> Result<OpticStatus, String> {
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.optic().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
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
            voltage: Some("3300".into()),
            bias: Some("12".into()),
        });
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc tín hiệu quang.",
    )))
}

#[tauri::command]
async fn get_guest(state: State<'_, AppState>) -> Result<GuestStatus, String> {
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.guest().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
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
    let kind = signed_in(&state).await;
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.wireless().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            result
        }
        2 => lock_openwrt(&state)
            .await?
            .wireless()
            .await
            .map_err(map_err),
        _ => Err(map_err(AppError::new(
            "UNSUPPORTED",
            "Wireless is not available.",
        ))),
    }
}

#[tauri::command]
async fn get_dhcp_pools(state: State<'_, AppState>) -> Result<Vec<DhcpLease>, String> {
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.dhcp_pools().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.dhcp().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            result
        }
        Backend::OpenWrt(_) => {
            drop(inner);
            lock_openwrt(&state).await?.dhcp().await.map_err(map_err)
        }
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.firewall().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            result
        }
        Backend::OpenWrt(_) => {
            drop(inner);
            lock_openwrt(&state)
                .await?
                .firewall()
                .await
                .map_err(map_err)
        }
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.port_forwards().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            result
        }
        Backend::OpenWrt(_) => {
            drop(inner);
            lock_openwrt(&state)
                .await?
                .port_forwards()
                .await
                .map_err(map_err)
        }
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
            let mut hw = lock_huawei(&state).await?;
            let result = hw.system_log().await.map_err(map_err);
            note_huawei_expiry(&state, &mut hw).await;
            result
        }
        Backend::OpenWrt(_) => {
            drop(inner);
            lock_openwrt(&state)
                .await?
                .system_log()
                .await
                .map_err(map_err)
        }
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
fn saved_username() -> Option<String> {
    vault::username()
}

/// The owner types it once for the guest code. The router is never asked for it.
#[tauri::command]
fn wifi_password(ssid: String) -> Result<Option<String>, String> {
    vault::wifi(&ssid).map_err(map_err)
}

#[tauri::command]
fn save_wifi_password(ssid: String, password: Option<String>) -> Result<(), String> {
    vault::save_wifi(&ssid, password.as_deref()).map_err(map_err)
}

#[tauri::command]
async fn restore_session(state: State<'_, AppState>) -> Result<Snapshot, String> {
    if snapshot(&state).await.authenticated {
        return Ok(snapshot(&state).await);
    }
    // Somebody else took the session right after we did. Taking it back at once would go on forever,
    // so the owner decides.
    let since = history::now_secs()
        .saturating_sub(state.last_login.load(std::sync::atomic::Ordering::SeqCst));
    if since < 60 {
        return Ok(snapshot(&state).await);
    }
    if state
        .restore_tried
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return Ok(snapshot(&state).await);
    }
    let Some((username, password)) = vault::load() else {
        return Ok(snapshot(&state).await);
    };
    if matches!(state.inner.lock().await.backend, Backend::None)
        && detect_router(state.clone(), None).await.is_err()
    {
        return Ok(snapshot(&state).await);
    }
    login(state, username, password, Some(true)).await
}

#[tauri::command]
async fn set_saved_password(state: State<'_, AppState>, save: bool) -> Result<bool, String> {
    if !save {
        vault::forget().map_err(map_err)?;
        return Ok(false);
    }
    let snap = snapshot(&state).await;
    if !snap.authenticated || snap.demo {
        return Err(map_err(AppError::new(
            "UNAUTHENTICATED",
            "Cần đăng nhập router thật để lưu mật khẩu.",
        )));
    }
    let credentials = state.credentials.lock().ok().and_then(|c| c.clone());
    let Some((username, password)) = credentials else {
        return Err(map_err(AppError::new(
            "UNAUTHENTICATED",
            "Hãy đăng nhập lại để lưu mật khẩu.",
        )));
    };
    vault::save(&username, &password).map_err(map_err)?;
    Ok(true)
}

#[tauri::command]
async fn check_update() -> Result<UpdateInfo, String> {
    update::check_update().await.map_err(map_err)
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering;
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err(map_err(AppError::new(
            "UPDATE_BUSY",
            "Đang cập nhật ứng dụng.",
        )));
    }
    let staged = update::stage_update().await;
    let helper = match staged {
        Ok(h) => h,
        Err(e) => {
            INSTALLING.store(false, Ordering::SeqCst);
            return Err(map_err(e));
        }
    };
    if let Err(e) = update::launch_helper(&helper) {
        INSTALLING.store(false, Ordering::SeqCst);
        return Err(map_err(e));
    }
    // Close the router session so the restarted app can sign in again.
    // Keep saved credentials for automatic login.
    let close = async {
        let (h, o) = {
            let inner = state.inner.lock().await;
            match &inner.backend {
                Backend::Huawei(h) => (Some(h.clone()), None),
                Backend::OpenWrt(o) => (None, Some(o.clone())),
                _ => (None, None),
            }
        };
        if let Some(h) = h {
            h.lock().await.logout().await;
        }
        if let Some(o) = o {
            o.lock().await.logout().await;
        }
        let _m = state.multi.lock().await;
    };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), close).await;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

/// Kept so the status bar menu can change language with the window.
struct TrayItems {
    show: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

fn tray_words(vi: bool) -> (&'static str, &'static str) {
    if vi {
        ("Mở", "Thoát")
    } else {
        ("Open", "Quit")
    }
}

#[tauri::command]
async fn set_language(state: State<'_, AppState>, language: String) -> Result<Snapshot, String> {
    let language = if language == "vi" { "vi" } else { "en" };
    {
        let mut inner = state.inner.lock().await;
        inner.store.language = language.into();
        inner.store.language_chosen = true;
        persist(&inner);
    }
    if let Some(items) = state.app.try_state::<TrayItems>() {
        let (open_word, quit_word) = tray_words(language == "vi");
        let _ = items.show.set_text(open_word);
        let _ = items.quit.set_text(quit_word);
    }
    Ok(snapshot(&state).await)
}

#[tauri::command]
async fn get_history(state: State<'_, AppState>, hours: u32) -> Result<HistorySeries, String> {
    Ok(state.history.lock().await.series(hours))
}

#[tauri::command]
async fn get_events(state: State<'_, AppState>) -> Result<Vec<NetEvent>, String> {
    Ok(state.history.lock().await.events.clone())
}

#[tauri::command]
async fn get_alerts(state: State<'_, AppState>) -> Result<Vec<AlertItem>, String> {
    collect::collect_once(&state).await;
    Ok(state.alerts.lock().await.clone())
}

#[tauri::command]
async fn get_ssid_traffic(state: State<'_, AppState>) -> Result<Vec<SsidTraffic>, String> {
    collect::ssid_rates(&state).await
}

#[tauri::command]
async fn diagnose_network(state: State<'_, AppState>) -> Result<DiagnoseReport, String> {
    Ok(collect::diagnose(&state).await)
}

#[tauri::command]
async fn get_overview(state: State<'_, AppState>) -> Result<OverviewReadings, String> {
    collect::overview(&state).await
}

#[tauri::command]
async fn get_mesh(state: State<'_, AppState>) -> Result<MeshStatus, String> {
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.mesh().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(MeshStatus {
            enabled: false,
            ap_count: 0,
            note: "Demo không giả lập node mesh.".into(),
        });
    }
    Err(map_err(AppError::new(
        "UNAUTHENTICATED",
        "Cần đăng nhập để đọc EasyMesh.",
    )))
}

#[tauri::command]
async fn get_alg(state: State<'_, AppState>) -> Result<Vec<AlgToggle>, String> {
    let live = matches!(&state.inner.lock().await.backend, Backend::Huawei(_));
    if live {
        let mut hw = lock_huawei(&state).await?;
        let result = hw.alg().await.map_err(map_err);
        note_huawei_expiry(&state, &mut hw).await;
        return result;
    }
    let demo = matches!(
        &state.inner.lock().await.backend,
        Backend::Mock(m) if m.authenticated
    );
    if demo {
        return Ok(vec![AlgToggle {
            name: "SIP".into(),
            enabled: true,
        }]);
    }
    Err(map_err(AppError::new(
        "UNSUPPORTED",
        "ALG is not available.",
    )))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_notification::init());
    builder
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let store = LocalStore::load(dir.clone());
            let vi = store.language == "vi";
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
                    config_dir: dir.clone(),
                    backend: Backend::None,
                    lock: None,
                    capabilities: Capabilities::unknown(),
                    session_expired: false,
                }),
                history: Mutex::new(history::HistoryStore::load(
                    &app.path()
                        .app_config_dir()
                        .unwrap_or_else(|_| PathBuf::from(".")),
                )),
                collecting: std::sync::atomic::AtomicBool::new(false),
                alerts: Mutex::new(Vec::new()),
                restore_tried: std::sync::atomic::AtomicBool::new(false),
                last_login: std::sync::atomic::AtomicU64::new(0),
                multi: Mutex::new(multi::MultiState::default()),
                watch: Mutex::new(watch::Watch::default()),
                schedule_retry: Mutex::new(Default::default()),
                quality: Mutex::new(quality::QualityStore::load(&dir)),
                app: app.handle().clone(),
                credentials: std::sync::Mutex::new(None),
            });
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                    collect::collect_once(&state).await;
                    sign_in_again(handle.state()).await;
                }
            });
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                loop {
                    quality::probe_once(&state).await;
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            });
            schedule::start(app.handle());
            let (open_word, quit_word) = tray_words(vi);
            let show = MenuItem::with_id(app, "show", open_word, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", quit_word, true, None::<&str>)?;
            app.manage(TrayItems {
                show: show.clone(),
                quit: quit.clone(),
            });
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::new();
            // Without a picture macOS shows nothing, and the hidden window has no way back.
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_settings,
            set_nickname,
            set_protected,
            accept_device,
            set_notify,
            set_watched,
            set_measure_quality,
            get_quality,
            schedule::save_schedule,
            watch::test_notification,
            get_log,
            detect_router,
            scan_main_routers,
            select_main_router,
            login,
            restore_session,
            saved_username,
            wifi_password,
            save_wifi_password,
            set_saved_password,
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
            install_update,
            app_version,
            set_language,
            get_history,
            get_events,
            get_alerts,
            get_ssid_traffic,
            diagnose_network,
            get_overview,
            get_mesh,
            get_alg,
            multi::get_unified_network,
            multi::save_secondary_router,
            multi::remove_secondary_router,
            multi::scan_secondary_routers
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_app, _event| {
            // Clicking the Dock icon brings back the window that closing only hid.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event
                && let Some(window) = _app.get_webview_window("main")
            {
                let _ = window.show();
                let _ = window.set_focus();
            }
        });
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

    #[tokio::test]
    #[ignore = "logs into the owner's modem once and prints only non-secret read summaries"]
    async fn live_huawei_reads_match_firmware_pages() {
        let text = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.env"),
        )
        .unwrap_or_default();
        let mut username = String::new();
        let mut password = String::new();
        for line in text.lines() {
            let line = line.trim();
            let Some((key, value)) = line.split_once(':').or_else(|| line.split_once('=')) else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            if key == "account" {
                username = value.trim().into();
            } else if key.contains("password") {
                password = value.trim().into();
            }
        }
        let mut hw = crate::huawei::HuaweiState::new("https://192.168.1.1".into()).unwrap();
        hw.login(&username, &password).await.expect("login");
        let devices = hw.devices().await.expect("devices");
        let wan = hw.wan().await.expect("wan");
        let optic = hw.optic().await.expect("optic");
        let radios = hw.wireless().await.expect("wifi");
        assert!(!devices.is_empty());
        assert!(wan.ip.is_some());
        assert!(!optic.rx_power.is_empty());
        assert!(!radios.is_empty());
        hw.logout().await;
    }
}
