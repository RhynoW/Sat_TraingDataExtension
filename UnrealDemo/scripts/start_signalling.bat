@echo off
rem Pixel Streaming signalling server + web player (local demo)
rem   Browser:  http://127.0.0.1:8080    Unreal streamer: ws://127.0.0.1:8888
rem   --publicip 127.0.0.1 keeps it local and skips the api.ipify.org lookup.
rem   For LAN viewers, replace 127.0.0.1 with this PC's LAN IP.
set PSI=%~dp0..\PixelStreamingInfrastructure\SignallingWebServer\platform_scripts\cmd
call "%PSI%\start.bat" --publicip 127.0.0.1 -- --player_port 8080 --streamer_port 8888 --serve
