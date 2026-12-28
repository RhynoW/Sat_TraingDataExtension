//! NRLMSIS 2.1 阻力殘差（atmospheric_drag.py）：逐轉換預測阻力 Δa、自我校準等效彈道係數 B_eff，
//! 殘差 = 實測 Δa − 阻力預測。密度取法：
//! - 單點：近地點高度＋TLE 當下星下點（球形地球近似），F10.7 用當日；
//! - 軌道平均（中位偏心率 < 0.01 且有 TLE 原文）：每個整點以 ≤ 該時刻之最新 TLE 沿一整圈取 18 點，
//!   NRLMSIS 平均（pymsis 回傳 float32，平均亦以 float32 成對加總），F10.7 用前一日；逐時密度梯形積分 ÷ dt。
//! ap(7) 依 NRLMSISE-00 定義由 3 小時 ap 組成，開關 9 = −1（風暴模式）。
//!
//! 逐位重現要點：SGP4 傳播時間依 Python sgp4 的 (jd − jdsatepoch)·1440 + (fr − jdsatepochF)·1440，
//! jdsatepochF 為 epoch 日小數捨入到 8 位；整點環上時刻的 jd 依 pandas to_julian_date 公式。

use super::msis21;
use super::num::{median, nanmedian};
use super::tle::{utc_date, Tle};
use chrono::{Datelike, NaiveDate, Timelike};
use std::collections::HashMap;

pub const RE: f64 = 6378.137;
pub const MU: f64 = 398_600.4418;
pub const ORBIT_RING_N: usize = 18;
pub const ORBIT_AVG_MAX_ECC: f64 = 0.01;
pub const ORBIT_AVG_MAX_GAP_D: f64 = 7.0;
pub const WGS_F: f64 = 1.0 / 298.257223563;
const NS: i64 = 1_000_000_000;
const NS_H: i64 = 3600 * NS;
const NS_DAY: i64 = 24 * NS_H;

// ── 太空天氣 ────────────────────────────────────────────────────────────────

/// space_weather_ap.csv（CelesTrak SW）：日值 (F10.7_OBS, F10.7_OBS_CENTER81, AP_AVG) 與 3 小時 ap 序列
#[derive(Debug, Clone, Default)]
pub struct SpaceWeather {
    daily: HashMap<NaiveDate, (f64, f64, f64)>,
    /// (區間起始 UTC 奈秒, ap)，依時間排序
    ap3h: Vec<(i64, f64)>,
}

impl SpaceWeather {
    pub fn from_csv(text: &str) -> Self {
        let mut lines = text.lines();
        let head: Vec<&str> = lines.next().unwrap_or("").split(',').map(str::trim).collect();
        let ix = |k: &str| head.iter().position(|h| *h == k);
        let (i_date, i_f, i_ap) = (ix("DATE"), ix("F10.7_OBS"), ix("AP_AVG"));
        let i_f81 = ix("F10.7_OBS_CENTER81").or(i_f);
        let i_ap3: Vec<Option<usize>> = (1..=8).map(|k| ix(&format!("AP{k}"))).collect();
        let has_ap3 = i_ap3.iter().all(Option::is_some);
        let num = |v: &[&str], i: Option<usize>| -> f64 {
            i.and_then(|i| v.get(i)).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(f64::NAN)
        };
        let mut sw = SpaceWeather::default();
        for line in lines {
            let v: Vec<&str> = line.split(',').collect();
            let Some(d) = i_date.and_then(|i| v.get(i)).and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
            else { continue };
            sw.daily.insert(d, (num(&v, i_f), num(&v, i_f81), num(&v, i_ap)));
            if has_ap3 {
                let t0 = d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() * NS;
                for (k, i) in i_ap3.iter().enumerate() {
                    sw.ap3h.push((t0 + k as i64 * 3 * NS_H, num(&v, *i)));
                }
            }
        }
        sw.ap3h.sort_by_key(|p| p.0);
        sw
    }

    /// _sw_arrays：(F10.7, F10.7 81 日均, 日均 Ap)；查無日期用 (120, 120, 10)，NaN 依序補 120／F10.7／10
    pub fn day(&self, t_ns: i64) -> (f64, f64, f64) {
        let (f, fa, a) = self.daily.get(&utc_date(t_ns)).copied().unwrap_or((120.0, 120.0, 10.0));
        let f = if f.is_nan() { 120.0 } else { f };
        let fa = if fa.is_nan() { f } else { fa };
        let a = if a.is_nan() { 10.0 } else { a };
        (f, fa, a)
    }

    /// _ap7_array：[日均 Ap, 當下, −3h, −6h, −9h, −12～−33h 均值, −36～−57h 均值]；缺值以日均 Ap 補。
    /// 無 3 小時資料時回傳 None（呼叫端改用日均 Ap、非風暴模式）。
    pub fn ap7(&self, t_ns: i64, daily_ap: f64) -> Option<[f64; 7]> {
        if self.ap3h.is_empty() { return None; }
        let n = self.ap3h.len() as i64;
        let bin = t_ns.div_euclid(3 * NS_H) * 3 * NS_H;
        let pos = self.ap3h.partition_point(|p| p.0 <= bin) as i64 - 1;
        let v = |i: i64| self.ap3h[i as usize].1;
        let mut out = [f64::NAN; 7];
        out[0] = daily_ap;
        for lag in 0..4 {
            let i = pos - lag;
            if i >= 0 && i < n { out[lag as usize + 1] = v(i); }
        }
        if pos >= 0 {
            let nanmean = |lo: i64, hi: i64| -> f64 {
                let s: Vec<f64> = (lo..=hi).map(|i| { let x = v(i); if x.is_nan() { 0.0 } else { x } }).collect();
                let c = (lo..=hi).filter(|&i| !v(i).is_nan()).count();
                if c == 0 { f64::NAN } else { super::num::np_sum(&s) / c as f64 }
            };
            let (lo, hi) = ((pos - 11).max(0), pos - 4);
            if hi >= lo { out[5] = nanmean(lo, hi); }
            let (lo, hi) = ((pos - 19).max(0), pos - 12);
            if hi >= lo { out[6] = nanmean(lo, hi); }
        }
        for x in out.iter_mut() { if x.is_nan() { *x = daily_ap; } }
        Some(out)
    }
}

// ── 指數縮放修正 Bessel 函數 e^{−z}·I_ν(z)（scipy.special.ive，ν = 0, 1） ──────

/// e^{−z}·I_ν(z)，z ≥ 0：z ≤ 50 用冪級數（全正項、無相消），其上用漸近展開
pub fn ive(nu: u32, z: f64) -> f64 {
    if z == 0.0 { return if nu == 0 { 1.0 } else { 0.0 }; }
    if z <= 50.0 {
        let h = 0.5 * z;
        let q = h * h;
        let mut term = if nu == 0 { 1.0 } else { h };
        let mut sum = term;
        let mut k = 1.0;
        loop {
            term *= q / (k * (k + nu as f64));
            sum += term;
            if term < sum * 1e-17 { break; }
            k += 1.0;
        }
        sum * (-z).exp()
    } else {
        let mu = 4.0 * (nu * nu) as f64;
        let mut term = 1.0;
        let mut sum = 1.0;
        for k in 1..40 {
            let kk = k as f64;
            term *= -(mu - (2.0 * kk - 1.0).powi(2)) / (kk * 8.0 * z);
            sum += term;
            if term.abs() < 1e-17 * sum.abs() { break; }
        }
        sum / (2.0 * std::f64::consts::PI * z).sqrt()
    }
}

// ── SGP4（與 Python sgp4 Satrec 對齊） ──────────────────────────────────────

pub struct Satrec {
    c: sgp4::Constants,
    jdsatepoch: f64,
    jdsatepoch_f: f64,
}

impl Satrec {
    /// Satrec.twoline2rv（WGS72、improved 模式）
    pub fn new(line1: &str, line2: &str) -> Option<Self> {
        let el = sgp4::Elements::from_tle(None, line1.as_bytes(), line2.as_bytes()).ok()?;
        let d2r = std::f64::consts::PI / 180.0;
        let no_kozai = el.mean_motion / (1440.0 / (2.0 * std::f64::consts::PI));
        let c = sgp4::Constants::new(sgp4::WGS72, sgp4::iau_epoch_to_sidereal_time, el.epoch(), el.drag_term,
            sgp4::Orbit::from_kozai_elements(&sgp4::WGS72, el.inclination * d2r, el.right_ascension * d2r,
                el.eccentricity, el.argument_of_perigee * d2r, el.mean_anomaly * d2r, no_kozai).ok()?).ok()?;
        // epoch：年（2 位）＋年積日（含小數）；jdsatepoch 為當日 0 時 JD，jdsatepochF 為日小數捨入到 8 位
        let yy: i32 = line1.get(18..20)?.trim().parse().ok()?;
        let days: f64 = line1.get(20..32)?.trim().parse().ok()?;
        let year = if yy < 57 { 2000 + yy } else { 1900 + yy };
        let di = days.floor();
        let d0 = NaiveDate::from_ymd_opt(year, 1, 1)? + chrono::Duration::days(di as i64 - 1);
        let jdsatepoch = jday_midnight(d0.year(), d0.month(), d0.day());
        let jdsatepoch_f = ((days - di) * 1e8).round() / 1e8;
        Some(Satrec { c, jdsatepoch, jdsatepoch_f })
    }

    /// sat.sgp4(jd, fr)：TEME 位置 (km)；錯誤回傳 None
    pub fn sgp4(&self, jd: f64, fr: f64) -> Option<[f64; 3]> {
        let tsince = (jd - self.jdsatepoch) * 1440.0 + (fr - self.jdsatepoch_f) * 1440.0;
        self.c.propagate(sgp4::MinutesSinceEpoch(tsince)).ok().map(|p| p.position)
    }

    /// sat.sgp4(jd, fr)：TEME 位置 (km)、速度 (km/s)；錯誤回傳 None
    pub fn sgp4_rv(&self, jd: f64, fr: f64) -> Option<([f64; 3], [f64; 3])> {
        let tsince = (jd - self.jdsatepoch) * 1440.0 + (fr - self.jdsatepoch_f) * 1440.0;
        self.c.propagate(sgp4::MinutesSinceEpoch(tsince)).ok().map(|p| (p.position, p.velocity))
    }
}

/// sgp4.api.jday 的日期部分（當日 0 時 JD）
fn jday_midnight(y: i32, m: u32, d: u32) -> f64 {
    let (y, m, d) = (y as f64, m as f64, d as f64);
    367.0 * y - (7.0 * (y + ((m + 9.0) / 12.0).floor()) * 0.25).floor() + (275.0 * m / 9.0).floor() + d + 1721013.5
}

fn parts(t_ns: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp(t_ns.div_euclid(NS), t_ns.rem_euclid(NS) as u32).unwrap().naive_utc()
}

/// sgp4.api.jday(年, 月, 日, 時, 分, 秒 + 微秒/1e6)
pub(super) fn jday(t_ns: i64) -> (f64, f64) {
    let t = parts(t_ns);
    let sec = t.second() as f64 + (t.nanosecond() / 1000) as f64 / 1e6;
    (jday_midnight(t.year(), t.month(), t.day()), (sec + t.minute() as f64 * 60.0 + t.hour() as f64 * 3600.0) / 86400.0)
}

/// pandas DatetimeIndex.to_julian_date
fn to_julian_date(t_ns: i64) -> f64 {
    let t = parts(t_ns);
    let (mut y, mut m) = (t.year() as f64, t.month() as f64);
    if m < 3.0 { y -= 1.0; m += 12.0; }
    let ns = t.nanosecond();
    let (us, nsr) = ((ns / 1000) as f64, (ns % 1000) as f64);
    t.day() as f64 + ((153.0 * m - 457.0) / 5.0).trunc() + 365.0 * y + (y / 4.0).floor() - (y / 100.0).floor()
        + (y / 400.0).floor() + 1_721_118.5
        + (t.hour() as f64 + t.minute() as f64 / 60.0 + t.second() as f64 / 3600.0 + us / 3600.0 / 1e6 + nsr / 3600.0 / 1e9) / 24.0
}

/// Python 的 x % 360.0（結果與除數同號）
fn pmod(x: f64, m: f64) -> f64 { x.rem_euclid(m) }

/// _subsat_latlon：TLE 當下星下點 (緯度, 經度)（度，球形地球）；傳播失敗為 (0, 0)
pub fn subsat_latlon(t_ns: i64, line1: Option<&str>, line2: Option<&str>) -> (f64, f64) {
    let (Some(l1), Some(l2)) = (line1, line2) else { return (0.0, 0.0) };
    if l1.is_empty() || l2.is_empty() { return (0.0, 0.0); }
    let Some(sat) = Satrec::new(l1, l2) else { return (0.0, 0.0) };
    let (jd, fr) = jday(t_ns);
    let Some([x, y, z]) = sat.sgp4(jd, fr) else { return (0.0, 0.0) };
    let tt = ((jd - 2451545.0) + fr) / 36525.0;
    let gmst = 280.46061837 + 360.98564736629 * (jd - 2451545.0 + fr) + 0.000387933 * tt.powi(2);
    let g = pmod(gmst, 360.0).to_radians();
    let xe = g.cos() * x + g.sin() * y;
    let ye = -g.sin() * x + g.cos() * y;
    (z.atan2(xe.hypot(ye)).to_degrees(), ye.atan2(xe).to_degrees())
}

/// _teme_to_geodetic：(大地緯度°, 經度°, 大地高度 km)（Bowring 一次迭代）
fn teme_to_geodetic(x: f64, y: f64, z: f64, gmst: f64) -> (f64, f64, f64) {
    let (c, sn) = (gmst.cos(), gmst.sin());
    let (xe, ye) = (c * x + sn * y, -sn * x + c * y);
    let lon = ye.atan2(xe).to_degrees();
    let p = xe.hypot(ye);
    let (a, f) = (RE, WGS_F);
    let b = a * (1.0 - f);
    let e2 = f * (2.0 - f);
    let ep2 = (a * a - b * b) / (b * b);
    let th = (z * a).atan2(p * b);
    let lat = (z + ep2 * b * th.sin().powi(3)).atan2(p - e2 * a * th.cos().powi(3));
    let alt = p / lat.cos() - a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
    (lat.to_degrees(), lon, alt)
}

/// 單點 NRLMSIS 質量密度（float32 結果）
fn rho_point(sw: &SpaceWeather, t_ns: i64, f107: f64, fa: f64, a_d: f64, lon: f64, lat: f64, alt: f64) -> f32 {
    let (ap, storm) = match sw.ap7(t_ns, a_d) { Some(ap) => (ap, true), None => ([a_d; 7], false) };
    msis21::mass_density(t_ns, lon, lat, alt, f107, fa, &ap, storm) as f32
}

/// numpy float32 成對加總（同 num::np_sum，累加型別為 f32）
fn np_sum_f32(a: &[f32]) -> f32 {
    let n = a.len();
    if n < 8 {
        let mut r = 0.0f32;
        for &x in a { r += x; }
        r
    } else if n <= 128 {
        let mut r = [0.0f32; 8];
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
        np_sum_f32(&a[..n2]) + np_sum_f32(&a[n2..])
    }
}

/// orbit_avg_density_hourly：各整點（UTC 奈秒）之軌道平均密度；失敗為 NaN
pub fn orbit_avg_density_hourly(ep: &[i64], line1: &[Option<String>], line2: &[Option<String>], a_km: &[f64],
                                hours: &[i64], sw: &SpaceWeather) -> Vec<f64> {
    let n = ORBIT_RING_N;
    let frac: Vec<f64> = (0..n).map(|k| (k as f64 - (n as f64 - 1.0) / 2.0) / n as f64).collect();
    let mut sats: HashMap<usize, Option<Satrec>> = HashMap::new();
    let mut rho = vec![f64::NAN; hours.len()];
    for (hi, &h) in hours.iter().enumerate() {
        let j = (ep.partition_point(|&t| t <= h) as i64 - 1).clamp(0, ep.len() as i64 - 1) as usize;
        let sat = sats.entry(j).or_insert_with(|| match (line1[j].as_deref(), line2[j].as_deref()) {
            (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() => Satrec::new(a, b),
            _ => None,
        });
        let Some(sat) = sat.as_ref() else { continue };
        let period_s = 2.0 * std::f64::consts::PI * (a_km[j].powf(3.0) / MU).sqrt();
        let mut pts = Vec::with_capacity(n);
        for &fk in &frac {
            let tt = h + (fk * period_s * 1e9) as i64;
            let jd = to_julian_date(tt);
            let jd_i = (jd - 0.5).floor() + 0.5;
            let Some([x, y, z]) = sat.sgp4(jd_i, jd - jd_i) else { break };
            let t = (jd - 2451545.0) / 36525.0;
            let gm = pmod(280.46061837 + 360.98564736629 * (jd - 2451545.0) + 0.000387933 * t.powi(2), 360.0).to_radians();
            pts.push(teme_to_geodetic(x, y, z, gm));
        }
        if pts.len() < n || !pts.iter().all(|p| p.2.is_finite()) || !(pts.iter().map(|p| p.2).fold(f64::INFINITY, f64::min) > 80.0) {
            continue;
        }
        let (_, fa, a_d) = sw.day(h);
        let (f_prev, _, _) = sw.day(h - NS_DAY);
        let r: Vec<f32> = pts.iter().map(|&(la, lo, al)| rho_point(sw, h, f_prev, fa, a_d, lo, la, al.clamp(80.0, 1000.0))).collect();
        rho[hi] = (np_sum_f32(&r) / n as f32) as f64;
    }
    rho
}

/// numpy.interp（純量 x；超出範圍取端點值）
fn interp(x: f64, xp: &[f64], fp: &[f64]) -> f64 {
    let n = xp.len();
    if x <= xp[0] { return fp[0]; }
    if x >= xp[n - 1] { return fp[n - 1]; }
    let j = xp.partition_point(|&v| v <= x) - 1;
    if x == xp[j] { return fp[j]; }
    let slope = (fp[j + 1] - fp[j]) / (xp[j + 1] - xp[j]);
    let r = slope * (x - xp[j]) + fp[j];
    if r.is_nan() { slope * (x - xp[j + 1]) + fp[j + 1] } else { r }
}

/// _orbit_avg_rho_eff：各轉換 [t_i, t_{i+1}] 的時間平均軌道密度；長空窗或整點失敗為 NaN
pub fn orbit_avg_rho_eff(ep: &[i64], line1: &[Option<String>], line2: &[Option<String>], a: &[f64], sw: &SpaceWeather) -> Vec<f64> {
    let ts: Vec<f64> = ep.iter().map(|&t| t as f64 / 1e9).collect();
    let dt: Vec<f64> = ep.windows(2).map(|w| (w[1] - w[0]) as f64 / 1e9).collect();
    let short: Vec<bool> = dt.iter().map(|&d| d <= ORBIT_AVG_MAX_GAP_D * 86400.0).collect();
    let mut hrs = std::collections::BTreeSet::new();
    for i in (0..dt.len()).filter(|&i| short[i]) {
        let h0 = (ts[i] / 3600.0).floor() as i64 - 1;
        let h1 = (ts[i + 1] / 3600.0).ceil() as i64 + 1;
        hrs.extend(h0..=h1);
    }
    let mut out = vec![f64::NAN; dt.len()];
    if hrs.is_empty() { return out; }
    let hs: Vec<i64> = hrs.into_iter().collect();
    let hours: Vec<i64> = hs.iter().map(|h| h * 3600 * NS).collect();
    let rho_h = orbit_avg_density_hourly(ep, line1, line2, a, &hours, sw);
    let (th, rho): (Vec<f64>, Vec<f64>) = hs.iter().zip(&rho_h).filter(|(_, r)| r.is_finite())
        .map(|(&h, &r)| (h as f64 * 3600.0, r)).unzip();
    if th.len() < 2 { return out; }
    let mut cum = vec![0.0];
    let mut acc = 0.0;
    for k in 1..th.len() {
        acc += 0.5 * (rho[k] + rho[k - 1]) * (th[k] - th[k - 1]);
        cum.push(acc);
    }
    let (t_first, t_last) = (th[0], *th.last().unwrap());
    for i in (0..dt.len()).filter(|&i| short[i]) {
        if ts[i] < t_first - 3600.0 || ts[i + 1] > t_last + 3600.0 { continue; }
        let sel: Vec<f64> = th.iter().copied().filter(|&v| v >= ts[i] - 3600.0 && v <= ts[i + 1] + 3600.0).collect();
        if sel.len() < 2 || sel.windows(2).map(|w| w[1] - w[0]).fold(f64::NEG_INFINITY, f64::max) > 3.0 * 3600.0 { continue; }
        let integ = interp(ts[i + 1], &th, &cum) - interp(ts[i], &th, &cum);
        out[i] = if dt[i] > 0.0 { integ / dt[i] } else { f64::NAN };
    }
    out
}

// ── 阻力殘差 ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct DragResidual {
    pub epoch_ns: Vec<i64>,
    pub da_km: Vec<f64>,
    pub pred: Vec<f64>,
    pub resid: Vec<f64>,
    pub rho: Vec<f64>,
    pub alt_km: Vec<f64>,
    pub b_eff: f64,
    pub density_method: &'static str,
    pub n_orbit_avg: usize,
}

/// drag_residual：df 依 epoch 排序（穩定）；少於 4 筆回傳 None（Python 回傳空表）
pub fn drag_residual(df: &[Tle], sw: &SpaceWeather) -> Option<DragResidual> {
    let mut d = df.to_vec();
    d.sort_by_key(|t| t.epoch_ns);
    if d.len() < 4 { return None; }
    let n = d.len();
    let a: Vec<f64> = d.iter().map(|t| t.sma_km).collect();
    let e: Vec<f64> = d.iter().map(|t| t.ecc).collect();
    let ep: Vec<i64> = d.iter().map(|t| t.epoch_ns).collect();
    let l1: Vec<Option<String>> = d.iter().map(|t| t.line1.clone()).collect();
    let l2: Vec<Option<String>> = d.iter().map(|t| t.line2.clone()).collect();
    let dt_s: Vec<f64> = ep.windows(2).map(|w| (w[1] - w[0]) as f64 / 1e9).collect();
    let da: Vec<f64> = a.windows(2).map(|w| w[1] - w[0]).collect();
    let m = n - 1;
    let alt_p: Vec<f64> = (0..m).map(|i| (a[i] * (1.0 - e[i]) - RE).clamp(80.0, 1000.0)).collect();
    let mut rho_p: Vec<f64> = (0..m).map(|i| {
        let (lat, lon) = subsat_latlon(ep[i], l1[i].as_deref(), l2[i].as_deref());
        let (f, fa, ad) = sw.day(ep[i]);
        rho_point(sw, ep[i], f, fa, ad, lon, lat, alt_p[i]) as f64
    }).collect();
    let mut n_orbit = 0;
    if nanmedian(&e) < ORBIT_AVG_MAX_ECC {
        let rho_o = orbit_avg_rho_eff(&ep, &l1, &l2, &a, sw);
        for i in 0..m {
            if rho_o[i].is_finite() && rho_o[i] > 0.0 { rho_p[i] = rho_o[i]; n_orbit += 1; }
        }
    }
    let h = 50.0;
    let s: Vec<f64> = (0..m).map(|i| {
        let z = (a[i] * e[i] / h).clamp(0.0, 1e6);
        let geom = ive(0, z) + 2.0 * e[i] * ive(1, z);
        rho_p[i] * (MU * a[i]).sqrt() * dt_s[i] * geom
    }).collect();
    let ratios: Vec<f64> = (0..m).filter(|&i| s[i].is_finite() && s[i] > 0.0 && da[i].is_finite())
        .map(|i| -da[i] / s[i]).filter(|&r| r > 0.0).collect();
    let b_eff = if ratios.is_empty() { 0.0 } else { median(&ratios) };
    let pred: Vec<f64> = s.iter().map(|&v| -b_eff * v).collect();
    let resid: Vec<f64> = (0..m).map(|i| da[i] - pred[i]).collect();
    Some(DragResidual {
        epoch_ns: ep[1..].to_vec(), da_km: da, pred, resid, rho: rho_p, alt_km: alt_p, b_eff,
        density_method: if n_orbit > 0 { "orbit_avg" } else { "point" }, n_orbit_avg: n_orbit,
    })
}

/// is_reentry_decay：近 45 天近地點極低（<150 km），或 <350 km 且下降率 < −2 km/日
pub fn is_reentry_decay(df: &[Tle]) -> bool {
    let mut d = df.to_vec();
    d.sort_by_key(|t| t.epoch_ns);
    if d.len() < 5 { return false; }
    let rp: Vec<f64> = d.iter().map(|t| t.sma_km * (1.0 - t.ecc) - RE).collect();
    let t0 = d[0].epoch_ns;
    let td: Vec<f64> = d.iter().map(|t| (t.epoch_ns - t0) as f64 / 1e9 / 86400.0).collect();
    let last = *td.last().unwrap();
    let mut rec: Vec<usize> = (0..d.len()).filter(|&i| td[i] >= last - 45.0).collect();
    if rec.len() < 4 { rec = (0..d.len()).collect(); }
    let rp_r: Vec<f64> = rec.iter().map(|&i| rp[i]).collect();
    let t_r: Vec<f64> = rec.iter().map(|&i| td[i]).collect();
    let now = if rec.len() >= 5 { median(&rp_r[rp_r.len() - 5..]) } else { *rp.last().unwrap() };
    let rate = if rec.len() >= 2 {
        let nn = t_r.len() as f64;
        let (xm, ym) = (t_r.iter().sum::<f64>() / nn, rp_r.iter().sum::<f64>() / nn);
        let (mut sxy, mut sxx) = (0.0, 0.0);
        for k in 0..t_r.len() { sxy += (t_r[k] - xm) * (rp_r[k] - ym); sxx += (t_r[k] - xm).powi(2); }
        sxy / sxx
    } else { 0.0 };
    now < 150.0 || (now < 350.0 && rate < -2.0)
}

/// compute_drag_series（報表用）：阻力殘差＋再入旗標，丟棄殘差為 NaN 的列；少於 5 筆為 None
pub fn compute_drag_series(df: &[Tle], sw: &SpaceWeather) -> Option<(super::events::DragSeries, DragResidual)> {
    if df.len() < 5 { return None; }
    let dr = drag_residual(df, sw)?;
    let reentry = is_reentry_decay(df);
    let keep: Vec<usize> = (0..dr.resid.len()).filter(|&i| !dr.resid[i].is_nan()).collect();
    let s = super::events::DragSeries {
        epoch_ns: keep.iter().map(|&i| dr.epoch_ns[i]).collect(),
        da_km: keep.iter().map(|&i| dr.da_km[i]).collect(),
        resid: keep.iter().map(|&i| dr.resid[i]).collect(),
        reentry,
    };
    Some((s, dr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{bools, col, f64s, i64s};
    use crate::maneuver::golden::{case_ids, dir, load_case};
    use crate::maneuver::tle::{dedup_near, test_util::*, window};

    pub fn sw_ref() -> SpaceWeather {
        SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap())
    }

    #[test]
    fn ive_matches_scipy() {
        // scipy.special.ive 參考值
        for (nu, z, want) in [(0, 0.014, 0.9861458636344391), (1, 0.014, 0.006902851926949994),
                              (0, 1.4, 0.383062515395487), (1, 1.4, 0.2185075923897756),
                              (0, 30.0, 0.07314594648223727), (1, 30.0, 0.07191633059864756),
                              (0, 364.0, 0.020917449012253692), (1, 364.0, 0.02088869646413482)] {
            let got = ive(nu, z);
            assert!(((got - want) / want).abs() < 1e-14, "ive({nu}, {z}) = {got} vs {want}");
        }
    }

    #[test]
    fn drag_matches_python() {
        let sw = sw_ref();
        let mut worst = 0.0f64;
        for id in case_ids() {
            let c = load_case(id);
            let g = &c["drag"];
            let (d0, d1) = dates(&c);
            let df = dedup_near(&window(&rows_from(&c["input"]["tle_window"]), d0, d1));
            let got = compute_drag_series(&df, &sw);
            if g.is_null() { assert!(got.is_none(), "{id}：Python 無阻力序列"); continue; }
            let (s, dr) = got.expect("Rust 無阻力序列");
            assert_eq!(s.epoch_ns, i64s(col(g, "epoch_ns")), "{id} epoch");
            assert_eq!(s.reentry, bools(col(g, "reentry"))[0], "{id} reentry");
            let attrs = &g["attrs"];
            assert_eq!(dr.density_method, attrs["density_method"].as_str().unwrap(), "{id} density_method");
            assert_eq!(dr.n_orbit_avg as u64, attrs["n_orbit_avg"].as_u64().unwrap(), "{id} n_orbit_avg");
            let rel = |a: f64, b: f64| if a == b { 0.0 } else { (a - b).abs() / b.abs().max(1e-300) };
            let wb = rel(dr.b_eff, attrs["B_eff"].as_f64().unwrap());
            let want = f64s(col(g, "drag_resid_da"));
            let da = f64s(col(g, "da_km"));
            // 殘差以 |Δa| 尺度比較（殘差本身可近 0）
            let wr = (0..want.len()).map(|i| (s.resid[i] - want[i]).abs() / da[i].abs().max(want[i].abs()).max(1e-3))
                .fold(0.0, f64::max);
            let exact = (0..want.len()).filter(|&i| s.resid[i] == want[i]).count();
            eprintln!("{id}：{} 筆、逐位相同 {exact}，B_eff 相對差 {wb:e}、殘差最大差（÷|Δa|）{wr:e}，{} {}",
                      want.len(), dr.density_method, dr.n_orbit_avg);
            assert!(wb < 1e-5 && wr < 1e-5, "{id} 誤差過大");
            // 事件門檻（|殘差| > 0.30 km）觸發必須完全相同
            for i in 0..want.len() {
                assert_eq!(s.resid[i].abs() > 0.30, want[i].abs() > 0.30, "{id} 第 {i} 筆門檻判定不同");
            }
            worst = worst.max(wb).max(wr);
        }
        eprintln!("全部樣本最大誤差 {worst:e}");
    }
}
