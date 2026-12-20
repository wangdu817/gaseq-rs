param([switch]$OverdriveOnly)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../../..").Path
$stage = Join-Path $PSScriptRoot '_win_stage'
[void][IO.Directory]::CreateDirectory("$stage/inputs")
Copy-Item "$root/evidence/w5/portable_stage/*.dll" $stage -Force
Copy-Item "$root/evidence/w3/w3_t2_backend/inputs/*" "$stage/inputs" -Force
Copy-Item "$root/evidence/w1/ref_cards/A_core_reference.json" "$stage/inputs" -Force
Copy-Item "$PSScriptRoot/_win_target/release/gaseq-qual.exe" $stage -Force
$binary = "$stage/gaseq-qual.exe"
if (!$OverdriveOnly) {
    Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber | ConvertTo-Json |
        Set-Content "$PSScriptRoot/win_os.json"
}
$hashes = if ($OverdriveOnly) { 'win_overdrive_hashes.json' } else { 'win_qual_hashes.json' }
Get-FileHash $binary,"$stage/cantera_shared.dll" | Select-Object Hash,Path | ConvertTo-Json |
    Set-Content "$PSScriptRoot/$hashes"
$tests = if ($OverdriveOnly) { @('overdrive') } else { @('qual','def_qual','overdrive') }
foreach ($test in $tests) {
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
    if ($test -eq 'overdrive') {
        $start.ArgumentList.Add('--def-qual-overdrive')
        $start.ArgumentList.Add("$PSScriptRoot/same_data_cea")
        $start.ArgumentList.Add("$root/data/catalogs/nasa_gas_graphite_23.yaml")
    }
    if ($test -eq 'def_qual') {
        $start.ArgumentList.Add('--def-qual')
        $start.ArgumentList.Add("$root/evidence/w9/prep/cea_ref_def")
        $start.ArgumentList.Add("$root/data/catalogs/nasa_gas_graphite_23.yaml")
    }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if (!$process.WaitForExit(240000)) { $process.Kill(); throw "$test timed out" }
        [IO.File]::WriteAllText("$PSScriptRoot/win_$test.json", $stdout.GetAwaiter().GetResult())
        [IO.File]::WriteAllText("$PSScriptRoot/win_$test.stderr", $stderr.GetAwaiter().GetResult())
        Set-Content "$PSScriptRoot/win_$test.exit" $process.ExitCode
    } finally { $process.Dispose() }
}
