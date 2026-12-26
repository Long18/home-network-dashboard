use crate::error::{AppError, AppResult};
use crate::lan::{LanClient, join_url};
use crate::multi::{Client, Node, Port, Reading, Wifi};
use crate::parse::{norm_mac, valid_mac};
use regex::Regex;
use reqwest::Method;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

type Row = HashMap<String, String>;

struct Session {
    client: LanClient,
    base: String,
    cookies: BTreeMap<String, String>,
}

impl Session {
    async fn req(&mut self, path: &str, form: Option<&[(String, String)]>) -> AppResult<String> {
        let cookie = self
            .cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        let referer = join_url(&self.base, "/");
        let res = self
            .client
            .request(
                &join_url(&self.base, path),
                if form.is_some() {
                    Method::POST
                } else {
                    Method::GET
                },
                form,
                (!cookie.is_empty()).then_some(cookie.as_str()),
                Some(&referer),
                None,
            )
            .await?;
        if let Some(values) = res.headers.get("set-cookie") {
            for value in values {
                if let Some((k, v)) = value.split(';').next().unwrap_or("").split_once('=') {
                    self.cookies.insert(k.trim().into(), v.trim().into());
                }
            }
        }
        if !(200..400).contains(&res.status) {
            return Err(AppError::new(
                "ZTE_HTTP",
                format!("ZTE trả về HTTP {}.", res.status),
            ));
        }
        Ok(res.body)
    }

    async fn view(&mut self, name: &str) -> AppResult<String> {
        self.req(
            &format!("/?_type=menuView&_tag={name}&Menu3Location=0"),
            None,
        )
        .await
    }

    async fn data(&mut self, tag: &str) -> AppResult<String> {
        let body = self
            .req(&format!("/?_type=menuData&_tag={tag}"), None)
            .await?;
        if body.contains("<IF_ERRORSTR>SessionTimeout</IF_ERRORSTR>") {
            return Err(AppError::new(
                "ZTE_SESSION",
                "ZTE không trả dữ liệu hoặc phiên đã hết hạn.",
            ));
        }
        Ok(body)
    }

    async fn login(&mut self, username: &str, password: &str) -> AppResult<()> {
        self.req("/", None).await?;
        let initial = json(&self.req("/?_type=loginData&_tag=login_entry", None).await?)?;
        let lock = text(&initial, "lockingTime").parse::<u32>().unwrap_or(0);
        if lock > 0 {
            return Err(AppError::locked(lock));
        }
        let token = self.req("/?_type=loginData&_tag=login_token", None).await?;
        static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
        let token = unescape(&TAG.replace_all(&token, "")).trim().to_string();
        if token.is_empty() {
            return Err(AppError::new(
                "LOGIN_TOKEN_UNAVAILABLE",
                "Không lấy được token đăng nhập ZTE.",
            ));
        }
        let hash = Sha256::digest(format!("{password}{token}").as_bytes());
        let form = vec![
            ("Password".into(), format!("{hash:x}")),
            ("Username".into(), username.into()),
            ("_sessionTOKEN".into(), text(&initial, "sess_token")),
            ("action".into(), "login".into()),
        ];
        let result = json(
            &self
                .req("/?_type=loginData&_tag=login_entry", Some(&form))
                .await?,
        )?;
        if result.get("login_need_refresh").and_then(Value::as_bool) != Some(true) {
            return Err(AppError::new(
                "LOGIN_REJECTED",
                "ZTE từ chối đăng nhập. Kiểm tra tài khoản hoặc phiên quản trị đang mở.",
            ));
        }
        Ok(())
    }

    async fn logout(&mut self) -> bool {
        static TOKEN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"_sessionTmpToken\s*=\s*['"]([^'"]+)"#).unwrap());
        let Ok(home) = self.req("/", None).await else {
            return false;
        };
        if home.contains("Another user is configuring") {
            return false;
        }
        let Some(token) = TOKEN
            .captures_iter(&home)
            .last()
            .map(|c| decode_token(&c[1]))
        else {
            return false;
        };
        let form = vec![
            ("IF_LogOff".into(), "1".into()),
            ("_sessionTOKEN".into(), token),
        ];
        match self
            .req("/?_type=loginData&_tag=logout_entry", Some(&form))
            .await
        {
            Ok(body) => json(&body)
                .ok()
                .and_then(|v| v.get("need_refresh").and_then(Value::as_bool))
                .unwrap_or(false),
            Err(_) => false,
        }
    }

    async fn collect(&mut self, id: &str) -> AppResult<Reading> {
        let home = self.req("/", None).await?;
        if home.contains("Another user is configuring") {
            return Err(AppError::new(
                "ZTE_BUSY",
                "ZTE đang có người khác cấu hình. App không đóng phiên đó.",
            ));
        }
        self.view("mmTopology").await?;
        let topo = self.data("topo_lua.lua").await;
        let mut reading = match topo.as_ref().ok().and_then(|b| parse_topology(id, b).ok()) {
            Some(r) => r,
            None => {
                if let Err(e) = &topo
                    && e.code == "ROUTER_UNREACHABLE"
                {
                    return Err(e.clone());
                }
                Reading {
                    nodes: vec![Node {
                        id: id.into(),
                        ip: crate::multi::host(&self.base),
                        kind: "zte".into(),
                        role: "agent".into(),
                        status: "online".into(),
                        ..Node::default()
                    }],
                    ..Reading::default()
                }
            }
        };

        self.view("localNetStatus").await?;
        let lan = self.data("eth_lanstatus_lua.lua").await;
        match lan {
            Ok(body) if body.contains("<ajax_response_xml_root>") => {
                for row in rows(&body) {
                    if row.contains_key("LinkSpeed") {
                        let name = get(&row, "AliasName");
                        reading.nodes[0].ports.push(port(&row, &name, false));
                        if reading.nodes[0].mac.is_empty() {
                            reading.nodes[0].mac = norm_mac(&get(&row, "MACAddress"));
                        }
                    }
                }
            }
            _ => reading.nodes[0].warnings.push("LAN".into()),
        }
        match self.data("wlan_status_lua.lua").await {
            Ok(body) if body.contains("<ajax_response_xml_root>") => {
                reading.nodes[0].wireless = wireless(&body);
            }
            _ => reading.nodes[0].warnings.push("Wi-Fi".into()),
        }
        let mut local_ok = false;
        for (tag, wired) in [
            ("accessdev_landevs_lua.lua", true),
            ("accessdev_ssiddev_lua.lua", false),
        ] {
            match self.data(tag).await {
                Ok(body) if body.contains("<ajax_response_xml_root>") => {
                    local_ok = true;
                    for row in rows(&body) {
                        let mac = norm_mac(&get(&row, "MACAddress"));
                        if !valid_mac(&mac) {
                            continue;
                        }
                        let alias = get(&row, "AliasName");
                        let ssid = reading.nodes[0]
                            .wireless
                            .iter()
                            .find(|w| w.id == alias)
                            .map(|w| w.ssid.clone())
                            .unwrap_or_default();
                        if let Some(c) = reading.clients.iter_mut().find(|c| c.mac == mac) {
                            if c.name.is_empty() {
                                c.name = get(&row, "HostName");
                            }
                            c.ssid = ssid;
                        } else {
                            let ip = get(&row, "IPAddress");
                            reading.clients.push(Client {
                                mac,
                                name: get(&row, "HostName"),
                                ips: if ip.is_empty() {
                                    vec![]
                                } else {
                                    vec![ip.clone()]
                                },
                                ip,
                                parent: id.into(),
                                connection: if wired { alias } else { "Wi-Fi".into() },
                                ssid,
                                online: true,
                                ..Client::default()
                            });
                        }
                    }
                }
                Err(e) if e.code == "ROUTER_UNREACHABLE" => return Err(e),
                _ => reading.nodes[0].warnings.push("devices".into()),
            }
        }
        if topo
            .as_ref()
            .ok()
            .and_then(|b| parse_topology(id, b).ok())
            .is_none()
        {
            if !local_ok {
                return Err(AppError::new(
                    "ZTE_DATA",
                    "Không đọc được topology hoặc danh sách thiết bị ZTE.",
                ));
            }
            reading.nodes[0].warnings.push("Mesh".into());
        }

        if self.view("statusMgr").await.is_ok() {
            match self.data("SystemInfo_lua.lua").await {
                Ok(body) if body.contains("<ajax_response_xml_root>") => {
                    for row in rows(&body) {
                        let n = &mut reading.nodes[0];
                        if let Some(v) = row.get("CPUUsage") {
                            n.cpu = v.clone();
                        }
                        if let Some(v) = row.get("MemoryUsage") {
                            n.memory = v.trim_end_matches('%').parse().ok();
                        }
                        if let Some(v) = row.get("UpTime") {
                            n.uptime = v.parse().ok();
                        }
                    }
                }
                _ => reading.nodes[0].warnings.push("CPU/RAM".into()),
            }
            if let Ok(body) = self.data("devmgr_statusmgr_lua.lua").await {
                for row in rows(&body) {
                    if let Some(v) = row.get("ModelName") {
                        reading.nodes[0].model = v.clone();
                    }
                    if let Some(v) = row.get("SoftwareVer") {
                        reading.nodes[0].firmware = v.clone();
                    }
                }
            }
        } else {
            reading.nodes[0].warnings.push("CPU/RAM".into());
        }

        if home.contains("\"id\":\"ethWanStatus\"") {
            match self.view("ethWanStatus").await {
                Ok(_) => match self.data("eth_interface_status_lua.lua").await {
                    Ok(body) if body.contains("<ajax_response_xml_root>") => {
                        for row in rows(&body) {
                            if row.contains_key("LinkSpeed") {
                                reading.nodes[0].ports.insert(0, port(&row, "WAN", true));
                            }
                        }
                    }
                    _ => reading.nodes[0].warnings.push("WAN".into()),
                },
                Err(_) => reading.nodes[0].warnings.push("WAN".into()),
            }
        }
        Ok(reading)
    }
}

pub async fn read(id: &str, base: &str, username: &str, password: &str) -> AppResult<Reading> {
    let mut s = Session {
        client: LanClient::new()?,
        base: base.into(),
        cookies: BTreeMap::new(),
    };
    s.login(username, password).await?;
    let result = s.collect(id).await;
    let logged_out = s.logout().await;
    let mut reading = result?;
    if !logged_out {
        reading.nodes[0].warnings.push("logout".into());
    }
    Ok(reading)
}

fn json(body: &str) -> AppResult<Value> {
    serde_json::from_str(body.trim_start_matches('\u{feff}').trim())
        .map_err(|_| AppError::new("ZTE_DATA", "ZTE trả về dữ liệu không đúng định dạng."))
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn get(row: &Row, key: &str) -> String {
    row.get(key).cloned().unwrap_or_default()
}

fn unescape(s: &str) -> String {
    static R: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"&(?:amp|lt|gt|quot|apos|#[0-9]+|#x[0-9a-fA-F]+);").unwrap());
    R.replace_all(s, |c: &regex::Captures| {
        let e = &c[0];
        match e {
            "&amp;" => "&".into(),
            "&lt;" => "<".into(),
            "&gt;" => ">".into(),
            "&quot;" => "\"".into(),
            "&apos;" => "'".into(),
            _ => {
                let n = if let Some(h) = e.strip_prefix("&#x") {
                    u32::from_str_radix(h.trim_end_matches(';'), 16).ok()
                } else {
                    e[2..e.len() - 1].parse().ok()
                };
                n.and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| e.to_string())
            }
        }
    })
    .into_owned()
}

fn decode_token(s: &str) -> String {
    static R: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\x([0-9a-fA-F]{2})").unwrap());
    R.replace_all(s, |c: &regex::Captures| {
        char::from(u8::from_str_radix(&c[1], 16).unwrap_or(0)).to_string()
    })
    .into_owned()
}

fn rows(body: &str) -> Vec<Row> {
    static I: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<Instance>(.*?)</Instance>").unwrap());
    static P: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<ParaName>(.*?)</ParaName>\s*<ParaValue>(.*?)</ParaValue>").unwrap()
    });
    I.captures_iter(body)
        .map(|c| {
            P.captures_iter(&c[1])
                .map(|p| (p[1].to_string(), unescape(&p[2])))
                .collect()
        })
        .collect()
}

fn signal(s: &str) -> Option<i32> {
    s.parse::<i32>().ok().filter(|v| *v < 0)
}

fn connection(s: &str) -> String {
    match s {
        "0" | "ETH" | "LAN" => "LAN".into(),
        "1" | "2G" => "2.4 GHz".into(),
        "2" | "5G" => "5 GHz".into(),
        "Connecting" => String::new(),
        other => other.into(),
    }
}

fn port(row: &Row, name: &str, wan: bool) -> Port {
    let up = get(row, "Status").eq_ignore_ascii_case("up");
    let rx = get(row, "BytesReceived").parse().ok();
    let tx = get(row, "BytesSent").parse().ok();
    let (down, upload) = if wan { (rx, tx) } else { (tx, rx) };
    Port {
        name: name.into(),
        up,
        speed: if up {
            get(row, "LinkSpeed")
                .parse::<u32>()
                .ok()
                .map(|v| format!("{v} Mbps"))
                .unwrap_or_default()
        } else {
            String::new()
        },
        down_bytes: down,
        up_bytes: upload,
        errors: None,
        ..Port::default()
    }
}

fn wireless(body: &str) -> Vec<Wifi> {
    let all = rows(body);
    all.iter()
        .filter(|r| r.contains_key("ESSID"))
        .map(|r| {
            let driver = all
                .iter()
                .find(|d| d.contains_key("ChannelInUsed") && d.get("_InstID") == r.get("_InstID"));
            let band = all
                .iter()
                .find(|d| d.contains_key("Band") && d.get("_InstID") == r.get("WLANViewName"))
                .map(|d| get(d, "Band"))
                .unwrap_or_default();
            Wifi {
                id: get(r, "Alias"),
                ssid: get(r, "ESSID"),
                enabled: get(r, "Enable") == "1",
                channel: driver.and_then(|d| get(d, "ChannelInUsed").parse().ok()),
                band,
            }
        })
        .collect()
}

fn mesh_node(id: &str, parent: &str, v: &Value, role: &str) -> Node {
    let conn = connection(&text(v, "AccessType"));
    Node {
        id: id.into(),
        parent: parent.into(),
        name: text(v, "DeviceName"),
        kind: "zte".into(),
        role: role.into(),
        ip: text(v, "IpAddr"),
        mac: norm_mac(&text(v, "MacAddr")),
        model: text(v, "DeviceName").replace(':', " "),
        firmware: text(v, "SoftwareVer"),
        status: "online".into(),
        rssi: signal(&text(v, "BhStaRssi")),
        link_speed: text(v, "LinkSpeed")
            .parse::<f64>()
            .ok()
            .filter(|n| *n > 0.0)
            .map(|n| format!("{n} Mbps"))
            .unwrap_or_default(),
        connection: conn,
        ..Node::default()
    }
}

fn add_slaves(
    id: &str,
    v: &Value,
    parent: &str,
    reading: &mut Reading,
    parents: &mut HashMap<String, String>,
) {
    let mac = norm_mac(&text(v, "MacAddr"));
    if !valid_mac(&mac) {
        return;
    }
    let node_id = format!("{id}/{mac}");
    if reading.nodes.iter().any(|n| n.id == node_id) {
        return;
    }
    reading.nodes.push(mesh_node(&node_id, parent, v, "agent"));
    parents.insert(text(v, "instID"), node_id.clone());
    if let Some(child) = v.get("slave3").filter(|c| c.is_object()) {
        add_slaves(id, child, &node_id, reading, parents);
    }
}

pub fn parse_topology(id: &str, body: &str) -> AppResult<Reading> {
    let v = json(body)?;
    let master = v
        .get("master")
        .filter(|m| m.is_object())
        .ok_or_else(|| AppError::new("ZTE_DATA", "ZTE không trả topology."))?;
    let mut root = mesh_node(id, "", master, "controller");
    root.connection.clear();
    root.rssi = None;
    root.link_speed.clear();
    let mut reading = Reading {
        nodes: vec![root],
        ..Reading::default()
    };
    let mut parents = HashMap::from([(text(master, "instID"), id.to_string())]);
    if let Some(slaves) = v.get("slave").and_then(Value::as_array) {
        for slave in slaves {
            add_slaves(id, slave, id, &mut reading, &mut parents);
        }
    }
    if let Some(ad) = v.get("ad").and_then(Value::as_object) {
        let count = ad
            .get("MGET_INST_NUM")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(1024);
        for i in 1..=count {
            let Some(d) = ad.get(&i.to_string()) else {
                continue;
            };
            let mac = norm_mac(&text(d, "MacAddr"));
            if !valid_mac(&mac) {
                continue;
            }
            let parent = parents
                .get(&text(d, "parent"))
                .cloned()
                .unwrap_or_else(|| id.into());
            let ip = text(d, "IpAddr");
            let conn = connection(&text(d, "AccessType"));
            reading.clients.push(Client {
                mac,
                name: text(d, "HostName"),
                ips: if ip.is_empty() {
                    vec![]
                } else {
                    vec![ip.clone()]
                },
                ip,
                parent,
                rssi: signal(&text(d, "Rssi")),
                connection: conn,
                online: true,
                // ZTE labels TxRateMbps as downstream and RxRateMbps as upstream.
                download_mbps: text(d, "TxRateMbps").parse().ok(),
                upload_mbps: text(d, "RxRateMbps").parse().ok(),
                connected_secs: text(d, "AssocTime").parse().ok(),
                mode: text(d, "WirelessMode"),
                ..Client::default()
            });
        }
    }
    Ok(reading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mesh_clients_and_wireless() {
        let body = r#"{"master":{"instID":"MESH.CONTROLLER","MacAddr":"02:00:00:00:01:01","IpAddr":"192.168.2.253"},
        "slave":[{"instID":"MESH.AGENT1","MacAddr":"02:00:00:00:01:02","AccessType":"5G","LinkSpeed":"867","BhStaRssi":"-67"}],
        "ad":{"1":{"MacAddr":"02:00:00:00:01:11","parent":"MESH.AGENT1","AccessType":"2","Rssi":"-74","TxRateMbps":"3","RxRateMbps":"1"},
        "2":{"MacAddr":"02:00:00:00:01:12","parent":"MESH.CONTROLLER","AccessType":"0","Rssi":"0"},"MGET_INST_NUM":2}}"#;
        let r = parse_topology("z", body).unwrap();
        assert_eq!(r.nodes.len(), 2);
        assert_eq!(r.nodes[1].parent, "z");
        assert_eq!(r.nodes[1].connection, "5 GHz");
        assert_eq!(r.clients[0].parent, r.nodes[1].id);
        assert_eq!(r.clients[0].download_mbps, Some(3.0));
        assert_eq!(r.clients[1].rssi, None);
        assert!(parse_topology("z", "<xml/>").is_err());

        let xml = "<ajax_response_xml_root><OBJ_WLANAP_ID><Instance><ParaName>_InstID</ParaName><ParaValue>AP1</ParaValue><ParaName>ESSID</ParaName><ParaValue>A&amp;B</ParaValue><ParaName>Enable</ParaName><ParaValue>1</ParaValue><ParaName>WLANViewName</ParaName><ParaValue>RD1</ParaValue></Instance></OBJ_WLANAP_ID><OBJ_WLANCONFIGDRV_ID><Instance><ParaName>_InstID</ParaName><ParaValue>AP1</ParaValue><ParaName>ChannelInUsed</ParaName><ParaValue>6</ParaValue></Instance></OBJ_WLANCONFIGDRV_ID><OBJ_WLANSETTING_ID><Instance><ParaName>_InstID</ParaName><ParaValue>RD1</ParaValue><ParaName>Band</ParaName><ParaValue>2.4GHz</ParaValue></Instance></OBJ_WLANSETTING_ID></ajax_response_xml_root>";
        let w = wireless(xml);
        assert_eq!(w[0].ssid, "A&B");
        assert_eq!(w[0].channel, Some(6));
        assert_eq!(w[0].band, "2.4GHz");
        assert_eq!(decode_token(r"\x31\x32"), "12");
    }
}
