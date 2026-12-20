param([Parameter(Mandatory)][string]$Out, [string]$Profile = '17', [string]$Label = 'qual', [string]$TargetTag = '')
$ErrorActionPreference = 'Stop'
$root = (Get-Location).Path
$stage = Join-Path $Out "win$Profile-$Label-stage"
[void][IO.Directory]::CreateDirectory($stage)
Get-ChildItem -LiteralPath "$root/evidence/w1/staging_smoke" -Filter '*.dll' | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $stage
}
$target = Join-Path $Out "target-win$Profile$TargetTag/release"
$exeName = if ($Label -eq 'smoke') { 'gaseq-smoke.exe' } else { 'gaseq-qual.exe' }
$exePath = Join-Path $stage $exeName
Copy-Item -LiteralPath (Join-Path $target $exeName) -Destination $exePath
$identity = Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber
$start = [Diagnostics.ProcessStartInfo]::new($exePath)
$start.WorkingDirectory = $stage
$start.UseShellExecute = $false
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$start.StandardOutputEncoding = [Text.Encoding]::UTF8
$start.StandardErrorEncoding = [Text.Encoding]::UTF8
$start.EnvironmentVariables.Clear()
$start.EnvironmentVariables['SystemRoot'] = $env:SystemRoot
$start.EnvironmentVariables['WINDIR'] = $env:SystemRoot
$start.EnvironmentVariables['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
if ($Label -ne 'smoke') {
    $start.ArgumentList.Add((Join-Path $Out 'inputs'))
    $start.ArgumentList.Add((Join-Path $Out "win${Profile}_${Label}.jsonl"))
}
$p = [Diagnostics.Process]::Start($start)
$stdout = $p.StandardOutput.ReadToEndAsync()
$stderr = $p.StandardError.ReadToEndAsync()
$modules = @()
$system = Join-Path $env:SystemRoot 'System32'
$deadline = [DateTime]::UtcNow.AddSeconds(5)
while (!$p.HasExited -and [DateTime]::UtcNow -lt $deadline) {
    $p.Refresh()
    try {
        $observed = @($p.Modules)
        if ($observed.ModuleName -contains 'cantera_shared.dll') {
            foreach ($item in $observed) {
                $modules += @{
                    name = $item.ModuleName; path = $item.FileName
                    sha256 = (Get-FileHash -LiteralPath $item.FileName).Hash.ToLowerInvariant()
                }
            }
            break
        }
    } catch [System.InvalidOperationException] {}
    Start-Sleep -Milliseconds 20
}
$expectedCantera = '011f0ba896e0ad976ae25e8f70493e95f376c6bd1aa7662712f567b332005a96'
$cantera = @($modules | Where-Object name -eq 'cantera_shared.dll')
$moduleGate = $cantera.Count -eq 1 -and $cantera[0].sha256 -eq $expectedCantera
foreach ($item in $modules) {
    $location = Split-Path $item.path -Parent
    if ($location -ne $stage -and $location -ne $system) { $moduleGate = $false }
}
if (!$p.WaitForExit(600000)) {
    $p.Kill()
    throw "process exceeded 600 seconds"
}
$raw = $stdout.GetAwaiter().GetResult()
$err = $stderr.GetAwaiter().GetResult()
[IO.File]::WriteAllText((Join-Path $Out "win${Profile}_${Label}.stdout"), $raw)
[IO.File]::WriteAllText((Join-Path $Out "win${Profile}_${Label}.stderr"), $err)
$result = if ($raw) { $raw | ConvertFrom-Json -AsHashtable } else { @{} }
$receipt = @{
    os = $identity; workdir = $stage; clean_environment = @($start.EnvironmentVariables.Keys);
    clean_path = $start.EnvironmentVariables['PATH']; exit_code = $p.ExitCode;
    stderr = $err; loaded_modules = $modules; module_gate = $moduleGate; result = $result;
    staged_hashes = @(Get-ChildItem -LiteralPath $stage -File | ForEach-Object {
        @{ name = $_.Name; sha256 = (Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant() }
    })
}
$receiptPath = Join-Path $Out "win${Profile}_${Label}_receipt.json"
[IO.File]::WriteAllText($receiptPath, ($receipt | ConvertTo-Json -Depth 80))
$result.cards | Group-Object group,status | Select-Object Count,Name
Write-Output "exit=$($p.ExitCode) stderr_chars=$($err.Length) module_gate=$moduleGate"
if ($p.ExitCode -ne 0 -or $err.Length -ne 0 -or !$moduleGate) { exit 1 }