"""StoryMap Case 39 LinkedIn 貼文 PDF 與附圖產生器。"""
import re, io, base64, html
from pathlib import Path
import matplotlib; matplotlib.use("Agg")
import matplotlib.pyplot as plt, matplotlib.dates as mdates
import pandas as pd, qrcode
from playwright.sync_api import sync_playwright
# 用法：python _build_case39_pdf.py （需 matplotlib、pandas、qrcode、playwright＋Edge）
# 資料直接取自 maneuver_app_2026December.py 內的 _CASE39_* 常數（本專案以 Space-Track 公開 TLE 計算）
OUT = Path(__file__).resolve().parent
_app = (OUT.parents[3] / "maneuver_app_2026December.py").read_text(encoding="utf-8")
_i = _app.index("_CASE39_SJ20_T0 = "); _j = _app.index("_CASE39_PARKS = [", _i)
_k = _app.index("_CASE39_SJ17_T = "); _l = _app.index(chr(10), _app.index("_CASE39_SJ17_MAX = ", _k))
ns = {}; exec(_app[_i:_j] + chr(10) + _app[_k:_l], ns)

plt.rcParams["font.family"] = ["Microsoft JhengHei", "sans-serif"]; plt.rcParams["axes.unicode_minus"] = False
fig = plt.figure(figsize=(11, 8.2), dpi=160)
gs = fig.add_gridspec(2, 2, height_ratios=[1.15, 1], hspace=0.42, wspace=0.22)
a1 = fig.add_subplot(gs[0, :]); a2 = fig.add_subplot(gs[1, 0]); a3 = fig.add_subplot(gs[1, 1])
TT = {"TIANTONG-1 01": ("天通一號 01 星", "#c9a227"), "TIANTONG-1 02": ("天通一號 02 星", "#9bb7c9"), "TIANTONG-1 03": ("天通一號 03 星", "#b07aa1")}
for k, (tt, ii, ll) in ns["_CASE39_MONTHLY"].items():
    if k == "SJ-20": continue
    d = pd.to_datetime(tt); m = d >= "2020-01-01"
    a1.plot(d[m], pd.Series(ll)[m], color=TT[k][1], lw=1.3, ls="--", label=TT[k][0])
a1.plot(pd.to_datetime(ns["_CASE39_SJ20_T"]), ns["_CASE39_SJ20_LON"], color="#1f5f8b", lw=2.4, label="實踐二十號（NORAD 44910）")
a1.set_title("實踐二十號：2020 年以來換了 13 個定點（GEO 星下點經度）", loc="left", fontsize=13, fontweight="bold")
a1.set_ylabel("東經（度）"); a1.legend(loc="lower left", fontsize=9, frameon=False, ncol=1)
a1.annotate("目前約 27.3°E", xy=(pd.Timestamp("2026-12-01"), 27.3), xytext=(pd.Timestamp("2025-06-01"), 18), fontsize=10, arrowprops=dict(arrowstyle="->", color="#555"))
a1.set_ylim(10, 140); a1.xaxis.set_major_formatter(mdates.DateFormatter("%Y"))
a2.plot(pd.to_datetime(ns["_CASE39_INC21_T"]), ns["_CASE39_INC21"], color="#1f5f8b", lw=1.8, marker="o", ms=2.5)
for x in ("2021-06-13", "2021-07-17"):
    a2.axvline(pd.Timestamp(x), color="gray", ls=":", lw=1.2)
a2.text(pd.Timestamp("2021-06-15"), 0.42, "每天約 −0.011°\n約 5 週、約 20 m/s", fontsize=9.5)
a2.set_title("2021 年 6–7 月每日傾角", loc="left", fontsize=12, fontweight="bold"); a2.set_ylabel("傾角（度）")
a2.xaxis.set_major_formatter(mdates.DateFormatter("%m/%d"))
d17 = pd.to_datetime(ns["_CASE39_SJ17_T"])
a3.plot(d17, ns["_CASE39_SJ17_MIN"], color="#c0504d", lw=1.6, marker="o", ms=2.5, label="每日最近距離")
a3.axhline(100, color="gray", ls=":", lw=1.2); a3.set_yscale("log")
a3.annotate("約 9 km（3/13）", xy=(pd.Timestamp("2020-03-13"), 9.5), xytext=(pd.Timestamp("2020-02-10"), 4), fontsize=9.5, arrowprops=dict(arrowstyle="->", color="#555"))
a3.text(pd.Timestamp("2020-02-25"), 115, "100 km", fontsize=9, color="#555")
a3.set_ylim(2, 3000)
a3.set_title("與實踐十七號的距離（2020 年初）", loc="left", fontsize=12, fontweight="bold"); a3.set_ylabel("距離（km，對數）")
a3.xaxis.set_major_formatter(mdates.DateFormatter("%m/%d"))
for a in (a1, a2, a3):
    a.grid(alpha=.3); a.spines[["top", "right"]].set_visible(False)
fig.text(0.01, 0.005, "資料：Space-Track 公開 TLE（GP 歷史，至 2026-12-07），本專案以 SGP4 計算。經度每 3 天一點（天通一號為每月中位數）；GEO 的 TLE 有數公里到數十公里誤差。", fontsize=9, color="#555")
fig.subplots_adjust(left=0.07, right=0.98, top=0.95, bottom=0.08); png = OUT / "附圖_Case39_圖表.png"; fig.savefig(png); print("png", png)

md = (OUT / "LinkedIn_貼文_Case39.md").read_text(encoding="utf-8")
zh = md.split("## 中文貼文內容")[1].split("\n---")[0].strip()
en = md.split("## English post")[1].strip()
def para(txt):
    out = []
    for blk in txt.split("\n\n"):
        lines = [html.escape(l) for l in blk.split("\n")]
        lines = [re.sub(r"(https://\S+)", r'<a href="\1">\1</a>', l) for l in lines]
        out.append("<p>" + "<br>".join(lines) + "</p>")
    return "\n".join(out)
URL = "https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case39"
q = qrcode.QRCode(box_size=10, border=2, error_correction=qrcode.constants.ERROR_CORRECT_M); q.add_data(URL); q.make(fit=True)
buf = io.BytesIO(); q.make_image(fill_color="black", back_color="white").save(buf, format="PNG"); qr = base64.b64encode(buf.getvalue()).decode()
img = base64.b64encode(png.read_bytes()).decode()
H = f"""<!DOCTYPE html><html lang="zh-Hant"><meta charset="utf-8"><style>
@page {{ size:A4; margin:18mm 17mm 18mm 17mm; }}
body {{ font-family:"Microsoft JhengHei","Noto Sans TC",sans-serif; font-size:10.2pt; line-height:1.58; color:#1b2733; }}
h1 {{ font-size:17pt; margin:0 0 2mm; color:#12324a; }} .sub {{ color:#4a5a68; font-size:10pt; margin-bottom:6mm; }}
h2 {{ font-size:13pt; color:#12324a; border-bottom:1.5px solid #c9d6e0; padding-bottom:1.5mm; margin-top:7mm; }}
p {{ margin:0 0 2.6mm; }} a {{ color:#1f5f8b; word-break:break-all; }}
.en p {{ font-family:"Segoe UI",Arial,sans-serif; font-size:9.7pt; line-height:1.52; margin-bottom:2.2mm; }}
.pb {{ page-break-before:always; }} img.fig {{ width:84%; display:block; margin:0 auto; }}
.end {{ page-break-inside:avoid; margin-top:5mm; border:1.5px solid #c9d6e0; border-radius:6px; padding:6mm; display:flex; gap:8mm; align-items:center; }}
.end img {{ width:42mm; height:42mm; }} .end .t {{ font-size:11pt; }}
.note {{ color:#4a5a68; font-size:9pt; }}
</style><body>
<h1>案例三十九：東方紅五號與 DFH-X——航展上的 GEO 新平台，以及公開 TLE 看得到的電推進</h1>
<div class="sub">StoryMap Case 39 LinkedIn 貼文（中文／English）・2026-12-08 分析・軌道資料：Space-Track 公開 TLE</div>
<h2>中文貼文</h2>{para(zh)}
<div class="pb"></div><h2>English post</h2><div class="en">{para(en)}</div>
<div class="pb"></div><h2>附圖：實踐二十號的定點、傾角與近鄰／Figure: Shijian-20 slots, inclination and neighbour</h2>
<img class="fig" src="data:image/png;base64,{img}">
<p class="note">說明：航展展品與 DFH-X 的算力、容量數字是業者發布，沒有測試條件與首星資訊。CAST 官網寫實踐二十號首個定點為 105.5°E，與公開 TLE 的約 115.1°E 不符，原因不明。2021 年的傾角下降歸因於電推進、實踐十七號是去觀測實踐二十號，都是本專案的推論；本專案只把實踐二十號和 6 顆中國 GEO 衛星比對，沒有和全部 GEO 編目物體比對。<br>
Note: the airshow exhibits and DFH-X compute and capacity figures are the operator's claims, with no test conditions or first satellite named. CAST gives Shijian-20's first slot as 105.5°E, while public TLEs show about 115.1°E; the reason is unknown. Attributing the 2021 inclination decline to electric propulsion, and reading Shijian-17's presence as observation, are this project's inferences. Shijian-20 was compared with six Chinese GEO satellites only, not the full GEO catalog.</p>
<p class="note">外部來源：中國空間技術研究院通信與導航衛星總體部微信公眾號；China Spaceflight（@CNSpaceflight）X 貼文；中國空間技術研究院官網 2020-01-05；央視新聞／科學網 2020-04-22；澎湃新聞 2020-05-15；新華網／鳳凰網 2020-01-06。定點經度、傾角、Δv 與衛星間距離為本專案以 Space-Track 公開 TLE 獨立計算。</p>
<div class="end"><img src="data:image/png;base64,{qr}"><div class="t"><b>互動案例 HF Space StoryMap #Case39</b><br>Interactive Case 39（繁中／English／日本語）<br><a href="{URL}">{URL}</a><br><span class="note">掃描二維條碼開啟互動頁面／Scan the QR code to open the interactive page</span></div></div>
</body></html>"""
(OUT / "_case39_pdf.html").write_text(H, encoding="utf-8")
pdf = OUT / "StoryMap_Case39_LinkedIn貼文.pdf"
with sync_playwright() as p:
    b = p.chromium.launch(channel="msedge"); pg = b.new_page(); pg.goto((OUT / "_case39_pdf.html").as_uri()); pg.wait_for_timeout(1500)
    pg.pdf(path=str(pdf), format="A4", print_background=True, prefer_css_page_size=True); b.close()
(OUT / "_case39_pdf.html").unlink(); print("pdf", pdf)
