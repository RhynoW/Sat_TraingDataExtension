"""StoryMap Case 40 LinkedIn 貼文 PDF 與附圖產生器。"""
import re, io, base64, html
from pathlib import Path
import matplotlib; matplotlib.use("Agg")
import matplotlib.pyplot as plt, matplotlib.dates as mdates
import pandas as pd, qrcode
from playwright.sync_api import sync_playwright
# 用法：python _build_case40_pdf.py （需 matplotlib、pandas、qrcode、playwright＋Edge）
# 資料直接取自 maneuver_app_2026December.py 內的 _CASE40_* 常數（本專案以 Space-Track 公開 TLE 計算）
OUT = Path(__file__).resolve().parent
_app = (OUT.parents[3] / "maneuver_app_2026December.py").read_text(encoding="utf-8")
_i = _app.index("_CASE40_ALT = {"); _j = _app.index(chr(10), _app.index("_CASE40_PAIR_MED = ", _i))
ns = {}; exec(_app[_i:_j], ns)

plt.rcParams["font.family"] = ["Microsoft JhengHei", "sans-serif"]; plt.rcParams["axes.unicode_minus"] = False
fig, (a1, a2) = plt.subplots(2, 1, figsize=(11, 7.8), dpi=160)
a1.axhspan(440, 460, color="#c0504d", alpha=0.08, lw=0); a1.axhspan(460, 470, color="#c0504d", alpha=0.2, lw=0)
a1.text(pd.Timestamp("2026-02-10"), 465, "星鏈 53° 主殼層（約 3,400 顆）", fontsize=9.5, va="center")
a1.text(pd.Timestamp("2026-02-10"), 455.5, "星鏈 440–460 km（約 148 顆）", fontsize=9.5, va="center")
for k, lab, c, ls, lw in [("01", "01 星（未機動）", "#7a8b99", ":", 1.6), ("02", "02 星（NORAD 66378）", "#c0504d", "-", 2.2), ("03", "03 星（NORAD 66379）", "#1f5f8b", "-", 2.2)]:
    tt, aa = ns["_CASE40_ALT"][k]; a1.plot(pd.to_datetime(tt), aa, color=c, ls=ls, lw=lw, label=lab)
a1.set_ylim(380, 475); a1.set_ylabel("高度（km）"); a1.legend(loc="lower left", fontsize=9, frameon=False)
a1.set_title("實驗三十二號 01–03 星的平均高度（半長軸減地球赤道半徑）", loc="left", fontsize=13, fontweight="bold")
d = pd.date_range(ns["_CASE40_PAIR_T0"], periods=len(ns["_CASE40_PAIR_MED"]), freq="D")
a2.axvspan(pd.Timestamp("2026-11-25"), pd.Timestamp("2026-12-03"), color="#e8a33d", alpha=0.3, lw=0)
a2.plot(d, ns["_CASE40_PAIR_MED"], color="#1f5f8b", lw=1.8, label="每日中位距離")
a2.set_yscale("log"); a2.set_ylim(0.8, 30000); a2.set_ylabel("距離（km，對數）")
a2.annotate("11/26–12/2\n約 1.4–5 km", xy=(pd.Timestamp("2026-11-29"), 3), xytext=(pd.Timestamp("2026-08-20"), 2), fontsize=10, arrowprops=dict(arrowstyle="->", color="#555"))
a2.annotate("2 月起鬆散編隊\n多在 100–300 km", xy=(pd.Timestamp("2026-05-01"), 200), xytext=(pd.Timestamp("2026-03-20"), 2500), fontsize=10, arrowprops=dict(arrowstyle="->", color="#555"))
a2.annotate("11 月調整相位", xy=(pd.Timestamp("2026-11-04"), 3700), xytext=(pd.Timestamp("2026-08-01"), 9000), fontsize=10, arrowprops=dict(arrowstyle="->", color="#555"))
a2.set_title("02 星與 03 星每天的中位距離（橘色：近距編隊）", loc="left", fontsize=13, fontweight="bold")
for a in (a1, a2):
    a.grid(alpha=.3); a.spines[["top", "right"]].set_visible(False); a.xaxis.set_major_formatter(mdates.DateFormatter("%Y-%m"))
fig.text(0.01, 0.005, "資料：Space-Track 公開 TLE（GP 歷史，至 2026-12-07），本專案以 SGP4、30 秒步長計算；星鏈數量為傾角 52.8–53.3° 者。LEO 的 TLE 約有 1 km 等級誤差。", fontsize=9, color="#555")
fig.tight_layout(rect=(0, 0.02, 1, 1)); png = OUT / "附圖_Case40_圖表.png"; fig.savefig(png); print("png", png)

md = (OUT / "LinkedIn_貼文_Case40.md").read_text(encoding="utf-8")
zh = md.split("## 中文貼文內容")[1].split("\n---")[0].strip()
en = md.split("## English post")[1].strip()
def para(txt):
    out = []
    for blk in txt.split("\n\n"):
        lines = [html.escape(l) for l in blk.split("\n")]
        lines = [re.sub(r"(https://\S+)", r'<a href="\1">\1</a>', l) for l in lines]
        out.append("<p>" + "<br>".join(lines) + "</p>")
    return "\n".join(out)
URL = "https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case40"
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
<h1>案例四十：實驗三十二號——星鏈軌道殼層裡的中國衛星編隊</h1>
<div class="sub">StoryMap Case 40 LinkedIn 貼文（中文／English）・2026-12-08 分析・軌道資料：Space-Track 公開 TLE</div>
<h2>中文貼文</h2>{para(zh)}
<div class="pb"></div><h2>English post</h2><div class="en">{para(en)}</div>
<div class="pb"></div><h2>附圖：實驗三十二號的高度與兩星距離／Figure: Shiyan-32 altitudes and pair distance</h2>
<img class="fig" src="data:image/png;base64,{img}">
<p class="note">說明：SpaceNews 原文只讀得到導言（其餘需訂閱）；衛星名稱與時間線依 Defence24，12/2 與 Starlink-3978 的接近紀錄依 Neoteo 引用的 Orbital Radar。01 星失效、11 月的機動是協同編隊控制，都是本專案的推論。「559 m」時間吻合但距離無法以公開 TLE 確認；「數十公尺」公開 TLE 不支持。星鏈交會只篩選了 440–460 km 的 148 顆與兩顆具名星鏈。<br>
Note: only the SpaceNews lead was readable (the rest is paywalled); satellite names and the timeline follow Defence24, and the 2 Dec and Starlink-3978 passes follow Orbital Radar as cited by Neoteo. That 01 failed, and that the November maneuvers were coordinated formation control, are this project's inferences. The 559 m pass matches in time but its distance cannot be confirmed from public TLEs; "tens of metres" is not supported. Starlink screening covered the 148 satellites in 440–460 km plus the two named ones.</p>
<p class="note">外部來源：SpaceNews 2026-12-02（Andrew Jones）；Defence24 2026-12-04；Neoteo 2026-12-03（引用 Orbital Radar）。高度、兩星距離、機動時序、星鏈數量與交會距離為本專案以 Space-Track 公開 SATCAT 與 TLE 獨立計算。</p>
<div class="end"><img src="data:image/png;base64,{qr}"><div class="t"><b>互動案例 HF Space StoryMap #Case40</b><br>Interactive Case 40（繁中／English／日本語）<br><a href="{URL}">{URL}</a><br><span class="note">掃描二維條碼開啟互動頁面／Scan the QR code to open the interactive page</span></div></div>
</body></html>"""
(OUT / "_case40_pdf.html").write_text(H, encoding="utf-8")
pdf = OUT / "StoryMap_Case40_LinkedIn貼文.pdf"
with sync_playwright() as p:
    b = p.chromium.launch(channel="msedge"); pg = b.new_page(); pg.goto((OUT / "_case40_pdf.html").as_uri()); pg.wait_for_timeout(1500)
    pg.pdf(path=str(pdf), format="A4", print_background=True, prefer_css_page_size=True); b.close()
(OUT / "_case40_pdf.html").unlink(); print("pdf", pdf)
