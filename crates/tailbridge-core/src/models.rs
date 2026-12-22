use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

pub fn now_rfc3339() -> String {
    let dt: DateTime<Utc> = Utc::now();
    dt.to_rfc3339()
}

#[derive(Debug, Error, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[error("{message}")]
pub struct CoreError {
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
}

impl CoreError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn host_key_untrusted(host: &str, port: u16) -> Self {
        let cmd = if port == 22 {
            format!("ssh {host}")
        } else {
            format!("ssh -p {port} {host}")
        };
        Self::new(
            "HOST_KEY_UNTRUSTED",
            format!("Host key của {host}:{port} chưa được tin cậy hoặc đã thay đổi."),
        )
        .with_hint(format!(
            "TailBridge giữ nguyên StrictHostKeyChecking để bảo mật. Hãy mở Terminal và chạy `{cmd}` một lần để xác nhận fingerprint."
        ))
    }

    pub fn tailscale_missing() -> Self {
        Self::new(
            "TAILSCALE_MISSING",
            "Không tìm thấy binary `tailscale` trên máy.",
        )
        .with_hint("Hãy cài Tailscale hoặc cấu hình đường dẫn binary trong mục Settings.")
    }

    pub fn ssh_missing() -> Self {
        Self::new("SSH_MISSING", "Không tìm thấy binary `ssh` trên máy.")
            .with_hint("Hãy cài OpenSSH Client hoặc cấu hình đường dẫn binary trong mục Settings.")
    }

    pub fn port_in_use(port: u16) -> Self {
        Self::new(
            "PORT_IN_USE",
            format!("Cổng local 127.0.0.1:{port} đang được sử dụng."),
        )
        .with_hint("Hãy chọn cổng local khác hoặc dừng tiến trình đang giữ cổng này.")
    }

    pub fn node_offline(node: &str) -> Self {
        Self::new("NODE_OFFLINE", format!("Node `{node}` hiện đang offline."))
            .with_hint("Kiểm tra kết nối mạng hoặc trạng thái Tailscale trên thiết bị đích.")
    }
}

pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BinaryOverrides {
    pub tailscale: Option<String>,
    pub ssh: Option<String>,
    pub rsync: Option<String>,
    pub scp: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DetectedBinaries {
    pub tailscale: Option<String>,
    pub ssh: Option<String>,
    pub rsync: Option<String>,
    pub scp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NodeConfig {
    pub node_id: String,
    pub alias: Option<String>,
    pub ssh_user: String,
    pub ssh_port: u16,
    pub remote_dir: String,
    pub disk_mount: String,
    pub enable_gpu: bool,
    pub pinned: bool,
    #[serde(default)]
    pub is_termux: bool,
}

impl NodeConfig {
    pub fn default_for(node_id: &str, os: &str) -> Self {
        let lower_os = os.to_lowercase();
        let is_windows = lower_os.contains("windows");
        let is_android = lower_os.contains("android") || lower_os.contains("termux");
        Self {
            node_id: node_id.to_string(),
            alias: None,
            ssh_user: if is_windows {
                "Administrator".to_string()
            } else if is_android {
                "u0_a123".to_string()
            } else {
                "ubuntu".to_string()
            },
            ssh_port: if is_android { 8022 } else { 22 },
            remote_dir: if is_windows {
                "C:/Users/Public/TailBridge".to_string()
            } else {
                "~/Downloads/TailBridge".to_string()
            },
            disk_mount: if is_windows {
                "C:/".to_string()
            } else {
                "/".to_string()
            },
            enable_gpu: false,
            pinned: false,
            is_termux: is_android,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub nodes: BTreeMap<String, NodeConfig>,
    #[serde(default)]
    pub service_checks: Vec<ServiceCheck>,
    #[serde(default)]
    pub binary_overrides: BinaryOverrides,
    #[serde(default)]
    pub demo_mode: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            nodes: BTreeMap::new(),
            service_checks: Vec::new(),
            binary_overrides: BinaryOverrides::default(),
            demo_mode: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub binary_overrides: BinaryOverrides,
    pub detected_binaries: DetectedBinaries,
    pub demo_mode: bool,
    pub config_dir: String,
    pub tailscale_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TailscalePeer {
    pub id: String,
    pub hostname: String,
    pub dns_name: Option<String>,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub os: String,
    pub online: bool,
    pub is_self: bool,
    pub last_seen: Option<String>,
    pub key_expiry: Option<String>,
    pub relay: Option<String>,
    pub cur_addr: Option<String>,
}

impl TailscalePeer {
    pub fn preferred_host(&self) -> Option<&str> {
        self.ipv4
            .as_deref()
            .or(self.dns_name.as_deref())
            .or(self.ipv6.as_deref())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NodeInfo {
    pub peer: TailscalePeer,
    pub config: NodeConfig,
    pub display_name: String,
    pub latency_ms: Option<u32>,
    pub checks: Vec<ServiceCheck>,
    pub active_tunnel_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NodeStats {
    pub node_id: String,
    pub uptime: Option<String>,
    pub load_avg: Option<String>,
    pub ram_used_mb: Option<u64>,
    pub ram_total_mb: Option<u64>,
    pub disk_used_gb: Option<f64>,
    pub disk_total_gb: Option<f64>,
    pub disk_mount: String,
    pub gpu_name: Option<String>,
    pub gpu_util_pct: Option<u32>,
    pub gpu_mem_used_mb: Option<u64>,
    pub gpu_mem_total_mb: Option<u64>,
    pub is_termux: bool,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ServiceCheckKind {
    Http,
    Tcp,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServiceCheck {
    pub id: String,
    pub node_id: String,
    pub label: String,
    pub kind: ServiceCheckKind,
    pub target: String,
    pub port: u16,
    #[serde(default)]
    pub use_https: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServiceCheckResult {
    pub id: String,
    pub node_id: String,
    pub label: String,
    pub ok: bool,
    pub status_code: Option<u16>,
    pub latency_ms: Option<u32>,
    pub error: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ServiceExposure {
    Loopback,
    Direct,
    System,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServiceCategory {
    TcpDb,
    Http,
    TcpStream,
    System,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DiffStatus {
    New,
    Unchanged,
    Configured,
    Gone,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IpVersion {
    V4,
    V6,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredService {
    pub key: String,
    pub port: u16,
    pub bind_address: String,
    pub ip_version: IpVersion,
    pub tunnel_target_host: String,
    pub process_name: Option<String>,
    pub container_name: Option<String>,
    pub container_image: Option<String>,
    pub label: String,
    pub category: ServiceCategory,
    pub exposure: ServiceExposure,
    pub is_noise: bool,
    pub diff_status: DiffStatus,
    pub suggested_local_port: u16,
    pub open_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub node_id: String,
    pub detected_os: String,
    pub is_termux: bool,
    pub scanned_at: String,
    pub services: Vec<DiscoveredService>,
    pub warnings: Vec<String>,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanCache {
    #[serde(default)]
    pub nodes: BTreeMap<String, Vec<DiscoveredService>>,
    #[serde(default)]
    pub updated_at: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TunnelConfig {
    pub id: String,
    pub node_id: String,
    pub label: String,
    pub local_port: u16,
    pub remote_host: String,
    pub remote_port: u16,
    pub category: ServiceCategory,
    #[serde(default)]
    pub auto_start: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TunnelRuntimeState {
    pub pid: u32,
    pub local_port: u16,
    pub started_at: String,
    pub control_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TunnelsFile {
    #[serde(default)]
    pub tunnels: Vec<TunnelConfig>,
    #[serde(default)]
    pub runtime: BTreeMap<String, TunnelRuntimeState>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TunnelStatus {
    pub config: TunnelConfig,
    pub active: bool,
    pub pid: Option<u32>,
    pub local_url: String,
    pub error: Option<String>,
    pub started_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SaveTunnelRequest {
    pub id: Option<String>,
    pub node_id: String,
    pub label: String,
    pub local_port: Option<u16>,
    pub remote_host: String,
    pub remote_port: u16,
    pub category: ServiceCategory,
    #[serde(default)]
    pub auto_start: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransferRequest {
    pub node_id: String,
    pub paths: Vec<String>,
    pub remote_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgressEvent {
    pub transfer_id: String,
    pub node_id: String,
    pub file_name: String,
    pub percent: u8,
    pub status: String,
    pub method: String,
    pub remote_path: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransferResult {
    pub transfer_id: String,
    pub node_id: String,
    pub method: String,
    pub remote_paths: Vec<String>,
    pub bytes_hint: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardRequest {
    pub node_id: String,
    pub text: Option<String>,
    pub image_base64: Option<String>,
    pub remote_dir: Option<String>,
    pub filename_hint: Option<String>,
}
