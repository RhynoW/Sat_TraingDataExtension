//! 統一路由摘要（orbit_anomaly_detector.OrbitAnomalyDetector.detect；工具頁「🧭 系統偵測邏輯說明」卡片）。
//!
//! **時間窗**：detect() 不用使用者的 d0／d1，而是該 NORAD 在 raw_tle_archive 的**全部歷史**
//! （`sma_km IS NOT NULL`，依 epoch 排序、不去重），工具頁以 `@st.cache_data` 依 NORAD 快取。
//! 因此末筆根數（軌域、高度、偏心率）、再入守門、L2 事件數、融合旗標、Model 2 異常數都是全歷史的結果，
//! 與同頁其他區塊（期間內）不同。Python 的 SQL 原本只 `ORDER BY epoch_utc`（重複 epoch 順序不定），
//! 2026-12-28 已改為與 load_tle 相同的 `epoch_utc, line1 NULLS LAST, line2 NULLS LAST, sma_km`；
//! Rust 端以 `tle::load_tle` 取全歷史再交給 [`prepare_history`] 即可得到相同列序。
//!
//! 路由（[`route`] 為純函式，輸入皆為已算好的數值）：
//! - 再入（is_reentry_decay）→ `NRLMSIS/reentry-guard`，判定「自然再入衰減（非機動）」
//! - 名稱以 STARLINK 開頭且軌域為 LEO／MEO → Model 1 + 融合評分器，判定「融合旗標 N 次」
//! - 其餘 → Model 2 + NRLMSIS 殘差，判定「Model 2 異常 N 次」（Model 2 由 model2.rs 計算後以數字傳入）
//!
//! 融合旗標（[`fusion_flags`]）與 l3::compute_fusion 同算法，但阻力殘差的輸入只有 epoch／sma／ecc
//! （detect 的 SQL 不取 line1／line2）→ 一律單點密度、星下點 (0, 0)，與期間內融合序列數值不同。

use super::drag::{drag_residual, is_reentry_decay, SpaceWeather};
use super::features::py_round;
use super::num::{np_sum, percentile};
use super::rules::classify_orbit;
use super::stats::{run_all, L2};
use super::tle::{Tle, R_E};
use super::trees::HistGb;
use serde::Serialize;
use std::collections::HashMap;

const NS_H: i64 = 3_600_000_000_000;

/// L2 統計層各偵測器事件數（全歷史）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct L2Counts {
    pub cusum: usize,
    pub bocpd: usize,
    pub ssa: usize,
    pub mad3sig: usize,
}

impl L2Counts {
    pub fn from_l2(l2: &L2) -> Self {
        Self { cusum: l2.cusum.events.len(), bocpd: l2.bocpd.events.len(), ssa: l2.ssa.events.len(),
               mad3sig: l2.mad3sig.events.len() }
    }
}

/// [`route`] 的輸入（皆為全歷史上已算好的值）
#[derive(Debug, Clone)]
pub struct RoutingInput<'a> {
    pub norad: u32,
    /// 原始名稱（registry 的 sat_name，否則全歷史最後一筆 object_name；None 時 Python 為字串 "None"）
    pub raw_name: &'a str,
    pub n_tle: usize,
    pub last_sma_km: f64,
    pub last_ecc: f64,
    pub last_inc_deg: f64,
    pub reentry: bool,
    pub l2: L2Counts,
    /// 融合評分器（旗標數, 最大機率）；模型不可得或少於 8 筆為 None
    pub fusion: Option<(usize, f64)>,
    /// Model 2 異常數；模型不可得、少於 6 筆或失敗為 None
    pub model2_anomalies: Option<usize>,
}

/// detect() 的 status == "ok" 時各欄（鍵名同 Python）
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoutingDetail {
    pub name: String,
    pub orbit_class: &'static str,
    pub domain: &'static str,
    pub n_tle: usize,
    /// round(a − RE, 1)
    pub alt_km: f64,
    /// round(e, 4)
    pub ecc: f64,
    pub reentry: bool,
    pub routed_primary: &'static str,
    pub verdict: String,
    pub layer2_statistical_events: L2Counts,
    pub fusion_flags: Option<usize>,
    /// round(max_prob, 3)
    pub fusion_max_prob: Option<f64>,
    pub model2_anomalies: Option<usize>,
}

/// detect() 回傳值：status 為 "ok" 或 "insufficient_data"（少於 5 筆）
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoutingSummary {
    pub norad_id: u32,
    pub status: &'static str,
    #[serde(flatten)]
    pub detail: Option<RoutingDetail>,
}

pub const PRIMARY_REENTRY: &str = "NRLMSIS/reentry-guard";
pub const PRIMARY_MODEL1: &str = "Model 1 (LightGBM) + 融合評分器";
pub const PRIMARY_MODEL2: &str = "Model 2 (IsolationForest) + NRLMSIS 殘差";

/// 名稱清理：`str(x).strip().lstrip("0 ").strip()`（去掉 TLE 第 0 行的 "0 " 前綴）
pub fn clean_name(raw: &str) -> String {
    raw.trim().trim_start_matches(['0', ' ']).trim().to_string()
}

/// 工具頁卡片顯示的主判簡稱：`routed_primary.split("(")[0].split("+")[0].strip()`
pub fn primary_short(primary: &str) -> &str {
    primary.split('(').next().unwrap_or("").split('+').next().unwrap_or("").trim()
}

/// 路由與判定（純函式）
pub fn route(inp: &RoutingInput) -> RoutingSummary {
    if inp.n_tle < 5 {
        return RoutingSummary { norad_id: inp.norad, status: "insufficient_data", detail: None };
    }
    let name = clean_name(inp.raw_name);
    let orbit = classify_orbit(inp.last_sma_km, inp.last_ecc);
    let is_star = name.to_uppercase().starts_with("STARLINK");
    let (primary, verdict) = if inp.reentry {
        (PRIMARY_REENTRY, "自然再入衰減（非機動）".to_string())
    } else if is_star && matches!(orbit, "LEO" | "MEO") {
        (PRIMARY_MODEL1, format!("融合旗標 {} 次", inp.fusion.map_or("NA".to_string(), |f| f.0.to_string())))
    } else {
        (PRIMARY_MODEL2, format!("Model 2 異常 {} 次", inp.model2_anomalies.map_or("NA".to_string(), |m| m.to_string())))
    };
    RoutingSummary {
        norad_id: inp.norad,
        status: "ok",
        detail: Some(RoutingDetail {
            name,
            orbit_class: orbit,
            domain: if is_star { "Starlink" } else { "non-Starlink" },
            n_tle: inp.n_tle,
            alt_km: py_round(inp.last_sma_km - R_E, 1),
            ecc: py_round(inp.last_ecc, 4),
            reentry: inp.reentry,
            routed_primary: primary,
            verdict,
            layer2_statistical_events: inp.l2,
            fusion_flags: inp.fusion.map(|f| f.0),
            fusion_max_prob: inp.fusion.map(|f| py_round(f.1, 3)),
            model2_anomalies: inp.model2_anomalies,
        }),
    }
}

// ── 由全歷史 TLE 算出路由輸入 ───────────────────────────────────────────────

/// detect() 的 df：去掉 sma_km 為 NaN（SQL `sma_km IS NOT NULL`）的列、保留原順序；
/// 並去掉 line1／line2（detect 的 SQL 不取，阻力殘差因而走單點密度）
pub fn prepare_history(rows: &[Tle]) -> Vec<Tle> {
    rows.iter().filter(|t| !t.sma_km.is_nan())
        .map(|t| Tle { line1: None, line2: None, ..t.clone() }).collect()
}

/// numpy.nan_to_num
fn nan_to_num(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else if x == f64::INFINITY { f64::MAX } else if x == f64::NEG_INFINITY { f64::MIN } else { x }
}

/// _fusion_flags 的逐筆融合機率（df 為 [`prepare_history`] 結果；少於 8 筆回 None）。
/// 各筆 ±24 小時窗：epoch 遞增時窗為連續區段（以二分搜尋取），否則逐筆掃描；兩者列順序相同，加總逐位一致。
pub fn fusion_proba(df: &[Tle], l2: &L2, sw: &SpaceWeather, model: &HistGb) -> Option<Vec<f64>> {
    let n = df.len();
    if n < 8 { return None; }
    let mut drag = vec![0.0; n];
    if let Some(dr) = drag_residual(df, sw) {
        // dict(zip(epoch, |殘差|))：重複 epoch 取最後一筆；查無為 0
        let m: HashMap<i64, f64> = dr.epoch_ns.iter().zip(&dr.resid).map(|(&t, &v)| (t, v.abs())).collect();
        for (i, t) in df.iter().enumerate() {
            drag[i] = *m.get(&t.epoch_ns).unwrap_or(&0.0);
        }
    }
    let ch: Vec<[f64; 5]> = (0..n).map(|i| [
        nan_to_num(l2.cusum.scores[i].abs()), nan_to_num(l2.bocpd.scores[i].abs()), nan_to_num(l2.ssa.scores[i].abs()),
        nan_to_num(l2.mad3sig.scores[i].abs()), nan_to_num(drag[i] / 0.10),
    ]).collect();
    let ep: Vec<i64> = df.iter().map(|t| t.epoch_ns).collect();
    let sorted = ep.windows(2).all(|w| w[0] <= w[1]);
    let mut out = Vec::with_capacity(n);
    let mut col = Vec::new();
    for i in 0..n {
        let ti = ep[i];
        let rows: Vec<usize> = if sorted {
            let lo = ep.partition_point(|&t| t < ti - 24 * NS_H);
            let hi = ep.partition_point(|&t| t <= ti + 24 * NS_H);
            (lo..hi).collect()
        } else {
            (0..n).filter(|&k| (ep[k] - ti).abs() <= 24 * NS_H).collect()
        };
        let mut f = [0.0; 15];
        for j in 0..5 {
            col.clear();
            col.extend(rows.iter().map(|&k| ch[k][j]));
            f[3 * j] = col.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            f[3 * j + 1] = np_sum(&col) / col.len() as f64;
            f[3 * j + 2] = percentile(&col, 90.0);
        }
        out.push(model.predict_proba(&f));
    }
    Some(out)
}

/// _fusion_flags：(機率 ≥ thr 的筆數, 最大機率)
pub fn fusion_flags(df: &[Tle], l2: &L2, sw: &SpaceWeather, model: &HistGb, thr: f64) -> Option<(usize, f64)> {
    let p = fusion_proba(df, l2, sw, model)?;
    let mx = p.iter().cloned().fold(f64::NEG_INFINITY, |m, v| if m.is_nan() || v.is_nan() { f64::NAN } else { m.max(v) });
    Some((p.iter().filter(|&&v| v >= thr).count(), mx))
}

/// 由全歷史 TLE 算出 [`RoutingInput`]（Model 2 異常數由呼叫端提供）。
/// `hist` 須為 [`prepare_history`] 的結果；`fusion` 為 (模型, 門檻)，None 表示模型不可得。
pub fn routing_input<'a>(norad: u32, raw_name: &'a str, hist: &[Tle], sw: &SpaceWeather,
                         fusion: Option<(&HistGb, f64)>, model2_anomalies: Option<usize>) -> RoutingInput<'a> {
    let n = hist.len();
    let mut inp = RoutingInput {
        norad, raw_name, n_tle: n, last_sma_km: f64::NAN, last_ecc: f64::NAN, last_inc_deg: f64::NAN,
        reentry: false, l2: L2Counts::default(), fusion: None, model2_anomalies,
    };
    if n < 5 { return inp; }
    let last = &hist[n - 1];
    inp.last_sma_km = last.sma_km;
    inp.last_ecc = last.ecc;
    inp.last_inc_deg = last.inc_deg;
    inp.reentry = is_reentry_decay(hist);
    let sma: Vec<f64> = hist.iter().map(|t| t.sma_km).collect();
    let l2 = run_all(&sma);
    inp.l2 = L2Counts::from_l2(&l2);
    inp.fusion = fusion.and_then(|(m, thr)| fusion_flags(hist, &l2, sw, m, thr));
    inp
}

/// detect() 全流程：`rows` 為該 NORAD 全部歷史（tle::load_tle），`raw_name` 為 registry 名稱或末筆 object_name
pub fn detect(norad: u32, raw_name: &str, rows: &[Tle], sw: &SpaceWeather,
              fusion: Option<(&HistGb, f64)>, model2_anomalies: Option<usize>) -> RoutingSummary {
    let hist = prepare_history(rows);
    route(&routing_input(norad, raw_name, &hist, sw, fusion, model2_anomalies))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{case_ids, dir, f64s, load_case};
    use crate::maneuver::l3::fusion_model;
    use crate::maneuver::tle::test_util::*;
    use serde_json::Value;

    fn load(norad: u32) -> Value {
        let p = dir().join("routing").join(format!("{norad}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!(
            "{}：{e}（先執行 py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden_forecast.py）", p.display()))).unwrap()
    }

    fn sw_ref() -> SpaceWeather {
        SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap())
    }

    fn opt_usize(v: &Value) -> Option<usize> { v.as_u64().map(|x| x as usize) }

    /// 13 顆樣本（以 case 的期間 TLE 代替全歷史）：各路由輸入與 detect() 輸出逐欄相同（字串逐字、數字逐位）
    #[test]
    fn routing_matches_python() {
        let sw = sw_ref();
        let (fm, fthr) = fusion_model().unwrap();
        let (mut n_cases, mut n_proba, mut n_proba_exact, mut worst) = (0usize, 0usize, 0usize, 0.0f64);
        for id in case_ids() {
            let c = load_case(id);
            let g = load(id);
            let gi = &g["inputs"];
            let rows = rows_from(&c["input"]["tle_window"]);
            let raw = gi["raw_name"].as_str().unwrap();
            let m2 = opt_usize(&gi["model2_anomalies"]);
            let hist = prepare_history(&rows);
            let inp = routing_input(id, raw, &hist, &sw, Some((&fm, fthr)), m2);
            assert_eq!(inp.n_tle as u64, gi["n_tle"].as_u64().unwrap(), "{id} n_tle");
            if inp.n_tle >= 5 {
                assert_eq!(inp.last_sma_km, gi["last_sma_km"].as_f64().unwrap(), "{id} sma");
                assert_eq!(inp.last_ecc, gi["last_ecc"].as_f64().unwrap(), "{id} ecc");
                assert_eq!(inp.last_inc_deg, gi["last_inc_deg"].as_f64().unwrap(), "{id} inc");
                assert_eq!(classify_orbit(inp.last_sma_km, inp.last_ecc), gi["orbit_class"].as_str().unwrap(), "{id} 軌域");
                assert_eq!(inp.reentry, gi["reentry"].as_bool().unwrap(), "{id} reentry");
                let ev = &gi["l2_events"];
                let want = L2Counts {
                    cusum: ev["cusum"].as_array().unwrap().len(), bocpd: ev["bocpd"].as_array().unwrap().len(),
                    ssa: ev["ssa"].as_array().unwrap().len(), mad3sig: ev["mad3sig"].as_array().unwrap().len(),
                };
                assert_eq!(inp.l2, want, "{id} L2 事件數");
                // 融合機率序列（診斷）與旗標
                let gf = &gi["fusion"];
                if gf.is_null() {
                    assert!(inp.fusion.is_none(), "{id}：Python 無融合");
                } else {
                    let sma: Vec<f64> = hist.iter().map(|t| t.sma_km).collect();
                    let p = fusion_proba(&hist, &run_all(&sma), &sw, &fm).unwrap();
                    let wp = f64s(&gf["proba"]);
                    assert_eq!(p.len(), wp.len(), "{id} 融合筆數");
                    for k in 0..p.len() {
                        let d = (p[k] - wp[k]).abs();
                        worst = worst.max(d);
                        n_proba_exact += (d == 0.0) as usize;
                        assert_eq!(p[k] >= fthr, wp[k] >= fthr, "{id} 第 {k} 筆融合門檻判定不同（{} vs {}）", p[k], wp[k]);
                    }
                    n_proba += p.len();
                    let (nf, mx) = inp.fusion.unwrap();
                    assert_eq!(nf as u64, gf["flags"].as_u64().unwrap(), "{id} 融合旗標數");
                    let wmx = gf["max_prob"].as_f64().unwrap();
                    assert!((mx - wmx).abs() <= 1e-9, "{id} 融合最大機率 {mx} vs {wmx}");
                }
            }
            // 純函式輸出與 detect() 逐欄相同
            let got = serde_json::to_value(route(&inp)).unwrap();
            let want = &g["output"];
            let gobj = got.as_object().unwrap();
            let wobj = want.as_object().unwrap();
            let mut gk: Vec<&String> = gobj.keys().collect();
            let mut wk: Vec<&String> = wobj.keys().collect();
            gk.sort();
            wk.sort();
            assert_eq!(gk, wk, "{id} 輸出鍵");
            for (k, wv) in wobj {
                assert_eq!(&gobj[k], wv, "{id} 輸出 {k}");
            }
            let d = route(&inp).detail.unwrap();
            eprintln!("{id}：{} · {} → {}（{}）｜{}", d.orbit_class, d.domain, d.routed_primary,
                      primary_short(d.routed_primary), d.verdict);
            n_cases += 1;
        }
        eprintln!("routing：{n_cases} 顆輸出完全相同；融合機率 {n_proba} 筆、逐位相同 {n_proba_exact}，最大差 {worst:e}");
        assert!(n_proba_exact * 100 >= n_proba * 99, "融合機率逐位相同比例過低：{n_proba_exact}/{n_proba}");
    }

    fn base_input(name: &str) -> RoutingInput<'_> {
        RoutingInput { norad: 1, raw_name: name, n_tle: 10, last_sma_km: 6878.137, last_ecc: 0.001, last_inc_deg: 53.0,
                       reentry: false, l2: L2Counts::default(), fusion: Some((3, 0.81249)), model2_anomalies: None }
    }

    /// 合成情境：再入、NA、資料不足、名稱清理、軌域條件
    #[test]
    fn routing_branches() {
        let mut i = base_input("0 STARLINK-1234");
        let d = route(&i).detail.unwrap();
        assert_eq!((d.name.as_str(), d.domain, d.routed_primary, d.verdict.as_str()),
                   ("STARLINK-1234", "Starlink", PRIMARY_MODEL1, "融合旗標 3 次"));
        assert_eq!(d.fusion_max_prob, Some(0.812));
        assert_eq!(d.alt_km, 500.0);
        i.fusion = None;
        assert_eq!(route(&i).detail.unwrap().verdict, "融合旗標 NA 次");
        i.reentry = true;
        let d = route(&i).detail.unwrap();
        assert_eq!((d.routed_primary, d.verdict.as_str()), (PRIMARY_REENTRY, "自然再入衰減（非機動）"));
        // Starlink 但 GEO → Model 2
        let mut i = base_input("starlink-x");
        i.last_sma_km = 42_164.0;
        let d = route(&i).detail.unwrap();
        assert_eq!((d.orbit_class, d.routed_primary, d.verdict.as_str()), ("GEO", PRIMARY_MODEL2, "Model 2 異常 NA 次"));
        i.model2_anomalies = Some(0);
        assert_eq!(route(&i).detail.unwrap().verdict, "Model 2 異常 0 次");
        // 資料不足
        i.n_tle = 4;
        let s = route(&i);
        assert_eq!((s.status, s.detail.is_none()), ("insufficient_data", true));
        assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"norad_id":1,"status":"insufficient_data"}"#);
        // 名稱清理與主判簡稱
        assert_eq!(clean_name("  00 0SAT 0 "), "SAT 0");
        assert_eq!(primary_short(PRIMARY_MODEL1), "Model 1");
        assert_eq!(primary_short(PRIMARY_REENTRY), "NRLMSIS/reentry-guard");
    }
}
