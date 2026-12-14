pub mod config;
pub mod controller;
pub mod display;
pub mod logger;
pub mod network;
pub mod tray;

use config::{AppConfig, AppRole};
use controller::{ActivityEvent, LocalStatus, PeerStatus, SwitchController, SwitchResult};
use display::DisplayInfo;
use logger::{AppLogger, LogEntry};
use network::{DiscoveredPeer, LanServerManager, MdnsManager};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_notification::NotificationExt;

pub struct AppState {
    pub controller: Arc<SwitchController>,
    pub lan_server: Arc<LanServerManager>,
    pub mdns: Arc<MdnsManager>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub os: String,
    pub config_path: String,
    pub log_path: String,
    pub legacy_config_available: bool,
}

pub fn show_main_window(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn hide_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
}

pub fn maybe_notify(app: &AppHandle, controller: &SwitchController, title: &str, body: &str) {
    if !controller.get_config().show_notifications {
        return;
    }
    let _ = app.notification().builder().title(title).body(body).show();
}

#[tauri::command]
fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        config_path: config::config_path().display().to_string(),
        log_path: state
            .controller
            .logger()
            .log_file_path()
            .unwrap_or_else(|| config::log_path().display().to_string()),
        legacy_config_available: !config::find_legacy_config_candidates().is_empty(),
    }
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.controller.get_config()
}

#[tauri::command]
async fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    new_config: AppConfig,
) -> Result<AppConfig, String> {
    let prev = state.controller.get_config();
    let saved = state.controller.update_config(new_config)?;

    if prev.listen_port != saved.listen_port || prev.role != saved.role {
        if let Err(e) = state
            .lan_server
            .sync_with_config(state.controller.clone())
            .await
        {
            state.controller.logger().error(e.clone());
            return Err(e);
        }
        state.mdns.advertise(
            saved.listen_port,
            saved.role,
            state.controller.logger(),
        );
    }

    tray::update_tray_tooltip(&app, &state.controller);
    let _ = app.emit("state-changed", ());
    Ok(saved)
}

#[tauri::command]
fn generate_new_token() -> String {
    config::generate_token()
}

#[tauri::command]
async fn import_legacy_config(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let candidates = config::find_legacy_config_candidates();
    let path = candidates
        .first()
        .ok_or_else(|| "未检测到旧版 v0.1 配置文件".to_string())?;
    let current = state.controller.get_config();
    let merged = config::import_legacy_from(path, &current)?;
    let saved = state.controller.update_config(merged)?;
    let _ = state
        .lan_server
        .sync_with_config(state.controller.clone())
        .await;
    state
        .mdns
        .advertise(saved.listen_port, saved.role, state.controller.logger());
    tray::update_tray_tooltip(&app, &state.controller);
    let _ = app.emit("state-changed", ());
    Ok(saved)
}

#[tauri::command]
async fn list_displays(
    state: State<'_, AppState>,
    read_vcp: Option<bool>,
) -> Result<Vec<DisplayInfo>, String> {
    let ctrl = state.controller.clone();
    let do_vcp = read_vcp.unwrap_or(true);
    tokio::task::spawn_blocking(move || ctrl.local_displays(false, do_vcp))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_local_status(
    state: State<'_, AppState>,
    read_vcp: Option<bool>,
) -> Result<LocalStatus, String> {
    let ctrl = state.controller.clone();
    let do_vcp = read_vcp.unwrap_or(false);
    tokio::task::spawn_blocking(move || ctrl.local_status(do_vcp))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn test_peer_connection(state: State<'_, AppState>) -> Result<PeerStatus, String> {
    Ok(state.controller.test_peer().await)
}

#[tauri::command]
async fn discover_peers(
    state: State<'_, AppState>,
    timeout_ms: Option<u64>,
) -> Result<Vec<DiscoveredPeer>, String> {
    let logger = state.controller.logger().clone();
    let ms = timeout_ms.unwrap_or(2000);
    tokio::task::spawn_blocking(move || network::discover_lan_peers(ms, &logger))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn switch_to_mac(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SwitchResult, String> {
    let res = state.controller.switch_to_mac("ui").await;
    tray::update_tray_tooltip(&app, &state.controller);
    let _ = app.emit("state-changed", ());
    Ok(res)
}

#[tauri::command]
async fn switch_to_win(
    app: AppHandle,
    state: State<'_, AppState>,
    send_ddc: Option<bool>,
) -> Result<SwitchResult, String> {
    let res = state
        .controller
        .switch_to_win(send_ddc.unwrap_or(true), "ui")
        .await;
    tray::update_tray_tooltip(&app, &state.controller);
    let _ = app.emit("state-changed", ());
    Ok(res)
}

#[tauri::command]
async fn toggle_monitor(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SwitchResult, String> {
    let res = state.controller.toggle("ui").await;
    tray::update_tray_tooltip(&app, &state.controller);
    let _ = app.emit("state-changed", ());
    Ok(res)
}

#[tauri::command]
fn get_recent_activities(state: State<'_, AppState>) -> Vec<ActivityEvent> {
    state.controller.recent_activities()
}

#[tauri::command]
fn get_logs(state: State<'_, AppState>) -> Vec<LogEntry> {
    state.controller.logger().entries()
}

#[tauri::command]
fn clear_logs(state: State<'_, AppState>) {
    state.controller.logger().clear();
}

#[tauri::command]
async fn get_diagnostics_text(state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.controller.get_config();
    let ctrl = state.controller.clone();
    let status = tokio::task::spawn_blocking(move || ctrl.local_status(false))
        .await
        .map_err(|e| e.to_string())?;
    let logs = state.controller.logger().entries();

    let mut out = String::new();
    out.push_str(&format!(
        "MonitorSwitch v{} ({})\nHost: {} | Local IP: {}\nRole: {:?} | Mode: {} | Server: {} (:{})\nServer Error: {}\nPeer: host='{}' ip='{}' port={}\nShared match: '{}' | Keep match: '{}' | Win VCP: {} | Mac VCP: {}\n\n--- Displays ({}) ---\n",
        status.version,
        std::env::consts::OS,
        status.host,
        status.local_ip,
        cfg.role,
        status.mode,
        status.server_running,
        cfg.listen_port,
        status.server_error.as_deref().unwrap_or("none"),
        cfg.peer_host,
        cfg.peer_ip,
        cfg.peer_port,
        cfg.shared_monitor_match,
        cfg.keep_monitor_match,
        cfg.win_input_code,
        cfg.mac_input_code,
        status.displays.len()
    ));
    for d in &status.displays {
        out.push_str(&format!(
            "- {} [{}] {}x{} active={} primary={} vcp60={:?}\n",
            d.friendly_name, d.model_code, d.width, d.height, d.active, d.is_primary, d.current_vcp60
        ));
    }
    out.push_str("\n--- Recent Logs ---\n");
    for entry in logs.iter().rev().take(60).rev() {
        out.push_str(&format!(
            "[{}] [{}] {}\n",
            entry.timestamp, entry.level, entry.message
        ));
    }
    Ok(out)
}

#[tauri::command]
async fn configure_windows_firewall(state: State<'_, AppState>) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let port = state.controller.get_config().listen_port;
        let logger = state.controller.logger().clone();
        tokio::task::spawn_blocking(move || display::windows::configure_firewall_rule(port, &logger))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = state;
        Err("Windows 防火墙配置仅适用于 Windows 系统".to_string())
    }
}

fn handle_cli_args_in_running_app(
    app: &AppHandle,
    controller: Arc<SwitchController>,
    args: &[String],
) {
    let mut handled_action = false;
    for arg in args.iter().skip(1) {
        match arg.trim().to_lowercase().as_str() {
            "--to-mac" => {
                handled_action = true;
                let c = controller.clone();
                let h = app.clone();
                tauri::async_runtime::spawn(async move {
                    let res = c.switch_to_mac("cli").await;
                    maybe_notify(&h, &c, "MonitorSwitch", &res.message);
                });
            }
            "--to-win" => {
                handled_action = true;
                let c = controller.clone();
                let h = app.clone();
                tauri::async_runtime::spawn(async move {
                    let res = c.switch_to_win(true, "cli").await;
                    maybe_notify(&h, &c, "MonitorSwitch", &res.message);
                });
            }
            "--toggle" => {
                handled_action = true;
                let c = controller.clone();
                let h = app.clone();
                tauri::async_runtime::spawn(async move {
                    let res = c.toggle("cli").await;
                    maybe_notify(&h, &c, "MonitorSwitch", &res.message);
                });
            }
            "--status" => {
                handled_action = true;
                let status = controller.local_status(false);
                if let Ok(json) = serde_json::to_string(&status) {
                    println!("{}", json);
                }
            }
            _ => {}
        }
    }

    if !handled_action {
        show_main_window(app);
    }
}

pub fn try_run_headless_cli(args: &[String]) -> Option<i32> {
    let cmd = args.iter().skip(1).find(|a| {
        matches!(
            a.as_str(),
            "--status" | "--discover" | "--to-mac" | "--to-win" | "--toggle"
        )
    })?;

    let cfg = config::load_or_create();
    let logger = AppLogger::new(Some(config::log_path()));

    if cmd == "--discover" {
        let peers = network::discover_lan_peers(2200, &logger);
        println!(
            "{}",
            serde_json::to_string_pretty(&peers).unwrap_or_default()
        );
        return Some(0);
    }

    let controller = Arc::new(SwitchController::new(cfg, logger));

    let rt = tokio::runtime::Runtime::new().ok()?;
    match cmd.as_str() {
        "--status" => {
            let st = controller.local_status(true);
            println!("{}", serde_json::to_string_pretty(&st).unwrap_or_default());
            Some(if st.ok { 0 } else { 1 })
        }
        "--to-mac" => {
            let res = rt.block_on(controller.switch_to_mac("cli"));
            println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            Some(if res.ok { 0 } else { 1 })
        }
        "--to-win" => {
            let res = rt.block_on(controller.switch_to_win(true, "cli"));
            println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            Some(if res.ok { 0 } else { 1 })
        }
        "--toggle" => {
            let res = rt.block_on(controller.toggle("cli"));
            println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            Some(if res.ok { 0 } else { 1 })
        }
        _ => None,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let cfg = config::load_or_create();
    let start_minimized = cfg.start_minimized;
    let initial_port = cfg.listen_port;
    let initial_role = cfg.role;
    let logger = AppLogger::new(Some(config::log_path()));
    logger.info(format!(
        "MonitorSwitch v{} starting (os={}, role={:?}, port={})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        initial_role,
        initial_port
    ));

    let controller = Arc::new(SwitchController::new(cfg, logger));
    let lan_server = Arc::new(LanServerManager::new());
    let mdns = Arc::new(MdnsManager::new());

    let ctrl_single = controller.clone();
    let ctrl_setup = controller.clone();
    let server_setup = lan_server.clone();
    let mdns_setup = mdns.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, args, _cwd| {
            handle_cli_args_in_running_app(app, ctrl_single.clone(), &args);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .manage(AppState {
            controller: controller.clone(),
            lan_server: lan_server.clone(),
            mdns: mdns.clone(),
        })
        .setup(move |app| {
            let app_handle = app.handle().clone();

            tray::setup_tray(&app_handle, ctrl_setup.clone())?;

            let handle_for_cb = app_handle.clone();
            let ctrl_for_cb = ctrl_setup.clone();
            ctrl_setup.set_on_state_changed(Arc::new(move || {
                tray::update_tray_tooltip(&handle_for_cb, &ctrl_for_cb);
                let _ = handle_for_cb.emit("state-changed", ());
            }));

            // Start embedded LAN HTTP server if role == WindowsHost
            let srv = server_setup.clone();
            let ctrl_srv = ctrl_setup.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = srv.sync_with_config(ctrl_srv.clone()).await {
                    ctrl_srv.logger().error(e);
                }
            });

            // Start mDNS advertisement (never broadcasts token)
            if initial_role == AppRole::WindowsHost || initial_role == AppRole::MacClient {
                mdns_setup.advertise(initial_port, initial_role, ctrl_setup.logger());
            }

            let launched_minimized = std::env::args().any(|a| a == "--minimized");
            if start_minimized || launched_minimized {
                hide_main_window(&app_handle);
            } else {
                show_main_window(&app_handle);
            }

            tray::update_tray_tooltip(&app_handle, &ctrl_setup);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                hide_main_window(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_config,
            save_config,
            generate_new_token,
            import_legacy_config,
            list_displays,
            get_local_status,
            test_peer_connection,
            discover_peers,
            switch_to_mac,
            switch_to_win,
            toggle_monitor,
            get_recent_activities,
            get_logs,
            clear_logs,
            get_diagnostics_text,
            configure_windows_firewall,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MonitorSwitch");
}
