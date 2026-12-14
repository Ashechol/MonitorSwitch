use crate::display::{extract_edid_model_code, matches_display, DisplayInfo};
use crate::logger::AppLogger;
use std::collections::HashMap;
use std::mem::size_of;
use std::process::Command;
use std::thread;
use std::time::Duration;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, QueryDisplayConfig, SetDisplayConfig, SetVCPFeature,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
    DISPLAYCONFIG_MODE_INFO_TYPE_TARGET, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, PHYSICAL_MONITOR, QDC_ALL_PATHS, QDC_ONLY_ACTIVE_PATHS,
    SDC_ALLOW_CHANGES, SDC_APPLY, SDC_SAVE_TO_DATABASE, SDC_TOPOLOGY_EXTEND,
    SDC_USE_SUPPLIED_DISPLAY_CONFIG,
};
use windows::Win32::Foundation::{BOOL, ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};

const MONITORINFOF_PRIMARY_FLAG: u32 = 1;
const DISPLAYCONFIG_PATH_ACTIVE: u32 = 1;
const DISPLAYCONFIG_PATH_MODE_IDX_INVALID: u32 = 0xFFFF_FFFF;
const VCP_INPUT_SELECT: u8 = 0x60;

struct RawDisplayEntry {
    info: DisplayInfo,
    path_info: DISPLAYCONFIG_PATH_INFO,
}

struct PhysicalMonitorsGuard {
    monitors: Vec<PHYSICAL_MONITOR>,
}

impl Drop for PhysicalMonitorsGuard {
    fn drop(&mut self) {
        if !self.monitors.is_empty() {
            unsafe {
                let _ = DestroyPhysicalMonitors(&self.monitors);
            }
        }
    }
}

fn utf16_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

struct PrimaryLookup {
    map: HashMap<String, (bool, u32, u32)>,
}

unsafe extern "system" fn enum_monitor_info_cb(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let state = &mut *(lparam.0 as *mut PrimaryLookup);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut mi.monitorInfo as *mut MONITORINFO).as_bool() {
        let gdi = utf16_slice_to_string(&mi.szDevice).to_uppercase();
        let is_primary = (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY_FLAG) != 0;
        let width = (mi.monitorInfo.rcMonitor.right - mi.monitorInfo.rcMonitor.left).max(0) as u32;
        let height =
            (mi.monitorInfo.rcMonitor.bottom - mi.monitorInfo.rcMonitor.top).max(0) as u32;
        state.map.insert(gdi, (is_primary, width, height));
    }
    BOOL(1)
}

fn query_gdi_monitor_metrics() -> HashMap<String, (bool, u32, u32)> {
    let mut state = PrimaryLookup {
        map: HashMap::new(),
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_monitor_info_cb),
            LPARAM(&mut state as *mut PrimaryLookup as isize),
        );
    }
    state.map
}

fn query_raw_displays(only_active: bool, read_vcp: bool) -> Vec<RawDisplayEntry> {
    let flags = if only_active {
        QDC_ONLY_ACTIVE_PATHS
    } else {
        QDC_ALL_PATHS
    };

    let mut path_count: u32 = 0;
    let mut mode_count: u32 = 0;
    let rc = unsafe { GetDisplayConfigBufferSizes(flags, &mut path_count, &mut mode_count) };
    if rc != ERROR_SUCCESS || path_count == 0 {
        return Vec::new();
    }

    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    let rc = unsafe {
        QueryDisplayConfig(
            flags,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
    };
    if rc != ERROR_SUCCESS {
        return Vec::new();
    }
    paths.truncate(path_count as usize);
    modes.truncate(mode_count as usize);

    let gdi_metrics = query_gdi_monitor_metrics();
    let mut by_device_path: HashMap<String, usize> = HashMap::new();
    let mut entries: Vec<RawDisplayEntry> = Vec::new();

    for path in paths {
        if !path.targetInfo.targetAvailable.as_bool() {
            continue;
        }

        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        target.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
        target.header.adapterId = path.targetInfo.adapterId;
        target.header.id = path.targetInfo.id;

        if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0 {
            continue;
        }

        let dev_path = utf16_slice_to_string(&target.monitorDevicePath);
        if dev_path.is_empty() {
            continue;
        }
        let friendly = utf16_slice_to_string(&target.monitorFriendlyDeviceName);
        let model_code = extract_edid_model_code(&dev_path);
        let active = (path.flags & DISPLAYCONFIG_PATH_ACTIVE) != 0;

        let mut gdi_name = String::new();
        if active {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } == 0 {
                gdi_name = utf16_slice_to_string(&source.viewGdiDeviceName);
            }
        }

        let (mut is_primary, mut width, mut height) = gdi_metrics
            .get(&gdi_name.to_uppercase())
            .copied()
            .unwrap_or((false, 0, 0));

        // Pull exact physical pixel resolution & refresh rate from modes array if available
        let src_idx = unsafe { path.sourceInfo.Anonymous.modeInfoIdx };
        if src_idx != DISPLAYCONFIG_PATH_MODE_IDX_INVALID && (src_idx as usize) < modes.len() {
            let m = &modes[src_idx as usize];
            if m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
                let sm = unsafe { m.Anonymous.sourceMode };
                if sm.width > 0 && sm.height > 0 {
                    width = sm.width;
                    height = sm.height;
                }
                if sm.position.x == 0 && sm.position.y == 0 && active {
                    is_primary = true;
                }
            }
        }

        let mut refresh_rate_hz: Option<f32> = None;
        let tgt_idx = unsafe { path.targetInfo.Anonymous.modeInfoIdx };
        if tgt_idx != DISPLAYCONFIG_PATH_MODE_IDX_INVALID && (tgt_idx as usize) < modes.len() {
            let m = &modes[tgt_idx as usize];
            if m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET {
                let tm = unsafe { m.Anonymous.targetMode };
                let num = tm.targetVideoSignalInfo.vSyncFreq.Numerator;
                let den = tm.targetVideoSignalInfo.vSyncFreq.Denominator;
                if den > 0 && num > 0 {
                    refresh_rate_hz = Some(((num as f32 / den as f32) * 10.0).round() / 10.0);
                }
            }
        }
        if refresh_rate_hz.is_none()
            && path.targetInfo.refreshRate.Denominator > 0
            && path.targetInfo.refreshRate.Numerator > 0
        {
            let num = path.targetInfo.refreshRate.Numerator;
            let den = path.targetInfo.refreshRate.Denominator;
            refresh_rate_hz = Some(((num as f32 / den as f32) * 10.0).round() / 10.0);
        }

        let key = dev_path.to_lowercase();
        if let Some(&idx) = by_device_path.get(&key) {
            if active && !entries[idx].info.active {
                entries[idx].info.active = true;
                entries[idx].info.gdi_name = gdi_name;
                entries[idx].info.is_primary = is_primary;
                entries[idx].info.width = width;
                entries[idx].info.height = height;
                entries[idx].info.refresh_rate_hz = refresh_rate_hz;
                entries[idx].path_info = path;
            }
        } else {
            let display_name = if !friendly.is_empty() {
                friendly
            } else if !model_code.is_empty() {
                model_code.clone()
            } else {
                "Unknown Display".to_string()
            };

            let info = DisplayInfo {
                id: dev_path.clone(),
                friendly_name: display_name,
                model_code,
                device_path: dev_path,
                gdi_name,
                active,
                available: path.targetInfo.targetAvailable.as_bool(),
                is_primary,
                width,
                height,
                refresh_rate_hz,
                current_vcp60: None,
            };
            let idx = entries.len();
            by_device_path.insert(key, idx);
            entries.push(RawDisplayEntry {
                info,
                path_info: path,
            });
        }
    }

    if read_vcp {
        for entry in &mut entries {
            if entry.info.active && !entry.info.gdi_name.is_empty() {
                entry.info.current_vcp60 = get_vcp_by_gdi_name(&entry.info.gdi_name, VCP_INPUT_SELECT);
            }
        }
    }

    entries
}

pub fn query_displays(only_active: bool, read_vcp: bool) -> Vec<DisplayInfo> {
    query_raw_displays(only_active, read_vcp)
        .into_iter()
        .map(|e| e.info)
        .collect()
}

struct FindHmonitorState {
    target_gdi_upper: String,
    found: Option<HMONITOR>,
}

unsafe extern "system" fn find_hmonitor_cb(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let state = &mut *(lparam.0 as *mut FindHmonitorState);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut mi.monitorInfo as *mut MONITORINFO).as_bool() {
        let gdi = utf16_slice_to_string(&mi.szDevice).to_uppercase();
        if gdi == state.target_gdi_upper {
            state.found = Some(hmonitor);
            return BOOL(0);
        }
    }
    BOOL(1)
}

fn find_hmonitor_by_gdi(gdi_name: &str) -> Option<HMONITOR> {
    if gdi_name.is_empty() {
        return None;
    }
    let mut state = FindHmonitorState {
        target_gdi_upper: gdi_name.to_uppercase(),
        found: None,
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(find_hmonitor_cb),
            LPARAM(&mut state as *mut FindHmonitorState as isize),
        );
    }
    state.found
}

fn open_physical_monitors(hmonitor: HMONITOR) -> Result<PhysicalMonitorsGuard, String> {
    let mut count: u32 = 0;
    unsafe {
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmonitor, &mut count)
            .map_err(|e| format!("GetNumberOfPhysicalMonitorsFromHMONITOR failed: {}", e))?;
    }
    if count == 0 {
        return Err("No physical monitors returned by dxva2".to_string());
    }
    let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
    unsafe {
        GetPhysicalMonitorsFromHMONITOR(hmonitor, &mut monitors)
            .map_err(|e| format!("GetPhysicalMonitorsFromHMONITOR failed: {}", e))?;
    }
    Ok(PhysicalMonitorsGuard { monitors })
}

pub fn get_vcp_by_gdi_name(gdi_name: &str, vcp_code: u8) -> Option<u32> {
    let hmon = find_hmonitor_by_gdi(gdi_name)?;
    let guard = open_physical_monitors(hmon).ok()?;
    let handle = guard.monitors.first()?.hPhysicalMonitor;
    for _ in 0..2 {
        let mut current: u32 = 0;
        let mut maximum: u32 = 0;
        let ok = unsafe {
            GetVCPFeatureAndVCPFeatureReply(handle, vcp_code, None, &mut current, Some(&mut maximum))
        };
        if ok != 0 {
            return Some(current & 0xFF);
        }
        thread::sleep(Duration::from_millis(60));
    }
    None
}

pub fn set_vcp_by_gdi_name(
    gdi_name: &str,
    vcp_code: u8,
    new_value: u32,
    retries: u8,
    logger: &AppLogger,
) -> Result<(), String> {
    let hmon = find_hmonitor_by_gdi(gdi_name)
        .ok_or_else(|| format!("HMONITOR not found for GDI device {}", gdi_name))?;
    let guard = open_physical_monitors(hmon)?;
    let handle = guard
        .monitors
        .first()
        .ok_or_else(|| "Empty physical monitor array".to_string())?
        .hPhysicalMonitor;

    let max_attempts = retries.max(1);
    for attempt in 1..=max_attempts {
        let ok = unsafe { SetVCPFeature(handle, vcp_code, new_value) };
        if ok != 0 {
            logger.info(format!(
                "DDC/CI SetVCP(0x{:02X} = 0x{:02X}) succeeded on {} (attempt {}/{})",
                vcp_code, new_value, gdi_name, attempt, max_attempts
            ));
            return Ok(());
        }
        logger.warn(format!(
            "DDC/CI SetVCP failed on {} (attempt {}/{})",
            gdi_name, attempt, max_attempts
        ));
        if attempt < max_attempts {
            thread::sleep(Duration::from_millis(100));
        }
    }

    Err(format!(
        "DDC/CI SetVCP(0x{:02X}=0x{:02X}) failed after {} attempts on {}",
        vcp_code, new_value, max_attempts, gdi_name
    ))
}

pub fn set_display_input(
    display_match: &str,
    vcp_input_code: u8,
    retries: u8,
    logger: &AppLogger,
) -> Result<(), String> {
    let displays = query_raw_displays(true, false);
    let target = displays
        .iter()
        .find(|d| matches_display(&d.info, display_match))
        .ok_or_else(|| format!("Active display matching '{}' not found", display_match))?;

    set_vcp_by_gdi_name(
        &target.info.gdi_name,
        VCP_INPUT_SELECT,
        vcp_input_code as u32,
        retries,
        logger,
    )
}

pub fn switch_to_mac_topology(
    shared_match: &str,
    keep_match: &str,
    mac_input_code: u8,
    delay_ms: u64,
    ddc_retries: u8,
    logger: &AppLogger,
) -> Result<(bool, i32), String> {
    let all = query_raw_displays(false, false);

    let shared_mon = all.iter().find(|d| matches_display(&d.info, shared_match));
    let keep_mon = all
        .iter()
        .find(|d| matches_display(&d.info, keep_match))
        .or_else(|| {
            if keep_match.trim().is_empty() {
                all.iter()
                    .find(|d| d.info.active && !matches_display(&d.info, shared_match))
            } else {
                None
            }
        })
        .ok_or_else(|| {
            format!(
                "Keep monitor ('{}') not found among {} detected display(s).",
                keep_match,
                all.len()
            )
        })?;

    let mut ddc_sent = false;
    if let Some(shared) = shared_mon {
        if shared.info.active && !shared.info.gdi_name.is_empty() {
            match set_vcp_by_gdi_name(
                &shared.info.gdi_name,
                VCP_INPUT_SELECT,
                mac_input_code as u32,
                ddc_retries,
                logger,
            ) {
                Ok(()) => {
                    ddc_sent = true;
                }
                Err(e) => {
                    logger.warn(format!("DDC/CI before single-screen failed: {}", e));
                }
            }
            if delay_ms > 0 {
                thread::sleep(Duration::from_millis(delay_ms));
            }
        } else {
            logger.info("Shared monitor is already inactive in Windows; skipping DDC/CI switch.");
        }
    } else {
        logger.warn(format!(
            "Shared monitor '{}' not found; proceeding to single-screen topology for '{}'.",
            shared_match, keep_mon.info.friendly_name
        ));
    }

    let mut path = keep_mon.path_info;
    path.flags = DISPLAYCONFIG_PATH_ACTIVE;
    path.sourceInfo.id = 0;
    path.sourceInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
    path.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

    let flags = SDC_APPLY
        | SDC_USE_SUPPLIED_DISPLAY_CONFIG
        | SDC_ALLOW_CHANGES
        | SDC_SAVE_TO_DATABASE;

    let rc = unsafe { SetDisplayConfig(Some(&[path]), None, flags) };
    logger.info(format!(
        "SetDisplayConfig(Single '{}') rc={}",
        keep_mon.info.friendly_name, rc
    ));

    if rc == 0 {
        Ok((ddc_sent, rc))
    } else {
        Err(format!("SetDisplayConfig(Single) failed with code {}", rc))
    }
}

pub fn switch_to_win_topology(
    shared_match: &str,
    keep_match: &str,
    win_input_code: u8,
    send_ddc: bool,
    ddc_retries: u8,
    logger: &AppLogger,
) -> Result<(bool, i32), String> {
    let mut rc = unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_TOPOLOGY_EXTEND) };
    logger.info(format!("SetDisplayConfig(TOPOLOGY_EXTEND) rc={}", rc));

    thread::sleep(Duration::from_millis(250));
    let mut after = query_raw_displays(false, false);

    let mut shared_idx = after
        .iter()
        .position(|d| matches_display(&d.info, shared_match));
    let keep_idx = after
        .iter()
        .position(|d| matches_display(&d.info, keep_match))
        .or_else(|| {
            if keep_match.trim().is_empty() {
                after
                    .iter()
                    .position(|d| !matches_display(&d.info, shared_match))
            } else {
                None
            }
        });

    let need_fallback = rc != 0
        || shared_idx
            .map(|idx| !after[idx].info.active)
            .unwrap_or(false);

    if need_fallback {
        if let (Some(si), Some(ki)) = (shared_idx, keep_idx) {
            logger.info("Fallback: applying explicit 2-monitor SetDisplayConfig path config");
            let mut p1 = after[si].path_info;
            p1.flags = DISPLAYCONFIG_PATH_ACTIVE;
            p1.sourceInfo.id = 0;
            p1.sourceInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
            p1.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

            let mut p2 = after[ki].path_info;
            p2.flags = DISPLAYCONFIG_PATH_ACTIVE;
            p2.sourceInfo.id = 1;
            p2.sourceInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
            p2.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

            let flags = SDC_APPLY
                | SDC_USE_SUPPLIED_DISPLAY_CONFIG
                | SDC_ALLOW_CHANGES
                | SDC_SAVE_TO_DATABASE;

            rc = unsafe { SetDisplayConfig(Some(&[p1, p2]), None, flags) };
            logger.info(format!("Fallback SetDisplayConfig(Dual) rc={}", rc));
            thread::sleep(Duration::from_millis(350));
            after = query_raw_displays(false, false);
            shared_idx = after
                .iter()
                .position(|d| matches_display(&d.info, shared_match));
        }
    }

    let mut ddc_sent = false;
    if send_ddc {
        if let Some(si) = shared_idx {
            if after[si].info.active && !after[si].info.gdi_name.is_empty() {
                thread::sleep(Duration::from_millis(400));
                match set_vcp_by_gdi_name(
                    &after[si].info.gdi_name,
                    VCP_INPUT_SELECT,
                    win_input_code as u32,
                    ddc_retries,
                    logger,
                ) {
                    Ok(()) => ddc_sent = true,
                    Err(e) => logger.warn(format!("DDC/CI after dual-screen failed: {}", e)),
                }
            }
        }
    }

    if rc == 0 {
        Ok((ddc_sent, rc))
    } else {
        Err(format!("SetDisplayConfig(Dual) failed with code {}", rc))
    }
}

pub fn configure_firewall_rule(port: u16, logger: &AppLogger) -> Result<String, String> {
    let tcp_rule_name = format!("MonitorSwitch LAN Sync (TCP {})", port);
    let mdns_rule_name = "MonitorSwitch mDNS Discovery (UDP 5353)";
    let ps_inner = format!(
        "Remove-NetFirewallRule -DisplayName '{0}' -ErrorAction SilentlyContinue; \
         New-NetFirewallRule -DisplayName '{0}' -Direction Inbound -Action Allow -Protocol TCP -LocalPort {1} -Profile Private,Domain -RemoteAddress LocalSubnet | Out-Null; \
         Remove-NetFirewallRule -DisplayName '{2}' -ErrorAction SilentlyContinue; \
         New-NetFirewallRule -DisplayName '{2}' -Direction Inbound -Action Allow -Protocol UDP -LocalPort 5353 -Profile Private,Domain -RemoteAddress LocalSubnet | Out-Null",
        tcp_rule_name, port, mdns_rule_name
    );
    let escaped = ps_inner.replace('"', "`\"");
    let wrapper = format!(
        "Start-Process -FilePath powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile -ExecutionPolicy Bypass -Command \"{}\"';",
        escaped
    );

    logger.info(format!(
        "Requesting elevated Windows Firewall rules for TCP {} and mDNS UDP 5353",
        port
    ));

    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &wrapper])
        .status()
        .map_err(|e| format!("Failed to invoke PowerShell: {}", e))?;

    if status.success() {
        let msg = format!(
            "已配置 Windows 防火墙放行入站 TCP {} 与 mDNS UDP 5353 (LocalSubnet)",
            port
        );
        logger.info(msg.clone());
        Ok(msg)
    } else {
        Err("管理员权限确认被取消或防火墙命令执行失败".to_string())
    }
}
