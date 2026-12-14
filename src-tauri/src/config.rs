use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppRole {
    WindowsHost,
    MacClient,
}

impl Default for AppRole {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        {
            AppRole::MacClient
        }
        #[cfg(not(target_os = "macos"))]
        {
            AppRole::WindowsHost
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayClickAction {
    Toggle,
    OpenWindow,
}

impl Default for TrayClickAction {
    fn default() -> Self {
        TrayClickAction::Toggle
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        ThemeMode::System
    }
}

fn default_port() -> u16 {
    18765
}
fn default_win_input() -> u8 {
    15
}
fn default_mac_input() -> u8 {
    16
}
fn default_delay_ms() -> u64 {
    300
}
fn default_ddc_retries() -> u8 {
    3
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub role: AppRole,
    #[serde(default = "default_port")]
    pub listen_port: u16,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub peer_host: String,
    #[serde(default)]
    pub peer_ip: String,
    #[serde(default = "default_port")]
    pub peer_port: u16,
    #[serde(default)]
    pub shared_monitor_match: String,
    #[serde(default)]
    pub keep_monitor_match: String,
    #[serde(default = "default_win_input")]
    pub win_input_code: u8,
    #[serde(default = "default_mac_input")]
    pub mac_input_code: u8,
    #[serde(default = "default_delay_ms")]
    pub delay_before_ddc_ms: u64,
    #[serde(default = "default_ddc_retries")]
    pub ddc_retries: u8,
    #[serde(default)]
    pub tray_click_action: TrayClickAction,
    #[serde(default = "default_true")]
    pub start_minimized: bool,
    #[serde(default = "default_true")]
    pub show_notifications: bool,
    #[serde(default)]
    pub theme: ThemeMode,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            role: AppRole::default(),
            listen_port: default_port(),
            token: generate_token(),
            peer_host: String::new(),
            peer_ip: String::new(),
            peer_port: default_port(),
            shared_monitor_match: String::new(),
            keep_monitor_match: String::new(),
            win_input_code: default_win_input(),
            mac_input_code: default_mac_input(),
            delay_before_ddc_ms: default_delay_ms(),
            ddc_retries: default_ddc_retries(),
            tray_click_action: TrayClickAction::default(),
            start_minimized: true,
            show_notifications: true,
            theme: ThemeMode::default(),
        }
    }
}

pub fn generate_token() -> String {
    let mut bytes = [0u8; 24];
    OsRng.fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(4 + bytes.len() * 2);
    hex.push_str("msw_");
    for b in bytes {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("MonitorSwitch")
    }
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config")
            .join("monitorswitch")
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("monitorswitch")
    }
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn log_path() -> PathBuf {
    config_dir().join("monitorswitch.log")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyConfig {
    port: Option<u16>,
    token: Option<String>,
    switch_monitor_id: Option<String>,
    keep_monitor_id: Option<String>,
    win_host: Option<String>,
    win_ip: Option<String>,
    monitor_keyword: Option<String>,
    win_input_code: Option<u8>,
    mac_input_code: Option<u8>,
    delay_before_single_ms: Option<u64>,
    delay_before_ddc_ms: Option<u64>,
}

fn is_legacy_json(raw: &serde_json::Value) -> bool {
    let Some(obj) = raw.as_object() else {
        return false;
    };
    obj.contains_key("switchMonitorId")
        || obj.contains_key("keepMonitorId")
        || obj.contains_key("winHost")
        || obj.contains_key("monitorKeyword")
        || (obj.contains_key("port") && !obj.contains_key("listenPort"))
}

fn apply_legacy_fields(cfg: &mut AppConfig, legacy: LegacyConfig) {
    if let Some(p) = legacy.port {
        cfg.listen_port = p;
        cfg.peer_port = p;
    }
    if let Some(t) = legacy.token.filter(|s| !s.trim().is_empty()) {
        cfg.token = t;
    }
    if let Some(m) = legacy.switch_monitor_id.filter(|s| !s.trim().is_empty()) {
        cfg.shared_monitor_match = m;
    } else if let Some(m) = legacy.monitor_keyword.filter(|s| !s.trim().is_empty()) {
        cfg.shared_monitor_match = m;
    }
    if let Some(k) = legacy.keep_monitor_id.filter(|s| !s.trim().is_empty()) {
        cfg.keep_monitor_match = k;
    }
    if let Some(h) = legacy.win_host.filter(|s| !s.trim().is_empty()) {
        cfg.peer_host = h;
    }
    if let Some(ip) = legacy.win_ip.filter(|s| !s.trim().is_empty()) {
        cfg.peer_ip = ip;
    }
    if let Some(code) = legacy.win_input_code {
        cfg.win_input_code = code;
    }
    if let Some(code) = legacy.mac_input_code {
        cfg.mac_input_code = code;
    }
    if let Some(d) = legacy.delay_before_ddc_ms.or(legacy.delay_before_single_ms) {
        cfg.delay_before_ddc_ms = d;
    }
}

pub fn load_or_create_at(path: &Path) -> AppConfig {
    if let Ok(content) = fs::read_to_string(path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
            if is_legacy_json(&val) {
                if let Ok(legacy) = serde_json::from_value::<LegacyConfig>(val) {
                    let mut cfg = AppConfig::default();
                    apply_legacy_fields(&mut cfg, legacy);
                    if cfg.token.trim().is_empty() {
                        cfg.token = generate_token();
                    }
                    let _ = save_at(path, &cfg);
                    return cfg;
                }
            } else if let Ok(mut cfg) = serde_json::from_value::<AppConfig>(val) {
                let mut dirty = false;
                if cfg.token.trim().is_empty() {
                    cfg.token = generate_token();
                    dirty = true;
                }
                if cfg.ddc_retries == 0 {
                    cfg.ddc_retries = default_ddc_retries();
                    dirty = true;
                }
                if dirty {
                    let _ = save_at(path, &cfg);
                }
                return cfg;
            }
        }
    }

    let cfg = AppConfig::default();
    let _ = save_at(path, &cfg);
    cfg
}

pub fn load_or_create() -> AppConfig {
    load_or_create_at(&config_path())
}

pub fn save_at(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {}", e))?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;
    fs::write(path, json).map_err(|e| format!("Failed to write config: {}", e))
}

pub fn save(cfg: &AppConfig) -> Result<(), String> {
    save_at(&config_path(), cfg)
}

pub fn find_legacy_config_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join("MonitorSwitch").join("config.json"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".config").join("monitorswitch").join("config.json"));
        }
    }
    candidates.into_iter().filter(|p| p.exists()).collect()
}

pub fn import_legacy_from(path: &Path, base: &AppConfig) -> Result<AppConfig, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read legacy config {}: {}", path.display(), e))?;
    let val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON: {}", e))?;
    let legacy: LegacyConfig =
        serde_json::from_value(val).map_err(|e| format!("Failed to parse legacy fields: {}", e))?;
    let mut merged = base.clone();
    apply_legacy_fields(&mut merged, legacy);
    if merged.token.trim().is_empty() {
        merged.token = generate_token();
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_cryptographic_hex_token() {
        let t1 = generate_token();
        let t2 = generate_token();
        assert!(t1.starts_with("msw_"));
        assert_eq!(t1.len(), 4 + 48);
        assert_ne!(t1, t2);
    }

    #[test]
    fn imports_legacy_windows_config() {
        let dir = std::env::temp_dir().join(format!("msw_test_{}", generate_token()));
        fs::create_dir_all(&dir).unwrap();
        let legacy_path = dir.join("legacy.json");
        fs::write(
            &legacy_path,
            r#"{
                "port": 19999,
                "token": "demo_token_123",
                "switchMonitorId": "MON_SHARED",
                "keepMonitorId": "MON_KEEP",
                "winInputCode": 15,
                "macInputCode": 27,
                "delayBeforeSingleMs": 450
            }"#,
        )
        .unwrap();

        let base = AppConfig::default();
        let merged = import_legacy_from(&legacy_path, &base).unwrap();
        assert_eq!(merged.listen_port, 19999);
        assert_eq!(merged.token, "demo_token_123");
        assert_eq!(merged.shared_monitor_match, "MON_SHARED");
        assert_eq!(merged.keep_monitor_match, "MON_KEEP");
        assert_eq!(merged.mac_input_code, 27);
        assert_eq!(merged.delay_before_ddc_ms, 450);

        let _ = fs::remove_dir_all(&dir);
    }
}
