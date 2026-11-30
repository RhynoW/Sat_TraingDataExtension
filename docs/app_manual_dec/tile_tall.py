"""把窄長截圖（側欄門檻分組）切成多欄並排，切點選在整列同色的空白處，避免切到元件。"""
import sys
from pathlib import Path

from PIL import Image


def tile(path: Path, cols: int = 3, gap: int = 24) -> None:
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()

    def blank(y):
        c = px[w // 2, y]
        return all(px[x, y] == c for x in range(0, w, 4))

    cuts = [0]
    for k in range(1, cols):
        target = h * k // cols
        y = next((target + d * s for d in range(0, h // 4) for s in (1, -1)
                  if 0 < target + d * s < h and blank(target + d * s)), target)
        cuts.append(y)
    cuts.append(h)
    parts = [im.crop((0, cuts[i], w, cuts[i + 1])) for i in range(cols)]
    H = max(p.size[1] for p in parts)
    bg = px[w // 2, 0]
    out = Image.new("RGB", (w * cols + gap * (cols - 1), H), bg)
    for i, p in enumerate(parts):
        out.paste(p, (i * (w + gap), 0))
    out.save(path)
    print(f"tiled {path.name}: {w}x{h} → {out.size[0]}x{out.size[1]}（切點 {cuts[1:-1]}）")


if __name__ == "__main__":
    tile(Path(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 3)
