#Requires -Version 5.1
# Makes the Windows download, dist\padkit-VERSION-windows.zip.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $repo
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.*)"').Groups[1].Value
scripts/fetch-sdl3.ps1
cargo build --release --locked -p padkit
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
$name = "padkit-$version-windows"
Remove-Item -Recurse -Force "dist\$name", "dist\$name.zip" -ErrorAction SilentlyContinue
$null = New-Item -ItemType Directory -Force "dist\$name"
Copy-Item target\release\padkit.exe, target\release\padkit-app.exe, vendor\sdl3\SDL3-*\x86_64-w64-mingw32\bin\SDL3.dll,
    packaging\icons\padkit.ico, scripts\install-windows.ps1, LICENSE, PRIVACY.md, crates\padkit\assets\Inter-LICENSE.txt "dist\$name"
# Double-click to install: Windows opens .ps1 files in an editor.
Set-Content "dist\$name\install.cmd" '@powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-windows.ps1" %* & pause' -Encoding ascii
& "dist\$name\padkit.exe" --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'the packaged padkit.exe does not start' }
Compress-Archive "dist\$name" "dist\$name.zip"
Remove-Item -Recurse -Force "dist\$name"
"dist\$name.zip"
