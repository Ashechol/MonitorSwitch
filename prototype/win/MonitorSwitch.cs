using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Win32;

namespace MonitorSwitch
{
    public class AppConfig
    {
        public int port = 18765;
        public string token = "change-me";
        public string switchMonitorId = "TCL2011";
        public string keepMonitorId = "AUS275C";
        public int winInputCode = 15;   // 0x0F = DP
        public int macInputCode = 16;   // 0x10 = Type-C
        public int delayBeforeSingleMs = 300;
    }

    public class MonitorEntry
    {
        public string gdiName;
        public string friendlyName;
        public string devicePath;
        public bool active;
        public bool available;
        public NativeDisplay.DISPLAYCONFIG_PATH_INFO pathInfo;
    }

    public static class Logger
    {
        private static readonly object _lock = new object();
        public static string LogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "monitor-switch.log");

        public static void Info(string msg) { Write("INFO", msg); }
        public static void Error(string msg) { Write("ERROR", msg); }

        private static void Write(string level, string msg)
        {
            try
            {
                lock (_lock)
                {
                    if (File.Exists(LogPath) && new FileInfo(LogPath).Length > 512 * 1024)
                    {
                        string bak = LogPath + ".old";
                        if (File.Exists(bak)) File.Delete(bak);
                        File.Move(LogPath, bak);
                    }
                    File.AppendAllText(LogPath,
                        string.Format("[{0:yyyy-MM-dd HH:mm:ss}] [{1}] {2}{3}", DateTime.Now, level, msg, Environment.NewLine),
                        Encoding.UTF8);
                }
            }
            catch { }
        }
    }

    public static class NativeDisplay
    {
        public const uint QDC_ALL_PATHS = 1;
        public const uint QDC_ONLY_ACTIVE_PATHS = 2;
        public const uint DISPLAYCONFIG_PATH_ACTIVE = 1;
        public const uint DISPLAYCONFIG_PATH_MODE_IDX_INVALID = 0xFFFFFFFF;

        public const uint SDC_TOPOLOGY_EXTEND = 0x00000004;
        public const uint SDC_USE_SUPPLIED_DISPLAY_CONFIG = 0x00000020;
        public const uint SDC_VALIDATE = 0x00000040;
        public const uint SDC_APPLY = 0x00000080;
        public const uint SDC_SAVE_TO_DATABASE = 0x00000200;
        public const uint SDC_ALLOW_CHANGES = 0x00000400;

        [StructLayout(LayoutKind.Sequential)]
        public struct LUID { public uint LowPart; public int HighPart; }

        [StructLayout(LayoutKind.Sequential)]
        public struct DISPLAYCONFIG_PATH_SOURCE_INFO
        {
            public LUID adapterId;
            public uint id;
            public uint modeInfoIdx;
            public uint statusFlags;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct DISPLAYCONFIG_RATIONAL { public uint Numerator; public uint Denominator; }

        [StructLayout(LayoutKind.Sequential)]
        public struct DISPLAYCONFIG_PATH_TARGET_INFO
        {
            public LUID adapterId;
            public uint id;
            public uint modeInfoIdx;
            public uint outputTechnology;
            public uint rotation;
            public uint scaling;
            public DISPLAYCONFIG_RATIONAL refreshRate;
            public uint scanLineOrdering;
            [MarshalAs(UnmanagedType.Bool)]
            public bool targetAvailable;
            public uint statusFlags;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct DISPLAYCONFIG_PATH_INFO
        {
            public DISPLAYCONFIG_PATH_SOURCE_INFO sourceInfo;
            public DISPLAYCONFIG_PATH_TARGET_INFO targetInfo;
            public uint flags;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct DISPLAYCONFIG_MODE_INFO
        {
            public uint infoType;
            public uint id;
            public LUID adapterId;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 48)]
            public byte[] data;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct DISPLAYCONFIG_DEVICE_INFO_HEADER
        {
            public uint type;
            public uint size;
            public LUID adapterId;
            public uint id;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        public struct DISPLAYCONFIG_TARGET_DEVICE_NAME
        {
            public DISPLAYCONFIG_DEVICE_INFO_HEADER header;
            public uint flags;
            public uint outputTechnology;
            public ushort edidManufactureId;
            public ushort edidProductCodeId;
            public uint connectorInstance;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)]
            public string monitorFriendlyDeviceName;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
            public string monitorDevicePath;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        public struct DISPLAYCONFIG_SOURCE_DEVICE_NAME
        {
            public DISPLAYCONFIG_DEVICE_INFO_HEADER header;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
            public string viewGdiDeviceName;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
        public struct PHYSICAL_MONITOR
        {
            public IntPtr hPhysicalMonitor;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
            public string szPhysicalMonitorDescription;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RECT { public int left, top, right, bottom; }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
        public struct MONITORINFOEX
        {
            public int cbSize;
            public RECT rcMonitor;
            public RECT rcWork;
            public uint dwFlags;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
            public string szDevice;
        }

        public delegate bool MonitorEnumProc(IntPtr hMonitor, IntPtr hdcMonitor, ref RECT lprcMonitor, IntPtr dwData);

        [DllImport("user32.dll")]
        public static extern int GetDisplayConfigBufferSizes(uint flags, out uint numPathArrayElements, out uint numModeInfoArrayElements);

        [DllImport("user32.dll")]
        public static extern int QueryDisplayConfig(uint flags, ref uint numPathArrayElements, [Out] DISPLAYCONFIG_PATH_INFO[] pathArray,
            ref uint numModeInfoArrayElements, [Out] DISPLAYCONFIG_MODE_INFO[] modeInfoArray, IntPtr currentTopologyId);

        [DllImport("user32.dll")]
        public static extern int DisplayConfigGetDeviceInfo(ref DISPLAYCONFIG_TARGET_DEVICE_NAME deviceName);

        [DllImport("user32.dll")]
        public static extern int DisplayConfigGetDeviceInfo(ref DISPLAYCONFIG_SOURCE_DEVICE_NAME deviceName);

        [DllImport("user32.dll")]
        public static extern int SetDisplayConfig(uint numPathArrayElements, DISPLAYCONFIG_PATH_INFO[] pathArray,
            uint numModeInfoArrayElements, DISPLAYCONFIG_MODE_INFO[] modeInfoArray, uint flags);

        [DllImport("user32.dll")]
        public static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr lprcClip, MonitorEnumProc lpfnEnum, IntPtr dwData);

        [DllImport("user32.dll", CharSet = CharSet.Auto)]
        public static extern bool GetMonitorInfo(IntPtr hMonitor, ref MONITORINFOEX lpmi);

        [DllImport("dxva2.dll", SetLastError = true)]
        public static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr hMonitor, out uint pdwNumberOfPhysicalMonitors);

        [DllImport("dxva2.dll", SetLastError = true, CharSet = CharSet.Auto)]
        public static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr hMonitor, uint dwPhysicalMonitorArraySize, [Out] PHYSICAL_MONITOR[] pPhysicalMonitorArray);

        [DllImport("dxva2.dll", SetLastError = true)]
        public static extern bool DestroyPhysicalMonitors(uint dwPhysicalMonitorArraySize, PHYSICAL_MONITOR[] pPhysicalMonitorArray);

        [DllImport("dxva2.dll", SetLastError = true)]
        public static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr hMonitor, byte bVCPCode, IntPtr pvct, out uint pdwCurrentValue, out uint pdwMaximumValue);

        [DllImport("dxva2.dll", SetLastError = true)]
        public static extern bool SetVCPFeature(IntPtr hMonitor, byte bVCPCode, uint dwNewValue);

        [DllImport("user32.dll", CharSet = CharSet.Auto)]
        public static extern bool DestroyIcon(IntPtr handle);

        public static List<MonitorEntry> QueryMonitors(bool onlyActive)
        {
            var result = new List<MonitorEntry>();
            uint flags = onlyActive ? QDC_ONLY_ACTIVE_PATHS : QDC_ALL_PATHS;
            uint pathCount, modeCount;
            int rc = GetDisplayConfigBufferSizes(flags, out pathCount, out modeCount);
            if (rc != 0 || pathCount == 0) return result;

            var paths = new DISPLAYCONFIG_PATH_INFO[pathCount];
            var modes = new DISPLAYCONFIG_MODE_INFO[modeCount];
            rc = QueryDisplayConfig(flags, ref pathCount, paths, ref modeCount, modes, IntPtr.Zero);
            if (rc != 0) return result;

            var byDevicePath = new Dictionary<string, MonitorEntry>(StringComparer.OrdinalIgnoreCase);

            for (int i = 0; i < pathCount; i++)
            {
                if (!paths[i].targetInfo.targetAvailable) continue;

                var target = new DISPLAYCONFIG_TARGET_DEVICE_NAME();
                target.header.type = 2;
                target.header.size = (uint)Marshal.SizeOf(typeof(DISPLAYCONFIG_TARGET_DEVICE_NAME));
                target.header.adapterId = paths[i].targetInfo.adapterId;
                target.header.id = paths[i].targetInfo.id;
                if (DisplayConfigGetDeviceInfo(ref target) != 0) continue;

                string devPath = target.monitorDevicePath ?? "";
                if (string.IsNullOrEmpty(devPath)) continue;

                bool active = (paths[i].flags & DISPLAYCONFIG_PATH_ACTIVE) != 0;

                string gdiName = "";
                if (active)
                {
                    var source = new DISPLAYCONFIG_SOURCE_DEVICE_NAME();
                    source.header.type = 1;
                    source.header.size = (uint)Marshal.SizeOf(typeof(DISPLAYCONFIG_SOURCE_DEVICE_NAME));
                    source.header.adapterId = paths[i].sourceInfo.adapterId;
                    source.header.id = paths[i].sourceInfo.id;
                    if (DisplayConfigGetDeviceInfo(ref source) == 0)
                    {
                        gdiName = source.viewGdiDeviceName ?? "";
                    }
                }

                MonitorEntry existing;
                if (byDevicePath.TryGetValue(devPath, out existing))
                {
                    if (active && !existing.active)
                    {
                        existing.active = true;
                        existing.gdiName = gdiName;
                        existing.pathInfo = paths[i];
                    }
                }
                else
                {
                    var entry = new MonitorEntry
                    {
                        gdiName = gdiName,
                        friendlyName = target.monitorFriendlyDeviceName ?? "",
                        devicePath = devPath,
                        active = active,
                        available = paths[i].targetInfo.targetAvailable,
                        pathInfo = paths[i]
                    };
                    byDevicePath[devPath] = entry;
                    result.Add(entry);
                }
            }
            return result;
        }

        public static bool SetMonitorInputByGdiName(string targetGdiName, byte vcpCode, uint newValue)
        {
            if (string.IsNullOrEmpty(targetGdiName)) return false;
            bool success = false;
            EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr hMon, IntPtr hdc, ref RECT rect, IntPtr data) =>
            {
                var mi = new MONITORINFOEX();
                mi.cbSize = Marshal.SizeOf(typeof(MONITORINFOEX));
                if (!GetMonitorInfo(hMon, ref mi)) return true;
                if (!string.Equals(mi.szDevice, targetGdiName, StringComparison.OrdinalIgnoreCase)) return true;

                uint count = 0;
                if (GetNumberOfPhysicalMonitorsFromHMONITOR(hMon, out count) && count > 0)
                {
                    var pms = new PHYSICAL_MONITOR[count];
                    if (GetPhysicalMonitorsFromHMONITOR(hMon, count, pms))
                    {
                        try
                        {
                            for (int attempt = 1; attempt <= 4; attempt++)
                            {
                                if (SetVCPFeature(pms[0].hPhysicalMonitor, vcpCode, newValue))
                                {
                                    success = true;
                                    Logger.Info(string.Format("DDC/CI SetVCP(0x{0:X2} = 0x{1:X2}) succeeded on {2} (attempt {3})", vcpCode, newValue, targetGdiName, attempt));
                                    break;
                                }
                                int err = Marshal.GetLastWin32Error();
                                Logger.Error(string.Format("DDC/CI SetVCP failed on {0} (attempt {1}, err={2})", targetGdiName, attempt, err));
                                Thread.Sleep(100);
                            }
                        }
                        finally
                        {
                            DestroyPhysicalMonitors(count, pms);
                        }
                    }
                }
                return false;
            }, IntPtr.Zero);
            return success;
        }

        public static int GetMonitorInputByGdiName(string targetGdiName, byte vcpCode)
        {
            if (string.IsNullOrEmpty(targetGdiName)) return -1;
            int value = -1;
            EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr hMon, IntPtr hdc, ref RECT rect, IntPtr data) =>
            {
                var mi = new MONITORINFOEX();
                mi.cbSize = Marshal.SizeOf(typeof(MONITORINFOEX));
                if (!GetMonitorInfo(hMon, ref mi)) return true;
                if (!string.Equals(mi.szDevice, targetGdiName, StringComparison.OrdinalIgnoreCase)) return true;

                uint count = 0;
                if (GetNumberOfPhysicalMonitorsFromHMONITOR(hMon, out count) && count > 0)
                {
                    var pms = new PHYSICAL_MONITOR[count];
                    if (GetPhysicalMonitorsFromHMONITOR(hMon, count, pms))
                    {
                        try
                        {
                            for (int attempt = 1; attempt <= 3; attempt++)
                            {
                                uint cur, max;
                                if (GetVCPFeatureAndVCPFeatureReply(pms[0].hPhysicalMonitor, vcpCode, IntPtr.Zero, out cur, out max))
                                {
                                    value = (int)cur;
                                    break;
                                }
                                Thread.Sleep(80);
                            }
                        }
                        finally
                        {
                            DestroyPhysicalMonitors(count, pms);
                        }
                    }
                }
                return false;
            }, IntPtr.Zero);
            return value;
        }
    }

    public class SwitchController
    {
        private readonly AppConfig _cfg;
        private readonly object _switchLock = new object();

        public event Action StateChanged;

        public SwitchController(AppConfig cfg)
        {
            _cfg = cfg;
        }

        private static bool Matches(MonitorEntry m, string id)
        {
            if (m == null || string.IsNullOrEmpty(id)) return false;
            return (m.devicePath != null && m.devicePath.IndexOf(id, StringComparison.OrdinalIgnoreCase) >= 0) ||
                   (m.friendlyName != null && m.friendlyName.IndexOf(id, StringComparison.OrdinalIgnoreCase) >= 0);
        }

        public Dictionary<string, object> GetStatus()
        {
            var all = NativeDisplay.QueryMonitors(false);
            var activeList = new List<string>();
            bool switchActive = false;
            bool keepActive = false;
            int tclInput = -1;

            foreach (var m in all)
            {
                if (m.active)
                {
                    activeList.Add(string.Format("{0} ({1})", m.friendlyName, m.gdiName));
                }
                if (Matches(m, _cfg.switchMonitorId))
                {
                    switchActive = m.active;
                    if (m.active)
                    {
                        tclInput = NativeDisplay.GetMonitorInputByGdiName(m.gdiName, 0x60);
                    }
                }
                if (Matches(m, _cfg.keepMonitorId))
                {
                    keepActive = m.active;
                }
            }

            string mode = (switchActive && keepActive) ? "dual" : (keepActive && !switchActive ? "single" : "other");
            return new Dictionary<string, object>
            {
                { "ok", true },
                { "mode", mode },
                { "host", Environment.MachineName },
                { "switchMonitorActive", switchActive },
                { "keepMonitorActive", keepActive },
                { "switchMonitorVcp60", tclInput },
                { "activeMonitors", activeList }
            };
        }

        public bool IsDualMode()
        {
            var all = NativeDisplay.QueryMonitors(true);
            foreach (var m in all)
            {
                if (Matches(m, _cfg.switchMonitorId) && m.active)
                {
                    return true;
                }
            }
            return false;
        }

        public Dictionary<string, object> SwitchToMac()
        {
            lock (_switchLock)
            {
                Logger.Info("Action: SwitchToMac requested");
                var all = NativeDisplay.QueryMonitors(false);
                MonitorEntry switchMon = null;
                MonitorEntry keepMon = null;

                foreach (var m in all)
                {
                    if (Matches(m, _cfg.switchMonitorId)) switchMon = m;
                    if (Matches(m, _cfg.keepMonitorId)) keepMon = m;
                }

                if (keepMon == null)
                {
                    string err = "Keep monitor (" + _cfg.keepMonitorId + ") not found.";
                    Logger.Error(err);
                    return new Dictionary<string, object> { { "ok", false }, { "error", err } };
                }

                bool ddcOk = false;
                if (switchMon != null && switchMon.active)
                {
                    ddcOk = NativeDisplay.SetMonitorInputByGdiName(switchMon.gdiName, 0x60, (uint)_cfg.macInputCode);
                    if (_cfg.delayBeforeSingleMs > 0)
                    {
                        Thread.Sleep(_cfg.delayBeforeSingleMs);
                    }
                }
                else
                {
                    Logger.Info("Switch monitor is already inactive in Windows; skipping DDC/CI switch.");
                }

                var p = keepMon.pathInfo;
                p.flags = NativeDisplay.DISPLAYCONFIG_PATH_ACTIVE;
                p.sourceInfo.id = 0;
                p.sourceInfo.modeInfoIdx = NativeDisplay.DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
                p.targetInfo.modeInfoIdx = NativeDisplay.DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

                int rc = NativeDisplay.SetDisplayConfig(
                    1,
                    new[] { p },
                    0,
                    null,
                    NativeDisplay.SDC_APPLY | NativeDisplay.SDC_USE_SUPPLIED_DISPLAY_CONFIG | NativeDisplay.SDC_ALLOW_CHANGES | NativeDisplay.SDC_SAVE_TO_DATABASE
                );

                Logger.Info("SetDisplayConfig(Single " + keepMon.friendlyName + ") rc=" + rc);
                NotifyChanged();

                return new Dictionary<string, object>
                {
                    { "ok", rc == 0 },
                    { "mode", rc == 0 ? "single" : "unknown" },
                    { "ddcSent", ddcOk },
                    { "setDisplayConfigRc", rc }
                };
            }
        }

        public Dictionary<string, object> SwitchToWin(bool sendDdc = true)
        {
            lock (_switchLock)
            {
                Logger.Info("Action: SwitchToWin requested (sendDdc=" + sendDdc + ")");

                int rc = NativeDisplay.SetDisplayConfig(
                    0,
                    null,
                    0,
                    null,
                    NativeDisplay.SDC_APPLY | NativeDisplay.SDC_TOPOLOGY_EXTEND
                );
                Logger.Info("SetDisplayConfig(TOPOLOGY_EXTEND) rc=" + rc);

                Thread.Sleep(250);
                var after = NativeDisplay.QueryMonitors(false);
                MonitorEntry switchMon = null;
                MonitorEntry keepMon = null;
                foreach (var m in after)
                {
                    if (Matches(m, _cfg.switchMonitorId)) switchMon = m;
                    if (Matches(m, _cfg.keepMonitorId)) keepMon = m;
                }

                if (rc != 0 || (switchMon != null && !switchMon.active && keepMon != null))
                {
                    Logger.Info("Fallback: applying explicit 2-monitor path config");
                    if (switchMon != null && keepMon != null)
                    {
                        var p1 = switchMon.pathInfo;
                        p1.flags = NativeDisplay.DISPLAYCONFIG_PATH_ACTIVE;
                        p1.sourceInfo.id = 0;
                        p1.sourceInfo.modeInfoIdx = NativeDisplay.DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
                        p1.targetInfo.modeInfoIdx = NativeDisplay.DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

                        var p2 = keepMon.pathInfo;
                        p2.flags = NativeDisplay.DISPLAYCONFIG_PATH_ACTIVE;
                        p2.sourceInfo.id = 1;
                        p2.sourceInfo.modeInfoIdx = NativeDisplay.DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
                        p2.targetInfo.modeInfoIdx = NativeDisplay.DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

                        rc = NativeDisplay.SetDisplayConfig(
                            2,
                            new[] { p1, p2 },
                            0,
                            null,
                            NativeDisplay.SDC_APPLY | NativeDisplay.SDC_USE_SUPPLIED_DISPLAY_CONFIG | NativeDisplay.SDC_ALLOW_CHANGES | NativeDisplay.SDC_SAVE_TO_DATABASE
                        );
                        Logger.Info("Fallback SetDisplayConfig(Dual) rc=" + rc);
                        Thread.Sleep(350);
                        after = NativeDisplay.QueryMonitors(false);
                        foreach (var m in after)
                        {
                            if (Matches(m, _cfg.switchMonitorId)) switchMon = m;
                        }
                    }
                }

                bool ddcOk = false;
                if (sendDdc && switchMon != null && switchMon.active)
                {
                    Thread.Sleep(400);
                    ddcOk = NativeDisplay.SetMonitorInputByGdiName(switchMon.gdiName, 0x60, (uint)_cfg.winInputCode);
                }

                NotifyChanged();

                return new Dictionary<string, object>
                {
                    { "ok", rc == 0 },
                    { "mode", rc == 0 ? "dual" : "unknown" },
                    { "ddcSent", ddcOk },
                    { "setDisplayConfigRc", rc }
                };
            }
        }

        public Dictionary<string, object> Toggle()
        {
            return IsDualMode() ? SwitchToMac() : SwitchToWin(true);
        }

        private void NotifyChanged()
        {
            var handler = StateChanged;
            if (handler != null) handler();
        }
    }

    public class LanServer : IDisposable
    {
        private readonly AppConfig _cfg;
        private readonly SwitchController _controller;
        private TcpListener _listener;
        private volatile bool _running;
        private Thread _thread;

        public LanServer(AppConfig cfg, SwitchController controller)
        {
            _cfg = cfg;
            _controller = controller;
        }

        public bool Start(out string error)
        {
            error = null;
            try
            {
                _listener = new TcpListener(IPAddress.Any, _cfg.port);
                _listener.Start();
                _running = true;
                _thread = new Thread(AcceptLoop) { IsBackground = true };
                _thread.Start();
                Logger.Info("LAN HTTP server listening on 0.0.0.0:" + _cfg.port);
                return true;
            }
            catch (Exception ex)
            {
                error = ex.Message;
                Logger.Error("Failed to start LAN server: " + ex);
                return false;
            }
        }

        private void AcceptLoop()
        {
            while (_running)
            {
                try
                {
                    var client = _listener.AcceptTcpClient();
                    ThreadPool.QueueUserWorkItem(_ => HandleClient(client));
                }
                catch (SocketException)
                {
                    if (!_running) break;
                }
                catch (Exception ex)
                {
                    if (_running) Logger.Error("AcceptLoop error: " + ex.Message);
                }
            }
        }

        private void HandleClient(TcpClient client)
        {
            using (client)
            {
                try
                {
                    client.ReceiveTimeout = 3000;
                    client.SendTimeout = 3000;
                    var stream = client.GetStream();
                    var reader = new StreamReader(stream, Encoding.ASCII);

                    string requestLine = reader.ReadLine();
                    if (string.IsNullOrEmpty(requestLine)) return;

                    var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    string line;
                    while (!string.IsNullOrEmpty(line = reader.ReadLine()))
                    {
                        int idx = line.IndexOf(':');
                        if (idx > 0)
                        {
                            headers[line.Substring(0, idx).Trim()] = line.Substring(idx + 1).Trim();
                        }
                    }

                    string[] parts = requestLine.Split(' ');
                    if (parts.Length < 2)
                    {
                        SendJson(stream, 400, new Dictionary<string, object> { { "ok", false }, { "error", "Bad request" } });
                        return;
                    }

                    string rawTarget = parts[1];
                    string path = rawTarget;
                    string query = "";
                    int qIdx = rawTarget.IndexOf('?');
                    if (qIdx >= 0)
                    {
                        path = rawTarget.Substring(0, qIdx);
                        query = rawTarget.Substring(qIdx + 1);
                    }

                    var queryParams = ParseQuery(query);
                    string token = null;
                    if (!queryParams.TryGetValue("token", out token))
                    {
                        headers.TryGetValue("X-Auth-Token", out token);
                    }

                    if (!string.IsNullOrEmpty(_cfg.token) && !string.Equals(token, _cfg.token, StringComparison.Ordinal))
                    {
                        Logger.Error("Unauthorized LAN request to " + path + " from " + client.Client.RemoteEndPoint);
                        SendJson(stream, 401, new Dictionary<string, object> { { "ok", false }, { "error", "Unauthorized" } });
                        return;
                    }

                    Logger.Info("LAN request " + parts[0] + " " + path + " from " + client.Client.RemoteEndPoint);

                    Dictionary<string, object> body;
                    switch (path.ToLowerInvariant())
                    {
                        case "/to-mac":
                            body = _controller.SwitchToMac();
                            SendJson(stream, 200, body);
                            break;
                        case "/to-win":
                            bool sendDdc = true;
                            string noddc;
                            if (queryParams.TryGetValue("noddc", out noddc) && (noddc == "1" || noddc.Equals("true", StringComparison.OrdinalIgnoreCase)))
                                sendDdc = false;
                            body = _controller.SwitchToWin(sendDdc);
                            SendJson(stream, 200, body);
                            break;
                        case "/toggle":
                            body = _controller.Toggle();
                            SendJson(stream, 200, body);
                            break;
                        case "/status":
                        case "/":
                            body = _controller.GetStatus();
                            SendJson(stream, 200, body);
                            break;
                        default:
                            SendJson(stream, 404, new Dictionary<string, object> { { "ok", false }, { "error", "Not found" } });
                            break;
                    }
                }
                catch (Exception ex)
                {
                    Logger.Error("HandleClient error: " + ex.Message);
                }
            }
        }

        private static Dictionary<string, string> ParseQuery(string query)
        {
            var dict = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            if (string.IsNullOrEmpty(query)) return dict;
            foreach (var pair in query.Split('&'))
            {
                if (string.IsNullOrEmpty(pair)) continue;
                int eq = pair.IndexOf('=');
                if (eq >= 0)
                {
                    dict[Uri.UnescapeDataString(pair.Substring(0, eq))] = Uri.UnescapeDataString(pair.Substring(eq + 1));
                }
                else
                {
                    dict[Uri.UnescapeDataString(pair)] = "";
                }
            }
            return dict;
        }

        private static void SendJson(NetworkStream stream, int statusCode, object payload)
        {
            var serializer = new JavaScriptSerializer();
            string json = serializer.Serialize(payload);
            byte[] bodyBytes = Encoding.UTF8.GetBytes(json);
            string statusText = statusCode == 200 ? "OK" : (statusCode == 401 ? "Unauthorized" : (statusCode == 404 ? "Not Found" : "Bad Request"));
            string header = string.Format(
                "HTTP/1.1 {0} {1}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {2}\r\nConnection: close\r\n\r\n",
                statusCode, statusText, bodyBytes.Length);
            byte[] headerBytes = Encoding.ASCII.GetBytes(header);
            stream.Write(headerBytes, 0, headerBytes.Length);
            stream.Write(bodyBytes, 0, bodyBytes.Length);
            stream.Flush();
        }

        public void Dispose()
        {
            _running = false;
            try { if (_listener != null) _listener.Stop(); } catch { }
        }
    }

    public class TrayApp : ApplicationContext
    {
        private const string RunRegKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        private const string RunAppName = "MonitorSwitch";

        private readonly AppConfig _cfg;
        private readonly SwitchController _controller;
        private readonly LanServer _server;
        private readonly NotifyIcon _trayIcon;
        private readonly ToolStripMenuItem _statusItem;
        private readonly ToolStripMenuItem _startupItem;
        private readonly SynchronizationContext _uiCtx;

        public TrayApp(AppConfig cfg)
        {
            _cfg = cfg;
            _uiCtx = SynchronizationContext.Current ?? new WindowsFormsSynchronizationContext();
            _controller = new SwitchController(cfg);
            _controller.StateChanged += () => _uiCtx.Post(_ => RefreshTray(), null);

            _statusItem = new ToolStripMenuItem("状态加载中...") { Enabled = false };
            _startupItem = new ToolStripMenuItem("开机自动启动", null, OnToggleStartup)
            {
                Checked = IsStartupEnabled()
            };

            var menu = new ContextMenuStrip();
            menu.Items.Add(_statusItem);
            menu.Items.Add(new ToolStripMenuItem("局域网服务: " + Environment.MachineName + ".local:" + cfg.port) { Enabled = false });
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("切换到 Mac（TCL → Type-C + Win 切单屏）", null, (s, e) => RunAsync(() => _controller.SwitchToMac()));
            menu.Items.Add("恢复 Windows 双屏（TCL → DP + Win 双屏）", null, (s, e) => RunAsync(() => _controller.SwitchToWin(true)));
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(_startupItem);
            menu.Items.Add("打开配置文件 (config.json)", null, (s, e) => OpenFile(Program.ConfigPath));
            menu.Items.Add("打开日志 (monitor-switch.log)", null, (s, e) => OpenFile(Logger.LogPath));
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("退出", null, OnExit);

            _trayIcon = new NotifyIcon
            {
                ContextMenuStrip = menu,
                Visible = true
            };
            _trayIcon.DoubleClick += (s, e) => RunAsync(() => _controller.Toggle());

            _server = new LanServer(cfg, _controller);
            string serverErr;
            if (!_server.Start(out serverErr))
            {
                _trayIcon.ShowBalloonTip(4000, "MonitorSwitch", "局域网服务启动失败: " + serverErr, ToolTipIcon.Warning);
            }

            SystemEvents.DisplaySettingsChanged += OnDisplaySettingsChanged;
            RefreshTray();
        }

        private void OnDisplaySettingsChanged(object sender, EventArgs e)
        {
            _uiCtx.Post(_ => RefreshTray(), null);
        }

        private void RunAsync(Action action)
        {
            ThreadPool.QueueUserWorkItem(_ =>
            {
                try { action(); }
                catch (Exception ex) { Logger.Error("Action failed: " + ex); }
            });
        }

        private void RefreshTray()
        {
            try
            {
                bool dual = _controller.IsDualMode();
                string label = dual ? "当前: 双屏 (TCL + XG27UCG)" : "当前: 单屏 (仅 XG27UCG)";
                _statusItem.Text = label;
                _trayIcon.Text = "MonitorSwitch - " + (dual ? "双屏" : "单屏") + " (:" + _cfg.port + ")";
                Icon oldIcon = _trayIcon.Icon;
                _trayIcon.Icon = CreateMonitorIcon(dual);
                if (oldIcon != null) oldIcon.Dispose();
            }
            catch (Exception ex)
            {
                Logger.Error("RefreshTray error: " + ex.Message);
            }
        }

        private static Icon CreateMonitorIcon(bool dual)
        {
            using (var bmp = new Bitmap(32, 32))
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.Clear(Color.Transparent);

                using (var leftBrush = new SolidBrush(dual ? Color.FromArgb(66, 165, 245) : Color.FromArgb(95, 95, 105)))
                using (var pen = new Pen(dual ? Color.White : Color.FromArgb(145, 145, 155), 1.6f))
                {
                    g.FillRectangle(leftBrush, 2, 7, 13, 14);
                    g.DrawRectangle(pen, 2, 7, 13, 14);
                    g.DrawLine(pen, 8, 21, 8, 25);
                    g.DrawLine(pen, 5, 25, 11, 25);
                }

                using (var rightBrush = new SolidBrush(Color.FromArgb(76, 175, 80)))
                using (var pen = new Pen(Color.White, 1.6f))
                {
                    g.FillRectangle(rightBrush, 17, 7, 13, 14);
                    g.DrawRectangle(pen, 17, 7, 13, 14);
                    g.DrawLine(pen, 23, 21, 23, 25);
                    g.DrawLine(pen, 20, 25, 26, 25);
                }

                IntPtr hIcon = bmp.GetHicon();
                try { return (Icon)Icon.FromHandle(hIcon).Clone(); }
                finally { NativeDisplay.DestroyIcon(hIcon); }
            }
        }

        private bool IsStartupEnabled()
        {
            try
            {
                using (var key = Registry.CurrentUser.OpenSubKey(RunRegKey, false))
                {
                    return key != null && key.GetValue(RunAppName) != null;
                }
            }
            catch { return false; }
        }

        private void OnToggleStartup(object sender, EventArgs e)
        {
            try
            {
                using (var key = Registry.CurrentUser.OpenSubKey(RunRegKey, true))
                {
                    if (key == null) return;
                    if (IsStartupEnabled())
                    {
                        key.DeleteValue(RunAppName, false);
                        _startupItem.Checked = false;
                        Logger.Info("Disabled run-at-startup");
                    }
                    else
                    {
                        key.SetValue(RunAppName, "\"" + Application.ExecutablePath + "\"");
                        _startupItem.Checked = true;
                        Logger.Info("Enabled run-at-startup");
                    }
                }
            }
            catch (Exception ex)
            {
                Logger.Error("ToggleStartup failed: " + ex.Message);
            }
        }

        private static void OpenFile(string path)
        {
            try
            {
                if (!File.Exists(path)) File.WriteAllText(path, "", Encoding.UTF8);
                Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
            }
            catch { }
        }

        private void OnExit(object sender, EventArgs e)
        {
            SystemEvents.DisplaySettingsChanged -= OnDisplaySettingsChanged;
            _server.Dispose();
            _trayIcon.Visible = false;
            _trayIcon.Dispose();
            ExitThread();
        }
    }

    public static class Program
    {
        public static string ConfigPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "config.json");

        public static AppConfig LoadConfig()
        {
            if (File.Exists(ConfigPath))
            {
                try
                {
                    string json = File.ReadAllText(ConfigPath, Encoding.UTF8);
                    var ser = new JavaScriptSerializer();
                    var cfg = ser.Deserialize<AppConfig>(json);
                    if (cfg != null) return cfg;
                }
                catch (Exception ex)
                {
                    Logger.Error("Failed to parse config.json: " + ex.Message);
                }
            }
            return new AppConfig();
        }

        [STAThread]
        public static int Main(string[] args)
        {
            var cfg = LoadConfig();
            var serializer = new JavaScriptSerializer();

            if (args.Length > 0)
            {
                var ctrl = new SwitchController(cfg);
                string cmd = args[0].Trim().ToLowerInvariant();
                Dictionary<string, object> res = null;
                if (cmd == "--to-mac") res = ctrl.SwitchToMac();
                else if (cmd == "--to-win") res = ctrl.SwitchToWin(true);
                else if (cmd == "--toggle") res = ctrl.Toggle();
                else if (cmd == "--status") res = ctrl.GetStatus();
                else
                {
                    Console.WriteLine("Usage: MonitorSwitch.exe [--to-mac | --to-win | --toggle | --status]");
                    return 2;
                }
                Console.WriteLine(serializer.Serialize(res));
                return (res != null && res.ContainsKey("ok") && (bool)res["ok"]) ? 0 : 1;
            }

            bool createdNew;
            using (var mutex = new Mutex(true, "Local\\MonitorSwitch_SingleInstance", out createdNew))
            {
                if (!createdNew)
                {
                    Logger.Info("Another MonitorSwitch instance is already running; exiting.");
                    return 0;
                }
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                Application.Run(new TrayApp(cfg));
                return 0;
            }
        }
    }
}
