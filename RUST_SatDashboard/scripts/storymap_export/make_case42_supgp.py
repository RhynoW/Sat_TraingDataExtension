"""StoryMap 案例 42：SupGP 連續擬合當參考標籤，檢驗公開 TLE 的小幅機動召回（Rust 原生案例，非 Streamlit 匯出）。

數字一律讀 docs/eval/supgp_recall_*.md（`SatDashboard supgp-eval` 產出）最新一份；重跑評估後再執行本腳本即可更新：
    py -3.13 scripts/storymap_export/make_case42_supgp.py
輸出 config/maneuver/storymap/42_{zh,ja,en}.json.zst，並在 index.json 加入／更新案例 42。
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

import zstandard

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "config" / "maneuver" / "storymap"
CASE = 42


def latest_eval() -> tuple[Path, str]:
    fs = sorted((ROOT / "docs" / "eval").glob("supgp_recall_*.md"))
    if not fs:
        sys.exit("找不到 docs/eval/supgp_recall_*.md，請先執行 SatDashboard supgp-eval")
    return fs[-1], fs[-1].read_text(encoding="utf-8")


def parse(md: str) -> dict:
    g = lambda pat: (re.search(pat, md) or [None, ""])[1].strip()
    rows = []
    for line in md.splitlines():
        m = re.match(r"^\|\s*(\w+)\s*\|\s*(small|medium|large)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*([\d.]+)\s*\|\s*([\d.]+)–([\d.]+)\s*\|\s*([-\d.—]+)\s*\|", line)
        if m:
            src, cls, n, hit, rec, lo, hi, dl = m.groups()
            rows.append(dict(src=src, cls=cls, n=int(n), hit=int(hit), rec=float(rec), lo=float(lo), hi=float(hi),
                             delay=None if dl == "—" else float(dl)))
    l1 = re.search(r"TLE L1 事件[^：]*：(\d+) 件，其中 (\d+) 件有參考事件對應（([\d.]+)%）", md)
    return dict(generated=g(r"產生時間：(\S+)"), period=g(r"SupGP 擬合期間：(.+)"), sats=g(r"衛星：(\d+) 顆"),
                rows=rows, l1=l1.groups() if l1 else None)


T = {
    "title": {"zh": "案例四十二：用 SupGP 連續擬合當參考標籤——公開 TLE 抓得到多小的機動？",
              "ja": "事例四十二：SupGP 連続フィットを参照ラベルに——公開 TLE はどこまで小さな機動を捉えられるか",
              "en": "Case 42: SupGP Continuous Fits as Reference Labels — How Small a Maneuver Can Public TLEs Catch?"},
    "subtitle": {"zh": "業者發布的 SupGP 擬合幾乎每幾小時一筆，可以把半長軸跳變整理成參考事件，再回頭檢查公開 TLE 偵測（R7.1 規則）抓到多少。{sats} 顆衛星、約 38 天：1–5 km 的小幅機動召回 {small}，5–10 km {medium}，10 km 以上 {large}。",
                 "ja": "事業者が公開する SupGP フィットは数時間ごとに更新され、長半径の跳躍を参照イベントとして整理し、公開 TLE 検知（R7.1 規則）がどれだけ捉えたかを検証できる。{sats} 機・約 38 日：1–5 km の小規模機動の再現率 {small}、5–10 km は {medium}、10 km 以上は {large}。",
                 "en": "Operator-published SupGP fits arrive every few hours, so semi-major-axis jumps can be turned into reference events and used to check how many the public-TLE detector (R7.1 rules) catches. {sats} satellites over ~38 days: recall {small} for 1–5 km maneuvers, {medium} for 5–10 km, {large} for ≥10 km."},
    "lead": {"zh": "**先講結論**：公開 TLE 對 10 km 以上的機動幾乎全部抓得到（召回 {large}，中位延遲約 {d_large} 小時）；5–10 km 約八成五（{medium}）；1–5 km 的小幅機動只有約一半（{small}），而且延遲較長（中位約 {d_small} 小時）才出現在 TLE 偵測結果。小幅機動以 Starlink 電推為主（{n_star_small} 件中 {hit_star_small} 件命中），電推是連續、低推力的爬升，在 TLE 上是慢慢漂移而不是一次跳變，所以最難抓。",
             "ja": "**結論から**：公開 TLE は 10 km 以上の機動をほぼすべて捉える（再現率 {large}、遅延の中央値約 {d_large} 時間）。5–10 km は約 85%（{medium}）。1–5 km の小規模機動は約半分（{small}）にとどまり、TLE 検知に現れるまでの遅延も長い（中央値約 {d_small} 時間）。小規模機動は Starlink の電気推進が中心で（{n_star_small} 件中 {hit_star_small} 件命中）、電気推進は連続・低推力の上昇のため TLE 上では一度の跳躍ではなく緩やかなドリフトとして現れ、最も捉えにくい。",
             "en": "**Bottom line**: public TLEs catch almost every maneuver of 10 km or more (recall {large}, median delay ~{d_large} h); about 85% of 5–10 km maneuvers ({medium}); but only about half of 1–5 km maneuvers ({small}), and those show up in the TLE detections late (median ~{d_small} h). Small maneuvers are dominated by Starlink electric propulsion ({hit_star_small} of {n_star_small} caught): continuous low-thrust raising shows up in TLEs as a slow drift rather than a single jump, which makes it the hardest case."},
    "h_why": {"zh": "為什麼需要 SupGP", "ja": "なぜ SupGP が必要か", "en": "Why SupGP"},
    "why": {"zh": "驗證機動偵測需要「真值」。先前本專案的真值來自 Starlink 公開的 MEME 精密星曆（284 顆），可以重建每次機動的時間與幅度，但只有 Starlink、而且只到 2026 年中。合約修訂後要求偵測 2 km 量級的機動；在先前的 MEME 評估（表 11）裡，這個量級屬於 small 類，召回只有 0.091。\n\nSupGP（Supplemental GP）是業者把自己的精密定軌擬合成 GP 根數後公開的產品，Starlink、OneWeb、Kuiper、Planet、Intelsat、SES 等都有發布，更新間隔約數小時。本專案從 2026-11-19 起每 6 小時存檔一次，把連續擬合的半長軸跳變整理成參考事件，作為新的、可以持續累積的對照標籤。",
            "ja": "機動検知の検証には「真値」が必要である。これまで本プロジェクトの真値は Starlink が公開する MEME 精密暦（284 機）から得ており、各機動の時刻と規模を再構成できたが、対象は Starlink のみで 2026 年半ばまでだった。契約改定後は 2 km 級の機動検知が求められている。従来の MEME 評価（表 11）ではこの規模は small 区分にあたり、再現率は 0.091 にとどまっていた。\n\nSupGP（Supplemental GP）は事業者が自社の精密軌道決定を GP 要素にフィットして公開するもので、Starlink、OneWeb、Kuiper、Planet、Intelsat、SES などが公開しており、更新間隔は数時間程度である。本プロジェクトは 2026-11-19 から 6 時間ごとに保存し、連続フィットの長半径の跳躍を参照イベントとして整理し、継続的に蓄積できる新しい対照ラベルとした。",
            "en": "Validating maneuver detection needs ground truth. Until now this project's truth came from Starlink's public MEME precise ephemerides (284 satellites), which let us reconstruct the time and size of every maneuver, but only for Starlink and only up to mid-2026. After the contract amendment the requirement is detecting maneuvers on the 2 km scale; in the earlier MEME evaluation (Table 11) that size falls in the small class, where recall was only 0.091.\n\nSupGP (Supplemental GP) is the operators' own precise orbit determination refit to GP elements and published — Starlink, OneWeb, Kuiper, Planet, Intelsat, SES and others publish it, updated every few hours. Since 2026-11-19 this project has archived it every 6 hours and turns semi-major-axis jumps in the continuous fits into reference events: a new comparison label that keeps accumulating."},
    "h_method": {"zh": "參考事件怎麼定義", "ja": "参照イベントの定義", "en": "How reference events are defined"},
    "method": {"zh": "- 只用連續擬合（product=fit），每顆衛星依時間排序。\n- 先扣掉基準變化率（轉換前 96～24 小時的 Δa/Δt 中位數），避免把自然衰減或長期爬升算成機動。\n- 相鄰擬合 |Δa| ≥ 1 km 且 ≥ 5σ（σ＝該星 Δa 的 1.4826·MAD），或 24 小時內累積達同門檻，視為跳變；方向相反、互相抵銷的相鄰跳變當作擬合異常排除。\n- 相隔 48 小時內的跳變合併成一個事件；依 max(|淨 Δa|, 最大單筆 |Δa|) 分級：small 1–5 km、medium 5–10 km、large ≥ 10 km。高度低於 350 km 且淨 Δa 為負的視為自然再入衰減，不算。\n- 命中：參考事件開始前 24 小時到結束後 72 小時內，TLE 偵測（R7.1 預設門檻）有候選點。",
               "ja": "- 連続フィット（product=fit）のみを使い、衛星ごとに時刻順に並べる。\n- まず基準変化率（遷移前 96～24 時間の Δa/Δt 中央値）を差し引き、自然減衰や長期上昇を機動と数えないようにする。\n- 隣接フィットの |Δa| ≥ 1 km かつ ≥ 5σ（σ＝その衛星の Δa の 1.4826·MAD）、または 24 時間以内の累積が同じ閾値に達したものを跳躍とする。向きが逆で打ち消し合う隣接跳躍はフィット異常として除外する。\n- 48 時間以内の跳躍は 1 つのイベントにまとめ、max(|正味 Δa|, 最大単一 |Δa|) で区分する：small 1–5 km、medium 5–10 km、large ≥ 10 km。高度 350 km 未満で正味 Δa が負のものは自然な再突入減衰として数えない。\n- 命中：参照イベント開始 24 時間前から終了 72 時間後までに、TLE 検知（R7.1 既定閾値）に候補点がある。",
               "en": "- Only continuous fits (product=fit) are used, sorted by time per satellite.\n- The baseline rate (median Δa/Δt over 96–24 h before each transition) is removed first, so natural decay or long-term raising is not counted as a maneuver.\n- A jump is |Δa| ≥ 1 km and ≥ 5σ between adjacent fits (σ = 1.4826·MAD of that satellite's Δa), or the same threshold accumulated within 24 h; adjacent opposite jumps that cancel out are treated as fit glitches and dropped.\n- Jumps within 48 h are merged into one event and classed by max(|net Δa|, largest single |Δa|): small 1–5 km, medium 5–10 km, large ≥ 10 km. Events below 350 km with negative net Δa are natural re-entry decay and excluded.\n- Hit: the TLE detector (R7.1 default thresholds) has a candidate from 24 h before the event start to 72 h after its end."},
    "h_res": {"zh": "結果", "ja": "結果", "en": "Results"},
    "fig_rec": {"zh": "依幅度分級的召回（全部業者合計；誤差線＝95% 信賴區間）", "ja": "規模区分別の再現率（全事業者合計、誤差棒＝95% 信頼区間）", "en": "Recall by size class (all operators; error bars = 95% CI)"},
    "fig_dl": {"zh": "命中事件的中位延遲（小時，TLE 偵測時刻減參考事件開始）", "ja": "命中イベントの遅延中央値（時間、TLE 検知時刻 − 参照イベント開始）", "en": "Median delay of hits (hours, TLE detection minus reference-event start)"},
    "tab_cap": {"zh": "各業者明細（樣本小的類別信賴區間很寬，只供參考）", "ja": "事業者別の明細（標本の少ない区分は信頼区間が広く、参考程度）", "en": "Per-operator detail (classes with few events have wide intervals; indicative only)"},
    "l1": {"zh": "反方向來看：同期間 TLE 偵測共 {a} 件事件，其中 {b} 件（{c}%）有參考事件對應。沒對應的不一定是誤報——小於 1 km 的機動不在參考集內，非 SupGP 業者的衛星也沒有參考事件。",
           "ja": "逆方向から見ると：同期間の TLE 検知は計 {a} 件で、そのうち {b} 件（{c}%）に参照イベントが対応した。対応しないものが誤報とは限らない——1 km 未満の機動は参照集合に含まれず、SupGP を公開しない事業者の衛星にも参照イベントはない。",
           "en": "Looking the other way: the TLE detector produced {a} events in the same period, of which {b} ({c}%) match a reference event. Unmatched ones are not necessarily false alarms — maneuvers under 1 km are not in the reference set, and satellites of non-SupGP operators have no reference events at all."},
    "h_read": {"zh": "怎麼解讀", "ja": "どう読むか", "en": "How to read this"},
    "read": {"zh": "- small 類召回 {small}，明顯高於先前 MEME 評估的 0.091，但**兩者不能直接比較**：參考集不同（SupGP 跳變 vs MEME 重建）、期間不同、small 的下限也不同（這裡 1 km 起算）。比較公平的說法是：在 SupGP 能看到的 1–5 km 機動裡，公開 TLE 約抓到一半。\n- Starlink 是電推，中國衛星多是化學脈衝。化學脈衝在 TLE 上是一次跳變，較容易抓；這裡的數字以 Starlink 為主，不能直接套到中國衛星。\n- SupGP 是業者自己的擬合產品，不是獨立量測；擬合更新或模型切換可能造成假跳變，本專案以抵銷型突波排除與低軌衰減守門降低影響，但無法完全排除。\n- 存檔持續累積，預計 2027 年 1 月樣本更多時重新評估 small 類召回。",
             "ja": "- small 区分の再現率 {small} は従来の MEME 評価の 0.091 より明らかに高いが、**両者は直接比較できない**：参照集合が異なり（SupGP の跳躍 vs MEME の再構成）、期間も、small の下限も異なる（ここでは 1 km から）。公平な言い方は、SupGP で見える 1–5 km の機動のうち、公開 TLE は約半分を捉える、である。\n- Starlink は電気推進、中国衛星の多くは化学推進のパルスである。化学パルスは TLE 上で一度の跳躍となり捉えやすい。ここでの数値は Starlink が中心で、中国衛星にそのまま当てはめることはできない。\n- SupGP は事業者自身のフィット製品であり、独立した測定ではない。フィット更新やモデル切り替えで偽の跳躍が生じうる。本プロジェクトは打ち消し型スパイクの除外と低軌道減衰のガードで影響を抑えているが、完全には排除できない。\n- 保存は継続しており、標本が増える 2027 年 1 月に small 区分の再現率を再評価する予定。",
             "en": "- Small-class recall {small} is clearly higher than the 0.091 of the earlier MEME evaluation, but **the two are not directly comparable**: different reference sets (SupGP jumps vs MEME reconstruction), different periods, and a different lower bound for small (1 km here). The fair statement is: among the 1–5 km maneuvers visible in SupGP, public TLEs catch about half.\n- Starlink uses electric propulsion; Chinese satellites mostly use chemical pulses. A chemical pulse is a single jump in the TLEs and easier to catch; these numbers are dominated by Starlink and do not transfer directly to Chinese satellites.\n- SupGP is the operators' own fit product, not an independent measurement; fit updates or model switches can create false jumps. This project suppresses cancelling spikes and guards against low-orbit decay, but cannot rule them out entirely.\n- The archive keeps growing; small-class recall will be re-evaluated around January 2027 with more samples."},
    "try": {"zh": "▶ 想看單顆衛星的 SupGP 擬合與 TLE 疊圖：在[機動偵測工具頁](/maneuver)查詢任一 Starlink（例如 `STARLINK-11204`），結果頁的 SupGP 節會把擬合半長軸疊在 TLE 上，並列出參考事件與命中情形。",
            "ja": "▶ 個別衛星の SupGP フィットと TLE の重ね描きを見るには：[機動検知ツール](/maneuver)で任意の Starlink（例：`STARLINK-11204`）を検索すると、結果ページの SupGP 節でフィット長半径が TLE に重ねて表示され、参照イベントと命中状況も一覧される。",
            "en": "▶ To see one satellite's SupGP fit overlaid on its TLEs: search any Starlink (e.g. `STARLINK-11204`) on the [maneuver tool page](/maneuver); the SupGP section of the result overlays the fitted semi-major axis on the TLEs and lists the reference events and hits."},
    "src": {"zh": "資料：SupGP 存檔（{period}，{sats} 顆）；評估報告 `{file}`（{gen}）。本頁為 Rust 版原生案例，數字由 `scripts/storymap_export/make_case42_supgp.py` 從評估報告產生。",
            "ja": "データ：SupGP 保存（{period}、{sats} 機）；評価報告 `{file}`（{gen}）。本ページは Rust 版のネイティブ事例で、数値は `scripts/storymap_export/make_case42_supgp.py` が評価報告から生成する。",
            "en": "Data: SupGP archive ({period}, {sats} satellites); evaluation report `{file}` ({gen}). This page is a native Rust-edition case; its numbers are generated from the evaluation report by `scripts/storymap_export/make_case42_supgp.py`."},
    "cols": {"zh": ["業者", "分級", "參考事件", "命中", "召回", "95% 信賴區間", "中位延遲 (h)"],
             "ja": ["事業者", "区分", "参照イベント", "命中", "再現率", "95% 信頼区間", "遅延中央値 (h)"],
             "en": ["Operator", "Class", "Reference events", "Hits", "Recall", "95% CI", "Median delay (h)"]},
    "cls": {"zh": {"small": "small（1–5 km）", "medium": "medium（5–10 km）", "large": "large（≥10 km）"},
            "ja": {"small": "small（1–5 km）", "medium": "medium（5–10 km）", "large": "large（≥10 km）"},
            "en": {"small": "small (1–5 km)", "medium": "medium (5–10 km)", "large": "large (≥10 km)"}},
}


def build(lang: str, ev: dict, fname: str) -> tuple[dict, dict]:
    rows = ev["rows"]
    allr = {r["cls"]: r for r in rows if r["src"] == "ALL"}
    star = {r["cls"]: r for r in rows if r["src"] == "starlink"}
    f3 = lambda x: f"{x:.3f}"
    fm = dict(sats=f"{int(ev['sats']):,}", small=f3(allr["small"]["rec"]), medium=f3(allr["medium"]["rec"]),
              large=f3(allr["large"]["rec"]), d_large=f"{allr['large']['delay']:.0f}", d_small=f"{allr['small']['delay']:.0f}",
              n_star_small=star.get("small", {}).get("n", 0), hit_star_small=star.get("small", {}).get("hit", 0))
    tr = lambda k, **kw: T[k][lang].format(**{**fm, **kw})
    cls = ["small", "medium", "large"]
    lab = [T["cls"][lang][c] for c in cls]
    rec = [allr[c]["rec"] for c in cls]
    fig_rec = {"data": [{"type": "bar", "x": lab, "y": rec, "marker": {"color": ["#f0883e", "#d29922", "#3fb950"]},
                         "text": [f3(v) for v in rec], "textposition": "outside",
                         "error_y": {"type": "data", "symmetric": False,
                                     "array": [allr[c]["hi"] - allr[c]["rec"] for c in cls],
                                     "arrayminus": [allr[c]["rec"] - allr[c]["lo"] for c in cls]}}],
               "layout": {"title": {"text": T["fig_rec"][lang]}, "yaxis": {"range": [0, 1.08], "title": {"text": "recall"}},
                          "height": 380, "showlegend": False}}
    fig_dl = {"data": [{"type": "bar", "x": lab, "y": [allr[c]["delay"] for c in cls], "marker": {"color": "#58a6ff"},
                        "text": [f"{allr[c]['delay']:.1f}" for c in cls], "textposition": "outside"}],
              "layout": {"title": {"text": T["fig_dl"][lang]}, "height": 340, "showlegend": False,
                         "yaxis": {"title": {"text": "h"}, "range": [min(0, min(allr[c]["delay"] or 0 for c in cls) * 1.2), max(allr[c]["delay"] or 0 for c in cls) * 1.18]}}}
    trows = [[r["src"], r["cls"], r["n"], r["hit"], f3(r["rec"]), f"{r['lo']:.3f}–{r['hi']:.3f}",
              "—" if r["delay"] is None else f"{r['delay']:.1f}"] for r in rows]
    nodes = [
        {"t": "title", "s": T["title"][lang], "html": False},
        {"t": "subheader", "s": tr("subtitle"), "html": False},
        {"t": "alert", "kind": "info", "s": tr("lead")},
        {"t": "header", "s": T["h_why"][lang], "html": False},
        {"t": "markdown", "s": tr("why"), "html": False},
        {"t": "header", "s": T["h_method"][lang], "html": False},
        {"t": "markdown", "s": tr("method"), "html": False},
        {"t": "header", "s": T["h_res"][lang], "html": False},
        {"t": "plotly", "fig": fig_rec},
        {"t": "plotly", "fig": fig_dl},
        {"t": "caption", "s": T["tab_cap"][lang], "html": False},
        {"t": "table", "cols": T["cols"][lang], "rows": trows, "n_total": len(trows), "static": True},
    ]
    if ev["l1"]:
        a, b, c = ev["l1"]
        nodes.append({"t": "markdown", "s": tr("l1", a=f"{int(a):,}", b=f"{int(b):,}", c=c), "html": False})
    nodes += [
        {"t": "header", "s": T["h_read"][lang], "html": False},
        {"t": "markdown", "s": tr("read"), "html": False},
        {"t": "alert", "kind": "success", "s": T["try"][lang]},
        {"t": "caption", "s": tr("src", period=ev["period"], file=fname, gen=ev["generated"]), "html": False},
    ]
    return {"case": CASE, "lang": lang, "exported": ev["generated"][:10], "nodes": nodes}, fm


def main():
    p, md = latest_eval()
    ev = parse(md)
    if not any(r["src"] == "ALL" for r in ev["rows"]):
        sys.exit("評估報告中找不到 ALL 列")
    fname = f"docs/eval/{p.name}"
    cctx = zstandard.ZstdCompressor(level=19)
    subs, langs = {}, {}
    for lang in ("zh", "ja", "en"):
        doc, fm = build(lang, ev, fname)
        raw = json.dumps(doc, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        zst = cctx.compress(raw)
        (OUT / f"{CASE}_{lang}.json.zst").write_bytes(zst)
        subs[lang] = T["subtitle"][lang].format(**fm)
        cnt: dict = {}
        for n in doc["nodes"]:
            cnt[n["t"]] = cnt.get(n["t"], 0) + 1
        langs[lang] = {"status": "ok", "error": None, "raw": len(raw), "zst": len(zst), "downsampled_traces": 0, "nodes": cnt}
    ip = OUT / "index.json"
    idx = json.loads(ip.read_text(encoding="utf-8"))
    ent = {"case": CASE, "native": True, "title": T["title"], "subtitle": subs, "langs": langs}
    idx["cases"] = [c for c in idx["cases"] if c.get("case") != CASE] + [ent]
    ip.write_text(json.dumps(idx, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"案例 {CASE}：{p.name} → 42_{{zh,ja,en}}.json.zst；index.json 共 {len(idx['cases'])} 案")


if __name__ == "__main__":
    main()
