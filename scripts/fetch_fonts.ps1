# Downloads the fonts 뚝딱문서 ships (scripts\fonts.txt) into third_party\fonts
# and checks each file against scripts\fonts.sha256. Files already there
# with the right hash are kept.
#   powershell -ExecutionPolicy Bypass -File scripts\fetch_fonts.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root 'third_party\fonts'
New-Item -ItemType Directory -Force (Join-Path $dest 'licenses') | Out-Null
$want = @{}
foreach ($l in Get-Content (Join-Path $PSScriptRoot 'fonts.sha256')) {
    $h, $f = $l -split '\s+\*?', 2
    $want[$f.Trim()] = $h.ToUpper()
}
foreach ($l in Get-Content (Join-Path $PSScriptRoot 'fonts.txt') -Encoding UTF8) {
    if ($l -match '^\s*(#|$)') { continue }
    $f, $url = $l -split '\s+', 2
    $out = Join-Path $dest $f
    if ((Test-Path $out) -and (Get-FileHash $out -Algorithm SHA256).Hash -eq $want[$f]) { continue }
    Invoke-WebRequest $url -OutFile $out -UseBasicParsing
    $h = (Get-FileHash $out -Algorithm SHA256).Hash
    if ($h -ne $want[$f]) { Remove-Item $out; throw "$f hash $h" }
    Write-Host "fetched $f"
}
# Tinos has no license file of its own in Google Fonts: its copyright line
# (from the font) over the same OFL text as Cousine.
$cousine = Get-Content (Join-Path $dest 'licenses\Cousine-OFL.txt') -Encoding UTF8
$tinos = @('Copyright 2026 The Tinos Project Authors (https://github.com/googlefonts/tinos)') + $cousine[1..($cousine.Count - 1)]
[System.IO.File]::WriteAllLines((Join-Path $dest 'licenses\Tinos-OFL.txt'), $tinos)
Write-Host "fonts: $dest"
