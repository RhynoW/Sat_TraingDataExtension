"""StoryMap 案例 43：實踐二十一號與實踐二十五號——從公開 TLE 看中國首次地球同步軌道在軌加注（Rust 原生案例）。

資料：
  - Space-Track 歷史 TLE：data/benchmark/sj21_sj25_backfill/*.tle.gz（2025-01–2026-04 兩星；2021-10–2022-04 SJ-21 與 COMPASS G2）
  - 本地資料庫 space_db.duckdb（raw_tle_archive、tle_raw；2026-04 起）
數字（會合日、重疊期間、傾角變化、Δv、2026 距離）全部由本腳本從 TLE 計算，重跑即更新：
    py -3.13 scripts/storymap_export/make_case43_sj21_sj25.py
輸出 config/maneuver/storymap/43_{zh,ja,en}.json.zst，並在 index.json 加入／更新案例 43。
"""
from __future__ import annotations

import gzip
import json
import math
from pathlib import Path

import duckdb
import numpy as np
import pandas as pd
import zstandard
from sgp4.api import Satrec, jday

ROOT = Path(__file__).resolve().parents[2]
REPO = ROOT.parent
OUT = ROOT / "config" / "maneuver" / "storymap"
BF = REPO / "data" / "benchmark" / "sj21_sj25_backfill"
DB = REPO / "space_db.duckdb"
CASE = 43
MU = 398600.4418
SJ21, SJ25, G2 = 49330, 62485, 34779
GEO_A = 42164.17
V_GEO = math.sqrt(MU / GEO_A)          # km/s


# ── 資料 ──────────────────────────────────────────────────────────────
def read_tle_gz(f: Path) -> pd.DataFrame:
    lines = [ln.rstrip() for ln in gzip.open(f, "rt", encoding="ascii") if ln.strip()]
    rows = []
    for l1, l2 in zip(lines[0::2], lines[1::2]):
        yy, doy = int(l1[18:20]), float(l1[20:32])
        ep = pd.Timestamp(year=2000 + yy if yy < 57 else 1900 + yy, month=1, day=1, tz="UTC") + pd.Timedelta(days=doy - 1)
        rows.append((int(l1[2:7]), ep, l1, l2))
    return pd.DataFrame(rows, columns=["nid", "t", "l1", "l2"])


def load() -> pd.DataFrame:
    bf = read_tle_gz(BF / "sj21_sj25_2025-01_2026-04.tle.gz")
    c = duckdb.connect(str(DB), read_only=True)
    db = c.execute(f"""select norad_id nid, epoch_utc t, line1 l1, line2 l2 from raw_tle_archive where norad_id in ({SJ21},{SJ25})
                       union all select norad_id, tle_epoch, line1, line2 from tle_raw where norad_id in ({SJ21},{SJ25}) and tle_epoch <= now()""").df()
    c.close()
    db["t"] = pd.to_datetime(db.t, utc=True)
    a = pd.concat([bf, db], ignore_index=True).dropna(subset=["l1", "l2"])
    a = a.drop_duplicates(["nid", "t"]).sort_values(["nid", "t"], kind="stable").reset_index(drop=True)
    a["i"] = a.l2.str[8:16].astype(float)
    n = a.l2.str[52:63].astype(float) * 2 * np.pi / 86400
    a["a"] = (MU / n ** 2) ** (1 / 3)
    return a


def gmst(jd: float) -> float:
    d = jd - 2451545.0
    t = d / 36525
    return math.radians((280.46061837 + 360.98564736629 * d + 0.000387933 * t * t - t ** 3 / 38710000) % 360)


def track(a: pd.DataFrame, grid: pd.DatetimeIndex) -> dict:
    """每顆衛星在格點上以「當時最新一筆 TLE」SGP4 推算的 TEME 位置與星下點經度。"""
    out = {}
    g64 = grid.values.astype("datetime64[ns]")
    for nid in (SJ21, SJ25):
        d = a[a.nid == nid].reset_index(drop=True)
        sats = [Satrec.twoline2rv(x, y) for x, y in zip(d.l1, d.l2)]
        idx = np.searchsorted(d.t.values.astype("datetime64[ns]"), g64, side="right") - 1
        pos = np.full((len(grid), 3), np.nan)
        lon = np.full(len(grid), np.nan)
        for k, (t, j) in enumerate(zip(grid, idx)):
            if j < 0:
                continue
            jd, fr = jday(t.year, t.month, t.day, t.hour, t.minute, t.second)
            e, r, _ = sats[j].sgp4(jd, fr)
            if e:
                continue
            pos[k] = r
            lon[k] = (math.degrees(math.atan2(r[1], r[0]) - gmst(jd + fr)) + 180) % 360 - 180
        out[nid] = (pos, lon)
    return out


def analyse() -> dict:
    a = load()
    t_end = a.t.max().floor("6h")
    grid = pd.date_range(pd.Timestamp("2025-01-14", tz="UTC"), t_end, freq="6h")
    tr = track(a, grid)
    dist = np.linalg.norm(tr[SJ21][0] - tr[SJ25][0], axis=1)
    S = pd.DataFrame({"t": grid, "d": dist, "lon21": tr[SJ21][1], "lon25": tr[SJ25][1]}).set_index("t")
    day = S.resample("1D").median()

    meet = S[(S.index >= "2025-05-01") & (S.d < 5)].index[0]
    meet_lon = float(np.nanmedian(np.r_[day.lon21[meet.floor("1D"):][:1], day.lon25[meet.floor("1D"):][:1]]))

    # 6 月接近：每日中位經度的漂移率 > 0.25°/日 的日子（6 小時格點的經度有傾角造成的日週期擺動，所以用每日中位）
    def drift(k):
        x = day[k][(day.index >= "2025-05-25") & (day.index <= meet)]
        f = x.diff()
        f = f[f.abs() > 0.25]
        d0, d1 = f.index[0], f.index[-1]
        return dict(d0=d0, d1=d1, lon0=float(x[d0 - pd.Timedelta("1D")]), lon1=float(x[d1]))
    dr21, dr25 = drift("lon21"), drift("lon25")
    # 7 日中位（容許缺資料日）≤ 2 km 視為 TLE 精度內重疊；機動當天兩星 TLE 更新時間不同造成的短暫假峰值會被中位數濾掉
    med7 = day.d.rolling(7, center=True, min_periods=3).median()
    win = med7[(med7.index >= "2025-06-01") & (med7.index < "2026-02-01")]
    ok = win[win <= 2.0]
    merge0, merge1 = ok.index[0], ok.index[-1]
    sep = med7[(med7.index > merge1) & (med7 > 100)].index[0]                 # 7 日中位拉開到 100 km 以上
    pre = day.d[(day.index > meet.floor("1D")) & (day.index < merge0)]          # 會合後到重疊前的每日中位距離
    late_jan = float(day.d[(day.index >= "2026-01-21") & (day.index < "2026-01-31")].median())

    # 8 月傾角改變：前後各取 10 天中位
    def med_i(nid, lo, hi):
        x = a[(a.nid == nid) & (a.t >= lo) & (a.t < hi)].i
        return float(x.median())
    i0 = (med_i(SJ21, "2025-07-25", "2025-08-04") + med_i(SJ25, "2025-07-25", "2025-08-04")) / 2
    i1 = (med_i(SJ21, "2025-08-14", "2025-08-24") + med_i(SJ25, "2025-08-14", "2025-08-24")) / 2
    di = i0 - i1
    dv = 2 * V_GEO * 1000 * math.sin(math.radians(di) / 2)           # m/s，脈衝近似
    # 機動區間：8 月內相鄰 TLE 傾角變化 > 0.1° 的區段。
    # 起點取兩星「機動前最後一筆 TLE」較晚者（某顆缺資料時不會把區間往前拉），終點取最後一段變化完成的 TLE
    steps = {}
    for nid in (SJ21, SJ25):
        x = a[(a.nid == nid) & (a.t >= "2025-08-01") & (a.t < "2025-08-25")].reset_index(drop=True)
        k = x.index[x.i.diff().abs() > 0.1]
        steps[nid] = [(x.t[j - 1], x.t[j], float(x.i[j - 1]), float(x.i[j])) for j in k]
    burn_lo = max(s[0][0] for s in steps.values())
    burn_hi = max(s[-1][1] for s in steps.values())
    # 同一曆元、根數完全相同的 TLE（編目單位把兩星當同一目標定軌的跡象）
    body = a.assign(body=a.l2.str[8:63])
    j = body[body.nid == SJ21][["t", "body"]].merge(body[body.nid == SJ25][["t", "body"]], on="t", suffixes=("21", "25"))
    same = j[j.body21 == j.body25]
    n_same, same0, same1 = len(same), same.t.min(), same.t.max()

    # 2026 年：傾角自然上升率、兩星距離、經度範圍
    y = a[(a.nid == SJ21) & (a.t >= "2026-01-15")]
    rate = float(np.polyfit((y.t - y.t.iloc[0]).dt.total_seconds() / 86400 / 365.25, y.i, 1)[0])   # °/年
    sk = V_GEO * 1000 * math.radians(rate)                             # 南北位置保持每年所需 m/s
    d26 = day[day.index >= "2026-02-01"].d
    lon26 = pd.concat([day[day.index >= "2026-02-01"].lon21, day[day.index >= "2026-02-01"].lon25])

    # 2022 拖曳北斗
    g = read_tle_gz(BF / "sj21_compassg2_2021-10_2022-04.tle.gz")
    g["a"] = (MU / (g.l2.str[52:63].astype(float) * 2 * np.pi / 86400) ** 2) ** (1 / 3)
    g["e"] = ("0." + g.l2.str[26:33]).astype(float)
    gg = g[g.nid == G2].reset_index(drop=True)
    g_before = float(gg[gg.t < "2022-01-15"].a.iloc[-1] - GEO_A)
    post = gg[gg.t > "2022-02-01"]
    g_after = float(post.a.median() - GEO_A)
    g_peri = float((post.a * (1 - post.e)).median() - GEO_A)
    g_apo = float((post.a * (1 + post.e)).median() - GEO_A)
    g_e = float(post.e.median())
    kj = gg.index[gg.a - GEO_A > 1000][0]
    jump0, jumped = gg.t[kj - 1], gg.t[kj]              # 兩筆之間沒有公開 TLE

    # 千帆（本地資料庫）
    c = duckdb.connect(str(DB), read_only=True)
    qf25 = c.execute("select count(distinct norad_id) from tle_raw where name ilike '%QIANFAN%' and substr(intl_designator,1,2) in ('24','25')").fetchone()[0]
    qfnow = c.execute("select count(distinct norad_id) from tle_raw where name ilike '%QIANFAN%' and tle_epoch > now() - interval 30 day and tle_epoch <= now()").fetchone()[0]
    c.close()

    return dict(a=a, S=S, day=day, meet=meet, merge0=merge0, merge1=merge1, sep=sep, i0=i0, i1=i1, di=di, dv=dv,
                burn_lo=burn_lo, burn_hi=burn_hi, rate=rate, sk=sk, d26lo=float(d26.min()), d26hi=float(d26.max()),
                lon26lo=float(lon26.min()), lon26hi=float(lon26.max()), g_before=g_before, g_after=g_after, jumped=jumped,
                jump0=jump0, g_peri=g_peri, g_apo=g_apo, g_e=g_e, meet_lon=meet_lon, dr21=dr21, dr25=dr25,
                pre_lo=float(pre.min()), pre_hi=float(pre.max()), late_jan=late_jan, steps21=steps[SJ21],
                qf25=int(qf25), qfnow=int(qfnow), n_same=n_same, same0=same0, same1=same1, data_end=a.t.max(), n_tle={n: int((a.nid == n).sum()) for n in (SJ21, SJ25)})


# ── 文字 ──────────────────────────────────────────────────────────────
T = {
    "title": {"zh": "案例四十三：實踐二十一號與實踐二十五號——公開 TLE 看見的中國首次地球同步軌道在軌加注",
              "ja": "事例四十三：実践二十一号と実践二十五号——公開 TLE で見る中国初の静止軌道上燃料補給",
              "en": "Case 43: Shijian-21 and Shijian-25 — China's First GEO Refueling as Seen in Public TLEs"},
    "subtitle": {"zh": "美國國防部《2026 年中國軍力報告》（2026-12-29）證實，中國在 2025 年於地球同步軌道完成首次衛星對衛星燃料加注。只用公開 TLE，就能看出兩星 6 月會合、7 月起位置重疊、8 月一起改變軌道面約 {di}°（約 {dv} m/s），2025 年底開始分開。",
                 "ja": "米国防総省の『2026 年中国軍事力報告』（2026-12-29）は、中国が 2025 年に静止軌道で初の衛星間燃料補給を行ったことを確認した。公開 TLE だけでも、2 機が 6 月に会合し、7 月から位置が重なり、8 月に一緒に軌道面を約 {di}°（約 {dv} m/s）変え、2025 年末に離れ始めた様子が読み取れる。",
                 "en": "The U.S. DoD's 2026 China Military Power Report (2026-12-29) confirms that China completed its first satellite-to-satellite refueling in geosynchronous orbit in 2025. Public TLEs alone show the two satellites meeting in June, overlapping from July, changing their orbital plane together by about {di}° (about {dv} m/s) in August, and starting to separate at the end of 2025."},
    "lead": {"zh": "**先講結論**：加注本身在 TLE 上看不到，但前後的軌道動作看得很清楚。{meet} 兩星在東經約 {meet_lon}° 會合；{merge0} 起兩星的 TLE 位置在精度內重疊，一直到 {merge1}。{burn}，兩星分幾段同時把傾角從 {i0}° 降到 {i1}°，以脈衝近似估算約 **{dv} m/s**，和前美國太空司令部副司令 Shaw 所說「超過 330 m/s、地球同步軌道史上最大的單次機動」相近，也和報告「約相當於 6 年位置保持的推進劑」同一量級。兩星在 {merge1} 之後開始拉開，{sep} 起相距超過 100 km；2026 年都停在東經 {lon26lo}–{lon26hi}° 之間，彼此相距約 {d26lo}–{d26hi} km。",
             "ja": "**結論から**：燃料補給そのものは TLE には現れないが、その前後の軌道上の動きははっきり見える。{meet} に 2 機は東経約 {meet_lon}° で会合し、{merge0} から {merge1} まで 2 機の TLE 位置は精度内で重なっていた。{burn}、2 機は数回に分けて同時に軌道傾斜角を {i0}° から {i1}° に下げた。インパルス近似で約 **{dv} m/s** となり、元米宇宙コマンド副司令官 Shaw 氏の「330 m/s 超、静止軌道史上最大の単一機動」という発言に近く、報告の「位置保持約 6 年分の推進剤」とも同じ桁である。2 機は {merge1} 以降に離れ始め、{sep} から距離は 100 km を超えた。2026 年はともに東経 {lon26lo}–{lon26hi}° の間に留まり、互いの距離は約 {d26lo}–{d26hi} km である。",
             "en": "**Bottom line**: the refueling itself is invisible in TLEs, but the orbital moves around it are clear. On {meet} the two satellites met near {meet_lon}°E; from {merge0} until {merge1} their TLE positions overlapped within TLE accuracy. Over {burn}, in several steps, both lowered their inclination together from {i0}° to {i1}°, about **{dv} m/s** by the impulsive approximation, close to former U.S. Space Command deputy commander Shaw's \"more than 330 m/s, the largest single maneuver ever in geosynchronous orbit\" and of the same order as the report's \"about six years of station-keeping propellant\". They began drifting apart after {merge1} and were more than 100 km apart from {sep}; through 2026 both stay between {lon26lo}°E and {lon26hi}°E, about {d26lo}–{d26hi} km apart."},
    "h_rep": {"zh": "報告說了什麼", "ja": "報告の内容", "en": "What the report says"},
    "rep": {"zh": "- **在軌加注**：報告確認，中國在 2025 年首次在地球同步軌道完成衛星對衛星燃料加注，執行衛星是實踐二十一號（SJ-21）與實踐二十五號（SJ-25）（第 19 頁）。SJ-25 於 2025 年 1 月發射，擔任補給星。\n- **之後的機動**：加注後接著進行該高度有史以來最大的機動，消耗約 6 年的位置保持燃料（第 19 頁）。\n- **報告的定位**：報告把這件事放在「反太空能力發展」一節，並說它延續了中國 2022 年的非合作衛星捕獲技術示範（第 19 頁）。在軌服務可以延長衛星壽命；同樣的接近、捕獲、拖曳能力，也可能用來威脅他國衛星。SJ-21 在 2022 年 1 月曾把失效的北斗 COMPASS G2 拖離地球同步軌道（見下文；報告沒有點名北斗）。\n- **其他太空進展**：2025 年中國發射 93 次，比 2024 年多 37%（第 18 頁；第 17 頁另寫增加 35%）；吉林一號商業遙測衛星到 2025 年 10 月約 140 顆（第 16 頁）；千帆（G60）2025 年發射 54 顆，在軌運作 108 顆，遠低於業者原訂年底的 648 顆（第 18 頁；第 16 頁寫約 100 顆），目標是 2030 年前超過 1 萬顆（第 16 頁）。本專案資料庫中，國際編號為 2024–2025 年的千帆衛星有 {qf25} 顆，到 {data_end} 在軌 {qfnow} 顆。\n- **美方反應**：據 SatNews 報導，美國太空軍的 RG-XX 計畫也已把在軌加注列入需求。",
            "ja": "- **軌道上燃料補給**：報告は、中国が 2025 年に静止軌道で初の衛星間燃料補給を行い、実施したのは実践二十一号（SJ-21）と実践二十五号（SJ-25）であると確認した（19 ページ）。SJ-25 は 2025 年 1 月に打ち上げられ補給機を務めた。\n- **その後の機動**：補給に続いて同高度で史上最大の機動を行い、位置保持約 6 年分の燃料を消費した（19 ページ）。\n- **報告での位置づけ**：報告はこれを「対宇宙能力の開発」の節に置き、中国が 2022 年に行った非協力衛星の捕獲技術実証の延長だとしている（19 ページ）。軌道上サービスは衛星の寿命延長に使える一方、同じ接近・捕獲・曳航の能力は他国衛星への脅威にもなりうる。SJ-21 は 2022 年 1 月、故障した北斗 COMPASS G2 を静止軌道から曳航した（後述。報告は北斗を名指ししていない）。\n- **その他の宇宙分野の進展**：2025 年の中国の打ち上げは 93 回で前年比 37% 増（18 ページ。17 ページには 35% 増とも書かれている）。商業観測衛星「吉林一号」は 2025 年 10 月時点で約 140 機（16 ページ）。千帆（G60）は 2025 年に 54 機を打ち上げ、運用中は 108 機で、事業者が掲げた年末 648 機を大きく下回る（18 ページ。16 ページでは約 100 機）。目標は 2030 年までに 1 万機超（16 ページ）。本プロジェクトのデータベースでは、国際標識が 2024–2025 年の千帆衛星は {qf25} 機、{data_end} 時点の在軌数は {qfnow} 機である。\n- **米側の反応**：SatNews によれば、米宇宙軍の RG-XX 計画も軌道上燃料補給を要件に加えている。",
            "en": "- **On-orbit refueling**: the report confirms that in 2025 China conducted its first-ever satellite-to-satellite refueling in geosynchronous orbit, between Shijian-21 (SJ-21) and Shijian-25 (SJ-25) (p. 19). SJ-25 launched in January 2025 as the tanker.\n- **The maneuver after**: it was followed by the largest-ever maneuver at that altitude, consuming about six years of station-keeping fuel (p. 19).\n- **How the report frames it**: the report places this under counterspace developments and says it builds on China's 2022 demonstration of non-cooperative satellite capture technology (p. 19). On-orbit servicing can extend satellite life; the same approach, capture and towing skills could also threaten other countries' satellites. In January 2022 SJ-21 towed the defunct BeiDou satellite COMPASS G2 out of geosynchronous orbit (see below; the report does not name BeiDou).\n- **Other space developments**: China launched 93 times in 2025, 37% more than in 2024 (p. 18; p. 17 says 35%); the commercial Jilin-1 imaging constellation reached about 140 satellites by October 2025 (p. 16); Qianfan (G60) launched 54 satellites in 2025, bringing it to 108 operational, far short of the company's goal of 648 by year's end (p. 18; p. 16 says about 100), with a goal of more than 10,000 by 2030 (p. 16). In this project's database, {qf25} Qianfan satellites carry 2024–2025 international designators, and {qfnow} are in orbit as of {data_end}.\n- **U.S. response**: according to SatNews, the U.S. Space Force's RG-XX program now includes on-orbit refueling among its requirements."},
    "h_tl": {"zh": "公開 TLE 看到的時間線", "ja": "公開 TLE で見た時系列", "en": "The timeline in public TLEs"},
    "tl_cols": {"zh": ["時間", "從 TLE 看到的事"], "ja": ["時期", "TLE から読み取れること"], "en": ["When", "What the TLEs show"]},
    "tl": {"zh": [["2025-01", "SJ-25 發射後進入地球同步軌道，停在東經約 120°；SJ-21 在東經約 149°，緩慢往西漂移"],
                  ["{f21}", "SJ-21 短暫加速往西漂移，從東經 {l21a}° 移到 {l21b}° 後停住"],
                  ["{f25}", "SJ-25 往東漂移（每天約 {v25}°），從東經 {l25a}° 移到 {l25b}° 後停住"],
                  ["{meet}", "兩星在東經約 {meet_lon}° 會合，距離首次小於 5 km；到 {merge0} 前，每日中位距離在 {pre_lo}–{pre_hi} km 之間"],
                  ["{merge0} – {merge1}", "兩星的 TLE 位置在精度內重疊（7 日中位距離 ≤ 2 km）；{same0} 至 {same1} 間有 {n_same} 筆兩星同一時刻、根數完全相同的 TLE"],
                  ["{burn}", "兩星分幾段同時把傾角從 {i0}° 降到 {i1}°（合計約 {dv} m/s），之後仍然重疊"],
                  ["{merge1} – {sep}", "兩星開始拉開；{sep} 起相距超過 100 km，1 月下旬約 {late_jan} km"],
                  ["2026 全年", "兩星都停在東經 {lon26lo}–{lon26hi}°，相距約 {d26lo}–{d26hi} km；傾角每年自然上升約 {rate}°，沒有做南北位置保持"]],
           "ja": [["2025-01", "SJ-25 が打ち上げ後に静止軌道に入り東経約 120° に定位。SJ-21 は東経約 149° でゆっくり西へドリフト"],
                  ["{f21}", "SJ-21 が一時的に西向きドリフトを加速し、東経 {l21a}° から {l21b}° へ移動して停止"],
                  ["{f25}", "SJ-25 が東へドリフト（1 日約 {v25}°）し、東経 {l25a}° から {l25b}° へ移動して停止"],
                  ["{meet}", "2 機が東経約 {meet_lon}° で会合し、距離が初めて 5 km 未満に。{merge0} までの日中央値距離は {pre_lo}–{pre_hi} km"],
                  ["{merge0} – {merge1}", "2 機の TLE 位置が精度内で重なる（7 日中央値距離 ≤ 2 km）。{same0} から {same1} の間に、2 機で同時刻・要素が完全に同じ TLE が {n_same} 件"],
                  ["{burn}", "2 機が数回に分けて同時に傾斜角を {i0}° から {i1}° に下げる（計約 {dv} m/s）。その後も重なったまま"],
                  ["{merge1} – {sep}", "2 機が離れ始め、{sep} から 100 km 超、1 月下旬には約 {late_jan} km"],
                  ["2026 年通年", "2 機とも東経 {lon26lo}–{lon26hi}° に留まり、距離は約 {d26lo}–{d26hi} km。傾斜角は年約 {rate}° 自然に増加し、南北位置保持は行っていない"]],
           "en": [["2025-01", "SJ-25 reaches geosynchronous orbit after launch and parks near 120°E; SJ-21 is near 149°E, drifting slowly west"],
                  ["{f21}", "SJ-21 briefly speeds up its westward drift, moving from {l21a}°E to {l21b}°E and stopping there"],
                  ["{f25}", "SJ-25 drifts east (about {v25}° a day) from {l25a}°E to {l25b}°E and stops"],
                  ["{meet}", "The two meet near {meet_lon}°E, closer than 5 km for the first time; until {merge0} the daily median distance stays between {pre_lo} and {pre_hi} km"],
                  ["{merge0} – {merge1}", "Their TLE positions overlap within accuracy (7-day median distance ≤ 2 km); between {same0} and {same1}, {n_same} TLEs for the two have the same epoch and identical elements"],
                  ["{burn}", "Both lower inclination together in several steps from {i0}° to {i1}° (about {dv} m/s in total) and still overlap afterwards"],
                  ["{merge1} – {sep}", "They begin drifting apart; more than 100 km from {sep}, about {late_jan} km by late January"],
                  ["Throughout 2026", "Both stay between {lon26lo}°E and {lon26hi}°E, about {d26lo}–{d26hi} km apart; inclination rises naturally by about {rate}° a year, with no north–south station-keeping"]]},
    "fig_lon": {"zh": "星下點經度（每日中位；東經，度）", "ja": "衛星直下点の経度（日中央値、東経、度）", "en": "Sub-satellite longitude (daily median, °E)"},
    "fig_dist": {"zh": "兩星距離（每日中位，對數刻度；陰影＝TLE 精度內重疊；小於 0.01 km 以 0.01 表示）", "ja": "2 機間の距離（日中央値、対数目盛、網掛け＝TLE 精度内で重なる期間、0.01 km 未満は 0.01 で表示）", "en": "Distance between the two (daily median, log scale; shaded = overlapping within TLE accuracy; values below 0.01 km shown as 0.01)"},
    "fig_inc": {"zh": "軌道傾角（每筆 TLE）：8 月兩星一起降低約 {di}°", "ja": "軌道傾斜角（TLE ごと）：8 月に 2 機そろって約 {di}° 低下", "en": "Inclination (every TLE): both drop by about {di}° together in August"},
    "h_dv": {"zh": "8 月那次機動有多大", "ja": "8 月の機動の規模", "en": "How big was the August maneuver"},
    "dv": {"zh": "只改軌道面時，所需速度變化可用 Δv ＝ 2 v sin(Δi／2) 估算。地球同步軌道速度 v ≈ {v} km/s，Δi ≈ {di}°，得 Δv ≈ **{dv} m/s**。以 SJ-21 的 TLE 看，傾角分 {n_steps} 段變化：{steps21}（括號為變化後第一筆 TLE 的日期）；SJ-25 在同一段時間降到相同傾角。\n\n比較：地球同步衛星若不做南北位置保持，日月引力會讓傾角每年增加約 0.75–0.95°。兩星在 2026 年的傾角每年上升約 {rate}°，要抵銷它每年約需 {sk} m/s。換算下來，8 月這一次約等於 {yrs} 年的南北位置保持，和報告「約 6 年」同一量級（實際年數依衛星與年份不同）。",
           "ja": "軌道面だけを変える場合、必要な速度変化は Δv ＝ 2 v sin(Δi／2) で見積もれる。静止軌道の速度 v ≈ {v} km/s、Δi ≈ {di}° から Δv ≈ **{dv} m/s** となる。SJ-21 の TLE では傾斜角は {n_steps} 段階で変化した：{steps21}（括弧内は変化後最初の TLE の日付）。SJ-25 も同じ期間に同じ傾斜角まで下がった。\n\n比較：静止衛星が南北位置保持を行わないと、月・太陽の引力で傾斜角は年約 0.75–0.95° 増える。2 機の 2026 年の傾斜角は年約 {rate}° 増えており、これを打ち消すには年約 {sk} m/s が必要である。換算すると、8 月の 1 回は南北位置保持約 {yrs} 年分にあたり、報告の「約 6 年」と同じ桁である（実際の年数は衛星や年によって異なる）。",
           "en": "For a pure plane change the velocity change is Δv = 2 v sin(Δi/2). With geosynchronous orbital speed v ≈ {v} km/s and Δi ≈ {di}°, Δv ≈ **{dv} m/s**. In SJ-21's TLEs the inclination changed in {n_steps} steps: {steps21} (dates are the first TLE after each change); SJ-25 came down to the same inclination over the same days.\n\nFor comparison: without north–south station-keeping, lunar and solar gravity raise a geosynchronous satellite's inclination by about 0.75–0.95° a year. The pair's inclination in 2026 rises by about {rate}° a year, which would take about {sk} m/s a year to cancel. The August maneuver therefore equals about {yrs} years of north–south station-keeping, the same order as the report's \"about six years\" (the exact figure depends on the satellite and the year)."},
    "h_tow": {"zh": "2022 年：SJ-21 拖曳北斗 COMPASS G2", "ja": "2022 年：SJ-21 による北斗 COMPASS G2 の曳航", "en": "2022: SJ-21 tows BeiDou's COMPASS G2"},
    "tow": {"zh": "SJ-21 於 2021 年 10 月發射。從 Space-Track 歷史 TLE 看，失效的 COMPASS G2 原本在地球同步軌道下方約 {gb} km；{jump0} 至 {jumped} 之間（這段沒有公開 TLE），它被移到近地點高於地球同步軌道約 {gp} km、遠地點高約 {gapo} km 的墳墓軌道（偏心率約 {ge}，半長軸高約 {ga} km），SJ-21 隨後回到地球同步軌道。這次示範了捕獲並拖曳另一顆衛星的能力。報告提到的「2022 年非合作衛星捕獲技術示範」，SatNews 等報導指的就是這次，但報告本身沒有點名北斗。",
            "ja": "SJ-21 は 2021 年 10 月に打ち上げられた。Space-Track の過去 TLE によると、故障した COMPASS G2 はもともと静止軌道の約 {gb} km 下にあったが、{jump0} から {jumped} の間（この間の公開 TLE はない）に、近地点が静止軌道より約 {gp} km、遠地点が約 {gapo} km 高い墓場軌道（離心率約 {ge}、長半径は約 {ga} km 高い）へ移され、SJ-21 はその後静止軌道に戻った。他の衛星を捕獲・曳航する能力の実証である。報告が言う「2022 年の非協力衛星捕獲技術の実証」について、SatNews などの報道はこの件を指すとしているが、報告自体は北斗を名指ししていない。",
            "en": "SJ-21 launched in October 2021. In Space-Track's historical TLEs, the defunct COMPASS G2 sat about {gb} km below geosynchronous altitude; between {jump0} and {jumped} (no public TLEs in that gap) it was moved to a graveyard orbit with perigee about {gp} km and apogee about {gapo} km above geosynchronous altitude (eccentricity about {ge}, semi-major axis about {ga} km above), and SJ-21 then returned to geosynchronous orbit. It demonstrated capturing and towing another satellite. SatNews and other outlets identify it as the \"2022 demonstration of non-cooperative satellite capture technology\" the report mentions, though the report itself does not name BeiDou."},
    "h_read": {"zh": "怎麼解讀", "ja": "どう読むか", "en": "How to read this"},
    "read": {"zh": "- TLE 只看得到位置，看不到燃料流動。「位置重疊」是指兩星距離小於 TLE 的精度（地球同步軌道約數公里），單靠 TLE 不能證明對接。重疊期間兩星常在同一時刻發布根數完全相同的 TLE（{n_same} 筆），很可能是編目單位當時把兩者當作同一個目標定軌；這也表示這段期間的「距離約 0」部分來自同一組根數，不是兩次獨立量測。對接與加注的確認來自美國國防部報告與商業追蹤公司的光學觀測。\n- 8 月機動時兩星仍然重疊，代表很可能是合體狀態一起機動；是哪一顆點火，TLE 看不出來。\n- 距離是用兩星各自當時最新的 TLE 以 SGP4 推算。機動前後兩星的 TLE 更新時間不同，會出現短暫的假距離峰值（例如 {burn} 的數百到數千公里），不代表真的分開。\n- 本頁只描述軌道上看得到的事；任務目的以報告的評估為準，本頁不另作推論。\n- 本地資料庫在 2026 年 4 月以前沒有這兩顆衛星的資料，2025 年的部分以 Space-Track 歷史 TLE 補齊；全期共用 SJ-21 {n21} 筆、SJ-25 {n25} 筆 TLE。",
             "ja": "- TLE で分かるのは位置だけで、燃料の移送は見えない。「位置が重なる」とは 2 機の距離が TLE の精度（静止軌道で数 km 程度）より小さいという意味で、TLE だけではドッキングを証明できない。重なっていた期間、2 機は同時刻に要素が完全に同じ TLE が出ることが多く（{n_same} 件）、カタログ側が当時 2 機を同一目標として軌道決定していた可能性が高い。つまりこの期間の「距離ほぼ 0」は一部同じ要素に由来し、2 回の独立した測定ではない。ドッキングと燃料補給の確認は米国防総省の報告と商業追跡企業の光学観測による。\n- 8 月の機動時も 2 機は重なっており、結合状態で一緒に機動した可能性が高い。どちらが噴射したかは TLE からは分からない。\n- 距離は 2 機それぞれのその時点の最新 TLE から SGP4 で求めている。機動前後は 2 機の TLE 更新時刻がずれるため、一時的な見かけの距離ピーク（{burn} の数百〜数千 km など）が生じるが、実際に離れたことを意味しない。\n- 本ページは軌道上で見えることだけを記述する。任務の目的は報告の評価に従い、本ページでは推論しない。\n- ローカルデータベースには 2026 年 4 月以前のこの 2 機のデータがなく、2025 年分は Space-Track の過去 TLE で補った。全期間で SJ-21 {n21} 件、SJ-25 {n25} 件の TLE を使用。",
             "en": "- TLEs show position, not fuel flow. \"Overlapping\" means the two are closer than TLE accuracy (a few kilometres at geosynchronous altitude); TLEs alone cannot prove docking. During the overlap the two often received TLEs with the same epoch and identical elements ({n_same} of them), most likely because the cataloguer was then fitting them as a single target; so part of the \"distance ≈ 0\" comes from one shared element set rather than two independent measurements. Docking and refueling are confirmed by the DoD report and by commercial trackers' optical observations.\n- The pair still overlapped during the August maneuver, so they most likely maneuvered while joined; which one fired cannot be told from TLEs.\n- Distances use each satellite's latest TLE at the time, propagated with SGP4. Around maneuvers the two TLE sets update at different times, which produces brief false distance spikes (hundreds to thousands of kilometres over {burn}); they do not mean the pair actually separated.\n- This page only describes what is visible in the orbits; for mission purpose, refer to the report's assessment. This page draws no further inference.\n- The local database has no data on these two satellites before April 2026; 2025 comes from Space-Track historical TLEs. In all, {n21} TLEs for SJ-21 and {n25} for SJ-25 are used."},
    "try": {"zh": "▶ 想看 2026 年以後的偵測結果：在[機動偵測工具頁](/maneuver)查詢 NORAD `49330`（SJ-21）或 `62485`（SJ-25）。工具頁只讀本地資料庫，所以只涵蓋 2026 年 4 月以後。",
            "ja": "▶ 2026 年以降の検知結果を見るには：[機動検知ツール](/maneuver)で NORAD `49330`（SJ-21）または `62485`（SJ-25）を検索。ツールはローカルデータベースのみを読むため、2026 年 4 月以降に限られる。",
            "en": "▶ For detections from 2026 on: search NORAD `49330` (SJ-21) or `62485` (SJ-25) on the [maneuver tool page](/maneuver). The tool reads only the local database, so it covers April 2026 onward."},
    "h_ref": {"zh": "參考資料", "ja": "参考資料", "en": "References"},
    "ref": {"zh": "- 美國國防部，《Military and Security Developments Involving the People's Republic of China 2026》，2026-12-29，太空相關內容在第 16–19 頁（印刷頁碼）：[PDF](https://media.defense.gov/2026/Dec/29/2004050646/-1/-1/1/2026-CHINA-MILITARY-POWER-REPORT.PDF)\n- SatNews，〈Pentagon Confirms China Completed First GEO Satellite-to-Satellite Refueling in 2025〉，2026-12-30：[連結](https://satnews.com/2026/12/30/pentagon-confirms-china-completed-first-geo-satellite-to-satellite-refueling-in-2025/)\n- DefenseScoop，2026 年中國軍力報告摘要，2026-12-30：[連結](https://defensescoop.com/2026/12/30/2026-china-military-power-report/)\n- AIAA 轉述 COMSPOC 等追蹤公司觀測，2025-06-20：[連結](https://aiaa.org/2025/06/20/sat-tracking-firms-say-chinese-satellite-appears-to-be-trying-first-ever-on-orbit-refueling/)\n- 南華早報，〈China pulled off high-orbit refuelling and may beat US to moon, ex-space officials say〉：引述 John Shaw 中將「地球同步軌道史上最大的單次機動」、速度變化超過 330 m/s，並說兩星自 7 月初對接：[連結](https://www.scmp.com/news/china/science/article/3324468/china-pulled-high-orbit-refuelling-and-may-beat-us-moon-ex-space-officials-say)",
            "ja": "- 米国防総省『Military and Security Developments Involving the People's Republic of China 2026』2026-12-29、宇宙関連は 16–19 ページ（印刷ページ番号）：[PDF](https://media.defense.gov/2026/Dec/29/2004050646/-1/-1/1/2026-CHINA-MILITARY-POWER-REPORT.PDF)\n- SatNews「Pentagon Confirms China Completed First GEO Satellite-to-Satellite Refueling in 2025」2026-12-30：[リンク](https://satnews.com/2026/12/30/pentagon-confirms-china-completed-first-geo-satellite-to-satellite-refueling-in-2025/)\n- DefenseScoop、2026 年中国軍事力報告の要約、2026-12-30：[リンク](https://defensescoop.com/2026/12/30/2026-china-military-power-report/)\n- AIAA による COMSPOC など追跡企業の観測の紹介、2025-06-20：[リンク](https://aiaa.org/2025/06/20/sat-tracking-firms-say-chinese-satellite-appears-to-be-trying-first-ever-on-orbit-refueling/)\n- South China Morning Post「China pulled off high-orbit refuelling and may beat US to moon, ex-space officials say」：John Shaw 中将の「静止軌道史上最大の単一機動」、速度変化 330 m/s 超という発言と、2 機が 7 月初めからドッキングしているとの記述：[リンク](https://www.scmp.com/news/china/science/article/3324468/china-pulled-high-orbit-refuelling-and-may-beat-us-moon-ex-space-officials-say)",
            "en": "- U.S. Department of Defense, Military and Security Developments Involving the People's Republic of China 2026, 2026-12-29, space sections on pp. 16–19 (printed page numbers): [PDF](https://media.defense.gov/2026/Dec/29/2004050646/-1/-1/1/2026-CHINA-MILITARY-POWER-REPORT.PDF)\n- SatNews, \"Pentagon Confirms China Completed First GEO Satellite-to-Satellite Refueling in 2025\", 2026-12-30: [link](https://satnews.com/2026/12/30/pentagon-confirms-china-completed-first-geo-satellite-to-satellite-refueling-in-2025/)\n- DefenseScoop, summary of the 2026 China Military Power Report, 2026-12-30: [link](https://defensescoop.com/2026/12/30/2026-china-military-power-report/)\n- AIAA, reporting COMSPOC and other trackers' observations, 2025-06-20: [link](https://aiaa.org/2025/06/20/sat-tracking-firms-say-chinese-satellite-appears-to-be-trying-first-ever-on-orbit-refueling/)\n- South China Morning Post, \"China pulled off high-orbit refuelling and may beat US to moon, ex-space officials say\": quotes Lt Gen John Shaw on \"the largest single manoeuvre ever conducted in geosynchronous orbit\", a velocity change of more than 330 m/s, and says the pair had been docked since early July: [link](https://www.scmp.com/news/china/science/article/3324468/china-pulled-high-orbit-refuelling-and-may-beat-us-moon-ex-space-officials-say)"},
    "src": {"zh": "資料：Space-Track 歷史 TLE（data/benchmark/sj21_sj25_backfill/）＋本地資料庫（2026-04 起，至 {data_end}）。本頁為 Rust 版原生案例，數字由 `scripts/storymap_export/make_case43_sj21_sj25.py` 從 TLE 計算。",
            "ja": "データ：Space-Track の過去 TLE（data/benchmark/sj21_sj25_backfill/）＋ローカルデータベース（2026-04 以降、{data_end} まで）。本ページは Rust 版のネイティブ事例で、数値は `scripts/storymap_export/make_case43_sj21_sj25.py` が TLE から計算する。",
            "en": "Data: Space-Track historical TLEs (data/benchmark/sj21_sj25_backfill/) plus the local database (April 2026 to {data_end}). This page is a native Rust-edition case; its numbers are computed from the TLEs by `scripts/storymap_export/make_case43_sj21_sj25.py`."},
}


def fmt(r: dict, lang: str) -> dict:
    d = lambda t: t.strftime("%Y-%m-%d")
    yrs = r["dv"] / r["sk"]
    st = r["steps21"]
    lp, rp = ("(", ")") if lang == "en" else ("（", "）")
    steps21 = f"{st[0][2]:.2f}°" + "".join(f" → {s[3]:.2f}°{lp}{s[1].strftime('%m-%d')}{rp}" for s in st)
    to = " to " if lang == "en" else "～"
    dr21, dr25 = r["dr21"], r["dr25"]
    n25 = (dr25["d1"] - dr25["d0"]).days + 1
    return dict(f21=f"{d(dr21['d0'])}{to}{d(dr21['d1'])}", l21a=f"{dr21['lon0']:.1f}", l21b=f"{dr21['lon1']:.1f}",
                f25=f"{d(dr25['d0'])}{to}{d(dr25['d1'])}", l25a=f"{dr25['lon0']:.1f}", l25b=f"{dr25['lon1']:.1f}",
                v25=f"{(dr25['lon1'] - dr25['lon0']) / n25:.1f}", meet_lon=f"{r['meet_lon']:.1f}",
                pre_lo=f"{r['pre_lo']:.0f}", pre_hi=f"{r['pre_hi']:.0f}", late_jan=f"{round(r['late_jan'], -1):.0f}",
                jump0=d(r["jump0"]), gp=f"{r['g_peri']:,.0f}", gapo=f"{r['g_apo']:,.0f}", ge=f"{r['g_e']:.3f}",
                steps21=steps21, n_steps=len(st),
meet=d(r["meet"]), merge0=d(r["merge0"]), merge1=d(r["merge1"]), sep=d(r["sep"]),
                burn=f"{d(r['burn_lo'])}～{d(r['burn_hi'])}" if lang != "en" else f"{d(r['burn_lo'])} to {d(r['burn_hi'])}",
                i0=f"{r['i0']:.2f}", i1=f"{r['i1']:.2f}", di=f"{r['di']:.1f}", dv=f"{r['dv']:.0f}", v=f"{V_GEO:.3f}",
                rate=f"{r['rate']:.2f}", sk=f"{r['sk']:.0f}", yrs=f"{yrs:.0f}",
                d26lo=f"{r['d26lo']:.0f}", d26hi=f"{r['d26hi']:,.0f}", lon26lo=f"{r['lon26lo']:.1f}", lon26hi=f"{r['lon26hi']:.1f}",
                gb=f"{abs(r['g_before']):.0f}", ga=f"{r['g_after']:,.0f}", jumped=d(r["jumped"]),
                qf25=r["qf25"], qfnow=r["qfnow"], data_end=d(r["data_end"]),
                n21=f"{r['n_tle'][SJ21]:,}", n25=f"{r['n_tle'][SJ25]:,}",
                n_same=r["n_same"], same0=d(r["same0"]), same1=d(r["same1"]))


def figures(r: dict, lang: str, fm: dict) -> list:
    day, a = r["day"], r["a"]
    ts = lambda idx: [t.strftime("%Y-%m-%d") for t in idx]
    names = {SJ21: "SJ-21 (49330)", SJ25: "SJ-25 (62485)"}
    col = {SJ21: "#f0883e", SJ25: "#58a6ff"}
    lon = {"data": [{"type": "scatter", "mode": "lines", "name": names[n], "x": ts(day.index),
                     "y": [None if np.isnan(v) else round(float(v), 3) for v in day[k]], "line": {"color": col[n]}}
                    for n, k in ((SJ21, "lon21"), (SJ25, "lon25"))],
           "layout": {"title": {"text": T["fig_lon"][lang]}, "height": 380, "yaxis": {"title": {"text": "°E"}},
                      "legend": {"orientation": "h", "y": -0.15}}}
    dd = day[day.index >= "2025-05-01"].d
    shade = [{"type": "rect", "xref": "x", "yref": "paper", "x0": fm["merge0"], "x1": fm["merge1"], "y0": 0, "y1": 1,
              "fillcolor": "rgba(63,185,80,0.15)", "line": {"width": 0}}]
    dist = {"data": [{"type": "scatter", "mode": "lines", "name": "SJ-21 ↔ SJ-25", "x": ts(dd.index),
                      "y": [None if np.isnan(v) else round(max(float(v), 0.01), 3) for v in dd], "line": {"color": "#d2a8ff"}}],
            "layout": {"title": {"text": T["fig_dist"][lang]}, "height": 380, "shapes": shade, "showlegend": False,
                       "yaxis": {"type": "log", "title": {"text": "km"}}}}
    inc = {"data": [], "layout": {"title": {"text": T["fig_inc"][lang].format(**fm)}, "height": 380,
                                   "yaxis": {"title": {"text": "°"}}, "legend": {"orientation": "h", "y": -0.15}}}
    for n in (SJ21, SJ25):
        x = a[(a.nid == n) & (a.a > 40000)]                 # 只畫進入地球同步軌道後（排除 SJ-25 轉移軌道段）
        x = x.groupby(x.t.dt.floor("12h")).i.median()
        inc["data"].append({"type": "scatter", "mode": "markers", "name": names[n], "x": [t.strftime("%Y-%m-%d %H:%M") for t in x.index],
                            "y": [round(float(v), 3) for v in x], "marker": {"size": 3, "color": col[n]}})
    return [lon, dist, inc]


def build(lang: str, r: dict) -> tuple[dict, dict]:
    fm = fmt(r, lang)
    tr = lambda k: T[k][lang].format(**fm)
    figs = figures(r, lang, fm)
    rows = [[c.format(**fm) for c in row] for row in T["tl"][lang]]
    nodes = [
        {"t": "title", "s": T["title"][lang], "html": False},
        {"t": "subheader", "s": tr("subtitle"), "html": False},
        {"t": "alert", "kind": "info", "s": tr("lead")},
        {"t": "header", "s": T["h_rep"][lang], "html": False},
        {"t": "markdown", "s": tr("rep"), "html": False},
        {"t": "header", "s": T["h_tl"][lang], "html": False},
        {"t": "table", "cols": T["tl_cols"][lang], "rows": rows, "n_total": len(rows), "static": True},
        {"t": "plotly", "fig": figs[0]},
        {"t": "plotly", "fig": figs[1]},
        {"t": "plotly", "fig": figs[2]},
        {"t": "header", "s": T["h_dv"][lang], "html": False},
        {"t": "markdown", "s": tr("dv"), "html": False},
        {"t": "header", "s": T["h_tow"][lang], "html": False},
        {"t": "markdown", "s": tr("tow"), "html": False},
        {"t": "header", "s": T["h_read"][lang], "html": False},
        {"t": "markdown", "s": tr("read"), "html": False},
        {"t": "alert", "kind": "success", "s": T["try"][lang]},
        {"t": "header", "s": T["h_ref"][lang], "html": False},
        {"t": "markdown", "s": T["ref"][lang], "html": False},
        {"t": "caption", "s": tr("src"), "html": False},
    ]
    return {"case": CASE, "lang": lang, "exported": fm["data_end"], "nodes": nodes}, fm


def main():
    r = analyse()
    cctx = zstandard.ZstdCompressor(level=19)
    subs, langs = {}, {}
    for lang in ("zh", "ja", "en"):
        doc, fm = build(lang, r)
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
    fm = fmt(r, "zh")
    print(f"案例 {CASE}：會合 {fm['meet']}；重疊 {fm['merge0']}–{fm['merge1']}；分開 {fm['sep']}；"
          f"傾角 {fm['i0']}→{fm['i1']}（{fm['di']}°，{fm['dv']} m/s，約 {fm['yrs']} 年南北保持 @ {fm['sk']} m/s/年）；"
          f"2026 距離 {fm['d26lo']}–{fm['d26hi']} km；經度 {fm['lon26lo']}–{fm['lon26hi']}°E；G2 −{fm['gb']}→+{fm['ga']} km，近地點 +{fm['gp']}、遠地點 +{fm['gapo']}（{fm['jump0']}～{fm['jumped']}）；SJ-21 漂移 {fm['f21']} {fm['l21a']}→{fm['l21b']}；SJ-25 {fm['f25']} {fm['l25a']}→{fm['l25b']}；會合後 {fm['pre_lo']}–{fm['pre_hi']} km；"
          f"千帆 {fm['qf25']}／{fm['qfnow']}；index.json 共 {len(idx['cases'])} 案")


if __name__ == "__main__":
    main()
