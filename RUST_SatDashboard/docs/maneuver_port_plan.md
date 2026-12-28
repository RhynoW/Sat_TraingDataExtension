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
7. **MSIS 2.1 移植**：pymsis 0.13 以單精度建置（msis_constants.F90 未定義 DBLE → rp=4，輸入輸出皆 float32），Rust 亦以 f32 實作；以 `msis21.json`（日均 Ap 1,500 點）與 `msis21_storm.json`（風暴模式 500 點）驗收，質量密度相對誤差目標 ≤1e-5（原寫 1e-10 對單精度不可行）。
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
- [x] P1 資料層
  - [x] `src/maneuver/tle.rs`：`load_tle`（DuckDB raw_tle_archive，排序同 Python）；13 顆樣本與全庫逐列相同（`--ignored` 測試）
  - [x] 期間篩選、去重（相鄰 epoch <1 秒取後者）：13 顆 n_tle／n_dup 全對；F10.7 表（同日取最後一筆）
  - [x] HF 遠端 parquet 模式（`hf_remote.rs`）：設 `HF_DATASET_REPO`（如 RhynoWu/starlink-maneuver-db）即在資料目錄建 VIEW-only stub
        （`HF_STUB_PATH`，預設 DB/space_hf.duckdb；佈局同 Python `_HF_LAYOUT`，HF_TOKEN 建持久化 secret），優先於本機 DB；
        衛星清單讀 catalog、名稱以 catalog 建 satcat VIEW；開 stub 後明確 LOAD httpfs，失敗退回本機 DB。
        限制：DuckDB 1.5.6 沒有 windows_arm64 的 httpfs（本機 ARM64 無法實測，會自動退回）；linux_amd64 有（HF Space 可用）；
        SQL 流程以 Python duckdb 照同一套語句驗證；catalog 為匯出時快照（新衛星要等資料集重匯出才搜得到，同 Python）
- [x] P2 偵測核心
  - [x] `src/maneuver/rules.rs`：L1 七策略（P1～P6、R7）、軌道分類、傾角族群、閾值、說明文字；13 顆全部旗標完全一致
  - [x] `src/maneuver/stats.rs`：L2 CUSUM／BOCPD／SSA／MAD 3σ 與阻力去趨勢；分數差 ≤1e-7（SSA ≤1e-5）
  - [x] `src/maneuver/num.rs`：中位數、百分位、lgamma、Jacobi SVD 等數值工具
  - [x] BOCPD 暖機（2026-12-28）：前 3 點 short_prob 必然≈1，第 1 點局部極大是「1 比 1」的浮點平手；
        Python／Rust 都改為第 3 點起才報事件，重匯出基準後 13 顆事件完全相同（報表事件數不變）
  - [x] `src/maneuver/events.rs`：候選事件 48 小時合併、R3–R7 評估（SNR、類型、證據等級、狀態、行動）、編目檢查、
        連續機動段、GEO 位置保持、落點清單、最大跳變、抑制揭露、資料品質；13 顆與 Python 相對誤差 ≤1.4e-16
        （以 Python 的阻力／融合／ML 序列為輸入；numpy.sum 成對加總已逐位重現於 `num::np_sum`）
  - [x] `src/maneuver/summary.rs`：阻力／融合事件數、只見於阻力殘差的變化、低置信複核項（含 L2 補漏、診斷標記、
        72 小時案件）、偵測能力、營運先驗、遠地點／近地點高度歷史（SGP4 須用 WGS72＋IAU 恆星時，
        對應 Python sgp4 預設 improved 模式；sgp4 crate 的 from_elements 是 WGS84）、相位殘差指標
  - 修正 Python 相位殘差指標（2026-12-28）：pandas 3 的 epoch 為微秒解析度，`astype("int64")/1e9` 秒數小 1000 倍。
        maneuver_report_builder 已改為先轉奈秒；**同樣寫法仍在** maneuver_app_2026*.py、l3_candidate.py、
        fs7_l3_fusion_apply.py、lit_*_reproductions.py，P6 移植研究支線時一併處理
  - [x] `src/maneuver/msis21.rs`：NRLMSIS 2.1（f32，參數檔 config/maneuver/msis21.parm 內嵌）；日均 Ap 1,493/1,500 點、
        風暴模式 497/500 點與 pymsis 逐位相同，質量密度最大相對誤差 3.2e-6／8.1e-8（其餘點差 1–2 ULP）
  - [x] `src/maneuver/drag.rs`：阻力殘差（單點＋軌道平均逐時積分、ap(7)、ive、B_eff、再入判定）；13 顆門檻觸發完全相同，
        殘差差異 ≤5.4e-7×|Δa|（MSIS 單精度與 SGP4 末位）。SGP4 傳播時間依 Python sgp4 的 jdsatepoch／jdsatepochF
        （日小數捨入 8 位）與 pandas to_julian_date 重現
  - [x] `src/maneuver/features.rs`：ML 特徵（compute_features）32 欄逐位相同（numpy round 與 Python round 兩套規則分別重現）
  - [x] `src/maneuver/l3.rs`：融合評分器（4,230 筆 4,217 逐位相同、門檻判定全同；餘為 SSA 之 SVD 末位差落在樹分割點）、
        ML 逐窗偵測（2,618 點含 220 點抽樣與必評點全部逐位相同）
  - [x] `src/maneuver/report.rs`：build_report／to_json／固定式文字敘述；端到端（阻力、融合、ML 全由 Rust 計算）
        13 顆整份報表與 Python 相同（文字逐字相同，數值相對誤差 ≤4e-8）
  - 修正 Python 排序（2026-12-28）：未去重 TLE 有大量完全重複 epoch（42920 達 221 對），numpy 預設排序不穩定，
        重複列順序隨平台而異（x86 SIMD 排序與 ARM64 結果不同）；atmospheric_drag、build_training_dataset、
        detection_timeline、maneuver_strategies_july 改 `kind="stable"`
  - [x] 統一路由、L1/L2 說明、資料品質稽核、星系異常、艦隊 KPI（併入 P3：routing／quality／constellation／fleet.rs）。
        l1l2_explainer.py 只用於 StoryMap 案例 27 的互動動畫，Rust 版以 P5 快照重播（預設參數）呈現
  - [x] `src/maneuver/tables.rs`：報表表格與文字（focus／event／assessment／segment／SK／catalog／low_conf 表、
        KPI、摘要句、C 節方法說明、CSV、Markdown）13 顆 520 項輸出與 Python 逐字相同
- [x] P3 工具頁
  - [x] `src/maneuver/api.rs`：`/maneuver`、`/api/maneuver/{search,range,report,l1}`；DB 優先找完整版 space_db.duckdb
        （打不開退回 slim）；F10.7／Ap 先找外部 CSV、否則用內嵌副本；報表快取 10 分鐘、同時最多 2 份
  - [x] `web/ext/maneuver.{html,js}`：三語介面、側欄互動門檻（只影響 P1–P6、D、E）、結果摘要、A–F、P1–P6 表與
        有效門檻曲線、L2／ML／融合圖、根數與差值圖、深連結 `?norad&d0&d1&lang`；Plotly 3.3.1 以 gzip 內嵌
  - [x] `model2.rs`（13 顆 4,217 轉換異常旗標全同；z_drag ≤1e-6）、`forecast.rs`（機率逐位相同）、
        `routing.rs`（detect() 13 顆逐欄相同；全歷史）；接上 `/api/maneuver/unified` 與 D 節
  - Python 修正：ml_model2_anomaly.physical_residuals 的 pandas µs 錯誤（J2 RAAN 修正幾乎沒扣；13 顆異常 58→53）與穩定排序；
        orbit_anomaly_detector._tle 重複 epoch 排序固定。model2.pkl 宜以修正版重訓。
  - [x] ⑥ 資料品質（quality.rs）、⑦ 星系異常（constellation.rs）、④ 艦隊統計＋bootstrap 與頁首 KPI（fleet.rs）、
        ⑩ 合成 TLE（synth.rs）；numpy default_rng（PCG64＋SeedSequence＋ziggurat）以 nprng.rs 逐位重現；
        全部與 Python 逐位／逐字相同；`tools_api.rs` 接上 `/api/maneuver/{quality,constellation,kpi,fleet_stats,synth}`
  - Python 修正：艦隊 KPI 與 ④ 的 pandas µs（48 小時合併門檻放大 1000 倍）、⑩ Enum（幾乎必失敗）、
        data_quality_audit／constellation_anomaly 穩定排序與 SQL 次序鍵
  - [x] 衛星基本資料（`sat_info.rs`，取代 sat_info_fetch.py）：N2YO 網頁解析＋KeepTrack v4 API（KEEPTRACK_API_KEY），快取與 Python 共用
        data/cache/sat_info；**連外預設關閉**（SATDASH_SAT_INFO=1 才查，否則只讀快取），公開模式不查；本地無名稱時以外部名稱補；
        工具頁展開框、PDF 第 2 頁表格、CSV record_type=sat_info、Markdown；Selenium 不移植。N2YO 實頁解析與 Python 相同
  - [x] 內建 RAG（`rag_local.rs`；docs/local_llm.md）：llama-server 旁掛 Breeze2-3B Q8_0＋bge-m3，檢索／向量庫／提示詞在 Rust，
        `SatDashboard rag-index` 建索引（三語、同語言檢索）；⑧ 問答與 F 節自動解說自動切換；評估 docs/eval/local_rag_breeze2_20261228.md
  - [x] SSA-RAG 自動解說（F 節；narrative 送 topic=maneuver，側欄可關）、App 對話信箱（`/api/maneuver/dialogue`，JSONL，與 app_dialogue_client 互通；公開模式封鎖）
  - [x] ⑧ SSA-RAG：`/api/maneuver/rag/{health,ask}` 代理（只允許 localhost 或 SSA_RAG_URL；公開模式封鎖、整節隱藏）
  - [x] ⑤ MEME vs TLE（`meme.rs`、`/api/maneuver/meme`）：每檔第一筆狀態、限 72 小時、逐時刻選 epoch≤t 的 TLE，
        SGP4→phase2 TEME→GCRF；STARLINK-11204 八點與 Python（skyfield）差 ≤6 m，中位 1.023 km、P95 8.50 km 相同；
        星曆檔只在本機 data/raw，公開網站回 no_meme
- [x] P4 PDF
  - [x] `src/maneuver/pdf/`：krilla 0.8 排版、Noto Sans TC 以 zstd 內嵌（OFL）、自繪半長軸圖／時間軸、QR code；
        F1 摘要版、F2 技術完整版與 Python 版逐頁對照一致（8 份）
  - [x] `/api/maneuver/export?norad&d0&d1&fmt=F1|F2|CSV|MD`（`/pdf` 同義；預設門檻、同時最多 2 份）；
        工具頁「產出 PDF 報告」區塊與 `?report=F1|F2` 深連結自動產製
- [x] P5 StoryMap（快照重播）
  - [x] `scripts/storymap_export/`：假 streamlit 模組錄下 41 案＋總覽三語（126 份）→ `config/maneuver/storymap/*.json.zst`（4.9 MB）
  - [x] `src/maneuver/story.rs`＋`web/ext/maneuver_story.{html,js}`：`/maneuver/story?case=N&lang=`；
        瀏覽器支援 zstd 時直接傳壓縮檔；`/maneuver?mode=storymap&case=` 舊連結自動轉址
  - 限制：數字凍結在匯出日（2026-12-28），資料更新須重跑匯出器並重新 build；互動控制項固定在預設值（12 處）
  - 已知：案例 14 在目前全庫資料下訊號全 NaN，Python 版 `render_case14_success_def_figure` 的 set_ylim 會拋錯；
        匯出器改用 App 內建 2026-09-13 凍結快照，Python 端待修
- [x] P6 研究支線
  - [x] 專書線上版：`src/maneuver/book.rs`（pulldown-cmark 伺服器端轉 HTML；粗體前處理、插敘框、圖說同 book_reader.py）、
        `web/ext/maneuver_book.{html,js}`（封面目錄、三語、上下章、KaTeX 0.16.47 內嵌）；`/maneuver/book?ch=&lang=`，
        `?mode=book` 舊連結轉址；書稿以 `scripts/sync_book.py` 由 data/book 同步到 config/maneuver/book（Docker 只取子目錄）
  - [x] model2 重訓評估（2026-12-28）：App 不在執行時訓練 IsolationForest（只在離線腳本 ml_model2_anomaly.py），故不移植訓練器。
        以修正後的 physical_residuals 重訓（80 顆、37,225 轉換、contamination 0.04）並與現行模型以同一套修正後特徵比較：
        召回皆 1.000、FORMOSAT-3A 誤報皆 0，精確率重訓 0.493（1,489 點）vs 現行 0.670（3,164 點）→ **保留現行 model2**
  - [x] 案例 14 Block 3 即時重算：`gbdt_train.rs`（sklearn 1.8 HistGB 訓練器逐位重現，含 early stopping／分層切分 MT19937）＋
        `tasa_l3.rs::run_stack()`（23 星 LOSO＋θ_add×θ_veto 網格）；與 Python（pandas 3 秒單位修正後）逐星門檻／TP／FP／FN 全同、
        各折機率 |Δp|=0；release 約 1.3 秒（Python 約 94 秒）；`/api/maneuver/tasa/block3` 與 StoryMap 按鈕已接（三語實測）。
        Python 修正：tasa14_l3_fusion.py 10 處 pandas µs 秒單位改用 tasa14_compare.tsec_of
  - [x] 案例 14 Block 1／曲線法重現版／⑧ 成功定義示範即時重算：`tasa.rs`（tasa14_compare／l2_compare／pdf_baseline 與
        statsmodels 0.14.6 LOWESS 逐位重現）＋ `/api/maneuver/tasa/{status,block1,curve,successdef}`（僅完整版 space_db.duckdb、
        公開模式封鎖、快取 30 分鐘、一次一個）；StoryMap JS 依按鈕文字換成真按鈕。與 Python（pandas 3 秒單位、
        同 epoch 排序平手修正後）23 星×12 方法偵測時刻、P/R/F1 全同；Block 1 約 1.2 秒（Python 約 25 秒）
  - [x] 會合視覺化（conjunction_viz.compute_pair_series）：`pair.rs`＋`/api/maneuver/pair?p&s&d0&d1&step`（≤400 天、≤1400 點、
        同時 2 件）＋工具頁「兩星相對運動重建」（距離／RTN／3D／高度，三語）；TLE 同 epoch 依 line1 定序（Python 同步修正）；
        58204×43874、25544×68689、58573×59884 三組與 Python JSON 逐字相同（含 ±0）；約 0.05–0.3 秒（Python 0.6–2.9 秒）
- [x] P7 SupGP 機動標籤
  - [x] `supgp.rs`：SupGP 連續擬合（product=fit）→ 參考事件（跳變／24 小時持續變化、扣基準變化率、抵銷型突波排除、
        低軌衰減守門）→ 與 TLE L1 比對；`SatDashboard supgp-eval` 全艦隊召回報告（docs/eval/）；工具頁 SupGP 節與 SMA 圖疊加
  - 2026-12-28 首次評估（38 天、11,976 顆）：small 0.496、medium 0.850、large 0.965（Starlink 為主；最終規則重跑）
  - [x] StoryMap 案例 42（Rust 原生頁）：SupGP 參考標籤與分級召回；`scripts/storymap_export/make_case42_supgp.py` 讀最新
        docs/eval/supgp_recall_*.md 產生三語 42_{zh,ja,en}.json.zst 並更新 index.json（`native: true`，頁首改顯示原生案例說明）
  - [x] 事件表發布到 HF dataset（2026-12-28 經同意）：公開 dataset `RhynoWu/supgp-maneuver-events`（CC BY 4.0），
        parquet＋CSV（1,918 件、1,853 件計分）＋召回報告；只含推導事件摘要，不轉載 CelesTrak SupGP 根數。
        更新：`SatDashboard supgp-eval --out <dir>` 後上傳新日期檔
- [x] P8 上線（2026-12-28）
  - [x] 公開模式範圍：`SATDASH_PUBLIC=1` 時偵測工具、StoryMap（42 案）、線上書、PDF／CSV 匯出可用；本機 RAG 問答、
        TASA 研究支線重算（`/api/maneuver/tasa/*`、`/api/rag/*` 回 404）、N2YO／KeepTrack 線上查詢（`SATDASH_SAT_INFO`）只在單機版
  - [x] `SATDASH_HOME=/maneuver`：根路徑 307 導向（保留查詢字串）；SEO 三頁中英 meta、sitemap；i18n 主機預設英文
  - [x] 部署檔 `deploy/maneuver_space_rust/`：Rust `Dockerfile`（RUST_REF 指定 commit）、`Dockerfile.python`（現行 Streamlit 版回退）、
        `README.md`（Space 卡片）、`push_space.py`（上傳三檔→等 RUNNING＋sha→驗證頁面；`--rollback` 換回 Streamlit）
  - [x] 部署 maneuver-detection-i18n Space（2026-12-28 經同意；HF commit 9f1076f，RUNNING；查詢、報告、PDF 匯出驗證）
  - [x] ATRDC 兩 Space：RUST_REF 改 f43cb0a（scenario-advanced01 62c3029）→ push_hf_spaces.py，兩 Space RUNNING
  - [x] 操作手冊：scenario-advanced01 原稿新增「衛星軌道機動偵測（/maneuver）」一節（五、其他分析頁），重產 manual.html＋PDF 同步到 Rust
