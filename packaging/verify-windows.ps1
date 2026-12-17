# Tracknest Studio | repeatable private Windows evidence and packaging command.
# Run from a clean source checkout in PowerShell 7 after provisioning the
# project-local toolchain. This script neither registers file types nor publishes.
[CmdletBinding()]
param([switch]$Package, [switch]$Screenshots)
$ErrorActionPreference = 'Stop'
$project = Split-Path -LiteralPath $PSScriptRoot
if ((Get-Location).Path -ne $project) { throw 'Run from the Tracknest source root.' }
if ($Screenshots -and !$Package) { throw 'Use -Screenshots with -Package for a front-end change.' }
. .\dev.ps1
$tag = python -B -c 'import tomllib; print(tomllib.load(open("app/Cargo.toml","rb"))["package"]["version"])'
if ($LASTEXITCODE -or $tag -notmatch '^\d+\.\d+\.\d+(-[a-zA-Z0-9.-]+)?$') { throw 'Invalid package version.' }
if ($Package) {
    $state = git status --porcelain --untracked-files=normal
    if ($LASTEXITCODE -or $state) { throw 'Packaging requires a clean committed checkout.' }
    if (Test-Path -LiteralPath (Join-Path $root "out\$tag")) { throw 'Keep earlier candidates intact. Choose a new version.' }
}
$proof = Join-Path $root '.build\proof'
$run = Join-Path $proof ("run-$tag-" + [guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -Path $run -ItemType Directory | Out-Null
Write-Output "Verification logs $run"
function Invoke-TracknestCargoCheck {
    param([string]$Label, [string[]]$CargoArgs)
    $log = Join-Path $run "$tag-$Label.log"
    & cargo @CargoArgs *> $log
    if ($LASTEXITCODE -ne 0) {
        Get-Content -LiteralPath $log -Tail 48
        throw "Cargo failed during $Label. Review $log"
    }
    $summaries = @(Select-String -LiteralPath $log -Pattern '^test result: ok\. (\d+) passed' |
        ForEach-Object { [int]$_.Matches[0].Groups[1].Value })
    if ($summaries.Count -gt 0) {
        $passed = ($summaries | Measure-Object -Sum).Sum
        Write-Output "$Label passed $passed tests"
    } else {
        Write-Output "$Label passed"
    }
}
foreach ($component in 'core','bank','mixer','app') {
    $manifest = "$component/Cargo.toml"
    Invoke-TracknestCargoCheck "format-$component" @('fmt','--manifest-path',$manifest,'--','--check')
    Invoke-TracknestCargoCheck "clippy-$component" @('clippy','--manifest-path',$manifest,'--all-targets','--offline','--locked','--','-D','warnings')
}
foreach ($mode in 'debug','release') {
    foreach ($component in 'core','bank','mixer','app') {
        $step = @('test','--manifest-path',"$component/Cargo.toml",'--offline','--locked')
        if ($mode -eq 'release') { $step += '--release' }
        Invoke-TracknestCargoCheck "$mode-$component" $step
    }
}
$audio = Join-Path $run "$tag-formats.log"
& .\packaging\check-audio.ps1 *> $audio
Get-Content -LiteralPath $audio -Tail 12
Invoke-TracknestCargoCheck 'build' @('build','--manifest-path','app/Cargo.toml','--release','--offline','--locked')
if ($Package) {
    $options = @('-B','packaging/bundle.py',$tag,'--test-evidence','--log-directory',$run)
    if ($Screenshots) { $options += '--screenshots' }
    $archive = Join-Path $run "$tag-archive.log"
    & python @options *> $archive
    $status = $LASTEXITCODE
    Get-Content -LiteralPath $archive -Tail 25
    if ($status) { throw "Package verification failed. See $archive" }
}
