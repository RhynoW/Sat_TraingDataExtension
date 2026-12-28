//! L2：統計變點偵測 CUSUM／BOCPD／SSA／3σ-MAD，對照 statistical_detectors.py。

use super::num::{lgamma, mean, median, polyfit1_index, std, svd_reconstruct};

#[derive(Debug, Clone, Default)]
pub struct Detector {
    pub scores: Vec<f64>,
    pub events: Vec<usize>,
}

/// (中位數, 1.4826·MAD)；MAD≈0 時退回標準差，仍≈0 時回 1
pub fn robust_center_scale(y: &[f64]) -> (f64, f64) {
    let med = median(y);
    let dev: Vec<f64> = y.iter().map(|v| (v - med).abs()).collect();
    let mut mad = median(&dev) * 1.4826;
    if mad <= 1e-12 {
        mad = std(y);
    }
    (med, if mad > 1e-12 { mad } else { 1.0 })
}

/// 移除線性（阻力）趨勢；< 3 點時減平均
pub fn drag_detrend(y: &[f64]) -> Vec<f64> {
    let n = y.len();
    if n < 3 {
        let m = mean(y);
        return y.iter().map(|v| v - m).collect();
    }
    let (s, b) = polyfit1_index(y);
    y.iter().enumerate().map(|(i, v)| v - (s * i as f64 + b)).collect()
}

/// 雙側表格式 CUSUM（k=0.5、h=5）
pub fn cusum(y: &[f64], k: f64, h: f64) -> Detector {
    let n = y.len();
    if n == 0 { return Detector::default(); }
    let (med, scale) = robust_center_scale(y);
    let (mut hi, mut lo) = (0.0f64, 0.0f64);
    let mut scores = vec![0.0; n];
    let mut events = Vec::new();
    for i in 0..n {
        let z = (y[i] - med) / scale;
        hi = (hi + z - k).max(0.0);
        lo = (lo - z - k).max(0.0);
        if hi > h || lo > h {
            events.push(i);
            hi = 0.0;
            lo = 0.0;
        }
        scores[i] = hi.max(lo);
    }
    Detector { scores, events }
}

#[derive(Debug, Clone, Default)]
pub struct Bocpd {
    pub det: Detector,
    pub cp_prob: Vec<f64>,
    pub rl_map: Vec<usize>,
}

/// 貝氏線上變點偵測（Normal-Gamma；hazard λ=100、κ0=1、α0=1、μ0=中位數、β0=max(scale², 1e-6)）
pub fn bocpd(y: &[f64]) -> Bocpd {
    let n = y.len();
    if n == 0 { return Bocpd::default(); }
    let (med, scale) = robust_center_scale(y);
    let (mu0, kappa0, alpha0, beta0) = (med, 1.0, 1.0, (scale * scale).max(1e-6));
    let hz = 1.0 / 100.0;
    let (mut mu, mut kappa, mut alpha, mut beta) = (vec![mu0], vec![kappa0], vec![alpha0], vec![beta0]);
    let mut r = vec![1.0];
    let mut cp_prob = vec![0.0; n];
    let mut short = vec![0.0; n];
    let mut rl_map = vec![0usize; n];
    let ln_pi = std::f64::consts::PI.ln();
    for t in 0..n {
        let x = y[t];
        let m = r.len();
        let mut pred = vec![0.0; m];
        for j in 0..m {
            let df = 2.0 * alpha[j];
            let st = (beta[j] * (kappa[j] + 1.0) / (alpha[j] * kappa[j])).sqrt();
            let z = (x - mu[j]) / st;
            let lp = lgamma((df + 1.0) / 2.0) - lgamma(df / 2.0) - 0.5 * (df.ln() + ln_pi) - st.ln()
                - (df + 1.0) / 2.0 * (z * z / df).ln_1p();
            pred[j] = lp.exp();
        }
        let cp: f64 = (0..m).map(|j| r[j] * pred[j] * hz).sum();
        let mut nr = Vec::with_capacity(m + 1);
        nr.push(cp);
        nr.extend((0..m).map(|j| r[j] * pred[j] * (1.0 - hz)));
        let s: f64 = nr.iter().sum::<f64>() + 1e-300;
        nr.iter_mut().for_each(|v| *v /= s);
        r = nr;
        cp_prob[t] = r[0];
        short[t] = r[..3.min(r.len())].iter().sum();
        // np.argmax：第一個最大值
        let mut best = 0;
        for (j, &v) in r.iter().enumerate() {
            if v > r[best] { best = j; }
        }
        rl_map[t] = best;
        let mut mu_n = Vec::with_capacity(m + 1);
        let mut ka_n = Vec::with_capacity(m + 1);
        let mut al_n = Vec::with_capacity(m + 1);
        let mut be_n = Vec::with_capacity(m + 1);
        mu_n.push(mu0); ka_n.push(kappa0); al_n.push(alpha0); be_n.push(beta0);
        for j in 0..m {
            mu_n.push((kappa[j] * mu[j] + x) / (kappa[j] + 1.0));
            ka_n.push(kappa[j] + 1.0);
            al_n.push(alpha[j] + 0.5);
            be_n.push(beta[j] + (kappa[j] * (x - mu[j]).powi(2)) / (2.0 * (kappa[j] + 1.0)));
        }
        mu = mu_n; kappa = ka_n; alpha = al_n; beta = be_n;
    }
    let mut events = Vec::new();
    for i in 1..n {
        let reset = rl_map[i - 1] > 3 && rl_map[i] <= 1;
        let lo = short[i - 1];
        let hi = if i < n - 1 { short[i + 1] } else { 0.0 };
        let peak = short[i] > 0.4 && short[i] >= lo && short[i] >= hi;
        if reset || peak { events.push(i); }
    }
    Bocpd { det: Detector { scores: short, events }, cp_prob, rl_map }
}

#[derive(Debug, Clone, Default)]
pub struct Ssa {
    pub det: Detector,
    pub recon: Vec<f64>,
}

/// 奇異譜分析（L=min(24, n//3)、前 3 個成分重構、殘差穩健 z > 3）
pub fn ssa(y: &[f64]) -> Ssa {
    let n = y.len();
    if n < 6 {
        return Ssa { det: Detector { scores: vec![0.0; n], events: vec![] }, recon: y.to_vec() };
    }
    let l = 24usize.min((n / 3).max(2)).min(n - 1);
    let k = n - l + 1;
    let x: Vec<Vec<f64>> = (0..l).map(|i| (0..k).map(|j| y[i + j]).collect()).collect();
    let r = 3usize.min(l.min(k));
    let xr = svd_reconstruct(&x, r);
    let mut recon = vec![0.0; n];
    let mut cnt = vec![0.0f64; n];
    for i in 0..l {
        for j in 0..k {
            recon[i + j] += xr[i][j];
            cnt[i + j] += 1.0;
        }
    }
    for i in 0..n { recon[i] /= cnt[i].max(1.0); }
    let resid: Vec<f64> = (0..n).map(|i| y[i] - recon[i]).collect();
    let (med, scale) = robust_center_scale(&resid);
    let scores: Vec<f64> = resid.iter().map(|v| (v - med).abs() / scale).collect();
    let events = (0..n).filter(|&i| scores[i] > 3.0).collect();
    Ssa { det: Detector { scores, events }, recon }
}

/// 3σ MAD 尖峰偵測
pub fn mad3sigma(y: &[f64]) -> Detector {
    if y.is_empty() { return Detector::default(); }
    let (med, scale) = robust_center_scale(y);
    let scores: Vec<f64> = y.iter().map(|v| (v - med).abs() / scale).collect();
    let events = (0..y.len()).filter(|&i| scores[i] > 3.0).collect();
    Detector { scores, events }
}

#[derive(Debug, Clone, Default)]
pub struct L2 {
    pub cusum: Detector,
    pub bocpd: Detector,
    pub ssa: Detector,
    pub mad3sig: Detector,
}

impl L2 {
    pub fn get(&self, k: &str) -> Option<&Detector> {
        Some(match k { "cusum" => &self.cusum, "bocpd" => &self.bocpd, "ssa" => &self.ssa,
                       "mad3sig" => &self.mad3sig, _ => return None })
    }
    pub const KEYS: [&'static str; 4] = ["cusum", "bocpd", "ssa", "mad3sig"];
}

/// run_all：CUSUM 用增量 da（首點補 0）、BOCPD 用去趨勢 sma、SSA 用 sma、MAD 用 da
pub fn run_all(sma: &[f64]) -> L2 {
    let detr = drag_detrend(sma);
    let da: Vec<f64> = (0..sma.len()).map(|i| if i == 0 { 0.0 } else { sma[i] - sma[i - 1] }).collect();
    L2 { cusum: cusum(&da, 0.5, 5.0), bocpd: bocpd(&detr).det, ssa: ssa(sma).det, mad3sig: mad3sigma(&da) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{case_ids, f64s, load_case, max_abs_diff};
    use crate::maneuver::tle::{dedup_near, test_util::*, window};

    fn usizes(v: &serde_json::Value) -> Vec<usize> {
        v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect()
    }

    /// 事件集合必須相同；唯一容許的例外是浮點平手造成的進出：
    /// 門檻型（SSA、MAD、CUSUM）分數離門檻 ≤ 1e-7；BOCPD 的局部極大比較兩邊相差 ≤ 1e-12。
    fn events_eq(id: u32, name: &str, got: &[usize], want: &[usize], scores: &[f64], thr: Option<f64>) {
        if got == want { return; }
        let gs: std::collections::BTreeSet<_> = got.iter().collect();
        let ws: std::collections::BTreeSet<_> = want.iter().collect();
        for &&i in gs.symmetric_difference(&ws) {
            let ok = match thr {
                Some(t) => (scores[i] - t).abs() <= 1e-7,
                None if name == "bocpd" => {
                    let near = |j: Option<usize>| j.and_then(|j| scores.get(j))
                        .is_some_and(|&v| (scores[i] - v).abs() <= 1e-12);
                    near(i.checked_sub(1)) || near(Some(i + 1)) || (scores[i] - 0.4).abs() <= 1e-12
                }
                None => false,
            };
            assert!(ok, "{id} {name}：事件不同 {got:?} vs {want:?}（索引 {i}）");
            eprintln!("{id} {name}：索引 {i} 為浮點平手（Python {:?}、Rust {:?}）", want.contains(&i), got.contains(&i));
        }
    }

    #[test]
    fn l2_matches_python() {
        for id in case_ids() {
            let c = load_case(id);
            let (d0, d1) = dates(&c);
            let df = dedup_near(&window(&rows_from(&c["input"]["tle_window"]), d0, d1));
            let sma: Vec<f64> = df.iter().map(|t| t.sma_km).collect();

            let detr = drag_detrend(&sma);
            let d = max_abs_diff(&detr, &f64s(&c["l2_detail"]["detrended"]));
            assert!(d <= 1e-8, "{id} detrend 差 {d:e}");
            let bo = bocpd(&detr);
            let d = max_abs_diff(&bo.cp_prob, &f64s(&c["l2_detail"]["bocpd_cp_prob"]));
            assert!(d <= 1e-8, "{id} bocpd cp_prob 差 {d:e}");
            let ss = ssa(&sma);
            let d = max_abs_diff(&ss.recon, &f64s(&c["l2_detail"]["ssa_recon"]));
            assert!(d <= 1e-7, "{id} ssa recon 差 {d:e} km");

            let l2 = run_all(&sma);
            for k in L2::KEYS {
                let det = l2.get(k).unwrap();
                let g = &c["l2"][k];
                let ws = f64s(&g["scores"]);
                let d = max_abs_diff(&det.scores, &ws);
                let tol = if k == "ssa" { 1e-5 } else { 1e-7 };
                assert!(d <= tol, "{id} {k} scores 差 {d:e}");
                let thr = match k { "ssa" | "mad3sig" => Some(3.0), _ => None };
                events_eq(id, k, &det.events, &usizes(&g["events"]), &det.scores, thr);
            }
        }
    }
}
