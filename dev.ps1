# Dot-source this file from the repository root in PowerShell 7.
$ErrorActionPreference='Stop'
$root = $PSScriptRoot
$cache = Join-Path $root '.build'
if ($env:TRACKNEST_BUILD_ROOT) {
    # Reuse a provisioned build cache across trusted checkouts.
    $cache = (Resolve-Path -LiteralPath $env:TRACKNEST_BUILD_ROOT).Path
}
$env:CARGO_HOME = Join-Path $cache 'cargo'
$env:CARGO_TARGET_DIR = Join-Path $cache 'target'
$env:TEMP = Join-Path $root '.build\tmp'
$env:TMP = $env:TEMP
$env:CARGO_BUILD_JOBS = '4'
$env:PATH = (Join-Path $cache 'toolchain\bin') + ';' + $env:PATH
foreach ($p in @($env:CARGO_HOME,$env:CARGO_TARGET_DIR,$env:TEMP)) {
    if (-not (Test-Path -LiteralPath $p)) { New-Item -ItemType Directory -Path $p -Force | Out-Null }
}
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'MSVC x64 tools not found' }
$vc = (Get-Content -LiteralPath "$vs\VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt" -Raw).Trim()
$sdkRoot = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10'
$sdk = (Get-ChildItem -LiteralPath "$sdkRoot\Lib" -Directory | Where-Object { Test-Path -LiteralPath "$($_.FullName)\um\x64\kernel32.lib" } | Sort-Object Name -Descending | Select-Object -First 1).Name
$msvc = "$vs\VC\Tools\MSVC\$vc"
$env:PATH = "$msvc\bin\Hostx64\x64;$sdkRoot\bin\$sdk\x64;" + $env:PATH
$env:LIB = "$msvc\lib\x64;$sdkRoot\Lib\$sdk\um\x64;$sdkRoot\Lib\$sdk\ucrt\x64"
$env:INCLUDE = "$msvc\include;$sdkRoot\Include\$sdk\ucrt;$sdkRoot\Include\$sdk\shared;$sdkRoot\Include\$sdk\um"
