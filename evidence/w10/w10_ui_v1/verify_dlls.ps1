$ErrorActionPreference='Stop'
$Stage=Join-Path (Split-Path -Parent $PSScriptRoot) 'portable_stage'
$Dumpbin=(Get-ChildItem -LiteralPath 'E:\Program Files\VSC\VC\Tools\MSVC' -Directory | Sort-Object Name -Descending | ForEach-Object { Join-Path $_.FullName 'bin\HostX64\x64\dumpbin.exe' } | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1)
if (!$Dumpbin) { throw 'dumpbin.exe missing' }
$bins=Get-ChildItem -LiteralPath $Stage -File | Where-Object Extension -In @('.exe','.dll')
$binDir='E:\gaseq-rust\envs\ct32-win\Library\bin'
$private=@{}
foreach ($file in $bins) { $private[$file.Name]=$file }
$rows=@()
foreach ($file in $bins) {
    $result = & $Dumpbin /nologo /dependents $file.FullName
    if ($LASTEXITCODE) { throw "dumpbin failed for $($file.Name)" }
    $deps = @($result | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^[a-zA-Z0-9_.-]+\.dll$' })
    $debug = @($deps | Where-Object { $_ -match '^(?:VCRUNTIME|MSVCP|UCRTBASE|CONCRT).*D\.DLL$' })
    $missing = @($deps | Where-Object {
        !$private.ContainsKey($_) -and $_ -notmatch '^(api|ext)-ms-' -and
        !(Test-Path -LiteralPath (Join-Path "$env:SystemRoot\System32" $_) -PathType Leaf)
    })
    $rows += [pscustomobject]@{file=$file.Name; imports=$deps; debug=$debug; missing=$missing}
}
$sdkMismatches = @($bins | Where-Object Extension -eq '.dll' | Where-Object {
    $sdk = Join-Path $binDir $_.Name
    !(Test-Path -LiteralPath $sdk) -or (Get-FileHash -LiteralPath $sdk).Hash -ne (Get-FileHash -LiteralPath $_.FullName).Hash
} | Select-Object -ExpandProperty Name)
$dbFiles = @(Get-ChildItem -LiteralPath $Stage -Recurse -File | Where-Object Name -Like 'burcat*' | Select-Object -ExpandProperty Name)
$result = [pscustomobject]@{
    exe_sha256=(Get-FileHash -LiteralPath (Join-Path $Stage 'gaseq-desktop.exe')).Hash
    private_dll_count=@($bins | Where-Object Extension -eq '.dll').Count
    debug_crt_hits=@($rows | ForEach-Object debug).Count
    missing_imports=@($rows | ForEach-Object missing).Count
    sdk_hash_mismatches=$sdkMismatches
    unexpected_local_files=$dbFiles
    binaries=$rows
}
$result | ConvertTo-Json -Depth 9 | Set-Content -Encoding utf8 -LiteralPath (Join-Path $PSScriptRoot 'portable_imports.json')
$result | Select-Object -ExcludeProperty binaries

