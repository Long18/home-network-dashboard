use crate::models::{Device, LogEntry};
use crate::parse::{norm_mac, valid_mac};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

/// What may leave the window as a system notification.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notify {
    pub new_device: bool,
    pub internet: bool,
}

impl Default for Notify {
    fn default() -> Self {
        Self {
            new_device: true,
            internet: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalStore {
    pub router_url: String,
    pub provider: String,
    pub theme: String,
    #[serde(default = "default_language")]
    pub language: String,
    /// Older versions saved Vietnamese without asking, so only a choice made here counts.
    #[serde(default)]
    pub language_chosen: bool,
    pub protected: Vec<String>,
    pub nicknames: std::collections::BTreeMap<String, String>,
    pub log: Vec<LogEntry>,
    #[serde(default)]
    pub notify: Notify,
    /// Every device met on `known_router`. Another router starts over.
    #[serde(default)]
    pub known: BTreeSet<String>,
    #[serde(default)]
    pub known_router: String,
    /// Met later, and not yet accepted by the owner.
    #[serde(default)]
    pub newcomers: BTreeSet<String>,
    /// The owner wants to hear when one of these drops.
    #[serde(default)]
    pub watched: BTreeSet<String>,
    #[serde(default)]
    pub own_qos: crate::models::OwnQos,
    /// Hours a device is blocked, by MAC.
    #[serde(default)]
    pub schedules: std::collections::BTreeMap<String, crate::schedule::Schedule>,
    /// Ping the router and the internet once a minute.
    #[serde(default = "yes")]
    pub measure_quality: bool,
}

impl Default for LocalStore {
    fn default() -> Self {
        Self {
            router_url: "https://192.168.1.1".into(),
            provider: "auto".into(),
            theme: "auto".into(),
            language: default_language(),
            language_chosen: false,
            protected: vec![],
            nicknames: Default::default(),
            log: vec![],
            notify: Notify::default(),
            known: BTreeSet::new(),
            known_router: String::new(),
            newcomers: BTreeSet::new(),
            watched: BTreeSet::new(),
            own_qos: Default::default(),
            schedules: Default::default(),
            measure_quality: true,
        }
    }
}

fn yes() -> bool {
    true
}

fn default_language() -> String {
    "en".into()
}

impl LocalStore {
    pub fn path(dir: PathBuf) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: PathBuf) -> Self {
        let path = Self::path(dir);
        let mut store: Self = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if !store.language_chosen {
            store.language = default_language();
        }
        store
    }

    pub fn save(&self, dir: PathBuf) {
        let _ = fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::path(dir), json);
        }
    }

    pub fn protect(&mut self, mac: &str, on: bool) {
        let mac = norm_mac(mac);
        if !valid_mac(&mac) {
            return;
        }
        self.protected.retain(|m| m != &mac);
        if on {
            self.protected.push(mac);
        }
    }

    /// Returns the devices never met before, and whether the store changed. Everything on a router
    /// seen for the first time counts as known.
    pub fn meet(&mut self, router: &str, devices: &[Device]) -> (Vec<String>, bool) {
        if devices.is_empty() {
            return (vec![], false);
        }
        if self.known_router != router {
            self.known_router = router.into();
            self.known = devices.iter().map(|d| d.mac.clone()).collect();
            self.newcomers.clear();
            return (vec![], true);
        }
        let new: Vec<String> = devices
            .iter()
            .filter(|d| {
                !d.mac.is_empty()
                    && !self.known.contains(&d.mac)
                    && !self.newcomers.contains(&d.mac)
            })
            .map(|d| d.mac.clone())
            .collect();
        self.newcomers.extend(new.iter().cloned());
        let changed = !new.is_empty();
        (new, changed)
    }

    pub fn accept(&mut self, mac: &str) {
        let mac = norm_mac(mac);
        self.newcomers.remove(&mac);
        self.known.insert(mac);
    }

    pub fn push_log(&mut self, action: &str, target: &str, ok: bool, detail: &str) {
        self.log.insert(
            0,
            LogEntry {
                at: chrono_like_now(),
                action: action.into(),
                target: target.chars().take(80).collect(),
                ok,
                detail: detail.chars().take(160).collect(),
            },
        );
        self.log.truncate(200);
    }
}

fn chrono_like_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    format!("{secs}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(mac: &str) -> Device {
        serde_json::from_value(serde_json::json!({
            "id": "", "ip": "", "mac": mac, "port": "", "deviceType": "", "status": "", "portType": "",
            "lastSeen": "", "name": "", "hostname": "", "ssid": null, "online": true, "blocked": false,
            "protected": false, "domain": ""
        }))
        .unwrap()
    }

    #[test]
    fn only_a_device_never_met_is_new() {
        let (a, b) = (device("02:00:00:00:00:01"), device("02:00:00:00:00:02"));
        let mut store = LocalStore::default();
        assert!(store.meet("r1", std::slice::from_ref(&a)).0.is_empty());
        // Away and back again is not new.
        assert!(store.meet("r1", &[]).0.is_empty());
        assert!(store.meet("r1", std::slice::from_ref(&a)).0.is_empty());
        assert_eq!(
            store.meet("r1", &[a.clone(), b.clone()]).0,
            std::slice::from_ref(&b.mac)
        );
        // Told once, listed until accepted.
        assert!(store.meet("r1", &[a.clone(), b.clone()]).0.is_empty());
        assert!(store.newcomers.contains(&b.mac));
        store.accept(&b.mac);
        assert!(store.newcomers.is_empty());
        assert!(store.meet("r1", std::slice::from_ref(&b)).0.is_empty());
        // A different router is a different house.
        assert!(
            store
                .meet("r2", &[device("02:00:00:00:00:09")])
                .0
                .is_empty()
        );
    }

    #[test]
    fn every_vietnamese_message_has_english() {
        let table: std::collections::BTreeMap<String, String> =
            serde_json::from_str(include_str!("../../ui/src/lib/english.json")).unwrap();
        let literal = regex::Regex::new(r#""((?:[^"\\]|\\.)*)""#).unwrap();
        let comment = regex::Regex::new(r"(?m)^\s*//.*$").unwrap();
        let accent = regex::Regex::new("[À-ỹ]").unwrap();
        let mut missing = Vec::new();
        for file in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let text = fs::read_to_string(file.unwrap().path()).unwrap();
            let code = text.split("mod tests {").next().unwrap();
            for m in literal.captures_iter(&comment.replace_all(code, "")) {
                // "không" is a word looked for inside messages, not one shown to anybody.
                if accent.is_match(&m[1]) && &m[1] != "không" && !table.contains_key(&m[1]) {
                    missing.push(m[1].to_string());
                }
            }
        }
        assert!(missing.is_empty(), "add to english.json: {missing:#?}");
    }

    /// Waiting for a router inside a match on `inner.backend` keeps `inner` locked, which once froze the app.
    #[test]
    fn nobody_waits_for_a_router_while_holding_the_shared_lock() {
        let arm =
            regex::Regex::new(r"Backend::(Huawei|OpenWrt)\((h|o)\)[^{}]*\b(h|o)\s*\.lock\(\)")
                .unwrap();
        for file in [
            "lib.rs",
            "collect.rs",
            "multi.rs",
            "schedule.rs",
            "quality.rs",
            "watch.rs",
        ] {
            let text =
                fs::read_to_string(format!("{}/src/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            let code = text.split("mod tests {").next().unwrap();
            assert!(
                arm.find(code).is_none(),
                "{file}: {}",
                arm.find(code).unwrap().as_str()
            );
        }
    }

    #[test]
    fn settings_from_an_older_version_still_load() {
        let old = r#"{"routerUrl":"https://192.168.1.1","provider":"auto","theme":"dark","protected":[],"nicknames":{},"log":[]}"#;
        let store: LocalStore = serde_json::from_str(old).unwrap();
        assert!(store.notify.new_device && store.known.is_empty());
    }
}
