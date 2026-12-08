"""StoryMap Case 41 LinkedIn 貼文 PDF 與附圖產生器。"""
import re, io, base64, html
from pathlib import Path
import matplotlib; matplotlib.use("Agg")
import matplotlib.pyplot as plt, matplotlib.dates as mdates
import pandas as pd, qrcode
from playwright.sync_api import sync_playwright
# 用法：python _build_case41_pdf.py （需 matplotlib、pandas、qrcode、playwright＋Edge）
# 資料直接取自 maneuver_app_2026December.py 內的 _CASE40_* 常數（本專案以 Space-Track 公開 TLE 計算）
OUT = Path(__file__).resolve().parent
_app = (OUT.parents[3] / "maneuver_app_2026December.py").read_text(encoding="utf-8")
_i = _app.index("_CASE41_CONV = ("); _j = _app.index(chr(10), _i)
ns = {}; exec(_app[_i:_j], ns)

plt.rcParams["font.family"] = ["Microsoft JhengHei", "sans-serif"]; plt.rcParams["axes.unicode_minus"] = False
fig, (a1, a2) = plt.subplots(2, 1, figsize=(11, 7.6), dpi=160, gridspec_kw=dict(height_ratios=[1, 1.25]))
grp = ["太陽同步軌道（長征六號丙四星）", "遙感四十九號（35°）", "遙感三十號（35°）", "遙感五十號（142°）"]
val = [1.9, 4.1, 4.5, 6.9]
a1.barh(grp, val, color=["#9aa7b2", "#6f9fc4", "#6f9fc4", "#c0504d"], height=0.6)
for y, v in enumerate(val): a1.text(v + 0.1, y, f"{v}", va="center", fontsize=11)
a1.set_xlim(0, 8); a1.set_xlabel("次／天（每顆衛星）")
a1.set_title("每顆衛星每天經過台灣上空的次數（仰角 20° 以上，2026-12-01 至 07）", loc="left", fontsize=13, fontweight="bold")
t = pd.to_datetime(ns["_CASE41_CONV"][0])
a2.axvspan(pd.Timestamp("2026-07-15"), pd.Timestamp("2026-07-23"), color="#c0504d", alpha=0.15, lw=0)
a2.plot(t, ns["_CASE41_CONV"][1], color="#1f5f8b", lw=2.2, label="只計 J2")
a2.plot(t, ns["_CASE41_CONV"][2], color="#e8a33d", lw=2.2, ls="--", label="再修正大氣衰減")
a2.annotate("7/15–7/23 收斂\n殘差 0.2–0.3°", xy=(pd.Timestamp("2026-07-19"), 0.3), xytext=(pd.Timestamp("2026-06-12"), 1.0), fontsize=10, arrowprops=dict(arrowstyle="->", color="#555"))
a2.set_ylim(0, 7.6); a2.set_ylabel("升交點經度差（度）"); a2.legend(loc="upper center", fontsize=9.5, frameon=False, ncol=2)
a2.set_title("遙感五十號 02 星首批 43 塊碎片：軌道面往回推，與 02 星軌道面的差異（均方根）", loc="left", fontsize=13, fontweight="bold")
a2.grid(alpha=.3); a2.xaxis.set_major_formatter(mdates.DateFormatter("%m-%d"))
for a in (a1, a2): a.spines[["top", "right"]].set_visible(False)
a1.grid(alpha=.3, axis="x")
fig.text(0.01, 0.005, "資料：Space-Track 公開 SATCAT 與 TLE（GP 歷史，至 2026-12-07），本專案計算。過頂次數為經過上空的機會，不等於成像；收斂以 J2 長期項推算，虛線再依各碎片實測衰減率修正。", fontsize=9, color="#555")
fig.tight_layout(rect=(0, 0.02, 1, 1)); png = OUT / "附圖_Case41_圖表.png"; fig.savefig(png); print("png", png)

md = (OUT / "LinkedIn_貼文_Case41.md").read_text(encoding="utf-8")
zh = md.split("## 中文貼文內容")[1].split("\n---")[0].strip()
en = md.split("## English post")[1].strip()
def para(txt):
    out = []
    for blk in txt.split("\n\n"):
        lines = [html.escape(l) for l in blk.split("\n")]
        lines = [re.sub(r"(https://\S+)", r'<a href="\1">\1</a>', l) for l in lines]
        out.append("<p>" + "<br>".join(lines) + "</p>")
    return "\n".join(out)
URL = "https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case41"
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
<h1>案例四十一：遙感五十號與遙感四十九號——逆行偵察星座補到第四顆，02 星碎裂可回推到 7 月中旬</h1>
<div class="sub">StoryMap Case 41 LinkedIn 貼文（中文／English）・2026-12-08 分析・軌道資料：Space-Track 公開 TLE</div>
<h2>中文貼文</h2>{para(zh)}
<div class="pb"></div><h2>English post</h2><div class="en">{para(en)}</div>
<div class="pb"></div><h2>附圖：過頂台灣次數與 02 星碎片的軌道面收斂／Figure: passes over Taiwan and debris-plane convergence</h2>
<img class="fig" src="data:image/png;base64,{img}">
<p class="note">說明：SpaceNews 11/30 原文只讀得到導言與圖說（其餘需訂閱）；9/4 碎裂報導因原站限流，讀的是 space4peace 的全文轉載。長征六號改即長征六號甲、遙感四十九號將排成類似遙感三十號的三星組、碎片壽命可能比「數十年」短，都是本專案的推論。國防部就 11/26 發射的說明，本專案只找到 7/23 西昌發射的類似公告，列為待查。碎裂原因官方沒有說明。<br>
Note: only the lead and photo caption of the 30 Nov SpaceNews story were readable (the rest is paywalled); the 4 Sep break-up story was read via space4peace's full republication because the original site was rate-limited. That the modified Long March 6 is the Long March 6A, that Yaogan-49 will form a Yaogan-30-like triplet, and that the debris may decay faster than "decades" are this project's inferences. For the MND statement on the 26 Nov launch, only a similar notice for a 23 Jul Xichang launch was found. No official cause of the break-up has been given.</p>
<p class="note">外部來源：SpaceNews 2026-11-30、2026-09-04（Andrew Jones）；IT之家／央視；The Defense Post；新華社；人民網；Jim Shell（Substack，2026-09-20）。軌道面間隔、過頂次數、碎片收斂時間、02 星升軌與遙感四十九號相位差為本專案以 Space-Track 公開 SATCAT 與 TLE 獨立計算。</p>
<div class="end"><img src="data:image/png;base64,{qr}"><div class="t"><b>互動案例 HF Space StoryMap #Case41</b><br>Interactive Case 41（繁中／English／日本語）<br><a href="{URL}">{URL}</a><br><span class="note">掃描二維條碼開啟互動頁面／Scan the QR code to open the interactive page</span></div></div>
</body></html>"""
(OUT / "_case41_pdf.html").write_text(H, encoding="utf-8")
pdf = OUT / "StoryMap_Case41_LinkedIn貼文.pdf"
with sync_playwright() as p:
    b = p.chromium.launch(channel="msedge"); pg = b.new_page(); pg.goto((OUT / "_case41_pdf.html").as_uri()); pg.wait_for_timeout(1500)
    pg.pdf(path=str(pdf), format="A4", print_background=True, prefer_css_page_size=True); b.close()
(OUT / "_case41_pdf.html").unlink(); print("pdf", pdf)
