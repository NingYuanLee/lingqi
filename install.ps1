$ErrorActionPreference = 'Stop'

$cargo = Get-Command cargo.exe -CommandType Application -ErrorAction SilentlyContinue |
    Select-Object -First 1 -ExpandProperty Source
if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
$buildDir = Join-Path $env:LOCALAPPDATA 'Lingqi\Build'
$appDir = Join-Path $env:LOCALAPPDATA 'Programs\Lingqi'

$buildMessages = & $cargo build --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml') --release --locked --target-dir $buildDir --message-format=json-render-diagnostics
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }
# Use the exact ICO embedded in this build and used by the taskbar. Cargo emits
# build-script-executed for fresh builds too; do not pick an arbitrary old cache.
$iconOutputs = @($buildMessages | ForEach-Object {
    $message = $_ | ConvertFrom-Json -ErrorAction SilentlyContinue
    if ($message.reason -eq 'build-script-executed' -and $message.out_dir) {
        $candidate = Join-Path $message.out_dir 'lingqi.ico'
        if (Test-Path -LiteralPath $candidate) { $candidate }
    }
})
if ($iconOutputs.Count -ne 1) { throw 'Cannot identify the application icon for this build.' }

New-Item -ItemType Directory -Path $appDir -Force | Out-Null
$program = Join-Path $appDir 'lingqi.exe'
$builtProgram = Join-Path $buildDir 'release\lingqi.exe'
if (-not (Test-Path -LiteralPath $program) -or (Get-FileHash -LiteralPath $program).Hash -ne (Get-FileHash -LiteralPath $builtProgram).Hash) {
    Copy-Item -LiteralPath $builtProgram -Destination $program -Force
}
$iconDir = Join-Path $appDir 'Icons'
New-Item -ItemType Directory -Path $iconDir -Force | Out-Null
$iconHash = (Get-FileHash -LiteralPath $iconOutputs[0] -Algorithm SHA256).Hash.ToLowerInvariant()
$iconPath = Join-Path $iconDir ("lingqi-$iconHash.ico")
if (-not (Test-Path -LiteralPath $iconPath) -or (Get-FileHash -LiteralPath $iconPath).Hash.ToLowerInvariant() -ne $iconHash) {
    Copy-Item -LiteralPath $iconOutputs[0] -Destination $iconPath -Force
}
# Invalidate only this executable's stale Shell entry, including an unchanged
# binary whose previous icon was cached before the resource was embedded.
[IO.File]::SetLastWriteTimeUtc($program, [DateTime]::UtcNow)

# Keep the installed executable under the user's normal integrity level.
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut((Join-Path $PSScriptRoot '灵栖.lnk'))
$shortcut.TargetPath = $program
$shortcut.Arguments = ''
$shortcut.WorkingDirectory = $appDir
$shortcut.IconLocation = "$iconPath,0"
$shortcut.Save()
# Notify Explorer about this icon resource update without clearing unrelated
# icon caches or restarting the shell.
if (-not ('LingqiShellIcons' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class LingqiShellIcons {
    [DllImport("shell32.dll", CharSet=CharSet.Unicode)]
    public static extern void SHChangeNotify(uint change, uint flags, string path, IntPtr unused);
}
'@
}
[LingqiShellIcons]::SHChangeNotify(0x2000, 5, $program, [IntPtr]::Zero)
[LingqiShellIcons]::SHChangeNotify(0x2000, 5, $iconPath, [IntPtr]::Zero)
[LingqiShellIcons]::SHChangeNotify(0x2000, 5, (Join-Path $PSScriptRoot '灵栖.lnk'), [IntPtr]::Zero)
[LingqiShellIcons]::SHChangeNotify(0x1000, 5, $PSScriptRoot, [IntPtr]::Zero)
Write-Output $program
