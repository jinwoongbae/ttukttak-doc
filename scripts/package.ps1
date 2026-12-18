# Builds the release exe and puts together the folder people get:
#   dist\ttukttak-doc-<version>-windows-x64\  and a .zip of it, then the
#   installer when Inno Setup is there.
# Run from anywhere:  powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#   -SkipBuild      use the exe already in target\release (e.g. a signed one)
#   -SkipInstaller  stop after the folder and zip
param([switch]$SkipBuild, [switch]$SkipInstaller)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$name = "ttukttak-doc-$version-windows-x64"
$out = Join-Path $root "dist\$name"

# The fonts that ship with the program (checked by hash).
& (Join-Path $PSScriptRoot 'fetch_fonts.ps1')

if (-not $SkipBuild) {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
}

if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item target\release\ttukttak-doc.exe $out
Copy-Item LICENSE, README.md, THIRD_PARTY_NOTICES.md $out
Copy-Item third_party\fonts (Join-Path $out 'fonts') -Recurse
# 뚝딱체 (Bold, Bold Italic), the series' own typeface, from the repository.
Copy-Item assets\fonts\* (Join-Path $out 'fonts') -Recurse -Force

$zip = Join-Path $root "dist\$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
# Windows' own tar (bsdtar) makes a standard zip; Compress-Archive in
# PowerShell 5.1 writes backslashes into the paths.
& (Join-Path $env:SystemRoot "System32\tar.exe") -a -c -f $zip -C (Join-Path $root 'dist') $name
if ($LASTEXITCODE -ne 0) { throw 'zip failed' }
Write-Host "folder: $out"
Write-Host "zip:    $zip"

$iscc = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 7\ISCC.exe'),
    (Join-Path ${env:ProgramFiles} 'Inno Setup 7\ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 7\ISCC.exe'),
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if ($SkipInstaller) {
    # nothing more
} elseif ($iscc) {
    & $iscc /Q "/DAppVersion=$version" "/DSrcDir=$out" (Join-Path $root 'installer\ttukttak-doc.iss')
    if ($LASTEXITCODE -ne 0) { throw 'installer build failed' }
    Write-Host "setup:  $(Join-Path $root "dist\ttukttak-doc-$version-setup.exe")"
} else {
    Write-Host 'Inno Setup이 없어 설치 파일은 건너뜁니다 (https://jrsoftware.org/isdl.php).'
}
