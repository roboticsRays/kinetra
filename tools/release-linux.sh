#!/usr/bin/env bash
# Run with bash from a Linux checkout with Rust 1.95 and native build tools.
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# > 1 )) || [[ $# -eq 1 && $1 != --rpm && $1 != --arch ]]; then
    echo "Usage: bash tools/release-linux.sh [--rpm|--arch]" >&2
    exit 2
fi
archive=tmp/sc.tar.gz
mkdir -p tmp/sc output
if [[ ! -d tmp/sc/solidcore || ! -d tmp/sc/crates/engine ]]; then
    if [[ ! -f $archive ]]; then
        curl --retry 3 -fsSL https://codeload.github.com/tangency-labs/solidcraft/tar.gz/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9 -o "$archive"
    fi
    echo "387E1A7607739D2D81C19D664248850F9F91D9BA660D03D838913205E4C388F2  $archive" | sha256sum --check
    tar -xzf "$archive" -C tmp/sc --strip-components=1
fi
for patch in tools/solidcraft-finger.patch tools/solidcore-section.patch tools/solidcore-ellipse.patch; do
    if ! git apply --reverse --check --directory=tmp/sc --ignore-space-change "$patch" 2>/dev/null; then
        git apply --directory=tmp/sc --ignore-space-change "$patch"
    fi
done
python3 -m unittest discover -s website -p test_sync.py
cargo test --locked --workspace
if [[ ${1:-} == --rpm ]]; then
    exec python3 packaging/redos/build.py
elif [[ ${1:-} == --arch ]]; then
    exec python3 packaging/arch/build.py
fi
manifest=crates/cad-solidcraft/Cargo.toml
cargo test --manifest-path "$manifest" --release --workspace --locked
cargo build --manifest-path "$manifest" --release --locked -p kinetra-desktop
version=$(sed -n 's/^version = "\(.*\)"/\1/p' apps/desktop/Cargo.toml)
dist="output/Kinetra-$version-linux-$(uname -m)"
mkdir "$dist"
cp crates/cad-solidcraft/target/release/kinetra-desktop "$dist/Kinetra"
cargo run --manifest-path "$manifest" --release --locked -p kinetra-desktop --example audit_step -- "$dist/Kinetra" --strict > "$dist-step.csv"
cp examples/{support,flange,assembly,studio,pattern,face-demo,mated,interference,fit,section,spec,sketcher,sketch-3d,sketch-sector,sketch-snaps,sketch-locked}.sldrcad "$dist/"
cp examples/pipe-{path,result}.sldrcad "$dist/"
cp examples/linked-motion.sldrcad examples/crank-slider.sldrcad docs/assembly-tools.md docs/assembly-performance.md "$dist/"
cp examples/{mechanism-bank,parameter-formulas,eskd-housing,eskd-cuts,eskd-compound,eskd-local}.sldrcad "$dist/"
cp docs/{parameter-formulas,shared-parameters,parametric-rebuild,timeline-repair,team-projects,assembly-guide}.md "$dist/"
cp -r docs/images "$dist/"
mkdir -p "$dist/Общие параметры" "$dist/Сборка"
cp "examples/Общие параметры/"*.{xlsx,sldrcad,sldrproj} "$dist/Общие параметры/"
cp examples/Сборка/*.sldrcad "$dist/Сборка/"
cp examples/configuration-family.sldrcad docs/configurations.md "$dist/"
cp docs/release-0.7.md "$dist/README.md"
cp docs/release-0.6.md "$dist/"
cp docs/release-0.4.md "$dist/"
mkdir "$dist/licenses"
cp assets/ui/Lucide-LICENSE.txt "$dist/licenses/"
cp assets/eskd/OpenGost-LICENSE.txt "$dist/licenses/"
cp tmp/sc/{LICENSE-MIT,LICENSE-APACHE,NOTICE,THIRD-PARTY-LICENSES.txt,ATTRIBUTION.md} "$dist/licenses/"
"$dist/Kinetra" --sketch-tools "$dist/sketch-tools.md"
"$dist/Kinetra" --sketch "$dist/sketcher.sldrcad" "$dist/sketcher.svg"
"$dist/Kinetra" --sketch "$dist/sketcher.sldrcad" "$dist/sketcher.dxf"
"$dist/Kinetra" --export-components "$dist/sketcher.sldrcad" "$dist/SketchSTEP"
"$dist/Kinetra" --export-components "$dist/sketch-sector.sldrcad" "$dist/SectorSTEP"
grep -Eq '628[,.]3185' "$dist/SectorSTEP/components.csv"
cp docs/release-0.3.md "$dist/"
cp docs/release-0.2.md "$dist/"
cp tmp/sc/solidcore/{LICENSE,NOTICE,ATTRIBUTION.md} "$dist/"
"$dist/Kinetra" --export-components "$dist/mated.sldrcad" "$dist/STEP"
for ext in pdf svg html; do
    "$dist/Kinetra" --drawing "$dist/mated.sldrcad" "$dist/assembly.$ext"
done
test "$(find "$dist/STEP" -name '*.step' | wc -l)" -eq 7
for sample in fit section; do
    "$dist/Kinetra" --drawing "$dist/$sample.sldrcad" "$dist/$sample.pdf"
done
"$dist/Kinetra" --spec "$dist/fit.sldrcad" "$dist/spec.pdf"
tar -czf "$dist.tar.gz" -C output "$(basename "$dist")"
sha256sum "$dist.tar.gz"
