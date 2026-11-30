# -*- coding: utf-8 -*-
"""build_tasa14_ppt.py — NASA/ILRS 14 星標竿比較投影片(TASA 風,16:9)。
輸出：docs/TASA_ILRS_benchmark_20260802.pptx"""
import sys
from pathlib import Path
try: sys.stdout.reconfigure(encoding="utf-8")
except Exception: pass
from pptx import Presentation
from pptx.util import Inches, Pt
from pptx.dml.color import RGBColor
from pptx.enum.text import PP_ALIGN, MSO_ANCHOR

D = Path(r"f:\GitHub\Sat_TraingDataExtension\docs")
BG=RGBColor(0x0B,0x1E,0x45); PANEL=RGBColor(0x14,0x2A,0x55); ACCENT=RGBColor(0x2F,0x86,0xE0)
INK=RGBColor(0xF2,0xF5,0xFA); MUTE=RGBColor(0x9F,0xB3,0xC8); GOLD=RGBColor(0xFF,0xD5,0x4F)
GOOD=RGBColor(0x5AC8,0x5AC8,0x5AC8) if False else RGBColor(0x57,0xC7,0x8E)
FONT="Microsoft JhengHei"; W,H=Inches(13.333),Inches(7.5)
prs=Presentation(); prs.slide_width=W; prs.slide_height=H; BLANK=prs.slide_layouts[6]

def bg(s,c=BG):
    r=s.shapes.add_shape(1,0,0,W,H); r.fill.solid(); r.fill.fore_color.rgb=c; r.line.fill.background()
    s.shapes._spTree.remove(r._element); s.shapes._spTree.insert(2,r._element); return r

def box(s,x,y,w,h,c):
    r=s.shapes.add_shape(1,x,y,w,h); r.fill.solid(); r.fill.fore_color.rgb=c; r.line.fill.background(); return r

def txt(s,x,y,w,h,runs,size=18,color=INK,bold=False,align=PP_ALIGN.LEFT,anchor=MSO_ANCHOR.TOP,gap=1.05):
    tb=s.shapes.add_textbox(x,y,w,h); tf=tb.text_frame; tf.word_wrap=True; tf.vertical_anchor=anchor
    if isinstance(runs,str): runs=[(runs,size,color,bold)]
    for i,item in enumerate(runs):
        p=tf.paragraphs[0] if i==0 else tf.add_paragraph(); p.alignment=align; p.line_spacing=gap; p.space_after=Pt(6)
        for seg in (item if isinstance(item,list) else [item]):
            t,sz,cl,bd=seg; r=p.add_run(); r.text=t; f=r.font; f.name=sz and FONT; f.size=Pt(sz); f.color.rgb=cl; f.bold=bd
    return tb

def head(s,title):
    box(s,0,0,W,Inches(1.15),PANEL); box(s,Inches(0.5),Inches(0.28),Inches(0.13),Inches(0.6),ACCENT)
    txt(s,Inches(0.78),Inches(0.22),Inches(11.8),Inches(0.75),[(title,26,INK,True)],anchor=MSO_ANCHOR.MIDDLE)
    txt(s,Inches(11.3),Inches(0.35),Inches(1.7),Inches(0.5),[("✷ TASA",15,MUTE,True)],align=PP_ALIGN.RIGHT)

def foot(s,n):
    txt(s,Inches(0.5),Inches(7.08),Inches(10),Inches(0.34),
        [("TASA-S-1150268　NASA/ILRS 外部標竿驗證",11,MUTE,False)])
    txt(s,Inches(12.4),Inches(7.08),Inches(0.7),Inches(0.34),[(str(n),11,MUTE,False)],align=PP_ALIGN.RIGHT)

def new():
    s=prs.slides.add_slide(BLANK); bg(s); return s

def img(s,path,x,y,w):
    if Path(path).exists(): s.shapes.add_picture(str(path),x,y,width=w)

# ── 1 封面 ──
s=new()
box(s,0,Inches(2.3),W,Inches(2.7),PANEL)
box(s,Inches(0.9),Inches(2.55),Inches(0.16),Inches(2.2),ACCENT)
txt(s,Inches(1.25),Inches(2.6),Inches(11),Inches(1.7),
    [[("TASA Space Event Detection Benchmark",30,INK,True)],[("validated against NASA / ILRS maneuver truth",24,INK,True)]],gap=1.1)
txt(s,Inches(1.28),Inches(4.15),Inches(11),Inches(0.6),[("本專案偵測法 vs 曲線擬合法(Poly/LOWESS)—— 14 星外部認證標竿",18,ACCENT,True)])
txt(s,Inches(1.28),Inches(5.3),Inches(11),Inches(0.9),
    [[("Systems Engineering Division　|　2026-08-03",15,MUTE,False)],
     [("國家太空中心　Taiwan Space Agency",14,MUTE,False)]],gap=1.2)

# ── 2 標竿資料 ──
s=new(); head(s,"標竿資料：NASA/ILRS 14 星機動歷史(1992–2025)")
txt(s,Inches(0.6),Inches(1.35),Inches(12.2),Inches(1.0),
    [[("● 來源 ",16,GOLD,True),("ilrs.gsfc.nasa.gov：operator 認證、公尺級精密定軌之真值(外部、可稽核)。",16,INK,False)],
     [("● 收斂為機動事件後與 SE 組簡報高度吻合：",15,INK,False),("Envisat 177、HY-2A 58、TOPEX 43 完全一致。",15,GOOD,True)]],gap=1.1)
txt(s,Inches(0.6),Inches(3.05),Inches(12.4),Inches(3.6),
    [[("本研究補齊(資料整備)：",17,GOLD,True)],
     [("① ILRS 真值更正：",15,INK,True),("HY-2D 49206→48621、SWOT 55160→54754(原接錯 OneWeb),補 TOPEX window-only → 14 星/1718 burns。",15,INK,False)],
     [("② TLE 歷史回補：",15,INK,True),("14 星向 Space-Track 補至機動起始年(TOPEX 1992…),+16.2 萬筆;名稱×高度×發射日 三重驗證。",15,INK,False)],
     [("③ NORAD 不回收：",15,INK,True),("編目號一經指派永久綁定(5→6 位數用盡即證)→ 接錯係原碼未驗證猜測,非回收。",15,INK,False)]],gap=1.15)
foot(s,2)

# ── 3 方法 ──
s=new(); head(s,"比較方法(同一擂台:同真值、±1.5 天容差、貪婪一對一配對)")
rows=[("基線","固定絕對門檻 |Δa|"),
      ("曲線法(對照,重實作 v2)","前向預測誤差(與原文獻同構)× deg1/2 × 單趟/迭代 × k 3–80,共 104 組態;另列逐星 oracle 優待上界"),
      ("本專案 · σ 正規化","相對各星雜訊 σ 的 SNR 門檻(單趟);迭代+前後中位『位準位移』(抑 FP);全域 k(4 組態網格)"),
      ("本專案 · L2 統計層","CUSUM、BOCPD、SSA、3σ-MAD;無監督融合(union / vote≥2)")]
y=1.5
for k,v in rows:
    box(s,Inches(0.6),Inches(y),Inches(3.2),Inches(1.15),PANEL)
    txt(s,Inches(0.75),Inches(y+0.1),Inches(3.0),Inches(0.95),[(k,16,ACCENT,True)],anchor=MSO_ANCHOR.MIDDLE)
    txt(s,Inches(4.0),Inches(y+0.1),Inches(8.9),Inches(0.95),[(v,14.5,INK,False)],anchor=MSO_ANCHOR.MIDDLE,gap=1.05)
    y+=1.28
txt(s,Inches(0.6),Inches(6.55),Inches(12.4),Inches(0.7),
    [[("出處更正:",14,GOLD,True),("前版『PDF LOWESS 0.52/0.92』腳本佚失不可重現;本版曲線法數字以留檔重實作 v2(經健全性檢查)同擂台計得。",14,MUTE,False)],
     [("容差依據:",14,GOLD,True),("±1.5 天=TLE 中位更新間隔(0.28–0.72 天)之 2–5 倍;±1.0/±2.0 天敏感度下結論不變。",14,MUTE,False)]],gap=1.1)
foot(s,3)

# ── 4 忠實度健全性檢查(審查回應:是方法弱還是重實作弱?) ──
s=new(); head(s,"對照法忠實度:健全性檢查抓到弱化、驅動修正(審查回應)")
txt(s,Inches(0.6),Inches(1.35),Inches(12.4),Inches(2.3),
    [[("檢查:",15,GOLD,True),("認證安靜弧段注入已知步階(5–50 m),量測偵測率;另測大機動(|Δa|≥20 m)召回。",15,INK,False)],
     [("v1(LOWESS 對稱平滑)被抓到:",15,GOLD,True),("50 m 步階殘差僅 0.15 m→偵測率 18%——平滑把步階『吸收』,屬無意稻草人。",15,INK,False)],
     [("v2(前向預測誤差,與原文獻同構):",15,GOOD,True),("Sentinel-3A 各步階 100%、CryoSat-2 ≥30 m 100%;大機動召回 48–92%——非稻草人。",15,INK,False)]],gap=1.2)
hdr4=["注入步階","5 m","10 m","20 m","30 m","50 m"]
rows4=[("曲線法 v2 @S3A","100%","100%","100%","100%","100%"),
       ("曲線法 v1 @S3A(弱化)","33%","29%","18%","18%","18%"),
       ("本法(迭代) @S3A","100%","100%","100%","100%","100%")]
xw4=[Inches(3.6)]+[Inches(1.78)]*5
x0=Inches(0.6); y=3.85
xx=x0
for j,htxt in enumerate(hdr4):
    box(s,xx,Inches(y),xw4[j],Inches(0.5),ACCENT)
    txt(s,xx,Inches(y+0.02),xw4[j],Inches(0.45),[(htxt,13.5,INK,True)],align=PP_ALIGN.CENTER)
    xx=Inches(xx.inches+xw4[j].inches)
y+=0.56
for r in rows4:
    xx=x0
    for j,cell in enumerate(r):
        box(s,xx,Inches(y),xw4[j],Inches(0.5),PANEL)
        txt(s,xx,Inches(y+0.02),xw4[j],Inches(0.45),[(cell,13.5,INK,j==0)],align=PP_ALIGN.CENTER)
        xx=Inches(xx.inches+xw4[j].inches)
    y+=0.56
txt(s,Inches(0.6),Inches(6.0),Inches(12.4),Inches(1.0),
    [[("v1 0.337 → v2 0.444:",15,GOOD,True),("修正後對照法變強 +0.11,已與佚失舊值 0.52 同量級——『0.52 落差』獲實證解答;",14.5,INK,False)],
     [("健全性檢查應為任何重實作對照之例行程序——本章全程留檔可重現。",14,MUTE,False)]],gap=1.15)
foot(s,4)

# ── 5 結果總排名(圖) ──
s=new(); head(s,"結果:全方法平均 F1 總排名(全 14 星、同擂台)")
img(s,D/"fig_tasa14_allmethods.png",Inches(0.5),Inches(1.35),Inches(8.6))
txt(s,Inches(9.3),Inches(1.5),Inches(3.7),Inches(5.4),
    [[("重點:兩法相當",18,GOLD,True)],
     [("本法(全域 k)0.458 vs 曲線法 v2 全域 0.444",15,INK,False),(",p=0.81 無法區分",15,GOOD,True)],
     [("oracle 上界:曲線法 0.490 vs 本法 0.465(p=0.27,亦不顯著)",14,INK,False)],
     [("參數效率:",15,ACCENT,True),("本法 4 組態 ≈ 曲線法 104 組態之水準",14.5,INK,False)],
     [("BOCPD 0.456 ",15,ACCENT,True),("單星最高 0.863,高精確互補(P 0.59)",14,INK,False)],
     [("固定門檻 0.21(P 0.69/R 0.13)→ σ 正規化仍決定性優於固定值",13.5,MUTE,False)]],gap=1.25)
foot(s,5)

# ── 6 配對子集比較(審查回應) ──
s=new(); head(s,"配對子集比較:準則事前化、兩法同子集(審查回應)")
hdr=["子集(客觀準則)","n","本法 F1(P/R)","曲線法 oracle","曲線法全域"]
rows5=[("全 14 星","14","0.458(0.49/0.47)","0.490","0.444"),
       ("發射年 ≥ 2010(主)","10","0.559(0.59/0.58)","0.558","0.529"),
       ("發射年 ≥ 2015(敏感度)","7","0.596(0.64/0.58)","0.645","0.618")]
xw=[Inches(3.6),Inches(0.9),Inches(3.3),Inches(2.4),Inches(2.2)]
x0=Inches(0.6); y=1.45
xx=x0
for j,htxt in enumerate(hdr):
    box(s,xx,Inches(y),xw[j],Inches(0.55),ACCENT)
    txt(s,xx,Inches(y+0.03),xw[j],Inches(0.5),[(htxt,14,INK,True)],align=PP_ALIGN.CENTER)
    xx=Inches(xx.inches+xw[j].inches)
y+=0.62
for r in rows5:
    xx=x0
    for j,cell in enumerate(r):
        box(s,xx,Inches(y),xw[j],Inches(0.55),PANEL)
        txt(s,xx,Inches(y+0.03),xw[j],Inches(0.5),[(cell,14,GOOD if j==2 else INK,j==2)],align=PP_ALIGN.CENTER)
        xx=Inches(xx.inches+xw[j].inches)
    y+=0.62
txt(s,Inches(0.6),Inches(4.15),Inches(12.4),Inches(2.6),
    [[("Wilcoxon 配對檢定(雙尾):",16,GOLD,True)],
     [("● vs 全域最佳(同待遇):全 14 星 9 勝 5 負,p=0.81 → 無法區分",15,INK,False)],
     [("● vs oracle 上界:全 14 星 p=0.27、≥2010 p=1.00、≥2015 p=0.078 → 全部不顯著",15,INK,False)],
     [("● 前一修訂版『≥2010 顯著 p=0.037』係對 v1 弱化版所得,已隨忠實度修正撤回",14.5,GOLD,True)],
     [("子集成員由發射年決定、非由結果反推;對本法不利之 HY-2A/SARAL 皆在主子集內。",13.5,MUTE,False)]],gap=1.25)
foot(s,6)

# ── 7 迭代效果+逐星(圖) ──
s=new(); head(s,"迭代之效果與逐星配對表現")
img(s,D/"fig_tasa14_summary.png",Inches(0.35),Inches(1.4),Inches(12.6))
txt(s,Inches(0.6),Inches(6.75),Inches(12.4),Inches(0.5),
    [[("迭代把平均 F1 0.38→0.46、精確率 0.30→0.49(FP 大降);逐星互有勝負:vs 全域 9 勝 5 負(p=0.81)、vs oracle 4 勝 10 負(p=0.27)——無系統性優劣。",13,INK,False)]])
foot(s,7)

# ── 8 FP 稽核(審查回應) ──
s=new(); head(s,"老星 FP 稽核:兩層證據支持『精確率是下限』(審查回應)")
img(s,D/"fig_tasa14_fp_audit.png",Inches(0.45),Inches(1.35),Inches(8.4))
txt(s,Inches(9.1),Inches(1.45),Inches(3.9),Inches(5.6),
    [[("449 個老星 FP 逐一稽核",15.5,GOLD,True)],
     [("第一層(幅度):98.9% ",15,GOOD,True),("帶 ≥3σ 位準位移(承認:判準與偵測統計量同源)",13,INK,False)],
     [("第二層(獨立·30 天持續性):",15,GOOD,True),("55.0% 通過嚴格判定(Jason-1 92%);未通過者 89.6% 係 37 天窗內有後續事件(檢驗失效非反證)",13,INK,False)],
     [("→ 僅 4.7% 無解釋",14,GOLD,True)],
     [("TOPEX σ 為內部估計,其 100% 弱化解讀;圖取中位代表例",12.5,MUTE,False)]],gap=1.25)
foot(s,8)

# ── 9 委員提問回應：資料品質量化 ──
s=new(); head(s,"委員提問：14 星資料品質能量化比較嗎? → 可以")
img(s,D/"fig_tasa14_dataquality.png",Inches(0.45),Inches(1.35),Inches(8.3))
txt(s,Inches(9.0),Inches(1.45),Inches(4.0),Inches(5.4),
    [[("量化五維度(含 p 值)",17,GOLD,True)],
     [("σ(認證安靜期實測)、更新間隔、|Δa| 量級、可見比例、事件密度",13,MUTE,False)],
     [("① σ 0.07–1.2m 皆次公尺 ",14,GOOD,True),("→ 不構成差異(ρ=−0.01, p=0.98)",13.5,INK,False)],
     [("② SNR≥2 幾乎 100% → 非限制",14,GOOD,True)],
     [("③ |Δa| ρ=+0.75(p=0.003 顯著)",14,ACCENT,True),(";更新間隔 ρ=−0.51(p=0.061);與任務年代共線,不作獨立因果解讀",13,INK,False)],
     [("④ Sentinel-6A 壓力測試:",14,ACCENT,True),("σ 最低卻 F1 0.36——|Δa| 13m+5.8 事件/年,框架正確涵蓋",13,INK,False)],
     [("結論:低分星為內在困難目標",14,GOLD,True),("(小機動+稀疏追蹤),非方法失效。",13,INK,False)]],gap=1.18)
foot(s,9)

# ── 10 討論與結論 ──
s=new(); head(s,"討論與結論(誠實界定)")
txt(s,Inches(0.6),Inches(1.4),Inches(12.4),Inches(5.3),
    [[("① 同擂台、忠實對照下,兩法表現相當:",16,GOOD,True),("0.458 vs 全域 0.444(p=0.81)/oracle 0.490 vs 0.465(p=0.27);三子集、三容差一致——所有檢定不顯著。",15,INK,False)],
     [("② 可辨識之工程優勢:",16,GOOD,True),("本法 4 組態 ≈ 曲線法 104 組態之水準、免逐星調參;BOCPD 高精確互補(單星最高 0.863)。",15,INK,False)],
     [("③ 老星精確率為下限——兩層證據:",16,GOOD,True),("98.9% ≥3σ 位移 + 55% 通過獨立 30 天持續性(未通過者 89.6% 為後續事件干擾),僅 4.7% 無解釋。",15,INK,False)],
     [("④ 樸素融合無效 → 提示訓練式 L3;BOCPD 建議為 L2 主力通道。",15.5,GOLD,True)],
     [("結論:",17,INK,True),("本章貢獻在外部真值上之可重現同擂台(含對照法忠實度驗證全程留檔)、σ 正規化之參數效率、與 FP 稽核/資料品質歸因方法論——非「勝過」對照法。",15,INK,False)]],gap=1.28)
foot(s,10)

# ── 8 結尾 ──
s=new()
box(s,0,Inches(3.0),W,Inches(1.6),PANEL); box(s,Inches(0.9),Inches(3.2),Inches(0.16),Inches(1.2),ACCENT)
txt(s,Inches(1.25),Inches(3.15),Inches(11),Inches(1.3),[("謝謝聆聽",40,INK,True)],anchor=MSO_ANCHOR.MIDDLE)
txt(s,Inches(1.28),Inches(4.8),Inches(11),Inches(0.5),[("國家太空中心　Taiwan Space Agency",15,MUTE,False)])

out=D/"TASA_ILRS_benchmark_20260802.pptx"; prs.save(str(out))
print("saved",out,f"({len(prs.slides.__iter__.__self__._sldIdLst)} slides)")
