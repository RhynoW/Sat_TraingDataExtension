#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TASA 指定 15 顆衛星之 L1 規則式檢測結果專冊（2026-11-30，回應期末審查黃處長需求）。

期間：與 2026-11-15 交付之 R7 單星報表相同（data/benchmark/tasa15_r7_delivery/r15.json 各星 start/end）。
內容：每顆衛星之 L1 摘要、逐點 L1 標記（時間、Δa、有效門檻、Δi、Δe、觸發來源、所屬事件）、
      L1 候選事件（合併後；分級欄位含 L2／L3 佐證，僅供參考），以及半長軸圖。
輸出（本資料夾）：l1_points.csv、l1_events.csv、l1_summary.csv、fig_<NORAD>.png、
      ../TASA15_L1檢測結果專冊_20261130.md（正文由本程式產生）。
"""
from __future__ import annotations

import json
import sys
from datetime import date
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "docs"))
import gen_fig_sma_vs_events as G   # noqa: E402  （會 chdir 至專案根目錄並載入 rb、ms）
import matplotlib.pyplot as plt     # noqa: E402
import numpy as np                  # noqa: E402
import pandas as pd                 # noqa: E402

rb, ms = G.rb, G.ms
R15 = {int(k): v for k, v in json.loads((ROOT / "data/benchmark/tasa15_r7_delivery/r15.json").read_text(encoding="utf-8")).items()}
ORDER = G.TASA15_ORDER
ICEYE_NOTE = 'ICEYE-X33 差異原因：交付後資料庫補入該星期間內晚到之 TLE（有效 TLE 460→484 筆），其中 2026-04-15～04-16 補入 4 筆。交付時，2026-04-14 至 04-17 間缺少中間 TLE，04-17 16:49 之單步 Δa 約 +1,155 m，超過有效門檻（約 922 m）而標記，合併為 1 件 E2。補入後，同一段約 1.2 km 之升軌分成 +472、+87、+11、+113、+123 m 等多步（04-15 04:02～04-17 16:49），每步均低於門檻，L1 不再標記。同一時段，R7 支線仍以阻力殘差 0.492 km（04-15 04:02）列為「P2 待複核」低置信項，報表並非完全沒有提示。\n\n此案例顯示 L1 單步門檻的已知限制：TLE 越密，同一次機動的單步變化越小，可能全部低於門檻。本文件依現行規則如實列出，未調整規則；如需改善，可評估「多筆同向累積」判定，另案以大樣本驗證誤報影響。\n'
SRC = {"main": "Δa 超過有效門檻", "di": "Δi 超過門檻", "de": "Δe 超過門檻", "dide": "Δi、Δe 超過門檻", "p4": "P4 延伸"}


def ts(t) -> str:
    return pd.Timestamp(t).tz_convert("UTC").strftime("%Y-%m-%d %H:%M")


def one(norad: int):
    v = R15[norad]
    d0, d1 = date.fromisoformat(v["start_date"]), date.fromisoformat(v["end_date"])
    r = rb.build_report_data(norad, d0, d1, lang="zh", with_ai=False, with_external=False)
    tr = r["tr_df"].reset_index(drop=True)
    res = ms.apply_strategies(tr, r["orbit_class"], lang="zh")
    flag = np.asarray(res["combined"], bool)
    thr = np.asarray(res["thr_da"], float)
    main, oth, p4 = G.flag_sources(tr, res, flag)
    di_hit = np.abs(tr["di_deg"].to_numpy(float)) > ms.THR_DI
    de_hit = np.abs(tr["de"].to_numpy(float)) > ms.THR_DE
    p1 = np.asarray(res["per_strategy"]["P1_suppress"], bool)
    det = (np.abs(tr["da_km"].to_numpy(float)) > thr) | di_hit | de_hit
    ev = r["events"] or []
    name = v["name"].replace(" 4001", "")

    def ev_of(t):
        return next((e["no"] for e in ev if e["t_start"] <= t <= e["t_end"]), None)
    pts = []
    for i in np.flatnonzero(flag):
        src = "main" if main[i] else ("dide" if di_hit[i] and de_hit[i] else "di" if di_hit[i] else "de" if de_hit[i] else "p4")
        pts.append({"norad": norad, "name": name, "epoch_utc": ts(tr.at[i, "epoch"]), "dt_h": float(tr.at[i, "dt_h"]),
                    "alt_km": float(tr.at[i, "alt_km"]), "da_m": 1000 * float(tr.at[i, "da_km"]), "thr_m": 1000 * float(thr[i]),
                    "ratio": abs(float(tr.at[i, "da_km"])) / float(thr[i]), "di_deg": float(tr.at[i, "di_deg"]),
                    "de": float(tr.at[i, "de"]), "source": SRC[src], "event_no": ev_of(tr.at[i, "epoch"])})
    evs = [{"norad": norad, "name": name, "no": e["no"], "t_start": ts(e["t_start"]), "t_end": ts(e["t_end"]),
            "n_flags": int(e["n_flags"]), "main_da_m": 1000 * float(e["main_da"]), "net_da_m": 1000 * float(e["net_da"]),
            "ev_type": e.get("ev_type") or "", "significance": e.get("significance") or "", "grade": e["grade"],
            "elements": "、".join(e.get("elements") or [])} for e in ev]
    ad = np.abs(tr["da_km"].to_numpy(float))
    k_un = np.flatnonzero(~flag)
    kmax = int(k_un[np.argmax(ad[k_un])]) if len(k_un) else None
    grades = {g: sum(e["grade"] == g for e in ev) for g in ("E3", "E2", "E1", "D")}
    summ = {"norad": norad, "name": name, "d0": str(d0), "d1": str(d1), "alt_km": float(r["alt_km_avg"]),
            "inc_family": r["inc_family"], "n_tle": int(r["n_tle"]), "n_tr": int(len(tr)),
            "thr_med_m": 1000 * float(np.median(thr)), "thr_min_m": 1000 * float(thr.min()), "thr_max_m": 1000 * float(thr.max()),
            "n_flag": int(flag.sum()), "n_main": int(main.sum()), "n_oth": int(oth.sum()), "n_p4": int(p4.sum()),
            "n_p1": int(p1.sum()), "n_det_suppressed": int((det & ~flag).sum()),
            "n_events": len(ev), "grades": grades,
            "max_unflag_da_m": 1000 * float(tr.at[kmax, "da_km"]) if kmax is not None else None,
            "max_unflag_thr_m": 1000 * float(thr[kmax]) if kmax is not None else None,
            "max_unflag_epoch": ts(tr.at[kmax, "epoch"]) if kmax is not None else None,
            "sigma_m": float(r["detect_cap"]["sigma_med_m"]) if r.get("detect_cap") else None,
            "deliv_n_flag": int(v["l1"]["n_flagged"]), "deliv_n_tr": int(v["l1"]["n_transitions"]),
            "deliv_grades": v["counts"]["grades"]}
    # 圖（沿用期末報告圖 19 之單星格式）
    fig = plt.figure(figsize=(7.4, 4.6), dpi=200)
    gs = fig.add_gridspec(1, 1, left=0.09, right=0.99, top=0.84, bottom=0.2)
    G._cell(fig, gs[0], norad, v)
    fig.legend(handles=G.flag_handles(5, 4) + [
        G.Line2D([], [], color=G.INK, lw=1.0, label="L1 有效門檻"),
        G.Line2D([], [], marker="v", ls="", color=G.GRAY, ms=4, label="P1 判為阻力衰減而抑制")],
        loc="lower center", ncol=3, fontsize=6.5, frameon=False, bbox_to_anchor=(0.5, 0.0))
    fig.savefig(HERE / f"fig_{norad}.png"); plt.close(fig)
    return summ, pts, evs


def fmt(x, nd=0):
    return "—" if x is None or (isinstance(x, float) and np.isnan(x)) else f"{x:,.{nd}f}"


def write_md(S, P, E):
    tot = {k: sum(s[k] for s in S) for k in ("n_tr", "n_flag", "n_main", "n_oth", "n_p4", "n_p1", "n_events")}
    gt = {g: sum(s["grades"][g] for s in S) for g in ("E3", "E2", "E1", "D")}
    dg = {g: sum(s["deliv_grades"].get(g, 0) for s in S) for g in ("E3", "E2", "E1", "D")}
    p2, p5 = ms.DEFAULT_P2, ms.DEFAULT_P5
    L = []
    a = L.append
    a("# TASA 指定 15 顆衛星之 L1 規則式檢測結果\n## 技術說明文件（補充）\n")
    a("本文件回應期末審查黃處長之需求，單獨列出 TASA 指定 15 顆衛星的 L1（第一層，規則式）檢測結果。"
      "分析期間與 2026-11-15 交付之 R7 單星報表相同。L2 統計偵測、L3 物理與 AI 模型不在本文件範圍，"
      "只在事件表的「分級」欄作為參考。\n")
    a("### 一、結論\n")
    zero = [s for s in S if s["n_flag"] == 0]
    a(f"1. 15 顆衛星共 {tot['n_tr']:,} 個相鄰 TLE 轉換，L1 標記 **{tot['n_flag']} 點**，合併為 **{tot['n_events']} 件**候選事件"
      f"（分級：E3 {gt['E3']}、E2 {gt['E2']}、E1 {gt['E1']}、D {gt['D']}）。")
    a(f"2. 標記來源：Δa 超過有效門檻 {tot['n_main']} 點、只因 Δi／Δe 超過門檻 {tot['n_oth']} 點、P4 延伸 {tot['n_p4']} 點。"
      "P4 延伸不會單獨形成事件，只延長已觸發事件的範圍。")
    a(f"3. 有 L1 標記的衛星 {15 - len(zero)} 顆；其餘 {len(zero)} 顆（{'、'.join(s['name'] for s in zero)}）在期間內沒有 L1 標記，"
      "表示沒有單步變化超過有效門檻，也沒有 Δi／Δe 超標；不排除低於門檻的小幅或長時間低推力機動。")
    same = sum(s["n_flag"] == s["deliv_n_flag"] and s["grades"] == {g: s["deliv_grades"].get(g, 0) for g in s["grades"]} for s in S)
    a(f"4. 與 11-15 交付版比對：{same}／15 顆之 L1 標記數與事件分級完全相同；交付版合計 L1 標記 "
      f"{sum(s['deliv_n_flag'] for s in S)} 點、事件分級 E3 {dg['E3']}、E2 {dg['E2']}、E1 {dg['E1']}、D {dg['D']}。"
      f"交付後資料庫補入晚到之 TLE，{sum(s['n_tr'] != s['deliv_n_tr'] for s in S)} 顆衛星之轉換數增加（合計 {sum(s['deliv_n_tr'] for s in S):,}→{tot['n_tr']:,}），"
      "除 ICEYE-X33 外均不影響 L1 結果。差異說明見第五章。")
    a("5. 15 顆衛星平均高度均低於 800 km，R7.1 修約（800 km 以上門檻上限 100 m）不影響本文件結果。\n")

    a("### 二、L1 判定規則\n")
    a("**表 1　L1 規則**\n")
    a("| 規則 | 作用 | 內容 |\n|---|---|---|")
    a(f"| P2 高度門檻 | 偵測 | 依平均高度之 Δa 門檻曲線（拋物線左側；頂點 {p2.vertex:g} km、下限 {p2.floor * 1000:g} m、參考點 {p2.ref_x:g} km 時 {p2.ref_y * 1000:g} m） |")
    a(f"| P5 太陽活動倍率 | 調整門檻 | 依當日 F10.7 乘以 1.0–{ms.P5_MULT_MAX:g} 倍（太陽活動越強、阻力雜訊越大，門檻越高） |")
    a("| P6 族群倍率 | 調整門檻 | 依傾角族群乘以倍率：" + "、".join(f"{k} ×{v:g}" for k, v in ms.DEFAULT_P6.items()) + " |")
    a("| 有效門檻 | 偵測 | P2 × P5 × P6；\\|Δa\\| 超過即標記（圖中黑色階梯線） |")
    a(f"| Δi、Δe | 偵測 | \\|Δi\\| > {ms.THR_DI:g}° 或 \\|Δe\\| > {ms.THR_DE:g} 即標記 |")
    a("| P4 延伸 | 偵測 | 觸發點之後 2 筆轉換一併標記，不論大小（一次推進在 TLE 上常分攤到其後數筆） |")
    a("| P1 阻力衰減抑制 | 抑制 | 近 5 筆中 ≥85% 為小幅下降、無 2 km 以上跳變且 B* > 0，視為大氣衰減，不標記；已超過有效門檻者不受抑制 |")
    a("\n標記點依時間合併為候選事件，事件的淨 Δa 以合併後整段計算。事件分級（E3／E2／E1／D）另參考 L2、L3 佐證與顯著性，"
      "本文件列出分級只供對照，L1 判定本身不依賴 L2、L3。\n")

    a("### 三、15 顆衛星總表\n")
    a("**表 2　L1 檢測結果總表**\n")
    a("| 衛星（NORAD） | 期間 | 高度 (km) | 轉換數 | 有效門檻中位 (m) | L1 標記 | 實心／空心／延伸 | P1 抑制 | 事件 | 分級 |\n"
      "|---|---|--:|--:|--:|--:|---|--:|--:|---|")
    for s in S:
        g = "、".join(f"{k} {n}" for k, n in s["grades"].items() if n) or "—"
        a(f"| {s['name']}（{s['norad']}） | {s['d0']}～{s['d1']} | {s['alt_km']:.0f} | {s['n_tr']:,} | {s['thr_med_m']:.0f} | {s['n_flag']} | "
          f"{s['n_main']}／{s['n_oth']}／{s['n_p4']} | {s['n_p1']:,} | {s['n_events']} | {g} |")
    a(f"| **合計** | | | **{tot['n_tr']:,}** | | **{tot['n_flag']}** | {tot['n_main']}／{tot['n_oth']}／{tot['n_p4']} | {tot['n_p1']:,} | "
      f"**{tot['n_events']}** | E3 {gt['E3']}、E2 {gt['E2']}、E1 {gt['E1']}、D {gt['D']} |")
    a("\n註：實心＝Δa 超過有效門檻；空心＝只因 Δi／Δe 超過門檻；延伸＝P4 延伸。P1 抑制為被判為大氣衰減的轉換數（多數本來就未超過門檻）。\n")

    a("### 四、各衛星檢測結果\n")
    fig_no, tab_no = 1, 3
    for k, s in enumerate(S, 1):
        a(f"#### 4.{k}　{s['name']}（NORAD {s['norad']}）\n")
        a(f"期間 {s['d0']}～{s['d1']}；平均高度約 {s['alt_km']:.0f} km；傾角族群 {s['inc_family']}；有效 TLE {s['n_tle']:,} 筆、轉換 {s['n_tr']:,} 個；"
          f"有效門檻 {s['thr_min_m']:.0f}–{s['thr_max_m']:.0f} m（中位 {s['thr_med_m']:.0f} m）。")
        if s["n_flag"] == 0:
            a(f"期間內**沒有 L1 標記**。未標記轉換中 |Δa| 最大為 {fmt(s['max_unflag_da_m'])} m（{s['max_unflag_epoch']}），"
              f"當時有效門檻 {fmt(s['max_unflag_thr_m'])} m。\n")
        else:
            a(f"L1 標記 {s['n_flag']} 點（Δa 超過有效門檻 {s['n_main']}、Δi／Δe {s['n_oth']}、P4 延伸 {s['n_p4']}），合併為 {s['n_events']} 件候選事件。"
              f"未標記轉換中 |Δa| 最大為 {fmt(s['max_unflag_da_m'])} m（{s['max_unflag_epoch']}，門檻 {fmt(s['max_unflag_thr_m'])} m）。\n")
        a(f"![圖 {fig_no}　{s['name']}：上為半長軸高度，下為相鄰 TLE 之 |Δa|（對數）與 L1 標記（黑色階梯線為有效門檻、虛線為 20σ、點線為 5σ）；色帶為候選事件](tasa15_l1_report/fig_{s['norad']}.png)\n")
        fig_no += 1
        pp = [p for p in P if p["norad"] == s["norad"]]
        if pp:
            a(f"**表 {tab_no}　{s['name']} 逐點 L1 標記**\n"); tab_no += 1
            a("| # | 時間 (UTC) | Δt (h) | Δa (m) | 有效門檻 (m) | \\|Δa\\|／門檻 | Δi (°) | Δe | 觸發來源 | 事件 |\n|--:|---|--:|--:|--:|--:|--:|--:|---|--:|")
            for j, p in enumerate(pp, 1):
                a(f"| {j} | {p['epoch_utc']} | {p['dt_h']:.1f} | {p['da_m']:+,.0f} | {p['thr_m']:.0f} | {p['ratio']:.2f} | {p['di_deg']:+.4f} | "
                  f"{p['de']:+.5f} | {p['source']} | {p['event_no'] if p['event_no'] is not None else '—'} |")
            a("")
        ee = [e for e in E if e["norad"] == s["norad"]]
        if ee:
            a(f"**表 {tab_no}　{s['name']} L1 候選事件**\n"); tab_no += 1
            a("| 事件 | 起 (UTC) | 迄 (UTC) | 標記點數 | 主跳變 Δa (m) | 淨 Δa (m) | 類型 | 顯著性 | 分級（參考） |\n|--:|---|---|--:|--:|--:|---|---|---|")
            for e in ee:
                a(f"| {e['no']} | {e['t_start']} | {e['t_end']} | {e['n_flags']} | {e['main_da_m']:+,.0f} | {e['net_da_m']:+,.0f} | "
                  f"{e['ev_type']} | {e['significance']} | {e['grade']} |")
            a("")

    a("### 五、與 11-15 交付版之比對\n")
    diff = [s for s in S if not (s["n_flag"] == s["deliv_n_flag"] and s["grades"] == {g: s["deliv_grades"].get(g, 0) for g in s["grades"]})]
    if not diff:
        a("15 顆衛星之 L1 標記數與事件分級均與交付版相同。\n")
    else:
        a("**表 %d　與交付版不同之衛星**\n" % tab_no); tab_no += 1
        a("| 衛星 | 轉換數：交付→本次 | L1 標記：交付→本次 | 分級：交付→本次 |\n|---|---|---|---|")
        for s in diff:
            fg = lambda g: "、".join(f"{k} {n}" for k, n in g.items() if n) or "—"  # noqa: E731
            a(f"| {s['name']}（{s['norad']}） | {s['deliv_n_tr']:,}→{s['n_tr']:,} | {s['deliv_n_flag']}→{s['n_flag']} | {fg(s['deliv_grades'])}→{fg(s['grades'])} |")
        a("")
        if any(x["norad"] == 60548 for x in diff):
            a(ICEYE_NOTE)
    a("### 六、資料與重現\n")
    a("- 逐點與事件明細：docs/tasa15_l1_report/l1_points.csv、l1_events.csv、l1_summary.csv（UTF-8，可用 Excel 開啟）。")
    a("- 重現：`python docs/tasa15_l1_report/build_l1_report.py`（使用專案資料庫，期間取自 data/benchmark/tasa15_r7_delivery/r15.json）。")
    a("- 判定程式：maneuver_strategies_july.py（apply_strategies）；事件合併與分級：maneuver_report_builder.py。")
    (ROOT / "docs" / "TASA15_L1檢測結果專冊_20261130.md").write_text("\n".join(L) + "\n", encoding="utf-8")


if __name__ == "__main__":
    S, P, E = [], [], []
    for n in ORDER:
        s, p, e = one(n)
        S.append(s); P += p; E += e
        print(n, s["name"], "flag", s["n_flag"], "deliv", s["deliv_n_flag"], "events", s["n_events"], s["grades"], "deliv", s["deliv_grades"], flush=True)
    pd.DataFrame(P).to_csv(HERE / "l1_points.csv", index=False, encoding="utf-8-sig")
    pd.DataFrame(E).to_csv(HERE / "l1_events.csv", index=False, encoding="utf-8-sig")
    pd.DataFrame([{k: (json.dumps(v, ensure_ascii=False) if isinstance(v, dict) else v) for k, v in s.items()} for s in S]).to_csv(
        HERE / "l1_summary.csv", index=False, encoding="utf-8-sig")
    write_md(S, P, E)
    print("done")
