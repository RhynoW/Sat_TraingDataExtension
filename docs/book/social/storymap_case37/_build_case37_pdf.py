"""StoryMap Case 37 LinkedIn 貼文 PDF 與附圖產生器。"""
import sys,re,io,base64,html
from pathlib import Path
import matplotlib; matplotlib.use("Agg")
import matplotlib.pyplot as plt, matplotlib.dates as mdates
import pandas as pd, qrcode
from playwright.sync_api import sync_playwright
# 用法：python _build_case37_pdf.py （需 matplotlib、pandas、qrcode、playwright＋Edge）
# 資料直接取自 maneuver_app_2026December.py 內的 _CASE37_* 常數
OUT=Path(__file__).resolve().parent; S=OUT
_app=(OUT.parents[3]/"maneuver_app_2026December.py").read_text(encoding="utf-8")
ns={}; exec(chr(10).join(l for l in _app.splitlines() if l.startswith(("_CASE37_ALT","_CASE37_OCT"))),ns)
plt.rcParams["font.family"]=["Microsoft JhengHei","sans-serif"]; plt.rcParams["axes.unicode_minus"]=False
C="#1f5f8b"
fig,(a1,a2)=plt.subplots(2,1,figsize=(11,7.6),dpi=160)
d=pd.date_range(ns["_CASE37_ALT_T0"],periods=len(ns["_CASE37_ALT"]),freq="D")
a1.plot(d,ns["_CASE37_ALT"],color=C,lw=2)
a1.axvspan(pd.Timestamp("2026-10-01"),pd.Timestamp("2026-11-01"),color="#e8a33d",alpha=.18,lw=0)
a1.set_title("Shiyan-33 每日平均高度（2026-03-28 至 12-03；橘色為 10 月）",loc="left",fontsize=13,fontweight="bold")
a1.annotate("8/20–28 降約 8 km",xy=(pd.Timestamp("2026-08-28"),484.2),xytext=(pd.Timestamp("2026-06-20"),486.0),fontsize=10,arrowprops=dict(arrowstyle="->",color="#555"))
a1.annotate("9/6–8 升約 4.5 km\n近地點 481→471 km",xy=(pd.Timestamp("2026-09-08"),488.0),xytext=(pd.Timestamp("2026-09-20"),492.0),fontsize=10,arrowprops=dict(arrowstyle="->",color="#555"))
t=pd.to_datetime(ns["_CASE37_OCT_T"])
a2.plot(t,ns["_CASE37_OCT_A"],color=C,lw=1.5,marker="o",ms=3.5)
for x,lab in [("2026-10-16T07:00","10/16 +0.51 km"),("2026-10-25T18:00","10/25 +0.12 km"),("2026-10-31T13:00","10/31 +0.10 km")]:
    a2.axvline(pd.Timestamp(x),color="gray",ls=":",lw=1.2); a2.text(pd.Timestamp(x),488.24,"  "+lab,fontsize=9.5,va="bottom")
a2.set_ylim(487.45,488.32)
a2.set_title("每一組 TLE 的平均高度（2026-10-01 至 11-15；虛線為三次小幅抬升）",loc="left",fontsize=13,fontweight="bold")
for a in (a1,a2):
    a.set_ylabel("高度（km）"); a.grid(alpha=.3); a.spines[["top","right"]].set_visible(False)
a1.xaxis.set_major_formatter(mdates.DateFormatter("%m/%d")); a2.xaxis.set_major_formatter(mdates.DateFormatter("%m/%d"))
fig.text(0.01,0.005,"資料：Space-Track 公開 TLE（GP 歷史），本專案計算；平均高度＝由平均運動換算的半長軸減地球赤道半徑。",fontsize=9,color="#555")
fig.tight_layout(rect=(0,0.02,1,1)); png=OUT/"附圖_Case37_圖表.png"; fig.savefig(png); print("png",png)

md=(OUT/"LinkedIn_貼文_Case37.md").read_text(encoding="utf-8")
zh=md.split("## 中文貼文內容")[1].split("\n---")[0].strip()
en=md.split("## English post")[1].strip()
def para(txt):
    out=[]
    for blk in txt.split("\n\n"):
        lines=[html.escape(l) for l in blk.split("\n")]
        lines=[re.sub(r"(https://\S+)",r'<a href="\1">\1</a>',l) for l in lines]
        out.append("<p>"+"<br>".join(lines)+"</p>")
    return "\n".join(out)
URL="https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n?mode=storymap&case=case37"
q=qrcode.QRCode(box_size=10,border=2,error_correction=qrcode.constants.ERROR_CORRECT_M); q.add_data(URL); q.make(fit=True)
buf=io.BytesIO(); q.make_image(fill_color="black",back_color="white").save(buf,format="PNG"); qr=base64.b64encode(buf.getvalue()).decode()
img=base64.b64encode(png.read_bytes()).decode()
H=f"""<!DOCTYPE html><html lang="zh-Hant"><meta charset="utf-8"><style>
@page {{ size:A4; margin:18mm 17mm 18mm 17mm; }}
body {{ font-family:"Microsoft JhengHei","Noto Sans TC",sans-serif; font-size:10.6pt; line-height:1.65; color:#1b2733; }}
h1 {{ font-size:17pt; margin:0 0 2mm; color:#12324a; }} .sub {{ color:#4a5a68; font-size:10pt; margin-bottom:6mm; }}
h2 {{ font-size:13pt; color:#12324a; border-bottom:1.5px solid #c9d6e0; padding-bottom:1.5mm; margin-top:7mm; }}
p {{ margin:0 0 2.6mm; }} a {{ color:#1f5f8b; word-break:break-all; }}
.en p {{ font-family:"Segoe UI",Arial,sans-serif; font-size:10.2pt; }}
.pb {{ page-break-before:always; }} img.fig {{ width:100%; }}
.end {{ page-break-inside:avoid; margin-top:8mm; border:1.5px solid #c9d6e0; border-radius:6px; padding:6mm; display:flex; gap:8mm; align-items:center; }}
.end img {{ width:42mm; height:42mm; }} .end .t {{ font-size:11pt; }}
.note {{ color:#4a5a68; font-size:9pt; }}
</style><body>
<h1>案例三十七：Shiyan-33——路透社點名的天基攔截試驗衛星，公開 TLE 看得到什麼</h1>
<div class="sub">StoryMap Case 37 LinkedIn 貼文（中文／English）・2026-12-05 分析・軌道資料：Space-Track 公開 TLE</div>
<h2>中文貼文</h2>{para(zh)}
<div class="pb"></div><h2>English post</h2><div class="en">{para(en)}</div>
<div class="pb"></div><h2>附圖：Shiyan-33 平均高度／Figure: Shiyan-33 mean altitude</h2>
<img class="fig" src="data:image/png;base64,{img}">
<p class="note">外部來源：Reuters 2026-12-04、2026-12-01；The War Zone；Vantor（在軌影像，著作權屬 Vantor，本文件未收錄）；Adam Cohen（個人分析，不代表美國戰爭部或太空軍）。機動時間、Δv 與過境時間為本專案以 Space-Track 公開 TLE 獨立計算的結果；把軌道變化與試驗連在一起屬推論。</p>
<div class="end"><img src="data:image/png;base64,{qr}"><div class="t"><b>互動案例 HF Space StoryMap #Case37</b><br>Interactive Case 37（繁中／English／日本語）<br><a href="{URL}">{URL}</a><br><span class="note">掃描二維條碼開啟互動頁面／Scan the QR code to open the interactive page</span></div></div>
</body></html>"""
(OUT/"_case37_pdf.html").write_text(H,encoding="utf-8")
pdf=OUT/"StoryMap_Case37_LinkedIn貼文.pdf"
with sync_playwright() as p:
    b=p.chromium.launch(channel="msedge"); pg=b.new_page(); pg.goto((OUT/"_case37_pdf.html").as_uri()); pg.wait_for_timeout(1500)
    pg.pdf(path=str(pdf),format="A4",print_background=True,prefer_css_page_size=True); b.close()
(OUT/"_case37_pdf.html").unlink(); print("pdf",pdf)
