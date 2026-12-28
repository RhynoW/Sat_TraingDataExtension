#!/usr/bin/env python3
"""機動偵測 Rust 改寫：ML forecast（工具頁 D 區 exp_ml_forecast）與統一路由摘要
（orbit_anomaly_detector.OrbitAnomalyDetector.detect）的比對基準。

輸入一律取自既有基準 testdata/maneuver/cases/<norad>.json 的 input.tle_window（期間內原始列、含重複 epoch），
參考資料取自 testdata/maneuver/ref/{f107_cache.csv, space_weather_ap.csv}，因此本機 DB 內容不同不影響結果。

用法（repo 根目錄）：
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden_forecast.py          # 全部樣本
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden_forecast.py 53667    # 指定 NORAD

輸出：RUST_SatDashboard/testdata/maneuver/
  forecast/<norad>.json   maneuver_app_2026December.py 18460–18486 行的計算（t_from、特徵 40 欄、機率）
  routing/<norad>.json    detect() 的輸入（名稱、末筆根數、再入、L2 事件數、融合、Model 2 異常數）與輸出

注意：
- ML forecast 在工具頁以「使用者所選期間 d0–d1 的未去重 df」整段呼叫 compute_features（不是 7 日窗）：
  n_tle_7d、7 日統計、bstar_mean 實際涵蓋整段期間；本匯出照現況重現。
- detect() 實際用的是該 NORAD 在 raw_tle_archive 的「全部歷史」（sma_km 非空），與 d0/d1 無關；
  此處以 case 的 tle_window 代替全部歷史（_tle 換成回傳該窗），只驗證路由與判定邏輯。
- 衛星名稱：data/url_registry.csv（若有）否則 DB 最後一筆 object_name；名稱只是路由輸入，存入基準。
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
REF = TD / "ref"


def jf(x):
    """float → JSON（NaN → None）"""
    if x is None:
        return None
    v = float(x)
    return None if math.isnan(v) else v


def case_df(c: dict) -> pd.DataFrame:
    """input.tle_window → 與 maneuver_app load_tle 相同欄位的 DataFrame（epoch 為 UTC datetime）"""
    cols = c["input"]["tle_window"]["columns"]
    df = pd.DataFrame({k: v for k, v in cols.items() if k != "epoch_ns"})
    df.insert(0, "epoch", pd.to_datetime(pd.Series(cols["epoch_ns"], dtype="int64"), unit="ns", utc=True))
    for k in ("sma_km", "inclination_deg", "eccentricity", "raan_deg", "argp_deg", "mean_anomaly_deg",
              "mean_motion", "bstar"):
        if k in df:
            df[k] = pd.to_numeric(df[k], errors="coerce").astype(float)
    return df


def load_f107_ref() -> dict:
    """maneuver_app_2026December.load_f107 同邏輯，讀凍結副本"""
    f = pd.read_csv(REF / "f107_cache.csv")
    f["epoch"] = pd.to_datetime(f["epoch"]).dt.strftime("%Y-%m-%d")
    return dict(zip(f["epoch"], f["f107"]))


# ── ML forecast（maneuver_app_2026December.py 18460–18486） ─────────────────────

def export_forecast(c: dict, f107: dict, model, feats: list[str]) -> dict:
    import build_training_dataset as btd
    import statistical_detectors as sd

    df = case_df(c)
    out = {"norad": c["norad"], "start_date": c["start_date"], "end_date": c["end_date"], "n_tle": len(df)}
    if len(df) < 8:  # 外層 `if len(df) >= 8:`
        out["forecast"] = None
        return out
    sr = sd.run_all(df["sma_km"].to_numpy(float))
    t_from = df["epoch"].iloc[-1]
    win = df.rename(columns={"epoch": "date_tag"})
    f107_val = float(f107.get(t_from.strftime("%Y-%m-%d"), np.nan))
    fv = btd.compute_features(win, t_from, f107_val)
    if not fv:
        out["forecast"] = None
        return out
    for key, col in [("cusum", "cusum_stat"), ("bocpd", "bocpd_cp_prob"), ("ssa", "ssa_resid_z")]:
        sc = sr[key]["scores"]
        fv[col] = float(sc[-1]) if len(sc) else np.nan
    X = pd.DataFrame([{k: fv.get(k, np.nan) for k in feats}])
    p = float(model.predict_proba(X)[:, 1][0])
    out["forecast"] = {
        "t_from_ns": int(t_from.as_unit("ns").value),
        "f107": jf(f107_val),
        "features": list(feats),
        "X": [jf(v) for v in X.iloc[0].to_numpy(float)],
        "prob": p,
        "n_features": len(feats),
    }
    return out


# ── 統一路由（orbit_anomaly_detector.detect） ────────────────────────────────

class _ProbaTap:
    """包住融合 HistGB，記下最後一次 predict_proba 的機率序列（診斷用）"""

    def __init__(self, clf):
        self.clf = clf
        self.last = None

    def predict_proba(self, X):
        p = self.clf.predict_proba(X)
        self.last = p[:, 1].copy()
        return p


def raw_name(det, norad: int) -> str:
    """detect() 的名稱來源：registry，否則 DB 最後一筆 object_name（同 ORDER BY）"""
    v = det._names.get(int(norad), None) if hasattr(det._names, "get") else None
    if v is not None:
        return str(v)
    try:
        import duckdb
        con = duckdb.connect(det.db, read_only=True)
        r = con.execute("SELECT object_name FROM raw_tle_archive WHERE norad_id=? AND sma_km IS NOT NULL "
                        "ORDER BY epoch_utc DESC, line1 DESC NULLS FIRST, line2 DESC NULLS FIRST, sma_km DESC LIMIT 1",
                        [int(norad)]).fetchone()
        con.close()
        return str(r[0]) if r else ""
    except Exception:
        return ""


def export_routing(c: dict, det) -> dict:
    import maneuver_strategies_july as ms
    import statistical_detectors as sd
    from atmospheric_drag import is_reentry_decay

    norad = int(c["norad"])
    base = case_df(c)
    nm = raw_name(det, norad)
    hist = base[base["sma_km"].notna()][["epoch", "sma_km", "inclination_deg", "eccentricity", "raan_deg",
                                         "argp_deg", "mean_anomaly_deg", "bstar"]].reset_index(drop=True)
    hist["object_name"] = nm
    det._tle = lambda nid: hist.copy()
    tap = None
    if det._fusion is not None:
        if not isinstance(det._fusion["clf"], _ProbaTap):
            det._fusion["clf"] = _ProbaTap(det._fusion["clf"])
        tap = det._fusion["clf"]
        tap.last = None
    out = det.detect(norad)

    # 路由輸入（與 detect() 內部同樣算法；Rust 測試以此驗證各輸入，再以 Model 2 數字餵入純函式）
    df = hist
    inputs = {"raw_name": nm, "n_tle": len(df)}
    if len(df) >= 5:
        r = sd.run_all(df["sma_km"].to_numpy(float))
        fus = det._fusion_flags(df)
        inputs.update({
            "last_sma_km": float(df["sma_km"].iloc[-1]), "last_ecc": float(df["eccentricity"].iloc[-1]),
            "last_inc_deg": float(df["inclination_deg"].iloc[-1]),
            "orbit_class": ms.classify_orbit(float(df["sma_km"].iloc[-1]), float(df["eccentricity"].iloc[-1]),
                                             float(df["inclination_deg"].iloc[-1])),
            "reentry": bool(is_reentry_decay(df)),
            "l2_events": {k: [int(i) for i in r[k]["events"]] for k in ("cusum", "bocpd", "ssa", "mad3sig")},
            "fusion": None if fus is None else {"flags": int(fus[0]), "max_prob": float(fus[1]),
                                                "proba": [float(v) for v in tap.last] if tap is not None else None},
            "model2_anomalies": det._model2_flags(df),
        })

    def j(v):
        if isinstance(v, (np.integer,)):
            return int(v)
        if isinstance(v, (np.floating,)):
            return float(v)
        if isinstance(v, dict):
            return {k: j(x) for k, x in v.items()}
        return v

    return {"norad": norad, "inputs": j(inputs), "output": j(out)}


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    import os
    os.chdir(ROOT)
    import joblib
    from atmospheric_drag import load_space_weather
    import orbit_anomaly_detector as oad

    pick = {int(a) for a in sys.argv[1:] if a.isdigit()}
    man = json.loads((TD / "manifest.json").read_text(encoding="utf-8"))
    mdir = ROOT / "Orbital_Maneuver_V2" / "models_meme_forecast"
    model = joblib.load(mdir / "lgbm_maneuver_v1.pkl")
    feats = json.loads((mdir / "feature_names.json").read_text(encoding="utf-8"))
    f107 = load_f107_ref()

    det = oad.OrbitAnomalyDetector("space_db.duckdb")
    det.sw = load_space_weather(str(REF / "space_weather_ap.csv"))

    (TD / "forecast").mkdir(exist_ok=True)
    (TD / "routing").mkdir(exist_ok=True)
    for cs in man["cases"]:
        norad = int(cs["norad"])
        if pick and norad not in pick:
            continue
        c = json.loads((TD / "cases" / f"{norad}.json").read_text(encoding="utf-8"))
        fo = export_forecast(c, f107, model, feats)
        (TD / "forecast" / f"{norad}.json").write_text(
            json.dumps(fo, ensure_ascii=False, separators=(",", ":"), allow_nan=False), encoding="utf-8")
        ro = export_routing(c, det)
        (TD / "routing" / f"{norad}.json").write_text(
            json.dumps(ro, ensure_ascii=False, separators=(",", ":"), allow_nan=False), encoding="utf-8")
        f = fo["forecast"]
        o = ro["output"]
        print(f"{norad:6} TLE {fo['n_tle']:4}  forecast p={'—' if f is None else f'{f['prob']:.4f}'}  "
              f"{o.get('status')} {o.get('orbit_class')} {o.get('domain')} → {o.get('routed_primary')} ｜ "
              f"{o.get('verdict')}  fusion={o.get('fusion_flags')}/{o.get('fusion_max_prob')}  m2={o.get('model2_anomalies')}")


if __name__ == "__main__":
    main()
