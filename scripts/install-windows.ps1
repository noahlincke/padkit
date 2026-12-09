#Requires -Version 5.1
<#
Installs padkit on Windows, or takes it back out. Safe to rerun.

  install-windows.ps1              build, install, take over from PadForge, start
  install-windows.ps1 -Uninstall   stop padkit and give the controller back to PadForge

What it changes:
  %LOCALAPPDATA%\padkit\bin        padkit.exe and SDL3.dll
  ~\.config\padkit\layout.json     only if missing: copied from the PadForge-era
                                   padforge.json, or the test layout
  Task Scheduler "padkit"          starts the agent at logon, unelevated, no window
  HidHide                          lets padkit.exe see the Steam Controller
  PadForge                         stopped, its logon task disabled (both undone by -Uninstall)
  padring                          the earlier ring helper, stopped and removed

The HidHide and PadForge steps need administrator rights: one UAC prompt,
and only when something there still needs changing.
#>
param([switch]$Uninstall, [switch]$NoBuild)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$bin = Join-Path $env:LOCALAPPDATA 'padkit\bin'
$exe = Join-Path $bin 'padkit.exe'
$logFile = Join-Path $env:LOCALAPPDATA 'padkit\padkit.log'
$layout = Join-Path $env:USERPROFILE '.config\padkit\layout.json'
$task = 'padkit'
$hidhide = 'C:\Program Files\Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe'
$padforgeExe = Join-Path $env:LOCALAPPDATA 'Programs\PadForge\PadForge.exe'

# Runs a program; its stderr is shown as text, not turned into a PowerShell error.
function Invoke-Native {
    $ErrorActionPreference = 'Continue'
    $cmd = $args[0]
    $rest = @($args | Select-Object -Skip 1)
    & $cmd @rest 2>&1 | ForEach-Object {
        if ($_ -is [System.Management.Automation.ErrorRecord]) { "$($_.TargetObject)" } else { "$_" }
    }
}

function Stop-Agent {
    if (Test-Path $exe) { Invoke-Native $exe quit | Out-Null }
    for ($i = 0; $i -lt 20 -and (Get-Process padkit -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
    Get-Process padkit -ErrorAction SilentlyContinue | Stop-Process -Force
}

# Runs the lines as one elevated script (one UAC prompt), if there are any.
function Invoke-Elevated([string[]]$lines) {
    if (-not $lines) { return }
    $script = Join-Path $env:TEMP "padkit-admin-$PID.ps1"
    Set-Content -Path $script -Value (@('$ErrorActionPreference = "Continue"') + $lines) -Encoding utf8
    try {
        $p = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$script`"" -Verb RunAs -Wait -PassThru -WindowStyle Hidden
        if ($p.ExitCode -ne 0) { Write-Warning "the administrator step exited with $($p.ExitCode)" }
    } finally { Remove-Item $script -ErrorAction SilentlyContinue }
}

function Test-HidHideRegistered([string]$path) {
    if (-not (Test-Path $hidhide)) { return $true }
    $apps = Invoke-Native $hidhide --app-list
    [bool]($apps | Where-Object { $_ -match [regex]::Escape($path) })
}

if ($Uninstall) {
    Stop-Agent
    Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    $admin = @()
    if (Get-ScheduledTask -TaskName PadForge -ErrorAction SilentlyContinue) { $admin += 'schtasks /change /tn PadForge /enable' }
    if ((Test-Path $hidhide) -and (Test-HidHideRegistered $exe)) { $admin += "& '$hidhide' --app-unreg '$exe'" }
    Invoke-Elevated $admin
    if (Get-ScheduledTask -TaskName PadForge -ErrorAction SilentlyContinue) { schtasks /run /tn PadForge | Out-Null }
    'padkit stopped and removed from logon; PadForge is back.'
    return
}

# Build.
if (-not $NoBuild) {
    $found = Get-Command cargo -ErrorAction SilentlyContinue
    $cargo = if ($found) { $found.Source } else { Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
    if (-not (Test-Path $cargo)) { throw 'cargo not found: install Rust (winget install Rustlang.Rustup), or pass -NoBuild with a built target\release.' }
    Push-Location $repo
    try {
        Invoke-Native $cargo build --release -p padkit
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    } finally { Pop-Location }
}
$built = Join-Path $repo 'target\release\padkit.exe'
$sdl = Join-Path $repo 'vendor\sdl3\SDL3-3.4.22\x86_64-w64-mingw32\bin\SDL3.dll'
foreach ($f in $built, $sdl) { if (-not (Test-Path $f)) { throw "missing $f" } }

# Layout: never overwrite an existing one.
if (-not (Test-Path $layout)) {
    $null = New-Item -ItemType Directory -Force (Split-Path $layout)
    $old = Join-Path $env:LOCALAPPDATA 'orion\padforge\padforge.json'
    $src = if (Test-Path $old) { $old } else { Join-Path $repo 'crates\core\tests\fixtures\layout.json' }
    Copy-Item $src $layout
    "layout: copied $src to $layout"
}
$env:PATH = (Split-Path $sdl) + ';' + $env:PATH   # SDL3.dll for the built exe
Invoke-Native $built check --layout $layout
if ($LASTEXITCODE -ne 0) { throw "$layout has errors; fix them before installing" }

# Install the binary (the running agent holds it open).
Stop-Agent
$null = New-Item -ItemType Directory -Force $bin
Copy-Item $built, $sdl $bin -Force

# The earlier ring helper is part of padkit now.
if (Get-ScheduledTask -TaskName padring -ErrorAction SilentlyContinue) {
    Get-Process padring -ErrorAction SilentlyContinue | Stop-Process -Force
    Unregister-ScheduledTask -TaskName padring -Confirm:$false
    'padring: stopped and removed (the ring is in padkit now)'
}

# Administrator steps, only those still needed.
$admin = @()
if ((Test-Path $hidhide) -and -not (Test-HidHideRegistered $exe)) { $admin += "& '$hidhide' --app-reg '$exe'" }
$pfTask = Get-ScheduledTask -TaskName PadForge -ErrorAction SilentlyContinue
if ($pfTask -and $pfTask.State -ne 'Disabled') { $admin += 'schtasks /change /tn PadForge /disable' }
if (Get-Process PadForge -ErrorAction SilentlyContinue) { $admin += 'taskkill /f /im PadForge.exe' }
Invoke-Elevated $admin

# Logon task: unelevated, no console window.
$action = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless `"$exe`" agent --log `"$logFile`""
$trigger = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
$principal = New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -LogonType Interactive -RunLevel Limited
$null = Register-ScheduledTask -TaskName $task -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force
Start-ScheduledTask -TaskName $task
for ($i = 0; $i -lt 30; $i++) { Start-Sleep -Milliseconds 200; Invoke-Native $exe ping | Out-Null; if ($LASTEXITCODE -eq 0) { break } }
''
Invoke-Native $exe status
