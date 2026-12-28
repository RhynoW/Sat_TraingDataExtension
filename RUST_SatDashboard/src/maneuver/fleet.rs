//! 頁首艦隊 KPI 與 ④ 艦隊統計（每顆 medium+ 機動 episode 率＋bootstrap 95% 信賴區間）。
//! 對照 maneuver_app_2026December.py：load_registry_names、load_truth、load_fleet_recent_tle、
//! fleet_quality_good_pct、fleet_suspected_deorbiting、fleet_monthly_maneuver_count、render_fleet_kpi_row、
//! bootstrap_ci、④ 區塊（_SHOW_FLEET_STATS）。
//! Python 2026-12-28 修正：t_to 為 pandas 3 微秒解析度，astype("int64") 後與奈秒門檻比較，
//! 48 小時合併門檻放大 1000 倍（每顆幾乎只算 1 次）；已改 `.dt.as_unit("ns")`。本檔依修正後語意。
//! 比對基準：testdata/maneuver/tools/fleet.json。

use super::nprng::NpRng;
use super::num::np_sum;
use super::quality::{audit_tles, summarize_rows, AuditedTle};
use super::tle::Tle;
use std::collections::BTreeMap;
use std::path::Path;

const NS_PER_DAY: i64 = 86_400_000_000_000;
/// 同顆衛星事件間隔 > 48 h 才算新 episode（奈秒）
const EPISODE_GAP_NS: f64 = 48.0 * 3.6e12;

/// MEME 真值轉換（data/meme_truth/transitions_full_*.csv 的三欄）
#[derive(Debug, Clone)]
pub struct TruthRow {
    pub sat_name: String,
    pub t_to_ns: i64,
    /// none／small／medium／large（缺值為空字串）
    pub da_severity: String,
}

/// 艦隊 TLE（load_fleet_recent_tle 一列）
#[derive(Debug, Clone)]
pub struct FleetTle {
    pub norad: u32,
    pub tle: Tle,
}

/// 頁首三張 KPI 卡的數字
#[derive(Debug, Clone)]
pub struct FleetKpi {
    pub n_events: usize,
    pub n_sats_with_events: usize,
    pub latest_truth_ns: Option<i64>,
    /// truth 最新 t_to 早於 now−30 天 → 卡片顯示「無資料」並註明日期
    pub truth_stale: bool,
    pub truth_empty: bool,
    /// good 比例（0–1，round 4 位）；n_audited=0 時 NaN
    pub good_pct: f64,
    pub n_audited: usize,
    pub n_deorbit: usize,
    pub n_checked: usize,
}

fn is_med_large(s: &str) -> bool {
    s == "medium" || s == "large"
}

fn by_norad(fleet: &[FleetTle]) -> BTreeMap<u32, Vec<&Tle>> {
    let mut m: BTreeMap<u32, Vec<&Tle>> = BTreeMap::new();
    for f in fleet {
        m.entry(f.norad).or_default().push(&f.tle);
    }
    m
}

/// fleet_quality_good_pct：逐顆（≥2 筆）稽核後彙總 → (good 比例, 稽核筆數)；無資料 (NaN, 0)
pub fn fleet_quality_good_pct(fleet: &[FleetTle]) -> (f64, usize) {
    let mut all: Vec<AuditedTle> = Vec::new();
    let mut any = false;
    for g in by_norad(fleet).values() {
        if g.len() >= 2 {
            let rows: Vec<Tle> = g.iter().map(|t| (*t).clone()).collect();
            all.extend(audit_tles(&rows, false).rows);
            any = true;
        }
    }
    if !any {
        return (f64::NAN, 0);
    }
    let s = summarize_rows(&all, 0);
    (s.frac_good, s.n)
}

/// fleet_suspected_deorbiting：每顆最新 `window_days` 天窗（≥3 筆）套 da_monotonic_decay：
/// Δa<0.1 的比例 ≥0.85、無 |Δa|>2 km、平均 B*>0、淨 Δa < −2 km → 旗標。回傳 (旗標顆數, 可判定顆數)。
pub fn fleet_suspected_deorbiting(fleet: &[FleetTle], window_days: i64) -> (usize, usize) {
    let (mut flagged, mut checked) = (0, 0);
    for g in by_norad(fleet).values() {
        let mut g = g.clone();
        g.sort_by_key(|t| t.epoch_ns); // 穩定排序（Python 已改 kind="stable"）
        let latest = g.iter().map(|t| t.epoch_ns).max().unwrap();
        let w: Vec<&Tle> = g.into_iter().filter(|t| t.epoch_ns >= latest - window_days * NS_PER_DAY).collect();
        if w.len() < 3 {
            continue;
        }
        checked += 1;
        let da: Vec<f64> = w.windows(2).map(|p| p[1].sma_km - p[0].sma_km).collect();
        let frac_neg = da.iter().filter(|&&d| d < 0.1).count() as f64 / da.len() as f64;
        let has_jump = da.iter().any(|d| d.abs() > 2.0);
        let net = np_sum(&da);
        let b: Vec<f64> = w.iter().map(|t| t.bstar).filter(|b| !b.is_nan()).collect();
        let bstar_mean = if b.is_empty() { f64::NAN } else { np_sum(&b) / b.len() as f64 };
        let bstar_ok = !bstar_mean.is_nan() && bstar_mean > 0.0;
        if frac_neg >= 0.85 && !has_jump && bstar_ok && net < -2.0 {
            flagged += 1;
        }
    }
    (flagged, checked)
}

/// 依衛星名稱分組（名稱排序）的 medium/large 事件時間（排序後奈秒）
fn med_groups<'a>(truth: impl Iterator<Item = &'a TruthRow>) -> BTreeMap<&'a str, Vec<i64>> {
    let mut m: BTreeMap<&str, Vec<i64>> = BTreeMap::new();
    for r in truth.filter(|r| is_med_large(&r.da_severity)) {
        m.entry(r.sat_name.as_str()).or_default().push(r.t_to_ns);
    }
    for v in m.values_mut() {
        v.sort_unstable();
    }
    m
}

fn n_episodes(tt: &[i64]) -> usize {
    if tt.len() > 1 {
        1 + tt.windows(2).filter(|w| (w[1] - w[0]) as f64 > EPISODE_GAP_NS).count()
    } else {
        tt.len()
    }
}

/// fleet_monthly_maneuver_count：近 `days` 天 medium/large 機動 episode 數（同顆間隔 >48 h 才算新事件）。
/// 回傳 (事件數, 有事件之衛星數, truth 最新 t_to)。`now_ns` 對應 pd.Timestamp.now(tz="UTC")。
pub fn fleet_monthly_maneuver_count(truth: &[TruthRow], now_ns: i64, days: i64) -> (usize, usize, Option<i64>) {
    if truth.is_empty() {
        return (0, 0, None);
    }
    let latest = truth.iter().map(|r| r.t_to_ns).max();
    let cutoff = now_ns - days * NS_PER_DAY;
    let g = med_groups(truth.iter().filter(|r| r.t_to_ns >= cutoff));
    let n_events = g.values().map(|tt| n_episodes(tt).max(1)).sum();
    (n_events, g.len(), latest)
}

/// ④ 每顆 medium+ 機動 episode 率（每 30 天）；衛星依名稱排序
pub fn episode_rates(truth: &[TruthRow]) -> Vec<f64> {
    med_groups(truth.iter()).values().map(|tt| {
        let span_d = if tt.len() > 1 {
            let s = (tt[tt.len() - 1] - tt[0]) as f64 / 3.6e12 / 24.0;
            if 1.0 > s { 1.0 } else { s } // Python max(s, 1)
        } else {
            1.0
        };
        n_episodes(tt) as f64 / span_d * 30.0
    }).collect()
}

/// numpy.percentile（linear；q 為 0–100，內部 q/100；_lerp 在 t≥0.5 時由右端回推）
pub fn np_percentile(x: &[f64], p: f64) -> f64 {
    if x.is_empty() || x.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    let mut v = x.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = p / 100.0;
    let vi = (v.len() - 1) as f64 * q;
    let lo = vi.floor();
    let t = vi - lo;
    let i = (lo as usize).min(v.len() - 1);
    let j = (i + 1).min(v.len() - 1);
    let (a, b) = (v[i], v[j]);
    let d = b - a;
    if t >= 0.5 { b - d * (1.0 - t) } else { a + d * t }
}

/// bootstrap_ci（stat=np.mean）：去 NaN；<2 筆回 (m,m,m)；否則 default_rng(seed) 抽 n 次
/// choice(values, len, replace=True) 的平均 → (原平均, 第 α/2 百分位, 第 1−α/2 百分位)。
/// 亂數為 numpy PCG64 逐位重現，故 CI 與 Python 完全相同（非僅統計等價）。
pub fn bootstrap_ci(values: &[f64], n: usize, alpha: f64, seed: u128) -> (f64, f64, f64) {
    let v: Vec<f64> = values.iter().copied().filter(|x| !x.is_nan()).collect();
    let mean = |x: &[f64]| np_sum(x) / x.len() as f64;
    if v.len() < 2 {
        let m = if v.is_empty() { f64::NAN } else { mean(&v) };
        return (m, m, m);
    }
    let mut rng = NpRng::new(seed);
    let boot: Vec<f64> = (0..n).map(|_| mean(&rng.choice(&v, v.len()))).collect();
    (mean(&v), np_percentile(&boot, 100.0 * alpha / 2.0), np_percentile(&boot, 100.0 * (1.0 - alpha / 2.0)))
}

/// render_fleet_kpi_row 的三張卡（truth_stale 以 now−30 天判斷）
pub fn fleet_kpi(fleet: &[FleetTle], truth: &[TruthRow], now_ns: i64) -> FleetKpi {
    let (n_events, n_sats_with_events, latest) = fleet_monthly_maneuver_count(truth, now_ns, 30);
    let (good_pct, n_audited) = fleet_quality_good_pct(fleet);
    let (n_deorbit, n_checked) = fleet_suspected_deorbiting(fleet, 7);
    FleetKpi {
        n_events, n_sats_with_events, latest_truth_ns: latest,
        truth_stale: latest.is_some_and(|l| l < now_ns - 30 * NS_PER_DAY),
        truth_empty: truth.is_empty(), good_pct, n_audited, n_deorbit, n_checked,
    }
}

// ── 載入 ─────────────────────────────────────────────────────────────────────

/// load_registry_names：url_registry.csv → {norad: sat_name}（同 norad 取第一筆）
pub fn load_registry_names(path: &Path) -> anyhow::Result<BTreeMap<u32, String>> {
    let mut rd = csv::ReaderBuilder::new().from_path(path)?;
    let hdr: Vec<String> = rd.headers()?.iter().map(|h| h.trim_start_matches('\u{feff}').to_string()).collect();
    let ci = |k: &str| hdr.iter().position(|h| h == k).ok_or_else(|| anyhow::anyhow!("{} 缺欄 {k}", path.display()));
    let (in_, is) = (ci("norad_id")?, ci("sat_name")?);
    let mut m = BTreeMap::new();
    for rec in rd.records() {
        let rec = rec?;
        let Some(id) = rec.get(in_).and_then(|s| s.trim().parse::<u32>().ok()) else { continue };
        m.entry(id).or_insert_with(|| rec.get(is).unwrap_or("").to_string());
    }
    Ok(m)
}

/// pandas to_datetime(utc=True) 常見格式："2026-05-02 18:58:42+00:00"（可含小數秒、T、Z）→ UTC 奈秒
pub fn parse_utc_ns(s: &str) -> Option<i64> {
    let s = s.trim();
    for f in ["%Y-%m-%d %H:%M:%S%.f%:z", "%Y-%m-%dT%H:%M:%S%.f%:z"] {
        if let Ok(t) = chrono::DateTime::parse_from_str(s, f) {
            return t.timestamp_nanos_opt();
        }
    }
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return t.timestamp_nanos_opt();
    }
    for f in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(s.trim_end_matches('Z'), f) {
            return t.and_utc().timestamp_nanos_opt();
        }
    }
    None
}

/// load_truth：`dir`（data/meme_truth）內檔名排序最後的 transitions_full_*.csv；無檔回空
pub fn load_truth(dir: &Path) -> anyhow::Result<Vec<TruthRow>> {
    let mut files: Vec<_> = std::fs::read_dir(dir).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("transitions_full_") && n.ends_with(".csv"))).collect())
        .unwrap_or_default();
    files.sort();
    let Some(p) = files.last() else { return Ok(Vec::new()) };
    let mut rd = csv::ReaderBuilder::new().from_path(p)?;
    let hdr: Vec<String> = rd.headers()?.iter().map(|h| h.trim_start_matches('\u{feff}').to_string()).collect();
    let ci = |k: &str| hdr.iter().position(|h| h == k).ok_or_else(|| anyhow::anyhow!("{} 缺欄 {k}", p.display()));
    let (i_name, i_t, i_sev) = (ci("sat_name")?, ci("t_to")?, ci("da_severity")?);
    let mut out = Vec::new();
    for rec in rd.records() {
        let rec = rec?;
        let Some(t) = rec.get(i_t).and_then(parse_utc_ns) else { continue };
        out.push(TruthRow { sat_name: rec.get(i_name).unwrap_or("").to_string(), t_to_ns: t,
                            da_severity: rec.get(i_sev).unwrap_or("").to_string() });
    }
    Ok(out)
}

/// load_fleet_recent_tle：艦隊近 `days` 天 TLE（DuckDB now() 為基準，同 Python），依 norad、epoch 排序
pub fn load_fleet_recent_tle(con: &duckdb::Connection, ids: &[u32], days: i64) -> anyhow::Result<Vec<FleetTle>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids_str = ids.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let mut stmt = con.prepare(&format!(
        "SELECT norad_id, epoch_us(epoch_utc), sma_km, inclination_deg, eccentricity, raan_deg, bstar \
         FROM raw_tle_archive WHERE norad_id IN ({ids_str}) AND epoch_utc >= CAST(now() AS TIMESTAMP) - INTERVAL '{days} days' \
         ORDER BY norad_id, epoch_utc"))?;
    let f = |r: &duckdb::Row, i: usize| -> duckdb::Result<f64> { Ok(r.get::<_, Option<f64>>(i)?.unwrap_or(f64::NAN)) };
    let rows = stmt.query_map([], |r| {
        Ok(FleetTle {
            norad: r.get::<_, i64>(0)? as u32,
            tle: Tle {
                epoch_ns: r.get::<_, i64>(1)? * 1000, sma_km: f(r, 2)?, inc_deg: f(r, 3)?, ecc: f(r, 4)?,
                raan_deg: f(r, 5)?, argp_deg: f64::NAN, ma_deg: f64::NAN, mean_motion: f64::NAN, bstar: f(r, 6)?,
                line1: None, line2: None,
            },
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{f64s, i64s};
    use crate::maneuver::quality::test_util::{golden, tles_from};
    use serde_json::Value;

    fn fleet_from(c: &Value) -> Vec<FleetTle> {
        let ids = i64s(&c["norad_id"]);
        tles_from(c).into_iter().zip(ids).map(|(tle, n)| FleetTle { norad: n as u32, tle }).collect()
    }

    fn truth_from(c: &Value) -> Vec<TruthRow> {
        let mut out = Vec::new();
        for (name, g) in c["groups"].as_object().unwrap() {
            for (t, s) in i64s(&g["t_to_ns"]).into_iter().zip(g["sev"].as_array().unwrap()) {
                let sev = if s.as_str() == Some("m") { "medium" } else { "large" };
                out.push(TruthRow { sat_name: name.clone(), t_to_ns: t, da_severity: sev.into() });
            }
        }
        out.push(TruthRow { sat_name: "_latest".into(), t_to_ns: c["latest_ns"].as_i64().unwrap(), da_severity: "small".into() });
        out
    }

    fn eqf(a: f64, b: &Value) -> bool {
        match b.as_f64() { Some(b) => a == b, None => a.is_nan() }
    }

    #[test]
    fn fleet_matches_python() {
        let g = golden("fleet");
        let truth = truth_from(&g["truth"]);
        let rates = episode_rates(&truth);
        assert_eq!(rates, f64s(&g["rates"]), "episode 率");
        let (m, lo, hi) = bootstrap_ci(&rates, 2000, 0.05, 0);
        assert_eq!(vec![m, lo, hi], f64s(&g["bootstrap_main"]), "bootstrap 主結果");
        for b in g["bootstrap_cases"].as_array().unwrap() {
            let (m, lo, hi) = bootstrap_ci(&f64s(&b["values"]), b["n"].as_u64().unwrap() as usize, 0.05,
                                           b["seed"].as_u64().unwrap() as u128);
            let w = b["out"].as_array().unwrap();
            assert!(eqf(m, &w[0]) && eqf(lo, &w[1]) && eqf(hi, &w[2]), "bootstrap {b}：{m} {lo} {hi}");
        }
        for c in g["monthly"].as_array().unwrap() {
            let (ne, ns, lt) = fleet_monthly_maneuver_count(&truth, c["now_ns"].as_i64().unwrap(), c["days"].as_i64().unwrap());
            assert_eq!((ne as u64, ns as u64, lt), (c["n_events"].as_u64().unwrap(), c["n_sats"].as_u64().unwrap(),
                                                     c["latest_ns"].as_i64()), "{c}");
        }
        let fleet = fleet_from(&g["fleet_tle"]);
        let (gp, na) = fleet_quality_good_pct(&fleet);
        assert!(eqf(gp, &g["quality"][0]) && na as u64 == g["quality"][1].as_u64().unwrap(), "quality {gp} {na}");
        let chk = |got: (usize, usize), w: &Value| assert_eq!((got.0 as u64, got.1 as u64), (w[0].as_u64().unwrap(), w[1].as_u64().unwrap()));
        chk(fleet_suspected_deorbiting(&fleet, 7), &g["deorbit"]);
        chk(fleet_suspected_deorbiting(&fleet, 3), &g["deorbit_3d"]);
        chk(fleet_suspected_deorbiting(&fleet_from(&g["deorbit_synth"]["tle"]), 7), &g["deorbit_synth"]["out"]);
        let reg = &g["registry"];
        assert_eq!(reg["norad_id"].as_array().unwrap().len(), reg["sat_name"].as_array().unwrap().len());
        eprintln!("艦隊：episode 率 {} 顆、bootstrap {} 組、KPI 全部與 Python 相同", rates.len(),
                  1 + g["bootstrap_cases"].as_array().unwrap().len());
    }

    #[test]
    fn percentile_lerp() {
        // numpy：np.percentile([0, 1, 10], 97.5) 由右端回推
        assert_eq!(np_percentile(&[0.0, 1.0, 10.0], 97.5), 10.0 - 9.0 * (1.0 - 0.95));
        assert_eq!(np_percentile(&[3.0, 1.0], 50.0), 2.0);
    }

    /// 需本機 repo 的 data/：真值與 registry 讀檔後與 Python 匯出一致
    #[test]
    fn loaders_on_repo_data() {
        let data = crate::maneuver::golden::dir().join("../../../data");
        if !data.join("meme_truth").is_dir() {
            eprintln!("略過：無 data/meme_truth");
            return;
        }
        let truth = load_truth(&data.join("meme_truth")).unwrap();
        let g = golden("fleet");
        assert_eq!(episode_rates(&truth), f64s(&g["rates"]));
        assert_eq!(truth.iter().map(|r| r.t_to_ns).max(), g["truth"]["latest_ns"].as_i64());
        let reg = load_registry_names(&data.join("url_registry.csv")).unwrap();
        let ids: Vec<i64> = reg.keys().map(|&k| k as i64).collect();
        let mut want = i64s(&g["registry"]["norad_id"]);
        want.sort();
        assert_eq!(ids, want);
    }
}
