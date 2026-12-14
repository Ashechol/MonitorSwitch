import { useState } from "react";
import {
  RefreshCw,
  Radar,
  Wifi,
  Eye,
  EyeOff,
  Copy,
  Check,
  KeyRound,
  Save,
  Loader2,
  Monitor,
  AlertTriangle,
  Info,
} from "lucide-react";
import type { AppConfig, DiscoveredPeer, DisplayInfo, PeerStatus } from "../types";
import { INPUT_PRESETS } from "../types";

interface SetupTabProps {
  draft: AppConfig;
  dirty: boolean;
  saving: boolean;
  displays: DisplayInfo[];
  serverError: string | null;
  listenPort: number;
  appOs: string;
  peerStatus: PeerStatus | null;
  discoveredPeers: DiscoveredPeer[];
  hasScannedPeers: boolean;
  scanningPeers: boolean;
  testingPeer: boolean;
  refreshingDisplays: boolean;
  onChange: (patch: Partial<AppConfig>) => void;
  onSave: () => void;
  onRefreshDisplays: () => void;
  onScanPeers: () => void;
  onTestPeer: () => void;
  onGenerateToken: () => void;
}

function InputCodePicker({
  label,
  value,
  onChange,
}: {
  label: string;
  value: number;
  onChange: (code: number) => void;
}) {
  const isPreset = INPUT_PRESETS.some((p) => p.code === value);
  return (
    <div className="space-y-1">
      <label className="block text-[11.5px] font-medium text-slate-600 dark:text-slate-300">
        {label}
      </label>
      <div className="flex gap-1.5">
        <select
          value={isPreset ? String(value) : "custom"}
          onChange={(e) => {
            if (e.target.value !== "custom") {
              onChange(Number(e.target.value));
            }
          }}
          className="flex-1 min-w-0 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2.5 py-1.5 text-[12px] text-slate-800 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
        >
          {INPUT_PRESETS.map((p) => (
            <option key={p.code} value={String(p.code)}>
              {p.label}
            </option>
          ))}
          {!isPreset && <option value="custom">自定义 VCP ({value})</option>}
        </select>
        <input
          type="number"
          min={1}
          max={255}
          value={value}
          onChange={(e) => {
            const n = Number(e.target.value);
            if (!Number.isNaN(n) && n >= 0 && n <= 255) onChange(n);
          }}
          className="w-16 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2 py-1.5 text-[12px] font-mono text-center text-slate-800 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
          title="VCP 0x60 十进制值"
        />
      </div>
    </div>
  );
}

export function SetupTab({
  draft,
  dirty,
  saving,
  displays,
  serverError,
  listenPort,
  appOs,
  peerStatus,
  discoveredPeers,
  hasScannedPeers,
  scanningPeers,
  testingPeer,
  refreshingDisplays,
  onChange,
  onSave,
  onRefreshDisplays,
  onScanPeers,
  onTestPeer,
  onGenerateToken,
}: SetupTabProps) {
  const [showToken, setShowToken] = useState(false);
  const [copiedToken, setCopiedToken] = useState(false);

  const handleCopyToken = async () => {
    try {
      await navigator.clipboard.writeText(draft.token);
      setCopiedToken(true);
      setTimeout(() => setCopiedToken(false), 1800);
    } catch {
      // ignore clipboard errors
    }
  };

  return (
    <div className="space-y-4">
      {/* Server Bind Error Warning Banner */}
      {serverError && (
        <section className="rounded-2xl border border-rose-300/90 dark:border-rose-500/40 bg-rose-50/90 dark:bg-rose-500/10 px-3.5 py-3 flex items-start gap-2.5 text-rose-800 dark:text-rose-200">
          <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5 text-rose-600 dark:text-rose-400" />
          <div className="min-w-0 space-y-0.5">
            <div className="text-[12px] font-semibold">
              本机局域网监听服务未就绪（端口 {listenPort}）
            </div>
            <p className="text-[11px] leading-relaxed opacity-90 break-words">
              {serverError}
            </p>
          </div>
        </section>
      )}

      {/* Display Mapping Card */}
      <section className="rounded-2xl border border-slate-200/85 dark:border-slate-800 bg-white dark:bg-slate-900/75 p-4 space-y-3.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <Monitor className="w-4 h-4 text-blue-500" />
            <h2 className="text-[13px] font-semibold text-slate-900 dark:text-slate-100">
              显示器与信号源映射
            </h2>
          </div>
          <button
            type="button"
            onClick={onRefreshDisplays}
            disabled={refreshingDisplays}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] font-medium text-slate-600 dark:text-slate-300 bg-slate-100 dark:bg-slate-800 hover:bg-slate-200/80 dark:hover:bg-slate-700 transition-colors cursor-pointer disabled:opacity-50"
          >
            <RefreshCw className={`w-3 h-3 ${refreshingDisplays ? "animate-spin" : ""}`} />
            <span>刷新检测</span>
          </button>
        </div>

        {/* Shared Monitor Picker */}
        <div className="space-y-1.5">
          <label className="block text-[11.5px] font-medium text-slate-600 dark:text-slate-300">
            共用显示器（在 Windows 与 Mac 间切换的屏幕）
          </label>
          {displays.length > 0 && (
            <select
              value=""
              onChange={(e) => {
                if (e.target.value) onChange({ sharedMonitorMatch: e.target.value });
              }}
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800/70 px-2.5 py-1.5 text-[12px] text-slate-700 dark:text-slate-200 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            >
              <option value="">从本机已检测显示器快速选择...</option>
              {displays.map((d) => {
                const token = d.modelCode || d.friendlyName;
                return (
                  <option key={d.id} value={token}>
                    {d.friendlyName} {d.modelCode ? `[${d.modelCode}]` : ""} ({d.active ? "已激活" : "未激活"})
                  </option>
                );
              })}
            </select>
          )}
          <input
            type="text"
            value={draft.sharedMonitorMatch}
            onChange={(e) => onChange({ sharedMonitorMatch: e.target.value })}
            placeholder="EDID 型号码或名称关键字，例如 TCL2011 / 27C2A"
            className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-3 py-1.5 text-[12px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
          />
        </div>

        {/* Keep Monitor Picker (Windows Host) */}
        {draft.role === "windows_host" && (
          <div className="space-y-1.5">
            <label className="block text-[11.5px] font-medium text-slate-600 dark:text-slate-300">
              保留主屏（切到 Mac 时 Windows 保持亮屏的显示器）
            </label>
            {displays.length > 0 && (
              <select
                value=""
                onChange={(e) => {
                  if (e.target.value) onChange({ keepMonitorMatch: e.target.value });
                }}
                className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800/70 px-2.5 py-1.5 text-[12px] text-slate-700 dark:text-slate-200 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
              >
                <option value="">从本机已检测显示器快速选择...</option>
                {displays.map((d) => {
                  const token = d.modelCode || d.friendlyName;
                  return (
                    <option key={d.id} value={token}>
                      {d.friendlyName} {d.modelCode ? `[${d.modelCode}]` : ""} {d.isPrimary ? "· 主屏" : ""}
                    </option>
                  );
                })}
              </select>
            )}
            <input
              type="text"
              value={draft.keepMonitorMatch}
              onChange={(e) => onChange({ keepMonitorMatch: e.target.value })}
              placeholder="主屏 EDID 或名称关键字，例如 AUS275C"
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-3 py-1.5 text-[12px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            />
          </div>
        )}

        {/* VCP 0x60 Input Codes */}
        <div className="grid grid-cols-1 gap-2.5 pt-1">
          <InputCodePicker
            label="Windows 信号源 (DDC VCP 0x60)"
            value={draft.winInputCode}
            onChange={(code) => onChange({ winInputCode: code })}
          />
          <InputCodePicker
            label="Mac 信号源 (DDC VCP 0x60)"
            value={draft.macInputCode}
            onChange={(code) => onChange({ macInputCode: code })}
          />
        </div>
      </section>

      {/* LAN Pairing & Token Card */}
      <section className="rounded-2xl border border-slate-200/85 dark:border-slate-800 bg-white dark:bg-slate-900/75 p-4 space-y-3.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <Wifi className="w-4 h-4 text-emerald-500" />
            <h2 className="text-[13px] font-semibold text-slate-900 dark:text-slate-100">
              局域网配对与认证
            </h2>
          </div>

          <button
            type="button"
            onClick={onScanPeers}
            disabled={scanningPeers}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] font-medium text-blue-600 dark:text-blue-300 bg-blue-50 dark:bg-blue-500/15 hover:bg-blue-100 dark:hover:bg-blue-500/25 transition-colors cursor-pointer disabled:opacity-50"
          >
            <Radar className={`w-3 h-3 ${scanningPeers ? "animate-spin" : ""}`} />
            <span>{scanningPeers ? "扫描中..." : "扫描局域网设备"}</span>
          </button>
        </div>

        {/* mDNS Discovered Peers */}
        {discoveredPeers.length > 0 ? (
          <div className="space-y-1.5">
            <div className="text-[11px] text-slate-500 dark:text-slate-400">
              发现 {discoveredPeers.length} 台局域网 MonitorSwitch 设备（点击自动填充）：
            </div>
            <div className="space-y-1">
              {discoveredPeers.map((p) => (
                <button
                  key={`${p.instanceName}-${p.ip}-${p.port}`}
                  type="button"
                  onClick={() =>
                    onChange({
                      peerHost: p.host,
                      peerIp: p.ip,
                      peerPort: p.port,
                    })
                  }
                  className="w-full text-left px-3 py-2 rounded-xl border border-blue-200/70 dark:border-blue-500/30 bg-blue-50/60 dark:bg-blue-500/10 hover:bg-blue-100/70 dark:hover:bg-blue-500/20 transition-colors flex items-center justify-between gap-2 cursor-pointer"
                >
                  <div className="min-w-0">
                    <div className="text-[12px] font-medium text-slate-800 dark:text-slate-100 truncate">
                      {p.host}
                    </div>
                    <div className="text-[10.5px] font-mono text-slate-500 dark:text-slate-400">
                      {p.ip ? `${p.ip}:${p.port}` : `:${p.port}`} · v{p.version}
                    </div>
                  </div>
                  <span className="px-1.5 py-0.5 rounded bg-white/80 dark:bg-slate-800 text-[10px] font-medium text-blue-600 dark:text-blue-300 shrink-0">
                    {p.role === "windows_host" ? "Win 主机" : "Mac 端"}
                  </span>
                </button>
              ))}
            </div>
          </div>
        ) : (
          <div
            className={`rounded-xl border px-3 py-2 text-[11px] leading-relaxed flex items-start gap-2 ${
              hasScannedPeers
                ? "border-amber-200/90 dark:border-amber-500/30 bg-amber-50/80 dark:bg-amber-500/10 text-amber-800 dark:text-amber-200"
                : "border-slate-200/80 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-800/40 text-slate-500 dark:text-slate-400"
            }`}
          >
            <Info className="w-3.5 h-3.5 shrink-0 mt-0.5 opacity-80" />
            <div className="space-y-0.5">
              <div>
                {hasScannedPeers
                  ? "未扫描到局域网 MonitorSwitch 设备。"
                  : "点击「扫描局域网设备」自动发现同网段配对主机，也可在下方手动填写。"}
              </div>
              <div className="opacity-90">
                请确认对端 Windows v2 正在同一局域网内运行（非旧版 v0.1）；
                {appOs === "macos" || draft.role === "mac_client"
                  ? "在 macOS 上请确保「系统设置 → 隐私与安全性 → 本地网络 (System Settings → Privacy & Security → Local Network)」已允许 MonitorSwitch。"
                  : "若 macOS 端无法发现或连接，请在 macOS「系统设置 → 隐私与安全性 → 本地网络」中允许 MonitorSwitch，并在 Windows 端点击「配置防火墙放行」。"}
              </div>
            </div>
          </div>
        )}

        {/* Peer Host / IP / Port */}
        <div className="grid grid-cols-12 gap-2">
          <div className="col-span-5 space-y-1">
            <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
              对端主机名 (mDNS)
            </label>
            <input
              type="text"
              value={draft.peerHost}
              onChange={(e) => onChange({ peerHost: e.target.value })}
              placeholder="win-pc.local"
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2.5 py-1.5 text-[12px] text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            />
          </div>
          <div className="col-span-4 space-y-1">
            <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
              备用局域网 IP
            </label>
            <input
              type="text"
              value={draft.peerIp}
              onChange={(e) => onChange({ peerIp: e.target.value })}
              placeholder="192.168.1.100"
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2.5 py-1.5 text-[12px] font-mono text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            />
          </div>
          <div className="col-span-3 space-y-1">
            <label className="block text-[11px] font-medium text-slate-600 dark:text-slate-300">
              端口
            </label>
            <input
              type="number"
              min={1024}
              max={65535}
              value={draft.peerPort}
              onChange={(e) => {
                const n = Number(e.target.value);
                if (!Number.isNaN(n) && n >= 1 && n <= 65535) onChange({ peerPort: n });
              }}
              className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 px-2 py-1.5 text-[12px] font-mono text-center text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
            />
          </div>
        </div>

        {/* Test Connection Row */}
        <div className="flex items-center justify-between gap-2">
          <button
            type="button"
            onClick={onTestPeer}
            disabled={testingPeer}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[11.5px] font-medium border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 hover:bg-slate-100 dark:hover:bg-slate-700 text-slate-700 dark:text-slate-200 transition-colors cursor-pointer disabled:opacity-50"
          >
            {testingPeer ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <Wifi className="w-3.5 h-3.5" />
            )}
            <span>测试对端连接</span>
          </button>

          {peerStatus && (
            <div
              className={`text-[11px] truncate ${
                peerStatus.reachable
                  ? "text-emerald-600 dark:text-emerald-400"
                  : "text-amber-600 dark:text-amber-400"
              }`}
              title={peerStatus.error ?? undefined}
            >
              {peerStatus.reachable
                ? `已连接 ${peerStatus.host ?? peerStatus.endpoint} (${peerStatus.latencyMs}ms · ${peerStatus.mode})`
                : peerStatus.error || "连接失败"}
            </div>
          )}
        </div>

        {/* Shared Token */}
        <div className="space-y-1.5 pt-1 border-t border-slate-100 dark:border-slate-800/80">
          <div className="flex items-center justify-between">
            <label className="text-[11.5px] font-medium text-slate-600 dark:text-slate-300">
              共享安全 Token（Windows 与 Mac 保持一致）
            </label>
            <button
              type="button"
              onClick={onGenerateToken}
              className="inline-flex items-center gap-1 text-[11px] font-medium text-blue-600 dark:text-blue-400 hover:underline cursor-pointer"
            >
              <KeyRound className="w-3 h-3" />
              <span>随机生成</span>
            </button>
          </div>
          <div className="flex items-center gap-1.5">
            <div className="relative flex-1">
              <input
                type={showToken ? "text" : "password"}
                value={draft.token}
                onChange={(e) => onChange({ token: e.target.value })}
                className="w-full rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800/90 pl-2.5 pr-8 py-1.5 text-[12px] font-mono text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-blue-500/30"
              />
              <button
                type="button"
                onClick={() => setShowToken((v) => !v)}
                className="absolute right-2 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-600 dark:hover:text-slate-200 cursor-pointer"
                title={showToken ? "隐藏 Token" : "显示 Token"}
              >
                {showToken ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
              </button>
            </div>
            <button
              type="button"
              onClick={handleCopyToken}
              className="px-2.5 py-1.5 rounded-lg border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 hover:bg-slate-100 dark:hover:bg-slate-700 text-slate-600 dark:text-slate-300 text-[11.5px] inline-flex items-center gap-1 cursor-pointer shrink-0"
            >
              {copiedToken ? (
                <>
                  <Check className="w-3.5 h-3.5 text-emerald-500" />
                  <span>已复制</span>
                </>
              ) : (
                <>
                  <Copy className="w-3.5 h-3.5" />
                  <span>复制</span>
                </>
              )}
            </button>
          </div>
        </div>
      </section>

      {/* Save Bar */}
      <div className="flex items-center justify-between gap-2 pt-0.5">
        <span className="text-[11px] text-slate-500 dark:text-slate-400">
          {dirty ? "有未保存的配置更改" : "所有配置已同步保存到本地"}
        </span>
        <button
          type="button"
          onClick={onSave}
          disabled={!dirty || saving}
          className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-[12px] font-medium text-white bg-blue-600 hover:bg-blue-500 disabled:bg-slate-300 dark:disabled:bg-slate-700 disabled:text-slate-500 dark:disabled:text-slate-400 transition-colors cursor-pointer disabled:cursor-not-allowed"
        >
          {saving ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Save className="w-3.5 h-3.5" />}
          <span>保存配置</span>
        </button>
      </div>
    </div>
  );
}
