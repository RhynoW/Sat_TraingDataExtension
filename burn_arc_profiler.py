#!/usr/bin/env python3
"""
burn_arc_profiler.py — MEME 檔內推力弧剖面器 + 相鄰檔「新機動計畫上傳」偵測器
==============================================================================
背景（期中報告 §11 先導實驗）：SpaceX 把計畫機動預先編入精密星曆，故「相鄰檔比對」
只量得定軌/計畫更新雜訊（~100–250 m）；正確作法是「檔內比對」——由每檔逐分鐘 r,v
以活力積分算瞬時半長軸 a(t)，推力弧以 a 的爬升直接顯現。

差分尺度（2026-08 兩度修訂，兩次都有實測依據）：
  1. 改版前寫死 30 分。搭配有 2/rev 殘留的平滑（見 smooth_sma），偵出的弧幾乎
     全為假訊號。
  2. 一度改為寫死 180 分。SNR 確實提升，但 **180 分對 91-96 分的軌道週期是
     1.875 圈、非整數圈**，會把殘留的 k/rev 諧波混疊成**虛假的相位結構**
     —— 實測弧起點緯度幅角的平均方向隨差分尺度在 110-346 度間亂跳、
     顯著性在 p=1.6e-12 與 p=0.78 間翻轉（見 burn_phase_analysis）。
  3. **現行：每檔依自身軌道週期取整數圈（ARC_LAG_ORBITS，預設 1 圈）。**
     整數圈差分可抵銷所有 k/rev 諧波；且實測 1 圈的 SNR 最高
     （STARLINK-11204：1 圈 18.3、2 圈 11.9、180 分 10.8）。

時刻定位精度約等於差分尺度，即**約 1.5 小時**（1 個軌道週期），非分鐘級。

功能：
  1) 推力弧剖面（per file）：a(t) 以一個軌道週期之滾動平均消 J2 短週期 → 整數圈
     跨距差分超過門檻之連續段合併為 arc，輸出起訖時刻、Δa、換算 ΔV（(Δa/2)·n）。
  2) 計畫上傳偵測（adjacent files）：相鄰發布檔重疊首 10 分鐘的位置差中位數，
     跳出正常帶（NORMAL_BAND_M）即旗標「新機動計畫上傳」。

用法：python burn_arc_profiler.py --sat STARLINK-5846 [--start 2026-07-01 --end 2026-07-10]
輸出：data/benchmark/burn_arcs_<sat>.csv、plan_uploads_<sat>.csv + manifest
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

try:
    sys.stdout.reconfigure(encoding="utf-8")
except Exception:
    pass

import numpy as np
import pandas as pd

from starlink_ephemeris.parser import parse_ephemeris_file
from satdet import record
from satdet.common import HOUR_NS

MU = 398600.4418
RAW_DIR = Path("data/raw")
# 差分跨距，以**軌道圈數**表示。必須為整數，否則會把 k/rev 殘留混疊成假相位結構。
ARC_LAG_ORBITS = 1
# 若設為數字則覆寫 ARC_LAG_ORBITS（僅供參數敏感度比較用；正常使用請留 None）
ARC_LAG_MIN = None
ARC_THR_KM = 0.15         # 【已停用】改版前寫死的 30 分鐘 Δa 門檻，保留供對照
ARC_THR_SIGMA = 4.0       # 自適應門檻＝ARC_THR_SIGMA × 穩健 sigma
ARC_THR_FLOOR_KM = 0.03   # 門檻下限（km），避免極安靜序列把門檻壓到零
NORMAL_BAND_M = 400.0     # 相鄰檔首段位置差正常帶上限（實測 100–250 m）


def osculating_sma(df: pd.DataFrame) -> pd.Series:
    """由 r,v 逐點算瞬時半長軸（vis-viva）。index=UTC 時間。"""
    r = df[["r_x", "r_y", "r_z"]].to_numpy()
    v = df[["v_x", "v_y", "v_z"]].to_numpy()
    rn = np.linalg.norm(r, axis=1)
    a = 1.0 / (2.0 / rn - (v ** 2).sum(1) / MU)
    return pd.Series(a, index=pd.to_datetime(df["t"]))


def orbit_phase(df: pd.DataFrame) -> pd.DataFrame:
    """由 r,v 逐點算升交點赤經 Ω、傾角 i、緯度幅角 u（度）。index=UTC 時間。

    緯度幅角 u = ω + ν，即「衛星在軌道面內轉到哪個角度」。
    burn 相位分析要的是這個座標而非 UTC 牆鐘時間 —— 點火排程若有軌道幾何
    規律（例如固定在升交點附近點火），會顯現在 u 上而非時刻上。
    """
    r = df[["r_x", "r_y", "r_z"]].to_numpy(float)
    v = df[["v_x", "v_y", "v_z"]].to_numpy(float)
    h = np.cross(r, v)
    hn = np.linalg.norm(h, axis=1)
    inc = np.arccos(np.clip(h[:, 2] / hn, -1.0, 1.0))
    raan = np.arctan2(h[:, 0], -h[:, 1])
    sin_i = np.sin(inc)
    num = r[:, 2] / np.where(np.abs(sin_i) < 1e-12, np.nan, sin_i)
    den = r[:, 0] * np.cos(raan) + r[:, 1] * np.sin(raan)
    return pd.DataFrame({
        "u_deg": np.degrees(np.arctan2(num, den)) % 360.0,
        "raan_deg": np.degrees(raan) % 360.0,
        "inc_deg": np.degrees(inc),
    }, index=pd.to_datetime(df["t"]))


def profile_file(path: Path, sat: str) -> pd.DataFrame:
    """單一 MEME 發布檔 → 微弧明細（含起點緯度幅角）。空表示該檔無推力弧。

    相位欄位在此一併算出並隨弧落地，避免日後做相位分析時得重掃 80 GB 原始檔。
    """
    _, df = parse_ephemeris_file(path, sat)
    arcs = profile_arcs(osculating_sma(df))
    if arcs.empty:
        return arcs
    ph = orbit_phase(df)
    idx = ph.index.get_indexer(pd.to_datetime(arcs["t_start"]), method="nearest")
    for c in ("u_deg", "raan_deg", "inc_deg"):
        arcs[c] = ph[c].to_numpy()[idx].round(3)
    return arcs


def arcs_detail(per_file: dict[str, pd.DataFrame]) -> pd.DataFrame:
    """把逐檔微弧攤平為**推力弧明細**——推力弧庫的基本單元。

    這是 merge_file_arcs() 之前的原始顆粒。後者把微弧併成 campaign（電推每軌
    分段點火過瑣），適合看「一次機動作業」；但 campaign 級看不到單次點火的
    時刻與相位，做 burn 相位分析、點火節奏分析都要這一層。

    相鄰 MEME 發布檔大幅重疊，同一條弧會被多個檔看到；此處去重並以
    ``n_files`` 記錄被幾個檔獨立看到（可作為該弧的可信度）。
    """
    rows = []
    for fname, arcs in per_file.items():
        d = arcs.copy()
        d["src_file"] = fname
        rows.append(d)
    if not rows:
        return pd.DataFrame()
    df = pd.concat(rows, ignore_index=True).sort_values("t_start")
    n_seen = df.groupby("t_start")["src_file"].nunique().rename("n_files")
    out = (df.drop_duplicates("t_start")
             .merge(n_seen, on="t_start", how="left")
             .reset_index(drop=True))
    cols = ["t_start", "t_end", "dur_h", "da_km", "dv_ms",
            "u_deg", "raan_deg", "inc_deg", "n_files", "src_file"]
    return out[[c for c in cols if c in out.columns]]


def orbital_period_min(a: pd.Series) -> float:
    """由半長軸中位數估算軌道週期（分鐘）。"""
    return 2.0 * np.pi * np.sqrt(float(a.median()) ** 3 / MU) / 60.0


def arc_lag_minutes(a: pd.Series) -> int:
    """本序列該用的差分跨距（分鐘）。

    預設取 ARC_LAG_ORBITS 個**整數軌道圈**。整數圈是關鍵：差分算子對週期 P 的
    諧波之增益為 2|sin(pi*L/P)|，L 為圈數整數倍時該項歸零，故可一併抵銷 1/rev、
    2/rev、…；非整數圈（例如寫死 180 分 = 1.875 圈）則會留下殘量，並在弧起點的
    相位分布上製造假結構。
    """
    if ARC_LAG_MIN is not None:
        return int(ARC_LAG_MIN)
    return max(3, int(round(ARC_LAG_ORBITS * orbital_period_min(a))))


def smooth_sma(a: pd.Series) -> pd.Series:
    """以「整整一個軌道週期」的滾動平均消去 J2 短週期。週期逐檔由 a 自身估算。

    !! 兩個獨立因素，主次分明（STARLINK-5846 實測，軌道週期 96.06 分）：

      平滑方式                       殘餘峰對峰    30 分差分 P95
      raw（未平滑）                   16.975 km          --
      median(97)  <- 改版前寫死        1.040 km      0.932 km
      median(96)  = 整數週期           0.141 km      0.076 km
      mean(96)    = 整數週期           0.063 km      0.028 km

    **主因是視窗長度寫死**：97 分對 96.06 分的週期是 1.0098 倍，近 1% 的失配
    就讓 J2 的 2/rev 主項大量殘留（殘餘主週期 47.8 分 = 週期之半），使 30 分鐘
    差分有 **57.4%** 的取樣點超過當時 0.15 km 的門檻 —— 據此偵出的「推力弧」
    幾乎全是假訊號（正負交替、間隔四分之一軌道、u 每次跳 90 度）。
    光是把視窗改成整數週期（仍用中位）即降 7.4 倍。

    **次因是中位 vs 平均**：同一正確視窗下平均再優於中位 2.2 倍 —— 對恰好一個
    週期的任何諧波，算術平均是**精確**抵銷，中位數只是近似。故採整週期平均。
    """
    w = max(3, int(round(orbital_period_min(a))))   # MEME 取樣間隔為 60 秒
    return a.rolling(w, center=True).mean().dropna()


def arc_threshold(da: pd.Series) -> float:
    """由差分序列自身的雜訊訂門檻：ARC_THR_SIGMA × 穩健 sigma，並設下限。

    改版前寫死 0.15 km。在修正平滑後，該值遠高於真實訊號 —— 實測
    STARLINK-5846 三十天內 a 的總變化僅 0.193 km、30 分鐘 |Δa| 最大 0.093 km，
    寫死門檻會一條都偵不到。故改為自適應。
    """
    mad = float((da - da.median()).abs().median())
    sigma = 1.4826 * mad
    return max(ARC_THR_SIGMA * sigma, ARC_THR_FLOOR_KM)


def profile_arcs(a: pd.Series, thr_km: float | None = None) -> pd.DataFrame:
    """平滑 a(t) → 30 分鐘差分 → 連續超門檻段合併為推力弧。

    thr_km 未給時由 arc_threshold() 依該序列自身雜訊決定。
    """
    med = smooth_sma(a)
    lag = arc_lag_minutes(a)
    da = med.diff(lag)
    thr = arc_threshold(da.dropna()) if thr_km is None else thr_km
    hot = da.abs() > thr
    arcs = []
    start = None
    for t, h in hot.items():
        if h and start is None:
            start = t
        elif not h and start is not None:
            seg = med.loc[start:t]
            arcs.append({"t_start": start, "t_end": t,
                         "dur_h": round((t - start).total_seconds() / 3600, 2),
                         "da_km": round(float(seg.iloc[-1] - seg.iloc[0]), 3)})
            start = None
    if start is not None:
        seg = med.loc[start:]
        arcs.append({"t_start": start, "t_end": med.index[-1],
                     "dur_h": round((med.index[-1] - start).total_seconds() / 3600, 2),
                     "da_km": round(float(seg.iloc[-1] - seg.iloc[0]), 3)})
    out = pd.DataFrame(arcs)
    if not out.empty:
        a_mid = float(med.median())
        n = np.sqrt(MU / a_mid ** 3)
        out["dv_ms"] = (out["da_km"].abs() / 2 * n * 1000).round(4)   # 式(8)
    return out


def merge_file_arcs(per_file: dict[str, pd.DataFrame], gap_h: float = 6.0) -> pd.DataFrame:
    """聚合為「推力機動作業」：電推進以每軌分段點火，微結構過瑣；將相隔 < gap_h 的
    micro-arc 併為一個 campaign，輸出起訖、淨 Δa、峰值單步時刻（最強推力弧中心）。"""
    rows = []
    for fname, arcs in per_file.items():
        for _, r in arcs.iterrows():
            rows.append({**r, "src_file": fname})
    if not rows:
        return pd.DataFrame()
    df = pd.DataFrame(rows).drop_duplicates("t_start").sort_values("t_start").reset_index(drop=True)
    camps = []
    cur = None
    for _, r in df.iterrows():
        if cur is None:
            cur = {"t_start": r["t_start"], "t_end": r["t_end"],
                   "peak_da": r["da_km"], "peak_t": r["t_start"], "n_arcs": 1}
        elif (r["t_start"] - cur["t_end"]).total_seconds() / 3600 < gap_h:
            cur["t_end"] = r["t_end"]; cur["n_arcs"] += 1
            if abs(r["da_km"]) > abs(cur["peak_da"]):
                cur["peak_da"] = r["da_km"]; cur["peak_t"] = r["t_start"]
        else:
            camps.append(cur)
            cur = {"t_start": r["t_start"], "t_end": r["t_end"],
                   "peak_da": r["da_km"], "peak_t": r["t_start"], "n_arcs": 1}
    if cur:
        camps.append(cur)
    return pd.DataFrame(camps)


def plan_upload_scan(files: list[Path], sat: str) -> pd.DataFrame:
    """相鄰檔重疊首 10 分鐘位置差中位數；> NORMAL_BAND_M 旗標計畫上傳。"""
    dfs = []
    for f in files:
        _, df = parse_ephemeris_file(f, sat)
        dfs.append((f.name, df.set_index(pd.to_datetime(df["t"]))))
    rows = []
    for (na, A), (nb, B) in zip(dfs[:-1], dfs[1:]):
        common = A.index.intersection(B.index)[:10]
        if len(common) == 0:
            continue
        d = np.linalg.norm(A.loc[common, ["r_x", "r_y", "r_z"]].to_numpy()
                           - B.loc[common, ["r_x", "r_y", "r_z"]].to_numpy(), axis=1)
        dm = float(np.median(d)) * 1000.0   # m
        rows.append({"file_prev": na, "file_next": nb, "first10min_diff_m": round(dm, 1),
                     "flag_new_plan": dm > NORMAL_BAND_M})
    return pd.DataFrame(rows)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sat", required=True, help="衛星名（data/raw/ 目錄名），如 STARLINK-5846")
    ap.add_argument("--start", default=None)
    ap.add_argument("--end", default=None)
    args = ap.parse_args()

    d = RAW_DIR / args.sat
    files = sorted(d.glob("*.txt"))
    if args.start:
        files = [f for f in files if f.stem >= args.start]
    if args.end:
        files = [f for f in files if f.stem <= args.end + "T99"]
    if not files:
        print(f"{d} 無檔案"); sys.exit(1)
    print(f"{args.sat}: {len(files)} 個 MEME 發布檔（{files[0].stem} ~ {files[-1].stem}）")

    # 1) 推力弧剖面
    per_file = {}
    for f in files:
        a = profile_file(f, args.sat)
        if not a.empty:
            per_file[f.name] = a
    detail = arcs_detail(per_file)
    arcs = merge_file_arcs(per_file)
    print()
    print(f"=== 推力弧明細：{len(detail)} 條微弧（去重後；差分 {ARC_LAG_ORBITS} 個軌道圈）===")
    if not detail.empty:
        print(f"  單弧時長 dur_h：中位 {detail['dur_h'].median():.2f}｜max {detail['dur_h'].max():.2f}")
        print(f"  單弧 |Δa| km  ：中位 {detail['da_km'].abs().median():.3f}｜max {detail['da_km'].abs().max():.3f}")
        if "u_deg" in detail:
            print(f"  起點緯度幅角 u：中位 {detail['u_deg'].median():.1f}°")
    print(f"\n=== 推力機動作業剖面（聚合後 {len(arcs)} 個 campaign；電推每軌分段點火已併）===")
    if not arcs.empty:
        show = arcs.copy()
        show["起"] = show["t_start"].dt.strftime("%m-%d %H:%M")
        show["訖"] = show["t_end"].dt.strftime("%m-%d %H:%M")
        show["峰值單步時刻"] = show["peak_t"].dt.strftime("%m-%d %H:%M")
        show["含弧數"] = show["n_arcs"]; show["峰值Δa_km"] = show["peak_da"]
        print(show[["起", "訖", "峰值單步時刻", "峰值Δa_km", "含弧數"]].to_string(index=False))

    # 2) 計畫上傳偵測
    up = plan_upload_scan(files, args.sat)
    n_flag = int(up["flag_new_plan"].sum()) if not up.empty else 0
    if not up.empty:
        print(f"\n=== 計畫上傳偵測（{len(up)} 對相鄰檔）===")
        print(f"  首 10 分鐘位置差：中位 {up['first10min_diff_m'].median():.0f} m、"
              f"P95 {up['first10min_diff_m'].quantile(0.95):.0f} m、最大 {up['first10min_diff_m'].max():.0f} m")
        print(f"  超過正常帶（>{NORMAL_BAND_M:.0f} m）旗標：{n_flag} 次")
        for _, r in up[up["flag_new_plan"]].iterrows():
            print(f"    {r['file_prev'][:16]} → {r['file_next'][:16]}  差 {r['first10min_diff_m']:.0f} m")

    out_dir = Path("data/benchmark")
    fa = out_dir / f"burn_arcs_{args.sat}.csv"
    fd = out_dir / f"burn_arcs_detail_{args.sat}.csv"
    fu = out_dir / f"plan_uploads_{args.sat}.csv"
    arcs.to_csv(fa, index=False, encoding="utf-8-sig")
    detail.to_csv(fd, index=False, encoding="utf-8-sig")
    up.to_csv(fu, index=False, encoding="utf-8-sig")
    record("burn_arc_profiler",
           inputs={"raw_dir": d, "n_files": len(files)},
           params={"arc_lag_orbits": ARC_LAG_ORBITS, "arc_lag_min_override": ARC_LAG_MIN,
                   "arc_thr_sigma": ARC_THR_SIGMA, "arc_thr_floor_km": ARC_THR_FLOOR_KM,
                   "normal_band_m": NORMAL_BAND_M, "sat": args.sat},
           outputs={"burn_arcs": fa, "burn_arcs_detail": fd, "plan_uploads": fu})
    print()
    print(f"輸出 → {fa}")
    print(f"     → {fd}")
    print(f"     → {fu}")


if __name__ == "__main__":
    main()
