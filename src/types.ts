export type AppRole = "windows_host" | "mac_client";
export type TrayClickAction = "toggle" | "open_window";
export type ThemeMode = "system" | "light" | "dark";

export interface AppConfig {
  role: AppRole;
  listenPort: number;
  token: string;
  peerHost: string;
  peerIp: string;
  peerPort: number;
  sharedMonitorMatch: string;
  keepMonitorMatch: string;
  winInputCode: number;
  macInputCode: number;
  delayBeforeDdcMs: number;
  ddcRetries: number;
  trayClickAction: TrayClickAction;
  startMinimized: boolean;
  showNotifications: boolean;
  theme: ThemeMode;
}

export interface AppInfo {
  version: string;
  os: string;
  configPath: string;
  logPath: string;
  legacyConfigAvailable: boolean;
}

export interface DisplayInfo {
  id: string;
  friendlyName: string;
  modelCode: string;
  devicePath: string;
  gdiName: string;
  active: boolean;
  available: boolean;
  isPrimary: boolean;
  width: number;
  height: number;
  refreshRateHz: number | null;
  currentVcp60: number | null;
}

export interface LocalStatus {
  ok: boolean;
  app: string;
  version: string;
  host: string;
  localIp: string;
  role: AppRole;
  mode: string;
  sharedMonitorActive: boolean;
  keepMonitorActive: boolean;
  sharedMonitorVcp60: number | null;
  displays: DisplayInfo[];
  serverRunning: boolean;
  serverError: string | null;
  listenPort: number;
}

export interface PeerStatus {
  reachable: boolean;
  latencyMs: number | null;
  endpoint: string | null;
  host: string | null;
  mode: string | null;
  version: string | null;
  error: string | null;
}

export interface DiscoveredPeer {
  instanceName: string;
  host: string;
  ip: string;
  port: number;
  role: string;
  version: string;
}

export interface SwitchResult {
  ok: boolean;
  target: string;
  mode: string;
  ddcSent: boolean;
  peerCalled: boolean;
  message: string;
  error: string | null;
}

export interface ActivityEvent {
  id: number;
  timestamp: string;
  action: string;
  source: string;
  ok: boolean;
  detail: string;
}

export interface LogEntry {
  timestamp: string;
  level: string;
  message: string;
}

export const INPUT_PRESETS: { label: string; code: number }[] = [
  { label: "DP-1 (15 / 0x0F)", code: 15 },
  { label: "DP-2 / USB-C (16 / 0x10)", code: 16 },
  { label: "HDMI-1 (17 / 0x11)", code: 17 },
  { label: "HDMI-2 (18 / 0x12)", code: 18 },
  { label: "USB-C Alt (27 / 0x1B)", code: 27 },
];

export function formatVcpInput(code: number | null | undefined): string {
  if (code == null) return "未读取";
  const preset = INPUT_PRESETS.find((p) => p.code === code);
  if (preset) return preset.label.split(" (")[0] + ` (${code})`;
  return `VCP ${code} (0x${code.toString(16).toUpperCase().padStart(2, "0")})`;
}
