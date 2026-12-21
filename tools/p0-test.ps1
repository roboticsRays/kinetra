param([string]$Python = "python")
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    . ./tools/p0-env.ps1
    cargo test --workspace --locked --offline
    if ($LASTEXITCODE) {throw 'Workspace tests failed'}
    cargo build --locked --offline --manifest-path crates/cad-solidcraft/Cargo.toml
    if ($LASTEXITCODE) {throw 'Build failed'}
    $exe = './crates/cad-solidcraft/target/debug/solidarcad-step.exe'
    $dir = "tmp/p0-$([guid]::NewGuid())"
    New-Item -ItemType Directory $dir | Out-Null
    foreach ($width in 80,100) {
        & $exe $width "$dir/plate-$width.step"
        if ($LASTEXITCODE) {throw "STEP export failed: $width"}
    }
    foreach ($width in 24,26) {
        & $exe $width "$dir/invalid.step"
        if ($LASTEXITCODE -ne 1 -or (Test-Path "$dir/invalid.step")) {throw "Invalid width accepted: $width"}
    }
    if (Test-Path tmp/checkdeps/OCP) { $env:PYTHONPATH="$PWD\tmp\checkdeps;$env:PYTHONPATH" }
    & $Python tests/p0_step.py $dir
    if ($LASTEXITCODE) {throw 'STEP inspection failed'}
    Write-Output "Verified files in $dir"
} finally { Pop-Location }
