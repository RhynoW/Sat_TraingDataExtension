# 機動偵測儀表板 Rust 全面改寫計畫

> 建立：2026-12-28　對照基準：`maneuver_app_2026December.py`（線上 maneuver-detection-i18n 現行版）
> 決策（2026-12-28 使用者確認）：
> 1. 併入 Rust SatDashboard（新增 `/maneuver` 工具頁與 StoryMap 頁），不另開專案
> 2. PDF 報告（F1／F2）也改成 Rust，單機版離線可出報告
> 3. 不出 Python January 版；December 版為比對基準，之後只修錯誤，新功能（含 SupGP 對照）只做在 Rust
> 4. 研究支線（TASA14／19／23 比對、RAG、衛星資訊抓取、合成 TLE、MEME 72h、TLE vs 星曆）全部改寫成 Rust

## 範圍盤點（December 版）

| 區塊 | Python 來源 | 規模 | 備註 |
|---|---|---|---|
| R7 規則 P1–P6、R7.1 高軌段 | maneuver_strategies_july.py | 349 行 | 決定性計算，可逐筆比對 |
| 統計偵測 CUSUM／BOCPD／SSA | statistical_detectors.py | 272 行 | gammaln、SVD |
| 阻力殘差 | atmospheric_drag.py | 409 行 | **用的是 NRLMSIS 2.1**（`MSIS_VERSION = 2.1`，pymsis 預設），不是 Rust 既有的 NRLMSISE-00（`starlink/msis00.rs`），須另移植 MSIS 2.1；沿軌道平均＋逐時積分；scipy `ive` |
| ML 推論 | joblib 模型 4 類 | — | LightGBM（models_meme_forecast）、sklearn HistGB（fusion_scorer、l3_altimetry／l3_starlink）、IsolationForest（model2） |
| 統一偵測路由、L1/L2 說明 | orbit_anomaly_detector.py、l1l2_explainer.py、l3_candidate.py | 約 700 行 | |
| 資料品質、星系異常、艦隊 KPI | data_quality_audit.py、constellation_anomaly.py、app 內函式 | 約 600 行 | |
| 報表核心與 PDF | maneuver_report_builder.py | 3,203 行 | 事件 48 h 連鎖合併、F1／F2、matplotlib PdfPages、QR code |
| 工具頁介面 | maneuver_app 主體 | 約 1,680 個 st.* 呼叫、165 張 Plotly 圖 | 側欄互動門檻、結果摘要、A–F、P1–P6、⑤–⑩ |
| StoryMap 案例 1–41 | maneuver_app 內 render_storymap_case* | 約 14,000 行 | 三語 T3、資料載入函式、圖表 |
| 專書線上版 | book_reader.py ＋ data/book/ | 225 行 | |
| 研究支線 | tasa14_*.py、tasa19/23_ext_arena.py、synthetic_tle.py、compare_tle_vs_ephemeris.py（1,980 行）、conjunction_viz.py、ssa_rag_client.py、sat_info_fetch.py（selenium）、app_dialogue_client.py | 約 5,000 行 | 含執行時訓練（HistGB LOSO）、lowess、Wilcoxon 等檢定 |

可沿用的 Rust SatDashboard 元件：axum、rust-embed、DuckDB（含 httpfs 遠端 Parquet）、sgp4、NRLMSISE-00、三語、`--public` 模式、HF Space 預編 libduckdb 建置流程。

## 階段

| 階段 | 內容 | 驗收 |
|---|---|---|
| **P0 基準與比對工具** | Python 端匯出 golden：選定樣本衛星（Starlink、中國 LEO、高軌 ≥800 km、GEO／HEO 各數顆）× 期間的 R7 候選、統計偵測、阻力殘差、ML 機率、報表核心數字 → JSON；模型匯出：LightGBM 文字樹、sklearn HistGB／IsolationForest 樹結構 JSON；Rust 端 `cargo test` 讀 golden 比對 | 匯出腳本可重跑；golden 進版控（小檔） |
| **P1 資料層** | TLE、F10.7、truth、MEME、目錄與名稱；本機 DB 與 HF `starlink-maneuver-db` 遠端 Parquet 兩種模式；`/api/maneuver/*` | 與 Python 相同查詢回傳相同列（同 epoch 排序規則） |
| **P2 偵測核心** | R7、統計偵測、阻力殘差、三類樹模型推論、統一路由、L1/L2/L3、資料品質、星系異常、艦隊 KPI、事件合併 | 決定性部分事件集合完全相同、數值相對誤差 ≤1e-9；ML 機率 \|Δ\| ≤1e-6；R7.1 與表 11 召回數字重現 |
| **P3 工具頁** | `/maneuver`：查詢（含 wildcard）、側欄互動門檻與恢復預設、結果摘要、A–F、P1–P6、⑤–⑩、Plotly.js、三語、深連結 `?norad&d0&d1&report&lang` | 與 Python 版同衛星同期間畫面數字一致；瀏覽器無錯誤 |
| **P4 PDF F1／F2** | Rust 畫圖＋排版＋中日文字型內嵌＋QR code；候選技術：Typst 函式庫（排版與 CJK 強）或 printpdf＋plotters，P4 開始時先做一頁試作再定 | 逐頁對照現行 F1／F2；數字一致 |
| **P5 StoryMap 41 案** | 以 Python AST 抽取腳本把 T3 三語文字、表格、圖表規格轉成資料檔（內容與程式分離）；資料載入改為 Rust 即時計算或預算資料；YouTube 連結；`?mode=storymap&case=` 相容 | 41 案逐案三語檢視；數字與 Python 版一致 |
| **P6 研究支線** | TASA14／19／23 比對（Wilcoxon 等檢定、lowess）、HistGB／IsolationForest 訓練（Rust GBDT）、合成 TLE、MEME 72h、TLE vs 星曆、會合視覺化、RAG 問答（HTTP）、衛星資訊抓取（selenium 改 HTTP 或無頭瀏覽器）、對話面板、專書 | 決定性部分逐筆一致；執行時訓練的模型以統計等價驗收（AUC、召回差異在容許範圍） |
| **P7 SupGP 機動標籤（新功能）** | 原 January 版主軸：連續 SupGP fit 半長軸跳變 → 參考事件；工具頁對照；Δa 分級召回（回答 2 km 級召回 0.091 能否提升）；StoryMap 新案例；事件表發布到 HF dataset | 召回評估報告；註明 Starlink 電推與中國化學脈衝差異 |
| **P8 上線** | 公開模式範圍（哪些僅單機版）、maneuver-detection-i18n Space 改跑 Rust（保留 Python Dockerfile 回退）、SEO（沿用現行 title／meta／JSON-LD）、操作手冊、App 操作手冊 | 兩 Space 驗證；Python 版回退可用 |

建議順序：P0 → P1 → P2（風險最高，先證明結果一致）→ P3 → P7 → P4 → P5 → P6 → P8。每階段完成即可 commit；P3 完成後單機版即可先提供工具頁。

## 風險與對策

1. **結果一致性**：已交付的 R7.1、表 11 數字來自 Python。P2 以 golden 逐筆比對，不一致不進下一階段。
2. **執行時訓練不可逐位重現**：sklearn HistGB 的分箱與分裂細節和 Rust GBDT 不同，案例 14 即時區塊只能統計等價；頁面保留 Python 凍結結果對照並註明。
3. **Python 研究持續**：模型重新訓練後要重新匯出樹 JSON 與 golden；匯出腳本列入每次重訓流程。
4. **exe 體積**：模型、StoryMap 資料、PDF 字型（CJK 字型約 10–20 MB）內嵌後 exe 會明顯變大；字型可選子集化。
5. **離線資料量**：工具頁需要的 TLE 歷史（raw_tle_archive 約 1,890 萬列）不適合整包放單機版；單機版沿用 slim DB，必要時按需下載。
6. **工作量**：遠大於 SatDashboard 初版移植，分多個工作階段進行；每階段結束更新本文件進度。
7. **MSIS 2.1 移植**：Fortran 原始碼與參數檔都不小；以 `testdata/maneuver/msis21.json`（pymsis 隨機點值）驗收，相對誤差目標 ≤1e-10。
8. **sklearn IsolationForest 以 float32 比較**：Rust 推論前先把輸入轉 f32（已實作並通過驗證）。

## 既有問題（Python 版本身，改寫時先照現況重現，另案修正）

- `f107_cache.csv` 最後更新 2026-08-26：之後的轉換查不到 F10.7，P5 倍率一律 1.0；且同一日期有重複列（dict 取最後一筆）。
- 本機 repo 的 `app.py` 進入點仍是 November（線上 Space 的 app.py 已指 December）。

## 進度

- [x] P0 基準與比對工具（2026-12-28 完成）
  - [x] `scripts/maneuver_golden/export_models.py`：6 個模型 → `config/maneuver/models/*.json`
        （lgbm_meme、lgbm_meme_forecast、fusion_scorer、l3_starlink〔含 fallback_no_bstar〕、l3_altimetry、model2_iforest）
  - [x] Rust `src/maneuver/trees.rs`：三類樹推論，每模型 400 筆含 NaN 驗證，與 Python 差 ≤1e-12
  - [x] `scripts/maneuver_golden/export_golden.py`：13 顆樣本 → `testdata/maneuver/cases/*.json`；MSIS 2.1 點值 → `msis21.json`；參考資料凍結於 `testdata/maneuver/ref/`
  - [x] Rust `src/maneuver/golden.rs`（測試）：讀取比對基準；13 顆樣本的真實 ML／融合輸入特徵
        LightGBM 2,618 筆、HistGB 4,230 筆與 Python 差 ≤1e-12
  - 樣本觀察：58651 在 06-01～10-31 只有 21 筆 TLE；ISS 09-01～10-31 無事件。必要時加寬區間重匯出。
- [ ] P1 資料層（進行中）
  - [x] `src/maneuver/tle.rs`：`load_tle`（DuckDB raw_tle_archive，排序同 Python）；13 顆樣本與全庫逐列相同（`--ignored` 測試）
  - [x] 期間篩選、去重（相鄰 epoch <1 秒取後者）：13 顆 n_tle／n_dup 全對；F10.7 表（同日取最後一筆）
  - [ ] HF 遠端 parquet 模式（公開站）
- [ ] P2 偵測核心（進行中）
  - [x] `src/maneuver/rules.rs`：L1 七策略（P1～P6、R7）、軌道分類、傾角族群、閾值、說明文字；13 顆全部旗標完全一致
  - [x] `src/maneuver/stats.rs`：L2 CUSUM／BOCPD／SSA／MAD 3σ 與阻力去趨勢；分數差 ≤1e-7（SSA ≤1e-5）
  - [x] `src/maneuver/num.rs`：中位數、百分位、lgamma、Jacobi SVD 等數值工具
  - 已知差異：BOCPD 在序列第 1 點常剛好落在判斷門檻上（浮點平手），13 顆中 9 顆該點 Python／Rust 判定相反；
        根源是 numpy polyfit（LAPACK）與 Rust 最小平方的末位差。待決定：兩邊都加暖機（略過前幾點）或接受差異。
  - [ ] 事件合併與評估（build_candidate_events、assess_events、segments、station_keeping、catalog_checks…）
  - [ ] NRLMSIS 2.1 移植＋阻力殘差
  - [ ] ML 特徵（compute_features）與 ML／融合管線
  - [ ] 報表資料整體比對
- [ ] P3 工具頁
- [ ] P4 PDF
- [ ] P5 StoryMap
- [ ] P6 研究支線
- [ ] P7 SupGP 機動標籤
- [ ] P8 上線
