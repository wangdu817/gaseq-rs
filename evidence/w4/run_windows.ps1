$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot '.scratch'
$stage = Join-Path $out 'stage'
[void][IO.Directory]::CreateDirectory($stage)
$root = (Resolve-Path "$PSScriptRoot/../..").Path
Copy-Item "$root/evidence/w1/staging_smoke/*.dll" $stage
Copy-Item "$out/target/release/gaseq-qual.exe", "$out/target/release/gaseq-smoke.exe" $stage
foreach ($label in 'qual','smoke') {
    $start = [Diagnostics.ProcessStartInfo]::new("$stage/gaseq-$label.exe")
    $start.WorkingDirectory = $stage
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $start.StandardErrorEncoding = [Text.Encoding]::UTF8
    $start.EnvironmentVariables.Clear()
    $start.EnvironmentVariables['SystemRoot'] = $env:SystemRoot
    $start.EnvironmentVariables['WINDIR'] = $env:SystemRoot
    $start.EnvironmentVariables['PATH'] = "$env:SystemRootSystem32;$env:SystemRoot"
    foreach ($key in 'OPENBLAS_NUM_THREADS','OMP_NUM_THREADS','MKL_NUM_THREADS','BLIS_NUM_THREADS','GOTO_NUM_THREADS','VECLIB_MAXIMUM_THREADS') {
        $start.EnvironmentVariables[$key] = '1'
    }
    if ($label -eq 'qual') {
        $start.ArgumentList.Add("$out/inputs")
        $start.ArgumentList.Add("$PSScriptRoot/windows_cards.jsonl")
    }
    $p = [Diagnostics.Process]::Start($start)
    $stdout = $p.StandardOutput.ReadToEndAsync()
    $stderr = $p.StandardError.ReadToEndAsync()
    $modules = @()
    $deadline = [DateTime]::UtcNow.AddSeconds(2)
    while (!$p.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        $p.Refresh()
        try {
            $observed = @($p.Modules)
            if ($observed.ModuleName -contains 'cantera_shared.dll') {
                $modules = @($observed | ForEach-Object { $_.FileName })
                break
            }
        } catch [InvalidOperationException] {}
        Start-Sleep -Milliseconds 5
    }
    if (!$p.WaitForExit(600000)) {
        $p.Kill()
        throw "$label exceeded 600 seconds"
    }
    [IO.File]::WriteAllText("$PSScriptRoot/windows_$label.json", $stdout.GetAwaiter().GetResult())
    [IO.File]::WriteAllText("$PSScriptRoot/windows_$label.stderr", $stderr.GetAwaiter().GetResult())
    if ($p.ExitCode -ne 0 -or (Get-Item "$PSScriptRoot/windows_$label.stderr").Length -gt 0) { $failed = $true }
    $receipt = @{
        os = Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber
        exit_code = $p.ExitCode
        environment = @($start.EnvironmentVariables.Keys)
        modules = $modules
        binary_sha256 = (Get-FileHash "$stage/gaseq-$label.exe").Hash
        cantera_sha256 = (Get-FileHash "$stage/cantera_shared.dll").Hash
    }
    [IO.File]::WriteAllText("$PSScriptRoot/windows_${label}_receipt.json", ($receipt | ConvertTo-Json -Depth 6))
}
if () { exit 1 }
