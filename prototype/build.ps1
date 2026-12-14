param(
    [string]$PublishDir
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$buildDir = Join-Path $root "build"
$distDir  = Join-Path $root "dist"

New-Item -ItemType Directory -Force -Path $buildDir, $distDir | Out-Null

# 1. Generate clean dual-monitor app.ico (PNG-in-ICO)
Write-Host "[1/4] Generating app.ico..."
Add-Type -AssemblyName System.Drawing
function New-DualMonitorIcon([string]$icoPath) {
    $sizes = @(48, 32)
    $pngBlobs = @()
    foreach ($sz in $sizes) {
        $bmp = New-Object System.Drawing.Bitmap($sz, $sz)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $g.Clear([System.Drawing.Color]::Transparent)

        $scale = $sz / 48.0
        $bgBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(24, 34, 52))
        $g.FillEllipse($bgBrush, [float](2 * $scale), [float](2 * $scale), [float](44 * $scale), [float](44 * $scale))

        $leftBrush  = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(59, 130, 246))
        $rightBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(34, 197, 94))
        $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::White, [float](1.8 * $scale))

        # Left monitor (TCL)
        $g.FillRectangle($leftBrush, [float](7 * $scale), [float](14 * $scale), [float](15 * $scale), [float](16 * $scale))
        $g.DrawRectangle($pen, [float](7 * $scale), [float](14 * $scale), [float](15 * $scale), [float](16 * $scale))
        $g.DrawLine($pen, [float](14.5 * $scale), [float](30 * $scale), [float](14.5 * $scale), [float](35 * $scale))
        $g.DrawLine($pen, [float](11 * $scale), [float](35 * $scale), [float](18 * $scale), [float](35 * $scale))

        # Right monitor (XG27UCG)
        $g.FillRectangle($rightBrush, [float](26 * $scale), [float](14 * $scale), [float](15 * $scale), [float](16 * $scale))
        $g.DrawRectangle($pen, [float](26 * $scale), [float](14 * $scale), [float](15 * $scale), [float](16 * $scale))
        $g.DrawLine($pen, [float](33.5 * $scale), [float](30 * $scale), [float](33.5 * $scale), [float](35 * $scale))
        $g.DrawLine($pen, [float](30 * $scale), [float](35 * $scale), [float](37 * $scale), [float](35 * $scale))

        $ms = New-Object System.IO.MemoryStream
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        $pngBlobs += ,@($sz, $ms.ToArray())

        $bgBrush.Dispose(); $leftBrush.Dispose(); $rightBrush.Dispose(); $pen.Dispose(); $g.Dispose(); $bmp.Dispose(); $ms.Dispose()
    }

    $fs = [System.IO.File]::Create($icoPath)
    $bw = New-Object System.IO.BinaryWriter($fs)
    $bw.Write([uint16]0) # Reserved
    $bw.Write([uint16]1) # Icon type
    $bw.Write([uint16]$pngBlobs.Count)

    $offset = 6 + 16 * $pngBlobs.Count
    foreach ($item in $pngBlobs) {
        $sz = [byte]$item[0]
        $bytes = [byte[]]$item[1]
        $bw.Write($sz)
        $bw.Write($sz)
        $bw.Write([byte]0)
        $bw.Write([byte]0)
        $bw.Write([uint16]1)
        $bw.Write([uint16]32)
        $bw.Write([uint32]$bytes.Length)
        $bw.Write([uint32]$offset)
        $offset += $bytes.Length
    }
    foreach ($item in $pngBlobs) {
        $bw.Write([byte[]]$item[1])
    }
    $bw.Close()
    $fs.Close()
}
$icoPath = Join-Path $buildDir "app.ico"
New-DualMonitorIcon $icoPath

# 2. Build Windows Tray App (MonitorSwitch.exe)
Write-Host "[2/4] Compiling Windows tray app (MonitorSwitch.exe)..."
$winExe = Join-Path $buildDir "MonitorSwitch.exe"
& $csc /nologo /target:winexe /optimize+ `
    /win32icon:$icoPath `
    /r:System.dll `
    /r:System.Drawing.dll `
    /r:System.Windows.Forms.dll `
    /r:System.Web.Extensions.dll `
    /out:$winExe `
    (Join-Path $root "win\MonitorSwitch.cs")

# 3. Build Windows Single-File GUI Installer (MonitorSwitch-Windows-Setup.exe)
Write-Host "[3/4] Packaging Windows GUI Installer (MonitorSwitch-Windows-Setup.exe)..."
$winSetup = Join-Path $distDir "MonitorSwitch-Windows-Setup.exe"
$winCfg = Join-Path $root "win\config.json"
if (-not (Test-Path $winCfg)) {
    $winCfg = Join-Path $root "win\config.example.json"
}
& $csc /nologo /target:winexe /optimize+ `
    /win32icon:$icoPath `
    /r:System.dll `
    /r:System.Drawing.dll `
    /r:System.Windows.Forms.dll `
    /r:Microsoft.CSharp.dll `
    /resource:"$winExe,MonitorSwitch.exe" `
    /resource:"$winCfg,config.json" `
    /out:$winSetup `
    (Join-Path $root "win\Installer.cs")

# 4. Build macOS Installer ZIP with UTF-8 filenames and Unix 0755 permissions on .command files
Write-Host "[4/4] Packaging macOS Setup ZIP (MonitorSwitch-macOS-Setup.zip)..."
$macDir = Join-Path $root "mac"
Get-ChildItem $macDir -File | Where-Object { $_.Extension -in @('.command', '.swift', '.sh', '.json', '.md') } | ForEach-Object {
    $text = [System.IO.File]::ReadAllText($_.FullName) -replace "`r`n", "`n"
    [System.IO.File]::WriteAllText($_.FullName, $text, (New-Object System.Text.UTF8Encoding($false)))
}

$zipCode = @"
using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Text;

public static class UnixZipBuilder {
    private static uint Crc32(byte[] data) {
        uint crc = 0xFFFFFFFF;
        foreach (byte b in data) {
            crc ^= b;
            for (int i = 0; i < 8; i++)
                crc = ((crc & 1) != 0) ? (crc >> 1) ^ 0xEDB88320u : (crc >> 1);
        }
        return ~crc;
    }

    public static void Build(string zipPath, string rootFolderName, string[] filePaths) {
        var entries = new List<Tuple<byte[], uint, uint, uint, uint, uint>>();
        using (var fs = File.Create(zipPath))
        using (var bw = new BinaryWriter(fs)) {
            foreach (var filePath in filePaths) {
                string name = Path.GetFileName(filePath);
                string entryName = rootFolderName + "/" + name;
                byte[] nameBytes = Encoding.UTF8.GetBytes(entryName);
                byte[] raw = File.ReadAllBytes(filePath);
                uint crc = Crc32(raw);

                byte[] comp;
                using (var ms = new MemoryStream()) {
                    using (var ds = new DeflateStream(ms, CompressionLevel.Optimal, true)) {
                        ds.Write(raw, 0, raw.Length);
                    }
                    comp = ms.ToArray();
                }

                uint localOffset = (uint)fs.Position;
                // Local File Header
                bw.Write(0x04034B50u);
                bw.Write((ushort)20);       // version needed
                bw.Write((ushort)0x0800);   // UTF-8 filename flag
                bw.Write((ushort)8);        // deflate
                bw.Write((ushort)0);        // mod time
                bw.Write((ushort)0x5821);   // mod date
                bw.Write(crc);
                bw.Write((uint)comp.Length);
                bw.Write((uint)raw.Length);
                bw.Write((ushort)nameBytes.Length);
                bw.Write((ushort)0);
                bw.Write(nameBytes);
                bw.Write(comp);

                bool isExec = name.EndsWith(".command", StringComparison.OrdinalIgnoreCase) ||
                              name.EndsWith(".sh", StringComparison.OrdinalIgnoreCase);
                uint unixMode = isExec ? 0x81EDu : 0x81A4u; // 0100755 : 0100644
                uint extAttr = unixMode << 16;

                entries.Add(Tuple.Create(nameBytes, crc, (uint)comp.Length, (uint)raw.Length, localOffset, extAttr));
            }

            uint cdOffset = (uint)fs.Position;
            foreach (var e in entries) {
                // Central Directory Header
                bw.Write(0x02014B50u);
                bw.Write((ushort)((3 << 8) | 20)); // Version made by: Unix (3) + 2.0
                bw.Write((ushort)20);              // Version needed
                bw.Write((ushort)0x0800);          // UTF-8 filename flag
                bw.Write((ushort)8);               // deflate
                bw.Write((ushort)0);
                bw.Write((ushort)0x5821);
                bw.Write(e.Item2);                 // crc
                bw.Write(e.Item3);                 // comp size
                bw.Write(e.Item4);                 // uncomp size
                bw.Write((ushort)e.Item1.Length);
                bw.Write((ushort)0);
                bw.Write((ushort)0);
                bw.Write((ushort)0);
                bw.Write((ushort)0);
                bw.Write(e.Item6);                 // Unix external file attributes
                bw.Write(e.Item5);                 // local header offset
                bw.Write(e.Item1);
            }
            uint cdSize = (uint)fs.Position - cdOffset;

            // End of Central Directory
            bw.Write(0x06054B50u);
            bw.Write((ushort)0);
            bw.Write((ushort)0);
            bw.Write((ushort)entries.Count);
            bw.Write((ushort)entries.Count);
            bw.Write(cdSize);
            bw.Write(cdOffset);
            bw.Write((ushort)0);
        }
    }
}
"@
Add-Type -TypeDefinition $zipCode
$macZip = Join-Path $distDir "MonitorSwitch-macOS-Setup.zip"
$macFiles = (Get-ChildItem $macDir -File | Select-Object -ExpandProperty FullName)
[UnixZipBuilder]::Build($macZip, "MonitorSwitch-macOS", $macFiles)

Write-Host ""
Write-Host "Build completed:" -ForegroundColor Green
Get-ChildItem $distDir | Select-Object Name, Length | Format-Table -AutoSize

if (-not [string]::IsNullOrWhiteSpace($PublishDir)) {
    Write-Host "Publishing installers to $PublishDir ..."
    New-Item -ItemType Directory -Force -Path $PublishDir | Out-Null
    Copy-Item $winSetup -Destination $PublishDir -Force
    Copy-Item $macZip   -Destination $PublishDir -Force
    Write-Host "Published to ${PublishDir}:" -ForegroundColor Green
    Get-ChildItem $PublishDir | Select-Object Name, Length | Format-Table -AutoSize
}
