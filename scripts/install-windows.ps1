#Requires -Version 5.1
<#
Installs padkit on Windows for this user, or takes it back out. Safe to rerun.

  install-windows.ps1              build (or use the release next to this), install, start
  install-windows.ps1 -NoBuild     install the target\release already built
  install-windows.ps1 -InPlace     start the release where it is, no copy: for package managers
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
$release = Test-Path -LiteralPath (Join-Path $here 'padkit.exe')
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
    if (Test-Path -LiteralPath $exe) { Invoke-Native $exe quit | Out-Null }
    for ($i = 0; $i -lt 20 -and (Get-Process padkit -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
    Get-Process padkit, padkit-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -in $exe, $appExe } | Stop-Process -Force
}

# Keep paths as data, including when a package manager uses a custom directory.
# The elevated process gets the same fixed operation without a temporary script.
$adminAction = {
    param($settings)
    $ErrorActionPreference = 'Stop'
    $rule = 'padkit: no network'
    $hidhide = 'C:\Program Files\Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe'
    $programs = foreach ($name in 'padkit.exe', 'padkit-app.exe') {
        Join-Path $settings.directory $name
    }
    if ($settings.firewall) {
        Get-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue | Remove-NetFirewallRule
        if (-not $settings.remove) {
            foreach ($program in $programs) {
                foreach ($direction in 'Outbound', 'Inbound') {
                    New-NetFirewallRule -DisplayName $rule -Direction $direction -Program $program -Action Block -Profile Any -Description 'Block padkit network access.' | Out-Null
                }
            }
        }
    }
    foreach ($program in $programs) {
        if ($program -in $settings.devices) {
            $operation = if ($settings.remove) { '--app-unreg' } else { '--app-reg' }
            & $hidhide $operation $program
            if ($LASTEXITCODE -ne 0) { throw 'HidHide registration failed' }
        }
    }
}

function Set-Protection([bool]$remove) {
    $firewall = if ($remove) {
        [bool](Get-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue)
    } else { -not (Test-Firewall) }
    $devices = @()
    if (Test-Path -LiteralPath $hidhide) {
        foreach ($program in $exe, $appExe) {
            if ((Test-HidHideRegistered $program) -eq $remove) { $devices += $program }
        }
    }
    if (-not $firewall -and -not $devices.Count) { return }
    $settings = @{ directory = $bin; firewall = $firewall; remove = $remove; devices = $devices }
    $me = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    if ($me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        & $adminAction $settings
        return
    }
    $data = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes(($settings | ConvertTo-Json -Compress)))
    $command = "& { $adminAction } (ConvertFrom-Json ([Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('$data'))))"
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command))
    $p = Start-Process "$PSHOME\powershell.exe" -ArgumentList '-NoProfile', '-NonInteractive', '-EncodedCommand', $encoded -Verb RunAs -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "administrator step failed ($($p.ExitCode))" }
}

function Test-HidHideRegistered([string]$path) {
    $apps = Invoke-Native $hidhide --app-list
    [bool]($apps | Where-Object { $_ -match [regex]::Escape($path) })
}

function Test-Firewall {
    # Duplicates must never substitute for another executable or direction.
    $covered = @{}
    foreach ($r in @(Get-NetFirewallRule -DisplayName $rule -PolicyStore ActiveStore -ErrorAction SilentlyContinue)) {
        if ($r.Enabled -ne 'True' -or $r.Action -ne 'Block' -or $r.Profile -ne 'Any') { continue }
        $program = ($r | Get-NetFirewallApplicationFilter).Program
        $covered["$program|$($r.Direction)"] = $true
    }
    foreach ($program in $exe, $appExe) {
        foreach ($direction in 'Inbound', 'Outbound') {
            if (-not $covered["$program|$direction"]) { return $false }
        }
    }
    return $true
}

if ($Uninstall) {
    Stop-Padkit
    Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    Remove-Item $shortcut -ErrorAction SilentlyContinue
    Set-Protection $true
    # In place, the files belong to whatever put them there.
    if (-not $InPlace) { Remove-Item -Recurse -Force -LiteralPath $bin -ErrorAction SilentlyContinue }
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
foreach ($f in $files) { if (-not (Test-Path -LiteralPath $f)) { throw "missing $f" } }

# Check system policy before stopping an existing installation.
$enabledProfiles = @(Get-NetFirewallProfile -PolicyStore ActiveStore | Where-Object { $_.Enabled -eq 'True' } | Select-Object -ExpandProperty Name)
foreach ($profile in 'Domain', 'Private', 'Public') {
    if ($profile -notin $enabledProfiles) { throw "Windows Firewall must be enabled for the $profile profile" }
}

# The running agent holds its program open.
Stop-Padkit
$null = New-Item -ItemType Directory -Force $bin, (Split-Path -Parent $logFile)
if (-not $InPlace) { Copy-Item -LiteralPath $files -Destination $bin -Force }
# A downloaded release carries a mark that makes Windows ask about every start.
foreach ($name in 'padkit.exe', 'padkit-app.exe', 'SDL3.dll') {
    Unblock-File -LiteralPath (Join-Path $bin $name)
}

if (-not (Test-Path $layout)) { Invoke-Native $exe new-layout }
# Administrator steps, only those still needed.
Set-Protection $false
if (-not (Test-Firewall)) { throw 'Could not verify the padkit firewall rules' }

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
