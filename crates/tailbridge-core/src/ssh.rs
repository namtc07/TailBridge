use crate::models::{CoreError, CoreResult, NodeConfig, NodeStats, TailscalePeer};
use crate::platform::{configure_command, is_valid_hostname_or_ip, resolve_binary};
use std::time::Duration;
use tokio::process::Command;

pub const DEFAULT_SSH_TIMEOUT_SECS: u64 = 12;

/// Detect SSH host key verification failures without ever disabling StrictHostKeyChecking.
pub fn is_host_key_error(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    lower.contains("host key verification failed")
        || lower.contains("remote host identification has changed")
        || lower.contains("no matching host key type")
        || lower.contains("checking the host key")
}

/// Build safe baseline SSH options shared across exec and tunnel commands.
pub fn base_ssh_args(node_id: &str, cfg: &NodeConfig) -> Vec<String> {
    let mut args = vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ConnectTimeout=3".to_string(),
        "-o".to_string(),
        "ServerAliveInterval=15".to_string(),
        "-o".to_string(),
        "ServerAliveCountMax=2".to_string(),
        "-p".to_string(),
        cfg.ssh_port.to_string(),
    ];

    #[cfg(not(target_os = "windows"))]
    {
        let ctl_dir = crate::platform::control_socket_dir();
        let _ = std::fs::create_dir_all(&ctl_dir);
        let sock = crate::platform::control_socket_path(node_id, &cfg.ssh_user, cfg.ssh_port);
        args.push("-o".to_string());
        args.push("ControlMaster=auto".to_string());
        args.push("-o".to_string());
        args.push(format!("ControlPath={}", sock.to_string_lossy()));
        args.push("-o".to_string());
        args.push("ControlPersist=10m".to_string());
    }

    #[cfg(target_os = "windows")]
    let _ = node_id;

    args
}

pub fn ssh_destination(peer: &TailscalePeer, cfg: &NodeConfig) -> CoreResult<String> {
    let host = peer
        .preferred_host()
        .ok_or_else(|| CoreError::new("NODE_OFFLINE", "Node chưa có IP hoặc MagicDNS."))?;
    if !is_valid_hostname_or_ip(host) {
        return Err(CoreError::new(
            "INVALID_INPUT",
            format!("Địa chỉ host không hợp lệ: {host}"),
        ));
    }
    let user = cfg.ssh_user.trim();
    if user.is_empty() || user.chars().any(char::is_whitespace) || user.starts_with('-') {
        return Err(CoreError::new(
            "INVALID_INPUT",
            format!("SSH user không hợp lệ: {user}"),
        ));
    }
    Ok(format!("{user}@{host}"))
}

/// Run a remote command over SSH using argument arrays and hard timeout.
pub async fn run_ssh_command(
    peer: &TailscalePeer,
    cfg: &NodeConfig,
    ssh_override: Option<&str>,
    remote_command: &str,
    timeout: Duration,
) -> CoreResult<String> {
    if !peer.online {
        return Err(CoreError::node_offline(&peer.hostname));
    }
    let bin = resolve_binary("ssh", ssh_override).ok_or_else(CoreError::ssh_missing)?;
    let dest = ssh_destination(peer, cfg)?;
    let host = peer.preferred_host().unwrap_or(&peer.hostname);

    let mut args = base_ssh_args(&peer.id, cfg);
    args.push(dest);
    args.push(remote_command.to_string());

    let mut cmd = Command::new(bin);
    cmd.args(&args);
    cmd.kill_on_drop(true);
    configure_command(&mut cmd);

    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| {
            CoreError::new(
                "SSH_TIMEOUT",
                format!(
                    "Kết nối SSH tới {} quá thời gian chờ ({}s).",
                    peer.hostname,
                    timeout.as_secs()
                ),
            )
            .with_hint("Kiểm tra node có bật SSH server, đúng port/user và key đã nạp vào ssh-agent.")
        })?
        .map_err(|e| CoreError::new("SSH_FAILED", format!("Không chạy được lệnh ssh: {e}")))?;

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if is_host_key_error(&stderr) {
        return Err(CoreError::host_key_untrusted(host, cfg.ssh_port));
    }

    if !output.status.success() {
        return Err(CoreError::new(
            "SSH_FAILED",
            if stderr.is_empty() {
                format!("SSH thoát với mã lỗi {:?}.", output.status.code())
            } else {
                format!("SSH lỗi: {stderr}")
            },
        )
        .with_hint("Kiểm tra SSH user, port (mặc định 22 / Termux 8022), và khóa Ed25519 / Tailscale SSH."));
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Escape single-quoted string for POSIX remote shells (only used for safe fixed commands).
pub fn posix_single_quote(input: &str) -> String {
    format!("'{}'", input.replace('\'', "'\\''"))
}

/// Single-shot lightweight stats command without calling `du -sh` (never wakes sleeping HDDs).
pub fn build_stats_script(disk_mount: &str, enable_gpu: bool) -> String {
    let mount = if disk_mount.trim().is_empty() {
        "/"
    } else {
        disk_mount.trim()
    };
    let quoted_mount = posix_single_quote(mount);
    let gpu_section = if enable_gpu {
        "if command -v nvidia-smi >/dev/null 2>&1; then nvidia-smi --query-gpu=name,utilization.gpu,memory.used,memory.total --format=csv,noheader,nounits 2>/dev/null | head -n 1; fi"
    } else {
        "true"
    };

    format!(
        "echo '---META---'; \
         if [ -n \"$TERMUX_VERSION\" ] || [ -d /data/data/com.termux/files/usr ]; then echo 'TERMUX=1'; else echo 'TERMUX=0'; fi; \
         echo '---UPTIME---'; \
         (uptime 2>/dev/null || cat /proc/uptime 2>/dev/null || true) | head -n 1; \
         echo '---LOAD---'; \
         (cat /proc/loadavg 2>/dev/null || sysctl -n vm.loadavg 2>/dev/null || true) | head -n 1; \
         echo '---MEM---'; \
         (free -m 2>/dev/null || cat /proc/meminfo 2>/dev/null || true) | head -n 6; \
         echo '---DISK---'; \
         (df -Pk {quoted_mount} 2>/dev/null || df -k {quoted_mount} 2>/dev/null || true) | tail -n 1; \
         echo '---GPU---'; \
         {gpu_section}"
    )
}

fn split_sections(output: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let mut current: Option<String> = None;
    let mut buf = String::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("---") && trimmed.ends_with("---") && trimmed.len() > 6 {
            if let Some(key) = current.take() {
                map.insert(key, buf.trim().to_string());
                buf.clear();
            }
            current = Some(trimmed[3..trimmed.len() - 3].to_string());
        } else if current.is_some() {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    if let Some(key) = current {
        map.insert(key, buf.trim().to_string());
    }
    map
}

pub fn parse_stats_output(node_id: &str, disk_mount: &str, output: &str) -> NodeStats {
    let sections = split_sections(output);
    let is_termux = sections
        .get("META")
        .map(|s| s.contains("TERMUX=1"))
        .unwrap_or(false);

    let uptime = sections
        .get("UPTIME")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let load_avg = sections
        .get("LOAD")
        .and_then(|s| {
            let clean = s.trim().trim_matches(|c| c == '{' || c == '}');
            let parts: Vec<&str> = clean.split_whitespace().collect();
            if parts.len() >= 3 {
                Some(format!("{} {} {}", parts[0], parts[1], parts[2]))
            } else if !clean.is_empty() {
                Some(clean.to_string())
            } else {
                None
            }
        });

    let (ram_used_mb, ram_total_mb) = sections
        .get("MEM")
        .map(|s| parse_mem_info(s))
        .unwrap_or((None, None));

    let (disk_used_gb, disk_total_gb) = sections
        .get("DISK")
        .map(|s| parse_df_kb(s))
        .unwrap_or((None, None));

    let (gpu_name, gpu_util_pct, gpu_mem_used_mb, gpu_mem_total_mb) = sections
        .get("GPU")
        .map(|s| parse_nvidia_smi(s))
        .unwrap_or((None, None, None, None));

    NodeStats {
        node_id: node_id.to_string(),
        uptime,
        load_avg,
        ram_used_mb,
        ram_total_mb,
        disk_used_gb,
        disk_total_gb,
        disk_mount: disk_mount.to_string(),
        gpu_name,
        gpu_util_pct,
        gpu_mem_used_mb,
        gpu_mem_total_mb,
        is_termux,
        fetched_at: crate::models::now_rfc3339(),
    }
}

fn parse_mem_info(text: &str) -> (Option<u64>, Option<u64>) {
    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.starts_with("mem:") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let total = parts[1].parse::<u64>().ok();
                let used = parts[2].parse::<u64>().ok();
                return (used, total);
            }
        }
    }
    // Fallback for /proc/meminfo
    let mut total_kb: Option<u64> = None;
    let mut avail_kb: Option<u64> = None;
    for line in text.lines() {
        if line.starts_with("MemTotal:") {
            total_kb = line.split_whitespace().nth(1).and_then(|v| v.parse().ok());
        } else if line.starts_with("MemAvailable:") {
            avail_kb = line.split_whitespace().nth(1).and_then(|v| v.parse().ok());
        }
    }
    match (total_kb, avail_kb) {
        (Some(t), Some(a)) => (Some(t.saturating_sub(a) / 1024), Some(t / 1024)),
        _ => (None, None),
    }
}

fn parse_df_kb(line: &str) -> (Option<f64>, Option<f64>) {
    let parts: Vec<&str> = line.split_whitespace().collect();
    // Filesystem 1024-blocks Used Available Capacity Mounted
    if parts.len() >= 5 {
        let total_kb = parts[1].parse::<f64>().ok();
        let used_kb = parts[2].parse::<f64>().ok();
        match (used_kb, total_kb) {
            (Some(u), Some(t)) if t > 0.0 => {
                let div = 1024.0 * 1024.0;
                return (
                    Some((u / div * 10.0).round() / 10.0),
                    Some((t / div * 10.0).round() / 10.0),
                );
            }
            _ => {}
        }
    }
    (None, None)
}

fn parse_nvidia_smi(line: &str) -> (Option<String>, Option<u32>, Option<u64>, Option<u64>) {
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() >= 4 {
        let name = Some(parts[0].to_string()).filter(|s| !s.is_empty());
        let util = parts[1].parse::<u32>().ok();
        let mem_used = parts[2].parse::<u64>().ok();
        let mem_total = parts[3].parse::<u64>().ok();
        return (name, util, mem_used, mem_total);
    }
    (None, None, None, None)
}

pub async fn get_node_stats(
    peer: &TailscalePeer,
    cfg: &NodeConfig,
    ssh_override: Option<&str>,
) -> CoreResult<NodeStats> {
    let script = build_stats_script(&cfg.disk_mount, cfg.enable_gpu);
    let out = run_ssh_command(
        peer,
        cfg,
        ssh_override,
        &script,
        Duration::from_secs(DEFAULT_SSH_TIMEOUT_SECS),
    )
    .await?;
    Ok(parse_stats_output(&peer.id, &cfg.disk_mount, &out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_host_key_error_messages() {
        assert!(is_host_key_error("Host key verification failed."));
        assert!(is_host_key_error(
            "@@@@@@@@@@@@@@@@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @@@@"
        ));
        assert!(!is_host_key_error("Permission denied (publickey)."));
    }

    #[test]
    fn parses_linux_stats_with_gpu() {
        let sample = r#"
---META---
TERMUX=0
---UPTIME---
 10:15:23 up 12 days,  4:32,  1 user,  load average: 0.42, 0.38, 0.31
---LOAD---
0.42 0.38 0.31 2/512 12345
---MEM---
               total        used        free      shared  buff/cache   available
Mem:           32000       12400        8500         410       11100       18800
---DISK---
/dev/nvme0n1p2 500000000 185000000 315000000 37% /
---GPU---
NVIDIA GeForce RTX 4070, 28, 3210, 12282
"#;
        let stats = parse_stats_output("n1", "/", sample);
        assert!(!stats.is_termux);
        assert_eq!(stats.load_avg.as_deref(), Some("0.42 0.38 0.31"));
        assert_eq!(stats.ram_used_mb, Some(12400));
        assert_eq!(stats.ram_total_mb, Some(32000));
        assert_eq!(stats.gpu_name.as_deref(), Some("NVIDIA GeForce RTX 4070"));
        assert_eq!(stats.gpu_util_pct, Some(28));
        assert_eq!(stats.gpu_mem_used_mb, Some(3210));
        assert_eq!(stats.gpu_mem_total_mb, Some(12282));
        assert!(stats.disk_total_gb.unwrap() > 400.0);
    }

    #[test]
    fn quotes_posix_single_quotes_safely() {
        assert_eq!(posix_single_quote("/mnt/nhà tôi/a'b"), "'/mnt/nhà tôi/a'\\''b'");
    }
}
