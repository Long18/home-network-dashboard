use crate::error::{AppError, AppResult};
use crate::lan::{LanClient, join_url, merge_cookie};
use crate::models::*;
use crate::parse::*;
use base64::Engine;
use reqwest::Method;
use std::collections::HashMap;
use tokio::time::{Duration, sleep};

const LANG_COOKIE: &str = "Cookie=body:Language:english:id=-1";

pub struct HuaweiSession {
    pub cookie: String,
    pub username: String,
}

pub struct HuaweiState {
    pub client: LanClient,
    pub url: String,
    pub session: Option<HuaweiSession>,
    pub traffic: Option<TrafficMem>,
    pub managed_qos: HashMap<String, Vec<String>>,
    pub capabilities: Capabilities,
}

#[derive(Clone)]
pub struct TrafficMem {
    pub kind: String,
    pub at_ms: u128,
    pub sent: u64,
    pub received: u64,
}

impl HuaweiState {
    pub fn new(url: String) -> AppResult<Self> {
        Ok(Self {
            client: LanClient::new()?,
            url,
            session: None,
            traffic: None,
            managed_qos: HashMap::new(),
            capabilities: Capabilities::huawei_base(),
        })
    }

    pub async fn probe(url: &str) -> AppResult<RouterInfo> {
        let client = LanClient::new()?;
        let res = client.get(&join_url(url, "/"), None).await?;
        let (model, version) = parse_product(&res.body);
        if !looks_like_huawei(&res.body) {
            return Err(AppError::new(
                "NOT_HUAWEI",
                "Không nhận diện được firmware Huawei.",
            ));
        }
        Ok(RouterInfo {
            reachable: true,
            provider: "huawei".into(),
            model,
            version,
            url: url.into(),
        })
    }

    fn cookie(&self) -> AppResult<&str> {
        self.session
            .as_ref()
            .map(|s| s.cookie.as_str())
            .ok_or_else(|| AppError::new("UNAUTHENTICATED", "Cần đăng nhập modem."))
    }

    async fn get(&self, path: &str) -> AppResult<crate::lan::LanResponse> {
        self.client
            .get(&join_url(&self.url, path), Some(self.cookie()?))
            .await
    }

    async fn post_form(
        &self,
        path: &str,
        form: Vec<(String, String)>,
    ) -> AppResult<crate::lan::LanResponse> {
        self.client
            .request(
                &join_url(&self.url, path),
                Method::POST,
                Some(&form),
                Some(self.cookie()?),
                None,
                None,
            )
            .await
    }

    pub async fn login(&mut self, username: &str, password: &str) -> AppResult<()> {
        let home = self
            .client
            .get(&join_url(&self.url, "/"), Some(LANG_COOKIE))
            .await?;
        let lock = parse_login_page(&home.body);
        if lock.lock_left > 0 {
            return Err(AppError::locked(lock.lock_left));
        }
        let token_res = self
            .client
            .request(
                &join_url(&self.url, "/asp/GetRandCount.asp"),
                Method::POST,
                Some(&[]),
                Some(LANG_COOKIE),
                Some(&join_url(&self.url, "/")),
                None,
            )
            .await?;
        if token_res.status != 200 || token_res.body.trim().is_empty() {
            return Err(AppError::new(
                "LOGIN_TOKEN_UNAVAILABLE",
                "Không lấy được token đăng nhập.",
            ));
        }
        let token = token_res
            .body
            .trim_start_matches('\u{feff}')
            .trim()
            .to_string();
        let initial = merge_cookie(LANG_COOKIE, &token_res.headers);
        let encoded = base64::engine::general_purpose::STANDARD.encode(password.as_bytes());
        let login = self
            .client
            .request(
                &join_url(&self.url, "/login.cgi"),
                Method::POST,
                Some(&[
                    ("UserName".into(), username.into()),
                    ("PassWord".into(), encoded),
                    ("Language".into(), "english".into()),
                    ("x.X_HW_Token".into(), token),
                ]),
                Some(&initial),
                Some(&join_url(&self.url, "/")),
                None,
            )
            .await?;
        let candidate = merge_cookie(&initial, &login.headers);
        for _ in 0..4 {
            let frame = self
                .client
                .get(&join_url(&self.url, "/frame.asp"), Some(&candidate))
                .await?;
            let waiting = frame
                .body
                .to_ascii_lowercase()
                .contains("<title>waiting...</title>");
            if frame.status == 200
                && frame.body.len() > 200
                && !waiting
                && !frame.body.contains("txt_Password")
                && !frame.body.contains("login.cgi")
            {
                self.session = Some(HuaweiSession {
                    cookie: candidate.clone(),
                    username: username.into(),
                });
                self.after_login().await?;
                self.probe_destinations().await;
                return Ok(());
            }
            sleep(Duration::from_millis(200)).await;
        }
        let home = self.client.get(&join_url(&self.url, "/"), None).await?;
        let lock = parse_login_page(&home.body);
        if lock.lock_left > 0 {
            return Err(AppError::locked(lock.lock_left));
        }
        Err(AppError::new(
            "LOGIN_REJECTED",
            format!(
                "Sai tài khoản hoặc mật khẩu. Modem khóa sau {} lần sai.",
                lock.lock_after
            ),
        ))
    }

    async fn after_login(&mut self) -> AppResult<()> {
        let frame = self.get("/frame.asp").await?;
        if !frame
            .body
            .contains("url: \"html/bbsp/waninfo/waninfo.asp\"")
        {
            let token_res = self.get("/html/ssmp/common/GetRandToken.asp").await?;
            let token = token_res
                .body
                .trim_start_matches('\u{feff}')
                .trim()
                .to_string();
            if token_res.status == 200 && !token.is_empty() {
                let _ = self
                    .post_form(
                        "/changeMenu.cgi?&RequestFile=index.asp",
                        vec![("mode".into(), "1".into()), ("x.X_HW_Token".into(), token)],
                    )
                    .await;
            }
        }
        Ok(())
    }

    pub async fn logout(&mut self) {
        if self.session.is_some() {
            let _ = self
                .post_form("/logout.cgi?RequestFile=html/logout.html", vec![])
                .await;
        }
        self.session = None;
        self.traffic = None;
        self.managed_qos.clear();
        self.capabilities = Capabilities::huawei_base();
    }

    pub async fn devices(&self) -> AppResult<Vec<Device>> {
        let mut res = self
            .client
            .request(
                &join_url(&self.url, "/html/bbsp/common/GetLanUserDevInfo.asp"),
                Method::POST,
                None,
                Some(self.cookie()?),
                None,
                None,
            )
            .await?;
        if res.status == 404 {
            self.after_login_retry().await?;
            sleep(Duration::from_millis(250)).await;
            res = self
                .client
                .request(
                    &join_url(&self.url, "/html/bbsp/common/GetLanUserDevInfo.asp"),
                    Method::POST,
                    None,
                    Some(self.cookie()?),
                    None,
                    None,
                )
                .await?;
        }
        if res.status != 200 {
            return Err(AppError::new(
                "DEVICE_LIST_FAILED",
                "Không đọc được danh sách thiết bị.",
            ));
        }
        let mut devices = parse_devices(&res.body);
        if devices.is_empty() {
            return Err(AppError::new(
                "DEVICE_DATA_UNAVAILABLE",
                "Modem trả về trang đăng nhập hoặc dữ liệu không đúng định dạng.",
            ));
        }
        let pages = [
            "/html/bbsp/userdevinfo/userdevinfolan.asp",
            "/html/bbsp/userdevinfo/userdevinfosmart.asp?type=wifidev",
            "/html/bbsp/userdevinfo/userdevinfo.asp",
        ];
        for path in pages {
            if let Ok(page) = self.get(path).await
                && page.status == 200
            {
                for d in &mut devices {
                    if let Some(name) = host_name_for(&page.body, &d.mac)
                        && !poor_name(&name)
                    {
                        d.hostname = name.clone();
                        d.name = name;
                    }
                }
            }
        }
        for d in &mut devices {
            if d.hostname.is_empty() && !poor_name(&d.name) {
                d.hostname = d.name.clone();
            }
            if poor_name(&d.name) {
                d.name = "Chưa đặt tên".into();
            }
        }
        Ok(devices)
    }

    async fn after_login_retry(&self) -> AppResult<()> {
        let frame = self.get("/frame.asp").await?;
        if !frame
            .body
            .contains("url: \"html/bbsp/waninfo/waninfo.asp\"")
        {
            let token_res = self.get("/html/ssmp/common/GetRandToken.asp").await?;
            let token = token_res
                .body
                .trim_start_matches('\u{feff}')
                .trim()
                .to_string();
            if token_res.status == 200 && !token.is_empty() {
                let _ = self
                    .post_form(
                        "/changeMenu.cgi?&RequestFile=index.asp",
                        vec![("mode".into(), "1".into()), ("x.X_HW_Token".into(), token)],
                    )
                    .await;
            }
        }
        Ok(())
    }

    pub async fn mac_filter(&self) -> AppResult<MacFilter> {
        let res = self.get("/html/bbsp/macfilter/macfilter.asp").await?;
        if !mac_filter_valid(&res.body) {
            return Err(AppError::new(
                "FILTER_DATA_UNAVAILABLE",
                "Không đọc được cấu hình lọc MAC hợp lệ từ modem.",
            ));
        }
        Ok(parse_mac_filter(&res.body))
    }

    pub async fn set_block(
        &mut self,
        mac: &str,
        block: bool,
        protected: &[String],
    ) -> AppResult<bool> {
        let mac = norm_mac(mac);
        if !valid_mac(&mac) {
            return Err(AppError::new("INVALID_MAC", "MAC không hợp lệ."));
        }
        if block && protected.iter().any(|m| m == &mac) {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị chặn.",
            ));
        }
        let devices = self.devices().await?;
        let dev = devices
            .iter()
            .find(|d| d.mac == mac)
            .ok_or_else(|| AppError::new("DEVICE_NOT_FOUND", "Không thấy thiết bị."))?;
        let mut page = self.get("/html/bbsp/macfilter/macfilter.asp").await?;
        if !mac_filter_valid(&page.body) {
            return Err(AppError::new(
                "FILTER_DATA_UNAVAILABLE",
                "Không đổi gì vì thiếu token/cấu hình.",
            ));
        }
        let mut filter = parse_mac_filter(&page.body);
        if filter.mode.as_deref() != Some("blacklist") {
            return Err(AppError::new(
                "WHITELIST_MODE",
                "Đang dùng allowlist; không tự đổi chính sách hiện tại.",
            ));
        }
        let present = filter.entries.iter().any(|e| e.mac == mac);
        if !block && present {
            let entry = filter.entries.iter().find(|e| e.mac == mac).unwrap();
            let token = page_token(&page.body).unwrap();
            self.post_form(
                "/html/bbsp/macfilter/del.cgi?x=InternetGatewayDevice.X_HW_Security.MacFilter&RequestFile=html/bbsp/macfilter/macfilter.asp",
                vec![(entry.domain.clone(), String::new()), ("x.X_HW_Token".into(), token)],
            )
            .await?;
        } else if block && !present {
            if !filter.enabled {
                let token = page_token(&page.body).unwrap();
                self.post_form(
                    "/html/bbsp/macfilter/set.cgi?x=InternetGatewayDevice.X_HW_Security&RequestFile=html/bbsp/macfilter/macfilter.asp",
                    vec![
                        ("x.MacFilterRight".into(), "1".into()),
                        ("x.MacFilterPolicy".into(), "0".into()),
                        ("x.X_HW_Token".into(), token),
                    ],
                )
                .await?;
                page = self.get("/html/bbsp/macfilter/macfilter.asp").await?;
                if !mac_filter_valid(&page.body) {
                    return Err(AppError::new(
                        "FILTER_DATA_UNAVAILABLE",
                        "Thiếu token sau khi bật bộ lọc.",
                    ));
                }
                filter = parse_mac_filter(&page.body);
                let _ = filter;
            }
            let token = page_token(&self.get("/html/bbsp/macfilter/macfilter.asp").await?.body)
                .ok_or_else(|| AppError::new("FILTER_DATA_UNAVAILABLE", "Thiếu token."))?;
            self.post_form(
                "/html/bbsp/macfilter/add.cgi?x=InternetGatewayDevice.X_HW_Security.MacFilter&RequestFile=html/bbsp/macfilter/macfilter.asp",
                vec![
                    ("x.SourceMACAddress".into(), mac.clone()),
                    ("x.DeviceAlias".into(), dev.name.clone()),
                    ("x.X_HW_Token".into(), token),
                ],
            )
            .await?;
        }
        let verify = parse_mac_filter(&self.get("/html/bbsp/macfilter/macfilter.asp").await?.body);
        let blocked = verify.entries.iter().any(|e| e.mac == mac);
        if blocked != block {
            return Err(AppError::new(
                "READ_AFTER_WRITE_MISMATCH",
                "Modem không phản ánh thay đổi MAC filter.",
            ));
        }
        Ok(blocked)
    }

    pub async fn kick(&mut self, mac: &str, protected: &[String]) -> AppResult<()> {
        let mac = norm_mac(mac);
        if protected.iter().any(|m| m == &mac) {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị kick.",
            ));
        }
        let devices = self.devices().await?;
        let dev = devices
            .iter()
            .find(|d| d.mac == mac)
            .ok_or_else(|| AppError::new("DEVICE_NOT_FOUND", "Không thấy thiết bị."))?;
        let pages = [
            "/html/bbsp/userdevinfo/userdevinfolan.asp",
            "/html/bbsp/userdevinfo/userdevinfosmart.asp?type=wifidev",
            "/html/bbsp/userdevinfo/userdevinfo.asp",
        ];
        let mut token = None;
        let mut request_file = None;
        for path in pages {
            if let Ok(page) = self.get(path).await
                && page.status == 200
                && page_token(&page.body).is_some()
                && page.body.contains("InternetGatewayDevice.")
            {
                token = page_token(&page.body);
                request_file = Some(
                    path.split('?')
                        .next()
                        .unwrap()
                        .trim_start_matches('/')
                        .to_string(),
                );
                break;
            }
        }
        let (Some(token), Some(request_file)) = (token, request_file) else {
            self.capabilities.kick = Cap::Unsupported;
            return Err(AppError::new(
                "KICK_UNSUPPORTED",
                "Firmware không lộ thao tác ngắt tạm thời. Dùng chặn MAC nếu cần cấm thiết bị.",
            ));
        };
        if !dev.domain.starts_with("InternetGatewayDevice.") {
            self.capabilities.kick = Cap::Unsupported;
            return Err(AppError::new(
                "KICK_UNSUPPORTED",
                "Không đọc được Domain thiết bị để ngắt tạm thời.",
            ));
        }
        let before = self.mac_filter().await.ok();
        self.post_form(
            &format!("/del.cgi?x=InternetGatewayDevice.LANDevice.1.X_HW_UserDev&RequestFile={request_file}"),
            vec![(dev.domain.clone(), String::new()), ("x.X_HW_Token".into(), token)],
        )
        .await?;
        sleep(Duration::from_millis(500)).await;
        if let (Some(before), Ok(after)) = (before, self.mac_filter().await) {
            let became = after.entries.iter().any(|e| e.mac == mac)
                && !before.entries.iter().any(|e| e.mac == mac);
            if became {
                return Err(AppError::new(
                    "KICK_BECAME_BLOCK",
                    "Thao tác đã ghi vào MAC filter; không coi là kick tạm thời.",
                ));
            }
        }
        let still = self.devices().await?.into_iter().find(|d| d.mac == mac);
        if still.as_ref().map(|d| d.online).unwrap_or(false) {
            return Err(AppError::new(
                "KICK_UNVERIFIED",
                "Modem nhận lệnh nhưng thiết bị vẫn online. Không chuyển sang chặn MAC.",
            ));
        }
        self.capabilities.kick = Cap::Available;
        Ok(())
    }

    pub async fn qos(&self) -> AppResult<QosState> {
        let res = self.get("/html/bbsp/qossmart/qossmart.asp").await?;
        if page_token(&res.body).is_none() {
            return Err(AppError::new(
                "QOS_DATA_UNAVAILABLE",
                "Không đọc được cấu hình QoS hợp lệ từ modem.",
            ));
        }
        let mut qos = parse_qos(&res.body);
        qos.managed_macs = self.managed_qos.keys().cloned().collect();
        Ok(qos)
    }

    pub async fn set_qos(&mut self, mac: &str, dscp: u8, enabled: bool) -> AppResult<QosState> {
        if ![34, 46].contains(&dscp) && enabled {
            return Err(AppError::new("INVALID_DSCP", "Chỉ hỗ trợ DSCP 34 hoặc 46."));
        }
        let mac = norm_mac(mac);
        let devices = self.devices().await?;
        let dev = devices.iter().find(|d| d.mac == mac).ok_or_else(|| {
            AppError::new("DEVICE_OR_IP_UNAVAILABLE", "Thiết bị hoặc IP không có.")
        })?;
        if !valid_ipv4(&dev.ip) {
            return Err(AppError::new(
                "DEVICE_OR_IP_UNAVAILABLE",
                "Thiết bị hoặc IP không có.",
            ));
        }
        if !enabled {
            let ids = self.managed_qos.get(&mac).cloned().unwrap_or_default();
            if ids.is_empty() {
                return Err(AppError::new(
                    "QOS_RULE_NOT_MANAGED",
                    "Không xoá rule QoS không do phiên này tạo.",
                ));
            }
            for id in &ids {
                let page = self.get("/html/bbsp/qossmart/qossmart.asp").await?;
                let token = page_token(&page.body)
                    .ok_or_else(|| AppError::new("QOS_TOKEN_UNAVAILABLE", "Thiếu token QoS."))?;
                if parse_qos(&page.body).rules.iter().any(|r| &r.domain == id) {
                    self.post_form(
                        "/html/bbsp/qossmart/del.cgi?x=InternetGatewayDevice.QueueManagement.X_HW_Classification&RequestFile=html/bbsp/qossmart/qossmart.asp",
                        vec![(id.clone(), String::new()), ("x.X_HW_Token".into(), token)],
                    )
                    .await?;
                }
            }
            let check = parse_qos(&self.get("/html/bbsp/qossmart/qossmart.asp").await?.body);
            if ids
                .iter()
                .any(|id| check.rules.iter().any(|r| &r.domain == id))
            {
                return Err(AppError::new(
                    "QOS_DELETE_UNVERIFIED",
                    "Không xác nhận được việc xoá rule QoS.",
                ));
            }
            self.managed_qos.remove(&mac);
            return self.qos().await;
        }
        let mut page = self.get("/html/bbsp/qossmart/qossmart.asp").await?;
        let mut qos = parse_qos(&page.body);
        if !qos.ip_classification {
            return Err(AppError::new(
                "QOS_UNAVAILABLE",
                "Firmware không phân loại theo IP.",
            ));
        }
        if !qos.enabled && !qos.rules.is_empty() {
            return Err(AppError::new(
                "QOS_DISABLED_WITH_EXISTING_RULES",
                "QoS đang tắt nhưng đã có rule khác. Không tự kích hoạt các rule ngoài dashboard.",
            ));
        }
        let mut before: Vec<String> = qos.rules.iter().map(|r| r.domain.clone()).collect();
        let mut created = Vec::new();
        for direction in ["up", "down"] {
            let exists = qos.rules.iter().any(|r| qos_dir(r, &dev.ip, direction));
            if exists {
                continue;
            }
            page = self.get("/html/bbsp/qossmart/qossmart.asp").await?;
            let token = page_token(&page.body)
                .ok_or_else(|| AppError::new("QOS_TOKEN_UNAVAILABLE", "Thiếu token QoS."))?;
            self.post_form(
                "/html/bbsp/qossmart/add.cgi?x=InternetGatewayDevice.QueueManagement.X_HW_Classification&RequestFile=html/bbsp/qossmart/qossmart.asp",
                qos_form(&dev.ip, dscp, direction, &token),
            )
            .await?;
            sleep(Duration::from_millis(200)).await;
            qos = parse_qos(&self.get("/html/bbsp/qossmart/qossmart.asp").await?.body);
            let added = qos.rules.iter().find(|r| {
                qos_dir(r, &dev.ip, direction)
                    && r.dscp.parse::<u8>().ok() == Some(dscp)
                    && !before.contains(&r.domain)
            });
            let Some(added) = added else {
                return Err(AppError::new(
                    "QOS_RULE_ADD_UNVERIFIED",
                    "Không xác nhận được rule QoS mới.",
                ));
            };
            created.push(added.domain.clone());
            before.push(added.domain.clone());
        }
        if !qos.enabled {
            let latest = self.get("/html/bbsp/qossmart/qossmart.asp").await?;
            let token = page_token(&latest.body).unwrap();
            self.post_form(
                "/html/bbsp/qossmart/set.cgi?x=InternetGatewayDevice.QueueManagement&RequestFile=html/bbsp/qossmart/qossmart.asp",
                vec![
                    ("x.X_HW_ClassificationEnable".into(), "1".into()),
                    ("x.X_HW_Token".into(), token),
                ],
            )
            .await?;
            qos = parse_qos(&self.get("/html/bbsp/qossmart/qossmart.asp").await?.body);
            if !qos.enabled {
                return Err(AppError::new(
                    "QOS_ENABLE_UNVERIFIED",
                    "Không xác nhận được việc bật QoS.",
                ));
            }
        }
        let managed = self.managed_qos.entry(mac).or_default();
        managed.extend(created);
        self.qos().await
    }

    pub async fn traffic(&mut self) -> AppResult<TrafficSample> {
        let referer = join_url(&self.url, "/html/bbsp/waninfo/waninfo.asp");
        let ip = self
            .client
            .request(
                &join_url(&self.url, "/html/bbsp/common/get_wan_list_ipwanstat.asp"),
                Method::GET,
                None,
                Some(self.cookie()?),
                Some(&referer),
                None,
            )
            .await?;
        let ppp = self
            .client
            .request(
                &join_url(&self.url, "/html/bbsp/common/get_wan_list_pppwanstat.asp"),
                Method::GET,
                None,
                Some(self.cookie()?),
                Some(&referer),
                None,
            )
            .await?;
        let ppp_rows = parse_wan_counters(&ppp.body);
        let ip_rows = parse_wan_counters(&ip.body);
        let (rows, kind) = if !ppp_rows.is_empty() {
            (ppp_rows, "PPPoE")
        } else {
            (ip_rows, "IP WAN")
        };
        if rows.is_empty() {
            return Err(AppError::new(
                "TRAFFIC_COUNTERS_UNAVAILABLE",
                "Không đọc được bộ đếm WAN.",
            ));
        }
        let sent: u64 = rows.iter().map(|r| r.sent).sum();
        let received: u64 = rows.iter().map(|r| r.received).sum();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let mut sample = TrafficSample {
            kind: kind.into(),
            upload_mbps: None,
            download_mbps: None,
            warmup: true,
            window_seconds: None,
            sent,
            received,
        };
        if let Some(prev) = &self.traffic
            && prev.kind == kind
            && now > prev.at_ms
        {
            let seconds = (now - prev.at_ms) as f64 / 1000.0;
            if (0.5..=60.0).contains(&seconds)
                && let (Some(up), Some(down)) = (
                    counter_delta(sent, prev.sent),
                    counter_delta(received, prev.received),
                )
            {
                sample.upload_mbps = Some(mbps(up, seconds));
                sample.download_mbps = Some(mbps(down, seconds));
                sample.window_seconds = Some((seconds * 10.0).round() / 10.0);
                sample.warmup = false;
            }
        }
        self.traffic = Some(TrafficMem {
            kind: kind.into(),
            at_ms: now,
            sent,
            received,
        });
        Ok(sample)
    }

    pub async fn probe_destinations(&mut self) -> Destinations {
        let paths = [
            "/html/bbsp/nat/nat.asp",
            "/html/ssmp/accmac/accmac.asp",
            "/html/bbsp/waninfo/waninfo.asp",
            "/html/ssmp/dhcp/dhcp.asp",
            "/html/maintain/log.asp",
            "/html/ssmp/cfgfile/cfgfile.asp",
        ];
        for path in paths {
            if let Ok(res) = self.get(path).await
                && res.status == 200
                && !res.body.contains("txt_Password")
            {
                let items = parse_destination_hosts(&res.body);
                let useful: Vec<_> = items
                    .into_iter()
                    .filter(|d| !d.ip.is_empty() || d.host.contains('.'))
                    .collect();
                if !useful.is_empty()
                    && (res.body.contains("dst=")
                        || res.body.to_ascii_lowercase().contains("destination")
                        || res.body.contains("conntrack"))
                {
                    self.capabilities.destinations = Cap::Available;
                    return Destinations {
                        capability: Cap::Available,
                        source: Some(path.into()),
                        items: useful,
                        message: None,
                    };
                }
            }
        }
        self.capabilities.destinations = Cap::Unsupported;
        Destinations {
            capability: Cap::Unsupported,
            source: None,
            items: vec![],
            message: Some(
                "Firmware không lộ bảng phiên, DNS hoặc conntrack. Destinations = Unsupported."
                    .into(),
            ),
        }
    }

    pub async fn destinations(&mut self) -> Destinations {
        if self.session.is_none() {
            return Destinations {
                capability: Cap::Unknown,
                source: None,
                items: vec![],
                message: Some("Cần đăng nhập để dò nguồn destination.".into()),
            };
        }
        self.probe_destinations().await
    }
}

fn host_name_for(body: &str, mac: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let mac = mac.to_ascii_lowercase();
    let idx = lower.find(&mac)?;
    let window = &body[idx.saturating_sub(220)..(idx + 220).min(body.len())];
    let re = regex::Regex::new(r#"(?i)HostName["']?\s*[:=]\s*["']([^"']*)["']"#).ok()?;
    re.captures(window).map(|c| decode_js(&c[1]))
}

fn qos_dir(rule: &QosRule, ip: &str, direction: &str) -> bool {
    let mask = "255.255.255.255";
    if direction == "up" {
        rule.source_ip == ip && rule.source_mask == mask && rule.dest_ip.is_empty()
    } else {
        rule.dest_ip == ip && rule.dest_mask == mask && rule.source_ip.is_empty()
    }
}

fn qos_form(ip: &str, dscp: u8, direction: &str, token: &str) -> Vec<(String, String)> {
    let up = direction == "up";
    vec![
        ("x.ClassInterface".into(), "".into()),
        ("x.DomainName".into(), "".into()),
        ("x.DestIP".into(), if up { "".into() } else { ip.into() }),
        (
            "x.DestMask".into(),
            if up {
                "".into()
            } else {
                "255.255.255.255".into()
            },
        ),
        ("x.SourceIP".into(), if up { ip.into() } else { "".into() }),
        (
            "x.SourceMask".into(),
            if up {
                "255.255.255.255".into()
            } else {
                "".into()
            },
        ),
        ("x.Protocol".into(), "-1".into()),
        ("x.DestPort".into(), "-1".into()),
        ("x.DestPortRangeMax".into(), "-1".into()),
        ("x.SourcePort".into(), "-1".into()),
        ("x.SourcePortRangeMax".into(), "-1".into()),
        ("x.DSCPMark".into(), dscp.to_string()),
        ("x.VLANIDCheck".into(), "-1".into()),
        ("x.TRAFFIC".into(), "-1".into()),
        ("x.PRIMARK".into(), "-1".into()),
        ("x.TRAFFICMARK".into(), "-1".into()),
        ("x.X_HW_Token".into(), token.into()),
    ]
}
