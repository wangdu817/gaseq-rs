param([switch]$OverdriveOnly)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../../..").Path
$files = @('Cargo.toml','Cargo.lock','data/catalogs','evidence/w1/ref_cards/C_subset_counterexamples.json',
    'crates/gaseq-app','crates/gaseq-backend-cantera','crates/gaseq-domain','crates/gaseq-shell','crates/gaseq-view-model',
    'evidence/w9/w9_t2_shock_cj_gr/verify_linux.sh')
$ref = 'evidence/w9/prep/cea_ref_def'
$files += @(Get-ChildItem "$root/$ref" -File | Where-Object { $_.Extension -in '.out','.json' } |
    ForEach-Object { "$ref/$($_.Name)" })
$overdrive = 'evidence/w9/w9_t2_shock_cj_gr/same_data_cea'
$files += @(Get-ChildItem "$root/$overdrive" -File | Where-Object {
    $_.Name -eq 'E_overdrive_manifest.json' -or $_.Name -match '^E0[56]b_.*\.(inp|out)$'
} | ForEach-Object { "$overdrive/$($_.Name)" })
$mode = if ($OverdriveOnly) { 'overdrive' } else { 'full' }
$sourcePath = Join-Path $PSScriptRoot "_linux_${mode}_source.tar.gz"
$receiptPath = Join-Path $PSScriptRoot "_linux_${mode}_receipts.tar.gz"
& tar -czf $sourcePath -C $root @files
if ($LASTEXITCODE -ne 0) { throw 'Source archive failed' }
$remote = 'cd /home/wd/gaseq-rs-w1 && LC_ALL=C unshare -Urnm bash -c ''set -eu; mount -t tmpfs -o size=1500m tmpfs tmp; mkdir tmp/source tmp/out; tar xzf - -C tmp/source; rc=0; tr -d "\r" <tmp/source/evidence/w9/w9_t2_shock_cj_gr/verify_linux.sh | bash -s -- MODE >tmp/out/linux_MODE_gate.log 2>&1 || rc=$?; printf "%s\n" "$rc" >tmp/out/linux_MODE_gate.exit; cd tmp/out; tar -czf - linux_*'''
$remote = $remote.Replace('MODE', $mode)
$start = [Diagnostics.ProcessStartInfo]::new('ssh.exe')
$start.UseShellExecute = $false
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
foreach ($arg in '-o','BatchMode=yes','-o','ConnectTimeout=5','wd@192.168.137.128',$remote) {
    $start.ArgumentList.Add($arg)
}
$process = [Diagnostics.Process]::Start($start)
$src = [IO.File]::OpenRead($sourcePath)
$dest = [IO.File]::Create($receiptPath)
try {
    $read = $process.StandardOutput.BaseStream.CopyToAsync($dest)
    $src.CopyTo($process.StandardInput.BaseStream)
    $process.StandardInput.Close()
    $read.GetAwaiter().GetResult()
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "VM transport exited $($process.ExitCode)" }
} finally {
    $src.Dispose()
    $dest.Dispose()
    $process.Dispose()
}
$entries = @(& tar -tzf $receiptPath)
if ($LASTEXITCODE -ne 0 -or $entries.Count -eq 0 -or
    @($entries | Where-Object { $_ -notmatch '^linux_[A-Za-z0-9_.-]+$' }).Count) {
    throw 'Invalid Linux receipt archive'
}
& tar -xzf $receiptPath -C $PSScriptRoot
if ($LASTEXITCODE -ne 0) { throw 'Linux receipt extraction failed' }

$gateReceipt = "linux_${mode}_gate.exit"
$expectedJson = if ($OverdriveOnly) { @('linux_overdrive.json') } else {
    @('linux_qual.json','linux_def_qual.json','linux_overdrive.json')
}
if ($gateReceipt -notin $entries -or (Get-Content "$PSScriptRoot/$gateReceipt").Trim() -ne '0') {
    throw "Linux $mode harness failed. Inspect the transferred gate log."
}
foreach ($name in $expectedJson) {
    if ($name -notin $entries -or (Get-Item -LiteralPath "$PSScriptRoot/$name").Length -eq 0) {
        throw "Missing Linux receipt $name"
    }
    Get-Content "$PSScriptRoot/$name" -Raw | ConvertFrom-Json | Out-Null
}
