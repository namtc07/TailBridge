use crate::models::{
    BinaryOverrides, ClipboardRequest, CoreError, CoreResult, NodeConfig, TailscalePeer,
    TransferProgressEvent, TransferResult,
};
use crate::platform::{configure_command, resolve_binary};
use crate::ssh::{is_host_key_error, posix_single_quote, run_ssh_command, ssh_destination};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

/// Build safe rsync argument array (no shell concatenation, safe for Vietnamese names & spaces).
pub fn build_rsync_args(
    local_paths: &[String],
    dest: &str,
    remote_dir: &str,
    ssh_port: u16,
) -> Vec<String> {
    let mut args = vec![
        "-ah".to_string(),
        "--exclude=.DS_Store".to_string(),
        "--progress".to_string(),
        "-e".to_string(),
        format!("ssh -o BatchMode=yes -o ConnectTimeout=3 -p {ssh_port}"),
    ];
    for p in local_paths {
        args.push(p.clone());
    }
    let trimmed_dir = remote_dir.trim_end_matches('/');
    args.push(format!("{dest}:{trimmed_dir}/"));
    args
}

/// Build safe scp argument array as fallback when rsync is unavailable locally or remotely.
pub fn build_scp_args(
    local_paths: &[String],
    dest: &str,
    remote_dir: &str,
    ssh_port: u16,
) -> Vec<String> {
    let mut args = vec![
        "-r".to_string(),
        "-P".to_string(),
        ssh_port.to_string(),
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ConnectTimeout=3".to_string(),
    ];
    for p in local_paths {
        args.push(p.clone());
    }
    let trimmed_dir = remote_dir.trim_end_matches('/');
    args.push(format!("{dest}:{trimmed_dir}/"));
    args
}

fn parse_rsync_percent(line: &str) -> Option<u8> {
    for tok in line.split_whitespace() {
        if let Some(num) = tok.strip_suffix('%') {
            if let Ok(val) = num.parse::<u8>() {
                return Some(val.min(100));
            }
        }
    }
    None
}

fn file_display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

pub async fn send_files_with_progress<F>(
    peer: &TailscalePeer,
    cfg: &NodeConfig,
    overrides: &BinaryOverrides,
    local_paths: &[String],
    remote_dir_override: Option<&str>,
    mut on_progress: F,
) -> CoreResult<TransferResult>
where
    F: FnMut(TransferProgressEvent) + Send,
{
    if !peer.online {
        return Err(CoreError::node_offline(&peer.hostname));
    }
    if local_paths.is_empty() {
        return Err(CoreError::new("INVALID_INPUT", "Chưa có file hoặc thư mục nào để gửi."));
    }
    let dest = ssh_destination(peer, cfg)?;
    let remote_dir = remote_dir_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.remote_dir);
    let transfer_id = uuid::Uuid::new_v4().to_string();

    // Ensure remote directory exists on POSIX hosts (skip silently on Windows PowerShell).
    if !peer.os.to_lowercase().contains("windows") {
        let mkdir_cmd = format!("mkdir -p -- {}", posix_single_quote(remote_dir));
        let _ = run_ssh_command(
            peer,
            cfg,
            overrides.ssh.as_deref(),
            &mkdir_cmd,
            Duration::from_secs(6),
        )
        .await;
    }

    let first_name = if local_paths.len() == 1 {
        file_display_name(&local_paths[0])
    } else {
        format!("{} mục", local_paths.len())
    };

    let rsync_bin = resolve_binary("rsync", overrides.rsync.as_deref());
    let scp_bin = resolve_binary("scp", overrides.scp.as_deref());

    let host = peer.preferred_host().unwrap_or(&peer.hostname);
    let remote_paths: Vec<String> = local_paths
        .iter()
        .map(|p| {
            let trimmed = remote_dir.trim_end_matches('/');
            format!("{trimmed}/{}", file_display_name(p))
        })
        .collect();

    if let Some(bin) = rsync_bin {
        on_progress(TransferProgressEvent {
            transfer_id: transfer_id.clone(),
            node_id: peer.id.clone(),
            file_name: first_name.clone(),
            percent: 5,
            status: "running".to_string(),
            method: "rsync".to_string(),
            remote_path: None,
            message: Some("Đang đồng bộ bằng rsync…".to_string()),
        });

        let args = build_rsync_args(local_paths, &dest, remote_dir, cfg.ssh_port);
        let mut cmd = Command::new(bin);
        cmd.args(&args);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        configure_command(&mut cmd);

        if let Ok(mut child) = cmd.spawn() {
            let mut last_pct: u8 = 5;
            if let Some(stdout) = child.stdout.take() {
                let mut reader = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if let Some(pct) = parse_rsync_percent(&line) {
                        if pct != last_pct {
                            last_pct = pct;
                            on_progress(TransferProgressEvent {
                                transfer_id: transfer_id.clone(),
                                node_id: peer.id.clone(),
                                file_name: first_name.clone(),
                                percent: pct,
                                status: "running".to_string(),
                                method: "rsync".to_string(),
                                remote_path: None,
                                message: None,
                            });
                        }
                    }
                }
            }
            let status = child.wait().await.map_err(|e| {
                CoreError::new("TRANSFER_FAILED", format!("Lỗi tiến trình rsync: {e}"))
            })?;
            if status.success() {
                on_progress(TransferProgressEvent {
                    transfer_id: transfer_id.clone(),
                    node_id: peer.id.clone(),
                    file_name: first_name,
                    percent: 100,
                    status: "done".to_string(),
                    method: "rsync".to_string(),
                    remote_path: remote_paths.first().cloned(),
                    message: Some("Đã gửi xong qua rsync.".to_string()),
                });
                return Ok(TransferResult {
                    transfer_id,
                    node_id: peer.id.clone(),
                    method: "rsync".to_string(),
                    remote_paths,
                    bytes_hint: None,
                });
            }
            let mut stderr = String::new();
            if let Some(mut err_pipe) = child.stderr.take() {
                use tokio::io::AsyncReadExt;
                let _ = err_pipe.read_to_string(&mut stderr).await;
            }
            if is_host_key_error(&stderr) {
                return Err(CoreError::host_key_untrusted(host, cfg.ssh_port));
            }
            // Fall through to scp if remote host lacks rsync.
        }
    }

    let scp = scp_bin.ok_or_else(|| {
        CoreError::new(
            "TRANSFER_FAILED",
            "Không tìm thấy cả `rsync` lẫn `scp` trên máy.",
        )
        .with_hint("Hãy cài OpenSSH Client hoặc cấu hình đường dẫn binary trong Settings.")
    })?;

    on_progress(TransferProgressEvent {
        transfer_id: transfer_id.clone(),
        node_id: peer.id.clone(),
        file_name: first_name.clone(),
        percent: 15,
        status: "running".to_string(),
        method: "scp".to_string(),
        remote_path: None,
        message: Some("Đang gửi dự phòng bằng scp…".to_string()),
    });

    let args = build_scp_args(local_paths, &dest, remote_dir, cfg.ssh_port);
    let mut cmd = Command::new(scp);
    cmd.args(&args);
    configure_command(&mut cmd);

    let output = tokio::time::timeout(Duration::from_secs(300), cmd.output())
        .await
        .map_err(|_| {
            CoreError::new("TRANSFER_FAILED", "Gửi file qua scp quá thời gian chờ.")
        })?
        .map_err(|e| CoreError::new("TRANSFER_FAILED", format!("Không chạy được scp: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if is_host_key_error(&stderr) {
            return Err(CoreError::host_key_untrusted(host, cfg.ssh_port));
        }
        on_progress(TransferProgressEvent {
            transfer_id: transfer_id.clone(),
            node_id: peer.id.clone(),
            file_name: first_name,
            percent: 0,
            status: "error".to_string(),
            method: "scp".to_string(),
            remote_path: None,
            message: Some(stderr.clone()),
        });
        return Err(CoreError::new(
            "TRANSFER_FAILED",
            if stderr.is_empty() {
                "Gửi file qua scp thất bại.".to_string()
            } else {
                format!("scp lỗi: {stderr}")
            },
        ));
    }

    on_progress(TransferProgressEvent {
        transfer_id: transfer_id.clone(),
        node_id: peer.id.clone(),
        file_name: first_name,
        percent: 100,
        status: "done".to_string(),
        method: "scp".to_string(),
        remote_path: remote_paths.first().cloned(),
        message: Some("Đã gửi xong qua scp.".to_string()),
    });

    Ok(TransferResult {
        transfer_id,
        node_id: peer.id.clone(),
        method: "scp".to_string(),
        remote_paths,
        bytes_hint: None,
    })
}

/// Write clipboard text or base64 image payload to a temp file and transfer it via rsync/scp.
pub async fn send_clipboard_with_progress<F>(
    peer: &TailscalePeer,
    cfg: &NodeConfig,
    overrides: &BinaryOverrides,
    req: &ClipboardRequest,
    on_progress: F,
) -> CoreResult<TransferResult>
where
    F: FnMut(TransferProgressEvent) + Send,
{
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let (file_name, bytes) = if let Some(text) = req.text.as_deref() {
        let name = req
            .filename_hint
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("clipboard-{ts}.txt"));
        (name, text.as_bytes().to_vec())
    } else if let Some(b64) = req.image_base64.as_deref() {
        let cleaned = b64.split(',').next_back().unwrap_or(b64).trim();
        let decoded = decode_base64(cleaned).map_err(|_| {
            CoreError::new("INVALID_INPUT", "Dữ liệu ảnh clipboard không hợp lệ.")
        })?;
        let name = req
            .filename_hint
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("clipboard-{ts}.png"));
        (name, decoded)
    } else {
        return Err(CoreError::new(
            "INVALID_INPUT",
            "Clipboard trống — chưa có văn bản hoặc ảnh để gửi.",
        ));
    };

    let tmp_dir = std::env::temp_dir().join("tailbridge-clipboard");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| {
        CoreError::new("TRANSFER_FAILED", format!("Không tạo được thư mục tạm: {e}"))
    })?;
    let safe_name: String = file_name
        .chars()
        .filter(|c| *c != '/' && *c != '\\' && *c != '\0')
        .collect();
    let tmp_path: PathBuf = tmp_dir.join(safe_name);
    std::fs::write(&tmp_path, &bytes).map_err(|e| {
        CoreError::new("TRANSFER_FAILED", format!("Không ghi được file clipboard tạm: {e}"))
    })?;

    let paths = vec![tmp_path.to_string_lossy().into_owned()];
    let res = send_files_with_progress(
        peer,
        cfg,
        overrides,
        &paths,
        req.remote_dir.as_deref(),
        on_progress,
    )
    .await;
    let _ = std::fs::remove_file(&tmp_path);
    res
}

fn decode_base64(input: &str) -> Result<Vec<u8>, ()> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return Err(()),
        };
        buf = (buf << 6) | val as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_vietnamese_and_spaced_filenames_safely() {
        let paths = vec![
            "/Users/nam/Tài liệu/báo cáo cuối năm (2026).pdf".to_string(),
            "/Users/nam/Ảnh chụp màn hình 01.png".to_string(),
        ];
        let rsync_args = build_rsync_args(&paths, "nam@100.64.0.10", "~/Thư mục nhận", 22);
        assert!(rsync_args.contains(&"-ah".to_string()));
        assert!(rsync_args.contains(&"--exclude=.DS_Store".to_string()));
        assert!(rsync_args.contains(&paths[0]));
        assert!(rsync_args.contains(&paths[1]));
        assert_eq!(rsync_args.last().unwrap(), "nam@100.64.0.10:~/Thư mục nhận/");

        let scp_args = build_scp_args(&paths, "u0_a123@100.64.0.11", "~/storage/downloads", 8022);
        assert!(scp_args.contains(&"8022".to_string()));
        assert!(scp_args.contains(&paths[0]));
        assert_eq!(scp_args.last().unwrap(), "u0_a123@100.64.0.11:~/storage/downloads/");
    }

    #[test]
    fn parses_rsync_percentage_output() {
        assert_eq!(parse_rsync_percent("      1,234,567  64%   12.3MB/s    0:00:02"), Some(64));
        assert_eq!(parse_rsync_percent("      5,000,000 100%   25.1MB/s    0:00:00 (xfr#1)"), Some(100));
        assert_eq!(parse_rsync_percent("sending incremental file list"), None);
    }

    #[test]
    fn decodes_base64_payload() {
        assert_eq!(decode_base64("SGVsbG8=").unwrap(), b"Hello");
    }
}
