@echo off
if "%~1"=="" (
    start "" "%~dp0Kinetra.exe" --simulation "%~dp0ServoBench\project.sldrproj"
) else (
    start "" "%~dp0Kinetra.exe" --simulation %*
)
