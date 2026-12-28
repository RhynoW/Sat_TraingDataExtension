//! TASA／NASA-ILRS 標竿「即時重算」（StoryMap 案例 14 ⑤⑦⑧；maneuver_app_2026December.py 的
//! `run_case14_live_block1`、`run_case14_curve_reproduction_live`、`load_case14_success_def_demo_data`）。
//!
//! 演算法逐行對照 repo 根目錄研究腳本：
//! - `tasa14_compare.py`：load_a（3 小時稀釋）、detrend_step、robust_sigma、detect、detect_iter（位準位移，LW=6）、
//!   detect_iter2（cadence 自適應窗＋邊緣定時）、evaluate（±1.5 天窗、貪婪一對一配對）
//! - `tasa14_l2_compare.py`：windowed_l2（150 點窗、步長 100、邊緣 4）、merge_epochs、fuse_vote、metrics
//! - `tasa14_pdf_baseline.py`：detect_pred（前向預測誤差，deg=1）、detect_pdf（statsmodels LOWESS 殘差）
//! - `tasa23_ext_arena.py`：ALL_SATS23、load_events_ext2（ids_truth.csv＋ext＋ext2）
//!
//! 時間一律以 UTC 奈秒（i64）保存；需要「秒」時同 Python 修正版 `tsec_of`：`(ns as f64) / 1e9`。
//! 加總、中位數依 numpy 語意（num::np_sum 成對加總、num::median），以便與 Python 逐位一致。
//!
//! 端點（只在完整版 space_db.duckdb 可用時開放；公開網站模式由 public.rs 封鎖）：
//! - `GET /api/maneuver/tasa/status`：是否可即時重算
//! - `GET /api/maneuver/tasa/block1`：23 星 × 10 方法 P/R/F1
//! - `GET /api/maneuver/tasa/curve`：曲線法重現版（predict_error k=50、lowess_resid k=20）
//! - `GET /api/maneuver/tasa/successdef`：Jason-3 檢測成功定義示範（detect_iter k=6）

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use super::api::{bad, find_csv};
use super::num::{median, nanmedian, np_sum};
use crate::state::AppState;

const NS: i64 = 1_000_000_000;
const DAY_NS: i64 = 86_400 * NS;
pub const TOL_D: f64 = 1.5;
pub const MERGE_D: f64 = 1.0;
const ROLL: usize = 21;
const MIN_GAP_HR: f64 = 3.0;
const LW: usize = 6;

/// 14 星原始標竿（tasa14_compare.SATS）
pub const SATS14: [(u32, &str); 14] = [
    (22076, "TOPEX/Poseidon"), (26997, "Jason-1"), (27386, "Envisat"), (33105, "Jason-2"),
    (36508, "CryoSat-2"), (37781, "HY-2A"), (39086, "SARAL"), (41240, "Jason-3"),
    (41335, "Sentinel-3A"), (43437, "Sentinel-3B"), (46469, "HY-2C"), (46984, "Sentinel-6A"),
    (48621, "HY-2D"), (54754, "SWOT"),
];
/// tasa19 EXT_SATS ＋ tasa23 EXT_SATS2
pub const SATS_EXT9: [(u32, &str); 9] = [
    (20436, "SPOT-2"), (22823, "SPOT-3"), (25260, "SPOT-4"), (27421, "SPOT-5"), (66514, "Sentinel-6B"),
    (27391, "GRACE-A"), (27392, "GRACE-B"), (43476, "GRACE-FO-C"), (43477, "GRACE-FO-D"),
];

pub fn all_sats23() -> impl Iterator<Item = (u32, &'static str)> {
    SATS14.iter().chain(SATS_EXT9.iter()).copied()
}

/// UTC 奈秒 → 秒（同 Python 修正版 tsec_of：int64 ns 轉 float64 再除 1e9）
#[inline]
pub fn sec(ns: i64) -> f64 { ns as f64 / 1e9 }

pub fn tsec(t: &[i64]) -> Vec<f64> { t.iter().map(|&x| sec(x)).collect() }

// ── 真值 ────────────────────────────────────────────────────────────────────

/// 機動事件窗（UTC 奈秒）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Win { pub ws: i64, pub we: i64 }

pub type Events = HashMap<u32, Vec<Win>>;

/// tai2utc：TAI 字串 → UTC 奈秒（年 ≤2016 減 36 秒，否則 37 秒；同 Python 寫法）
pub fn tai2utc(s: &str) -> Option<i64> {
    let s = s.trim();
    let dt = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f")).ok()?;
    use chrono::Datelike;
    let off = if dt.year() <= 2016 { 36 } else { 37 };
    Some(dt.and_utc().timestamp_nanos_opt()? - off * NS)
}

fn read_csv(p: &std::path::Path) -> anyhow::Result<(Vec<String>, Vec<Vec<String>>)> {
    let raw = std::fs::read(p)?;
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&raw);
    let mut rd = csv::ReaderBuilder::new().flexible(true).from_reader(raw);
    let head: Vec<String> = rd.headers()?.iter().map(str::to_string).collect();
    let mut rows = Vec::new();
    for r in rd.records() {
        rows.push(r?.iter().map(str::to_string).collect());
    }
    Ok((head, rows))
}

fn col(head: &[String], name: &str) -> anyhow::Result<usize> {
    head.iter().position(|h| h == name).ok_or_else(|| anyhow::anyhow!("CSV 缺欄位 {name}"))
}

fn parse_norad(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() { return None; }
    s.parse::<u32>().ok().or_else(|| s.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v as u32))
}

/// tasa14_compare.load_events：ids_truth.csv，依 (norad, win_start_tai 字串) 合併 burn → 事件（we 取該組第一筆）
pub fn load_events14(text_path: &std::path::Path) -> anyhow::Result<Events> {
    let (h, rows) = read_csv(text_path)?;
    let (cn, cs, ce) = (col(&h, "norad")?, col(&h, "win_start_tai")?, col(&h, "win_end_tai")?);
    let mut grp: BTreeMap<(u32, String), (Option<i64>, Option<i64>)> = BTreeMap::new();
    for r in &rows {
        let Some(n) = r.get(cn).and_then(|s| parse_norad(s)) else { continue };
        let key = r.get(cs).cloned().unwrap_or_default();
        let e = grp.entry((n, key)).or_insert((None, None));
        // groupby.first 取第一個非缺值
        if e.0.is_none() { e.0 = r.get(cs).and_then(|s| tai2utc(s)); }
        if e.1.is_none() { e.1 = r.get(ce).and_then(|s| tai2utc(s)); }
    }
    let mut ev: Events = HashMap::new();
    for ((n, _), (ws, we)) in grp {
        if let (Some(ws), Some(we)) = (ws, we) { ev.entry(n).or_default().push(Win { ws, we }); }
    }
    for v in ev.values_mut() { v.sort_by_key(|w| w.ws); }
    Ok(ev)
}

/// ids_truth_ext*.csv：每列一個事件，該檔出現的 norad 整組覆寫
fn merge_ext(ev: &mut Events, p: &std::path::Path) -> anyhow::Result<()> {
    let (h, rows) = read_csv(p)?;
    let (cn, cs, ce) = (col(&h, "norad")?, col(&h, "win_start_tai")?, col(&h, "win_end_tai")?);
    let mut m: BTreeMap<u32, Vec<Win>> = BTreeMap::new();
    for r in &rows {
        let Some(n) = r.get(cn).and_then(|s| parse_norad(s)) else { continue };
        let (Some(ws), Some(we)) = (r.get(cs).and_then(|s| tai2utc(s)), r.get(ce).and_then(|s| tai2utc(s))) else { continue };
        m.entry(n).or_default().push(Win { ws, we });
    }
    for (n, mut v) in m {
        v.sort_by_key(|w| w.ws);
        ev.insert(n, v);
    }
    Ok(())
}

fn truth_path(name: &str) -> anyhow::Result<PathBuf> {
    find_csv(None, &format!("ids_truth_set/{name}")).ok_or_else(|| anyhow::anyhow!("找不到 ids_truth_set/{name}"))
}

/// tasa23_ext_arena.load_events_ext2
pub fn load_events_ext2() -> anyhow::Result<Events> {
    let mut ev = load_events14(&truth_path("ids_truth.csv")?)?;
    merge_ext(&mut ev, &truth_path("ids_truth_ext.csv")?)?;
    merge_ext(&mut ev, &truth_path("ids_truth_ext2.csv")?)?;
    Ok(ev)
}

// ── TLE ─────────────────────────────────────────────────────────────────────

/// tasa14_compare.load_a：raw_tle_archive 的 (epoch, sma)，相鄰點至少間隔 3 小時。
/// 次排序鍵 sma_km 使同 epoch 多筆時結果固定（Python 修正版同）。
pub fn load_a(con: &duckdb::Connection, nid: u32) -> anyhow::Result<Option<(Vec<i64>, Vec<f64>)>> {
    let mut st = con.prepare("SELECT epoch_us(epoch_utc), sma_km FROM raw_tle_archive \
                              WHERE norad_id=? AND sma_km IS NOT NULL ORDER BY epoch_utc, sma_km")?;
    let rows: Vec<(i64, f64)> = st.query_map(duckdb::params![nid as i64], |r| Ok((r.get::<_, i64>(0)? * 1000, r.get::<_, f64>(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(thin(&rows))
}

pub fn thin(rows: &[(i64, f64)]) -> Option<(Vec<i64>, Vec<f64>)> {
    if rows.is_empty() { return None; }
    let gap = MIN_GAP_HR * 3600.0;
    let (mut t, mut a) = (vec![rows[0].0], vec![rows[0].1]);
    let mut last = sec(rows[0].0);
    for &(ti, ai) in &rows[1..] {
        let s = sec(ti);
        if s - last >= gap { t.push(ti); a.push(ai); last = s; }
    }
    Some((t, a))
}

// ── pandas rolling median ───────────────────────────────────────────────────

/// Series.rolling(w, min_periods).median()（尾端對齊；輸入無 NaN）
pub fn rolling_median(x: &[f64], w: usize, minp: usize) -> Vec<f64> {
    (0..x.len()).map(|i| {
        let lo = (i + 1).saturating_sub(w);
        if i + 1 - lo >= minp { median(&x[lo..=i]) } else { f64::NAN }
    }).collect()
}

/// Series.rolling(w, center=True, min_periods).median()（w 為奇數：i−(w−1)/2 … i+(w−1)/2）
pub fn rolling_median_center(x: &[f64], w: usize, minp: usize) -> Vec<f64> {
    let n = x.len();
    let off = (w - 1) / 2;
    (0..n).map(|i| {
        let end = (i + 1 + off).min(n);
        let start = (i + 1 + off).saturating_sub(w);
        if end > start && end - start >= minp { median(&x[start..end]) } else { f64::NAN }
    }).collect()
}

/// s[::-1].rolling(w, min_periods).median()[::-1]：x[i..i+w] 的中位數
pub fn rolling_median_fwd(x: &[f64], w: usize, minp: usize) -> Vec<f64> {
    let n = x.len();
    (0..n).map(|i| {
        let hi = (i + w).min(n);
        if hi - i >= minp { median(&x[i..hi]) } else { f64::NAN }
    }).collect()
}

/// 1.4826·MAD（np.median；空陣列 NaN）
fn mad_sigma(x: &[f64]) -> f64 {
    if x.is_empty() { return f64::NAN; }
    let m = median(x);
    let d: Vec<f64> = x.iter().map(|v| (v - m).abs()).collect();
    1.4826 * median(&d)
}

/// tasa14_compare.robust_sigma（只取有限值）
pub fn robust_sigma(s: &[f64]) -> f64 {
    let x: Vec<f64> = s.iter().copied().filter(|v| v.is_finite()).collect();
    mad_sigma(&x)
}

/// 第一個最大值索引（np.argmax）
fn argmax_by<F: Fn(usize) -> f64>(idx: &[usize], f: F) -> usize {
    let mut best = idx[0];
    let mut bv = f(best);
    for &j in &idx[1..] {
        let v = f(j);
        if v > bv { bv = v; best = j; }
    }
    best
}

fn argmax(x: &[f64]) -> usize {
    let mut b = 0;
    for i in 1..x.len() { if x[i] > x[b] { b = i; } }
    b
}

// ── tasa14_compare 偵測器 ───────────────────────────────────────────────────

/// detrend_step：s[i] = Δa[i] − rolling_median(Δa, 21, center, min_periods=5)
pub fn detrend_step(a: &[f64]) -> Vec<f64> {
    let da: Vec<f64> = a.windows(2).map(|w| w[1] - w[0]).collect();
    let base = rolling_median_center(&da, ROLL, 5);
    da.iter().zip(&base).map(|(d, b)| d - b).collect()
}

/// 旗標點依 MERGE_D 合併為單一偵測（取 |sig| 最大者，第一個最大值）
fn merge_flags(idx: &[usize], ts: &[f64], sig: &[f64], t: &[i64]) -> Vec<i64> {
    let mut dets = Vec::new();
    if idx.is_empty() { return dets; }
    let mut grp = vec![idx[0]];
    for &j in &idx[1..] {
        if ts[j] - ts[*grp.last().unwrap()] <= MERGE_D * 86400.0 {
            grp.push(j);
        } else {
            dets.push(t[argmax_by(&grp, |k| sig[k].abs())]);
            grp = vec![j];
        }
    }
    dets.push(t[argmax_by(&grp, |k| sig[k].abs())]);
    dets
}

/// detect：|s| > thr_abs（km），合併 1 天內旗標
pub fn detect(t: &[i64], a: &[f64], thr_abs: f64) -> Vec<i64> {
    if a.len() < 2 { return Vec::new(); }
    let s = detrend_step(a);
    let te = &t[1..];
    let idx: Vec<usize> = (0..s.len()).filter(|&i| s[i].is_finite() && s[i].abs() > thr_abs).collect();
    merge_flags(&idx, &tsec(te), &s, te)
}

/// _shift_signal_w：前後中位位準位移（去阻力斜率）
pub fn shift_signal_w(a: &[f64], ts: &[f64], mask: &[bool], w: usize) -> Vec<f64> {
    let n = a.len();
    if n < 2 { return vec![f64::NAN; n]; }
    let da: Vec<f64> = a.windows(2).map(|x| x[1] - x[0]).collect();
    let dt: Vec<f64> = ts.windows(2).map(|x| x[1] - x[0]).collect();
    let good: Vec<usize> = (0..n - 1).filter(|&i| !mask[i + 1] && !mask[i] && dt[i] > 0.0).collect();
    let sl = if good.len() > 10 {
        median(&good.iter().map(|&i| da[i] / dt[i]).collect::<Vec<_>>())
    } else {
        median(&(0..n - 1).map(|i| da[i] / if dt[i] > 0.0 { dt[i] } else { 1.0 }).collect::<Vec<_>>())
    };
    let shift1 = |v: Vec<f64>| -> Vec<f64> { let mut o = vec![f64::NAN; v.len()]; o[1..].copy_from_slice(&v[..v.len() - 1]); o };
    let mb = shift1(rolling_median(a, w, 3));
    let ma = rolling_median_fwd(a, w, 3);
    let tb = shift1(rolling_median(ts, w, 3));
    let ta = rolling_median_fwd(ts, w, 3);
    (0..n).map(|i| (ma[i] - mb[i]) - sl * (ta[i] - tb[i])).collect()
}

pub fn shift_signal(a: &[f64], ts: &[f64], mask: &[bool]) -> Vec<f64> { shift_signal_w(a, ts, mask, LW) }

/// adaptive_lw：位準位移窗點數 = round(2.5 天 / 中位更新間隔)，夾於 [4, 12]（Python round：四捨六入五成雙）
pub fn adaptive_lw(ts: &[f64]) -> usize {
    let gaps: Vec<f64> = ts.windows(2).map(|x| (x[1] - x[0]) / 86400.0).collect();
    let med = if gaps.is_empty() { 0.35 } else { median(&gaps.iter().copied().filter(|&g| g > 0.0).collect::<Vec<_>>()) };
    let r = (2.5 / med.max(1e-3)).round_ties_even();
    r.clamp(4.0, 12.0) as usize
}

fn iter_sd(sig: &[f64], mask: Option<&[bool]>) -> f64 {
    let s: Vec<f64> = (0..sig.len()).filter(|&i| sig[i].is_finite() && mask.map_or(true, |m| !m[i])).map(|i| sig[i]).collect();
    mad_sigma(&s)
}

/// detect_iter（edge=false, w=LW）／detect_iter2（edge=true, w=adaptive_lw）共用主體
fn detect_iter_core(t: &[i64], a: &[f64], k: f64, n_iter: usize, w: usize, edge: bool) -> Vec<i64> {
    let n = a.len();
    if n < 2 { return Vec::new(); }
    let ts = tsec(t);
    let mut mask = vec![false; n];
    let mut sig = shift_signal_w(a, &ts, &mask, w);
    let count = |m: &[bool]| m.iter().filter(|&&b| b).count();
    for _ in 0..n_iter {
        let sd = iter_sd(&sig, Some(&mask));
        if !sd.is_finite() || sd == 0.0 { break; }
        let mut nm = vec![false; n];
        for j in 0..n {
            if sig[j].abs() > k * sd {
                for x in &mut nm[j.saturating_sub(w)..(j + w).min(n)] { *x = true; }
            }
        }
        if count(&nm) == count(&mask) { break; }
        mask = nm;
        sig = shift_signal_w(a, &ts, &mask, w);
    }
    let sd = iter_sd(&sig, None);
    if !sd.is_finite() || sd == 0.0 { return Vec::new(); }
    let mut cand: Vec<usize> = (0..n).filter(|&j| sig[j].abs() > k * sd).collect();
    // sorted(cand, key=-|sig|)：穩定排序
    cand.sort_by(|&x, &y| sig[y].abs().partial_cmp(&sig[x].abs()).unwrap_or(std::cmp::Ordering::Equal));
    let mut used = vec![false; n];
    let da: Vec<f64> = a.windows(2).map(|x| (x[1] - x[0]).abs()).collect();
    let mut dets = Vec::new();
    for j in cand {
        let (lo, hi) = (j.saturating_sub(w), (j + w).min(n));
        if used[lo..hi].iter().any(|&b| b) { continue; }
        for x in &mut used[lo..hi] { *x = true; }
        if edge {
            let (lo_i, hi_i) = (j.saturating_sub(w), (n - 1).min(j + w - 1));
            let j2 = if hi_i > lo_i { lo_i + argmax(&da[lo_i..hi_i]) } else { j };
            dets.push(t[(j2 + 1).min(n - 1)]);
        } else {
            dets.push(t[j]);
        }
    }
    dets.sort();
    dets
}

pub fn detect_iter(t: &[i64], a: &[f64], k: f64) -> Vec<i64> { detect_iter_core(t, a, k, 3, LW, false) }

pub fn detect_iter2(t: &[i64], a: &[f64], k: f64) -> Vec<i64> {
    let w = adaptive_lw(&tsec(t));
    detect_iter_core(t, a, k, 3, w, true)
}

// ── 評估 ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics { pub n_ev: usize, pub n_det: usize, pub tp: usize, pub fp: usize, pub fn_: usize,
                     pub precision: f64, pub recall: f64, pub f1: f64 }

/// 評估區間：TLE 與真值皆有；回傳 (lo, hi, 區間內事件)
pub fn overlap(t: &[i64], ev: &[Win]) -> Option<(i64, i64, Vec<Win>)> {
    if t.is_empty() || ev.is_empty() { return None; }
    let lo = t[0].max(ev.iter().map(|e| e.ws).min()?);
    let hi = t[t.len() - 1].min(ev.iter().map(|e| e.we).max()?);
    let v: Vec<Win> = ev.iter().copied().filter(|e| e.ws >= lo && e.ws <= hi).collect();
    Some((lo, hi, v))
}

/// tasa14_l2_compare.metrics（＝ evaluate 的配對部分）：±1.5 天、依事件順序取第一個未用偵測
pub fn metrics(dets: &[i64], ev: &[Win], lo: i64, hi: i64) -> Metrics {
    let d: Vec<i64> = dets.iter().copied().filter(|&x| lo <= x && x <= hi).collect();
    let tol = (TOL_D * DAY_NS as f64) as i64;
    let mut used = vec![false; d.len()];
    let mut tp = 0;
    for e in ev {
        let (w0, w1) = (e.ws - tol, e.we + tol);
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
    Metrics { n_ev: ev.len(), n_det: d.len(), tp, fp, fn_, precision: p, recall: r, f1 }
}

/// tasa14_compare.evaluate：len(a) < 30、無真值或無重疊事件 → None
pub fn evaluate<F: Fn(&[i64], &[f64]) -> Vec<i64>>(t: &[i64], a: &[f64], ev: Option<&Vec<Win>>, detfn: F) -> Option<Metrics> {
    if a.len() < 30 { return None; }
    let (lo, hi, v) = overlap(t, ev?)?;
    if v.is_empty() { return None; }
    Some(metrics(&detfn(t, a), &v, lo, hi))
}

// ── L2 滑動窗（tasa14_l2_compare）────────────────────────────────────────────

const WIN: usize = 150;
const STEP: usize = 100;
const EDGE: usize = 4;
pub const CHANS: [&str; 4] = ["cusum", "bocpd", "ssa", "mad3sig"];

/// windowed_l2：{channel: [epoch]}（未合併）
pub fn windowed_l2(t: &[i64], a: &[f64]) -> [Vec<i64>; 4] {
    let n = a.len();
    let mut out: [Vec<i64>; 4] = Default::default();
    let mut start = 0;
    while start < n {
        let end = n.min(start + WIN);
        let (aw, tw) = (&a[start..end], &t[start..end]);
        if aw.len() >= 24 {
            let res = super::stats::run_all(aw);
            for (ci, c) in CHANS.iter().enumerate() {
                for &idx in &res.get(c).unwrap().events {
                    if EDGE <= idx && idx < aw.len() - EDGE { out[ci].push(tw[idx]); }
                }
            }
        }
        if start + WIN >= n { break; }
        start += STEP;
    }
    out
}

/// merge_epochs：排序後，與上一個保留點相距 > 1 天才保留
pub fn merge_epochs(epochs: &[i64]) -> Vec<i64> {
    let mut e = epochs.to_vec();
    e.sort();
    let mut keep = Vec::new();
    let Some(&first) = e.first() else { return keep };
    keep.push(first);
    let mut last = sec(first);
    for &x in &e[1..] {
        let s = sec(x);
        if s - last > MERGE_D * 86400.0 { keep.push(x); last = s; }
    }
    keep
}

/// fuse_vote：至少 min_ch 個通道在 1 天窗內都有事件 → 融合偵測（取組內中位時刻）
pub fn fuse_vote(ch: &[Vec<i64>; 4], min_ch: usize) -> Vec<i64> {
    let mut allev: Vec<(i64, &str)> = Vec::new();
    for (ci, c) in CHANS.iter().enumerate() {
        for e in merge_epochs(&ch[ci]) { allev.push((e, c)); }
    }
    allev.sort();
    let mut used = vec![false; allev.len()];
    let mut dets = Vec::new();
    for i in 0..allev.len() {
        if used[i] { continue; }
        let (e0, c0) = allev[i];
        let mut grp_ch = vec![c0];
        let mut grp_t = vec![e0];
        used[i] = true;
        for j in i + 1..allev.len() {
            if used[j] { continue; }
            if sec_delta(allev[j].0 - e0) <= MERGE_D * 86400.0 {
                if !grp_ch.contains(&allev[j].1) { grp_ch.push(allev[j].1); }
                grp_t.push(allev[j].0);
                used[j] = true;
            } else {
                break;
            }
        }
        if grp_ch.len() >= min_ch { dets.push(grp_t[grp_t.len() / 2]); }
    }
    merge_epochs(&dets)
}

/// Timedelta.total_seconds()（ns / 1e9）
fn sec_delta(d: i64) -> f64 { d as f64 / 1e9 }

// ── 曲線法（tasa14_pdf_baseline）─────────────────────────────────────────────

/// _adaptive_w：TLE 頻率 f（個/天）→ 窗寬 w = clip(round(16 − 3.2 f), 6, 20)
pub fn adaptive_w(ts: &[f64]) -> usize {
    let n = ts.len();
    let span_d = (ts[n - 1] - ts[0]) / 86400.0;
    let f = n as f64 / span_d.max(1.0);
    (16.0 - 3.2 * f).round_ties_even().clamp(6.0, 20.0) as usize
}

/// _pred_error（deg=1）：e[i] = a[i] − 前 w 點一次擬合外推值；bad 點不參與擬合；有效點 < max(4, w/2) → NaN
pub fn pred_error(ts: &[f64], a: &[f64], w: usize, bad: &[bool]) -> Vec<f64> {
    let n = a.len();
    let mut e = vec![f64::NAN; n];
    if n <= w + 1 { return e; }
    let x: Vec<f64> = ts.iter().map(|v| v / 86400.0).collect();
    let need = 4.max(w / 2);
    let mut xr = vec![0.0; w];
    let mut buf = vec![0.0; w];
    for i in 0..n - w {
        let valid: Vec<bool> = (i..i + w).map(|j| !bad[j] && a[j].is_finite()).collect();
        let cnt = valid.iter().filter(|&&v| v).count();
        for (k, j) in (i..i + w).enumerate() { xr[k] = if valid[k] { x[j] } else { 0.0 }; }
        let xm = np_sum(&xr) / cnt as f64;
        let xc: Vec<f64> = (0..w).map(|k| if valid[k] { x[i + k] - xm } else { 0.0 }).collect();
        let yv: Vec<f64> = (0..w).map(|k| if valid[k] { a[i + k] } else { 0.0 }).collect();
        let tx = x[i + w] - xm;
        let s0 = cnt as f64;
        let s1 = np_sum(&xc);
        for k in 0..w { buf[k] = xc[k] * xc[k]; }
        let s2 = np_sum(&buf);
        let sy = np_sum(&yv);
        for k in 0..w { buf[k] = xc[k] * yv[k]; }
        let sxy = np_sum(&buf);
        let den = s0 * s2 - s1 * s1;
        let b = (s0 * sxy - s1 * sy) / if den.abs() < 1e-12 { f64::NAN } else { den };
        let c = (sy - b * s1) / s0.max(1.0);
        let pred = c + b * tx;
        e[i + w] = if cnt < need { f64::NAN } else { a[i + w] - pred };
    }
    e
}

/// detect_pred（deg=1）：迭代剔除旗標點、重估 MAD
pub fn detect_pred(t: &[i64], a: &[f64], k: f64, n_iter: usize) -> Vec<i64> {
    let n = a.len();
    if n < 2 { return Vec::new(); }
    let ts = tsec(t);
    let w = adaptive_w(&ts);
    let mut bad = vec![false; n];
    let mut sd = f64::NAN;
    let mut e = vec![f64::NAN; n];
    for _ in 0..n_iter.max(1) {
        e = pred_error(&ts, a, w, &bad);
        let new_sd = iter_sd(&e, Some(&bad));
        if new_sd.is_finite() && new_sd > 0.0 { sd = new_sd; } else if !sd.is_finite() || sd == 0.0 { return Vec::new(); }
        let newbad: Vec<bool> = e.iter().map(|v| v.is_finite() && v.abs() > k * sd).collect();
        let nb = newbad.iter().filter(|&&b| b).count();
        let frac = nb as f64 / n as f64;
        if frac > 0.5 || nb == bad.iter().filter(|&&b| b).count() {
            break;   // Python 此處更新 bad 後即離開迴圈，之後不再使用
        }
        bad = newbad;
    }
    let idx: Vec<usize> = (0..n).filter(|&j| e[j].is_finite() && e[j].abs() > k * sd).collect();
    let mut d = merge_flags(&idx, &ts, &e, t);
    d.sort();
    d
}

/// statsmodels.nonparametric.lowess(y, x, frac, it, delta=0, return_sorted=False)，x 已遞增。
/// 與 statsmodels 0.14.6 Cython 版逐位相同（tricube 以 d·(d·d)、權重和以 numpy 成對加總、迴歸以逐項迴圈、
/// 有效權重 > 1e-12 至少 2 個、加權變異下限 1e-12、殘差權重 6·median 的 bisquare）。
pub fn lowess(y: &[f64], x: &[f64], frac: f64, it: usize) -> Vec<f64> {
    let n = x.len();
    let k = ((frac * n as f64 + 1e-10) as usize).clamp(2.min(n), n);
    let mut rw = vec![1.0; n];
    let mut yfit = vec![0.0; n];
    let mut w = vec![0.0; n];
    for _rob in 0..=it {
        yfit = vec![0.0; n];
        let (mut left, mut right) = (0usize, k);
        let mut i = 0usize;
        while i < n {
            let xv = x[i];
            while right < n && xv > (x[left] + x[right]) / 2.0 { left += 1; right += 1; }
            let radius = (xv - x[left]).max(x[right - 1] - xv);
            for j in left..right {
                let mut d = (x[j] - xv).abs() / radius;
                d *= d * d;
                d = -d + 1.0;
                d *= d * d;
                w[j] = d * rw[j];
            }
            let sw = np_sum(&w[left..right]);
            // statsmodels 0.14.6：有效權重數以 > 1e-12 計，少於 2 個不做迴歸（回傳 y[i]）
            let nz = w[left..right].iter().filter(|&&v| v > 1e-12).count();
            if nz < 2 {
                yfit[i] = y[i];
            } else {
                for v in &mut w[left..right] { *v /= sw; }
                let mut swx = 0.0;
                for j in left..right { swx += w[j] * x[j]; }
                let mut wsd = 0.0;
                for j in left..right { wsd += w[j] * (x[j] - swx).powi(2); }
                let wsd = wsd.max(1e-12);
                let mut acc = 0.0;
                for j in left..right { acc += w[j] * (1.0 + (xv - swx) * (x[j] - swx) / wsd) * y[j]; }
                yfit[i] = acc;
            }
            // update_indices（delta=0）：x 相同者沿用同一擬合值
            let mut last = i;
            let mut kk = i + 1;
            while kk < n && x[kk] == xv { yfit[kk] = yfit[i]; last = kk; kk += 1; }
            i = last + 1;
        }
        if _rob < it {
            let r: Vec<f64> = (0..n).map(|j| (y[j] - yfit[j]).abs()).collect();
            let med = median(&r);
            let s = 6.0 * med;
            rw = r.iter().map(|&v| {
                if med == 0.0 { return if v > 0.0 { 1.0 } else { 0.0 }; }
                let u = (v / s).min(1.0);
                let q = 1.0 - u * u;
                q * q
            }).collect();
        }
    }
    yfit
}

/// np.interp（xp 遞增）
pub fn interp(xs: &[f64], xp: &[f64], fp: &[f64]) -> Vec<f64> {
    let m = xp.len();
    xs.iter().map(|&x| {
        if x <= xp[0] { return fp[0]; }
        if x >= xp[m - 1] { return fp[m - 1]; }
        let j = xp.partition_point(|&v| v <= x) - 1;
        if xp[j] == x { return fp[j]; }
        let slope = (fp[j + 1] - fp[j]) / (xp[j + 1] - xp[j]);
        slope * (x - xp[j]) + fp[j]
    }).collect()
}

/// detect_pdf：LOWESS 平滑殘差（channel="resid"）或其變化率（"rate"）
pub fn detect_pdf(t: &[i64], a: &[f64], k: f64, rate: bool, n_iter: usize) -> Vec<i64> {
    let n = a.len();
    if n < 2 { return Vec::new(); }
    let ts = tsec(t);
    let w = adaptive_w(&ts);
    let frac = 1.0f64.min((w as f64 / n as f64).max(5.0 / n as f64));
    let mut mask = vec![false; n];
    let mut sig = vec![f64::NAN; n];
    let mut sd = f64::NAN;
    for _ in 0..n_iter.max(1) {
        let mut g: Vec<usize> = (0..n).filter(|&i| !mask[i]).collect();
        if g.len() < 10 { g = (0..n).collect(); }
        let (xg, yg): (Vec<f64>, Vec<f64>) = g.iter().map(|&i| (ts[i], a[i])).unzip();
        let sm = lowess(&yg, &xg, frac, 1);
        let curve = interp(&ts, &xg, &sm);
        let r: Vec<f64> = (0..n).map(|i| a[i] - curve[i]).collect();
        sig = if rate {
            let mut s = vec![f64::NAN; n];
            for i in 1..n {
                let dt_d = (ts[i] - ts[i - 1]) / 86400.0;
                s[i] = (r[i] - r[i - 1]) / if dt_d > 0.0 { dt_d } else { f64::NAN };
            }
            s
        } else { r };
        let new_sd = iter_sd(&sig, Some(&mask));
        if new_sd.is_finite() && new_sd > 0.0 { sd = new_sd; } else if !sd.is_finite() || sd == 0.0 { return Vec::new(); }
        let mut nm = vec![false; n];
        for j in 0..n {
            if sig[j].is_finite() && sig[j].abs() > k * sd {
                for x in &mut nm[j.saturating_sub(w)..(j + w).min(n)] { *x = true; }
            }
        }
        let c = nm.iter().filter(|&&b| b).count();
        if c as f64 / n as f64 > 0.5 { break; }
        if c == mask.iter().filter(|&&b| b).count() { break; }
        mask = nm;
    }
    let idx: Vec<usize> = (0..n).filter(|&j| sig[j].is_finite() && sig[j].abs() > k * sd).collect();
    let mut d = merge_flags(&idx, &ts, &sig, t);
    d.sort();
    d
}

// ── 三個即時重算 ──────────────────────────────────────────────────────────────

pub const L2_DISP: [&str; 4] = ["L2-CUSUM", "L2-BOCPD", "L2-SSA", "L2-MAD3sigma"];
pub const BLOCK1_METHODS: [&str; 10] = ["固定門檻50m", "單趟SNR(k=6)", "迭代+位準位移(k=6,headline)", "iter2(k=8)",
    "L2-CUSUM", "L2-BOCPD", "L2-SSA", "L2-MAD3sigma", "L2-union", "L2-vote>=2"];

pub struct Row { pub norad: u32, pub name: &'static str, pub method: String, pub tag: Option<&'static str>, pub m: Metrics }

type SeriesMap = HashMap<u32, Option<(Vec<i64>, Vec<f64>)>>;

fn load_all(con: &duckdb::Connection, ids: &[u32]) -> anyhow::Result<SeriesMap> {
    let mut m = HashMap::new();
    for &n in ids { m.insert(n, load_a(con, n)?); }
    Ok(m)
}

/// run_case14_live_block1：每星 10 種方法
pub fn block1_sat(nid: u32, nm: &'static str, t: &[i64], a: &[f64], ev: Option<&Vec<Win>>) -> Vec<Row> {
    let mut rows = Vec::new();
    let Some(evv) = ev else { return rows };
    if a.len() < 30 { return rows; }
    let Some((lo, hi, ev2)) = overlap(t, evv) else { return rows };
    if ev2.is_empty() { return rows; }
    let mut add = |method: &str, m: Option<Metrics>| {
        if let Some(m) = m { rows.push(Row { norad: nid, name: nm, method: method.into(), tag: None, m }); }
    };
    add("固定門檻50m", evaluate(t, a, ev, |t, a| detect(t, a, 0.05)));
    let thr = 6.0 * robust_sigma(&detrend_step(a));
    add("單趟SNR(k=6)", evaluate(t, a, ev, |t, a| detect(t, a, thr)));
    add("迭代+位準位移(k=6,headline)", evaluate(t, a, ev, |t, a| detect_iter(t, a, 6.0)));
    add("iter2(k=8)", evaluate(t, a, ev, |t, a| detect_iter2(t, a, 8.0)));
    let ch = windowed_l2(t, a);
    let chm: Vec<Vec<i64>> = ch.iter().map(|c| merge_epochs(c)).collect();
    for ci in 0..4 { add(L2_DISP[ci], Some(metrics(&chm[ci], &ev2, lo, hi))); }
    let all: Vec<i64> = chm.iter().flatten().copied().collect();
    add("L2-union", Some(metrics(&merge_epochs(&all), &ev2, lo, hi)));
    add("L2-vote>=2", Some(metrics(&fuse_vote(&ch, 2), &ev2, lo, hi)));
    rows
}

fn par_sats<F>(sats: &[(u32, &'static str)], data: &SeriesMap, f: F) -> Vec<Row>
where F: Fn(u32, &'static str, &[i64], &[f64]) -> Vec<Row> + Sync {
    use rayon::prelude::*;
    sats.par_iter().map(|&(nid, nm)| match data.get(&nid).and_then(|x| x.as_ref()) {
        Some((t, a)) => f(nid, nm, t, a),
        None => Vec::new(),
    }).collect::<Vec<_>>().into_iter().flatten().collect()
}

pub fn run_block1(con: &duckdb::Connection) -> anyhow::Result<Vec<Row>> {
    let events = load_events_ext2()?;
    let sats: Vec<(u32, &'static str)> = all_sats23().collect();
    let data = load_all(con, &sats.iter().map(|s| s.0).collect::<Vec<_>>())?;
    Ok(par_sats(&sats, &data, |nid, nm, t, a| block1_sat(nid, nm, t, a, events.get(&nid))))
}

/// run_case14_curve_reproduction_live：predict_error（deg1 k=50 n_iter=1）、lowess_resid（k=20 n_iter=1）
pub fn run_curve(con: &duckdb::Connection) -> anyhow::Result<Vec<Row>> {
    let events = load_events_ext2()?;
    let sats: Vec<(u32, &'static str)> = all_sats23().collect();
    let data = load_all(con, &sats.iter().map(|s| s.0).collect::<Vec<_>>())?;
    Ok(par_sats(&sats, &data, |nid, nm, t, a| {
        let scope = if SATS14.iter().any(|s| s.0 == nid) { "14原始" } else { "9延伸" };
        let ev = events.get(&nid);
        let mut rows = Vec::new();
        for (fam, m) in [("predict_error", evaluate(t, a, ev, |t, a| detect_pred(t, a, 50.0, 1))),
                         ("lowess_resid", evaluate(t, a, ev, |t, a| detect_pdf(t, a, 20.0, false, 1)))] {
            if let Some(m) = m { rows.push(Row { norad: nid, name: nm, method: fam.into(), tag: Some(scope), m }); }
        }
        rows
    }))
}

pub const SUCCESSDEF_NID: u32 = 41240;

pub struct SuccessDef {
    pub sd: f64, pub m: Metrics, pub ev: Vec<Win>, pub dets: Vec<i64>,
    pub sig_t: Vec<i64>, pub sig: Vec<f64>,
}

/// load_case14_success_def_demo_data（live 分支）：Jason-3、ids_truth.csv、detect_iter k=6、未遮罩位準位移訊號
pub fn run_successdef(con: &duckdb::Connection) -> anyhow::Result<SuccessDef> {
    let events = load_events14(&truth_path("ids_truth.csv")?)?;
    let (t, a) = load_a(con, SUCCESSDEF_NID)?.ok_or_else(|| anyhow::anyhow!("Jason-3 無 TLE"))?;
    let ev_all = events.get(&SUCCESSDEF_NID).ok_or_else(|| anyhow::anyhow!("Jason-3 無真值"))?;
    let (lo, hi, ev) = overlap(&t, ev_all).ok_or_else(|| anyhow::anyhow!("Jason-3 無重疊"))?;
    let dets: Vec<i64> = detect_iter(&t, &a, 6.0).into_iter().filter(|&d| lo <= d && d <= hi).collect();
    let sig = shift_signal(&a, &tsec(&t), &vec![false; a.len()]);
    let med = nanmedian(&sig);
    let sd = 1.4826 * nanmedian(&sig.iter().map(|v| (v - med).abs()).collect::<Vec<_>>());
    let w0 = chrono::NaiveDate::from_ymd_opt(2016, 1, 14).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() * NS;
    let w1 = chrono::NaiveDate::from_ymd_opt(2016, 2, 20).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() * NS;
    let idx: Vec<usize> = (0..t.len()).filter(|&i| t[i] >= w0 && t[i] <= w1).collect();
    let m = metrics(&dets, &ev, i64::MIN, i64::MAX);
    Ok(SuccessDef { sd, m, sig_t: idx.iter().map(|&i| t[i]).collect(), sig: idx.iter().map(|&i| sig[i]).collect(), ev, dets })
}

// ── HTTP ────────────────────────────────────────────────────────────────────

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/maneuver/tasa/status", get(status))
        .route("/api/maneuver/tasa/block1", get(|s| run_ep(s, "block1")))
        .route("/api/maneuver/tasa/curve", get(|s| run_ep(s, "curve")))
        .route("/api/maneuver/tasa/successdef", get(|s| run_ep(s, "successdef")))
        .route("/api/maneuver/tasa/block3", get(|s| run_ep(s, "block3")))
}

/// 完整版資料庫：MANEUVER_DB（檔名須為 space_db.duckdb）或往上層找 space_db.duckdb；slim 版不算
fn full_db() -> Option<PathBuf> {
    let env = std::env::var_os("MANEUVER_DB").map(PathBuf::from)
        .filter(|p| p.is_file() && p.file_name().is_some_and(|f| f.eq_ignore_ascii_case("space_db.duckdb")));
    env.or_else(|| find_csv(None, "space_db.duckdb"))
}

fn availability() -> Result<PathBuf, String> {
    let db = full_db().ok_or("找不到完整版資料庫 space_db.duckdb（即時重算僅在本機含全庫模式開放）")?;
    for f in ["ids_truth.csv", "ids_truth_ext.csv", "ids_truth_ext2.csv"] {
        truth_path(f).map_err(|e| e.to_string())?;
    }
    Ok(db)
}

async fn status() -> Response {
    match availability() {
        Ok(p) => Json(json!({"available": true, "db": p.file_name().map(|f| f.to_string_lossy().to_string())})).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({"available": false, "error": e}))).into_response(),
    }
}

fn iso(ns: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_nanos(ns).format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn rows_json(rows: &[Row], tag_col: Option<&str>) -> Value {
    let mut out = Vec::new();
    let mut counts = Vec::new();
    for r in rows {
        let mut o = serde_json::Map::new();
        o.insert("norad".into(), json!(r.norad));
        o.insert("name".into(), json!(r.name));
        if let (Some(c), Some(v)) = (tag_col, r.tag) { o.insert(c.into(), json!(v)); }
        o.insert(if tag_col.is_some() { "family" } else { "method" }.into(), json!(r.method));
        o.insert("precision".into(), json!(r.m.precision));
        o.insert("recall".into(), json!(r.m.recall));
        o.insert("f1".into(), json!(r.m.f1));
        out.push(Value::Object(o));
        counts.push(json!({"n_ev": r.m.n_ev, "n_det": r.m.n_det, "tp": r.m.tp, "fp": r.m.fp, "fn": r.m.fn_}));
    }
    json!({"rows": out, "counts": counts})
}

fn compute(kind: &str, db: &std::path::Path) -> anyhow::Result<Value> {
    let con = crate::index::open_ro(db)?;
    Ok(match kind {
        "block1" => {
            let rows = run_block1(&con)?;
            let mut v = rows_json(&rows, None);
            v["methods"] = json!(BLOCK1_METHODS);
            v
        }
        "curve" => rows_json(&run_curve(&con)?, Some("scope")),
        // Block 3：LOSO 專用 L3 融合（tasa_l3.rs；Rust HistGB 訓練 23 折＋門檻網格），特徵沿用凍結特徵表
        "block3" => {
            drop(con);
            json!({"rows": super::tasa_l3::run_stack()?})
        }
        _ => {
            let s = run_successdef(&con)?;
            json!({
                "norad": SUCCESSDEF_NID,
                "stats": {"sd": s.sd, "n_ev": s.m.n_ev, "tp": s.m.tp, "fn": s.m.fn_, "fp": s.m.fp,
                          "precision": s.m.precision, "recall": s.m.recall, "f1": s.m.f1},
                "sig": {"t": s.sig_t.iter().map(|&x| iso(x)).collect::<Vec<_>>(), "sig": super::api::fv(&s.sig)},
                "ev": s.ev.iter().map(|w| json!({"ws": iso(w.ws), "we": iso(w.we)})).collect::<Vec<_>>(),
                "dets": s.dets.iter().map(|&x| iso(x)).collect::<Vec<_>>(),
                "win": ["2016-01-14T00:00:00Z", "2016-02-20T00:00:00Z"], "tol_d": TOL_D,
            })
        }
    })
}

const TTL_S: u64 = 1800;

async fn run_ep(_st: State<Arc<AppState>>, kind: &'static str) -> Response {
    let db = match availability() {
        Ok(p) => p,
        Err(e) => return (StatusCode::NOT_FOUND, Json(json!({"available": false, "error": e}))).into_response(),
    };
    static CACHE: OnceLock<Mutex<HashMap<&'static str, (Instant, Value)>>> = OnceLock::new();
    static SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let hit = |c: &Mutex<HashMap<&'static str, (Instant, Value)>>| -> Option<Value> {
        c.lock().unwrap().get(kind).filter(|(t, _)| t.elapsed().as_secs() < TTL_S).map(|(t, v)| {
            let mut v = v.clone();
            v["cached"] = json!(true);
            v["age_s"] = json!(t.elapsed().as_secs());
            v
        })
    };
    if let Some(v) = hit(cache) { return Json(v).into_response(); }
    // 同時只跑一個重算（每個都會掃全庫 23 星）；排隊者拿到許可後先看快取
    let Ok(_permit) = SEM.get_or_init(|| tokio::sync::Semaphore::new(1)).acquire().await else {
        return bad(StatusCode::SERVICE_UNAVAILABLE, "忙碌中");
    };
    if let Some(v) = hit(cache) { return Json(v).into_response(); }
    let t0 = Instant::now();
    let r = tokio::task::spawn_blocking(move || compute(kind, &db)).await;
    match r {
        Ok(Ok(mut v)) => {
            v["elapsed_s"] = json!(t0.elapsed().as_secs_f64());
            v["computed_at"] = json!(chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string());
            v["cached"] = json!(false);
            v["age_s"] = json!(0);
            cache.lock().unwrap().insert(kind, (Instant::now(), v.clone()));
            Json(v).into_response()
        }
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: f64) -> i64 { 1_600_000_000 * NS + (d * DAY_NS as f64) as i64 }

    #[test]
    fn rolling_medians_match_pandas() {
        let x = [5.0, 1.0, 4.0, 2.0, 3.0, 9.0, 7.0];
        let r = rolling_median(&x, 4, 3);
        assert!(r[0].is_nan() && r[1].is_nan());
        assert_eq!(&r[2..], &[4.0, 3.0, 2.5, 3.5, 5.0]);
        let f = rolling_median_fwd(&x, 4, 3);
        assert_eq!(&f[..5], &[3.0, 2.5, 3.5, 5.0, 7.0]);
        assert!(f[5].is_nan() && f[6].is_nan());
        let c = rolling_median_center(&x, 5, 3);
        // pandas: [4, 3, 3, 3, 4, 5, 7]
        assert_eq!(c, vec![4.0, 3.0, 3.0, 3.0, 4.0, 5.0, 7.0]);
    }

    #[test]
    fn python_round_ties_even() {
        // 2.5 天 / 0.5 天 = 5；2.5/1.0 = 2.5 → 2（五成雙）→ 夾到 4
        let ts: Vec<f64> = (0..20).map(|i| i as f64 * 43200.0).collect();
        assert_eq!(adaptive_lw(&ts), 5);
        // f = 2.5 個/天 → 16 − 8 = 8
        let ts: Vec<f64> = (0..101).map(|i| i as f64 * 86400.0 / 2.5).collect();
        let n = ts.len() as f64;
        let f = n / ((ts[100] - ts[0]) / 86400.0);
        assert_eq!(adaptive_w(&ts), (16.0 - 3.2 * f).round_ties_even() as usize);
    }

    /// 兩段平穩序列中間一個 0.5 km 步階（週期性小雜訊）；期望值為 Python 研究腳本（修正版）在同一序列上的輸出索引
    fn step_fixture() -> (Vec<i64>, Vec<f64>) {
        let n = 200;
        let t: Vec<i64> = (0..n).map(|i| day(i as f64 * 0.5)).collect();
        // 運算順序同 Python 產生腳本（由左至右），浮點逐位相同
        let a: Vec<f64> = (0..n).map(|i| {
            7000.0 - 1e-4 * i as f64 + ((i * 7919) % 13) as f64 * 1e-4 - 6e-4 + if i >= 120 { 0.5 } else { 0.0 }
        }).collect();
        (t, a)
    }

    #[test]
    fn detectors_match_python_fixture() {
        let (t, a) = step_fixture();
        let ix = |d: Vec<i64>| -> Vec<usize> { d.iter().map(|x| t.iter().position(|y| y == x).unwrap()).collect() };
        assert_eq!(ix(detect(&t, &a, 0.05)), vec![120]);
        assert_eq!(ix(detect_iter(&t, &a, 6.0)), vec![7, 20, 36, 49, 72, 85, 98, 120, 137, 150, 163, 179, 193]);
        assert_eq!(ix(detect_iter2(&t, &a, 8.0)), vec![7, 20, 33, 46, 65, 78, 91, 104, 120, 130, 143, 156, 169, 182, 195]);
        assert_eq!(ix(detect_pred(&t, &a, 50.0, 1)), vec![120]);
        assert_eq!(ix(detect_pred(&t, &a, 8.0, 3)), vec![125]);
        assert_eq!(ix(detect_pdf(&t, &a, 20.0, false, 1)), Vec::<usize>::new());
        assert_eq!(ix(detect_pdf(&t, &a, 2.0, false, 1)), vec![117, 121]);
        assert_eq!(ix(detect_pdf(&t, &a, 2.0, false, 3)),
                   vec![6, 13, 19, 25, 33, 38, 45, 51, 59, 64, 71, 77, 84, 90, 119, 149, 155, 162, 168, 176, 181, 188, 194]);
        assert_eq!(ix(detect_pdf(&t, &a, 3.0, true, 3)), vec![7, 121, 124, 156]);
    }

    #[test]
    fn metrics_greedy_matching() {
        let ev = vec![Win { ws: day(10.0), we: day(10.1) }, Win { ws: day(20.0), we: day(20.1) }];
        // 一個偵測落在第一窗 +1.4 天內、一個離群
        let m = metrics(&[day(11.4), day(40.0)], &ev, day(0.0), day(50.0));
        assert_eq!((m.tp, m.fp, m.fn_), (1, 1, 1));
        assert!((m.f1 - 0.5).abs() < 1e-15);
        // 超出 ±1.5 天
        let m = metrics(&[day(11.7)], &ev, day(0.0), day(50.0));
        assert_eq!(m.tp, 0);
    }

    #[test]
    fn merge_and_vote() {
        let a = vec![day(0.0), day(0.5), day(1.2), day(3.0)];
        assert_eq!(merge_epochs(&a), vec![day(0.0), day(1.2), day(3.0)]);
        let ch = [vec![day(5.0)], vec![day(5.3)], vec![day(9.0)], vec![]];
        assert_eq!(fuse_vote(&ch, 2), vec![day(5.3)]);
    }

    #[test]
    fn lowess_matches_statsmodels() {
        // statsmodels 0.14.6：lowess(y, x, frac=5/12, it=1, return_sorted=False)（scratch 腳本產生）
        let x = [0.0, 1.0, 2.0, 3.5, 4.0, 5.0, 6.5, 7.0, 8.0, 9.0, 10.5, 11.0];
        let y = [1.0, 1.2, 0.9, 1.5, 1.4, 3.0, 1.6, 1.8, 1.7, 2.0, 2.1, 2.4];
        let got = lowess(&y, &x, 5.0 / 12.0, 1);
        let want = LOWESS_WANT;
        for i in 0..x.len() { assert_eq!(got[i].to_bits(), want[i].to_bits(), "i={i} {} vs {}", got[i], want[i]); }
    }

    const LOWESS_WANT: [f64; 12] = [1.0525262892136662, 1.0532497172915845, 1.0870574423620074, 1.4267965166949697,
        1.6014763533401772, 1.5989409081266173, 1.7424692069711414, 1.7187901038677271, 1.8204882572995311, 1.942274452635988,
        2.222165641775904, 2.3164299434702036];

    #[test]
    fn tai2utc_offsets() {
        let a = tai2utc("2016-01-01T00:00:36").unwrap();
        assert_eq!(a, chrono::NaiveDate::from_ymd_opt(2016, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() * NS);
        let b = tai2utc("2017-01-01T00:00:37").unwrap();
        assert_eq!(b, chrono::NaiveDate::from_ymd_opt(2017, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() * NS);
    }

    /// 對照 Python（scratch py_ref.py）：TASA_DUMP=輸出 JSON 路徑，需完整版 space_db.duckdb。
    /// `cargo test --release --bin SatDashboard tasa::tests::dump_live -- --ignored`
    #[test]
    #[ignore]
    fn dump_live() {
        let out = std::env::var("TASA_DUMP").expect("TASA_DUMP");
        let db = full_db().expect("space_db.duckdb");
        let con = crate::index::open_ro(&db).unwrap();
        let events = load_events_ext2().unwrap();
        let mut dets = serde_json::Map::new();
        let t0 = Instant::now();
        for (nid, _) in all_sats23() {
            let Some((t, a)) = load_a(&con, nid).unwrap() else { continue };
            let isos = |v: Vec<i64>| v.into_iter().map(|x| iso(x).trim_end_matches('Z').to_string()).collect::<Vec<_>>();
            let thr = 6.0 * robust_sigma(&detrend_step(&a));
            let ch = windowed_l2(&t, &a);
            let chm: Vec<Vec<i64>> = ch.iter().map(|c| merge_epochs(c)).collect();
            let all: Vec<i64> = chm.iter().flatten().copied().collect();
            dets.insert(nid.to_string(), json!({
                "n": a.len(), "abs": isos(detect(&t, &a, 0.05)), "snr": isos(detect(&t, &a, thr)),
                "iter": isos(detect_iter(&t, &a, 6.0)), "iter2": isos(detect_iter2(&t, &a, 8.0)),
                "cusum": isos(chm[0].clone()), "bocpd": isos(chm[1].clone()), "ssa": isos(chm[2].clone()), "mad3sig": isos(chm[3].clone()),
                "union": isos(merge_epochs(&all)), "vote": isos(fuse_vote(&ch, 2)),
                "pred": isos(detect_pred(&t, &a, 50.0, 1)), "lowess": isos(detect_pdf(&t, &a, 20.0, false, 1)),
            }));
            let _ = &events;
        }
        let t_dets = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let b1 = rows_json(&run_block1(&con).unwrap(), None);
        let t_b1 = t1.elapsed().as_secs_f64();
        let t2 = Instant::now();
        let cu = rows_json(&run_curve(&con).unwrap(), Some("scope"));
        let t_cu = t2.elapsed().as_secs_f64();
        let t3 = Instant::now();
        let sd = run_successdef(&con).unwrap();
        let t_sd = t3.elapsed().as_secs_f64();
        let v = json!({"dets": dets, "block1": b1, "curve": cu, "t_dets": t_dets, "t_block1": t_b1, "t_curve": t_cu, "t_sd": t_sd,
            "successdef": {"sd": sd.sd, "n_ev": sd.m.n_ev, "tp": sd.m.tp, "fn": sd.m.fn_, "fp": sd.m.fp,
                "precision": sd.m.precision, "recall": sd.m.recall, "f1": sd.m.f1,
                "sig_t": sd.sig_t.iter().map(|&x| iso(x).trim_end_matches('Z').to_string()).collect::<Vec<_>>(), "sig": super::super::api::fv(&sd.sig),
                "dets": sd.dets.iter().map(|&x| iso(x).trim_end_matches('Z').to_string()).collect::<Vec<_>>()}});
        std::fs::write(out, serde_json::to_vec(&v).unwrap()).unwrap();
    }

}
