#Requires -Version 7.0
param(
    [string]$PortableDir = (Join-Path $PSScriptRoot '../evidence/w5/portable_stage'),
    [string]$OutJson = (Join-Path $PSScriptRoot '../evidence/w7/g4_portable_extreme_path.json'),
    [string]$Dumpbin = 'E:\Program Files\VSC\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\dumpbin.exe',
    [string]$FixedWebView2Dir,
    [switch]$NetworkDisconnected
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$w7 = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../evidence/w7'))
$scratch = Join-Path $w7 '_tmp_stage'
$install = Join-Path $scratch '测试 目录\Gaseq RS 便携版'
$exe = Join-Path $install 'gaseq-desktop.exe'
$launcherLayout = $false
$profileRoot = Join-Path $env:TEMP 'gaseq-g4-wv2'
$run = [Guid]::NewGuid().ToString('N')
$profile = Join-Path $profileRoot $run
$OutJson = [IO.Path]::GetFullPath($OutJson)
$raw = Join-Path ([IO.Path]::GetDirectoryName($OutJson)) "portable_run_$run"
$system32 = Join-Path $env:SystemRoot 'System32'
$receipt = [ordered]@{
    schema = 'gaseq.g4.portable.v1'; status = 'FAIL'; run_id = $run
    installation = $install; input = $PortableDir; artifacts = $raw
    webview2 = $null; tests = [ordered]@{}; write_delta = $null; errors = @()
    network_disconnected_operator_attestation = [bool]$NetworkDisconnected
    webview_network_mode = 'Loopback dead proxy and Chromium background networking disabled'
}
$ownedScratch = $false
$ownedProfile = $false
$before = $null
$originalAcl = $null

function Is-Under([string]$Path, [string]$Root) {
    return $Path.StartsWith($Root.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}

function Snapshot([string]$Path) {
    $items = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach ($item in @(Get-Item -LiteralPath $Path) + @(Get-ChildItem -LiteralPath $Path -Force -Recurse)) {
        $relative = [IO.Path]::GetRelativePath($Path, $item.FullName)
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Reparse point in snapshot $relative"
        }
        $items.Add($relative, [ordered]@{
            path = $relative
            kind = if ($item.PSIsContainer) { 'directory' } else { 'file' }
            size = if ($item.PSIsContainer) { $null } else { $item.Length }
            sha256 = if ($item.PSIsContainer) { $null } else { (Get-FileHash -LiteralPath $item.FullName).Hash }
            modified_utc = $item.LastWriteTimeUtc.ToString('o')
            attributes = $item.Attributes.ToString()
        })
    }
    return ,$items
}

function Read-WebView2 {
    $client = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    $keys = @(
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$client",
        "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$client",
        "HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$client"
    )
    $detected = @(foreach ($key in $keys) {
        $version = Get-ItemPropertyValue -LiteralPath $key -Name pv -ErrorAction SilentlyContinue
        $parsed = $null
        [ordered]@{
            key = $key; pv = $version
            valid = [version]::TryParse([string]$version, [ref]$parsed) -and $parsed -gt [version]'0.0.0.0'
        }
    })
    return [ordered]@{ registry = $detected; mode = 'missing'; version = $null }
}

function Run-Desktop([string]$Tag, [string]$Action) {
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    $psi.UseShellExecute = $false
    $psi.WorkingDirectory = $raw
    $psi.EnvironmentVariables.Clear()
    foreach ($key in 'SystemRoot','WINDIR','USERPROFILE','LOCALAPPDATA','APPDATA','TEMP','TMP') {
        $value = [Environment]::GetEnvironmentVariable($key)
        if ($value) { $psi.EnvironmentVariables[$key] = $value }
    }
    $psi.EnvironmentVariables['PATH'] = if ($launcherLayout) { $system32 } else { "$system32;$install" }
    $psi.EnvironmentVariables['GASEQ_LAUNCHER_NO_DIALOG'] = '1'
    $psi.EnvironmentVariables['GASEQ_LAUNCHER_DIAG_FILE'] = Join-Path $raw "$Tag.launcher.log"
    $psi.EnvironmentVariables['GASEQ_WEBVIEW_DATA'] = $profile
    $psi.EnvironmentVariables['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] =
        '--proxy-server=http://127.0.0.1:1 --disable-background-networking'
    if ($FixedWebView2Dir) { $psi.EnvironmentVariables['WEBVIEW2_BROWSER_EXECUTABLE_FOLDER'] = $FixedWebView2Dir }
    foreach ($arg in '--evidence',"--evidence-dir=$raw","--tag=$Tag",'--auto-exit-ms=10000',$Action) {
        $psi.ArgumentList.Add($arg)
    }
    $p = [Diagnostics.Process]::Start($psi)
    $modules = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::OrdinalIgnoreCase)
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    $desktop = if ($launcherLayout) { $null } else { $p }
    try {
        while (!$p.HasExited -and [DateTime]::UtcNow -lt $deadline) {
            if ($null -eq $desktop) {
                $child = Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p.Id) AND Name = 'gaseq-desktop.exe'" |
                    Select-Object -First 1
                if ($child) {
                    $desktop = Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue
                }
            }
            if ($null -eq $desktop) { Start-Sleep -Milliseconds 100; continue }
            $desktop.Refresh()
            try {
                foreach ($m in $desktop.Modules) {
                    $modules[$m.FileName] = [ordered]@{ ModuleName = $m.ModuleName; FileName = $m.FileName }
                }
            } catch [InvalidOperationException] {
                if (!$desktop.HasExited) { throw }
            }
            Start-Sleep -Milliseconds 100
        }
        if (!$p.HasExited) { $p.Kill($true); $p.WaitForExit(); throw "$Tag exceeded timeout" }
        if ($p.ExitCode -ne 0) { throw "$Tag exit code $($p.ExitCode)" }
    } finally {
        if (!$p.HasExited) { $p.Kill($true); $p.WaitForExit() }
        if ($launcherLayout -and $null -ne $desktop) { $desktop.Dispose() }
        $p.Dispose()
    }
    return @($modules.Values)
}

try {
    $source = (Resolve-Path -LiteralPath $PortableDir).Path
    $launcherLayout = Test-Path -LiteralPath (Join-Path $source 'Gaseq-RS.exe') -PathType Leaf
    $requiredFiles = @('data/catalogs/nasa21_gas.yaml','data/catalogs/nasa22_gas_he.yaml')
    if ($launcherLayout) {
        $exe = Join-Path $install 'Gaseq-RS.exe'
        $requiredFiles += @('Gaseq-RS.exe','bin/gaseq-desktop.exe','bin/cantera_shared.dll',
            'data/catalogs/c3mech_v420/c3mech_v420_clean.dat')
    } else {
        $requiredFiles += @('gaseq-desktop.exe','cantera_shared.dll')
    }
    $receipt.launcher_layout = $launcherLayout
    foreach ($required in $requiredFiles) {
        if (!(Test-Path -LiteralPath (Join-Path $source $required) -PathType Leaf)) {
            throw "Portable payload missing $required"
        }
    }
    if ((Is-Under $OutJson $scratch) -or (Is-Under $OutJson $source)) { throw 'Receipt must be outside the installation trees' }
    $null = Snapshot $source
    $receipt.webview2 = Read-WebView2
    $evergreen = @($receipt.webview2.registry | Where-Object { $_.valid })
    if ($FixedWebView2Dir) {
        $FixedWebView2Dir = (Resolve-Path -LiteralPath $FixedWebView2Dir).Path
        $webviewExe = Get-Item -LiteralPath (Join-Path $FixedWebView2Dir 'msedgewebview2.exe')
        $sig = Get-AuthenticodeSignature -FilePath $webviewExe.FullName
        if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
            throw 'Fixed WebView2 executable failed Microsoft signature verification'
        }
        $receipt.webview2.mode = 'Fixed Version'
        $receipt.webview2.version = $webviewExe.VersionInfo.ProductVersion
        $receipt.webview2.fixed_exe_sha256 = (Get-FileHash -LiteralPath $webviewExe.FullName).Hash
    } elseif ($evergreen.Count) {
        $receipt.webview2.mode = 'Evergreen'
        $receipt.webview2.version = $evergreen[0].pv
    } else { throw 'WebView2 is missing. Supply an extracted x64 runtime via -FixedWebView2Dir.' }
    New-Item -ItemType Directory -Path $scratch -ErrorAction Stop | Out-Null
    $ownedScratch = $true
    New-Item -ItemType Directory -Path (Split-Path -Parent $install) -Force | Out-Null
    Copy-Item -LiteralPath $source -Destination $install -Recurse
    New-Item -ItemType Directory -Path $raw,$profile -Force | Out-Null
    $ownedProfile = $true
    $receipt.exe_sha256 = (Get-FileHash -LiteralPath $exe).Hash
    $attrib = Join-Path $system32 'attrib.exe'
    & $attrib +R "$install\*" /S /D
    if ($LASTEXITCODE -ne 0) { throw 'Recursive attrib +R failed' }
    & $attrib +R $install
    if ($LASTEXITCODE -ne 0) { throw 'Root attrib +R failed' }
    $originalAcl = Get-Acl -LiteralPath $install
    $deny = Get-Acl -LiteralPath $install
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $rights = [Security.AccessControl.FileSystemRights]'Write, Delete, DeleteSubdirectoriesAndFiles'
    $rule = [Security.AccessControl.FileSystemAccessRule]::new(
        $sid, $rights, 'ContainerInherit, ObjectInherit', 'None', 'Deny'
    )
    $deny.AddAccessRule($rule)
    Set-Acl -LiteralPath $install -AclObject $deny
    $before = Snapshot $install
    foreach ($item in $before.Values) {
        if ($item.attributes -notmatch '\bReadOnly\b') { throw "Read-only attribute missing on $($item.path)" }
    }
    try {
        [IO.File]::WriteAllText((Join-Path $install '__write_probe__'), 'probe')
        throw 'Read-only ACL permitted file creation'
    } catch [UnauthorizedAccessException] { $receipt.tests.read_only_acl = $true }
    $before.Values | Sort-Object path | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$raw/install_before.json"

    $bins = @(Get-ChildItem -LiteralPath $install -Recurse -File | Where-Object { $_.Extension -in '.exe','.dll' })
    $binScan = @(foreach ($bin in $bins) {
        $report = @(& $Dumpbin /nologo /dependents $bin.FullName 2>&1)
        if ($LASTEXITCODE -ne 0 -or ($report -join ' ') -match 'fatal error|cannot open') {
            throw "dumpbin failed on $($bin.Name)"
        }
        $debug = @($report | Select-String -Pattern '(?i)\b(?:ucrtbased|vcruntime\d+(?:_\d+)?d|msvcp\d+(?:_[\w]+)?d|msvcr\d+d|concrt\d+d|vcomp\d+d|msvcp_win[d])\.dll\b')
        [ordered]@{ image = [IO.Path]::GetRelativePath($install, $bin.FullName); output = @($report -as [string[]]); debug_crt = @($debug | ForEach-Object { $_.Line }) }
    })
    $binScan | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$raw/dumpbin_dependents.json"
    $receipt.debug_crt_count = @($binScan | ForEach-Object { $_.debug_crt }).Count
    $receipt.tests.debug_crt = $receipt.debug_crt_count -eq 0
    $receipt.dll_count = @($bins | Where-Object Extension -eq '.dll').Count

    $ioModules = Run-Desktop 'g4_extreme' '--verify-io'
    $sweepModules = Run-Desktop 'g4_extreme_sweep' '--action=sweep_b05'
    $allModules = @($ioModules + $sweepModules | Sort-Object -Property { $_.FileName } -Unique)
    $dlls = @($allModules | Where-Object { $_.ModuleName -like '*.dll' })
    $privateNames = @($bins | Where-Object Extension -eq '.dll' | ForEach-Object Name)
    $winSxs = Join-Path $env:SystemRoot 'WinSxS'
    $runtimeRoots = if ($FixedWebView2Dir) { @($FixedWebView2Dir) } else {
        $programX86 = (Get-Item 'Env:ProgramFiles(x86)' -ErrorAction SilentlyContinue).Value
        foreach ($entry in $evergreen) {
            $runtimeHome = if ($entry.key.StartsWith('HKCU:')) { $env:LOCALAPPDATA } else { $programX86 }
            if ($runtimeHome) { Join-Path $runtimeHome "Microsoft\EdgeWebView\Application\$($entry.pv)" }
        }
    }
    $systemPrerequisites = @($dlls | Where-Object {
        $path = $_.FileName
        ($_.ModuleName -eq 'COMCTL32.dll' -and (Is-Under $_.FileName $winSxs)) -or
        ($_.ModuleName -eq 'EmbeddedBrowserWebView.dll' -and (@($runtimeRoots | Where-Object { Is-Under $path $_ }).Count -gt 0))
    })
    foreach ($module in $systemPrerequisites) {
        $signature = Get-AuthenticodeSignature -FilePath $module.FileName
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
            throw "Unverified Windows/WebView2 prerequisite $($module.FileName)"
        }
    }
    $receipt.external_system_prerequisites = $systemPrerequisites
    $prereqPaths = @($systemPrerequisites | ForEach-Object { $_.FileName })
    $external = @($dlls | Where-Object {
        !(Is-Under $_.FileName $install) -and $_.FileName -notin $prereqPaths -and
        (!(Is-Under $_.FileName $system32) -or
            ($_.ModuleName -in $privateNames -and $_.ModuleName -notlike 'api-ms-win-*'))
    })
    $private = @($dlls | Where-Object { Is-Under $_.FileName $install })
    $allModules | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$raw/loaded_native_modules.json"
    $receipt.private_modules_loaded = $private.Count
    $receipt.external_native_modules = $external
    $receipt.conda_native_modules = @($dlls | Where-Object FileName -Match '(?i)\\(?:conda[^\\]*|envs)\\').Count
    $receipt.tests.native_modules = $external.Count -eq 0 -and $receipt.conda_native_modules -eq 0 -and
        'cantera_shared.dll' -in @($private | ForEach-Object { $_.ModuleName })

    $matrix = Get-Content -LiteralPath "$raw/verify_live_matrix.json" -Raw | ConvertFrom-Json -AsHashtable
    $checks = $receipt.tests
    $checks.b05_hp = $matrix.b05_hp.ok -eq $true -and [Math]::Abs([double]$matrix.b05_hp.t2_k - 2224.7843) -lt 0.0001
    $checks.sv_cr10 = $matrix.sv_cr10_frozen.ok -eq $true -and $matrix.sv_cr10_eq.ok -eq $true -and
        [Math]::Abs([double]$matrix.sv_cr10_frozen.t2_k - 687.1493) -lt 0.01 -and
        [Math]::Abs([double]$matrix.sv_cr10_eq.t2_k - 685.8919) -lt 0.01 -and
        [Math]::Abs([double]$matrix.sv_cr10_frozen.p2_bar - 23.0471) -lt 0.001 -and
        [Math]::Abs([double]$matrix.sv_cr10_eq.p2_bar - 23.0049) -lt 0.001
    $checks.r_from_p = $matrix.r_from_p_sp.ok -eq $true -and
        [Math]::Abs([double]$matrix.r_from_p_sp.t1_k - 2224.7843) -lt 0.0001 -and
        [Math]::Abs([double]$matrix.r_from_p_sp.t2_k - 1993.1137) -lt 0.01 -and
        [Math]::Abs([double]$matrix.r_from_p_sp.p2_bar - 0.5) -lt 0.000001
    $projectPath = "$raw/verify_b05.gaseq.json"
    $opened = $matrix.open_match
    $reopened = $matrix.open_mismatch
    $schemaVersion = $opened.schema_version
    $checks.roundtrip = $matrix.save.ok -eq $true -and $opened.ok -eq $true -and
        (($launcherLayout -and $schemaVersion -eq '2.0') -or (!$launcherLayout -and $schemaVersion -in @('1.0', '2.0'))) -and $opened.has_snapshot -eq $true -and
        (Test-Path -LiteralPath $projectPath -PathType Leaf)
    if ($schemaVersion -eq '2.0' -and $checks.roundtrip) {
        $saved = Get-Content -LiteralPath $projectPath -Raw | ConvertFrom-Json -AsHashtable
        $checks.roundtrip = $saved.schema_version -eq '2.0' -and
            $saved.catalog_hash -cmatch '^[a-f0-9]{64}$' -and
            $saved.catalog_provenance.merged_catalog_hash -ceq $saved.catalog_hash -and
            $null -ne $saved.result_snapshot -and
            $saved.native_catalog_hash -cmatch '^[a-f0-9]{64}$' -and
            $opened.catalog_hash -ceq $saved.native_catalog_hash -and
            $opened.active_catalog -ceq $saved.catalog_id
    }
    if ($schemaVersion -eq '2.0') {
        # Compare the complete restored project view, including its snapshot presence.
        $checks.data_mismatch = $checks.roundtrip -and $reopened.ok -eq $true -and
            (ConvertTo-Json -InputObject $reopened -Depth 20 -Compress) -ceq
            (ConvertTo-Json -InputObject $opened -Depth 20 -Compress)
    } else {
        $checks.data_mismatch = $reopened.ok -eq $false -and $reopened.error_kind -eq 'DataMismatch'
    }
    $receipt.project_schema_version = $schemaVersion
    $checks.farkas = $matrix.infeasible_farkas.ok -eq $false -and $matrix.infeasible_farkas.error_kind -eq 'Infeasible' -and
        $matrix.infeasible_farkas.has_farkas -eq $true -and
        $matrix.infeasible_farkas.farkas.inventory_dot -eq '-1/1000' -and
        $matrix.infeasible_farkas.farkas.total_columns -eq 15
    $sweep = (Get-Content -LiteralPath "$raw/metrics_g4_extreme_sweep.json" -Raw | ConvertFrom-Json -AsHashtable).sweep
    $checks.sweep = $sweep.requested -eq 25 -and $sweep.succeeded -eq 25 -and $sweep.failed -eq 0 -and
        $sweep.backend_version -eq '3.2.0' -and (Test-Path -LiteralPath "$raw/desktop_sweep_live.svg" -PathType Leaf) -and
        (Test-Path -LiteralPath "$raw/desktop_sweep_live_2400x1600.png" -PathType Leaf)
    $receipt.b05_hp_k = $matrix.b05_hp.t2_k
    $receipt.sweep = $sweep
    $receipt.clean_environment_path = if ($launcherLayout) { $system32 } else { "$system32;$install" }
} catch {
    $receipt.errors += $_.ToString() + ' ' + $_.ScriptStackTrace
} finally {
    if ($null -ne $before) {
        try {
            $after = Snapshot $install
            $after.Values | Sort-Object path | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$raw/install_after.json"
            $created = @($after.Keys | Where-Object { !$before.ContainsKey($_) })
            $deleted = @($before.Keys | Where-Object { !$after.ContainsKey($_) })
            $modified = @($after.Keys | Where-Object {
                $before.ContainsKey($_) -and
                (ConvertTo-Json -Compress -InputObject $before[$_]) -cne (ConvertTo-Json -Compress -InputObject $after[$_])
            })
            $receipt.write_delta = [ordered]@{ created = $created; modified = $modified; deleted = $deleted }
            $receipt.tests.zero_writes = ($created.Count + $modified.Count + $deleted.Count) -eq 0
        } catch { $receipt.errors += "Snapshot: $_" }
    }
    try {
        if ($null -ne $originalAcl) { Set-Acl -LiteralPath $install -AclObject $originalAcl }
        if ($ownedScratch) {
            if (!(Is-Under $scratch $w7) -or (Split-Path -Leaf $scratch) -ne '_tmp_stage') { throw 'Unsafe scratch path' }
            if (Test-Path -LiteralPath $install) {
                & $attrib -R $install
                & $attrib -R "$install\*" /S /D
            }
            Remove-Item -LiteralPath $scratch -Recurse -Force
        }
        if ($ownedProfile) {
            if (!(Is-Under $profile $profileRoot) -or (Split-Path -Leaf $profile) -ne $run) { throw 'Unsafe profile path' }
            Remove-Item -LiteralPath $profile -Recurse -Force
        }
    } catch { $receipt.errors += "Cleanup: $_" }
    if ($receipt.errors.Count -eq 0 -and @($receipt.tests.Values | Where-Object { $_ -ne $true }).Count -eq 0) {
        $receipt.status = 'PASS'
    }
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($OutJson))
    $receipt | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $OutJson -Encoding utf8
}
if ($receipt.status -ne 'PASS') { throw "G4 portable failed. See $OutJson" }
Write-Output "G4 portable PASS. Receipt $OutJson"