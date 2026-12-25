use crate::error::{AppError, AppResult};
use crate::huawei::HuaweiState;
use crate::lan::join_url;
use crate::parse::decode_js;
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub struct DiscoverReport {
    pub model: Option<String>,
    pub version: Option<String>,
    pub pages: Vec<PageRecord>,
}

pub struct PageRecord {
    pub path: String,
    pub status: u16,
    pub bytes: usize,
    pub login_wall: bool,
    pub constructors: Vec<String>,
    pub body: String,
}

/// One login, then GET of menu pages. No configuration POST.
pub async fn run(url: &str, username: &str, password: &str) -> AppResult<DiscoverReport> {
    let info = HuaweiState::probe(url).await?;
    let mut hw = HuaweiState::new(url.to_string())?;
    hw.login(username, password).await?;
    let frame = hw
        .client
        .get(&join_url(url, "/frame.asp"), Some(hw.cookie()?))
        .await?;
    let mut paths = menu_paths(&frame.body);
    paths.extend(seed_paths());
    let mut pages = Vec::new();
    for path in paths {
        let res = hw
            .client
            .get(&join_url(url, &path), Some(hw.cookie()?))
            .await?;
        let login_wall = res.body.contains("txt_Password") || res.body.contains("login.cgi");
        pages.push(PageRecord {
            path: path.clone(),
            status: res.status,
            bytes: res.body.len(),
            login_wall,
            constructors: constructors(&res.body),
            body: redact(&res.body),
        });
    }
    hw.logout().await;
    Ok(DiscoverReport {
        model: info.model,
        version: info.version,
        pages,
    })
}

pub fn write_report(report: &DiscoverReport, dir: &Path) -> AppResult<()> {
    fs::create_dir_all(dir).map_err(|e| AppError::new("DISCOVER_WRITE", e.to_string()))?;
    let mut lines = vec![
        format!("model={}", report.model.clone().unwrap_or_default()),
        format!("version={}", report.version.clone().unwrap_or_default()),
        "path\tstatus\tbytes\tlogin_wall\tconstructors".into(),
    ];
    for page in &report.pages {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            page.path,
            page.status,
            page.bytes,
            page.login_wall,
            page.constructors.join(",")
        ));
    }
    fs::write(dir.join("pages.tsv"), lines.join("\n"))
        .map_err(|e| AppError::new("DISCOVER_WRITE", e.to_string()))?;
    let pages_dir = dir.join("pages");
    fs::create_dir_all(&pages_dir).map_err(|e| AppError::new("DISCOVER_WRITE", e.to_string()))?;
    for page in &report.pages {
        let name = page
            .path
            .trim_start_matches('/')
            .replace(['/', '?', '&', '='], "_");
        fs::write(pages_dir.join(format!("{name}.txt")), &page.body)
            .map_err(|e| AppError::new("DISCOVER_WRITE", e.to_string()))?;
    }
    Ok(())
}

fn redact(body: &str) -> String {
    let mut out = body.to_string();
    if let Ok(mac) = Regex::new(r"(?i)\b(?:[0-9a-f]{2}:){5}[0-9a-f]{2}\b") {
        out = mac.replace_all(&out, "02:00:00:00:00:00").into_owned();
    }
    if let Ok(ip) = Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b") {
        out = ip
            .replace_all(&out, |c: &regex::Captures| {
                let v = &c[0];
                if v.starts_with("192.168.") || v.starts_with("192.0.2.") || v == "0.0.0.0" {
                    v.to_string()
                } else {
                    "203.0.113.10".into()
                }
            })
            .into_owned();
    }
    if let Ok(token) = Regex::new(r"(?i)(token|password|passwd|pwd)[^\\n]{0,40}") {
        out = token.replace_all(&out, "$1=redacted").into_owned();
    }
    out
}

fn seed_paths() -> Vec<String> {
    [
        "/html/ssmp/deviceinfo/deviceinfo.asp",
        "/html/bbsp/waninfo/waninfo.asp",
        "/html/bbsp/common/wan_list_cache_wan.asp",
        "/html/bbsp/wan/wan.asp",
        "/html/amp/wlaninfo/wlaninfo.asp",
        "/html/amp/common/wlan_list.asp",
        "/html/amp/wlaninfo/getassociateddeviceinfo.asp",
        "/html/amp/wlaninfo/easymeshTopo.asp",
        "/html/amp/wlanbasic/WlanGuestWifiConfig.asp",
        "/html/amp/ethinfo/ethinfo.asp",
        "/html/amp/opticinfo/opticinfo.asp",
        "/html/bbsp/dhcpinfo/dhcpinfo.asp",
        "/html/bbsp/dhcpstatic/dhcpstatic.asp",
        "/html/bbsp/macfilter/macfilter.asp",
        "/html/bbsp/firewalllevel/firewalllevelviettela2.asp",
        "/html/bbsp/portmapping/portmapping.asp",
        "/html/bbsp/upnp/upnp.asp",
        "/html/bbsp/dmz/dmz.asp",
        "/html/bbsp/qossmart/qossmart.asp",
        "/html/bbsp/parentalctrl/parentalctrlstatus.asp",
        "/html/ssmp/userlog/logview.asp",
        "/html/bbsp/userdevinfo/userdevinfo.asp",
        "/html/ssmp/sntp/sntp.asp",
        "/html/bbsp/ddns/ddns.asp",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn menu_paths(body: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(re) = Regex::new(r#"(?i)(?:url:\s*"|href=["']|/)(html/[^"'?\s]+\.asp)"#) else {
        return out;
    };
    for cap in re.captures_iter(body) {
        out.insert(format!("/{}", cap[1].trim_start_matches('/')));
    }
    out
}

fn constructors(body: &str) -> Vec<String> {
    let body = decode_js(body);
    let Ok(re) = Regex::new(r"new\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(") else {
        return vec![];
    };
    let mut names = BTreeSet::new();
    for cap in re.captures_iter(&body) {
        names.insert(cap[1].to_string());
    }
    names.into_iter().take(24).collect()
}
