//! Decides when something on the network is worth telling the owner, outside the window too.

use crate::AppState;
use crate::history::now_secs;
use crate::models::{AlertItem, Device, WanStatus};
use std::collections::BTreeMap;
use tauri::{Manager, State};

/// A short drop is normal. Only one that lasts is worth a message.
const INTERNET_WAIT: u64 = 40;
/// Cameras and phones leave Wi-Fi for a moment all day.
const DEVICE_WAIT: u64 = 60;

#[derive(Debug, PartialEq)]
pub enum Change {
    Lost,
    Back,
}

/// Something that should stay up. It reports a loss once, and the return once.
#[derive(Default)]
pub struct Outage {
    since: Option<u64>,
    told: bool,
}

impl Outage {
    pub fn check(&mut self, up: bool, now: u64, wait: u64) -> Option<Change> {
        if up {
            self.since = None;
            return std::mem::take(&mut self.told).then_some(Change::Back);
        }
        let since = *self.since.get_or_insert(now);
        if self.told || now.saturating_sub(since) < wait {
            return None;
        }
        self.told = true;
        Some(Change::Lost)
    }
}

#[derive(Default)]
pub struct Watch {
    internet: Outage,
    /// When the last ping ran, and whether it got out. Empty when the router itself did not answer.
    pub reached: Option<(u64, bool)>,
    devices: BTreeMap<String, Outage>,
}

/// macOS shows nothing until the owner agrees, so this asks the first time. The plugin used elsewhere
/// still calls an interface that current macOS ignores without an error.
#[cfg(target_os = "macos")]
async fn deliver(_app: &tauri::AppHandle, title: &str, body: &str) -> Result<(), String> {
    if !mac_usernotifications::request_auth()
        .await
        .map_err(|e| e.to_string())?
    {
        return Err("Thông báo đang bị tắt cho app này trong Cài đặt hệ thống > Thông báo.".into());
    }
    mac_usernotifications::Notification::default()
        .title(title)
        .message(body)
        .default_sound()
        .send()
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
async fn deliver(app: &tauri::AppHandle, title: &str, body: &str) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

/// Sends in the background. A failure goes to the app's own log.
pub fn notify(state: &AppState, title: &str, body: &str) {
    let (app, title, body) = (state.app.clone(), title.to_string(), body.to_string());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = deliver(&app, &title, &body).await {
            let state = app.state::<AppState>();
            let mut inner = state.inner.lock().await;
            inner.store.push_log("notify", &title, false, &e);
            crate::persist(&inner);
        }
    });
}

#[tauri::command]
pub async fn test_notification(state: State<'_, AppState>) -> Result<(), String> {
    let en = state.inner.lock().await.store.language != "vi";
    let (title, body) = if en {
        ("Home network", "Notifications work.")
    } else {
        ("Mạng nhà", "Thông báo đang hoạt động.")
    };
    deliver(&state.app, title, body).await
}

/// Runs after every reading of a real router. `None` means that reading failed, which says nothing about the network.
pub async fn review(
    state: &AppState,
    devices: Option<&[Device]>,
    wan: Option<&WanStatus>,
    alerts: &mut Vec<AlertItem>,
) {
    let now = now_secs();
    let mut inner = state.inner.lock().await;
    let en = inner.store.language != "vi";
    let settings = inner.store.notify.clone();
    let mut messages: Vec<(String, String)> = Vec::new();

    if let Some(devices) = devices {
        let router = inner.router.url.clone();
        let (new, changed) = inner.store.meet(&router, devices);
        if changed {
            crate::persist(&inner);
        }
        if settings.new_device && !new.is_empty() {
            let names: Vec<String> = new
                .iter()
                .filter_map(|mac| devices.iter().find(|d| &d.mac == mac))
                .map(|d| format!("{} · {}", label(d), d.ip))
                .collect();
            messages.push((
                if en {
                    "New device on the network"
                } else {
                    "Có máy lạ vào mạng"
                }
                .into(),
                names.join("\n"),
            ));
        }
        for mac in &inner.store.newcomers {
            alerts.push(AlertItem {
                kind: "unknown-device".into(),
                severity: "warn".into(),
                message: format!("{} {mac}", if en { "New device" } else { "Máy lạ" }),
                mac: Some(mac.clone()),
            });
        }
    }

    let mut watch = state.watch.lock().await;
    // The modem can hold an address while nothing gets through, so a fresh ping has a say too.
    let stuck = watch
        .reached
        .is_some_and(|(at, out)| !out && now.saturating_sub(at) < 120);
    if let Some(wan) = wan
        && let Some(change) = watch
            .internet
            .check(wan.connected && !stuck, now, INTERNET_WAIT)
        && settings.internet
    {
        messages.push(match (change, en) {
            (Change::Lost, false) => ("Mất Internet".into(), "Không còn kết nối ra ngoài.".into()),
            (Change::Lost, true) => ("Internet is down".into(), "Nothing gets out.".into()),
            (Change::Back, false) => ("Có Internet lại".into(), "Kết nối đã trở lại.".into()),
            (Change::Back, true) => (
                "Internet is back".into(),
                "The connection has returned.".into(),
            ),
        });
    }
    if let Some(devices) = devices {
        let watched = &inner.store.watched;
        watch.devices.retain(|mac, _| watched.contains(mac));
        for mac in watched {
            let device = devices.iter().find(|d| &d.mac == mac);
            let name = inner
                .store
                .nicknames
                .get(mac)
                .map(String::as_str)
                .or(device.map(label))
                .unwrap_or(mac)
                .to_string();
            let outage = watch.devices.entry(mac.clone()).or_default();
            match outage.check(device.is_some_and(|d| d.online), now, DEVICE_WAIT) {
                Some(Change::Lost) => messages.push(if en {
                    (
                        format!("{name} is offline"),
                        "It has been gone for a minute.".into(),
                    )
                } else {
                    (
                        format!("{name} rớt mạng"),
                        "Đã mất kết nối hơn một phút.".into(),
                    )
                }),
                Some(Change::Back) => messages.push(if en {
                    (format!("{name} is back"), "It is connected again.".into())
                } else {
                    (
                        format!("{name} có mạng lại"),
                        "Máy đã kết nối trở lại.".into(),
                    )
                }),
                None => {}
            }
            if outage.told {
                alerts.push(AlertItem {
                    kind: "watched-offline".into(),
                    severity: "bad".into(),
                    message: format!(
                        "{mac} {}",
                        if en {
                            "is offline"
                        } else {
                            "đang rớt mạng"
                        }
                    ),
                    mac: Some(mac.clone()),
                });
            }
        }
    }
    drop(watch);
    drop(inner);
    for (title, body) in messages {
        notify(state, &title, &body);
    }
}

fn label(d: &Device) -> &str {
    [&d.name, &d.hostname, &d.ip, &d.mac]
        .into_iter()
        .find(|s| !s.is_empty() && *s != "Chưa đặt tên")
        .map_or("", |s| s.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_drop_is_silent_and_a_long_one_is_told_once() {
        let mut o = Outage::default();
        assert_eq!(o.check(true, 0, 40), None);
        assert_eq!(o.check(false, 20, 40), None);
        assert_eq!(o.check(true, 40, 40), None);
        assert_eq!(o.check(false, 60, 40), None);
        assert_eq!(o.check(false, 80, 40), None);
        assert_eq!(o.check(false, 100, 40), Some(Change::Lost));
        assert_eq!(o.check(false, 400, 40), None);
        assert_eq!(o.check(true, 420, 40), Some(Change::Back));
        assert_eq!(o.check(true, 440, 40), None);
    }
}
