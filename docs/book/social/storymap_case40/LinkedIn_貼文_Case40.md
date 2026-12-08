# StoryMap Case 40 LinkedIn 貼文（中文／英文）

使用方式：LinkedIn 不支援 Markdown，請複製「貼文內容」區塊內的純文字。每則貼文都在 LinkedIn 3,000 字元上限內。

附件：
- 附圖（建議）：`附圖_Case40_圖表.png`。上圖是實驗三十二號 01–03 星的平均高度，並標出星鏈 53° 的兩個高度帶；下圖是 02 星與 03 星每天的中位距離（對數座標），橘色區間為 11/25–12/2 的近距編隊。圖由本專案依公開 TLE 繪製，沒有第三方著作權問題。
- PDF：`StoryMap_Case40_LinkedIn貼文.pdf`，依序為中文貼文、英文貼文、附圖與說明，文末附 HF Space StoryMap Case 40 連結與二維條碼。可用 LinkedIn 的「文件」功能上傳。由 `_build_case40_pdf.py` 產生（PDF 依 `.gitignore` 不入庫）。

連結：
- StoryMap Case 40 中文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case40
- StoryMap Case 40 英文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case40&lang=en

內容依據：全部取自 StoryMap Case 40 頁面（2026-12-08 分析），沒有新增事實。
- 「約 150 顆星鏈的走廊」「編隊數週」：SpaceNews 2026-12-02 導言（其餘需訂閱）。
- 衛星名稱、2/1 首次近距、11/26 起近距編隊、12/1 1.6 km、與 Starlink-35432 約 11 km：Defence24 2026-12-04。
- 12/2 兩次 1.37、1.40 km，與 Starlink-3978 559 m：Neoteo 2026-12-03 引用 Orbital Radar。
- 衛星身分、高度、兩星距離、機動時序、星鏈數量與交會距離：本專案用 Space-Track 公開 SATCAT 與 TLE 獨立計算。

---

## 中文貼文內容

SpaceNews 12 月 2 日報導：兩顆中國實驗衛星在約 150 顆星鏈共用的軌道走廊裡，近距離編隊飛行了數週。

只用 Space-Track 的公開 TLE，能還原多少？

1️⃣ 是誰：實驗三十二號 02、03 星
三顆實驗三十二號 2025 年 11 月由長征十一號海上發射。01 星一年來沒有任何機動，從 440 km 一路衰減到 386 km，符合「失效」的說法。編隊的是 02、03 星（NORAD 66378、66379），整年在同一個軌道面。

2️⃣ 這是一場近一年的演練
2 月起兩星維持約 100–300 km 的鬆散編隊，並在相同時段一起抬升軌道（5/13–14、6/30、8/22、10/16）。11 月，03 星先升高，02 星升得更高再降回，用高度差調整兩星的相對位置；接著 11/15–21 兩星在同一組 TLE 間隔內出現幅度相近的小點火，沒有推進的 01 星同期沒有這種變化，符合協同編隊控制（推論）。11/26–12/2 兩星距離約 1.4–5 km，最近約 1.4 km（12/1）。12/3 起不再修正，12/7 已分開到約 55–80 km。

3️⃣ 「150 顆星鏈」是怎麼數的
兩星在約 449 km、傾角 53°。落在 440–460 km 的 53° 星鏈有 148 顆，與報導相符；但上方約 15 km 就是約 3,400 顆的 53° 主殼層。它們飛在主殼層的下緣。

4️⃣ 報導的數字，哪些能重現
與 Starlink-35432 約 11 km：公開 TLE 算出 11.0 km，吻合。與 Starlink-3978 559 m：時間吻合，但公開 TLE 算出約 5–12 km；這顆星鏈當時正從 455 km 降到 448 km，無法確認。「兩星相距數十公尺」：公開 TLE 不支持。與星鏈的交會分散在三、四十顆不同的星鏈上，沒有反覆貼近同一顆，看不到「針對星鏈」的跡象。

對機動偵測的啟示：11 月每次點火只改變半長軸 0.2–0.9 km，單看一顆星容易被當成雜訊；兩顆星同時變化，本身就是訊號。另外，一天的最近距離會被「交錯而過」誤導，要同時看中位或最遠距離，才分得出交錯與編隊。

對台灣而言，未來接近台灣衛星的，可能是多顆星協同，而不是單一機動；在巨型星座密集的高度帶，近距交會天天發生，要分辨自然交會與刻意接近，需要交會的歷史統計，而不是單次距離。

🔗 互動案例 Case 40（繁中／English／日本語）：
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case40

來源：SpaceNews、Defence24、Neoteo（引用 Orbital Radar）。高度、距離、機動時序與星鏈交會是本專案用 Space-Track 公開 TLE 獨立計算的結果。

#太空態勢感知 #SpaceDomainAwareness #近距離操作 #RPO #Starlink #太空安全 #台灣太空 #OSINT

---

## English post

SpaceNews reported on 2 December that two Chinese experimental satellites flew in close formation for weeks in an orbital corridor shared with about 150 Starlink satellites.

How much can public Space-Track TLEs alone reconstruct?

1️⃣ Who: Shiyan-32 02 and 03
Three Shiyan-32 satellites were launched by a sea-based Long March 11 in November 2025. Shiyan-32 01 has made no maneuver in a year, decaying from 440 to 386 km, consistent with reports that it failed. The pair are 02 and 03 (NORAD 66378, 66379), sharing one orbital plane all year.

2️⃣ A year-long exercise
From February the two held a loose formation about 100–300 km apart and raised their orbits in the same windows (13–14 May, 30 Jun, 22 Aug, 16 Oct). In November, 03 went up first; 02 went higher and came back down, using the altitude difference to adjust their relative position. Then from 15 to 21 November both showed similar small burns within the same TLE intervals, while the unpropelled 01 did not: consistent with coordinated formation control (inference). From 26 November to 2 December they were about 1.4–5 km apart, closest about 1.4 km on 1 December. From 3 December the corrections stopped; by 7 December they were about 55–80 km apart.

3️⃣ Where "150 Starlinks" comes from
The pair fly at about 449 km and 53°. About 148 53° Starlinks sit between 440 and 460 km, matching the report; but the main 53° shell of about 3,400 satellites is only about 15 km above. They fly at its lower edge.

4️⃣ Which reported numbers reproduce
About 11 km from Starlink-35432: public TLEs give 11.0 km. 559 m from Starlink-3978: the timing matches, but public TLEs give about 5–12 km, and that Starlink was descending from 455 to 448 km, so it cannot be confirmed. "Tens of metres" between the pair: not supported. Starlink passes were spread over dozens of different satellites, with no repeated approach to any one: no sign of targeting Starlink.

For maneuver detection: each November burn changed the semi-major axis by only 0.2–0.9 km and could pass for noise on one satellite; two satellites changing together is the signal. And a daily minimum distance can be fooled by crossings; the median or maximum is what separates crossings from formation.

For Taiwan, a future approach to a Taiwanese satellite may involve several satellites acting together rather than one maneuver. In mega-constellation bands close passes happen daily; telling natural passes from deliberate ones needs encounter history, not single distances.

🔗 Interactive Case 40 (Traditional Chinese / English / Japanese):
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case40&lang=en

Sources: SpaceNews, Defence24, Neoteo (citing Orbital Radar). Altitudes, distances, maneuver timing and Starlink passes computed independently by this project from public Space-Track TLEs.

#SpaceDomainAwareness #SSA #RPO #Starlink #SpaceSecurity #NationalSecurity #Taiwan #OSINT
