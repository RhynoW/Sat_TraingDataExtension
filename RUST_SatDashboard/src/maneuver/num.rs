//! 數值工具：與 numpy／scipy 同語意的中位數、百分位、一次擬合、lgamma、SVD。

/// numpy.median：含 NaN 時回 NaN；偶數筆取中間兩值平均；空陣列回 NaN。
pub fn median(x: &[f64]) -> f64 {
    if x.is_empty() || x.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    let mut v = x.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

/// numpy.nanmedian：忽略 NaN；全 NaN 回 NaN。
pub fn nanmedian(x: &[f64]) -> f64 {
    let v: Vec<f64> = x.iter().copied().filter(|v| !v.is_nan()).collect();
    median(&v)
}

/// numpy.percentile（預設 linear 插值）；q 為 0–100。
pub fn percentile(x: &[f64], q: f64) -> f64 {
    if x.is_empty() || x.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    let mut v = x.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pos = q / 100.0 * (v.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(v.len() - 1);
    let f = pos - lo as f64;
    v[lo] + (v[hi] - v[lo]) * f
}

pub fn mean(x: &[f64]) -> f64 {
    if x.is_empty() { return f64::NAN; }
    x.iter().sum::<f64>() / x.len() as f64
}

/// numpy.std（母體，ddof=0）
pub fn std(x: &[f64]) -> f64 {
    let m = mean(x);
    (x.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / x.len() as f64).sqrt()
}

/// numpy.sum（float64 連續陣列）：成對加總，<8 筆逐項、≤128 筆 8 路累加、其餘對半遞迴
/// （以 3,000 組亂數驗證與 np.sum 逐位相同）。淨 Δa 等加總須用此函式才能與 Python 逐位一致。
pub fn np_sum(a: &[f64]) -> f64 {
    let n = a.len();
    if n < 8 {
        let mut r = 0.0;
        for &x in a { r += x; }
        r
    } else if n <= 128 {
        let mut r = [0.0; 8];
        r.copy_from_slice(&a[..8]);
        let mut i = 8;
        while i < n - n % 8 {
            for j in 0..8 { r[j] += a[i + j]; }
            i += 8;
        }
        let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for &x in &a[i..] { res += x; }
        res
    } else {
        let mut n2 = n / 2;
        n2 -= n2 % 8;
        np_sum(&a[..n2]) + np_sum(&a[n2..])
    }
}

/// numpy.nansum：NaN 視為 0（numpy 以 0 取代 NaN 後再做成對加總）
pub fn np_nansum(a: &[f64]) -> f64 {
    let v: Vec<f64> = a.iter().map(|&x| if x.is_nan() { 0.0 } else { x }).collect();
    np_sum(&v)
}

/// 1.4826·MAD；有限值 < 5 筆回傳 NaN（maneuver_report_builder._robust_sigma）
pub fn robust_sigma(x: &[f64]) -> f64 {
    let v: Vec<f64> = x.iter().copied().filter(|v| v.is_finite()).collect();
    if v.len() < 5 { return f64::NAN; }
    let m = median(&v);
    let d: Vec<f64> = v.iter().map(|x| (x - m).abs()).collect();
    1.4826 * median(&d)
}

/// numpy.polyfit(x, y, 1)，x = 0..n-1：回傳 (斜率, 截距)。以中心化求解，數值穩定。
pub fn polyfit1_index(y: &[f64]) -> (f64, f64) {
    let n = y.len() as f64;
    let xm = (n - 1.0) / 2.0;
    let ym = mean(y);
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (i, &v) in y.iter().enumerate() {
        let dx = i as f64 - xm;
        sxy += dx * (v - ym);
        sxx += dx * dx;
    }
    let slope = sxy / sxx;
    (slope, ym - slope * xm)
}

/// ln Γ(x)，x > 0（Lanczos g=7、9 項；相對誤差約 1e-15）
pub fn lgamma(x: f64) -> f64 {
    const G: f64 = 7.0;
    const C: [f64; 9] = [
        0.999_999_999_999_809_9, 676.520_368_121_885_1, -1_259.139_216_722_402_8, 771.323_428_777_653_1,
        -176.615_029_162_140_6, 12.507_343_278_686_905, -0.138_571_095_265_720_12, 9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // 反射公式
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - lgamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = C[0];
    let t = x + G + 0.5;
    for (i, &c) in C.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// 截斷 SVD 重構：回傳 X（rows×cols，列主序）以前 r 個奇異值重構的矩陣。
/// 單邊 Jacobi（對 Xᵀ 的欄做正交化），精度與 LAPACK 同級，不經 XXᵀ 平方條件數。
pub fn svd_reconstruct(x: &[Vec<f64>], r: usize) -> Vec<Vec<f64>> {
    let rows = x.len();
    let cols = if rows > 0 { x[0].len() } else { 0 };
    // A = Xᵀ（cols×rows），以 rows 個欄向量儲存：a[j] = X 的第 j 列
    let mut a: Vec<Vec<f64>> = x.to_vec();
    let mut v: Vec<Vec<f64>> = (0..rows).map(|i| { let mut e = vec![0.0; rows]; e[i] = 1.0; e }).collect();
    for _sweep in 0..60 {
        let mut off = 0.0f64;
        for p in 0..rows {
            for q in p + 1..rows {
                let (mut alpha, mut beta, mut gamma) = (0.0, 0.0, 0.0);
                for k in 0..cols {
                    alpha += a[p][k] * a[p][k];
                    beta += a[q][k] * a[q][k];
                    gamma += a[p][k] * a[q][k];
                }
                if gamma == 0.0 { continue; }
                let c_rel = gamma.abs() / (alpha * beta).sqrt();
                off = off.max(c_rel);
                if c_rel < 1e-15 { continue; }
                let zeta = (beta - alpha) / (2.0 * gamma);
                let t = zeta.signum() / (zeta.abs() + (1.0 + zeta * zeta).sqrt());
                let t = if zeta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = c * t;
                for k in 0..cols {
                    let (ap, aq) = (a[p][k], a[q][k]);
                    a[p][k] = c * ap - s * aq;
                    a[q][k] = s * ap + c * aq;
                }
                for k in 0..rows {
                    let (vp, vq) = (v[k][p], v[k][q]);
                    v[k][p] = c * vp - s * vq;
                    v[k][q] = s * vp + c * vq;
                }
            }
        }
        if off < 1e-15 { break; }
    }
    // 正交化後 Xᵀ V = W（欄 j 為 a[j]），σ_j = ‖a[j]‖；X = V Wᵀ，前 r 個：Σ_j V[:,j] a[j]ᵀ
    let mut order: Vec<usize> = (0..rows).collect();
    let norm = |j: usize| a[j].iter().map(|v| v * v).sum::<f64>();
    order.sort_by(|&i, &j| norm(j).partial_cmp(&norm(i)).unwrap());
    let mut out = vec![vec![0.0; cols]; rows];
    for &j in order.iter().take(r.min(rows)) {
        for i in 0..rows {
            let vij = v[i][j];
            if vij == 0.0 { continue; }
            for k in 0..cols {
                out[i][k] += vij * a[j][k];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lgamma_known_values() {
        // Γ(1)=1、Γ(0.5)=√π、Γ(10)=362880、Γ(100.5)
        assert!(lgamma(1.0).abs() < 1e-14);
        assert!((lgamma(0.5) - std::f64::consts::PI.sqrt().ln()).abs() < 1e-14);
        assert!((lgamma(10.0) - 362_880f64.ln()).abs() < 1e-12);
        assert!((lgamma(100.5) - 361.435_540_467_777_57).abs() < 1e-10);
        assert!(((lgamma(350.5) - lgamma(350.0)) - 2.928_609_434_506_143).abs() < 1e-11);
    }

    #[test]
    fn svd_reconstruct_full_rank_is_identity() {
        let x = vec![vec![4.0, 1.0, 2.0, 0.5], vec![1.0, 3.0, 0.0, 2.0], vec![2.0, 0.0, 5.0, 1.0]];
        let y = svd_reconstruct(&x, 3);
        for i in 0..3 { for k in 0..4 { assert!((x[i][k] - y[i][k]).abs() < 1e-12); } }
    }

    #[test]
    fn median_percentile_like_numpy() {
        assert_eq!(median(&[3.0, 1.0, 2.0, 10.0]), 2.5);
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 90.0), 3.7);
        assert!(median(&[1.0, f64::NAN]).is_nan());
        assert_eq!(nanmedian(&[1.0, f64::NAN, 3.0]), 2.0);
    }
}
