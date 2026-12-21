[CmdletBinding()]
param(
    [ValidateSet('en','zh')][string]$Lang = 'zh',
    [ValidateSet('eq','sweep','species')][string]$View = 'eq',
    [ValidateSet('','TP','HP','UV','SP','SV','SHOCK','CJ')][string]$Mode = '',
    [ValidateSet('','d03','e05b','e05','f04')][string]$Example = '',
    [string]$ImportDb = '',
    [switch]$Light,
    [switch]$Solid,
    [switch]$Wait
)
$ErrorActionPreference = 'Stop'
$Stage = Join-Path (Split-Path -Parent $PSScriptRoot) 'portable_stage'
$Exe = Join-Path $Stage 'gaseq-desktop.exe'
if (!(Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "Portable EXE missing: $Exe" }
$launchArgs = @("--lang=$Lang","--view=$View")
if ($Mode) { $launchArgs += "--mode=$Mode" }
if ($Example) { $launchArgs += "--action=$Example" }
if ($Light) { $launchArgs += '--light' }
if ($Solid) { $launchArgs += '--solid' }
if ($ImportDb) {
    $localFile = (Resolve-Path -LiteralPath $ImportDb -ErrorAction Stop).Path
    $launchArgs += '--import-db'
    $launchArgs += ('"' + $localFile + '"')
}
$envNames = @('PATH','CANTERA_PREFIX','CANTERA_DATA','CONDA_PREFIX','CONDA_DEFAULT_ENV','CONDA_EXE','CONDA_SHLVL')
$oldEnv = @{}
foreach ($name in $envNames) { $oldEnv[$name] = [Environment]::GetEnvironmentVariable($name,'Process') }
try {
    foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name,$null,'Process') }
    $env:PATH = "$Stage;$env:SystemRoot\System32;$env:SystemRoot\System32\Wbem"
    Start-Process -FilePath $Exe -ArgumentList $launchArgs -WorkingDirectory $Stage -Wait:$Wait
} finally {
    foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name,$oldEnv[$name],'Process') }
}

