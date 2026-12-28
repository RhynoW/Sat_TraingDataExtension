//! StoryMap 案例 14 Block 3：疊加式 L3 融合（LOSO）即時重算。
//!
//! 對照 `tasa14_l3_fusion.py --ext23 --q23` 之 `run_stack(write_output=False)`：
//! - 特徵表：凍結之 `data/benchmark/tasa23_fusion_features_20260804.csv`（23 星候選）
//!   ＋ Q2/Q3 擴充欄（augment_q23：local_gap_d、cad_ratio、in_w1、in_w2；需 TLE 歷史）。
//! - 基底偵測：iter2（k=8，`tasa14_compare.detect_iter2`）於完整 TLE 序列（`load_a`：3 小時稀釋）。
//! - 真值：`ids_truth_set/ids_truth.csv`（＋ext、ext2；TAI→UTC 36/37 秒）。
//! - 逐顆留一衛星（LOSO）訓練 HistGradientBoostingClassifier（max_iter=250、learning_rate=0.08、
//!   random_state=42；n>10000 → early stopping 開啟，以 `gbdt_train` 逐位重現 sklearn）；
//!   θ_add × θ_veto 網格於同 cadence 類之訓練星上選（平均 F1 最大，先到者勝）；被評星評估。
//! - 配對：±1.5 天容差、1 天合併、貪婪一對一（`tasa14_l2_compare.metrics`）。
//!
//! 資料需完整版 `space_db.duckdb`（Python load_a 寫死此檔；`MANEUVER_DB` 可覆寫）；
//! 特徵表／真值 CSV 以 `find_csv` 往上層搜尋，找不到時回「unavailable」錯誤。

use super::gbdt_train::{fit, HgbParams};
use super::num::{median, np_sum};
use anyhow::{anyhow, Context, Result};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;

const NS: i64 = 1_000_000_000;
const DAY_NS: i64 = 86_400 * NS;
const TOL_NS: i64 = 129_600 * NS; // 1.5 天
const CAND_MERGE_D: f64 = 1.0;
const CADENCE_SPLIT_D: f64 = 0.45;
const MIN_GAP_HR: f64 = 3.0;
const TH_ADD: [f64; 5] = [0.55, 0.65, 0.75, 0.85, 1.1];
const TH_VETO: [f64; 3] = [0.0, 0.10, 0.20];

const FEAT_CSV: &str = "data/benchmark/tasa23_fusion_features_20260804.csv";
const PEER_YEARLY_CSV: &str = "data/benchmark/tasa14_14class_peer_yearly_20260804.csv";
const TRUTH: &str = "ids_truth_set/ids_truth.csv";
const TRUTH_EXT: &str = "ids_truth_set/ids_truth_ext.csv";
const TRUTH_EXT2: &str = "ids_truth_set/ids_truth_ext2.csv";

/// tasa23_ext_arena.ALL_SATS23（順序即 LOSO 順序）
pub const ALL_SATS23: [(u32, &str); 23] = [
    (22076, "TOPEX/Poseidon"), (26997, "Jason-1"), (27386, "Envisat"), (33105, "Jason-2"),
    (36508, "CryoSat-2"), (37781, "HY-2A"), (39086, "SARAL"), (41240, "Jason-3"),
    (41335, "Sentinel-3A"), (43437, "Sentinel-3B"), (46469, "HY-2C"), (46984, "Sentinel-6A"),
    (48621, "HY-2D"), (54754, "SWOT"),
    (20436, "SPOT-2"), (22823, "SPOT-3"), (25260, "SPOT-4"), (27421, "SPOT-5"), (66514, "Sentinel-6B"),
    (27391, "GRACE-A"), (27392, "GRACE-B"), (43476, "GRACE-FO-C"), (43477, "GRACE-FO-D"),
];

/// 逐星結果（run_stack 之 per_star 列）
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub norad: u32,
    pub name: String,
    pub cls: String,
    pub th_add: f64,
    pub th_veto: f64,
    pub n_ev: usize,
    pub n_det: usize,
    pub tp: usize,
    pub fp: usize,
    #[serde(rename = "fn")]
    pub fn_: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
}

#[derive(Debug, Clone, Copy)]
struct Metrics {
    n_ev: usize,
    n_det: usize,
    tp: usize,
    fp: usize,
    fn_: usize,
    p: f64,
    r: f64,
    f1: f64,
}

// ── 時間解析 ────────────────────────────────────────────────────────────────

/// "YYYY-MM-DD[ T]HH:MM:SS[.fffffffff][+00:00|Z]" → UTC 奈秒
fn parse_ts(s: &str) -> Option<i64> {
    let s = s.trim().replace('T', " ");
    let s = s.trim_end_matches('Z').trim_end_matches("+00:00");
    let dt = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S"))
        .or_else(|_| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map(|d| d.and_hms_opt(0, 0, 0).unwrap()))
        .ok()?;
    dt.and_utc().timestamp_nanos_opt()
}

fn year_of(ns: i64) -> i32 {
    use chrono::Datelike;
    chrono::DateTime::from_timestamp_nanos(ns).year()
}

/// tasa14_compare.tai2utc
fn tai2utc(ns: i64) -> i64 {
    ns - if year_of(ns) <= 2016 { 36 * NS } else { 37 * NS }
}

fn sec(ns: i64) -> f64 {
    ns as f64 / 1e9
}

// ── 檔案 ────────────────────────────────────────────────────────────────────

fn find(name: &str) -> Result<PathBuf> {
    super::api::find_csv(None, name).ok_or_else(|| anyhow!("unavailable：找不到 {name}"))
}

fn read_csv(name: &str) -> Result<(Vec<String>, Vec<Vec<String>>)> {
    let p = find(name)?;
    let text = std::fs::read_to_string(&p).with_context(|| format!("讀取 {}", p.display()))?;
    let text = text.trim_start_matches('\u{feff}');
    let mut rdr = csv::ReaderBuilder::new().has_headers(true).flexible(true).from_reader(text.as_bytes());
    let hdr: Vec<String> = rdr.headers()?.iter().map(|s| s.to_string()).collect();
    let mut rows = Vec::new();
    for r in rdr.records() {
        rows.push(r?.iter().map(|s| s.to_string()).collect());
    }
    Ok((hdr, rows))
}

fn col(hdr: &[String], name: &str) -> Result<usize> {
    hdr.iter().position(|h| h == name).ok_or_else(|| anyhow!("欄位缺 {name}"))
}

/// 真值事件：norad → [(ws, we)]（依 ws 排序）
type Events = HashMap<u32, Vec<(i64, i64)>>;

fn load_events() -> Result<Events> {
    let mut ev: Events = HashMap::new();
    // ids_truth.csv：dropna(norad)、依 (norad, win_start_tai) 合併 burn
    let (h, rows) = read_csv(TRUTH)?;
    let (cn, cs, ce) = (col(&h, "norad")?, col(&h, "win_start_tai")?, col(&h, "win_end_tai")?);
    let mut seen: HashMap<(u32, String), ()> = HashMap::new();
    for r in &rows {
        let Some(n) = r[cn].trim().parse::<f64>().ok().filter(|v| v.is_finite()) else { continue };
        let n = n as u32;
        if seen.insert((n, r[cs].clone()), ()).is_some() { continue; }
        let (Some(ws), Some(we)) = (parse_ts(&r[cs]), parse_ts(&r[ce])) else { continue };
        ev.entry(n).or_default().push((tai2utc(ws), tai2utc(we)));
    }
    for f in [TRUTH_EXT, TRUTH_EXT2] {
        let (h, rows) = read_csv(f)?;
        let (cn, cs, ce) = (col(&h, "norad")?, col(&h, "win_start_tai")?, col(&h, "win_end_tai")?);
        let mut m: Events = HashMap::new();
        for r in &rows {
            let Some(n) = r[cn].trim().parse::<f64>().ok().filter(|v| v.is_finite()) else { continue };
            let (Some(ws), Some(we)) = (parse_ts(&r[cs]), parse_ts(&r[ce])) else { continue };
            m.entry(n as u32).or_default().push((tai2utc(ws), tai2utc(we)));
        }
        ev.extend(m);
    }
    for v in ev.values_mut() { v.sort_by_key(|e| e.0); }
    Ok(ev)
}

/// 特徵表（augment 前）
struct Cand {
    norad: u32,
    name: String,
    epoch: i64,
    label: f64,
    x: Vec<f64>, // 10 欄 FEATS
}

const FEATS: [&str; 10] = ["z_ls", "z_pe", "z_step", "s_cusum", "s_bocpd", "s_ssa", "s_mad", "cadence_d", "det_it2", "det_pr"];

fn load_features() -> Result<Vec<Cand>> {
    let (h, rows) = read_csv(FEAT_CSV)?;
    let (cn, cm, ce, cl) = (col(&h, "norad")?, col(&h, "name")?, col(&h, "epoch")?, col(&h, "label")?);
    let fi: Vec<usize> = FEATS.iter().map(|f| col(&h, f)).collect::<Result<_>>()?;
    rows.iter().map(|r| {
        let pf = |i: usize| -> Result<f64> {
            let s = r[i].trim();
            if s.is_empty() { Ok(f64::NAN) } else { s.parse::<f64>().with_context(|| format!("數值 {s}")) }
        };
        Ok(Cand {
            norad: r[cn].trim().parse::<f64>()? as u32,
            name: r[cm].clone(),
            epoch: parse_ts(&r[ce]).ok_or_else(|| anyhow!("epoch {}", r[ce]))?,
            label: pf(cl)?,
            x: fi.iter().map(|&i| pf(i)).collect::<Result<_>>()?,
        })
    }).collect()
}

/// fleet：同年全池 cadence 中位（年 → 值，年遞增）
fn load_fleet() -> Result<Vec<(i64, f64)>> {
    let (h, rows) = read_csv(PEER_YEARLY_CSV)?;
    let (cy, cc) = (col(&h, "year")?, col(&h, "cadence_d")?);
    let mut m: std::collections::BTreeMap<i64, Vec<f64>> = Default::default();
    for r in &rows {
        let (Ok(y), Ok(c)) = (r[cy].trim().parse::<f64>(), r[cc].trim().parse::<f64>()) else { continue };
        m.entry(y as i64).or_default().push(c);
    }
    Ok(m.into_iter().map(|(y, v)| (y, median(&v))).collect())
}

// ── TLE（tasa14_compare.load_a）─────────────────────────────────────────────

struct Series {
    t: Vec<i64>,
    a: Vec<f64>,
}

fn db_path() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("MANEUVER_DB").map(PathBuf::from).filter(|p| p.is_file()) {
        return Ok(p);
    }
    find("space_db.duckdb")
}

fn load_a(con: &duckdb::Connection, nid: u32) -> Result<Series> {
    let mut st = con.prepare(
        "SELECT epoch_us(epoch_utc), sma_km FROM raw_tle_archive WHERE norad_id=? AND sma_km IS NOT NULL ORDER BY epoch_utc, sma_km")?;
    let rows: Vec<(i64, f64)> = st.query_map([nid as i64], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut t = Vec::new();
    let mut a = Vec::new();
    let mut last = f64::NAN;
    for (us, v) in rows {
        let ns = us * 1000;
        let s = sec(ns);
        if t.is_empty() || s - last >= MIN_GAP_HR * 3600.0 {
            t.push(ns);
            a.push(v);
            last = s;
        }
    }
    Ok(Series { t, a })
}

// ── iter2（tasa14_compare.detect_iter2）────────────────────────────────────

/// pandas rolling(w, min_periods=3).median()（尾端對齊）
fn rolling_median(x: &[f64], w: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; x.len()];
    let mut buf: Vec<f64> = Vec::with_capacity(w);
    for i in 0..x.len() {
        let lo = (i + 1).saturating_sub(w);
        if i + 1 - lo < 3 { continue; }
        buf.clear();
        buf.extend_from_slice(&x[lo..=i]);
        buf.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = buf.len();
        out[i] = if n % 2 == 1 { buf[n / 2] } else { (buf[n / 2] + buf[n / 2 - 1]) / 2.0 };
    }
    out
}

fn rev(v: &[f64]) -> Vec<f64> {
    v.iter().rev().copied().collect()
}

fn adaptive_lw(tsec: &[f64]) -> usize {
    let gaps: Vec<f64> = tsec.windows(2).map(|w| (w[1] - w[0]) / 86400.0).filter(|&g| g > 0.0).collect();
    let med = if tsec.len() > 1 { median(&gaps) } else { 0.35 };
    let v = (2.5 / med.max(1e-3)).round_ties_even();
    v.clamp(4.0, 12.0) as usize
}

fn shift_signal_w(a: &[f64], tsec: &[f64], mask: &[bool], w: usize) -> Vec<f64> {
    let n = a.len();
    let da: Vec<f64> = a.windows(2).map(|p| p[1] - p[0]).collect();
    let dt: Vec<f64> = tsec.windows(2).map(|p| p[1] - p[0]).collect();
    let good: Vec<usize> = (0..n.saturating_sub(1)).filter(|&i| !mask[i + 1] && !mask[i] && dt[i] > 0.0).collect();
    let sl = if good.len() > 10 {
        median(&good.iter().map(|&i| da[i] / dt[i]).collect::<Vec<_>>())
    } else {
        median(&(0..da.len()).map(|i| da[i] / if dt[i] > 0.0 { dt[i] } else { 1.0 }).collect::<Vec<_>>())
    };
    let rb = rolling_median(a, w);
    let ra = rev(&rolling_median(&rev(a), w));
    let tbr = rolling_median(tsec, w);
    let ta = rev(&rolling_median(&rev(tsec), w));
    (0..n).map(|i| {
        let mb = if i == 0 { f64::NAN } else { rb[i - 1] };
        let tb = if i == 0 { f64::NAN } else { tbr[i - 1] };
        (ra[i] - mb) - sl * (ta[i] - tb)
    }).collect()
}

fn mad_sd(v: &[f64]) -> f64 {
    if v.is_empty() { return f64::NAN; }
    let m = median(v);
    1.4826 * median(&v.iter().map(|x| (x - m).abs()).collect::<Vec<_>>())
}

fn detect_iter2(t: &[i64], a: &[f64], k: f64) -> Vec<i64> {
    let n = a.len();
    let tsec: Vec<f64> = t.iter().map(|&v| sec(v)).collect();
    let w = adaptive_lw(&tsec);
    let mut mask = vec![false; n];
    let mut sig = shift_signal_w(a, &tsec, &mask, w);
    for _ in 0..3 {
        let s: Vec<f64> = (0..n).filter(|&i| sig[i].is_finite() && !mask[i]).map(|i| sig[i]).collect();
        let sd = mad_sd(&s);
        if !sd.is_finite() || sd == 0.0 { break; }
        let mut nm = vec![false; n];
        for j in 0..n {
            if sig[j].abs() > k * sd {
                for m in nm.iter_mut().take((j + w).min(n)).skip(j.saturating_sub(w)) { *m = true; }
            }
        }
        let same = nm.iter().filter(|&&b| b).count() == mask.iter().filter(|&&b| b).count();
        mask = nm;
        if same { break; }
        sig = shift_signal_w(a, &tsec, &mask, w);
    }
    let s: Vec<f64> = sig.iter().copied().filter(|v| v.is_finite()).collect();
    let sd = mad_sd(&s);
    if !sd.is_finite() || sd == 0.0 { return Vec::new(); }
    let mut cand: Vec<usize> = (0..n).filter(|&j| sig[j].abs() > k * sd).collect();
    cand.sort_by(|&x, &y| sig[y].abs().partial_cmp(&sig[x].abs()).unwrap()); // 穩定排序＝Python sorted(key=-|sig|)
    let da: Vec<f64> = a.windows(2).map(|p| (p[1] - p[0]).abs()).collect();
    let mut used = vec![false; n];
    let mut dets = Vec::new();
    for j in cand {
        let (lo, hi) = (j.saturating_sub(w), (j + w).min(n));
        if used[lo..hi].iter().any(|&b| b) { continue; }
        for u in &mut used[lo..hi] { *u = true; }
        let (lo_i, hi_i) = (j.saturating_sub(w), (n - 1).min(j + w - 1));
        let j2 = if hi_i > lo_i {
            let seg = &da[lo_i..hi_i];
            let mut bi = 0;
            for (q, &v) in seg.iter().enumerate() { if v > seg[bi] { bi = q; } }
            lo_i + bi
        } else { j };
        dets.push(t[(j2 + 1).min(n - 1)]);
    }
    dets.sort();
    dets
}

// ── 合併／評估（tasa14_l2_compare）──────────────────────────────────────────

fn merge_epochs(mut e: Vec<i64>, merge_d: f64) -> Vec<i64> {
    if e.is_empty() { return e; }
    e.sort();
    let mut keep = vec![e[0]];
    let mut last = sec(e[0]);
    for &v in &e[1..] {
        if sec(v) - last > merge_d * 86400.0 {
            keep.push(v);
            last = sec(v);
        }
    }
    keep
}

fn metrics(dets: &[i64], ev: &[(i64, i64)], lo: i64, hi: i64) -> Metrics {
    let d: Vec<i64> = dets.iter().copied().filter(|&x| lo <= x && x <= hi).collect();
    let mut used = vec![false; d.len()];
    let mut tp = 0;
    for &(ws, we) in ev {
        let (w0, w1) = (ws - TOL_NS, we + TOL_NS);
        if let Some(i) = (0..d.len()).find(|&i| w0 <= d[i] && d[i] <= w1 && !used[i]) {
            used[i] = true;
            tp += 1;
        }
    }
    let fn_ = ev.len() - tp;
    let fp = used.iter().filter(|&&u| !u).count();
    let p = if tp + fp > 0 { tp as f64 / (tp + fp) as f64 } else { 0.0 };
    let r = if tp + fn_ > 0 { tp as f64 / (tp + fn_) as f64 } else { 0.0 };
    let f1 = if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
    Metrics { n_ev: ev.len(), n_det: d.len(), tp, fp, fn_, p, r, f1 }
}

/// 每星評估所需（star_f1 之 lo／hi／重疊區真值）＋候選
struct Sat {
    norad: u32,
    name: String,
    lo: i64,
    hi: i64,
    ev: Vec<(i64, i64)>,
    base: Vec<i64>,
    base_sec: Vec<f64>,
    rows: Vec<usize>, // 特徵表列索引
    cand_sec: Vec<f64>,
    cand_ep: Vec<i64>,
    cls_dense: bool,
}

/// stacked_dets：iter2 基底 ∪ 高信心補入（θ_add）− 低信心否決（θ_veto）
fn stacked_dets(s: &Sat, proba: &[f64], th_add: f64, th_veto: f64) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    for (i, &bs) in s.base_sec.iter().enumerate() {
        let mut keep = true;
        if th_veto > 0.0 {
            let mut any = false;
            let mut mx = f64::NEG_INFINITY;
            for (k, &cs) in s.cand_sec.iter().enumerate() {
                if (cs - bs).abs() <= 86400.0 {
                    any = true;
                    if proba[k] > mx { mx = proba[k]; }
                }
            }
            if any && mx <= th_veto { keep = false; }
        }
        if keep { out.push(s.base[i]); }
    }
    for (k, &cs) in s.cand_sec.iter().enumerate() {
        if proba[k] >= th_add {
            let far = s.base_sec.is_empty()
                || s.base_sec.iter().map(|&b| (b - cs).abs()).fold(f64::INFINITY, f64::min) > 86400.0;
            if far { out.push(s.cand_ep[k]); }
        }
    }
    merge_epochs(out, CAND_MERGE_D)
}

fn star_f1(s: &Sat, dets: &[i64]) -> Metrics {
    metrics(dets, &s.ev, s.lo, s.hi)
}

// ── 主體 ────────────────────────────────────────────────────────────────────

/// 準備好之輸入（特徵矩陣、標籤、各星資料）
struct Prepared {
    x: Vec<Vec<f64>>,
    y: Vec<f64>,
    sats: Vec<Sat>,
}

fn prepare() -> Result<Prepared> {
    let cands = load_features()?;
    let fleet = load_fleet()?;
    let events = load_events()?;
    let db = db_path()?;
    let con = super::super::index::open_ro(&db).with_context(|| format!("開啟 {}", db.display()))?;

    // augment_q23（依 norad 首次出現順序串接；特徵表本身已依星連續排列）
    let mut order: Vec<u32> = Vec::new();
    for c in &cands { if !order.contains(&c.norad) { order.push(c.norad); } }
    let mut series: HashMap<u32, Series> = HashMap::new();
    for &(n, _) in ALL_SATS23.iter() {
        if order.contains(&n) { series.insert(n, load_a(&con, n)?); }
    }
    for &n in &order {
        if !series.contains_key(&n) { series.insert(n, load_a(&con, n)?); }
    }
    let fleet_gap = |year: i64| -> f64 {
        let mut bi = 0;
        for (i, &(y, _)) in fleet.iter().enumerate() {
            if (y - year).abs() < (fleet[bi].0 - year).abs() { bi = i; }
        }
        fleet[bi].1
    };
    let w1 = (parse_ts("2009-01-01").unwrap(), parse_ts("2010-12-31").unwrap());
    let w2 = (parse_ts("2013-10-01").unwrap(), parse_ts("2014-12-31").unwrap());
    let mut x: Vec<Vec<f64>> = Vec::with_capacity(cands.len());
    let mut y: Vec<f64> = Vec::with_capacity(cands.len());
    let mut meta: Vec<(u32, String, i64)> = Vec::with_capacity(cands.len());
    for &n in &order {
        let s = &series[&n];
        let tsec: Vec<f64> = s.t.iter().map(|&v| sec(v)).collect();
        let grp: Vec<&Cand> = cands.iter().filter(|c| c.norad == n).collect();
        let med_cad = grp[0].x[7];
        for c in grp {
            let cs = sec(c.epoch);
            let sel: Vec<f64> = tsec.iter().copied().filter(|&t| (t - cs).abs() <= 15.0 * 86400.0).collect();
            let gaps: Vec<f64> = sel.windows(2).map(|w| (w[1] - w[0]) / 86400.0).filter(|&g| g > 0.0).collect();
            let lg = if gaps.len() >= 3 { median(&gaps) } else { med_cad };
            let mut row = c.x.clone();
            row.push(lg);
            row.push(lg / fleet_gap(year_of(c.epoch) as i64));
            row.push((c.epoch >= w1.0 && c.epoch <= w1.1) as i32 as f64);
            row.push((c.epoch >= w2.0 && c.epoch <= w2.1) as i32 as f64);
            x.push(row);
            y.push(c.label);
            meta.push((c.norad, c.name.clone(), c.epoch));
        }
    }

    let mut sats = Vec::new();
    for &(n, _) in ALL_SATS23.iter() {
        if !order.contains(&n) { continue; }
        let s = &series[&n];
        let ev_all = events.get(&n).ok_or_else(|| anyhow!("真值缺 {n}"))?;
        if s.t.is_empty() { return Err(anyhow!("TLE 缺 {n}")); }
        let lo = (*s.t.first().unwrap()).max(ev_all.iter().map(|e| e.0).min().unwrap());
        let hi = (*s.t.last().unwrap()).min(ev_all.iter().map(|e| e.1).max().unwrap());
        let ev: Vec<(i64, i64)> = ev_all.iter().copied().filter(|e| e.0 >= lo && e.0 <= hi).collect();
        let base = detect_iter2(&s.t, &s.a, 8.0);
        let rows: Vec<usize> = (0..meta.len()).filter(|&i| meta[i].0 == n).collect();
        let cand_ep: Vec<i64> = rows.iter().map(|&i| meta[i].2).collect();
        sats.push(Sat {
            norad: n,
            name: meta[rows[0]].1.clone(),
            lo, hi, ev,
            base_sec: base.iter().map(|&v| sec(v)).collect(),
            base,
            cand_sec: cand_ep.iter().map(|&v| sec(v)).collect(),
            cand_ep,
            cls_dense: x[rows[0]][7] < CADENCE_SPLIT_D,
            rows,
        });
    }
    let _ = DAY_NS;
    Ok(Prepared { x, y, sats })
}

fn fold(pr: &Prepared, hi_idx: usize) -> Result<Row> {
    let held = &pr.sats[hi_idx];
    let tr_rows: Vec<usize> = (0..pr.x.len()).filter(|&i| !held.rows.contains(&i)).collect();
    let xt: Vec<Vec<f64>> = tr_rows.iter().map(|&i| pr.x[i].clone()).collect();
    let yt: Vec<f64> = tr_rows.iter().map(|&i| pr.y[i]).collect();
    let p = HgbParams { max_iter: 250, learning_rate: 0.08, random_state: 42, ..Default::default() };
    let clf = fit(&xt, &yt, &p)?;
    let mut tr_sats: Vec<usize> = (0..pr.sats.len())
        .filter(|&k| k != hi_idx && pr.sats[k].cls_dense == held.cls_dense).collect();
    if tr_sats.len() < 2 {
        tr_sats = (0..pr.sats.len()).filter(|&k| k != hi_idx).collect();
    }
    let proba_of = |s: &Sat| -> Vec<f64> { s.rows.iter().map(|&i| clf.predict_proba(&pr.x[i])).collect() };
    let tr_proba: Vec<Vec<f64>> = tr_sats.iter().map(|&k| proba_of(&pr.sats[k])).collect();
    let mut best = (1.1, 0.0, -1.0);
    for &ta in &TH_ADD {
        for &tv in &TH_VETO {
            let f1s: Vec<f64> = tr_sats.iter().zip(&tr_proba)
                .map(|(&k, pb)| star_f1(&pr.sats[k], &stacked_dets(&pr.sats[k], pb, ta, tv)).f1).collect();
            let m = np_sum(&f1s) / f1s.len() as f64;
            if m > best.2 { best = (ta, tv, m); }
        }
    }
    let (ta, tv, _) = best;
    let pb = proba_of(held);
    let m = star_f1(held, &stacked_dets(held, &pb, ta, tv));
    Ok(Row {
        norad: held.norad, name: held.name.clone(),
        cls: if held.cls_dense { "dense" } else { "sparse" }.into(),
        th_add: ta, th_veto: tv, n_ev: m.n_ev, n_det: m.n_det, tp: m.tp, fp: m.fp, fn_: m.fn_,
        precision: m.p, recall: m.r, f1: m.f1,
    })
}

/// `tasa14_l3_fusion.run_stack(write_output=False)`（--ext23 --q23）：逐星結果依 F1 遞減（同分維持 LOSO 順序）
pub fn run_stack() -> Result<Vec<Row>> {
    let pr = prepare()?;
    let mut rows: Vec<Row> = (0..pr.sats.len()).into_par_iter().map(|k| fold(&pr, k)).collect::<Result<_>>()?;
    rows.sort_by(|a, b| b.f1.partial_cmp(&a.f1).unwrap());
    Ok(rows)
}

/// 驗證用：每折被評星之預測機率（norad → 機率，順序同特徵表）
pub fn fold_probas() -> Result<Vec<(u32, Vec<f64>, usize)>> {
    let pr = prepare()?;
    (0..pr.sats.len()).into_par_iter().map(|k| {
        let held = &pr.sats[k];
        let tr_rows: Vec<usize> = (0..pr.x.len()).filter(|&i| !held.rows.contains(&i)).collect();
        let xt: Vec<Vec<f64>> = tr_rows.iter().map(|&i| pr.x[i].clone()).collect();
        let yt: Vec<f64> = tr_rows.iter().map(|&i| pr.y[i]).collect();
        let p = HgbParams { max_iter: 250, learning_rate: 0.08, random_state: 42, ..Default::default() };
        let clf = fit(&xt, &yt, &p)?;
        Ok((held.norad, held.rows.iter().map(|&i| clf.predict_proba(&pr.x[i])).collect(), clf.n_iter()))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ts_and_tai() {
        assert_eq!(parse_ts("1992-08-18 03:10:35.302656+00:00"), Some(714107435302656000));
        assert_eq!(tai2utc(parse_ts("2001-12-11T13:08:00").unwrap()), parse_ts("2001-12-11 13:07:24").unwrap());
        assert_eq!(tai2utc(parse_ts("2020-01-01T00:00:37").unwrap()), parse_ts("2020-01-01 00:00:00").unwrap());
    }

    #[test]
    fn merge_and_metrics() {
        let d = merge_epochs(vec![3 * DAY_NS, 0, DAY_NS / 2, 10 * DAY_NS], 1.0);
        assert_eq!(d, vec![0, 3 * DAY_NS, 10 * DAY_NS]);
        let m = metrics(&d, &[(DAY_NS, DAY_NS), (20 * DAY_NS, 20 * DAY_NS)], 0, 30 * DAY_NS);
        assert_eq!((m.tp, m.fp, m.fn_), (1, 2, 1));
    }

    /// 需完整 DB 與特徵表；手動：cargo test --release --bin SatDashboard tasa_l3_dump -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tasa_l3_dump() {
        let t0 = std::time::Instant::now();
        let rows = run_stack().unwrap();
        let el = t0.elapsed().as_secs_f64();
        println!("{}", serde_json::to_string(&rows).unwrap());
        println!("run_stack 耗時 {el:.2} s");
        if let Ok(p) = std::env::var("TASA_L3_X_OUT") {
            let pr = prepare().unwrap();
            let base: Vec<serde_json::Value> = pr.sats.iter().map(|s| serde_json::json!({"norad": s.norad, "base": s.base, "lo": s.lo, "hi": s.hi, "n_ev": s.ev.len()})).collect();
            std::fs::write(p, serde_json::to_string(&serde_json::json!({"x": pr.x, "y": pr.y, "sats": base})).unwrap()).unwrap();
        }
        if let Ok(p) = std::env::var("TASA_L3_PROBA_OUT") {
            let pb = fold_probas().unwrap();
            let v: Vec<serde_json::Value> = pb.iter().map(|(n, p, it)| serde_json::json!({"norad": n, "proba": p, "n_iter": it})).collect();
            std::fs::write(p, serde_json::to_string(&v).unwrap()).unwrap();
        }
    }
}
