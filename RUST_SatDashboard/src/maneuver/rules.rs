//! L1：R7 規則 P1–P6（含 R7.1 高軌段），對照 maneuver_strategies_july.py 與
//! maneuver_report_builder.compute_l1。

use super::num::nanmedian;
use super::tle::{Tle, F107, R_E};

pub const MU: f64 = 398_600.4418;
pub const J2: f64 = 1.082_63e-3;
pub const THR_DI: f64 = 0.02;
pub const THR_DE: f64 = 0.001;
pub const THR_DRAAN: f64 = 0.10;
pub const P5_MULT_MAX: f64 = 1.8;
pub const HIGH_ALT_KM: f64 = 800.0;
pub const HIGH_ALT_THR_KM: f64 = 0.10;

/// 「拋物線左側」門檻曲線：y = floor + k(x − vertex)²，只保留參考點那一側，另一側夾為 floor。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parabola {
    pub vertex: f64,
    pub floor: f64,
    pub ref_x: f64,
    pub ref_y: f64,
}

impl Parabola {
    pub fn k(&self) -> f64 {
        let d = self.ref_x - self.vertex;
        if d.abs() > 1e-9 { (self.ref_y - self.floor) / (d * d) } else { 0.0 }
    }
    pub fn eval(&self, x: f64) -> f64 {
        let y = self.floor + self.k() * (x - self.vertex).powi(2);
        let y = if self.ref_x < self.vertex {
            if x < self.vertex { y } else { self.floor }
        } else if x > self.vertex { y } else { self.floor };
        // np.maximum：NaN 會傳遞
        if y.is_nan() { y } else { y.max(self.floor) }
    }
}

pub const DEFAULT_P2: Parabola = Parabola { vertex: 700.0, floor: 0.4, ref_x: 400.0, ref_y: 2.0 };
pub const DEFAULT_P5: Parabola = Parabola { vertex: 70.0, floor: 1.0, ref_x: 200.0, ref_y: 1.6 };

/// P6 傾角族群倍率
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P6Mult {
    pub deg53: f64,
    pub sso: f64,
    pub mid_inc: f64,
    pub other: f64,
}
pub const DEFAULT_P6: P6Mult = P6Mult { deg53: 1.0, sso: 1.2, mid_inc: 1.1, other: 1.0 };

impl P6Mult {
    pub fn get(&self, fam: &str) -> f64 {
        match fam { "53deg" => self.deg53, "SSO" => self.sso, "mid-inc" => self.mid_inc, _ => self.other }
    }
}

/// 互動門檻（App 側欄）；Default 為模組預設，報表固定用 Default。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub p2: Parabola,
    pub p5: Parabola,
    pub p6: P6Mult,
    pub p5_max: f64,
    pub hi_alt_km: f64,
    pub hi_alt_thr: f64,
    pub thr_di: f64,
    pub thr_de: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self { p2: DEFAULT_P2, p5: DEFAULT_P5, p6: DEFAULT_P6, p5_max: P5_MULT_MAX, hi_alt_km: HIGH_ALT_KM,
               hi_alt_thr: HIGH_ALT_THR_KM, thr_di: THR_DI, thr_de: THR_DE }
    }
}

pub fn classify_orbit(a_km: f64, e: f64) -> &'static str {
    let (geo_lo, geo_hi) = (41_600.0, 42_650.0);
    let rp = a_km * (1.0 - e);
    let ra = a_km * (1.0 + e);
    if e >= 0.25 && (ra - rp) > 20_000.0 { return "HEO"; }
    if a_km < 8_000.0 { return "LEO"; }
    if a_km < geo_lo { return "MEO"; }
    if a_km <= geo_hi { return "GEO"; }
    "GEO+"
}

pub fn inc_family(i_deg: f64) -> &'static str {
    if (52.0..=54.5).contains(&i_deg) { return "53deg"; }
    if (96.0..=100.0).contains(&i_deg) { return "SSO"; }
    if (40.0..=90.0).contains(&i_deg) { return "mid-inc"; }
    "other"
}

/// L1 單步基準門檻（km）：P2 高度門檻，800 km 以上另以 HIGH_ALT_THR_KM 為上限
pub fn l1_base_threshold(alt_km: f64) -> f64 {
    let thr = DEFAULT_P2.eval(alt_km);
    if alt_km >= HIGH_ALT_KM { thr.min(HIGH_ALT_THR_KM) } else { thr }
}

fn angle_diff(a1: f64, a2: f64) -> f64 {
    let d = (a2 - a1).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

fn j2_raan_deg(a: f64, e: f64, i_deg: f64, dt_s: f64) -> f64 {
    let i = i_deg.to_radians();
    let n = (MU / a.powi(3)).sqrt();
    let p = a * (1.0 - e * e);
    (-1.5 * n * J2 * (R_E / p).powi(2) * i.cos()).to_degrees() * dt_s
}

/// 一個轉換（相鄰兩筆 TLE）
#[derive(Debug, Clone)]
pub struct Transition {
    pub epoch_ns: i64,
    pub alt_km: f64,
    pub sma_km: f64,
    pub inc_deg: f64,
    pub da_km: f64,
    pub di_deg: f64,
    pub de: f64,
    pub draan_res_deg: f64,
    pub dt_h: f64,
    pub bstar: f64,
    pub f107: f64,
}

/// build_transitions：輸入須已依 epoch 排序；時間差 ≤ 0 的轉換略過。
pub fn build_transitions(d: &[Tle], f107: Option<&F107>) -> Vec<Transition> {
    let mut v = d.to_vec();
    v.sort_by_key(|t| t.epoch_ns);
    let mut out = Vec::with_capacity(v.len().saturating_sub(1));
    for w in v.windows(2) {
        let (p, c) = (&w[0], &w[1]);
        let dt_s = (c.epoch_ns - p.epoch_ns) as f64 / 1e9;
        if dt_s <= 0.0 { continue; }
        let a0 = p.sma_km;
        let draan_raw = angle_diff(p.raan_deg, c.raan_deg);
        out.push(Transition {
            epoch_ns: c.epoch_ns, alt_km: a0 - R_E, sma_km: c.sma_km, inc_deg: p.inc_deg,
            da_km: c.sma_km - a0, di_deg: c.inc_deg - p.inc_deg, de: c.ecc - p.ecc,
            draan_res_deg: draan_raw - j2_raan_deg(a0, p.ecc, p.inc_deg, dt_s),
            dt_h: dt_s / 3600.0, bstar: p.bstar,
            f107: f107.filter(|f| !f.is_empty()).map(|f| f.get(c.epoch_ns)).unwrap_or(f64::NAN),
        });
    }
    out
}

/// apply_strategies 的結果
#[derive(Debug, Clone, Default)]
pub struct StrategyResult {
    pub p1_suppress: Vec<bool>,
    pub p2: Vec<bool>,
    pub p3_suppress: Vec<bool>,
    pub p4: Vec<bool>,
    pub p5: Vec<bool>,
    pub p6: Vec<bool>,
    pub other: Vec<bool>,
    pub combined: Vec<bool>,
    /// 實務採用之有效門檻（P2×P5×P6；MEO/GEO/HEO 0.05 km；R7.1 高軌段上限）
    pub thr_da: Vec<f64>,
    pub fam: &'static str,
    pub p6_mult: f64,
    pub median_mult: f64,
}

impl StrategyResult {
    /// 依 Python per_strategy 鍵名取旗標
    pub fn by_key(&self, k: &str) -> Option<&[bool]> {
        Some(match k {
            "P1_suppress" => &self.p1_suppress, "P2" => &self.p2, "P3_suppress" => &self.p3_suppress,
            "P4" => &self.p4, "P5" => &self.p5, "P6" => &self.p6, "other(di/de/dΩ)" => &self.other,
            _ => return None,
        })
    }
    pub const KEYS: [&'static str; 7] = ["P1_suppress", "P2", "P3_suppress", "P4", "P5", "P6", "other(di/de/dΩ)"];

    fn count(v: &[bool]) -> usize { v.iter().filter(|&&b| b).count() }

    /// 各策略一句說明（zh／ja／en；未知語言退回 zh）
    pub fn notes(&self, p: &Params, lang: &str) -> Vec<(&'static str, String)> {
        let c = Self::count;
        let n_total = self.combined.len();
        let l = match lang { "ja" | "en" => lang, _ => "zh" };
        let pick = |zh: String, ja: String, en: String| match l { "ja" => ja, "en" => en, _ => zh };
        vec![
            ("P1", pick(format!("單調衰減抑制：{} 筆判為阻力衰減", c(&self.p1_suppress)),
                        format!("単調減衰抑制：{} 件を大気抵抗による減衰と判定", c(&self.p1_suppress)),
                        format!("Monotonic-decay suppression: {} classified as drag decay", c(&self.p1_suppress)))),
            ("P2", pick(format!("高度自適應閾值（拋物線左側，vertex={:.0}km）：{} 旗標", p.p2.vertex, c(&self.p2)),
                        format!("高度適応しきい値（放物線の左枝、vertex={:.0}km）：{} 件のフラグ", p.p2.vertex, c(&self.p2)),
                        format!("Altitude-adaptive threshold (left branch of parabola, vertex={:.0} km): {} flags",
                                p.p2.vertex, c(&self.p2)))),
            ("P3", pick("B* 輔助抑制：2026-11-15 起停用（消融驗證無作用）".into(),
                        "B* 補助抑制：2026-11-15 から停止（アブレーションで効果なし）".into(),
                        "B*-assisted suppression: disabled since 2026-11-15 (no effect in ablation)".into())),
            ("P4", pick(format!("多窗口補充：{} 旗標", c(&self.p4)),
                        format!("マルチウィンドウ補完：{} 件のフラグ", c(&self.p4)),
                        format!("Multi-window supplement: {} flags", c(&self.p4)))),
            ("P5", pick(format!("F10.7 倍率（拋物線）：中位倍率 {:.2}，{} 旗標", self.median_mult, c(&self.p5)),
                        format!("F10.7 倍率（放物線）：中央値倍率 {:.2}、{} 件のフラグ", self.median_mult, c(&self.p5)),
                        format!("F10.7 multiplier (parabola): median multiplier {:.2}, {} flags", self.median_mult,
                                c(&self.p5)))),
            ("P6", pick(format!("星座感知（{}，倍率 {:.2}）：{} 旗標", self.fam, self.p6_mult, c(&self.p6)),
                        format!("コンステレーション感知（{}、倍率 {:.2}）：{} 件のフラグ", self.fam, self.p6_mult, c(&self.p6)),
                        format!("Constellation-aware ({}, multiplier {:.2}): {} flags", self.fam, self.p6_mult,
                                c(&self.p6)))),
            ("combined", pick(format!("合併偵測：{} / {} 轉換", c(&self.combined), n_total),
                              format!("統合検知：{} / {} 遷移", c(&self.combined), n_total),
                              format!("Combined detection: {} / {} transitions", c(&self.combined), n_total))),
        ]
    }
}

fn is_drag_free(orbit_class: &str) -> bool {
    matches!(orbit_class, "MEO" | "GEO" | "GEO+" | "HEO")
}

/// apply_strategies：逐轉換旗標與合併結果
pub fn apply_strategies(tr: &[Transition], orbit_class: &str, p: &Params) -> StrategyResult {
    let n = tr.len();
    if n == 0 {
        return StrategyResult { fam: "other", p6_mult: p.p6.other, median_mult: f64::NAN, ..Default::default() };
    }
    let abs_da: Vec<f64> = tr.iter().map(|t| t.da_km.abs()).collect();
    let thr_p2: Vec<f64> = tr.iter().map(|t| p.p2.eval(t.alt_km)).collect();
    let flag_p2: Vec<bool> = (0..n).map(|i| abs_da[i] > thr_p2[i]).collect();

    let mult: Vec<f64> = tr.iter().map(|t| {
        let m = if t.f107.is_nan() { 1.0 } else { p.p5.eval(t.f107) };
        m.clamp(1.0, p.p5_max)
    }).collect();
    let flag_p5: Vec<bool> = (0..n).map(|i| abs_da[i] > thr_p2[i] * mult[i]).collect();

    let incs: Vec<f64> = tr.iter().map(|t| t.inc_deg).collect();
    let fam = inc_family(nanmedian(&incs));
    let p6_mult = p.p6.get(fam);
    let drag_free = is_drag_free(orbit_class);
    let flag_p6: Vec<bool> = (0..n).map(|i| abs_da[i] > if drag_free { 0.05 } else { thr_p2[i] * p6_mult }).collect();

    let hi: Vec<bool> = tr.iter().map(|t| t.alt_km >= p.hi_alt_km && orbit_class == "LEO").collect();
    let thr_eff: Vec<f64> = (0..n).map(|i| {
        let t = if drag_free { 0.05 } else { thr_p2[i] * mult[i] * p6_mult };
        if hi[i] { t.min(p.hi_alt_thr) } else { t }
    }).collect();
    let flag_main: Vec<bool> = (0..n).map(|i| abs_da[i] > thr_eff[i] || (hi[i] && abs_da[i] >= thr_eff[i])).collect();
    let flag_other: Vec<bool> = tr.iter().map(|t| t.di_deg.abs() > p.thr_di || t.de.abs() > p.thr_de).collect();

    // P1：單調衰減抑制
    let da: Vec<f64> = tr.iter().map(|t| t.da_km).collect();
    let mut sup_p1 = vec![false; n];
    for i in 0..n {
        let lo = (i + 1).saturating_sub(5);
        let seg = &da[lo..=i];
        if seg.len() >= 4 {
            let frac = seg.iter().filter(|&&v| v < 0.1).count() as f64 / seg.len() as f64;
            let no_jump = seg.iter().all(|v| v.abs() < 2.0);
            let b = tr[i].bstar;
            if frac >= 0.85 && no_jump && !b.is_nan() && b > 0.0 {
                sup_p1[i] = true;
            }
        }
    }
    let sup_p3 = vec![false; n];
    // 大幅步階護欄：已超過門檻的步階不得被抑制
    for i in 0..n {
        if flag_main[i] { sup_p1[i] = false; }
    }
    let base: Vec<bool> = (0..n).map(|i| flag_main[i] || flag_other[i]).collect();
    let flag_p4: Vec<bool> = (0..n).map(|i| base[i.saturating_sub(2)..=i].iter().any(|&b| b)).collect();
    let combined: Vec<bool> = (0..n).map(|i| (flag_main[i] || flag_other[i] || flag_p4[i]) && !(sup_p1[i] || sup_p3[i]))
        .collect();
    StrategyResult {
        p1_suppress: sup_p1, p2: flag_p2, p3_suppress: sup_p3, p4: flag_p4, p5: flag_p5, p6: flag_p6,
        other: flag_other, combined, thr_da: thr_eff, fam, p6_mult, median_mult: nanmedian(&mult),
    }
}

/// compute_l1 的結果
#[derive(Debug, Clone)]
pub struct L1 {
    pub orbit_class: &'static str,
    /// 首筆傾角的族群（報表顯示用；P6 內部用中位數傾角）
    pub inc_family: &'static str,
    pub tr: Vec<Transition>,
    pub res: StrategyResult,
}

/// compute_l1：df 須已依期間篩選且至少 3 筆
pub fn compute_l1(df: &[Tle], f107: &F107, p: &Params) -> L1 {
    let first = &df[0];
    let orbit_class = classify_orbit(first.sma_km, first.ecc);
    let tr = build_transitions(df, Some(f107));
    let res = apply_strategies(&tr, orbit_class, p);
    L1 { orbit_class, inc_family: inc_family(first.inc_deg), tr, res }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{bools, case_ids, col, f64s, i64s, load_case, max_abs_diff};
    use crate::maneuver::tle::{dedup_near, test_util::*, window};

    #[test]
    fn l1_matches_python() {
        let f107 = f107_ref();
        for id in case_ids() {
            let c = load_case(id);
            let (d0, d1) = dates(&c);
            let df = dedup_near(&window(&rows_from(&c["input"]["tle_window"]), d0, d1));
            let l1 = compute_l1(&df, &f107, &Params::default());
            let g = &c["l1"];
            assert_eq!(l1.orbit_class, g["orbit_class"].as_str().unwrap(), "{id} orbit_class");
            assert_eq!(l1.inc_family, g["inc_family"].as_str().unwrap(), "{id} inc_family");

            let t = &g["transitions"];
            assert_eq!(l1.tr.iter().map(|x| x.epoch_ns).collect::<Vec<_>>(), i64s(col(t, "epoch_ns")), "{id} epoch");
            for (name, get) in [
                ("alt_km", (|x: &Transition| x.alt_km) as fn(&Transition) -> f64),
                ("sma_km", |x| x.sma_km), ("inc_deg", |x| x.inc_deg), ("da_km", |x| x.da_km),
                ("di_deg", |x| x.di_deg), ("de", |x| x.de), ("draan_res_deg", |x| x.draan_res_deg),
                ("dt_h", |x| x.dt_h), ("bstar", |x| x.bstar), ("f107", |x| x.f107),
            ] {
                let got: Vec<f64> = l1.tr.iter().map(get).collect();
                let d = max_abs_diff(&got, &f64s(col(t, name)));
                assert!(d <= 1e-9, "{id} {name} 差 {d:e}");
            }
            for k in StrategyResult::KEYS {
                assert_eq!(l1.res.by_key(k).unwrap(), bools(&g["per_strategy"][k]).as_slice(), "{id} {k}");
            }
            assert_eq!(l1.res.combined, bools(&g["combined"]), "{id} combined");
            let d = max_abs_diff(&l1.res.thr_da, &f64s(&g["thr_da"]));
            assert!(d <= 1e-12, "{id} thr_da 差 {d:e}");
            let base: Vec<f64> = l1.tr.iter().map(|x| l1_base_threshold(x.alt_km)).collect();
            assert!(max_abs_diff(&base, &f64s(&g["l1_base_threshold"])) <= 1e-12, "{id} l1_base_threshold");
            for (k, s) in l1.res.notes(&Params::default(), "zh") {
                assert_eq!(s, g["notes"][k].as_str().unwrap(), "{id} note {k}");
            }
        }
    }
}
