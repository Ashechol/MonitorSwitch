import Cocoa
import Foundation

struct AppConfig: Codable {
    var winHost: String = "your-win-pc.local"
    var winIp: String = "192.168.1.100"
    var port: Int = 18765
    var token: String = "YOUR_SHARED_TOKEN_HERE"
    var monitorKeyword: String = "SHARED_MONITOR"
    var winInputCode: Int = 15
    var delayBeforeDdcMs: Int = 300
}

final class Logger {
    static let logDir = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent(".config/monitorswitch", isDirectory: true)
    static let logFile = logDir.appendingPathComponent("monitorswitch.log")
    private static let queue = DispatchQueue(label: "com.monitorswitch.app.log")

    static func info(_ msg: String) {
        queue.async {
            try? FileManager.default.createDirectory(at: logDir, withIntermediateDirectories: true)
            let formatter = DateFormatter()
            formatter.dateFormat = "yyyy-MM-dd HH:mm:ss"
            let line = "[\(formatter.string(from: Date()))] \(msg)\n"
            if let data = line.data(using: .utf8) {
                if FileManager.default.fileExists(atPath: logFile.path),
                   let fh = try? FileHandle(forWritingTo: logFile) {
                    fh.seekToEndOfFile()
                    fh.write(data)
                    try? fh.close()
                } else {
                    try? data.write(to: logFile)
                }
            }
        }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var statusItem: NSStatusItem!
    private var startupItem: NSMenuItem!
    private var statusHeaderItem: NSMenuItem!
    private var config = AppConfig()
    private let workQueue = DispatchQueue(label: "com.monitorswitch.app.work")

    private let configDir = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent(".config/monitorswitch", isDirectory: true)
    private var configURL: URL { configDir.appendingPathComponent("config.json") }
    private var launchAgentURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/LaunchAgents/com.monitorswitch.app.plist")
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let bundleId = Bundle.main.bundleIdentifier ?? "com.monitorswitch.app"
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: bundleId)
        if running.count > 1 {
            NSApp.terminate(nil)
            return
        }

        loadConfig()
        setupStatusBar()
        Logger.info("MonitorSwitch macOS launched (winHost=\(config.winHost), winIp=\(config.winIp), port=\(config.port))")
    }

    private func loadConfig() {
        try? FileManager.default.createDirectory(at: configDir, withIntermediateDirectories: true)
        if let data = try? Data(contentsOf: configURL),
           let loaded = try? JSONDecoder().decode(AppConfig.self, from: data) {
            config = loaded
            return
        }
        if let bundled = Bundle.main.url(forResource: "config", withExtension: "json"),
           let data = try? Data(contentsOf: bundled) {
            try? data.write(to: configURL)
            if let loaded = try? JSONDecoder().decode(AppConfig.self, from: data) {
                config = loaded
            }
        }
    }

    private func setupStatusBar() {
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        if let button = statusItem.button {
            if let img = NSImage(systemSymbolName: "display.2", accessibilityDescription: "MonitorSwitch") {
                img.isTemplate = true
                button.image = img
            } else {
                button.title = "🖥"
            }
            button.toolTip = "MonitorSwitch (TCL 27C2A Pro)"
        }

        let menu = NSMenu()

        statusHeaderItem = NSMenuItem(title: "MonitorSwitch · TCL 27C2A Pro", action: nil, keyEquivalent: "")
        statusHeaderItem.isEnabled = false
        menu.addItem(statusHeaderItem)
        menu.addItem(NSMenuItem.separator())

        let toWinItem = NSMenuItem(title: "切回 Windows（唤醒双屏 + TCL → DP）", action: #selector(onSwitchToWin), keyEquivalent: "")
        toWinItem.target = self
        menu.addItem(toWinItem)

        let toMacItem = NSMenuItem(title: "切到 Mac（拉回 TCL + Win 切单屏）", action: #selector(onSwitchToMac), keyEquivalent: "")
        toMacItem.target = self
        menu.addItem(toMacItem)

        menu.addItem(NSMenuItem.separator())

        let checkItem = NSMenuItem(title: "检查 Windows 局域网连接", action: #selector(onCheckStatus), keyEquivalent: "")
        checkItem.target = self
        menu.addItem(checkItem)

        startupItem = NSMenuItem(title: "开机自动启动", action: #selector(onToggleStartup), keyEquivalent: "")
        startupItem.target = self
        startupItem.state = FileManager.default.fileExists(atPath: launchAgentURL.path) ? .on : .off
        menu.addItem(startupItem)

        let openCfgItem = NSMenuItem(title: "打开配置文件 (config.json)", action: #selector(onOpenConfig), keyEquivalent: "")
        openCfgItem.target = self
        menu.addItem(openCfgItem)

        let openLogItem = NSMenuItem(title: "打开运行日志", action: #selector(onOpenLog), keyEquivalent: "")
        openLogItem.target = self
        menu.addItem(openLogItem)

        menu.addItem(NSMenuItem.separator())

        let quitItem = NSMenuItem(title: "退出 MonitorSwitch", action: #selector(onQuit), keyEquivalent: "")
        quitItem.target = self
        menu.addItem(quitItem)

        statusItem.menu = menu
    }

    @objc private func onSwitchToWin() {
        loadConfig()
        workQueue.async { [weak self] in
            guard let self = self else { return }
            Logger.info("Action: SwitchToWin")
            let (winOk, resp) = self.callWindows(path: "/to-win?token=\(self.config.token)&noddc=1")
            Logger.info("Windows /to-win ok=\(winOk) resp=\(resp)")

            if winOk && self.config.delayBeforeDdcMs > 0 {
                usleep(useconds_t(self.config.delayBeforeDdcMs * 1000))
            }

            let ddcOk = self.switchDisplayToWinViaM1DDC()
            Logger.info("m1ddc switch to DP(\(self.config.winInputCode)) ok=\(ddcOk)")

            if !winOk {
                self.notify(title: "MonitorSwitch", body: "未连上 Windows（\(self.config.winHost)），仅尝试切换了显示器 DP")
            } else if !ddcOk {
                self.notify(title: "MonitorSwitch", body: "Windows 已恢复双屏，但 m1ddc 切换 DP 失败，请检查日志")
            }
        }
    }

    @objc private func onSwitchToMac() {
        loadConfig()
        workQueue.async { [weak self] in
            guard let self = self else { return }
            Logger.info("Action: SwitchToMac")
            let (ok, resp) = self.callWindows(path: "/to-mac?token=\(self.config.token)")
            Logger.info("Windows /to-mac ok=\(ok) resp=\(resp)")
            if !ok {
                self.notify(title: "MonitorSwitch", body: "无法连接 Windows（\(self.config.winHost)），请确认 Windows 端已运行")
            }
        }
    }

    @objc private func onCheckStatus() {
        loadConfig()
        workQueue.async { [weak self] in
            guard let self = self else { return }
            let (ok, resp) = self.callWindows(path: "/status?token=\(self.config.token)")
            if ok {
                var modeText = resp
                if let data = resp.data(using: .utf8),
                   let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                   let mode = obj["mode"] as? String {
                    let host = (obj["host"] as? String) ?? self.config.winHost
                    let cn = (mode == "dual") ? "双屏" : (mode == "single" ? "单屏" : mode)
                    modeText = "Windows (\(host)) 在线 · 当前\(cn)"
                }
                self.notify(title: "MonitorSwitch 连接正常", body: modeText)
            } else {
                self.notify(title: "MonitorSwitch 未连上 Windows", body: "请检查 Windows 端是否运行及防火墙 TCP \(self.config.port)")
            }
        }
    }

    @objc private func onToggleStartup() {
        let fm = FileManager.default
        if fm.fileExists(atPath: launchAgentURL.path) {
            try? fm.removeItem(at: launchAgentURL)
            startupItem.state = .off
            Logger.info("Disabled launch at login")
        } else {
            let dir = launchAgentURL.deletingLastPathComponent()
            try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
            let execPath = Bundle.main.executablePath ?? "/Applications/MonitorSwitch.app/Contents/MacOS/MonitorSwitch"
            let plist = """
            <?xml version="1.0" encoding="UTF-8"?>
            <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
            <plist version="1.0">
            <dict>
                <key>Label</key>
                <string>com.monitorswitch.app</string>
                <key>ProgramArguments</key>
                <array>
                    <string>\(execPath)</string>
                </array>
                <key>RunAtLoad</key>
                <true/>
            </dict>
            </plist>
            """
            try? plist.write(to: launchAgentURL, atomically: true, encoding: .utf8)
            startupItem.state = .on
            Logger.info("Enabled launch at login")
        }
    }

    @objc private func onOpenConfig() {
        NSWorkspace.shared.open(configURL)
    }

    @objc private func onOpenLog() {
        if !FileManager.default.fileExists(atPath: Logger.logFile.path) {
            Logger.info("Log opened")
        }
        NSWorkspace.shared.open(Logger.logFile)
    }

    @objc private func onQuit() {
        NSApp.terminate(nil)
    }

    private func callWindows(path: String) -> (Bool, String) {
        let hosts = [config.winHost, config.winIp].filter { !$0.isEmpty }
        for host in hosts {
            let url = "http://\(host):\(config.port)\(path)"
            let (code, output) = runProcess("/usr/bin/curl", args: [
                "--noproxy", "*",
                "-fsS",
                "--connect-timeout", "2",
                "--max-time", "5",
                url
            ])
            if code == 0 {
                return (true, output.trimmingCharacters(in: .whitespacesAndNewlines))
            }
            Logger.info("curl \(host) failed (code=\(code)): \(output.trimmingCharacters(in: .whitespacesAndNewlines))")
        }
        return (false, "")
    }

    private func findM1DDC() -> String? {
        let candidates = ["/opt/homebrew/bin/m1ddc", "/usr/local/bin/m1ddc"]
        for c in candidates {
            if FileManager.default.isExecutableFile(atPath: c) {
                return c
            }
        }
        let (code, out) = runProcess("/usr/bin/which", args: ["m1ddc"])
        let path = out.trimmingCharacters(in: .whitespacesAndNewlines)
        if code == 0 && !path.isEmpty && FileManager.default.isExecutableFile(atPath: path) {
            return path
        }
        return nil
    }

    private func switchDisplayToWinViaM1DDC() -> Bool {
        guard let m1ddc = findM1DDC() else {
            Logger.info("ERROR: m1ddc not found")
            return false
        }
        let (_, listOut) = runProcess(m1ddc, args: ["display", "list"])
        var displayId = "1"
        for line in listOut.components(separatedBy: .newlines) {
            let upper = line.uppercased()
            if upper.contains(config.monitorKeyword.uppercased()) || upper.contains("TCL") {
                if let start = line.firstIndex(of: "["),
                   let end = line.firstIndex(of: "]"),
                   start < end {
                    let id = String(line[line.index(after: start)..<end]).trimmingCharacters(in: .whitespaces)
                    if !id.isEmpty {
                        displayId = id
                        break
                    }
                }
            }
        }
        Logger.info("m1ddc target displayId=\(displayId)")
        let args = ["display", displayId, "set", "input", String(config.winInputCode)]
        let (code1, out1) = runProcess(m1ddc, args: args)
        if code1 == 0 { return true }
        Logger.info("m1ddc attempt 1 failed (\(code1)): \(out1)")
        usleep(200_000)
        let (code2, out2) = runProcess(m1ddc, args: args)
        if code2 != 0 {
            Logger.info("m1ddc attempt 2 failed (\(code2)): \(out2)")
        }
        return code2 == 0
    }

    private func runProcess(_ launchPath: String, args: [String]) -> (Int32, String) {
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: launchPath)
        proc.arguments = args
        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = pipe
        do {
            try proc.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            proc.waitUntilExit()
            let out = String(data: data, encoding: .utf8) ?? ""
            return (proc.terminationStatus, out)
        } catch {
            return (-1, error.localizedDescription)
        }
    }

    private func notify(title: String, body: String) {
        let escapedTitle = title.replacingOccurrences(of: "\"", with: "\\\"")
        let escapedBody = body.replacingOccurrences(of: "\"", with: "\\\"")
        _ = runProcess("/usr/bin/osascript", args: [
            "-e", "display notification \"\(escapedBody)\" with title \"\(escapedTitle)\""
        ])
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.setActivationPolicy(.accessory)
app.delegate = delegate
app.run()
