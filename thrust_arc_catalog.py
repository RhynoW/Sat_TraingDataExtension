#!/usr/bin/env python3
"""
thrust_arc_catalog.py — 規模化推力弧型錄：逐分鐘 MEME 才有的「時間結構」
========================================================================
承 P1 負面結果之結論——時間結構在 8h TLE 被抹平、無助於偵測；但在**逐分鐘 MEME
檔**上，一次機動是有豐富形態的推力弧。

⚠ 2026-08 修訂：形態分型門檻（n_arcs >= 5 且 dur_h >= 3）是在**修正前**的
微弧數上調的，當時 n_arcs 被 J2 2/rev 假訊號灌水（單顆數百至數千條）。
修正後微弧數降一至兩個量級，此門檻已不合用，須依全庫實測分布重訂。本腳本自 data/raw 的逐分鐘 MEME 檔，規模化
萃取每次「機動作業（campaign）」的形態特徵，並據以分型（連續電推 vs 脈衝式），
展示 8h TLE 看不到、唯高解析度可得的資訊。

每個 campaign 之形態特徵（由 burn_arc_profiler 之弧剖面聚合而得）：
  dur_h        作業總時長（電推長達數小時–數日，脈衝式短）
  n_arcs       逐軌微點火段數（電推 phasing 動輒數十–數百；脈衝式個位數）
  peak_da_km   最強單步半長軸變化
  dv_ms        換算 ΔV（(Δa/2)·n）
  seg_per_h    微點火節奏（n_arcs / dur_h）

輸出：data/benchmark/thrust_arc_catalog_{date}.csv、主控台統計＋分型。
用法：python thrust_arc_catalog.py [--max-sats N] [--max-files M]
"""
from __future__ import annotations

import argparse
import sys
from datetime import datetime, timezone
from pathlib import Path

try:
    sys.stdout.reconfigure(encoding="utf-8")
except Exception:
    pass

import numpy as np
import pandas as pd

from burn_arc_profiler import (RAW_DIR, parse_ephemeris_file, osculating_sma,
                               profile_arcs, profile_file, arcs_detail,
                               merge_file_arcs)


def catalog_sat(sat: str, max_files: int | None):
    """回傳 (campaign 表, 微弧明細表)。明細是推力弧庫的基本單元，含起點相位。"""
    d = RAW_DIR / sat
    files = sorted(d.glob("*.txt"))
    if max_files:
        files = files[:max_files]
    per_file = {}
    for f in files:
        try:
            arcs = profile_file(f, sat)
            if not arcs.empty:
                per_file[f.name] = arcs
        except Exception:
            continue
    detail = arcs_detail(per_file)
    if not detail.empty:
        detail = detail.copy()
        detail.insert(0, "sat", sat)
    camps = merge_file_arcs(per_file)
    if camps.empty:
        return camps, detail
    camps["sat"] = sat
    camps["dur_h"] = ((camps["t_end"] - camps["t_start"]).dt.total_seconds() / 3600).round(2)
    camps["peak_da_km"] = camps["peak_da"].abs().round(3)
    a_ref = 6928.0  # ~550 km Starlink；僅供 ΔV 量級換算
    n = np.sqrt(398600.4418 / a_ref ** 3)
    camps["dv_ms"] = (camps["peak_da_km"] / 2 * n * 1000).round(4)
    camps["seg_per_h"] = (camps["n_arcs"] / camps["dur_h"].clip(lower=0.1)).round(2)
    return camps[["sat", "t_start", "t_end", "dur_h", "n_arcs",
                  "peak_da_km", "dv_ms", "seg_per_h"]], detail


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--max-sats", type=int, default=25)
    ap.add_argument("--max-files", type=int, default=None)
    args = ap.parse_args()

    sats = sorted(p.name for p in RAW_DIR.iterdir() if p.is_dir())[: args.max_sats]
    print(f"掃描 {len(sats)} 顆星之逐分鐘 MEME 檔（推力弧剖面）…", flush=True)

    date = datetime.now(timezone.utc).strftime("%Y%m%d")
    out_dir = Path("data/benchmark")
    out_dir.mkdir(parents=True, exist_ok=True)
    ck_c = out_dir / f"thrust_arc_catalog_{date}.partial.csv"
    ck_d = out_dir / f"thrust_arc_detail_{date}.partial.csv"

    all_camps, all_detail = [], []
    for k, sat in enumerate(sats, 1):
        c, det = catalog_sat(sat, args.max_files)
        if not c.empty:
            all_camps.append(c)
        if not det.empty:
            all_detail.append(det)
        if k % 5 == 0:
            nc = sum(len(x) for x in all_camps)
            nd = sum(len(x) for x in all_detail)
            print(f"  {k}/{len(sats)} 顆 … 累計 {nc} 個機動作業、{nd} 條微弧", flush=True)
        # 檢查點：全庫跑數小時，中斷不該全部重來
        if k % 25 == 0:
            if all_camps:
                pd.concat(all_camps, ignore_index=True).to_csv(ck_c, index=False, encoding="utf-8-sig")
            if all_detail:
                pd.concat(all_detail, ignore_index=True).to_csv(ck_d, index=False, encoding="utf-8-sig")
            print(f"  [檢查點] 已寫入 {ck_c.name} / {ck_d.name}", flush=True)

    if not all_camps:
        print("無機動作業偵出"); return
    cat = pd.concat(all_camps, ignore_index=True)
    detail = pd.concat(all_detail, ignore_index=True) if all_detail else pd.DataFrame()
    nsat = cat["sat"].nunique()

    print("\n" + "=" * 74)
    print(f"推力弧型錄：{nsat} 顆星、{len(cat)} 個機動作業（逐分鐘 MEME）")
    print("=" * 74)

    def q(col):
        v = cat[col]
        return f"中位 {v.median():.2f}｜IQR {v.quantile(.25):.2f}–{v.quantile(.75):.2f}｜max {v.max():.2f}"
    print(f"  作業時長 dur_h    : {q('dur_h')}")
    print(f"  微點火段數 n_arcs : {q('n_arcs')}")
    print(f"  峰值單步 peak_da_km: {q('peak_da_km')}")
    print(f"  ΔV(m/s)          : {q('dv_ms')}")
    print(f"  微點火節奏 seg_per_h: {q('seg_per_h')}")

    # ── 形態分型（規則式；電推連續 vs 脈衝式 vs 短微調）──
    # 形態分型門檻（2026-08 重訂）
    #
    # 舊規則為「n_arcs>=5 且 dur_h>=3 → 連續電推；peak_da>=2km 且 dur_h<3 → 脈衝式」。
    # 該門檻取自被 J2 2/rev 假訊號灌水的段數，修正後套用於全庫的結果是
    # **「脈衝式變軌」判出 0 個**（35,450 個作業中掛零），該類別實質失效。
    # 根因：真實大型變軌是電推，dur_h 中位 26.9 h，不可能 < 3 h ——
    # 「短而單步大」的脈衝式化學推進型態在 Starlink 上本來就不存在。
    #
    # 重訂後改以**量級**為主軸，三類皆有實質母體（全庫實測）：
    #   大型變軌   peak_da >= 1 km            262 個(0.7%)，130 顆星，dur 26.9h、11 段
    #   多段站位保持 n_arcs>=5 且 dur_h>=3h   6,931 個(19.6%)，dur 8.4h、7 段
    #   短微調     其餘                      28,257 個(79.7%)，dur 1.3h、2 段
    def typ(r):
        if r["peak_da_km"] >= 1.0:
            return "大型變軌（升/降軌，連續電推）"
        if r["n_arcs"] >= 5 and r["dur_h"] >= 3:
            return "多段站位保持"
        return "短微調"
    cat["morph"] = cat.apply(typ, axis=1)
    print("\n  機動作業形態分型（規則式）：")
    for m, g in cat.groupby("morph"):
        print(f"    {m:<26} {len(g):>5} 個（{100*len(g)/len(cat):>4.1f}%）"
              f"｜中位 dur {g['dur_h'].median():.1f}h、段數 {g['n_arcs'].median():.0f}、"
              f"ΔV {g['dv_ms'].median():.3f}")

    print("\n  判讀：這五個形態特徵在 8h TLE 上完全不可得（一次機動只剩單一階躍）；")
    print("        逐分鐘 MEME 揭露電推「逐軌分段點火」的微結構，可支援機動『型態』分類。")

    outp = out_dir / f"thrust_arc_catalog_{date}.csv"
    outd = out_dir / f"thrust_arc_detail_{date}.csv"
    cat.to_csv(outp, index=False, encoding="utf-8-sig")
    if not detail.empty:
        detail.to_csv(outd, index=False, encoding="utf-8-sig")
        print()
        print(f"推力弧明細：{len(detail)} 條微弧、{detail['sat'].nunique()} 顆星（差分 %d 個軌道圈）" % __import__("burn_arc_profiler").ARC_LAG_ORBITS + "")
        print(f"  單弧時長 dur_h：中位 {detail['dur_h'].median():.2f}｜max {detail['dur_h'].max():.2f}")
        print(f"  單弧 |Δa| km  ：中位 {detail['da_km'].abs().median():.3f}｜max {detail['da_km'].abs().max():.3f}")
        print(f"  起點緯度幅角 u：中位 {detail['u_deg'].median():.1f}度")
    ck_c.unlink(missing_ok=True)
    ck_d.unlink(missing_ok=True)
    print()
    print(f"輸出 → {outp}")
    if not detail.empty:
        print(f"     → {outd}")


if __name__ == "__main__":
    main()
