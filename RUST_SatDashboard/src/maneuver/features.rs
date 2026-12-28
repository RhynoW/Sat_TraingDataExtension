//! ML 特徵（build_training_dataset.py 60–285 行 compute_features 及其輔助函式；
//! 呼叫端 maneuver_report_builder.compute_ml_detection 356–430 行組出 models_meme 的 40 欄輸入）。
//!
//! 逐位一致要點：
//! - 窗內列來自「未去重」的期間 TLE，同 epoch 重複列很多；Python 已改為 `sort_values(..., kind="stable")`
//!   （2026-12-28，原預設 quicksort 的平手順序因平台而異），Rust 以穩定排序 `sort_by_key` 對應。
//! - 由列取出的值為 numpy.float64，`round(x, n)` 走 numpy 規則（x·10ⁿ → rint → ÷10ⁿ）；
//!   以 `float(...)` 包過的值（f107、7 日統計、bstar_mean）才是 Python round（十進位精確捨入）。
//! - numpy 加總為成對加總（`np_sum`）；np.std 為母體標準差（ddof=0）。
//! - Timedelta.total_seconds：pandas 以微秒存放（us/1e6），與 ns/1e9 為同一實數的正確捨入，逐位相同。

use super::num::np_sum;
use super::tle::{Tle, R_E};

const MU: f64 = 398_600.4418;
const J2: f64 = 1.082_63e-3;
const WINDOW_DAYS: i64 = 7;
const LOOKBACKS: [i64; 3] = [1, 3, 7];
const MAX_GAP_FRAC: f64 = 0.6;
const NS_DAY: i64 = 86_400_000_000_000;

/// models_meme/feature_names.json（LightGBM 輸入欄序）
pub const FEATURE_NAMES: [&str; 40] = [
    "alt_km", "inc_deg", "ecc", "inc_family_enc", "f107",
    "da_1d_km", "di_1d_deg", "de_1d", "draan_res_1d_deg", "da_rate_1d_km_h", "di_rate_1d_deg_h", "draan_res_rate_1d_deg_h",
    "da_3d_km", "di_3d_deg", "de_3d", "draan_res_3d_deg", "da_rate_3d_km_h", "di_rate_3d_deg_h", "draan_res_rate_3d_deg_h",
    "da_7d_km", "di_7d_deg", "de_7d", "draan_res_7d_deg", "da_rate_7d_km_h", "di_rate_7d_deg_h", "draan_res_rate_7d_deg_h",
    "da_std_7d", "da_abs_max_7d", "da_abs_mean_7d", "n_tle_7d", "dv_intrack_1d_ms", "dv_crosstrack_1d_ms",
    "cusum_stat", "bocpd_cp_prob", "ssa_resid_z", "da_frac_neg_7d", "da_monotonic_decay", "bstar_mean",
    "drag_resid_da", "drag_resid_absmax_7d",
];

/// 各回看天數的 7 個鍵（da、di、de、draan_res、三種每小時變化率）
const LB_KEYS: [[&str; 7]; 3] = [
    ["da_1d_km", "di_1d_deg", "de_1d", "draan_res_1d_deg", "da_rate_1d_km_h", "di_rate_1d_deg_h", "draan_res_rate_1d_deg_h"],
    ["da_3d_km", "di_3d_deg", "de_3d", "draan_res_3d_deg", "da_rate_3d_km_h", "di_rate_3d_deg_h", "draan_res_rate_3d_deg_h"],
    ["da_7d_km", "di_7d_deg", "de_7d", "draan_res_7d_deg", "da_rate_7d_km_h", "di_rate_7d_deg_h", "draan_res_rate_7d_deg_h"],
];

/// compute_features 不產生、由呼叫端補上的 5 欄（L2 分數取第 i 點；阻力殘差取 t_from 以前最後一筆）
#[derive(Debug, Clone, Copy)]
pub struct MlExtra {
    pub cusum_stat: f64,
    pub bocpd_cp_prob: f64,
    pub ssa_resid_z: f64,
    pub drag_resid_da: f64,
    pub drag_resid_absmax_7d: f64,
}

// ── 數值語意 ────────────────────────────────────────────────────────────────

/// numpy round（np.float64.__round__）：x·10ⁿ 後 rint（四捨六入五成雙），再 ÷10ⁿ
pub fn np_round(x: f64, n: i32) -> f64 {
    let f = 10f64.powi(n); // n ≤ 8 時為精確值，同 numpy power_of_ten
    (x * f).round_ties_even() / f
}

/// Python round(float, n)：依 x 的精確十進位值捨入（剛好一半時取偶數），再轉回最接近的 float
pub fn py_round(x: f64, n: usize) -> f64 {
    if !x.is_finite() { return x; }
    format!("{x:.n$}").parse().unwrap()
}

/// pandas sort_values("date_tag", kind="stable") 後的列順序（同 epoch 保留原順序）
fn sort_rows<'a>(rows: &[&'a Tle]) -> Vec<&'a Tle> {
    let mut v = rows.to_vec();
    v.sort_by_key(|t| t.epoch_ns);
    v
}

/// numpy.std（ddof=0，成對加總）
fn np_std(x: &[f64]) -> f64 {
    let n = x.len() as f64;
    let m = np_sum(x) / n;
    let d: Vec<f64> = x.iter().map(|v| { let d = v - m; d * d }).collect();
    (np_sum(&d) / n).sqrt()
}

/// numpy.max（含 NaN 回 NaN）
fn np_max(x: &[f64]) -> f64 {
    x.iter().copied().fold(f64::NEG_INFINITY, |m, v| if m.is_nan() || v.is_nan() { f64::NAN } else { m.max(v) })
}

// ── 軌道輔助（build_training_dataset 同名函式）────────────────────────────────

/// J2 長期 RAAN 進動率（度／秒）；a**3 用 pow（同 numpy 純量次方）
pub fn j2_raan_rate_deg_per_s(a: f64, e: f64, i_deg: f64) -> f64 {
    let i = i_deg.to_radians();
    let n = (MU / a.powf(3.0)).sqrt();
    let p = a * (1.0 - e * e);
    let q = R_E / p;
    (-1.5 * n * J2 * (q * q) * i.cos()).to_degrees()
}

/// 有號角差 (a2 − a1)，折回 (−180, +180]（Python % → rem_euclid）
pub fn angle_diff(a1: f64, a2: f64) -> f64 {
    let d = (a2 - a1).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// 由 Δa（km）估算 Hohmann ΔV（m/s）
pub fn dv_from_da(a: f64, da: f64) -> f64 {
    (0.5 * (MU / a).sqrt() / a * da).abs() * 1000.0
}

pub fn inc_family_encode(i_deg: f64) -> f64 {
    if i_deg < 45.0 { 0.0 } else if i_deg < 55.0 { 1.0 } else if i_deg < 85.0 { 2.0 } else { 3.0 }
}

/// closest_row：|Δt| 最小者（同值取排序後第一筆，同 idxmin）；超過 max_gap_s 回 None
fn closest_row<'a>(rows: &[&'a Tle], target_ns: i64, max_gap_s: f64) -> Option<&'a Tle> {
    let mut best: Option<(i64, &Tle)> = None;
    for &r in rows {
        let d = (r.epoch_ns - target_ns).abs();
        if best.map_or(true, |(bd, _)| d < bd) { best = Some((d, r)); }
    }
    let (d, r) = best?;
    if d as f64 / 1e9 > max_gap_s { None } else { Some(r) }
}

/// j2_integrated_raan：窗內（重新排序後）相鄰兩筆取中點元素的 J2 率 × Δt 累加（度）
fn j2_integrated_raan(rows: &[&Tle]) -> f64 {
    if rows.len() < 2 { return 0.0; }
    let rows = sort_rows(rows);
    let mut total = 0.0;
    for k in 0..rows.len() - 1 {
        let (r1, r2) = (rows[k], rows[k + 1]);
        let a_mid = 0.5 * (r1.sma_km + r2.sma_km);
        let e_mid = 0.5 * (r1.ecc + r2.ecc);
        let i_mid = 0.5 * (r1.inc_deg + r2.inc_deg);
        let dt_s = (r2.epoch_ns - r1.epoch_ns) as f64 / 1e9;
        total += j2_raan_rate_deg_per_s(a_mid, e_mid, i_mid) * dt_s;
    }
    total
}

// ── 主函式 ──────────────────────────────────────────────────────────────────

/// compute_ml_detection 的窗：t_from − 7 日 ≤ epoch ≤ t_from（含兩端），保留原順序（未去重）
pub fn lookback_window(rows: &[Tle], t_from_ns: i64) -> Vec<Tle> {
    let lo = t_from_ns - WINDOW_DAYS * NS_DAY;
    rows.iter().filter(|t| t.epoch_ns >= lo && t.epoch_ns <= t_from_ns).cloned().collect()
}

/// compute_features：依 Python 字典插入順序回傳 (鍵, 值)；整數欄以 f64 表示，缺值為 NaN。
/// 窗為空、或 t_from 前後 3.5 日內無 TLE 時回 None。
pub fn compute_features(window: &[Tle], t_from_ns: i64, f107: f64) -> Option<Vec<(&'static str, f64)>> {
    if window.is_empty() { return None; }
    let all: Vec<&Tle> = window.iter().collect();
    let s = sort_rows(&all);

    // 目前狀態（最接近 t_from 的 TLE）
    let cur = closest_row(&s, t_from_ns, (WINDOW_DAYS * 86400) as f64 * 0.5)?;
    let (a0, i0, e0, r0) = (cur.sma_km, cur.inc_deg, cur.ecc, cur.raan_deg);
    let alt0 = a0 - R_E;

    let mut f: Vec<(&'static str, f64)> = vec![
        ("alt_km", np_round(alt0, 2)),
        ("inc_deg", np_round(i0, 4)),
        ("ecc", np_round(e0, 6)),
        ("inc_family_enc", inc_family_encode(i0)),
        ("f107", if f107.is_nan() { f64::NAN } else { py_round(f107, 1) }),
    ];

    // 各回看天數的變化量
    let w7: Vec<&Tle> = s.iter().copied().filter(|t| t.epoch_ns <= t_from_ns).collect();
    let da_series: Vec<f64> = w7.windows(2).map(|p| p[1].sma_km - p[0].sma_km).collect();

    for (li, &lb) in LOOKBACKS.iter().enumerate() {
        let keys = LB_KEYS[li];
        let target = t_from_ns - lb * NS_DAY;
        let max_gap_s = (lb * 86400) as f64 * MAX_GAP_FRAC;
        let Some(past) = closest_row(&w7, target, max_gap_s) else {
            f.extend(keys.iter().map(|&k| (k, f64::NAN)));
            continue;
        };
        let dt_h = (t_from_ns - past.epoch_ns) as f64 / 1e9 / 3600.0;
        let da = a0 - past.sma_km;
        let di = i0 - past.inc_deg;
        let de = e0 - past.ecc;
        // [past → t_from] 的 J2 修正 RAAN 殘差
        let sub: Vec<&Tle> = w7.iter().copied().filter(|t| t.epoch_ns >= past.epoch_ns).collect();
        let draan_res = angle_diff(past.raan_deg, r0) - j2_integrated_raan(&sub);
        let rate = |x: f64, n: i32| if dt_h > 0.0 { np_round(x / dt_h, n) } else { f64::NAN };
        f.extend([
            (keys[0], np_round(da, 4)),
            (keys[1], np_round(di, 5)),
            (keys[2], np_round(de, 6)),
            (keys[3], np_round(draan_res, 4)),
            (keys[4], rate(da, 5)),
            (keys[5], rate(di, 6)),
            (keys[6], rate(draan_res, 6)),
        ]);
    }

    // 7 日滾動統計（float() 包過 → Python round）
    let n = da_series.len();
    if n > 0 {
        let abs: Vec<f64> = da_series.iter().map(|v| v.abs()).collect();
        f.push(("da_std_7d", py_round(np_std(&da_series), 4)));
        f.push(("da_abs_max_7d", py_round(np_max(&abs), 4)));
        f.push(("da_abs_mean_7d", py_round(np_sum(&abs) / n as f64, 4)));
    } else {
        f.extend([("da_std_7d", f64::NAN), ("da_abs_max_7d", f64::NAN), ("da_abs_mean_7d", f64::NAN)]);
    }
    f.push(("n_tle_7d", w7.len() as f64));

    // 阻力衰減辨識：小／負 Δa（< +0.1 km）比例、單調衰減旗標
    if n > 0 {
        let frac_neg = da_series.iter().filter(|&&v| v < 0.1).count() as f64 / n as f64;
        let has_jump = da_series.iter().any(|v| v.abs() > 2.0);
        let net7 = np_sum(&da_series);
        f.push(("da_frac_neg_7d", py_round(frac_neg, 4)));
        f.push(("da_monotonic_decay", (frac_neg >= 0.85 && !has_jump && net7 < 0.0) as i32 as f64));
    } else {
        f.extend([("da_frac_neg_7d", f64::NAN), ("da_monotonic_decay", 0.0)]);
    }

    // bstar_mean：pandas Series.mean（dropna 後成對加總）
    let bstar = if s.iter().any(|t| !t.bstar.is_nan()) {
        let bw: Vec<f64> = w7.iter().map(|t| t.bstar).filter(|b| !b.is_nan()).collect();
        if bw.is_empty() { f64::NAN } else { py_round(np_sum(&bw) / bw.len() as f64, 8) }
    } else {
        f64::NAN
    };
    f.push(("bstar_mean", bstar));

    // 1 日回看的 ΔV 估算（用已捨入的 da／di／draan_res）
    let get = |f: &[(&str, f64)], k: &str| f.iter().find(|p| p.0 == k).map_or(f64::NAN, |p| p.1);
    let (da_1d, di_1d, dr_1d) = (get(&f, "da_1d_km"), get(&f, "di_1d_deg"), get(&f, "draan_res_1d_deg"));
    let dv_in = if da_1d.is_nan() { f64::NAN } else { np_round(dv_from_da(a0, da_1d), 3) };
    let dv_x = if di_1d.is_nan() || dr_1d.is_nan() {
        f64::NAN
    } else {
        let v_c = (MU / a0).sqrt();
        let di_r = di_1d.abs().to_radians();
        let d_o = dr_1d.abs().to_radians();
        let s_o = i0.to_radians().sin() * d_o;
        np_round(v_c * (di_r * di_r + s_o * s_o).sqrt() * 1000.0, 3)
    };
    f.push(("dv_intrack_1d_ms", dv_in));
    f.push(("dv_crosstrack_1d_ms", dv_x));
    Some(f)
}

/// 組成 LightGBM 輸入列（FEATURE_NAMES 欄序；缺鍵為 NaN，同 `fv.get(k, np.nan)`）
pub fn ml_input(feats: &[(&str, f64)], extra: &MlExtra) -> [f64; 40] {
    let mut x = [f64::NAN; 40];
    for (j, &name) in FEATURE_NAMES.iter().enumerate() {
        x[j] = match name {
            "cusum_stat" => extra.cusum_stat,
            "bocpd_cp_prob" => extra.bocpd_cp_prob,
            "ssa_resid_z" => extra.ssa_resid_z,
            "drag_resid_da" => extra.drag_resid_da,
            "drag_resid_absmax_7d" => extra.drag_resid_absmax_7d,
            _ => feats.iter().find(|p| p.0 == name).map_or(f64::NAN, |p| p.1),
        };
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{case_ids, col, f64s, i64s, load_case};
    use crate::maneuver::stats::run_all;
    use crate::maneuver::tle::{test_util::*, window};

    #[test]
    fn rounding_semantics() {
        // Python round：精確十進位值、剛好一半取偶數
        assert_eq!(py_round(0.03125, 4), 0.0312);
        assert_eq!(py_round(0.375, 2), 0.38);
        assert_eq!(py_round(150.25, 1), 150.2);
        assert_eq!(py_round(2.675, 2), 2.67);
        assert_eq!(py_round(642.105, 2), 642.11);
        assert_eq!(py_round(3178.525, 2), 3178.53);
        // numpy round：x·10ⁿ 後 rint
        assert_eq!(np_round(642.105, 2), 642.1);
        assert_eq!(np_round(297.815, 2), 297.82);
        assert_eq!(np_round(7093.1948625, 6), 7093.194862);
    }

    /// 誤差：兩者皆 NaN 或相等為 0；否則相對誤差
    fn rel(g: f64, w: f64) -> f64 {
        if (g.is_nan() && w.is_nan()) || g == w { 0.0 }
        else if g.is_nan() || w.is_nan() { f64::INFINITY }
        else { (g - w).abs() / w.abs().max(f64::MIN_POSITIVE) }
    }

    fn group(name: &str) -> &'static str {
        match name {
            "alt_km" | "inc_deg" | "ecc" | "inc_family_enc" | "f107" => "目前狀態",
            "da_std_7d" | "da_abs_max_7d" | "da_abs_mean_7d" | "n_tle_7d" | "da_frac_neg_7d" | "da_monotonic_decay" => "7 日統計",
            "bstar_mean" => "bstar",
            "dv_intrack_1d_ms" | "dv_crosstrack_1d_ms" => "ΔV 估算",
            n if n.contains("rate") => "變化率",
            n if n.starts_with("draan") => "RAAN 殘差",
            _ => "Δa／Δi／Δe",
        }
    }

    /// 各樣本 ML 評分點：compute_features 各欄與 Python 記錄的 LightGBM 輸入列逐位相同（容差 1e-12 相對）；
    /// L2 三欄（未去重窗的 run_all 第 i 點）依 stats 測試容差
    #[test]
    fn features_match_python_lightgbm_rows() {
        let f107 = f107_ref();
        let mut worst: std::collections::BTreeMap<&str, (f64, usize, usize)> = Default::default();
        let mut l2_abs: std::collections::BTreeMap<&str, (f64, f64)> = Default::default();
        let (mut n_rows, mut n_amb) = (0usize, 0usize);
        for id in case_ids() {
            let c = load_case(id);
            let (d0, d1) = dates(&c);
            let win = window(&rows_from(&c["input"]["tle_window"]), d0, d1);
            let sma: Vec<f64> = win.iter().map(|t| t.sma_km).collect();
            let l2 = run_all(&sma);
            let eps = i64s(col(&c["ml"]["rows"], "epoch_ns"));
            let xs: Vec<Vec<f64>> = c["model_calls"]["lightgbm"].as_array().unwrap().iter()
                .flat_map(|call| call["X"].as_array().unwrap().iter().map(f64s).collect::<Vec<_>>()).collect();
            assert_eq!(xs.len(), eps.len(), "{id}：LightGBM 輸入列數與 ml.rows 不同");
            for (t, want) in eps.iter().copied().zip(&xs) {
                n_rows += 1;
                let w = lookback_window(&win, t);
                let fv = compute_features(&w, t, f107.get(t)).unwrap_or_else(|| panic!("{id} {t}：無特徵"));
                // L2 分數取第 i 點；同 epoch 重複列時任一候選 i 相同即可
                let cands: Vec<usize> = (1..win.len()).filter(|&i| win[i].epoch_ns == t).collect();
                assert!(!cands.is_empty(), "{id} {t}：期間內找不到此 epoch");
                if cands.len() > 1 { n_amb += 1; }
                let mut best: Option<(f64, [f64; 40])> = None;
                for &i in &cands {
                    let ex = MlExtra { cusum_stat: l2.cusum.scores[i], bocpd_cp_prob: l2.bocpd.scores[i],
                                       ssa_resid_z: l2.ssa.scores[i], drag_resid_da: want[38], drag_resid_absmax_7d: want[39] };
                    let x = ml_input(&fv, &ex);
                    let e = (32..35).map(|j| rel(x[j], want[j])).fold(0.0, f64::max);
                    if best.as_ref().map_or(true, |b| e < b.0) { best = Some((e, x)); }
                }
                let x = best.unwrap().1;
                // L2 分數：數值與 stats 測試同一容差（SVD／去趨勢末位差異，非本模組範圍），以絕對誤差記錄
                for j in 32..35 {
                    let d = if x[j].is_nan() && want[j].is_nan() { 0.0 } else { (x[j] - want[j]).abs() };
                    let m = l2_abs.entry(FEATURE_NAMES[j]).or_insert((0.0, 0.0));
                    m.0 = m.0.max(d);
                    m.1 = m.1.max(rel(x[j], want[j]));
                }
                for (j, &name) in FEATURE_NAMES.iter().enumerate() {
                    if j >= 38 || (32..35).contains(&j) { continue; }
                    let e = rel(x[j], want[j]);
                    let g = worst.entry(group(name)).or_insert((0.0, 0, 0));
                    g.0 = g.0.max(e);
                    g.2 += 1;
                    if e != 0.0 {
                        g.1 += 1;
                        if g.1 <= 5 { eprintln!("{id} {t} {name}：Rust {:?} vs Python {:?}（相對 {e:e}）", x[j], want[j]); }
                    }
                }
            }
        }
        eprintln!("比對 {n_rows} 列（同 epoch 多候選 {n_amb} 列）");
        for (g, (e, nd, nt)) in &worst {
            eprintln!("  {g}：最大相對誤差 {e:e}，非逐位相同 {nd}／{nt}");
        }
        for (k, (d, r)) in &l2_abs {
            eprintln!("  L2 {k}：最大絕對誤差 {d:e}、最大相對誤差 {r:e}");
        }
        for (g, (e, _, _)) in &worst {
            assert!(*e <= 1e-12, "{g} 最大相對誤差 {e:e}");
        }
        for (k, (d, r)) in &l2_abs {
            // SSA：未去重窗（重複 epoch）下 SVD 末位差異放大，實測 1.8e-5，見 stats.rs ssa
            let tol = if *k == "ssa_resid_z" { 5e-5 } else { 1e-7 };
            assert!(*d <= tol || *r <= 1e-6, "L2 {k} 最大絕對誤差 {d:e}、相對 {r:e}");
        }
    }
}
