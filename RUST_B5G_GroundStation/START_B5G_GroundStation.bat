@echo off
chcp 65001 >nul
rem B5G GroundStation launcher: all paths are relative to this file, so the folder can be unzipped anywhere
cd /d "%~dp0"
if /I "%PROCESSOR_ARCHITECTURE%"=="ARM64" (set "EXE=dist\B5G_GroundStation-arm64.exe") else (set "EXE=dist\B5G_GroundStation-x64.exe")
if not exist "%EXE%" (
  echo [ERROR] %EXE% not found. Keep the dist folder next to this file.
  pause
  exit /b 1
)
if not exist "data\dem" mkdir "data\dem"
"%EXE%" --data "%~dp0data" %*
pause
