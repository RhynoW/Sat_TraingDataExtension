# StoryMap Case 39 LinkedIn 貼文（中文／英文）

使用方式：LinkedIn 不支援 Markdown，請複製「貼文內容」區塊內的純文字。每則貼文都在 LinkedIn 3,000 字元上限內。

附件：
- 附圖（建議）：`附圖_Case39_圖表.png`。上圖是實踐二十號的 GEO 星下點經度（每 3 天一點），並列天通一號三顆星作對照；左下是 2021 年 6–7 月的每日傾角；右下是 2020 年初實踐二十號與實踐十七號每天的最近距離（對數座標）。圖由本專案依公開 TLE 繪製，沒有第三方著作權問題。
- PDF：`StoryMap_Case39_LinkedIn貼文.pdf`，依序為中文貼文、英文貼文、附圖與說明，文末附 HF Space StoryMap Case 39 連結與二維條碼。可用 LinkedIn 的「文件」功能上傳。由 `_build_case39_pdf.py` 產生（PDF 依 `.gitignore` 不入庫）。
- 沒有使用 China Spaceflight（@CNSpaceflight）的東五模型照片；若要附上，請先取得授權，或改為只放原貼文連結。

連結：
- StoryMap Case 39 中文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case39
- StoryMap Case 39 英文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case39&lang=en

內容依據：全部取自 StoryMap Case 39 頁面（2026-12-08 分析），沒有新增事實。
- 航展展品與 DFH-X 宣稱能力：中國空間技術研究院通信與導航衛星總體部微信公眾號、@CNSpaceflight。
- 實踐二十號發射、定點、LIPS-300、設計指標：CAST 官網 2020-01-05、科學網、澎湃新聞、新華網。
- 定點經度、傾角、Δv、與實踐十七號等衛星的距離：本專案用 Space-Track 公開 TLE 獨立計算。

---

## 中文貼文內容

中國空間技術研究院在第十六屆中國航展展出東方紅五號「全球移動通信衛星」1:2 模型，以及小型 GEO 平台 DFH-X。航展只有模型與規劃：沒有衛星名稱、數量、軌位或發射時間，DFH-X 的「192 TOPS」「50 Gbps」也沒有測試條件。

能用公開資料檢驗的，是東五平台已在軌近七年的首飛星實踐二十號（NORAD 44910）。只看 Space-Track 的公開 TLE，它說了航展沒說的三件事。

1️⃣ 它是一顆「會搬家」的 GEO 衛星
2020 年以來，實踐二十號在 27°E 到 125°E 之間換了 13 個定點，目前停在約 27.3°E。每次換位都是幾天內開始漂移、幾天內停住；最快一次是 2022 年 5 月每天向西約 2°，啟動加停止約 11 m/s。對照組天通一號三顆星，入軌後一直固定在 81.5°E、101.4°E、124.9°E。

另外，CAST 官網說它首個定點在 105.5°E，公開 TLE 從第一組 GEO 根數起卻在約 115.1°E。原因不明。

2️⃣ 電推進留下「每天一點點」的痕跡
2021 年 6 月 13 日到 7 月 17 日，它的傾角每天穩定下降約 0.011°，累積約 0.38°，粗估約 20 m/s，約為雜訊的 30 倍。這符合低推力電推進長時間點火的型態（推論）。相鄰兩組 TLE 只差約 0.003°，只找單次跳變的偵測方法不會觸發警報；要看多天趨勢才抓得到。

3️⃣ 剛定點時，實踐十七號在旁邊待了約 75 天
實踐二十號 2020 年 1 月定點時，2016 年發射的技術試驗衛星實踐十七號已經在約 115.3°E。之後約 75 天兩者大多在 100 km 內，最近約 9 km（3 月 13 日）。4 月實踐二十號東移，實踐十七號也跟著往東。這符合「就近觀測新平台」的型態，但官方沒有說明，是推論。網路上「實踐二十一號伴飛」的說法，公開 TLE 不支持：兩者最近約 306 km。

看不到的：換位的目的、在軌試驗的內容、新衛星的軌位與數量，以及軟體定義載荷在軌改變了什麼——軌道資料只看得到衛星在哪裡，看不到它在做什麼。

對台灣而言，GEO 帶不是靜止的：中國的 GEO 衛星可以、也確實在大範圍移動。監看需要補上兩個能力：持續追蹤經度換位，以及用多天趨勢偵測電推進的漸進機動。DFH-X 若普遍採用電推進，這類機動只會更多。

🔗 互動案例 Case 39（繁中／English／日本語）：
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case39

來源：中國空間技術研究院、China Spaceflight、科學網、澎湃新聞、新華網。定點經度、傾角、Δv 與衛星間距離是本專案用 Space-Track 公開 TLE 獨立計算的結果。

#太空態勢感知 #SpaceDomainAwareness #地球同步軌道 #電推進 #太空安全 #國家安全 #台灣太空 #OSINT

---

## English post

At the 16th China Airshow, the China Academy of Space Technology showed a 1:2 model of a DFH-5 "global mobile communication satellite" and DFH-X, a small GEO platform. It was models and plans only: no satellite names, numbers, slots or launch dates, and no test conditions behind DFH-X's "192 TOPS" and "50 Gbps".

What public data can test is DFH-5's first satellite, Shijian-20 (NORAD 44910), in orbit for almost seven years. Public Space-Track TLEs alone show three things the airshow did not.

1️⃣ A GEO satellite that moves house
Since 2020, Shijian-20 has used 13 slots between 27°E and 125°E and now sits near 27.3°E. Each move starts drifting within days and stops within days; the fastest, in May 2022, drifted west about 2° a day, roughly 11 m/s to start and stop. For comparison, the three Tiantong-1 satellites have stayed at 81.5°E, 101.4°E and 124.9°E since launch.

CAST says the first slot was 105.5°E; public TLEs put it near 115.1°E from the first GEO element set. The reason is unknown.

2️⃣ Electric propulsion, a little each day
From 13 June to 17 July 2021, its inclination fell steadily by about 0.011° a day, about 0.38° in total, roughly 20 m/s and about 30 times the noise. That fits long, low-thrust electric propulsion (inference). Consecutive TLEs differ by only about 0.003°, so a detector looking for single jumps never fires; you need multi-day trends.

3️⃣ Shijian-17 stayed close for about 75 days
When Shijian-20 arrived in January 2020, Shijian-17, a 2016 technology test satellite, was already near 115.3°E. For about 75 days they were mostly within 100 km, closest about 9 km on 13 March. When Shijian-20 moved east in April, Shijian-17 followed. That fits close observation of a new platform, but nothing official says so: inference. Claims that Shijian-21 escorted Shijian-20 are not supported by public TLEs: they never came closer than about 306 km.

What we cannot see: why it moves, what the on-orbit tests were, where new satellites will go, or what a software-defined payload changes on orbit. Orbit data shows where a satellite is, not what it is doing.

For Taiwan, the GEO belt is not static: Chinese GEO satellites can and do move over large distances. Monitoring needs two additions: tracking longitude relocations continuously, and using multi-day trends to catch gradual electric-propulsion maneuvers. If DFH-X uses electric propulsion widely, there will only be more of them.

🔗 Interactive Case 39 (Traditional Chinese / English / Japanese):
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case39&lang=en

Sources: CAST, China Spaceflight, ScienceNet, The Paper, Xinhua. Slots, inclination, Δv and distances computed independently by this project from public Space-Track TLEs.

#SpaceDomainAwareness #SSA #GEO #ElectricPropulsion #SpaceSecurity #NationalSecurity #Taiwan #OSINT
