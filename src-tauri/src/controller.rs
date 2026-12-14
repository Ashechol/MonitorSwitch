use crate::config::{self, AppConfig, AppRole};
use crate::display::{self, matches_display, DisplayInfo};
use crate::logger::AppLogger;
use crate::network::{local_hostname, local_ipv4, PeerClient};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

const MAX_ACTIVITY_EVENTS: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEvent {
    pub id: u64,
    pub timestamp: String,
    pub action: String,
    pub source: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalStatus {
    pub ok: bool,
    pub app: String,
    pub version: String,
    pub host: String,
    pub local_ip: String,
    pub role: AppRole,
    pub mode: String,
    pub shared_monitor_active: bool,
    pub keep_monitor_active: bool,
    pub shared_monitor_vcp60: Option<u32>,
    pub displays: Vec<DisplayInfo>,
    pub server_running: bool,
    pub server_error: Option<String>,
    pub listen_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerStatus {
    pub reachable: bool,
    pub latency_ms: Option<u64>,
    pub endpoint: Option<String>,
    pub host: Option<String>,
    pub mode: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchResult {
    pub ok: bool,
    pub target: String,
    pub mode: String,
    pub ddc_sent: bool,
    pub peer_called: bool,
    pub message: String,
    pub error: Option<String>,
}

pub struct SwitchController {
    config: Arc<RwLock<AppConfig>>,
    logger: AppLogger,
    peer_client: PeerClient,
    activities: Mutex<VecDeque<ActivityEvent>>,
    next_event_id: AtomicU64,
    switch_lock: tokio::sync::Mutex<()>,
    server_running: AtomicBool,
    server_error: Mutex<Option<String>>,
    on_state_changed: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl SwitchController {
    pub fn new(cfg: AppConfig, logger: AppLogger) -> Self {
        Self {
            config: Arc::new(RwLock::new(cfg)),
            logger,
            peer_client: PeerClient::new(),
            activities: Mutex::new(VecDeque::with_capacity(MAX_ACTIVITY_EVENTS)),
            next_event_id: AtomicU64::new(1),
            switch_lock: tokio::sync::Mutex::new(()),
            server_running: AtomicBool::new(false),
            server_error: Mutex::new(None),
            on_state_changed: Mutex::new(None),
        }
    }

    pub fn logger(&self) -> &AppLogger {
        &self.logger
    }

    pub fn set_on_state_changed(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.on_state_changed.lock() {
            *guard = Some(cb);
        }
    }

    fn notify_changed(&self) {
        if let Ok(guard) = self.on_state_changed.lock() {
            if let Some(ref cb) = *guard {
                cb();
            }
        }
    }

    pub fn notify_state_changed(&self) {
        self.notify_changed();
    }

    pub fn set_server_running(&self, running: bool) {
        self.server_running.store(running, Ordering::SeqCst);
    }

    pub fn is_server_running(&self) -> bool {
        self.server_running.load(Ordering::SeqCst)
    }

    pub fn set_server_error(&self, err: Option<String>) {
        if let Ok(mut guard) = self.server_error.lock() {
            *guard = err;
        }
    }

    pub fn server_error(&self) -> Option<String> {
        self.server_error.lock().ok().and_then(|g| g.clone())
    }

    pub fn get_config(&self) -> AppConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn update_config(&self, mut next: AppConfig) -> Result<AppConfig, String> {
        if next.token.trim().is_empty() {
            next.token = config::generate_token();
        }
        if next.ddc_retries == 0 {
            next.ddc_retries = 1;
        }
        config::save(&next)?;
        if let Ok(mut guard) = self.config.write() {
            *guard = next.clone();
        }
        self.logger.info("Configuration updated and saved.");
        self.notify_changed();
        Ok(next)
    }

    pub fn record_activity(&self, action: &str, source: &str, ok: bool, detail: impl Into<String>) {
        let ev = ActivityEvent {
            id: self.next_event_id.fetch_add(1, Ordering::Relaxed),
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            action: action.to_string(),
            source: source.to_string(),
            ok,
            detail: detail.into(),
        };
        if let Ok(mut guard) = self.activities.lock() {
            if guard.len() >= MAX_ACTIVITY_EVENTS {
                guard.pop_front();
            }
            guard.push_back(ev);
        }
    }

    pub fn recent_activities(&self) -> Vec<ActivityEvent> {
        self.activities
            .lock()
            .map(|g| g.iter().rev().cloned().collect())
            .unwrap_or_default()
    }

    pub fn local_displays(&self, only_active: bool, read_vcp: bool) -> Vec<DisplayInfo> {
        display::list_displays(only_active, read_vcp)
    }

    pub fn local_status(&self, read_vcp: bool) -> LocalStatus {
        let cfg = self.get_config();
        let displays = display::list_displays(false, read_vcp);

        let shared_match = cfg.shared_monitor_match.trim();
        let keep_match = cfg.keep_monitor_match.trim();

        let shared_display = if !shared_match.is_empty() {
            displays.iter().find(|d| matches_display(d, shared_match))
        } else {
            None
        };
        let keep_display = if !keep_match.is_empty() {
            displays.iter().find(|d| matches_display(d, keep_match))
        } else {
            displays.iter().find(|d| d.is_primary)
        };

        let shared_active = shared_display.map(|d| d.active).unwrap_or(false);
        let keep_active = keep_display.map(|d| d.active).unwrap_or(false);
        let shared_vcp60 = shared_display.and_then(|d| d.current_vcp60);

        let active_count = displays.iter().filter(|d| d.active).count();
        let mode = match cfg.role {
            AppRole::WindowsHost => {
                if !shared_match.is_empty() {
                    if shared_active && keep_active {
                        "dual".to_string()
                    } else if keep_active && !shared_active {
                        "single".to_string()
                    } else if shared_active {
                        "dual".to_string()
                    } else {
                        "single".to_string()
                    }
                } else if active_count >= 2 {
                    "dual".to_string()
                } else if active_count == 1 {
                    "single".to_string()
                } else {
                    "unknown".to_string()
                }
            }
            AppRole::MacClient => {
                if shared_active || (!shared_match.is_empty() && shared_display.is_some()) {
                    "mac".to_string()
                } else {
                    "unknown".to_string()
                }
            }
        };

        LocalStatus {
            ok: true,
            app: "MonitorSwitch".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            host: local_hostname(),
            local_ip: local_ipv4(),
            role: cfg.role,
            mode,
            shared_monitor_active: shared_active,
            keep_monitor_active: keep_active,
            shared_monitor_vcp60: shared_vcp60,
            displays,
            server_running: self.is_server_running(),
            server_error: self.server_error(),
            listen_port: cfg.listen_port,
        }
    }

    pub async fn test_peer(&self) -> PeerStatus {
        let cfg = self.get_config();
        let hosts = vec![cfg.peer_host.clone(), cfg.peer_ip.clone()];
        match self
            .peer_client
            .call_peer(&hosts, cfg.peer_port, &cfg.token, "/status", false, &self.logger)
            .await
        {
            Ok((endpoint, latency, json)) => PeerStatus {
                reachable: true,
                latency_ms: Some(latency),
                endpoint: Some(endpoint),
                host: json.get("host").and_then(|v| v.as_str()).map(String::from),
                mode: json.get("mode").and_then(|v| v.as_str()).map(String::from),
                version: json
                    .get("version")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                error: None,
            },
            Err(err) => PeerStatus {
                reachable: false,
                latency_ms: None,
                endpoint: None,
                host: None,
                mode: None,
                version: None,
                error: Some(err),
            },
        }
    }

    pub async fn switch_to_mac(&self, source: &str) -> SwitchResult {
        let _guard = self.switch_lock.lock().await;
        let cfg = self.get_config();
        self.logger.info(format!(
            "Action SwitchToMac initiated (role={:?}, source={})",
            cfg.role, source
        ));

        let result = match cfg.role {
            AppRole::WindowsHost => {
                #[cfg(target_os = "windows")]
                {
                    let logger = self.logger.clone();
                    let cfg_clone = cfg.clone();
                    let outcome = tokio::task::spawn_blocking(move || {
                        crate::display::windows::switch_to_mac_topology(
                            &cfg_clone.shared_monitor_match,
                            &cfg_clone.keep_monitor_match,
                            cfg_clone.mac_input_code,
                            cfg_clone.delay_before_ddc_ms,
                            cfg_clone.ddc_retries,
                            &logger,
                        )
                    })
                    .await;

                    match outcome {
                        Ok(Ok((ddc_sent, _rc))) => SwitchResult {
                            ok: true,
                            target: "mac".to_string(),
                            mode: "single".to_string(),
                            ddc_sent,
                            peer_called: false,
                            message: if ddc_sent {
                                "已将共用显示器切换至 Mac 输入源并切换为 Windows 单屏".to_string()
                            } else {
                                "已切换为 Windows 单屏（未发送 DDC/CI 或共用显示器已断开）"
                                    .to_string()
                            },
                            error: None,
                        },
                        Ok(Err(e)) => SwitchResult {
                            ok: false,
                            target: "mac".to_string(),
                            mode: "unknown".to_string(),
                            ddc_sent: false,
                            peer_called: false,
                            message: "切换到 Mac 失败".to_string(),
                            error: Some(e),
                        },
                        Err(e) => SwitchResult {
                            ok: false,
                            target: "mac".to_string(),
                            mode: "unknown".to_string(),
                            ddc_sent: false,
                            peer_called: false,
                            message: "切换到 Mac 内部异常".to_string(),
                            error: Some(e.to_string()),
                        },
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    SwitchResult {
                        ok: false,
                        target: "mac".to_string(),
                        mode: "unknown".to_string(),
                        ddc_sent: false,
                        peer_called: false,
                        message: "Windows 主机角色需在 Windows 系统运行".to_string(),
                        error: Some("Current OS is not Windows".to_string()),
                    }
                }
            }
            AppRole::MacClient => {
                let hosts = vec![cfg.peer_host.clone(), cfg.peer_ip.clone()];
                match self
                    .peer_client
                    .call_peer(&hosts, cfg.peer_port, &cfg.token, "/to-mac", true, &self.logger)
                    .await
                {
                    Ok((endpoint, _lat, json)) => {
                        let ok = json.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                        let ddc_sent = json
                            .get("ddcSent")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let err = json
                            .get("error")
                            .and_then(|v| v.as_str())
                            .map(String::from);
                        SwitchResult {
                            ok,
                            target: "mac".to_string(),
                            mode: if ok { "single" } else { "unknown" }.to_string(),
                            ddc_sent,
                            peer_called: true,
                            message: if ok {
                                format!("已通知 Windows ({}) 切换共用显示器到 Mac", endpoint)
                            } else {
                                format!("Windows ({}) 返回失败", endpoint)
                            },
                            error: err,
                        }
                    }
                    Err(e) => SwitchResult {
                        ok: false,
                        target: "mac".to_string(),
                        mode: "unknown".to_string(),
                        ddc_sent: false,
                        peer_called: false,
                        message: "无法连接 Windows 主机，请确认 Windows 端正在运行".to_string(),
                        error: Some(e),
                    },
                }
            }
        };

        self.record_activity(
            "切换到 Mac",
            source,
            result.ok,
            result
                .error
                .as_deref()
                .unwrap_or(&result.message)
                .to_string(),
        );
        self.notify_changed();
        result
    }

    pub async fn switch_to_win(&self, send_ddc: bool, source: &str) -> SwitchResult {
        let _guard = self.switch_lock.lock().await;
        let cfg = self.get_config();
        self.logger.info(format!(
            "Action SwitchToWin initiated (role={:?}, send_ddc={}, source={})",
            cfg.role, send_ddc, source
        ));

        let result = match cfg.role {
            AppRole::WindowsHost => {
                #[cfg(target_os = "windows")]
                {
                    let logger = self.logger.clone();
                    let cfg_clone = cfg.clone();
                    let outcome = tokio::task::spawn_blocking(move || {
                        crate::display::windows::switch_to_win_topology(
                            &cfg_clone.shared_monitor_match,
                            &cfg_clone.keep_monitor_match,
                            cfg_clone.win_input_code,
                            send_ddc,
                            cfg_clone.ddc_retries,
                            &logger,
                        )
                    })
                    .await;

                    match outcome {
                        Ok(Ok((ddc_sent, _rc))) => SwitchResult {
                            ok: true,
                            target: "windows".to_string(),
                            mode: "dual".to_string(),
                            ddc_sent,
                            peer_called: false,
                            message: if ddc_sent {
                                "已恢复 Windows 双屏并发送 DDC/CI 切回 Windows 输入源".to_string()
                            } else {
                                "已恢复 Windows 双屏拓扑".to_string()
                            },
                            error: None,
                        },
                        Ok(Err(e)) => SwitchResult {
                            ok: false,
                            target: "windows".to_string(),
                            mode: "unknown".to_string(),
                            ddc_sent: false,
                            peer_called: false,
                            message: "恢复 Windows 双屏失败".to_string(),
                            error: Some(e),
                        },
                        Err(e) => SwitchResult {
                            ok: false,
                            target: "windows".to_string(),
                            mode: "unknown".to_string(),
                            ddc_sent: false,
                            peer_called: false,
                            message: "恢复 Windows 双屏内部异常".to_string(),
                            error: Some(e.to_string()),
                        },
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    SwitchResult {
                        ok: false,
                        target: "windows".to_string(),
                        mode: "unknown".to_string(),
                        ddc_sent: false,
                        peer_called: false,
                        message: "Windows 主机角色需在 Windows 系统运行".to_string(),
                        error: Some("Current OS is not Windows".to_string()),
                    }
                }
            }
            AppRole::MacClient => {
                let hosts = vec![cfg.peer_host.clone(), cfg.peer_ip.clone()];
                let peer_res = self
                    .peer_client
                    .call_peer(
                        &hosts,
                        cfg.peer_port,
                        &cfg.token,
                        "/to-win?noddc=1",
                        true,
                        &self.logger,
                    )
                    .await;

                let peer_ok = peer_res.is_ok();
                if peer_ok && cfg.delay_before_ddc_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(cfg.delay_before_ddc_ms)).await;
                }

                let mut ddc_ok = false;
                let mut ddc_err: Option<String> = None;
                if send_ddc {
                    let logger = self.logger.clone();
                    let shared = cfg.shared_monitor_match.clone();
                    let win_code = cfg.win_input_code;
                    let retries = cfg.ddc_retries;
                    match tokio::task::spawn_blocking(move || {
                        display::set_display_input(&shared, win_code, retries, &logger)
                    })
                    .await
                    {
                        Ok(Ok(())) => ddc_ok = true,
                        Ok(Err(e)) => ddc_err = Some(e),
                        Err(e) => ddc_err = Some(e.to_string()),
                    }
                }

                match (peer_res, ddc_ok, ddc_err) {
                    (Ok((ep, _, _)), true, _) => SwitchResult {
                        ok: true,
                        target: "windows".to_string(),
                        mode: "dual".to_string(),
                        ddc_sent: true,
                        peer_called: true,
                        message: format!(
                            "已唤醒 Windows ({}) 双屏并切回输入源 {}",
                            ep, cfg.win_input_code
                        ),
                        error: None,
                    },
                    (Ok((ep, _, _)), false, err) => SwitchResult {
                        ok: !send_ddc,
                        target: "windows".to_string(),
                        mode: "dual".to_string(),
                        ddc_sent: false,
                        peer_called: true,
                        message: format!("Windows ({}) 已恢复双屏，但本地 DDC/CI 切换失败", ep),
                        error: err,
                    },
                    (Err(peer_err), true, _) => SwitchResult {
                        ok: false,
                        target: "windows".to_string(),
                        mode: "unknown".to_string(),
                        ddc_sent: true,
                        peer_called: false,
                        message: "已本地切换显示器输入源，但未连上 Windows 主机".to_string(),
                        error: Some(peer_err),
                    },
                    (Err(peer_err), false, err) => SwitchResult {
                        ok: false,
                        target: "windows".to_string(),
                        mode: "unknown".to_string(),
                        ddc_sent: false,
                        peer_called: false,
                        message: "无法连接 Windows 主机，且本地 DDC/CI 切换失败".to_string(),
                        error: Some(format!(
                            "Peer: {}; DDC: {}",
                            peer_err,
                            err.unwrap_or_else(|| "unknown".into())
                        )),
                    },
                }
            }
        };

        self.record_activity(
            "切换到 Windows",
            source,
            result.ok,
            result
                .error
                .as_deref()
                .unwrap_or(&result.message)
                .to_string(),
        );
        self.notify_changed();
        result
    }

    pub async fn toggle(&self, source: &str) -> SwitchResult {
        let cfg = self.get_config();
        match cfg.role {
            AppRole::WindowsHost => {
                let status = self.local_status(false);
                if status.mode == "dual" {
                    self.switch_to_mac(source).await
                } else {
                    self.switch_to_win(true, source).await
                }
            }
            AppRole::MacClient => {
                let peer = self.test_peer().await;
                if let Some(ref mode) = peer.mode {
                    if mode == "dual" {
                        return self.switch_to_mac(source).await;
                    } else if mode == "single" {
                        return self.switch_to_win(true, source).await;
                    }
                }
                let local = self.local_status(false);
                if local.shared_monitor_active {
                    self.switch_to_win(true, source).await
                } else {
                    self.switch_to_mac(source).await
                }
            }
        }
    }
}
