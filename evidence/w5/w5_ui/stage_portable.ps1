$ErrorActionPreference = 'Stop'

$ExeSrc = 'E:\gaseq-rust\gaseq-rs\apps\gaseq-desktop\target\release\gaseq-desktop.exe'
$Stage = 'E:\gaseq-rust\gaseq-rs\evidence\w5\portable_stage'
$CtBin = 'E:\gaseq-rust\envs\ct32-win\Library\bin'
$CatSrc = 'E:\gaseq-rust\gaseq-rs\data\catalogs'
$Vcvars = 'E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat'

if (-not (Test-Path $ExeSrc)) {
    throw "Release EXE not found: $ExeSrc"
}

if (Test-Path $Stage) {
    Remove-Item -Recurse -Force $Stage
}
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $Stage 'data\catalogs') | Out-Null

Copy-Item -Force $ExeSrc (Join-Path $Stage 'gaseq-desktop.exe')
Copy-Item -Force (Join-Path $CatSrc 'nasa22_gas_he.yaml') (Join-Path $Stage 'data\catalogs\nasa22_gas_he.yaml')
Copy-Item -Force (Join-Path $CatSrc 'nasa21_gas.yaml') (Join-Path $Stage 'data\catalogs\nasa21_gas.yaml')

function Get-Dependents([string]$binPath) {
    $cmd = "call `"$Vcvars`" >nul && dumpbin /nologo /dependents `"$binPath`""
    $out = cmd /c $cmd 2>&1
    $deps = @()
    $inSection = $false
    foreach ($line in $out) {
        if ($line -match 'Image has the following dependencies:') {
            $inSection = $true
            continue
        }
        if ($inSection) {
            if ($line -match 'Summary') { break }
            $t = $line.Trim()
            if ($t -match '\.dll$') {
                $deps += $t
            }
        }
    }
    return $deps
}

# Recursive BFS copy of all dependent DLLs present in Cantera SDK bin (or VCRedist from VC tools if needed)
$vcRedistDirs = @(
    $CtBin,
    'E:\Program Files\VSC\VC\Redist\MSVC'
)
$queue = New-Object System.Collections.Generic.Queue[string]
$seen = New-Object System.Collections.Generic.HashSet[string]([StringComparer]::OrdinalIgnoreCase)
$debugCrtHits = @()

$queue.Enqueue((Join-Path $Stage 'gaseq-desktop.exe'))
$seen.Add('gaseq-desktop.exe') | Out-Null

while ($queue.Count -gt 0) {
    $cur = $queue.Dequeue()
    $deps = Get-Dependents $cur
    foreach ($dep in $deps) {
        if ($dep -match '^(VCRUNTIME|MSVCP|UCRTBASE|CONCRT).*D\.DLL$' -or $dep -match '^UCRTBASED\.DLL$') {
            $debugCrtHits += "$((Split-Path -Leaf $cur)) -> $dep"
        }
        if ($seen.Contains($dep)) { continue }
        $seen.Add($dep) | Out-Null
        $src = Join-Path $CtBin $dep
        if (Test-Path $src) {
            $dst = Join-Path $Stage $dep
            Copy-Item -Force $src $dst
            Write-Host "  [STAGED DLL] $dep"
            $queue.Enqueue($dst)
        }
    }
}

Write-Host "DEBUG_CRT_HITS=$($debugCrtHits.Count)"
if ($debugCrtHits.Count -gt 0) {
    $debugCrtHits | ForEach-Object { Write-Host "  $_" }
    throw "Debug CRT dependency detected!"
}

$exeHash = (Get-FileHash (Join-Path $Stage 'gaseq-desktop.exe') -Algorithm SHA256).Hash
Write-Host "PORTABLE_EXE_SHA256=$exeHash"
Get-ChildItem $Stage -File | ForEach-Object {
    $h = (Get-FileHash $_.FullName -Algorithm SHA256).Hash
    Write-Host ("  {0,-32} {1,12} B  {2}" -f $_.Name, $_.Length, $h)
}
