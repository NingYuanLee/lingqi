$ErrorActionPreference = 'Stop'
$cargo = Get-Command cargo.exe -CommandType Application -ErrorAction SilentlyContinue |
    Select-Object -First 1 -ExpandProperty Source
if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
$buildDir = Join-Path $env:LOCALAPPDATA 'Lingqi\Build'
& $cargo build --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml') --release --locked --target-dir $buildDir
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }

$versionLine = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Cargo.toml') |
    Where-Object { $_ -match '^version\s*=\s*"([^"]+)"' } | Select-Object -First 1
if ($versionLine -notmatch '^version\s*=\s*"([^"]+)"') { throw 'Missing package version.' }
$version = $Matches[1]
$distribution = Join-Path $PSScriptRoot 'dist'
$packageDir = Join-Path $distribution "lingqi-$version-windows-x64"
New-Item -ItemType Directory -Path $packageDir -Force | Out-Null
$program = Join-Path $packageDir 'lingqi.exe'
Copy-Item -LiteralPath (Join-Path $buildDir 'release\lingqi.exe') -Destination $program -Force
$metadata = [Diagnostics.FileVersionInfo]::GetVersionInfo($program)
if ($metadata.ProductName -ne '灵栖') { throw 'Missing embedded application identity.' }
& (Join-Path $PSScriptRoot 'build\verify_app_icon.ps1') -Program $program

@'
灵栖 Windows x64 便携版

解压整个文件夹后，双击 lingqi.exe 运行。无需 Rust 或外部图片文件。
程序文件自身内嵌灵栖完整头像，与任务栏、设置窗口和托盘一致。
右键灵动岛可打开设置；托盘菜单可完全退出。
设置保存在当前用户的 %LOCALAPPDATA%\Lingqi 中，不携带制作者的配置。
屏幕助手功能需要另行安装并登录 Codex CLI。
'@ | Set-Content -LiteralPath (Join-Path $packageDir '使用说明.txt') -Encoding utf8
$archive = Join-Path $distribution "lingqi-$version-windows-x64.zip"
Compress-Archive -LiteralPath $program,(Join-Path $packageDir '使用说明.txt') -DestinationPath $archive -Force
Get-Item -LiteralPath $program,$archive | Select-Object FullName,Length
