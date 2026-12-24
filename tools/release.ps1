# PowerShell 7. Build and verify a local Windows x64 distribution.
param([ValidatePattern('^[a-z0-9-]+$')][string]$Variant, [switch]$Installer,
      [string]$TargetDir = 'crates/cad-solidcraft/target')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    . ./tools/p0-env.ps1
    & ./tools/prepare-solidcraft.ps1
    $python = (Get-Command python -ErrorAction SilentlyContinue | Select-Object -First 1).Source
    if (!$python) { $python = (Get-Command python3 -ErrorAction Stop).Source }
    & $python -m unittest discover -s website -p test_sync.py
    if ($LASTEXITCODE) {throw 'Website sync tests failed'}
    $manifest = "crates/cad-solidcraft/Cargo.toml"
    cargo build --target-dir $TargetDir --manifest-path $manifest --release --locked --offline -p kinetra-desktop
    if ($LASTEXITCODE) {throw 'Build failed'}
    cargo test --target-dir $TargetDir --manifest-path $manifest --release --locked --offline --workspace
    if ($LASTEXITCODE) {throw 'Release tests failed'}
    cargo test --workspace --offline --locked
    if ($LASTEXITCODE) {throw 'Workspace tests failed'}
    $binary = Join-Path $TargetDir 'release/kinetra-desktop.exe'
    $version = (Get-Item -LiteralPath $binary).VersionInfo.ProductVersion
    if (!$version) {throw 'No version in the Windows executable'}
    if (!$Variant) { $Variant = 'desktop' }
    $name = "Kinetra-$version-win64-$Variant"
    $dest = "output/$name"
    if (Test-Path "$dest/Kinetra.exe") {
        $name += '-' + (Get-Date -Format yyyyMMdd-HHmmss)
        $dest = "output/$name"
    }
    New-Item -ItemType Directory -Path "$dest/licenses" -Force | Out-Null
    & ./tmp/mingw64/bin/strip.exe --strip-all -o "$dest/Kinetra.exe" $binary
    if ($LASTEXITCODE) {throw 'Packaging failed'}
    cargo run --target-dir $TargetDir --manifest-path $manifest --release --locked --offline -p kinetra-desktop --example audit_step -- "$dest/Kinetra.exe" --strict > "output/$name-step.csv"
    if ($LASTEXITCODE) {throw 'STEP reimport failed'}
    Copy-Item assets/ui/kinetra.ico $dest
    foreach ($sample in 'support','flange','studio','face-demo','pattern','assembly','mated','interference','fit','section','spec','sketcher','sketch-3d','sketch-sector','sketch-snaps','sketch-locked','sketch-parameters','sketch-history') {
        Copy-Item "examples/$sample.sldrcad" $dest
    }
    Copy-Item examples/view3d.sldrcad $dest
    Copy-Item examples/view3d-motion.sldrcad $dest
    foreach ($sample in 'cells','fingers','tabs','beads','bolts','cells-result','motion-result','fingers-result','tabs-result','beads-result') {
        Copy-Item "examples/view3d-$sample.sldrcad" $dest
    }
    Copy-Item examples/view3d-repair.step $dest
    Copy-Item examples/step-stl-block.stl,docs/step-stl.md $dest
    Copy-Item examples/view3d-datum-marker.sldrcad $dest
    Copy-Item examples/view3d-cascade-before.sldrcad $dest
    Copy-Item examples/view3d-cascade-after.sldrcad $dest
    Copy-Item examples/view3d-folders.sldrcad,examples/view3d-folders-moved.sldrcad,examples/view3d-folders-lifted.sldrcad $dest
    Copy-Item examples/view3d-delete-23.sldrcad,examples/view3d-delete-45.sldrcad,examples/view3d-delete-2345.sldrcad,examples/view3d-delete-3.sldrcad $dest
    Copy-Item examples/view3d-split-marker.sldrcad $dest
    Copy-Item examples/view3d-marker-result.sldrcad $dest
    Copy-Item examples/view3d-mates-result.sldrcad,examples/view3d-nested.sldrcad $dest
    Copy-Item examples/view3d-history.sldrcad $dest
    Copy-Item examples/view3d-tools.sldrcad $dest
    Copy-Item examples/view3d-cut.sldrcad $dest
    Copy-Item examples/view3d-sequence.sldrcad,examples/view3d-rays.sldrcad,examples/view3d-patches.sldrcad,examples/view3d-patches-result.sldrcad $dest
    Copy-Item examples/view3d-chain.sldrcad $dest
    Copy-Item examples/view3d-chain-result.sldrcad $dest
    Copy-Item examples/view3d-params.sldrcad $dest
    Copy-Item examples/view3d-multi.sldrcad $dest
    Copy-Item examples/view3d-multi-result.sldrcad,examples/view3d-support.sldrcad,examples/view3d-config.sldrcad,examples/view3d-sections.sldrcad $dest
    Copy-Item examples/view3d-pipe-result.sldrcad,examples/view3d-sweep-result.sldrcad,examples/view3d-loft-result.sldrcad $dest
    & "$dest/Kinetra.exe" --export-components "$dest/view3d-sequence.sldrcad" "$dest/SequenceSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Test-Path "$dest/SequenceSTEP/part-002.step") -or !(Select-String '7214' "$dest/SequenceSTEP/components.csv" -Quiet)) {throw 'Interleaved assembly fixture failed'}
    & "$dest/Kinetra.exe" --export-components "$dest/view3d-tools.sldrcad" "$dest/ToolsSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Test-Path "$dest/ToolsSTEP/part-002.step") -or !(Select-String '8000' "$dest/ToolsSTEP/components.csv" -Quiet)) {throw 'Cutting tool fixture failed'}
    & "$dest/Kinetra.exe" --export-components "$dest/view3d-history.sldrcad" "$dest/RollbackSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Select-String '46115' "$dest/RollbackSTEP/components.csv" -Quiet)) {throw 'Rollback fixture check failed'}
    & "$dest/Kinetra.exe" --export-components "$dest/view3d.sldrcad" "$dest/View3dSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Select-String '51656' "$dest/View3dSTEP/components.csv" -Quiet)) {throw '3D fixture volume check failed'}
    Copy-Item examples/extrusion.sldrcad $dest
    Copy-Item examples/flange-sketch.sldrcad,docs/sketcher-ui-r55.md,packaging/Sketch.cmd $dest
    Copy-Item examples/Манипулятор.sldrcad,docs/view3d-r56.md,packaging/3D.cmd $dest
    Copy-Item examples/kinematic-pairs.sldrcad,docs/view3d-r57.md,packaging/Pairs.cmd $dest
    Copy-Item examples/linked-motion.sldrcad,docs/assembly-tools.md,docs/assembly-performance.md,packaging/MotionLink.cmd $dest
    Copy-Item examples/crank-slider.sldrcad,packaging/CrankSlider.cmd $dest
    Copy-Item examples/mechanism-bank.sldrcad,packaging/Mechanisms.cmd,examples/parameter-formulas.sldrcad $dest
    Copy-Item docs/parameter-formulas.md,docs/shared-parameters.md,docs/parametric-rebuild.md,docs/timeline-repair.md,docs/team-projects.md,docs/assembly-guide.md $dest
    Copy-Item -LiteralPath 'docs/images' -Destination $dest -Recurse
    foreach ($sample in 'Общие параметры','Сборка') {
        New-Item -ItemType Directory -Path "$dest/$sample" | Out-Null
        Copy-Item "examples/$sample/*" -Include '*.xlsx','*.sldrcad','*.sldrproj' -Destination "$dest/$sample"
    }
    Copy-Item examples/configuration-family.sldrcad,docs/configurations.md,packaging/Configurations.cmd $dest
    Copy-Item examples/placed.sldrcad,docs/view3d-r58.md,packaging/Placed.cmd $dest
    Copy-Item examples/linear-guide.sldrcad,docs/view3d-r59.md,packaging/Slide.cmd $dest
    Copy-Item examples/limited-guide.sldrcad,examples/limited-ring.sldrcad,docs/view3d-r60.md,packaging/LimitedSlide.cmd,packaging/LimitedRotation.cmd $dest
    Copy-Item examples/cylindrical.sldrcad,docs/view3d-r61.md,docs/view3d-r62.md,packaging/Cylinder.cmd $dest
    Copy-Item examples/screw.sldrcad,docs/view3d-r63.md,packaging/Screw.cmd $dest
    Copy-Item examples/spherical.sldrcad,docs/view3d-r64.md,packaging/Spherical.cmd $dest
    Copy-Item examples/planar.sldrcad,docs/view3d-r66.md,packaging/Planar.cmd $dest
    Copy-Item examples/plate-pull.sldrcad,packaging/AutoExtrude.cmd $dest
    Copy-Item examples/stack-pull.sldrcad,packaging/MultiCut.cmd $dest
    Copy-Item examples/stack-join.sldrcad,packaging/MultiJoin.cmd $dest
    Copy-Item examples/turn.sldrcad,packaging/Revolve.cmd $dest
    Copy-Item examples/pipe-path.sldrcad,examples/pipe-result.sldrcad,docs/view3d-tools.md,packaging/Pipe.cmd $dest
    & "$dest/Kinetra.exe" --sketch "$dest/flange-sketch.sldrcad" sketch:1 view "$dest/flange-sketch.svg" | Out-Null
    if ($LASTEXITCODE -or !(Test-Path "$dest/flange-sketch.svg")) {throw 'Sketch example export failed'}
    Copy-Item examples/cylinder.sldrcad,docs/extrude-3d.md,packaging/Extrude.cmd $dest
    & "$dest/Kinetra.exe" --export-components "$dest/cylinder.sldrcad" "$dest/CylinderSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Select-String '628318[,.]53' "$dest/CylinderSTEP/components.csv" -Quiet)) {throw 'Extrusion cylinder volume check failed'}
    & "$dest/Kinetra.exe" --export-components "$dest/extrusion.sldrcad" "$dest/ExtrusionSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Select-String '25600' "$dest/ExtrusionSTEP/components.csv" -Quiet)) {throw 'Extrusion example volume check failed'}
    Copy-Item docs/project-workflow.md "$dest/README.md"
    Copy-Item docs/arduino-uno.md,docs/arduino-uno.png,docs/arduino-uno-empty.png,docs/arduino-uno-circuit.png,docs/arduino-uno-bends.png,docs/arduino-parts.png,docs/arduino-rainbow.png,docs/arduino-motor.png,docs/arduino-examples.png,docs/arduino-nano-examples.png,docs/arduino-devices.png,docs/arduino-servo.png,docs/arduino-n20.png,docs/arduino-power.png,docs/arduino-meters.png,docs/arduino-wire-colors.png,docs/arduino-scope.png,docs/arduino-scope-panel.png,docs/arduino-scope-zoom.png,docs/arduino-serial.png,docs/arduino-serial-sg90.png,docs/arduino-cnc-shield.png,docs/arduino-stepper.png,packaging/Uno.cmd $dest
    Copy-Item docs/modify-3d.md,docs/construction-3d.md $dest
    Copy-Item examples/modify-advanced.sldrcad,packaging/Modify.cmd $dest
    Copy-Item examples/array-rect.sldrcad,examples/array-circular.sldrcad,examples/array-path.sldrcad,examples/array-arc.sldrcad,examples/array-sketch.sldrcad,docs/arrays-3d.md $dest
    Copy-Item examples/array-rect-skip.sldrcad,examples/array-circular-skip.sldrcad,examples/array-path-skip.sldrcad $dest
    Copy-Item examples/tapered-cap.sldrcad,examples/spatial-draft.sldrcad,examples/patches.sldrcad $dest
    Copy-Item examples/spatial-path.sldrcad,examples/patches-g2.sldrcad,examples/patches-variable.sldrcad,examples/rebuilt-lattice.sldrcad $dest
    Copy-Item docs/robot-simulation.md,docs/assembly-simulation.png,docs/assembly-placement.png,packaging/Simulation.cmd $dest
    function Copy-KinetraSample([string]$Name) {
        # Tests and shared projects may leave a local checkout label.
        $folder = New-Item -ItemType Directory -Path "$dest/$Name"
        Get-ChildItem -LiteralPath "examples/$Name" |
            Where-Object Name -ne '.kinetra-locks' |
            Copy-Item -Destination $folder.FullName -Recurse
    }
    foreach ($demo in 'ServoBench','TTWheel','TTRover','LineRover','SonarRover') {
        Copy-KinetraSample $demo
    }
    Copy-Item docs/sonar-start.png,docs/sonar-run.png,docs/sonar-cad.png,docs/sonar-circuit.png,packaging/SonarRover.cmd $dest
    Copy-Item docs/line-run.png,docs/line-follow.png,docs/line-optics.png,docs/line-circuit.png,packaging/LineRover.cmd $dest
    Copy-Item docs/rover-forward.png,docs/rover-follow.png,packaging/TTRover.cmd $dest
    Copy-Item docs/tt-wheel.png,docs/tt-mate.png,docs/tt-reverse.png,packaging/TTWheel.cmd $dest
    foreach ($demo in 'Blink','TrafficLight','Rainbow','Dimmer','LevelMeter','RCTimer','MotorTT','MotorKnob','TwinDrive','DriveBot','NanoSweep','ServoKnob','NanoN20','Meters','Scope','SerialLed','SerialSG90','Stepper','CncShield') {
        Copy-KinetraSample $demo
    }
    Copy-Item docs/sketcher-solidcraft-parity.md $dest
    Copy-Item docs/view3d-audit.md,docs/view3d-matrix.md,docs/solidcraft-063-commands.csv $dest
    Copy-Item docs/sketcher-implementation.md $dest
    New-Item -ItemType Directory -Path "$dest/Робот/Arduino" | Out-Null
    foreach ($item in 'project.sldrproj','Фланец.sldrcad','Сборка.sldrcad','Arduino/Arduino.ino') {
        Copy-Item -LiteralPath "examples/Робот/$item" -Destination "$dest/Робот/$item"
    }
    & "$dest/Kinetra.exe" --drawing "$dest/Робот/Сборка.sldrcad" "$dest/Робот/Сборка.pdf" | Out-Null
    if ($LASTEXITCODE -or !(Test-Path "$dest/Робот/Сборка.pdf")) {throw 'Robot drawing export failed'}
    Copy-Item docs/sketcher-verification-preview4.md $dest
    Copy-Item docs/sketcher-manual-preview5.md $dest
    Copy-Item docs/sketcher-preview5-release-check.md $dest
    Copy-Item docs/sketcher-preview5-retest-132732.md $dest
    Copy-Item docs/sketcher-native-preview5.txt $dest
    Copy-Item docs/sketcher-audit-0.7.3.md $dest
    Copy-Item docs/release-0.7.md $dest
    Copy-Item docs/release-0.6.md "$dest/release-0.6.md"
    Copy-Item assets/ui/Lucide-LICENSE.txt "$dest/licenses/"
    Copy-Item assets/eskd/OpenGost-LICENSE.txt "$dest/licenses/"
    Copy-Item packaging/ESKD.cmd,docs/eskd-editor.md,examples/eskd-manual.sldrcad,examples/eskd-styles.sldrcad,examples/eskd-housing.sldrcad,examples/eskd-cuts.sldrcad,examples/eskd-compound.sldrcad,examples/eskd-local.sldrcad $dest
    Copy-Item packaging/ArduinoDrawing.cmd,packaging/ArduinoWires.cmd $dest
    Copy-KinetraSample 'ArduinoDrawing'
    & "$dest/Kinetra.exe" --drawing "$dest/ArduinoDrawing/Wires.sldrcad" "$dest/ArduinoWires.pdf" | Out-Null
    if ($LASTEXITCODE -or !(Select-String -LiteralPath "$dest/ArduinoWires.pdf" -SimpleMatch '/Count 2 ' -Quiet)) {throw 'Expected two manually routed Arduino sheets'}
    & "$dest/Kinetra.exe" --drawing "$dest/ArduinoDrawing/project.sldrproj" "$dest/ArduinoDrawing.pdf" | Out-Null
    if ($LASTEXITCODE -or !(Select-String -LiteralPath "$dest/ArduinoDrawing.pdf" -SimpleMatch '/Count 3 ' -Quiet)) {throw 'Expected assembly and two Arduino circuit sheets'}
    foreach ($sample in 'flange','eskd-manual','eskd-styles','eskd-housing','eskd-cuts','eskd-compound','eskd-local') {
        & "$dest/Kinetra.exe" --drawing "$dest/$sample.sldrcad" "$dest/$sample.pdf" | Out-Null
        if ($LASTEXITCODE -or !(Test-Path "$dest/$sample.pdf")) {throw "ESKD drawing export failed $sample"}
    }
    Copy-Item docs/release-0.4.md $dest
    foreach($file in 'LICENSE-MIT','LICENSE-APACHE','NOTICE','THIRD-PARTY-LICENSES.txt','ATTRIBUTION.md'){
        Copy-Item "tmp/sc/$file" "$dest/licenses/SolidCraft-$file"
    }
    Copy-Item docs/release-0.3.md "$dest/release-0.3.md"
    Copy-Item docs/release-0.2.md "$dest/release-0.2.md"
    Copy-Item tmp/cargo/registry/src/*/epaint_default_fonts-0.31.1/fonts/UFL.txt "$dest/licenses/Ubuntu-Font-License.txt"
    foreach ($file in 'LICENSE','NOTICE','ATTRIBUTION.md') {
        Copy-Item "tmp/sc/solidcore/$file" "$dest/licenses"
    }
    $metadata = cargo metadata --manifest-path $manifest --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-gnu | ConvertFrom-Json
    if ($LASTEXITCODE) {throw 'Metadata failed'}
    $metadata.packages | Select-Object name,version,license,repository | Export-Csv "$dest/licenses/dependencies.csv" -NoTypeInformation
    foreach ($p in $metadata.packages) {
        if (!$p.source) {continue}
        $dir = Split-Path $p.manifest_path
        foreach ($f in (Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(license|copying|notice|copyright)')) {
            Copy-Item -LiteralPath $f.FullName -Destination "$dest/licenses/$($p.name)-$($p.version)-$($f.Name)"
        }
    }
    & "$dest/Kinetra.exe" --export-components "$dest/mated.sldrcad" "$dest/STEP" | Out-Null
    if ($LASTEXITCODE -or (Get-ChildItem "$dest/STEP/*.step").Count -ne 7) {throw 'Executable check failed'}
    foreach ($ext in 'svg','pdf','html') {
        & "$dest/Kinetra.exe" --drawing "$dest/mated.sldrcad" "$dest/assembly.$ext" | Out-Null
        if ($LASTEXITCODE -or !(Test-Path "$dest/assembly.$ext")) {throw "Drawing export failed $ext"}
    }
    foreach ($sample in 'fit','section') {
        & "$dest/Kinetra.exe" --drawing "$dest/$sample.sldrcad" "$dest/$sample.pdf" | Out-Null
        if ($LASTEXITCODE -or !(Test-Path "$dest/$sample.pdf")) {throw "Drawing export failed $sample"}
    }
    & "$dest/Kinetra.exe" --spec "$dest/fit.sldrcad" "$dest/spec.pdf" | Out-Null
    if ($LASTEXITCODE -or !(Test-Path "$dest/spec.pdf")) {throw "Specification export failed"}
    & "$dest/Kinetra.exe" --sketch-tools "$dest/sketch-tools.md" | Out-Null
    if ($LASTEXITCODE -or !(Test-Path "$dest/sketch-tools.md")) {throw 'Sketch registry failed'}
    foreach ($ext in 'svg','dxf') {
        & "$dest/Kinetra.exe" --sketch "$dest/sketcher.sldrcad" "$dest/sketcher.$ext" | Out-Null
        if ($LASTEXITCODE -or !(Test-Path "$dest/sketcher.$ext")) {throw "Sketch export failed $ext"}
    }
    & "$dest/Kinetra.exe" --export-components "$dest/sketcher.sldrcad" "$dest/SketchSTEP" | Out-Null
    if ($LASTEXITCODE) {throw 'Sketch STEP export failed'}
    & "$dest/Kinetra.exe" --export-components "$dest/sketch-sector.sldrcad" "$dest/SectorSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Select-String '628[,.]3185' "$dest/SectorSTEP/components.csv" -Quiet)) {throw 'Rational spline volume check failed'}
    & "$dest/Kinetra.exe" --export-components "$dest/sketch-parameters.sldrcad" "$dest/ParameterSTEP" | Out-Null
    if ($LASTEXITCODE -or !(Select-String '25600' "$dest/ParameterSTEP/components.csv" -Quiet)) {throw 'Parameter example volume check failed'}
    & "$dest/Kinetra.exe" --sketch "$dest/sketch-parameters.sldrcad" sketch:1 view "$dest/parameters-view.svg" | Out-Null
    if ($LASTEXITCODE -or !(Select-String 'class="CENTER"' "$dest/parameters-view.svg" -Quiet)) {throw 'Centerline export check failed'}
    & "$dest/Kinetra.exe" --sketch "$dest/sketch-3d.sldrcad" sketch:1 xz "$dest/spatial-xz.dxf" | Out-Null
    if ($LASTEXITCODE -or !(Select-String 'LINE' "$dest/spatial-xz.dxf" -Quiet)) {throw 'Explicit 3D projection failed'}
    & "$dest/Kinetra.exe" --sketch "$dest/sketch-parameters.sldrcad" body:1 selected "$dest/selected.svg" | Out-Null
    if ($LASTEXITCODE -or !(Select-String 'data-solidarcad-center' "$dest/selected.svg" -Quiet)) {throw 'Selected region export failed'}
    & "$dest/Kinetra.exe" --export-components "$dest/sketch-history.sldrcad" "$dest/HistorySTEP" | Out-Null
    if ($LASTEXITCODE -or !(Select-String '25384' "$dest/HistorySTEP/components.csv" -Quiet)) {throw 'History example volume check failed'}
    & "$dest/Kinetra.exe" --sketch "$dest/sketch-history.sldrcad" sketch:1 view "$dest/history-view.svg" | Out-Null
    if ($LASTEXITCODE -or ([regex]::Matches((Get-Content -LiteralPath "$dest/history-view.svg" -Raw -Encoding utf8), 'Ø16')).Count -ne 2) {throw 'Pasted dimension check failed'}
    if (Get-ChildItem -LiteralPath $dest -Recurse -Force -Filter '.kinetra-locks') {
        throw 'Unexpected checkout metadata in release'
    }
    Get-ChildItem $dest -Recurse -File | Get-FileHash | ForEach-Object {
        $_.Hash + '  ' + [IO.Path]::GetRelativePath((Resolve-Path $dest).Path,$_.Path)
    } | Set-Content "$dest/SHA256SUMS.txt"
    Compress-Archive -LiteralPath $dest -DestinationPath "output/$name.zip" -CompressionLevel Optimal
    Get-FileHash "output/$name.zip","$dest/Kinetra.exe"
    & ./tools/verify-windows.ps1 -Archive "output/$name.zip"
    if ($Installer) { & ./tools/installer.ps1 -Build $dest }
} finally {Pop-Location}
