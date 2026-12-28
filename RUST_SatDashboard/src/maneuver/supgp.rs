//! P7 SupGP 機動標籤（新功能，無 Python 對照版）。
//!
//! 營運者自行發布的 SupGP 星曆（CelesTrak supplemental GP）以 `product='fit'` 的連續擬合求半長軸，
//! 相鄰擬合的跳變（或 24 小時內的持續變化）當作「參考事件」，再與公開 TLE 的 L1 規則偵測比對，
//! 依 Δa 分級計算召回（回答修約 2 km 級召回 0.091 能否提升）。
//!
//! 資料：`scenario-advanced01\DB\supgp_history.duckdb` 的 `supgp_hist`（6 小時排程累積，未公開發布）。
//! 限制：SupGP 是營運者的擬合產品，不是獨立量測；Starlink 為電推低推力（連續、小幅），
//! 中國衛星多為化學脈衝，兩者的跳變型態不同，召回數字不能直接互推。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDate, Utc};
use rayon::prelude::*;
use serde_json::{json, Value};

use super::num::median;
use super::rules::{compute_l1, Params};
use super::tle::{dedup_near, Tle, F107};

pub const MU: f64 = 398_600.4418;
/// 分級門檻（與 MEME 真值 detect_maneuvers.da_severity 相同：1／5／10 km）
pub const SEV_KM: [(f64, &str); 3] = [(10.0, "large"), (5.0, "medium"), (1.0, "small")];
pub const MIN_DA_KM: f64 = 1.0;
pub const K_SIGMA: f64 = 5.0;
pub const SUSTAIN_H: f64 = 24.0;
pub const MERGE_GAP_H: f64 = 48.0;
/// 基準變化率取轉換前 96～24 小時
pub const BASE_FROM_H: f64 = 96.0;
pub const BASE_TO_H: f64 = 24.0;
/// 低軌再入守門：平均高度低於此值且淨 Δa 為負者視為自然衰減
pub const DECAY_GUARD_ALT_KM: f64 = 350.0;
/// 比對容許窗：參考事件開始前 24 小時至結束後 72 小時（TLE 更新落後）
pub const MATCH_BEFORE_H: f64 = 24.0;
pub const MATCH_AFTER_H: f64 = 72.0;
const NS_H: f64 = 3.6e12;

#[derive(Debug, Clone)]
pub struct Fit {
    pub epoch_ns: i64,
    pub sma_km: f64,
    pub inc_deg: f64,
    pub ecc: f64,
}

pub fn sma_from_n(n_rev_day: f64) -> f64 {
    let w = n_rev_day * 2.0 * std::f64::consts::PI / 86400.0;
    (MU / (w * w)).cbrt()
}

/// TLE 第 2 行 → (平均運動, 傾角, 離心率)
pub fn parse_line2(l2: &str) -> Option<(f64, f64, f64)> {
    let g = |a: usize, b: usize| l2.get(a..b).map(str::trim);
    let inc = g(8, 16)?.parse().ok()?;
    let ecc = format!("0.{}", g(26, 33)?).parse().ok()?;
    let n = g(52, 63)?.parse().ok()?;
    Some((n, inc, ecc))
}

/// supgp_history.duckdb 位置：SUPGP_HISTORY_DB → 往上層找 scenario-advanced01\DB\ → 主資料庫同目錄
pub fn find_db(main_db: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SUPGP_HISTORY_DB").map(PathBuf::from).filter(|p| p.is_file()) { return Some(p); }
    let mut c: Vec<PathBuf> = Vec::new();
    for base in [std::env::current_dir().ok(), std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf))].into_iter().flatten() {
        let mut cur = Some(base.as_path());
        while let Some(d) = cur {
            c.push(d.join("scenario-advanced01").join("DB").join("supgp_history.duckdb"));
            c.push(d.join("DB").join("supgp_history.duckdb"));
            cur = d.parent();
        }
    }
    if let Some(dir) = main_db.and_then(Path::parent) { c.push(dir.join("supgp_history.duckdb")); }
    c.into_iter().find(|p| p.is_file())
}

fn rows_to_fits(rows: Vec<(i64, String)>) -> Vec<Fit> {
    let mut v: Vec<Fit> = rows.into_iter().filter_map(|(us, l2)| {
        let (n, inc, ecc) = parse_line2(&l2)?;
        (n > 0.0).then(|| Fit { epoch_ns: us * 1000, sma_km: sma_from_n(n), inc_deg: inc, ecc })
    }).collect();
    v.sort_by_key(|f| f.epoch_ns);
    v.dedup_by_key(|f| f.epoch_ns);
    v
}

pub fn load_fits(con: &duckdb::Connection, norad: u32) -> anyhow::Result<Vec<Fit>> {
    let mut st = con.prepare("SELECT epoch_us(epoch_utc), line2 FROM supgp_hist WHERE norad_id = ? AND product = 'fit' \
                              AND line2 IS NOT NULL ORDER BY epoch_utc")?;
    let rows = st.query_map([norad as i64], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows_to_fits(rows))
}

/// 全部衛星：norad → (來源檔名, 名稱, 擬合序列)
pub fn load_all_fits(con: &duckdb::Connection, file: Option<&str>) -> anyhow::Result<HashMap<u32, (String, String, Vec<Fit>)>> {
    let sql = "SELECT norad_id, any_value(file), any_value(name), list(epoch_us(epoch_utc) ORDER BY epoch_utc), list(line2 ORDER BY epoch_utc) \
               FROM supgp_hist WHERE product = 'fit' AND line2 IS NOT NULL AND (? IS NULL OR file = ?) GROUP BY norad_id";
    let mut st = con.prepare(sql)?;
    let mut out = HashMap::new();
    let mut rows = st.query(duckdb::params![file, file])?;
    while let Some(r) = rows.next()? {
        let norad = r.get::<_, i64>(0)? as u32;
        let f: Option<String> = r.get(1)?;
        let name: Option<String> = r.get(2)?;
        let ts: Vec<i64> = list_i64(r.get_ref(3)?);
        let ls: Vec<String> = list_str(r.get_ref(4)?);
        out.insert(norad, (f.unwrap_or_default(), name.unwrap_or_default(), rows_to_fits(ts.into_iter().zip(ls).collect())));
    }
    Ok(out)
}

fn list_i64(v: duckdb::types::ValueRef) -> Vec<i64> {
    match v.to_owned() {
        duckdb::types::Value::List(l) => l.into_iter().filter_map(|x| match x {
            duckdb::types::Value::BigInt(i) => Some(i), duckdb::types::Value::Int(i) => Some(i as i64), _ => None }).collect(),
        _ => Vec::new(),
    }
}
fn list_str(v: duckdb::types::ValueRef) -> Vec<String> {
    match v.to_owned() {
        duckdb::types::Value::List(l) => l.into_iter().map(|x| match x { duckdb::types::Value::Text(s) => s, _ => String::new() }).collect(),
        _ => Vec::new(),
    }
}

// ── 參考事件 ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum Flag { None, Jump, Sustained, Spike }

#[derive(Debug, Clone)]
pub struct Trans {
    pub a_from: f64,
    pub t_from: i64,
    pub t_to: i64,
    pub da: f64,
    pub di: f64,
    pub flag: Flag,
}

pub fn severity(da_abs: f64) -> &'static str {
    SEV_KM.iter().find(|(k, _)| da_abs >= *k).map_or("none", |(_, s)| s)
}

/// 相鄰擬合轉換＋旗標。回傳 (轉換, 穩健 σ_Δa)。
/// - Jump：|Δa| ≥ 1 km 且 ≥ 5σ
/// - Sustained：任一點起 ≥24 小時內累積 |Δa| ≥ 1 km 且 ≥ 5σ·√(轉換數)，區間內轉換全標
/// - Spike：相鄰兩個 Jump 方向相反且幾乎抵銷（擬合異常，不列為事件）
pub fn transitions(f: &[Fit]) -> (Vec<Trans>, f64) {
    if f.len() < 2 { return (Vec::new(), f64::NAN); }
    let base: Vec<Trans> = f.windows(2).filter(|w| w[1].epoch_ns > w[0].epoch_ns).map(|w| Trans {
        a_from: w[0].sma_km, t_from: w[0].epoch_ns, t_to: w[1].epoch_ns, da: w[1].sma_km - w[0].sma_km, di: w[1].inc_deg - w[0].inc_deg, flag: Flag::None,
    }).collect();
    // 第 1 輪：未扣基準；第 2 輪：扣除基準變化率（轉換前 96～24 小時、第 1 輪未標記之轉換的 Δa/Δt 中位數），
    // 避免低軌自然衰減加速被當成機動，同時不讓前段機動本身拉高基準
    let (p1, _) = flag_pass(base.clone());
    let rate: Vec<f64> = base.iter().map(|t| t.da / ((t.t_to - t.t_from) as f64 / NS_H)).collect();
    let mut tr = base;
    let raw: Vec<f64> = tr.iter().map(|t| t.da).collect();
    for k in 0..tr.len() {
        let (lo, hi) = (tr[k].t_from - (BASE_FROM_H * NS_H) as i64, tr[k].t_from - (BASE_TO_H * NS_H) as i64);
        let b: Vec<f64> = (0..k).filter(|&j| p1[j].flag == Flag::None && tr[j].t_from >= lo && tr[j].t_to <= hi).map(|j| rate[j]).collect();
        let r = if b.len() >= 3 { median(&b) } else { 0.0 };
        tr[k].da = raw[k] - r * ((tr[k].t_to - tr[k].t_from) as f64 / NS_H);
    }
    flag_pass(tr)
}

fn flag_pass(mut tr: Vec<Trans>) -> (Vec<Trans>, f64) {
    for t in tr.iter_mut() { t.flag = Flag::None; }
    let da: Vec<f64> = tr.iter().map(|t| t.da).collect();
    let med = median(&da);
    let mad = median(&da.iter().map(|x| (x - med).abs()).collect::<Vec<_>>());
    let sigma = (1.4826 * mad).max(0.01);
    let thr = MIN_DA_KM.max(K_SIGMA * sigma);
    for t in tr.iter_mut() { if t.da.abs() >= thr { t.flag = Flag::Jump; } }
    for k in 0..tr.len().saturating_sub(1) {
        let (a, b) = (tr[k].da, tr[k + 1].da);
        if tr[k].flag == Flag::Jump && tr[k + 1].flag == Flag::Jump && a * b < 0.0
            && (a + b).abs() < 0.3 * a.abs().min(b.abs()) && (tr[k + 1].t_to - tr[k].t_from) as f64 / NS_H <= MERGE_GAP_H {
            tr[k].flag = Flag::Spike;
            tr[k + 1].flag = Flag::Spike;
        }
    }
    // 持續變化（電推低推力）：跳過含 Spike 的區間
    let n = tr.len();
    let mut j = 0usize;
    for i in 0..n {
        if j < i { j = i; }
        while j < n && ((tr[j].t_to - tr[i].t_from) as f64 / NS_H) < SUSTAIN_H { j += 1; }
        if j >= n { break; }
        if tr[i..=j].iter().any(|t| t.flag == Flag::Spike) { continue; }
        let cum: f64 = tr[i..=j].iter().map(|t| t.da).sum();
        let k = (j - i + 1) as f64;
        if cum.abs() >= MIN_DA_KM.max(K_SIGMA * sigma * k.sqrt()) {
            for t in tr[i..=j].iter_mut() { if t.flag == Flag::None { t.flag = Flag::Sustained; } }
        }
    }
    (tr, sigma)
}

#[derive(Debug, Clone)]
pub struct Episode {
    pub t_start: i64,
    pub t_end: i64,
    pub net_da: f64,
    pub max_da: f64,
    pub n_trans: usize,
    pub kind: &'static str,
    pub severity: &'static str,
    pub di: f64,
    /// 事件前平均高度（a − 6378.137）
    pub alt_km: f64,
    /// 與 TLE L1 比對結果（None＝該期間無 TLE）
    pub matched: Option<bool>,
    pub lag_h: Option<f64>,
}

/// 旗標轉換（Spike 除外）相隔 ≤48 小時合併；分級依 max(|淨 Δa|, 最大單筆 |Δa|)
pub fn episodes(tr: &[Trans]) -> Vec<Episode> {
    let idx: Vec<usize> = (0..tr.len()).filter(|&k| matches!(tr[k].flag, Flag::Jump | Flag::Sustained)).collect();
    let mut out = Vec::new();
    let mut s = 0usize;
    while s < idx.len() {
        let mut e = s;
        while e + 1 < idx.len() && ((tr[idx[e + 1]].t_from - tr[idx[e]].t_to) as f64 / NS_H) <= MERGE_GAP_H { e += 1; }
        let (a, b) = (idx[s], idx[e]);
        let seg = &tr[a..=b];
        let net: f64 = seg.iter().filter(|t| t.flag != Flag::Spike).map(|t| t.da).sum();
        let mx = seg.iter().filter(|t| t.flag == Flag::Jump).map(|t| t.da).fold(0.0f64, |m, x| if x.abs() > m.abs() { x } else { m });
        let jump = idx[s..=e].iter().any(|&k| tr[k].flag == Flag::Jump);
        out.push(Episode {
            t_start: tr[a].t_from, t_end: tr[b].t_to, net_da: net, max_da: mx, n_trans: e - s + 1,
            kind: if jump { "jump" } else { "sustained" }, severity: severity(net.abs().max(mx.abs())),
            di: seg.iter().map(|t| t.di).sum(), alt_km: tr[a].a_from - super::tle::R_E, matched: None, lag_h: None,
        });
        s = e + 1;
    }
    // 合併後淨變化與單筆皆 < 1 km（持續窗互相抵銷）者不列為參考事件
    out.retain(|e| e.severity != "none");
    out.retain(|e| !(e.alt_km < DECAY_GUARD_ALT_KM && e.net_da < 0.0));
    out
}

/// 與 TLE L1 候選點（轉換時間）比對；tle_span 為 TLE 覆蓋期間，參考事件不在其內者 matched=None
pub fn match_l1(eps: &mut [Episode], l1_epochs: &[i64], tle_span: Option<(i64, i64)>) {
    for e in eps.iter_mut() {
        let lo = e.t_start - (MATCH_BEFORE_H * NS_H) as i64;
        let hi = e.t_end + (MATCH_AFTER_H * NS_H) as i64;
        let covered = tle_span.is_some_and(|(a, b)| a <= e.t_start && b >= e.t_end);
        if !covered { e.matched = None; continue; }
        let hit = l1_epochs.iter().filter(|&&t| t >= lo && t <= hi).min_by_key(|&&t| (t - e.t_start).abs());
        e.matched = Some(hit.is_some());
        e.lag_h = hit.map(|&t| (t - e.t_start) as f64 / NS_H);
    }
}

/// L1 候選點以 48 小時鏈結成 TLE 事件 → (開始, 結束)
pub fn chain(epochs: &[i64]) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = Vec::new();
    for &t in epochs {
        match v.last_mut() {
            Some(l) if ((t - l.1) as f64 / NS_H) <= MERGE_GAP_H => l.1 = t,
            _ => v.push((t, t)),
        }
    }
    v
}

pub fn l1_epochs(df: &[Tle], f107: &F107) -> Vec<i64> {
    if df.len() < 3 { return Vec::new(); }
    let l1 = compute_l1(df, f107, &Params::default());
    l1.tr.iter().zip(&l1.res.combined).filter(|(_, &b)| b).map(|(t, _)| t.epoch_ns).collect()
}

fn iso(ns: i64) -> String { DateTime::<Utc>::from_timestamp_nanos(ns).format("%Y-%m-%d %H:%M").to_string() }

pub fn episode_json(e: &Episode) -> Value {
    json!({"t_start": e.t_start / 1_000_000, "t_end": e.t_end / 1_000_000, "start": iso(e.t_start), "end": iso(e.t_end),
           "net_da": e.net_da, "max_da": e.max_da, "n_trans": e.n_trans, "kind": e.kind, "severity": e.severity,
           "di": e.di, "alt_km": e.alt_km, "matched": e.matched, "lag_h": e.lag_h})
}

/// 單顆衛星（工具頁）：擬合序列、旗標轉換、參考事件與 TLE L1 比對
pub fn sat_json(fits: &[Fit], df_window: &[Tle], f107: &F107, d0: NaiveDate, d1: NaiveDate) -> Value {
    let f: Vec<Fit> = fits.iter().filter(|x| { let d = super::tle::utc_date(x.epoch_ns); d >= d0 && d <= d1 }).cloned().collect();
    let (tr, sigma) = transitions(&f);
    let mut eps = episodes(&tr);
    let df = dedup_near(df_window);
    let l1 = l1_epochs(&df, f107);
    let span = (df.len() >= 2).then(|| (df[0].epoch_ns, df[df.len() - 1].epoch_ns));
    match_l1(&mut eps, &l1, span);
    json!({
        "n_fits": f.len(), "sigma_km": if sigma.is_finite() { json!(sigma) } else { Value::Null },
        "t": f.iter().map(|x| x.epoch_ns / 1_000_000).collect::<Vec<_>>(),
        "sma_km": f.iter().map(|x| x.sma_km).collect::<Vec<_>>(),
        "flags": tr.iter().filter(|t| t.flag != Flag::None).map(|t| json!({"t_from": t.t_from / 1_000_000, "t_to": t.t_to / 1_000_000,
            "da": t.da, "flag": format!("{:?}", t.flag)})).collect::<Vec<_>>(),
        "episodes": eps.iter().map(episode_json).collect::<Vec<_>>(),
        "params": {"min_da_km": MIN_DA_KM, "k_sigma": K_SIGMA, "sustain_h": SUSTAIN_H, "merge_gap_h": MERGE_GAP_H,
                   "match_before_h": MATCH_BEFORE_H, "match_after_h": MATCH_AFTER_H},
    })
}

// ── 全艦隊召回評估（命令列 `SatDashboard supgp-eval`）──────────────────────────

#[derive(Debug, Clone, Default)]
pub struct ClassStat { pub n: usize, pub hit: usize, pub lag: Vec<f64> }

pub struct EvalRow { pub norad: u32, pub file: String, pub name: String, pub ep: Episode }

pub struct EvalResult {
    pub rows: Vec<EvalRow>,
    pub by: std::collections::BTreeMap<(String, String), ClassStat>,
    pub n_sats: usize,
    pub n_sats_tle: usize,
    pub tle_events: usize,
    pub tle_events_ref: usize,
    pub span: (i64, i64),
}

fn load_tle_many(con: &duckdb::Connection, ids: &[u32], t0_us: i64, t1_us: i64) -> anyhow::Result<HashMap<u32, Vec<Tle>>> {
    let mut out: HashMap<u32, Vec<Tle>> = HashMap::new();
    for chunk in ids.chunks(2000) {
        let list = chunk.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT norad_id, epoch_us(epoch_utc), sma_km, inclination_deg, eccentricity, raan_deg, argp_deg, mean_anomaly_deg, \
             mean_motion, bstar, line1, line2 FROM raw_tle_archive WHERE norad_id IN ({list}) \
             AND epoch_us(epoch_utc) BETWEEN {t0_us} AND {t1_us} ORDER BY norad_id, epoch_utc, line1 NULLS LAST, line2 NULLS LAST, sma_km");
        let mut st = con.prepare(&sql)?;
        let f = |r: &duckdb::Row, i: usize| -> duckdb::Result<f64> { Ok(r.get::<_, Option<f64>>(i)?.unwrap_or(f64::NAN)) };
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)? as u32, Tle {
            epoch_ns: r.get::<_, i64>(1)? * 1000, sma_km: f(r, 2)?, inc_deg: f(r, 3)?, ecc: f(r, 4)?, raan_deg: f(r, 5)?,
            argp_deg: f(r, 6)?, ma_deg: f(r, 7)?, mean_motion: f(r, 8)?, bstar: f(r, 9)?, line1: r.get(10)?, line2: r.get(11)?,
        })))?;
        for r in rows { let (n, t) = r?; out.entry(n).or_default().push(t); }
    }
    Ok(out)
}

pub fn evaluate(tle_con: &duckdb::Connection, sup_con: &duckdb::Connection, f107: &F107, file: Option<&str>) -> anyhow::Result<EvalResult> {
    let fits = load_all_fits(sup_con, file)?;
    let mut ids: Vec<u32> = fits.keys().copied().collect();
    ids.sort_unstable();
    let t0 = fits.values().filter_map(|(_, _, f)| f.first().map(|x| x.epoch_ns)).min().unwrap_or(0);
    let t1 = fits.values().filter_map(|(_, _, f)| f.last().map(|x| x.epoch_ns)).max().unwrap_or(0);
    let pad = (4.0 * 24.0 * NS_H) as i64;
    let tles = load_tle_many(tle_con, &ids, (t0 - pad) / 1000, (t1 + pad) / 1000)?;
    let per: Vec<(Vec<EvalRow>, usize, usize, bool)> = ids.par_iter().map(|n| {
        let (file, name, f) = &fits[n];
        let (tr, _) = transitions(f);
        let mut eps = episodes(&tr);
        let df = tles.get(n).map(|v| dedup_near(v)).unwrap_or_default();
        let l1 = l1_epochs(&df, f107);
        let span = (df.len() >= 2).then(|| (df[0].epoch_ns, df[df.len() - 1].epoch_ns));
        match_l1(&mut eps, &l1, span);
        // TLE 事件（限 SupGP 擬合覆蓋期間）中，有參考事件對應者
        let (fs, fe) = (f.first().map_or(0, |x| x.epoch_ns), f.last().map_or(0, |x| x.epoch_ns));
        let tev: Vec<(i64, i64)> = chain(&l1).into_iter().filter(|(a, _)| *a >= fs && *a <= fe).collect();
        let with_ref = tev.iter().filter(|(a, b)| eps.iter().any(|e| {
            let lo = e.t_start - (MATCH_BEFORE_H * NS_H) as i64;
            let hi = e.t_end + (MATCH_AFTER_H * NS_H) as i64;
            *b >= lo && *a <= hi
        })).count();
        (eps.into_iter().map(|ep| EvalRow { norad: *n, file: file.clone(), name: name.clone(), ep }).collect(), tev.len(), with_ref, df.len() >= 3)
    }).collect();
    let mut rows = Vec::new();
    let (mut te, mut ter, mut nt) = (0, 0, 0);
    for (r, a, b, has) in per { rows.extend(r); te += a; ter += b; nt += has as usize; }
    let mut by: std::collections::BTreeMap<(String, String), ClassStat> = Default::default();
    for r in &rows {
        let Some(m) = r.ep.matched else { continue };
        for key in [(r.file.clone(), r.ep.severity.to_string()), ("ALL".into(), r.ep.severity.to_string())] {
            let s = by.entry(key).or_default();
            s.n += 1;
            if m { s.hit += 1; if let Some(l) = r.ep.lag_h { s.lag.push(l); } }
        }
    }
    Ok(EvalResult { rows, by, n_sats: ids.len(), n_sats_tle: nt, tle_events: te, tle_events_ref: ter, span: (t0, t1) })
}

/// Wilson 95% 信賴區間
pub fn wilson(k: usize, n: usize) -> (f64, f64) {
    if n == 0 { return (f64::NAN, f64::NAN); }
    let (z, nf, p) = (1.96f64, n as f64, k as f64 / n as f64);
    let d = 1.0 + z * z / nf;
    let c = (p + z * z / (2.0 * nf)) / d;
    let h = z * ((p * (1.0 - p) + z * z / (4.0 * nf)) / nf).sqrt() / d;
    ((c - h).max(0.0), (c + h).min(1.0))
}

pub fn eval_markdown(r: &EvalResult, generated: &str) -> String {
    let mut s = String::new();
    s += "# SupGP 參考事件 × TLE L1 召回評估\n\n";
    s += &format!("- 產生時間：{generated}\n- SupGP 擬合期間：{} ～ {}（UTC）\n", iso(r.span.0), iso(r.span.1));
    s += &format!("- 衛星：{} 顆有 SupGP 擬合，其中 {} 顆在期間內有 ≥3 筆 TLE\n", r.n_sats, r.n_sats_tle);
    s += &format!("- 參考事件規則：先扣除基準變化率（轉換前 {BASE_FROM_H}～{BASE_TO_H} 小時 Δa/Δt 中位數），相鄰擬合 |Δa| ≥ {MIN_DA_KM} km 且 ≥ {K_SIGMA}σ（σ＝該星 Δa 的 1.4826·MAD），或 {SUSTAIN_H} 小時內累積達同門檻（×√轉換數）；\
                   方向相反且互相抵銷的相鄰跳變視為擬合異常排除；相隔 ≤ {MERGE_GAP_H} 小時合併。分級依 max(|淨 Δa|, 最大單筆 |Δa|)：small 1–5、medium 5–10、large ≥ 10 km；\
                   高度 < {DECAY_GUARD_ALT_KM} km 且淨 Δa 為負者視為自然再入衰減排除。\n");
    s += &format!("- 命中：參考事件開始前 {MATCH_BEFORE_H} 小時至結束後 {MATCH_AFTER_H} 小時內，TLE L1（R7.1 預設門檻）有候選點。TLE 未涵蓋的參考事件不計入。\n\n");
    s += "| 來源 | 分級 | 參考事件 | 命中 | 召回 | 95% CI | 中位延遲 (h) |\n|---|---|---:|---:|---:|---|---:|\n";
    let order = |x: &str| match x { "small" => 0, "medium" => 1, "large" => 2, _ => 3 };
    let mut keys: Vec<&(String, String)> = r.by.keys().collect();
    keys.sort_by_key(|(f, c)| (f != "ALL", f.clone(), order(c)));
    for k in keys {
        let st = &r.by[k];
        let (lo, hi) = wilson(st.hit, st.n);
        let lag = if st.lag.is_empty() { "—".into() } else { format!("{:.1}", median(&st.lag)) };
        s += &format!("| {} | {} | {} | {} | {:.3} | {:.3}–{:.3} | {} |\n", k.0, k.1, st.n, st.hit, st.hit as f64 / st.n.max(1) as f64, lo, hi, lag);
    }
    s += &format!("\nTLE L1 事件（48 小時鏈結、限 SupGP 擬合期間）：{} 件，其中 {} 件有參考事件對應（{:.1}%）。\
                   未對應者不一定是誤報：SupGP 門檻以上才算參考事件，小於 1 km 的機動不在參考集內。\n",
                  r.tle_events, r.tle_events_ref, 100.0 * r.tle_events_ref as f64 / r.tle_events.max(1) as f64);
    s += "\n## 限制\n\n- SupGP 是營運者擬合產品，不是獨立量測；擬合更新或模型切換可能造成假跳變。\n\
          - Starlink 為電推低推力（連續、小幅），多以「持續變化」型態出現；中國衛星多為化學脈衝。兩者召回不能互推。\n\
          - 只有發布 SupGP 的業者（Starlink、OneWeb、Kuiper、Planet、Iridium 等）有參考事件。\n";
    s
}

pub fn eval_csv(r: &EvalResult) -> String {
    let mut s = String::from("norad_id,file,name,t_start,t_end,kind,severity,net_da_km,max_da_km,n_trans,di_deg,matched,lag_h\n");
    for x in &r.rows {
        let e = &x.ep;
        s += &format!("{},{},\"{}\",{},{},{},{},{:.4},{:.4},{},{:.5},{},{}\n", x.norad, x.file, x.name.replace('"', "'"), iso(e.t_start), iso(e.t_end),
                      e.kind, e.severity, e.net_da, e.max_da, e.n_trans, e.di,
                      e.matched.map_or(String::new(), |m| m.to_string()), e.lag_h.map_or(String::new(), |l| format!("{l:.1}")));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(a: &[f64], dt_h: f64) -> Vec<Fit> {
        a.iter().enumerate().map(|(i, &x)| Fit { epoch_ns: (i as f64 * dt_h * NS_H) as i64, sma_km: x, inc_deg: 53.0, ecc: 0.0001 }).collect()
    }

    #[test]
    fn sma_formula_matches_archive() {
        // raw_tle_archive：n=15.43087875 → 6815.139273934766 km
        assert!((sma_from_n(15.43087875) - 6815.139273934766).abs() < 1e-9);
        let (n, i, e) = parse_line2("2 44752  53.0631 210.9379 0003500  84.5488 275.5916 15.43087875394300").unwrap();
        assert_eq!((n, i, e), (15.43087875, 53.0631, 0.00035));
    }

    #[test]
    fn jump_spike_sustained() {
        // 平穩雜訊 ±0.02 km，第 10 點起 +3 km 跳變
        let mut a: Vec<f64> = (0..40).map(|i| 6900.0 + if i % 2 == 0 { 0.02 } else { -0.02 }).collect();
        for x in a.iter_mut().skip(10) { *x += 3.0; }
        let (tr, _) = transitions(&fits(&a, 6.0));
        let eps = episodes(&tr);
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].severity, "small");
        assert_eq!(eps[0].kind, "jump");
        // 單點突波（+8 後回落）→ Spike，不成事件
        let mut b: Vec<f64> = (0..40).map(|i| 6900.0 + if i % 2 == 0 { 0.02 } else { -0.02 }).collect();
        b[20] += 8.0;
        let (tr, _) = transitions(&fits(&b, 6.0));
        assert!(episodes(&tr).is_empty());
        assert_eq!(tr.iter().filter(|t| t.flag == Flag::Spike).count(), 2);
        // 持續升軌：每 6 小時 +0.4 km 連續 3 天
        let c: Vec<f64> = (0..60).map(|i| 6900.0 + if i % 2 == 0 { 0.01 } else { -0.01 } + if (20..32).contains(&i) { (i - 20) as f64 * 0.4 } else if i >= 32 { 4.8 } else { 0.0 }).collect();
        let (tr, _) = transitions(&fits(&c, 6.0));
        let eps = episodes(&tr);
        assert_eq!(eps.len(), 1, "{eps:?} {:?}", tr.iter().map(|t| (format!("{:.3}", t.da), t.flag.clone())).collect::<Vec<_>>());
        assert_eq!(eps[0].kind, "sustained");
        assert!((eps[0].net_da - 4.8).abs() < 0.5);
        // 低軌自然衰減逐漸加速（無機動）→ 扣基準後不成事件
        let d: Vec<f64> = (0..80).map(|i| 6650.0 - 0.02 * (i as f64) - 0.0012 * (i as f64).powi(2)).collect();
        let (tr, _) = transitions(&fits(&d, 6.0));
        assert!(episodes(&tr).is_empty(), "{:?}", episodes(&tr));
    }

    #[test]
    fn match_window() {
        let mut eps = vec![Episode { t_start: (100.0 * NS_H) as i64, t_end: (110.0 * NS_H) as i64, net_da: 2.0, max_da: 2.0, n_trans: 1,
                                     kind: "jump", severity: "small", di: 0.0, alt_km: 500.0, matched: None, lag_h: None }];
        match_l1(&mut eps, &[(150.0 * NS_H) as i64], Some((0, (400.0 * NS_H) as i64)));
        assert_eq!(eps[0].matched, Some(true));
        assert!((eps[0].lag_h.unwrap() - 50.0).abs() < 1e-9);
        match_l1(&mut eps, &[(200.0 * NS_H) as i64], Some((0, (400.0 * NS_H) as i64)));
        assert_eq!(eps[0].matched, Some(false));
        match_l1(&mut eps, &[], Some(((105.0 * NS_H) as i64, (400.0 * NS_H) as i64)));
        assert_eq!(eps[0].matched, None);
        assert_eq!(wilson(0, 0).0.is_nan(), true);
    }
}
