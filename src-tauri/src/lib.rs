use std::collections::HashMap;
use std::sync::Arc;
use tailbridge_core::{
    config::ConfigStore,
    health::check_services_parallel,
    models::{
        AppConfig, AppSettings, BinaryOverrides, ClipboardRequest, CoreError, NodeConfig, NodeInfo,
        NodeStats, SaveTunnelRequest, ScanResult, ServiceCheck, ServiceCheckResult, TailscalePeer,
        TransferRequest, TransferResult, TunnelConfig, TunnelStatus,
    },
    platform::detect_binaries,
    scanner::{scan_ports as core_scan_ports, suggest_local_port},
    ssh::get_node_stats as core_get_node_stats,
    tailscale::fetch_tailscale_peers,
    transfer::{send_clipboard_with_progress, send_files_with_progress},
    tunnel::{build_tunnel_status, is_pid_alive, start_tunnel_process, stop_tunnel_process},
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex;

struct AppState {
    store: ConfigStore,
    peers_cache: Mutex<HashMap<String, TailscalePeer>>,
    tray_status_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

impl AppState {
    fn new(store: ConfigStore) -> Self {
        Self {
            store,
            peers_cache: Mutex::new(HashMap::new()),
            tray_status_item: Mutex::new(None),
        }
    }

    async fn resolve_peer(&self, node_id: &str) -> Result<(TailscalePeer, NodeConfig, AppConfig), CoreError> {
        let cfg = self.store.load_config()?;
        let peer_opt = {
            let cache = self.peers_cache.lock().await;
            cache.get(node_id).cloned()
        };
        let peer = match peer_opt {
            Some(p) => p,
            None => {
                let peers = fetch_tailscale_peers(cfg.binary_overrides.tailscale.as_deref()).await?;
                let mut cache = self.peers_cache.lock().await;
                for p in &peers {
                    cache.insert(p.id.clone(), p.clone());
                }
                peers
                    .into_iter()
                    .find(|p| p.id == node_id)
                    .ok_or_else(|| CoreError::new("NOT_FOUND", format!("Không tìm thấy node `{node_id}`.")))?
            }
        };
        let node_cfg = cfg
            .nodes
            .get(node_id)
            .cloned()
            .unwrap_or_else(|| NodeConfig::default_for(&peer.id, &peer.os));
        Ok((peer, node_cfg, cfg))
    }

    async fn refresh_tray_status(&self) {
        let count = self
            .store
            .load_tunnels()
            .map(|tf| {
                tf.runtime
                    .values()
                    .filter(|rt| rt.pid > 0 && is_pid_alive(rt.pid))
                    .count()
            })
            .unwrap_or(0);
        if let Some(item) = self.tray_status_item.lock().await.as_ref() {
            let label = if count == 0 {
                "Tunnel đang bật: 0".to_string()
            } else {
                format!("Tunnel đang bật: {count}")
            };
            let _ = item.set_text(label);
        }
    }

    fn cleanup_all_tunnels(&self) {
        let ssh_override = self
            .store
            .load_config()
            .ok()
            .and_then(|c| c.binary_overrides.ssh);
        if let Ok(mut tf) = self.store.load_tunnels() {
            for rt in tf.runtime.values() {
                stop_tunnel_process(rt, ssh_override.as_deref());
            }
            tf.runtime.clear();
            let _ = self.store.save_tunnels(&tf);
        }
    }
}

#[tauri::command]
async fn list_nodes(state: State<'_, Arc<AppState>>) -> Result<Vec<NodeInfo>, CoreError> {
    let cfg = state.store.load_config()?;
    let peers = fetch_tailscale_peers(cfg.binary_overrides.tailscale.as_deref()).await?;
    let tunnels = state.store.load_tunnels().unwrap_or_default();

    {
        let mut cache = state.peers_cache.lock().await;
        cache.clear();
        for p in &peers {
            cache.insert(p.id.clone(), p.clone());
        }
    }

    let nodes = peers
        .into_iter()
        .map(|peer| {
            let node_cfg = cfg
                .nodes
                .get(&peer.id)
                .cloned()
                .unwrap_or_else(|| NodeConfig::default_for(&peer.id, &peer.os));
            let display_name = node_cfg
                .alias
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| peer.hostname.clone());
            let checks = cfg
                .service_checks
                .iter()
                .filter(|c| c.node_id == peer.id)
                .cloned()
                .collect();
            let active_tunnel_count = tunnels
                .tunnels
                .iter()
                .filter(|t| t.node_id == peer.id)
                .filter(|t| {
                    tunnels
                        .runtime
                        .get(&t.id)
                        .map(|rt| rt.pid > 0 && is_pid_alive(rt.pid))
                        .unwrap_or(false)
                })
                .count();
            NodeInfo {
                peer,
                config: node_cfg,
                display_name,
                latency_ms: None,
                checks,
                active_tunnel_count,
            }
        })
        .collect();

    Ok(nodes)
}

#[tauri::command]
async fn save_node_config(
    state: State<'_, Arc<AppState>>,
    config: NodeConfig,
) -> Result<NodeConfig, CoreError> {
    let mut app_cfg = state.store.load_config()?;
    app_cfg.nodes.insert(config.node_id.clone(), config.clone());
    state.store.save_config(&app_cfg)?;
    Ok(config)
}

#[tauri::command]
async fn get_node_stats(
    state: State<'_, Arc<AppState>>,
    node_id: String,
) -> Result<NodeStats, CoreError> {
    let (peer, node_cfg, app_cfg) = state.resolve_peer(&node_id).await?;
    core_get_node_stats(&peer, &node_cfg, app_cfg.binary_overrides.ssh.as_deref()).await
}

#[tauri::command]
async fn check_services(
    state: State<'_, Arc<AppState>>,
    node_id: Option<String>,
) -> Result<Vec<ServiceCheckResult>, CoreError> {
    let app_cfg = state.store.load_config()?;
    let checks: Vec<ServiceCheck> = app_cfg
        .service_checks
        .into_iter()
        .filter(|c| match node_id.as_deref() {
            Some(nid) => c.node_id == nid,
            None => true,
        })
        .collect();
    Ok(check_services_parallel(checks).await)
}

#[tauri::command]
async fn save_service_check(
    state: State<'_, Arc<AppState>>,
    check: ServiceCheck,
) -> Result<ServiceCheck, CoreError> {
    let mut app_cfg = state.store.load_config()?;
    let mut saved = check;
    if saved.id.trim().is_empty() {
        saved.id = uuid::Uuid::new_v4().to_string();
    }
    if let Some(pos) = app_cfg.service_checks.iter().position(|c| c.id == saved.id) {
        app_cfg.service_checks[pos] = saved.clone();
    } else {
        app_cfg.service_checks.push(saved.clone());
    }
    state.store.save_config(&app_cfg)?;
    Ok(saved)
}

#[tauri::command]
async fn delete_service_check(
    state: State<'_, Arc<AppState>>,
    check_id: String,
) -> Result<(), CoreError> {
    let mut app_cfg = state.store.load_config()?;
    app_cfg.service_checks.retain(|c| c.id != check_id);
    state.store.save_config(&app_cfg)?;
    Ok(())
}

#[tauri::command]
async fn scan_ports(
    state: State<'_, Arc<AppState>>,
    node_id: String,
) -> Result<ScanResult, CoreError> {
    let (peer, node_cfg, app_cfg) = state.resolve_peer(&node_id).await?;
    let mut cache = state.store.load_scan_cache().unwrap_or_default();
    let prev = cache.nodes.get(&node_id).cloned().unwrap_or_default();
    let tunnels = state.store.load_tunnels().unwrap_or_default();

    let result = core_scan_ports(
        &peer,
        &node_cfg,
        app_cfg.binary_overrides.ssh.as_deref(),
        &prev,
        &tunnels.tunnels,
    )
    .await?;

    cache.nodes.insert(node_id.clone(), result.services.clone());
    cache.updated_at.insert(node_id, result.scanned_at.clone());
    let _ = state.store.save_scan_cache(&cache);

    Ok(result)
}

#[tauri::command]
async fn list_tunnels(state: State<'_, Arc<AppState>>) -> Result<Vec<TunnelStatus>, CoreError> {
    let mut tf = state.store.load_tunnels()?;
    let mut changed = false;
    let dead_ids: Vec<String> = tf
        .runtime
        .iter()
        .filter(|(_, rt)| rt.pid == 0 || !is_pid_alive(rt.pid))
        .map(|(id, _)| id.clone())
        .collect();
    for id in dead_ids {
        tf.runtime.remove(&id);
        changed = true;
    }
    if changed {
        let _ = state.store.save_tunnels(&tf);
    }

    let list = tf
        .tunnels
        .into_iter()
        .map(|cfg| {
            let rt = tf.runtime.get(&cfg.id);
            build_tunnel_status(cfg, rt)
        })
        .collect();
    state.refresh_tray_status().await;
    Ok(list)
}

#[tauri::command]
async fn save_tunnel(
    state: State<'_, Arc<AppState>>,
    request: SaveTunnelRequest,
) -> Result<TunnelStatus, CoreError> {
    let mut tf = state.store.load_tunnels()?;
    let used: std::collections::HashSet<u16> = tf
        .tunnels
        .iter()
        .filter(|t| request.id.as_deref() != Some(t.id.as_str()))
        .map(|t| t.local_port)
        .collect();
    let local_port = request
        .local_port
        .filter(|p| *p > 0)
        .unwrap_or_else(|| suggest_local_port(request.remote_port, &used));

    let id = request
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let cfg = TunnelConfig {
        id: id.clone(),
        node_id: request.node_id,
        label: request.label,
        local_port,
        remote_host: request.remote_host,
        remote_port: request.remote_port,
        category: request.category,
        auto_start: request.auto_start,
    };

    if let Some(pos) = tf.tunnels.iter().position(|t| t.id == id) {
        tf.tunnels[pos] = cfg.clone();
    } else {
        tf.tunnels.push(cfg.clone());
    }
    state.store.save_tunnels(&tf)?;
    let rt = tf.runtime.get(&id);
    Ok(build_tunnel_status(cfg, rt))
}

#[tauri::command]
async fn delete_tunnel(
    state: State<'_, Arc<AppState>>,
    tunnel_id: String,
) -> Result<(), CoreError> {
    let app_cfg = state.store.load_config().unwrap_or_default();
    let mut tf = state.store.load_tunnels()?;
    if let Some(rt) = tf.runtime.remove(&tunnel_id) {
        stop_tunnel_process(&rt, app_cfg.binary_overrides.ssh.as_deref());
    }
    tf.tunnels.retain(|t| t.id != tunnel_id);
    state.store.save_tunnels(&tf)?;
    state.refresh_tray_status().await;
    Ok(())
}

#[tauri::command]
async fn start_tunnel(
    state: State<'_, Arc<AppState>>,
    tunnel_id: String,
) -> Result<TunnelStatus, CoreError> {
    let mut tf = state.store.load_tunnels()?;
    let tunnel = tf
        .tunnels
        .iter()
        .find(|t| t.id == tunnel_id)
        .cloned()
        .ok_or_else(|| CoreError::new("NOT_FOUND", "Không tìm thấy cấu hình tunnel."))?;

    let (peer, node_cfg, app_cfg) = state.resolve_peer(&tunnel.node_id).await?;
    let rt = start_tunnel_process(
        &peer,
        &node_cfg,
        &tunnel,
        app_cfg.binary_overrides.ssh.as_deref(),
    )
    .await?;

    tf.runtime.insert(tunnel_id, rt.clone());
    state.store.save_tunnels(&tf)?;
    state.refresh_tray_status().await;
    Ok(build_tunnel_status(tunnel, Some(&rt)))
}

#[tauri::command]
async fn stop_tunnel(
    state: State<'_, Arc<AppState>>,
    tunnel_id: String,
) -> Result<TunnelStatus, CoreError> {
    let app_cfg = state.store.load_config().unwrap_or_default();
    let mut tf = state.store.load_tunnels()?;
    if let Some(rt) = tf.runtime.remove(&tunnel_id) {
        stop_tunnel_process(&rt, app_cfg.binary_overrides.ssh.as_deref());
    }
    let tunnel = tf
        .tunnels
        .iter()
        .find(|t| t.id == tunnel_id)
        .cloned()
        .ok_or_else(|| CoreError::new("NOT_FOUND", "Không tìm thấy cấu hình tunnel."))?;
    state.store.save_tunnels(&tf)?;
    state.refresh_tray_status().await;
    Ok(build_tunnel_status(tunnel, None))
}

#[tauri::command]
async fn send_files(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: TransferRequest,
) -> Result<TransferResult, CoreError> {
    let (peer, node_cfg, app_cfg) = state.resolve_peer(&request.node_id).await?;
    send_files_with_progress(
        &peer,
        &node_cfg,
        &app_cfg.binary_overrides,
        &request.paths,
        request.remote_dir.as_deref(),
        |evt| {
            let _ = app.emit("transfer-progress", evt);
        },
    )
    .await
}

#[tauri::command]
async fn send_clipboard(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: ClipboardRequest,
) -> Result<TransferResult, CoreError> {
    let (peer, node_cfg, app_cfg) = state.resolve_peer(&request.node_id).await?;
    send_clipboard_with_progress(
        &peer,
        &node_cfg,
        &app_cfg.binary_overrides,
        &request,
        |evt| {
            let _ = app.emit("transfer-progress", evt);
        },
    )
    .await
}

#[tauri::command]
async fn open_external_url(app: AppHandle, url: String) -> Result<(), CoreError> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://")
        && !trimmed.starts_with("https://")
        && !trimmed.starts_with("rtsp://")
    {
        return Err(CoreError::new(
            "INVALID_INPUT",
            "Chỉ cho phép mở URL http://, https:// hoặc rtsp://.",
        ));
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(|e| CoreError::new("OPENER_ERROR", format!("Không thể mở URL: {e}")))
}

#[tauri::command]
async fn get_app_settings(state: State<'_, Arc<AppState>>) -> Result<AppSettings, CoreError> {
    let cfg = state.store.load_config()?;
    let detected = detect_binaries(&cfg.binary_overrides);
    Ok(AppSettings {
        binary_overrides: cfg.binary_overrides,
        tailscale_available: detected.tailscale.is_some(),
        detected_binaries: detected,
        demo_mode: cfg.demo_mode,
        config_dir: state.store.root().to_string_lossy().into_owned(),
    })
}

#[tauri::command]
async fn save_app_settings(
    state: State<'_, Arc<AppState>>,
    binary_overrides: BinaryOverrides,
    demo_mode: bool,
) -> Result<AppSettings, CoreError> {
    let mut cfg = state.store.load_config()?;
    cfg.binary_overrides = binary_overrides;
    cfg.demo_mode = demo_mode;
    state.store.save_config(&cfg)?;
    let detected = detect_binaries(&cfg.binary_overrides);
    Ok(AppSettings {
        binary_overrides: cfg.binary_overrides,
        tailscale_available: detected.tailscale.is_some(),
        detected_binaries: detected,
        demo_mode: cfg.demo_mode,
        config_dir: state.store.root().to_string_lossy().into_owned(),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = Arc::new(AppState::new(ConfigStore::default_store()));
    let tray_state = Arc::clone(&state);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(state)
        .setup(move |app| {
            let open_item = MenuItem::with_id(app, "open", "Mở TailBridge", true, None::<&str>)?;
            let status_item =
                MenuItem::with_id(app, "status", "Tunnel đang bật: 0", false, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &status_item, &sep, &quit_item])?;

            if let Ok(mut guard) = tray_state.tray_status_item.try_lock() {
                *guard = Some(status_item);
            }

            let state_for_menu = Arc::clone(&tray_state);
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("TailBridge")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "quit" => {
                        state_for_menu.cleanup_all_tunnels();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(win) = tray.app_handle().get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            tray_builder.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_nodes,
            save_node_config,
            get_node_stats,
            check_services,
            save_service_check,
            delete_service_check,
            scan_ports,
            list_tunnels,
            save_tunnel,
            delete_tunnel,
            start_tunnel,
            stop_tunnel,
            send_files,
            send_clipboard,
            open_external_url,
            get_app_settings,
            save_app_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TailBridge");
}
