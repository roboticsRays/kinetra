param([string]$Python = 'python')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    & $Python -m PyInstaller --clean --noconfirm --onefile --windowed --name Kinetra --icon assets/ui/kinetra.ico --add-data "assets/ui/kinetra-logo.png;." --add-data "assets/ui/kinetra-icon.png;." --distpath output/windows --specpath tmp --workpath tmp/pyibuild apps/desktop/solidarcad.py
    if ($LASTEXITCODE) {throw 'Ошибка сборки'}
    $p=Start-Process -FilePath '.\output\windows\Kinetra.exe' -WindowStyle Hidden -ArgumentList '--test' -PassThru -Wait
    if ($p.ExitCode) {throw 'Ошибка самопроверки'}
} finally {Pop-Location}
Copy-Item -LiteralPath "$PSScriptRoot/../output/windows/Kinetra.exe" -Destination "$PSScriptRoot/../output/Kinetra.exe" -Force
