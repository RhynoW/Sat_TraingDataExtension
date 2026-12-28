//! L3：連續融合評分器（maneuver_report_builder.compute_fusion_detection）。
//! 輸入為期間內「未去重」的 TLE（與 Python 相同）；5 通道（|CUSUM|、|BOCPD|、|SSA|、|MAD3σ|、|阻力殘差|/0.10）
//! → 每筆 ±24 小時窗內各通道 (最大, 平均, P90) 共 15 維 → HistGB 機率。

use super::drag::{drag_residual, SpaceWeather};
use super::events::FusionSeries;
use super::num::{np_sum, percentile};
use super::stats::run_all;
use super::tle::Tle;
use super::trees::HistGb;
use std::collections::HashMap;

const NS_H: i64 = 3_600_000_000_000;

/// numpy.nan_to_num
fn nan_to_num(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else if x == f64::INFINITY { f64::MAX } else if x == f64::NEG_INFINITY { f64::MIN } else { x }
}

/// 15 維融合特徵（每筆一列）
pub fn fusion_features(dd: &[Tle], sw: &SpaceWeather) -> Vec<[f64; 15]> {
    let sma: Vec<f64> = dd.iter().map(|t| t.sma_km).collect();
    let r = run_all(&sma);
    let mut drag = vec![0.0; dd.len()];
    if let Some(dr) = drag_residual(dd, sw) {
        // dict(zip(epoch, |殘差|))：重複 epoch 取最後一筆
        let m: HashMap<i64, f64> = dr.epoch_ns.iter().zip(&dr.resid).map(|(&t, &v)| (t, v.abs())).collect();
        for (i, t) in dd.iter().enumerate() {
            drag[i] = *m.get(&t.epoch_ns).unwrap_or(&0.0);
        }
    }
    let n = dd.len();
    let ch: Vec<[f64; 5]> = (0..n).map(|i| [
        nan_to_num(r.cusum.scores[i].abs()), nan_to_num(r.bocpd.scores[i].abs()), nan_to_num(r.ssa.scores[i].abs()),
        nan_to_num(r.mad3sig.scores[i].abs()), nan_to_num(drag[i] / 0.10),
    ]).collect();
    (0..n).map(|i| {
        let ti = dd[i].epoch_ns;
        let rows: Vec<usize> = (0..n).filter(|&k| (dd[k].epoch_ns - ti).abs() <= 24 * NS_H).collect();
        let mut f = [0.0; 15];
        for j in 0..5 {
            let col: Vec<f64> = rows.iter().map(|&k| ch[k][j]).collect();
            f[3 * j] = col.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            f[3 * j + 1] = np_sum(&col) / col.len() as f64;
            f[3 * j + 2] = percentile(&col, 90.0);
        }
        f
    }).collect()
}

/// compute_fusion_detection：少於 8 筆回傳 None
pub fn compute_fusion(dd: &[Tle], sw: &SpaceWeather, model: &HistGb, thr: f64) -> Option<FusionSeries> {
    if dd.len() < 8 { return None; }
    let feats = fusion_features(dd, sw);
    Some(FusionSeries {
        epoch_ns: dd.iter().map(|t| t.epoch_ns).collect(),
        fusion: feats.iter().map(|x| model.predict_proba(x)).collect(),
        thr: Some(thr),
    })
}

/// 內嵌的融合評分器與其門檻
pub fn fusion_model() -> anyhow::Result<(HistGb, f64)> {
    let v = super::trees::load_value("fusion_scorer")?;
    let thr = v["meta"]["thr"].as_f64().ok_or_else(|| anyhow::anyhow!("fusion_scorer 缺 meta.thr"))?;
    Ok((HistGb::from_json(&v)?, thr))
}

// ── ML 逐窗偵測（compute_ml_detection，models_meme LightGBM） ───────────────

/// numpy.linspace(start, stop, num).astype(int)
fn linspace_int(start: f64, stop: f64, num: usize) -> Vec<usize> {
    let step = (stop - start) / (num - 1) as f64;
    (0..num).map(|k| if k == num - 1 { stop } else { k as f64 * step + start } as usize).collect()
}

/// compute_ml_detection：dd 為期間內未去重 TLE；少於 8 筆或無評分點回傳 None
pub fn compute_ml(dd: &[Tle], f107: &super::tle::F107, sw: &SpaceWeather, model: &super::trees::LightGbm, thr: f64)
                  -> Option<super::report::MlResult> {
    use super::features::{compute_features, lookback_window, ml_input, MlExtra};
    use super::rules::DEFAULT_P2;
    const DRAG_EVENT_KM: f64 = 0.30;
    const R_E: f64 = 6378.137;
    let n = dd.len();
    if n < 8 { return None; }
    let sma: Vec<f64> = dd.iter().map(|t| t.sma_km).collect();
    let sr = run_all(&sma);
    // 阻力殘差序列（依 epoch 排序、可能有重複 epoch）與 7 日滾動 |殘差| 最大值（時間窗 (t−7D, t]）
    let dr: Option<(Vec<i64>, Vec<f64>, Vec<f64>)> = drag_residual(dd, sw).map(|d| {
        let am: Vec<f64> = (0..d.epoch_ns.len()).map(|i| {
            let lo = d.epoch_ns[i] - 7 * 24 * NS_H;
            (0..=i).filter(|&k| d.epoch_ns[k] > lo).map(|k| d.resid[k].abs()).filter(|v| !v.is_nan())
                .fold(f64::NAN, |m, v| if m.is_nan() || v > m { v } else { m })
        }).collect();
        (d.epoch_ns, d.resid, am)
    });
    let mut idxs: Vec<usize> = (1..n).collect();
    if idxs.len() > 220 {
        let must: Vec<bool> = match &dr {
            Some((ep, rs, _)) => {
                let m: HashMap<i64, f64> = ep.iter().zip(rs).map(|(&t, &v)| (t, v)).collect();
                dd.iter().map(|t| m.get(&t.epoch_ns).is_some_and(|v| v.abs() > DRAG_EVENT_KM)).collect()
            }
            None => std::iter::once(false).chain((1..n).map(|i| (sma[i] - sma[i - 1]).abs() > DEFAULT_P2.eval(sma[i] - R_E))).collect(),
        };
        let mut v = linspace_int(1.0, (n - 1) as f64, 220);
        v.extend((0..n).filter(|&i| must[i]));
        v.sort();
        v.dedup();
        idxs = v.into_iter().filter(|&i| i >= 1).collect();
    }
    // dr.loc[dr.index <= t].iloc[-1]：依序最後一筆
    let last_le = |ep: &[i64], v: &[f64], t: i64| -> f64 {
        let p = ep.partition_point(|&x| x <= t);
        if p == 0 { f64::NAN } else { v[p - 1] }
    };
    let mut out = super::report::MlResult { thr, ..Default::default() };
    for i in idxs {
        let t_from = dd[i].epoch_ns;
        let win = lookback_window(dd, t_from);
        let Some(fv) = compute_features(&win, t_from, f107.get(t_from)) else { continue };
        let (dr_i, dram_i) = match &dr {
            Some((ep, rs, am)) => (last_le(ep, rs, t_from), last_le(ep, am, t_from)),
            None => (f64::NAN, f64::NAN),
        };
        let x = ml_input(&fv, &MlExtra { cusum_stat: sr.cusum.scores[i], bocpd_cp_prob: sr.bocpd.scores[i],
                                          ssa_resid_z: sr.ssa.scores[i], drag_resid_da: dr_i, drag_resid_absmax_7d: dram_i });
        out.series.epoch_ns.push(t_from);
        out.prob.push(model.predict_proba(&x));
        out.da_km.push(sma[i] - sma[i - 1]);
        out.p2_thr.push(DEFAULT_P2.eval(sma[i] - R_E));
        out.drag_resid_da.push(dr_i);
    }
    if out.prob.is_empty() { return None; }
    let any_dr = out.drag_resid_da.iter().any(|v| !v.is_nan());
    out.series.flag = (0..out.prob.len()).map(|k| out.prob[k] >= thr && if any_dr {
        out.drag_resid_da[k].abs() > DRAG_EVENT_KM } else { out.da_km[k].abs() > out.p2_thr[k] }).collect();
    Some(out)
}

/// 內嵌的 ML 模型（lgbm_meme）與門檻
pub fn ml_model() -> anyhow::Result<(super::trees::LightGbm, f64)> {
    let v = super::trees::load_value("lgbm_meme")?;
    let thr = v["threshold"].as_f64().ok_or_else(|| anyhow::anyhow!("lgbm_meme 缺 threshold"))?;
    Ok((super::trees::LightGbm::from_json(&v)?, thr))
}

#[cfg(test)]
mod ml_tests {
    use super::*;
    use crate::maneuver::golden::{bools, case_ids, col, dir, f64s, i64s, load_case};
    use crate::maneuver::tle::{test_util::*, window};

    #[test]
    fn ml_matches_python() {
        let sw = SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap());
        let f107 = f107_ref();
        let (model, thr) = ml_model().unwrap();
        let (mut n_all, mut n_exact) = (0usize, 0usize);
        for id in case_ids() {
            let c = load_case(id);
            let (d0, d1) = dates(&c);
            let dd = window(&rows_from(&c["input"]["tle_window"]), d0, d1);
            let got = compute_ml(&dd, &f107, &sw, &model, thr);
            let g = &c["ml"]["rows"];
            if c["ml"].is_null() { assert!(got.is_none()); continue; }
            let got = got.unwrap();
            assert_eq!(got.thr, c["ml"]["thr"].as_f64().unwrap());
            assert_eq!(got.series.epoch_ns, i64s(col(g, "epoch_ns")), "{id} 評分點");
            assert_eq!(got.series.flag, bools(col(g, "flag")), "{id} flag");
            let want = f64s(col(g, "prob"));
            let w = (0..want.len()).map(|k| (got.prob[k] - want[k]).abs()).fold(0.0, f64::max);
            n_exact += (0..want.len()).filter(|&k| got.prob[k] == want[k]).count();
            n_all += want.len();
            eprintln!("{id}：{} 點，機率最大差 {w:e}", want.len());
        }
        eprintln!("全部 {n_all} 點、逐位相同 {n_exact}");
        assert!(n_exact * 100 >= n_all * 99, "逐位相同比例過低：{n_exact}/{n_all}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{case_ids, col, dir, f64s, i64s, load_case};
    use crate::maneuver::tle::{test_util::*, window};

    #[test]
    fn fusion_matches_python() {
        let sw = SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap());
        let (model, thr) = fusion_model().unwrap();
        let (mut n_all, mut n_exact, mut worst) = (0usize, 0usize, 0.0f64);
        for id in case_ids() {
            let c = load_case(id);
            let (d0, d1) = dates(&c);
            let dd = window(&rows_from(&c["input"]["tle_window"]), d0, d1);
            let got = compute_fusion(&dd, &sw, &model, thr);
            let g = &c["fusion"];
            if g.is_null() { assert!(got.is_none()); continue; }
            let got = got.unwrap();
            assert_eq!(got.epoch_ns, i64s(col(g, "epoch_ns")), "{id} epoch");
            assert_eq!(Some(g["attrs"]["thr"].as_f64().unwrap()), got.thr);
            let want = f64s(col(g, "fusion"));
            let mut w = 0.0f64;
            for i in 0..want.len() {
                let d = (got.fusion[i] - want[i]).abs();
                w = w.max(d);
                if d == 0.0 { n_exact += 1; }
                assert_eq!(got.fusion[i] >= thr, want[i] >= thr, "{id} 第 {i} 筆門檻判定不同（{} vs {}）", got.fusion[i], want[i]);
            }
            n_all += want.len();
            eprintln!("{id}：{} 筆，機率最大差 {w:e}", want.len());
            worst = worst.max(w);
        }
        eprintln!("全部 {n_all} 筆、逐位相同 {n_exact}，最大差 {worst:e}");
        // SSA 的 SVD（Python 走 LAPACK、Rust 為 Jacobi）末位差約 1e-9，偶爾落在樹分割點附近使機率跳一個葉值；
        // 門檻判定已逐筆要求相同，此處要求逐位相同 ≥ 99%（診斷：fusion_feature_diff，--ignored）
        assert!(n_exact * 100 >= n_all * 99, "逐位相同比例過低：{n_exact}/{n_all}");
    }
}

#[cfg(test)]
mod debug_tests {
    use super::*;
    use crate::maneuver::golden::{case_ids, dir, f64s, load_case};
    use crate::maneuver::tle::{test_util::*, window};

    #[test]
    #[ignore]
    fn fusion_feature_diff() {
        let sw = SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap());
        for id in case_ids() {
            let c = load_case(id);
            let (d0, d1) = dates(&c);
            let dd = window(&rows_from(&c["input"]["tle_window"]), d0, d1);
            let f = fusion_features(&dd, &sw);
            let calls = c["model_calls"]["hist_gb"].as_array().unwrap();
            let xs: Vec<Vec<f64>> = calls.iter().flat_map(|k| k["X"].as_array().unwrap().iter().map(f64s).collect::<Vec<_>>())
                .filter(|x| x.len() == 15).collect();
            if xs.len() != f.len() { eprintln!("{id}: X 列數 {} vs {}", xs.len(), f.len()); continue; }
            for i in 0..f.len() {
                for j in 0..15 {
                    let (a, b) = (f[i][j], xs[i][j]);
                    if (a - b).abs() > 1e-9 * b.abs().max(1.0) {
                        eprintln!("{id} 列 {i} 特徵 {j}：Rust {a} Python {b}");
                    }
                }
            }
        }
    }
}
