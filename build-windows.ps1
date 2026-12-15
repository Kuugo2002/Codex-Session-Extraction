$ErrorActionPreference = 'Stop'
$originalPath = $env:Path
Push-Location $PSScriptRoot
try {
    # MSYS2's amd64-only NSIS lacks the x86 Unicode stubs Tauri uses even for x64 apps.
    $nsis = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($nsis) {
        $nsisDir = Split-Path $nsis.Source
        $stubs = Join-Path (Split-Path $nsisDir) 'share\nsis\Stubs'
        if ((Test-Path "$stubs\zlib-amd64-unicode") -and !(Test-Path "$stubs\zlib-x86-unicode")) {
            $env:Path = ($originalPath -split ';' | Where-Object {
                $_.Trim('"').TrimEnd('\') -ne $nsisDir
            }) -join ';'
        }
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Install Rust stable (MSVC) and add Cargo to PATH.'
    }
    if (Get-Command cargo-tauri -ErrorAction SilentlyContinue) {
        cargo tauri build --bundles nsis -- --locked
    } elseif (Get-Command npx.cmd -ErrorAction SilentlyContinue) {
        npx.cmd --yes @tauri-apps/cli@2.13.1 build --bundles nsis -- --locked
    } else {
        throw 'Install Tauri CLI with: cargo install tauri-cli --version "^2" --locked'
    }
    if ($LASTEXITCODE -ne 0) {
        throw "Windows installer build failed (exit code $LASTEXITCODE)."
    }
} finally {
    $env:Path = $originalPath
    Pop-Location
}
