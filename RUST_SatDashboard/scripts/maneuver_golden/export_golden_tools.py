#!/usr/bin/env python3
"""機動偵測 Rust 改寫：工具頁「其他分析工具」與頁首艦隊 KPI 的比對基準。

涵蓋（對照 maneuver_app_2026December.py）：
  ⑥ 資料品質稽核     data_quality_audit.audit_tles／summarize
  ⑦ 星系級異常分析   constellation_anomaly.analyze（＋_detect_constellation）
  ④ 艦隊統計         每顆 medium+ 機動 episode 率＋bootstrap_ci（np.random.default_rng(0)）
  ⑩ 合成 TLE         synthetic_tle 套件＋app 內批次迴圈（np.random.default_rng(seed)）
  頁首 KPI           fleet_monthly_maneuver_count／fleet_quality_good_pct／fleet_suspected_deorbiting
  亂數               PCG64／SeedSequence 原始輸出、random／uniform／integers／normal（含尾端）

函式來源：fleet_* 與 bootstrap_ci 以 AST 從 app 原檔抽出後執行（不 import Streamlit 頁面）；
④ 與 ⑩ 在 app 內是頁面內嵌程式，這裡逐行照抄（改動時兩邊要一起改）。

輸入資料全部嵌入 JSON（Rust 測試不需 DB）。用法（repo 根目錄，需本機全庫 space_db.duckdb）：
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden_tools.py

輸出：RUST_SatDashboard/testdata/maneuver/tools/{quality,constellation,fleet,synth,rng}.json
時間一律存 UTC 奈秒整數（*_ns），NaN 存 null。
"""
from __future__ import annotations

import ast
import datetime as _dt
import json
import math
import sys
import types
from pathlib import Path

import numpy as np
import pandas as pd

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
OUT = ROOT / "RUST_SatDashboard" / "testdata" / "maneuver" / "tools"
APP = ROOT / "maneuver_app_2026December.py"
DB = ROOT / "space_db.duckdb"
DATA = ROOT / "data"

import constellation_anomaly as ca  # noqa: E402
import data_quality_audit as dqa  # noqa: E402


# ── JSON ─────────────────────────────────────────────────────────────────────

def fnum(x):
    if x is None:
        return None
    v = float(x)
    return None if math.isnan(v) else v


def ns_col(s: pd.Series) -> list[int]:
    return [int(v) for v in pd.to_datetime(s, utc=True).dt.as_unit("ns").astype("int64")]


def fcol(s) -> list:
    return [fnum(v) for v in s]


def strcol(s) -> list:
    return [v if isinstance(v, str) else None for v in s]


def dump(name: str, obj) -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    p = OUT / f"{name}.json"
    p.write_text(json.dumps(obj, ensure_ascii=False, separators=(",", ":"), allow_nan=False), encoding="utf-8")
    print(f"  {p.relative_to(ROOT)}  {p.stat().st_size / 1024:.0f} KB")


# ── 從 app 抽出函式（不執行 Streamlit 頁面）────────────────────────────────

class _FixedTimestamp:
    """pd.Timestamp 代理：now() 回傳固定時間，其餘轉給 pandas。"""
    fixed: pd.Timestamp | None = None

    def __getattr__(self, k):
        return getattr(pd.Timestamp, k)

    def __call__(self, *a, **kw):
        return pd.Timestamp(*a, **kw)

    def now(self, tz=None):
        return self.fixed


_TS = _FixedTimestamp()
_PD = types.SimpleNamespace(**{k: getattr(pd, k) for k in dir(pd) if not k.startswith("__")})
_PD.Timestamp = _TS


def app_functions(*names: str) -> dict:
    src = APP.read_text(encoding="utf-8")
    tree = ast.parse(src)
    ns = {"np": np, "pd": _PD, "dqa": dqa}
    found = set()
    for node in tree.body:
        if isinstance(node, ast.FunctionDef) and node.name in names:
            node.decorator_list = []
            mod = ast.Module(body=[node], type_ignores=[])
            exec(compile(mod, str(APP), "exec"), ns)
            found.add(node.name)
    assert found == set(names), set(names) - found
    return ns


# ── ⑥ 資料品質 ──────────────────────────────────────────────────────────────

def tle_df(con, norad: int, d0: str | None = None, d1: str | None = None, tail: int | None = None) -> pd.DataFrame:
    """同 app load_tle 的查詢與排序；期間篩選同 app（epoch 比較）。"""
    df = con.execute(
        "SELECT epoch_utc AS epoch, sma_km, inclination_deg, eccentricity, "
        "raan_deg, argp_deg, mean_anomaly_deg, bstar, line1, line2 FROM raw_tle_archive "
        "WHERE norad_id=? ORDER BY epoch_utc, line1 NULLS LAST, line2 NULLS LAST, sma_km", [norad]).fetchdf()
    df["epoch"] = pd.to_datetime(df["epoch"], utc=True)
    if d0:
        df = df[df["epoch"] >= pd.Timestamp(d0, tz="UTC")]
    if d1:
        df = df[df["epoch"] <= pd.Timestamp(d1, tz="UTC")]
    if tail:
        df = df.tail(tail)
    return df.reset_index(drop=True)


def edge_df() -> pd.DataFrame:
    """人工邊界案例：NaN、離心率／半長軸／傾角越界、檢查碼錯、B* 極端、重複 epoch（亂序）、Δi 跳變、缺口。"""
    good1 = "1 25544U 98067A   26001.00000000  .00016717  00000-0  10270-3 0  9005"
    good2 = "2 25544  51.6400 208.9163 0006317  69.9862  25.2906 15.49550000    04"

    def fix(line):
        s = 0
        for ch in line[:68]:
            if ch.isdigit():
                s += int(ch)
            elif ch == "-":
                s += 1
        return line[:68] + str(s % 10)

    g1, g2 = fix(good1), fix(good2)
    bad2 = g2[:68] + str((int(g2[68]) + 1) % 10)
    t0 = pd.Timestamp("2026-01-01T00:00:00Z")
    rows = [
        # (小時偏移, sma, inc, ecc, bstar, line1, line2)
        (0.0, 6790.0, 51.64, 0.0006, 1e-4, g1, g2),
        (8.0, 6790.1, 51.64, 0.0006, 1e-4, g1, g2),
        (8.0 + 30 / 3600, 6790.2, 51.64, 0.0006, 1e-4, g1, g2),      # 30 s → 重複
        (8.0, 6790.15, 51.64, 0.0006, 1e-4, g1, g2),                  # 完全相同 epoch（穩定排序）
        (16.0, float("nan"), 51.64, 0.0006, 1e-4, g1, g2),            # NaN
        (24.0, 6790.0, 51.64, 1.2, 1e-4, g1, g2),                     # ecc≥1
        (32.0, 6000.0, 51.64, -0.01, 1e-4, g1, g2),                   # sma≤RE、ecc<0
        (40.0, 600000.0, 181.0, 0.0006, 1e-4, g1, g2),                # sma>上限、inc>180
        (48.0, 6790.0, 51.64, 0.0006, 1e-4, g1, bad2),                # 檢查碼錯
        (56.0, 6790.0, 55.0, 0.0006, 1e-4, g1, g2),                   # Δi>3
        (200.0, 6790.0, 55.0, 0.0006, 2.5, g1, g2),                   # 缺口＋B*
        (208.0, 6790.0, 55.0, 0.0006, -150.0, g1, "short line"),      # B*、短行不判
        (216.0, 6790.0, 55.0, 0.0006, float("nan"), g1[:68] + "X", g2),  # 末位非數字 → 錯
        (224.0, 6790.0, 55.0, 0.0006, 0.00012345, None, None),        # 無行資料
        (232.0, 6790.0, -1.0, 0.0006, 1.04999, g1, g2),               # inc<0、bstar=1.0
        (240.0, 6790.0, 55.0, 0.99999, 123456.0, g1, g2),
    ]
    return pd.DataFrame({
        "epoch": [t0 + pd.Timedelta(hours=h) for h, *_ in rows],
        "sma_km": [r[1] for r in rows], "inclination_deg": [r[2] for r in rows],
        "eccentricity": [r[3] for r in rows], "bstar": [r[4] for r in rows],
        "line1": [r[5] for r in rows], "line2": [r[6] for r in rows],
    })


def quality_case(name: str, df: pd.DataFrame, lines: bool = True) -> dict:
    inp = df.copy()
    if not lines:
        inp = inp.drop(columns=[c for c in ("line1", "line2") if c in inp.columns])
    au = dqa.audit_tles(inp)
    s = dqa.summarize(au)
    return {
        "name": name, "has_lines": lines,
        "input": {"epoch_ns": ns_col(df["epoch"]), "sma_km": fcol(df["sma_km"]),
                  "inclination_deg": fcol(df["inclination_deg"]), "eccentricity": fcol(df["eccentricity"]),
                  "bstar": fcol(df["bstar"]),
                  "line1": strcol(df["line1"]) if "line1" in df else None,
                  "line2": strcol(df["line2"]) if "line2" in df else None},
        "output": {"epoch_ns": ns_col(au["epoch"]), "sma_km": fcol(au["sma_km"]),
                   "flag": list(au["quality_flag"]), "reason": list(au["quality_reason"])},
        "summary": {"n": s["n"], "good": int(s["good"]), "suspect": int(s["suspect"]),
                    "rejected": int(s["rejected"]), "n_dup": s["n_dup"], "frac_good": s["frac_good"],
                    "top_reason": [[k, int(v)] for k, v in s["top_reason"].items()]},
    }


def export_quality(con) -> None:
    cases = [
        quality_case("edge", edge_df()),
        quality_case("edge_no_lines", edge_df(), lines=False),
        quality_case("44349_2024H1", tle_df(con, 44349, "2024-01-01", "2024-06-30")),
        quality_case("66666_2026Q1", tle_df(con, 66666, "2026-01-01", "2026-03-31")),
        quality_case("42920_dups", tle_df(con, 42920, "2026-03-15", "2026-05-15")),
        quality_case("69813_bstar", tle_df(con, 69813, tail=300)),
    ]
    dump("quality", {"cases": cases})


# ── ⑦ 星系異常 ──────────────────────────────────────────────────────────────

def constellation_case(con, cn: str, days: int) -> dict:
    pat = ca.CONSTELLATIONS[cn]
    mx = con.execute("SELECT MAX(epoch_utc) FROM raw_tle_archive WHERE UPPER(object_name) LIKE ?", [pat]).fetchone()[0]
    date1 = pd.Timestamp(mx)
    date0 = date1 - _dt.timedelta(days=days)
    df = ca.load_constellation(str(DB), pat, date0, date1)
    return analyze_case(f"{cn}_{days}d", df, extra={"constellation": cn, "pattern": pat,
                                                     "d0": str(date0), "d1": str(date1)})


def analyze_case(name: str, df: pd.DataFrame, extra: dict | None = None, K=None) -> dict:
    R = ca.analyze(df, K=K)
    snap, planes, batch, formation = R["snap"], R["planes"], R["batch"], R["formation"]
    return {
        "name": name, **(extra or {}), "K_in": K,
        "input": {"norad_id": [int(v) for v in df["norad_id"]], "epoch_ns": ns_col(df["epoch"]),
                  "sma_km": fcol(df["sma_km"]), "inclination_deg": fcol(df["inclination_deg"]),
                  "raan_deg": fcol(df["raan_deg"]), "argp_deg": fcol(df["argp_deg"]),
                  "mean_anomaly_deg": fcol(df["mean_anomaly_deg"])},
        "snap": {"norad_id": [int(v) for v in snap.index], "di": fcol(snap["di"]), "u": fcol(snap["u"]),
                 "plane": list(snap["plane"])},
        "planes": {"plane": list(planes["plane"]), "n": [int(v) for v in planes["n"]],
                   "raan_mean": fcol(planes["raan_mean"]), "inc_mean": fcol(planes["inc_mean"]),
                   "di_std_deg": fcol(planes["di_std_deg"]), "di_absmax_deg": fcol(planes["di_absmax_deg"]),
                   "flag": [bool(v) for v in planes["flag_plane_incoherent"]]},
        "batch": {"day": [str(v) for v in batch["day"]], "n": [int(v) for v in batch["n_maneuvering"]],
                  "flag": [bool(v) for v in batch["flag_batch"]]},
        "formation": {"plane": list(formation["plane"]), "n": [int(v) for v in formation["n"]],
                      "slot_deg": fcol(formation["slot_deg"]),
                      "phase_resid_std_deg": fcol(formation["phase_resid_std_deg"]),
                      "n_outliers": [int(v) for v in formation["n_outliers"]]},
        "K": float(R["K"]),
    }


def synthetic_constellation() -> pd.DataFrame:
    """人工星系：3 殼層 × 數個 RAAN 面；含 NaN 根數、同日批量 Δa、相位離群、RAAN 跨 360。"""
    rng = np.random.default_rng(7)
    rows = []
    t0 = pd.Timestamp("2026-06-01T00:00:00Z")
    nid = 80000
    for inc in (53.0, 53.2, 70.0, 97.6):
        for raan in (2.0, 7.5, 358.9, 181.0):
            for k in range(6):
                nid += 1
                u0 = k * 60.0 + (25.0 if k == 3 and inc == 53.0 else 0.0)
                for step in range(6):
                    t = t0 + pd.Timedelta(hours=12 * step + (nid % 5))
                    sma = 6928.0 + rng.normal(0, 0.2) + (5.0 if (step == 3 and nid % 3 == 0) else 0.0)
                    i_ = inc + (0.05 * step if nid % 7 == 0 else 0.0) + rng.normal(0, 1e-4)
                    rows.append((nid, t, sma, i_, (raan + 0.5 * step) % 360, 10.0 * k, (u0 - 10.0 * k + 3 * step) % 360))
    df = pd.DataFrame(rows, columns=["norad_id", "epoch", "sma_km", "inclination_deg", "raan_deg",
                                     "argp_deg", "mean_anomaly_deg"])
    df.loc[5, "raan_deg"] = np.nan            # 末筆以外的 NaN：first/last 跳過 NaN
    df.loc[11, "argp_deg"] = np.nan           # 某顆末筆 argp NaN → 改用前一筆非 NaN
    df.loc[17, "inclination_deg"] = np.nan
    return df


def export_constellation(con) -> None:
    cases = [
        analyze_case("synthetic", synthetic_constellation()),
        analyze_case("synthetic_K3", synthetic_constellation(), K=3),
        constellation_case(con, "Kuiper", 5),
        constellation_case(con, "Iridium", 7),
    ]
    names = ["STARLINK-1234", "0 ONEWEB-0012", "QIANFAN-5", "FORMOSAT-5", "", "YAOGAN-30 F", "FLOCK 4P-1",
             "SKYSAT-C1", "SPACEMOBILE-001", "starlink-30000"]
    src = APP.read_text(encoding="utf-8")
    tree = ast.parse(src)
    ns = {"ca": ca}
    for node in tree.body:
        if isinstance(node, ast.FunctionDef) and node.name == "_detect_constellation":
            exec(compile(ast.Module(body=[node], type_ignores=[]), str(APP), "exec"), ns)
    detect = [[n, ns["_detect_constellation"](n)] for n in names]
    dump("constellation", {"cases": cases, "detect": detect,
                           "constellations": [[k, v] for k, v in ca.CONSTELLATIONS.items()]})


# ── ④ 艦隊統計＋頁首 KPI ───────────────────────────────────────────────────

def load_truth() -> pd.DataFrame:
    """同 app load_truth。"""
    g = sorted((DATA / "meme_truth").glob("transitions_full_*.csv"))
    t = pd.read_csv(g[-1])
    t["t_to"] = pd.to_datetime(t["t_to"], utc=True)
    return t


def fleet_rates(truth: pd.DataFrame) -> list[float]:
    """照抄 app ④（_SHOW_FLEET_STATS 區塊；µs→ns 修正後）。"""
    med = truth[truth["da_severity"].isin(["medium", "large"])].copy()
    rates = []
    for s, g in med.groupby("sat_name"):
        tt = np.sort(g["t_to"].dt.as_unit("ns").astype("int64").to_numpy())
        span_d = max((tt[-1] - tt[0]) / 3.6e12 / 24, 1) if len(tt) > 1 else 1
        n_ep = 1 + int((np.diff(tt) > 48 * 3.6e12).sum()) if len(tt) > 1 else len(tt)
        rates.append(n_ep / span_d * 30)
    return rates


def export_fleet(con) -> None:
    fns = app_functions("fleet_quality_good_pct", "fleet_suspected_deorbiting",
                        "fleet_monthly_maneuver_count", "bootstrap_ci")
    truth = load_truth()
    latest = truth["t_to"].max()
    med = truth[truth["da_severity"].isin(["medium", "large"])]
    # 嵌入：medium/large 列（依衛星分組）＋一筆 small 標記 truth 最新時間
    grp = {}
    for s, g in med.groupby("sat_name", sort=False):
        grp[s] = {"t_to_ns": ns_col(g["t_to"]), "sev": [v[0] for v in g["da_severity"]]}
    truth_in = {"groups": grp, "latest_ns": int(latest.as_unit("ns").value)}

    rates = fleet_rates(truth)
    m, lo, hi = fns["bootstrap_ci"](np.array(rates))
    boots = []
    for vals, seed, n in [(rates[:7], 0, 200), (rates[:2], 3, 50), ([1.5], 0, 10), ([], 0, 10),
                          ([1.0, float("nan"), 2.0, 4.0], 11, 300), (rates, 123, 500)]:
        r = fns["bootstrap_ci"](np.array(vals, float), n=n, seed=seed)
        boots.append({"values": fcol(vals), "seed": seed, "n": n, "out": [fnum(x) for x in r]})

    monthly = []
    for now in [latest + pd.Timedelta(days=1), latest + pd.Timedelta(days=10), pd.Timestamp("2026-12-28T00:00:00Z"),
                pd.Timestamp("2026-07-01T00:00:00Z")]:
        _TS.fixed = now
        for days in (30, 7):
            ne, nsat, lt = fns["fleet_monthly_maneuver_count"](truth, days=days)
            monthly.append({"now_ns": int(now.as_unit("ns").value), "days": days, "n_events": ne, "n_sats": nsat,
                            "latest_ns": int(lt.as_unit("ns").value) if lt is not None else None})
    _TS.fixed = None

    # 艦隊近 30 天 TLE（同 app load_fleet_recent_tle）：取 registry 排序後前 60 顆，嵌入資料
    reg = pd.read_csv(DATA / "url_registry.csv", usecols=["norad_id", "sat_name"]).drop_duplicates("norad_id")
    ids = tuple(sorted(int(n) for n in reg["norad_id"]))
    sub = ids[:60]
    ids_str = ",".join(str(n) for n in sub)
    ft = con.execute(
        f"SELECT norad_id, epoch_utc AS epoch, sma_km, inclination_deg, eccentricity, "
        f"raan_deg, bstar FROM raw_tle_archive "
        f"WHERE norad_id IN ({ids_str}) AND epoch_utc >= TIMESTAMP '2026-12-27 00:00:00' - INTERVAL '30 days' "
        f"ORDER BY norad_id, epoch_utc").fetchdf()
    ft["epoch"] = pd.to_datetime(ft["epoch"], utc=True)
    good_pct, n_aud = fns["fleet_quality_good_pct"](ft)
    n_de, n_chk = fns["fleet_suspected_deorbiting"](ft)
    n_de3, n_chk3 = fns["fleet_suspected_deorbiting"](ft, window_days=3)
    # 衰減情境：人工三顆（持續下降、含跳變、B* 負）
    t0 = pd.Timestamp("2026-12-01T00:00:00Z")
    syn = []
    for nid, da, jump, b in [(1, -0.5, False, 1e-4), (2, -0.5, True, 1e-4), (3, -0.5, False, -1e-4), (4, -0.1, False, 1e-4),
                             (5, -0.5, False, float("nan"))]:
        for k in range(20):
            syn.append((nid, t0 + pd.Timedelta(hours=8 * k), 6700 + da * k - (3.0 if jump and k > 15 else 0.0),
                        53.0, 0.001, 10.0, b))
    syn = pd.DataFrame(syn, columns=["norad_id", "epoch", "sma_km", "inclination_deg", "eccentricity", "raan_deg", "bstar"])
    syn_de = fns["fleet_suspected_deorbiting"](syn)

    def ftle(df):
        return {"norad_id": [int(v) for v in df["norad_id"]], "epoch_ns": ns_col(df["epoch"]),
                "sma_km": fcol(df["sma_km"]), "inclination_deg": fcol(df["inclination_deg"]),
                "eccentricity": fcol(df["eccentricity"]), "raan_deg": fcol(df["raan_deg"]), "bstar": fcol(df["bstar"])}

    dump("fleet", {
        "truth": truth_in, "registry": {"norad_id": [int(v) for v in reg["norad_id"]], "sat_name": list(reg["sat_name"])},
        "rates": rates, "bootstrap_main": [m, lo, hi], "bootstrap_cases": boots, "monthly": monthly,
        "fleet_tle": ftle(ft), "quality": [fnum(good_pct), n_aud], "deorbit": [n_de, n_chk], "deorbit_3d": [n_de3, n_chk3],
        "deorbit_synth": {"tle": ftle(syn), "out": list(syn_de)},
    })


# ── ⑩ 合成 TLE ──────────────────────────────────────────────────────────────

def synth_batch(n_sat, n_days, cadence, man_frac, alt_lo, alt_hi, inc_lo, inc_hi, dv_lo, dv_hi, noise, seed):
    """照抄 app ⑩ 按下「產生」後的迴圈（回傳 (out, n_man, n_tles)）。"""
    from synthetic_tle import (ManeuverParams, ManeuverType, NoiseLevel,
                               OrbitalElements, generate_sequence,
                               generate_training_pair, seq_to_tle_text)
    R_E = 6378.137
    rng = np.random.default_rng(seed)
    n_tles = max(3, int(round(n_days / (cadence / 24.0))))
    ep0 = _dt.datetime(2026, 5, 1, tzinfo=_dt.timezone.utc)
    nl = getattr(NoiseLevel, noise)
    mtypes = list(ManeuverType)
    texts, n_man = [], 0
    for k in range(n_sat):
        start = OrbitalElements(
            sma_km=R_E + rng.uniform(alt_lo, alt_hi),
            ecc=rng.uniform(0, 0.002), inc_deg=rng.uniform(inc_lo, inc_hi),
            raan_deg=rng.uniform(0, 360), argp_deg=rng.uniform(0, 360),
            ma_deg=rng.uniform(0, 360), epoch=ep0,
            bstar=rng.uniform(1e-5, 3e-4), norad_id=90000 + k)
        if rng.random() < man_frac:
            mp = ManeuverParams(
                maneuver_type=mtypes[int(rng.integers(0, len(mtypes)))],  # rng.choice(list) 會轉成 numpy 字串陣列而失去 Enum（2026-12-28 修正；亂數消耗相同）
                dv_m_s=float(rng.uniform(dv_lo, dv_hi)),
                delta_t_days=float(rng.uniform(n_days * 0.3, n_days * 0.7)),
                dv_prograde_fraction=1.0, target_sma_km=None)
            before, after = generate_training_pair(
                start, mp, n_before=n_tles // 2, n_after=n_tles - n_tles // 2,
                dt_days=cadence / 24.0, noise_level=nl, rng=rng)
            seq = before + after
            n_man += 1
        else:
            seq = generate_sequence(start, n_tles, dt_days=cadence / 24.0,
                                    noise_level=nl, rng=rng)
        texts.append(seq_to_tle_text(seq, f"SYNTH-{90000 + k}"))
    out = "\n".join(texts)
    return out, n_man, n_tles


def export_synth() -> None:
    params = [
        # n_sat, n_days, cadence, man_frac, alt_lo, alt_hi, inc_lo, inc_hi, dv_lo, dv_hi, noise, seed
        (4, 26, 8.0, 0.5, 500, 600, 52, 55, 0.5, 5.0, "MEDIUM", 42),          # app 預設（縮小顆數）
        (24, 5, 12.0, 1.0, 300, 1200, 0, 100, 0.1, 50.0, "HIGH", 7),          # 全機動、各機動類型
        (6, 3, 24.0, 0.0, 380, 420, 97, 99, 0.5, 5.0, "LOW", 0),             # 無機動、n_tles=3 下限
        (8, 9, 5.0, 0.6, 650, 700, 40, 60, 20.0, 50.0, "MEDIUM", 99999),
    ]
    cases = []
    for p in params:
        out, n_man, n_tles = synth_batch(*p)
        keys = ["n_sat", "n_days", "cadence", "man_frac", "alt_lo", "alt_hi", "inc_lo", "inc_hi", "dv_lo", "dv_hi",
                "noise", "seed"]
        cases.append({"params": dict(zip(keys, p)), "text": out, "n_man": n_man, "n_tles": n_tles})
    # timedelta(days=float) 微秒捨入（C 版 datetime）
    tds = [0.0, 1 / 3, -1 / 3, 8 / 24, -(12 * 8 / 24), 7.123456789, -7.123456789, 1e-7, 2.5e-6, -2.5e-6,
           0.5e-6 / 86400, 1.5e-6 / 86400, 12.9999999999, 26 * 0.3 + 0.123]
    td = [[d, int(_dt.timedelta(days=d) / _dt.timedelta(microseconds=1))] for d in tds]
    dump("synth", {"cases": cases, "timedelta_us": td})


# ── 亂數 ────────────────────────────────────────────────────────────────────

def export_rng() -> None:
    out = []
    for seed in (0, 1, 42, 12345, 99999, 2**32 + 5, 2**64 + 3):
        g = np.random.default_rng(seed)
        raw = [str(v) for v in g.bit_generator.random_raw(8)]
        g = np.random.default_rng(seed)
        mix = []
        for k in range(300):  # 交錯各種抽樣，檢查 uint32 緩衝延續
            r = k % 6
            if r == 0:
                mix.append(["random", g.random()])
            elif r == 1:
                mix.append(["uniform", g.uniform(-3.5, 1200.0)])
            elif r == 2:
                mix.append(["int6", int(g.integers(0, 6))])
            elif r == 3:
                mix.append(["normal", g.normal(0, 0.15)])
            elif r == 4:
                mix.append(["choice7", [int(v) for v in g.integers(0, 7, size=5)]])
            else:
                mix.append(["int1e9", int(g.integers(0, 1_000_000_007))])
        g = np.random.default_rng(seed)
        nrm = g.standard_normal(20000)
        tail = [[i, float(v)] for i, v in enumerate(nrm) if abs(v) > 3.3]
        out.append({"seed": str(seed), "raw_u64": raw, "mix": mix, "normal_head": [float(v) for v in nrm[:200]],
                    "normal_sum": float(np.sum(nrm)), "normal_tail": tail, "n_normal": len(nrm)})
    dump("rng", {"seeds": out})


def main() -> None:
    import duckdb
    print(f"匯出至 {OUT}")
    export_rng()
    export_synth()
    con = duckdb.connect(str(DB), read_only=True)
    export_quality(con)
    export_constellation(con)
    export_fleet(con)
    con.close()


if __name__ == "__main__":
    main()
