# StoryMap Case 37 LinkedIn 貼文（中文／英文）

使用方式：LinkedIn 不支援 Markdown，請複製「貼文內容」區塊內的純文字。每則貼文都在 LinkedIn 3,000 字元上限內。

附件：
- 附圖（建議）：`附圖_Case37_圖表.png`。上圖是 Shiyan-33 每日平均高度（3/28–12/3），下圖是 10/1–11/15 每組 TLE 的平均高度，三次小幅抬升以虛線標出。圖由本專案依公開 TLE 繪製，沒有第三方著作權問題。
- PDF：`StoryMap_Case37_LinkedIn貼文.pdf`，共 5 頁。依序為中文貼文、英文貼文、附圖、Vantor 在軌影像（3 張，註明 © Vantor 與出處），文末附 HF Space StoryMap Case 37 連結與二維條碼。可用 LinkedIn 的「文件」功能上傳。由 `_build_case37_pdf.py` 產生。
- Vantor 影像注意：著作權屬 Vantor，取自其官方 X 貼文（https://x.com/vantortech/status/2128916497636724769）。PDF 已註明出處，並說明是評論與報導引用；但這不等於取得授權。公開上傳前請先確認可否使用，若不確定，可改為轉貼 Vantor 原始貼文。影像檔放在 `_vantor/`，以 `.git/info/exclude` 排除，不進公開 repo；資料夾不存在時，PDF 會自動略過影像頁。

連結：
- StoryMap Case 37 中文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case37
- StoryMap Case 37 英文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case37&lang=en

內容依據：全部取自 StoryMap Case 37 頁面（2026-12-05 分析），沒有新增事實。
- 試驗內容與衛星身分：路透社 2026-12-04 報導，引述 3 名匿名人士。
- 衛星外觀：Vantor 的在軌影像。
- 近地點與重複地面軌跡：Adam Cohen 的個人分析，本專案已驗算。
- 機動時間、Δv 與過境時間：本專案用 Space-Track 公開 TLE 獨立計算。

---

## 中文貼文內容

路透社 12 月 4 日引述 3 名匿名人士：中國 10 月從衛星 Shiyan-33（試驗三十三號）發射投射物，試圖在飛行途中攔截一枚自地面發射的飛彈。是否命中不明；中方未回應，五角大廈不評論。

只用 Space-Track 的公開 TLE，能看到多少？

1️⃣ 衛星本身看得清楚
NORAD 68405，2026 年 3 月 27 日自酒泉發射，在平均高度約 488 km 的太陽同步軌道。Vantor 從約 50 km 外拍到它的可轉向推進器、星追蹤器，以及固定天線背面的隔熱層。

2️⃣ 8–9 月：先降、再升
8/20–28 下降約 8 km，9/6–8 回升約 4.5 km。結果是近地點從約 481 km 降到約 471 km，並形成「4 天 61 圈」的重複地面軌跡，和 Adam Cohen 的分析一致。

3️⃣ 10 月：三次小幅抬升
10/16、10/25、10/31 各抬升 0.1–0.5 km，Δv 都不到 0.3 m/s。幅度明顯超出 TLE 雜訊，和 LeoLabs 觀測到的「一系列小幅高度變化」相符；但大小和 9/29、12/3 的例行調整相同。

4️⃣ 10/31：兩次在中國上空過近地點
03:43 UTC 在太原附近，05:17 在中國西部。不過近地點每天漂移約 3.5°，那一週每天都會在中國上空過近地點 2–3 次，不機動也會發生。

公開 TLE 看不到的：投射物、目標飛彈、攔截結果，以及意圖。

我們也要誠實修正：路透社點名之前，我們的 10 月篩選把另一顆 PRC TEST SPACECRAFT 4 列為最值得追蹤的候選，沒有標出 Shiyan-33。原因很清楚：那次篩選只找兩個物體互相接近，而它的機動遠小於我們能可靠偵測的約 2 km 等級。

對台灣而言，天基攔截、反衛星這類能力，在軌道上留下的痕跡可能比例行的高度維持還小。要補這個盲點，必須把公開 TLE 和雷達、商業光學影像、飛彈試射的航行警告與盟友情資交叉比對；對長期不動、近期開始調整的試驗衛星，也要個別監看。

🔗 互動案例 Case 37（繁中／English／日本語）：
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case37

來源：Reuters、The War Zone、Vantor、Adam Cohen（個人分析）。軌道分析是本專案用 Space-Track 公開 TLE 獨立計算的結果。

#太空態勢感知 #SpaceSituationalAwareness #天基攔截 #反衛星 #太空安全 #國家安全 #台灣太空 #OSINT

---

## English post

On 4 December, Reuters reported, citing three anonymous sources, that in October China fired a projectile from the satellite Shiyan-33 to try to intercept a ground-launched missile in mid-flight. Whether it hit is unknown; China did not respond, and the Pentagon declined to comment.

How much can public Space-Track TLEs alone show?

1️⃣ The satellite itself is plainly visible
NORAD 68405, launched from Jiuquan on 27 March 2026, in a sun-synchronous orbit at a mean altitude of about 488 km. From about 50 km away, Vantor imaged its steerable thrusters, star trackers and insulation on the back of a fixed antenna.

2️⃣ August–September: down, then up
It dropped about 8 km on 20–28 August and climbed back about 4.5 km on 6–8 September. Net result: perigee fell from about 481 km to about 471 km, and the orbit settled into a repeating ground track of 61 orbits every 4 days, matching Adam Cohen's analysis.

3️⃣ October: three small climbs
On 16, 25 and 31 October it climbed 0.1–0.5 km each time, each under 0.3 m/s of Δv. That is well beyond TLE noise and consistent with the "series of minor altitude changes" LeoLabs observed, but the same size as the routine trims on 29 September and 3 December.

4️⃣ 31 October: two perigee passes over China
At 03:43 UTC near Taiyuan, and at 05:17 over western China. But perigee drifts about 3.5° a day, so that week it passed perigee over China two or three times a day, with or without maneuvers.

What public TLEs cannot show: the projectile, the target missile, the outcome, and intent.

We also owe a correction. Before Reuters named the satellite, our October screening ranked a different spacecraft, PRC TEST SPACECRAFT 4, as the candidate most worth tracking and did not flag Shiyan-33. The reason is clear: that screening looked only for two objects approaching each other, and Shiyan-33's maneuvers were far below the roughly 2 km class we can detect reliably.

For Taiwan, capabilities such as space-based interception and anti-satellite weapons may leave orbital traces smaller than routine station-keeping. Closing that blind spot means cross-checking public TLEs with radar, commercial optical imagery, missile-test navigation warnings and allied intelligence, and watching individually any test satellite that sat still for months and then began adjusting.

🔗 Interactive Case 37 (Traditional Chinese / English / Japanese):
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case37&lang=en

Sources: Reuters, The War Zone, Vantor, Adam Cohen (personal analysis). Orbit analysis computed independently by this project from public Space-Track TLEs.

#SpaceSituationalAwareness #SSA #SpaceBasedInterceptor #ASAT #SpaceSecurity #NationalSecurity #Taiwan #OSINT
