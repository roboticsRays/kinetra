# PowerShell 7, Windows x64, after p0-setup.ps1
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    . ./tools/p0-env.ps1
    $manifest = "crates/cad-solidcraft/Cargo.toml"
    cargo build --manifest-path $manifest --locked --offline -p solidarcad-desktop
    if ($LASTEXITCODE) {throw "Desktop build failed"}
    cargo test --manifest-path $manifest --locked --offline --workspace
    if ($LASTEXITCODE) {throw "Desktop tests failed"}
    New-Item -ItemType Directory -Force output/details | Out-Null
    $exe = "crates/cad-solidcraft/target/debug/solidarcad-desktop.exe"
    & ./tmp/mingw64/bin/strip.exe --strip-debug -o output/details/Kinetra.exe $exe
    if ($LASTEXITCODE) {throw "Could not package desktop"}
    Copy-Item examples/studio.sldrcad output/details/studio.sldrcad
    Copy-Item examples/face-demo.sldrcad output/details/face-demo.sldrcad
    Copy-Item examples/pattern.sldrcad output/details/pattern.sldrcad
    Copy-Item assets/eskd/OpenGost-LICENSE.txt output/details/
    Get-FileHash output/details/Kinetra.exe
} finally {Pop-Location}

