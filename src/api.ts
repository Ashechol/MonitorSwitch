import { invoke } from "@tauri-apps/api/core";
import { enable as enableAutostart, disable as disableAutostart, isEnabled as isAutostartEnabled } from "@tauri-apps/plugin-autostart";
import type {
  ActivityEvent,
  AppConfig,
  AppInfo,
  DiscoveredPeer,
  DisplayInfo,
  LocalStatus,
  LogEntry,
  PeerStatus,
  SwitchResult,
} from "./types";

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (newConfig: AppConfig) => invoke<AppConfig>("save_config", { newConfig }),
  generateNewToken: () => invoke<string>("generate_new_token"),
  importLegacyConfig: () => invoke<AppConfig>("import_legacy_config"),
  listDisplays: (readVcp = true) => invoke<DisplayInfo[]>("list_displays", { readVcp }),
  getLocalStatus: (readVcp = false) => invoke<LocalStatus>("get_local_status", { readVcp }),
  testPeerConnection: () => invoke<PeerStatus>("test_peer_connection"),
  discoverPeers: (timeoutMs = 2000) => invoke<DiscoveredPeer[]>("discover_peers", { timeoutMs }),
  switchToMac: () => invoke<SwitchResult>("switch_to_mac"),
  switchToWin: (sendDdc = true) => invoke<SwitchResult>("switch_to_win", { sendDdc }),
  toggleMonitor: () => invoke<SwitchResult>("toggle_monitor"),
  getRecentActivities: () => invoke<ActivityEvent[]>("get_recent_activities"),
  getLogs: () => invoke<LogEntry[]>("get_logs"),
  clearLogs: () => invoke<void>("clear_logs"),
  getDiagnosticsText: () => invoke<string>("get_diagnostics_text"),
  configureWindowsFirewall: () => invoke<string>("configure_windows_firewall"),

  async getAutostart(): Promise<boolean> {
    try {
      return await isAutostartEnabled();
    } catch {
      return false;
    }
  },

  async setAutostart(enabled: boolean): Promise<boolean> {
    if (enabled) {
      await enableAutostart();
    } else {
      await disableAutostart();
    }
    return await isAutostartEnabled();
  },
};
