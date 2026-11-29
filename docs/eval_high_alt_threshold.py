#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""eval_high_alt_threshold.py — 修約（2026-11-27）對應：800 km 以上 L1 門檻改為 100 m 等級之評估。

修約條文：800 公里軌道高度以下範圍半長軸變化偵測下限 2 公里；800 公里以上範圍 100 公尺。
現行 R7 之 L1 有效門檻在 700 km 以上為 0.4 km × P5 × P6（0.4–0.86 km），單次 100 m 不成為候選事件。

變體（其餘同 R7：Δi／Δe 標記、P4 鄰近補標、P1 抑制，超過門檻者不受抑制）：
  B     現行 R7
  H100  平均高度 ≥ 800 km 之轉換，門檻取 min(R7 門檻, 0.10 km)
  H150  同上，0.15 km（敏感度參考）
  H200  同上，0.20 km（敏感度參考）

樣本：
  ids ：IDS 15 顆精密定軌衛星（多為 719–1338 km）營運方點火紀錄與認證安靜期
        → 安靜期誤報；點火視窗依真值 |淨 Δa| 分組之召回（≥0.1 km、0.1–0.4 km、≥0.4 km），只計 ≥800 km
  neg ：LEO 火箭箭體（同 eval_l1_combination.py，300 顆、近 365 天）→ 事件即誤報；另列 ≥800 km 子集
用法：python docs/eval_high_alt_threshold.py [ids|neg|all] [neg 抽樣數，預設 300]
輸出：data/benchmark/high_alt_threshold_<sample>.csv 與終端摘要
"""
import os
import sys
from pathlib import Path

import numpy as np
import pandas as pd

ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "docs"))
os.environ.setdefault("SSA_RAG_URL", "http://127.0.0.1:9")
import eval_l1_combination as ec  # noqa: E402
import maneuver_strategies_july as ms  # noqa: E402

HI_ALT = 800.0
VARIANTS = {"B": None, "H100": 0.10, "H150": 0.15, "H200": 0.20}
PAD = ec.PAD


def combine(tr, oc, thr_hi):
    """與 ec.combine(…, 'eff', 'neighbor') 相同，另於 ≥800 km 之轉換套用 thr_hi 上限。"""
    n = len(tr)
    if n == 0:
        return np.zeros(0, bool)
    da = tr["da_km"].to_numpy(float)
    alt = tr["alt_km"].to_numpy(float)
    bstar = tr["bstar"].to_numpy(float)
    f107 = tr["f107"].to_numpy(float)
    thr_p2 = ms.DEFAULT_P2(alt)
    if oc in ("MEO", "GEO", "GEO+", "HEO"):
        thr = np.full(n, 0.05)
    else:
        mult = np.clip(np.where(np.isnan(f107), 1.0, ms.DEFAULT_P5(np.nan_to_num(f107, nan=ms.DEFAULT_P5.vertex))),
                       1.0, ms.P5_MULT_MAX)
        thr = thr_p2 * mult * ms.DEFAULT_P6.get(ms.inc_family(float(np.nanmedian(tr["inc_deg"]))), 1.0)
        if thr_hi is not None:
            thr = np.where(alt >= HI_ALT, np.minimum(thr, thr_hi), thr)
    flag = np.abs(da) >= thr if thr_hi is not None else np.abs(da) > thr
    other = (np.abs(tr["di_deg"].to_numpy(float)) > ms.THR_DI) | (np.abs(tr["de"].to_numpy(float)) > ms.THR_DE)
    sup = np.zeros(n, bool)
    for i in range(n):
        seg = da[max(0, i - 4):i + 1]
        if len(seg) >= 4 and np.mean(seg < 0.1) >= 0.85 and np.all(np.abs(seg) < 2.0) \
                and not np.isnan(bstar[i]) and bstar[i] > 0:
            sup[i] = True
    sup &= ~flag
    base = flag | other
    p4 = np.zeros(n, bool)
    for i in range(n):
        if base[max(0, i - 2):i + 1].any():
            p4[i] = True
    return (base | p4) & ~sup


def run_ids():
    tru = pd.read_csv("ids_truth_set/ids_truth.csv")
    qui = pd.read_csv("ids_truth_set/ids_quiet.csv")
    for c in ("win_start_tai", "win_end_tai"):
        tru[c] = pd.to_datetime(tru[c], utc=True)
    for c in ("quiet_start_tai", "quiet_end_tai"):
        qui[c] = pd.to_datetime(qui[c], utc=True)
    rows = []
    for nid in sorted(qui["norad"].dropna().unique()):
        q, t = qui[qui["norad"] == nid], tru[tru["norad"] == nid]
        p = ec.prep(nid)
        if p is None:
            continue
        df, tr, oc = p
        alt = float(np.nanmedian(tr["alt_km"]))
        qs = [(a + PAD, b - PAD) for a, b in zip(q["quiet_start_tai"], q["quiet_end_tai"]) if b - a > 2 * PAD]
        qd = sum((b - a).total_seconds() for a, b in qs) / 86400
        w = t.groupby(["win_start_tai", "win_end_tai"]).agg(da=("da_km", "sum")).reset_index()
        w = w[(w["win_start_tai"] >= df["epoch"].iloc[0]) & (w["win_end_tai"] <= df["epoch"].iloc[-1])]
        w["ada"] = w["da"].abs()
        bins = {"ge100": w[w["ada"] >= 0.1], "100_400": w[(w["ada"] >= 0.1) & (w["ada"] < 0.4)], "ge400": w[w["ada"] >= 0.4]}
        row = {"norad": int(nid), "name": q["name"].iloc[0], "alt_km": round(alt, 1), "quiet_days": qd,
               **{f"n_{k}": len(v) for k, v in bins.items()}}
        for v, thr_hi in VARIANTS.items():
            ev = ec.events_for(df, tr, combine(tr, oc, thr_hi))
            row[f"{v}_ev"] = len(ev)
            row[f"{v}_fp"] = sum(any(a <= e["t_end"] and e["t_start"] <= b for a, b in qs) for e in ev)
            for k, sub in bins.items():
                row[f"{v}_det_{k}"] = sum(any(e["t_start"] <= r["win_end_tai"] + PAD and r["win_start_tai"] - PAD <= e["t_end"]
                                              for e in ev) for _, r in sub.iterrows())
        rows.append(row)
        print("ids", nid, row["name"], row["alt_km"], flush=True)
    return pd.DataFrame(rows)


def run_neg(n_sats):
    import duckdb
    import maneuver_report_builder as rb
    con = duckdb.connect(rb.DB_PATH, read_only=True)
    meta = con.execute("SELECT norad_id, name_en, perigee_km, apogee_km FROM sat_n2yo_metadata "
                       "WHERE name_en LIKE '%R/B%' AND perigee_km BETWEEN 250 AND 1200 AND apogee_km < 1500").df()
    con.close()
    ids = list(meta["norad_id"].sample(frac=1.0, random_state=20261115))
    end = pd.Timestamp("2026-11-14", tz="UTC")
    rows = []
    for nid in ids:
        if len(rows) >= n_sats:
            break
        try:
            p = ec.prep(nid, end - pd.Timedelta(days=365), end)
        except Exception:
            continue
        if p is None or len(p[0]) < 60:
            continue
        df, tr, oc = p
        if float(df["eccentricity"].median()) >= 0.02:
            continue
        days = (df["epoch"].iloc[-1] - df["epoch"].iloc[0]).total_seconds() / 86400
        row = {"norad": int(nid), "days": days, "alt": float(df["sma_km"].median() - 6378.137)}
        for v, thr_hi in VARIANTS.items():
            row[f"{v}_ev"] = len(ec.events_for(df, tr, combine(tr, oc, thr_hi)))
        rows.append(row)
        if len(rows) % 50 == 0:
            print("neg", len(rows), flush=True)
    return pd.DataFrame(rows)


def summary(name, R):
    print(f"\n=== {name} ===")
    if name == "ids":
        hi = R[R["alt_km"] >= HI_ALT]
        for lab, S in (("全部", R), ("≥800 km", hi)):
            qd = S["quiet_days"].sum()
            print(f"[{lab}] {len(S)} 顆、安靜期 {qd:.0f} 星日；點火視窗 ≥0.1 km {S['n_ge100'].sum()}、"
                  f"0.1–0.4 km {S['n_100_400'].sum()}、≥0.4 km {S['n_ge400'].sum()}")
            for v in VARIANTS:
                print(f"  {v:5s} 安靜期誤報 {S[v+'_fp'].sum():3d}（每千星日 {S[v+'_fp'].sum()/qd*1000:.2f}）；召回 ≥0.1 km "
                      f"{S[v+'_det_ge100'].sum()}/{S['n_ge100'].sum()}、0.1–0.4 km {S[v+'_det_100_400'].sum()}/{S['n_100_400'].sum()}、"
                      f"≥0.4 km {S[v+'_det_ge400'].sum()}/{S['n_ge400'].sum()}")
    else:
        hi = R[R["alt"] >= HI_ALT]
        for lab, S in (("全部", R), ("≥800 km", hi)):
            sd = S["days"].sum()
            print(f"[{lab}] {len(S)} 顆火箭箭體、{sd:.0f} 星日")
            for v in VARIANTS:
                print(f"  {v:5s} 事件 {S[v+'_ev'].sum():4d}（每千星日 {S[v+'_ev'].sum()/sd*1000:.2f}）；有事件之箭體 {(S[v+'_ev']>0).sum()} 顆")


if __name__ == "__main__":
    which = sys.argv[1] if len(sys.argv) > 1 else "all"
    nneg = int(sys.argv[2]) if len(sys.argv) > 2 else 300
    out = ROOT / "data/benchmark"
    for name, fn in (("ids", run_ids), ("neg", lambda: run_neg(nneg))):
        if which in (name, "all"):
            R = fn()
            R.to_csv(out / f"high_alt_threshold_{name}.csv", index=False, encoding="utf-8-sig")
            summary(name, R)
