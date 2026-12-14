import { useState } from "react";
import {
  Shield,
  Sliders,
  Terminal,
  Copy,
  Check,
  Trash2,
  RefreshCw,
  Save,
  Loader2,
  FolderInput,
} from "lucide-react";
import type { AppConfig, AppInfo, LogEntry } from "../types";

interface SettingsTabProps {
  draft: AppConfig;
  appInfo: AppInfo | null;
  dirty: boolean;
  saving: boolean;
  autostart: boolean;
  logs: LogEntry[];
  onChange: (patch: Partial<AppConfig>) => void;
  onSave: () => void;
  onToggleAutostart: (next: boolean) => void;
  onConfigureFirewall: () => Promise<void>;
  onImportLegacy: () => Promise<void>;
  onRefreshLogs: () => void;
  onClearLogs: () => void;
  onCopyDiagnostics: () => Promise<boolean>;
}

function ToggleRow({
  label,
  desc,
  checked,
  onChange,
}: {
  label: string;
  desc: string;
  checked: boolean;
  onChange: (val: boolean) => void;
}) {
  return (
    <div className="flex items-center justify-between gap-3 py-1.5">
      <div className="min-w-0">
        <div className="text-[12px] font-medium text-slate-800 dark:text-slate-100">{label}</div>
        <div className="text-[11px] text-slate-500 dark:text-slate-400">{desc}</div>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`relative w-9 h-5 rounded-full transition-colors shrink-0 cursor-pointer ${
          checked ? "bg-blue-600" : "bg-slate-300 dark:bg-slate-700"
        }`}
      >
        <span
          className={`block w-3.5 h-3.5 rounded-full bg-white shadow-xs transition-transform ${
            checked ? "translate-x-4.5" : "translate-x-1"
          }`}
        />
      </button>
    </div>
  );
}

export function SettingsTab({
  draft,
  appInfo,
  dirty,
  saving,
  autostart,
  logs,
  onChange,
  onSave,
  onToggleAutostart,
  onConfigureFirewall,
  onImportLegacy,
  onRefreshLogs,
  onClearLogs,
  onCopyDiagnostics,
}: SettingsTabProps) {
  const [fwLoading, setFwLoading] = useState(false);
  const [importLoading, setImportLoading] = useState(false);
  const [copiedDiag, setCopiedDiag] = useState(false);

  const handleFw = async () => {
    setFwLoading(true);
    try {
      await onConfigureFirewall();
    } finally {
      setFwLoading(false);
    }
  };

  const handleImport = async () => {
    setImportLoading(true);
    try {
      await onImportLegacy();
    } finally {
      setImportLoading(false);
    }
  };

  const handleCopyDiag = async () => {
    const ok = await onCopyDiagnostics();
    if (ok) {
      setCopiedDiag(true);
      setTimeout(() => setCopiedDiag(false), 1800);
    }
  };

  const isWindows = appInfo?.os === "windows";

  return (
    <div className="space-y-4">
      {/* General Preferences */}
      <section className="rounded-2xl border border-slate-200/85 dark:border-slate-800 bg-white dark:bg-slate-900/75 p-4 space-y-3">
        <div className="flex items-center gap-1.5">
          <Sliders className="w-4 h-4 text-blue-500" />
          <h2 className="text-[13px] font-semibold text-slate-900 dark:text-slate-100">
            运行偏好与 DDC 参数
          </h2>
        </div>

        {/* Role & Listen Port */}
        <div className="grid grid-cols-12 gap-2">
          <div className="col-span-8 space-y-1">
            <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
              本机角色
            </label>
            <select
              value={draft.role}
              onChange={(e) =>
                onChange({ role: e.target.value as AppConfig["role"] })
              }
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2.5 py-1.5 text-[12px] text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            >
              <option value="windows_host">Windows 主机（开启局域网 API 服务）</option>
              <option value="mac_client">Mac 客户端（远程联动 Windows）</option>
            </select>
          </div>
          <div className="col-span-4 space-y-1">
            <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
              监听端口
            </label>
            <input
              type="number"
              min={1024}
              max={65535}
              value={draft.listenPort}
              onChange={(e) => {
                const n = Number(e.target.value);
                if (!Number.isNaN(n) && n >= 1 && n <= 65535) onChange({ listenPort: n });
              }}
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2 py-1.5 text-[12px] font-mono text-center text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            />
          </div>
        </div>

        {/* Tray Click Behavior */}
        <div className="space-y-1">
          <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
            左键点击托盘图标行为
          </label>
          <div className="grid grid-cols-2 gap-1.5 p-1 rounded-xl bg-slate-100 dark:bg-slate-800/80">
            <button
              type="button"
              onClick={() => onChange({ trayClickAction: "toggle" })}
              className={`py-1.5 rounded-lg text-[11.5px] font-medium transition-all cursor-pointer ${
                draft.trayClickAction === "toggle"
                  ? "bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs"
                  : "text-slate-500 dark:text-slate-400"
              }`}
            >
              一键切换显示器
            </button>
            <button
              type="button"
              onClick={() => onChange({ trayClickAction: "open_window" })}
              className={`py-1.5 rounded-lg text-[11.5px] font-medium transition-all cursor-pointer ${
                draft.trayClickAction === "open_window"
                  ? "bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs"
                  : "text-slate-500 dark:text-slate-400"
              }`}
            >
              打开控制面板
            </button>
          </div>
        </div>

        {/* DDC Delay & Retries */}
        <div className="grid grid-cols-2 gap-2">
          <div className="space-y-1">
            <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
              DDC 切换延迟 (ms)
            </label>
            <input
              type="number"
              min={0}
              max={3000}
              step={50}
              value={draft.delayBeforeDdcMs}
              onChange={(e) => {
                const n = Number(e.target.value);
                if (!Number.isNaN(n) && n >= 0 && n <= 5000) onChange({ delayBeforeDdcMs: n });
              }}
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2.5 py-1.5 text-[12px] font-mono text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            />
          </div>
          <div className="space-y-1">
            <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
              DDC/CI 重试次数
            </label>
            <input
              type="number"
              min={1}
              max={8}
              value={draft.ddcRetries}
              onChange={(e) => {
                const n = Number(e.target.value);
                if (!Number.isNaN(n) && n >= 1 && n <= 8) onChange({ ddcRetries: n });
              }}
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2.5 py-1.5 text-[12px] font-mono text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            />
          </div>
        </div>

        {/* Switches */}
        <div className="divide-y divide-slate-100 dark:divide-slate-800/80 pt-1">
          <ToggleRow
            label="开机自动启动"
            desc="登录系统后自动在托盘静默运行"
            checked={autostart}
            onChange={onToggleAutostart}
          />
          <ToggleRow
            label="启动时最小化到托盘"
            desc="仅显示托盘/菜单栏图标，不弹出主窗口"
            checked={draft.startMinimized}
            onChange={(val) => onChange({ startMinimized: val })}
          />
          <ToggleRow
            label="显示切换桌面通知"
            desc="通过托盘或命令行切换后弹出状态提示"
            checked={draft.showNotifications}
            onChange={(val) => onChange({ showNotifications: val })}
          />
        </div>

        {/* Save button */}
        <div className="flex items-center justify-between pt-2 border-t border-slate-100 dark:border-slate-800/80">
          <span className="text-[11px] text-slate-500 dark:text-slate-400">
            {dirty ? "更改待保存" : `版本 v${appInfo?.version ?? "2.0.0"}`}
          </span>
          <button
            type="button"
            onClick={onSave}
            disabled={!dirty || saving}
            className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-[12px] font-medium text-white bg-blue-600 hover:bg-blue-500 disabled:bg-slate-300 dark:disabled:bg-slate-700 disabled:text-slate-500 dark:disabled:text-slate-400 transition-colors cursor-pointer disabled:cursor-not-allowed"
          >
            {saving ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Save className="w-3.5 h-3.5" />}
            <span>保存偏好</span>
          </button>
        </div>
      </section>

      {/* Platform Helpers */}
      {(isWindows || appInfo?.legacyConfigAvailable) && (
        <section className="rounded-2xl border border-slate-200/85 dark:border-slate-800 bg-white dark:bg-slate-900/75 p-3.5 space-y-2">
          {isWindows && (
            <button
              type="button"
              onClick={handleFw}
              disabled={fwLoading}
              className="w-full py-2 px-3 rounded-xl border border-blue-200/80 dark:border-blue-500/30 bg-blue-50/70 dark:bg-blue-500/10 hover:bg-blue-100/80 dark:hover:bg-blue-500/20 text-blue-700 dark:text-blue-300 text-[12px] font-medium flex items-center justify-center gap-2 transition-colors cursor-pointer disabled:opacity-60"
            >
              {fwLoading ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Shield className="w-3.5 h-3.5" />
              )}
              <span>配置防火墙放行 (TCP {draft.listenPort} + mDNS UDP 5353)</span>
            </button>
          )}
          {appInfo?.legacyConfigAvailable && (
            <button
              type="button"
              onClick={handleImport}
              disabled={importLoading}
              className="w-full py-2 px-3 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800/80 hover:bg-slate-100 dark:hover:bg-slate-700 text-slate-700 dark:text-slate-200 text-[12px] font-medium flex items-center justify-center gap-2 transition-colors cursor-pointer disabled:opacity-60"
            >
              {importLoading ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <FolderInput className="w-3.5 h-3.5" />
              )}
              <span>导入旧版 v0.1 配置文件</span>
            </button>
          )}
        </section>
      )}

      {/* Diagnostic Logs */}
      <section className="rounded-2xl border border-slate-200/85 dark:border-slate-800 bg-white dark:bg-slate-900/75 p-3.5 space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <Terminal className="w-3.5 h-3.5 text-slate-500" />
            <h2 className="text-[12.5px] font-semibold text-slate-800 dark:text-slate-100">
              诊断日志
            </h2>
          </div>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={onRefreshLogs}
              title="刷新日志"
              className="p-1.5 rounded-lg text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800 cursor-pointer"
            >
              <RefreshCw className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={onClearLogs}
              title="清空内存日志"
              className="p-1.5 rounded-lg text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800 cursor-pointer"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={handleCopyDiag}
              className="inline-flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] font-medium bg-slate-100 dark:bg-slate-800 hover:bg-slate-200/80 dark:hover:bg-slate-700 text-slate-700 dark:text-slate-200 cursor-pointer"
            >
              {copiedDiag ? (
                <>
                  <Check className="w-3 h-3 text-emerald-500" />
                  <span>已复制</span>
                </>
              ) : (
                <>
                  <Copy className="w-3 h-3" />
                  <span>复制诊断信息</span>
                </>
              )}
            </button>
          </div>
        </div>

        <div className="h-44 overflow-y-auto rounded-xl bg-slate-950 text-slate-200 p-2.5 font-mono text-[10.5px] leading-relaxed space-y-1">
          {logs.length === 0 ? (
            <div className="text-slate-500">暂无日志条目</div>
          ) : (
            logs.slice(-80).map((entry, idx) => (
              <div key={`${entry.timestamp}-${idx}`} className="break-all">
                <span className="text-slate-500">{entry.timestamp.slice(11)}</span>{" "}
                <span
                  className={
                    entry.level === "ERROR"
                      ? "text-rose-400 font-semibold"
                      : entry.level === "WARN"
                        ? "text-amber-400 font-semibold"
                        : "text-sky-400"
                  }
                >
                  [{entry.level}]
                </span>{" "}
                <span className="text-slate-200">{entry.message}</span>
              </div>
            ))
          )}
        </div>
      </section>
    </div>
  );
}
