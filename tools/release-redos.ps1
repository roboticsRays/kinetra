# PowerShell 7 x64. Start with the project's Windows toolchain from p0-setup.ps1.
param([string]$Python = 'python', [ValidateSet('redos','arch')][string]$Distribution = 'redos')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    . ./tools/p0-env.ps1
    if (!(Test-Path tmp/rust/bin/rustc.exe) -or !(Test-Path tmp/sc/solidcore)) {
        throw 'Run tools/p0-setup.ps1 first'
    }
    if (!(Test-Path tmp/toolcc/ziglang/zig.exe)) {
        & $Python -m pip install --no-deps --target tmp/toolcc ziglang==0.13.0
        if ($LASTEXITCODE) {throw 'Install Zig 0.13.0 in tmp/toolcc'}
    }
    New-Item -ItemType Directory -Force tmp/murom | Out-Null
    function Get-MuromArchive($url, $file, $digest) {
        if (!(Test-Path $file) -or (Get-FileHash $file).Hash -ne $digest) {
            curl.exe --retry 3 -fsSL $url -o $file
            if ($LASTEXITCODE -or (Get-FileHash $file).Hash -ne $digest) {
                throw "Download or checksum failed: $file"
            }
        }
    }
    if (!(Test-Path 'tmp/rust/lib/rustlib/x86_64-unknown-linux-gnu/lib/libstd-*.rlib')) {
        Get-MuromArchive 'https://static.rust-lang.org/dist/2026-04-16/rust-std-1.95.0-x86_64-unknown-linux-gnu.tar.xz' 'tmp/murom/stdlib.tar.xz' '047EA7098803D3500FA1072E9CEE5392697E21525559E4458128A2BF874AA382'
        tar.exe -xf tmp/murom/stdlib.tar.xz -C tmp/rust --strip-components 2 '*/rust-std-x86_64-unknown-linux-gnu/lib/*'
        if ($LASTEXITCODE) {throw 'Linux target extraction failed'}
    }
    Get-MuromArchive 'https://github.com/goreleaser/nfpm/releases/download/v2.49.2/nfpm_2.49.2_Windows_x86_64.zip' 'tmp/murom/nfpm.zip' 'BFF0281EA31E9606B203809750309073B7A721BAC09E6D866B9B917125C73AA0'
    tar.exe -xf tmp/murom/nfpm.zip -C tmp/murom nfpm.exe
    if ($LASTEXITCODE) {throw 'nFPM extraction failed'}

    rustc --edition 2024 packaging/redos/zig.rs -o tmp/murom/cc.exe
    if ($LASTEXITCODE) {throw 'Building the Zig adapter failed'}
    Copy-Item tmp/murom/cc.exe tmp/murom/ar.exe
    $env:PATH = "$root/tmp/murom;$env:PATH"
    $env:ZIG_GLOBAL_CACHE_DIR = "$root/tmp/murom/cache"
    $env:ZIG_LOCAL_CACHE_DIR = "$root/tmp/murom/local"
    $env:CC_x86_64_unknown_linux_gnu = "$root/tmp/murom/cc.exe"
    $env:AR_x86_64_unknown_linux_gnu = "$root/tmp/murom/ar.exe"
    $env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = $env:CC_x86_64_unknown_linux_gnu
    $env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "--remap-path-prefix=$root=/src/kinetra"
    & $Python "packaging/$Distribution/build.py"
    if ($LASTEXITCODE) {throw "Linux package build failed for $Distribution"}
} finally {
    Pop-Location
}
