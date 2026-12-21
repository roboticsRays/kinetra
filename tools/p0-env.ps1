# Dot-source from PowerShell 7. Changes apply only to this shell.
$root = Split-Path $PSScriptRoot
$env:CARGO_HOME = "$root\tmp\cargo"
$env:PATH = "$root\tmp\rust\bin;$root\tmp\rust\lib\rustlib\x86_64-pc-windows-gnu\bin;$env:PATH"
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:PATH = "$root\tmp\mingw64\bin;$root\tmp\rust\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:PATH"
if (Test-Path "$root/tmp/toolcc") {
 $env:CC_x86_64_pc_windows_gnu="$root/tools/zig-cc.cmd"
 $env:ZIG_GLOBAL_CACHE_DIR="$root/tmp/zg"
 $env:ZIG_LOCAL_CACHE_DIR="$root/tmp/zl"
}
$env:RUST_MIN_STACK='33554432'
