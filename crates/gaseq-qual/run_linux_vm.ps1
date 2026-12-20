$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$outDir = Join-Path $root 'evidence/w7'
$sourcePath = Join-Path $outDir '_linux_source.tar.gz'
$receiptPath = Join-Path $outDir '_linux_receipts.tar.gz'
$files = @('Cargo.toml', 'Cargo.lock', 'data/catalogs', 'evidence/w1/ref_cards/C_subset_counterexamples.json',
    'crates/gaseq-app', 'crates/gaseq-backend-cantera', 'crates/gaseq-domain', 'crates/gaseq-shell',
    'crates/gaseq-view-model', 'crates/gaseq-qual/qual.rs', 'crates/gaseq-qual/leak.rs', 'scripts/verify_g4_linux.sh')
& tar -czf $sourcePath -C $root @files
if ($LASTEXITCODE -ne 0) { throw 'Source archive failed' }
$remote = 'cd /home/wd/gaseq-rs-w1 && unshare -Urnm bash -c ''set -eu; mount -t tmpfs -o size=1500m tmpfs tmp; mkdir tmp/source tmp/out; tar xzf - -C tmp/source; rc=0; bash tmp/source/scripts/verify_g4_linux.sh tmp/source "$PWD" "$PWD/tmp/out" >tmp/out/linux_gate.log 2>&1 || rc=$?; printf "%s\n" "$rc" >tmp/out/linux_gate.exit; cd tmp/out; tar -czf - linux_*'''
$start = [Diagnostics.ProcessStartInfo]::new('ssh.exe')
$start.UseShellExecute = $false
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
foreach ($arg in '-o','BatchMode=yes','wd@192.168.137.128',$remote) { $start.ArgumentList.Add($arg) }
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
& tar -xzf $receiptPath -C $outDir
if ($LASTEXITCODE -ne 0) { throw 'Linux receipt extraction failed' }
if ((Get-Content "$outDir/linux_gate.exit").Trim() -ne '0') { throw 'Linux gate failed. Inspect W7 receipts.' }
