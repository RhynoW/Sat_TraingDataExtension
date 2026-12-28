//! Model 2：regime-agnostic 無監督異常偵測（物理殘差＋IsolationForest）。
//! 對照 ml_model2_anomaly.physical_residuals 與 maneuver_app_2026December.compute_model2_detection。
//!
//! 物理殘差通道（固定物理地板正規化）：
//!   z_drag  = NRLMSIS 阻力殘差 Δa / 0.10 km
//!   z_di    = Δinclination / 0.005 deg
//!   z_de    = Δecc / 2e-4
//!   z_draan = J2 修正後 ΔRAAN 殘差 / 0.03 deg
//! 異常 = IsolationForest.predict(clip(nan_to_num(X), -200, 200)) == -1（decision_function < 0）。

use super::drag::{drag_residual, SpaceWeather};
use super::tle::Tle;
use super::trees::{load_value, IsolationForest};
use anyhow::{Context, Result};

const RE: f64 = 6378.137;
const MU: f64 = 398_600.4418;
const J2: f64 = 1.082_63e-3;
pub const CHANNELS: [&str; 4] = ["z_drag", "z_di", "z_de", "z_draan"];
const FLOOR_DRAG: f64 = 0.10;
const FLOOR_DI: f64 = 0.005;
const FLOOR_DE: f64 = 2e-4;
const FLOOR_DRAAN: f64 = 0.03;
/// compute_model2_detection：期間內至少幾筆 TLE
pub const MIN_TLE: usize = 8;

/// 逐轉換物理殘差（長度 = TLE 數 − 1；epoch 為轉換終點）
#[derive(Debug, Clone, Default)]
pub struct PhysicalResiduals {
    pub epoch_ns: Vec<i64>,
    pub z_drag: Vec<f64>,
    pub z_di: Vec<f64>,
    pub z_de: Vec<f64>,
    pub z_draan: Vec<f64>,
}

impl PhysicalResiduals {
    pub fn channel(&self, name: &str) -> Option<&[f64]> {
        Some(match name {
            "z_drag" => &self.z_drag,
            "z_di" => &self.z_di,
            "z_de" => &self.z_de,
            "z_draan" => &self.z_draan,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Model2Result {
    pub epoch_ns: Vec<i64>,
    pub z_drag: Vec<f64>,
    pub z_di: Vec<f64>,
    pub z_de: Vec<f64>,
    pub z_draan: Vec<f64>,
    /// IsolationForest decision_function（< 0 為異常）
    pub decision: Vec<f64>,
    pub anomaly: Vec<bool>,
}

/// Model 2 模型：IsolationForest＋輸入通道順序（模型 JSON meta.channels）
#[derive(Debug, Clone)]
pub struct Model2 {
    pub iforest: IsolationForest,
    pub channels: Vec<String>,
}

/// 內嵌的 model2_iforest（scripts/maneuver_golden/export_models.py 匯出自 models_meme_anomaly/model2.pkl）
pub fn model2_model() -> Result<Model2> {
    let v = load_value("model2_iforest")?;
    let iforest = IsolationForest::from_json(&v)?;
    let channels: Vec<String> = v["meta"]["channels"].as_array().context("meta.channels")?
        .iter().map(|c| c.as_str().unwrap_or_default().to_string()).collect();
    anyhow::ensure!(channels.len() == iforest.n_features, "channels 數與模型特徵數不符");
    for c in &channels {
        anyhow::ensure!(CHANNELS.contains(&c.as_str()), "未知通道 {c}");
    }
    Ok(Model2 { iforest, channels })
}

/// Python `(a2 - a1) % 360`，>180 再減 360
fn ang(a1: f64, a2: f64) -> f64 {
    let d = (a2 - a1).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// _j2_raan：J2 長期 RAAN 漂移（度）。運算順序同 numpy：
/// degrees(-1.5 * n * J2 * (RE / p) ** 2 * cos(i)) * dt_s；a ** 3 為 pow、** 2 為平方
fn j2_raan(a: f64, e: f64, i_deg: f64, dt_s: f64) -> f64 {
    let i = i_deg.to_radians();
    let n = (MU / a.powf(3.0)).sqrt();
    let p = a * (1.0 - e * e);
    let q = RE / p;
    (-1.5 * n * J2 * (q * q) * i.cos()).to_degrees() * dt_s
}

/// physical_residuals：依 epoch 穩定排序；少於 5 筆或阻力殘差不可得 → None（Python 回傳空表）
pub fn physical_residuals(df: &[Tle], sw: &SpaceWeather) -> Option<PhysicalResiduals> {
    let mut d = df.to_vec();
    d.sort_by_key(|t| t.epoch_ns); // 穩定排序，同 Python kind="stable"
    if d.len() < 5 { return None; }
    let dr = drag_residual(&d, sw)?;
    let m = d.len() - 1;
    let mut out = PhysicalResiduals {
        epoch_ns: dr.epoch_ns.clone(),
        z_drag: dr.resid.iter().map(|v| v / FLOOR_DRAG).collect(),
        ..Default::default()
    };
    for k in 0..m {
        let (t0, t1) = (&d[k], &d[k + 1]);
        let dt_s = (t1.epoch_ns - t0.epoch_ns) as f64 / 1e9;
        out.z_di.push((t1.inc_deg - t0.inc_deg) / FLOOR_DI);
        out.z_de.push((t1.ecc - t0.ecc) / FLOOR_DE);
        let draan = ang(t0.raan_deg, t1.raan_deg) - j2_raan(t0.sma_km, t0.ecc, t0.inc_deg, dt_s);
        out.z_draan.push(draan / FLOOR_DRAAN);
    }
    Some(out)
}

/// np.clip(np.nan_to_num(x), -200, 200)
fn clip_input(v: f64) -> f64 {
    let v = if v.is_nan() { 0.0 } else if v == f64::INFINITY { f64::MAX } else if v == f64::NEG_INFINITY { f64::MIN } else { v };
    v.clamp(-200.0, 200.0)
}

/// compute_model2_detection（期間篩選後的未去重 TLE）：少於 8 筆或殘差不可得 → None
pub fn compute_model2(dd_window: &[Tle], sw: &SpaceWeather, model: &Model2) -> Option<Model2Result> {
    if dd_window.len() < MIN_TLE { return None; }
    score(physical_residuals(dd_window, sw)?, model)
}

/// 統一路由（orbit_anomaly_detector._model2_flags）：全歷史、≥6 筆即計算，回傳異常數
pub fn count_anomalies(df: &[Tle], sw: &SpaceWeather, model: &Model2) -> Option<usize> {
    if df.len() < 6 { return None; }
    score(physical_residuals(df, sw)?, model).map(|r| r.anomaly.iter().filter(|&&b| b).count())
}

/// 物理殘差 → Isolation Forest 判定
pub fn score(r: PhysicalResiduals, model: &Model2) -> Option<Model2Result> {
    if r.epoch_ns.is_empty() { return None; }
    let cols: Vec<&[f64]> = model.channels.iter().map(|c| r.channel(c).expect("通道已於載入時驗證")).collect();
    let n = r.epoch_ns.len();
    let mut decision = Vec::with_capacity(n);
    let mut anomaly = Vec::with_capacity(n);
    let mut x = vec![0.0; cols.len()];
    for i in 0..n {
        for (j, c) in cols.iter().enumerate() { x[j] = clip_input(c[i]); }
        let s = model.iforest.decision_function(&x);
        decision.push(s);
        anomaly.push(s < 0.0); // sklearn predict：decision_function < 0 → -1
    }
    Some(Model2Result {
        epoch_ns: r.epoch_ns, z_drag: r.z_drag, z_di: r.z_di, z_de: r.z_de, z_draan: r.z_draan, decision, anomaly,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{bools, dir, f64s, i64s, load_case};
    use crate::maneuver::tle::test_util::rows_from;
    use serde_json::Value;

    fn sw_ref() -> SpaceWeather {
        SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap())
    }

    fn model2_ids() -> Vec<u32> {
        let mut v: Vec<u32> = std::fs::read_dir(dir().join("model2"))
            .map(|rd| rd.filter_map(|e| e.ok()?.path().file_stem()?.to_str()?.parse().ok()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn model_loads_with_channels() {
        let m = model2_model().unwrap();
        assert_eq!(m.channels, CHANNELS.map(String::from).to_vec());
        assert_eq!(m.iforest.n_features, 4);
    }

    #[test]
    fn ang_matches_python() {
        assert_eq!(ang(350.0, 10.0), 20.0);
        assert_eq!(ang(10.0, 350.0), -20.0);
        assert_eq!(ang(0.0, 180.0), 180.0);
        assert_eq!(clip_input(f64::NAN), 0.0);
        assert_eq!(clip_input(f64::INFINITY), 200.0);
        assert_eq!(clip_input(-1e9), -200.0);
    }

    /// 13 顆樣本：通道 ≤1e-6 相對誤差（z_drag 以 |Δa|/地板 為尺度，MSIS 單精度）；異常旗標 ≥99% 相同
    #[test]
    fn model2_matches_python() {
        let ids = model2_ids();
        assert!(!ids.is_empty(), "尚未匯出：py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_golden_model2.py");
        let sw = sw_ref();
        let model = model2_model().unwrap();
        let (mut n_flag, mut n_same, mut n_pts) = (0usize, 0usize, 0usize);
        let mut n_abs = 0usize;
        let mut worst = [0f64; 4];
        for id in ids {
            let g: Value = serde_json::from_str(&std::fs::read_to_string(dir().join(format!("model2/{id}.json"))).unwrap()).unwrap();
            let case = load_case(id);
            let rows = rows_from(&case["input"]["tle_window"]);
            assert_eq!(rows.len() as u64, g["n_tle"].as_u64().unwrap(), "{id} n_tle");
            let got = compute_model2(&rows, &sw, &model);
            let want = &g["result"];
            if want.is_null() {
                assert!(got.is_none(), "{id}：Python 無結果、Rust 有");
                continue;
            }
            let got = got.unwrap_or_else(|| panic!("{id}：Rust 無結果"));
            assert_eq!(got.epoch_ns, i64s(&want["epoch_ns"]), "{id} epoch");
            // z_drag 尺度：殘差 = Δa − 阻力預測，誤差來自預測項（MSIS 單精度）→ 以 max(|Δa|, |預測|)/地板 為尺度
            let dr = drag_residual(&rows, &sw).unwrap();
            let da_scale: Vec<f64> = (0..dr.da_km.len()).map(|i| dr.da_km[i].abs().max(dr.pred[i].abs()) / FLOOR_DRAG).collect();
            for (k, name) in CHANNELS.iter().enumerate() {
                let w = f64s(&want[*name]);
                let gv = got_channel(&got, name);
                assert_eq!(w.len(), gv.len());
                for i in 0..w.len() {
                    if w[i].is_nan() && gv[i].is_nan() { continue; }
                    let scale = if k == 0 { w[i].abs().max(da_scale[i]) } else { w[i].abs() }.max(1e-300);
                    let rel = (gv[i] - w[i]).abs() / scale;
                    let abs = (gv[i] - w[i]).abs();
                    // 次毫秒轉換（重複入庫 epoch 相距 <1 ms）的阻力預測 ~1e-10 km，沿軌道平均積分除以極小 dt，
                    // MSIS 單精度造成相對差可達 3e-5；以絕對誤差 1e-9（z 單位，即 1e-10 km）容許並另計
                    if rel > 1e-6 && abs <= 1e-9 { n_abs += 1; continue; }
                    worst[k] = worst[k].max(if gv[i] == w[i] { 0.0 } else { rel });
                    assert!(rel <= 1e-6, "{id} {name}[{i}]：{} vs {}（相對 {rel:e}）", gv[i], w[i]);
                }
            }
            let wa = bools(&want["anomaly"]);
            let wd = f64s(&want["decision"]);
            let same = wa.iter().zip(&got.anomaly).filter(|(a, b)| a == b).count();
            for i in 0..wa.len() {
                if wa[i] != got.anomaly[i] {
                    eprintln!("  {id}[{i}] 旗標不同：Python {} ({:e}) Rust {} ({:e})", wa[i], wd[i], got.anomaly[i], got.decision[i]);
                }
            }
            eprintln!("{id:6} 轉換 {:4}  異常 Python {:3} Rust {:3}  旗標相同 {same}/{}",
                      wa.len(), wa.iter().filter(|&&b| b).count(), got.anomaly.iter().filter(|&&b| b).count(), wa.len());
            n_flag += got.anomaly.iter().filter(|&&b| b).count();
            n_same += same;
            n_pts += wa.len();
        }
        eprintln!("合計 {n_same}/{n_pts} 旗標相同（Rust 異常 {n_flag}）；通道最大相對誤差 z_drag {:e} z_di {:e} z_de {:e} z_draan {:e}；\
                   以絕對誤差 ≤1e-9 通過 {n_abs} 點", worst[0], worst[1], worst[2], worst[3]);
        assert!(n_same as f64 >= 0.99 * n_pts as f64, "旗標相同 {n_same}/{n_pts} < 99%");
    }

    fn got_channel<'a>(r: &'a Model2Result, name: &str) -> &'a [f64] {
        match name { "z_drag" => &r.z_drag, "z_di" => &r.z_di, "z_de" => &r.z_de, _ => &r.z_draan }
    }
}
