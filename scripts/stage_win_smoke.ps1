[CmdletBinding()]
param(
    [string]$Prefix = 'E:\gaseq-rust\envs\ct32-win',
    [string]$Exe,
    [string]$Dumpbin = 'dumpbin.exe',
    [string]$Staging,
    [string]$ExpectedGitCommit,
    [string]$SourceManifest,
    [string]$Evidence
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Split-Path -Parent $PSScriptRoot
if (!$Evidence) { $Evidence = Join-Path $root 'evidence/w1' }
if (!$Exe) { $Exe = Join-Path $root 'target/release/gaseq-smoke.exe' }
if (!$Staging) { $Staging = Join-Path $Evidence 'staging_smoke' }
$Evidence = [IO.Path]::GetFullPath($Evidence)
$Staging = [IO.Path]::GetFullPath($Staging)
[void][IO.Directory]::CreateDirectory($Evidence)
$scanLog = Join-Path $Evidence 'staging_dumpbin.log'
$receiptPath = Join-Path $Evidence 'offline_smoke_receipt.json'
if (Test-Path -LiteralPath $receiptPath) { throw "choose a fresh evidence directory or archive $receiptPath" }
if (Test-Path -LiteralPath $Staging) {
    $item = Get-Item -LiteralPath $Staging -Force
    if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        @(Get-ChildItem -LiteralPath $Staging -Force).Count) {
        throw "staging must be an empty, ordinary directory: $Staging"
    }
} else {
    [void][IO.Directory]::CreateDirectory($Staging)
}
Set-Content -LiteralPath $scanLog -Value "scan started $([DateTime]::UtcNow.ToString('o'))" -Encoding utf8
$receipt = [ordered]@{
    started_utc = [DateTime]::UtcNow.ToString('o')
    staging = $Staging
    exe = $Exe
    prefix = $Prefix
    scanner = $null
    staged_files = @()
    system_imports = @()
    dependency_edges = @()
    loaded_modules = @()
    environment = @{}
    expected_git_commit = $ExpectedGitCommit
    runtime_provenance = $null
    sdk_dll_sha256 = $null
    stdout = ''
    stderr = ''
    exit_code = $null
    status = 'FAIL'
    failure = $null
}
$process = $null
$stderrTask = $null
$system = Join-Path $env:WINDIR 'System32'
$windows = (Get-Item -LiteralPath $env:WINDIR).FullName
$platformDlls = @(
    'advapi32.dll','bcrypt.dll','bcryptprimitives.dll','cabinet.dll','cfgmgr32.dll','combase.dll',
    'crypt32.dll','cryptbase.dll','cryptsp.dll','dbgeng.dll','dbghelp.dll','dnsapi.dll','gdi32.dll','imagehlp.dll',
    'iphlpapi.dll','kernel32.dll','kernelbase.dll','msasn1.dll','msvcrt.dll','ncrypt.dll',
    'netapi32.dll','normaliz.dll','ntdll.dll','ole32.dll','oleaut32.dll','powrprof.dll','psapi.dll',
    'rpcrt4.dll','secur32.dll','setupapi.dll','shell32.dll','shlwapi.dll','ucrtbase.dll',
    'user32.dll','userenv.dll','version.dll','winhttp.dll','winmm.dll','wldap32.dll','ws2_32.dll'
)
$vcRuntime = '^(?:vcruntime\d+(?:_\d+)?|msvcp\d+(?:_[a-z0-9]+)?|concrt\d+|vcomp\d+)\.dll$'
$debugRuntime = '^(?:vcruntime\d+(?:_\d+)?d|msvcp\d+(?:_\d+)?d|ucrtbased|concrt\d+d)\.dll$'
$seen = @{}
$pending = [Collections.Generic.Queue[string]]::new()

function Invoke-Pe {
    param([string]$Option, [string]$Path)
    Add-Content -LiteralPath $scanLog -Value "> $($receipt.scanner) $Option $Path"
    $raw = @(& $receipt.scanner $Option $Path 2>&1)
    $code = $LASTEXITCODE
    $raw | Out-String -Stream | Add-Content -LiteralPath $scanLog
    Add-Content -LiteralPath $scanLog -Value "exit_code=$code"
    if ($code -ne 0) { throw "dumpbin $Option exited $code on $Path" }
    $raw | ForEach-Object { $_.ToString() }
}

function Get-Sha([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Add-Staged([string]$Source) {
    $file = Get-Item -LiteralPath $Source
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "expected an ordinary file: $Source"
    }
    $hash = Get-Sha $file.FullName
    if ($seen.ContainsKey($file.Name)) {
        if ($seen[$file.Name].sha256 -ne $hash) { throw "different hashes for $($file.Name)" }
        return
    }
    $headers = Invoke-Pe '/headers' $file.FullName
    if (!($headers -match '^\s*8664 machine \(x64\)')) { throw "non-x64 PE: $Source" }
    $destination = Join-Path $Staging $file.Name
    Copy-Item -LiteralPath $file.FullName -Destination $destination
    if ((Get-Sha $destination) -ne $hash) { throw "copy hash mismatch: $destination" }
    $item = [ordered]@{ name = $file.Name; source = $file.FullName; path = $destination; sha256 = $hash }
    $seen[$file.Name] = $item
    $receipt.staged_files += $item
    $pending.Enqueue($destination)
}

try {
    $receipt.scanner = (Get-Command $Dumpbin -CommandType Application).Source
    $Exe = (Get-Item -LiteralPath $Exe).FullName
    $receipt.exe = $Exe
    $Prefix = (Resolve-Path -LiteralPath $Prefix).Path
    $sources = @((Split-Path -Parent $Exe), (Join-Path $Prefix 'Library/bin'), (Join-Path $Prefix 'bin'))
    $receipt.sdk_dll_sha256 = Get-Sha (Join-Path $Prefix 'Library/bin/cantera_shared.dll')
    Add-Staged $Exe
    while ($pending.Count) {
        $path = $pending.Dequeue()
        $lines = Invoke-Pe '/dependents' $path
        $depends = @($lines | ForEach-Object {
            if ($_ -match '^\s+([a-zA-Z0-9_.+-]+\.dll)\s*$') { $Matches[1].ToLowerInvariant() }
        } | Sort-Object -Unique)
        foreach ($dll in $depends) {
            $receipt.dependency_edges += @{ image = (Split-Path -Leaf $path); dependency = $dll }
            if ($dll -match $debugRuntime) { throw "debug runtime dependency: $dll" }
            if ($dll -match '^(api|ext)-ms-win-[a-z0-9-]+\.dll$') {
                $receipt.system_imports += @{ name = $dll; source = 'Windows API-set contract' }
                continue
            }
            if ($dll -in $platformDlls -or $dll -match $vcRuntime) {
                $systemFile = Join-Path $system $dll
                if (!(Test-Path -LiteralPath $systemFile -PathType Leaf)) { throw "required System32 file missing: $dll" }
                $receipt.system_imports += @{
                    name = $dll; source = $systemFile; sha256 = (Get-Sha $systemFile)
                    category = $(if ($dll -match $vcRuntime) { 'host VC runtime' } else { 'Windows' })
                }
                continue
            }
            $candidates = @($sources | ForEach-Object {
                $candidate = Join-Path $_ $dll
                if (Test-Path -LiteralPath $candidate -PathType Leaf) { $candidate }
            })
            if (!$candidates.Count) { throw "unresolved private dependency $dll of $path" }
            foreach ($candidate in $candidates) { Add-Staged $candidate }
        }
    }
    if (!$seen.ContainsKey('cantera_shared.dll') -or
        $seen['cantera_shared.dll'].sha256 -ne $receipt.sdk_dll_sha256) {
        throw 'staged Cantera does not match the specified SDK'
    }
    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $Staging (Split-Path -Leaf $Exe)))
    $start.Arguments = '--await-module-audit'
    $start.WorkingDirectory = $Staging
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $start.StandardErrorEncoding = [Text.Encoding]::UTF8
    $start.EnvironmentVariables.Clear()
    $start.EnvironmentVariables['SystemRoot'] = $windows
    $start.EnvironmentVariables['WINDIR'] = $windows
    $start.EnvironmentVariables['PATH'] = "$system;$windows"
    $receipt.environment = @{
        PATH = $start.EnvironmentVariables['PATH']; SystemRoot = $windows; WINDIR = $windows
        CANTERA_PREFIX = $null; CONDA_PREFIX = $null; CANTERA_DATA = $null; cwd = $Staging
    }
    $process = [Diagnostics.Process]::Start($start)
    $stderrTask = $process.StandardError.ReadToEndAsync()
    $read = $process.StandardOutput.ReadLineAsync()
    if (!$read.Wait(30000)) { throw 'timeout waiting for smoke JSON' }
    $receipt.stdout = $read.GetAwaiter().GetResult()
    if (!$receipt.stdout) { throw 'smoke program emitted no JSON' }
    $result = ConvertFrom-Json -InputObject $receipt.stdout
    foreach ($module in $process.Modules) {
        $file = $module.FileName
        $name = $module.ModuleName
        if ($name -match $debugRuntime) { throw "loaded debug CRT: $file" }
        $hash = Get-Sha $file
        $receipt.loaded_modules += @{ name = $name; path = $file; sha256 = $hash }
        if ($seen.ContainsKey($name)) {
            if ($file -ne $seen[$name].path -or $hash -ne $seen[$name].sha256) {
                throw "loaded private module identity mismatch: $file"
            }
        } elseif (!(Split-Path -Parent $file).Equals($system, [StringComparison]::OrdinalIgnoreCase)) {
            throw "unexpected module path: $file"
        }
    }
    if (!($receipt.loaded_modules | Where-Object name -eq 'cantera_shared.dll')) {
        throw 'Cantera missing from live process modules'
    }
    $process.StandardInput.WriteLine('continue')
    $process.StandardInput.Close()
    $remaining = $process.StandardOutput.ReadToEndAsync()
    if (!$process.WaitForExit(30000)) { throw 'smoke process failed to exit' }
    $receipt.exit_code = $process.ExitCode
    $receipt.stderr = $stderrTask.GetAwaiter().GetResult()
    if ($remaining.GetAwaiter().GetResult()) { throw 'unexpected additional stdout' }
    if ($receipt.exit_code -ne 0 -or $receipt.stderr -or $result.status -ne 'pass' -or
        $result.cantera.version -ne '3.2.0' -or $result.create_destroy_cycles -ne 100 -or
        $result.invalid_bridge_input.kind -ne 'InvalidInput' -or
        $result.invalid_phase.kind -ne 'InvalidInput' -or $result.invalid_feed.kind -ne 'InvalidInput') {
        throw 'smoke output or process exit failed verification'
    }
    if ($result.cantera.git_commit -eq 'unknown') {
        if (!$SourceManifest) { throw 'unknown runtime Git identity requires the pinned source and package receipt' }
        $provenance = Get-Content -LiteralPath $SourceManifest -Raw | ConvertFrom-Json
        $runtime = @($provenance.sdk_files | Where-Object path -eq 'Library/bin/cantera_shared.dll')
        $source = $provenance.cantera_source_fallback
        if ($runtime.Count -ne 1 -or $runtime[0].sha256 -ne $receipt.sdk_dll_sha256 -or
            $source.archive_sha256 -ne 'f01e25e33f9d5e37db7ababe5af36b60caabff52dba04bb221d53e44735f60ec' -or
            $source.conda_runtime_archive_sha256 -ne '0cfe977dafd292b0ebce93e9263449564de8d70b3d579da1af20991d4e0da85a') {
            throw 'invalid source fallback receipt'
        }
        $receipt.runtime_provenance = @{ method = 'pinned Conda build recipe and source archive'; manifest = $SourceManifest
            manifest_sha256 = (Get-Sha $SourceManifest); upstream_release_commit = $source.upstream_release_commit }
    } elseif ($ExpectedGitCommit) {
        if ($ExpectedGitCommit -notmatch '^[0-9a-f]{40}$' -or
            $result.cantera.git_commit -notmatch '^[0-9a-f]{7,40}$' -or
            !$ExpectedGitCommit.StartsWith($result.cantera.git_commit, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'runtime Git commit is not a prefix of the expected full commit'
        }
    }
    if (!$receipt.runtime_provenance -and !$ExpectedGitCommit) {
        throw 'provide the full verified Git commit for a runtime with embedded Git identity'
    }
    $receipt.status = 'PASS'
} catch {
    $receipt.failure = $_.Exception.Message
    throw
} finally {
    if ($process) {
        if (!$process.HasExited) {
            $process.Kill()
            $process.WaitForExit()
        }
        $receipt.exit_code = $process.ExitCode
        if ($stderrTask) { $receipt.stderr = $stderrTask.GetAwaiter().GetResult() }
        $process.Dispose()
    }
    $receipt.finished_utc = [DateTime]::UtcNow.ToString('o')
    $receipt | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $receiptPath -Encoding utf8
}
