# -*- coding: utf-8 -*-
"""StoryMap「Taiwan-1 與高、中、低軌衛星備援」YouTube Shorts（直式 1080×1920、60 秒內、配音＋燒錄字幕）。

    py -3.13 scripts/make_taiwan1_short.py [--base http://127.0.0.1:5094] [--voice 推拿] [--no-check]

先啟動單機版（例：dist\\SatDashboard-arm64.exe --port 5094 --no-browser）與 Qwen_tools gateway（:8100）。
流程同 make_tasking_video.py：逐句 TTS 量長度 → Playwright 直式錄影（每場景捲到對應章節、黃框標示）
→ 放大到 1080×1920 → 依實際時間軸配音、產生 SRT、燒錄字幕（位置避開 Shorts 底部與右側介面）。
輸出：dist\\video\\taiwan1_short_zh.mp4（含字幕）、_nosub.mp4、.srt。
"""
import argparse
import time
from pathlib import Path

from make_tasking_video import INIT_JS, Rec, narrate, run_cmd

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "dist" / "video"
WORK = OUT / "_work_taiwan1"
STORY = "/story/taiwan1-multi-orbit-resilience"
VIEW = {"width": 720, "height": 1280}
GAP = 0.25
SCENE_PAD = 0.3
MAX_SEC = 59.0

PRON = {
    "Taiwan-1": "Taiwan one", "Astranis": "Astranis", "Ka 頻段": "K A 頻段", "8 Gbps": "八 G B P S",
    "MicroGEO": "Micro G E O", "SES": "S E S", "2,205 台": "兩千兩百零五台", "2 公尺": "兩公尺",
    "8 毫秒": "八毫秒", "478 毫秒": "四百七十八毫秒", "ATRDC": "A T R D C", "SatDashboard": "Sat Dashboard",
}


def goto(r, anchor, hl=None, jump=False):
    """捲到章節；jump=True 直接跳過去（距離長時避免畫面中途閃過其他章節）"""
    r.page.evaluate("a => document.getElementById(a[0]).scrollIntoView({behavior: a[1], block: 'start'})",
                    [anchor, "instant" if jump else "smooth"])
    r.page.wait_for_timeout(300 if jump else 900)
    r.hl(*(hl or ["#" + anchor]))


def scenes(base):
    def a_top(r):
        r.hl(".hero-in h2")

    def a_missions(r):
        goto(r, "missions")

    def a_spec(r):
        goto(r, "taiwan1-spec")

    def a_microgeo(r):
        goto(r, "pos-microgeo", ["#pos-microgeo canvas"])

    def a_orbits(r):
        goto(r, "orbits", ["#orbits table"])

    def a_latency(r):
        r.hl("#orbits td:nth-child(4)")

    def a_leo(r):
        goto(r, "pos-amazon-leo", ["#pos-amazon-leo canvas"])

    def a_cable(r):
        goto(r, "missions", ["#missions tr:has(td):nth-child(-n+3)"], jump=True)

    def a_end(r):
        r.page.evaluate("window.scrollTo({top: 0, behavior: 'instant'})")
        r.page.wait_for_timeout(300)
        r.hl(".hero-in h2")

    return [
        (["台灣第一顆專屬同步通訊衛星", "名叫 Taiwan-1，明年下半年上線"], a_top),
        (["數發部的三大任務：", "網路不能中斷、資料不能丟失、", "系統不能被駭"], a_missions),
        (["Taiwan-1 由中華電信與 Astranis 合作", "Ka 頻段、約 8 Gbps", "整顆衛星頻寬專屬台灣"], a_spec),
        (["它還沒發射，同型 MicroGEO 已在軌"], a_microgeo),
        (["高、中、低軌一起備援：", "SES 中軌、OneWeb 與 Amazon Leo 低軌"], a_orbits),
        (["延遲下限從往返 8 毫秒到 478 毫秒"], a_latency),
        (["Amazon Leo 終端 2,205 台", "明年第二季起陸續服務"], a_leo),
        (["再加上海纜深埋 2 公尺", "高抗災基地台，讓通訊不中斷"], a_cable),
        (["完整互動故事在 ATRDC SatDashboard"], a_end),
    ]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="http://127.0.0.1:5094")
    ap.add_argument("--voice", default="推拿")
    ap.add_argument("--no-check", action="store_true")
    a = ap.parse_args()
    WORK.mkdir(parents=True, exist_ok=True)
    sc = scenes(a.base)
    lines = [ln for s, _ in sc for ln in s]
    cache = WORK / "tts_cache"

    # 1) 逐句 TTS，量長度
    slot = 20
    black = WORK / f"black_{slot * len(lines)}.mp4"
    if not black.exists():
        run_cmd(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"color=c=black:s=360x640:r=10:d={slot * len(lines)}",
                 "-c:v", "libx264", "-pix_fmt", "yuv420p", str(black)])
    rep = narrate(black, [(slot * k, slot * k + slot - 1, t) for k, t in enumerate(lines)], WORK / "tts_probe.mp4",
                  voice=a.voice, language="Chinese", check=not a.no_check, pronounce=PRON, cache_dir=cache)
    dur = [r["raw_sec"] for r in rep["lines"]]
    est = sum(dur) + GAP * len(lines) + SCENE_PAD * len(sc) + 1.5
    print("旁白總長 %.1f s，預估影片 %.1f s" % (sum(dur), est))
    if est > MAX_SEC:
        raise SystemExit(f"預估 {est:.1f} s 超過 {MAX_SEC} s，請縮短旁白")
    bad = [(r["i"], r["match"]) for r in rep["lines"] if r.get("match") is not None and r["match"] < 0.85]
    if bad:
        print("⚠ ASR 相似度偏低的句子：", bad)

    # 2) 直式錄影
    from playwright.sync_api import sync_playwright
    timeline = []
    with sync_playwright() as p:
        b = p.chromium.launch(channel="msedge")
        ctx = b.new_context(viewport=VIEW, record_video_dir=str(WORK / "rec"), record_video_size=VIEW, device_scale_factor=1)
        ctx.add_init_script(INIT_JS)
        page = ctx.new_page()
        t_page = time.monotonic()
        page.goto(a.base + STORY)               # 先載入完成，片頭不留空白頁
        page.wait_for_timeout(3000)
        t0 = time.monotonic()
        lead = t0 - t_page
        r = Rec(page)
        k = 0
        for texts, fn in sc:
            t = time.monotonic() - t0
            fn(r)
            for txt in texts:
                timeline.append((round(t, 3), dur[k], txt))
                t += dur[k] + GAP
                k += 1
            remain = t + SCENE_PAD - (time.monotonic() - t0)
            if remain > 0:
                page.wait_for_timeout(int(remain * 1000))
        page.wait_for_timeout(800)
        vpath = page.video.path()
        ctx.close()
        b.close()

    # 3) 剪掉頁面載入時間、放大到 1080×1920
    raw = WORK / "screen.mp4"
    run_cmd(["ffmpeg", "-v", "error", "-y", "-ss", "%.2f" % lead, "-i", str(vpath), "-vf", "scale=1080:1920:flags=lanczos,fps=30",
             "-c:v", "libx264", "-crf", "18", "-preset", "medium", "-pix_fmt", "yuv420p", str(raw)])

    # 4) 配音＋字幕（字幕在畫面約 65% 高度，避開 Shorts 底部標題列與右側按鈕）
    items = []
    for i, (t, d, txt) in enumerate(timeline):
        nxt = timeline[i + 1][0] if i + 1 < len(timeline) else t + d + 1.5
        items.append((t, max(nxt - 0.05, t + d), txt))
    nosub = OUT / "taiwan1_short_zh_nosub.mp4"
    rep2 = narrate(raw, items, nosub, voice=a.voice, language="Chinese", pronounce=PRON, cache_dir=cache)
    srt = OUT / "taiwan1_short_zh.srt"
    Path(rep2["srt"]).replace(srt)
    final = OUT / "taiwan1_short_zh.mp4"
    style = ("FontName=Microsoft JhengHei,FontSize=12,Bold=1,BorderStyle=3,Outline=1.2,Shadow=0,"
             "BackColour=&H99000000,MarginL=14,MarginR=26,MarginV=100")
    run_cmd(["ffmpeg", "-v", "error", "-y", "-i", nosub.name, "-vf", f"subtitles={srt.name}:force_style='{style}'",
             "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", final.name], cwd=str(OUT))
    print("完成：", final, "%.1f s" % rep2["duration"])


if __name__ == "__main__":
    main()
