# StoryMap Case 38 LinkedIn 貼文（中文／英文）

使用方式：LinkedIn 不支援 Markdown，請複製「貼文內容」區塊內的純文字。每則貼文都在 LinkedIn 3,000 字元上限內。

附件：
- 附圖（建議）：`附圖_Case38_圖表.png`。上圖是 2026-250A–D 四個物體每組 TLE 的平均高度（括號內為暫定衛星名稱），下圖是 101294（暫定星眼 01 星）與 ERMINAZ-2U、Reason-1 每天的最近距離（對數座標）。圖由本專案依公開 TLE 繪製，沒有第三方著作權問題。
- PDF：`StoryMap_Case38_LinkedIn貼文.pdf`，依序為中文貼文、英文貼文、附圖與說明，文末附 HF Space StoryMap Case 38 連結與二維條碼。可用 LinkedIn 的「文件」功能上傳。由 `_build_case38_pdf.py` 產生（PDF 依 `.gitignore` 不入庫）。
- 沒有使用業者的觀測影像；若要附上，請先確認授權。

連結：
- StoryMap Case 38 中文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case38
- StoryMap Case 38 英文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case38&lang=en

內容依據：全部取自 StoryMap Case 38 頁面（2026-12-07 分析），沒有新增事實。
- 星座規劃、30 分鐘與 90 分鐘指標：星圖測控官方產品頁。
- 發射與 4 顆衛星：21 世紀經濟報道 2026-11-07。
- 星眼 01 星＝NORAD 101294：只有俄羅斯《航天新聞》給出，且自註暫定。
- 拍到 ERMINAZ-2U：東方財富財富號 12-02、鳳凰網 12-04（業者說法）。
- 最近距離、高度變化與 TLE 更新間隔：本專案用 Space-Track 公開 TLE 獨立計算。

---

## 中文貼文內容

中國第一個以「太空態勢感知」為主業的商業星座，首發星 11 月 7 日入軌。星圖測控的「星眼」計畫在 2030 年前後部署 156 顆衛星，從太空編目低軌目標、識別衛星機動，並以訂閱方式出售碰撞預警。

只用 Space-Track 的公開 TLE，能看到多少？

1️⃣ 它要做的事，就是我們在做的事
編目、短弧快速定軌、「異動」（機動）識別——和本專案用公開 TLE 偵測機動是同一件事，差別在於它用自己的衛星觀測，不依賴美國的公開編目。官方目標是「每 30 分鐘更新、變軌後 90 分鐘內重新定軌」，但這是 156 顆全部組網後的規劃，不是首發星現在的能力。

2️⃣ 公開編目還叫不出它的名字
同一次發射有 4 顆衛星，Space-Track 一個月後仍只列為 OBJECT A–D。俄羅斯《航天新聞》把星眼 01 星暫定對應到 NORAD 101294，原文註明「有待確認」。公開 TLE 和這個對應相符：101294 入軌後沒有可見機動，而報導說要到 590 km 的觀瀾試驗星，正是唯一在爬升的物體。

3️⃣ 「抓拍 5 公分口袋衛星」：距離約 40–50 km
業者說星眼 01 星拍到德國 AMSAT-DL 的 ERMINAZ-2U（5 × 5 × 5 cm），但沒寫時間和距離。我們用公開 TLE 推算：兩者 11/19 接近到約 38 km、12/1 約 52 km，其餘日子多在數千公里外，大約每 12 天才有一次機會。這是自然的軌道交會，不是機動靠近。5 cm 在 40 km 外只有約 0.27 角秒，畫面上應只是一個光點——是偵測，不是看見外形（推論）。

4️⃣ 公開 TLE 的時間解析度是「半天」
這 4 個物體的公開 TLE 中位數約 10–11 小時才更新一次；其中一顆爬升約 25 km 的期間，曾有約 90 小時沒有新 TLE。

看不到的：觀測時間、原始影像、偵測門檻與虛警率、價格與具名客戶，以及資料是否流向軍方。

對台灣而言，重點不是「太空交警」的比喻，而是中國正在建立一份不依賴美國公開資料、可快速發現衛星機動的低軌目錄。台灣衛星的軌道調整，未來可能在數小時內就被對方重新定軌。要掌握對方的動態，台灣同樣不能只靠半天更新一次的公開 TLE。

🔗 互動案例 Case 38（繁中／English／日本語）：
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case38

來源：星圖測控官網、21 世紀經濟報道、Novosti Kosmonavtiki、Jonathan's Space Report、鳳凰網、東方財富。距離與軌道分析是本專案用 Space-Track 公開 TLE 獨立計算的結果。

#太空態勢感知 #SpaceSituationalAwareness #太空交通管理 #商業太空 #太空安全 #國家安全 #台灣太空 #OSINT

---

## English post

China's first commercial constellation built around space situational awareness put its first satellite in orbit on 7 November. Geovis Insighter's EyeSat plans 156 satellites by around 2030 to catalogue low-orbit objects from space, identify satellite maneuvers, and sell collision warnings by subscription.

How much can public Space-Track TLEs alone show?

1️⃣ What it wants to do is what we do
Cataloguing, fast short-arc orbit determination, and identifying "anomalous movements" (maneuvers): the same job this project does with public TLEs, except EyeSat observes with its own satellites and does not rely on the US public catalog. The official goal, "updates every 30 minutes, a new orbit within 90 minutes of a maneuver", is for the full 156-satellite constellation, not what the first satellite can do now.

2️⃣ The public catalog cannot name it yet
The launch carried four satellites; a month later Space-Track still lists them only as OBJECT A–D. Russia's Novosti Kosmonavtiki provisionally matches EyeSat-01 to NORAD 101294, explicitly "subject to refinement". Public TLEs fit: 101294 has made no visible maneuver, while Guanlan, reported to be heading for 590 km, is the only object climbing.

3️⃣ "Snapping a 5 cm pocket satellite": about 40–50 km away
The operator says EyeSat-01 captured AMSAT-DL's ERMINAZ-2U (5 × 5 × 5 cm) but gives no time or range. Propagating public TLEs, the two came within about 38 km on 19 Nov and 52 km on 1 Dec, and were thousands of kilometres apart on most other days: roughly one chance every 12 days. That is a natural orbital pass, not a maneuver. At 40 km, 5 cm is about 0.27 arcseconds, a single point of light: detection, not seeing its shape (inference).

4️⃣ Public TLEs resolve time in half-days
TLEs for these four objects update about every 10–11 hours (median); while one climbed about 25 km, there was a 90-hour stretch with no new TLE.

What we cannot see: observation times, raw imagery, detection thresholds and false-alarm rates, prices and named customers, or whether the data reaches the military.

For Taiwan, the point is not the "space traffic cop" metaphor but that China is building a low-orbit catalog that does not depend on US public data and can spot maneuvers quickly. Orbit changes by Taiwan's satellites could one day be re-tracked within hours. To follow the other side, Taiwan likewise cannot rely on public TLEs that update twice a day.

🔗 Interactive Case 38 (Traditional Chinese / English / Japanese):
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case38&lang=en

Sources: Geovis Insighter, 21st Century Business Herald, Novosti Kosmonavtiki, Jonathan's Space Report, ifeng, East Money. Distances and orbit analysis computed independently by this project from public Space-Track TLEs.

#SpaceSituationalAwareness #SSA #SpaceTrafficManagement #CommercialSpace #SpaceSecurity #NationalSecurity #Taiwan #OSINT
