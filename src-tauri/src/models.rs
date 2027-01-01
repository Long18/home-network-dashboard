use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cap {
    Available,
    Unsupported,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub devices: Cap,
    pub mac_filter: Cap,
    pub kick: Cap,
    pub qos_dscp: Cap,
    pub qos_sqm: Cap,
    pub wan_traffic: Cap,
    pub destinations: Cap,
    pub wireless: Cap,
    pub guest: Cap,
    pub parental: Cap,
    pub port_forward: Cap,
    pub firewall: Cap,
    pub dhcp: Cap,
    pub system_log: Cap,
    pub mesh: Cap,
    pub vpn: Cap,
    pub firmware: Cap,
}

impl Capabilities {
    pub fn unknown() -> Self {
        Self::all(Cap::Unknown)
    }

    pub fn unsupported() -> Self {
        Self::all(Cap::Unsupported)
    }

    fn all(cap: Cap) -> Self {
        Self {
            devices: cap,
            mac_filter: cap,
            kick: cap,
            qos_dscp: cap,
            qos_sqm: cap,
            wan_traffic: cap,
            destinations: cap,
            wireless: cap,
            guest: cap,
            parental: cap,
            port_forward: cap,
            firewall: cap,
            dhcp: cap,
            system_log: cap,
            mesh: cap,
            vpn: cap,
            firmware: cap,
        }
    }

    pub fn huawei_base() -> Self {
        Self {
            devices: Cap::Available,
            mac_filter: Cap::Available,
            kick: Cap::Unsupported,
            qos_dscp: Cap::Available,
            qos_sqm: Cap::Unsupported,
            wan_traffic: Cap::Available,
            destinations: Cap::Unknown,
            wireless: Cap::Unsupported,
            guest: Cap::Unsupported,
            parental: Cap::Unsupported,
            port_forward: Cap::Unsupported,
            firewall: Cap::Unsupported,
            dhcp: Cap::Unsupported,
            system_log: Cap::Unsupported,
            mesh: Cap::Unsupported,
            vpn: Cap::Unsupported,
            firmware: Cap::Unsupported,
        }
    }

    pub fn openwrt_base() -> Self {
        Self {
            devices: Cap::Available,
            mac_filter: Cap::Unknown,
            kick: Cap::Unknown,
            qos_dscp: Cap::Unsupported,
            qos_sqm: Cap::Unknown,
            wan_traffic: Cap::Available,
            destinations: Cap::Unknown,
            wireless: Cap::Unknown,
            guest: Cap::Unknown,
            parental: Cap::Unknown,
            port_forward: Cap::Unknown,
            firewall: Cap::Unknown,
            dhcp: Cap::Available,
            system_log: Cap::Unknown,
            mesh: Cap::Unsupported,
            vpn: Cap::Unknown,
            firmware: Cap::Unsupported,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginLock {
    pub fail_stat: u32,
    pub login_times: u32,
    pub lock_left: u32,
    pub lock_after: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouterInfo {
    pub reachable: bool,
    pub provider: String,
    pub model: Option<String>,
    pub version: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub ip: String,
    pub mac: String,
    pub port: String,
    pub device_type: String,
    pub status: String,
    pub port_type: String,
    pub last_seen: String,
    pub name: String,
    pub hostname: String,
    pub ssid: Option<String>,
    pub online: bool,
    pub blocked: bool,
    pub protected: bool,
    pub domain: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacFilterEntry {
    pub domain: String,
    pub mac: String,
    pub alias: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacFilter {
    pub enabled: bool,
    pub mode: Option<String>,
    pub entries: Vec<MacFilterEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QosRule {
    pub domain: String,
    pub name: String,
    pub dest_ip: String,
    pub dest_mask: String,
    pub source_ip: String,
    pub source_mask: String,
    pub dscp: String,
}

/// What this app wrote to the modem's QoS. Rules there have no name, so without this a rule could
/// not be taken back after a restart.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnQos {
    /// Rule ids by device.
    pub rules: std::collections::BTreeMap<String, Vec<String>>,
    /// The app switched QoS on, so it also switches it off after its last rule.
    pub turned_on: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QosState {
    pub enabled: bool,
    pub cfg_mode: String,
    pub rules: Vec<QosRule>,
    pub managed_macs: Vec<String>,
    pub device_rate_limit: bool,
    pub ip_classification: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficSample {
    pub kind: String,
    pub upload_mbps: Option<f64>,
    pub download_mbps: Option<f64>,
    pub warmup: bool,
    pub window_seconds: Option<f64>,
    pub sent: u64,
    pub received: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    pub host: String,
    pub ip: String,
    pub device: Option<String>,
    pub proto: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Destinations {
    pub capability: Cap,
    pub source: Option<String>,
    pub items: Vec<Destination>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WirelessRadio {
    pub id: String,
    pub ssid: String,
    pub enabled: bool,
    pub channel: Option<u32>,
    pub encryption: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhcpLease {
    pub mac: String,
    pub ip: String,
    pub hostname: String,
    pub expires: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallRule {
    pub name: String,
    pub target: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortForward {
    pub name: String,
    pub proto: String,
    pub src_dport: String,
    pub dest_ip: String,
    pub dest_port: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub at: String,
    pub action: String,
    pub target: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub cpu_percent: Option<u32>,
    pub uptime_secs: Option<u64>,
    pub memory_percent: Option<u32>,
    pub memory_used_kb: Option<u64>,
    pub memory_total_kb: Option<u64>,
    pub hardware_version: Option<String>,
    pub software_version: Option<String>,
    pub vendor: Option<String>,
    pub release_time: Option<String>,
    pub serial: Option<String>,
    pub ont_id: Option<String>,
    pub ont_status: Option<String>,
    pub pon_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParentalState {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WanStatus {
    pub ip: Option<String>,
    pub gateway: Option<String>,
    pub connected: bool,
    pub dns: Option<String>,
    pub ddns: Option<String>,
    pub ntp: Option<String>,
    pub mode: Option<String>,
    pub vlan: Option<u32>,
    pub mtu: Option<u32>,
    pub uptime_secs: Option<u64>,
    pub ipv6: Option<String>,
    pub ipv6_dns: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WlanStation {
    pub mac: String,
    pub rssi: Option<i32>,
    pub tx_rate: Option<u32>,
    pub rx_rate: Option<u32>,
    pub noise: Option<i32>,
    pub snr: Option<i32>,
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EthPort {
    pub port: u32,
    pub link: String,
    pub speed: String,
    pub duplex: String,
    pub rx_errors: Option<u64>,
    pub tx_errors: Option<u64>,
    pub rx_bytes: Option<u64>,
    pub tx_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpticStatus {
    pub link: String,
    pub tx_power: String,
    pub rx_power: String,
    pub temperature: String,
    pub voltage: Option<String>,
    pub bias: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshStatus {
    pub enabled: bool,
    pub ap_count: u32,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlgToggle {
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestStatus {
    pub ssid: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub authenticated: bool,
    pub username: Option<String>,
    pub provider: String,
    pub demo: bool,
    pub router: RouterInfo,
    pub lock: Option<LoginLock>,
    pub capabilities: Capabilities,
    pub local_macs: Vec<String>,
    pub protected: Vec<String>,
    pub theme: String,
    pub language: String,
    pub session_expired: bool,
    pub notify: crate::store::Notify,
    pub newcomers: Vec<String>,
    pub watched: Vec<String>,
    pub measure_quality: bool,
    pub schedules: std::collections::BTreeMap<String, crate::schedule::Schedule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading<T> {
    pub value: Option<T>,
    pub source: String,
    pub at: String,
    pub reason: Option<String>,
}

impl<T> Reading<T> {
    pub fn missing(source: &str, reason: impl Into<String>, at: String) -> Self {
        Self {
            value: None,
            source: source.into(),
            at,
            reason: Some(reason.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SsidTraffic {
    // Seen from the devices: received is download.
    pub index: u32,
    pub ssid: String,
    pub sent: u64,
    pub received: u64,
    pub upload_mbps: Option<f64>,
    pub download_mbps: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub at: u64,
    pub download_mbps: Option<f64>,
    pub upload_mbps: Option<f64>,
    pub gap: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySeries {
    pub hours: u32,
    pub peak_download_mbps: Option<f64>,
    pub peak_upload_mbps: Option<f64>,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub points: Vec<HistoryPoint>,
    pub note: Option<String>,
    #[serde(default)]
    pub ssid: Vec<NamedHistory>,
    #[serde(default)]
    pub lan: Vec<NamedHistory>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedHistory {
    pub name: String,
    pub points: Vec<HistoryPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetEvent {
    pub at: String,
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertItem {
    pub kind: String,
    pub severity: String,
    pub message: String,
    /// The device it is about.
    pub mac: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnoseStep {
    pub id: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnoseReport {
    pub steps: Vec<DiagnoseStep>,
    pub failed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewReadings {
    pub traffic: Reading<TrafficSample>,
    pub wan: Reading<WanStatus>,
    pub system: Reading<SystemStatus>,
    pub optic: Reading<OpticStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: Option<String>,
    pub newer: bool,
    pub notes: Option<String>,
    pub html_url: Option<String>,
    pub assets: Vec<UpdateAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}
