//! 樹模型推論：LightGBM（dump_model JSON）、sklearn HistGradientBoostingClassifier、sklearn IsolationForest。
//! 訓練留在 Python；模型由 scripts/maneuver_golden/export_models.py 匯出到 config/maneuver/models/*.json，
//! 每個檔附 verify（輸入矩陣＋Python 推論結果），單元測試逐筆比對。
//!
//! 缺值：JSON 以 null 表示 NaN，讀入後一律為 f64::NAN。

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

// ── LightGBM ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum LgbNode {
    Split { feature: usize, threshold: f64, default_left: bool, missing: LgbMissing, left: usize, right: usize },
    Leaf(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum LgbMissing {
    None,
    Zero,
    NaN,
}

#[derive(Debug, Clone)]
pub struct LightGbm {
    pub features: Vec<String>,
    pub threshold: f64,
    sigmoid: f64,
    trees: Vec<Vec<LgbNode>>,
}

impl LightGbm {
    pub fn from_json(v: &Value) -> Result<Self> {
        let features = v["features"].as_array().context("features")?
            .iter().map(|x| x.as_str().unwrap_or_default().to_string()).collect();
        let obj = v["objective"].as_str().unwrap_or("binary");
        if !obj.starts_with("binary") {
            bail!("只支援 binary 目標：{obj}");
        }
        let sigmoid = obj.split_whitespace().find_map(|t| t.strip_prefix("sigmoid:"))
            .and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let mut trees = Vec::new();
        for t in v["tree_info"].as_array().context("tree_info")? {
            let mut nodes = Vec::new();
            Self::flatten(&t["tree_structure"], &mut nodes)?;
            trees.push(nodes);
        }
        Ok(Self { features, threshold: f(&v["threshold"]), sigmoid, trees })
    }

    fn flatten(n: &Value, out: &mut Vec<LgbNode>) -> Result<usize> {
        let idx = out.len();
        if n.get("split_feature").is_none() {
            out.push(LgbNode::Leaf(f(&n["leaf_value"])));
            return Ok(idx);
        }
        if n["decision_type"].as_str() != Some("<=") {
            bail!("不支援的 decision_type：{}", n["decision_type"]);
        }
        let missing = match n["missing_type"].as_str() {
            Some("Zero") => LgbMissing::Zero,
            Some("NaN") => LgbMissing::NaN,
            _ => LgbMissing::None,
        };
        out.push(LgbNode::Leaf(0.0)); // 佔位，子樹展開後回填
        let left = Self::flatten(&n["left_child"], out)?;
        let right = Self::flatten(&n["right_child"], out)?;
        out[idx] = LgbNode::Split {
            feature: n["split_feature"].as_u64().context("split_feature")? as usize,
            threshold: f(&n["threshold"]),
            default_left: n["default_left"].as_bool().unwrap_or(true),
            missing, left, right,
        };
        Ok(idx)
    }

    /// LightGBM Tree::NumericalDecision 的同一規則。
    pub fn raw(&self, x: &[f64]) -> f64 {
        let mut s = 0.0;
        for t in &self.trees {
            let mut i = 0;
            loop {
                match &t[i] {
                    LgbNode::Leaf(v) => { s += v; break; }
                    LgbNode::Split { feature, threshold, default_left, missing, left, right } => {
                        let mut fv = x.get(*feature).copied().unwrap_or(f64::NAN);
                        if fv.is_nan() && *missing != LgbMissing::NaN {
                            fv = 0.0;
                        }
                        let is_missing = (*missing == LgbMissing::Zero && fv.abs() <= 1e-35)
                            || (*missing == LgbMissing::NaN && fv.is_nan());
                        i = if is_missing {
                            if *default_left { *left } else { *right }
                        } else if fv <= *threshold { *left } else { *right };
                    }
                }
            }
        }
        s
    }

    pub fn predict_proba(&self, x: &[f64]) -> f64 {
        sigmoid(self.sigmoid * self.raw(x))
    }
}

// ── sklearn HistGradientBoostingClassifier ──────────────────────────────────

#[derive(Debug, Clone)]
struct HgbTree {
    value: Vec<f64>,
    feature: Vec<usize>,
    threshold: Vec<f64>,
    missing_left: Vec<bool>,
    left: Vec<usize>,
    right: Vec<usize>,
    leaf: Vec<bool>,
}

#[derive(Debug, Clone)]
pub struct HistGb {
    pub n_features: usize,
    baseline: f64,
    trees: Vec<HgbTree>,
    /// 模型附帶的其他欄位（feats、thr、theta…；巢狀子模型如 fallback_no_bstar 以 HistGb 另取）
    pub meta: Value,
}

fn vec_f(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default()
}
fn vec_u(v: &Value) -> Vec<usize> {
    v.as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect()).unwrap_or_default()
}
fn vec_b(v: &Value) -> Vec<bool> {
    v.as_array().map(|a| a.iter().map(|x| x.as_u64().map(|u| u != 0).or(x.as_bool()).unwrap_or(false)).collect())
        .unwrap_or_default()
}

impl HistGb {
    pub fn from_json(v: &Value) -> Result<Self> {
        let trees = v["trees"].as_array().context("trees")?.iter().map(|t| HgbTree {
            value: vec_f(&t["value"]), feature: vec_u(&t["feature_idx"]), threshold: vec_f(&t["num_threshold"]),
            missing_left: vec_b(&t["missing_go_to_left"]), left: vec_u(&t["left"]), right: vec_u(&t["right"]),
            leaf: vec_b(&t["is_leaf"]),
        }).collect();
        Ok(Self {
            n_features: v["n_features"].as_u64().context("n_features")? as usize,
            baseline: f(&v["baseline"]), trees, meta: v.get("meta").cloned().unwrap_or(Value::Null),
        })
    }

    /// 巢狀子模型（例如 l3_* 的 fallback_no_bstar）
    pub fn sub_model(&self, key: &str) -> Result<HistGb> {
        Self::from_json(self.meta.get(key).ok_or_else(|| anyhow!("meta 無 {key}"))?)
    }

    pub fn raw(&self, x: &[f64]) -> f64 {
        let mut s = self.baseline;
        for t in &self.trees {
            let mut i = 0;
            while !t.leaf[i] {
                let fv = x.get(t.feature[i]).copied().unwrap_or(f64::NAN);
                i = if fv.is_nan() {
                    if t.missing_left[i] { t.left[i] } else { t.right[i] }
                } else if fv <= t.threshold[i] { t.left[i] } else { t.right[i] };
            }
            s += t.value[i];
        }
        s
    }

    pub fn predict_proba(&self, x: &[f64]) -> f64 {
        sigmoid(self.raw(x))
    }
}

// ── sklearn IsolationForest ─────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct IfTree {
    features: Vec<usize>,
    left: Vec<i64>,
    right: Vec<i64>,
    feature: Vec<i64>,
    threshold: Vec<f64>,
    path_len: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct IsolationForest {
    pub n_features: usize,
    c_max_samples: f64,
    pub offset: f64,
    trees: Vec<IfTree>,
    pub meta: Value,
}

fn vec_i(v: &Value) -> Vec<i64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_i64().unwrap_or(-1)).collect()).unwrap_or_default()
}

impl IsolationForest {
    pub fn from_json(v: &Value) -> Result<Self> {
        let trees = v["trees"].as_array().context("trees")?.iter().map(|t| IfTree {
            features: vec_u(&t["features"]), left: vec_i(&t["left"]), right: vec_i(&t["right"]),
            feature: vec_i(&t["feature"]), threshold: vec_f(&t["threshold"]), path_len: vec_f(&t["path_len"]),
        }).collect();
        Ok(Self {
            n_features: v["n_features"].as_u64().context("n_features")? as usize,
            c_max_samples: f(&v["c_max_samples"]), offset: f(&v["offset"]), trees,
            meta: v.get("meta").cloned().unwrap_or(Value::Null),
        })
    }

    /// sklearn score_samples：越小越異常。sklearn 的樹以 float32 比較，輸入先轉 f32。
    pub fn score_samples(&self, x: &[f64]) -> f64 {
        let x32: Vec<f64> = x.iter().map(|&v| v as f32 as f64).collect();
        let mut depth = 0.0;
        for t in &self.trees {
            let mut i = 0usize;
            while t.left[i] != -1 {
                let fv = x32[t.features[t.feature[i] as usize]];
                i = if fv <= t.threshold[i] { t.left[i] as usize } else { t.right[i] as usize };
            }
            depth += t.path_len[i];
        }
        let mean = depth / self.trees.len() as f64;
        -(2f64.powf(-mean / self.c_max_samples))
    }

    pub fn decision_function(&self, x: &[f64]) -> f64 {
        self.score_samples(x) - self.offset
    }
}

// ── 內嵌模型 ────────────────────────────────────────────────────────────────

macro_rules! model_json {
    ($name:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/config/maneuver/models/", $name, ".json"))
    };
}

pub fn embedded(name: &str) -> Option<&'static str> {
    Some(match name {
        "lgbm_meme" => model_json!("lgbm_meme"),
        "lgbm_meme_forecast" => model_json!("lgbm_meme_forecast"),
        "fusion_scorer" => model_json!("fusion_scorer"),
        "l3_starlink" => model_json!("l3_starlink"),
        "l3_altimetry" => model_json!("l3_altimetry"),
        "model2_iforest" => model_json!("model2_iforest"),
        _ => return None,
    })
}

pub fn load_value(name: &str) -> Result<Value> {
    let s = embedded(name).ok_or_else(|| anyhow!("無內嵌模型 {name}"))?;
    Ok(serde_json::from_str(s)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(v: &Value) -> Vec<Vec<f64>> {
        v["verify"]["X"].as_array().unwrap().iter().map(vec_f).collect()
    }

    fn check(name: &str, got: impl Fn(&[f64]) -> f64, key: &str, v: &Value, tol: f64) {
        let want = vec_f(&v["verify"][key]);
        let xs = rows(v);
        assert_eq!(xs.len(), want.len());
        let mut worst = 0f64;
        for (x, w) in xs.iter().zip(&want) {
            worst = worst.max((got(x) - w).abs());
        }
        assert!(worst <= tol, "{name}.{key}：最大差 {worst:e}（容許 {tol:e}）");
    }

    #[test]
    fn lightgbm_matches_python() {
        for name in ["lgbm_meme", "lgbm_meme_forecast"] {
            let v = load_value(name).unwrap();
            let m = LightGbm::from_json(&v).unwrap();
            check(name, |x| m.predict_proba(x), "proba", &v, 1e-12);
        }
    }

    #[test]
    fn hist_gb_matches_python() {
        for name in ["fusion_scorer", "l3_starlink", "l3_altimetry"] {
            let v = load_value(name).unwrap();
            let m = HistGb::from_json(&v).unwrap();
            check(name, |x| m.predict_proba(x), "proba", &v, 1e-12);
        }
        // 只有 l3_starlink 有缺 B* 時的備援子模型
        {
            let name = "l3_starlink";
            let v = load_value(name).unwrap();
            let fb_v = &v["meta"]["fallback_no_bstar"];
            let fb = HistGb::from_json(fb_v).unwrap();
            check(name, |x| fb.predict_proba(x), "proba", fb_v, 1e-12);
        }
    }

    #[test]
    fn iforest_matches_python() {
        let v = load_value("model2_iforest").unwrap();
        let m = IsolationForest::from_json(&v).unwrap();
        check("model2_iforest", |x| m.score_samples(x), "score_samples", &v, 1e-12);
        check("model2_iforest", |x| m.decision_function(x), "decision_function", &v, 1e-12);
    }
}
