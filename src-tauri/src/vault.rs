use crate::error::{AppError, AppResult};
use keyring::Entry;
use serde::{Deserialize, Serialize};

const SERVICE: &str = "io.github.long18.home-network-dashboard";
const ACCOUNT: &str = "modem-login";

#[derive(Serialize, Deserialize)]
struct SavedLogin {
    username: String,
    password: String,
}

fn entry() -> AppResult<Entry> {
    Entry::new(SERVICE, ACCOUNT).map_err(|e| AppError::new("KEYCHAIN", e.to_string()))
}

pub fn save(username: &str, password: &str) {
    if username.is_empty() || password.is_empty() || username == "demo" {
        return;
    }
    let Ok(payload) = serde_json::to_string(&SavedLogin {
        username: username.into(),
        password: password.into(),
    }) else {
        return;
    };
    if let Ok(entry) = entry() {
        let _ = entry.set_password(&payload);
    }
}

pub fn load() -> Option<(String, String)> {
    let payload = entry().ok()?.get_password().ok()?;
    let saved: SavedLogin = serde_json::from_str(&payload).ok()?;
    if saved.username.is_empty() || saved.password.is_empty() || saved.username == "demo" {
        None
    } else {
        Some((saved.username, saved.password))
    }
}

pub fn username() -> Option<String> {
    load().map(|(user, _)| user)
}

pub fn clear() {
    if let Ok(entry) = entry() {
        let _ = entry.delete_credential();
    }
}

#[cfg(test)]
mod tests {
    use super::SavedLogin;

    #[test]
    fn saved_login_json_roundtrip() {
        let raw = serde_json::to_string(&SavedLogin {
            username: "admin".into(),
            password: "secret".into(),
        })
        .unwrap();
        let parsed: SavedLogin = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.username, "admin");
        assert_eq!(parsed.password, "secret");
    }
}
