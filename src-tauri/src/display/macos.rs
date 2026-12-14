use crate::display::{matches_display, DisplayInfo};
use crate::logger::AppLogger;
use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

const VCP_INPUT_SELECT: u8 = 0x60;

extern "C" {
    fn msw_mac_list_displays(out_json: *mut c_char, out_cap: i32, read_vcp: i32) -> i32;
    fn msw_mac_set_vcp(display_id: u32, vcp_code: u8, value: u16, retries: i32) -> i32;
}

pub fn query_displays(only_active: bool, read_vcp: bool) -> Vec<DisplayInfo> {
    let mut buf = vec![0u8; 32 * 1024];
    let rc = unsafe {
        msw_mac_list_displays(
            buf.as_mut_ptr() as *mut c_char,
            buf.len() as i32,
            if read_vcp { 1 } else { 0 },
        )
    };
    if rc < 0 {
        return Vec::new();
    }

    let cstr = unsafe { CStr::from_ptr(buf.as_ptr() as *const c_char) };
    let json = match cstr.to_str() {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };

    let mut items: Vec<DisplayInfo> = serde_json::from_str(json).unwrap_or_default();
    if only_active {
        items.retain(|d| d.active);
    }
    items
}

fn find_m1ddc_binary() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/m1ddc"),
        PathBuf::from("/usr/local/bin/m1ddc"),
    ];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".local").join("bin").join("m1ddc"));
    }
    for path in candidates {
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(output) = Command::new("/usr/bin/which").arg("m1ddc").output() {
        if output.status.success() {
            let p = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !p.is_empty() {
                let pb = PathBuf::from(p);
                if pb.is_file() {
                    return Some(pb);
                }
            }
        }
    }
    None
}

fn switch_via_m1ddc(
    display_match: &str,
    vcp_input_code: u8,
    retries: u8,
    logger: &AppLogger,
) -> Result<(), String> {
    let m1ddc = find_m1ddc_binary().ok_or_else(|| {
        "Native IOAVService DDC/CI failed and m1ddc fallback binary was not found".to_string()
    })?;

    let list_out = Command::new(&m1ddc)
        .args(["display", "list"])
        .output()
        .map_err(|e| format!("Failed to run m1ddc display list: {}", e))?;
    let list_text = String::from_utf8_lossy(&list_out.stdout);

    let mut target_idx = "1".to_string();
    let needle = display_match.trim().to_lowercase();
    if !needle.is_empty() {
        for line in list_text.lines() {
            if line.to_lowercase().contains(&needle) {
                if let (Some(start), Some(end)) = (line.find('['), line.find(']')) {
                    if start < end {
                        let id = line[start + 1..end].trim();
                        if !id.is_empty() {
                            target_idx = id.to_string();
                            break;
                        }
                    }
                }
            }
        }
    }

    let attempts = retries.max(1);
    for attempt in 1..=attempts {
        let out = Command::new(&m1ddc)
            .args([
                "display",
                &target_idx,
                "set",
                "input",
                &vcp_input_code.to_string(),
            ])
            .output()
            .map_err(|e| format!("Failed to invoke m1ddc: {}", e))?;
        if out.status.success() {
            logger.info(format!(
                "m1ddc fallback succeeded: display={} input={} (attempt {}/{})",
                target_idx, vcp_input_code, attempt, attempts
            ));
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        logger.warn(format!(
            "m1ddc attempt {}/{} failed: {}",
            attempt, attempts, stderr
        ));
        if attempt < attempts {
            thread::sleep(Duration::from_millis(180));
        }
    }

    Err(format!(
        "m1ddc failed to switch display {} to input {}",
        target_idx, vcp_input_code
    ))
}

pub fn set_display_input(
    display_match: &str,
    vcp_input_code: u8,
    retries: u8,
    logger: &AppLogger,
) -> Result<(), String> {
    let active_displays = query_displays(true, false);
    let displays = if active_displays.is_empty() {
        query_displays(false, false)
    } else {
        active_displays
    };
    let target = displays
        .iter()
        .find(|d| matches_display(d, display_match))
        .or_else(|| displays.iter().find(|d| !d.is_primary))
        .or_else(|| displays.first());

    if let Some(d) = target {
        if let Ok(cg_id) = d.id.parse::<u32>() {
            let rc = unsafe {
                msw_mac_set_vcp(
                    cg_id,
                    VCP_INPUT_SELECT,
                    vcp_input_code as u16,
                    retries.max(1) as i32,
                )
            };
            if rc == 0 {
                logger.info(format!(
                    "Native Apple Silicon IOAVService DDC/CI succeeded on '{}' (CGID={}) -> input {}",
                    d.friendly_name, cg_id, vcp_input_code
                ));
                return Ok(());
            }
            logger.warn(format!(
                "Native IOAVService DDC/CI returned rc={} for '{}'; trying m1ddc fallback...",
                rc, d.friendly_name
            ));
        }
    } else {
        logger.warn("No matching online macOS display found; trying m1ddc fallback...");
    }

    switch_via_m1ddc(display_match, vcp_input_code, retries, logger)
}
