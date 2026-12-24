@echo off
if "%~1"=="" (
    start "" "%~dp0Kinetra.exe" --edit-drawing "%~dp0eskd-local.sldrcad"
) else (
    start "" "%~dp0Kinetra.exe" --edit-drawing "%~f1"
)
