# PowerShell 7, Windows x64. Keep results from the actual executable built by Cargo.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    . ./tools/p0-env.ps1
    $manifest = "crates/cad-solidcraft/Cargo.toml"
    $records = cargo test --manifest-path $manifest --release --locked --offline -p solidarcad-desktop --bin solidarcad-desktop --no-run --message-format=json
    if ($LASTEXITCODE) {throw 'Build failed'}
    $artifact = $records | ConvertFrom-Json | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'solidarcad-desktop' -and $_.profile.test -and $_.executable
    } | Select-Object -Last 1
    if (!$artifact) {throw 'No test executable'}
    $name = [IO.Path]::GetFileNameWithoutExtension($artifact.executable)
    $log = "tmp/sketcher-benchmark-$(Get-Date -Format yyyyMMdd-HHmmss).txt"
    & $artifact.executable drag_scaling --ignored --nocapture --test-threads=1 2>&1 | ForEach-Object {
        $p = Get-Process -Name $name -ErrorAction SilentlyContinue | Sort-Object StartTime -Descending | Select-Object -First 1
        "$_ peak_mb=$([math]::Round($p.PeakWorkingSet64 / 1048576))"
    } | Tee-Object -FilePath $log
    if ($LASTEXITCODE -or (Select-String -Path $log -Pattern 'series=').Count -ne 15) {throw 'Incomplete benchmark'}
    Write-Output $log
} finally {
    Pop-Location
}
