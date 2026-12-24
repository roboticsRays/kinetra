# PowerShell 7, Windows x64. Run from repository root.
$ErrorActionPreference = 'Stop'
if (!(Test-Path tools/p0-env.ps1)) {throw 'Run from Кинетра root'}
New-Item -ItemType Directory -Force tmp/sc | Out-Null
function Get-PinnedArchive($url,$file,$hash) {
    if (!(Test-Path $file)) {curl.exe --retry 3 -fsSL $url -o $file}
    if ((Get-FileHash $file).Hash -ne $hash) {throw "SHA256 mismatch: $file"}
}
Get-PinnedArchive 'https://static.rust-lang.org/dist/channel-rust-1.95.0.toml' 'tmp/rust.toml' '821FF14E4C4A1CBE1E8915F35AFF0A3FBBDF8D293AD48AB8F31E3B0440C581F9'
$manifest=Get-Content tmp/rust.toml -Raw
New-Item -ItemType Directory -Force tmp/rust | Out-Null
foreach($name in 'rustc','rust-std','rust-mingw','cargo','rustfmt-preview','clippy-preview'){
$part=$manifest.Split("[pkg.$name.target.x86_64-pc-windows-gnu]")[1].Split('[')[0]
$url=[regex]::Match($part,'xz_url = "([^"]+)"').Groups[1].Value
$hash=[regex]::Match($part,'xz_hash = "([^"]+)"').Groups[1].Value
$file="tmp/$name.tar.xz"
if(!(Test-Path $file) -or (Get-FileHash $file).Hash -ne $hash){curl.exe --retry 3 -fsSL $url -o $file}
if((Get-FileHash $file).Hash -ne $hash){throw $name}
$component=if($name -eq 'rust-std'){'rust-std-x86_64-pc-windows-gnu'}else{$name}
tar.exe -xf $file -C tmp/rust --strip-components 2 "*/$component/*"
if($LASTEXITCODE){throw $component}
Write-Output $name
}
Get-PinnedArchive 'https://codeload.github.com/tangency-labs/solidcraft/tar.gz/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9' 'tmp/sc.tar.gz' '387E1A7607739D2D81C19D664248850F9F91D9BA660D03D838913205E4C388F2'
if (!(Test-Path tmp/sc/crates/engine/src/lib.rs) -or !(Test-Path tmp/sc/solidcore)) {
    tar.exe -xf tmp/sc.tar.gz -C tmp/sc --strip-components 1 --exclude '*/crates/solidcore/LICENSE' --exclude '*/crates/solidcore/NOTICE' --exclude '*/crates/solidcore/ATTRIBUTION.md' --exclude '*/.claude/skills'
    if ($LASTEXITCODE) {throw 'SolidCore extraction failed'}
}
foreach($file in 'LICENSE','NOTICE','ATTRIBUTION.md'){
    $dest="tmp/sc/solidcore/crates/solidcore/$file"
    if (!(Test-Path $dest)) {Copy-Item "tmp/sc/solidcore/$file" $dest}
}
& ./tools/prepare-solidcraft.ps1
$packages = @{
    'binutils-2.47-5'='A5E6DE675BCD9D47BDB94F555AB6AF9589A4C7DC813AB053C1C9C71F4AA03406'
    'gettext-runtime-1.0-1'='BE68D7F260633284B910C588C6D82EE304A81C8817A686D2CD9DF83F872C27AF'
    'libiconv-1.19.1-1'='50E915AA36FDBE6C84ACC8954E939275609BA051CDB4EEEFF3884453C28EFDE0'
    'zlib-1.4-3'='5B9D8501886814D21A621635C28855737218C21DAC97701A71B66E4AE8CD5E7E'
    'zstd-1.5.7-2'='1ADD6705B344664F6ACA108C85F79AB5BDD9E1162662BB06A4CF40A34F6E0907'
}
foreach ($pkg in $packages.Keys) {
    Get-PinnedArchive "https://repo.msys2.org/mingw/mingw64/mingw-w64-x86_64-$pkg-any.pkg.tar.zst" "tmp/$pkg.zst" $packages[$pkg]
    tar.exe -xf "tmp/$pkg.zst" -C tmp 'mingw64/bin/*'
    if ($LASTEXITCODE) {throw "Extraction failed: $pkg"}
}
if (!(Test-Path tmp/toolcc/ziglang/zig.exe) -and !(Get-Command gcc -ErrorAction SilentlyContinue)) {
    python -m pip install --no-deps --target tmp/toolcc ziglang==0.13.0
    if ($LASTEXITCODE) {throw 'Install Zig 0.13.0 or a MinGW C compiler'}
}
. ./tools/p0-env.ps1
cargo fetch --locked --manifest-path crates/cad-solidcraft/Cargo.toml
if ($LASTEXITCODE) {throw 'Cargo fetch failed'}
