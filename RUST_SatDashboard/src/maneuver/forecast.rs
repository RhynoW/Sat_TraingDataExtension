//! ML forecast：未來 1 天內出現 ≥5 km 機動之機率（maneuver_app_2026December.py 18460–18486 行，
//! 工具頁 D 區「exp_ml_forecast」；模型 Orbital_Maneuver_V2/models_meme_forecast → lgbm_meme_forecast.json）。
//!
//! Python 現況（照實重現）：
//! - 外層條件 `len(df) >= 8`；df 為使用者所選期間 d0–d1 的「未去重」TLE（app load_tle 順序）。
//! - `t_from = df["epoch"].iloc[-1]`；`compute_features` 直接吃「整段 df」而非 7 日窗，
//!   故 n_tle_7d、da_std_7d／da_abs_*_7d、da_frac_neg_7d、bstar_mean 實際涵蓋整段期間（不是 7 日）。
//!   1／3／7 日回看仍以 closest_row 找點，與期間長短無關。
//! - F10.7：`f107.get(t_from 的 UTC 日期)`，查無為 NaN。
//! - cusum_stat／bocpd_cp_prob／ssa_resid_z：整段 df 的 `sd.run_all` 末點分數。
//! - drag_resid_da、drag_resid_absmax_7d：未提供 → `fv.get(k, nan)` 為 NaN（與 models_meme 偵測不同）。
//! - 40 欄與 models_meme 相同（feature_names.json 完全一致），沿用 `features::FEATURE_NAMES`／`ml_input`。
//! - 顯示值為機率本身（`f"{p:.1%}"`）；模型門檻（threshold.json）不參與頁面判定，僅一併提供。

use super::features::{compute_features, ml_input, MlExtra, FEATURE_NAMES};
use super::stats::{run_all, L2};
use super::tle::{Tle, F107};
use super::trees::LightGbm;

/// ML forecast 結果
#[derive(Debug, Clone)]
pub struct Forecast {
    /// 評估時刻（期間最後一筆 TLE 的 epoch，UTC 奈秒）
    pub t_from_ns: i64,
    /// 該日 F10.7（查無為 NaN）
    pub f107: f64,
    /// LightGBM 40 欄輸入（FEATURE_NAMES 欄序）
    pub x: [f64; 40],
    /// 未來 1 天內出現 ≥5 km 機動之機率
    pub prob: f64,
}

/// 內嵌的 forecast 模型（lgbm_meme_forecast）與其門檻（threshold.json，頁面不使用）
pub fn forecast_model() -> anyhow::Result<(LightGbm, f64)> {
    let v = super::trees::load_value("lgbm_meme_forecast")?;
    let thr = v["threshold"].as_f64().ok_or_else(|| anyhow::anyhow!("lgbm_meme_forecast 缺 threshold"))?;
    if let Some(f) = v["features"].as_array() {
        let names: Vec<&str> = f.iter().filter_map(|x| x.as_str()).collect();
        anyhow::ensure!(names == FEATURE_NAMES, "lgbm_meme_forecast 特徵欄序與 FEATURE_NAMES 不同");
    }
    Ok((LightGbm::from_json(&v)?, thr))
}

/// forecast 的 40 欄輸入（已算好整段 df 的 L2 時用）；不足 8 筆或無特徵時回 None。回傳 (t_from, F10.7, X)
pub fn forecast_input(df: &[Tle], f107: &F107, l2: &L2) -> Option<(i64, f64, [f64; 40])> {
    if df.len() < 8 { return None; }
    let t_from = df.last()?.epoch_ns;
    let f = f107.get(t_from);
    let fv = compute_features(df, t_from, f)?;
    let last = |s: &[f64]| s.last().copied().unwrap_or(f64::NAN);
    let ex = MlExtra {
        cusum_stat: last(&l2.cusum.scores),
        bocpd_cp_prob: last(&l2.bocpd.scores),
        ssa_resid_z: last(&l2.ssa.scores),
        drag_resid_da: f64::NAN,
        drag_resid_absmax_7d: f64::NAN,
    };
    Some((t_from, f, ml_input(&fv, &ex)))
}

/// ML forecast（df：期間內未去重 TLE，依 load_tle 順序）；不足 8 筆或特徵不可得時回 None
pub fn compute_forecast(df: &[Tle], f107: &F107, model: &LightGbm) -> Option<Forecast> {
    if df.len() < 8 { return None; }
    let sma: Vec<f64> = df.iter().map(|t| t.sma_km).collect();
    let l2 = run_all(&sma);
    let (t_from_ns, f107v, x) = forecast_input(df, f107, &l2)?;
    Some(Forecast { t_from_ns, f107: f107v, x, prob: model.predict_proba(&x) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{case_ids, dir, f64s, load_case};
    use crate::maneuver::tle::{test_util::*, window};
    use serde_json::Value;

    fn load(norad: u32) -> Value {
        let p = dir().join("forecast").join(format!("{norad}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!(
            "{}：{e}（先執行 py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden_forecast.py）", p.display()))).unwrap()
    }

    /// 13 顆樣本：t_from、F10.7、40 欄輸入與機率對照 Python（L2 三欄依 stats 容差，機率 ≤1e-9）
    #[test]
    fn forecast_matches_python() {
        let f107 = f107_ref();
        let (model, _thr) = forecast_model().unwrap();
        let (mut n, mut n_exact, mut n_feat_exact, mut worst_p, mut worst_l2) = (0usize, 0usize, 0usize, 0.0f64, 0.0f64);
        for id in case_ids() {
            let c = load_case(id);
            let g = load(id);
            let (d0, d1) = dates(&c);
            let df = window(&rows_from(&c["input"]["tle_window"]), d0, d1);
            assert_eq!(df.len() as u64, g["n_tle"].as_u64().unwrap(), "{id} n_tle");
            let got = compute_forecast(&df, &f107, &model);
            let w = &g["forecast"];
            if w.is_null() { assert!(got.is_none(), "{id}：Python 無 forecast"); continue; }
            let got = got.unwrap_or_else(|| panic!("{id}：Rust 無 forecast"));
            assert_eq!(got.t_from_ns, w["t_from_ns"].as_i64().unwrap(), "{id} t_from");
            let wf = w["f107"].as_f64().unwrap_or(f64::NAN);
            assert!(got.f107 == wf || (got.f107.is_nan() && wf.is_nan()), "{id} f107");
            let names: Vec<&str> = w["features"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            assert_eq!(names, FEATURE_NAMES, "{id} 欄序");
            let wx = f64s(&w["X"]);
            let mut all_exact = true;
            for j in 0..40 {
                let (a, b) = (got.x[j], wx[j]);
                if a == b || (a.is_nan() && b.is_nan()) { continue; }
                if (32..35).contains(&j) { worst_l2 = worst_l2.max((a - b).abs()); } else { all_exact = false; }
                // L2 三欄（32–34）：SVD／去趨勢末位差，同 stats 測試容差；其餘欄須逐位相同
                let tol = match FEATURE_NAMES[j] { "ssa_resid_z" => 5e-5, "cusum_stat" | "bocpd_cp_prob" => 1e-7, _ => 0.0 };
                assert!((a - b).abs() <= tol, "{id} {}：Rust {a:?} vs Python {b:?}", FEATURE_NAMES[j]);
            }
            let wp = w["prob"].as_f64().unwrap();
            let d = (got.prob - wp).abs();
            eprintln!("{id}：t_from {}、p = {:.6}（Python {:.6}），差 {d:e}{}", got.t_from_ns, got.prob, wp,
                      if all_exact { "，L2 以外 37 欄逐位相同" } else { "" });
            assert!(d <= 1e-9, "{id} 機率差 {d:e}");
            n += 1;
            n_exact += (d == 0.0) as usize;
            n_feat_exact += all_exact as usize;
            worst_p = worst_p.max(d);
        }
        eprintln!("forecast：{n} 顆，機率逐位相同 {n_exact}、L2 以外 37 欄逐位相同 {n_feat_exact}，L2 三欄最大絕對差 {worst_l2:e}，機率最大差 {worst_p:e}");
        assert!(n > 0);
    }

    #[test]
    fn short_window_is_none() {
        let f107 = f107_ref();
        let (model, _) = forecast_model().unwrap();
        let c = load_case(case_ids()[0]);
        let rows = rows_from(&c["input"]["tle_window"]);
        assert!(compute_forecast(&rows[..7], &f107, &model).is_none());
        assert!(compute_forecast(&rows[..8], &f107, &model).is_some());
    }
}
