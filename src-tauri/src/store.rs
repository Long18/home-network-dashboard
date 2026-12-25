use crate::models::LogEntry;
use crate::parse::{norm_mac, valid_mac};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalStore {
    pub router_url: String,
    pub provider: String,
    pub theme: String,
    #[serde(default = "default_language")]
    pub language: String,
    pub protected: Vec<String>,
    pub nicknames: std::collections::BTreeMap<String, String>,
    pub log: Vec<LogEntry>,
}

impl Default for LocalStore {
    fn default() -> Self {
        Self {
            router_url: "https://192.168.1.1".into(),
            provider: "auto".into(),
            theme: "auto".into(),
            language: "vi".into(),
            protected: vec![],
            nicknames: Default::default(),
            log: vec![],
        }
    }
}

fn default_language() -> String {
    "vi".into()
}

impl LocalStore {
    pub fn path(dir: PathBuf) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: PathBuf) -> Self {
        let path = Self::path(dir);
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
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
