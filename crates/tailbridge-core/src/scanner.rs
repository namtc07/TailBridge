use crate::models::{
    now_rfc3339, CoreResult, DiffStatus, DiscoveredService, IpVersion, NodeConfig, ScanResult,
    ServiceCategory, ServiceExposure, TailscalePeer, TunnelConfig,
};
use crate::ssh::{run_ssh_command, DEFAULT_SSH_TIMEOUT_SECS};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::TcpListener;
use std::time::Duration;

/// Common ports to probe quickly inside Termux when `ss`/`netstat` are restricted by SELinux.
pub const TERMUX_PROBE_PORTS: &[u16] = &[
    80, 443, 554, 1883, 3000, 3001, 4200, 5000, 5173, 5432, 6379, 8000, 8022, 8080, 8081, 8443,
    8554, 8888, 9000, 11434,
];

/// Single-shot multi-OS discovery script with explicit section markers.
pub fn build_scan_script() -> String {
    let probe_ports = TERMUX_PROBE_PORTS
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(" ");

    format!(
        "echo '---OS---'; \
         if [ -n \"$TERMUX_VERSION\" ] || [ -d /data/data/com.termux/files/usr ]; then echo 'TERMUX=1'; else echo 'TERMUX=0'; fi; \
         uname -s 2>/dev/null || echo 'Unknown'; \
         echo '---SS---'; \
         ss -tlnpH 2>/dev/null || netstat -tlnp 2>/dev/null || true; \
         echo '---DOCKER---'; \
         if command -v docker >/dev/null 2>&1; then docker ps --format '{{{{.Names}}}}\\t{{{{.Image}}}}\\t{{{{.Ports}}}}' 2>/dev/null || true; fi; \
         echo '---LSOF---'; \
         if [ \"$(uname -s 2>/dev/null)\" = 'Darwin' ] && command -v lsof >/dev/null 2>&1; then lsof -nP -iTCP -sTCP:LISTEN 2>/dev/null || true; fi; \
         echo '---NETSTAT_WIN---'; \
         if command -v netstat >/dev/null 2>&1; then netstat -ano -p TCP 2>/dev/null | grep -i LISTENING || true; fi; \
         echo '---PS---'; \
         ps -ef 2>/dev/null || ps aux 2>/dev/null || true; \
         echo '---PROBE---'; \
         if [ -n \"$TERMUX_VERSION\" ] || [ -d /data/data/com.termux/files/usr ]; then \
           for p in {probe_ports}; do \
             if command -v nc >/dev/null 2>&1; then \
               nc -z -w 1 127.0.0.1 $p >/dev/null 2>&1 && echo \"OPEN:$p\"; \
             elif command -v python3 >/dev/null 2>&1; then \
               python3 -c \"import socket;s=socket.socket();s.settimeout(0.18);r=s.connect_ex(('127.0.0.1',$p));s.close();print('OPEN:$p') if r==0 else None\" 2>/dev/null || true; \
             fi; \
           done; \
         fi"
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawListeningEntry {
    pub bind_address: String,
    pub port: u16,
    pub ip_version: IpVersion,
    pub process_name: Option<String>,
    pub container_name: Option<String>,
    pub container_image: Option<String>,
    pub from_docker: bool,
}

/// Split address and port from the LAST colon so IPv6 literals like `[::1]:5432`, `[::]:8080`, `*:3000` work accurately.
pub fn split_host_port(addr: &str) -> Option<(String, u16, IpVersion)> {
    let trimmed = addr.trim();
    if trimmed.is_empty() {
        return None;
    }
    let idx = trimmed.rfind(':')?;
    let host_part = &trimmed[..idx];
    let port_part = &trimmed[idx + 1..];
    let port = port_part.parse::<u16>().ok()?;
    if port == 0 {
        return None;
    }

    let cleaned_host = host_part
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split('%')
        .next()
        .unwrap_or("")
        .to_string();

    let ip_version = if cleaned_host.contains(':') || host_part.starts_with('[') {
        IpVersion::V6
    } else {
        IpVersion::V4
    };

    Some((cleaned_host, port, ip_version))
}

fn tunnel_target_for_bind(bind_address: &str, ip_version: IpVersion) -> String {
    match bind_address {
        "::1" => "[::1]".to_string(),
        "127.0.0.1" | "0.0.0.0" | "*" | "::" | "" => {
            if ip_version == IpVersion::V6 && bind_address == "::1" {
                "[::1]".to_string()
            } else {
                "127.0.0.1".to_string()
            }
        }
        other => {
            if ip_version == IpVersion::V6 {
                format!("[{other}]")
            } else {
                other.to_string()
            }
        }
    }
}

fn extract_ss_processes(tail: &str) -> Option<String> {
    let mut names = Vec::new();
    let mut rest = tail;
    while let Some(pos) = rest.find("(\"") {
        let after = &rest[pos + 2..];
        if let Some(end) = after.find('"') {
            let name = &after[..end];
            if !name.is_empty() && !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    if names.is_empty() {
        None
    } else {
        Some(names.join(","))
    }
}

/// Parse `ss -tlnpH` output (supports IPv4, `[::1]:port`, `[::]:port`, `*:port`, multi-process entries).
pub fn parse_ss_output(text: &str) -> Vec<RawListeningEntry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("State") || trimmed.starts_with("Netid") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        // Format of `ss -tlnpH`:
        // LISTEN 0 4096 127.0.0.1:5432 0.0.0.0:* users:(("postgres",pid=123,fd=5))
        if cols.len() < 4 || !cols[0].eq_ignore_ascii_case("LISTEN") {
            continue;
        }
        let Some((bind_address, port, ip_version)) = split_host_port(cols[3]) else {
            continue;
        };
        let proc_tail = if cols.len() >= 6 {
            cols[5..].join(" ")
        } else {
            String::new()
        };
        let process_name = extract_ss_processes(&proc_tail);
        entries.push(RawListeningEntry {
            bind_address,
            port,
            ip_version,
            process_name,
            container_name: None,
            container_image: None,
            from_docker: false,
        });
    }
    entries
}

/// Parse `docker ps --format '{{.Names}}\t{{.Image}}\t{{.Ports}}'`.
/// Only keeps published host ports containing `->` (ignores internal-only container ports).
pub fn parse_docker_ps(text: &str) -> Vec<RawListeningEntry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let container_name = parts[0].trim().to_string();
        let container_image = parts[1].trim().to_string();
        let ports_field = parts[2];

        for mapping in ports_field.split(',') {
            let m = mapping.trim();
            if !m.contains("->") {
                continue;
            }
            let Some((host_side, _container_side)) = m.split_once("->") else {
                continue;
            };
            // Only TCP mappings for SSH forwarding
            if _container_side.to_lowercase().contains("/udp")
                && !_container_side.to_lowercase().contains("/tcp")
            {
                continue;
            }
            let Some((bind_address, port, ip_version)) = split_host_port(host_side) else {
                continue;
            };
            entries.push(RawListeningEntry {
                bind_address,
                port,
                ip_version,
                process_name: Some("docker".to_string()),
                container_name: Some(container_name.clone()),
                container_image: Some(container_image.clone()),
                from_docker: true,
            });
        }
    }
    entries
}

/// Parse macOS `lsof -nP -iTCP -sTCP:LISTEN` output.
pub fn parse_lsof_output(text: &str) -> Vec<RawListeningEntry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("COMMAND") {
            continue;
        }
        if !trimmed.contains("(LISTEN)") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 9 {
            continue;
        }
        let process_name = cols[0].replace("\\x20", " ");
        // Usually cols[8] is the address, immediately before "(LISTEN)"
        let addr_col = cols
            .iter()
            .position(|c| *c == "(LISTEN)")
            .and_then(|idx| idx.checked_sub(1))
            .map(|idx| cols[idx])
            .unwrap_or(cols[8]);
        let Some((bind_address, port, ip_version)) = split_host_port(addr_col) else {
            continue;
        };
        entries.push(RawListeningEntry {
            bind_address,
            port,
            ip_version,
            process_name: Some(process_name),
            container_name: None,
            container_image: None,
            from_docker: false,
        });
    }
    entries
}

/// Parse Windows `netstat -ano -p TCP` filtered to LISTENING lines.
pub fn parse_netstat_windows(text: &str) -> Vec<RawListeningEntry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.to_uppercase().contains("LISTENING") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 4 || !cols[0].eq_ignore_ascii_case("TCP") {
            continue;
        }
        let Some((bind_address, port, ip_version)) = split_host_port(cols[1]) else {
            continue;
        };
        let pid_label = cols
            .get(4)
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
            .map(|pid| format!("pid:{pid}"));
        entries.push(RawListeningEntry {
            bind_address,
            port,
            ip_version,
            process_name: pid_label,
            container_name: None,
            container_image: None,
            from_docker: false,
        });
    }
    entries
}

fn extract_port_flag(line: &str) -> Option<u16> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        if *tok == "--port" || *tok == "-p" {
            if let Some(next) = tokens.get(i + 1) {
                if let Ok(port) = next.parse::<u16>() {
                    if port > 0 {
                        return Some(port);
                    }
                }
            }
        } else if let Some(val) = tok.strip_prefix("--port=") {
            if let Ok(port) = val.parse::<u16>() {
                if port > 0 {
                    return Some(port);
                }
            }
        }
    }
    None
}

/// Parse Termux `ps -ef` lines for familiar server binaries and optional `--port`/`-p` flags.
pub fn parse_termux_ps(text: &str) -> Vec<RawListeningEntry> {
    const KNOWN: &[(&str, u16)] = &[
        ("llama-server", 8080),
        ("sshd", 8022),
        ("nginx", 8080),
        ("ffmpeg", 8554),
        ("node", 3000),
        ("python", 8000),
    ];

    let mut entries = Vec::new();
    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.contains("grep") || lower.contains("echo '---") {
            continue;
        }
        for (proc_name, default_port) in KNOWN {
            if lower.contains(proc_name) {
                let port = extract_port_flag(line).unwrap_or(*default_port);
                entries.push(RawListeningEntry {
                    bind_address: "127.0.0.1".to_string(),
                    port,
                    ip_version: IpVersion::V4,
                    process_name: Some((*proc_name).to_string()),
                    container_name: None,
                    container_image: None,
                    from_docker: false,
                });
                break;
            }
        }
    }
    entries
}

pub fn parse_probe_lines(text: &str) -> Vec<u16> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("OPEN:"))
        .filter_map(|p| p.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
        .collect()
}

/// Classify well-known ports into human-readable label and service category.
pub fn classify_service(port: u16, process: Option<&str>, container: Option<&str>) -> (String, ServiceCategory) {
    if let Some(cname) = container.filter(|s| !s.is_empty()) {
        let cat = match port {
            5432 | 3306 | 27017 | 6379 | 1433 => ServiceCategory::TcpDb,
            554 | 8554 => ServiceCategory::TcpStream,
            22 | 8022 | 53 | 631 | 5353 => ServiceCategory::System,
            _ => ServiceCategory::Http,
        };
        return (cname.to_string(), cat);
    }

    let proc_lower = process.unwrap_or("").to_lowercase();
    if proc_lower.contains("llama-server") {
        return ("Llama Server".to_string(), ServiceCategory::Http);
    }
    if proc_lower.contains("ffmpeg") || proc_lower.contains("mediamtx") {
        return ("RTSP Stream".to_string(), ServiceCategory::TcpStream);
    }

    match port {
        5432 => ("PostgreSQL".to_string(), ServiceCategory::TcpDb),
        3306 => ("MySQL / MariaDB".to_string(), ServiceCategory::TcpDb),
        27017 => ("MongoDB".to_string(), ServiceCategory::TcpDb),
        6379 => ("Redis".to_string(), ServiceCategory::TcpDb),
        3000 => ("Web / Dev Server".to_string(), ServiceCategory::Http),
        5173 => ("Vite Dev Server".to_string(), ServiceCategory::Http),
        4200 => ("Angular Dev Server".to_string(), ServiceCategory::Http),
        8000 => ("API / Python Web".to_string(), ServiceCategory::Http),
        8080 => ("HTTP / API Server".to_string(), ServiceCategory::Http),
        8081 => ("HTTP Alt / Proxy".to_string(), ServiceCategory::Http),
        11434 => ("Ollama LLM API".to_string(), ServiceCategory::Http),
        554 | 8554 => ("RTSP Video Stream".to_string(), ServiceCategory::TcpStream),
        9000 => ("Admin / Portainer".to_string(), ServiceCategory::Http),
        9443 => ("Admin HTTPS".to_string(), ServiceCategory::Http),
        3001 => ("Dashboard / Uptime".to_string(), ServiceCategory::Http),
        22 | 8022 => ("SSH Server".to_string(), ServiceCategory::System),
        53 => ("DNS".to_string(), ServiceCategory::System),
        631 => ("CUPS Printing".to_string(), ServiceCategory::System),
        5353 => ("mDNS".to_string(), ServiceCategory::System),
        80 => ("HTTP".to_string(), ServiceCategory::Http),
        443 | 8443 => ("HTTPS".to_string(), ServiceCategory::Http),
        _ => {
            if let Some(p) = process.filter(|s| !s.is_empty()) {
                (p.to_string(), ServiceCategory::Http)
            } else {
                (format!("Service :{port}"), ServiceCategory::TcpStream)
            }
        }
    }
}

pub fn classify_exposure(port: u16, bind_address: &str) -> ServiceExposure {
    if matches!(port, 22 | 8022 | 53 | 631 | 5353) {
        return ServiceExposure::System;
    }
    match bind_address {
        "127.0.0.1" | "::1" => ServiceExposure::Loopback,
        b if b.starts_with("127.") => ServiceExposure::Loopback,
        _ => ServiceExposure::Direct,
    }
}

pub fn is_ephemeral_noise(port: u16, from_docker: bool, pinned_ports: &HashSet<u16>) -> bool {
    port >= 32768 && !from_docker && !pinned_ports.contains(&port)
}

pub fn is_local_port_available(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// Suggest an unused local port checking both configured tunnels and actual TCP bind availability.
pub fn suggest_local_port(remote_port: u16, used_ports: &HashSet<u16>) -> u16 {
    if !used_ports.contains(&remote_port) && is_local_port_available(remote_port) {
        return remote_port;
    }
    let prefixed = if remote_port < 10_000 {
        10_000u32 + remote_port as u32
    } else if remote_port < 55_000 {
        10_000u32 + remote_port as u32
    } else {
        40_000u32 + (remote_port % 10_000) as u32
    };
    let start = prefixed.min(65_000) as u16;
    for candidate in start..=65_500 {
        if !used_ports.contains(&candidate) && is_local_port_available(candidate) {
            return candidate;
        }
    }
    for candidate in 10_240..=65_500 {
        if !used_ports.contains(&candidate) && is_local_port_available(candidate) {
            return candidate;
        }
    }
    remote_port
}

fn split_sections(output: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut current: Option<String> = None;
    let mut buf = String::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("---") && trimmed.ends_with("---") && trimmed.len() > 6 {
            if let Some(k) = current.take() {
                map.insert(k, buf.trim().to_string());
                buf.clear();
            }
            current = Some(trimmed[3..trimmed.len() - 3].to_string());
        } else if current.is_some() {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    if let Some(k) = current {
        map.insert(k, buf.trim().to_string());
    }
    map
}

fn open_url_for(
    peer_host: Option<&str>,
    exposure: ServiceExposure,
    category: ServiceCategory,
    port: u16,
    suggested_local_port: u16,
) -> Option<String> {
    if category != ServiceCategory::Http {
        return None;
    }
    let scheme = if matches!(port, 443 | 8443 | 9443) {
        "https"
    } else {
        "http"
    };
    match exposure {
        ServiceExposure::Direct => peer_host.map(|h| format!("{scheme}://{h}:{port}")),
        ServiceExposure::Loopback => Some(format!("http://127.0.0.1:{suggested_local_port}")),
        ServiceExposure::System => None,
    }
}

/// Merge parsed listening entries, apply classifier, noise filter, port picker, and snapshot diff.
pub fn assemble_scan_result(
    node_id: &str,
    peer_host: Option<&str>,
    detected_os: &str,
    is_termux: bool,
    source: &str,
    raw_entries: Vec<RawListeningEntry>,
    warnings: Vec<String>,
    previous_snapshot: &[DiscoveredService],
    existing_tunnels: &[TunnelConfig],
) -> ScanResult {
    let mut used_ports: HashSet<u16> = existing_tunnels.iter().map(|t| t.local_port).collect();
    let configured_remote_ports: HashSet<u16> = existing_tunnels
        .iter()
        .filter(|t| t.node_id == node_id)
        .map(|t| t.remote_port)
        .collect();
    let pinned_ports = configured_remote_ports.clone();

    // Deduplicate by (port, normalized_bind), preferring Docker entries because they carry container metadata.
    let mut dedup: BTreeMap<(u16, String), RawListeningEntry> = BTreeMap::new();
    for entry in raw_entries {
        let key = (entry.port, entry.bind_address.clone());
        match dedup.get_mut(&key) {
            Some(existing) => {
                if entry.from_docker {
                    existing.container_name = entry.container_name.clone();
                    existing.container_image = entry.container_image.clone();
                    existing.from_docker = true;
                }
                if existing.process_name.is_none() && entry.process_name.is_some() {
                    existing.process_name = entry.process_name.clone();
                }
            }
            None => {
                dedup.insert(key, entry);
            }
        }
    }

    let prev_keys: HashSet<&str> = previous_snapshot
        .iter()
        .filter(|s| s.diff_status != DiffStatus::Gone)
        .map(|s| s.key.as_str())
        .collect();
    let has_prev = !previous_snapshot.is_empty();

    let mut services = Vec::new();
    let mut current_keys = HashSet::new();

    for entry in dedup.into_values() {
        let key = format!("{}:{}", entry.bind_address, entry.port);
        current_keys.insert(key.clone());

        let (label, category) = classify_service(
            entry.port,
            entry.process_name.as_deref(),
            entry.container_name.as_deref(),
        );
        let exposure = classify_exposure(entry.port, &entry.bind_address);
        let is_noise = is_ephemeral_noise(entry.port, entry.from_docker, &pinned_ports);
        let diff_status = if configured_remote_ports.contains(&entry.port) {
            DiffStatus::Configured
        } else if has_prev && !prev_keys.contains(key.as_str()) {
            DiffStatus::New
        } else {
            DiffStatus::Unchanged
        };

        let suggested_local_port = if is_noise {
            entry.port
        } else {
            let p = suggest_local_port(entry.port, &used_ports);
            used_ports.insert(p);
            p
        };

        let tunnel_target_host = tunnel_target_for_bind(&entry.bind_address, entry.ip_version);
        let open_url = open_url_for(peer_host, exposure, category, entry.port, suggested_local_port);

        services.push(DiscoveredService {
            key,
            port: entry.port,
            bind_address: entry.bind_address,
            ip_version: entry.ip_version,
            tunnel_target_host,
            process_name: entry.process_name,
            container_name: entry.container_name,
            container_image: entry.container_image,
            label,
            category,
            exposure,
            is_noise,
            diff_status,
            suggested_local_port,
            open_url,
        });
    }

    // Append ports that existed in the previous snapshot and are now gone.
    for prev in previous_snapshot {
        if prev.diff_status == DiffStatus::Gone {
            continue;
        }
        if !current_keys.contains(&prev.key) && !prev.is_noise {
            let mut gone = prev.clone();
            gone.diff_status = DiffStatus::Gone;
            services.push(gone);
        }
    }

    services.sort_by(|a, b| {
        let exp_rank = |e: ServiceExposure| match e {
            ServiceExposure::Loopback => 0,
            ServiceExposure::Direct => 1,
            ServiceExposure::System => 2,
        };
        exp_rank(a.exposure)
            .cmp(&exp_rank(b.exposure))
            .then_with(|| a.is_noise.cmp(&b.is_noise))
            .then_with(|| a.port.cmp(&b.port))
    });

    ScanResult {
        node_id: node_id.to_string(),
        detected_os: detected_os.to_string(),
        is_termux,
        scanned_at: now_rfc3339(),
        services,
        warnings,
        source: source.to_string(),
    }
}

pub fn parse_scan_output(
    node_id: &str,
    peer_host: Option<&str>,
    raw_output: &str,
    previous_snapshot: &[DiscoveredService],
    existing_tunnels: &[TunnelConfig],
) -> ScanResult {
    let sections = split_sections(raw_output);
    let os_sec = sections.get("OS").map(String::as_str).unwrap_or("");
    let is_termux = os_sec.contains("TERMUX=1");
    let detected_os = os_sec
        .lines()
        .find(|l| !l.starts_with("TERMUX=") && !l.trim().is_empty())
        .unwrap_or("Linux")
        .trim()
        .to_string();

    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut source_parts = Vec::new();

    if detected_os.eq_ignore_ascii_case("Darwin") {
        let lsof_text = sections.get("LSOF").map(String::as_str).unwrap_or("");
        entries.extend(parse_lsof_output(lsof_text));
        source_parts.push("lsof");
    } else if detected_os.to_lowercase().contains("windows")
        || detected_os.to_lowercase().contains("mingw")
        || detected_os.to_lowercase().contains("msys")
    {
        let ns = sections
            .get("NETSTAT_WIN")
            .map(String::as_str)
            .unwrap_or("");
        entries.extend(parse_netstat_windows(ns));
        source_parts.push("netstat");
    } else {
        let ss_text = sections.get("SS").map(String::as_str).unwrap_or("");
        let ss_entries = parse_ss_output(ss_text);
        if !ss_entries.is_empty() {
            entries.extend(ss_entries);
            source_parts.push("ss");
        }
        let docker_text = sections.get("DOCKER").map(String::as_str).unwrap_or("");
        let docker_entries = parse_docker_ps(docker_text);
        if !docker_entries.is_empty() {
            entries.extend(docker_entries);
            source_parts.push("docker");
        }

        if is_termux && entries.is_empty() {
            warnings.push(
                "Termux hạn chế `ss`/`netstat` (SELinux). Đã chuyển sang fallback đọc `ps -ef` và probe TCP cục bộ."
                    .to_string(),
            );
            let ps_text = sections.get("PS").map(String::as_str).unwrap_or("");
            entries.extend(parse_termux_ps(ps_text));
            let probe_text = sections.get("PROBE").map(String::as_str).unwrap_or("");
            for port in parse_probe_lines(probe_text) {
                entries.push(RawListeningEntry {
                    bind_address: "127.0.0.1".to_string(),
                    port,
                    ip_version: IpVersion::V4,
                    process_name: None,
                    container_name: None,
                    container_image: None,
                    from_docker: false,
                });
            }
            source_parts.push("termux-ps-probe");
        }
    }

    let source = if source_parts.is_empty() {
        "none".to_string()
    } else {
        source_parts.join("+")
    };

    assemble_scan_result(
        node_id,
        peer_host,
        &detected_os,
        is_termux,
        &source,
        entries,
        warnings,
        previous_snapshot,
        existing_tunnels,
    )
}

pub async fn scan_ports(
    peer: &TailscalePeer,
    cfg: &NodeConfig,
    ssh_override: Option<&str>,
    previous_snapshot: &[DiscoveredService],
    existing_tunnels: &[TunnelConfig],
) -> CoreResult<ScanResult> {
    let script = build_scan_script();
    let out = run_ssh_command(
        peer,
        cfg,
        ssh_override,
        &script,
        Duration::from_secs(DEFAULT_SSH_TIMEOUT_SECS + 4),
    )
    .await?;
    Ok(parse_scan_output(
        &peer.id,
        peer.preferred_host(),
        &out,
        previous_snapshot,
        existing_tunnels,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_ipv4_ipv6_and_wildcard_ports() {
        assert_eq!(
            split_host_port("127.0.0.1:5432"),
            Some(("127.0.0.1".to_string(), 5432, IpVersion::V4))
        );
        assert_eq!(
            split_host_port("[::1]:5432"),
            Some(("::1".to_string(), 5432, IpVersion::V6))
        );
        assert_eq!(
            split_host_port("[::]:8080"),
            Some(("::".to_string(), 8080, IpVersion::V6))
        );
        assert_eq!(
            split_host_port("*:3000"),
            Some(("*".to_string(), 3000, IpVersion::V4))
        );
    }

    #[test]
    fn parses_ss_with_ipv4_ipv6_wildcard_and_multi_process() {
        let sample = r#"
LISTEN 0 4096 127.0.0.1:5432 0.0.0.0:* users:(("postgres",pid=101,fd=5))
LISTEN 0 4096 [::1]:6379 [::]:* users:(("redis-server",pid=202,fd=6))
LISTEN 0 511 *:3000 *:* users:(("node",pid=301,fd=20),("node",pid=302,fd=21))
LISTEN 0 128 [::]:8080 [::]:* users:(("uvicorn",pid=404,fd=7),("python3",pid=405,fd=8))
"#;
        let entries = parse_ss_output(sample);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].port, 5432);
        assert_eq!(entries[0].process_name.as_deref(), Some("postgres"));
        assert_eq!(entries[1].bind_address, "::1");
        assert_eq!(entries[1].ip_version, IpVersion::V6);
        assert_eq!(entries[2].bind_address, "*");
        assert_eq!(entries[2].port, 3000);
        assert_eq!(entries[3].process_name.as_deref(), Some("uvicorn,python3"));
    }

    #[test]
    fn parses_docker_ps_only_published_ports() {
        let sample = "postgres\tpostgres:16\t127.0.0.1:5432->5432/tcp, [::1]:5432->5432/tcp\n\
                      internal-worker\tworker:latest\t8080/tcp, 9090/tcp\n\
                      web-app\tnginx:alpine\t0.0.0.0:3000->80/tcp, 53/udp\n";
        let entries = parse_docker_ps(sample);
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|e| e.from_docker));
        assert!(entries.iter().any(|e| e.port == 5432 && e.bind_address == "::1"));
        assert!(entries.iter().any(|e| e.port == 3000 && e.container_name.as_deref() == Some("web-app")));
        assert!(!entries.iter().any(|e| e.port == 9090 || e.port == 53));
    }

    #[test]
    fn parses_termux_ps_and_flags() {
        let sample = "u0_a123 1111 1 0 10:00 ? 00:01:02 /data/data/com.termux/files/usr/bin/llama-server --model qwen.gguf --port 8081\n\
                      u0_a123 2222 1 0 10:01 ? 00:00:05 sshd -p 8022\n\
                      u0_a123 3333 1 0 10:02 ? 00:00:00 grep llama-server\n";
        let entries = parse_termux_ps(sample);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].process_name.as_deref(), Some("llama-server"));
        assert_eq!(entries[0].port, 8081);
        assert_eq!(entries[1].port, 8022);
    }

    #[test]
    fn parses_macos_lsof() {
        let sample = "COMMAND   PID USER   FD   TYPE             DEVICE SIZE/OFF NODE NAME\n\
                      node    12345 nam    22u  IPv6 0x1234      0t0  TCP [::1]:5173 (LISTEN)\n\
                      Control 12346 nam    10u  IPv4 0x5678      0t0  TCP *:5000 (LISTEN)\n";
        let entries = parse_lsof_output(sample);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].bind_address, "::1");
        assert_eq!(entries[0].port, 5173);
        assert_eq!(entries[1].port, 5000);
    }

    #[test]
    fn parses_windows_netstat() {
        let sample = "  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1008\n\
                        TCP    127.0.0.1:11434        0.0.0.0:0              LISTENING       4420\n\
                        TCP    [::1]:5432             [::]:0                 LISTENING       5512\n";
        let entries = parse_netstat_windows(sample);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].port, 11434);
        assert_eq!(entries[2].bind_address, "::1");
        assert_eq!(entries[2].port, 5432);
    }

    #[test]
    fn diff_status_noise_filter_and_ipv6_tunnel_target() {
        let prev = vec![DiscoveredService {
            key: "127.0.0.1:9000".to_string(),
            port: 9000,
            bind_address: "127.0.0.1".to_string(),
            ip_version: IpVersion::V4,
            tunnel_target_host: "127.0.0.1".to_string(),
            process_name: Some("portainer".to_string()),
            container_name: None,
            container_image: None,
            label: "Admin / Portainer".to_string(),
            category: ServiceCategory::Http,
            exposure: ServiceExposure::Loopback,
            is_noise: false,
            diff_status: DiffStatus::Unchanged,
            suggested_local_port: 9000,
            open_url: Some("http://127.0.0.1:9000".to_string()),
        }];

        let tunnels = vec![TunnelConfig {
            id: "t1".to_string(),
            node_id: "n1".to_string(),
            label: "PG".to_string(),
            local_port: 15432,
            remote_host: "[::1]".to_string(),
            remote_port: 5432,
            category: ServiceCategory::TcpDb,
            auto_start: false,
        }];

        let raw = vec![
            RawListeningEntry {
                bind_address: "::1".to_string(),
                port: 5432,
                ip_version: IpVersion::V6,
                process_name: Some("postgres".to_string()),
                container_name: None,
                container_image: None,
                from_docker: false,
            },
            RawListeningEntry {
                bind_address: "127.0.0.1".to_string(),
                port: 11434,
                ip_version: IpVersion::V4,
                process_name: Some("ollama".to_string()),
                container_name: None,
                container_image: None,
                from_docker: false,
            },
            RawListeningEntry {
                bind_address: "127.0.0.1".to_string(),
                port: 49152,
                ip_version: IpVersion::V4,
                process_name: Some("ephemeral".to_string()),
                container_name: None,
                container_image: None,
                from_docker: false,
            },
        ];

        let res = assemble_scan_result(
            "n1",
            Some("100.64.0.10"),
            "Linux",
            false,
            "ss",
            raw,
            vec![],
            &prev,
            &tunnels,
        );

        let pg = res.services.iter().find(|s| s.port == 5432).unwrap();
        assert_eq!(pg.tunnel_target_host, "[::1]");
        assert_eq!(pg.diff_status, DiffStatus::Configured);
        assert_eq!(pg.category, ServiceCategory::TcpDb);

        let ollama = res.services.iter().find(|s| s.port == 11434).unwrap();
        assert_eq!(ollama.diff_status, DiffStatus::New);
        assert_eq!(ollama.label, "Ollama LLM API");

        let noise = res.services.iter().find(|s| s.port == 49152).unwrap();
        assert!(noise.is_noise);

        let gone = res.services.iter().find(|s| s.port == 9000).unwrap();
        assert_eq!(gone.diff_status, DiffStatus::Gone);
    }

    #[test]
    fn port_picker_avoids_used_and_bound_ports() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let busy_port = listener.local_addr().unwrap().port();
        let mut used = HashSet::new();
        used.insert(5432);
        let suggested = suggest_local_port(5432, &used);
        assert_ne!(suggested, 5432);
        assert!(suggested >= 15432);

        let suggested_busy = suggest_local_port(busy_port, &HashSet::new());
        assert_ne!(suggested_busy, busy_port);
    }
}
