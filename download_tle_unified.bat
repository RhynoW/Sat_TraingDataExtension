@echo off
rem ============================================================
rem  download_tle_unified.bat -- 每日更新：太空天氣＋TLE（Space-Track）＋重建 slim DB 與 parquet
rem
rem  用法：download_tle_unified.bat [publish]
rem    publish = 完成後接續執行 scenario-advanced01\update_slim_publish_hf.bat skipbuild
rem              併入 StoryMap TLE、上傳 HF Dataset、重啟兩個 Space
rem              then step 4 syncs new TLE into HF dataset starlink-maneuver-db (ci\sync_maneuver_dataset.py)
rem
rem  Formosa SDA（..\RPO_Watch）：第 4 步每次補跑每日接近篩檢到今天（run_daily.py）；
rem    帶 publish 時第 7 步匯出快照並上傳私有 Dataset、重啟 Space（deploy\publish.py --data-only）。
rem    需 scipy，.venv 沒有，預設用系統 Python 3.13（可先 set RPO_PY=... 覆寫）；失敗只警告，不中斷。
rem
rem  第 1 步抓 CelesTrak SW-All.csv 與 SW-Last5Years.csv：
rem    前者供網站離軌 Starlink 再入預測使用，後者更新父專案 space_weather_ap.csv 給阻力殘差使用；
rem    失敗只警告、不中止 TLE 下載。
rem  白名單不在此指定：由 prc_maneuver\build_slim_db.py 內建清單單一決定。
rem  注意：本檔以 CP950+CRLF 儲存；echo 行只用 ASCII，避免 Big5 尾位元組 0x5E 被 cmd 當成 ^ 續行。
rem ============================================================
setlocal
rem Python 3.13 (has spacetrack/skyfield/flask/huggingface_hub); bare "python" may resolve to a venv without flask
set PY=py -3.13
set PYTHONIOENCODING=utf-8
cd /d "%~dp0"
set "RPO_DIR=%~dp0..\RPO_Watch"
set "RPO_DB=%~dp0space_db.duckdb"
if not defined RPO_PY set "RPO_PY=%LOCALAPPDATA%\Programs\Python\Python313-arm64\python.exe"
if not exist "%RPO_PY%" set "RPO_PY=python"

echo [%TIME:~0,8%] [1/7] Update space weather files from CelesTrak ...
%PY% scenario-advanced01\tools\fetch_space_weather.py
if not "%errorlevel%"=="0" echo [WARN] space weather update failed - keeping previous files

echo [%TIME:~0,8%] [2/7] Download TLE from Space-Track, rebuild slim DB and parquet ...
%PY% download_TLE_unified.py --mode spacetrack --rebuild-slim --rebuild-parquet --keep-lines --recent-days 14
if not "%errorlevel%"=="0" goto :fail

echo [%TIME:~0,8%] [3/7] Archive operator ephemeris (CelesTrak SupGP OneWeb/Kuiper, Space-Track Kuiper public files) ...
%PY% ci\archive_operator_ephemeris.py
if not "%errorlevel%"=="0" echo [WARN] operator ephemeris archive incomplete - rerun later: py -3.13 ci\archive_operator_ephemeris.py

echo [%TIME:~0,8%] [4/7] Formosa SDA daily proximity screening (RPO_Watch run_daily.py) ...
set "RPO_OK=0"
if not exist "%RPO_DIR%\run_daily.py" (
  echo [WARN] RPO_Watch not found at %RPO_DIR% - skipped Formosa SDA
) else (
  pushd "%RPO_DIR%"
  "%RPO_PY%" run_daily.py
  if errorlevel 1 (echo [WARN] Formosa SDA daily batch failed - rerun: cd /d "%RPO_DIR%" ^&^& "%RPO_PY%" run_daily.py) else (set "RPO_OK=1")
  popd
)

if /i not "%~1"=="publish" (
  echo [%TIME:~0,8%] [5-7/7] skipped publish - run with "publish" to deploy to HF
  goto :ok
)
echo [%TIME:~0,8%] [5/7] Publish slim DB and space weather to HF ...
call "%~dp0scenario-advanced01\update_slim_publish_hf.bat" skipbuild
if not "%errorlevel%"=="0" goto :fail

echo [%TIME:~0,8%] [6/7] Sync new TLE into HF dataset starlink-maneuver-db ...
%PY% ci\sync_maneuver_dataset.py
if not "%errorlevel%"=="0" echo [WARN] starlink-maneuver-db sync failed - rerun: py -3.13 ci\sync_maneuver_dataset.py

echo [%TIME:~0,8%] [7/7] Formosa SDA snapshot to HF dataset and restart Space ...
if not "%RPO_OK%"=="1" (
  echo [WARN] skipped - Formosa SDA daily batch did not finish
  goto :ok
)
pushd "%RPO_DIR%"
"%RPO_PY%" deploy\publish.py --data-only
if errorlevel 1 echo [WARN] Formosa SDA publish failed - rerun: cd /d "%RPO_DIR%" ^&^& "%RPO_PY%" deploy\publish.py --data-only
popd

:ok
echo [%TIME:~0,8%] [OK] done
exit /b 0
:fail
echo [FAIL] errorlevel %errorlevel% - aborted
exit /b 1
