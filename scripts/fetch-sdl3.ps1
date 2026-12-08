#Requires -Version 5.1
# Downloads the official SDL3 MinGW development package into vendor/, which
# build.rs links against and install-windows.ps1 ships SDL3.dll from.
$ErrorActionPreference = 'Stop'
$version = '3.4.22'
$sha256 = '18AE5D4D6FD5EE3D2F1B1333D317F849A3E0AC4DC1C607E2D8ADC20A652AD24F'
$vendor = Join-Path (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)) 'vendor'
$zip = Join-Path $vendor "SDL3-devel-$version-mingw.zip"
if (Test-Path (Join-Path $vendor "sdl3\SDL3-$version")) { "SDL3 $version already in $vendor"; return }
$null = New-Item -ItemType Directory -Force $vendor
Invoke-WebRequest -UseBasicParsing "https://github.com/libsdl-org/SDL/releases/download/release-$version/SDL3-devel-$version-mingw.zip" -OutFile $zip
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $sha256) { Remove-Item $zip; throw 'SDL3 download does not match its checksum' }
Expand-Archive $zip -DestinationPath (Join-Path $vendor 'sdl3') -Force
"SDL3 $version in $vendor"
