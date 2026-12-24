#Requires -Version 5.1
<#
Checks that padkit can't reach the network, without trusting padkit to say so.

  prove-offline.ps1             the installed programs and the running agent
  prove-offline.ps1 -BuildOnly  target\release

1. Neither padkit nor its SDL3 imports any of Windows' network libraries.
2. Windows Firewall blocks both programs, in and out.
3. Windows refuses the running agent every attempt to start another program.
#>
param([switch]$BuildOnly)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$script:failed = $false
function Say([bool]$good, [string]$text) {
    if ($good) { "ok    $text" } else { "FAIL  $text"; $script:failed = $true }
}

# The libraries a program asks Windows for, read from the file itself.
function Get-Import([string]$path) {
    $b = [IO.File]::ReadAllBytes($path)
    $u16 = { param($o) [BitConverter]::ToUInt16($b, $o) }
    $u32 = { param($o) [int][BitConverter]::ToUInt32($b, $o) }
    $pe = & $u32 0x3C
    $optional = $pe + 24
    $sections = $optional + (& $u16 ($pe + 20))
    $count = & $u16 ($pe + 6)
    $offset = {
        param($rva)
        for ($i = 0; $i -lt $count; $i++) {
            $s = $sections + 40 * $i
            $at = & $u32 ($s + 12)
            if ($rva -ge $at -and $rva -lt $at + (& $u32 ($s + 16))) { return $rva - $at + (& $u32 ($s + 20)) }
        }
        throw "bad address in $path"
    }
    # 64-bit programs: the directories start 112 bytes in. 1 is the imports, 13 the delayed ones.
    foreach ($d in @(@(1, 20, 12), @(13, 32, 4))) {
        $rva = & $u32 ($optional + 112 + 8 * $d[0])
        if ($rva -eq 0) { continue }
        for ($e = & $offset $rva; (& $u32 ($e + $d[2])) -ne 0; $e += $d[1]) {
            $n = & $offset (& $u32 ($e + $d[2]))
            $end = [Array]::IndexOf($b, [byte]0, $n)
            [Text.Encoding]::ASCII.GetString($b, $n, $end - $n).ToLower()
        }
    }
}

$repo = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$bin = Join-Path $env:LOCALAPPDATA 'padkit\bin'
$programs = if ($BuildOnly) { 'padkit.exe', 'padkit-app.exe' | ForEach-Object { Join-Path $repo "target\release\$_" } }
else { 'padkit.exe', 'padkit-app.exe', 'SDL3.dll' | ForEach-Object { Join-Path $bin $_ } }
$network = 'ws2_32|wsock32|mswsock|wininet|winhttp|urlmon|dnsapi|iphlpapi|rasapi32|webio|httpapi|webview'
foreach ($p in $programs) {
    $hits = @(Get-Import $p | Where-Object { $_ -match "^($network)" })
    Say (-not $hits) "$(Split-Path -Leaf $p) imports no network library $hits"
}

if (-not $BuildOnly) {
    foreach ($p in $programs[0, 1]) {
        foreach ($d in 'Outbound', 'Inbound') {
            $rules = @(Get-NetFirewallApplicationFilter -Program $p -ErrorAction SilentlyContinue | Get-NetFirewallRule |
                Where-Object { $_.Direction -eq $d -and $_.Profile -eq 'Any' -and $_.Action -eq 'Block' -and $_.Enabled -eq 'True' })
            Say ($rules.Count -gt 0) "Windows Firewall blocks $(Split-Path -Leaf $p), $d"
        }
    }
    $on = @(Get-NetFirewallProfile -PolicyStore ActiveStore | Where-Object { $_.Enabled -eq 'True' } | Select-Object -ExpandProperty Name)
    foreach ($profile in 'Domain', 'Private', 'Public') {
        Say ($profile -in $on) "Windows Firewall is on for $profile"
    }
    $agent = Get-Process padkit -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($agent) {
        $m = Get-ProcessMitigation -Id $agent.Id
        Say ("$($m.ChildProcess.DisallowChildProcessCreation)" -eq 'ON') "the agent (pid $($agent.Id)) may not start programs"
    } else { Say $false 'no agent is running' }
}
if ($script:failed) { exit 1 }
