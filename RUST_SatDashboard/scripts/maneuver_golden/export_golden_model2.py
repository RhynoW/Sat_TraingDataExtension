#!/usr/bin/env python3
"""Model 2（regime-agnostic 無監督異常偵測）比對基準匯出 → testdata/maneuver/model2/<norad>.json

對照 maneuver_app_2026December.compute_model2_detection：
  dd（期間內未去重 TLE，至少 8 筆）→ ml_model2_anomaly.physical_residuals(dd[cols], load_space_weather())
  → IsolationForest.predict(clip(nan_to_num(r[channels]), -200, 200)) == -1

輸入沿用 testdata/maneuver/cases/<norad>.json 的 input.tle_window（與 DB 現況無關），
太空天氣用 testdata/maneuver/ref/space_weather_ap.csv（預先填入 atmospheric_drag 的快取）。
Rust 端：src/maneuver/model2.rs 測試。

用法：py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden_model2.py [norad ...]
"""
from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import numpy as np
import pandas as pd

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
TD = ROOT / "RUST_SatDashboard" / "testdata" / "maneuver"
OUT = TD / "model2"


def _f(v) -> float | None:
    v = float(v)
    return None if math.isnan(v) else v


def window_df(case: dict) -> pd.DataFrame:
    c = case["input"]["tle_window"]["columns"]
    ep = pd.to_datetime(pd.Series(c["epoch_ns"], dtype="int64"), unit="ns", utc=True).dt.as_unit("us")
    df = pd.DataFrame({"epoch": ep})       # 與 app load_tle 相同：datetime64[us, UTC]
    for k in ("sma_km", "inclination_deg", "eccentricity", "raan_deg"):
        df[k] = pd.Series([np.nan if v is None else v for v in c[k]], dtype=float)
    for k in ("line1", "line2"):
        if k in c:
            df[k] = c[k]
    return df


def export(case: dict, iso, ch, sw) -> dict:
    import ml_model2_anomaly as m2
    dd = window_df(case)
    base = {"norad": case["norad"], "start_date": case["start_date"], "end_date": case["end_date"],
            "n_tle": len(dd), "channels": ch}
    if len(dd) < 8:
        return {**base, "result": None}
    cols = ["epoch", "sma_km", "inclination_deg", "eccentricity", "raan_deg"] + \
           [c for c in ("line1", "line2") if c in dd.columns]
    r = m2.physical_residuals(dd[cols], sw)
    if r.empty:
        return {**base, "result": None}
    X = np.clip(np.nan_to_num(r[ch].to_numpy()), -200, 200)
    anomaly = iso.predict(X) == -1
    res = {"epoch_ns": [int(v) for v in pd.to_datetime(r["epoch"], utc=True).dt.as_unit("ns").astype("int64")]}
    for k in ch:
        res[k] = [_f(v) for v in r[k].to_numpy()]
    res["decision"] = [float(v) for v in iso.decision_function(X)]
    res["anomaly"] = [bool(v) for v in anomaly]
    return {**base, "result": res}


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    import os
    os.chdir(ROOT)
    import joblib
    import atmospheric_drag as ad

    ref = str(TD / "ref" / "space_weather_ap.csv")
    ad._sw_cache = None
    ad._ap3h_cache = None
    sw = ad.load_space_weather(ref)
    ad._ap3h_series(ref)

    bundle = joblib.load(ROOT / "Orbital_Maneuver_V2" / "models_meme_anomaly" / "model2.pkl")
    iso, ch = bundle["model"], list(bundle["channels"])

    man = json.loads((TD / "manifest.json").read_text(encoding="utf-8"))
    pick = {int(a) for a in sys.argv[1:] if a.isdigit()}
    OUT.mkdir(parents=True, exist_ok=True)
    for c in man["cases"]:
        norad = int(c["norad"])
        if pick and norad not in pick:
            continue
        case = json.loads((TD / "cases" / f"{norad}.json").read_text(encoding="utf-8"))
        d = export(case, iso, ch, sw)
        p = OUT / f"{norad}.json"
        p.write_text(json.dumps(d, ensure_ascii=False, separators=(",", ":"), allow_nan=False), encoding="utf-8")
        r = d["result"]
        print(f"{norad:6}  TLE {d['n_tle']:4}  轉換 {len(r['epoch_ns']) if r else 0:4}  "
              f"異常 {sum(r['anomaly']) if r else 0:4}  {p.stat().st_size / 1e3:.0f} kB")


if __name__ == "__main__":
    main()
