# -*- coding: utf-8 -*-
"""StoryMap「Taiwan-1 與高、中、低軌衛星備援」YouTube Shorts（直式 1080×1920、60 秒內、配音＋燒錄字幕）。

    py -3.13 scripts/make_taiwan1_short.py [--lang zh|en] [--voice 推拿] [--no-check] [--cards-only]

手機直式畫面讀不了故事頁的表格，所以不錄網頁，改用專為直式設計的大字卡：每個場景一個重點
（大標題＋關鍵數字＋簡單圖解），元素依旁白逐句出現。數字取自故事內容與本系統 TLE 計算值
（GEO 衛星經度與仰角、可傳播顆數），與 config/stories/taiwan1_multi_orbit_resilience.json 一致。

需要 Qwen_tools gateway（:8100）。流程：逐句 TTS 量長度 → Playwright 錄 HTML 字卡（1080×1920）
→ 依實際時間軸配音、產生 SRT、燒錄字幕（位置避開 Shorts 底部與右側介面）。
輸出：dist\\video\\taiwan1_short_<lang>.mp4（含字幕）、_nosub.mp4、.srt。英文版用 --lang en（內建英文聲音 narrator_en_us_m；推拿為中文複製聲音，講英文會混入中文念法）。
"""
import argparse
import base64
import io
import math
import time
from pathlib import Path

from make_tasking_video import narrate, run_cmd

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "dist" / "video"
WORK = OUT / "_work_taiwan1"
URL = "https://rhynowu-atrdc-satdashboard.hf.space/story/taiwan1-multi-orbit-resilience"
VIEW = {"width": 1080, "height": 1920}
GAP = 0.25
SCENE_PAD = 0.3
MAX_SEC = 59.0

PRON = {
    "Taiwan-1": "Taiwan one", "Astranis": "Astranis", "Ka 頻段": "K A 頻段", "8 Gbps": "八 G B P S",
    "MicroGEO": "Micro G E O", "SES": "S E S", "2,205 台": "兩千兩百零五台", "2 公尺": "兩公尺",
    "8 毫秒": "八毫秒", "478 毫秒": "四百七十八毫秒", "ATRDC": "A T R D C", "SatDashboard": "Sat Dashboard",
}

# 旁白（每句一個字幕）；字卡 id 與場景順序對應
LINES = [
    ["台灣第一顆專屬同步通訊衛星", "名叫 Taiwan-1，明年下半年上線"],
    ["數發部的三大任務：", "網路不能中斷、資料不能丟失、", "系統不能被駭"],
    ["Taiwan-1 由中華電信與 Astranis 合作", "Ka 頻段、約 8 Gbps", "整顆衛星頻寬專屬台灣"],
    ["它還沒發射，同型 MicroGEO 已在軌"],
    ["高、中、低軌一起備援：", "SES 中軌、OneWeb 與 Amazon Leo 低軌"],
    ["延遲下限從往返 8 毫秒到 478 毫秒"],
    ["Amazon Leo 終端 2,205 台", "明年第二季起陸續服務"],
    ["再加上海纜深埋 2 公尺", "高抗災基地台，讓通訊不中斷"],
    ["完整互動故事在 ATRDC SatDashboard"],
]

# 已在軌 GEO 衛星（TLE 傳播 2026-12-25 04:00 UTC，與故事 ②附表相同）
GEO = [("ST-2", "中華電信合資", 87.9, 42.6, "#58d5ff"), ("Arcturus", "Astranis 第一批", 147.8, 46.7, "#ffb347"),
       ("AGILA", "Astranis 第二批", 157.0, 41.0, "#ff6fb5")]
TW_LON = 121.5

# 英文版旁白（--lang en）
LINES_EN = [
    ["Taiwan's first dedicated comms satellite", "Taiwan-1, online in late 2027"],
    ["The digital ministry's three missions:", "no network outages, no data loss,", "no system hacks"],
    ["Built by Astranis with Chunghwa Telecom", "Ka-band, about 8 Gbps", "the whole satellite dedicated to Taiwan"],
    ["Its sister MicroGEOs are already in orbit"],
    ["Backup across every orbit:", "SES, OneWeb and Amazon Leo"],
    ["Round-trip delay: 8 to 478 milliseconds"],
    ["2,205 Amazon Leo terminals", "rolling out from Q2 2027"],
    ["Plus subsea cables buried 2 meters deep", "and hardened base stations"],
    ["Full interactive story on ATRDC SatDashboard"],
]
PRON_EN = {  # 數字一律拼成英文單字，避免念成中文
    "Taiwan-1": "Taiwan One", "Ka-band": "Kay-ay band", "8 Gbps": "eight gigabits", "MicroGEOs": "Micro GEOs",
    "SES": "Ess-ee-ess", "2,205": "twenty-two hundred and five", "Q2 2027": "Q two of twenty twenty-seven",
    "late 2027": "late twenty twenty-seven", "8 to 478 milliseconds": "eight to four hundred seventy-eight milliseconds",
    "2 meters": "two meters", "ATRDC": "A T R D C", "SatDashboard": "Sat Dashboard", "Chunghwa": "Chung-hwa",
}

# 字卡文字（中／英）
TXT = {
    "zh": dict(
        html_lang="zh-TW", font='"Microsoft JhengHei","Noto Sans TC",sans-serif', tts_lang="Chinese", voice="推拿",
        sub_font="Microsoft JhengHei", sub_size=11, sub_mv=78,
        tw="台灣", lon="東經 {}°", el="仰角 {}°", kind=["大型 GEO", "MicroGEO", "MicroGEO"],
        alts=[("GEO 同步", "Taiwan-1"), ("MEO 中軌", "SES O3b"), ("LEO 低軌", "OneWeb"), ("LEO 低軌", "Amazon Leo")],
        lat=["Amazon Leo", "OneWeb", "SES 中軌", "同步衛星"],
        s0k="台灣第一顆", s0h="專屬同步通訊衛星", s0p="2027 下半年上線",
        s1h='數發部<span class="y">三大任務</span>', c1="網路不能中斷", c2="資料不能丟失", c3="系統不能被駭",
        src1="2026-12-24 全社會防衛韌性委員會報告",
        s2k="中華電信 × Astranis", s2h="Taiwan-1 規格", band="頻段", cap="容量（約）", ded="整顆衛星頻寬專屬台灣",
        src2="來源：Astranis 官方部落格、Taipei Times（2025）",
        s3h='同型 <span class="y">MicroGEO</span> 已在軌', s3k="Taiwan-1 尚未發射・定點經度未公開",
        src3="北極上方俯視、比例示意；經度與仰角為公開 TLE 計算值（2026-12-25）",
        s4h='高、中、低軌<br><span class="y">一起備援</span>', src4="長條為對數比例",
        s5h='傳播延遲下限<br><span class="y">往返</span>', src5="理論下限：衛星在天頂、只計電波傳播（4h／c）；實際延遲更長",
        s6k="Amazon Leo 專網", s6u="台終端", s6p="2027 Q2 起陸續服務", s6n="目前在軌 392 顆（本系統 TLE）",
        s7h='海、陸<span class="y">同步強化</span>', sea="海纜加深埋設", unit=" 座", bs="高抗災基地台（可承受 15 級風）",
        s8h='完整<span class="y">互動故事</span>', s8k="3D 衛星位置・軌道歷史・海纜地圖",
    ),
    "en": dict(
        html_lang="en", font='"Segoe UI","Microsoft JhengHei",sans-serif', tts_lang="English", voice="narrator_en_us_m", gap=0.2, sub_font="Segoe UI", sub_size=10, sub_mv=66,
        tw="Taiwan", lon="{}°E", el="Elev. {}°", kind=["Large GEO", "MicroGEO", "MicroGEO"],
        alts=[("GEO", "Taiwan-1"), ("MEO", "SES O3b"), ("LEO", "OneWeb"), ("LEO", "Amazon Leo")],
        lat=["Amazon Leo", "OneWeb", "SES MEO", "GEO"],
        s0k="Taiwan's first", s0h="Dedicated GEO Comms Satellite", s0p="Online late 2027",
        s1h='Three <span class="y">Missions</span>', c1="No network outages", c2="No data loss", c3="No system hacks",
        src1="MODA report, Whole-of-Society Defense Resilience Committee, 2026-12-24",
        s2k="Chunghwa Telecom × Astranis", s2h="Taiwan-1 Specs", band="Band", cap="Capacity (approx.)",
        ded="Entire satellite dedicated to Taiwan", src2="Sources: Astranis blog, Taipei Times (2025)",
        s3h='<span class="y">MicroGEOs</span> in Orbit', s3k="Taiwan-1: not launched · slot undisclosed",
        src3="North-pole view, not to scale · public TLEs (2026-12-25)",
        s4h='Backup Across<br><span class="y">Every Orbit</span>', src4="Bar length on a log scale",
        s5h='Minimum Delay<br><span class="y">Round Trip</span>',
        src5="Theoretical minimum: satellite overhead, radio propagation only (4h/c); real latency is higher",
        s6k="Amazon Leo private network", s6u="terminals", s6p="Service from Q2 2027", s6n="392 satellites in orbit now (our TLE data)",
        s7h='Sea &amp; Land <span class="y">Hardened</span>', sea="Subsea cables buried deeper", unit=" sites",
        bs="disaster-hardened base stations (rated for force-15 winds)",
        s8h='Full <span class="y">Interactive Story</span>', s8k="3D positions · orbit history · cable map",
    ),
}
T = TXT["zh"]


def qr_svg(text):
    import qrcode
    import qrcode.image.svg
    img = qrcode.make(text, image_factory=qrcode.image.svg.SvgPathImage, box_size=10, border=2)
    buf = io.BytesIO()
    img.save(buf)
    return "data:image/svg+xml;base64," + base64.b64encode(buf.getvalue()).decode()


def geo_svg():
    """北極上方俯視：台灣朝上，往東為逆時針（左），比例示意"""
    cx, cy, re_, rg = 450, 470, 95, 360
    out = ['<svg viewBox="0 0 900 900" width="900" height="900">',
           '<defs><radialGradient id="eg" cx="40%" cy="35%"><stop offset="0" stop-color="#4fa3ff"/><stop offset="1" stop-color="#0b2f66"/></radialGradient></defs>',
           f'<circle cx="{cx}" cy="{cy}" r="{rg}" fill="none" stroke="#ffe600" stroke-opacity=".45" stroke-width="3" stroke-dasharray="10 10"/>',
           f'<text x="{cx}" y="{cy + rg + 50}" fill="#ffe600" fill-opacity=".85" font-size="32" text-anchor="middle">GEO 35,786 km</text>',
           f'<circle cx="{cx}" cy="{cy}" r="{re_}" fill="url(#eg)"/>',
           f'<circle cx="{cx}" cy="{cy - re_}" r="11" fill="#fff"/>',
           f'<text x="{cx}" y="{cy - re_ + 50}" fill="#fff" font-size="34" font-weight="700" text-anchor="middle">{T['tw']}</text>']
    for k, (name, who, lon, el, col) in enumerate(GEO):
        th = math.radians(lon - TW_LON)
        x, y = cx - rg * math.sin(th), cy - rg * math.cos(th)
        right = x > cx
        tx = x + (26 if right else (-90 if k == 2 else -26))
        anchor = "start" if right else "end"
        ty = y - 106 if k != 2 else y + 50
        out.append(f'<g class="pop" style="animation-delay:{0.35 + k * 0.45}s">'
                   f'<line x1="{cx}" y1="{cy - re_}" x2="{x:.0f}" y2="{y:.0f}" stroke="{col}" stroke-width="3" stroke-dasharray="8 8"/>'
                   f'<circle cx="{x:.0f}" cy="{y:.0f}" r="16" fill="{col}"/>'
                   f'<text x="{tx:.0f}" y="{ty:.0f}" fill="{col}" font-size="40" font-weight="800" text-anchor="{anchor}">{name}</text>'
                   f'<text x="{tx:.0f}" y="{ty + 38:.0f}" fill="{col}" font-size="30" font-weight="700" text-anchor="{anchor}">{T["kind"][k]}</text>'
                   f'<text x="{tx:.0f}" y="{ty + 76:.0f}" fill="#e6edf3" font-size="30" text-anchor="{anchor}">{T['lon'].format(lon)}</text>'
                   f'<text x="{tx:.0f}" y="{ty + 112:.0f}" fill="#e6edf3" font-size="30" text-anchor="{anchor}">{T['el'].format(el)}</text></g>')
    out.append("</svg>")
    return "".join(out)


def html():
    alts = [(n, h, sub, c) for (n, sub), h, c in zip(T["alts"], (35786, 8070, 1200, 630),
                                                      ("#ffe600", "#58d5ff", "#7ee787", "#ff9f43"))]
    lmax = math.log10(40000)
    alt_rows = "".join(
        f'<div class="alt" data-l="1" style="--d:{k * 0.25}s"><div class="an"><b style="color:{c}">{n}</b><span>{s}</span></div>'
        f'<div class="ab"><i style="width:{math.log10(h) / lmax * 100:.0f}%;background:{c}"></i></div><div class="av">{h:,} km</div></div>'
        for k, (n, h, s, c) in enumerate(alts))
    lat = list(zip(T["lat"], (8, 16, 108, 478), ("#ff9f43", "#7ee787", "#58d5ff", "#ffe600")))
    lat_rows = "".join(
        f'<div class="lat" style="--d:{0.3 + k * 0.45}s"><div class="ln">{n}</div><div class="lb"><i style="--w:{max(ms / 478 * 100, 1.2):.1f}%;background:{c}"></i></div>'
        f'<div class="lv" style="color:{c}">{ms}<small> ms</small></div></div>' for k, (n, ms, c) in enumerate(lat))
    return f"""<!DOCTYPE html><html lang="{T['html_lang']}"><head><meta charset="utf-8"><style>
*{{box-sizing:border-box;margin:0}}
html,body{{width:1080px;height:1920px;overflow:hidden;background:#04060c;color:#e6edf3;font-family:{T['font']}}}
body{{background:radial-gradient(1200px 900px at 50% 30%,#13213f 0%,#070b16 60%,#04060c 100%)}}
.stars{{position:absolute;inset:0;background-image:radial-gradient(2px 2px at 12% 18%,#fff8,transparent),radial-gradient(2px 2px at 78% 12%,#fff6,transparent),
 radial-gradient(1.5px 1.5px at 40% 40%,#fff5,transparent),radial-gradient(2px 2px at 88% 55%,#fff5,transparent),radial-gradient(1.5px 1.5px at 20% 70%,#fff4,transparent),
 radial-gradient(2px 2px at 60% 80%,#fff4,transparent),radial-gradient(1.5px 1.5px at 8% 45%,#fff5,transparent),radial-gradient(1.5px 1.5px at 66% 28%,#fff6,transparent)}}
#brand{{position:absolute;top:70px;left:70px;font-size:32px;color:#8b949e;letter-spacing:1px}}#brand b{{color:#ffe600}}
#dots{{position:absolute;top:80px;right:70px;display:flex;gap:12px}}#dots i{{width:16px;height:16px;border-radius:50%;background:#30363d}}#dots i.on{{background:#ffe600}}
.sc{{position:absolute;left:0;right:0;top:170px;height:1120px;padding:0 70px;opacity:0;transform:translateY(40px);transition:opacity .45s,transform .45s}}
.sc.on{{opacity:1;transform:none}}
[data-l]{{opacity:0;transform:translateY(30px);transition:opacity .45s,transform .45s;transition-delay:var(--d,0s)}}
[data-l].in{{opacity:1;transform:none}}
.k{{font-size:64px;color:#c9d1d9;font-weight:700}}.h{{font-size:96px;font-weight:900;line-height:1.15;color:#fff}}
.y{{color:#ffe600}}.mega{{font-size:178px;font-weight:900;color:#ffe600;line-height:1;letter-spacing:-2px;text-shadow:0 0 40px #ffe60055}}
.pill{{display:inline-block;margin-top:34px;padding:16px 40px;border-radius:60px;background:#ffe600;color:#111;font-size:60px;font-weight:900}}
.src{{position:absolute;left:70px;right:70px;bottom:0;font-size:26px;color:#8b949e}}
.earth{{position:absolute;left:50%;top:700px;width:300px;height:300px;margin-left:-150px;border-radius:50%;background:radial-gradient(circle at 38% 32%,#5fb0ff,#0b2f66 70%);box-shadow:0 0 80px #2f81f766}}
.ring{{position:absolute;left:50%;top:850px;width:880px;height:300px;margin:-150px 0 0 -440px;border:3px dashed #ffe60088;border-radius:50%}}
.orb{{position:absolute;left:50%;top:850px;width:0;height:0;animation:orb 9s linear infinite}}
.orb i{{position:absolute;left:430px;top:-12px;width:24px;height:24px;border-radius:50%;background:#ffe600;box-shadow:0 0 24px #ffe600}}
@keyframes orb{{from{{transform:scaleY(.34) rotate(0)}}to{{transform:scaleY(.34) rotate(360deg)}}}}
.card{{display:flex;align-items:center;gap:30px;margin-top:34px;padding:34px 40px;border-radius:28px;background:#161b22;border:2px solid #30363d;font-size:68px;font-weight:900}}
.card span{{font-size:76px}}
.tiles{{display:grid;grid-template-columns:1fr 1fr;gap:30px;margin-top:40px}}
.tile{{padding:36px 30px;border-radius:28px;background:#161b22;border:2px solid #30363d;text-align:center}}
.tile b{{display:block;font-size:120px;font-weight:900;color:#ffe600;line-height:1.05}}.tile span{{font-size:44px;color:#c9d1d9}}
.tile.w{{grid-column:1/3}}
.pop{{opacity:0}}.on .pop{{animation:pop .5s forwards}}@keyframes pop{{from{{opacity:0}}to{{opacity:1}}}}
.alt{{display:grid;grid-template-columns:330px 1fr;grid-template-rows:auto auto;column-gap:24px;margin-top:40px}}
.an b{{display:block;font-size:50px;font-weight:900}}.an span{{font-size:40px;color:#c9d1d9}}
.ab{{align-self:center;height:44px;background:#21262d;border-radius:22px;overflow:hidden}}.ab i{{display:block;height:100%;border-radius:22px}}
.av{{grid-column:2;font-size:40px;font-weight:800;color:#e6edf3;margin-top:8px}}
.lat{{display:grid;grid-template-columns:250px 1fr 210px;align-items:center;gap:20px;margin-top:56px}}
.ln{{font-size:44px;font-weight:800}}.lb{{height:54px;background:#21262d;border-radius:27px;overflow:hidden}}
.lb i{{display:block;height:100%;width:0;border-radius:27px}}.on .lb i{{animation:grow 1.1s ease-out forwards;animation-delay:var(--d)}}
.lat .lv{{font-size:62px;font-weight:900;text-align:right}}.lv small{{font-size:34px}}
@keyframes grow{{to{{width:var(--w)}}}}
.count{{font-size:230px;font-weight:900;color:#ff9f43;line-height:1;text-shadow:0 0 50px #ff9f4355}}
.sea{{position:relative;height:430px;margin-top:40px;border-radius:28px;overflow:hidden;background:linear-gradient(#0d3b66,#072a4a 62%,#3b2f22 62%,#2a2118)}}
.sea .bed{{position:absolute;left:0;right:0;top:62%;border-top:4px solid #a8865b}}
.sea .cab{{position:absolute;left:6%;right:6%;top:84%;height:16px;border-radius:8px;background:#ffe600;box-shadow:0 0 20px #ffe600aa}}
.sea .arw{{position:absolute;right:13%;top:62%;height:22%;border-left:5px solid #fff}}
.sea .lbl{{position:absolute;right:15.5%;top:66%;font-size:58px;font-weight:900;color:#fff}}
.sea .t{{position:absolute;left:40px;top:30px;font-size:46px;color:#c9d1d9}}
.qr{{width:470px;height:470px;background:#fff;border-radius:28px;padding:18px;margin:46px auto 0;display:block}}
.center{{text-align:center}}
</style></head><body><div class="stars"></div>
<div id="brand"><b>ATRDC</b> SatDashboard・StoryMap</div><div id="dots">{"<i></i>" * 9}</div>

<section class="sc" id="s0"><div class="center">
 <div class="k" data-l="0">{T['s0k']}</div><div class="h" data-l="0" style="--d:.2s">{T['s0h']}</div>
 <div class="mega" data-l="1" style="margin-top:40px">Taiwan-1</div><div data-l="1" style="--d:.3s"><span class="pill">{T['s0p']}</span></div></div>
 <div class="ring"></div><div class="earth"></div><div class="orb"><i></i></div></section>

<section class="sc" id="s1"><div class="h">{T['s1h']}</div>
 <div class="card" data-l="1"><span>🌐</span>{T['c1']}</div><div class="card" data-l="1" style="--d:.9s"><span>💾</span>{T['c2']}</div>
 <div class="card" data-l="2"><span>🛡️</span>{T['c3']}</div>
 <div class="src">{T['src1']}</div></section>

<section class="sc" id="s2"><div class="k">{T['s2k']}</div><div class="h">{T['s2h']}</div>
 <div class="tiles"><div class="tile" data-l="1"><b>Ka</b><span>{T['band']}</span></div><div class="tile" data-l="1" style="--d:.5s"><b>8<small style="font-size:60px"> Gbps</small></b><span>{T['cap']}</span></div>
 <div class="tile w" data-l="2"><b>100%</b><span>{T['ded']}</span></div></div>
 <div class="src">{T['src2']}</div></section>

<section class="sc" id="s3"><div class="h" style="font-size:80px">{T['s3h']}</div>
 <div class="k" style="font-size:44px;margin-top:14px">{T['s3k']}</div>
 <div style="margin:10px -20px 0">{geo_svg()}</div>
 <div class="src">{T['src3']}</div></section>

<section class="sc" id="s4"><div class="h" data-l="0">{T['s4h']}</div>{alt_rows}
 <div class="src">{T['src4']}</div></section>

<section class="sc" id="s5"><div class="h" style="font-size:84px">{T['s5h']}</div>{lat_rows}
 <div class="src">{T['src5']}</div></section>

<section class="sc" id="s6"><div class="center"><div class="k">{T['s6k']}</div>
 <div class="count" id="cnt" style="margin-top:60px">0</div><div class="h" style="font-size:80px">{T['s6u']}</div>
 <div data-l="1"><span class="pill" style="background:#ff9f43">{T['s6p']}</span></div>
 <div class="k" data-l="1" style="--d:.4s;font-size:44px;margin-top:60px;color:#8b949e">{T['s6n']}</div></div></section>

<section class="sc" id="s7"><div class="h">{T['s7h']}</div>
 <div class="sea" data-l="0"><div class="t">{T['sea']}</div><div class="bed"></div><div class="arw"></div><div class="lbl">≥ 2 m</div><div class="cab"></div></div>
 <div class="tiles" style="grid-template-columns:1fr"><div class="tile" data-l="1"><b>93<small style="font-size:56px">{T['unit']}</small></b><span>{T['bs']}</span></div></div></section>

<section class="sc" id="s8"><div class="center"><div class="h" style="font-size:84px">{T['s8h']}</div>
 <div class="k" style="font-size:44px;margin-top:20px">{T['s8k']}</div>
 <img class="qr" src="{qr_svg(URL)}"><div class="k" style="font-size:40px;margin-top:30px">ATRDC SatDashboard → StoryMap</div></div></section>

<script>
function show(s){{document.querySelectorAll('.sc').forEach((e,i)=>e.classList.toggle('on',i===s));
 document.querySelectorAll('#dots i').forEach((e,i)=>e.classList.toggle('on',i<=s));
 if(s===6){{const el=document.getElementById('cnt'),t0=performance.now();(function f(t){{const p=Math.min((t-t0)/1400,1);
  el.textContent=Math.round(2205*(1-Math.pow(1-p,3))).toLocaleString('en-US');if(p<1)requestAnimationFrame(f);}})(t0);}}}}
function line(s,j){{document.querySelectorAll('#s'+s+' [data-l]').forEach(e=>{{if(+e.dataset.l<=j)e.classList.add('in');}});}}
</script></body></html>"""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lang", choices=["zh", "en"], default="zh")
    ap.add_argument("--voice", default=None, help="預設：中文 推拿、英文 narrator_en_us_m")
    ap.add_argument("--no-check", action="store_true")
    ap.add_argument("--cards-only", action="store_true", help="只輸出 cards.html（預覽版面用）")
    a = ap.parse_args()
    global T, GAP
    T = TXT[a.lang]
    GAP = T.get("gap", GAP)
    a.voice = a.voice or T["voice"]
    LINES_, PRON_ = (LINES, PRON) if a.lang == "zh" else (LINES_EN, PRON_EN)
    tag = f"taiwan1_short_{a.lang}"
    WORK.mkdir(parents=True, exist_ok=True)
    page_file = WORK / f"cards_{a.lang}.html"
    page_file.write_text(html(), encoding="utf-8")
    if a.cards_only:
        print(page_file)
        return
    lines = [ln for s in LINES_ for ln in s]
    cache = WORK / "tts_cache"

    # 1) 逐句 TTS，量長度
    slot = 20
    black = WORK / f"black_{slot * len(lines)}.mp4"
    if not black.exists():
        run_cmd(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"color=c=black:s=360x640:r=10:d={slot * len(lines)}",
                 "-c:v", "libx264", "-pix_fmt", "yuv420p", str(black)])
    rep = narrate(black, [(slot * k, slot * k + slot - 1, t) for k, t in enumerate(lines)], WORK / f"tts_probe_{a.lang}.mp4",
                  voice=a.voice, language=T["tts_lang"], check=not a.no_check, pronounce=PRON_, cache_dir=cache)
    dur = [r["raw_sec"] for r in rep["lines"]]
    est = sum(dur) + GAP * len(lines) + SCENE_PAD * len(LINES_) + 1.5
    print("旁白總長 %.1f s，預估影片 %.1f s" % (sum(dur), est))
    if est > MAX_SEC:
        raise SystemExit(f"預估 {est:.1f} s 超過 {MAX_SEC} s，請縮短旁白")

    # 2) 錄 HTML 字卡：每場景開頭 show()，每句開頭 line()
    from playwright.sync_api import sync_playwright
    timeline = []
    with sync_playwright() as p:
        b = p.chromium.launch(channel="msedge")
        ctx = b.new_context(viewport=VIEW, record_video_dir=str(WORK / "rec"), record_video_size=VIEW, device_scale_factor=1)
        page = ctx.new_page()
        t_page = time.monotonic()
        page.goto(page_file.as_uri())
        page.wait_for_timeout(800)
        t0 = time.monotonic()
        lead = t0 - t_page

        def wait_until(sec):
            rest = sec - (time.monotonic() - t0)
            if rest > 0:
                page.wait_for_timeout(int(rest * 1000))

        t, k = 0.0, 0
        for si, texts in enumerate(LINES_):
            wait_until(t)
            page.evaluate("s => show(s)", si)
            for j, txt in enumerate(texts):
                wait_until(t)
                page.evaluate("a => line(a[0], a[1])", [si, j])
                timeline.append((round(t, 3), dur[k], txt))
                t += dur[k] + GAP
                k += 1
            t += SCENE_PAD
        wait_until(t + 1.0)
        vpath = page.video.path()
        ctx.close()
        b.close()

    raw = WORK / f"screen_{a.lang}.mp4"
    run_cmd(["ffmpeg", "-v", "error", "-y", "-ss", "%.2f" % lead, "-i", str(vpath), "-vf", "fps=30",
             "-c:v", "libx264", "-crf", "18", "-preset", "medium", "-pix_fmt", "yuv420p", str(raw)])

    # 3) 配音＋字幕（字幕在畫面約 72% 高度，字卡內容之下、Shorts 底部介面之上）
    items = []
    for i, (t, d, txt) in enumerate(timeline):
        nxt = timeline[i + 1][0] if i + 1 < len(timeline) else t + d + 1.0
        items.append((t, max(nxt - 0.05, t + d), txt))
    nosub = OUT / f"{tag}_nosub.mp4"
    rep2 = narrate(raw, items, nosub, voice=a.voice, language=T["tts_lang"], pronounce=PRON_, cache_dir=cache)
    srt = OUT / f"{tag}.srt"
    Path(rep2["srt"]).replace(srt)
    final = OUT / f"{tag}.mp4"
    style = (f"FontName={T['sub_font']},FontSize={T['sub_size']},Bold=1,BorderStyle=3,Outline=1.2,Shadow=0,"
             f"BackColour=&H99000000,MarginL=14,MarginR=26,MarginV={T['sub_mv']}")
    run_cmd(["ffmpeg", "-v", "error", "-y", "-i", nosub.name, "-vf", f"subtitles={srt.name}:force_style='{style}'",
             "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", final.name], cwd=str(OUT))
    print("完成：", final, "%.1f s" % rep2["duration"])


if __name__ == "__main__":
    main()
