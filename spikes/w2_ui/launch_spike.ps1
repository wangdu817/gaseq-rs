param(
    [Parameter(Mandatory)] [ValidateSet('tauri','egui')] [string]$Candidate,
    [switch]$Evidence, [switch]$Bench, [switch]$Light, [switch]$Solid,
    [string]$FixedWebView2
)
$ErrorActionPreference='Stop'
$bin='E:\gaseq-rust\envs\ct32-win\Library\bin'
if (-not (Test-Path -LiteralPath (Join-Path $bin 'cantera_shared.dll'))) {
    throw "Cantera SDK runtime missing at $bin"
}
$env:PATH="$bin;$env:PATH"
$env:W2_EVIDENCE=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\evidence\w2')).Path
$env:TEMP=(Join-Path $PSScriptRoot 'cache\tmp')
$env:TMP=$env:TEMP
$arguments=@()
if ($Evidence) { $arguments+='--evidence' }
if ($Bench) { $arguments+='--bench' }
if ($Light) { $arguments+='--light' }
if ($Candidate -eq 'tauri') {
    if ($FixedWebView2) {
        $resolved=(Resolve-Path -LiteralPath $FixedWebView2).Path
        if (-not (Test-Path -LiteralPath (Join-Path $resolved 'msedgewebview2.exe'))) {
            throw "No msedgewebview2.exe in the supplied Fixed Version Runtime directory."
        }
        $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=$resolved
    } else {
        $product='{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
        $version=@(
            Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$product" -ErrorAction SilentlyContinue
            Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$product" -ErrorAction SilentlyContinue
            Get-ItemProperty "HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$product" -ErrorAction SilentlyContinue
        ) | Where-Object { $_.pv -and [version]$_.pv -gt [version]'0.0.0.0' }
        if (-not $version) { throw 'WebView2 Evergreen Runtime missing. Supply the approved offline Fixed Version directory with -FixedWebView2.' }
    }
    $transparency=(Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize -ErrorAction SilentlyContinue).EnableTransparency
    Remove-Item Env:W2_MICA -ErrorAction SilentlyContinue
    if (-not $Solid -and [Environment]::OSVersion.Version.Build -ge 22000 -and $transparency -eq 1 -and $env:SESSIONNAME -eq 'Console') {
        $env:W2_MICA='1'
    }
    $env:W2_WEBVIEW_DATA=Join-Path $PSScriptRoot 'cache\webview_profile'
    $exe=Join-Path $PSScriptRoot 'tauri_v2\target\debug\tauri-spike.exe'
} else {
    $exe=Join-Path $PSScriptRoot 'egui_app\target\debug\egui-spike.exe'
}
if (-not (Test-Path -LiteralPath $exe)) { throw "Built executable missing: $exe" }
if ($arguments.Count) { Start-Process -FilePath $exe -ArgumentList $arguments -PassThru }
else { Start-Process -FilePath $exe -PassThru }
