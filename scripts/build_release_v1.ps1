#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$PortableDir = 'evidence/w10/portable_stage',
    [string]$Version = '1.0.1',
    [string]$OutDir = "release_dist_v$Version",
    [string]$DesktopExe = 'apps/gaseq-desktop/target/release/gaseq-desktop.exe',
    [string]$LauncherExe = 'apps/gaseq-launcher/target/release/Gaseq-RS.exe',
    [string]$Dumpbin = 'dumpbin.exe',
    [string]$AuditJson
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$PortableDir = [IO.Path]::GetFullPath($PortableDir, $repo)
$DesktopExe = [IO.Path]::GetFullPath($DesktopExe, $repo)
$LauncherExe = [IO.Path]::GetFullPath($LauncherExe, $repo)
$OutDir = [IO.Path]::GetFullPath($OutDir, $repo)
$baseName = "Gaseq-RS-v$Version-windows-x64"

$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source)
if (!$iscc) {
    $iscc = @("$([Environment]::GetEnvironmentVariable('ProgramFiles(x86)'))\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
}
$nsis = Get-Command makensis.exe -ErrorAction SilentlyContinue
if (!$iscc -and !$nsis) {
    throw 'Install Inno Setup 6 (recommended) or NSIS before packaging this release.'
}

$forbidden = @(Get-ChildItem -LiteralPath $repo -Recurse -Force -File -Filter 'burcat*')
if ($forbidden.Count) { throw "Forbidden files: $($forbidden.FullName -join ', ')" }

$debugPattern = '^(?:ucrtbased|(?:vcruntime|msvcp|msvcr|concrt|vcomp|mfc|mfcm)\d+(?:_[\w]+)?d)\.dll$'
$icon = Join-Path $repo 'apps/gaseq-desktop/icons/icon.ico'
$work = Join-Path ([IO.Path]::GetTempPath()) ('gaseq-release-' + [guid]::NewGuid().ToString('N'))
$package = Join-Path $work $baseName
$bin = Join-Path $package 'bin'
New-Item -ItemType Directory -Path $bin -Force | Out-Null

try {
    Copy-Item -LiteralPath $DesktopExe -Destination (Join-Path $bin 'gaseq-desktop.exe')
    Copy-Item -LiteralPath $LauncherExe -Destination (Join-Path $package 'Gaseq-RS.exe')
    $sourceDlls = @(Get-ChildItem -LiteralPath $PortableDir -File -Filter '*.dll')
    $removedStubs = @($sourceDlls | Where-Object Name -Like 'api-ms-win-*' | ForEach-Object Name)
    foreach ($dll in $sourceDlls | Where-Object Name -NotLike 'api-ms-win-*') {
        Copy-Item -LiteralPath $dll.FullName -Destination $bin
    }
    New-Item -ItemType Directory -Path (Join-Path $package 'data') | Out-Null
    Copy-Item -LiteralPath (Join-Path $repo 'data/catalogs') -Destination (Join-Path $package 'data') -Recurse
    # The desktop loads the quarantine during catalog restore, including NASA-only projects.
    & python -B (Join-Path $repo 'evidence/w10/w10_ui_v1/stage_quarantine.py') $repo $package
    if ($LASTEXITCODE -ne 0) { throw "C3Mech quarantine reconstruction failed (exit $LASTEXITCODE)" }
    foreach ($path in 'README.md','README.zh-CN.md','LICENSE','docs/THIRD_PARTY_NOTICES.md') {
        Copy-Item -LiteralPath (Join-Path $repo $path) -Destination $package
    }
    New-Item -ItemType Directory -Path (Join-Path $package 'docs') | Out-Null
    Copy-Item -LiteralPath (Join-Path $repo 'docs/screenshots') -Destination (Join-Path $package 'docs') -Recurse

    $required = @('bin/cantera_shared.dll','bin/MSVCP140.dll','bin/VCRUNTIME140.dll','bin/VCRUNTIME140_1.dll',
        'data/catalogs/nasa21_gas.yaml','data/catalogs/nasa22_gas_he.yaml')
    $required += @(@('c3mech_v420_clean.dat','c3mech_v420_manifest.json','c3mech_v420_quarantine.dat','c3mech_v420_quarantine.json',
        'CITATION.cff','LICENSE','USAGE_TERMS.md') | ForEach-Object { "data/catalogs/c3mech_v420/$_" })
    foreach ($path in $required) {
        if (!(Test-Path -LiteralPath (Join-Path $package $path) -PathType Leaf)) {
            throw "Required payload file missing: $path"
        }
    }

    $payloadDlls = @(Get-ChildItem -LiteralPath $bin -File -Filter '*.dll')
    $privateDlls = @($payloadDlls.Name)
    $system32 = Join-Path $env:SystemRoot 'System32'
    $launcherSystemDlls = @('KERNEL32.dll','KERNELBASE.dll','USER32.dll','ADVAPI32.dll',
        'SHELL32.dll','api-ms-win-core-synch-l1-2-0.dll','NTDLL.dll','BCRYPT.dll','BCRYPTPRIMITIVES.dll','WS2_32.dll','USERENV.dll')
    $images = @(Get-Item -LiteralPath (Join-Path $package 'Gaseq-RS.exe')) +
        @(Get-ChildItem -LiteralPath $bin -Recurse -File)
    $scan = @(foreach ($image in $images) {
        $report = @(& $Dumpbin /nologo /dependents $image.FullName 2>&1)
        if ($LASTEXITCODE -ne 0) { throw "dumpbin failed for $($image.FullName): $report" }
        $deps = @($report | ForEach-Object { ([string]$_).Trim() } |
            Where-Object { $_ -match '^[\w.-]+\.dll$' } | Sort-Object -Unique)
        $imports = @(foreach ($dep in $deps) {
            $systemImage = Get-Item -LiteralPath (Join-Path $system32 $dep) -ErrorAction SilentlyContinue
            $origin = if ($dep -match $debugPattern) { 'debug_crt' }
                elseif ($dep -in $privateDlls -and $image.DirectoryName -eq $bin) { 'bin' }
                elseif ($dep -match '^(api|ext)-ms-win-') { 'windows_api_set' }
                elseif ($systemImage -and $systemImage.VersionInfo.ProductName -match 'Windows' -and
                        $dep -notmatch '^(msvcp\d|msvcr\d|vcruntime|concrt|vcomp)') { 'system32' }
                else { 'missing' }
            [ordered]@{ name = $dep; origin = $origin }
        })
        [ordered]@{
            image = [IO.Path]::GetRelativePath($package, $image.FullName)
            bytes = $image.Length
            sha256 = (Get-FileHash -LiteralPath $image.FullName).Hash
            imports = $imports
            dumpbin = @($report | ForEach-Object { [string]$_ })
        }
    })
    $allImports = @($scan | ForEach-Object { $_.imports })
    $launcherImports = @($scan[0].imports | ForEach-Object { $_.name })
    $audit = [ordered]@{
        status = 'FAIL'
        binary_count = $scan.Count
        private_dll_count = $payloadDlls.Count
        dropped_stub_dlls = $removedStubs
        bundled_stub_count = @($privateDlls -like 'api-ms-win-*').Count
        debug_crt_count = @($allImports | Where-Object origin -eq debug_crt).Count +
            @($privateDlls -match $debugPattern).Count
        unresolved_imports = @($allImports | Where-Object origin -eq missing | ForEach-Object { $_.name } | Sort-Object -Unique)
        launcher_non_os_imports = @($launcherImports | Where-Object { $_ -notin $launcherSystemDlls })
        disallowed_files = @(Get-ChildItem -LiteralPath $package -Recurse -Force -File -Filter 'burcat*' | ForEach-Object FullName)
        binaries = $scan
    }
    if ($audit.bundled_stub_count -eq 0 -and $audit.debug_crt_count -eq 0 -and
        $audit.unresolved_imports.Count -eq 0 -and $audit.launcher_non_os_imports.Count -eq 0 -and
        $audit.disallowed_files.Count -eq 0 -and $launcherImports.Count -gt 0) {
        $audit.status = 'PASS'
    }
    if ($AuditJson) { $audit | ConvertTo-Json -Depth 9 | Set-Content -LiteralPath $AuditJson -Encoding utf8 }
    if ($audit.status -ne 'PASS') {
        throw ("DLL audit failed: " + ([pscustomobject]$audit | Select-Object status,debug_crt_count,unresolved_imports,launcher_non_os_imports | ConvertTo-Json -Compress))
    }

    # Keep the audited dependency declarations and omit platform entries absent from this payload.
    $sbom = Get-Content -LiteralPath (Join-Path $repo 'docs/sbom.spdx.json') -Raw | ConvertFrom-Json -AsHashtable
    $removed = @($sbom.packages | Where-Object {
        $_.SPDXID -like 'SPDXRef-Linux*' -or
        ($_.SPDXID -like 'SPDXRef-WindowsDll-*' -and $_.name -notin $privateDlls)
    } | ForEach-Object { $_.SPDXID })
    $sbom.packages = @($sbom.packages | Where-Object { $_.SPDXID -notin $removed })
    $sbom.relationships = @($sbom.relationships | Where-Object {
        $_.spdxElementId -notin $removed -and $_.relatedSpdxElement -notin $removed
    })
    foreach ($dll in $payloadDlls) {
        $entry = @($sbom.packages | Where-Object { $_.SPDXID -like 'SPDXRef-WindowsDll-*' -and $_.name -eq $dll.Name })
        $hash = (Get-FileHash -LiteralPath $dll.FullName).Hash
        if ($entry.Count -ne 1 -or $hash -notin @($entry[0].checksums | Where-Object algorithm -eq SHA256 | ForEach-Object checksumValue)) {
            throw "Missing or mismatched SBOM record for $($dll.Name)"
        }
    }
    foreach ($image in $scan | Where-Object image -Like '*.exe') {
        $id = 'SPDXRef-App-' + [IO.Path]::GetFileNameWithoutExtension($image.image)
        $sbom.packages += [ordered]@{
            name = [IO.Path]::GetFileName($image.image); SPDXID = $id; versionInfo = $Version
            downloadLocation = 'NOASSERTION'; filesAnalyzed = $false
            licenseDeclared = 'BSD-3-Clause'; licenseConcluded = 'NOASSERTION'; copyrightText = 'NOASSERTION'
            checksums = @([ordered]@{ algorithm = 'SHA256'; checksumValue = $image.sha256.ToLowerInvariant() })
        }
        $sbom.relationships += [ordered]@{
            spdxElementId = 'SPDXRef-DOCUMENT'; relationshipType = 'DESCRIBES'; relatedSpdxElement = $id
        }
    }
    $sbom.name = "Gaseq-RS v$Version Windows x64 release inventory"
    $sbom.documentNamespace = "https://spdx.org/spdxdocs/gaseq-rs-v$Version-windows-x64-$([guid]::NewGuid())"
    $sbom.creationInfo.created = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
    $sbom.creationInfo.creators += 'Tool: scripts/build_release_v1.ps1'
    $sbom | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath (Join-Path $package 'sbom.spdx.json') -Encoding utf8

    $zipName = "$baseName-portable.zip"
    $setupName = "$baseName-setup.exe"
    $zip = Join-Path $work $zipName
    $setup = Join-Path $work $setupName
    [IO.Compression.ZipFile]::CreateFromDirectory($package, $zip, 'Optimal', $true)

    $chinese = $null
    if ($iscc) {
        $backend = 'inno_setup'
        $innoLanguages = Join-Path (Split-Path -Parent $iscc) 'Languages'
        $chinese = Get-ChildItem -LiteralPath $innoLanguages -File -Filter '*.isl' -ErrorAction SilentlyContinue |
            Where-Object BaseName -Match '^(ChineseSimplified|SimplifiedChinese|ChineseSimp|Chs)$' | Select-Object -First 1
        $innoArgs = @("/DReleaseVersion=$Version", "/DIconFile=$icon", "/DOutputDir=$work", "/DPayloadDir=$package")
        if ($chinese) { $innoArgs += "/DChineseIsl=$($chinese.FullName)" }
        & $iscc @innoArgs (Join-Path $PSScriptRoot 'installer/gaseq_rs.iss')
    } else {
        $backend = 'nsis'
        $uninstallFiles = Join-Path $work 'uninstall_files.nsh'
        $uninstallLines = @(
            foreach ($file in Get-ChildItem -LiteralPath $package -Recurse -File) {
                'Delete "$INSTDIR\{0}"' -f ([IO.Path]::GetRelativePath($package, $file.FullName).Replace('$', '$$'))
            }
            foreach ($dir in Get-ChildItem -LiteralPath $package -Recurse -Directory | Sort-Object FullName -Descending) {
                'RMDir "$INSTDIR\{0}"' -f ([IO.Path]::GetRelativePath($package, $dir.FullName).Replace('$', '$$'))
            }
        )
        $uninstallLines | Set-Content -LiteralPath $uninstallFiles -Encoding utf8BOM
        & $nsis.Source "/DReleaseVersion=$Version" "/DSetupPath=$setup" "/DIconFile=$icon" "/DPayloadDir=$package" "/DUninstallFiles=$uninstallFiles" (Join-Path $PSScriptRoot 'installer/gaseq_rs.nsi')
    }
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $setup -PathType Leaf)) {
        throw "$backend installer compilation failed (exit $LASTEXITCODE)"
    }

    $artifacts = @(foreach ($file in Get-Item -LiteralPath $setup,$zip) {
        [ordered]@{ name = $file.Name; bytes = $file.Length; sha256 = (Get-FileHash -LiteralPath $file.FullName).Hash.ToLowerInvariant() }
    })
    $artifacts | ForEach-Object { "$($_.sha256)  $($_.name)" } |
        Set-Content -LiteralPath (Join-Path $work 'SHA256SUMS.txt') -Encoding ascii
    $notesName = "RELEASE_NOTES_v$Version.md"
    @"
# Gaseq-RS v$Version for Windows x64

- Setup installs Gaseq-RS per user at %LOCALAPPDATA%\Programs\Gaseq RS by default. Launch it from the Start Menu. To uninstall, use Windows Installed apps.
- For portable use, extract the entire ZIP archive first. Open Gaseq-RS.exe in the extracted $baseName folder.
- The launcher checks the payload and WebView2 Runtime before opening the desktop application. The Windows 10/11 bundle includes the Release VC++ runtime and uses the operating system's UCRT.
- Verify $setupName and $zipName against SHA256SUMS.txt. See the included notices and SBOM for the native libraries and data catalogs.

请先解压整个 ZIP 压缩包，再在解压后的 $baseName 文件夹中运行 Gaseq-RS.exe。也可运行安装程序，并通过开始菜单启动。
"@ | Set-Content -LiteralPath (Join-Path $work $notesName) -Encoding utf8
    $manifestName = "release_manifest_v$Version.json"
    [ordered]@{
        version = $Version
        installer_backend = $backend
        installer_compiler = if ($iscc) { $iscc } else { $nsis.Source }
        installer_languages = @(if ($iscc -and !$chinese) { 'en with bilingual captions' } else { 'en'; 'zh' })
        portable_root = $baseName
        private_dll_count = $payloadDlls.Count
        removed_stubs = $removedStubs
        source_head = (& git -C $repo rev-parse HEAD)
        root_cargo_lock_sha256 = (Get-FileHash -LiteralPath (Join-Path $repo 'Cargo.lock')).Hash
        artifacts = $artifacts
    } | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $work $manifestName) -Encoding utf8

    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
    foreach ($name in $setupName,$zipName,'SHA256SUMS.txt',$notesName,$manifestName) {
        Move-Item -LiteralPath (Join-Path $work $name) -Destination (Join-Path $OutDir $name) -Force
    }
    Write-Output "Built $setupName and $zipName in $OutDir"
} finally {
    $resolved = (Resolve-Path -LiteralPath $work).Path
    if ([IO.Path]::GetDirectoryName($resolved) -eq [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\') -and
        [IO.Path]::GetFileName($resolved) -match '^gaseq-release-[a-f0-9]{32}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
