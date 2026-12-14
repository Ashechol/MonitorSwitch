import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { LayoutDashboard, Cable, Settings2 } from "lucide-react";
import { api } from "./api";
import { Header } from "./components/Header";
import { DashboardTab } from "./components/DashboardTab";
import { SetupTab } from "./components/SetupTab";
import { SettingsTab } from "./components/SettingsTab";
import type {
  ActivityEvent,
  AppConfig,
  AppInfo,
  DiscoveredPeer,
  LocalStatus,
  LogEntry,
  PeerStatus,
  SwitchResult,
  ThemeMode,
} from "./types";

type TabId = "dashboard" | "setup" | "settings";

const DEFAULT_CONFIG: AppConfig = {
  role: "windows_host",
  listenPort: 18765,
  token: "",
  peerHost: "",
  peerIp: "",
  peerPort: 18765,
  sharedMonitorMatch: "",
  keepMonitorMatch: "",
  winInputCode: 15,
  macInputCode: 16,
  delayBeforeDdcMs: 300,
  ddcRetries: 3,
  trayClickAction: "toggle",
  startMinimized: true,
  showNotifications: true,
  theme: "system",
};

export default function App() {
  const [tab, setTab] = useState<TabId>("dashboard");
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [config, setConfig] = useState<AppConfig>(DEFAULT_CONFIG);
  const [draft, setDraft] = useState<AppConfig>(DEFAULT_CONFIG);
  const [status, setStatus] = useState<LocalStatus | null>(null);
  const [peer, setPeer] = useState<PeerStatus | null>(null);
  const [discoveredPeers, setDiscoveredPeers] = useState<DiscoveredPeer[]>([]);
  const [activities, setActivities] = useState<ActivityEvent[]>([]);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [autostart, setAutostart] = useState(false);

  const [refreshing, setRefreshing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [scanningPeers, setScanningPeers] = useState(false);
  const [hasScannedPeers, setHasScannedPeers] = useState(false);
  const [testingPeer, setTestingPeer] = useState(false);
  const [busyAction, setBusyAction] = useState<"toggle" | "mac" | "win" | null>(null);
  const [lastResult, setLastResult] = useState<SwitchResult | null>(null);
  const [toast, setToast] = useState<{ text: string; tone: "ok" | "err" } | null>(null);

  const showToast = useCallback((text: string, tone: "ok" | "err" = "ok") => {
    setToast({ text, tone });
    setTimeout(() => {
      setToast((prev) => (prev?.text === text ? null : prev));
    }, 3200);
  }, []);

  const dirty = useMemo(
    () => JSON.stringify(config) !== JSON.stringify(draft),
    [config, draft]
  );

  // Apply light/dark/system theme class on <html>
  useEffect(() => {
    const root = document.documentElement;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark =
        config.theme === "dark" || (config.theme === "system" && mq.matches);
      root.classList.toggle("dark", dark);
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [config.theme]);

  const refreshAll = useCallback(async (readVcp = false) => {
    setRefreshing(true);
    try {
      const [info, cfg, st, acts, lg, auto] = await Promise.all([
        api.getAppInfo(),
        api.getConfig(),
        api.getLocalStatus(readVcp),
        api.getRecentActivities(),
        api.getLogs(),
        api.getAutostart(),
      ]);
      setAppInfo(info);
      setConfig(cfg);
      setDraft((prev) => (prev.token === "" ? cfg : prev));
      setStatus(st);
      setActivities(acts);
      setLogs(lg);
      setAutostart(auto);

      if (cfg.role === "mac_client" && (cfg.peerHost.trim() || cfg.peerIp.trim())) {
        api.testPeerConnection().then(setPeer).catch(() => {});
      }
    } catch (err) {
      showToast(`读取状态失败: ${String(err)}`, "err");
    } finally {
      setRefreshing(false);
    }
  }, [showToast]);

  useEffect(() => {
    refreshAll(true);
    let unlisten: (() => void) | undefined;
    listen("state-changed", () => {
      refreshAll(false);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [refreshAll]);

  const handleDraftPatch = useCallback((patch: Partial<AppConfig>) => {
    setDraft((prev) => ({ ...prev, ...patch }));
  }, []);

  const handleSave = useCallback(async () => {
    setSaving(true);
    try {
      const saved = await api.saveConfig(draft);
      setConfig(saved);
      setDraft(saved);
      showToast("配置已保存并生效");
      await refreshAll(false);
    } catch (err) {
      showToast(`保存失败: ${String(err)}`, "err");
    } finally {
      setSaving(false);
    }
  }, [draft, refreshAll, showToast]);

  const handleCycleTheme = useCallback(async () => {
    const order: ThemeMode[] = ["system", "light", "dark"];
    const next = order[(order.indexOf(config.theme) + 1) % order.length];
    const updated = { ...config, theme: next };
    try {
      const saved = await api.saveConfig(updated);
      setConfig(saved);
      setDraft((prev) => ({ ...prev, theme: saved.theme }));
    } catch {
      // ignore
    }
  }, [config]);

  const handleTestPeer = useCallback(async () => {
    setTestingPeer(true);
    try {
      if (dirty) {
        const saved = await api.saveConfig(draft);
        setConfig(saved);
        setDraft(saved);
      }
      const res = await api.testPeerConnection();
      setPeer(res);
      if (res.reachable) {
        showToast(`已连接 ${res.host ?? res.endpoint} (${res.latencyMs}ms)`);
      } else {
        showToast(res.error || "无法连接对端", "err");
      }
    } catch (err) {
      showToast(String(err), "err");
    } finally {
      setTestingPeer(false);
    }
  }, [dirty, draft, showToast]);

  const handleScanPeers = useCallback(async () => {
    setScanningPeers(true);
    try {
      const found = await api.discoverPeers(2000);
      setDiscoveredPeers(found);
      setHasScannedPeers(true);
      if (found.length === 0) {
        showToast("局域网内暂未发现其他 MonitorSwitch 设备", "err");
      } else {
        showToast(`扫描完成，发现 ${found.length} 台设备`);
      }
    } catch (err) {
      setHasScannedPeers(true);
      showToast(`扫描失败: ${String(err)}`, "err");
    } finally {
      setScanningPeers(false);
    }
  }, [showToast]);

  const handleGenerateToken = useCallback(async () => {
    const token = await api.generateNewToken();
    setDraft((prev) => ({ ...prev, token }));
    showToast("已生成新随机 Token，请记得保存并同步到另一端");
  }, [showToast]);

  const runSwitch = useCallback(
    async (kind: "toggle" | "mac" | "win") => {
      setBusyAction(kind);
      try {
        const res =
          kind === "toggle"
            ? await api.toggleMonitor()
            : kind === "mac"
              ? await api.switchToMac()
              : await api.switchToWin(true);
        setLastResult(res);
        await refreshAll(false);
      } catch (err) {
        showToast(`切换执行异常: ${String(err)}`, "err");
      } finally {
        setBusyAction(null);
      }
    },
    [refreshAll, showToast]
  );

  const handleToggleAutostart = useCallback(
    async (next: boolean) => {
      try {
        const actual = await api.setAutostart(next);
        setAutostart(actual);
        showToast(actual ? "已开启开机自动启动" : "已关闭开机自动启动");
      } catch (err) {
        showToast(`设置开机自启失败: ${String(err)}`, "err");
      }
    },
    [showToast]
  );

  const handleConfigureFirewall = useCallback(async () => {
    try {
      const msg = await api.configureWindowsFirewall();
      showToast(msg);
      const lg = await api.getLogs();
      setLogs(lg);
    } catch (err) {
      showToast(String(err), "err");
    }
  }, [showToast]);

  const handleImportLegacy = useCallback(async () => {
    try {
      const merged = await api.importLegacyConfig();
      setConfig(merged);
      setDraft(merged);
      showToast("已成功导入旧版 v0.1 配置");
      await refreshAll(false);
    } catch (err) {
      showToast(String(err), "err");
    }
  }, [refreshAll, showToast]);

  const handleCopyDiagnostics = useCallback(async () => {
    try {
      const text = await api.getDiagnosticsText();
      await navigator.clipboard.writeText(text);
      showToast("诊断信息已复制到剪贴板");
      return true;
    } catch {
      showToast("复制诊断信息失败", "err");
      return false;
    }
  }, [showToast]);

  return (
    <div className="h-full flex flex-col bg-slate-50 dark:bg-slate-950 text-slate-900 dark:text-slate-100 select-none">
      <Header
        config={config}
        status={status}
        peer={peer}
        refreshing={refreshing}
        onRefresh={() => refreshAll(true)}
        onCycleTheme={handleCycleTheme}
        onTestPeer={handleTestPeer}
      />

      {/* Segmented Tab Bar */}
      <nav className="px-4 pt-3 pb-2 shrink-0">
        <div className="grid grid-cols-3 gap-1 p-1 rounded-xl bg-slate-200/70 dark:bg-slate-900 border border-slate-200/80 dark:border-slate-800/90">
          {[
            { id: "dashboard" as const, label: "切换控制", icon: LayoutDashboard },
            { id: "setup" as const, label: "显示器与配对", icon: Cable },
            { id: "settings" as const, label: "偏好与诊断", icon: Settings2 },
          ].map((item) => {
            const Icon = item.icon;
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setTab(item.id)}
                className={`py-1.5 px-2 rounded-lg text-[12px] font-medium flex items-center justify-center gap-1.5 transition-all cursor-pointer ${
                  active
                    ? "bg-white dark:bg-slate-800 text-slate-900 dark:text-white shadow-xs"
                    : "text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-slate-200"
                }`}
              >
                <Icon className="w-3.5 h-3.5" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>
      </nav>

      {/* Scrollable Tab Content */}
      <main className="flex-1 overflow-y-auto px-4 pb-4 pt-1 select-text">
        {tab === "dashboard" && (
          <DashboardTab
            config={config}
            status={status}
            peer={peer}
            activities={activities}
            busyAction={busyAction}
            lastResult={lastResult}
            onToggle={() => runSwitch("toggle")}
            onSwitchToMac={() => runSwitch("mac")}
            onSwitchToWin={() => runSwitch("win")}
          />
        )}

        {tab === "setup" && (
          <SetupTab
            draft={draft}
            dirty={dirty}
            saving={saving}
            displays={status?.displays ?? []}
            serverError={status?.serverError ?? null}
            listenPort={status?.listenPort ?? config.listenPort}
            appOs={appInfo?.os ?? ""}
            peerStatus={peer}
            discoveredPeers={discoveredPeers}
            hasScannedPeers={hasScannedPeers}
            scanningPeers={scanningPeers}
            testingPeer={testingPeer}
            refreshingDisplays={refreshing}
            onChange={handleDraftPatch}
            onSave={handleSave}
            onRefreshDisplays={() => refreshAll(true)}
            onScanPeers={handleScanPeers}
            onTestPeer={handleTestPeer}
            onGenerateToken={handleGenerateToken}
          />
        )}

        {tab === "settings" && (
          <SettingsTab
            draft={draft}
            appInfo={appInfo}
            dirty={dirty}
            saving={saving}
            autostart={autostart}
            logs={logs}
            onChange={handleDraftPatch}
            onSave={handleSave}
            onToggleAutostart={handleToggleAutostart}
            onConfigureFirewall={handleConfigureFirewall}
            onImportLegacy={handleImportLegacy}
            onRefreshLogs={() => api.getLogs().then(setLogs)}
            onClearLogs={() => api.clearLogs().then(() => setLogs([]))}
            onCopyDiagnostics={handleCopyDiagnostics}
          />
        )}
      </main>

      {/* Subtle Floating Toast */}
      {toast && (
        <div className="fixed bottom-3 left-1/2 -translate-x-1/2 z-50 max-w-[90%]">
          <div
            className={`px-3.5 py-2 rounded-xl text-[11.5px] font-medium shadow-lg border backdrop-blur-md ${
              toast.tone === "ok"
                ? "bg-slate-900/90 dark:bg-slate-100/95 text-white dark:text-slate-900 border-slate-700/60 dark:border-slate-300"
                : "bg-rose-600/95 text-white border-rose-400/50"
            }`}
          >
            {toast.text}
          </div>
        </div>
      )}
    </div>
  );
}
