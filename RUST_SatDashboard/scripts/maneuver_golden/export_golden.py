#!/usr/bin/env python3
"""機動偵測 Rust 改寫 P0：以 Python December 版（maneuver_report_builder.build_report_data）為基準，
匯出樣本衛星的輸入與各層輸出，供 Rust 端逐筆比對。

用法（在 repo 根目錄；需本機全庫 space_db.duckdb、py -3.13：pymsis、lightgbm、scikit-learn、scipy）：
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden.py            # 全部樣本
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden.py 42920      # 指定 NORAD
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden.py --msis     # 只匯出 MSIS 2.1 點值
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden.py --msis-storm  # 只匯出 MSIS 2.1 風暴模式點值

輸出：RUST_SatDashboard/testdata/maneuver/
  ref/f107_cache.csv、ref/space_weather_ap.csv   凍結當次使用的參考資料（Rust 測試以此為輸入）
  cases/<norad>.json                              每顆：輸入 TLE（期間內原始列，含重複）＋各層輸出
                                                  ＋"tables"：報表表格與文字（版本雜湊、產生時間為固定值）
  msis21.json                                     pymsis（MSIS 2.1）隨機點值，驗證 Rust 版 MSIS 2.1
  msis21_storm.json                               同上，風暴模式（geomagnetic_activity=-1，ap 為 7 元素陣列）
  manifest.json                                   樣本清單、套件版本、產生時間

時間一律存成 UTC 奈秒整數（*_ns），避免字串解析誤差；NaN 存成 null。
"""
from __future__ import annotations

import json
import math
import shutil
import sys
import time
from datetime import date, datetime, timezone
from pathlib import Path

import numpy as np
import pandas as pd

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
OUT = ROOT / "RUST_SatDashboard" / "testdata" / "maneuver"

# (NORAD, 起日, 迄日, 說明)
CASES = [
    (53667, "2026-08-01", "2026-10-31", "Starlink 低高度（ML／融合適用範圍）"),
    (56840, "2026-08-01", "2026-10-31", "Starlink 483 km"),
    (42920, "2026-03-15", "2026-05-15", "福衛五號：04-14 −519 m 大步階護欄"),
    (66666, "2026-01-01", "2026-03-31", "福衛八號A：同 epoch 重複入庫（相距 <1 s）"),
    (41240, "2026-08-01", "2026-10-31", "Jason-3 1331 km：R7.1 高軌段 100 m"),
    (43013, "2026-08-01", "2026-10-31", "NOAA 20 827 km：R7.1 高軌段"),
    (58651, "2026-06-01", "2026-10-31", "SHIYAN 24C 02：2026-09-18 E3 事件"),
    (58573, "2023-12-14", "2024-09-05", "三次百公里跳變（+123／+140／−260 km）"),
    (47302, "2026-08-01", "2026-10-31", "YAOGAN-33 中國 LEO"),
    (44910, "2026-08-01", "2026-10-31", "SJ-20 GEO"),
    (22671, "2026-08-01", "2026-10-31", "MOLNIYA 1-86 HEO"),
    (26407, "2026-08-01", "2026-10-31", "NAVSTAR 48 MEO"),
    (25544, "2026-09-01", "2026-10-31", "ISS 頻繁升軌"),
]


# ── JSON 轉換 ────────────────────────────────────────────────────────────────

def _ns(t) -> int | None:
    if t is None or (isinstance(t, float) and math.isnan(t)) or t is pd.NaT:
        return None
    return int(pd.Timestamp(t).tz_convert("UTC").value if pd.Timestamp(t).tzinfo else pd.Timestamp(t).value)


def jsonable(x):
    """遞迴轉成 JSON 可存的結構：Timestamp → {"__t": ns}、DataFrame → 欄位清單、NaN → None。"""
    if x is None or isinstance(x, (bool, str)):
        return x
    if isinstance(x, (pd.Timestamp, datetime)):
        return {"__t": _ns(x)}
    if isinstance(x, date):
        return str(x)
    if isinstance(x, (np.bool_,)):
        return bool(x)
    if isinstance(x, (int, np.integer)):
        return int(x)
    if isinstance(x, (float, np.floating)):
        v = float(x)
        return None if math.isnan(v) else (math.copysign(sys.float_info.max, v) if math.isinf(v) else v)
    if isinstance(x, pd.DataFrame):
        return df_cols(x)
    if isinstance(x, pd.Series):
        return jsonable(x.tolist())
    if isinstance(x, np.ndarray):
        return jsonable(x.tolist())
    if isinstance(x, dict):
        return {str(k): jsonable(v) for k, v in x.items()}
    if isinstance(x, (list, tuple)):
        return [jsonable(v) for v in x]
    return str(x)


def df_cols(df: pd.DataFrame | None):
    """DataFrame → {"columns": {name: [...]}, "attrs": {...}}；datetime 欄存 *_ns 整數。"""
    if df is None:
        return None
    cols = {}
    for c in df.columns:
        s = df[c]
        if pd.api.types.is_datetime64_any_dtype(s):
            cols[f"{c}_ns"] = [None if pd.isna(v) else _ns(v) for v in s]
        else:
            cols[str(c)] = jsonable(s.tolist())
    return {"columns": cols, "attrs": jsonable(dict(df.attrs))}


# ── 報表表格與文字（maneuver_report_builder 2027–2660 行；Rust src/maneuver/tables.rs 比對） ──────────

# 報表版本雜湊與產生時間改為固定值，CSV／Markdown／附錄 C 才可逐字比對（Rust 端以參數傳入同值）
TABLES_PIPELINE_VERSION = "0000000"
TABLES_GENERATED_AT = "2026-01-01T00:00:00Z"


def export_tables(rb, r: dict) -> dict:
    """各表格函式的 (cols, rows) 與文字輸出。report_csv 解碼為文字（保留 BOM），
    行尾統一為 \n（pandas 在 Windows 預設 os.linesep＝\r\n；正式環境 Linux 為 \n）。"""
    rb._pipeline_version = lambda: TABLES_PIPELINE_VERSION
    r = dict(r, generated_at=TABLES_GENERATED_AT)
    tab = lambda ct: {"cols": list(ct[0]), "rows": [list(row) for row in ct[1]]}
    ev = r.get("events", [])
    segs = r.get("segments") or []
    sk = r.get("station_keeping") or []
    items, n_rest = rb.focus_items(r)
    main, over = rb.focus_split(items)
    out = {
        "pipeline_version": TABLES_PIPELINE_VERSION, "generated_at": TABLES_GENERATED_AT,
        "display_name": rb._display_name(r.get("name")),
        "focus_items": {"n_rest": n_rest, "items": [
            {k: jsonable(x[k]) for k in ("pid", "id", "tier", "grade", "net", "checks", "action", "status", "t")}
            for x in items]},
        "focus_split": {"main": [x["pid"] for x in main], "overflow": [x["pid"] for x in over]},
        "focus_table": {f"iso={int(i)},short={s},compact={int(c)}": tab(rb.focus_table(items, iso=i, short=s, compact=c))
                        for i in (False, True) for s in (None, 15, 24) for c in (False, True)},
        "focus_table_main": {f"iso={int(i)}": tab(rb.focus_table(main, iso=i)) for i in (False, True)},
        "catalog_review_table": {f"iso={int(i)}": tab(rb.catalog_review_table(ev, iso=i)) for i in (False, True)},
        "station_keeping_table": {f"iso={int(i)}": tab(rb.station_keeping_table(sk, iso=i)) for i in (False, True)},
        "event_table": {f"full={int(f)},iso={int(i)}": tab(rb.event_table(ev, full=f, iso=i))
                        for f in (False, True) for i in (False, True)},
        "assessment_table": tab(rb.assessment_table(ev)),
        "segment_table": {f"iso={int(i)}": tab(rb.segment_table(segs, iso=i)) for i in (False, True)},
        "low_conf_table": {f"iso={int(i)}": tab(rb.low_conf_table(r, iso=i)) for i in (False, True)},
        "kpi_tiles": [list(t) for t in rb.kpi_tiles(r)],
        "summary_sentences": {a: rb.summary_sentences(r, appendix_ref=a) for a in ("附錄 B", "B 節")},
        "build_method_text": rb.build_method_text(r),
        "detect_cap_lines": rb.detect_cap_lines(r),
        "suppression_lines": rb._suppression_lines(r),
        "altitude_summary": rb.altitude_summary(r),
        "alt_history_note": rb.alt_history_note(r),
        "report_csv": rb.report_csv(r).decode("utf-8").replace("\r\n", "\n"),
        "report_markdown": rb.report_markdown(r),
    }
    return out


# ── 擷取 ML／融合評分器的輸入特徵 ───────────────────────────────────────────

class Capture:
    """暫時替換 predict_proba，記錄每次呼叫的輸入矩陣與輸出（不改變結果）。"""

    def __init__(self):
        self.calls: dict[str, list] = {"lightgbm": [], "hist_gb": []}

    def __enter__(self):
        import lightgbm
        from sklearn.ensemble import HistGradientBoostingClassifier as HGB
        self._lgb, self._hgb = lightgbm.LGBMClassifier.predict_proba, HGB.predict_proba
        cap = self

        def lgb(self_, X, *a, **k):
            out = cap._lgb(self_, X, *a, **k)
            cap.calls["lightgbm"].append((np.asarray(X, float).tolist(), out[:, 1].tolist()))
            return out

        def hgb(self_, X, *a, **k):
            out = cap._hgb(self_, X, *a, **k)
            cap.calls["hist_gb"].append((np.asarray(X, float).tolist(), out[:, 1].tolist()))
            return out
        lightgbm.LGBMClassifier.predict_proba = lgb
        HGB.predict_proba = hgb
        return self

    def __exit__(self, *exc):
        import lightgbm
        from sklearn.ensemble import HistGradientBoostingClassifier as HGB
        lightgbm.LGBMClassifier.predict_proba = self._lgb
        HGB.predict_proba = self._hgb


# ── 單顆衛星 ────────────────────────────────────────────────────────────────

def export_case(norad: int, d0s: str, d1s: str, note: str) -> dict:
    import maneuver_report_builder as rb
    import maneuver_strategies_july as ms
    import statistical_detectors as sd

    d0, d1 = date.fromisoformat(d0s), date.fromisoformat(d1s)
    full = rb.load_tle(norad)
    raw = full[(full["epoch"].dt.date >= d0) & (full["epoch"].dt.date <= d1)].reset_index(drop=True)

    t0 = time.time()
    with Capture() as cap:
        r = rb.build_report_data(norad, d0, d1, lang="zh", with_ai=False, with_external=False)
    secs = time.time() - t0

    # 報表內部的 df（去重後）、轉換表、各層原始輸出
    df = r["tle_df"]
    l1 = rb.compute_l1(df, rb.load_f107(), lang="zh")
    l2 = rb.compute_l2(df)
    ml = rb.compute_ml_detection(norad, d0, d1)
    fusion = rb.compute_fusion_detection(norad, d0, d1)
    # 統計偵測的中間量（BOCPD 的 cp_prob／rl_map、SSA 的 recon），方便定位差異
    sma = df["sma_km"].to_numpy(float)
    detr = sd._drag_detrend(sma)
    bo = sd.bocpd(detr)
    ss = sd.ssa(sma)

    tables = export_tables(rb, r)
    report = {k: v for k, v in r.items() if k not in ("tle_df", "l2_raw", "fusion_df", "drag_df", "tr_df")}
    report.pop("generated_at", None)

    return {
        "norad": norad, "start_date": d0s, "end_date": d1s, "note": note, "python_seconds": round(secs, 1),
        "input": {"tle_window": df_cols(raw)},
        "l1": {"orbit_class": l1["orbit_class"], "inc_family": l1["inc_family"],
               "transitions": df_cols(l1["tr"]),
               "per_strategy": jsonable(l1["detail"].get("per_strategy", {})),
               "combined": jsonable(l1["combined"]), "thr_da": jsonable(l1["detail"].get("thr_da")),
               "notes": jsonable(l1["detail"].get("notes", {})),
               "l1_base_threshold": jsonable(ms.l1_base_threshold(l1["tr"]["alt_km"].to_numpy(float))
                                             if len(l1["tr"]) else [])},
        "l2": {k: {"scores": jsonable(v["scores"]), "events": jsonable(v["events"])} for k, v in l2.items()},
        "l2_detail": {"detrended": jsonable(detr), "bocpd_cp_prob": jsonable(bo["cp_prob"]),
                      "bocpd_rl_map": jsonable(bo["rl_map"]), "ssa_recon": jsonable(ss["recon"])},
        "drag": df_cols(r["drag_df"]),
        "ml": None if ml is None else {"rows": df_cols(ml[0]), "thr": ml[1]},
        "fusion": df_cols(fusion),
        "model_calls": {k: [{"X": jsonable(x), "proba": jsonable(p)} for x, p in v] for k, v in cap.calls.items()},
        "report": jsonable(report),
        "tables": tables,
    }


# ── MSIS 2.1 點值 ───────────────────────────────────────────────────────────

def export_msis(n: int = 1500) -> dict:
    import pymsis
    from atmospheric_drag import MSIS_VERSION
    rng = np.random.default_rng(20261228)
    base = np.datetime64("2026-01-01T00:00")
    dates = base + (rng.uniform(0, 365 * 24 * 60, n)).astype("timedelta64[m]")
    lon = rng.uniform(-180, 180, n)
    lat = rng.uniform(-90, 90, n)
    alt = rng.uniform(80, 1000, n)
    f107 = rng.uniform(65, 250, n)
    f107a = np.clip(f107 + rng.normal(0, 15, n), 65, 250)
    ap = rng.uniform(0, 80, n)
    out = {"version": float(MSIS_VERSION), "pymsis": pymsis.__version__, "points": []}
    # 預設開關（geomagnetic_activity=1，只用日均 Ap）
    r = pymsis.calculate(dates, lon, lat, alt, f107, f107a, np.column_stack([ap] + [ap] * 6),
                         version=MSIS_VERSION)
    r = np.asarray(r).reshape(n, -1)
    for i in range(n):
        out["points"].append({"t_ns": int(pd.Timestamp(dates[i]).value), "lon": lon[i], "lat": lat[i],
                              "alt_km": alt[i], "f107": f107[i], "f107a": f107a[i], "ap": ap[i],
                              "out": jsonable(r[i].tolist())})
    out["variables"] = [v.name for v in pymsis.Variable] if hasattr(pymsis, "Variable") else None
    return out


def export_msis_storm(n: int = 500) -> dict:
    """風暴模式（開關 9 = -1，atmospheric_drag._storm_options）：ap 為 7 元素陣列
    [日均 Ap, 當下 3h ap, -3h, -6h, -9h, 12–33h 平均, 36–57h 平均]。"""
    import pymsis
    from pymsis import msis
    from atmospheric_drag import MSIS_VERSION
    rng = np.random.default_rng(20261229)
    base = np.datetime64("2026-01-01T00:00")
    dates = base + (rng.uniform(0, 365 * 24 * 60, n)).astype("timedelta64[m]")
    lon = rng.uniform(-180, 180, n)
    lat = rng.uniform(-90, 90, n)
    alt = rng.uniform(80, 1000, n)
    f107 = rng.uniform(65, 250, n)
    f107a = np.clip(f107 + rng.normal(0, 15, n), 65, 250)
    # 3 小時 ap 取 NOAA 離散級距附近的值，含強風暴（最高 400）
    ap7 = np.round(rng.gamma(1.2, 25.0, (n, 7)).clip(0, 400), 1)
    ap7[:, 0] = ap7[:, 1:5].mean(axis=1)
    opts = msis.create_options(geomagnetic_activity=-1)
    out = {"version": float(MSIS_VERSION), "pymsis": pymsis.__version__, "options": opts, "points": []}
    r = pymsis.calculate(dates, lon, lat, alt, f107, f107a, ap7, version=MSIS_VERSION, options=opts)
    r = np.asarray(r).reshape(n, -1)
    for i in range(n):
        out["points"].append({"t_ns": int(pd.Timestamp(dates[i]).value), "lon": lon[i], "lat": lat[i],
                              "alt_km": alt[i], "f107": f107[i], "f107a": f107a[i], "ap": ap7[i].tolist(),
                              "out": jsonable(r[i].tolist())})
    out["variables"] = [v.name for v in pymsis.Variable]
    return out


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    args = [a for a in sys.argv[1:]]
    if "--msis-storm" in args:  # 不動 ref/ 凍結資料
        import os
        os.chdir(ROOT)
        p = OUT / "msis21_storm.json"
        p.write_text(json.dumps(export_msis_storm(), separators=(",", ":"), allow_nan=False), encoding="utf-8")
        print(f"MSIS storm → {p.relative_to(ROOT)}（{p.stat().st_size / 1e6:.2f} MB）")
        return
    (OUT / "cases").mkdir(parents=True, exist_ok=True)
    (OUT / "ref").mkdir(parents=True, exist_ok=True)
    for f in ("f107_cache.csv", "space_weather_ap.csv"):
        shutil.copy2(ROOT / f, OUT / "ref" / f)
    import os
    os.chdir(ROOT)

    if "--msis" in args:
        p = OUT / "msis21.json"
        p.write_text(json.dumps(export_msis(), separators=(",", ":"), allow_nan=False), encoding="utf-8")
        print(f"MSIS → {p.relative_to(ROOT)}（{p.stat().st_size / 1e6:.2f} MB）")
        return

    pick = {int(a) for a in args if a.isdigit()}
    done = []
    for norad, d0, d1, note in CASES:
        if pick and norad not in pick:
            continue
        try:
            d = export_case(norad, d0, d1, note)
        except Exception as e:
            print(f"{norad}: 失敗 {type(e).__name__}: {e}")
            continue
        p = OUT / "cases" / f"{norad}.json"
        p.write_text(json.dumps(d, ensure_ascii=False, separators=(",", ":"), allow_nan=False), encoding="utf-8")
        rep = d["report"]
        print(f"{norad:6} {note[:24]:24} TLE {rep['n_tle']:4}  事件 {rep['counts']['events']:3}  "
              f"ML {'有' if d['ml'] else '無'}  融合 {'有' if d['fusion'] else '無'}  "
              f"{d['python_seconds']:6.1f}s  {p.stat().st_size / 1e6:.2f} MB")
        done.append(norad)

    import sklearn, lightgbm, scipy, pymsis
    man_p = OUT / "manifest.json"
    man = json.loads(man_p.read_text(encoding="utf-8")) if man_p.exists() else {}
    man.update({"generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
                "baseline": "maneuver_app_2026December.py / maneuver_report_builder.py（R7.1）",
                "versions": {"python": sys.version.split()[0], "numpy": np.__version__, "pandas": pd.__version__,
                             "scipy": scipy.__version__, "sklearn": sklearn.__version__,
                             "lightgbm": lightgbm.__version__, "pymsis": pymsis.__version__},
                "cases": [{"norad": n, "start": a, "end": b, "note": t} for n, a, b, t in CASES]})
    man_p.write_text(json.dumps(man, ensure_ascii=False, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
