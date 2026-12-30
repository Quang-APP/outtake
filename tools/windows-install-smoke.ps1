# Native Windows release gate. Only run on a disposable hosted Windows runner:
# NSIS necessarily writes the test account's per-user shortcuts and registry.
param([Parameter(Mandatory=$true)][string]$Setup,
      [Parameter(Mandatory=$true)][string]$Qa)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Run on a disposable GitHub Actions Windows runner.' }
$Setup = (Resolve-Path $Setup).Path
$versionMatch = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"\r?$')
if (-not $versionMatch.Success) { throw 'Workspace version not found' }
$expectedVersion = $versionMatch.Groups[1].Value
New-Item -ItemType Directory -Force $Qa | Out-Null
$Qa = (Resolve-Path $Qa).Path
$install = Join-Path $Qa 'installed'
$env:APPDATA = Join-Path $Qa 'profile/Roaming'
$env:LOCALAPPDATA = Join-Path $Qa 'profile/Local'
Remove-Item Env:OUTTAKE_DATA -ErrorAction SilentlyContinue
$state = Join-Path $env:APPDATA 'Outtake/settings.json'
$cwd1 = Join-Path $Qa 'cwd1'
$cwd2 = Join-Path $Qa 'cwd2'
$fixture = Join-Path $Qa 'project'
$unKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Outtake'
$association = 'HKCU:\Software\Classes\.outtake'
$startMenu = [Environment]::GetFolderPath('Programs')
$log = Join-Path $Qa 'native-install.log'
$exe = Join-Path $install 'outtake.exe'
$mcp = Join-Path $install 'outtake-mcp.exe'
$uninstall = Join-Path $install 'uninstall.exe'
$process = $null
$utf8 = [System.Text.UTF8Encoding]::new($false)
if (Test-Path $unKey) { throw 'Expected a fresh disposable runner, not an existing Outtake installation.' }
if (Test-Path $association) { throw 'Expected a fresh .outtake association on the disposable runner.' }
New-Item -ItemType Directory -Force -Path @((Split-Path $state),$cwd1,$cwd2,$fixture) | Out-Null
[IO.File]::WriteAllText($state, '{"lang":"Vi","calm":true,"volume":0.45,"coarse":1,"future_field":{"marker":"keep"}}', $utf8)
$sentinel = Join-Path (Split-Path $state) 'keep.txt'
[IO.File]::WriteAllText($sentinel, 'keep app data', $utf8)

function Log([string]$Message) {
    Write-Host $Message
    Add-Content -LiteralPath $log -Value $Message -Encoding utf8
}
function Install-App([string]$Cwd) {
    # /D is last, with a fully qualified path; no elevation, and no global data override.
    $p = Start-Process -FilePath $Setup -ArgumentList "/S /D=$install" -WorkingDirectory $Cwd -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "NSIS install exit $($p.ExitCode)" }
    foreach ($name in @('outtake.exe','outtake-mcp.exe','outtake-mcp-media.exe','uninstall.exe','MCP.md','LICENSES.txt','runtime-imports.tsv','runtime-licenses.txt','hear/outtake-hear.exe','avcodec-62.dll','avfilter-11.dll','avformat-62.dll','avutil-60.dll','swresample-6.dll','swscale-9.dll')) {
        if (-not (Test-Path -LiteralPath (Join-Path $install $name) -PathType Leaf)) { throw "Missing installed payload: $name" }
    }
    $entry = Get-ItemProperty $unKey
    if ($entry.DisplayVersion -ne $expectedVersion -or $entry.DisplayIcon -ne $exe) { throw 'Wrong uninstall registration/version' }
    $shell = New-Object -ComObject WScript.Shell
    foreach ($name in @('Outtake.lnk','Outtake Recorder.lnk')) {
        $linkPath = Join-Path $startMenu $name
        if (-not (Test-Path $linkPath)) { throw "Missing Start Menu shortcut $name" }
        $link = $shell.CreateShortcut($linkPath)
        if ($link.TargetPath -ne $exe) { throw "Incorrect shortcut target $name" }
        if ($name -eq 'Outtake Recorder.lnk' -and $link.Arguments -ne '--record') { throw 'Wrong recorder shortcut arguments' }
    }
    # The installer must contain the exact native MSVC binaries and pinned DLLs
    # that were tested before packaging, without substitutions or truncation.
    foreach ($manifest in @('native-rust-sha256.txt','native-media-sha256.txt')) {
        foreach ($line in Get-Content (Join-Path $install $manifest)) {
            if ($line -notmatch '^([a-fA-F0-9]{64})  ([A-Za-z0-9._+/-]+)$') { throw "Invalid payload hash record: $line" }
            $hash = $Matches[1]; $relative = $Matches[2]
            if ($relative -match '(^/|(^|/)\.\.(/|$))') { throw "Invalid payload path $relative" }
            if ((Get-FileHash (Join-Path $install $relative) -Algorithm SHA256).Hash -ne $hash) { throw "Installed payload bytes differ from tested build: $relative" }
        }
    }
    Log 'Installed native and media artifact SHA256 manifests match'
    Log "Installed payload present; broker $((Get-Item $mcp).Length) bytes, SHA256 $((Get-FileHash $mcp -Algorithm SHA256).Hash)"
    # Audit dependencies before launching anything. A missing DLL is a package
    # failure, not an empty version string.
    Check-Imports
    # Use explicit inherited pipes, as the actual MCP host does, not PowerShell's
    # native-command pipeline heuristics. Record the Windows process status.
    @'
import json,subprocess,sys
p=subprocess.run([sys.argv[1],"--version"],capture_output=True,encoding="utf-8",errors="strict",timeout=30)
print(json.dumps({"returncode":p.returncode,"status_hex":f"0x{p.returncode & 0xffffffff:08X}","stdout":p.stdout,"stderr":p.stderr},ensure_ascii=True),flush=True)
assert p.returncode==0 and p.stdout.strip()=="outtake-mcp "+sys.argv[2], "Installed broker version/startup failed"
'@ | python - "$mcp" "$expectedVersion" 2>&1 | Tee-Object -FilePath (Join-Path $Qa 'broker-version.log')
    if ($LASTEXITCODE -ne 0) { throw 'Installed broker version/startup failed; see broker-version.log' }
    $version = "outtake-mcp $expectedVersion"
    $actualIcon = [Drawing.Icon]::ExtractAssociatedIcon($exe)
    if ($null -eq $actualIcon) { throw 'Missing native application icon' }
    $expectedIcon = [Drawing.Icon]::new((Resolve-Path 'packaging/windows/outtake.ico').Path,$actualIcon.Size)
    $actualBitmap = $actualIcon.ToBitmap()
    $expectedBitmap = $expectedIcon.ToBitmap()
    try {
        $sum = 0.0
        for ($y=0; $y -lt $actualBitmap.Height; $y++) {
            for ($x=0; $x -lt $actualBitmap.Width; $x++) {
                $a = $actualBitmap.GetPixel($x,$y)
                $b = $expectedBitmap.GetPixel($x,$y)
                if ($a.A -gt 16 -or $b.A -gt 16) {
                    $sum += [math]::Abs([int]$a.R-[int]$b.R)+[math]::Abs([int]$a.G-[int]$b.G)+[math]::Abs([int]$a.B-[int]$b.B)
                }
            }
        }
        if ($sum/($actualBitmap.Width*$actualBitmap.Height*3) -gt 35) { throw 'Installed executable icon differs from Outtake brand' }
    } finally {
        $actualBitmap.Dispose(); $expectedBitmap.Dispose()
        $actualIcon.Dispose(); $expectedIcon.Dispose()
    }
    Log "Installed $version in $install (native icon verified)"
}
function Check-Imports {
    # Actual package closure on Windows, not a build-host PATH that hides missing DLLs.
    foreach ($row in Get-Content (Join-Path $install 'runtime-imports.tsv')) {
        $relative,$dll = $row -split "`t",2
        $parent = Split-Path (Join-Path $install $relative)
        if (-not (Test-Path -LiteralPath (Join-Path $install $relative) -PathType Leaf)) { throw "Missing manifest PE: $relative" }
        if (Test-Path -LiteralPath (Join-Path $parent $dll) -PathType Leaf) { continue }
        if ($dll -match '^(libgcc_s_|libstdc\+\+|libwinpthread|libatomic|libgomp|libssp|libquadmath|zlib1|vcruntime|msvcp)') { throw "Non-system runtime missing from bundle: $relative imports $dll" }
        if ($dll -match '^(api-ms-win-|ext-ms-win-)') { continue } # Windows API-set contracts are virtual.
        if ($relative -match '^hear/(lib)?ggml-vulkan\.dll$' -and $dll -eq 'vulkan-1.dll') { continue } # Optional GPU plugin; CPU helper must launch below.
        if (Test-Path -LiteralPath (Join-Path "$env:SystemRoot\System32" $dll) -PathType Leaf) { continue }
        throw "Unresolved packaged PE dependency: $relative imports $dll"
    }
    Log 'Windows PE dependency closure passed'
}
function Check-Helper {
    # Native transcription executable and its packaged DLLs must at least start.
    $helpLog = Join-Path $Qa 'hear-help.log'
    $help = Start-Process -FilePath (Join-Path $install 'hear/outtake-hear.exe') -ArgumentList '--help' -WorkingDirectory $cwd2 -RedirectStandardOutput $helpLog -RedirectStandardError (Join-Path $Qa 'hear-stderr.log') -PassThru
    if (-not $help.WaitForExit(30000)) {
        $help.Kill()
        $help.WaitForExit()
        throw 'Installed transcription helper --help timed out; see hear logs'
    }
    Log ('Transcription helper --help exit status: {0} (0x{0:X8})' -f $help.ExitCode)
    if ($help.ExitCode -ne 0) { throw "Installed transcription helper failed: $($help.ExitCode)" }
}
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class OuttakeWinSmoke {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@
function Run-Gui([string]$Cwd,[string]$Png) {
    $project = Join-Path $fixture 'motion.outtake'
    $script:process = Start-Process -FilePath $exe -ArgumentList ('"{0}"' -f $project) -WorkingDirectory $Cwd -PassThru
    $p = $script:process
    $deadline = [DateTime]::UtcNow.AddSeconds(90)
    do {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        if ($p.HasExited) { throw "Installed GUI exited on startup: $($p.ExitCode)" }
        $h = $p.MainWindowHandle
    } until (($h -ne [IntPtr]::Zero -and [OuttakeWinSmoke]::IsWindowVisible($h)) -or [DateTime]::UtcNow -gt $deadline)
    if ($h -eq [IntPtr]::Zero -or -not [OuttakeWinSmoke]::IsWindowVisible($h)) { throw 'No visible native Outtake window' }
    Start-Sleep -Seconds 3
    $p.Refresh()
    if ($p.HasExited) { throw 'GUI exited before the first usable frame' }
    $null = [OuttakeWinSmoke]::SetForegroundWindow($h)
    if ([OuttakeWinSmoke]::GetForegroundWindow() -ne $h) {
        $shell = New-Object -ComObject WScript.Shell
        $null = $shell.AppActivate($p.Id)
        Start-Sleep -Milliseconds 700
    }
    if ([OuttakeWinSmoke]::GetForegroundWindow() -ne $h) { throw 'Could not foreground installed GUI for screenshot' }
    $r = New-Object OuttakeWinSmoke+Rect
    if (-not [OuttakeWinSmoke]::GetWindowRect($h,[ref]$r)) { throw 'No native editor geometry' }
    $winRect = [Drawing.Rectangle]::FromLTRB($r.Left,$r.Top,$r.Right,$r.Bottom)
    $bounds = [Windows.Forms.Screen]::FromHandle($h).Bounds
    $rect = [Drawing.Rectangle]::Intersect($winRect,$bounds)
    if ($rect.Width -lt 640 -or $rect.Height -lt 400) { throw "Unusable native graphics window $rect" }
    $bmp = [Drawing.Bitmap]::new($rect.Width,$rect.Height)
    $g = [Drawing.Graphics]::FromImage($bmp)
    try {
        $g.CopyFromScreen($rect.Location,[Drawing.Point]::Empty,$rect.Size)
        $bmp.Save($Png,[Drawing.Imaging.ImageFormat]::Png)
        $colors = [Collections.Generic.HashSet[int]]::new()
        for ($y=40; $y -lt $bmp.Height; $y+=20) {
            for ($x=40; $x -lt $bmp.Width; $x+=20) { $null = $colors.Add($bmp.GetPixel($x,$y).ToArgb()) }
        }
        if ($colors.Count -lt 12) { throw 'Native screenshot appears blank or unrendered' }
    } finally { $g.Dispose(); $bmp.Dispose() }
    Log "Native GUI visible and rendered: $($rect.Width)x$($rect.Height), screenshot $Png"
    if (-not $p.CloseMainWindow()) { throw 'Could not request normal window close' }
    if (-not $p.WaitForExit(15000)) { throw 'GUI did not exit normally' }
    if ($p.ExitCode -ne 0) { throw "GUI exit status $($p.ExitCode)" }
    $script:process = $null
    $prefs = Get-Content -LiteralPath $state -Raw -Encoding utf8 | ConvertFrom-Json
    if ($prefs.lang -ne 'Vi' -or -not $prefs.calm -or [math]::Abs($prefs.volume-0.45) -gt 0.0001 -or $prefs.future_field.marker -ne 'keep') {
        throw 'Preferences lost after native GUI close'
    }
    Log 'Native close retained language, motion, volume, and unknown preferences'
}

try {
    $before = (Get-FileHash $state -Algorithm SHA256).Hash
    Log "Starting native Windows installer QA: $Setup"
    Install-App $cwd1
    if ((Get-FileHash $state -Algorithm SHA256).Hash -ne $before) { throw 'Installer modified stored settings' }
    Check-Helper
    # Real installed broker + isolated worker, full PNG/WAV/GIF/MP4/SRT exports, Unicode roundtrip.
    python crates/mcp/tests/stdio_smoke.py "$mcp" --media --film --keep "$fixture" 2>&1 | Tee-Object -FilePath (Join-Path $Qa 'mcp-native.log')
    if ($LASTEXITCODE -ne 0) { throw 'Installed native MCP/media smoke failed' }
    # Re-open the actual MP4 container through the installed native decoder.
    @'
import pathlib,sys
sys.path.insert(0,"crates/mcp/tests")
from stdio_smoke import Client
root=pathlib.Path(sys.argv[2]); c=Client(pathlib.Path(sys.argv[1]),root)
try:
    m=c.call("asset_probe", {"path":"motion.mp4"})["media"]
    assert m["kind"]=="Film" and m["w"]==320 and m["h"]==180,m
    c.finish()
finally:
    c.close()
print("Exported MP4 re-probe PASS")
'@ | python - "$mcp" "$fixture" 2>&1 | Tee-Object -FilePath (Join-Path $Qa 'mcp-film-probe.log')
    if ($LASTEXITCODE -ne 0) { throw 'Exported MP4 could not be re-probed' }
    python crates/mcp/tests/hardening.py "$mcp" 2>&1 | Tee-Object -FilePath (Join-Path $Qa 'mcp-hardening.log')
    if ($LASTEXITCODE -ne 0) { throw 'Strict failure/no-overwrite MCP smoke failed' }
    Start-Sleep -Milliseconds 300
    if (@(Get-Process -Name 'outtake-mcp*' -ErrorAction SilentlyContinue).Count -ne 0) { throw 'MCP broker or worker remained running after EOF' }
    Log 'MCP broker and media worker exited after client EOF'

    Run-Gui $cwd1 (Join-Path $Qa 'editor-first.png')
    $after = (Get-FileHash $state -Algorithm SHA256).Hash
    $projectHash = (Get-FileHash (Join-Path $fixture 'motion.outtake') -Algorithm SHA256).Hash
    $outside = Join-Path $install 'unrelated-user-file.txt'
    [IO.File]::WriteAllText($outside,'not installer-owned',$utf8)
    # Simulate a user changing the association, which upgrades/uninstall may not overwrite.
    Set-Item -Path $association -Value 'Outtake.CI.Unrelated'
    Install-App $cwd2
    if ((Get-Item $association).GetValue('') -ne 'Outtake.CI.Unrelated') { throw 'Upgrade replaced an unrelated file association' }
    if ((Get-FileHash $state -Algorithm SHA256).Hash -ne $after) { throw 'Reinstall modified stored settings' }
    Run-Gui $cwd2 (Join-Path $Qa 'editor-reopened.png')
    $after = (Get-FileHash $state -Algorithm SHA256).Hash
    $p = Start-Process -FilePath $uninstall -ArgumentList '/S' -WorkingDirectory $cwd2 -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "Uninstall exit $($p.ExitCode)" }
    if (Test-Path $exe) { throw 'Uninstall retained the installed executable' }
    if (Test-Path $unKey) { throw 'Uninstall retained its registry entry' }
    if ((Get-Item $association).GetValue('') -ne 'Outtake.CI.Unrelated') { throw 'Uninstall removed an unrelated file association' }
    if ((Get-FileHash $state -Algorithm SHA256).Hash -ne $after -or (Get-FileHash (Join-Path $fixture 'motion.outtake') -Algorithm SHA256).Hash -ne $projectHash -or -not (Test-Path $sentinel) -or -not (Test-Path $outside)) { throw 'Uninstall lost user data' }
    foreach ($name in @('Outtake.lnk','Outtake Recorder.lnk')) { if (Test-Path (Join-Path $startMenu $name)) { throw "Shortcut retained: $name" } }
    Log 'PASS: actual Windows installation, runtime closure, native media, GUI screenshots, reinstall, restart, uninstall and user-data preservation'
} finally {
    if ($null -ne $script:process -and -not $script:process.HasExited) {
        $script:process.Kill()
        $script:process.WaitForExit()
    }
    if (Test-Path $association) {
        if ((Get-Item $association).GetValue('') -eq 'Outtake.CI.Unrelated') { Remove-Item $association -ErrorAction SilentlyContinue }
    }
}
