use crate::error::{AppError, AppResult};
use crate::models::{UpdateAsset, UpdateInfo};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/Long18/home-network-dashboard/releases/latest";
const LATEST_HTML: &str = "https://github.com/Long18/home-network-dashboard/releases/latest";
const RELEASES: &str = "https://github.com/Long18/home-network-dashboard/releases";
const DOWNLOAD_PREFIX: &str = "https://github.com/Long18/home-network-dashboard/releases/download/";

pub async fn check_update() -> AppResult<UpdateInfo> {
    let client = github_client(10)?;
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
    let page_url = res.url().as_str().to_string();
    let tag = tag_from_release_url(&page_url).unwrap_or_default();
    if tag.is_empty() {
        return Err(AppError::new(
            "UPDATE_CHECK_FAILED",
            format!("GitHub trả {api_status}"),
        ));
    }
    let html = res.text().await.unwrap_or_default();
    let mut assets = assets_from_html(&html, &tag);
    if assets.is_empty() {
        assets = scrape_assets(client, &tag).await;
    }
    Ok(info_for_tag(
        &tag,
        Some("Đọc từ trang Releases vì API GitHub giới hạn request.".into()),
        Some(page_url),
        assets,
    ))
}

async fn scrape_assets(client: &reqwest::Client, tag: &str) -> Vec<UpdateAsset> {
    let url = format!("{RELEASES}/expanded_assets/v{tag}");
    let Ok(res) = client.get(url).send().await else {
        return vec![];
    };
    let html = res.text().await.unwrap_or_default();
    assets_from_html(&html, tag)
}

fn assets_from_html(html: &str, tag: &str) -> Vec<UpdateAsset> {
    let mut assets = Vec::new();
    let needle = format!("/releases/download/v{tag}/");
    let mut rest = html;
    while let Some(at) = rest.find(&needle) {
        let after = &rest[at + needle.len()..];
        let name = after
            .split(['"', '\'', '?', '#', '<', ' ', '\n'])
            .next()
            .unwrap_or("")
            .to_string();
        rest = after;
        if name.is_empty() || assets.iter().any(|a: &UpdateAsset| a.name == name) {
            continue;
        }
        assets.push(UpdateAsset {
            url: format!("{DOWNLOAD_PREFIX}v{tag}/{name}"),
            name,
            size: 0,
        });
    }
    assets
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

fn github_client(timeout_secs: u64) -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("home-network-dashboard")
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| AppError::new("UPDATE_CHECK_FAILED", e.to_string()))
}

pub fn pick_asset<'a>(assets: &'a [UpdateAsset], os: &str, arch: &str) -> Option<&'a UpdateAsset> {
    let mut fallback = None;
    for asset in assets {
        if !asset_matches(&asset.name, os, arch) {
            continue;
        }
        let name = asset.name.to_ascii_lowercase();
        if name.ends_with(".dmg") || name.ends_with("-setup.exe") {
            return Some(asset);
        }
        fallback = Some(asset);
    }
    fallback
}

fn asset_matches(name: &str, os: &str, arch: &str) -> bool {
    let n = name.to_ascii_lowercase();
    match os {
        "macos" => {
            if !(n.ends_with(".dmg") || n.ends_with(".app.tar.gz")) {
                return false;
            }
            match arch {
                "aarch64" => n.contains("aarch64") || n.contains("arm64"),
                "x86_64" => (n.contains("x64") || n.contains("x86_64")) && !n.contains("setup"),
                _ => false,
            }
        }
        "windows" => n.ends_with("-setup.exe") || n.ends_with(".msi"),
        _ => false,
    }
}

fn sum_for(sums: &str, name: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(file) = parts.next() else { continue };
        if file.trim_start_matches('*') == name {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn allowed_download(url: &str) -> bool {
    url.starts_with(DOWNLOAD_PREFIX)
}

pub async fn stage_update() -> AppResult<PathBuf> {
    if cfg!(debug_assertions) {
        return Err(AppError::new(
            "UPDATE_DEV",
            "Bản dev không tự cập nhật. Cài app từ GitHub Release rồi bấm Cập nhật.",
        ));
    }
    let info = check_update().await?;
    if !info.newer {
        return Err(AppError::new("UPDATE_CURRENT", "Đang dùng bản mới nhất."));
    }
    let latest = info.latest.clone().unwrap_or_default();
    let asset = pick_asset(&info.assets, std::env::consts::OS, std::env::consts::ARCH)
        .cloned()
        .ok_or_else(|| {
            AppError::new(
                "UPDATE_NO_ASSET",
                "Release mới không có bản cài cho máy này.",
            )
        })?;
    if !allowed_download(&asset.url) {
        return Err(AppError::new(
            "UPDATE_BAD_URL",
            "Địa chỉ tải không thuộc GitHub Releases của app.",
        ));
    }
    let (exe, target) = install_target()?;
    let dir = std::env::temp_dir().join(format!("hnd-update-{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| AppError::new("UPDATE_INSTALL_FAILED", e.to_string()))?;
    let client = github_client(180)?;
    let bytes = download(&client, &asset.url).await?;
    let sums_url = format!("{DOWNLOAD_PREFIX}v{latest}/SHA256SUMS.txt");
    let sums = String::from_utf8(download(&client, &sums_url).await?)
        .map_err(|_| AppError::new("UPDATE_CHECKSUM", "SHA256SUMS.txt không đọc được."))?;
    let expected = sum_for(&sums, &asset.name).ok_or_else(|| {
        AppError::new("UPDATE_CHECKSUM", "Release thiếu SHA256 cho file cập nhật.")
    })?;
    if sha256_hex(&bytes) != expected {
        return Err(AppError::new(
            "UPDATE_CHECKSUM",
            "File tải về không khớp SHA256 trên GitHub.",
        ));
    }
    let package = dir.join(&asset.name);
    fs::write(&package, bytes)
        .map_err(|e| AppError::new("UPDATE_INSTALL_FAILED", e.to_string()))?;
    write_helper(&dir, &package, &exe, &target)
}

async fn download(client: &reqwest::Client, url: &str) -> AppResult<Vec<u8>> {
    if !allowed_download(url) {
        return Err(AppError::new(
            "UPDATE_BAD_URL",
            "Địa chỉ tải không thuộc GitHub Releases của app.",
        ));
    }
    let res = client
        .get(url)
        .send()
        .await
        .map_err(|e| AppError::new("UPDATE_DOWNLOAD_FAILED", e.to_string()))?;
    if !res.status().is_success() {
        return Err(AppError::new(
            "UPDATE_DOWNLOAD_FAILED",
            format!("GitHub trả {} khi tải bản cập nhật.", res.status()),
        ));
    }
    let bytes = res
        .bytes()
        .await
        .map_err(|e| AppError::new("UPDATE_DOWNLOAD_FAILED", e.to_string()))?;
    if bytes.len() > 200 * 1024 * 1024 {
        return Err(AppError::new(
            "UPDATE_DOWNLOAD_FAILED",
            "File cập nhật lớn bất thường.",
        ));
    }
    Ok(bytes.to_vec())
}

fn install_target() -> AppResult<(PathBuf, PathBuf)> {
    let exe = std::env::current_exe()
        .map_err(|e| AppError::new("UPDATE_INSTALL_FAILED", e.to_string()))?;
    #[cfg(target_os = "macos")]
    {
        let app = bundle_from_exe(&exe).ok_or_else(|| {
            AppError::new(
                "UPDATE_DEV",
                "Hãy mở app đã cài, không phải bản build trong thư mục dự án.",
            )
        })?;
        assert_writable(app.parent().unwrap_or(Path::new("/")))?;
        Ok((exe, app))
    }
    #[cfg(not(target_os = "macos"))]
    {
        assert_writable(exe.parent().unwrap_or(Path::new(".")))?;
        Ok((exe.clone(), exe))
    }
}

#[cfg(target_os = "macos")]
fn bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    if macos.file_name()?.to_str()? != "MacOS" {
        return None;
    }
    let contents = macos.parent()?;
    if contents.file_name()?.to_str()? != "Contents" {
        return None;
    }
    contents.parent().map(Path::to_path_buf)
}

fn assert_writable(dir: &Path) -> AppResult<()> {
    let probe = dir.join(".hnd-write-test");
    fs::write(&probe, b"1").map_err(|_| {
        AppError::new(
            "UPDATE_INSTALL_FAILED",
            "Không ghi được vào thư mục cài app. Chuyển app vào Applications hoặc chạy lại với quyền cài đặt.",
        )
    })?;
    let _ = fs::remove_file(probe);
    Ok(())
}

#[cfg(any(target_os = "macos", test))]
fn mac_script(pid: u32, package: &Path, target: &Path, dir: &Path) -> String {
    format!(
        r#"#!/bin/sh
PID={pid}
PKG={pkg}
APP={app}
DIR={dir}
MNT="$DIR/mnt"
NEW="$APP.update-new"
OLD="$APP.update-old"
while kill -0 "$PID" 2>/dev/null; do sleep 0.2; done
mkdir -p "$MNT"
case "$PKG" in
  *.dmg)
    hdiutil attach -nobrowse -mountpoint "$MNT" "$PKG" >/dev/null
    SRC=$(find "$MNT" -maxdepth 1 -name '*.app' | head -n 1)
    ;;
  *)
    tar -xzf "$PKG" -C "$MNT"
    SRC=$(find "$MNT" -maxdepth 2 -name '*.app' | head -n 1)
    ;;
esac
if [ -n "$SRC" ]; then
  rm -rf "$NEW"
  if cp -R "$SRC" "$NEW"; then
    rm -rf "$OLD"
    if mv "$APP" "$OLD"; then
      if mv "$NEW" "$APP"; then
        rm -rf "$OLD"
        xattr -dr com.apple.quarantine "$APP" >/dev/null 2>&1 || true
      else
        mv "$OLD" "$APP"
      fi
    fi
  fi
  rm -rf "$NEW"
fi
case "$PKG" in
  *.dmg) hdiutil detach "$MNT" >/dev/null 2>&1 || true ;;
esac
open "$APP"
"#,
        pkg = sh_quote(&package.to_string_lossy()),
        app = sh_quote(&target.to_string_lossy()),
        dir = sh_quote(&dir.to_string_lossy()),
    )
}

fn write_helper(dir: &Path, package: &Path, _exe: &Path, target: &Path) -> AppResult<PathBuf> {
    let pid = std::process::id();
    #[cfg(target_os = "macos")]
    {
        let helper = dir.join("apply.sh");
        let body = mac_script(pid, package, target, dir);
        fs::write(&helper, body)
            .map_err(|e| AppError::new("UPDATE_INSTALL_FAILED", e.to_string()))?;
        Ok(helper)
    }
    #[cfg(windows)]
    {
        let helper = dir.join("apply.ps1");
        let quote = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
        let msi = package
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("msi"));
        let install = if msi {
            format!(
                "Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/i', ('\"' + {} + '\"'), '/qn') -Wait",
                quote(package)
            )
        } else {
            format!(
                "Start-Process -FilePath {} -ArgumentList '/S' -Wait",
                quote(package)
            )
        };
        let body = format!(
            "Wait-Process -Id {pid} -ErrorAction SilentlyContinue\r\ntry {{ {install} | Out-Null }} catch {{}}\r\nStart-Process -FilePath {}\r\n",
            quote(target)
        );
        // Windows PowerShell 5 needs a BOM to read UTF-8 paths correctly.
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(body.as_bytes());
        fs::write(&helper, bytes)
            .map_err(|e| AppError::new("UPDATE_INSTALL_FAILED", e.to_string()))?;
        Ok(helper)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (dir, package, target, pid);
        Err(AppError::new(
            "UPDATE_INSTALL_FAILED",
            "Hệ điều hành này chưa hỗ trợ cập nhật trong app.",
        ))
    }
}

#[cfg(any(target_os = "macos", test))]
fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn launch_helper(helper: &Path) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::process::CommandExt;
        std::process::Command::new("/bin/sh")
            .arg(helper)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| AppError::new("UPDATE_INSTALL_FAILED", e.to_string()))?;
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(helper)
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| AppError::new("UPDATE_INSTALL_FAILED", e.to_string()))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = helper;
        Err(AppError::new(
            "UPDATE_INSTALL_FAILED",
            "Hệ điều hành này chưa hỗ trợ cập nhật trong app.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::UpdateAsset;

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

    #[test]
    fn picks_mac_and_windows_assets() {
        let assets = vec![
            UpdateAsset {
                name: "Home.Network.Dashboard_0.1.0_aarch64.dmg".into(),
                url: "https://example.invalid/a".into(),
                size: 1,
            },
            UpdateAsset {
                name: "Home.Network.Dashboard_0.1.0_x64.dmg".into(),
                url: "https://example.invalid/b".into(),
                size: 1,
            },
            UpdateAsset {
                name: "Home.Network.Dashboard_0.1.0_x64-setup.exe".into(),
                url: "https://example.invalid/c".into(),
                size: 1,
            },
        ];
        assert_eq!(
            pick_asset(&assets, "macos", "aarch64").map(|a| a.name.as_str()),
            Some("Home.Network.Dashboard_0.1.0_aarch64.dmg")
        );
        assert_eq!(
            pick_asset(&assets, "windows", "x86_64").map(|a| a.name.as_str()),
            Some("Home.Network.Dashboard_0.1.0_x64-setup.exe")
        );
    }

    #[test]
    fn reads_sha256sums_line() {
        let sums = "abc123  Home.Network.Dashboard_0.1.0_aarch64.dmg\n";
        assert_eq!(
            sum_for(sums, "Home.Network.Dashboard_0.1.0_aarch64.dmg").as_deref(),
            Some("abc123")
        );
        assert!(sum_for(sums, "missing.dmg").is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_helper_replaces_app_and_reopens_it() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("hnd-update-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("source/Test.app")).unwrap();
        fs::create_dir_all(root.join("Installed Test.app")).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("source/Test.app/version"), "new").unwrap();
        fs::write(root.join("Installed Test.app/version"), "old").unwrap();
        let package = root.join("update.app.tar.gz");
        assert!(
            std::process::Command::new("tar")
                .arg("-czf")
                .arg(&package)
                .arg("-C")
                .arg(root.join("source"))
                .arg("Test.app")
                .status()
                .unwrap()
                .success()
        );
        let opener = root.join("bin/open");
        fs::write(
            &opener,
            format!(
                "#!/bin/sh\necho \"$1\" >> {}\n",
                sh_quote(&root.join("opened").to_string_lossy())
            ),
        )
        .unwrap();
        fs::set_permissions(&opener, fs::Permissions::from_mode(0o755)).unwrap();
        let app = root.join("Installed Test.app");
        let run = |package: &Path, dir: &Path| {
            let mut child = std::process::Command::new("true").spawn().unwrap();
            let pid = child.id();
            child.wait().unwrap();
            let script = mac_script(pid, package, &app, dir);
            let status = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(script)
                .env(
                    "PATH",
                    format!(
                        "{}:/usr/bin:/bin:/usr/sbin:/sbin",
                        root.join("bin").display()
                    ),
                )
                .status()
                .unwrap();
            assert!(status.success());
        };
        run(&package, &root.join("work"));
        assert_eq!(fs::read_to_string(app.join("version")).unwrap(), "new");

        fs::write(app.join("version"), "previous").unwrap();
        run(&root.join("missing.tar.gz"), &root.join("failed"));
        assert_eq!(fs::read_to_string(app.join("version")).unwrap(), "previous");
        assert_eq!(
            fs::read_to_string(root.join("opened"))
                .unwrap()
                .lines()
                .count(),
            2
        );
        fs::remove_dir_all(root).unwrap();
    }
}
