use crate::error::{AppError, AppResult};
use reqwest::{Client, Method, header};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;
use url::Url;

#[derive(Clone)]
pub struct LanResponse {
    pub status: u16,
    pub headers: HashMap<String, Vec<String>>,
    pub body: String,
}

#[derive(Clone)]
pub struct LanClient {
    client: Client,
}

impl LanClient {
    pub fn new() -> AppResult<Self> {
        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { client })
    }

    pub async fn request(
        &self,
        url: &str,
        method: Method,
        form: Option<&[(String, String)]>,
        cookie: Option<&str>,
        referer: Option<&str>,
        json: Option<&serde_json::Value>,
    ) -> AppResult<LanResponse> {
        assert_lan_url(url)?;
        let mut req = self.client.request(method, url);
        if let Some(form) = form {
            req = req.form(form);
        }
        if let Some(json) = json {
            req = req.json(json);
        }
        if let Some(cookie) = cookie {
            req = req.header(header::COOKIE, cookie);
        }
        if let Some(referer) = referer {
            req = req.header(header::REFERER, referer);
        }
        let res = req.send().await?;
        let status = res.status().as_u16();
        let mut headers = HashMap::new();
        for (k, v) in res.headers() {
            headers
                .entry(k.as_str().to_ascii_lowercase())
                .or_insert_with(Vec::new)
                .push(v.to_str().unwrap_or("").to_string());
        }
        let body = res.text().await.unwrap_or_default();
        Ok(LanResponse {
            status,
            headers,
            body,
        })
    }

    pub async fn get(&self, url: &str, cookie: Option<&str>) -> AppResult<LanResponse> {
        self.request(url, Method::GET, None, cookie, None, None)
            .await
    }
}

pub fn merge_cookie(base: &str, headers: &HashMap<String, Vec<String>>) -> String {
    let extra = headers
        .get("set-cookie")
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|x| x.split(';').next().unwrap_or("").to_string())
        .filter(|x| !x.is_empty());
    std::iter::once(base.to_string())
        .chain(extra)
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn assert_lan_url(raw: &str) -> AppResult<Url> {
    let url = Url::parse(raw).map_err(|e| AppError::new("INVALID_URL", e.to_string()))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(AppError::new("INVALID_URL", "Chỉ hỗ trợ http hoặc https."));
    }
    let host = url
        .host_str()
        .ok_or_else(|| AppError::new("INVALID_URL", "Thiếu host."))?;
    if host.eq_ignore_ascii_case("localhost") {
        return Ok(url);
    }
    let ip: IpAddr = host
        .parse()
        .map_err(|_| AppError::new("INVALID_URL", "Chỉ cho phép địa chỉ LAN hoặc localhost."))?;
    match ip {
        IpAddr::V4(v4) if is_private_v4(v4) => Ok(url),
        IpAddr::V6(v6) if v6.is_loopback() || v6.is_unique_local() => Ok(url),
        _ => Err(AppError::new(
            "INVALID_URL",
            "Chỉ cho phép địa chỉ LAN hoặc localhost.",
        )),
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local()
}

pub fn join_url(base: &str, path: &str) -> String {
    format!("{}{}", base.trim_end_matches('/'), path)
}

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
fn keep_host_mac(mac: &str) -> bool {
    crate::parse::valid_mac(mac) && mac != "00:00:00:00:00:00" && mac != "02:00:00:00:00:00"
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn push_mac(macs: &mut Vec<String>, raw: &str) {
    let mac = crate::parse::norm_mac(raw);
    if keep_host_mac(&mac) && !macs.contains(&mac) {
        macs.push(mac);
    }
}

#[cfg(target_os = "windows")]
fn hidden_command(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(program);
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    cmd
}

pub fn local_macs() -> Vec<String> {
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows")),
        allow(unused_mut)
    )]
    let mut macs = Vec::new();
    #[cfg(target_os = "macos")]
    {
        // GUI apps see 02:00:00:00:00:00 from ifconfig; networksetup still returns the real MAC.
        if let Ok(out) = std::process::Command::new("/usr/sbin/networksetup")
            .arg("-listallhardwareports")
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(rest) = line.trim().strip_prefix("Ethernet Address:") {
                    push_mac(&mut macs, rest);
                }
            }
        }
        if macs.is_empty()
            && let Ok(out) = std::process::Command::new("/sbin/ifconfig").output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(rest) = line.trim().strip_prefix("ether ") {
                    push_mac(&mut macs, rest);
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = hidden_command("getmac")
            .args(["/fo", "csv", "/nh"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let mac = crate::parse::norm_mac(
                    &line
                        .split(',')
                        .next()
                        .unwrap_or("")
                        .replace('"', "")
                        .replace('-', ":"),
                );
                push_mac(&mut macs, &mac);
            }
        }
    }
    macs
}

pub fn local_ipv4s() -> Vec<String> {
    let mut ips = Vec::new();
    #[cfg(target_os = "macos")]
    let output = std::process::Command::new("/sbin/ifconfig").output();
    #[cfg(target_os = "windows")]
    let output = hidden_command("ipconfig").output();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let output: Result<std::process::Output, std::io::Error> =
        Err(std::io::Error::other("unsupported"));
    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let line = line.trim();
            let raw = line
                .strip_prefix("inet ")
                .or_else(|| line.split("IPv4").nth(1).and_then(|s| s.split(':').nth(1)))
                .unwrap_or("");
            let ip = raw.split_whitespace().next().unwrap_or("").trim();
            if let Ok(addr) = ip.parse::<Ipv4Addr>()
                && is_private_v4(addr)
                && !addr.is_loopback()
                && !ips.iter().any(|x| x == ip)
            {
                ips.push(ip.to_string());
            }
        }
    }
    ips
}

type AddressCache = std::sync::Mutex<Option<(std::time::Instant, Vec<String>)>>;

fn cached_addresses(cache: &AddressCache, read: impl FnOnce() -> Vec<String>) -> Vec<String> {
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, values)) = &*guard
        && at.elapsed() < Duration::from_secs(30)
    {
        return values.clone();
    }
    let values = read();
    *guard = (!values.is_empty()).then(|| (std::time::Instant::now(), values.clone()));
    values
}

// Display only. Blocking or disconnecting a device reads the current addresses.
pub fn cached_local_macs() -> Vec<String> {
    static CACHE: AddressCache = std::sync::Mutex::new(None);
    cached_addresses(&CACHE, local_macs)
}

pub fn cached_local_ipv4s() -> Vec<String> {
    static CACHE: AddressCache = std::sync::Mutex::new(None);
    cached_addresses(&CACHE, local_ipv4s)
}

pub fn is_host_identity(mac: &str, ip: &str) -> bool {
    local_macs().iter().any(|m| m == mac) || local_ipv4s().iter().any(|x| x == ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_urls_only() {
        assert!(assert_lan_url("https://192.168.1.1").is_ok());
        assert!(assert_lan_url("http://10.0.0.1").is_ok());
        assert!(assert_lan_url("http://localhost").is_ok());
        assert!(assert_lan_url("https://example.com").is_err());
        assert!(assert_lan_url("https://8.8.8.8").is_err());
        assert!(assert_lan_url("ftp://192.168.1.1").is_err());
    }

    #[test]
    fn caches_local_addresses_and_retries_empty_reads() {
        let cache = AddressCache::new(None);
        assert!(cached_addresses(&cache, Vec::new).is_empty());
        assert_eq!(
            cached_addresses(&cache, || vec!["192.168.1.10".into()]),
            vec!["192.168.1.10"]
        );
        assert_eq!(
            cached_addresses(&cache, || panic!("cached value should be reused")),
            vec!["192.168.1.10"]
        );
        if let Some(expired) = std::time::Instant::now().checked_sub(Duration::from_secs(31)) {
            cache.lock().unwrap().as_mut().unwrap().0 = expired;
            assert_eq!(
                cached_addresses(&cache, || vec!["192.168.2.10".into()]),
                vec!["192.168.2.10"]
            );
        }
    }

    #[test]
    fn ignores_redacted_and_zero_macs() {
        assert!(!keep_host_mac("02:00:00:00:00:00"));
        assert!(!keep_host_mac("00:00:00:00:00:00"));
        assert!(keep_host_mac("02:00:00:00:00:01"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_host_macs_are_not_redacted() {
        let macs = local_macs();
        assert!(macs.iter().all(|m| m != "02:00:00:00:00:00"));
        assert!(!macs.is_empty());
    }
}
