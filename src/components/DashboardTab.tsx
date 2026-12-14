import {
  ArrowLeftRight,
  Monitor,
  Laptop,
  CheckCircle2,
  XCircle,
  Loader2,
  Sparkles,
  Clock,
  AlertTriangle,
} from "lucide-react";
import type {
  ActivityEvent,
  AppConfig,
  LocalStatus,
  PeerStatus,
  SwitchResult,
} from "../types";
import { formatVcpInput } from "../types";

interface DashboardTabProps {
  config: AppConfig;
  status: LocalStatus | null;
  peer: PeerStatus | null;
  activities: ActivityEvent[];
  busyAction: "toggle" | "mac" | "win" | null;
  lastResult: SwitchResult | null;
  onToggle: () => void;
  onSwitchToMac: () => void;
  onSwitchToWin: () => void;
}

function sourceLabel(src: string): string {
  switch (src) {
    case "ui":
      return "面板";
    case "tray":
    case "tray_click":
      return "托盘";
    case "lan_api":
      return "局域网";
    case "cli":
      return "命令行";
    default:
      return src;
  }
}

export function DashboardTab({
  config,
  status,
  peer,
  activities,
  busyAction,
  lastResult,
  onToggle,
  onSwitchToMac,
  onSwitchToWin,
}: DashboardTabProps) {
  const effectiveMode =
    config.role === "windows_host"
      ? status?.mode ?? "unknown"
      : peer?.mode ?? (status?.sharedMonitorActive ? "single" : "unknown");

  const isOnWindows = effectiveMode === "dual";
  const isOnMac = effectiveMode === "single";

  const sharedKeyword = config.sharedMonitorMatch.trim().toLowerCase();
  const keepKeyword = config.keepMonitorMatch.trim().toLowerCase();

  return (
    <div className="space-y-4">
      {/* Server Bind Error Warning Banner */}
      {status?.serverError && (
        <section className="rounded-2xl border border-rose-300/90 dark:border-rose-500/40 bg-rose-50/90 dark:bg-rose-500/10 px-3.5 py-3 flex items-start gap-2.5 text-rose-800 dark:text-rose-200">
          <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5 text-rose-600 dark:text-rose-400" />
          <div className="min-w-0 space-y-0.5">
            <div className="text-[12px] font-semibold">
              局域网监听服务启动失败（端口 {status.listenPort}）
            </div>
            <p className="text-[11px] leading-relaxed opacity-90 break-words">
              {status.serverError}
            </p>
          </div>
        </section>
      )}

      {/* Hero Switch Card */}
      <section className="relative overflow-hidden rounded-2xl border border-slate-200/90 dark:border-slate-800 bg-gradient-to-b from-white to-slate-50/90 dark:from-slate-900/90 dark:to-slate-900/60 p-4 shadow-sm">
        <div className="pointer-events-none absolute -top-16 -right-16 w-44 h-44 rounded-full bg-blue-500/10 dark:bg-blue-500/15 blur-2xl" />
        <div className="pointer-events-none absolute -bottom-16 -left-16 w-44 h-44 rounded-full bg-emerald-500/10 dark:bg-emerald-500/15 blur-2xl" />

        <div className="relative">
          {/* Topology visual pills */}
          <div className="flex items-center justify-between gap-2 mb-4">
            <div
              className={`flex-1 flex items-center gap-2 px-3 py-2 rounded-xl border transition-all ${
                isOnWindows
                  ? "bg-blue-50/90 dark:bg-blue-500/15 border-blue-300/80 dark:border-blue-500/40 text-blue-700 dark:text-blue-200 shadow-xs"
                  : "bg-slate-100/70 dark:bg-slate-800/50 border-slate-200/70 dark:border-slate-700/60 text-slate-500 dark:text-slate-400"
              }`}
            >
              <Monitor className="w-4 h-4 shrink-0" />
              <div className="min-w-0">
                <div className="text-[11px] font-semibold leading-tight">Windows</div>
                <div className="text-[10px] opacity-80 truncate">
                  {isOnWindows ? "双屏已激活" : "单屏待机"}
                </div>
              </div>
            </div>

            <div className="flex flex-col items-center shrink-0 px-1">
              <div
                className={`w-7 h-7 rounded-full flex items-center justify-center border ${
                  isOnWindows
                    ? "bg-blue-500/15 border-blue-400/40 text-blue-600 dark:text-blue-300"
                    : isOnMac
                      ? "bg-emerald-500/15 border-emerald-400/40 text-emerald-600 dark:text-emerald-300"
                      : "bg-slate-200/70 dark:bg-slate-800 border-slate-300 dark:border-slate-700 text-slate-500"
                }`}
              >
                <ArrowLeftRight className="w-3.5 h-3.5" />
              </div>
            </div>

            <div
              className={`flex-1 flex items-center gap-2 px-3 py-2 rounded-xl border transition-all ${
                isOnMac
                  ? "bg-emerald-50/90 dark:bg-emerald-500/15 border-emerald-300/80 dark:border-emerald-500/40 text-emerald-700 dark:text-emerald-200 shadow-xs"
                  : "bg-slate-100/70 dark:bg-slate-800/50 border-slate-200/70 dark:border-slate-700/60 text-slate-500 dark:text-slate-400"
              }`}
            >
              <Laptop className="w-4 h-4 shrink-0" />
              <div className="min-w-0">
                <div className="text-[11px] font-semibold leading-tight">macOS</div>
                <div className="text-[10px] opacity-80 truncate">
                  {isOnMac ? "共用屏输出中" : "未占用共用屏"}
                </div>
              </div>
            </div>
          </div>

          {/* Current Route Headline */}
          <div className="flex items-center justify-between mb-3">
            <div>
              <div className="text-[11px] uppercase tracking-wider text-slate-400 dark:text-slate-500 font-medium">
                共用显示器状态
              </div>
              <div className="text-[15px] font-semibold text-slate-900 dark:text-slate-50 mt-0.5 flex items-center gap-2">
                <span>
                  {isOnWindows
                    ? "当前归属 Windows 双屏"
                    : isOnMac
                      ? "当前归属 Mac 显示"
                      : "等待检测 / 请配置显示器"}
                </span>
              </div>
            </div>
            {status?.sharedMonitorVcp60 != null && (
              <span className="px-2 py-0.5 rounded-md text-[11px] font-medium bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 border border-slate-200/80 dark:border-slate-700/80">
                {formatVcpInput(status.sharedMonitorVcp60)}
              </span>
            )}
          </div>

          {/* Primary Action Button */}
          <button
            type="button"
            disabled={busyAction !== null}
            onClick={onToggle}
            className="w-full py-2.5 px-4 rounded-xl font-medium text-[13px] text-white bg-gradient-to-r from-blue-600 to-indigo-600 hover:from-blue-500 hover:to-indigo-500 active:scale-[0.99] shadow-sm shadow-blue-600/20 transition-all flex items-center justify-center gap-2 cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed"
          >
            {busyAction === "toggle" ? (
              <Loader2 className="w-4 h-4 animate-spin" />
            ) : (
              <Sparkles className="w-4 h-4" />
            )}
            <span>
              {busyAction === "toggle"
                ? "正在切换显示器..."
                : isOnWindows
                  ? "一键切换到 Mac"
                  : isOnMac
                    ? "一键切回 Windows 双屏"
                    : "一键切换显示器"}
            </span>
          </button>

          {/* Explicit Quick Actions */}
          <div className="grid grid-cols-2 gap-2 mt-2.5">
            <button
              type="button"
              disabled={busyAction !== null}
              onClick={onSwitchToMac}
              className="py-2 px-3 rounded-xl text-[12px] font-medium bg-white dark:bg-slate-800/90 hover:bg-emerald-50 dark:hover:bg-emerald-500/15 text-slate-700 dark:text-slate-200 hover:text-emerald-700 dark:hover:text-emerald-300 border border-slate-200/90 dark:border-slate-700/80 hover:border-emerald-300 dark:hover:border-emerald-500/40 transition-all flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-60"
            >
              {busyAction === "mac" ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Laptop className="w-3.5 h-3.5" />
              )}
              <span>切到 Mac</span>
            </button>

            <button
              type="button"
              disabled={busyAction !== null}
              onClick={onSwitchToWin}
              className="py-2 px-3 rounded-xl text-[12px] font-medium bg-white dark:bg-slate-800/90 hover:bg-blue-50 dark:hover:bg-blue-500/15 text-slate-700 dark:text-slate-200 hover:text-blue-700 dark:hover:text-blue-300 border border-slate-200/90 dark:border-slate-700/80 hover:border-blue-300 dark:hover:border-blue-500/40 transition-all flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-60"
            >
              {busyAction === "win" ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Monitor className="w-3.5 h-3.5" />
              )}
              <span>切到 Windows</span>
            </button>
          </div>

          {/* Feedback banner */}
          {lastResult && (
            <div
              className={`mt-3 px-3 py-2 rounded-xl text-[11.5px] flex items-start gap-2 border ${
                lastResult.ok
                  ? "bg-emerald-50/90 dark:bg-emerald-500/10 border-emerald-200/80 dark:border-emerald-500/25 text-emerald-800 dark:text-emerald-200"
                  : "bg-rose-50/90 dark:bg-rose-500/10 border-rose-200/80 dark:border-rose-500/25 text-rose-800 dark:text-rose-200"
              }`}
            >
              {lastResult.ok ? (
                <CheckCircle2 className="w-3.5 h-3.5 shrink-0 mt-0.5" />
              ) : (
                <XCircle className="w-3.5 h-3.5 shrink-0 mt-0.5" />
              )}
              <div className="min-w-0">
                <div className="font-medium">{lastResult.message}</div>
                {lastResult.error && (
                  <div className="text-[11px] opacity-85 break-all mt-0.5">{lastResult.error}</div>
                )}
              </div>
            </div>
          )}
        </div>
      </section>

      {/* Local Displays Summary */}
      <section className="space-y-2">
        <div className="flex items-center justify-between px-0.5">
          <h2 className="text-[12px] font-semibold text-slate-700 dark:text-slate-300">
            本机检测到的显示器 ({status?.displays.length ?? 0})
          </h2>
          <span className="text-[11px] text-slate-400 dark:text-slate-500">只读实时拓扑</span>
        </div>

        {!status || status.displays.length === 0 ? (
          <div className="rounded-xl border border-dashed border-slate-200 dark:border-slate-800 p-4 text-center text-[12px] text-slate-500 dark:text-slate-400">
            暂未检测到显示器信息
          </div>
        ) : (
          <div className="space-y-2">
            {status.displays.map((d) => {
              const hay = `${d.friendlyName} ${d.modelCode} ${d.devicePath} ${d.id}`.toLowerCase();
              const isShared = Boolean(sharedKeyword && hay.includes(sharedKeyword));
              const isKeep = Boolean(keepKeyword && hay.includes(keepKeyword));
              return (
                <div
                  key={d.id}
                  className="rounded-xl border border-slate-200/80 dark:border-slate-800/90 bg-white dark:bg-slate-900/75 px-3.5 py-2.5 flex items-center justify-between gap-3"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span
                        className={`w-2 h-2 rounded-full shrink-0 ${
                          d.active ? "bg-emerald-500" : "bg-slate-300 dark:bg-slate-600"
                        }`}
                      />
                      <span className="text-[12.5px] font-semibold text-slate-900 dark:text-slate-100 truncate">
                        {d.friendlyName}
                      </span>
                      {d.modelCode && (
                        <span className="px-1.5 py-0.5 rounded bg-slate-100 dark:bg-slate-800 text-[10px] font-mono text-slate-500 dark:text-slate-400">
                          {d.modelCode}
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-2 mt-1 text-[11px] text-slate-500 dark:text-slate-400">
                      <span>
                        {d.width > 0 && d.height > 0 ? `${d.width}×${d.height}` : "未激活分辨率"}
                        {d.refreshRateHz ? ` · ${Math.round(d.refreshRateHz)}Hz` : ""}
                      </span>
                      {d.currentVcp60 != null && (
                        <span className="text-blue-600 dark:text-blue-400 font-medium">
                          · {formatVcpInput(d.currentVcp60)}
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-col items-end gap-1 shrink-0">
                    <div className="flex items-center gap-1">
                      {isShared && (
                        <span className="px-1.5 py-0.5 rounded-md text-[10px] font-medium bg-indigo-50 text-indigo-700 dark:bg-indigo-500/15 dark:text-indigo-300 border border-indigo-200/70 dark:border-indigo-500/30">
                          共用屏
                        </span>
                      )}
                      {isKeep && (
                        <span className="px-1.5 py-0.5 rounded-md text-[10px] font-medium bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300 border border-amber-200/70 dark:border-amber-500/30">
                          保留主屏
                        </span>
                      )}
                      {d.isPrimary && !isKeep && (
                        <span className="px-1.5 py-0.5 rounded-md text-[10px] font-medium bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                          主屏
                        </span>
                      )}
                    </div>
                    <span
                      className={`text-[10.5px] font-medium ${
                        d.active
                          ? "text-emerald-600 dark:text-emerald-400"
                          : "text-slate-400 dark:text-slate-500"
                      }`}
                    >
                      {d.active ? "已激活" : "已休眠/断开"}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Recent Activity */}
      <section className="space-y-2">
        <div className="flex items-center gap-1.5 px-0.5">
          <Clock className="w-3.5 h-3.5 text-slate-400" />
          <h2 className="text-[12px] font-semibold text-slate-700 dark:text-slate-300">
            最近动态
          </h2>
        </div>

        {activities.length === 0 ? (
          <div className="rounded-xl border border-slate-200/70 dark:border-slate-800/80 bg-white/60 dark:bg-slate-900/40 px-3.5 py-3 text-[11.5px] text-slate-400 dark:text-slate-500">
            暂无切换记录。点击上方按钮或系统托盘图标即可触发切换。
          </div>
        ) : (
          <div className="rounded-xl border border-slate-200/80 dark:border-slate-800/90 bg-white dark:bg-slate-900/75 divide-y divide-slate-100 dark:divide-slate-800/80">
            {activities.slice(0, 5).map((ev) => (
              <div key={ev.id} className="px-3 py-2 flex items-start justify-between gap-2">
                <div className="flex items-start gap-2 min-w-0">
                  <span
                    className={`w-1.5 h-1.5 rounded-full mt-1.5 shrink-0 ${
                      ev.ok ? "bg-emerald-500" : "bg-rose-500"
                    }`}
                  />
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="text-[12px] font-medium text-slate-800 dark:text-slate-100">
                        {ev.action}
                      </span>
                      <span className="px-1.5 py-0.2 rounded bg-slate-100 dark:bg-slate-800 text-[10px] text-slate-500 dark:text-slate-400">
                        {sourceLabel(ev.source)}
                      </span>
                    </div>
                    <div className="text-[11px] text-slate-500 dark:text-slate-400 truncate">
                      {ev.detail}
                    </div>
                  </div>
                </div>
                <span className="text-[10.5px] font-mono text-slate-400 shrink-0">
                  {ev.timestamp}
                </span>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
