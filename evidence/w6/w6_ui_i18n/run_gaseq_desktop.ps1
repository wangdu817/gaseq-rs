param(
    [ValidateSet('en','zh')][string]$Lang = 'en',
    [switch]$Light,
    [switch]$Solid,
    [ValidateSet('eq','sweep','species')][string]$View = 'eq',
    [ValidateSet('','TP','HP','UV','SP','SV')][string]$Mode = '',
    [switch]$Frozen,
    [double]$Cr = 0,
    [switch]$Drawer,
    [switch]$LogAxis,
    [string]$Species = '',
    [string]$SelectFeed = '',
    [string]$Action = '',
    [switch]$Wait
)

$ErrorActionPreference = 'Stop'
$PortableDir = 'E:\gaseq-rust\gaseq-rs\evidence\w6\portable_stage'
$Exe = Join-Path $PortableDir 'gaseq-desktop.exe'
if (-not (Test-Path $Exe)) {
    throw "Portable executable not found: $Exe"
}

# Strictly isolate from Conda / Cantera SDK installations (offline green portable test)
$env:CANTERA_PREFIX = ''
$env:CONDA_PREFIX = ''
$env:CANTERA_DATA = ''
$env:CONDA_DEFAULT_ENV = ''
$env:CONDA_EXE = ''
$env:CONDA_SHLVL = ''
$env:PATH = "$PortableDir;$env:SystemRoot\System32;$env:SystemRoot\System32\Wbem"

# Single-threaded BLAS for deterministic sweep admission
$env:OPENBLAS_NUM_THREADS = '1'
$env:OMP_NUM_THREADS = '1'
$env:MKL_NUM_THREADS = '1'
$env:BLIS_NUM_THREADS = '1'
$env:GOTO_NUM_THREADS = '1'
$env:VECLIB_MAXIMUM_THREADS = '1'

$argsList = @("--lang=$Lang")
if ($Light) { $argsList += '--light' }
if ($Solid) { $argsList += '--solid' }
if ($View) { $argsList += "--view=$View" }
if ($Mode) { $argsList += "--mode=$Mode" }
if ($Frozen) { $argsList += '--frozen' }
if ($Cr -gt 0) { $argsList += "--cr=$Cr" }
if ($Drawer) { $argsList += '--drawer' }
if ($LogAxis) { $argsList += '--log' }
if ($Species) { $argsList += "--species=$Species" }
if ($SelectFeed) { $argsList += "--select-feed=$SelectFeed" }
if ($Action) { $argsList += "--action=$Action" }

Write-Host "Launching Gaseq RS Portable (W6 Isolated Offline Mode): $Exe $($argsList -join ' ')"
if ($Wait) {
    Start-Process -FilePath $Exe -ArgumentList $argsList -WorkingDirectory $PortableDir -Wait
} else {
    Start-Process -FilePath $Exe -ArgumentList $argsList -WorkingDirectory $PortableDir
}
