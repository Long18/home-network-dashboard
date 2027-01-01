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

pub fn save(username: &str, password: &str) -> AppResult<()> {
    if username.is_empty() || password.is_empty() || username == "demo" {
        return Err(AppError::new("KEYCHAIN", "Không có mật khẩu để lưu."));
    }
    let payload = serde_json::to_string(&SavedLogin {
        username: username.into(),
        password: password.into(),
    })
    .map_err(|e| AppError::new("KEYCHAIN", e.to_string()))?;
    entry()?
        .set_password(&payload)
        .map_err(|e| AppError::new("KEYCHAIN", e.to_string()))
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

fn secondary_entry(id: &str) -> Result<Entry, String> {
    Entry::new(SERVICE, &format!("secondary-router-{id}")).map_err(|e| e.to_string())
}

pub fn save_secondary(id: &str, username: &str, password: &str) -> Result<(), String> {
    let payload = serde_json::to_string(&SavedLogin {
        username: username.into(),
        password: password.into(),
    })
    .map_err(|e| e.to_string())?;
    secondary_entry(id)?
        .set_password(&payload)
        .map_err(|e| e.to_string())
}

pub fn load_secondary(id: &str) -> Option<(String, String)> {
    let payload = secondary_entry(id).ok()?.get_password().ok()?;
    let saved: SavedLogin = serde_json::from_str(&payload).ok()?;
    Some((saved.username, saved.password))
}

pub fn clear_secondary(id: &str) -> Result<(), String> {
    match secondary_entry(id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn wifi_entry(ssid: &str) -> AppResult<Entry> {
    Entry::new(SERVICE, &format!("wifi-{ssid}"))
        .map_err(|e| AppError::new("KEYCHAIN", e.to_string()))
}

pub fn wifi(ssid: &str) -> AppResult<Option<String>> {
    match wifi_entry(ssid)?.get_password() {
        Ok(password) => Ok(Some(password)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::new("KEYCHAIN", e.to_string())),
    }
}

/// `None` forgets it.
pub fn save_wifi(ssid: &str, password: Option<&str>) -> AppResult<()> {
    let entry = wifi_entry(ssid)?;
    let result = match password {
        Some(p) if (8..=63).contains(&p.len()) => entry.set_password(p),
        Some(_) => {
            return Err(AppError::new(
                "VALIDATION_ERROR",
                "Mật khẩu Wi-Fi dài từ 8 đến 63 ký tự.",
            ));
        }
        None => match entry.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            other => other,
        },
    };
    result.map_err(|e| AppError::new("KEYCHAIN", e.to_string()))
}

pub fn clear() {
    let _ = forget();
}

pub fn forget() -> AppResult<()> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::new("KEYCHAIN", e.to_string())),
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
