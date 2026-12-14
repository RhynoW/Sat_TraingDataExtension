# B5G／福衛系列衛星地面站監控程式（單機版）

清華大學在新竹中華大學頂樓架設簡易接收站，對 TASA 規劃 2027 年發射的兩顆 B5G 衛星做基本導控；
本程式以 RUST_SatDashboard 單機版為模板，提供地形遮蔽、過頂預報、單天線排程、天線指向表與 3D 展示。

## 執行

雙擊 `B5G_GroundStation.bat`（自動挑 x64／ARM64 執行檔），瀏覽器會開啟 `http://127.0.0.1:8780/`。
關閉主控台視窗或按 Ctrl+C 結束。只綁定本機 127.0.0.1，沒有帳號機制，不對外開放。

```
B5G_GroundStation-x64.exe [--port 8780] [--data <資料目錄>] [--offline] [--no-browser]
```

- `--offline`：不連線 AGI／CelesTrak／AWS，只用已下載的資料。
- 資料目錄預設為執行檔旁的 `data\`（往上層找第一個含 `data\dem` 的資料夾；也可用環境變數 `B5GGS_DATA`）。

## 功能

| 分頁 | 內容 |
|---|---|
| 地面站 | 修改站名、經緯度（可在 3D 地球上點選）、地面海拔（空白＝由 DEM 自動取得）、天線離地高度、大地起伏、作業最低仰角、下行頻率、keyhole 警示仰角、近場遮蔽（屋頂設備、樹、建物）。儲存後自動重算地形遮蔽 |
| 衛星 | 輸入 NORAD ID 自動從 CelesTrak 下載 TLE；AGI DataUpdate 星曆自動抓取；手動貼 TLE（B5G 發射前的設計軌道）；調整排程優先序 |
| 過頂預報 | 1～14 天；幾何過頂、扣除遮蔽後的可用時段、損失時間、單天線排程（衝突標示）、keyhole 警示；CSV 匯出；點選後 3D 跳到該時刻並可下載 1 秒間隔的指向表（方位、仰角、斜距、斜距變化率、Doppler） |
| 資料更新 | AGI 版本與 SHA-256 驗證、DEM 載入狀況、事件紀錄、資料出處 |

3D 畫面：Cesium（離線 Natural Earth 底圖，可切換 Esri／OSM 線上底圖）、衛星位置與軌跡、地面站、
5 km 半徑遮蔽牆（牆頂＝從天線看出去的有效遮蔽仰角）、可見範圍（選取衛星高度下的通聯邊界；虛線為 0° 幾何地平線）、
通聯中的指向線、右下角天空圖（灰：有效遮蔽，橘線：地形＋近場，綠：可通聯）。

## 計算方法

- **地形遮蔽**：每 1° 方位用 4 條子射線取最大值；取樣到 150 km（5 km 內每 20 m、30 km 內每 40 m、之後每 100 m）；
  遮蔽角 = atan((h − h₀ − d²/(2kR)) / d)，k = 4/3（標準大氣折射）。有效遮蔽 = max(作業最低仰角, 地形, 近場)。
- **DEM**：內政部 20 m DTM（data.gov.tw 資料集 175239 縣市分幅檔，放在 `data\dem\moi20\*.zip`，不用解壓）為主；
  沒涵蓋的地方用 Copernicus GLO-30（`data\dem\copernicus\`，缺的圖幅自動從 AWS 開放資料下載，純海面圖幅記為 0 m）。
  內含新竹市、新竹縣、苗栗縣、桃園市、臺北市、新北市；地面站移到其他縣市時，從 data.gov.tw 175239 下載該縣市 zip 放進同一資料夾即可。
- **軌道**：SGP4（TLE）；TEME→ECEF 用 GMST，不含極移（地面站指向誤差遠小於 0.01°）。
- **TLE 來源**：CelesTrak（每顆 2 小時內不重抓，手動強制至少間隔 60 秒）、AGI DataUpdate（每 6 小時檢查，SHA-256 驗證）、手動輸入（一律優先）。
  預設規則：CelesTrak 與 AGI 取曆元較新者。
- **排程**：只有一副天線；依追蹤清單順序（越上面越優先）貪婪指派，接觸之間保留 60 秒轉台回轉。

## 中華大學站址的初步結果（天線離地 20 m 的假設）

站址取 OSM「中華大學」24.7600°N、120.9534°E，內政部 DTM 地面海拔 81.2 m。
最大地形遮蔽 4.46°（方位 158°，31 km，新竹縣山區）；雪山方位約 146°、4.1°；西側臺灣海峽 0.3° 以下。
遠方地形都低於 5° 作業仰角，**影響通聯的主要是近場障礙物**：天線離地 10 m 時北側約 100 m 的校內地形就升到 6.4°。
DTM 不含建物與樹木，架設前請實地量測屋頂周圍的遮蔽，填入「近場遮蔽」。

## 待確認

- 屋頂確切位置與天線離地高度（目前假設 20 m）
- B5G 兩顆衛星的設計軌道與 TT&C 頻段（下行頻率預設 2200 MHz，只影響 Doppler 欄位）
- 大地起伏預設 19.5 m（新竹一帶的近似值），可依實測修改

## 建置

```
pwsh -File scripts\build.ps1         # 產出 dist\（x64、ARM64 執行檔＋DEM）
cargo test --release                  # 單元測試
```

## 資料出處與授權

- 內政部 20 公尺網格數值地形模型 DTM（政府資料開放授權條款）
- Copernicus GLO-30 DEM © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved
- CelesTrak GP 資料；AGI STK DataUpdate（給有授權的 STK 使用者，本程式只在本機使用、不轉發）
- CesiumJS（Apache 2.0）；Natural Earth II；OpenStreetMap contributors；Esri World Imagery
