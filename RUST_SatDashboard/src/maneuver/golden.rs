//! 測試用：讀取 Python 比對基準（testdata/maneuver/，由 scripts/maneuver_golden/export_golden.py 產生）。
//! 時間欄為 UTC 奈秒整數（欄名 *_ns），NaN 為 null。

use serde_json::Value;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata").join("maneuver")
}

/// 已匯出的樣本 NORAD（依檔名排序）
pub fn case_ids() -> Vec<u32> {
    let mut v: Vec<u32> = std::fs::read_dir(dir().join("cases"))
        .map(|rd| rd.filter_map(|e| e.ok()?.path().file_stem()?.to_str()?.parse().ok()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

pub fn load_case(norad: u32) -> Value {
    let p = dir().join("cases").join(format!("{norad}.json"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
        .unwrap()
}

pub fn f64s(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}

pub fn i64s(v: &Value) -> Vec<i64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_i64().unwrap_or(i64::MIN)).collect()).unwrap_or_default()
}

pub fn bools(v: &Value) -> Vec<bool> {
    v.as_array().map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_default()
}

/// DataFrame 匯出格式 {"columns": {name: [...]}, "attrs": {...}} 的某欄
pub fn col<'a>(df: &'a Value, name: &str) -> &'a Value {
    &df["columns"][name]
}

/// 浮點比對：兩者皆 NaN 視為相等；回傳最大絕對誤差
pub fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len(), "長度不同");
    a.iter().zip(b).map(|(x, y)| if x.is_nan() && y.is_nan() { 0.0 } else { (x - y).abs() })
        .fold(0.0, |m, d| if d.is_nan() { f64::INFINITY } else { m.max(d) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::trees::{load_value, HistGb, LightGbm};

    /// 各樣本實際的 ML（lgbm_meme）與融合評分器（fusion_scorer）輸入特徵 → Rust 推論與 Python 相同
    #[test]
    fn model_calls_on_real_features() {
        let ids = case_ids();
        assert!(!ids.is_empty(), "尚未匯出比對基準：py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden.py");
        let lgb = LightGbm::from_json(&load_value("lgbm_meme").unwrap()).unwrap();
        let hgb = HistGb::from_json(&load_value("fusion_scorer").unwrap()).unwrap();
        let (mut n_lgb, mut n_hgb) = (0, 0);
        for id in ids {
            let c = load_case(id);
            for (kind, calls) in c["model_calls"].as_object().unwrap() {
                for call in calls.as_array().unwrap() {
                    let want = f64s(&call["proba"]);
                    for (x, w) in call["X"].as_array().unwrap().iter().zip(&want) {
                        let x = f64s(x);
                        let got = if kind == "lightgbm" { n_lgb += 1; lgb.predict_proba(&x) }
                                  else { n_hgb += 1; hgb.predict_proba(&x) };
                        assert!((got - w).abs() <= 1e-12, "{id} {kind}：{got} vs {w}");
                    }
                }
            }
        }
        eprintln!("真實特徵比對：LightGBM {n_lgb} 筆、HistGB {n_hgb} 筆");
    }
}
