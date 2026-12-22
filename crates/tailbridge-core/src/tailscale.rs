use crate::models::{CoreError, CoreResult, TailscalePeer};
use crate::platform::{configure_command, resolve_binary};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawStatus {
    #[serde(rename = "Self")]
    self_node: Option<RawNode>,
    peer: Option<BTreeMap<String, RawNode>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawNode {
    #[serde(rename = "ID")]
    id: Option<String>,
    host_name: Option<String>,
    #[serde(rename = "DNSName")]
    dns_name: Option<String>,
    #[serde(rename = "TailscaleIPs")]
    tailscale_ips: Option<Vec<String>>,
    #[serde(rename = "OS")]
    os: Option<String>,
    online: Option<bool>,
    last_seen: Option<String>,
    key_expiry: Option<String>,
    relay: Option<String>,
    cur_addr: Option<String>,
}

fn split_ips(ips: Option<&[String]>) -> (Option<String>, Option<String>) {
    let mut ipv4 = None;
    let mut ipv6 = None;
    if let Some(list) = ips {
        for ip in list {
            let trimmed = ip.trim();
            if trimmed.contains(':') {
                if ipv6.is_none() {
                    ipv6 = Some(trimmed.to_string());
                }
            } else if !trimmed.is_empty() && ipv4.is_none() {
                ipv4 = Some(trimmed.to_string());
            }
        }
    }
    (ipv4, ipv6)
}

fn normalize_dns(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().trim_end_matches('.').to_string())
        .filter(|s| !s.is_empty())
}

fn map_raw_node(fallback_key: &str, raw: RawNode, is_self: bool) -> TailscalePeer {
    let (ipv4, ipv6) = split_ips(raw.tailscale_ips.as_deref());
    let hostname = raw
        .host_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_key.to_string());
    let id = raw
        .id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| hostname.clone());
    let key_expiry = raw
        .key_expiry
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with("0001-01-01"));
    let last_seen = raw
        .last_seen
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with("0001-01-01"));

    TailscalePeer {
        id,
        hostname,
        dns_name: normalize_dns(raw.dns_name),
        ipv4,
        ipv6,
        os: raw.os.unwrap_or_else(|| "unknown".to_string()),
        online: if is_self {
            true
        } else {
            raw.online.unwrap_or(false)
        },
        is_self,
        last_seen,
        key_expiry,
        relay: raw.relay.filter(|s| !s.trim().is_empty()),
        cur_addr: raw.cur_addr.filter(|s| !s.trim().is_empty()),
    }
}

/// Parse JSON output of `tailscale status --json`.
pub fn parse_tailscale_status_json(json_str: &str) -> CoreResult<Vec<TailscalePeer>> {
    let raw: RawStatus = serde_json::from_str(json_str).map_err(|e| {
        CoreError::new(
            "TAILSCALE_ERROR",
            format!("Không thể phân tích kết quả `tailscale status --json`: {e}"),
        )
    })?;

    let mut peers = Vec::new();
    if let Some(self_node) = raw.self_node {
        peers.push(map_raw_node("self", self_node, true));
    }
    if let Some(map) = raw.peer {
        for (k, v) in map {
            peers.push(map_raw_node(&k, v, false));
        }
    }

    peers.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| a.is_self.cmp(&b.is_self))
            .then_with(|| a.hostname.to_lowercase().cmp(&b.hostname.to_lowercase()))
    });
    Ok(peers)
}

/// Execute `tailscale status --json` using resolved binary path.
pub async fn fetch_tailscale_peers(tailscale_override: Option<&str>) -> CoreResult<Vec<TailscalePeer>> {
    let bin = resolve_binary("tailscale", tailscale_override)
        .ok_or_else(CoreError::tailscale_missing)?;

    let mut cmd = Command::new(bin);
    cmd.args(["status", "--json"]);
    configure_command(&mut cmd);

    let output = tokio::time::timeout(Duration::from_secs(6), cmd.output())
        .await
        .map_err(|_| {
            CoreError::new(
                "TAILSCALE_ERROR",
                "Lệnh `tailscale status --json` quá thời gian chờ (6s).",
            )
        })?
        .map_err(|e| {
            CoreError::new("TAILSCALE_ERROR", format!("Không chạy được tailscale: {e}"))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(CoreError::new(
            "TAILSCALE_ERROR",
            if stderr.is_empty() {
                "Tailscale trả về lỗi khi lấy danh sách node.".to_string()
            } else {
                format!("Tailscale báo lỗi: {stderr}")
            },
        )
        .with_hint("Hãy chắc chắn dịch vụ Tailscale đang chạy và bạn đã đăng nhập (`tailscale up`)."));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_tailscale_status_json(&stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_status_with_online_offline_ipv4_ipv6_dns_expiry() {
        let sample = r#"{
          "Self": {
            "ID": "nSelf",
            "HostName": "macbook-pro",
            "DNSName": "macbook-pro.tail1234.ts.net.",
            "TailscaleIPs": ["100.64.0.1", "fd7a:115c:a1e0::1"],
            "OS": "macOS",
            "Online": true,
            "KeyExpiry": "0001-01-01T00:00:00Z"
          },
          "Peer": {
            "nodekey:aaa": {
              "ID": "nUbuntu",
              "HostName": "ubuntu-pc",
              "DNSName": "ubuntu-pc.tail1234.ts.net.",
              "TailscaleIPs": ["100.64.0.10", "fd7a:115c:a1e0::10"],
              "OS": "linux",
              "Online": true,
              "LastSeen": "2026-12-22T09:00:00Z",
              "KeyExpiry": "2027-06-01T12:00:00Z",
              "Relay": "sin",
              "CurAddr": "192.168.1.50:41641"
            },
            "nodekey:bbb": {
              "ID": "nWin",
              "HostName": "windows-pc",
              "DNSName": "windows-pc.tail1234.ts.net.",
              "TailscaleIPs": ["fd7a:115c:a1e0::20"],
              "OS": "windows",
              "Online": false,
              "LastSeen": "2026-12-20T18:30:00Z"
            }
          }
        }"#;

        let peers = parse_tailscale_status_json(sample).unwrap();
        assert_eq!(peers.len(), 3);

        let ubuntu = peers.iter().find(|p| p.id == "nUbuntu").unwrap();
        assert_eq!(ubuntu.ipv4.as_deref(), Some("100.64.0.10"));
        assert_eq!(ubuntu.ipv6.as_deref(), Some("fd7a:115c:a1e0::10"));
        assert_eq!(ubuntu.dns_name.as_deref(), Some("ubuntu-pc.tail1234.ts.net"));
        assert_eq!(ubuntu.key_expiry.as_deref(), Some("2027-06-01T12:00:00Z"));
        assert!(ubuntu.online);

        let win = peers.iter().find(|p| p.id == "nWin").unwrap();
        assert!(!win.online);
        assert_eq!(win.ipv4, None);
        assert_eq!(win.ipv6.as_deref(), Some("fd7a:115c:a1e0::20"));

        let self_node = peers.iter().find(|p| p.is_self).unwrap();
        assert_eq!(self_node.key_expiry, None);
        // Online peers come before offline
        assert!(peers[0].online && peers[1].online && !peers[2].online);
    }
}
