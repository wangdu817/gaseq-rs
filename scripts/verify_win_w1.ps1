[CmdletBinding()]
param(
    [string]$Prefix = 'E:\gaseq-rust\envs\ct32-win',
    [string]$Vcvars = 'E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat',
    [ValidateSet('Pure','Native')][string]$Mode = 'Native'
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$evidence = Join-Path $root 'evidence/w1'
[void][IO.Directory]::CreateDirectory($evidence)
if (Test-Path "$root/.local/cargo/bin/cargo.exe") {
    $env:CARGO_HOME = "$root/.local/cargo"
    $env:RUSTUP_HOME = "$root/.local/rustup"
    $env:PATH = "$env:CARGO_HOME/bin;$env:PATH"
}
[void][IO.Directory]::CreateDirectory("$root/.local/tmp")
$env:TEMP = "$root/.local/tmp"
$env:TMP = $env:TEMP
$env:CARGO_TARGET_DIR = Join-Path $root 'target'
Remove-Item Env:CONDA_PREFIX,Env:CANTERA_PREFIX,Env:CANTERA_DATA -ErrorAction SilentlyContinue
$log = Join-Path $evidence $(if ($Mode -eq 'Pure') { 'pure_crates_test.log' } else { 'win_build.log' })
Set-Content -LiteralPath $log -Value "started_utc=$([DateTime]::UtcNow.ToString('o')) mode=$Mode" -Encoding utf8

function Invoke-Logged {
    param([string]$Program, [string[]]$Arguments, [int[]]$Expected = @(0))
    Add-Content -LiteralPath $log -Value "> $Program $($Arguments -join ' ')"
    & $Program @Arguments 2>&1 | Out-String -Stream | Add-Content -LiteralPath $log
    $code = $LASTEXITCODE
    Add-Content -LiteralPath $log -Value "exit_code=$code"
    if ($code -notin $Expected) { throw "$Program exited $code. See $log" }
}
function Save-PE {
    param([string]$Name, [string]$Path, [string[]]$Options)
    $out = Join-Path $evidence "dumpbin_$Name.txt"
    Set-Content -LiteralPath $out -Value "input=$Path SHA256=$((Get-FileHash -LiteralPath $Path).Hash)" -Encoding utf8
    foreach ($option in $Options) {
        Add-Content -LiteralPath $out -Value "> dumpbin $option $Path"
        & dumpbin.exe $option $Path 2>&1 | Out-String -Stream | Add-Content -LiteralPath $out
        Add-Content -LiteralPath $out -Value "exit_code=$LASTEXITCODE"
        if ($LASTEXITCODE -ne 0) { throw "dumpbin $option failed. See $out" }
    }
}
try {
    $start = [Diagnostics.ProcessStartInfo]::new($env:ComSpec)
    $start.Arguments = '/d /s /c "call "' + $Vcvars + '" -vcvars_ver=14.44 && set"'
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($start)
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    $process.WaitForExit()
    $vcExit = $process.ExitCode
    $vc = $stdout.GetAwaiter().GetResult() -split '\r?\n'
    $vcError = $stderr.GetAwaiter().GetResult()
    if ($vcError) { Add-Content -LiteralPath $log -Value $vcError }
    Add-Content -LiteralPath $log -Value "vcvars=$Vcvars exit_code=$vcExit"
    if ($vcExit -ne 0) {
        $vc | Add-Content -LiteralPath $log
        throw 'vcvars64 failed'
    }
    foreach ($line in $vc) {
        if ($line -match '^([^=]+)=(.*)$') {
            [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], 'Process')
        }
    }
    if ($Mode -eq 'Pure') {
        Add-Content -LiteralPath $log -Value "CANTERA_PREFIX=$env:CANTERA_PREFIX CONDA_PREFIX=$env:CONDA_PREFIX"
        Invoke-Logged cargo @('test','-p','gaseq-domain','-p','gaseq-view-model','-p','gaseq-app','--locked')
    } else {
        $env:CANTERA_PREFIX = (Resolve-Path -LiteralPath $Prefix).Path
        Add-Content -LiteralPath $log -Value @(
            "Windows=$([Environment]::OSVersion.VersionString)"
            "CANTERA_PREFIX=$env:CANTERA_PREFIX CONDA_PREFIX=$env:CONDA_PREFIX"
            "VC=$env:VCToolsVersion SDK=$env:WindowsSDKVersion"
            "cl=$((Get-Command cl.exe).Source) link=$((Get-Command link.exe).Source)"
        )
        Invoke-Logged rustc @('-Vv')
        Invoke-Logged cargo @('-V')
        $cl = Get-Item -LiteralPath (Get-Command cl.exe).Source
        Add-Content -LiteralPath $log -Value "cl_file_version=$($cl.VersionInfo.FileVersion)"
        Invoke-Logged cl.exe @() @(0,2)
        $env:CC_ENABLE_DEBUG_OUTPUT = '1'
        $env:CXXFLAGS_x86_64_pc_windows_msvc = '/EHsc'
        Invoke-Logged cargo @('rustc','-vv','--locked','-p','gaseq-shell','--bin','gaseq-smoke','--','-C',"link-arg=/MAP:$evidence/win_debug.map")
        Invoke-Logged cargo @('rustc','-vv','--locked','--offline','-p','gaseq-shell','--bin','gaseq-smoke','--release','--','-C',"link-arg=/MAP:$evidence/win_release.map")
        $release = "$root/target/release/gaseq-smoke.exe"
        Save-PE 'smoke_debug' "$root/target/debug/gaseq-smoke.exe" @('/headers','/imports','/dependents')
        Save-PE 'smoke_release' $release @('/headers','/imports','/dependents')
        Save-PE 'cantera_shared' "$Prefix/Library/bin/cantera_shared.dll" @('/headers','/exports','/imports','/dependents')
        Save-PE 'cantera_import_lib' "$Prefix/Library/lib/cantera_shared.lib" @('/headers')
        foreach ($profile in @('debug','release')) {
            $objects = @(Get-ChildItem "$root/target/$profile/build/gaseq-backend-cantera-*/out/*.o")
            if ($objects.Count -lt 2) { throw "missing $profile C++ directives inputs" }
            foreach ($obj in $objects) {
                $name = "directives_{0}_{1}_{2}" -f $profile,$obj.Directory.Parent.Name,$obj.BaseName
                Save-PE $name $obj.FullName @('/directives')
                $directives = Get-Content -LiteralPath "$evidence/dumpbin_$name.txt" -Raw
                if ($directives -notmatch '(?i)DEFAULTLIB:\s*"?MSVCRT(?:\.lib)?\b' -or
                    $directives -match '(?i)DEFAULTLIB:\s*"?(LIBCMTD?|MSVCRTD|MSVCPRTD|LIBCPMTD?)\b') {
                    throw "unexpected C++ CRT directives in $name"
                }
            }
        }
        foreach ($name in @('smoke_debug','smoke_release','cantera_shared')) {
            $audit = Get-Content -LiteralPath "$evidence/dumpbin_$name.txt" -Raw
            if ($audit -notmatch '(?im)^\s*8664 machine \(x64\)' -or
                $audit -match '(?i)(VCRUNTIME\d+(?:_\d+)?D|MSVCP\d+(?:_\d+)?D|ucrtbased)\.dll') {
                throw "PE machine type or CRT audit failed for $name"
            }
            if ($name.StartsWith('smoke_') -and $audit -notmatch '(?im)^\s*cantera_shared\.dll\s*$') {
                throw "missing dynamic Cantera import for $name"
            }
        }
        Remove-Item Env:CC_ENABLE_DEBUG_OUTPUT

        Invoke-Logged cargo @('build','--locked','--offline','-p','gaseq-shell','--no-default-features','--features','ct32-cxx20','--target-dir',"$root/target/ct32-cxx20")
        Invoke-Logged cargo @('check','--locked','--offline','-p','gaseq-shell','--features','ct32-cxx20','--target-dir',"$root/target/feature-reject") @(101)
        $negative = Get-Content -LiteralPath $log -Tail 40 | Out-String
        if ($negative -notmatch 'select exactly one of ct32-prod, ct32-cxx20, ct40-probe') {
            throw 'feature rejection did not reach the required diagnostic'
        }
    }
    Add-Content -LiteralPath $log -Value 'verification_exit_code=0'
} catch {
    Add-Content -LiteralPath $log -Value "verification_exit_code=1 error=$($_.Exception.Message)"
    throw
}
