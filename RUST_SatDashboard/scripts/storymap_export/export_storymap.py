"""StoryMap 41 個案例「錄製後重播」匯出器（Python Streamlit → Rust /maneuver/story）。

做法：
1. 先把 fake_streamlit 放進 sys.modules["streamlit"]（所有 st.* 呼叫改為錄成 JSON 節點樹）。
2. 讀 maneuver_app_2026December.py 原始碼，只 exec 到「# ── main ──」之前（函式定義、
   cached loaders、L 字典；不跑側欄／路由）。工作目錄切到 repo 根（DB 以相對路徑開啟）。
3. 對 case 0（landing）與 case 1..41，各以 zh/ja/en 呼叫 render_storymap_caseN()，
   把錄到的樹 zstd 壓縮寫到 config/maneuver/storymap/<case>_<lang>.json.zst，並寫 index.json。

案例內任何例外都不會中止匯出：已錄到的內容保留，最後補一個 export_error 節點（status=partial）。

用法（repo 根目錄或任意處皆可）：
    py -3.13 RUST_SatDashboard/scripts/storymap_export/export_storymap.py            # 全部
    py -3.13 RUST_SatDashboard/scripts/storymap_export/export_storymap.py 3 14 31    # 指定案例
    py -3.13 ... --langs zh                                                         # 指定語言
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import sys
import time
import traceback
from pathlib import Path

HERE = Path(__file__).resolve().parent
CRATE = HERE.parents[1]
REPO = CRATE.parent
APP = REPO / "maneuver_app_2026December.py"
OUT = CRATE / "config" / "maneuver" / "storymap"
LANGS = ("zh", "ja", "en")
N_CASES = 41
# 單一 plotly trace 超過此點數就等距抽樣（避免單檔過大）
MAX_TRACE_POINTS = 6000

sys.path.insert(0, str(HERE))
import fake_streamlit as fake  # noqa: E402


def load_app():
    fake.install()
    src = APP.read_text(encoding="utf-8")
    m = re.search(r"^# ── main ─", src, flags=re.M)
    if not m:
        raise SystemExit("找不到「# ── main ──」分界，無法只載入函式定義")
    code = compile(src[: m.start()], str(APP), "exec")
    ns = {"__name__": "maneuver_app_storymap", "__file__": str(APP), "__builtins__": __builtins__}
    os.chdir(REPO)
    sys.path.insert(0, str(REPO))
    fake.reset_session("zh")
    fake.new_root()
    exec(code, ns)
    _patch_case14(ns)
    return ns


def _patch_case14(ns):
    """匯出時修補：案例十四「檢測成功定義示範圖」在本機全庫即時重算時，示範窗訊號全為 NaN
    （render_case14_success_def_figure 的 ax.set_ylim 因 NaN 拋錯，整個案例後半中斷；
    Streamlit 版同樣會出錯）。此時改用 App 內建的凍結快照（data/benchmark/case14_successdef_*_20260913）。"""
    import numpy as np
    orig = ns["load_case14_success_def_demo_data"]
    live_ok = ns["case14_live_backend_ok"]

    def patched():
        d = orig()
        try:
            bad = d and d.get("live") and not np.isfinite(d["sig_df"]["sig"].to_numpy(dtype=float)).any()
        except Exception:
            bad = False
        if bad:
            print("  [patch] case14 即時示範訊號全為 NaN → 改用凍結快照", flush=True)
            ns["case14_live_backend_ok"] = lambda: False
            try:
                d = getattr(orig, "__wrapped__", orig)()
            finally:
                ns["case14_live_backend_ok"] = live_ok
        return d

    ns["load_case14_success_def_demo_data"] = patched


# ── 後處理 ───────────────────────────────────────────────────────────────────

_YT = re.compile(r"(?:youtu\.be/|youtube\.com/watch\?v=)([A-Za-z0-9_-]{6,})")


def _walk_lists(nodes):
    """依文件順序產生 (list, index, node)。"""
    for i, n in enumerate(nodes):
        yield nodes, i, n
        t = n.get("t")
        if t in ("container", "expander"):
            yield from _walk_lists(n["c"])
        elif t == "columns":
            for c in n["cols"]:
                yield from _walk_lists(c)
        elif t == "tabs":
            for c in n["tabs"]:
                yield from _walk_lists(c)


def fix_local_videos(nodes):
    """本機 mp4（線上版不放檔）→ 改用其後第一個 YouTube 連結。"""
    flat = [n for _, _, n in _walk_lists(nodes)]
    for i, n in enumerate(flat):
        if n.get("t") == "video" and n.get("local"):
            for m in flat[i + 1:]:
                s = m.get("s") if isinstance(m.get("s"), str) else ""
                mm = _YT.search(s)
                if mm:
                    n["src"] = f"https://www.youtube.com/watch?v={mm.group(1)}"
                    n["local"] = False
                    break


def _downsample_trace(tr):
    """等距抽樣過長的 trace（x/y/z/text/customdata/marker.color/size 同步）。"""
    keys = [k for k in ("x", "y", "z", "text", "customdata", "hovertext") if isinstance(tr.get(k), list)]
    if not keys:
        return False
    n = max(len(tr[k]) for k in keys)
    if n <= MAX_TRACE_POINTS:
        return False
    step = -(-n // MAX_TRACE_POINTS)
    idx = list(range(0, n, step))
    if idx[-1] != n - 1:
        idx.append(n - 1)
    for k in keys:
        if len(tr[k]) == n:
            tr[k] = [tr[k][i] for i in idx]
    mk = tr.get("marker")
    if isinstance(mk, dict):
        for k in ("color", "size", "symbol"):
            if isinstance(mk.get(k), list) and len(mk[k]) == n:
                mk[k] = [mk[k][i] for i in idx]
    return True


def shrink_plots(nodes):
    """bdata（base64 typed array）過大時解成 list 再抽樣；回傳被抽樣的 trace 數。"""
    import base64
    import numpy as np
    cnt = 0
    for _, _, n in _walk_lists(nodes):
        if n.get("t") != "plotly":
            continue
        for tr in n["fig"].get("data", []):
            for k in ("x", "y", "z", "customdata", "text"):
                v = tr.get(k)
                if isinstance(v, dict) and "bdata" in v:
                    arr = np.frombuffer(base64.b64decode(v["bdata"]), dtype=np.dtype(v["dtype"]))
                    if "shape" in v:
                        shp = [int(s) for s in str(v["shape"]).split(",")]
                        arr = arr.reshape(shp)
                    if arr.ndim == 1 and arr.size > MAX_TRACE_POINTS:
                        tr[k] = arr.tolist()
            mk = tr.get("marker")
            if isinstance(mk, dict):
                for k in ("color", "size"):
                    v = mk.get(k)
                    if isinstance(v, dict) and "bdata" in v:
                        arr = np.frombuffer(base64.b64decode(v["bdata"]), dtype=np.dtype(v["dtype"]))
                        if arr.ndim == 1 and arr.size > MAX_TRACE_POINTS:
                            mk[k] = arr.tolist()
            if _downsample_trace(tr):
                tr.setdefault("meta", {})
                cnt += 1
    return cnt


def strip_templates(nodes):
    """移除 layout.template（Streamlit 版本來就以自身主題覆寫；前端改套深色預設）。"""
    for _, _, n in _walk_lists(nodes):
        if n.get("t") == "plotly":
            n["fig"].get("layout", {}).pop("template", None)
            for fr in n["fig"].get("frames", []) or []:
                if isinstance(fr.get("layout"), dict):
                    fr["layout"].pop("template", None)


_TS0 = re.compile(r'"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)\.\d+"')   # 時間字串截到秒（圖表用，省體積）


def count_nodes(nodes):
    c = {}
    for _, _, n in _walk_lists(nodes):
        c[n["t"]] = c.get(n["t"], 0) + 1
    return c


# ── 主程式 ───────────────────────────────────────────────────────────────────

def render(ns, case, lang):
    fake.reset_session(lang)
    root = fake.new_root()
    status, err = "ok", None
    t0 = time.time()
    fn = ns["render_storymap_landing"] if case == 0 else ns[f"render_storymap_case{case}"]
    try:
        fn()
    except fake.StopRender:
        pass
    except Exception as e:  # 已錄的內容保留，補一個錯誤節點
        tb = traceback.extract_tb(e.__traceback__)
        app_frames = [f for f in tb if f.filename == str(APP)]
        where = f"line {app_frames[-1].lineno} in {app_frames[-1].name}" if app_frames else ""
        err = f"{type(e).__name__}: {e}"[:600]
        root.children.append({"t": "export_error", "where": where, "msg": err})
        status = "partial"
    nodes = root.children
    fix_local_videos(nodes)
    strip_templates(nodes)
    ns_down = shrink_plots(nodes)
    return nodes, status, err, ns_down, time.time() - t0


def main():
    import zstandard as zstd

    ap = argparse.ArgumentParser()
    ap.add_argument("cases", nargs="*", type=int, help="案例編號（0=landing；省略＝全部）")
    ap.add_argument("--langs", default=",".join(LANGS))
    a = ap.parse_args()
    cases = a.cases or list(range(0, N_CASES + 1))
    langs = [x for x in a.langs.split(",") if x]

    OUT.mkdir(parents=True, exist_ok=True)
    ns = load_app()
    L = ns["L"]
    cctx = zstd.ZstdCompressor(level=19)

    idx_path = OUT / "index.json"
    index = json.loads(idx_path.read_text(encoding="utf-8")) if idx_path.exists() else {"cases": []}
    by_case = {c["case"]: c for c in index.get("cases", [])}

    for case in cases:
        ent = by_case.get(case) or {"case": case}
        if case == 0:
            ent["title"] = {lg: L["storymap_landing_title"].get(lg, "") for lg in LANGS}
            ent["subtitle"] = {lg: L["storymap_landing_sub"].get(lg, "") for lg in LANGS}
        else:
            ent["title"] = {lg: L.get(f"storymap_case{case}_card_title", {}).get(lg, f"Case {case}") for lg in LANGS}
            ent["subtitle"] = {lg: L.get(f"storymap_case{case}_card_desc", {}).get(lg, "") for lg in LANGS}
        ent.setdefault("langs", {})
        for lang in langs:
            nodes, status, err, nd, secs = render(ns, case, lang)
            doc = {"case": case, "lang": lang, "exported": dt.date.today().isoformat(), "nodes": nodes}
            raw = json.dumps(doc, ensure_ascii=False, separators=(",", ":"), allow_nan=False,
                             default=str)
            raw = _TS0.sub(r'"\1"', raw).encode("utf-8")   # plotly 時間字串去掉小數秒
            comp = cctx.compress(raw)
            (OUT / f"{case}_{lang}.json.zst").write_bytes(comp)
            ent["langs"][lang] = {"status": status, "error": err, "raw": len(raw), "zst": len(comp),
                                  "downsampled_traces": nd, "nodes": count_nodes(nodes)}
            print(f"case {case:2d} {lang}: {status:7s} {len(raw)/1e3:8.0f} kB → {len(comp)/1e3:7.0f} kB"
                  f"  {secs:5.1f}s" + (f"  ⚠ {err}" if err else "") + (f"  (抽樣 {nd})" if nd else ""),
                  flush=True)
        by_case[case] = ent

    index = {"exported": dt.date.today().isoformat(),
             "source": APP.name,
             "cases": [by_case[k] for k in sorted(by_case)]}
    idx_path.write_text(json.dumps(index, ensure_ascii=False, indent=1), encoding="utf-8")
    tot = sum(v["zst"] for c in index["cases"] for v in c["langs"].values())
    print(f"總壓縮大小 {tot/1e6:.2f} MB，index → {idx_path}")


if __name__ == "__main__":
    main()
