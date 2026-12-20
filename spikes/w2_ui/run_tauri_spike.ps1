param([switch]$Evidence, [switch]$Bench, [switch]$Light, [switch]$Solid, [string]$FixedWebView2)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'launch_spike.ps1') -Candidate 'tauri' -Evidence:$Evidence -Bench:$Bench -Light:$Light -Solid:$Solid -FixedWebView2 $FixedWebView2
