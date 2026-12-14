import { RefreshCw, Sun, Moon, MonitorSmartphone, Wifi, WifiOff, Server } from "lucide-react";
import type { AppConfig, LocalStatus, PeerStatus, ThemeMode } from "../types";

interface HeaderProps {
  config: AppConfig;
  status: LocalStatus | null;
  peer: PeerStatus | null;
  refreshing: boolean;
  onRefresh: () => void;
  onCycleTheme: () => void;
  onTestPeer: () => void;
}

const themeMeta: Record<ThemeMode, { title: string; icon: "sun" | "moon" | "system" }> = {
  light: { title: "浅色主题（点击切换）", icon: "sun" },
  dark: { title: "深色主题（点击切换）", icon: "moon" },
  system: { title: "跟随系统主题（点击切换）", icon: "system" },
};

export function Header({
  config,
  status,
  peer,
  refreshing,
  onRefresh,
  onCycleTheme,
  onTestPeer,
}: HeaderProps) {
  const isWinHost = config.role === "windows_host";
  const peerConfigured = Boolean(config.peerHost.trim() || config.peerIp.trim());

  return (
    <header className="flex items-center justify-between px-4 py-3 border-b border-slate-200/80 dark:border-slate-800/90 bg-white/80 dark:bg-slate-950/80 backdrop-blur-md shrink-0">
      <div className="flex items-center gap-2.5 min-w-0">
        <div className="w-8 h-8 rounded-xl bg-gradient-to-br from-slate-900 via-blue-950 to-slate-900 dark:from-blue-600/25 dark:via-indigo-900/50 dark:to-slate-900 border border-slate-800/20 dark:border-blue-400/25 flex items-center justify-center shadow-sm shrink-0">
          <svg viewBox="0 0 32 32" className="w-5 h-5" fill="none">
            <rect x="4" y="6" width="24" height="15" rx="3" stroke="#e2e8f0" strokeWidth="2.1" />
            <path d="M16 21v4M11 25.5h10" stroke="#e2e8f0" strokeWidth="2.1" strokeLinecap="round" />
            <path d="M10 11.5h11m-2.5-2.5 2.7 2.5-2.7 2.5" stroke="#38bdf8" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
            <path d="M22 15.8H11m2.5-2.5-2.7 2.5 2.7 2.5" stroke="#34d399" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </div>

        <div className="min-w-0">
          <div className="flex items-center gap-1.5">
            <h1 className="text-[14px] font-semibold tracking-tight text-slate-900 dark:text-slate-100 truncate">
              MonitorSwitch
            </h1>
            <span
              className={`inline-flex items-center gap-1 px-1.5 py-0.5 text-[10px] font-medium rounded-md border ${
                isWinHost
                  ? "bg-blue-50 text-blue-700 border-blue-200/80 dark:bg-blue-500/15 dark:text-blue-300 dark:border-blue-500/25"
                  : "bg-emerald-50 text-emerald-700 border-emerald-200/80 dark:bg-emerald-500/15 dark:text-emerald-300 dark:border-emerald-500/25"
              }`}
            >
              {isWinHost ? "Windows 主机" : "Mac 客户端"}
            </span>
          </div>
          <p className="text-[11px] text-slate-500 dark:text-slate-400 truncate">
            {status ? `${status.host} · ${status.localIp}` : "正在读取本机状态..."}
          </p>
        </div>
      </div>

      <div className="flex items-center gap-1.5 shrink-0">
        {isWinHost ? (
          <div
            title={
              status?.serverError
                ? status.serverError
                : status?.serverRunning
                  ? `局域网 API 服务运行中 (0.0.0.0:${config.listenPort})`
                  : "局域网服务未运行"
            }
            className={`inline-flex items-center gap-1.5 px-2 py-1 rounded-full text-[11px] font-medium border ${
              status?.serverRunning
                ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 border-emerald-500/25"
                : status?.serverError
                  ? "bg-rose-500/10 text-rose-700 dark:text-rose-300 border-rose-500/30"
                  : "bg-amber-500/10 text-amber-700 dark:text-amber-300 border-amber-500/25"
            }`}
          >
            <Server className="w-3 h-3" />
            <span>{status?.serverError ? `:${config.listenPort} 异常` : `:${config.listenPort}`}</span>
          </div>
        ) : (
          <button
            type="button"
            onClick={onTestPeer}
            title={peer?.error || (peer?.reachable ? `已连接 ${peer.endpoint}` : "点击测试局域网主机连接")}
            className={`inline-flex items-center gap-1.5 px-2 py-1 rounded-full text-[11px] font-medium border transition-colors cursor-pointer ${
              peer?.reachable
                ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 border-emerald-500/25 hover:bg-emerald-500/15"
                : peerConfigured
                  ? "bg-amber-500/10 text-amber-700 dark:text-amber-300 border-amber-500/25 hover:bg-amber-500/15"
                  : "bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-400 border-slate-200 dark:border-slate-700"
            }`}
          >
            {peer?.reachable ? <Wifi className="w-3 h-3" /> : <WifiOff className="w-3 h-3" />}
            <span>
              {peer?.reachable
                ? `${peer.latencyMs ?? 0}ms`
                : peerConfigured
                  ? "离线"
                  : "未配对"}
            </span>
          </button>
        )}

        <button
          type="button"
          onClick={onRefresh}
          disabled={refreshing}
          title="刷新显示器与状态"
          className="p-1.5 rounded-lg text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-100 hover:bg-slate-100 dark:hover:bg-slate-800/80 transition-colors cursor-pointer disabled:opacity-50"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin" : ""}`} />
        </button>

        <button
          type="button"
          onClick={onCycleTheme}
          title={themeMeta[config.theme].title}
          className="p-1.5 rounded-lg text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-100 hover:bg-slate-100 dark:hover:bg-slate-800/80 transition-colors cursor-pointer"
        >
          {config.theme === "light" && <Sun className="w-3.5 h-3.5" />}
          {config.theme === "dark" && <Moon className="w-3.5 h-3.5" />}
          {config.theme === "system" && <MonitorSmartphone className="w-3.5 h-3.5" />}
        </button>
      </div>
    </header>
  );
}
