param(
    [switch]$Light,
    [switch]$Solid,
    [ValidateSet('eq','sweep','species')][string]$View = 'eq',
    [ValidateSet('TP','HP','UV','SP','SV')][string]$Mode = '',
    [switch]$Frozen,
    [double]$Cr = 0,
    [switch]$Drawer,
    [switch]$LogAxis,
    [string]$Species = ''
)

$ErrorActionPreference = 'Stop'
$Exe = 'E:\gaseq-rust\gaseq-rs\spikes\w3_tauri_shell\target\debug\w3-tauri-shell.exe'
if (-not (Test-Path $Exe)) {
    throw "Executable not found: $Exe"
}

$argsList = @()
if ($Light) { $argsList += '--light' }
if ($Solid) { $argsList += '-Solid' }
if ($View) { $argsList += "--view=$View" }
if ($Mode) { $argsList += "--mode=$Mode" }
if ($Frozen) { $argsList += '--frozen' }
if ($Cr -gt 0) { $argsList += "--cr=$Cr" }
if ($Drawer) { $argsList += '--drawer' }
if ($LogAxis) { $argsList += '--log' }
if ($Species) { $argsList += "--species=$Species" }

Write-Host "Launching Gaseq RS W3 Tauri v2 Shell: $Exe $($argsList -join ' ')"
Start-Process -FilePath $Exe -ArgumentList $argsList
