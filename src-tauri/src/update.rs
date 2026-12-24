use crate::error::{AppError, AppResult};
use crate::models::{UpdateAsset, UpdateInfo};
use serde_json::Value;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/Long18/home-network-dashboard/releases/latest";
const LATEST_HTML: &str = "https://github.com/Long18/home-network-dashboard/releases/latest";
const RELEASES: &str = "https://github.com/Long18/home-network-dashboard/releases";

pub async fn check_update() -> AppResult<UpdateInfo> {
    let client = reqwest::Client::builder()
        .user_agent("home-network-dashboard")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| AppError::new("UPDATE_CHECK_FAILED", e.to_string()))?;
    let res = client
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| AppError::new("UPDATE_CHECK_FAILED", e.to_string()))?;
    if res.status().as_u16() == 404 {
        return Ok(no_release());
    }
    if res.status().is_success() {
        return parse_api(res).await;
    }
    // Unauthenticated GitHub API often 403s; the HTML latest URL still redirects to the tag.
    html_fallback(&client, res.status().as_u16()).await
}

async fn parse_api(res: reqwest::Response) -> AppResult<UpdateInfo> {
    let value: Value = res
        .json()
        .await
        .map_err(|e| AppError::new("UPDATE_CHECK_FAILED", e.to_string()))?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches('v');
    let assets = value
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| {
            Some(UpdateAsset {
                name: a.get("name")?.as_str()?.into(),
                url: a.get("browser_download_url")?.as_str()?.into(),
                size: a.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
            })
        })
        .collect();
    Ok(info_for_tag(
        tag,
        value
            .get("body")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        value
            .get("html_url")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        assets,
    ))
}

async fn html_fallback(client: &reqwest::Client, api_status: u16) -> AppResult<UpdateInfo> {
    let res = client
        .get(LATEST_HTML)
        .send()
        .await
        .map_err(|e| AppError::new("UPDATE_CHECK_FAILED", e.to_string()))?;
    if res.status().as_u16() == 404 {
        return Ok(no_release());
    }
    if !res.status().is_success() {
        return Err(AppError::new(
            "UPDATE_CHECK_FAILED",
            format!("GitHub trả {api_status}"),
        ));
    }
    let tag = tag_from_release_url(res.url().as_str()).unwrap_or_default();
    if tag.is_empty() {
        return Err(AppError::new(
            "UPDATE_CHECK_FAILED",
            format!("GitHub trả {api_status}"),
        ));
    }
    Ok(info_for_tag(
        &tag,
        Some("Đọc từ trang Releases vì API GitHub giới hạn request.".into()),
        Some(res.url().to_string()),
        vec![],
    ))
}

fn no_release() -> UpdateInfo {
    UpdateInfo {
        current: CURRENT.into(),
        latest: None,
        newer: false,
        notes: Some("Chưa có GitHub Release.".into()),
        html_url: Some(RELEASES.into()),
        assets: vec![],
    }
}

fn info_for_tag(
    tag: &str,
    notes: Option<String>,
    html_url: Option<String>,
    assets: Vec<UpdateAsset>,
) -> UpdateInfo {
    UpdateInfo {
        current: CURRENT.into(),
        latest: if tag.is_empty() {
            None
        } else {
            Some(tag.into())
        },
        newer: !tag.is_empty() && version_newer(tag, CURRENT),
        notes,
        html_url,
        assets,
    }
}

fn tag_from_release_url(url: &str) -> Option<String> {
    let tag = url.rsplit("/releases/tag/").next()?;
    let tag = tag.split(['?', '#']).next()?.trim_start_matches('v');
    if tag.is_empty() || tag.contains('/') {
        None
    } else {
        Some(tag.into())
    }
}

fn version_newer(latest: &str, current: &str) -> bool {
    parse_ver(latest) > parse_ver(current)
}

fn parse_ver(v: &str) -> (u64, u64, u64) {
    let mut parts = v.split('.').map(|p| p.parse().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver() {
        assert!(version_newer("0.2.0", "0.1.0"));
        assert!(!version_newer("0.1.0", "0.1.0"));
        assert!(!version_newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn reads_tag_from_release_redirect() {
        assert_eq!(
            tag_from_release_url(
                "https://github.com/Long18/home-network-dashboard/releases/tag/v0.1.0"
            )
            .as_deref(),
            Some("0.1.0")
        );
        assert_eq!(
            tag_from_release_url("https://github.com/Long18/home-network-dashboard/releases"),
            None
        );
    }
}
