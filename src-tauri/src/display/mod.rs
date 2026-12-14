use crate::logger::AppLogger;
use serde::{Deserialize, Serialize};

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub id: String,
    pub friendly_name: String,
    pub model_code: String,
    pub device_path: String,
    pub gdi_name: String,
    pub active: bool,
    pub available: bool,
    pub is_primary: bool,
    pub width: u32,
    pub height: u32,
    pub refresh_rate_hz: Option<f32>,
    pub current_vcp60: Option<u32>,
}

pub fn matches_display(display: &DisplayInfo, pattern: &str) -> bool {
    let needle = pattern.trim();
    if needle.is_empty() {
        return false;
    }
    let needle_lower = needle.to_lowercase();
    display.device_path.to_lowercase().contains(&needle_lower)
        || display.friendly_name.to_lowercase().contains(&needle_lower)
        || display.model_code.to_lowercase().contains(&needle_lower)
        || display.id.to_lowercase().contains(&needle_lower)
        || display.gdi_name.to_lowercase().contains(&needle_lower)
}

pub fn extract_edid_model_code(device_path: &str) -> String {
    // Windows device path format: \\?\DISPLAY#TCL2011#5&...
    if let Some(after) = device_path.to_uppercase().split("DISPLAY#").nth(1) {
        if let Some(code) = after.split('#').next() {
            if !code.is_empty() {
                return code.to_string();
            }
        }
    }
    String::new()
}

pub fn list_displays(only_active: bool, read_vcp: bool) -> Vec<DisplayInfo> {
    #[cfg(target_os = "windows")]
    {
        windows::query_displays(only_active, read_vcp)
    }
    #[cfg(target_os = "macos")]
    {
        macos::query_displays(only_active, read_vcp)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (only_active, read_vcp);
        Vec::new()
    }
}

pub fn set_display_input(
    display_match: &str,
    vcp_input_code: u8,
    retries: u8,
    logger: &AppLogger,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::set_display_input(display_match, vcp_input_code, retries, logger)
    }
    #[cfg(target_os = "macos")]
    {
        macos::set_display_input(display_match, vcp_input_code, retries, logger)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (display_match, vcp_input_code, retries, logger);
        Err("DDC/CI switching is not supported on this OS".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_edid_code_from_windows_device_path() {
        assert_eq!(
            extract_edid_model_code(r"\\?\DISPLAY#TCL2011#5&1234abcd&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}"),
            "TCL2011"
        );
        assert_eq!(extract_edid_model_code("generic"), "");
    }

    #[test]
    fn matches_display_case_insensitively() {
        let d = DisplayInfo {
            id: "1".into(),
            friendly_name: "27C2A Pro".into(),
            model_code: "TCL2011".into(),
            device_path: r"\\?\DISPLAY#TCL2011#5&abc".into(),
            gdi_name: r"\\.\DISPLAY2".into(),
            active: true,
            available: true,
            is_primary: false,
            width: 3840,
            height: 2160,
            refresh_rate_hz: Some(160.0),
            current_vcp60: Some(15),
        };
        assert!(matches_display(&d, "tcl2011"));
        assert!(matches_display(&d, "27c2a"));
        assert!(!matches_display(&d, "AUS275C"));
        assert!(!matches_display(&d, ""));
    }
}
