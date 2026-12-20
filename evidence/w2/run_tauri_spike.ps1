param([switch]$Evidence, [switch]$Bench, [switch]$Light, [switch]$Solid, [string]$FixedWebView2)
$launcher=Join-Path $PSScriptRoot '..\..\spikes\w2_ui\run_tauri_spike.ps1'
& $launcher -Evidence:$Evidence -Bench:$Bench -Light:$Light -Solid:$Solid -FixedWebView2 $FixedWebView2
