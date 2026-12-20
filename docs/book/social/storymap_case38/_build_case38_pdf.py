"""StoryMap Case 38 LinkedIn 貼文 PDF 與附圖產生器。"""
import sys, re, io, base64, html
from pathlib import Path
import matplotlib; matplotlib.use("Agg")
import matplotlib.pyplot as plt, matplotlib.dates as mdates
import pandas as pd, qrcode
from playwright.sync_api import sync_playwright
# 用法：python _build_case38_pdf.py （需 matplotlib、pandas、qrcode、playwright＋Edge）
# 高度資料直接取自 maneuver_app_2026December.py 內的 _CASE38_SER 常數
OUT = Path(__file__).resolve().parent
_app = (OUT.parents[3] / "maneuver_app_2026December.py").read_text(encoding="utf-8")
_i = _app.index("_CASE38_SER = {"); _j = _app.index(chr(10) + "}" + chr(10), _i)
ns = {}; exec(_app[_i:_j + 2], ns)
SER = ns["_CASE38_SER"]
# 101294（暫定星眼 01 星）與兩顆目標每天（UTC）的最近距離，km；本專案以 Space-Track 公開 TLE＋SGP4（10 秒步長）推算，自 2026-11-07 起
_D0 = "2026-11-07"
_DMIN = {
    "ERMINAZ-2U（101098）": [1947, 3956, 6579, 8730, 10368, 11392, 11370, 10317, 8597, 6329, 3704, 846, 38, 2149, 5049, 7522, 9527, 10941, 11645, 10894, 9379, 7315, 4779, 1936, 52, 1235, 4135, 6772, 8979, 10623],
    "Reason-1（100903）": [3736, 5627, 7988, 9809, 11063, 11612, 10873, 9501, 7502, 5120, 2439, 42, 467, 3298, 5974, 8229, 10002, 11201, 11563, 10727, 9190, 7161, 4708, 1977, 46, 1060, 3848, 6412, 8598, 10293],
}
LBL = {"OBJECT A": "OBJECT A（觀瀾）", "OBJECT B": "OBJECT B（雲遙 28）", "OBJECT C": "OBJECT C（中北一號）", "OBJECT D": "OBJECT D（星眼 01）"}
COL = {"OBJECT A": "#e8a33d", "OBJECT B": "#7a8b99", "OBJECT C": "#9bb7c9", "OBJECT D": "#1f5f8b"}

plt.rcParams["font.family"] = ["Microsoft JhengHei", "sans-serif"]; plt.rcParams["axes.unicode_minus"] = False
fig, (a1, a2) = plt.subplots(2, 1, figsize=(11, 7.8), dpi=160)
for k, (tt, aa) in SER.items():
    a1.plot(pd.to_datetime(tt), aa, color=COL[k], lw=2.4 if k == "OBJECT D" else 1.6, marker="o", ms=3, label=LBL[k])
a1.set_title("2026-250A–D 每一組 TLE 的平均高度（括號內為暫定衛星名稱）", loc="left", fontsize=13, fontweight="bold")
a1.annotate("三段爬升約 25 km\n（約 14 m/s）", xy=(pd.Timestamp("2026-11-25"), 560), xytext=(pd.Timestamp("2026-11-12"), 556), fontsize=10, arrowprops=dict(arrowstyle="->", color="#555"))
a1.annotate("101294 沒有可見機動", xy=(pd.Timestamp("2026-12-01"), 537.2), xytext=(pd.Timestamp("2026-11-24"), 545), fontsize=10, arrowprops=dict(arrowstyle="->", color="#555"))
a1.legend(loc="upper left", fontsize=9, frameon=False, ncol=2)
d = pd.date_range(_D0, periods=len(next(iter(_DMIN.values()))), freq="D")
for (k, v), c, m in zip(_DMIN.items(), ["#1f5f8b", "#c0504d"], ["o", "s"]):
    a2.plot(d, v, color=c, lw=1.6, marker=m, ms=4, label=k)
a2.set_yscale("log"); a2.set_ylim(20, 30000)
for x, lab in [("2026-11-18", "11/18–19\n約 38–42 km"), ("2026-12-01", "12/01\n約 46–52 km")]:
    a2.axvline(pd.Timestamp(x), color="gray", ls=":", lw=1.2); a2.text(pd.Timestamp(x) + pd.Timedelta(hours=10), 25, lab, fontsize=9.5, va="bottom")
a2.set_title("101294（暫定星眼 01 星）與 ERMINAZ-2U、Reason-1 每天的最近距離（對數座標）", loc="left", fontsize=13, fontweight="bold")
a2.set_ylabel("距離（km）"); a2.legend(loc="upper right", fontsize=9, frameon=False)
a1.set_ylabel("高度（km）")
for a in (a1, a2):
    a.grid(alpha=.3); a.spines[["top", "right"]].set_visible(False); a.xaxis.set_major_formatter(mdates.DateFormatter("%m/%d"))
fig.text(0.01, 0.005, "資料：Space-Track 公開 TLE（GP 歷史），本專案計算；衛星名稱依《航天新聞》的暫定對應。距離以 SGP4 傳播、10 秒步長，TLE 有公里級誤差。", fontsize=9, color="#555")
fig.tight_layout(rect=(0, 0.02, 1, 1)); png = OUT / "附圖_Case38_圖表.png"; fig.savefig(png); print("png", png)

md = (OUT / "LinkedIn_貼文_Case38.md").read_text(encoding="utf-8")
zh = md.split("## 中文貼文內容")[1].split("\n---")[0].strip()
en = md.split("## English post")[1].strip()
def para(txt):
    out = []
    for blk in txt.split("\n\n"):
        lines = [html.escape(l) for l in blk.split("\n")]
        lines = [re.sub(r"(https://\S+)", r'<a href="\1">\1</a>', l) for l in lines]
        out.append("<p>" + "<br>".join(lines) + "</p>")
    return "\n".join(out)
URL = "https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case38"
q = qrcode.QRCode(box_size=10, border=2, error_correction=qrcode.constants.ERROR_CORRECT_M); q.add_data(URL); q.make(fit=True)
buf = io.BytesIO(); q.make_image(fill_color="black", back_color="white").save(buf, format="PNG"); qr = base64.b64encode(buf.getvalue()).decode()
img = base64.b64encode(png.read_bytes()).decode()
H = f"""<!DOCTYPE html><html lang="zh-Hant"><meta charset="utf-8"><style>
@page {{ size:A4; margin:18mm 17mm 18mm 17mm; }}
body {{ font-family:"Microsoft JhengHei","Noto Sans TC",sans-serif; font-size:10.6pt; line-height:1.65; color:#1b2733; }}
h1 {{ font-size:17pt; margin:0 0 2mm; color:#12324a; }} .sub {{ color:#4a5a68; font-size:10pt; margin-bottom:6mm; }}
h2 {{ font-size:13pt; color:#12324a; border-bottom:1.5px solid #c9d6e0; padding-bottom:1.5mm; margin-top:7mm; }}
p {{ margin:0 0 2.6mm; }} a {{ color:#1f5f8b; word-break:break-all; }}
.en p {{ font-family:"Segoe UI",Arial,sans-serif; font-size:9.7pt; line-height:1.52; margin-bottom:2.2mm; }}
.pb {{ page-break-before:always; }} img.fig {{ width:92%; display:block; margin:0 auto; }}
.end {{ page-break-inside:avoid; margin-top:8mm; border:1.5px solid #c9d6e0; border-radius:6px; padding:6mm; display:flex; gap:8mm; align-items:center; }}
.end img {{ width:42mm; height:42mm; }} .end .t {{ font-size:11pt; }}
.note {{ color:#4a5a68; font-size:9pt; }}
</style><body>
<h1>案例三十八：星眼太空感知星座——中國商業太空態勢感知的首發星，公開 TLE 看得到什麼</h1>
<div class="sub">StoryMap Case 38 LinkedIn 貼文（中文／English）・2026-12-07 分析・軌道資料：Space-Track 公開 TLE</div>
<h2>中文貼文</h2>{para(zh)}
<div class="pb"></div><h2>English post</h2><div class="en">{para(en)}</div>
<div class="pb"></div><h2>附圖：2026-250 四個物體與近距交會／Figure: the four 2026-250 objects and close passes</h2>
<img class="fig" src="data:image/png;base64,{img}">
<p class="note">說明：星眼 01 星＝NORAD 101294 只有俄羅斯《航天新聞》給出，原文註明暫定，Space-Track 尚未命名。拍到 ERMINAZ-2U 是業者說法（東方財富財富號 2026-12-02、鳳凰網 2026-12-04），沒有公布觀測時間與距離；把觀測放在 12/1 前後、以及「只是點狀偵測」都是本專案的推論。30 分鐘與 90 分鐘是 156 顆組網後的規劃目標。<br>
Note: EyeSat-01 = NORAD 101294 comes only from Russia's Novosti Kosmonavtiki, which calls the match provisional; Space-Track has not named the objects. The ERMINAZ-2U capture is the operator's claim, with no time or range published; placing it around 1 Dec, and calling it a point detection, are this project's inferences. The 30- and 90-minute figures are planned targets for the full 156 satellites.</p>
<p class="note">外部來源：星圖測控官方產品頁；21 世紀經濟報道 2026-11-07；Novosti Kosmonavtiki 2026-11-10；Jonathan&#39;s Space Report；China in Space；東方財富財富號 2026-12-02；鳳凰網 2026-12-04。高度、Δv、最近距離與 TLE 更新間隔為本專案以 Space-Track 公開 TLE 獨立計算。</p>
<div class="end"><img src="data:image/png;base64,{qr}"><div class="t"><b>互動案例 HF Space StoryMap #Case38</b><br>Interactive Case 38（繁中／English／日本語）<br><a href="{URL}">{URL}</a><br><span class="note">掃描二維條碼開啟互動頁面／Scan the QR code to open the interactive page</span></div></div>
</body></html>"""
(OUT / "_case38_pdf.html").write_text(H, encoding="utf-8")
pdf = OUT / "StoryMap_Case38_LinkedIn貼文.pdf"
with sync_playwright() as p:
    b = p.chromium.launch(channel="msedge"); pg = b.new_page(); pg.goto((OUT / "_case38_pdf.html").as_uri()); pg.wait_for_timeout(1500)
    pg.pdf(path=str(pdf), format="A4", print_background=True, prefer_css_page_size=True); b.close()
(OUT / "_case38_pdf.html").unlink(); print("pdf", pdf)
