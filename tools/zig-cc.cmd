@echo off
setlocal
set "cc_args=%*"
"%~dp0..\tmp\toolcc\ziglang\zig.exe" cc -target x86_64-windows-gnu %cc_args:x86_64-pc-windows-gnu=x86_64-windows-gnu%
