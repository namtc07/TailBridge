use crate::models::{BinaryOverrides, DetectedBinaries};
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Apply platform-specific hidden console flags so GUI apps never flash a terminal window.
pub fn configure_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Apply hidden console flags for std::process::Command.
pub fn configure_std_command(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn candidate_paths(name: &str) -> Vec<&'static str> {
    match name {
        "tailscale" => {
            #[cfg(target_os = "macos")]
            {
                vec![
                    "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
                    "/opt/homebrew/bin/tailscale",
                    "/usr/local/bin/tailscale",
                    "/usr/bin/tailscale",
                ]
            }
            #[cfg(target_os = "linux")]
            {
                vec![
                    "/usr/bin/tailscale",
                    "/usr/local/bin/tailscale",
                    "/snap/bin/tailscale",
                ]
            }
            #[cfg(target_os = "windows")]
            {
                vec![
                    r"C:\Program Files\Tailscale\tailscale.exe",
                    r"C:\Program Files (x86)\Tailscale\tailscale.exe",
                ]
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
            {
                vec![]
            }
        }
        "ssh" => {
            #[cfg(target_os = "macos")]
            {
                vec!["/usr/bin/ssh", "/opt/homebrew/bin/ssh", "/usr/local/bin/ssh"]
            }
            #[cfg(target_os = "linux")]
            {
                vec!["/usr/bin/ssh", "/usr/local/bin/ssh"]
            }
            #[cfg(target_os = "windows")]
            {
                vec![
                    r"C:\Windows\System32\OpenSSH\ssh.exe",
                    r"C:\Program Files\Git\usr\bin\ssh.exe",
                ]
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
            {
                vec![]
            }
        }
        "rsync" => {
            #[cfg(target_os = "macos")]
            {
                vec![
                    "/opt/homebrew/bin/rsync",
                    "/usr/local/bin/rsync",
                    "/usr/bin/rsync",
                ]
            }
            #[cfg(target_os = "linux")]
            {
                vec!["/usr/bin/rsync", "/usr/local/bin/rsync"]
            }
            #[cfg(target_os = "windows")]
            {
                vec![
                    r"C:\Program Files\Git\usr\bin\rsync.exe",
                    r"C:\msys64\usr\bin\rsync.exe",
                ]
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
            {
                vec![]
            }
        }
        "scp" => {
            #[cfg(target_os = "macos")]
            {
                vec!["/usr/bin/scp", "/opt/homebrew/bin/scp", "/usr/local/bin/scp"]
            }
            #[cfg(target_os = "linux")]
            {
                vec!["/usr/bin/scp", "/usr/local/bin/scp"]
            }
            #[cfg(target_os = "windows")]
            {
                vec![
                    r"C:\Windows\System32\OpenSSH\scp.exe",
                    r"C:\Program Files\Git\usr\bin\scp.exe",
                ]
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
            {
                vec![]
            }
        }
        _ => vec![],
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    #[cfg(windows)]
    let exe_names = vec![format!("{name}.exe"), name.to_string()];
    #[cfg(not(windows))]
    let exe_names = vec![name.to_string()];

    for dir in std::env::split_paths(&path_var) {
        for exe in &exe_names {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Resolve a binary path using explicit override first, then well-known OS locations, then $PATH.
pub fn resolve_binary(name: &str, override_path: Option<&str>) -> Option<PathBuf> {
    if let Some(ov) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(ov);
        if p.is_file() {
            return Some(p);
        }
        // Still allow bare command name override present in PATH
        if let Some(found) = find_in_path(ov) {
            return Some(found);
        }
    }

    for path_str in candidate_paths(name) {
        let p = Path::new(path_str);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }

    find_in_path(name)
}

pub fn detect_binaries(overrides: &BinaryOverrides) -> DetectedBinaries {
    DetectedBinaries {
        tailscale: resolve_binary("tailscale", overrides.tailscale.as_deref())
            .map(|p| p.to_string_lossy().into_owned()),
        ssh: resolve_binary("ssh", overrides.ssh.as_deref())
            .map(|p| p.to_string_lossy().into_owned()),
        rsync: resolve_binary("rsync", overrides.rsync.as_deref())
            .map(|p| p.to_string_lossy().into_owned()),
        scp: resolve_binary("scp", overrides.scp.as_deref())
            .map(|p| p.to_string_lossy().into_owned()),
    }
}

/// Default directory for TailBridge config/cache/control sockets.
pub fn default_config_dir() -> PathBuf {
    if let Some(dir) = dirs::config_dir() {
        dir.join("TailBridge")
    } else {
        PathBuf::from(".tailbridge")
    }
}

/// Control socket directory (non-Windows). Short path keeps Unix socket length well below 104 bytes on macOS.
#[cfg(not(target_os = "windows"))]
pub fn control_socket_dir() -> PathBuf {
    std::env::temp_dir().join("tb-ctl")
}

#[cfg(not(target_os = "windows"))]
pub fn control_socket_path(node_id: &str, user: &str, port: u16) -> PathBuf {
    let safe_id: String = node_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(16)
        .collect();
    let safe_user: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(12)
        .collect();
    control_socket_dir().join(format!("{safe_id}-{safe_user}-{port}.sock"))
}

pub fn is_valid_hostname_or_ip(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.chars().any(char::is_whitespace)
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
}
