# StoryMap Case 35 LinkedIn 貼文（中文／英文）

使用方式：LinkedIn 不支援 Markdown，請複製「貼文內容」區塊內的純文字。每則貼文都在 LinkedIn 3,000 字元上限內。

附圖（建議）：`附圖_Case35_圖表.png`。內容是 StoryMap Case 35 的三張圖：兩顆的平均高度、5 月以來的每日最近距離、10 月中以後的距離。圖由本專案依公開 TLE 繪製，沒有第三方著作權問題。

連結：
- StoryMap Case 35 中文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case35
- StoryMap Case 35 英文：https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case35&lang=en

內容依據：全部取自 StoryMap Case 35 頁面（2026-12-04 分析），沒有新增事實。外部說法（距離估計、美方發言、ICEYE 回應）出自 Military.com、Gizmodo、AeroTime、The War Zone 與 arXiv 2611.29531。機動時刻、Δv 與後續推算是本專案用 Space-Track 公開 TLE 獨立計算的結果。

---

## 中文貼文內容

2026 年 10 月 16–18 日，俄羅斯國防部的 COSMOS 2612 和美國註冊的商用雷達衛星 ICEYE-X36，在公開 TLE 的精度內「共位」了約兩天。ICEYE-X36 全程沒有閃避。美方在聯合國說，這種行為「看起來符合在軌武器操作」；俄方則否認。

這次接近不是臨時起意。我們用 Space-Track 的公開 TLE 回推，整個過程花了約五個月：

1️⃣ 5 月：改到同一軌道面
5/16 分兩次把傾角從 96.96° 改到 97.85°，和 ICEYE-X36 的軌道面夾角從約 0.9° 縮到 0.02°，粗估要用掉約 118 m/s。

2️⃣ 9 月底：調整相位
9/30 先抬高約 47 km，在較高、也較慢的軌道上漂了 12 天；10/12 再降回來，軌道面夾角變成 0.00°。

3️⃣ 10/15–10/20：追近、煞車、共位、離開、停住
每一步都是約 2.3–2.5 km 的升降。我們算出的最接近時刻是 10/18 06:33 UTC，和 arXiv 預印本的結果一致。

4️⃣ 之後：在幾百公里外伴飛
它停在後方約 480–690 km。11/11、11/27 兩次小機動，都讓兩顆的距離從拉大轉為縮小。

從發射到現在，累計 Δv 粗估約 185 m/s。

第二次 RPO 要來了嗎？
用 12 月初的軌道推算：如果不再機動，它大約在 12 月下旬靠到約 230–250 km，之後又會拉開。這比較像在維持伴飛。真的要再接近，TLE 上應該會先看到一次約 2 km 等級的下降，接著一次煞車。以上是推論，它隨時都可以再機動。

公開 TLE 看不到的東西：一公里以內的真實距離、有沒有接觸、衛星上裝了什麼，以及意圖。

對台灣而言，福衛系列和未來的低軌通訊衛星，也可能成為被貼近的對象。另一顆衛星改到我方的軌道面、在不同高度調整相位、出現成對的追近和煞車，這些訊號往往在真正接近前幾週就看得到，前提是有人一直在看。

🔗 互動案例 Case 35（繁中／English／日本語）：
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case35

來源：Military.com、Gizmodo、AeroTime、The War Zone、arXiv 2611.29531。軌道分析是本專案用 Space-Track 公開 TLE 獨立計算的結果。

#太空態勢感知 #SpaceSituationalAwareness #RPO #低軌衛星 #太空安全 #國家安全 #台灣太空 #OSINT

---

## English post

On 16–18 October 2026, Russia's Ministry of Defense satellite COSMOS 2612 and the US-registered commercial radar satellite ICEYE-X36 were co-located, within the accuracy of public TLEs, for about two days. ICEYE-X36 never maneuvered. The US told the UN the behavior "appear[s] consistent with an on-orbit weapons operation"; Russia denies it.

This was not improvised. Working back through public Space-Track TLEs, we found the setup took about five months:

1️⃣ May: moving into the same plane
On 16 May, two burns raised the inclination from 96.96° to 97.85°, cutting the plane angle to ICEYE-X36 from about 0.9° to 0.02°. Rough cost: about 118 m/s.

2️⃣ Late September: phasing
On 30 September it climbed about 47 km and drifted for 12 days in a higher, slower orbit; on 12 October it dropped back, with a 0.00° plane angle.

3️⃣ 15–20 October: close in, brake, co-locate, leave, stop
Each step was a climb or drop of about 2.3–2.5 km. Our closest-approach time, 18 October 06:33 UTC, matches an arXiv preprint.

4️⃣ Since then: shadowing from a few hundred kilometers
It has trailed about 480–690 km behind. Small maneuvers on 11 and 27 November each turned a widening gap into a closing one.

Cumulative Δv since launch: roughly 185 m/s.

Is a second RPO coming?
Extrapolating early-December orbits: without another maneuver, it would close to about 230–250 km around late December and then drift apart again. That looks more like sustained shadowing. Another close approach should first show up in the TLEs as a drop of about 2 km followed by a braking burn. This is an inference; it can maneuver again at any time.

What public TLEs cannot show: the true distance inside a kilometer, whether there was contact, what is on board, and intent.

For Taiwan, the FORMOSAT series and future LEO communications satellites could become targets of the same kind of shadowing. Another satellite moving into our orbital plane, phasing at a different altitude, paired close-in and braking burns: these signals often appear weeks before the actual approach, as long as someone keeps watching.

🔗 Interactive Case 35 (Traditional Chinese / English / Japanese):
https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case35&lang=en

Sources: Military.com, Gizmodo, AeroTime, The War Zone, arXiv 2611.29531. Orbit analysis computed independently by this project from public Space-Track TLEs.

#SpaceSituationalAwareness #SSA #RPO #LEO #SpaceSecurity #NationalSecurity #Taiwan #OSINT
