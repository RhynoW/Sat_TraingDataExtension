@echo off
rem Launch SatViz in Pixel Streaming mode (no local window; video goes to the browser).
rem Requires: 1) SatDashboard running at http://127.0.0.1:5013  2) start_signalling.bat running.
rem Edit UE_ROOT if Unreal is not installed in the Epic Launcher default location.
set UE_ROOT=C:\Program Files\Epic Games\UE_5.7
set PROJ=%~dp0..\SatViz\SatViz.uproject
"%UE_ROOT%\Engine\Binaries\Win64\UnrealEditor.exe" "%PROJ%" -game -log ^
  -PixelStreamingURL=ws://127.0.0.1:8888 -RenderOffScreen -ResX=1920 -ResY=1080 -ForceRes ^
  -AudioMixer
