"""組裝 App 操作手冊影片：場景截圖＋edge-tts 旁白＋依實際音長對時字幕。"""
import shutil
import subprocess
import sys
import textwrap
import time
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

D = Path(__file__).parent
SHOTS = D / "shots"
WORK = D / ("work" if (len(sys.argv) < 2 or "HsiaoChen" in sys.argv[1]) else f"work_{sys.argv[1]}")
WORK.mkdir(exist_ok=True)
FF, FP = shutil.which("ffmpeg"), shutil.which("ffprobe")
EDGE = shutil.which("edge-tts")
VOICE = sys.argv[1] if len(sys.argv) > 1 else "zh-TW-HsiaoChenNeural"
RATE = sys.argv[2] if len(sys.argv) > 2 else "+4%"
FALLBACK = sys.argv[3] if len(sys.argv) > 3 else "zh-TW-HsiaoChenNeural"
GAP, TAIL, HEAD = 0.35, 0.8, 0.4
FONT = "C:/Windows/Fonts/msjhbd.ttc"
FONT_R = "C:/Windows/Fonts/msjh.ttc"


def run(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode:
        sys.exit("FAIL " + " ".join(map(str, cmd[:6])) + "\n" + r.stderr[-1500:])
    return r.stdout


def dur(p):
    return float(run([FP, "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(p)]).strip())


def ts(sec):
    ms = int(round(sec * 1000)); h, ms = divmod(ms, 3600000); m, ms = divmod(ms, 60000); s, ms = divmod(ms, 1000)
    return f"{h:02d}:{m:02d}:{s:02d},{ms:03d}"


def card(path, title, sub, foot):
    im = Image.new("RGB", (1920, 1080), (16, 37, 66))
    dr = ImageDraw.Draw(im)
    f1, f2, f3 = ImageFont.truetype(FONT, 92), ImageFont.truetype(FONT_R, 48), ImageFont.truetype(FONT_R, 34)
    for txt, f, y, col in [(title, f1, 360, (255, 255, 255)), (sub, f2, 500, (255, 196, 120)), (foot, f3, 720, (190, 205, 225))]:
        w = dr.textlength(txt, font=f)
        dr.text(((1920 - w) / 2, y), txt, font=f, fill=col)
    im.save(path)


def parse():
    scenes, cur = [], None
    for ln in (D / "narration.txt").read_text(encoding="utf-8").splitlines():
        ln = ln.strip()
        if ln.startswith("# S:"):
            cur = {"id": ln[4:].strip(), "lines": []}; scenes.append(cur)
        elif ln and not ln.startswith("#"):
            cur["lines"].append(ln)
    return scenes


def wrap(t, n=28):
    if len(t) <= n:
        return t
    # 優先在標點處斷行
    mid = len(t) // 2
    cands = [i for i, c in enumerate(t) if c in "，；：、。" and abs(i - mid) < 12]
    if cands:
        i = min(cands, key=lambda i: abs(i - mid)) + 1
        return t[:i] + "\n" + t[i:]
    return "\n".join(textwrap.wrap(t, (len(t) + 1) // 2))


def main():
    card(SHOTS / "s01_title.png", "機動偵測儀表板　操作手冊", "影片版｜2026 年 11 月（報表 R7）",
         "rhynowu-maneuver-detection-i18n.hf.space")
    card(SHOTS / "s21_end.png", "候選事件 ≠ 已確認機動", "證據等級＝複核優先順序，最後由分析人員確認",
         "機動偵測儀表板　操作手冊（影片版）")
    scenes = parse()
    silence = WORK / "gap.wav"
    run([FF, "-y", "-f", "lavfi", "-i", "anullsrc=r=24000:cl=mono", "-t", "10", str(silence)])
    t, srt, clips, n = 0.0, [], [], 0
    for k, sc in enumerate(scenes):
        parts, st = [], t + HEAD
        parts.append(("sil", HEAD))
        for j, line in enumerate(sc["lines"]):
            mp3 = WORK / f"{sc['id']}_{j}.mp3"
            tx = mp3.with_suffix(".txt")
            if not (mp3.exists() and mp3.stat().st_size > 1000 and tx.exists() and tx.read_text(encoding="utf-8") == line):
                for attempt in range(40):
                    # 主語音連續 3 次失敗時改用備援語音（2026-11-27：雲哲語音服務暫時不穩，改以曉臻補上）
                    v = VOICE if attempt < 3 else FALLBACK
                    r = subprocess.run([EDGE, "--voice", v, f"--rate={RATE}", "--text", line, "--write-media", str(mp3)],
                                       capture_output=True, text=True, encoding="utf-8", errors="replace")
                    if r.returncode == 0 and mp3.exists() and mp3.stat().st_size > 1000:
                        if v != VOICE:
                            print("  改用備援語音", v, "：", line, flush=True)
                        break
                    print("  TTS 重試", attempt + 1, line[:16], flush=True); time.sleep(5 if attempt < 3 else 15)
                else:
                    sys.exit("TTS 失敗：" + line)
                tx.write_text(line, encoding="utf-8")
            d = dur(mp3)
            n += 1
            srt.append(f"{n}\n{ts(st)} --> {ts(st + d)}\n{wrap(line)}\n")
            parts.append(("seg", mp3))
            st += d
            if j < len(sc["lines"]) - 1:
                parts.append(("sil", GAP)); st += GAP
        parts.append(("sil", TAIL)); st += TAIL
        scene_len = st - t
        # 場景音訊
        inputs, filt = [], []
        for i, (kind, v) in enumerate(parts):
            if kind == "sil":
                inputs += ["-t", f"{v:.3f}", "-i", str(silence)]
            else:
                inputs += ["-i", str(v)]
            filt.append(f"[{i}:a]aresample=24000,aformat=channel_layouts=mono[a{i}]")
        cat = "".join(f"[a{i}]" for i in range(len(parts)))
        aud = WORK / f"{sc['id']}.wav"
        run([FF, "-y", *inputs, "-filter_complex", ";".join(filt) + f";{cat}concat=n={len(parts)}:v=0:a=1[o]",
             "-map", "[o]", str(aud)])
        real = dur(aud)
        # 場景影片（靜態畫面＋淡入淡出）
        img = SHOTS / f"{sc['id']}.png"
        clip = WORK / f"{sc['id']}.mp4"
        fo = max(real - 0.3, 0)
        run([FF, "-y", "-loop", "1", "-framerate", "30", "-i", str(img), "-i", str(aud),
             "-vf", f"scale=1600:900:flags=lanczos,pad=1920:1080:160:0:color=0x0B1B31,format=yuv420p,fade=t=in:st=0:d=0.3,fade=t=out:st={fo:.3f}:d=0.3",
             "-c:v", "libx264", "-preset", "medium", "-crf", "20", "-tune", "stillimage",
             "-c:a", "aac", "-b:a", "128k", "-ar", "48000", "-t", f"{real:.3f}", str(clip)])
        clips.append(clip)
        t += real
        print(f"{sc['id']:14s} {real:5.1f}s  累計 {t:6.1f}s")
    (WORK / "list.txt").write_text("".join(f"file '{c.name}'\n" for c in clips), encoding="utf-8")
    raw = WORK / "raw.mp4"
    run([FF, "-y", "-f", "concat", "-safe", "0", "-i", str(WORK / "list.txt"), "-c", "copy", str(raw)])
    (WORK / "sub.srt").write_text("\n".join(srt), encoding="utf-8")
    style = ("FontName=Microsoft JhengHei,FontSize=13,Bold=1,PrimaryColour=&H00FFFFFF,BorderStyle=1,"
             "OutlineColour=&H00311B0B,Outline=1,Shadow=0,MarginV=9")
    out = D / ("out.mp4" if WORK.name == "work" else f"out_{VOICE}.mp4")
    subprocess.run([FF, "-y", "-i", "raw.mp4", "-vf", f"subtitles=sub.srt:force_style='{style}'",
                    "-c:v", "libx264", "-preset", "medium", "-crf", "20", "-c:a", "copy", str(out)],
                   cwd=WORK, check=True, capture_output=True)
    print("done", out, f"{dur(out):.1f}s")


if __name__ == "__main__":
    main()
