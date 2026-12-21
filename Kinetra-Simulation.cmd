@echo off
pushd "%~dp0"
if exist "output\Kinetra-Simulation\DriveBot\project.sldrproj" (
    start "" "%~dp0output\Kinetra-0.8.0-preview.9-win64-desktop\Kinetra.exe" --simulation "output\Kinetra-Simulation\DriveBot\project.sldrproj"
) else (
    start "" "%~dp0output\Kinetra-0.8.0-preview.9-win64-desktop\Kinetra.exe" --simulation "%~dp0output\Kinetra-0.8.0-preview.9-win64-desktop\DriveBot\DriveBot.ino"
)
popd
