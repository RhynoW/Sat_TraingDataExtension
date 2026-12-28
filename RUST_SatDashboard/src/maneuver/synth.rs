//! ⑩ 合成 TLE 批次生成。對照 synthetic_tle 套件（elements／maneuver／noise／formatter／sequence）
//! 與 maneuver_app_2026December.py ⑩ 按下「產生」後的迴圈。亂數為 numpy default_rng(seed) 逐位重現（nprng）。
//!
//! 逐位一致的要點：
//! - Python `x**k` 與 numpy 純量 `**` 都呼叫 C 執行庫 pow（Windows UCRT 的 pow(x,2) 不保證等於 x·x），
//!   Rust 以 `powf(black_box(k))` 避免 LLVM 把 pow(x,2) 改寫成乘法；
//! - `round(x, n)`：x 為 numpy float64 時是 numpy 規則（x·10ⁿ 後 rint），為 Python float 時是十進位精確捨入；
//!   apply_maneuver 依各分支實際型別分別處理；
//! - `datetime + timedelta(days=float)` 依 CPython C 版 timedelta 的微秒捨入（剩餘半微秒取偶數）。
//!
//! Python 2026-12-28 修正：app 原本 `rng.choice(list(ManeuverType))` 會把 Enum 轉成 numpy 字串
//! （'ManeuverTy'），apply_maneuver 拋 ValueError，有機動的批次一律失敗；改為
//! `mtypes[int(rng.integers(0, len(mtypes)))]`（亂數消耗與 choice 相同）。本檔依修正後語意。
//! 比對基準：testdata/maneuver/tools/synth.json。

use super::features::{np_round, py_round};
use super::nprng::NpRng;
use chrono::{DateTime, Datelike, Timelike, Utc};
use std::f64::consts::PI;
use std::hint::black_box;

pub const MU: f64 = 398600.4418;
pub const RE: f64 = 6378.137;
pub const J2: f64 = 1.08262668e-3;

/// C 執行庫 pow（不讓 LLVM 以常數指數改寫）
fn cpow(x: f64, y: f64) -> f64 {
    x.powf(black_box(y))
}

fn radians(x: f64) -> f64 {
    x * (PI / 180.0)
}

fn degrees(x: f64) -> f64 {
    x * (180.0 / PI)
}

/// Python／numpy x % m（m>0）
fn pmod(x: f64, m: f64) -> f64 {
    super::constellation::py_mod(x, m)
}

/// Python max(a, b)／min(a, b)：只有 b 嚴格較大／較小才取 b
fn pmax(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

fn pmin(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// np.clip(x, lo, hi)
fn clip(x: f64, lo: f64, hi: f64) -> f64 {
    if x.is_nan() { x } else { x.max(lo).min(hi) }
}

/// CPython（C 版）timedelta(days=d) 的總微秒數
pub fn timedelta_days_us(days: f64) -> i64 {
    let ip = days.trunc();
    let frac = days - ip;
    let mut x: i64 = ip as i64 * 86_400_000_000;
    if frac == 0.0 {
        return x;
    }
    let dnum = 86_400_000_000.0 * frac;
    let ip2 = dnum.trunc();
    let leftover = dnum - ip2;
    x += ip2 as i64;
    if leftover != 0.0 {
        let mut whole = leftover.round(); // C round：半值遠離 0
        if (whole - leftover).abs() == 0.5 {
            let is_odd = (x & 1) as f64;
            whole = 2.0 * ((leftover + is_odd) * 0.5).round() - is_odd;
        }
        x += whole as i64;
    }
    x
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManeuverType {
    Prograde,
    Retrograde,
    Normal,
    Antinormal,
    Hohmann,
    Combined,
}

impl ManeuverType {
    /// list(ManeuverType) 的順序
    pub const ALL: [ManeuverType; 6] = [ManeuverType::Prograde, ManeuverType::Retrograde, ManeuverType::Normal,
                                        ManeuverType::Antinormal, ManeuverType::Hohmann, ManeuverType::Combined];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseLevel {
    Low,
    Medium,
    High,
}

impl NoiseLevel {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "LOW" => Some(Self::Low), "MEDIUM" => Some(Self::Medium), "HIGH" => Some(Self::High), _ => None,
        }
    }
}

/// 各根數雜訊標準差（sma km、ecc、inc/raan/argp/ma 度）
#[derive(Debug, Clone, Copy)]
pub struct Sigma {
    pub sma: f64,
    pub ecc: f64,
    pub inc: f64,
    pub raan: f64,
    pub argp: f64,
    pub ma: f64,
}

/// noise.get_sigma：高度分箱 <400／400–600／≥600 km × 雜訊等級
pub fn get_sigma(alt_km: f64, level: NoiseLevel) -> Sigma {
    let s = |sma, ecc, inc, raan, argp, ma| Sigma { sma, ecc, inc, raan, argp, ma };
    use NoiseLevel::*;
    if alt_km < 400.0 {
        match level {
            Low => s(0.15, 3e-5, 0.003, 0.04, 0.05, 0.08),
            Medium => s(0.40, 8e-5, 0.006, 0.08, 0.12, 0.18),
            High => s(0.80, 2e-4, 0.012, 0.15, 0.25, 0.35),
        }
    } else if alt_km < 600.0 {
        match level {
            Low => s(0.05, 1e-5, 0.001, 0.01, 0.02, 0.03),
            Medium => s(0.15, 3e-5, 0.002, 0.03, 0.05, 0.08),
            High => s(0.35, 8e-5, 0.005, 0.07, 0.12, 0.18),
        }
    } else {
        match level {
            Low => s(0.03, 5e-6, 0.0005, 0.005, 0.01, 0.015),
            Medium => s(0.08, 1.5e-5, 0.001, 0.015, 0.03, 0.04),
            High => s(0.20, 4e-5, 0.003, 0.04, 0.08, 0.12),
        }
    }
}

/// 古典根數（elements.OrbitalElements）；epoch 為 UTC 微秒
#[derive(Debug, Clone)]
pub struct OrbitalElements {
    pub sma_km: f64,
    pub ecc: f64,
    pub inc_deg: f64,
    pub raan_deg: f64,
    pub argp_deg: f64,
    pub ma_deg: f64,
    pub epoch_us: i64,
    pub bstar: f64,
    pub norad_id: u32,
}

impl OrbitalElements {
    pub fn alt_km(&self) -> f64 {
        self.sma_km - RE
    }

    pub fn mean_motion_rad_s(&self) -> f64 {
        (MU / cpow(self.sma_km, 3.0)).sqrt()
    }

    pub fn mean_motion_rev_day(&self) -> f64 {
        self.mean_motion_rad_s() * 86400.0 / (2.0 * PI)
    }

    pub fn circ_velocity_km_s(&self) -> f64 {
        (MU / self.sma_km).sqrt()
    }

    /// J2 長期項傳播 `days` 天（RAAN、argp、M 更新；a、e、i 不變）
    pub fn propagate(&self, days: f64) -> OrbitalElements {
        let n = self.mean_motion_rad_s();
        let p = self.sma_km * (1.0 - cpow(self.ecc, 2.0));
        let i_rad = radians(self.inc_deg);
        let dt_s = days * 86400.0;
        let coeff = -1.5 * n * J2 * cpow(RE / p, 2.0);
        let d_raan = coeff * i_rad.cos();
        let d_argp = -coeff * (2.5 * cpow(i_rad.sin(), 2.0) - 2.0);
        let d_ma = n;
        OrbitalElements {
            raan_deg: pmod(self.raan_deg + degrees(d_raan * dt_s), 360.0),
            argp_deg: pmod(self.argp_deg + degrees(d_argp * dt_s), 360.0),
            ma_deg: pmod(self.ma_deg + degrees(d_ma * dt_s), 360.0),
            epoch_us: self.epoch_us + timedelta_days_us(days),
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ManeuverParams {
    pub maneuver_type: ManeuverType,
    pub dv_m_s: f64,
    pub delta_t_days: f64,
    /// COMBINED 用（app 固定 1.0）
    pub dv_prograde_fraction: f64,
}

fn vis_viva_sma(r_km: f64, v_km_s: f64) -> f64 {
    1.0 / (2.0 / r_km - cpow(v_km_s, 2.0) / MU)
}

/// maneuver.apply_maneuver：脈衝機動後根數（近圓假設）
pub fn apply_maneuver(el: &OrbitalElements, p: &ManeuverParams) -> OrbitalElements {
    let (a, e, i, ra, ap, m) = (el.sma_km, el.ecc, el.inc_deg, el.raan_deg, el.argp_deg, el.ma_deg);
    let v_c = el.circ_velocity_km_s();
    let dv = p.dv_m_s / 1000.0;
    use ManeuverType::*;
    // (a_new, e_new, e 是否 numpy 型別, i_new, i 是否 numpy 型別)
    let (a_new, e_new, e_np, i_new, i_np) = match p.maneuver_type {
        Prograde | Hohmann => {
            let a_new = vis_viva_sma(a, v_c + dv);
            (a_new, pmax(0.0, (1.0 - a / a_new).abs()), true, i, false)
        }
        Retrograde => {
            let a_new = vis_viva_sma(a, pmax(v_c - dv, 0.01));
            (a_new, pmax(0.0, (1.0 - a_new / a).abs()), true, i, false)
        }
        Normal => (a, e, false, pmin(180.0, i + degrees(dv.atan2(v_c))), true),
        Antinormal => (a, e, false, pmax(0.0, i - degrees(dv.atan2(v_c))), true),
        Combined => {
            let frac = clip(p.dv_prograde_fraction, 0.0, 1.0);
            let dv_pro = dv * frac;
            let dv_nor = dv * (1.0 - cpow(frac, 2.0)).sqrt();
            let v_new = v_c + dv_pro;
            let a_new = vis_viva_sma(a, (cpow(v_new, 2.0) + cpow(dv_nor, 2.0)).sqrt());
            let di = degrees(dv_nor.atan2(v_c));
            (a_new, pmax(0.0, (1.0 - a / a_new).abs()), true, pmin(180.0, pmax(0.0, i + di)), true)
        }
    };
    let ap_new = if e_new > 0.001 { ap } else { 0.0 };
    let r = |x: f64, n: i32, np: bool| if np { np_round(x, n) } else { py_round(x, n as usize) };
    OrbitalElements {
        sma_km: a_new,
        ecc: r(e_new, 7, e_np),
        inc_deg: r(i_new, 6, i_np),
        raan_deg: np_round(pmod(ra, 360.0), 6),
        argp_deg: np_round(pmod(ap_new, 360.0), 6),
        ma_deg: np_round(pmod(m, 360.0), 6),
        ..el.clone()
    }
}

/// noise.add_tle_noise：各根數加高斯雜訊（抽樣順序 sma、ecc、inc、raan、argp、ma）
pub fn add_tle_noise(el: &OrbitalElements, level: NoiseLevel, rng: &mut NpRng) -> OrbitalElements {
    let s = get_sigma(el.alt_km(), level);
    let sma = el.sma_km + rng.normal(0.0, s.sma);
    let ecc = pmax(0.0, el.ecc + rng.normal(0.0, s.ecc));
    let inc = clip(el.inc_deg + rng.normal(0.0, s.inc), 0.0, 180.0);
    let raan = pmod(el.raan_deg + rng.normal(0.0, s.raan), 360.0);
    let argp = pmod(el.argp_deg + rng.normal(0.0, s.argp), 360.0);
    let ma = pmod(el.ma_deg + rng.normal(0.0, s.ma), 360.0);
    OrbitalElements { sma_km: sma, ecc, inc_deg: inc, raan_deg: raan, argp_deg: argp, ma_deg: ma, ..el.clone() }
}

/// sequence.generate_sequence：每 `dt_days` 一筆、各自加雜訊
pub fn generate_sequence(start: &OrbitalElements, n_tles: usize, dt_days: f64, level: NoiseLevel, rng: &mut NpRng)
    -> Vec<OrbitalElements> {
    let mut out = Vec::with_capacity(n_tles);
    let mut cur = start.clone();
    for _ in 0..n_tles {
        out.push(add_tle_noise(&cur, level, rng));
        cur = cur.propagate(dt_days);
    }
    out
}

/// sequence.generate_training_pair → (機動前序列, 機動後序列)
pub fn generate_training_pair(initial: &OrbitalElements, m: &ManeuverParams, n_before: usize, n_after: usize,
                              dt_days: f64, level: NoiseLevel, rng: &mut NpRng)
    -> (Vec<OrbitalElements>, Vec<OrbitalElements>) {
    let at = initial.propagate(m.delta_t_days);
    let pre_start_days = -((n_before as i64 - 1) as f64) * dt_days;
    let pre_start = initial.propagate(m.delta_t_days + pre_start_days);
    let pre = generate_sequence(&pre_start, n_before, dt_days, level, rng);
    let post_initial = apply_maneuver(&at, m);
    let post = generate_sequence(&post_initial.propagate(dt_days), n_after, dt_days, level, rng);
    (pre, post)
}

// ── TLE 格式 ─────────────────────────────────────────────────────────────────

fn checksum(line68: &str) -> u32 {
    line68.chars().take(68).map(|c| match c { '0'..='9' => c as u32 - '0' as u32, '-' => 1, _ => 0 }).sum::<u32>() % 10
}

/// 10ⁿ（正確捨入，同 C pow(10, n)）
fn pow10(n: i32) -> f64 {
    format!("1e{n}").parse().unwrap()
}

/// Python round(x)（回整數，半值取偶）
fn round_half_even(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// 8 字元指數欄 sXXXXXsD（0.XXXXX × 10^±D）
fn fmt_exp8(value: f64) -> String {
    if value == 0.0 {
        return " 00000-0".into();
    }
    let sign = if value >= 0.0 { ' ' } else { '-' };
    let v = value.abs();
    let mut exp = v.log10().floor() as i32 + 1;
    let mantissa = v / pow10(exp);
    let mut m_int = round_half_even(mantissa * 1e5);
    if m_int >= 100000 {
        m_int = m_int.div_euclid(10);
        exp += 1;
    }
    format!("{sign}{m_int:05}{}{}", if exp >= 0 { '+' } else { '-' }, exp.abs())
}

/// 10 字元 ndot 欄 s.DDDDDDDD
fn fmt_ndot(value: f64) -> String {
    let sign = if value >= 0.0 { ' ' } else { '-' };
    let s = format!("{:.8}", value.abs());
    let mut s = s.trim_start_matches('0').to_string();
    if s.is_empty() {
        s = "0".into();
    }
    if !s.starts_with('.') {
        s = match s.split_once('.') {
            Some((_, frac)) => format!(".{}", frac.chars().take(8).collect::<String>()),
            None => ".00000000".into(),
        };
    }
    let s: String = format!("{s}000000000").chars().take(9).collect();
    format!("{sign}{s}")
}

/// YYDDD.DDDDDDDD
fn epoch_str(epoch_us: i64) -> String {
    let t: DateTime<Utc> = DateTime::from_timestamp_micros(epoch_us).unwrap();
    let yr = t.year().rem_euclid(100);
    let secs = (t.hour() * 3600 + t.minute() * 60 + t.second()) as f64;
    let us = (t.nanosecond() / 1000) as f64;
    let frac = (secs + us / 1e6) / 86400.0;
    format!("{yr:02}{:012.8}", t.ordinal() as f64 + frac)
}

/// tle_catnr.encode_catnr：<100000 零填 5 位，否則 Alpha-5（I、O 不用）
pub fn encode_catnr(num: u32) -> String {
    const A5: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
    if num < 100000 {
        format!("{num:05}")
    } else {
        let k = (num / 10000) as usize - 10;
        format!("{}{:04}", A5.as_bytes().get(k).map(|&b| b as char).unwrap_or('?'), num % 10000)
    }
}

fn fit68(s: String) -> String {
    let n = s.chars().count();
    if n == 68 { s } else if n < 68 { format!("{s:<68}") } else { s.chars().take(68).collect() }
}

/// formatter.format_tle → (line0, line1, line2)
pub fn format_tle(el: &OrbitalElements, sat_name: &str, set_num: usize) -> (String, String, String) {
    let rev_num = 0;
    let intl_des8 = "26001A  ";
    let n = el.mean_motion_rev_day();
    let alt = el.alt_km();
    let ndot1 = if alt < 400.0 { 1e-4 * n } else if alt < 600.0 { 1e-5 * n } else { 1e-7 * n };
    let name24: String = sat_name.chars().take(24).collect();
    let line0 = format!("{name24:<24}");
    let cat = encode_catnr(el.norad_id);
    let l1 = fit68(format!("1 {cat}U {intl_des8} {} {} {} {} 0 {set_num:4}",
                           epoch_str(el.epoch_us), fmt_ndot(ndot1), fmt_exp8(0.0), fmt_exp8(el.bstar)));
    let line1 = format!("{l1}{}", checksum(&l1));
    let e = format!("{:.7}", el.ecc);
    let mut ecc_str: String = e.chars().skip(2).collect();
    if ecc_str.chars().count() != 7 {
        ecc_str = format!("{ecc_str:0<7}").chars().take(7).collect();
    }
    let l2 = fit68(format!("2 {cat} {:8.4} {:8.4} {ecc_str} {:8.4} {:8.4} {n:11.8}{rev_num:5}",
                           el.inc_deg, el.raan_deg, el.argp_deg, el.ma_deg));
    let line2 = format!("{l2}{}", checksum(&l2));
    (line0, line1, line2)
}

/// sequence.seq_to_tle_text：三行一組，以換行連接
pub fn seq_to_tle_text(seq: &[OrbitalElements], sat_name: &str) -> String {
    let mut lines = Vec::with_capacity(seq.len() * 3);
    for (i, el) in seq.iter().enumerate() {
        let (a, b, c) = format_tle(el, sat_name, i + 1);
        lines.extend([a, b, c]);
    }
    lines.join("\n")
}

// ── app ⑩ 批次 ──────────────────────────────────────────────────────────────

/// ⑩ 介面參數（預設同 app：10 顆、26 天、8 h、機動比例 0.5、500–600 km、52–55°、0.5–5 m/s、MEDIUM、seed 42）
#[derive(Debug, Clone)]
pub struct SynthParams {
    pub n_sat: usize,
    pub n_days: u32,
    pub cadence_h: f64,
    pub man_frac: f64,
    pub alt_lo: f64,
    pub alt_hi: f64,
    pub inc_lo: f64,
    pub inc_hi: f64,
    pub dv_lo: f64,
    pub dv_hi: f64,
    pub noise: NoiseLevel,
    pub seed: u64,
}

impl Default for SynthParams {
    fn default() -> Self {
        SynthParams { n_sat: 10, n_days: 26, cadence_h: 8.0, man_frac: 0.5, alt_lo: 500.0, alt_hi: 600.0,
                      inc_lo: 52.0, inc_hi: 55.0, dv_lo: 0.5, dv_hi: 5.0, noise: NoiseLevel::Medium, seed: 42 }
    }
}

#[derive(Debug, Clone)]
pub struct SynthResult {
    /// 下載用 TLE 文字（synthetic.tle）
    pub text: String,
    pub n_man: usize,
    pub n_tles: usize,
}

/// app ⑩：依參數產生 n_sat 顆合成衛星（NORAD 90000+k，起始 2026-05-01 UTC）
pub fn generate_batch(p: &SynthParams) -> SynthResult {
    let mut rng = NpRng::new(p.seed as u128);
    let dt = p.cadence_h / 24.0;
    let n_tles = 3.max(round_half_even(p.n_days as f64 / dt) as usize);
    let ep0 = chrono::NaiveDate::from_ymd_opt(2026, 5, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_micros();
    let mut texts = Vec::with_capacity(p.n_sat);
    let mut n_man = 0;
    for k in 0..p.n_sat {
        let sma = RE + rng.uniform(p.alt_lo, p.alt_hi);
        let ecc = rng.uniform(0.0, 0.002);
        let inc = rng.uniform(p.inc_lo, p.inc_hi);
        let raan = rng.uniform(0.0, 360.0);
        let argp = rng.uniform(0.0, 360.0);
        let ma = rng.uniform(0.0, 360.0);
        let bstar = rng.uniform(1e-5, 3e-4);
        let start = OrbitalElements { sma_km: sma, ecc, inc_deg: inc, raan_deg: raan, argp_deg: argp, ma_deg: ma,
                                      epoch_us: ep0, bstar, norad_id: 90000 + k as u32 };
        let seq = if rng.random() < p.man_frac {
            let mt = ManeuverType::ALL[rng.integers(ManeuverType::ALL.len() as u64) as usize];
            let dv = rng.uniform(p.dv_lo, p.dv_hi);
            let nd = p.n_days as f64;
            let delta_t = rng.uniform(nd * 0.3, nd * 0.7);
            let mp = ManeuverParams { maneuver_type: mt, dv_m_s: dv, delta_t_days: delta_t, dv_prograde_fraction: 1.0 };
            let (mut before, after) = generate_training_pair(&start, &mp, n_tles / 2, n_tles - n_tles / 2, dt, p.noise, &mut rng);
            n_man += 1;
            before.extend(after);
            before
        } else {
            generate_sequence(&start, n_tles, dt, p.noise, &mut rng)
        };
        texts.push(seq_to_tle_text(&seq, &format!("SYNTH-{}", 90000 + k)));
    }
    SynthResult { text: texts.join("\n"), n_man, n_tles }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::quality::test_util::golden;

    #[test]
    fn timedelta_rounding() {
        let g = golden("synth");
        for p in g["timedelta_us"].as_array().unwrap() {
            assert_eq!(timedelta_days_us(p[0].as_f64().unwrap()), p[1].as_i64().unwrap(), "{p}");
        }
    }

    #[test]
    fn batch_matches_python() {
        let g = golden("synth");
        let (mut n_lines, mut n_diff) = (0, 0);
        for c in g["cases"].as_array().unwrap() {
            let q = &c["params"];
            let f = |k: &str| q[k].as_f64().unwrap();
            let p = SynthParams {
                n_sat: q["n_sat"].as_u64().unwrap() as usize, n_days: q["n_days"].as_u64().unwrap() as u32,
                cadence_h: f("cadence"), man_frac: f("man_frac"), alt_lo: f("alt_lo"), alt_hi: f("alt_hi"),
                inc_lo: f("inc_lo"), inc_hi: f("inc_hi"), dv_lo: f("dv_lo"), dv_hi: f("dv_hi"),
                noise: NoiseLevel::parse(q["noise"].as_str().unwrap()).unwrap(), seed: q["seed"].as_u64().unwrap(),
            };
            let r = generate_batch(&p);
            assert_eq!((r.n_man as u64, r.n_tles as u64), (c["n_man"].as_u64().unwrap(), c["n_tles"].as_u64().unwrap()), "{q}");
            let want = c["text"].as_str().unwrap();
            let (gl, wl): (Vec<&str>, Vec<&str>) = (r.text.lines().collect(), want.lines().collect());
            assert_eq!(gl.len(), wl.len(), "{q} 行數");
            for (a, b) in gl.iter().zip(&wl) {
                if a != b {
                    if n_diff < 10 { eprintln!("差異：\n  rust {a}\n  py   {b}"); }
                    n_diff += 1;
                }
            }
            n_lines += gl.len();
        }
        eprintln!("合成 TLE：{n_lines} 行，不同 {n_diff} 行");
        assert_eq!(n_diff, 0);
    }
}
