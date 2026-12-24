# Apply to a clean pinned SolidCraft tree or verify a previous application.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    $patches = @(
        @('tools/solidcraft-finger.patch','crates/feature-fabrication/src/finger_joint.rs','let through = 1e-3_f64;'),
        @('tools/solidcore-section.patch','solidcore/crates/solidcore-kernel/src/prism/section.rs','if face_normal.dot(n).abs() < 1.0 - 1e-9'),
        @('tools/solidcore-ellipse.patch','solidcore/crates/solidcore-step-export/src/lib.rs','fn cylindrical_trim(')
    )
    foreach ($entry in $patches) {
        $patch, $source, $marker = $entry
        $target = "tmp/sc/$source"
        if (!(Test-Path -LiteralPath $target)) { throw 'Run tools/p0-setup.ps1 first' }
        if (!(Select-String -LiteralPath $target -SimpleMatch $marker -Quiet)) {
            git apply --directory=tmp/sc --ignore-space-change $patch
            if ($LASTEXITCODE) {throw "Cannot apply $patch"}
        }
        git apply --reverse --check --directory=tmp/sc --ignore-space-change $patch
        if ($LASTEXITCODE) {throw "Unexpected version of $source"}
    }
} finally {Pop-Location}
