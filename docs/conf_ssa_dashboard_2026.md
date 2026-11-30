# 模組化互動式太空情勢感知儀表板:瞬時鄰近篩選、TCA 精化與在地覆蓋預報

## A Modular Interactive Space Situational Awareness Dashboard: Instantaneous Proximity Screening with TCA Refinement and Regional Coverage Forecasting

**作者**：（作者姓名）　｜　**單位**：（作者所屬單位）
**系統**：SatDashboard 系統（研發代號 scenario-advanced01）　｜　自主新創研發

---

### Abstract

Space situational awareness (SSA) increasingly requires interactive tools that screen the entire tracked catalog for proximity events using only public Two-Line Elements (TLE) which, lacking covariance, cannot support precise collision assessment. We present SatDashboard, whose **system contribution** is a modular, internally deployable web platform (full-catalog propagation, screening and coverage forecasting on one interface) and whose **method contribution** is an in-memory k-d-tree instantaneous proximity screen refined by a lightweight time-of-closest-approach (TCA) step that separates genuine approaches from co-orbital and transient neighbours. Via batched SGP4 propagation, a full **31,481-object** snapshot completes in **~0.35 s (first call) / ~52 ms (steady state)**, scaling near-linearly. With fresh TLE, TCA refinement resolves **8 raw 10-km candidates into 4 genuine approaches**, whereas stale (18-day) TLE inflates the raw count ~4×—a data-currency artifact, not screening instability—and a SOCRATES cross-comparison confirms kinematic agreement. SatDashboard is explicitly a first-pass screening and situational-display layer that feeds—not replaces—covariance-based conjunction-data-message (CDM) workflows.

**Keywords**: space situational awareness; proximity screening; time of closest approach; SGP4; k-d tree; collision probability; data currency; interactive visualization

---

## 一、緒論

**何謂太空情勢感知（SSA）。** 太空情勢感知（Space Situational Awareness, SSA）指對在軌物體之**編目、追蹤、接近／碰撞預警、與行為（機動）判讀**之整體掌握，為太空交通管理與太空安全之基礎；其進階之**太空領域感知（Space Domain Awareness, SDA）**更納入威脅與意圖之研判，帶有防衛視角。無論 SSA 或 SDA，其資料底層不外乎兩類：少數具**精密星曆**（公尺級，如 GNSS／SLR／DORIS 定軌）之合作目標，以及絕大多數僅有**公開兩行軌道根數（TLE）**之非合作目標。本文即以一個可實作、可互動之 Web App，具體展示 SSA 之核心作業（鄰近篩選、覆蓋預報、碰撞機率初估）如何在**僅有 TLE** 之現實約束下運行，及其能力與邊界（此可互動展示之特性亦利於 SSA／SDA 之推廣教育，作為次要效益詳見結論）。

SSA 的日常作業需要一套能讓分析人員**互動探索**的工具：在近即時的時間尺度上，對整個編目篩選出**鄰近事件熱點**、預報地面站的覆蓋與過頂時段、並以三維幾何檢視軌道狀態。商用平台（如 STK）有不同版本，其**軟體採購或租用通常不包含客製化費用**，較不利於在地需求之快速調整與內部部署；開源三維軌道 App 通常僅具備**軌道展示**，但不含全目錄之鄰近篩選與 Pc（交會機率分析）。

**先確立 TLE 誤差分布，再談 Pc。** 在缺乏精密星曆、僅能倚賴公開 TLE 之情境下，任何鄰近篩選與碰撞機率（Pc）之可信度，**取決於對 TLE 誤差分布範圍之掌握**——不知誤差包絡，Pc 只是無根之數字。本文所依據之 TLE 誤差特性，來自一項**獨立之 TASA 委託研究**（TLE 半長軸雜訊底／誤差分布之量化，2026）：該研究以精密定軌目標之認證安靜期直接實測 TLE 誤差，得精密定軌目標之半長軸雜訊底可低至**次公尺**，而雷達追蹤之低軌目標（如 Starlink 級）則達**數十公尺**量級，且位置誤差隨傳播時間與太陽活動增長。本文即**在此誤差包絡之上**設計 Web App 之輕量化快速 Pc：以代表性之徑向／切向 1-σ（§4.4）作各向同性首階近似之排序代理，並誠實界定其僅適用快速穿越類、絕對值須由精密星曆 CDM 取代（此界定亦於第五節之 SOCRATES 交叉比對獲實證）。

**公開 TLE 與作業級 CDM 之差異（界定本文之能力層次）。** 須先釐清兩種資料層次之分工：作業級碰撞資料訊息（Conjunction Data Message, CDM）建立於**含真實協方差**之精密定軌，可給出可信之**絕對碰撞機率**；而公開 TLE **不含協方差**、係地面雷達擬合之產物，位置誤差達數公里且隨傳播時間增長。因此本文所謂之「受物理界定（physically-bounded）評估」，並非宣稱可取代 CDM 之絕對機率，而是**在已知 TLE 誤差包絡之下**提供受界定之**候選排序**；凡需絕對機率、次公里 miss 判定或協方差傳播者，仍回歸 CDM（詳見 §8、§9）。此一層次界定即本文誠實範圍宣稱之基礎。

需特別界定的是：**「瞬時鄰近」不等於「碰撞接近事件（conjunction）」**。低軌相對速度動輒 7–14 km/s，兩物體停留在 10 km 內僅約 1–2 秒；單一時刻的距離篩選會納入（a）恰好同時經過附近的無關物體、（b）同次發射的共軌 payload／debris 群、（c）編隊飛行衛星。**本文採「瞬時鄰近篩選（instantaneous proximity screening）」＋輕量 TCA 精化，係針對 Web App 之輕量化設計取捨**：以單一時刻之空間查詢快速圈出熱點供互動展示（避免在瀏覽器端維持全目錄之時間視窗傳播），再對少量候選以 TCA 精化收斂為真正逼近中的配對——因此全程明確界定「瞬時鄰近 ≠ conjunction」，不以快照計數冒充碰撞篩選。此外，本文亦以受控對照量化**資料時效（data currency）**對篩選之影響——這在互動式工具之討論中常被忽略。

**本文主線（一句話）。** 本文提出 **SatDashboard**——一套**以公開 TLE 為唯一輸入、可內部部署且近即時運行的整合式互動 SSA 平台**，其核心主張是：在僅有 TLE 的現實約束下，把「全目錄批次傳播 → 全對鄰近篩選 → TCA 精化 → 在地覆蓋預報 → 三維可視化」串成單一可互動管線，並對資料時效與碰撞機率之物理極限作誠實界定；它既非單純的展示型儀表板、亦非離線的接近報告演算法，而是兩者兼具、面向作業初篩與態勢展示的整合平台。本文貢獻可明確分為兩類：**系統貢獻**（可內部部署之模組化 Web 平台，整合全目錄傳播、篩選與在地覆蓋預報）與**方法貢獻**（瞬時 k-d tree 鄰近篩選＋輕量 TCA 精化，將真接近自共軌與瞬時鄰居中分離）。

本文貢獻對應三項核心能力，並輔以一項方法論貢獻：

1. **大規模 TLE 批次傳播。** 以向量化 SGP4（`SatrecArray`）達成**全目錄近即時**傳播：全 31,481 顆之單快照首次約 0.35 s、穩態約 52 ms，效能與資料齡無關且近線性擴展；
2. **全目錄快速近接篩選 + TCA 精化。** 以 k-d tree `query_pairs` 之瞬時鄰近篩選圈出熱點，再以輕量 TCA 精化收斂為真接近，並分類別（快速穿越／中速／共軌）報告 miss distance——避免把瞬時鄰近計數誤讀為 conjunction 計數；
3. **在地覆蓋預報與可視化整合。** 將台北地面站之 ±30 天覆蓋／過頂預報、三維地球儀與 Space-Track 選配整合、設定熱重載整合於單一 Web 介面；
4. **（方法論）資料時效量化與誠實範圍界定。** 以受控對照量化資料時效（同一 Starlink 星系，過期 TLE 較新鮮 TLE 多出約 4×@10 km 候選，多為傳播誤差假影），並以 **SOCRATES 交叉比對**（500 對最接近事件）完成正確性驗證，誠實界定近似 Pc 僅適用快速穿越類、絕對值須由精密星曆 CDM 取代。

**量化貢獻摘要（可衡量指標）。** 上述貢獻對應之具體數值為：(i) **處理規模與延遲**——全 31,481 顆之向量化傳播於 24 核工作站首次 median 0.35 s、穩態 52 ms，且延遲隨衛星數近線性（§5.2）；(ii) **TCA 精化之誤判降低**——10 km 快照之 8 個瞬時鄰近候選經 TCA 精化收斂為 4 個真接近，相對純距離計數**排除 50% 之非接近誤判**（1 個快速掠過但未逼近＋2 個共軌＋1 個中速被正確剔除，§5.4）；(iii) **資料時效敏感度**——過期 18.2 天 TLE 較新鮮 1.2 天 TLE 於 10 km 膨脹候選約 4×、於 5 km 約 14×（§5.3）；(iv) **與 SOCRATES 之定量一致**——500 對最接近事件之相對速度 |Δ| 中位 0.000 km/s、TCA |Δ| 中位 1.2 s（§5.5）。上述數值於第五節各對照組逐一給出來源與樣本數。

**術語定義（全文一致沿用）。** 為免混淆，先統一界定以下詞彙，後續各節均依此使用：

| 術語 | 定義 |
|---|---|
| 瞬時鄰近篩選 (instantaneous proximity screening) | 於**單一時刻**以空間查詢圈出彼此距離小於閾值之配對；為快照計數，**不等於** conjunction |
| 接近事件 (conjunction) | 兩物體**沿時間**真正逼近之事件；須經 TCA 精化確認距離隨時間收斂 |
| TCA (time of closest approach) | 一對物體相對距離之時間極小值時刻；其對應距離為 miss distance、對應相對運動為相對速度 |
| 快速穿越 (fast transit) | 相對速度 > 1 km/s 之候選對，具真實相對運動、為 conjunction 之候選 |
| 共軌 (co-orbital) | 相對速度 < 0.1 km/s 之候選對，距離近乎恆定，多為同批發射／編隊之持續同行 |
| Pc proxy（近似碰撞機率代理） | 施於快速穿越類之各向同性首階排序代理（§4.4），**非**作業級碰撞機率，絕對值須由精密星曆 CDM 取代 |

## 二、相關研究與系統定位

**軌道傳播。** SGP4/SDP4（Hoots & Roehrich, 1980；Vallado et al., 2006）為業界標準；本系統採其開源實作並優先使用批次化 `SatrecArray` 介面以攤平 Python 逐顆呼叫之額外負擔（Montenbruck & Gill, 2000 為軌道方法之通論參考）。TLE 之精度隨物體高度、資料齡與太陽活動變化，低軌傳播逾日誤差快速累積（Kelso, 2007）——此即本文第五節量化資料時效之動機。

**接近事件篩選。** 作業級全對接近篩選之標準做法為**多階時間視窗濾波**：Hoots, Crawford & Roehrich（1984）以遠地點／近地點、軌道幾何路徑與時間三重濾波，於龐大編目中排除不可能接近之配對；Alfano（2012）之環面路徑濾波以幾何走廊縮小候選集。此類方法本質上**沿時間視窗**求最接近點。本系統之 k-d tree `query_pairs`（Bentley, 1975）則為**單一時刻**之空間鄰近查詢——兩者分工互補：快照法以近 $O(N\log N)$ 快速圈出瞬時鄰近熱點供互動展示，再對少量候選以 TCA 精化沿時間軸求極值。全目錄對全目錄之公開接近報告（如 CelesTrak **SOCRATES**、NASA **CARA**、開源 **KeepTrack.space**）提供作業級參考，本文將 SOCRATES 定位為**正確性交叉比對基準**（第五、八節）。

**碰撞機率。** 嚴謹 Pc 需最接近點之相對協方差投影至遭遇平面（Foster & Estes, 1992；Alfano, 2005；Chan, 2008，等效面積 Rician 級數）。**低相對速度接近**則違反 2D 遭遇平面法之核心假設（高相對速度、線性相對運動、單次穿越），須改用 3D 非線性方法（Coppola, 2012）。本系統於篩選階段採一個**受 Chan (2008) 啟發之各向同性首階近似**作快速排序，並**僅施於快速穿越類**（見 4.4）。

**與既有工具之定位對比。** 表 1 以「全目錄鄰近篩選、TCA 精化、近似 Pc、在地覆蓋、可客製內部部署」五面向對比代表性工具。商用平台（STK）功能完整但客製與內部部署成本高；作業級接近報告（SOCRATES／CARA）權威但為離線報告、不可互動客製；開源三維檢視器（KeepTrack.space 等）擅長展示但不含全目錄鄰近篩選與 Pc。SatDashboard 之新意在於把上述能力以**可互動、可內部部署**之單一管線整合，並補上**資料時效之受控量化**這一常被忽略之環節。

**表 1　SatDashboard 與代表性 SSA／conjunction 工具之能力對比**

| 工具 | 全目錄鄰近篩選 | TCA 精化 | 近似 Pc | 在地覆蓋預報 | 可客製／內部部署 |
|---|:--:|:--:|:--:|:--:|:--:|
| STK（商用） | ○ | ○ | ○ | ○ | △（採購／授權成本高） |
| SOCRATES／CARA（作業級報告） | ○ | ○ | ○ | ✕ | ✕（離線報告、不可客製） |
| 開源三維檢視器（如 KeepTrack.space） | ✕ | ✕ | ✕ | △ | ○ |
| **SatDashboard（本文）** | **○** | **○** | **○（僅快速穿越類、代理）** | **○** | **○** |

系統定位：**互動式初篩、熱點偵測與態勢展示平台**——近即時、可客製、可內部部署，補商用平台與純展示型檢視器之間的空缺；其輸出為**候選排序**，作業級碰撞評估仍回歸含真實協方差之 CDM 流程。

## 三、系統架構

系統由 3,880 行單體 Flask 腳本重構為分層 Python 套件（表 2），各層職責單一、物理運算層不依賴 Flask，便於單元測試與重用。應用以 `create_app()` 工廠模式組裝，前後端分離（Jinja2 模板 + 靜態資源），並以 Docker 封裝、可於容器平台部署。

**資料流總覽（workflow）。** 系統之端到端管線為六階段：

```
匯入 (ingest)  →  傳播 (propagate)  →  篩選 (screen)  →  精化 (refine)  →  可視化 (visualize)  →  匯出 (export)
  TLE/Space-Track   向量化 SGP4        k-d tree            TCA + 分類          3D 地球儀 / 2D          REST / CDM
  → DuckDB          (§4.1)            query_pairs (§4.2)  + 近似 Pc (§4.3–4.4)  台北覆蓋 (§6)          decay 查詢
```

其中「傳播→篩選→精化」為近接分析主線，「匯入」與「可視化／匯出」為資料層與介面層；覆蓋預報（§4.5）並行掛接於傳播結果之上。此六階段對應下述各節之方法（§4）與實測（§5）。

**表 2　模組化分層架構與職責**

| 層 | 模組 | 職責 |
|---|---|---|
| config | settings／stations／classification_rules | 環境變數、路徑、常數之唯一來源；SSN 站點（29 站，公開地面站資訊彙整、可替換）與國別／星座分類規則外部化 |
| ingestion | db／metadata／index／spacetrack | DuckDB 存取、衛星索引（現行＋歷史時間軸）、統計、Space-Track 選配整合與降級 |
| physics | coords／propagate／coverage／conjunction | 純數學：座標轉換、向量化 SGP4、覆蓋／過頂、k-d tree 鄰近＋TCA 精化＋近似 Pc（無 Flask 依賴） |
| services | passes_service | 過頂預報背景執行服務 |
| api | 多個 Flask Blueprint | 31 個 REST 端點（頁面／位置／過頂／接近／圖層／管理） |
| web | templates／static | globe.html（3D）、taipei.html（2D）＋ JS/CSS |

## 四、核心方法

**符號表（Notation）。** 下表列出本節常用符號與單位，各符號於首次出現時亦於文中定義：

| 符號 | 意義 | 單位 |
|---|---|---|
| $N$ | 目錄中有效衛星數 | — |
| $t$ | 目標（量測）時刻 | UTC |
| $\mathbf{r}_i(t)$ | 第 $i$ 顆之慣性系（ECI）位置 | km |
| $d$ | 鄰近篩選距離閾值（預設 10 km） | km |
| $\tau$ | 一對物體中較長之軌道週期 | s |
| $m$ | 精化後之最小距離（miss distance） | km |
| $v_{\mathrm{rel}}$ | TCA 處之相對速度 | km/s |
| cls | 候選對分類（快速穿越／中速／共軌） | — |
| $\sigma_r,\sigma_t$ | 徑向／切向位置誤差 1-σ（代表值 0.1／0.5） | km |
| $r_A$ | 合成硬體半徑（等效 0.005 km） | km |
| $P_c$ | 近似碰撞機率排序代理（僅快速穿越類） | — |

近接分析主線之完整流程如演算法 1 所示：由全目錄批次傳播（§4.1）起，經 k-d tree 瞬時鄰近篩選（§4.2）、TCA 精化與分類（§4.3），至僅施於快速穿越類之近似 Pc 排序（§4.4）為止；覆蓋預報（§4.5）並行掛接於傳播結果之上。

**演算法 1　瞬時鄰近篩選＋TCA 精化＋近似 Pc**

```
輸入：全目錄 TLE 集合 T、目標時刻 t、距離閾值 d（預設 10 km）、
      代表性 1-σ (σ_r, σ_t)、硬體半徑 r_A
輸出：候選對清單 C（各含 分類、TCA、miss、相對速度、Pc 或 N/A）

# 階段一：批次傳播（§4.1）
1  A ← 建構或重用 SatrecArray(T)          # 首次由 TLE 解析、之後跨快照重用
2  R ← A.sgp4(t)                          # 一次向量運算取得全體慣性系位置 r_i(t)
3  R ← 濾除高度不在 [-500, 80000] km 之異常解

# 階段二：瞬時鄰近篩選（§4.2）
4  KD ← 建 k-d tree(R)                     # O(N log N)
5  P ← KD.query_pairs(d)                   # 枚舉當下距離 < d 之所有配對（瞬時鄰近，非 conjunction）

# 階段三：逐對 TCA 精化與分類（§4.3）
6  C ← ∅
7  for each (i, j) in P:
8      τ ← max(period_i, period_j)                    # 取較長軌道週期
9      粗掃 [t−τ, t+τ]（步長 5 s）求相對距離近似極小
10     細掃 極小鄰域（步長 0.25 s）→ 得 TCA、miss distance m
11     v_rel ← 以 TCA 前後有限差分估相對速度
12     if v_rel > 1 km/s:        cls ← 快速穿越
13     elif v_rel < 0.1 km/s:    cls ← 共軌
14     else:                     cls ← 中速
15     # 階段四：近似 Pc — 僅快速穿越類（§4.4）
16     if cls = 快速穿越:
17         σ² ← σ_r² + σ_t²                            # σ 為代表值，非逐對真實協方差
18         Pc ← (1 − exp(−r_A²/2σ²)) · exp(−m²/2σ²)   # 排序代理 (Proxy Metric)，非 2D covariance integration、非統計機率
19     else:
20         Pc ← N/A            # 共軌／中速類不輸出 Pc，其風險須另用 3D 非線性方法
21     C ← C ∪ {(i, j, cls, TCA, m, v_rel, Pc)}
22 return C 依 m 遞增（或 Pc 遞減）排序
```

**本架構之設計理由（why this architecture）。** 三項設計選擇各有明確動機：(1) **批次 SGP4（SatrecArray）**——互動式工具須在近即時內傳播全目錄，逐顆 Python 呼叫之額外負擔會使延遲隨 $N$ 線性放大且常數大，批次化將其攤平為單次向量運算並可跨快照重用（§5.2 實測穩態 52 ms）；(2) **k-d tree 空間查詢**——全對距離為 $O(N^2)$（31,481 顆約需 $5\times10^8$ 次運算），不適合互動延遲，k-d tree 以 $O(N\log N)$ 建樹加輸出敏感之枚舉在單一時刻圈出鄰近熱點；(3) **單軌週期 TCA 精化**——瞬時鄰近含大量共軌與瞬時鄰居，須沿時間求最接近點方能辨真接近，取一個軌道週期係因兩體之最接近點必落於其中，且候選僅數十對、成本極小。三者合起來即「近即時、可互動、且不以快照冒充 conjunction」之最小可行架構。**資料與服務層之選擇同理**：以 **DuckDB** 為嵌入式分析型後端（免額外資料庫伺服器、單機即可快速掃描 TLE 檔案），以 **TTL 快取（可選 Redis）** 攤平重複查詢之延遲，並以 **REST 端點**（Flask Blueprint）解耦前後端——皆服務於「可內部部署、低維運負擔」之目標，而非引入不必要之外部相依。

### 4.1 向量化 SGP4 傳播

給定全目錄 $N$ 顆衛星之 TLE 與目標時刻 $t$，系統以 `SatrecArray`（sgp4 套件，Vallado et al., 2006 之開源實作）一次批次傳播取得慣性系位置 $\mathbf{r}_i(t)$；當批次介面不可用時自動退回逐顆傳播。批次化將 $N$ 次 Python 層呼叫攤平為單次向量運算；`SatrecArray` 於首次由 TLE 解析建構，之後可**跨快照重用**（穩態延遲因此遠低於首次）。傳播後以 ECI→地理座標批次轉換，並依高度合理範圍（$-500$ 至 $80{,}000$ km）濾除異常解。

### 4.2 瞬時鄰近篩選

以有效衛星之慣性系座標建 k-d tree，呼叫 `query_pairs(d)` 枚舉所有**於當下時刻**相互距離小於閾值 $d$（預設 10 km）之配對，複雜度為建樹 $O(N\log N)$ 加輸出敏感之枚舉，遠優於暴力 $O(N^2)$。此步驟產出**瞬時鄰近候選**——其中多數並非逼近中之 conjunction，須經 4.3 之 TCA 精化辨別。

**閾值選取之理據與取捨。** 篩選閾值 $d$ 為**召回優先之粗篩門檻**，其選取須大於下游關注之接近距離加上 TLE 位置不確定度包絡：新鮮 TLE 之低軌位置誤差約數公里量級（§1 所引 TASA 研究），作業級接近評估之關注尺度多在 1–5 km，故取 $d=10$ km 可在**幾乎不漏（低偽陰）**下把候選集壓到數個至數十個；取 $d=5$ km 則更嚴、候選更少但對 TLE 誤差更敏感（易因誤差漏掉真接近）。因本步為粗篩、下游尚有 TCA 精化與分類過濾，故偏向**寬閾值以壓低偽陰**、把偽陽留給 TCA 精化剔除；$d$ 於介面可調，使用者可依 SOP 之保守度自訂（本文 §5 併報 10 km 與 5 km 兩檔以示敏感度）。

### 4.3 TCA 精化

對每一瞬時鄰近候選對，沿當下時刻 $\pm 1$ 軌道週期（取兩物體週期之**較長者**，約 ±55 分）以粗掃（5 s 步長）加細掃（極小值附近 0.25 s）求相對距離之極小值，得**真正的最接近時刻（TCA）與最小距離（miss distance）**，並以 TCA 前後有限差分估計**相對速度**。候選對僅數個至數十個，計算量極小（約 10 ms/對）。相對速度提供分類：

- **快速穿越**（相對速度 $>1$ km/s）：具真實相對運動，為 conjunction 之候選；其中精化後 miss distance 明顯小於快照距離者為**真接近中**。
- **中速**（$0.1$–$1$ km/s）：介於其間，多為異軌交會之邊界情形，個別檢視。
- **低相對速度／共軌**（$<0.1$ km/s）：距離近乎恆定，多為同批發射／編隊之**持續同行**；惟須注意——低相對速度接近其實是碰撞評估中著名之困難案例（停留時間長、累積機率未必低），其風險評估需另用 3D 非線性方法（Coppola, 2012），**非本文 2D 代理之適用範圍**（見 4.4）。

**分類閾值之選取與可重現性。** 三類之相對速度閾值為固定且可重現之規則：**快速穿越 $v_{\mathrm{rel}}>1$ km/s、中速 $0.1\le v_{\mathrm{rel}}\le 1$ km/s、共軌 $v_{\mathrm{rel}}<0.1$ km/s**（觀察窗為當下 ±1 軌道週期、相對速度以 TCA 前後有限差分估計）。閾值之物理理據：異軌交會之相對速度多在數 km/s 量級（LEO 典型 7–14 km/s），故 $>1$ km/s 明確屬異軌穿越、滿足 2D 遭遇平面之線性穿越假設；同批發射之共軌／編隊其相對速度近乎為零（維持相對位置），故 $<0.1$ km/s 用以識別「持續同行」而非逼近；$0.1$–$1$ km/s 之過渡帶標為中速、逐案檢視。此三閾值與觀察窗長度為公開之確定性參數，任何人以相同 TLE 與參數皆可重現同一分類。

**為何搜索窗取一個軌道週期。** 兩衛星之相對幾何以其軌道運動為週期性驅動：任一物體每經過**一個軌道週期**即回到軌道上之相同相位，故一對物體之相對距離函數在**一個（較長者之）軌道週期**內必已涵蓋其會合幾何之一個完整循環，最接近點（TCA）必落於當下 ±1 週期之內；取更長之窗只會重複已涵蓋之幾何、徒增成本，取更短則可能在會合恰在窗邊界時漏掉極小值。取兩物體週期之**較長者**係為涵蓋較慢者之完整循環（保守選擇）。此即「一個軌道週期」為必要且充分之搜索範圍之理由。

**為何 5 s 粗掃不會遺漏極小值。** 低軌相對速度約 7–14 km/s，兩物體停留於 10 km 內之時間尺度僅約 1–2 s，短於 5 s 粗掃步長；乍看之下 5 s 粗掃似乎會跳過此窄峰。**關鍵在於此候選對於篩選時刻 $t_0$ 已處於 10 km 內**（篩選之定義），故 TCA 精化之搜索係**以 $t_0$ 為錨點**展開——粗掃網格必含一個距離顯著下降（$<10$ km）之取樣點，即便 5 s 步長錯過極小值之**頂點**，仍必然捕獲該次會合之**下降區段**；隨後於此鄰域以 0.25 s 細掃即可收斂至真正頂點。換言之，粗掃負責「定位哪一次會合」、細掃負責「求該次會合之精確極小」，兩者分工使窄峰不致遺漏。細掃 0.25 s 對應之 TCA 時間誤差為次秒、其 miss distance 幾何誤差於極小點附近為二階小量（$\ll$ 快照級高估）。**敏感性與取捨（定性）**：步長越細則 miss/TCA 越準但每對成本越高；因候選僅數十對、每對約 10 ms，本文採單一組（5 s／0.25 s）已足，未對步長作完整掃描（列為未來工作）。實務上可依場景調整——快速初篩可放寬粗掃、精密複核可再細化細掃步長。此步驟使「conjunction」一詞站得住腳，並直接回應快照法之核心限制（第五節量化）。

### 4.4 近似碰撞機率（僅快速穿越類）

對**快速穿越類**候選對，以精化之 miss distance $m$ 代入受 Chan (2008) 啟發之各向同性首階近似：

$$\sigma^2 = \sigma_r^2 + \sigma_t^2, \qquad P_{c,\text{base}} = 1 - \exp\!\left(-\frac{r_A^2}{2\sigma^2}\right) \tag{1}$$

$$P_c = P_{c,\text{base}} \cdot \exp\!\left(-\frac{m^2}{2\sigma^2}\right) \tag{2}$$

其中 $r_A$ 為合成硬體半徑（等效 0.005 km）。**適用界定**：(i) 式 (1)(2) 取 Chan 級數首項並假設圓對稱協方差，非其各向異性等效面積解；(ii) $\sigma_r=0.1$、$\sigma_t=0.5$ km 為**代表性量級假設，非個別物體之真實協方差**——其量級取自 §1 所引 TASA 委託之 TLE 誤差分布研究之包絡（TLE 誤差隨高度、資料齡與太陽活動變化）；(iii) 式 (1)(2) 之高相對速度、線性穿越假設**僅對快速穿越類成立**，故**共軌／低相對速度類不輸出 Pc（標為 N/A）**，其風險須另用 3D 非線性方法。此式僅作快速排序代理，作業級評估須改用含真實協方差之 CDM。

**適用與不適用範圍（明列，避免誤認為正式碰撞機率模型）。**

- **適用：** 快速穿越類（$v_{\mathrm{rel}}>1$ km/s）之單次線性穿越遭遇，用於**候選之相對排序**（何者優先送 CDM）。
- **不適用：** (i) 共軌／低相對速度（$v_{\mathrm{rel}}<0.1$ km/s）之長駐留遭遇——違反線性穿越假設，**直接不輸出 Pc（標 N/A）**；(ii) 高階相對運動或非線性遭遇；(iii) **高不確定度情境**（如大 TLE 齡使位置誤差遠超代表性 σ=0.1／0.5 km 時，proxy 之 σ 已不足以代表真實誤差，輸出僅供參考、不應據以排序）；(iv) 需**絕對**碰撞機率、含真實協方差之作業級判定。凡此皆須回歸 3D 非線性方法（Coppola, 2012）或精密星曆 CDM。**本 proxy 不是、也不宣稱是正式碰撞機率模型。**

**近似之假設、參數來源與偏差性質（回應審查）。** 為使讀者能判斷此 proxy 何時可信，明列其近似與限制：

- **數學形式與所忽略者。** 式 (1)(2) 將遭遇平面之相對位置誤差近似為各向同性二維高斯（$\sigma^2=\sigma_r^2+\sigma_t^2$），並取 Chan (2008) 等效面積級數之**首項**。其**明確忽略**：兩物體協方差之各向異性與交叉相關項、遭遇平面之投影方向、以及個別物體真實協方差之差異——皆以單一代表性 $\sigma$ 取代。
- **參數來源。** $(\sigma_r,\sigma_t)=(0.1,0.5)$ km 非任意設定，而係取自 §1 所引 TASA 委託 TLE 誤差研究之**低軌位置誤差包絡量級**（切向誤差通常大於徑向，故 $\sigma_t>\sigma_r$）；此為**族群級代表值**而非逐對真值。
- **有效 regime。** 各向同性首階近似在**高相對速度、單次線性穿越**（即快速穿越類，相對速度 > 1 km/s）之遭遇下最為合理；於低相對速度／共軌類則假設破壞，故本文**明確不輸出 Pc**。
- **偏差性質與定位。** 因以單一 $\sigma$ 取代逐對協方差，本 proxy 之絕對值**可能高估或低估**個案真實 Pc（視該對實際誤差相對 0.1／0.5 km 之大小），故**僅作候選之相對排序**，不作絕對風險判定。**本文未取得逐對真實協方差**，因而**未能提供 proxy 對全協方差 CDM 之定量偏差比較**；此為本方法之已知限制，列為未來工作（§9）。其正確定位為 **first-pass screening**——縮小需送 CDM 之候選集，而非取代 CDM。§5.5 之 SOCRATES 交叉比對亦從實證面佐證此界定：次公里 miss 於 TLE 精度下不可靠，故絕對 Pc 必須回歸精密星曆 CDM。

**正名：此 $P_c$ 為「正規化距離／幾何指標」而非統計機率。** 因採用固定代表值 $\sigma_r=0.1$／$\sigma_t=0.5$ km，而**當 TLE 齡變長或太陽活動劇烈時，實際 $\sigma$ 可能遠大於 $0.5$ km**，式 (2) 之輸出並非該遭遇之實質碰撞機率。宜將其理解為**「在假定幾何誤差下、對相對距離之二維歸一化指標（Normalized Distance/Geometry Metric）」**——即以 miss distance 相對於假定 σ 之歸一化程度給出一個 $[0,1]$ 之單調排序分數，**純粹用於候選之快速排序**。對排序穩定度而言，只要同一批候選採同一組 σ，其相對次序即穩健（單調於 $m$）；但**絕對數值不具機率意義**，讀者不應將其解讀為統計機率。此即本文全程以「proxy／代理」稱之、並拒絕輸出於共軌與高不確定度情境之根本原因。

### 4.5 在地覆蓋、資料層與可擴充性

**在地覆蓋與過頂預報。** 以地面站（台北，25.033°N／121.565°E）為中心，將傳播所得衛星位置轉為相對仰角／方位，套用最小仰角遮罩（5°）；覆蓋半徑（2,000 km 斜距）為每一時刻**可見性閘門**（僅斜距內、且高於仰角遮罩者計入當下覆蓋集合），不將任何物體排除於編目與傳播之外。因幾何之故，覆蓋集合以低軌物體為主；提供 **±30 天時間軸**回放。

**何以選台北、覆蓋指標與決策價值。** 選台北係因其為本系統開發與示範之在地站（作者所在地），且位處中低緯（25°N），可頻繁見到高傾角低軌星系（如 Starlink、遙測衛星）之過頂，適合作可觀測性密集之示範案例；此站點為外部化設定，可一鍵替換為任一地面站。**須強調：台北為示範用例**，用以展示在地覆蓋預報能力，非對特定作業任務之 operational 主張；其覆蓋邏輯（可見性閘門＋過頂時窗）對任一地面站皆通用。**覆蓋指標**明確定義為兩項：(i) **瞬時覆蓋集合大小**——某時刻通過可見性閘門（斜距 ≤ 2,000 km 且仰角 ≥ 5°）之物體數；(ii) **過頂時窗**——各物體進入／離開閘門之起訖時刻與最大仰角。**對操作者之決策價值**在於：可據以（a）規劃地面站之觀測／聯絡排程（何時、哪顆、最大仰角多少）、(b) 預告在地上空之密集過頂時段以配置人力、(c) 對特定 NORAD 監測清單提供在地過頂預警。

**與接近篩選之串接：作為在地觀測站之可觀測性過濾器（Observability Filter）。** 覆蓋模組並非獨立功能，而是**接近篩選之下游行動介面**：當分析員以 §4.2–4.4 篩出高風險配對後，可**立即透過在地覆蓋模組確認該事件是否落於台北（或指定地面站）之光學／雷達可視仰角內**，以決定能否就地安排後續追蹤資源（排定觀測時窗、通知感測器）。如此，「全目錄接近篩選 → 在地可觀測性過濾 → 追蹤資源調度」串成一條完整之作業鏈，使覆蓋預報與接近篩選在 operational 層面緊密銜接，而非各自為政。**適用性說明**：覆蓋集合內之低軌物體，其過頂時刻之預報誤差隨天數增長（大氣阻力不確定性累積），遠期時間軸宜作趨勢參考。

**資料層與整合。** 資料以 **DuckDB** 為後端，索引具 TTL 快取（統計 600 s、鄰近 120 s；可選 Redis 後端）。**Space-Track** 為選配整合，缺憑證時自動降級為僅用本地資料。系統支援四類**使用者自訂資料**（TLE、衛星目錄、NORAD 監測清單、GeoJSON 圖層），放檔即生效（或以 `POST /api/admin/reload_cats` **熱重載**）。系統並記錄每筆 TLE 之 epoch，可依**資料齡**過濾或降權（第五節）。**合規說明**：若對外提供介面轉發 Space-Track 資料，須遵循其使用者協議之再散布條款；本系統以內部部署為預設，並以使用者自備憑證存取來源資料。

## 五、效能與行為實測

### 5.1 實驗設置與可重現性

**硬體與軟體環境。** 全部量測於單一工作站進行：Intel Raptor Lake（24 實體／32 邏輯核心）、64 GB RAM、Windows 11；Python 3.13，關鍵依賴 sgp4 2.25、SciPy 1.16、NumPy 2.5、DuckDB。無 GPU 加速、無多機分散；所有時間量測均為**單機、5 次執行之中位數（median of 5 runs）**，除傳播順序外無隨機性來源（k-d tree 與 TCA 掃描為確定性演算法，故不涉隨機種子）。

**資料版本與時間標記。** 三組實驗之輸入界定如表 3：效能／擴展採**全目錄快照**（Space-Track，31,734 顆，經高度濾除後 31,481 顆有效）；資料時效與行為實測採 **CelesTrak Starlink 目錄**（新鮮組中位齡 1.2 天、過期組中位齡 18.2 天，同一星系）；正確性驗證採 **CelesTrak SOCRATES**（sort-minRange，98,939 對）之前 500 對。所有 TLE 之 epoch 逐筆記錄，資料齡即以「量測時刻 − epoch」計。

**表 3　各實驗之資料來源、時間標記與樣本數**

| 實驗（小節） | 資料來源 | TLE 中位齡 | 樣本規模 |
|---|---|--:|--:|
| 效能／擴展（§5.2） | Space-Track 全目錄快照 | 不適用（與齡無關） | 31,481 顆有效 |
| 資料時效對照（§5.3） | CelesTrak Starlink（同星系） | 1.2 天 / 18.2 天 | ~10.8k／組 |
| 行為＋TCA（§5.4） | CelesTrak Starlink（新鮮） | 1.23 天 | 10,767 顆 → 8 候選 |
| SOCRATES 驗證（§5.5） | CelesTrak SOCRATES 前 500 對 | 最新 | 500 對／736 物體 |

**執行流程。** 一次完整實驗依 §3「資料流總覽」之六階段執行：ingest（載入 TLE 至 DuckDB）→ propagate（`SatrecArray` 批次傳播至量測時刻）→ screen（k-d tree `query_pairs`）→ refine（逐候選 TCA 精化與分類）→ 統計輸出。**可用性（Code & Data Availability）**：系統以 Docker 封裝、可於容器平台一鍵重建環境（§7）；因部分來源資料受 Space-Track／CelesTrak 使用者協議約束，發布時將提供最小可執行容器與**合成測試集**（含固定 TLE snapshot 與預期輸出）供覆現，實際來源資料請讀者以自備憑證自 Space-Track／CelesTrak 拉取。

### 5.2 效能與擴展（與資料齡無關）

**對照組設計。** 為分離「演算法效率」「資料時效物理誤差」與「引擎正確性」三者，本節設三組受控對照，各自對應圖或表：(a) **規模對照**（§5.2）——延遲隨衛星數（5k/10k/20k/31k）之擴展，量化與資料齡無關之純效率（圖 1、表 4）；(b) **資料時效對照**（§5.3）——同一 Starlink 星系、同一方法，僅改變 TLE 資料齡（新鮮 1.2 天 vs 過期 18.2 天），量化 TLE 時效造成之候選膨脹（圖 2 左）；(c) **TCA 精化前後對照**（§5.4）——同一新鮮快照下，瞬時鄰近計數（篩選）與 TCA 精化後之真接近計數之差異（圖 2 右）；並以 (d) **SOCRATES 交叉比對**（§5.5、表 5）對外部權威值驗證引擎正確性。特別強調：(a) 之效率提升**與 TLE 資料品質無關**——效率來自向量化與空間索引，時效效應則獨立見於 (b)，兩者不可混為一談。

**效能與擴展（與資料齡無關）。** TLE 解析、傳播與空間查詢之延遲僅取決於物體數與幾何，與 TLE 資料齡無關，故以全目錄（31,734 顆、經高度濾除後 31,481 顆有效）量測（表 4、圖 1 左）：首次含 TLE 解析約 302 ms、傳播 16 ms、建樹 12 ms、`query_pairs`（10 km）24 ms，**首次合計約 0.35 s**；`SatrecArray` 快取後**穩態每快照約 52 ms**。傳播延遲隨衛星數**近線性**（5k/10k/20k/31k：2.9/4.8/10.3/14.7 ms），佐證 $O(N)$ 傳播與 $O(N\log N)$ 建樹之分析。**相對於暴力全對篩選之計算節約**：暴力全對距離為 $O(N^2)$，31,481 顆約需 $N^2/2\approx5\times10^8$ 次距離運算；本系統 k-d tree 之建樹＋查詢實測僅 **36 ms（12＋24）**，TCA 精化又僅施於數十個候選（每對約 10 ms），故篩選階段之計算量較暴力法低約 **3–4 個數量級**——此即互動延遲得以成立之關鍵。

![圖 1　單快照全目錄延遲分解（左）與向量化傳播之近線性擴展（右）。資料：Space-Track 全目錄快照（31,481 顆有效）；環境：Intel Raptor Lake 24 核、sgp4 2.25；5 次執行之中位數；與 TLE 資料齡無關。](fig_ssa_perf.png)

**表 4　效能實測。** 資料：Space-Track 全目錄快照（31,481 顆有效）；環境：Intel Raptor Lake 24 核／64 GB、Python 3.13、sgp4 2.25、SciPy 1.16、NumPy 2.5；數值為 5 次執行之中位數。

| 項目 | 量測值 |
|---|---|
| TLE 解析（twoline2rv，僅首次，可快取） | 302 ms |
| 向量化傳播（SatrecArray.sgp4） | 16 ms |
| k-d tree 建樹 | 12 ms |
| `query_pairs`（10 km） | 24 ms |
| 首次合計 / 穩態（快取後） | 約 0.35 s / 約 52 ms |
| 傳播擴展（5k/10k/20k/31k） | 2.9 / 4.8 / 10.3 / 14.7 ms |

### 5.3 資料時效之決定性影響（受控對照）

**資料時效之決定性影響（受控對照）。** 行為結果（配對、分類、miss）**必須用新鮮 TLE**：低軌 TLE 傳播 18 天，位置誤差可達數十公里，足以憑空製造或抹除近接。為量化此效應，於**同一 Starlink 星系（~10.8k）、同一方法**下比較兩種資料齡（圖 2 左）：過期 TLE（中位齡 18.2 天）於 10 km 得 **31** 個候選、於 5 km 得 14 個；新鮮 TLE（中位齡 1.2 天，取自 CelesTrak）於 10 km 僅 **8** 個、於 5 km 僅 1 個。**過期資料膨脹候選約 4×（@10 km）至 14×（@5 km），多為傳播誤差假影。** **須明確解讀：此膨脹係「資料時效性造成的誤報增加」，而非 screening 方法本身不穩定**——同一 k-d tree＋TCA 管線施於新鮮與過期資料，差異全由 TLE 位置誤差（隨傳播時間增長）驅動，方法本身為確定性且穩定。故下述行為實測一律採新鮮資料，並於部署時以資料齡旗標降權。**適用範圍之界定**：此膨脹倍數（~4×@10 km）係於 **Starlink 樣本**量測；其**機制為一般性**（TLE 位置誤差隨傳播時間增長，對任何星座皆成立），惟**膨脹之絕對倍數會隨軌道高度與大氣阻力而異**——低軌（阻力大）之誤差成長較快、倍數可能更高，高軌較慢。故此倍數宜視為 Starlink 級低軌之代表值，跨星座之定量外推須另行量測。

### 5.4 新鮮資料之行為實測（TCA 精化前後對照）

**新鮮資料之行為實測（TCA 精化）。** 以新鮮 Starlink 目錄（10,767 顆、TLE 中位齡 1.23 天）為例（圖 2 右）：10 km 快照得 **8 個候選**，TCA 精化（約 10 ms/對）分類為 **5 個快速穿越（其中 4 個真接近中）、2 個共軌、1 個中速**。分類別報告 miss（避免混類扭曲，回應審查）：**快速穿越類**（具 conjunction 意義）之 miss distance 中位 **5.5 km**、最小 2.3 km；**共軌類**之「miss」實為隊形間距（3–6 km），另述。**精化前後對照**：純快照計數為 8，TCA 精化後之真接近為 4，**非接近誤判降低 50%**（1 個快速掠過未逼近＋2 個共軌＋1 個中速被剔除）；此即演算法貢獻 (ii) 之來源。而過期資料（31）更會把此高估放大數倍——凸顯 TCA 精化與新鮮資料**兩者缺一不可**。

（說明：本次行為實測採新鮮 **Starlink** 目錄，因 CelesTrak 對完整 active 目錄之重複請求採 2 小時更新之禮貌性限流；效能與擴展則以全目錄量測，因其與資料齡及星系組成無關。）

![圖 2　資料時效受控對照（左，同一 CelesTrak Starlink 星系 ~10.8k、僅資料齡不同：1.2 天 vs 18.2 天）；新鮮資料之 TCA 精化分類（右，10,767 顆、中位齡 1.23 天，10 km 快照 8 候選 → 4 真接近）。](fig_ssa_tca.png)

### 5.5 正確性驗證：SOCRATES 交叉比對

**正確性驗證：SOCRATES 交叉比對（已完成）。** 為驗證引擎正確性並化解視窗不匹配（SOCRATES 報未來 7 天之 TCA、本系統快照掃當下 ±1 週期），採「**同對、各自算**」策略：取 CelesTrak **SOCRATES**（sort-minRange，共 98,939 對）**最小 miss 之前 500 對**接近事件（涉 736 個物體，**全數於本目錄命中**），對每一對以本系統之最新 TLE 與 TCA 精化引擎，於 SOCRATES 所報 TCA 附近（±20 分粗掃 + 細掃）**獨立重算** TCA、miss distance 與相對速度，再與 SOCRATES 權威值比對（表 5）。結果分兩面：

**表 5　SOCRATES 交叉比對。** 資料：CelesTrak SOCRATES（sort-minRange，98,939 對）最小 miss 之前 500 對（涉 736 物體、全數於本目錄命中）；本系統以獨立最新 TLE 於 SOCRATES 報告 TCA 附近重算。

| 比對量 | 一致性結果 | 判讀 |
|---|---|---|
| 相對速度 | \|Δ\| 中位 **0.000 km/s** | 交會速度幾何一致 → 引擎正確 |
| TCA 時刻 | \|Δ\| 中位 **1.2 s**（81% 落於 60 s 內） | 最接近時刻一致 → TCA 精化正確 |
| miss distance | 本系統中位 **1.6 km** vs SOCRATES **0.18 km**；相關係數 ≈ 0；69% \|Δ\|<5 km、83% 本系統獨立算得 <25 km | 次公里 miss 受 TLE 精度主導（見判讀） |

**(1) 編碼運動學高度一致——驗證引擎**：相對速度與 TCA 時刻與 SOCRATES 近乎相同，證本系統之傳播與 TCA 精化正確重現其交會幾何。**(2) 絕對 miss 於次公里尺度不相關——實證 TLE 精度極限**：因這 500 對為最接近（中位 180 m）之預測，miss distance 位於 TLE 精度雜訊底、對所用 TLE 極度敏感（本系統採獨立之最新 TLE、與 SOCRATES 不同源），故絕對值不相關實屬預期。此結果**獨立佐證 §4.4／§8 之界定**：TLE 僅堪作接近篩選與熱點偵測；絕對 miss／Pc 須改用含真實協方差之精密星曆 CDM。為避免以單一統計量代表全體，表 5 除中位數外併報分布（TCA 81% 落於 60 s 內、miss 69% |Δ|<5 km、83% 本系統獨立算得 <25 km），顯示運動學一致性為系統性、而非個別對之巧合；miss 之近零相關亦跨全 500 對成立，非離群點主導。

**SOCRATES 交叉比對能證明與不能證明者（避免過度推論）。** 此比對為**運動學驗證**：證明本系統之傳播與 TCA 精化能在相同輸入幾何下重現 SOCRATES 之相對速度與 TCA。它**不**證明本系統（或 SOCRATES）之**絕對物理準確性**——因兩者皆以 TLE 為輸入、同受 TLE 精度限制，故次公里 miss 不可靠；真正之物理準確性須以精密星曆／實測 CDM 為準。換言之，SOCRATES 比對是**引擎正確性**之獨立佐證，而非**物理真值**之獨立驗證。**數值意義與樣本限定**：樣本為最接近之 500 對（特定類別），故一致性陳述限於該樣本之運動學——relative-speed |Δ| 中位 **0.000 km/s** 表示兩引擎之相對速度差在此樣本內小於捨入位、TCA |Δ| 中位 **1.2 s** 表示最接近時刻幾乎重合；二者共同說明本系統之傳播與 TCA 精化正確重現了 SOCRATES 之交會幾何，但不外推至非最接近樣本或絕對距離準確性。**明確定性**：此比對是一項 **engine consistency check（引擎一致性檢核）**，**不是 independent collision truth set（獨立碰撞真值集）**——SOCRATES 與本系統同以 TLE 為輸入、同受 TLE 精度限制，故無一方可充當物理真值。**樣本選取規則與偏差**：樣本以「SOCRATES 依最小 miss 排序後取前 500 對」界定，屬**刻意之選取**（選最難、最接近者）；此選取對「絕對 miss 一致性」不利（次公里尺度落於雜訊底，故相關≈0 屬預期），但對「運動學一致性」中性——相對速度與 TCA 之重現不因選最接近而系統性偏移，故 0.000 km/s／1.2 s 之一致性非選取偏差所致。

### 5.6 主要量化結果一覽

表 6 將全文關鍵數字收斂於單表，供審閱者一覽（catalog size／runtime／raw vs refined candidates／TLE age／SOCRATES sample／Pc 適用性）；數值均為單機、5 次執行之中位數，候選數變化之原因見各節分析。

**表 6　主要量化結果一覽（全文數字收斂）**

| 面向 | 條件（含 TLE 齡） | 樣本規模 | 主要結果 |
|---|---|--:|---|
| 效能（§5.2） | 全目錄快照、24 核；與 TLE 齡無關 | 31,481 顆 | 首次 0.35 s／穩態 52 ms；近線性 $O(N)$；較暴力全對低 3–4 個數量級 |
| 資料時效（§5.3） | 同 Starlink 星系；齡 1.2 vs 18.2 天 | ~10.8k／組 | 過期 31 vs 新鮮 8（@10 km，~4×）；膨脹係資料時效假影、非方法不穩 |
| TCA 精化（§5.4） | 新鮮 TLE、齡 1.23 天 | 8 候選 | raw 8 → refined 4 真接近（排除 50% 非接近）；快速類 miss 中位 5.5 km |
| 正確性（§5.5） | SOCRATES 前 500 對；最新 TLE | 500 對／736 物 | 速度 \|Δ\| 0.000 km/s、TCA \|Δ\| 1.2 s（運動學一致，engine consistency check） |
| Pc 適用（§4.4） | 僅快速穿越類（$v_{\mathrm{rel}}>1$ km/s） | — | 共軌／低相對速度不輸出（N/A）；為排序代理（Proxy Metric）、非統計機率 |

## 六、系統功能與介面

前端提供 **3D 地球儀**（CesiumJS，globe.html）與 **2D 台北覆蓋**（taipei.html，含時間軸）兩視圖。主要互動功能包括：**NORAD 監測**（多顆同時追蹤、地球即時標示＋軌道弧、每 15 秒更新、可勾選或手動加入，上限 50 顆）、鄰近／接近面板（閾值可調、逐對顯示 miss distance、TCA 與 Pc）、CDM 與衰減（decay）查詢 API、以及自訂向量圖層開關。所有路由、參數與回應格式與原單體版一致，確保重構之行為等價。

## 七、工程實踐

系統之工程品質為本文重點之一：(1) **模組化**——由 3,880 行單體重構為 27 個模組、物理層與 Flask 解耦；(2) **可測試性**——128 項 pytest（純函式單元測試＋應用冒煙測試），涵蓋座標轉換、傳播、鄰近／TCA、覆蓋與各 API 端點；(3) **可部署性**——Docker 封裝、容器平台就緒；(4) **可維運性**——設定（分類規則、SSN 站點、過頂類別）全外部化並支援熱重載，前端 JS/CSS 改動不需重啟；(5) **可擴充性**——四類使用者自訂資料放檔即生效。此等實踐使系統從「研究原型」邁向「可維運之內部服務」。

## 八、討論與限制

**主要限制（一覽）。** 為使審閱者一眼掌握本系統之適用邊界，先摘列四項主要限制，細節見後：

- **TLE 精度極限（TLE precision limits）。** 僅以公開 TLE 為輸入、無協方差；雷達擬合位置誤差達數公里且隨傳播時間增長，故**次公里 miss 不可靠**、行為結果對資料齡敏感（§5.3），須採新鮮資料並以資料齡旗標降權。
- **Pc proxy 之範圍（Pc proxy scope）。** 各向同性首階、代表性 σ，僅為**排序代理（Proxy Metric）**、非統計機率；未取得逐對協方差，故未做 vs 全協方差 CDM 之定量偏差比較（未來工作）。
- **共軌／低相對速度事件（co-orbital / low-$v_{\mathrm{rel}}$ regimes）。** 2D 各向同性 Pc 之線性穿越假設不成立，本系統**不輸出 Pc**（標 N/A），其風險須另用 3D 非線性方法（Coppola, 2012）。
- **須精密星曆／CDM（need for precise ephemeris / CDM）。** 絕對 miss 與碰撞機率之判定超出純 TLE 能力，須以精密星曆（GNSS／SLR／DORIS）或含真實協方差之作業級 CDM 為之——此即本系統定位為 **first-pass screening、而非 CDM 替代品**之根本原因。SOCRATES 交叉比對僅為運動學驗證（引擎一致性），非絕對物理準確性之獨立驗證。

**近似 Pc 與適用類別。** 式 (1)(2) 為各向同性首階近似、僅施於快速穿越類，未使用每對真實相對協方差，不取代作業級 CDM；共軌／低相對速度類不輸出 Pc，其風險須另用 3D 非線性方法（Coppola, 2012）。**TCA 為兩體幾何。** 4.3 之精化沿一軌道週期求極值，已將快照鄰近收斂為真接近，但採兩體 SGP4 外推，未含機動與攝動不確定性之協方差傳播。**資料時效。** 第五節已量化過期 TLE 之候選膨脹；行為結果須以新鮮資料產生，部署應每日更新並以資料齡旗標降權。**正確性外部驗證已完成。** SOCRATES 交叉比對（第五節、表 5）以「同對、各自算」化解視窗不匹配，驗證引擎之運動學正確、並實證次公里 miss 之 TLE 精度極限。上述限制清楚界定本系統與作業級碰撞評估之分工，不減損其作為**近即時初篩、熱點偵測與態勢展示平台**之價值。

## 九、結論與展望

本文提出並實測 SatDashboard——一套以公開 TLE 為唯一輸入、可全目錄近即時運行且可內部部署的互動式 SSA 平台，將大規模批次傳播、瞬時鄰近篩選＋TCA 精化、與在地覆蓋預報整合於單一介面（量化成績詳見摘要與第五節，此處不復述）。**其架構之獨特性**在於：以「**全目錄近即時 SGP4 批次傳播 ＋ 記憶體內 k-d tree 瞬時篩選**」使系統能在大規模 TLE（逾 3 萬顆）下達成**穩態 52 ms 之網頁級互動響應**——此乃離線接近報告（不可互動）或純前端 JS 繪圖工具（僅展示、無全目錄篩選與 Pc）**所無法兼顧**者，正是本系統補足商用平台與純展示型檢視器之間空缺之關鍵。在**可部署性**上，此互動能力由一組刻意精簡之 operational components 支撐：**Docker** 封裝一鍵重建、**REST**（Flask Blueprint）解耦前後端、**DuckDB** 嵌入式後端免資料庫伺服器、選配 **Redis** 攤平重複查詢——使系統為「可維運之內部服務」而非一次性演算法 demo。

**何時使用 SatDashboard、何時仍需 CDM。** 本系統之適切用途為**近即時初篩與態勢展示**：對整個編目快速圈出鄰近熱點、以 TCA 精化排除瞬時鄰近之偽陽、並在僅有 TLE 時提供**受物理誤差包絡界定**之候選排序；其輸出為「值得進一步評估的候選集」。**不適用**於作業級碰撞決策——凡涉絕對碰撞機率、次公里 miss 判定或需協方差傳播者，仍須回歸含真實協方差之精密星曆 CDM 流程。簡言之，SatDashboard **餵給** CDM，而非取代之。**其 operational value 在於**：以近即時、僅需公開 TLE 之方式**支援分析員之事件分流（analyst triage）**——在送交作業級 CDM 覆核之前**先行降低偽陽（reduces false positives before CDM review）**，把昂貴之精密評估資源集中於真正需要者；且其可內部部署、低外部相依之特性**契合機構內部之部署工作流（fits internal-deployment workflows）**，無須依賴外部雲端服務或商用授權。**嵌入 analyst triage 之具體方式**：以每日新鮮 TLE 觸發全目錄篩選 → 產出排序候選清單 → 分析員由高分往下審、對可觀測者（經 §4.5 覆蓋過濾）即時調度追蹤資源 → 僅將高風險少量事件升交作業級 CDM，形成一條由篩選到決策之閉環。**一句定位**：本平台是以公開 TLE 進行**近即時 first-pass SSA 篩選**之工具，**不是高精度交會預報之替代品**。

**未來工作（務實優先序）。** (1) **精密星曆接入（precise-ephemeris ingestion）**——引入 GNSS／SLR／DORIS 級精密星曆，突破 TLE 精度天花板、使小尺度 miss 可信；(2) **協方差整合（covariance integration）**——接入 CDM 之真實相對協方差，使 Pc 由排序代理升級為可信之絕對機率，並補上 proxy 對全協方差之定量偏差驗證；(3) **自動化告警路由（automated alert routing）**——把瞬時篩選延伸為時間視窗式全域接近篩選（與 SOCRATES 同尺度可直接對比），並以事件驅動之 ingestion 排程、告警規則引擎與通知路由，將篩出之事件自動分派給對應分析員。更遠期含感測器接入、track fusion 與 STK 匯出。

**次要效益：SSA／SDA 推廣教育。** 除上述技術貢獻外，本系統之可互動、以公開資料運行之特性，使其適合作為 SSA／SDA 之教學與推廣工具——讓非專業使用者能具體觀察鄰近篩選、覆蓋預報與碰撞機率初估如何在僅有 TLE 之約束下運行及其邊界。此為系統之附帶效益，非其核心技術主張。

## 誌謝

本系統為作者自主新創研發之獨立成果，與任何機構均無隸屬或委辦關係。

## 參考文獻

[1] F. R. Hoots and R. L. Roehrich, "Spacetrack Report No. 3: Models for Propagation of NORAD Element Sets," Aerospace Defense Command, 1980.
[2] D. A. Vallado, P. Crawford, R. Hujsak, and T. S. Kelso, "Revisiting Spacetrack Report #3," AIAA 2006-6753, 2006.
[3] F. R. Hoots, L. L. Crawford, and R. L. Roehrich, "An Analytic Method to Determine Future Close Approaches Between Satellites," *Celestial Mechanics*, 33(2), 1984.
[4] S. Alfano, "Toroidal Path Filter for Orbital Conjunction Screening," *Celestial Mechanics and Dynamical Astronomy*, 113, 2012.
[5] J. L. Bentley, "Multidimensional Binary Search Trees Used for Associative Searching," *Communications of the ACM*, 18(9), 1975.
[6] F. K. Chan, *Spacecraft Collision Probability*, The Aerospace Press, 2008.
[7] V. T. Coppola, "Including Velocity Uncertainty in the Probability of Collision Between Space Objects," AAS 12-247, 2012.
[8] J. L. Foster and H. S. Estes, "A Parametric Analysis of Orbital Debris Collision Probability and Maneuver Rate for Space Vehicles," NASA/JSC-25898, 1992.
[9] S. Alfano, "A Numerical Implementation of Spherical Object Collision Probability," *J. Astronautical Sciences*, 53(1), 2005.
[10] T. S. Kelso, "Validation of SGP4 and IS-GPS-200D Against GPS Precision Ephemerides," AAS 07-127, 2007.
[11] T. S. Kelso and Analytical Graphics, Inc., "SOCRATES: Satellite Orbital Conjunction Reports Assessing Threatening Encounters in Space," CelesTrak. [Online]. Available: https://celestrak.org/SOCRATES/（存取於 2026）
[12] O. Montenbruck and E. Gill, *Satellite Orbits: Models, Methods and Applications*, Springer, 2000.
[13] P. Virtanen et al., "SciPy 1.0: Fundamental Algorithms for Scientific Computing in Python," *Nature Methods*, 17, 2020.
[14] Cesium GS, Inc., "CesiumJS: An Open-Source JavaScript Library for World-Class 3D Globes and Maps." [Online]. Available: https://cesium.com/platform/cesiumjs/（存取於 2026）
[15] 「TLE 半長軸雜訊底／誤差分布之量化」，內部技術報告（Internal Technical Report，TASA 委託案 TASA-S-1150268），2026.（本文引為 TLE 誤差包絡之外部依據；本系統之開發與該報告無隸屬關係。）
