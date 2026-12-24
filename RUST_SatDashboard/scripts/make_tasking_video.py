# -*- coding: utf-8 -*-
"""「多目標拍攝排程模擬」操作介紹影片（中文配音＋燒錄字幕）。

    py -3.13 scripts/make_tasking_video.py [--base http://127.0.0.1:5094] [--voice 推拿] [--no-check]

先啟動單機版（例：dist\\SatDashboard-arm64.exe --port 5094 --no-browser）。流程：
1. 呼叫 /api/tasking/plan 取得當下數字（預設條件、每天 2 張），填進旁白稿。
2. 本機 Qwen3-TTS（C:\\Github\\Qwen_tools，預設音色「推拿」）逐句合成，量出每句長度（有快取，改一句只重做那一句）。
3. Playwright（Edge）依每句長度操作頁面並錄影：游標移動、黃框標出正在講的區塊。
4. 依實際時間軸合成配音、產生 SRT，再燒錄字幕。
輸出：dist\\video\\tasking_intro_zh.mp4（含字幕）、_nosub.mp4、.srt。
"""
import argparse
import json
import os
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

QWEN_CLIENT = os.environ.get("QWEN_TOOLS_CLIENT", r"C:\Github\Qwen_tools\client")
sys.path.insert(0, QWEN_CLIENT)
from qwen_tools import narrate  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "dist" / "video"
WORK = OUT / "_work"
GAP = 0.35          # 句間停頓（秒）
SCENE_PAD = 0.6     # 場景結尾多停一下
VIEW = {"width": 1600, "height": 900}

CN = "零一二三四五六七八九"


def cn_num(n):
    """0–99 的中文念法"""
    if n < 10:
        return CN[n]
    t, u = divmod(n, 10)
    return ("十" if t == 1 else CN[t] + "十") + (CN[u] if u else "")


def plan(base, body):
    req = urllib.request.Request(base + "/api/tasking/plan", data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=300) as r:
        return json.load(r)


# ── 頁面輔助：游標與黃框（每頁載入時注入）──────────────────────────────────────
INIT_JS = r"""
(() => {
  const css = `.vh{outline:3px solid #ffe600!important;outline-offset:3px;border-radius:6px;box-shadow:0 0 16px rgba(255,230,0,.55)!important}
  #fcur{position:fixed;left:-40px;top:-40px;width:22px;height:22px;z-index:2147483647;pointer-events:none;
        transition:left .65s ease,top .65s ease}
  #fcur svg{filter:drop-shadow(0 1px 2px rgba(0,0,0,.8))}
  #fcur.down::after{content:"";position:absolute;left:-12px;top:-12px;width:24px;height:24px;border-radius:50%;
        border:3px solid #ffe600;animation:fcp .5s ease-out}
  @keyframes fcp{from{transform:scale(.3);opacity:1}to{transform:scale(1.6);opacity:0}}`;
  function setup() {
    if (document.getElementById("fcur")) return;
    const st = document.createElement("style"); st.textContent = css; document.head.appendChild(st);
    const c = document.createElement("div"); c.id = "fcur";
    c.innerHTML = '<svg width="22" height="22" viewBox="0 0 22 22"><path d="M2 1 L2 18 L7 13.5 L10.5 21 L13.5 19.6 L10 12.3 L16.5 12.3 Z" fill="#fff" stroke="#000" stroke-width="1.3"/></svg>';
    document.body.appendChild(c);
  }
  window.__vh = function (sels) {
    setup();
    document.querySelectorAll(".vh").forEach(e => e.classList.remove("vh"));
    (sels || []).forEach(s => document.querySelectorAll(s).forEach(e => e.classList.add("vh")));
  };
  window.__cur = function (x, y, down) {
    setup();
    const c = document.getElementById("fcur");
    c.style.left = x + "px"; c.style.top = y + "px";
    if (down) { c.classList.remove("down"); void c.offsetWidth; c.classList.add("down"); }
  };
  if (document.readyState !== "loading") setup(); else document.addEventListener("DOMContentLoaded", setup);
})();
"""


class Rec:
    def __init__(self, page):
        self.page = page

    def hl(self, *sels):
        self.page.evaluate("s => window.__vh(s)", list(sels))

    def move(self, sel, nth=0):
        loc = self.page.locator(sel).nth(nth)
        loc.scroll_into_view_if_needed()
        b = loc.bounding_box()
        x, y = b["x"] + min(b["width"] / 2, 60), b["y"] + b["height"] / 2
        self.page.evaluate("a => window.__cur(a[0], a[1], false)", [x, y])
        self.page.wait_for_timeout(700)
        return loc, x, y

    def click(self, sel, nth=0):
        loc, x, y = self.move(sel, nth)
        self.page.evaluate("a => window.__cur(a[0], a[1], true)", [x, y])
        loc.click()

    def scroll(self, sel, top):
        self.page.evaluate("a => { const e = a[0] ? document.querySelector(a[0]) : document.scrollingElement;"
                           " e.scrollTo({top: a[1], behavior: 'smooth'}); }", [sel, top])


def scenes(n1, n2, base):
    """(旁白句子列表, 動作)；動作在場景開頭執行。數字取自當下的模擬結果。"""
    s1, s2 = n1["summary"], n2["summary"]
    cov, ports, usable, slots, cov2 = s1["covered"], s1["ports"], s1["usable_slots"], s1["slots"], s2["covered"]

    def a_mission(r):
        r.page.goto(base + "/mission")
        r.page.wait_for_timeout(2500)
        r.move('a[href="/tasking"]')
        r.hl('a[href="/tasking"]')

    def a_open(r):
        r.click('a[href="/tasking"]')
        r.page.wait_for_function("document.querySelectorAll('#sats tr').length===10")
        r.page.wait_for_timeout(1200)
        r.hl("#p-start", "#p-days", "#p-perday", "#p-cloud", "#p-off", "#p-sun")
        r.move("#p-perday")

    def a_sats(r):
        r.hl("table.sats")
        r.move('select[data-tier="40115"]')

    def a_ports(r):
        r.hl("#ports")
        r.move("#ports")

    def a_run(r):
        r.scroll("#side", 0)
        r.page.wait_for_timeout(500)
        r.hl("#btn-run")
        r.click("#btn-run")
        r.page.wait_for_function("document.querySelector('#status').textContent.startsWith('完成')", timeout=120000)

    def a_result(r):
        r.hl("#kpi > div:nth-child(1)", "#legend")
        r.move("#kpi > div:nth-child(1)")

    def a_sched(r):
        r.hl("#tab-body table")
        r.move("#tab-body tr.ck", 3)
        r.scroll("#res", 160)

    def a_slots(r):
        r.scroll("#res", 0)
        r.click('#tabs button[data-t="slots"]')
        r.page.wait_for_timeout(400)
        r.hl("#kpi > div:nth-child(3)", "#tab-body table")

    def a_ports_tab(r):
        r.click('#tabs button[data-t="ports"]')
        r.page.wait_for_timeout(400)
        r.hl()
        name = next(p["name"] for p in n1["ports"] if p["status"] == "conflict")
        row = r.page.locator("#tab-body tr.ck", has_text=name)
        row.scroll_into_view_if_needed()
        b = row.bounding_box()
        r.page.evaluate("a => window.__cur(a[0], a[1], false)", [b["x"] + 60, b["y"] + b["height"] / 2])
        r.page.wait_for_timeout(1800)
        r.page.evaluate("a => window.__cur(a[0], a[1], true)", [b["x"] + 60, b["y"] + b["height"] / 2])
        row.click()

    def a_perday(r):
        r.scroll("#res", 0)
        r.hl("#p-perday")
        r.click("#p-perday")
        r.page.fill("#p-perday", "2")
        r.page.wait_for_timeout(600)
        r.hl("#btn-run")
        r.click("#btn-run")
        r.page.wait_for_function("document.querySelector('#status').textContent.indexOf('" + str(cov2) + " / ') > 0", timeout=120000)
        r.page.click('#tabs button[data-t="sched"]')
        r.hl("#kpi > div:nth-child(1)")

    def a_report(r):
        r.hl("#btn-rep", "#btn-print")
        r.move("#btn-rep")
        with r.page.expect_download() as d:
            r.click("#btn-rep")
        p = WORK / "report.html"
        d.value.save_as(str(p))
        r.page.wait_for_timeout(1500)
        r.page.goto(p.as_uri())
        r.page.wait_for_timeout(800)

    def a_report_scroll(r):
        r.page.wait_for_timeout(2600)            # 先停在報表開頭（結論、排程條件）
        h = r.page.evaluate("document.querySelector('h2:nth-of-type(4)').offsetTop")
        r.scroll(None, h - 20)

    def a_limits(r):
        # 底部加留白，讓「限制與注意事項」停在畫面中段，不被字幕蓋住
        r.page.evaluate("document.body.style.paddingBottom = '360px'")
        h = r.page.evaluate("document.querySelector('.note').getBoundingClientRect().top + scrollY")
        r.scroll(None, h - 300)
        r.page.wait_for_timeout(900)
        r.hl(".note")

    bottleneck = ([f"{slots} 個名額中，只有 {usable} 個當天有通過所有條件的拍攝機會，", "其他名額的過頂不是在夜間，就是雲太多。"]
                  if cov == usable else [f"{slots} 個名額中有 {usable} 個當天有可拍機會，", "但可拍的港口彼此搶同一顆衛星的名額。"])
    sc = [
        (["這是 SatDashboard 單機版 v0.3.8 新增的「多目標拍攝排程模擬」。",
          "它幫你規劃一批地面目標，該由哪顆 Vantor 衛星、在什麼時候拍。",
          "從衛星任務規劃頁上方的連結進入。"], a_mission),
        (["左上角設定期間與條件：預設從明天起 3 天，每顆衛星每天最多拍 1 張，",
          "雲量低於 20%，離天底角 15 度以內，而且目標必須在白天。"], a_open),
        (["下面是 10 顆 Vantor 衛星和價格等級。",
          "解析度越高越貴，WorldView-1 最便宜，WorldView-3 最貴，",
          "可以逐顆調整等級，或取消勾選。"], a_sats),
        ([f"目標清單預設是中國大陸 {ports} 個主要港口，", "每行一個名稱和經緯度，可以直接修改。"], a_ports),
        (["設定好後按下「開始模擬」。",
          "系統會找出每顆衛星對每個港口的過頂，再查詢拍攝時刻的雲量預報。"], a_run),
        ([f"結果出來了：{ports} 個港口排進了 {cov} 個。",
          "地圖上綠色是已排入，橘色是可以拍、但名額不足；",
          "線段連到拍攝時刻的星下點，數字是拍攝順序。"], a_result),
        (["拍攝順序列出每一張的時刻、衛星、離天底角、雲量和估算解析度。",
          "排程會先讓拍到的港口最多，再讓價格等級總和最低。"], a_sched),
        (["衛星名額表看得出瓶頸："] + bottleneck, a_slots),
        (["「各目標狀態」寫出每個港口沒排進的原因；", "點一下港口，地圖就會飛過去並且反白。"], a_ports_tab),
        (["如果把每天張數放寬到 2 張，再算一次，", f"就能排進 {cov2} 個港口。"], a_perday),
        (["最後，可以下載偵照建議報表，或直接列印成 PDF。"], a_report),
        (["報表包含結論與瓶頸說明、排程條件、目標狀態圖、", "建議拍攝順序、衛星名額表，以及未排入的原因。"], a_report_scroll),
        (["提醒：價格等級只依解析度排序，不是實際報價；", "雲量與軌道預報越遠誤差越大，結果僅供規劃參考。"], a_limits),
    ]
    return sc


def pronounce_for(lines):
    """TTS 念法：數字、百分比、英文名稱（字幕不變）"""
    p = {"WorldView-1": "WorldView 一號", "WorldView-3": "WorldView 三號", "SatDashboard": "Sat Dashboard",
         "v0.3.8": "零點三點八版", "20%": "百分之二十", "PDF": "P D F"}
    import re
    for ln in lines:
        for m in re.finditer(r"(\d+) (個|張|顆|度|天)", ln):
            p[m.group(0)] = cn_num(int(m.group(1))) + m.group(2)
    return p


def run_cmd(cmd, cwd=None):
    subprocess.run(cmd, check=True, cwd=cwd)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="http://127.0.0.1:5094")
    ap.add_argument("--voice", default="推拿")
    ap.add_argument("--no-check", action="store_true")
    a = ap.parse_args()
    WORK.mkdir(parents=True, exist_ok=True)

    n1 = plan(a.base, {})
    n2 = plan(a.base, {"per_day": 2})
    sc = scenes(n1, n2, a.base)
    lines = [ln for s, _ in sc for ln in s]
    pron = pronounce_for(lines)
    cache = WORK / "tts_cache"

    # 1) 逐句 TTS，量長度（黑畫面暫存）
    slot = 25
    black = WORK / f"black_{slot * len(lines)}.mp4"
    if not black.exists():
        run_cmd(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"color=c=black:s=640x360:r=10:d={slot * len(lines)}",
                 "-c:v", "libx264", "-pix_fmt", "yuv420p", str(black)])
    rep = narrate(black, [(slot * k, slot * k + slot - 1, t) for k, t in enumerate(lines)], WORK / "tts_probe.mp4",
                  voice=a.voice, language="Chinese", check=not a.no_check, pronounce=pron, cache_dir=cache)
    dur = [r["raw_sec"] for r in rep["lines"]]
    bad = [r for r in rep["lines"] if r.get("match") is not None and r["match"] < 0.85]
    if bad:
        print("⚠ ASR 相似度偏低的句子：", [(r["i"], r["match"]) for r in bad])

    # 2) 錄影
    from playwright.sync_api import sync_playwright
    timeline = []
    with sync_playwright() as p:
        b = p.chromium.launch(channel="msedge")
        ctx = b.new_context(viewport=VIEW, record_video_dir=str(WORK / "rec"), record_video_size=VIEW,
                            accept_downloads=True, device_scale_factor=1)
        ctx.add_init_script(INIT_JS)
        page = ctx.new_page()
        t0 = time.monotonic()
        r = Rec(page)
        k = 0
        for texts, fn in sc:
            t = start = time.monotonic() - t0          # 旁白從場景開頭（動作開始）起念
            fn(r)
            for txt in texts:
                timeline.append((round(t, 3), dur[k], txt))
                t += dur[k] + GAP
                k += 1
            remain = t + SCENE_PAD - (time.monotonic() - t0)
            if remain > 0:
                page.wait_for_timeout(int(remain * 1000))
        page.wait_for_timeout(1000)
        vpath = page.video.path()
        ctx.close()
        b.close()

    # 3) 轉檔 1920×1080
    raw = WORK / "screen.mp4"
    run_cmd(["ffmpeg", "-v", "error", "-y", "-i", str(vpath), "-vf", "scale=1920:1080:flags=lanczos,fps=30",
             "-c:v", "libx264", "-crf", "18", "-preset", "medium", "-pix_fmt", "yuv420p", str(raw)])

    # 4) 配音＋字幕
    items = []
    for i, (t, d, txt) in enumerate(timeline):
        nxt = timeline[i + 1][0] if i + 1 < len(timeline) else t + d + 2
        items.append((t, max(nxt - 0.05, t + d), txt))
    nosub = OUT / "tasking_intro_zh_nosub.mp4"
    rep2 = narrate(raw, items, nosub, voice=a.voice, language="Chinese", pronounce=pron, cache_dir=cache)
    srt = OUT / "tasking_intro_zh.srt"
    Path(rep2["srt"]).replace(srt)
    final = OUT / "tasking_intro_zh.mp4"
    style = "FontName=Microsoft JhengHei,FontSize=15,Bold=1,BorderStyle=3,Outline=1,Shadow=0,BackColour=&H99000000,MarginV=18"
    run_cmd(["ffmpeg", "-v", "error", "-y", "-i", nosub.name, "-vf", f"subtitles={srt.name}:force_style='{style}'",
             "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "copy", final.name], cwd=str(OUT))
    print("完成：", final, "%.1f s" % rep2["duration"])


if __name__ == "__main__":
    main()
