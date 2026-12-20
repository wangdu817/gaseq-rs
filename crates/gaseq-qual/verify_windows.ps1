$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$out = Join-Path $root evidence/w7
$build = Join-Path $out _win_build
$source = Join-Path $build source
$stage = Join-Path $build stage
foreach ($dir in $source, "$source/crates", $stage, "$stage/inputs") {
    [void][IO.Directory]::CreateDirectory($dir)
}
$lock = (Get-FileHash "$root/Cargo.lock").Hash
$manifest = (Get-FileHash "$root/Cargo.toml").Hash
if ($lock -ne '585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d') { throw 'Unexpected root lock' }
Copy-Item "$root/Cargo.toml", "$root/Cargo.lock" $source
[void][IO.Directory]::CreateDirectory("$source/evidence/w1/ref_cards")
Copy-Item "$root/data" $source -Recurse -Force
Copy-Item "$root/evidence/w1/ref_cards/C_subset_counterexamples.json" "$source/evidence/w1/ref_cards" -Force
foreach ($name in 'gaseq-app','gaseq-backend-cantera','gaseq-domain','gaseq-shell','gaseq-view-model') {
    $destination = "$source/crates/$name"
    [void][IO.Directory]::CreateDirectory($destination)
    Copy-Item "$root/crates/$name/*" $destination -Recurse -Force
}
Copy-Item "$PSScriptRoot/qual.rs" "$source/crates/gaseq-shell/src/qual.rs"
Copy-Item "$PSScriptRoot/leak.rs" "$source/crates/gaseq-shell/src/qualification/leak.rs"
Add-Content "$source/crates/gaseq-shell/src/qualification/mod.rs" ([char]10 + 'pub(super) mod leak;')
& "$PSScriptRoot/build_windows.cmd"
if ($LASTEXITCODE -ne 0) { throw 'G4 build or G0 failed. See win_build.log and win_g0_pure.log.' }
if ((Get-FileHash "$root/Cargo.lock").Hash -ne $lock -or (Get-FileHash "$root/Cargo.toml").Hash -ne $manifest) { throw 'Root lock or manifest changed' }
Copy-Item "$root/evidence/w5/portable_stage/*.dll" $stage -Force
Copy-Item "$root/evidence/w3/w3_t2_backend/inputs/*" "$stage/inputs" -Force
Copy-Item "$root/evidence/w1/ref_cards/A_core_reference.json" "$stage/inputs" -Force
Copy-Item "$build/target/release/gaseq-qual.exe" $stage -Force
$binary = "$stage/gaseq-qual.exe"
Get-FileHash $binary,"$stage/cantera_shared.dll" | Select-Object Hash,Path | ConvertTo-Json | Set-Content "$out/win_qual_hashes.json"
foreach ($test in 'leak_10k','qual') {
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $stage
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $start.StandardErrorEncoding = [Text.Encoding]::UTF8
    $start.EnvironmentVariables.Clear()
    $start.EnvironmentVariables['SystemRoot'] = $env:SystemRoot
    $start.EnvironmentVariables['WINDIR'] = $env:SystemRoot
    $start.EnvironmentVariables['PATH'] = "$env:SystemRoot\System32;$stage"
    foreach ($key in 'OPENBLAS_NUM_THREADS','OMP_NUM_THREADS','MKL_NUM_THREADS','BLIS_NUM_THREADS','GOTO_NUM_THREADS','VECLIB_MAXIMUM_THREADS') {
        $start.EnvironmentVariables[$key] = '1'
    }
    if ($test -eq 'leak_10k') { $start.ArgumentList.Add('--leak-test'); $start.ArgumentList.Add('10000') }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if (!$process.WaitForExit(3600000)) { $process.Kill(); throw "$test timed out" }
        [IO.File]::WriteAllText("$out/win_$test.json", $stdout.GetAwaiter().GetResult())
        [IO.File]::WriteAllText("$out/win_$test.stderr", $stderr.GetAwaiter().GetResult())
        Set-Content "$out/win_$test.exit" $process.ExitCode
    } finally { $process.Dispose() }
}

$g0 = [regex]::Matches((Get-Content "$out/win_g0_pure.log" -Raw), 'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored;')
$passed = ($g0 | ForEach-Object { [int]$_.Groups[2].Value } | Measure-Object -Sum).Sum
if ($passed -ne 29 -or @($g0 | Where-Object {
    $_.Groups[1].Value -ne 'ok' -or $_.Groups[3].Value -ne '0' -or $_.Groups[4].Value -ne '0'
}).Count) { throw 'G0-pure expected 29 passes' }
$qual = Get-Content "$out/win_qual.json" -Raw | ConvertFrom-Json
if ($qual.status -ne 'PASS' -or $qual.version -ne '3.2.0' -or $qual.cards.Count -ne 58 -or
    @($qual.cards | Where-Object status -ne 'PASS').Count) {
    throw 'Cantera 3.2.0 qualification expected 58 passes'
}
foreach ($test in 'leak_10k','qual') {
    if ((Get-Content "$out/win_$test.exit").Trim() -ne '0') { throw "$test failed. Inspect W7 receipts." }
}
