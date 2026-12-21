<#
.SYNOPSIS
  Build Gaseq-RS v1.x Windows release artifacts (portable ZIP, setup.exe, SHA256SUMS, release notes).
.DESCRIPTION
  Performs strict preflight compliance checks (0 burcat* files, 0 Debug CRT DLLs, required
  gaseq-desktop.exe and data/catalogs/c3mech_v420/), creates:
    - Gaseq-RS-v{Version}-windows-x64-portable.zip
    - Gaseq-RS-v{Version}-windows-x64-setup.exe (auto-selects NSIS -> Inno Setup -> WiX -> IExpress SFX)
    - Gaseq-RS-v{Version}.nsi (reusable NSIS template)
    - SHA256SUMS.txt
    - RELEASE_NOTES_v{Version}.md
    - release_manifest_v{Version}.json
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory = $false)]
  [string]$PortableDir = "evidence/w6/portable_stage",

  [Parameter(Mandatory = $false)]
  [string]$Version = "1.0.0",

  [Parameter(Mandatory = $false)]
  [string]$OutDir = "dist/v1.0.0"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not [System.IO.Path]::IsPathRooted($PortableDir)) {
  $PortableDir = Join-Path $RepoRoot $PortableDir
}
$PortableDir = (Resolve-Path -LiteralPath $PortableDir).Path

if (-not [System.IO.Path]::IsPathRooted($OutDir)) {
  $OutDir = Join-Path $RepoRoot $OutDir
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path -LiteralPath $OutDir).Path

Write-Host "[Gaseq-RS Release Pack] Version=$Version"
Write-Host "  RepoRoot    : $RepoRoot"
Write-Host "  PortableDir : $PortableDir"
Write-Host "  OutDir      : $OutDir"

# ---------------------------------------------------------------------------
# 1. Strict Preflight Checks
# ---------------------------------------------------------------------------
$ExePath = Join-Path $PortableDir "gaseq-desktop.exe"
if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
  throw "PREFLIGHT FAILED: Missing gaseq-desktop.exe at $ExePath"
}

$RepoCatalogsDir = Join-Path $RepoRoot "data\catalogs"
$C3MechDir = Join-Path $RepoCatalogsDir "c3mech_v420"
$RequiredC3Files = @(
  "c3mech_v420_clean.dat",
  "c3mech_v420_manifest.json",
  "c3mech_v420_quarantine.json",
  "CITATION.cff",
  "LICENSE",
  "USAGE_TERMS.md"
)
if (-not (Test-Path -LiteralPath $C3MechDir -PathType Container)) {
  throw "PREFLIGHT FAILED: Missing data/catalogs/c3mech_v420/ at $C3MechDir"
}
foreach ($rf in $RequiredC3Files) {
  $p = Join-Path $C3MechDir $rf
  if (-not (Test-Path -LiteralPath $p -PathType Leaf)) {
    throw "PREFLIGHT FAILED: Missing required C3Mech file: $p"
  }
}

$RequiredDocs = @(
  (Join-Path $RepoRoot "README.md"),
  (Join-Path $RepoRoot "README.zh-CN.md"),
  (Join-Path $RepoRoot "LICENSE"),
  (Join-Path $RepoRoot "docs\THIRD_PARTY_NOTICES.md"),
  (Join-Path $RepoRoot "docs\sbom.spdx.json")
)
foreach ($d in $RequiredDocs) {
  if (-not (Test-Path -LiteralPath $d -PathType Leaf)) {
    throw "PREFLIGHT FAILED: Missing required documentation file: $d"
  }
}

# Check 0 burcat* files in PortableDir and Repo data/catalogs/
$BurcatHits = @()
$BurcatHits += @(Get-ChildItem -LiteralPath $PortableDir -Recurse -File -Filter "burcat*" -ErrorAction SilentlyContinue)
$BurcatHits += @(Get-ChildItem -LiteralPath $RepoCatalogsDir -Recurse -File -Filter "burcat*" -ErrorAction SilentlyContinue)
if ($BurcatHits.Count -gt 0) {
  $names = ($BurcatHits | ForEach-Object { $_.FullName }) -join "; "
  throw "PREFLIGHT FAILED: Found forbidden burcat* file(s): $names"
}

# Check 0 Debug CRT DLLs
$StageDlls = @(Get-ChildItem -LiteralPath $PortableDir -File -Filter "*.dll")
$DebugCrtHits = @($StageDlls | Where-Object {
  $_.Name -match '^(vcruntime140d|vcruntime140_1d|msvcp140d|msvcp140_1d|msvcp140_2d|ucrtbased|concrt140d|mfc140d|vcomp140d).*\.dll$'
})
if ($DebugCrtHits.Count -gt 0) {
  $names = ($DebugCrtHits | ForEach-Object { $_.Name }) -join ", "
  throw "PREFLIGHT FAILED: Found Debug CRT DLL(s): $names"
}

Write-Host "  Preflight   : PASS (exe ok, $($StageDlls.Count) DLLs, 0 Debug CRT, 0 burcat*, c3mech_v420 ok)"

# ---------------------------------------------------------------------------
# 2. Assemble Clean Release Staging Folder
# ---------------------------------------------------------------------------
$WorkTmp = Join-Path $OutDir "_staging_tmp"
if (Test-Path -LiteralPath $WorkTmp) {
  Remove-Item -LiteralPath $WorkTmp -Recurse -Force
}
$PkgRoot = Join-Path $WorkTmp "Gaseq-RS-v$Version-windows-x64"
New-Item -ItemType Directory -Force -Path $PkgRoot | Out-Null

# Copy EXE & DLLs
Copy-Item -LiteralPath $ExePath -Destination $PkgRoot -Force
foreach ($dll in $StageDlls) {
  Copy-Item -LiteralPath $dll.FullName -Destination $PkgRoot -Force
}

# Copy repository data/catalogs/ (authoritative v1.0.0 catalogs incl. c3mech_v420 & nasa_gas_graphite_23.yaml)
$DstCatalogs = Join-Path $PkgRoot "data\catalogs"
New-Item -ItemType Directory -Force -Path $DstCatalogs | Out-Null
Copy-Item -Path (Join-Path $RepoCatalogsDir "*") -Destination $DstCatalogs -Recurse -Force

# Double-check staged payload for zero burcat*
$StagedBurcat = @(Get-ChildItem -LiteralPath $PkgRoot -Recurse -File -Filter "burcat*" -ErrorAction SilentlyContinue)
if ($StagedBurcat.Count -gt 0) {
  throw "PREFLIGHT FAILED: Staged payload contains burcat* files."
}

# Copy docs and notices
$PackDocs = Join-Path $PkgRoot "docs"
New-Item -ItemType Directory -Path $PackDocs -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $RepoRoot "docs/screenshots") -Destination $PackDocs -Recurse
Copy-Item -LiteralPath (Join-Path $RepoRoot "README.md") -Destination $PkgRoot -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "README.zh-CN.md") -Destination $PkgRoot -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "LICENSE") -Destination $PkgRoot -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "docs\THIRD_PARTY_NOTICES.md") -Destination $PkgRoot -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "docs\sbom.spdx.json") -Destination $PkgRoot -Force

# ---------------------------------------------------------------------------
# 3. Build Portable ZIP
# ---------------------------------------------------------------------------
$PortableZipName = "Gaseq-RS-v$Version-windows-x64-portable.zip"
$PortableZipPath = Join-Path $OutDir $PortableZipName
if (Test-Path -LiteralPath $PortableZipPath) {
  Remove-Item -LiteralPath $PortableZipPath -Force
}
Compress-Archive -Path (Join-Path $PkgRoot "*") -DestinationPath $PortableZipPath -CompressionLevel Optimal -Force
Write-Host "  Portable ZIP: $PortableZipPath ($((Get-Item -LiteralPath $PortableZipPath).Length) bytes)"

# ---------------------------------------------------------------------------
# 4. Emit Reusable NSIS Template (.nsi)
# ---------------------------------------------------------------------------
$NsiTemplateName = "Gaseq-RS-v$Version.nsi"
$NsiTemplatePath = Join-Path $OutDir $NsiTemplateName
$NsiContent = @"
; Reusable NSIS installer template for Gaseq-RS v$Version
!include "MUI2.nsh"
Name "Gaseq-RS v$Version"
OutFile "Gaseq-RS-v$Version-windows-x64-setup.exe"
InstallDir "`$LOCALAPPDATA\Programs\Gaseq RS"
RequestExecutionLevel user
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

Section "Install"
  SetOutPath "`$INSTDIR"
  File /r "Gaseq-RS-v$Version-windows-x64\*.*"
  CreateDirectory "`$SMPROGRAMS\Gaseq RS"
  CreateShortcut "`$SMPROGRAMS\Gaseq RS\Gaseq-RS.lnk" "`$INSTDIR\gaseq-desktop.exe"
  CreateShortcut "`$SMPROGRAMS\Gaseq RS\Uninstall Gaseq-RS.lnk" "`$INSTDIR\uninstall.exe"
  WriteUninstaller "`$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "`$SMPROGRAMS\Gaseq RS\Gaseq-RS.lnk"
  Delete "`$SMPROGRAMS\Gaseq RS\Uninstall Gaseq-RS.lnk"
  RMDir "`$SMPROGRAMS\Gaseq RS"
  RMDir /r "`$INSTDIR"
SectionEnd
"@
Set-Content -LiteralPath $NsiTemplatePath -Value $NsiContent -Encoding UTF8

# ---------------------------------------------------------------------------
# 5. Build Windows Setup Installer (NSIS -> Inno -> WiX -> IExpress SFX)
# ---------------------------------------------------------------------------
$SetupExeName = "Gaseq-RS-v$Version-windows-x64-setup.exe"
$SetupExePath = Join-Path $OutDir $SetupExeName
if (Test-Path -LiteralPath $SetupExePath) {
  Remove-Item -LiteralPath $SetupExePath -Force
}

$InstallerBackend = $null
$Makensis = Get-Command "makensis.exe" -ErrorAction SilentlyContinue
$Iscc = Get-Command "ISCC.exe" -ErrorAction SilentlyContinue
$Iexpress = Get-Command "iexpress.exe" -ErrorAction SilentlyContinue

if ($Makensis) {
  $InstallerBackend = "nsis"
  Push-Location $WorkTmp
  try {
    & $Makensis.Source "/DVERSION=$Version" $NsiTemplatePath
    if ($LASTEXITCODE -ne 0) { throw "NSIS build failed with exit code $LASTEXITCODE" }
    $Built = Join-Path $WorkTmp $SetupExeName
    if (Test-Path -LiteralPath $Built) { Move-Item -LiteralPath $Built -Destination $SetupExePath -Force }
  } finally {
    Pop-Location
  }
} elseif ($Iscc) {
  $InstallerBackend = "inno_setup"
  $IssPath = Join-Path $WorkTmp "gaseq_v$Version.iss"
  $IssContent = @"
[Setup]
AppName=Gaseq-RS
AppVersion=$Version
DefaultDirName={localappdata}\Programs\Gaseq RS
DefaultGroupName=Gaseq RS
PrivilegesRequired=lowest
OutputDir=$OutDir
OutputBaseFilename=Gaseq-RS-v$Version-windows-x64-setup
Compression=lzma2
SolidCompression=yes
[Files]
Source: "$PkgRoot\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs
[Icons]
Name: "{group}\Gaseq-RS"; Filename: "{app}\gaseq-desktop.exe"
Name: "{group}\Uninstall Gaseq-RS"; Filename: "{uninstallexe}"
"@
  Set-Content -LiteralPath $IssPath -Value $IssContent -Encoding ASCII
  & $Iscc.Source $IssPath
  if ($LASTEXITCODE -ne 0) { throw "Inno Setup build failed with exit code $LASTEXITCODE" }
} elseif ($Iexpress) {
  $InstallerBackend = "iexpress_sfx"
  $SfxStage = Join-Path $WorkTmp "sfx"
  New-Item -ItemType Directory -Force -Path $SfxStage | Out-Null

  # Copy payload zip inside SFX
  $InnerZip = Join-Path $SfxStage "payload.zip"
  Copy-Item -LiteralPath $PortableZipPath -Destination $InnerZip -Force

  # PowerShell installer script (default %LOCALAPPDATA%\Programs\Gaseq RS, directory prompt, Start Menu shortcut, uninstaller)
  $InstallPs1 = Join-Path $SfxStage "install.ps1"
  $InstallPs1Content = @"
param(
  [string]`$InstallDir = "",
  [switch]`$Silent
)
`$ErrorActionPreference = "Stop"
`$DefaultDir = Join-Path `$env:LOCALAPPDATA "Programs\Gaseq RS"
if ([string]::IsNullOrWhiteSpace(`$InstallDir)) {
  if (`$Silent) {
    `$InstallDir = `$DefaultDir
  } else {
    Write-Host "Gaseq-RS v$Version Installer" -ForegroundColor Cyan
    `$InputDir = Read-Host "Install directory [`$DefaultDir]"
    if ([string]::IsNullOrWhiteSpace(`$InputDir)) {
      `$InstallDir = `$DefaultDir
    } else {
      `$InstallDir = `$InputDir.Trim('"')
    }
  }
}
New-Item -ItemType Directory -Force -Path `$InstallDir | Out-Null
`$ZipPath = Join-Path `$PSScriptRoot "payload.zip"
Write-Host "Extracting to `$InstallDir ..."
Expand-Archive -LiteralPath `$ZipPath -DestinationPath `$InstallDir -Force

# Create uninstaller script
`$UninstallPs1 = Join-Path `$InstallDir "uninstall.ps1"
`$UninstallCode = @'
`$ErrorActionPreference = "SilentlyContinue"
`$MenuDir = Join-Path `$env:APPDATA "Microsoft\Windows\Start Menu\Programs\Gaseq RS"
if (Test-Path -LiteralPath `$MenuDir) { Remove-Item -LiteralPath `$MenuDir -Recurse -Force }
`$Target = `$PSScriptRoot
Write-Host "Removed Start Menu shortcuts. Delete `$Target manually after closing this window."
'@
Set-Content -LiteralPath `$UninstallPs1 -Value `$UninstallCode -Encoding UTF8

# Create Start Menu shortcuts
`$MenuDir = Join-Path `$env:APPDATA "Microsoft\Windows\Start Menu\Programs\Gaseq RS"
New-Item -ItemType Directory -Force -Path `$MenuDir | Out-Null
`$WshShell = New-Object -ComObject WScript.Shell
`$Shortcut = `$WshShell.CreateShortcut((Join-Path `$MenuDir "Gaseq-RS.lnk"))
`$Shortcut.TargetPath = Join-Path `$InstallDir "gaseq-desktop.exe"
`$Shortcut.WorkingDirectory = `$InstallDir
`$Shortcut.Description = "Gaseq-RS v$Version"
`$Shortcut.Save()

`$UnShortcut = `$WshShell.CreateShortcut((Join-Path `$MenuDir "Uninstall Gaseq-RS.lnk"))
`$UnShortcut.TargetPath = "powershell.exe"
`$UnShortcut.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"`$UninstallPs1`""
`$UnShortcut.WorkingDirectory = `$InstallDir
`$UnShortcut.Save()

Write-Host "Gaseq-RS v$Version installed to `$InstallDir" -ForegroundColor Green
"@
  Set-Content -LiteralPath $InstallPs1 -Value $InstallPs1Content -Encoding ASCII

  $InstallCmd = Join-Path $SfxStage "install.cmd"
  Set-Content -LiteralPath $InstallCmd -Value '@echo off' -Encoding ASCII
  Add-Content -LiteralPath $InstallCmd -Value 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"' -Encoding ASCII

  $SedPath = Join-Path $SfxStage "gaseq_setup.sed"
  $SedContent = @"
[Version]
Class=IEXPRESS
SEDVersion=3
[Options]
PackagePurpose=InstallApp
ShowInstallProgramWindow=0
HideExtractAnimation=0
UseLongFileName=1
InsideCompressed=0
CAB_FixedSize=0
CAB_ResvCodeSigning=0
RebootMode=N
InstallPrompt=Install Gaseq-RS v${Version}?
DisplayLicense=
FinishMessage=Gaseq-RS v$Version setup finished.
TargetName=$SetupExePath
FriendlyName=Gaseq-RS v$Version Setup
AppLaunched=cmd.exe /c install.cmd
PostInstallCmd=<None>
AdminQuietInstCmd=cmd.exe /c install.cmd
UserQuietInstCmd=cmd.exe /c install.cmd
SourceFiles=SourceFiles
[Strings]
FILE0="payload.zip"
FILE1="install.ps1"
FILE2="install.cmd"
[SourceFiles]
SourceFiles0=$SfxStage\
[SourceFiles0]
%FILE0%=
%FILE1%=
%FILE2%=
"@
  Set-Content -LiteralPath $SedPath -Value $SedContent -Encoding ASCII

  $IexProc = Start-Process -FilePath $Iexpress.Source -ArgumentList "/N", "/Q", "$SedPath" -WorkingDirectory $SfxStage -Wait -PassThru -NoNewWindow
  if ($IexProc.ExitCode -ne 0) {
    throw "IExpress exited with code $($IexProc.ExitCode)"
  }
  if (-not (Test-Path -LiteralPath $SetupExePath)) {
    throw "IExpress failed to generate $SetupExePath"
  }
  $SetupSize = (Get-Item -LiteralPath $SetupExePath).Length
  $ZipSize = (Get-Item -LiteralPath $PortableZipPath).Length
  if ($SetupSize -lt ($ZipSize * 0.9)) {
    throw "IExpress setup.exe looks truncated ($SetupSize bytes vs payload zip $ZipSize bytes)"
  }
} else {
  throw "No installer backend available (NSIS, Inno Setup, or IExpress)."
}

Write-Host "  Setup EXE   : $SetupExePath (backend=$InstallerBackend, $((Get-Item -LiteralPath $SetupExePath).Length) bytes)"

# ---------------------------------------------------------------------------
# 6. Generate SHA256SUMS.txt, RELEASE_NOTES_v{Version}.md & Manifest
# ---------------------------------------------------------------------------
$Artifacts = @($PortableZipPath, $SetupExePath, $NsiTemplatePath)
$SumsLines = @()
$ArtifactMeta = @()
foreach ($a in $Artifacts) {
  $fi = Get-Item -LiteralPath $a
  $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $a).Hash.ToLowerInvariant()
  if ($a -ne $NsiTemplatePath) { $SumsLines += "$hash  $($fi.Name)" }
  $ArtifactMeta += [ordered]@{
    name = $fi.Name
    bytes = $fi.Length
    sha256 = $hash
  }
}
$ShaSumsPath = Join-Path $OutDir "SHA256SUMS.txt"
Set-Content -LiteralPath $ShaSumsPath -Value ($SumsLines -join "`n") -Encoding ASCII

$ReleaseNotesPath = Join-Path $OutDir "RELEASE_NOTES_v$Version.md"
$ReleaseNotes = @"
# Gaseq-RS v$Version

Release artifacts for **Gaseq-RS v$Version** (Windows x64, 100% offline-capable).

## Artifacts

| File | Description | SHA-256 |
| --- | --- | --- |
| ``$SetupExeName`` | Windows installer (backend: ``$InstallerBackend``; default ``%LOCALAPPDATA%\Programs\Gaseq RS``, Start Menu shortcut, ``uninstall.ps1``) | ``$($ArtifactMeta[1].sha256)`` |
| ``$PortableZipName`` | Portable ZIP archive (``gaseq-desktop.exe``, $($StageDlls.Count) private DLLs, ``data/catalogs/``, bilingual README, notices, SPDX 2.3 SBOM) | ``$($ArtifactMeta[0].sha256)`` |

## Highlights

- **Modes**: ``TP``, ``HP``, ``UV``, ``SP``, ``SV (CR)`` (Frozen & Equilibrium) with variable c_p(T) thermodynamics and bounded ``Sweep`` + SVG / ``2400x1600`` PNG export.
- **Multiphase & Waves**: Graphite ``C(gr)`` multiphase equilibrium (6/6), incident/reflected normal shocks (10/10 + 2/2 sub-CJ guard + 2/2 overdriven), CJ detonation (6/6).
- **Multi-Catalog Workbench**: Built-in ``NASA-22``, ``NASA-23+C(gr)``, and cleaned **``C3Mech V4.2.0-rc.3``** (``CC-BY-4.0``, 5,115 clean / 219 quarantined), plus one-click local Burcat ``.dat`` import, per-species conflict arbitration, single-species CRUD with ``30+30`` continuity gate, and ``schema 2.0`` project snapshots.
- **Localization & UX**: English / Simplified Chinese switch, Windows 11 Mica dark/light themes, 100% offline.

## Citations & Sources

- Chris Morley, [Gaseq: A Chemical Equilibrium Program for Windows](http://www.gaseq.co.uk/).
- Goodwin et al., [Cantera 3.2.0](https://doi.org/10.5281/zenodo.17620923). Rust 1.85.0, [Tauri v2](https://tauri.app/) and [cxx](https://cxx.rs/) support the desktop build. The bundled notices and SBOM identify the native runtime libraries.
- NASA Glenn CEA (FCEA2), NASA RP-1311 Parts I and II, and NASA/TP-2002-211556. Shepherd and Browne's [Caltech SDToolbox](http://shepherd.caltech.edu/EDL/PublicResources/sdt/SDToolbox/) informs the shock and CJ methods.
- [C3Mech V4.2.0](https://github.com/C3Mech/C3Mech/tree/main/RELEASES/V4.2.0) at [c44ea80f437a9d93a0081145f54883c6e7ffb000](https://github.com/C3Mech/C3Mech/commit/c44ea80f437a9d93a0081145f54883c6e7ffb000).
- Burcat and Ruscic (2005), ANL-05/20 and TAE 960.

## Burcat Database Notice

Alexander Burcat's ``THERM.DAT`` is **not redistributed** in this release. Users can download it from https://respecth.elte.hu/burcat.php and import it locally via the Thermo DB workbench.

## C3Mech V4.2.0 Attribution (``CC-BY-4.0``)

See ``data/catalogs/c3mech_v420/LICENSE``, ``CITATION.cff``, and ``USAGE_TERMS.md``. Cite Pratali Maffei et al. (2025, 2026) and Girhe et al. (2026, ChemRxiv https://doi.org/10.26434/chemrxiv.15011965/v1).
"@
Set-Content -LiteralPath $ReleaseNotesPath -Value $ReleaseNotes -Encoding UTF8

$ManifestPath = Join-Path $OutDir "release_manifest_v$Version.json"
$Manifest = [ordered]@{
  version = $Version
  timestamp = (Get-Date).ToUniversalTime().ToString("o")
  portable_source = $PortableDir
  installer_backend = $InstallerBackend
  dll_count = $StageDlls.Count
  preflight = [ordered]@{
    exe_present = $true
    c3mech_v420_present = $true
    burcat_files = 0
    debug_crt_dlls = 0
  }
  artifacts = $ArtifactMeta
  root_cargo_lock_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $RepoRoot "Cargo.lock")).Hash.ToLowerInvariant()
}
$Manifest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $ManifestPath -Encoding UTF8

# Cleanup temporary staging folder
Remove-Item -LiteralPath $WorkTmp -Recurse -Force
Write-Host "  Manifest    : $ManifestPath"
Write-Host "  SHA256SUMS  : $ShaSumsPath"
Write-Host "  Notes       : $ReleaseNotesPath"
Write-Host "[Gaseq-RS Release Pack] DONE"
