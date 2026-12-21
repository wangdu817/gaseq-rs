
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$Stage = Join-Path $Root 'evidence\w10\portable_stage'
$catDst = Join-Path $Stage 'data\catalogs'
$catSrc = Join-Path $Root 'data\catalogs'
New-Item -ItemType Directory -Force -Path $catDst | Out-Null
Copy-Item -LiteralPath (Join-Path $Root 'apps\gaseq-desktop\target\release\gaseq-desktop.exe') -Destination $Stage -Force
foreach ($name in 'nasa22_gas_he.yaml','nasa21_gas.yaml','nasa_gas_graphite_23.yaml','graphite_c.yaml','CATALOG_MANIFEST.json') {
    Copy-Item -LiteralPath (Join-Path $catSrc $name) -Destination $catDst -Force
}
Copy-Item -LiteralPath (Join-Path $catSrc 'c3mech_v420') -Destination $catDst -Force -Recurse
$oldClosure = Join-Path $Root 'evidence\w6\portable_stage'
Get-ChildItem -LiteralPath $oldClosure -Filter '*.dll' -File | Copy-Item -Destination $Stage -Force
$locked = Get-ChildItem -LiteralPath $Stage -Recurse -File
if ($locked | Where-Object Name -Like 'burcat*') { throw 'Unexpected Burcat file' }
$dlls = @(Get-ChildItem -LiteralPath $Stage -Filter '*.dll' -File)
if ($dlls.Count -ne 36) { throw "Expected 36 DLLs, found $($dlls.Count)" }
python -B (Join-Path $PSScriptRoot 'stage_quarantine.py') $Root $Stage
if ($LASTEXITCODE) { throw "Could not reconstruct licensed quarantine dataset ($LASTEXITCODE)" }
Get-ChildItem -LiteralPath $Stage -Recurse -File | ForEach-Object {
    "$( (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash )  $($_.FullName.Substring($Stage.Length + 1))"
} | Set-Content -LiteralPath (Join-Path $PSScriptRoot 'portable_sha256.txt')

