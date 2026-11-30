#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""NRLMSIS 阻力殘差與高度／F10.7／F10.7A／Ap 關聯分析（2026-11-30，回應期末審查黃處長提問）。

A. NRLMSIS 2.1 敏感度（pymsis 直接計算）：密度、標高對高度；F10.7（當日）、F10.7A（81 日中心平均）、Ap 之彈性。
B. 實測對數殘差 r = ln(ρ_實測/ρ_NRLMSIS)：STORM-AI 逐時資料（research_202609/stormai/out/msis_hourly_ctx.parquet，
   GRACE-1/2、GRACE-FO1、Swarm-A/B/C 加速儀／GPS 反演之軌道平均密度 vs 本專案軌道平均口徑 P2）；
   高度×F10.7 分箱與交互項迴歸；以月為區塊之 bootstrap 估計係數不確定度。
C. 本專案 TLE 阻力殘差（drag_residual，半長軸口徑）：93 顆非機動物件、2024-04～06（含 Gannon 磁暴），
   research_202609/stormai/out/drag_transitions.parquet；依近地點高度分箱。
輸出：本資料夾 fig_*.png、tab_*.csv、summary.json。
"""
from __future__ import annotations

import json
from pathlib import Path

import duckdb
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib import font_manager as fm
import numpy as np
import pandas as pd
import pymsis

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SA = ROOT / "research_202609" / "stormai"
FONT = ROOT / "assets" / "fonts" / "NotoSansTC-Regular.ttf"
fm.fontManager.addfont(str(FONT))
plt.rcParams.update({"font.family": fm.FontProperties(fname=str(FONT)).get_name(), "axes.unicode_minus": False,
                     "figure.dpi": 150, "savefig.bbox": "tight", "axes.grid": True, "grid.alpha": 0.3})
OK = "#0072B2"; OR = "#D55E00"; GR = "#009E73"; GY = "#555555"
S: dict = {}


# ───────────────────────── A. NRLMSIS 2.1 敏感度 ─────────────────────────
def msis_global(alt, f, fa, ap, when=np.datetime64("2024-03-20T12:00")):
    """固定時刻，對緯度 −80～80（9 點）× 經度 12 點（涵蓋全部地方時）取平均之總質量密度 (kg/m³)。"""
    lats = np.linspace(-80, 80, 9); lons = np.arange(0, 360, 30)
    alt = np.atleast_1d(alt).astype(float)
    L, O, A = np.meshgrid(lats, lons, alt, indexing="ij")
    n = L.size
    r = pymsis.calculate(np.repeat(when, n), O.ravel(), L.ravel(), A.ravel(),
                         np.full(n, f, float), np.full(n, fa, float), np.tile(np.full(7, ap, float), (n, 1)),
                         version=2.1)
    rho = np.asarray(r)[..., 0].reshape(L.shape)
    return np.exp(np.log(rho).mean(axis=(0, 1)))        # 幾何平均（密度近對數常態）


def part_a():
    h = np.arange(200, 1001, 10.0)
    cases = [(70, 70, 4, "F10.7=F10.7A=70（太陽極小）", OK), (150, 150, 4, "F10.7=F10.7A=150（中等）", GR),
             (250, 250, 4, "F10.7=F10.7A=250（太陽極大）", OR), (150, 150, 100, "F10.7=150、Ap=100（強磁暴）", GY)]
    fig, ax = plt.subplots(1, 2, figsize=(11, 4.4))
    curves = {}
    for f, fa, ap, lab, c in cases:
        rho = msis_global(h, f, fa, ap)
        curves[(f, fa, ap)] = rho
        ls = "--" if ap > 10 else "-"
        ax[0].semilogy(h, rho, ls, color=c, label=lab)
        H = -1.0 / np.gradient(np.log(rho), h)
        ax[1].plot(h, H, ls, color=c, label=lab)
    ax[0].set_xlabel("高度 (km)"); ax[0].set_ylabel("總質量密度 ρ (kg/m³，對數)"); ax[0].legend(fontsize=8)
    ax[0].set_title("NRLMSIS 2.1 全球平均密度剖面")
    ax[1].set_xlabel("高度 (km)"); ax[1].set_ylabel("局地標高 H = −(d ln ρ/dh)⁻¹ (km)")
    ax[1].set_title("標高隨高度與太陽活動變化"); ax[1].set_ylim(0, 300)
    fig.savefig(HERE / "fig_a1_density_profile.png"); plt.close(fig)

    # 彈性：各高度下，F10.7、F10.7A、Ap 對 ln ρ 的影響（其餘固定於 F=FA=150、Ap=15）
    rows = []
    for alt in (400, 500, 550, 600, 700, 800, 1000):
        base = msis_global(alt, 150, 150, 15)[0]
        dF = np.log(msis_global(alt, 170, 150, 15)[0] / msis_global(alt, 130, 150, 15)[0]) / 40
        dFA = np.log(msis_global(alt, 150, 170, 15)[0] / msis_global(alt, 150, 130, 15)[0]) / 40
        both = np.log(msis_global(alt, 250, 250, 15)[0] / msis_global(alt, 70, 70, 15)[0])
        ap50 = np.log(msis_global(alt, 150, 150, 50)[0] / base)
        ap150 = np.log(msis_global(alt, 150, 150, 150)[0] / base)
        H = -10.0 / np.log(msis_global(alt + 5, 150, 150, 15)[0] / msis_global(alt - 5, 150, 150, 15)[0])
        rows.append({"高度_km": alt, "ρ_kg_m3(F=FA=150,Ap=15)": base, "標高H_km": H,
                     "每+10 sfu F10.7(當日) 密度變化%": 100 * (np.exp(10 * dF) - 1),
                     "每+10 sfu F10.7A(81日) 密度變化%": 100 * (np.exp(10 * dFA) - 1),
                     "F=FA 70→250 密度倍數": np.exp(both),
                     "Ap 15→50 密度倍數": np.exp(ap50), "Ap 15→150 密度倍數": np.exp(ap150),
                     "FA權重占比%": 100 * dFA / (dF + dFA)})
    T = pd.DataFrame(rows)
    T.to_csv(HERE / "tab_a_sensitivity.csv", index=False, encoding="utf-8-sig")
    S["A"] = T.round(4).to_dict(orient="records")

    fig, ax = plt.subplots(figsize=(6.2, 4))
    ax.plot(T["高度_km"], T["F=FA 70→250 密度倍數"], "o-", color=OR, label="F10.7＝F10.7A：70→250")
    ax.plot(T["高度_km"], T["Ap 15→150 密度倍數"], "s-", color=GY, label="Ap：15→150")
    ax.plot(T["高度_km"], T["Ap 15→50 密度倍數"], "^-", color=OK, label="Ap：15→50")
    ax.set_yscale("log"); ax.set_xlabel("高度 (km)"); ax.set_ylabel("密度倍數（對數）")
    ax.set_title("同一輸入變化，高度越高密度相對變化越大"); ax.legend(fontsize=8)
    fig.savefig(HERE / "fig_a2_sensitivity.png"); plt.close(fig)


# ───────────────────────── B. 實測對數殘差 ─────────────────────────
def load_b():
    c = duckdb.connect()
    G = c.execute(f"""SELECT sat, t, ring_alt_mean AS h, R_P2, Rc_P2, ap3_now, ap_day, dst
                      FROM '{(SA / 'out' / 'msis_hourly_ctx.parquet').as_posix()}'
                      WHERE R_P2 > 0 AND isfinite(R_P2)""").fetchdf()
    sw = pd.read_csv(SA / "data" / "SW-All.csv", usecols=["DATE", "F10.7_OBS", "F10.7_OBS_CENTER81"])
    sw["DATE"] = pd.to_datetime(sw["DATE"])
    sw = sw.set_index("DATE")
    day = pd.to_datetime(G["t"]).dt.normalize()
    G["F"] = sw["F10.7_OBS"].reindex(day - pd.Timedelta(days=1)).to_numpy()   # MSIS 慣例：前一日
    G["FA"] = sw["F10.7_OBS_CENTER81"].reindex(day).to_numpy()
    G = G.dropna(subset=["F", "FA", "h"]).reset_index(drop=True)
    G["r"] = np.log(G["R_P2"])
    G["rc"] = np.log(G["Rc_P2"])
    G["month"] = pd.to_datetime(G["t"]).dt.to_period("M").astype(str)
    return G


def ols(X, y):
    beta, *_ = np.linalg.lstsq(X, y, rcond=None)
    res = y - X @ beta
    return beta, 1 - res.var() / y.var(), res.std()


def block_boot(G, cols_fn, ycol, n=300, seed=0):
    rng = np.random.default_rng(seed)
    months = G["month"].unique()
    idx_by = G.groupby("month").indices
    out = []
    for _ in range(n):
        pick = rng.choice(months, len(months), replace=True)
        ii = np.concatenate([idx_by[m] for m in pick])
        g = G.iloc[ii]
        out.append(ols(cols_fn(g), g[ycol].to_numpy())[0])
    return np.array(out)


def part_b():
    G = load_b()
    S["B_n"] = {"hours": int(len(G)), "sats": sorted(G["sat"].unique().tolist()),
                "t0": str(G["t"].min())[:10], "t1": str(G["t"].max())[:10],
                "h_range": [float(G["h"].quantile(0.01)), float(G["h"].quantile(0.99))],
                "F_range": [float(G["F"].quantile(0.01)), float(G["F"].quantile(0.99))]}
    hb = [0, 380, 420, 460, 500, 2000]; hl = ["<380", "380–420", "420–460", "460–500", "≥500"]
    fb = [0, 90, 130, 180, 1000]; fl = ["<90", "90–130", "130–180", "≥180"]
    G["hbin"] = pd.cut(G["h"], hb, labels=hl, right=False)
    G["fbin"] = pd.cut(G["F"], fb, labels=fl, right=False)
    G["apbin"] = pd.cut(G["ap3_now"], [-1, 7, 15, 48, 111, 1000], labels=["≤7", "9–15", "18–48", "56–111", "≥132"])
    tabs = {}
    for y, nm in (("r", "abs"), ("rc", "cal")):
        g = G.dropna(subset=[y])
        p = g.pivot_table(index="hbin", columns="fbin", values=y, aggfunc="mean", observed=False)
        n = g.pivot_table(index="hbin", columns="fbin", values=y, aggfunc="size", observed=False)
        sd = g.pivot_table(index="hbin", columns="fbin", values=y, aggfunc="std", observed=False)
        tabs[nm] = (p, n, sd)
        out = pd.concat({"mean_r": p, "std_r": sd, "n": n}, axis=1)
        out.to_csv(HERE / f"tab_b_{nm}_h_x_F.csv", encoding="utf-8-sig")
    for col, lab in (("fbin", "F10.7"), ("apbin", "ap3h")):
        t = G.groupby(col, observed=False).agg(n=("r", "size"), r_mean=("r", "mean"), r_std=("r", "std"),
                                                rc_mean=("rc", "mean"), rc_std=("rc", "std"))
        t.to_csv(HERE / f"tab_b_by_{lab}.csv", encoding="utf-8-sig")
        S[f"B_by_{lab}"] = t.round(4).reset_index().astype({col: str}).to_dict(orient="records")
    t = G.groupby("hbin", observed=False).agg(n=("r", "size"), r_mean=("r", "mean"), r_std=("r", "std"),
                                               rc_mean=("rc", "mean"), rc_std=("rc", "std"))
    t.to_csv(HERE / "tab_b_by_h.csv", encoding="utf-8-sig")
    S["B_by_h"] = t.round(4).reset_index().astype({"hbin": str}).to_dict(orient="records")

    # 交互項迴歸（貼文形式）與擴充形式
    h0, F0 = 450.0, 130.0

    def XA(g):
        dh, dF = (g["h"] - h0).to_numpy() / 100, (g["F"] - F0).to_numpy() / 100
        return np.column_stack([np.ones(len(g)), dh, dF, dh * dF])

    def XB(g):
        dh, dF = (g["h"] - h0).to_numpy() / 100, (g["F"] - F0).to_numpy() / 100
        dFA = (g["FA"] - F0).to_numpy() / 100
        return np.column_stack([np.ones(len(g)), dh, dF - dFA, dFA, dh * dFA,
                                np.log1p(g["ap3_now"].to_numpy()) - np.log1p(7)])
    regs = {}
    for y in ("r", "rc"):
        g = G.dropna(subset=[y]).reset_index(drop=True)
        for nm, fn, names in (("A", XA, ["α0", "αh(每100km)", "αF(每100sfu)", "αhF"]),
                              ("B", XB, ["α0", "αh(每100km)", "α(F−FA)(每100sfu)", "αFA(每100sfu)", "αh·FA",
                                         "αap(ln(1+ap)−ln8)"])):
            beta, r2, rs = ols(fn(g), g[y].to_numpy())
            bs = block_boot(g, fn, y, n=200)
            ci = np.percentile(bs, [2.5, 97.5], axis=0)
            regs[f"{y}_{nm}"] = {"n": int(len(g)), "R2": float(r2), "resid_std": float(rs),
                                 "coef": {k: [float(b), float(lo), float(hi)] for k, b, lo, hi in zip(names, beta, ci[0], ci[1])}}
    S["B_reg"] = regs
    json.dump(regs, open(HERE / "tab_b_regression.json", "w", encoding="utf-8"), ensure_ascii=False, indent=1)

    # 圖：熱圖（abs、cal）＋按 F、Ap 之箱形
    fig, ax = plt.subplots(1, 2, figsize=(11, 3.9))
    for k, (nm, ttl) in enumerate((("abs", "r = ln(ρ實測/ρNRLMSIS)：未校準"), ("cal", "r_c：除以 90 日滾動中位數（≈B_eff 校準）"))):
        p, n, _ = tabs[nm]
        v = p.to_numpy(float)
        lim = 0.6 if nm == "abs" else 0.15
        im = ax[k].imshow(v, cmap="RdBu_r", vmin=-lim, vmax=lim, aspect="auto")
        ax[k].set_xticks(range(len(fl)), fl); ax[k].set_yticks(range(len(hl)), hl)
        ax[k].set_xlabel("前一日 F10.7 (sfu)"); ax[k].set_ylabel("軌道平均高度 (km)"); ax[k].set_title(ttl, fontsize=10)
        ax[k].grid(False)
        for i in range(v.shape[0]):
            for j in range(v.shape[1]):
                if np.isfinite(v[i, j]) and n.to_numpy()[i, j] >= 50:
                    ax[k].text(j, i, f"{v[i, j]:+.2f}\n(n={int(n.to_numpy()[i, j]):,})", ha="center", va="center", fontsize=7)
        plt.colorbar(im, ax=ax[k], shrink=0.85)
    fig.savefig(HERE / "fig_b1_heatmap.png"); plt.close(fig)

    fig, ax = plt.subplots(1, 2, figsize=(11, 3.8))
    for k, (col, lab, lbls) in enumerate((("fbin", "前一日 F10.7 (sfu)", fl),
                                          ("apbin", "當時 3 小時 ap", ["≤7", "9–15", "18–48", "56–111", "≥132"]))):
        data = [G.loc[G[col] == L, "rc"].dropna().to_numpy() for L in lbls]
        ax[k].boxplot(data, tick_labels=lbls, showfliers=False, whis=(5, 95))
        ax[k].axhline(0, color=GY, lw=0.8)
        ax[k].set_xlabel(lab); ax[k].set_ylabel("r_c（校準後對數殘差）")
    ax[0].set_title("太陽活動：校準後殘差幾乎不隨 F10.7 漂移", fontsize=10)
    ax[1].set_title("地磁活動：ap 越高，NRLMSIS 低估越明顯、散布越大", fontsize=10)
    fig.savefig(HERE / "fig_b2_box_F_ap.png"); plt.close(fig)


# ───────────────────────── C. 本專案 TLE 阻力殘差 ─────────────────────────
def part_c():
    c = duckdb.connect()
    D = c.execute(f"""SELECT * FROM '{(SA / 'out' / 'drag_transitions.parquet').as_posix()}'
                      WHERE "group" <> 'GFO'""").fetchdf()
    D = D[D["dt_h"] > 0]
    # 衰減率只計時間差 ≥ 1 小時之轉換（同一軌道解重複入庫之極短轉換會使比值爆量）
    D["decay_m_per_day"] = np.where(D["dt_h"] >= 1.0, -D["da_km"] * 1000 / (D["dt_h"] / 24), np.nan)
    hb = [400, 500, 600, 700, 800, 2000]; hl = ["441–500", "500–600", "600–700", "700–800", "≥800"]
    D["hbin"] = pd.cut(D["alt_p"], hb, labels=hl, right=False)
    D["win"] = np.where(D["storm"], "磁暴 05-08～15", np.where(D["quiet"], "平靜", "其他"))
    rows = []
    for (hbn, w), g in D[D["win"] != "其他"].groupby(["hbin", "win"], observed=True):
        rows.append({"近地點高度_km": hbn, "窗": w, "物件數": g["norad_id"].nunique(), "轉換數": len(g),
                     "衰減率中位_m/日": g["decay_m_per_day"].median(),
                     "殘差RMS_現行單點V1_m": 1000 * np.sqrt((g["resid_V1"] ** 2).mean()),
                     "殘差RMS_軌道平均V2_m": 1000 * np.sqrt((g["resid_V2"] ** 2).mean()),
                     "|殘差|最大_V2_m": 1000 * g["resid_V2"].abs().max(),
                     ">0.3km件數_V2": int((g["resid_V2"].abs() > 0.3).sum())})
    T = pd.DataFrame(rows)
    T.to_csv(HERE / "tab_c_project_residual.csv", index=False, encoding="utf-8-sig")
    S["C"] = T.round(3).astype({"近地點高度_km": str}).to_dict(orient="records")
    S["C_n"] = {"objects": int(D["norad_id"].nunique()), "transitions": int(len(D)),
                "groups": D.groupby("group")["norad_id"].nunique().to_dict()}

    fig, ax = plt.subplots(1, 2, figsize=(11, 4))
    for w, c_ in (("平靜", OK), ("磁暴 05-08～15", OR)):
        g = D[(D["win"] == w) & (D["decay_m_per_day"] > 0)]
        ax[0].scatter(g["alt_p"], g["decay_m_per_day"], s=4, alpha=0.35, color=c_, label=w)
    ax[0].set_yscale("log"); ax[0].set_xlabel("近地點高度 (km)"); ax[0].set_ylabel("半長軸衰減率 (m/日，對數)")
    ax[0].set_title("阻力訊號隨高度近指數下降；磁暴期整體上移", fontsize=10); ax[0].legend(markerscale=4, fontsize=8)
    for w, c_, m in (("平靜", OK, "o"), ("磁暴 05-08～15", OR, "s")):
        t = T[T["窗"] == w]
        ax[1].plot(range(len(t)), t["殘差RMS_現行單點V1_m"], m + "--", color=c_, alpha=0.5, label=f"{w}：單點（舊）")
        ax[1].plot(range(len(t)), t["殘差RMS_軌道平均V2_m"], m + "-", color=c_, label=f"{w}：軌道平均（現行）")
        ax[1].set_xticks(range(len(t)), t["近地點高度_km"].astype(str))
    ax[1].axhline(300, color="k", lw=0.8, ls=":"); ax[1].text(0, 310, "0.3 km 判定閘門", fontsize=8)
    ax[1].set_yscale("log"); ax[1].set_xlabel("近地點高度 (km)"); ax[1].set_ylabel("阻力殘差 RMS (m，對數)")
    ax[1].set_title("扣除 NRLMSIS 阻力後之殘差，遠低於閘門", fontsize=10); ax[1].legend(fontsize=7, loc="lower left")
    fig.savefig(HERE / "fig_c1_project_residual.png"); plt.close(fig)


if __name__ == "__main__":
    part_a(); print("A done")
    part_b(); print("B done")
    part_c(); print("C done")
    json.dump(S, open(HERE / "summary.json", "w", encoding="utf-8"), ensure_ascii=False, indent=1, default=str)
    print(json.dumps(S, ensure_ascii=False, indent=1, default=str)[:12000])
