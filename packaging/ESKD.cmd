@echo off
if "%~1"=="" (
    start "" "%~dp0Kinetra.exe" --edit-drawing "%~dp0flange.sldrcad"
) else (
    start "" "%~dp0Kinetra.exe" --edit-drawing "%~f1"
)
