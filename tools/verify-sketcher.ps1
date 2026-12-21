# PowerShell 7. Check the packaged executable against both project fixtures.
param([string]$Build = 'output/Kinetra-0.8.0-preview.5-win64-desktop')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    $exe = Join-Path (Resolve-Path -LiteralPath $Build) 'Kinetra.exe'
    if (!(Test-Path -LiteralPath $exe)) { $exe = Join-Path $Build 'SolidarCAD.exe' }
    $work = Join-Path 'tmp' ('sketcher-check-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $work | Out-Null
    foreach ($case in 'history','parameters') {
        $base = Get-Content -LiteralPath "$Build/sketch-$case.sldrcad" -Raw -Encoding utf8 | ConvertFrom-Json -Depth 100
        $var = @($base.variables | Where-Object name -eq 'W')
        if ($var.Count -ne 1) {throw "Missing or ambiguous W in $case"}
        foreach ($width in 80,100) {
            $var[0].expression = "$width mm"
            $id = "$case-$width"
            $project = "$work/$id.sldrcad"
            $base | ConvertTo-Json -Depth 100 | Set-Content -LiteralPath $project -Encoding utf8NoBOM
            & $exe --sketch $project sketch:1 view "$work/$id.svg" | Out-Null
            if ($LASTEXITCODE) {throw "SVG export failed for $id"}
            & $exe --export-components $project "$work/$id" | Out-Null
            if ($LASTEXITCODE) {throw "STEP export failed for $id"}
            $volume = if ($case -eq 'history') {$width*$width*4-216} else {$width*$width*$width/20}
            $diameter = $width/5
            $expected = if ($case -eq 'history') {2} else {1}
            $svg = Get-Content -LiteralPath "$work/$id.svg" -Raw -Encoding utf8
            $count = [regex]::Matches($svg, "Ø$diameter(?![0-9])").Count
            $csv = Get-Content -LiteralPath "$work/$id/components.csv" -Raw -Encoding utf8
            if ($count -ne $expected -or $csv -notmatch "(?<![0-9])$volume[,.]0000(?![0-9])") {
                throw "Wrong diameter or volume for $id. Got $count dimension(s), $csv"
            }
            if (!(Get-ChildItem -LiteralPath "$work/$id" -Filter '*.step' -File | Where-Object Length -gt 0)) {throw "Missing STEP for $id"}
            Write-Output "$id  Ø$diameter × $count  V=$volume"
        }
    }
    Write-Output $work
} finally {
    Pop-Location
}
