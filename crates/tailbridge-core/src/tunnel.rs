use crate::models::{
    now_rfc3339, CoreError, CoreResult, NodeConfig, TailscalePeer, TunnelConfig,
    TunnelRuntimeState, TunnelStatus,
};
use crate::platform::{configure_command, configure_std_command, resolve_binary};
use crate::scanner::is_local_port_available;
use crate::ssh::{base_ssh_args, is_host_key_error, ssh_destination};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

pub fn local_url_for(tunnel: &TunnelConfig) -> String {
    format!("http://127.0.0.1:{}", tunnel.local_port)
}

/// Format `-L` forwarding spec always bound to loopback `127.0.0.1`.
pub fn format_forward_spec(tunnel: &TunnelConfig) -> String {
    let host = tunnel.remote_host.trim();
    let normalized = if host.is_empty() {
        "127.0.0.1".to_string()
    } else if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    format!(
        "127.0.0.1:{}:{}:{}",
        tunnel.local_port, normalized, tunnel.remote_port
    )
}

/// Build the full SSH argument array for starting a port-forward tunnel.
pub fn build_tunnel_ssh_args(
    peer: &TailscalePeer,
    cfg: &NodeConfig,
    tunnel: &TunnelConfig,
    control_path: Option<&str>,
) -> CoreResult<Vec<String>> {
    let dest = ssh_destination(peer, cfg)?;
    let mut args = base_ssh_args(&peer.id, cfg);

    // Override ControlPath with tunnel-specific socket on Unix so `ssh -O exit` stops only this tunnel cleanly.
    #[cfg(not(target_os = "windows"))]
    if let Some(ctl) = control_path {
        let mut i = 0;
        while i + 1 < args.len() {
            if args[i] == "-o" && args[i + 1].starts_with("ControlPath=") {
                args[i + 1] = format!("ControlPath={ctl}");
                break;
            }
            i += 1;
        }
        // Keep a dedicated master per tunnel so closing one tunnel doesn't kill others.
        args.push("-M".to_string());
    }
    #[cfg(target_os = "windows")]
    let _ = control_path;

    args.push("-N".to_string());
    args.push("-o".to_string());
    args.push("ExitOnForwardFailure=yes".to_string());
    args.push("-L".to_string());
    args.push(format_forward_spec(tunnel));
    args.push(dest);
    Ok(args)
}

pub fn is_pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let mut cmd = std::process::Command::new("kill");
        cmd.args(["-0", &pid.to_string()]);
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        cmd.status().map(|s| s.success()).unwrap_or(false)
    }
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH"]);
        configure_std_command(&mut cmd);
        cmd.output()
            .map(|o| {
                let s = String::from_utf8_lossy(&o.stdout);
                s.contains(&pid.to_string()) && !s.to_lowercase().contains("no tasks")
            })
            .unwrap_or(false)
    }
}

/// Start an SSH tunnel bound to `127.0.0.1:local_port` and verify it stays alive briefly.
pub async fn start_tunnel_process(
    peer: &TailscalePeer,
    cfg: &NodeConfig,
    tunnel: &TunnelConfig,
    ssh_override: Option<&str>,
) -> CoreResult<TunnelRuntimeState> {
    if !peer.online {
        return Err(CoreError::node_offline(&peer.hostname));
    }
    if !is_local_port_available(tunnel.local_port) {
        return Err(CoreError::port_in_use(tunnel.local_port));
    }

    let bin = resolve_binary("ssh", ssh_override).ok_or_else(CoreError::ssh_missing)?;

    #[cfg(not(target_os = "windows"))]
    let ctl_path_opt = {
        let dir = crate::platform::control_socket_dir();
        let _ = std::fs::create_dir_all(&dir);
        Some(
            dir.join(format!("tun-{}.sock", &tunnel.id[..tunnel.id.len().min(12)]))
                .to_string_lossy()
                .into_owned(),
        )
    };
    #[cfg(target_os = "windows")]
    let ctl_path_opt: Option<String> = None;

    let args = build_tunnel_ssh_args(peer, cfg, tunnel, ctl_path_opt.as_deref())?;

    let mut cmd = Command::new(&bin);
    cmd.args(&args);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::piped());
    configure_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| CoreError::new("SSH_FAILED", format!("Không khởi động được tunnel SSH: {e}")))?;
    let pid = child.id().unwrap_or(0);

    // Wait briefly to catch immediate bind/auth/host-key failures.
    tokio::time::sleep(Duration::from_millis(450)).await;
    if let Ok(Some(status)) = child.try_wait() {
        let mut stderr = String::new();
        if let Some(mut err_pipe) = child.stderr.take() {
            use tokio::io::AsyncReadExt;
            let _ = err_pipe.read_to_string(&mut stderr).await;
        }
        let host = peer.preferred_host().unwrap_or(&peer.hostname);
        if is_host_key_error(&stderr) {
            return Err(CoreError::host_key_untrusted(host, cfg.ssh_port));
        }
        return Err(CoreError::new(
            "SSH_FAILED",
            if stderr.trim().is_empty() {
                format!("Tunnel SSH dừng ngay lập tức (code {:?}).", status.code())
            } else {
                format!("Tunnel SSH lỗi: {}", stderr.trim())
            },
        ));
    }

    Ok(TunnelRuntimeState {
        pid,
        local_port: tunnel.local_port,
        started_at: now_rfc3339(),
        control_path: ctl_path_opt,
    })
}

/// Gracefully stop a tunnel using `ssh -O exit` on Unix, falling back to killing the PID.
pub fn stop_tunnel_process(
    state: &TunnelRuntimeState,
    ssh_override: Option<&str>,
) {
    #[cfg(not(target_os = "windows"))]
    if let Some(ctl) = state.control_path.as_deref() {
        if let Some(bin) = resolve_binary("ssh", ssh_override) {
            let mut cmd = std::process::Command::new(bin);
            cmd.args(["-S", ctl, "-O", "exit", "localhost"]);
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
            configure_std_command(&mut cmd);
            let _ = cmd.status();
        }
    }
    #[cfg(target_os = "windows")]
    let _ = ssh_override;

    if state.pid > 0 && is_pid_alive(state.pid) {
        #[cfg(unix)]
        {
            let mut cmd = std::process::Command::new("kill");
            cmd.args(["-TERM", &state.pid.to_string()]);
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
            let _ = cmd.status();
        }
        #[cfg(windows)]
        {
            let mut cmd = std::process::Command::new("taskkill");
            cmd.args(["/PID", &state.pid.to_string(), "/T", "/F"]);
            configure_std_command(&mut cmd);
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
            let _ = cmd.status();
        }
    }
}

pub fn build_tunnel_status(
    config: TunnelConfig,
    runtime: Option<&TunnelRuntimeState>,
) -> TunnelStatus {
    let local_url = local_url_for(&config);
    match runtime {
        Some(rt) if rt.pid > 0 && is_pid_alive(rt.pid) => TunnelStatus {
            config,
            active: true,
            pid: Some(rt.pid),
            local_url,
            error: None,
            started_at: Some(rt.started_at.clone()),
        },
        _ => TunnelStatus {
            config,
            active: false,
            pid: None,
            local_url,
            error: None,
            started_at: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ServiceCategory;

    #[test]
    fn forward_spec_handles_ipv6_loopback_and_binds_127() {
        let t_v6 = TunnelConfig {
            id: "1".to_string(),
            node_id: "n1".to_string(),
            label: "PG v6".to_string(),
            local_port: 15432,
            remote_host: "[::1]".to_string(),
            remote_port: 5432,
            category: ServiceCategory::TcpDb,
            auto_start: false,
        };
        assert_eq!(format_forward_spec(&t_v6), "127.0.0.1:15432:[::1]:5432");

        let t_v6_bare = TunnelConfig {
            remote_host: "::1".to_string(),
            ..t_v6.clone()
        };
        assert_eq!(format_forward_spec(&t_v6_bare), "127.0.0.1:15432:[::1]:5432");

        let t_v4 = TunnelConfig {
            remote_host: "127.0.0.1".to_string(),
            remote_port: 8080,
            local_port: 18080,
            ..t_v6
        };
        assert_eq!(format_forward_spec(&t_v4), "127.0.0.1:18080:127.0.0.1:8080");
    }

    #[test]
    fn builds_tunnel_ssh_args_with_strict_host_key_preserved() {
        let peer = TailscalePeer {
            id: "n1".to_string(),
            hostname: "ubuntu-pc".to_string(),
            dns_name: None,
            ipv4: Some("100.64.0.10".to_string()),
            ipv6: None,
            os: "linux".to_string(),
            online: true,
            is_self: false,
            last_seen: None,
            key_expiry: None,
            relay: None,
            cur_addr: None,
        };
        let cfg = NodeConfig::default_for("n1", "linux");
        let tunnel = TunnelConfig {
            id: "tun-abc".to_string(),
            node_id: "n1".to_string(),
            label: "Postgres".to_string(),
            local_port: 15432,
            remote_host: "[::1]".to_string(),
            remote_port: 5432,
            category: ServiceCategory::TcpDb,
            auto_start: false,
        };
        let args = build_tunnel_ssh_args(&peer, &cfg, &tunnel, Some("/tmp/tb-ctl/tun.sock")).unwrap();
        assert!(args.iter().any(|a| a == "BatchMode=yes"));
        assert!(args.iter().any(|a| a == "ExitOnForwardFailure=yes"));
        assert!(args.iter().any(|a| a == "127.0.0.1:15432:[::1]:5432"));
        assert!(!args.iter().any(|a| a.contains("StrictHostKeyChecking=no")));
    }
}
