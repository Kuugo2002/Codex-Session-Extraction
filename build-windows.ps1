$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $nsis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
    if (!$nsis) { $nsis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
    if (!(Test-Path $nsis)) { throw 'Install NSIS 3 with: choco install nsis' }

    $metadata = cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Unable to read Cargo metadata.' }
    cargo build --locked --release
    if ($LASTEXITCODE) { throw 'Cargo build failed.' }
    $release = Join-Path $metadata.target_directory 'release'
    $output = Join-Path $release 'bundle\nsis'
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    $version = $metadata.packages[0].version
    & $nsis "/DVERSION=$version" "/DRELEASE=$release" packaging\windows.nsi
    if ($LASTEXITCODE) { throw 'NSIS build failed.' }
} finally {
    Pop-Location
}
