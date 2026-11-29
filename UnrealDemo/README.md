# SatViz：Unreal + Cesium for Unreal + Pixel Streaming 展示環境

在本機以 Unreal Engine 渲染高擬真地球與衛星，經 Pixel Streaming 送到瀏覽器；衛星位置與網頁版 CesiumJS 地球儀**共用同一套軌道資料服務**（Rust SatDashboard API）。

```
瀏覽器 http://127.0.0.1:8080
   │  WebRTC（畫面）／資料通道（滑鼠、鍵盤）
   ▼
信令伺服器 PixelStreamingInfrastructure（Node，8080／8888）
   │
   ▼
Unreal 5.7 + Cesium for Unreal：SatViz（SatFeedActor）
   │  HTTP 每 2 秒
   ▼
SatDashboard（Rust，http://127.0.0.1:5013）
   /api/positions?ftype=constellation&fval=Starlink   星系全部衛星之經緯高
   /api/position/{norad}                              個別衛星
   /api/sat_orbit?norad_id=…&hours=…&pts=…            軌道線
```

## 本機條件與已知風險（2026-11-28 查證）

本機為 Windows ARM64（NVIDIA RTX Spark N1X）。

| 元件 | 狀態 |
|---|---|
| Unreal 編輯器 | Epic 官方不支援 ARM64 編輯器；以 **x64 版經 Windows 模擬執行**，效能與穩定度需實測 |
| Cesium for Unreal | 只提供 x64 二進位；在 x64 模擬之編輯器中載入 |
| Pixel Streaming | 需 NVIDIA NVENC；x64 模擬下能否使用 N1X 之 NVENC 尚待實測 |
| Node.js | 已安裝 v26（ARM64）；信令伺服器另自備 v22.14（x64） |
| C++ 編譯 | Visual Studio 2022 Build Tools（MSVC 14.44，含 x64 工具）、Windows SDK 10.0.26100 |

若編輯器或 NVENC 在本機無法運作，改在 x64＋NVIDIA 電腦執行 Unreal 與信令伺服器，本機只跑 SatDashboard（`SatFeedActor.ServerUrl` 改為本機區網 IP，並以 SatDashboard `--allow-host` 允許該主機名稱）。

## 安裝步驟

### 1. 需要您操作（帳號登入）

1. 安裝並登入 **Epic Games Launcher**（https://store.epicgames.com/download）。
2. Launcher →「Unreal Engine」→「Library」→ 安裝 **5.7**（x64，約 60–100 GB）。
3. Fab（Launcher 內或 https://www.fab.com）搜尋 **Cesium for Unreal** → 「Install to Engine」選 5.7。
   - 若 Cesium 尚未支援 5.7，改裝 5.6：`SatViz.uproject` 的 `EngineAssociation` 改為 `5.6`，信令伺服器改用 `UE5.6` 分支（見下方）。
4. 申請 **Cesium ion** 免費帳號（https://ion.cesium.com），第一次開專案時於 Cesium 面板按「Connect to Cesium ion」授權。

### 2. 信令伺服器（已完成）

```
git clone --depth 1 --branch UE5.7 https://github.com/EpicGamesExt/PixelStreamingInfrastructure.git
PixelStreamingInfrastructure\SignallingWebServer\platform_scripts\cmd\setup.bat
```

### 3. 開啟專案與建立關卡

1. 確認 Unreal 5.7 之 `Engine\Plugins` 內 Pixel Streaming 外掛名稱：若為 `PixelStreaming`（非 `PixelStreaming2`），修改 `SatViz.uproject` 之 Plugins。
2. 雙擊 `SatViz\SatViz.uproject` → 提示「重建 SatViz 模組」選 Yes（編譯 `SatFeedActor`，約數分鐘）。
3. 新增空白關卡（File → New Level → Empty Level），存為 `Content/Maps/SatViz`。
4. Cesium 面板（Window → Cesium）→ Quick Add：**Cesium World Terrain + Bing Maps Aerial imagery**、**Cesium SunSky**、**Dynamic Pawn**。
5. Tools → Execute Python Script… → `Scripts\setup_level.py`：加入 `SatFeedActor`、把 Cesium 原點設在台灣、視角移到 12,000 km 高空。
6. Project Settings → Maps & Modes：Editor Startup Map 與 Game Default Map 設為 `SatViz`。
7. 按 Play 測試：應看到 Starlink 衛星（約 1 萬顆）每 2 秒更新、ISS 軌道線（黃色）。

### 4. Pixel Streaming 展示

1. 確認 SatDashboard 執行中：`http://127.0.0.1:5013/api/health`
2. `scripts\start_signalling.bat`
3. `scripts\launch_satviz_streaming.bat`（若 UE 不在預設路徑，修改檔內 `UE_ROOT`）
4. 瀏覽器開 `http://127.0.0.1:8080`，按播放。

## SatFeedActor 參數

| 參數 | 預設 | 說明 |
|---|---|---|
| ServerUrl | `http://127.0.0.1:5013` | SatDashboard 位址 |
| FilterType／FilterValue | `constellation`／`Starlink` | 同 `/api/positions`；country／purpose／era／constellation |
| bPayloadOnly | true | 排除碎片與火箭體 |
| TrackedNorad | 25544（ISS） | 個別追蹤並畫軌道線之衛星 |
| PollSeconds／OrbitRefreshSeconds | 2／60 | 位置與軌道線更新間隔 |
| MarkerSizeKm／TrackedSizeKm | 25／80 | 標記直徑（太空視角需放大才看得到） |

軌道線以持續型除錯線繪製，Development 版與編輯器內可見；若要打包 Shipping 版，需改為 Spline Mesh 或 Niagara。

## 授權提醒

Unreal 用於非遊戲商業用途、Cesium ion 之串流用量與 Google 寫實 3D Tiles 皆有各自條款；正式對外展示前請確認。內網（離線）部署時，Cesium 地形與影像需改為自行託管之 3D Tiles。
