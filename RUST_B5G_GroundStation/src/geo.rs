//! 幾何與座標：SGP4 傳播（沿用 RUST_SatDashboard physics.rs 的做法）、TEME→ECEF、站心方位仰角、
//! 斜距變化率、WGS84 大地↔ECEF、TWD97 TM2（內政部 DTM 的平面座標）正算。

use chrono::{DateTime, NaiveDateTime, Utc};

pub const A_WGS84: f64 = 6378.137; // km
const F_WGS84: f64 = 1.0 / 298.257223563;
pub const E2: f64 = F_WGS84 * (2.0 - F_WGS84);
/// 地球自轉角速度（rad/s）
const OMEGA_E: f64 = 7.292_115_146_706_979e-5;

/// SGP4 傳播器
pub struct Propagator {
    constants: sgp4::Constants,
    pub epoch: NaiveDateTime,
}

/// 修正 TLE 行末檢查碼（Rust sgp4 crate 會驗證；手動輸入的 TLE 常有檢查碼錯誤）
fn fix_checksum(line: &str) -> String {
    let b = line.as_bytes();
    if b.len() < 69 {
        return line.to_string();
    }
    let sum: u32 = b[..68]
        .iter()
        .map(|&c| match c {
            b'0'..=b'9' => (c - b'0') as u32,
            b'-' => 1,
            _ => 0,
        })
        .sum();
    let mut s = line[..68].to_string();
    s.push(char::from(b'0' + (sum % 10) as u8));
    s
}

impl Propagator {
    pub fn from_tle(line1: &str, line2: &str) -> Option<Self> {
        let l1 = fix_checksum(line1.trim_end());
        let l2 = fix_checksum(line2.trim_end());
        let el = sgp4::Elements::from_tle(None, l1.as_bytes(), l2.as_bytes()).ok()?;
        let constants = sgp4::Constants::from_elements_afspc_compatibility_mode(&el).ok()?;
        Some(Self { constants, epoch: el.datetime })
    }

    /// TEME 位置、速度（km、km/s）
    pub fn teme(&self, t: &DateTime<Utc>) -> Option<([f64; 3], [f64; 3])> {
        let ns = (t.naive_utc() - self.epoch).num_nanoseconds()?;
        let p = self.constants.propagate(sgp4::MinutesSinceEpoch(ns as f64 / 60e9)).ok()?;
        let r = p.position;
        let mag2 = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
        (r.iter().all(|v| v.is_finite()) && mag2 >= 6378.135 * 6378.135).then_some((r, p.velocity))
    }

    /// ECEF 位置、速度（km、km/s；速度已扣掉地球自轉）
    pub fn ecef(&self, t: &DateTime<Utc>) -> Option<([f64; 3], [f64; 3])> {
        let (r, v) = self.teme(t)?;
        let g = gmst_rad(t);
        let re = rot_z(&r, g);
        let ve0 = rot_z(&v, g);
        // v_ecef = R·v_teme − ω × r_ecef
        let ve = [ve0[0] + OMEGA_E * re[1], ve0[1] - OMEGA_E * re[0], ve0[2]];
        Some((re, ve))
    }
}

fn rot_z(r: &[f64; 3], g: f64) -> [f64; 3] {
    let (s, c) = g.sin_cos();
    [c * r[0] + s * r[1], -s * r[0] + c * r[1], r[2]]
}

pub fn julian_date(t: &DateTime<Utc>) -> f64 {
    t.timestamp() as f64 / 86400.0 + t.timestamp_subsec_nanos() as f64 / 86400e9 + 2440587.5
}

/// GMST（弧度；IAU 1982 形式，與 TEME 定義一致）
pub fn gmst_rad(t: &DateTime<Utc>) -> f64 {
    let d = julian_date(t) - 2451545.0;
    let tc = d / 36525.0;
    let deg = (280.46061837 + 360.98564736629 * d + 0.000387933 * tc * tc - tc * tc * tc / 38710000.0).rem_euclid(360.0);
    deg.to_radians()
}

/// 大地座標（度、度、km 橢球高）→ ECEF km
pub fn llh_to_ecef(lat: f64, lon: f64, h_km: f64) -> [f64; 3] {
    let (sl, cl) = lat.to_radians().sin_cos();
    let (so, co) = lon.to_radians().sin_cos();
    let n = A_WGS84 / (1.0 - E2 * sl * sl).sqrt();
    [(n + h_km) * cl * co, (n + h_km) * cl * so, (n * (1.0 - E2) + h_km) * sl]
}

/// ECEF km → [lat°, lon°, h km]
pub fn ecef_to_llh(r: &[f64; 3]) -> [f64; 3] {
    let lon = r[1].atan2(r[0]);
    let p = (r[0] * r[0] + r[1] * r[1]).sqrt();
    let mut lat = r[2].atan2(p * (1.0 - E2));
    let mut h = 0.0;
    for _ in 0..6 {
        let sl = lat.sin();
        let n = A_WGS84 / (1.0 - E2 * sl * sl).sqrt();
        h = if lat.cos().abs() > 1e-9 { p / lat.cos() - n } else { r[2].abs() / (1.0 - E2) - n };
        lat = r[2].atan2(p * (1.0 - E2 * n / (n + h)));
    }
    [lat.to_degrees(), lon.to_degrees(), h]
}

/// 地面站（ECEF 原點＋ENU 旋轉）
#[derive(Clone, Copy, Debug)]
pub struct Observer {
    pub o: [f64; 3],
    sl: f64,
    cl: f64,
    so: f64,
    co: f64,
}

/// 站心觀測量
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub az: f64,
    pub el: f64,
    pub range_km: f64,
    /// 斜距變化率 km/s（正＝遠離）
    pub rate_km_s: f64,
}

impl Observer {
    pub fn new(lat: f64, lon: f64, h_km: f64) -> Self {
        let (sl, cl) = lat.to_radians().sin_cos();
        let (so, co) = lon.to_radians().sin_cos();
        Self { o: llh_to_ecef(lat, lon, h_km), sl, cl, so, co }
    }

    pub fn enu(&self, r: &[f64; 3]) -> [f64; 3] {
        let (dx, dy, dz) = (r[0] - self.o[0], r[1] - self.o[1], r[2] - self.o[2]);
        [
            -self.so * dx + self.co * dy,
            -self.sl * self.co * dx - self.sl * self.so * dy + self.cl * dz,
            self.cl * self.co * dx + self.cl * self.so * dy + self.sl * dz,
        ]
    }

    pub fn look(&self, r: &[f64; 3], v: &[f64; 3]) -> Look {
        let [e, n, u] = self.enu(r);
        let rng = (e * e + n * n + u * u).sqrt().max(1e-6);
        let d = [r[0] - self.o[0], r[1] - self.o[1], r[2] - self.o[2]];
        let rate = (d[0] * v[0] + d[1] * v[1] + d[2] * v[2]) / rng;
        Look {
            az: e.atan2(n).to_degrees().rem_euclid(360.0),
            el: (u / rng).clamp(-1.0, 1.0).asin().to_degrees(),
            range_km: rng,
            rate_km_s: rate,
        }
    }
}

/// TWD97 TM2（中央經線 121°E、k0 0.9999、東偏 250 km；GRS80 ≈ WGS84）正算：度 → (E, N) 公尺
pub fn tm2(lat: f64, lon: f64) -> (f64, f64) {
    const A: f64 = 6378137.0;
    const K0: f64 = 0.9999;
    const FE: f64 = 250000.0;
    let lon0 = 121f64.to_radians();
    let e2 = E2;
    let ep2 = e2 / (1.0 - e2);
    let phi = lat.to_radians();
    let (s, c) = phi.sin_cos();
    let t = s / c;
    let n = A / (1.0 - e2 * s * s).sqrt();
    let tt = t * t;
    let cc = ep2 * c * c;
    let aa = (lon.to_radians() - lon0) * c;
    let e4 = e2 * e2;
    let e6 = e4 * e2;
    let m = A
        * ((1.0 - e2 / 4.0 - 3.0 * e4 / 64.0 - 5.0 * e6 / 256.0) * phi
            - (3.0 * e2 / 8.0 + 3.0 * e4 / 32.0 + 45.0 * e6 / 1024.0) * (2.0 * phi).sin()
            + (15.0 * e4 / 256.0 + 45.0 * e6 / 1024.0) * (4.0 * phi).sin()
            - (35.0 * e6 / 3072.0) * (6.0 * phi).sin());
    let x = K0
        * n
        * (aa + (1.0 - tt + cc) * aa.powi(3) / 6.0 + (5.0 - 18.0 * tt + tt * tt + 72.0 * cc - 58.0 * ep2) * aa.powi(5) / 120.0)
        + FE;
    let y = K0
        * (m + n
            * t
            * (aa * aa / 2.0
                + (5.0 - tt + 9.0 * cc + 4.0 * cc * cc) * aa.powi(4) / 24.0
                + (61.0 - 58.0 * tt + tt * tt + 600.0 * cc - 330.0 * ep2) * aa.powi(6) / 720.0));
    (x, y)
}

/// 由站點沿方位角 az（度）走 d 公尺後的經緯度（球面近似，地形取樣用；150 km 內誤差遠小於 DEM 網格）
pub fn destination(lat: f64, lon: f64, az_deg: f64, d_m: f64) -> (f64, f64) {
    const R: f64 = 6371008.8;
    let (p1, l1) = (lat.to_radians(), lon.to_radians());
    let dr = d_m / R;
    let th = az_deg.to_radians();
    let p2 = (p1.sin() * dr.cos() + p1.cos() * dr.sin() * th.cos()).asin();
    let l2 = l1 + (th.sin() * dr.sin() * p1.cos()).atan2(dr.cos() - p1.sin() * p2.sin());
    (p2.to_degrees(), l2.to_degrees())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tm2_matches_pyproj() {
        // pyproj EPSG:4326→3826：中華大學 24.7600, 120.9534 → E 245287, N 2739196
        let (e, n) = tm2(24.7600, 120.9534);
        assert!((e - 245287.0).abs() < 2.0, "{e}");
        assert!((n - 2739196.0).abs() < 2.0, "{n}");
    }

    #[test]
    fn ecef_roundtrip() {
        let r = llh_to_ecef(24.76, 120.9534, 0.1);
        let l = ecef_to_llh(&r);
        assert!((l[0] - 24.76).abs() < 1e-9 && (l[1] - 120.9534).abs() < 1e-9 && (l[2] - 0.1).abs() < 1e-6);
    }
}
