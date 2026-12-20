#Requires -Version 5.1
<#
Installs padkit on Windows for this user, or takes it back out. Safe to rerun.

  install-windows.ps1              build (or use the release next to this), install, start
  install-windows.ps1 -NoBuild     install the target\release already built
  install-windows.ps1 -InPlace     start the release where it is, no copy: for
                                   package managers, and what 'padkit start' runs
  install-windows.ps1 -Uninstall   stop padkit and remove it; your layout stays

What it changes:
  %LOCALAPPDATA%\padkit\bin        the programs, SDL3.dll and the icon
  ~\.config\padkit\layout.json     only if missing
  Start menu "padkit"              opens the app
  Task Scheduler "padkit"          starts the agent at logon, unelevated, no window
  Windows Firewall                 blocks both programs, in and out
  HidHide, if you have it          lets padkit see controllers it hides

The firewall and HidHide steps need administrator rights: one prompt, and
only when something there still needs changing.
#>
param([switch]$Uninstall, [switch]$NoBuild, [switch]$InPlace)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$release = Test-Path (Join-Path $here 'padkit.exe')
$bin = Join-Path $env:LOCALAPPDATA 'padkit\bin'
if ($InPlace) {
    if (-not $release) { throw '-InPlace needs padkit.exe next to this script' }
    $bin = $here
}
$exe = Join-Path $bin 'padkit.exe'
$appExe = Join-Path $bin 'padkit-app.exe'
$logFile = Join-Path $env:LOCALAPPDATA 'padkit\padkit.log'
$layout = Join-Path $env:USERPROFILE '.config\padkit\layout.json'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'padkit.lnk'
$task = 'padkit'
$rule = 'padkit: no network'
$hidhide = 'C:\Program Files\Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe'

# Runs a program; its stderr is shown as text, not turned into a PowerShell error.
function Invoke-Native {
    $ErrorActionPreference = 'Continue'
    $cmd = $args[0]
    $rest = @($args | Select-Object -Skip 1)
    & $cmd @rest 2>&1 | ForEach-Object {
        if ($_ -is [System.Management.Automation.ErrorRecord]) { "$($_.TargetObject)" } else { "$_" }
    }
}

function Stop-Padkit {
    if (Test-Path $exe) { Invoke-Native $exe quit | Out-Null }
    for ($i = 0; $i -lt 20 -and (Get-Process padkit -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
    Get-Process padkit, padkit-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -in $exe, $appExe } | Stop-Process -Force
}

# Runs the lines as administrator: here if this already is one, else as one
# elevated script behind a single prompt.
function Invoke-Elevated([string[]]$lines) {
    if (-not $lines) { return }
    $me = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    if ($me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        foreach ($l in $lines) { Invoke-Expression $l | Out-Null }
        return
    }
    $script = Join-Path $env:TEMP "padkit-admin-$PID.ps1"
    Set-Content -Path $script -Value (@('$ErrorActionPreference = "Continue"') + $lines) -Encoding utf8
    try {
        $p = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$script`"" -Verb RunAs -Wait -PassThru -WindowStyle Hidden
        if ($p.ExitCode -ne 0) { Write-Warning "the administrator step exited with $($p.ExitCode)" }
    } finally { Remove-Item $script -ErrorAction SilentlyContinue }
}

function Test-HidHideRegistered([string]$path) {
    $apps = Invoke-Native $hidhide --app-list
    [bool]($apps | Where-Object { $_ -match [regex]::Escape($path) })
}

function Test-Firewall {
    $n = 0
    foreach ($r in @(Get-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue)) {
        $program = ($r | Get-NetFirewallApplicationFilter).Program
        if ($program -in $exe, $appExe -and $r.Enabled -eq 'True' -and $r.Action -eq 'Block') { $n++ }
    }
    $n -eq 4
}

if ($Uninstall) {
    Stop-Padkit
    Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    Remove-Item $shortcut -ErrorAction SilentlyContinue
    $admin = @()
    if (Get-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue) { $admin += "Remove-NetFirewallRule -DisplayName '$rule'" }
    if (Test-Path $hidhide) { foreach ($e in $exe, $appExe) { if (Test-HidHideRegistered $e) { $admin += "& '$hidhide' --app-unreg '$e'" } } }
    Invoke-Elevated $admin
    # In place, the files belong to whatever put them there.
    if (-not $InPlace) { Remove-Item -Recurse -Force $bin -ErrorAction SilentlyContinue }
    "padkit is removed. Your layout is still at $layout."
    return
}

if ($release) {
    $files = 'padkit.exe', 'padkit-app.exe', 'SDL3.dll', 'padkit.ico' | ForEach-Object { Join-Path $here $_ }
} else {
    $repo = Split-Path -Parent $here
    if (-not $NoBuild) {
        $found = Get-Command cargo -ErrorAction SilentlyContinue
        $cargo = if ($found) { $found.Source } else { Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
        if (-not (Test-Path $cargo)) { throw 'cargo not found: install Rust (winget install Rustlang.Rustup), or download a release of padkit.' }
        & (Join-Path $here 'fetch-sdl3.ps1')
        Push-Location $repo
        try {
            Invoke-Native $cargo build --release --locked -p padkit
            if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
        } finally { Pop-Location }
    }
    $files = 'target\release\padkit.exe', 'target\release\padkit-app.exe', 'vendor\sdl3\SDL3-3.4.22\x86_64-w64-mingw32\bin\SDL3.dll', 'packaging\icons\padkit.ico' | ForEach-Object { Join-Path $repo $_ }
}
foreach ($f in $files) { if (-not (Test-Path $f)) { throw "missing $f" } }

# The running agent holds its program open.
Stop-Padkit
$null = New-Item -ItemType Directory -Force $bin, (Split-Path -Parent $logFile)
if (-not $InPlace) { Copy-Item $files $bin -Force }
# A downloaded release carries a mark that makes Windows ask about every start.
Get-ChildItem $bin | Unblock-File

if (-not (Test-Path $layout)) { Invoke-Native $exe new-layout }
# Administrator steps, only those still needed.
$admin = @()
if (-not (Test-Firewall)) {
    $admin += "Remove-NetFirewallRule -DisplayName '$rule' -ErrorAction SilentlyContinue"
    foreach ($e in $exe, $appExe) {
        foreach ($d in 'Outbound', 'Inbound') {
            $admin += "New-NetFirewallRule -DisplayName '$rule' -Direction $d -Program '$e' -Action Block -Profile Any -Description 'padkit never uses the network; this makes sure.'"
        }
    }
}
if (Test-Path $hidhide) { foreach ($e in $exe, $appExe) { if (-not (Test-HidHideRegistered $e)) { $admin += "& '$hidhide' --app-reg '$e'" } } }
Invoke-Elevated $admin

Invoke-Native $exe check
if ($LASTEXITCODE -ne 0) { throw 'fix the layout, then run this again' }

$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$link.TargetPath = $appExe
$link.IconLocation = Join-Path $bin 'padkit.ico'
$link.Description = 'See and change what your controller does'
$link.Save()

# Logon task: unelevated, no console window.
# Not $env:USERDOMAIN, which is WORKGROUP over SSH and on some home PCs.
$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$action = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless `"$exe`" agent --log `"$logFile`""
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
$null = Register-ScheduledTask -TaskName $task -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force
Start-ScheduledTask -TaskName $task
for ($i = 0; $i -lt 30; $i++) { Start-Sleep -Milliseconds 200; Invoke-Native $exe ping | Out-Null; if ($LASTEXITCODE -eq 0) { break } }
''
Invoke-Native $exe status
