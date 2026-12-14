using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace MonitorSwitchSetup
{
    public class InstallerForm : Form
    {
        private const string AppName = "MonitorSwitch";
        private const string RunRegKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        private const int DefaultPort = 18765;

        private readonly string _installDir = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            AppName
        );

        private readonly CheckBox _chkStartup;
        private readonly CheckBox _chkShortcuts;
        private readonly CheckBox _chkFirewall;
        private readonly CheckBox _chkLaunch;
        private readonly Button _btnInstall;
        private readonly Button _btnUninstall;
        private readonly Label _lblStatus;

        [DllImport("user32.dll")]
        private static extern bool SetProcessDPIAware();

        public InstallerForm()
        {
            Text = "MonitorSwitch 安装程序";
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            MinimizeBox = true;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(460, 340);
            BackColor = Color.White;
            Font = new Font("Microsoft YaHei UI", 9.5f);

            var title = new Label
            {
                Text = "MonitorSwitch（Windows 轻量托盘版）",
                Font = new Font("Microsoft YaHei UI", 13f, FontStyle.Bold),
                ForeColor = Color.FromArgb(25, 35, 50),
                Location = new Point(24, 20),
                AutoSize = true
            };

            var subtitle = new Label
            {
                Text = "TCL 27C2A Pro ↔ Windows / Mac 双向一键切换与单双屏联动\n安装位置: " + _installDir,
                ForeColor = Color.FromArgb(90, 100, 115),
                Location = new Point(24, 52),
                Size = new Size(412, 40)
            };

            _chkStartup = new CheckBox
            {
                Text = "开机自动启动（推荐）",
                Checked = true,
                Location = new Point(26, 106),
                AutoSize = true
            };

            _chkShortcuts = new CheckBox
            {
                Text = "创建桌面快捷方式与开始菜单快捷方式",
                Checked = true,
                Location = new Point(26, 136),
                AutoSize = true
            };

            _chkFirewall = new CheckBox
            {
                Text = "放行局域网防火墙（TCP 18765，供 Mac 一键唤醒双屏）",
                Checked = true,
                Location = new Point(26, 166),
                AutoSize = true
            };

            _chkLaunch = new CheckBox
            {
                Text = "安装完成后立即启动",
                Checked = true,
                Location = new Point(26, 196),
                AutoSize = true
            };

            _lblStatus = new Label
            {
                Text = "准备就绪。安装后在右下角系统托盘右键或双击图标即可一键切换。",
                ForeColor = Color.FromArgb(70, 80, 95),
                Location = new Point(24, 232),
                Size = new Size(412, 38)
            };

            _btnInstall = new Button
            {
                Text = Directory.Exists(_installDir) ? "更新 / 重新安装" : "一键安装",
                BackColor = Color.FromArgb(37, 99, 235),
                ForeColor = Color.White,
                FlatStyle = FlatStyle.Flat,
                Font = new Font("Microsoft YaHei UI", 10f, FontStyle.Bold),
                Location = new Point(24, 280),
                Size = new Size(270, 38),
                Cursor = Cursors.Hand
            };
            _btnInstall.FlatAppearance.BorderSize = 0;
            _btnInstall.Click += (s, e) => DoInstall();

            _btnUninstall = new Button
            {
                Text = "卸载",
                BackColor = Color.FromArgb(243, 244, 246),
                ForeColor = Color.FromArgb(55, 65, 81),
                FlatStyle = FlatStyle.Flat,
                Location = new Point(308, 280),
                Size = new Size(128, 38),
                Enabled = Directory.Exists(_installDir),
                Cursor = Cursors.Hand
            };
            _btnUninstall.FlatAppearance.BorderColor = Color.FromArgb(209, 213, 219);
            _btnUninstall.Click += (s, e) => DoUninstall();

            Controls.AddRange(new Control[]
            {
                title, subtitle, _chkStartup, _chkShortcuts, _chkFirewall, _chkLaunch,
                _lblStatus, _btnInstall, _btnUninstall
            });
        }

        private void SetBusy(bool busy, string status)
        {
            _btnInstall.Enabled = !busy;
            _btnUninstall.Enabled = !busy && Directory.Exists(_installDir);
            _lblStatus.Text = status;
            Application.DoEvents();
        }

        private static void StopRunningApp()
        {
            foreach (var proc in Process.GetProcessesByName(AppName))
            {
                try
                {
                    proc.Kill();
                    proc.WaitForExit(2000);
                }
                catch { }
            }
            Thread.Sleep(250);
        }

        private static void ExtractResource(string resourceName, string targetPath, bool overwrite)
        {
            if (!overwrite && File.Exists(targetPath)) return;
            using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(resourceName))
            {
                if (stream == null) throw new Exception("缺少内嵌资源: " + resourceName);
                using (var fs = new FileStream(targetPath, FileMode.Create, FileAccess.Write))
                {
                    stream.CopyTo(fs);
                }
            }
        }

        private static void CreateShortcut(string shortcutPath, string targetExe, string workDir, string desc)
        {
            Type shellType = Type.GetTypeFromProgID("WScript.Shell");
            if (shellType == null) return;
            dynamic shell = Activator.CreateInstance(shellType);
            dynamic lnk = shell.CreateShortcut(shortcutPath);
            lnk.TargetPath = targetExe;
            lnk.WorkingDirectory = workDir;
            lnk.Description = desc;
            lnk.IconLocation = targetExe + ",0";
            lnk.Save();
        }

        private static void RunElevatedFirewallSetup(int port, bool removeOnly)
        {
            string ruleName = "MonitorSwitch LAN Sync (TCP " + port + ")";
            string cmd;
            if (removeOnly)
            {
                cmd = "Remove-NetFirewallRule -DisplayName '" + ruleName + "' -ErrorAction SilentlyContinue; " +
                      "Remove-NetFirewallRule -DisplayName 'monitorswitch.exe' -ErrorAction SilentlyContinue";
            }
            else
            {
                cmd = "Remove-NetFirewallRule -DisplayName '" + ruleName + "' -ErrorAction SilentlyContinue; " +
                      "Remove-NetFirewallRule -DisplayName 'monitorswitch.exe' -ErrorAction SilentlyContinue; " +
                      "New-NetFirewallRule -DisplayName '" + ruleName + "' -Direction Inbound -Action Allow -Protocol TCP -LocalPort " + port + " -Profile Private,Domain -RemoteAddress LocalSubnet | Out-Null";
            }

            var psi = new ProcessStartInfo
            {
                FileName = "powershell.exe",
                Arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command \"" + cmd + "\"",
                Verb = "runas",
                UseShellExecute = true
            };
            using (var p = Process.Start(psi))
            {
                if (p != null) p.WaitForExit(15000);
            }
        }

        private void DoInstall()
        {
            try
            {
                SetBusy(true, "正在安装 MonitorSwitch...");
                StopRunningApp();

                Directory.CreateDirectory(_installDir);
                string exePath = Path.Combine(_installDir, "MonitorSwitch.exe");
                string cfgPath = Path.Combine(_installDir, "config.json");

                ExtractResource("MonitorSwitch.exe", exePath, overwrite: true);
                ExtractResource("config.json", cfgPath, overwrite: false);

                // Startup
                using (var key = Registry.CurrentUser.OpenSubKey(RunRegKey, true))
                {
                    if (key != null)
                    {
                        if (_chkStartup.Checked)
                            key.SetValue(AppName, "\"" + exePath + "\"");
                        else
                            key.DeleteValue(AppName, false);
                    }
                }

                // Shortcuts
                if (_chkShortcuts.Checked)
                {
                    string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
                    string startMenu = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs));
                    CreateShortcut(Path.Combine(desktop, "MonitorSwitch.lnk"), exePath, _installDir, "TCL 27C2A Pro 双屏/Mac 一键切换");
                    CreateShortcut(Path.Combine(startMenu, "MonitorSwitch.lnk"), exePath, _installDir, "TCL 27C2A Pro 双屏/Mac 一键切换");
                }

                // Firewall
                if (_chkFirewall.Checked)
                {
                    SetBusy(true, "正在请求管理员权限配置局域网防火墙（TCP 18765）...");
                    try
                    {
                        RunElevatedFirewallSetup(DefaultPort, removeOnly: false);
                    }
                    catch (Exception fwEx)
                    {
                        MessageBox.Show("防火墙规则未自动写入（可能取消了管理员确认）：\n" + fwEx.Message + "\n\n后续启动时若弹出防火墙提示，勾选“专用网络”允许即可。",
                            "提示", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    }
                }

                if (_chkLaunch.Checked)
                {
                    Process.Start(new ProcessStartInfo(exePath) { WorkingDirectory = _installDir, UseShellExecute = true });
                }

                _btnInstall.Text = "更新 / 重新安装";
                SetBusy(false, "安装完成！MonitorSwitch 已安装在本地并在右下角托盘运行。");
                MessageBox.Show(
                    "MonitorSwitch 安装完成！\n\n" +
                    "• 双击右下角托盘双屏图标：在 Mac 单屏 / Win 双屏间来回切换\n" +
                    "• 右键托盘图标：手动选择切换到 Mac 或恢复 Windows 双屏",
                    "安装成功", MessageBoxButtons.OK, MessageBoxIcon.Information);
                Close();
            }
            catch (Exception ex)
            {
                SetBusy(false, "安装失败: " + ex.Message);
                MessageBox.Show("安装过程中出错：\n" + ex.Message, "错误", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private void DoUninstall()
        {
            if (MessageBox.Show("确定要卸载 MonitorSwitch 吗？（将移除程序、快捷方式和开机自启）",
                "确认卸载", MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes)
                return;

            try
            {
                SetBusy(true, "正在卸载...");
                StopRunningApp();

                using (var key = Registry.CurrentUser.OpenSubKey(RunRegKey, true))
                {
                    if (key != null) key.DeleteValue(AppName, false);
                }

                string desktopLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "MonitorSwitch.lnk");
                string startLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "MonitorSwitch.lnk");
                if (File.Exists(desktopLnk)) File.Delete(desktopLnk);
                if (File.Exists(startLnk)) File.Delete(startLnk);

                if (Directory.Exists(_installDir))
                    Directory.Delete(_installDir, true);

                try { RunElevatedFirewallSetup(DefaultPort, removeOnly: true); } catch { }

                _btnInstall.Text = "一键安装";
                SetBusy(false, "已彻底卸载 MonitorSwitch。");
                MessageBox.Show("MonitorSwitch 已卸载。", "卸载完成", MessageBoxButtons.OK, MessageBoxIcon.Information);
            }
            catch (Exception ex)
            {
                SetBusy(false, "卸载失败: " + ex.Message);
                MessageBox.Show("卸载出错：\n" + ex.Message, "错误", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        [STAThread]
        public static void Main()
        {
            try { SetProcessDPIAware(); } catch { }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new InstallerForm());
        }
    }
}
