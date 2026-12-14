# MonitorSwitch v0.1 Prototype (Archived)

Lightweight v0.1 prototype for bidirectional switching of a shared monitor (DDC/CI input switching + Windows single/dual display topology sync over LAN).

> Note: This folder archives the original C# + Swift prototype. See the repository root for MonitorSwitch v2 (Tauri v2).

## Directory Structure

- `win/` — Windows tray app (`MonitorSwitch.cs`), GUI installer (`Installer.cs`), and `config.example.json`
- `mac/` — macOS menu bar app (`MonitorSwitch.swift`), install/uninstall scripts (`.command`), and `config.example.json`
- `build.ps1` — PowerShell build script (copies `config.json` if present, otherwise falls back to `config.example.json`; optional `-PublishDir <path>`)

## Configuration

Copy `win/config.example.json` to `win/config.json` and `mac/config.example.json` to `mac/config.json`, then fill in your own shared token, Windows LAN hostname/IP, and monitor identifiers.

## Build Command

```powershell
pwsh -ExecutionPolicy Bypass -File .\build.ps1
```
