"""把專書線上版內容 data/book/ 同步到 RUST_SatDashboard/config/maneuver/book/（內嵌進執行檔）。

HF Space 的 Docker 只 sparse checkout RUST_SatDashboard/，所以書稿需在子目錄內留一份。
只複製 book.json、各語言章節 Markdown，以及章節實際引用到的圖片（加封面）；目標目錄先清空再寫入。

用法：py -3.13 RUST_SatDashboard/scripts/sync_book.py
書稿更新流程：docs/book/web/_export_web.py → data/book/ → 本腳本 → cargo build。
"""
from __future__ import annotations

import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "data" / "book"
DST = ROOT / "RUST_SatDashboard" / "config" / "maneuver" / "book"
IMG = re.compile(r"!\[[^\]]*\]\((img/[^)]+)\)")


def main() -> int:
    if not (SRC / "book.json").exists():
        print(f"找不到 {SRC / 'book.json'}", file=sys.stderr)
        return 1
    if DST.exists():
        shutil.rmtree(DST)
    DST.mkdir(parents=True)
    shutil.copy2(SRC / "book.json", DST / "book.json")
    refs = {"img/cover.jpg"}
    n_md = 0
    for sub in ("chapters", "en/chapters", "ja/chapters"):
        d = SRC / sub
        if not d.is_dir():
            continue
        (DST / sub).mkdir(parents=True, exist_ok=True)
        for f in sorted(d.glob("*.md")):
            text = f.read_text(encoding="utf-8")
            refs.update(IMG.findall(text))
            shutil.copy2(f, DST / sub / f.name)
            n_md += 1
    missing, size = [], 0
    for r in sorted(refs):
        p = SRC / r
        if not p.exists():
            missing.append(r)
            continue
        (DST / r).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(p, DST / r)
        size += p.stat().st_size
    print(f"章節 {n_md} 份、圖片 {len(refs) - len(missing)} 張（{size / 1e6:.1f} MB）→ {DST}")
    if missing:
        print("缺圖：" + "、".join(missing), file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
