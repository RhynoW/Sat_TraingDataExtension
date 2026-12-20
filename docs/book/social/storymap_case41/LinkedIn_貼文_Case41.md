# StoryMap Case 41 LinkedIn 貼文（中文／英文）

使用方式：LinkedIn 不支援 Markdown，請複製「貼文內容」區塊內的純文字。每則貼文都在 LinkedIn 3,000 字元上限內。

附件：
- 附圖（建議）：`附圖_Case41_圖表.png`。上圖是每顆衛星每天經過台灣上空的次數（仰角 20° 以上，2026-12-01 至 07）；下圖是遙感五十號 02 星首批 43 塊碎片的軌道面往回推、與 02 星軌道面的差異，紅色區間 7/15–7/23 為收斂期。圖由本專案依公開 TLE 繪製，沒有第三方著作權問題。
- PDF：`StoryMap_Case41_LinkedIn貼文.pdf`，依序為中文貼文、英文貼文、附圖與說明，文末附 HF Space StoryMap Case 41 連結與二維條碼。可用 LinkedIn 的「文件」功能上傳。由 `_build_case41_pdf.py` 產生（PDF 依 `.gitignore` 不入庫）。

連結：
- StoryMap Case 41 中文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case41
- StoryMap Case 41 英文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case41&lang=en

內容依據：全部取自 StoryMap Case 41 頁面（2026-12-08 分析），沒有新增事實。
- 第四顆逆行偵察星、長征六號丙新工位：SpaceNews 2026-11-30 導言與圖說（其餘需訂閱）。
- 三次發射的時間、火箭與衛星：IT之家轉載央視、The Defense Post、新華社、人民網。
- 遙感五十號 02 星碎裂、43 塊、McDowell 的評論：SpaceNews 2026-09-04（經 space4peace 全文轉載）；約 7/20、9/10 機動：Jim Shell（Substack，2026-09-20）。
- 軌道面間隔、過頂次數、碎片收斂時間、02 星升軌、遙感四十九號相位差：本專案用 Space-Track 公開 SATCAT 與 TLE 獨立計算。

---

## 中文貼文內容

SpaceNews 11 月 30 日報導：中國的高傾角逆行偵察星座加入第四顆，同一篇也寫到長征六號丙從太原新工位一箭四星。

用 Space-Track 的公開編目和 TLE 檢查，能看出什麼？

1️⃣ 這是三次發射，不是兩次
11/26 西昌，長征二號丁，遙感四十九號 01 組，三顆星，傾角 35°。
11/27 太原，長征六號改，遙感五十號 04 星，傾角 142°。這才是第四顆逆行星。
11/29 太原新工位，長征六號丙，四顆星在 97.5° 太陽同步軌道，並不逆行。

2️⃣ 142° 是為中低緯度設計的軌道
遙感五十號 01–03 星都在約 952 km 圓軌道，四個軌道面錯開約 70–110°，每天向東轉約 4.8°。142° 傾角讓衛星只在南北緯 38° 之間飛，台灣正在帶內。以仰角 20° 以上計，每顆遙感五十號每天約 7 次經過台灣上空，遙感三十號、四十九號約 4 次，太陽同步軌道衛星約 2 次。這是「經過上空的機會」，不等於成像。

3️⃣ 02 星在 7 月中旬碎裂
美國太空軍 9 月初公開編目 43 塊碎片，到 11 月 17 日共 77 塊，編目名稱都是 YAOGAN-50 02 DEB。碎片高度不同，軌道面每天轉動的速率也不同；往回推，首批 43 塊的軌道面在 7 月 15–23 日收斂到 02 星的軌道面，殘差只剩 0.2–0.3°，與 Jim Shell 估計的約 7 月 20 日一致。26 塊碎片的近地點高於火箭上面級的最高點 836 km，排除上面級。

碎片是低速分離，02 星的軌道沒有變化，9/10、10/24 仍有例行小幅升軌，看來仍在運作。McDowell 認為可能是隔熱材剝落或小型電池事件，Shell 推測小碎片撞擊。官方沒有說明。從碎裂到公開編目，隔了約六週。

4️⃣ 遙感四十九號 01 組正在散開
三顆星同一軌道面，12/1 起調整高度，沿軌道每天拉開約 5–7°，12/7 已拉開到約 36° 和 46°，型態和遙感三十號的三星組相似（推論）。

對太空態勢感知的啟示：報導常把同一週的幾件事寫成一件，公開編目可以先把事實拆開；碎裂事件可以用軌道面的收斂反推時間；新星入軌後的頭幾週，爬升、散開、命名都在發生，是軌道變化最多的時候。

對台灣而言，中國遙感衛星經過頭頂是每天上百次的常態；過頂時間表可以用公開 TLE 預測，這本身就是反偵察可用的資訊。

🔗 互動案例 Case 41（繁中／English／日本語）：
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case41

來源：SpaceNews、IT之家／央視、The Defense Post、新華社、人民網、Jim Shell。軌道面、過頂次數、碎片收斂時間與相位差，是本專案用 Space-Track 公開 TLE 獨立計算的結果。

#太空態勢感知 #SpaceDomainAwareness #太空碎片 #遙感衛星 #太空安全 #台灣太空 #OSINT

---

## English post

SpaceNews reported on 30 November that a fourth satellite joined China's retrograde reconnaissance constellation, alongside a Long March 6C launch from a new Taiyuan pad.

What do the public Space-Track catalog and TLEs show?

1️⃣ Three launches, not two
26 Nov, Xichang, Long March 2D: Yaogan-49 group 01, three satellites at 35°.
27 Nov, Taiyuan, modified Long March 6: Yaogan-50 04 at 142°. This is the fourth retrograde satellite.
29 Nov, Taiyuan's new pad, Long March 6C: four satellites in a 97.5° sun-synchronous orbit, not retrograde.

2️⃣ 142° is an orbit for low and middle latitudes
Yaogan-50 01–03 circle at about 952 km; the four planes are 70–110° apart and drift east about 4.8° a day. A 142° inclination keeps the satellites between 38°N and 38°S, and Taiwan sits inside that band. Counting passes above 20° elevation, each Yaogan-50 crosses Taiwan's sky about seven times a day, Yaogan-30 and -49 about four, a sun-synchronous satellite about two. These are pass opportunities, not imaging.

3️⃣ Yaogan-50 02 fragmented in mid-July
The US Space Force publicly catalogued 43 pieces in early September and 77 by 17 November, all named YAOGAN-50 02 DEB. Pieces at different altitudes precess at different rates; tracing back, the first 43 planes converge on 02's plane on 15–23 July (residual 0.2–0.3°), matching Jim Shell's estimate of about 20 July. Twenty-six pieces have perigees above the upper stage's 836 km maximum, ruling the stage out.

The release was low-speed, 02's orbit did not change, and it made routine small raises on 10 Sep and 24 Oct, so it appears to be operating. McDowell suggested insulation shedding or a small battery event; Shell suggested a small debris impact. There is no official explanation. About six weeks passed between the break-up and public cataloguing.

4️⃣ Yaogan-49 group 01 is spreading out
The three share one plane; since 1 December they drift apart by about 5–7° a day, reaching 36° and 46° by 7 December, like the Yaogan-30 triplets (inference).

For space domain awareness: reporting often merges several events from one week, and the public catalog can separate them first; a break-up can be dated from the convergence of fragment planes; and the first weeks after launch, with climbing, spreading and naming, are when orbits change most.

For Taiwan, Chinese remote-sensing satellites overhead are a daily norm in the hundreds; the pass schedule is predictable from public TLEs, which is itself usable information for counter-reconnaissance.

🔗 Interactive Case 41 (Traditional Chinese / English / Japanese):
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case41&lang=en

Sources: SpaceNews, IT Home / CCTV, The Defense Post, Xinhua, People's Daily, Jim Shell. Plane spacing, pass counts, debris convergence and phase gaps computed independently by this project from public Space-Track TLEs.

#SpaceDomainAwareness #SSA #SpaceDebris #RemoteSensing #SpaceSecurity #Taiwan #OSINT
