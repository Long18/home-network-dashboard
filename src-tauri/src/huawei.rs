use crate::error::{AppError, AppResult};
use crate::lan::{LanClient, join_url, merge_cookie};
use crate::models::*;
use crate::parse::*;
use base64::Engine;
use reqwest::Method;
use tokio::time::{Duration, sleep};

const LANG_COOKIE: &str = "Cookie=body:Language:english:id=-1";

pub struct HuaweiSession {
    pub cookie: String,
    pub username: String,
}

pub struct HuaweiState {
    pub(crate) client: LanClient,
    pub url: String,
    pub session: Option<HuaweiSession>,
    pub traffic: Option<TrafficMem>,
    pub own_qos: OwnQos,
    pub capabilities: Capabilities,
    pub login_lock: Option<LoginLock>,
    expired: std::sync::atomic::AtomicBool,
    /// Wi-Fi names by number. The device list only knows the number.
    names: std::sync::Mutex<std::collections::BTreeMap<u32, String>>,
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
            own_qos: OwnQos::default(),
            capabilities: Capabilities::huawei_base(),
            login_lock: None,
            expired: std::sync::atomic::AtomicBool::new(false),
            names: Default::default(),
        })
    }

    /// Some pages answer 403 to everybody, so a doubt is settled by asking for one that does not.
    pub async fn take_expired(&self) -> bool {
        let doubt = self
            .expired
            .swap(false, std::sync::atomic::Ordering::SeqCst);
        match &self.session {
            Some(session) if doubt => !self.session_alive(&session.cookie).await,
            _ => false,
        }
    }

    fn note_names(&self, body: &str) {
        let found = wlan_names(body);
        if !found.is_empty()
            && let Ok(mut names) = self.names.lock()
        {
            *names = found;
        }
    }

    /// The modem keeps one session. When another sign-in takes it, every page answers 403. This only
    /// raises the doubt.
    fn note_answer(&self, res: &crate::lan::LanResponse) {
        if self.session.is_some() && session_lost(res.status, &res.body) {
            self.expired
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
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

    pub(crate) fn cookie(&self) -> AppResult<&str> {
        self.session
            .as_ref()
            .map(|s| s.cookie.as_str())
            .ok_or_else(|| AppError::new("UNAUTHENTICATED", "Cần đăng nhập modem."))
    }

    async fn get(&self, path: &str) -> AppResult<crate::lan::LanResponse> {
        let res = self
            .client
            .get(&join_url(&self.url, path), Some(self.cookie()?))
            .await?;
        self.note_answer(&res);
        Ok(res)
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
        self.login_lock = Some(lock.clone());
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
            if self.session_alive(&candidate).await {
                self.session = Some(HuaweiSession {
                    cookie: candidate.clone(),
                    username: username.into(),
                });
                self.login_lock = None;
                self.after_login().await?;
                self.probe_destinations().await;
                self.refresh_features().await;
                return Ok(());
            }
            sleep(Duration::from_millis(200)).await;
        }
        let home = self.client.get(&join_url(&self.url, "/"), None).await?;
        let lock = parse_login_page(&home.body);
        self.login_lock = Some(lock.clone());
        if lock.lock_left > 0 {
            return Err(AppError::locked(lock.lock_left));
        }
        let remaining = lock.lock_after.saturating_sub(lock.login_times);
        Err(AppError::new(
            "LOGIN_REJECTED",
            format!(
                "Sai tài khoản hoặc mật khẩu. Còn {remaining} lần trước khi modem khóa (khóa sau {} lần sai).",
                lock.lock_after
            ),
        ))
    }

    async fn session_alive(&self, cookie: &str) -> bool {
        // Same family can set a session and still answer frame.asp with Waiting.
        if let Ok(page) = self
            .client
            .get(
                &join_url(&self.url, "/html/ssmp/deviceinfo/deviceinfo.asp"),
                Some(cookie),
            )
            .await
            && page_is_session(&page.body, page.status)
        {
            return true;
        }
        let Ok(frame) = self
            .client
            .get(&join_url(&self.url, "/frame.asp"), Some(cookie))
            .await
        else {
            return false;
        };
        page_is_session(&frame.body, frame.status) && frame.body.len() > 200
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
        self.capabilities = Capabilities::huawei_base();
        self.login_lock = None;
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
        self.note_answer(&res);
        if res.status != 200 {
            return Err(AppError::new(
                "DEVICE_LIST_FAILED",
                "Không đọc được danh sách thiết bị.",
            ));
        }
        let mut devices = parse_devices(&res.body);
        if let Ok(names) = self.names.lock() {
            for d in &mut devices {
                if let Some(number) = d.port.strip_prefix("SSID").and_then(|n| n.parse().ok()) {
                    d.ssid = names.get(&number).cloned();
                }
            }
        }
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
        devices.sort_by(|a, b| a.mac.cmp(&b.mac).then(b.online.cmp(&a.online)));
        devices.dedup_by(|a, b| a.mac == b.mac);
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
        let dev = devices.iter().find(|d| d.mac == mac);
        // A blocked device drops off the modem's list after a while, and still has to be unblocked.
        if block && dev.is_none() {
            return Err(AppError::new("DEVICE_NOT_FOUND", "Không thấy thiết bị."));
        }
        if block && dev.is_some_and(|d| crate::lan::is_host_identity(&d.mac, &d.ip)) {
            return Err(AppError::new(
                "DEVICE_PROTECTED",
                "Thiết bị ưu tiên không bị chặn.",
            ));
        }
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
                    (
                        "x.DeviceAlias".into(),
                        dev.map(|d| d.name.clone()).unwrap_or_default(),
                    ),
                    ("x.X_HW_Token".into(), token),
                ],
            )
            .await?;
        }
        let latest = self.get("/html/bbsp/macfilter/macfilter.asp").await?.body;
        let verify = parse_mac_filter(&latest);
        let blocked = verify.entries.iter().any(|e| e.mac == mac);
        // Nothing left to block, so the filter goes back to off.
        if !block
            && verify.enabled
            && verify.entries.is_empty()
            && let Some(token) = page_token(&latest)
        {
            self.post_form(
                "/html/bbsp/macfilter/set.cgi?x=InternetGatewayDevice.X_HW_Security&RequestFile=html/bbsp/macfilter/macfilter.asp",
                vec![
                    ("x.MacFilterRight".into(), "0".into()),
                    ("x.MacFilterPolicy".into(), "0".into()),
                    ("x.X_HW_Token".into(), token),
                ],
            )
            .await?;
        }
        if blocked != block {
            return Err(AppError::new(
                "READ_AFTER_WRITE_MISMATCH",
                "Modem không phản ánh thay đổi MAC filter.",
            ));
        }
        Ok(blocked)
    }

    /// The page has a delete command for a device, and it answers, but it only drops the row from the
    /// list. Measured on HG8041X6-12: not one ping lost, still on Wi-Fi. So this does not pretend.
    pub async fn kick(&mut self, _mac: &str, _protected: &[String]) -> AppResult<()> {
        self.capabilities.kick = Cap::Unsupported;
        Err(AppError::new(
            "KICK_UNSUPPORTED",
            "Firmware không lộ thao tác ngắt tạm thời. Dùng chặn MAC nếu cần cấm thiết bị.",
        ))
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
        qos.managed_macs = self
            .own_qos
            .rules
            .iter()
            .filter(|(_, ids)| still_ours(&qos.rules, ids).next().is_some())
            .map(|(mac, _)| mac.clone())
            .collect();
        Ok(qos)
    }

    async fn switch_qos(&self, on: bool) -> AppResult<()> {
        let page = self.get("/html/bbsp/qossmart/qossmart.asp").await?;
        let token = page_token(&page.body)
            .ok_or_else(|| AppError::new("QOS_TOKEN_UNAVAILABLE", "Thiếu token QoS."))?;
        self.post_form(
            "/html/bbsp/qossmart/set.cgi?x=InternetGatewayDevice.QueueManagement&RequestFile=html/bbsp/qossmart/qossmart.asp",
            vec![
                ("x.X_HW_ClassificationEnable".into(), if on { "1" } else { "0" }.into()),
                ("x.X_HW_Token".into(), token),
            ],
        )
        .await?;
        Ok(())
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
            let ids = self.own_qos.rules.get(&mac).cloned().unwrap_or_default();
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
                if still_ours(&parse_qos(&page.body).rules, std::slice::from_ref(id))
                    .next()
                    .is_some()
                {
                    self.post_form(
                        "/html/bbsp/qossmart/del.cgi?x=InternetGatewayDevice.QueueManagement.X_HW_Classification&RequestFile=html/bbsp/qossmart/qossmart.asp",
                        vec![(id.clone(), String::new()), ("x.X_HW_Token".into(), token)],
                    )
                    .await?;
                }
            }
            let check = parse_qos(&self.get("/html/bbsp/qossmart/qossmart.asp").await?.body);
            if still_ours(&check.rules, &ids).next().is_some() {
                return Err(AppError::new(
                    "QOS_DELETE_UNVERIFIED",
                    "Không xác nhận được việc xoá rule QoS.",
                ));
            }
            self.own_qos.rules.remove(&mac);
            if check.rules.is_empty() && check.enabled && self.own_qos.turned_on {
                self.switch_qos(false).await?;
            }
            if check.rules.is_empty() {
                self.own_qos = OwnQos::default();
            }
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
        let ours: Vec<String> = self.own_qos.rules.values().flatten().cloned().collect();
        if !qos.enabled && still_ours(&qos.rules, &ours).count() < qos.rules.len() {
            return Err(AppError::new(
                "QOS_DISABLED_WITH_EXISTING_RULES",
                "QoS đang tắt nhưng đã có rule khác. Không tự kích hoạt các rule ngoài dashboard.",
            ));
        }
        let mut before: Vec<String> = qos.rules.iter().map(|r| r.domain.clone()).collect();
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
                qos_form(&dev.ip, dscp, direction, &token, &page.body),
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
            // At once, so a later failure still leaves a rule that can be taken back.
            self.own_qos
                .rules
                .entry(mac.clone())
                .or_default()
                .push(added.domain.clone());
            before.push(added.domain.clone());
        }
        if !qos.enabled {
            self.switch_qos(true).await?;
            self.own_qos.turned_on = true;
            qos = parse_qos(&self.get("/html/bbsp/qossmart/qossmart.asp").await?.body);
            if !qos.enabled {
                return Err(AppError::new(
                    "QOS_ENABLE_UNVERIFIED",
                    "Không xác nhận được việc bật QoS.",
                ));
            }
        }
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
        let prev = self
            .traffic
            .as_ref()
            .map(|t| (t.kind.clone(), t.at_ms, t.sent, t.received));
        let sample = wan_sample(kind, sent, received, now, prev.as_ref());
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
                && let Some(kind) = destination_source(&res.body)
            {
                let items = parse_destination_source(&res.body);
                self.capabilities.destinations = Cap::Available;
                return Destinations {
                    capability: Cap::Available,
                    source: Some(format!("{path} ({kind})")),
                    items,
                    message: None,
                };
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

    async fn page_ok(&self, path: &str) -> Option<String> {
        let read = |res: crate::lan::LanResponse| {
            (res.status == 200 && !res.body.contains("txt_Password") && res.body.len() > 80)
                .then_some(res.body)
        };
        if let Ok(res) = self.get(path).await
            && let Some(body) = read(res)
        {
            return Some(body);
        }
        let _ = self.get("/frame.asp").await;
        self.get(path).await.ok().and_then(read)
    }

    pub async fn refresh_features(&mut self) {
        if let Some(body) = self.page_ok("/html/amp/wlaninfo/wlaninfo.asp").await {
            self.note_names(&body);
            self.capabilities.wireless = if parse_wlan(&body).is_empty() {
                Cap::Unsupported
            } else {
                Cap::Available
            };
        }
        self.capabilities.dhcp = if self
            .page_ok("/html/bbsp/dhcpinfo/dhcpinfo.asp")
            .await
            .is_some()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.parental = if self
            .page_ok("/html/bbsp/parentalctrl/parentalctrlstatus.asp")
            .await
            .as_deref()
            .and_then(parse_parental_enabled)
            .is_some()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.firewall = if self
            .page_ok("/html/bbsp/firewalllevel/firewalllevelviettela2.asp")
            .await
            .as_deref()
            .and_then(parse_firewall_level)
            .is_some()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        // shortcut: Viettel portmapping.asp is a short shell until a rule constructor is parsed
        self.capabilities.port_forward = if self.page_ok("/html/bbsp/upnp/upnp.asp").await.is_some()
            || self
                .page_ok("/html/bbsp/portmapping/portmapping.asp")
                .await
                .is_some()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.system_log = if self
            .page_ok("/html/ssmp/userlog/logview.asp")
            .await
            .is_some()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.guest = if self
            .page_ok("/html/amp/wlanbasic/WlanGuestWifiConfig.asp")
            .await
            .is_some()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
        self.capabilities.mesh = if self
            .page_ok("/html/amp/wlaninfo/easymeshTopo.asp")
            .await
            .is_some()
        {
            Cap::Available
        } else {
            Cap::Unsupported
        };
    }

    pub async fn system(&self) -> AppResult<SystemStatus> {
        let body = self
            .page_ok("/html/ssmp/deviceinfo/deviceinfo.asp")
            .await
            .ok_or_else(|| AppError::new("SYSTEM_UNAVAILABLE", "Could not read modem status."))?;
        let mut status = parse_system(&body);
        if status.cpu_percent.is_none() && status.uptime_secs.is_none() {
            let _ = self.get("/frame.asp").await;
            if let Some(body) = self.page_ok("/html/ssmp/deviceinfo/deviceinfo.asp").await {
                status = parse_system(&body);
            }
        }
        Ok(status)
    }

    pub async fn ssid_traffic(&self) -> AppResult<Vec<crate::models::SsidTraffic>> {
        let body = self
            .page_ok("/html/amp/wlaninfo/wlaninfo.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Không đọc được wlaninfo.asp."))?;
        self.note_names(&body);
        let rows = parse_ssid_traffic(&body);
        if rows.is_empty() {
            return Err(AppError::new(
                "UNSUPPORTED",
                "wlaninfo.asp không có bộ đếm stPacketInfo.",
            ));
        }
        Ok(rows)
    }

    pub async fn wireless(&self) -> AppResult<Vec<WirelessRadio>> {
        let mut radios = self
            .page_ok("/html/amp/wlaninfo/wlaninfo.asp")
            .await
            .map(|body| {
                self.note_names(&body);
                parse_wlan(&body)
            })
            .unwrap_or_default();
        if radios.is_empty() {
            for path in [
                "/html/amp/wlanbasic/WlanBasic.asp?2G",
                "/html/amp/wlanbasic/WlanBasic.asp?5G",
            ] {
                if let Some(body) = self.page_ok(path).await {
                    radios.extend(parse_wlan(&body));
                }
            }
        }
        // One name on two bands is two networks with their own channel.
        radios.sort_by(|a, b| (&a.ssid, a.channel).cmp(&(&b.ssid, b.channel)));
        radios.dedup_by(|a, b| a.id == b.id);
        if radios.is_empty() {
            return Err(AppError::new("UNSUPPORTED", "Wireless is not available."));
        }
        Ok(radios)
    }

    pub async fn static_dhcp(&self) -> AppResult<Vec<DhcpLease>> {
        let body = self
            .page_ok("/html/bbsp/dhcpstatic/dhcpstatic.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Static DHCP is not available."))?;
        Ok(parse_static_dhcp(&body))
    }

    pub async fn wan(&self) -> AppResult<WanStatus> {
        let cfg = self.page_ok("/html/bbsp/wan/wan.asp").await;
        let info = self.page_ok("/html/bbsp/waninfo/waninfo.asp").await;
        if cfg.is_none() && info.is_none() {
            return Err(AppError::new("UNSUPPORTED", "WAN status is not available."));
        }
        let cache = self
            .page_ok("/html/bbsp/common/wan_list_cache_wan.asp")
            .await;
        let internet = cache.as_deref().and_then(parse_internet_wan);
        let ip = internet
            .as_ref()
            .map(|w| w.0.clone())
            .or_else(|| cfg.as_deref().and_then(parse_wan_ip))
            .or_else(|| info.as_deref().and_then(parse_wan_ip));
        let gateway = internet.as_ref().and_then(|w| w.1.clone());
        let dns = internet
            .as_ref()
            .and_then(|w| w.2.clone())
            .or_else(|| cfg.as_deref().and_then(parse_wan_dns));
        let ddns = self
            .page_ok("/html/bbsp/ddns/ddns.asp")
            .await
            .as_deref()
            .and_then(parse_ddns)
            .map(|(on, provider)| format!("{} · {provider}", if on { "on" } else { "off" }));
        let ntp = self
            .page_ok("/html/ssmp/sntp/sntp.asp")
            .await
            .as_deref()
            .and_then(parse_ntp);
        let connected = wan_link_up(ip.as_deref());
        let detail_src = cache.as_deref().or(cfg.as_deref()).unwrap_or("");
        let (mode, vlan, mtu, uptime_secs) = parse_wan_detail(detail_src);
        let ipv6 = info.as_deref().and_then(parse_ipv6);
        Ok(WanStatus {
            connected,
            ip,
            gateway,
            dns,
            ddns,
            ntp,
            mode,
            vlan,
            mtu,
            uptime_secs,
            ipv6,
            ipv6_dns: info.as_deref().and_then(parse_ipv6_dns),
        })
    }

    pub async fn mesh(&self) -> AppResult<MeshStatus> {
        let body = self
            .page_ok("/html/amp/wlaninfo/easymeshTopo.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "EasyMesh page is not available."))?;
        let (enabled, ap_count) = parse_mesh(&body);
        Ok(MeshStatus {
            enabled,
            ap_count,
            note: if enabled {
                "EasyMesh đang bật trên modem.".into()
            } else {
                "Modem có trang EasyMesh nhưng mesh đang tắt.".into()
            },
        })
    }

    pub async fn alg(&self) -> AppResult<Vec<AlgToggle>> {
        let body = self
            .page_ok("/html/bbsp/alg/alg.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "ALG page is not available."))?;
        let rows = parse_alg(&body);
        if rows.is_empty() {
            return Err(AppError::new(
                "UNSUPPORTED",
                "ALG values were not on the page.",
            ));
        }
        Ok(rows)
    }

    pub async fn system_log(&self) -> AppResult<Vec<String>> {
        let body = self
            .page_ok("/html/ssmp/userlog/logview.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "System log is not available."))?;
        let lines = parse_log_lines(&body);
        if lines.is_empty() {
            return Err(AppError::new(
                "UNSUPPORTED",
                "The modem log page did not include log lines.",
            ));
        }
        Ok(lines)
    }

    pub async fn dmz(&self) -> AppResult<Option<String>> {
        let body = self
            .page_ok("/html/bbsp/dmz/dmz.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "DMZ is not available."))?;
        Ok(parse_dmz_host(&body))
    }

    pub async fn optic(&self) -> AppResult<OpticStatus> {
        let body = self
            .page_ok("/html/amp/opticinfo/opticinfo.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Optical status is not available."))?;
        let optic = parse_optic(&body)
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Optical values were not on the page."))?;
        Ok(OpticStatus {
            link: optic.link,
            tx_power: optic.tx,
            rx_power: optic.rx,
            temperature: optic.temperature,
            voltage: optic.voltage,
            bias: optic.bias,
        })
    }

    pub async fn stations(&self) -> AppResult<Vec<WlanStation>> {
        let body = self
            .page_ok("/html/amp/wlaninfo/getassociateddeviceinfo.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Wi-Fi station table is not available."))?;
        Ok(parse_wlan_stations(&body))
    }

    pub async fn eth_ports(&self) -> AppResult<Vec<EthPort>> {
        let body = self
            .page_ok("/html/amp/ethinfo/ethinfo.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Ethernet port table is not available."))?;
        let ports = parse_eth_ports(&body);
        if ports.is_empty() {
            return Err(AppError::new(
                "UNSUPPORTED",
                "Ethernet port values were not on the page.",
            ));
        }
        Ok(ports)
    }

    pub async fn guest(&self) -> AppResult<GuestStatus> {
        let body = self
            .page_ok("/html/amp/wlanbasic/WlanGuestWifiConfig.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Guest Wi-Fi is not available."))?;
        let (ssid, enabled) = parse_guest_ssid(&body)
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Guest SSID was not on the page."))?;
        Ok(GuestStatus { ssid, enabled })
    }

    pub async fn dhcp(&self) -> AppResult<Vec<DhcpLease>> {
        Ok(self
            .devices()
            .await?
            .into_iter()
            .map(|d| DhcpLease {
                mac: d.mac,
                ip: d.ip,
                hostname: if d.hostname.is_empty() {
                    d.name
                } else {
                    d.hostname
                },
                expires: None,
            })
            .collect())
    }

    pub async fn dhcp_pools(&self) -> AppResult<Vec<DhcpLease>> {
        let body = self
            .page_ok("/html/bbsp/dhcpinfo/dhcpinfo.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "DHCP pools are not available."))?;
        Ok(parse_dhcp_pools(&body))
    }

    pub async fn firewall(&self) -> AppResult<Vec<FirewallRule>> {
        let body = self
            .page_ok("/html/bbsp/firewalllevel/firewalllevelviettela2.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Firewall is not available."))?;
        parse_firewall_level(&body)
            .map(|rule| vec![rule])
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Firewall level was not on the page."))
    }

    pub async fn port_forwards(&self) -> AppResult<Vec<PortForward>> {
        if let Some(body) = self.page_ok("/html/bbsp/upnp/upnp.asp").await {
            let maps = parse_upnp_maps(&body);
            if !maps.is_empty() {
                return Ok(maps);
            }
        }
        if let Some(body) = self.page_ok("/html/bbsp/dmz/dmz.asp").await {
            let maps = parse_port_maps(&body);
            if !maps.is_empty() {
                return Ok(maps);
            }
        }
        let body = self
            .page_ok("/html/bbsp/portmapping/portmapping.asp")
            .await
            .or(self.page_ok("/html/bbsp/upnp/upnp.asp").await)
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Port forward is not available."))?;
        let mut maps = parse_port_maps(&body);
        maps.extend(parse_upnp_maps(&body));
        Ok(maps)
    }

    pub async fn parental(&self) -> AppResult<ParentalState> {
        let body = self
            .page_ok("/html/bbsp/parentalctrl/parentalctrlstatus.asp")
            .await
            .ok_or_else(|| AppError::new("UNSUPPORTED", "Parental control is not available."))?;
        let enabled = parse_parental_enabled(&body).ok_or_else(|| {
            AppError::new("UNSUPPORTED", "Parental control state was not on the page.")
        })?;
        Ok(ParentalState { enabled })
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
    let window = crate::parse::char_window(body, idx.saturating_sub(220), idx + 220);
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

/// An id can be given to somebody else's rule later, so it also has to look like one of ours.
fn still_ours<'a>(rules: &'a [QosRule], ids: &'a [String]) -> impl Iterator<Item = &'a QosRule> {
    rules.iter().filter(|r| {
        let one_device = [&r.source_mask, &r.dest_mask]
            .iter()
            .any(|m| *m == "255.255.255.255");
        ids.contains(&r.domain) && one_device && matches!(r.dscp.as_str(), "34" | "46")
    })
}

/// Follows the page's own submit code. A field it would not send makes the modem end the session.
fn qos_form(ip: &str, dscp: u8, direction: &str, token: &str, page: &str) -> Vec<(String, String)> {
    let up = direction == "up";
    let flag = |name: &str| {
        regex::Regex::new(&format!(r"var {name}\s*=\s*'?1'?\s*;")).is_ok_and(|re| re.is_match(page))
    };
    let mut form: Vec<(String, String)> = vec![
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
    ];
    let marks: &[&str] = if flag("DisplayControl") {
        &["x.TRAFFIC", "x.PRIMARK", "x.TRAFFICMARK"]
    } else if flag("QosSmartPriFlag") {
        &["x.PRIMARK"]
    } else {
        &[]
    };
    form.extend(marks.iter().map(|m| (m.to_string(), "-1".to_string())));
    form.push(("x.X_HW_Token".into(), token.into()));
    form
}

fn session_lost(status: u16, body: &str) -> bool {
    status == 403 || body.contains("txt_Password") || body.contains("login.cgi")
}

fn page_is_session(body: &str, status: u16) -> bool {
    let lower = body.to_ascii_lowercase();
    status == 200
        && body.len() > 80
        && !lower.contains("<title>waiting...</title>")
        && !body.contains("txt_Password")
        && !body.contains("txt_Username")
        && !body.contains("login.cgi")
}

#[cfg(test)]
mod tests {
    use super::page_is_session;

    #[test]
    fn sends_only_the_qos_fields_this_firmware_knows() {
        let names = |page: &str| -> Vec<String> {
            super::qos_form("192.0.2.9", 46, "up", "t", page)
                .into_iter()
                .map(|(k, _)| k)
                .collect()
        };
        let plain = names("var DisplayControl = 0; var QosSmartPriFlag ='0';");
        assert!(
            !plain
                .iter()
                .any(|k| k.contains("TRAFFIC") || k.contains("PRIMARK"))
        );
        assert_eq!(plain.last().unwrap(), "x.X_HW_Token");
        assert!(names("var DisplayControl = 1;").contains(&"x.TRAFFICMARK".to_string()));
        assert!(names("var QosSmartPriFlag ='1';").contains(&"x.PRIMARK".to_string()));
    }

    #[test]
    fn a_403_raises_the_doubt_that_the_session_is_gone() {
        assert!(super::session_lost(403, "<title>Waiting...</title>"));
        assert!(super::session_lost(200, "<input id='txt_Password'>"));
        assert!(!super::session_lost(200, "new USERDevice()"));
        assert!(!super::session_lost(404, ""));
    }

    #[test]
    fn a_qos_rule_is_ours_only_while_it_still_looks_like_it() {
        let rule = |domain: &str, mask: &str| crate::models::QosRule {
            domain: domain.into(),
            name: String::new(),
            dest_ip: String::new(),
            dest_mask: String::new(),
            source_ip: "192.0.2.9".into(),
            source_mask: mask.into(),
            dscp: "46".into(),
        };
        let rules = [
            rule("Q.1", "255.255.255.255"),
            rule("Q.2", "255.255.255.0"),
            rule("Q.3", "255.255.255.255"),
        ];
        let ids = ["Q.1".to_string(), "Q.2".to_string()];
        let found: Vec<_> = super::still_ours(&rules, &ids)
            .map(|r| r.domain.as_str())
            .collect();
        assert_eq!(found, ["Q.1"]);
    }

    #[test]
    fn session_page_rejects_login_wall() {
        assert!(!page_is_session(
            "<title>Waiting...</title>txt_Password login.cgi",
            200
        ));
        assert!(page_is_session(&"x".repeat(120), 200));
    }
}
