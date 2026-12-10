//! 過頂預報（客戶回饋第 6、7、8 項）：多中心點（可設半徑）、最長 62 天、輸出 CSV；
//! 偵照角度（離天底角）判定可偵照時段；中心點日照（太陽仰角、日出日落）；歷史 TLE 預報誤差估算。
//!
//! 判定方式：
//! - 過頂時段：中心點仰角 ≥ 門檻（半徑 > 0 時改用「星下點與中心的地心角 ≤ 仰角門檻對應地心角＋半徑」）。
//! - 可偵照時段：中心點相對衛星的離天底角 ≤ 偵照角度（半徑 > 0 時用偵照角度對應的地面半徑＋區域半徑）。
//!   偵照角度取衛星所屬群組的設定（子群組沿用上層），群組沒設定時用請求的預設值。
//! - 日照：TCA 當下中心點太陽仰角（astronomy-engine）；日出日落以 −0.833°（含大氣折射與日面半徑）計算。
//! - 歷史誤差：同一顆衛星在資料庫中兩筆 TLE 互相比對——舊 TLE 傳播到新 TLE 的曆元，與新 TLE 位置相減，
//!   依提前天數分組統計位置誤差與沿軌時間誤差（沿軌誤差 ÷ 速度），再依每筆過頂距 TLE 曆元的天數標上預估時間誤差。
//!
//! 地球以球體（6371 km）計算地心角與偵照地面半徑，仰角、離天底角用橢球站心座標精確計算。

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Duration, FixedOffset, NaiveTime, TimeZone, Utc};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::Caller;
use crate::config::{Config, RAW_TABLE};
use crate::physics::{eci_to_llh, gmst_rad, teme_to_ecef, Observer, Propagator};
use crate::satadmin::tle_epoch;
use crate::state::AppState;

const RE: f64 = 6371.0;
const MAX_DAYS: f64 = 62.0;
const MAX_SATS: usize = 1000;
const MAX_TARGETS: usize = 30;
const LEAD_BUCKETS: [f64; 9] = [1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 14.0, 21.0, 30.0];

// ── 中心點 ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Site {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub alt_m: f64,
    /// 預報範圍半徑（km）；0＝只看中心點
    #[serde(default)]
    pub radius_km: f64,
    #[serde(default)]
    pub note: String,
    /// 自訂範圍（多邊形區域）：環列表，每個環為 [經度, 緯度] 點列（偶奇規則：外環＋內環＝挖洞，多個外環＝多塊）。
    /// 有值時忽略 lat／lon／radius_km，以多邊形判定；仰角、方位等輸出以區域中心計
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rings: Vec<Vec<[f64; 2]>>,
}

fn sites_file(cfg: &Config) -> std::path::PathBuf {
    cfg.home.join("user_private").join("forecast_sites.json")
}

/// 舊版常用中心點檔（v0.1.25 起併入地面 POI，見 obs.rs）；沒有檔案回傳 None
pub fn legacy_sites(cfg: &Config) -> Option<Vec<Site>> {
    serde_json::from_slice(&std::fs::read(sites_file(cfg)).ok()?).ok()
}

fn default_sites() -> Vec<Site> {
    vec![Site { name: "台北".into(), lat: 25.0330, lon: 121.5654, alt_m: 10.0, radius_km: 0.0, note: String::new(), rings: Vec::new() }]
}


fn check_site(s: &Site) -> Result<(), String> {
    if s.name.trim().is_empty() || s.name.chars().count() > 64 {
        return Err("中心點名稱需 1–64 字元".into());
    }
    if !s.rings.is_empty() {
        check_rings(&s.name, &s.rings)?;
    }
    if !(-90.0..=90.0).contains(&s.lat) || !(-180.0..=360.0).contains(&s.lon) {
        return Err(format!("「{}」經緯度超出範圍", s.name));
    }
    if !(0.0..=3000.0).contains(&s.radius_km) {
        return Err(format!("「{}」半徑需介於 0–3000 km", s.name));
    }
    if !(-500.0..=9000.0).contains(&s.alt_m) {
        return Err(format!("「{}」高度需介於 −500–9000 m", s.name));
    }
    Ok(())
}

// ── 衛星屬性（簡要版輸出用：衛星隸屬、解析度）──────────────────────────────

/// 每顆衛星的補充屬性；存在 user_private\sat_attrs.json（不上傳）。隸屬空白＝依 SATCAT 國別
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SatAttr {
    pub norad: u32,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub resolution: String,
    #[serde(default)]
    pub note: String,
}

const MAX_ATTRS: usize = 5000;

fn attrs_file(cfg: &Config) -> std::path::PathBuf {
    cfg.home.join("user_private").join("sat_attrs.json")
}

pub fn load_attrs(cfg: &Config) -> Vec<SatAttr> {
    std::fs::read(attrs_file(cfg)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn check_attrs(v: &[SatAttr]) -> Result<(), String> {
    if v.len() > MAX_ATTRS {
        return Err(format!("衛星屬性最多 {MAX_ATTRS} 筆"));
    }
    let mut seen = std::collections::HashSet::new();
    for a in v {
        if a.norad == 0 || a.norad > 999_999_999 {
            return Err(format!("NORAD {} 不正確", a.norad));
        }
        if !seen.insert(a.norad) {
            return Err(format!("NORAD {} 重複", a.norad));
        }
        if a.owner.chars().count() > 32 || a.resolution.chars().count() > 64 || a.note.chars().count() > 200 {
            return Err(format!("NORAD {}：隸屬最多 32 字、解析度 64 字、備註 200 字", a.norad));
        }
    }
    Ok(())
}

/// 衛星隸屬預設值：先用系統國別分類（中國→中共）；分類為其他／不明（例如新發射、尚未收錄）時改用 SATCAT 擁有者代碼
pub fn owner_label(country: &str, satcat_owner: &str) -> String {
    match country.trim() {
        "中國" => return "中共".into(),
        "" | "不明" | "—" | "其他" => {}
        c => return c.to_string(),
    }
    match satcat_owner.trim() {
        "PRC" => "中共".into(),
        "US" => "美國".into(),
        "CIS" => "俄羅斯".into(),
        "FR" => "法國".into(),
        "JPN" => "日本".into(),
        "IND" => "印度".into(),
        "UK" => "英國".into(),
        "ESA" => "歐洲太空總署".into(),
        "GER" => "德國".into(),
        "IT" => "義大利".into(),
        "CA" => "加拿大".into(),
        "SPN" => "西班牙".into(),
        "SKOR" => "南韓".into(),
        "NKOR" => "北韓".into(),
        "ROC" => "台灣".into(),
        "ISRA" => "以色列".into(),
        "TURK" => "土耳其".into(),
        "AUS" => "澳洲".into(),
        "IRAN" => "伊朗".into(),
        "PAKI" => "巴基斯坦".into(),
        "" | "TBD" | "UNK" => String::new(),
        c => c.to_string(),
    }
}

struct Target {
    site: Site,
    obs: Observer,
    unit: [f64; 3],
    r_rad: f64,
    poly: Option<Poly>,
}

impl Target {
    fn new(mut s: Site) -> Self {
        let poly = if s.rings.is_empty() { None } else { Poly::new(&s.rings) };
        if let Some(pg) = &poly {
            // 區域：觀測者（仰角、方位、日照）放在區域中心；半徑不用
            s.lat = pg.center_ll.0;
            s.lon = pg.center_ll.1;
            s.radius_km = 0.0;
        }
        let (la, lo) = (s.lat.to_radians(), s.lon.to_radians());
        Self {
            obs: Observer::new(s.lat, s.lon, s.alt_m / 1000.0),
            unit: [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()],
            r_rad: s.radius_km / RE,
            poly,
            site: s,
        }
    }
}

// ── 自訂範圍（多邊形）幾何 ─────────────────────────────────────────────────────
// 與線上版 physics/forecast.py 的 Poly 逐式相同。
//   距離＝星下點到多邊形的地心角（rad）：在多邊形內為 0；否則為到各邊（大圓弧）的最短距離。
//   內外判定：經度以區域中心為基準展開後的經緯度平面偶奇規則（區域不可跨越 ±180° 以上）。
//   預先篩選：星下點到外接球冠中心的距離減球冠半徑 > 0.6 rad（約 34°，大於低軌衛星的可見地心角）時，
//   直接回傳這個下界（必為負的判定值，不影響過頂時段）。

pub const MAX_RING_POINTS: usize = 5000;
pub const MAX_RINGS: usize = 100;
const POLY_FAR: f64 = 0.6;

fn unit_ll(lat: f64, lon: f64) -> [f64; 3] {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()]
}
fn dot3(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn wrap180(x: f64) -> f64 {
    ((x + 540.0) % 360.0) - 180.0
}

/// 去掉重複的收尾點後的環（至少 3 點）
fn ring_points(r: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = r.to_vec();
    while v.len() > 1 && v.first() == v.last() {
        v.pop();
    }
    v
}

pub fn check_rings(name: &str, rings: &[Vec<[f64; 2]>]) -> Result<(), String> {
    if rings.len() > MAX_RINGS {
        return Err(format!("「{name}」範圍的環最多 {MAX_RINGS} 個"));
    }
    let mut total = 0;
    for r in rings {
        let v = ring_points(r);
        if v.len() < 3 {
            return Err(format!("「{name}」範圍的每個環至少需要 3 個點"));
        }
        total += v.len();
        if v.iter().any(|p| !(p[0].is_finite() && p[1].is_finite() && (-180.0..=180.0).contains(&p[0]) && (-90.0..=90.0).contains(&p[1]))) {
            return Err(format!("「{name}」範圍的經緯度超出範圍"));
        }
    }
    if total > MAX_RING_POINTS {
        return Err(format!("「{name}」範圍共 {total} 個點，上限 {MAX_RING_POINTS}（請簡化）"));
    }
    let pg = Poly::new(rings).ok_or_else(|| format!("「{name}」範圍無效"))?;
    let span = pg.ll.iter().flatten().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max) - pg.ll.iter().flatten().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    if span >= 180.0 || pg.cap_r > 1.4 {
        return Err(format!("「{name}」範圍太大（經度跨度需小於 180°、半徑小於約 80°）"));
    }
    Ok(())
}

struct Poly {
    /// 各環頂點單位向量
    xyz: Vec<Vec<[f64; 3]>>,
    /// 各環頂點 [展開經度, 緯度]（以區域中心經度為基準）
    ll: Vec<Vec<[f64; 2]>>,
    ref_lon: f64,
    center: [f64; 3],
    center_ll: (f64, f64),
    cap_r: f64,
}

impl Poly {
    fn new(rings: &[Vec<[f64; 2]>]) -> Option<Self> {
        let rs: Vec<Vec<[f64; 2]>> = rings.iter().map(|r| ring_points(r)).filter(|r| r.len() >= 3).collect();
        if rs.is_empty() {
            return None;
        }
        let xyz: Vec<Vec<[f64; 3]>> = rs.iter().map(|r| r.iter().map(|p| unit_ll(p[1], p[0])).collect()).collect();
        let mut c = [0.0; 3];
        for v in xyz.iter().flatten() {
            c[0] += v[0];
            c[1] += v[1];
            c[2] += v[2];
        }
        let n = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        if n < 1e-9 {
            return None;
        }
        let center = [c[0] / n, c[1] / n, c[2] / n];
        let center_ll = (center[2].clamp(-1.0, 1.0).asin().to_degrees(), center[1].atan2(center[0]).to_degrees());
        let cap_r = xyz.iter().flatten().map(|v| dot3(v, &center).clamp(-1.0, 1.0).acos()).fold(0.0, f64::max);
        let ref_lon = center_ll.1;
        let ll = rs.iter().map(|r| r.iter().map(|p| [wrap180(p[0] - ref_lon), p[1]]).collect()).collect();
        Some(Self { xyz, ll, ref_lon, center, center_ll, cap_r })
    }

    fn inside(&self, lon: f64, lat: f64) -> bool {
        let x = wrap180(lon - self.ref_lon);
        let mut c = false;
        for r in &self.ll {
            let n = r.len();
            for i in 0..n {
                let (a, b) = (r[i], r[(i + 1) % n]);
                if (a[1] > lat) != (b[1] > lat) && x < (b[0] - a[0]) * (lat - a[1]) / (b[1] - a[1]) + a[0] {
                    c = !c;
                }
            }
        }
        c
    }

    /// 點到大圓弧 AB 的地心角
    fn seg(p: &[f64; 3], a: &[f64; 3], b: &[f64; 3]) -> f64 {
        let da = dot3(p, a).clamp(-1.0, 1.0).acos();
        let db = dot3(p, b).clamp(-1.0, 1.0).acos();
        let n = cross3(a, b);
        let nn = dot3(&n, &n).sqrt();
        if nn < 1e-12 {
            return da.min(db);
        }
        let n = [n[0] / nn, n[1] / nn, n[2] / nn];
        let s = dot3(p, &n);
        let cp = [p[0] - s * n[0], p[1] - s * n[1], p[2] - s * n[2]];
        let cn = dot3(&cp, &cp).sqrt();
        if cn < 1e-12 {
            return da.min(db);
        }
        let cp = [cp[0] / cn, cp[1] / cn, cp[2] / cn];
        if dot3(&cross3(a, &cp), &n) >= 0.0 && dot3(&cross3(&cp, b), &n) >= 0.0 {
            s.abs().clamp(0.0, 1.0).asin()
        } else {
            da.min(db)
        }
    }

    /// 星下點（單位向量、經度、緯度）到區域的地心角（rad）
    fn dist(&self, u: &[f64; 3], lon: f64, lat: f64) -> f64 {
        let dc = dot3(u, &self.center).clamp(-1.0, 1.0).acos();
        if dc - self.cap_r > POLY_FAR {
            return dc - self.cap_r;
        }
        if self.inside(lon, lat) {
            return 0.0;
        }
        let mut best = f64::INFINITY;
        for r in &self.xyz {
            let n = r.len();
            for i in 0..n {
                best = best.min(Self::seg(u, &r[i], &r[(i + 1) % n]));
            }
        }
        best
    }
}


// ── 幾何 ─────────────────────────────────────────────────────────────────────

/// 仰角門檻 ε 對應之最大地心角（rad）
fn lam_eps(h: f64, eps_deg: f64) -> f64 {
    let e = eps_deg.to_radians();
    ((RE * e.cos() / (RE + h)).clamp(-1.0, 1.0)).acos() - e
}

/// 離天底角 η 對應之地心角（rad）；超過地平則取地平
pub fn lam_eta(h: f64, eta_deg: f64) -> f64 {
    let s = (RE + h) / RE * eta_deg.to_radians().sin();
    if s >= 1.0 {
        lam_eps(h, 0.0)
    } else {
        s.asin() - eta_deg.to_radians()
    }
}

#[derive(Debug, Clone, Copy)]
struct Geo {
    el: f64,
    az: f64,
    rng: f64,
    off_nadir: f64,
    lam: f64,
    sub_lat: f64,
    sub_lon: f64,
    alt: f64,
}

struct SatState {
    r: [f64; 3],
    g: f64,
    llh: [f64; 3],
    u: [f64; 3],
}

fn sat_state(p: &Propagator, t: &DateTime<Utc>) -> Option<SatState> {
    let r = p.position(t)?;
    let g = gmst_rad(t);
    let llh = eci_to_llh(&r, g);
    let (la, lo) = (llh[0].to_radians(), llh[1].to_radians());
    Some(SatState { r, g, llh, u: [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()] })
}

fn geo(s: &SatState, tg: &Target) -> Geo {
    let (el, az, rng) = tg.obs.elaz(&s.r, s.g);
    let e = teme_to_ecef(&s.r, s.g);
    let v2 = [tg.obs.x0 - e[0], tg.obs.y0 - e[1], tg.obs.z0 - e[2]];
    let n1 = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
    let n2 = (v2[0] * v2[0] + v2[1] * v2[1] + v2[2] * v2[2]).sqrt().max(1e-9);
    let c = (-(e[0] * v2[0] + e[1] * v2[1] + e[2] * v2[2]) / (n1 * n2)).clamp(-1.0, 1.0);
    let lam = match &tg.poly {
        Some(pg) => pg.dist(&s.u, s.llh[1], s.llh[0]),
        None => (s.u[0] * tg.unit[0] + s.u[1] * tg.unit[1] + s.u[2] * tg.unit[2]).clamp(-1.0, 1.0).acos(),
    };
    Geo { el, az, rng, off_nadir: c.acos().to_degrees(), lam, sub_lat: s.llh[0], sub_lon: s.llh[1], alt: s.llh[2] }
}

/// 過頂判定值（≥ 0 在時段內；單位：度）
fn g_vis(x: &Geo, tg: &Target, mask: f64) -> f64 {
    if tg.r_rad <= 0.0 && tg.poly.is_none() {
        x.el - mask
    } else {
        (lam_eps(x.alt, mask) + tg.r_rad - x.lam).to_degrees()
    }
}

/// 可偵照判定值（≥ 0 可偵照；單位：度）
fn g_img(x: &Geo, tg: &Target, eta: f64) -> f64 {
    if tg.r_rad <= 0.0 && tg.poly.is_none() {
        if x.el < 0.0 {
            return -90.0;
        }
        eta - x.off_nadir
    } else {
        (lam_eta(x.alt, eta) + tg.r_rad - x.lam).to_degrees()
    }
}

fn at(t0: DateTime<Utc>, s: f64) -> DateTime<Utc> {
    t0 + Duration::milliseconds((s * 1000.0).round() as i64)
}

/// 黃金分割求最大值（單峰），回傳 (t, f)
fn gmax(f: &dyn Fn(f64) -> Option<f64>, mut a: f64, mut b: f64) -> Option<(f64, f64)> {
    let r = (5f64.sqrt() - 1.0) / 2.0;
    let mut c = b - r * (b - a);
    let mut d = a + r * (b - a);
    let (mut fc, mut fd) = (f(c)?, f(d)?);
    while b - a > 0.5 {
        if fc > fd {
            b = d;
            d = c;
            fd = fc;
            c = b - r * (b - a);
            fc = f(c)?;
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + r * (b - a);
            fd = f(d)?;
        }
    }
    let t = (a + b) / 2.0;
    Some((t, f(t)?))
}

/// 二分求 f = 0：f(lo) < 0、f(hi) ≥ 0（lo 可大於 hi）
fn root(f: &dyn Fn(f64) -> Option<f64>, mut lo: f64, mut hi: f64) -> f64 {
    for _ in 0..40 {
        if (hi - lo).abs() <= 0.5 {
            break;
        }
        let m = (lo + hi) / 2.0;
        match f(m) {
            Some(v) if v >= 0.0 => hi = m,
            _ => lo = m,
        }
    }
    hi
}

// ── 太陽 ─────────────────────────────────────────────────────────────────────

const SUN_H0: f64 = -0.833;

/// 當地日期（tz）的日出、日落（UTC）；極晝／極夜回傳 None 並標註
fn sun_events(s: &Site, day0: DateTime<Utc>) -> (Option<DateTime<Utc>>, Option<DateTime<Utc>>, &'static str) {
    let h = s.alt_m / 1000.0;
    let f = |x: f64| crate::lunar::sun_elevation(s.lat, s.lon, h, &at(day0, x)) - SUN_H0;
    let step = 600.0_f64;
    let (mut rise, mut set) = (None, None);
    let mut prev = f(0.0);
    let first = prev;
    let mut x = 0.0;
    while x < 86400.0 {
        let nx = (x + step).min(86400.0);
        let v = f(nx);
        if prev < 0.0 && v >= 0.0 && rise.is_none() {
            let r = root(&|t| Some(f(t)), x, nx);
            rise = Some(at(day0, r));
        } else if prev >= 0.0 && v < 0.0 && set.is_none() {
            let r = root(&|t| Some(f(t)), nx, x);
            set = Some(at(day0, r));
        }
        prev = v;
        x = nx;
    }
    let note = if rise.is_none() && set.is_none() {
        if first >= 0.0 { "極晝" } else { "極夜" }
    } else {
        ""
    };
    (rise, set, note)
}

// ── 歷史誤差 ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
pub struct ErrStat {
    pub lead_days: f64,
    pub n: usize,
    pub pos_med_km: f64,
    pub pos_p90_km: f64,
    pub time_med_s: f64,
    pub time_p90_s: f64,
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    v[i]
}

fn bucket_of(d: f64) -> Option<usize> {
    if d < 0.5 {
        return None;
    }
    LEAD_BUCKETS.iter().position(|b| d <= *b + 0.5)
}

/// 同一顆衛星的 TLE 歷史（每 12 小時取一筆）兩兩比對
fn sat_errors(tles: &[(DateTime<Utc>, Propagator)]) -> Vec<(usize, f64, f64)> {
    let mut out = Vec::new();
    for j in 0..tles.len() {
        let (tj, pj) = &tles[j];
        let (Some(rj), Some(rj2)) = (pj.position(tj), pj.position(&(*tj + Duration::seconds(1)))) else { continue };
        let v = [rj2[0] - rj[0], rj2[1] - rj[1], rj2[2] - rj[2]];
        let sp = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if sp < 1e-6 {
            continue;
        }
        for (ti, pi) in tles[..j].iter() {
            let d = (*tj - *ti).num_seconds() as f64 / 86400.0;
            let Some(b) = bucket_of(d) else { continue };
            let Some(ri) = pi.position(tj) else { continue };
            let dr = [ri[0] - rj[0], ri[1] - rj[1], ri[2] - rj[2]];
            let pos = (dr[0] * dr[0] + dr[1] * dr[1] + dr[2] * dr[2]).sqrt();
            let along = (dr[0] * v[0] + dr[1] * v[1] + dr[2] * v[2]) / sp;
            out.push((b, pos, (along / sp).abs()));
        }
    }
    out
}

fn summarize(samples: &[(usize, f64, f64)]) -> Vec<ErrStat> {
    let mut out = Vec::new();
    for (bi, b) in LEAD_BUCKETS.iter().enumerate() {
        let mut p: Vec<f64> = samples.iter().filter(|s| s.0 == bi).map(|s| s.1).collect();
        let mut t: Vec<f64> = samples.iter().filter(|s| s.0 == bi).map(|s| s.2).collect();
        if p.is_empty() {
            continue;
        }
        let r = |x: f64, d: f64| (x * d).round() / d;
        out.push(ErrStat {
            lead_days: *b,
            n: p.len(),
            pos_med_km: r(pct(&mut p, 0.5), 100.0),
            pos_p90_km: r(pct(&mut p, 0.9), 100.0),
            time_med_s: r(pct(&mut t, 0.5), 10.0),
            time_p90_s: r(pct(&mut t, 0.9), 10.0),
        });
    }
    out
}

/// 依提前天數內插 p90 時間誤差
fn est_err(curve: &[ErrStat], lead: f64) -> Option<f64> {
    if curve.is_empty() {
        return None;
    }
    if lead <= curve[0].lead_days {
        return Some(curve[0].time_p90_s * (lead / curve[0].lead_days).max(0.0));
    }
    for w in curve.windows(2) {
        if lead <= w[1].lead_days {
            let f = (lead - w[0].lead_days) / (w[1].lead_days - w[0].lead_days);
            return Some(w[0].time_p90_s + f * (w[1].time_p90_s - w[0].time_p90_s));
        }
    }
    let l = curve.last()?;
    Some(l.time_p90_s * lead / l.lead_days)
}

fn load_history(cfg: &Config, ids: &[u32], days: f64) -> anyhow::Result<HashMap<u32, Vec<(DateTime<Utc>, Propagator)>>> {
    let db = cfg.resolve_db().ok_or_else(|| anyhow::anyhow!("找不到資料庫"))?;
    let con = crate::index::open_ro(&db)?;
    let since = (Utc::now() - Duration::seconds((days * 86400.0) as i64)).format("%Y-%m-%d %H:%M:%S").to_string();
    let mut out: HashMap<u32, Vec<(DateTime<Utc>, Propagator)>> = HashMap::new();
    for chunk in ids.chunks(500) {
        let list = chunk.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT norad_id, line1, line2 FROM {RAW_TABLE} WHERE norad_id IN ({list}) AND epoch_utc >= TIMESTAMP '{since}'
             AND line1 IS NOT NULL AND line2 IS NOT NULL ORDER BY norad_id, epoch_utc"
        );
        let mut st = con.prepare(&sql)?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)? as u32, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        for row in rows.flatten() {
            let (n, l1, l2) = row;
            let Some(ep) = tle_epoch(&l1) else { continue };
            let v = out.entry(n).or_default();
            // 每 12 小時取一筆
            if v.last().is_some_and(|(t, _)| (ep - *t).num_seconds() < 43_200) {
                continue;
            }
            if let Some(p) = Propagator::from_tle(&l1, &l2) {
                v.push((ep, p));
            }
        }
    }
    Ok(out)
}

// ── 請求與結果 ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct Req {
    #[serde(default)]
    pub sites: Vec<Site>,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub norads: Vec<u32>,
    /// 開始時間（UTC ISO）；空白＝現在
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default = "d_days")]
    pub days: f64,
    #[serde(default = "d_mask")]
    pub mask_deg: f64,
    /// 群組未設定偵照角度時的預設值
    #[serde(default = "d_look")]
    pub look_deg: f64,
    /// true：所有衛星一律用 look_deg（忽略群組設定）
    #[serde(default)]
    pub look_override: bool,
    /// true：只輸出可偵照（覆蓋中心點或範圍）的過頂
    #[serde(default = "d_true")]
    pub only_coverable: bool,
    /// 日照篩選：none／optical（光學衛星只留日照時段）／all
    #[serde(default = "d_daylight")]
    pub daylight: String,
    #[serde(default)]
    pub sun_min_deg: f64,
    #[serde(default = "d_tz")]
    pub tz_hours: f64,
    #[serde(default = "d_true")]
    pub error_estimate: bool,
    #[serde(default = "d_hist")]
    pub history_days: f64,
}
fn d_days() -> f64 {
    31.0
}
fn d_mask() -> f64 {
    10.0
}
fn d_look() -> f64 {
    30.0
}
fn d_true() -> bool {
    true
}
fn d_daylight() -> String {
    "optical".into()
}
fn d_tz() -> f64 {
    8.0
}
fn d_hist() -> f64 {
    60.0
}

#[derive(Debug, Clone)]
struct SatJob {
    norad: u32,
    name: String,
    orig: String,
    group: String,
    sensor: String,
    look: f64,
    look_from: &'static str,
    line1: String,
    line2: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PassRow {
    pub norad_id: u32,
    pub name: String,
    pub orig_name: String,
    pub group: String,
    pub sensor: String,
    pub site: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub duration_s: f64,
    pub tca: DateTime<Utc>,
    pub max_el_deg: f64,
    pub az_tca_deg: f64,
    pub range_km: f64,
    pub min_off_nadir_deg: f64,
    pub ground_dist_km: f64,
    pub sub_lat: f64,
    pub sub_lon: f64,
    pub alt_km: f64,
    pub direction: &'static str,
    pub look_deg: f64,
    pub look_from: &'static str,
    pub swath_radius_km: f64,
    pub coverable: bool,
    pub img_start: Option<DateTime<Utc>>,
    pub img_end: Option<DateTime<Utc>>,
    pub img_duration_s: f64,
    pub sun_el_deg: f64,
    pub sunlit: bool,
    pub tle_epoch: Option<DateTime<Utc>>,
    pub lead_days: f64,
    pub est_err_s: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SunRow {
    pub site: String,
    pub date: String,
    pub sunrise: Option<DateTime<Utc>>,
    pub sunset: Option<DateTime<Utc>>,
    pub daylight_h: f64,
    pub note: &'static str,
}

pub struct Result_ {
    pub passes: Vec<PassRow>,
    pub sun: Vec<SunRow>,
    pub errors: Vec<(u32, String, ErrStat)>,
    pub summary: Value,
    pub tz: FixedOffset,
    /// 簡要版輸出用：NORAD →（衛星隸屬, 解析度）
    pub brief: HashMap<u32, (String, String)>,
    /// 本次預報實際使用的 TLE（NORAD, 標題列, line1, line2），供 STK 匯入
    pub tles: Vec<(u32, String, String, String)>,
    /// 資料新鮮度：每顆衛星使用的 TLE 曆元與資料年齡（最舊的排前面）
    pub fresh: Vec<FreshRow>,
}

/// 單顆衛星的 TLE 資料新鮮度
#[derive(Debug, Clone, Serialize)]
pub struct FreshRow {
    pub norad_id: u32,
    pub name: String,
    pub orig_name: String,
    pub group: String,
    pub sensor: String,
    /// TLE line1 第 19–32 欄原值（YYDDD.DDDDDDDD）
    pub epoch_raw: String,
    pub tle_epoch: Option<DateTime<Utc>>,
    /// 分析（按下開始計算）時的資料年齡，小時
    pub age_h: f64,
    pub level: &'static str,
    /// 預報開始／結束距 TLE 曆元天數（外推長度）
    pub lead_start_d: f64,
    pub lead_end_d: f64,
    pub passes: usize,
    /// 預報結束時的預估時間誤差秒（p90；有勾歷史誤差估算時才有）
    pub est_err_end_s: Option<f64>,
}

/// 新鮮度分級（分析當下的資料年齡）：≤1 天新鮮、≤3 天尚可、≤7 天偏舊、>7 天過期
pub fn fresh_level(age_h: f64) -> &'static str {
    if !age_h.is_finite() {
        "無法判讀"
    } else if age_h <= 24.0 {
        "新鮮"
    } else if age_h <= 72.0 {
        "尚可"
    } else if age_h <= 168.0 {
        "偏舊"
    } else {
        "過期"
    }
}

const FRESH_LEVELS: [&str; 5] = ["新鮮", "尚可", "偏舊", "過期", "無法判讀"];

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[derive(Clone)]
pub struct Job {
    pub id: String,
    pub by: String,
    pub created: DateTime<Utc>,
    pub total: usize,
    pub done: Arc<AtomicUsize>,
    pub stage: Arc<Mutex<String>>,
    pub error: Arc<Mutex<Option<String>>>,
    pub result: Arc<Mutex<Option<Arc<Result_>>>>,
    pub params: Value,
}

static JOBS: Lazy<Mutex<Vec<Job>>> = Lazy::new(|| Mutex::new(Vec::new()));

fn select_sats(st: &Arc<AppState>, req: &Req) -> Result<Vec<SatJob>, String> {
    let idx = st.index();
    let d = st.satadmin.snapshot();
    let mut out: BTreeMap<u32, SatJob> = BTreeMap::new();
    let mut add = |n: u32, group: String, sensor: String, look: Option<f64>| {
        if out.contains_key(&n) {
            return;
        }
        let Some(s) = idx.sats.get(&n) else { return };
        let (look, from) = match (req.look_override, look) {
            (false, Some(l)) => (l, "群組"),
            _ => (req.look_deg, "預設"),
        };
        out.insert(n, SatJob {
            norad: n,
            name: s.name.clone(),
            orig: d.names.get(&n).map(|r| r.orig.clone()).unwrap_or_default(),
            group,
            sensor,
            look,
            look_from: from,
            line1: s.line1.clone(),
            line2: s.line2.clone(),
        });
    };
    for gid in &req.groups {
        if !d.groups.iter().any(|g| &g.id == gid) {
            return Err(format!("找不到群組 {gid}"));
        }
        for sub in d.descendants(gid) {
            if let Some(g) = d.groups.iter().find(|x| x.id == sub) {
                for &n in &g.members {
                    add(n, d.path(&sub), d.eff_sensor(&sub), d.eff_look_deg(&sub));
                }
            }
        }
    }
    for &n in &req.norads {
        add(n, String::new(), String::new(), None);
    }
    Ok(out.into_values().collect())
}

fn sensor_label(s: &str) -> &'static str {
    match s {
        "optical" => "光學",
        "radar" => "雷達",
        "sigint" => "電子偵察",
        "other" => "其他",
        _ => "",
    }
}

/// 單顆衛星 × 全部中心點的過頂
fn sat_passes(sj: &SatJob, targets: &[Target], t0: DateTime<Utc>, span: f64, req: &Req) -> Vec<PassRow> {
    let Some(p) = Propagator::from_tle(&sj.line1, &sj.line2) else { return Vec::new() };
    let epoch = tle_epoch(&sj.line1);
    // 週期決定粗掃步長
    let mm: f64 = sj.line2.get(52..63).and_then(|s| s.trim().parse().ok()).unwrap_or(15.0);
    let period_min = 1440.0 / mm.max(0.01);
    let step = if period_min < 200.0 { 20.0 } else if period_min < 800.0 { 60.0 } else { 300.0 };
    let n = (span / step).ceil() as usize;
    let margin = if period_min < 200.0 { 4.0 } else { 1.5 };
    let mut out = Vec::new();
    // 粗掃：每個中心點的候選區段
    let mut segs: Vec<Vec<(f64, f64)>> = vec![Vec::new(); targets.len()];
    let mut open: Vec<Option<f64>> = vec![None; targets.len()];
    for k in 0..=n {
        let x = (k as f64 * step).min(span);
        let st = sat_state(&p, &at(t0, x));
        for (ti, tg) in targets.iter().enumerate() {
            let inside = st.as_ref().map(|s| g_vis(&geo(s, tg), tg, req.mask_deg) > -margin).unwrap_or(false);
            match (inside, open[ti]) {
                (true, None) => open[ti] = Some(x),
                (false, Some(a)) => {
                    segs[ti].push(((a - step).max(0.0), x));
                    open[ti] = None;
                }
                _ => {}
            }
        }
        if st.is_none() && k > 0 && k % 50 == 0 {
            // 已衰退：後續不必再算
            if (0..5).all(|j| sat_state(&p, &at(t0, (x + j as f64 * 3600.0).min(span))).is_none()) {
                break;
            }
        }
    }
    for (ti, o) in open.iter().enumerate() {
        if let Some(a) = o {
            segs[ti].push(((a - step).max(0.0), span));
        }
    }
    for (ti, tg) in targets.iter().enumerate() {
        let gv = |x: f64| sat_state(&p, &at(t0, x)).map(|s| g_vis(&geo(&s, tg), tg, req.mask_deg));
        for &(a, b) in &segs[ti] {
            // 長時段（高軌）在 UTC 午夜切開
            let mut pieces = vec![(a, b)];
            if b - a > 6.0 * 3600.0 {
                pieces.clear();
                let mut s0 = a;
                let mut mid = (at(t0, a).date_naive() + Duration::days(1)).and_time(NaiveTime::MIN).and_utc();
                while (mid - t0).num_seconds() as f64 <= b {
                    let m = (mid - t0).num_seconds() as f64;
                    if m > s0 {
                        pieces.push((s0, m));
                    }
                    s0 = m;
                    mid += Duration::days(1);
                }
                pieces.push((s0, b));
            }
            for (a, b) in pieces {
                let Some((tc, vmax)) = gmax(&gv, a, b) else { continue };
                if vmax < 0.0 {
                    continue;
                }
                let ws = if gv(a).is_some_and(|v| v >= 0.0) { a } else { root(&gv, a, tc) };
                let we = if gv(b).is_some_and(|v| v >= 0.0) { b } else { root(&gv, b, tc) };
                let Some(stc) = sat_state(&p, &at(t0, tc)) else { continue };
                let gt = geo(&stc, tg);
                // 可偵照
                let eta = sj.look;
                let gi = |x: f64| sat_state(&p, &at(t0, x)).map(|s| g_img(&geo(&s, tg), tg, eta));
                let (img_s, img_e, best) = match gmax(&gi, ws, we) {
                    Some((ti_, v)) if v >= 0.0 => {
                        let s = if gi(ws).is_some_and(|x| x >= 0.0) { ws } else { root(&gi, ws, ti_) };
                        let e = if gi(we).is_some_and(|x| x >= 0.0) { we } else { root(&gi, we, ti_) };
                        (Some(s), Some(e), ti_)
                    }
                    Some((ti_, _)) => (None, None, ti_),
                    None => (None, None, tc),
                };
                let coverable = img_s.is_some();
                if req.only_coverable && !coverable {
                    continue;
                }
                let gb = sat_state(&p, &at(t0, best)).map(|s| geo(&s, tg)).unwrap_or(gt);
                let tca = at(t0, tc);
                let sun = crate::lunar::sun_elevation(tg.site.lat, tg.site.lon, tg.site.alt_m / 1000.0, &tca);
                let sunlit = sun >= req.sun_min_deg;
                let drop_dark = match req.daylight.as_str() {
                    "all" => !sunlit,
                    "optical" => sj.sensor == "optical" && !sunlit,
                    _ => false,
                };
                if drop_dark {
                    continue;
                }
                let dir = {
                    let a1 = sat_state(&p, &at(t0, tc - 10.0)).map(|s| s.llh[0]);
                    let a2 = sat_state(&p, &at(t0, tc + 10.0)).map(|s| s.llh[0]);
                    match (a1, a2) {
                        (Some(x), Some(y)) if y > x => "升軌",
                        (Some(_), Some(_)) => "降軌",
                        _ => "",
                    }
                };
                let lead = epoch.map(|e| (tca - e).num_seconds() as f64 / 86400.0).unwrap_or(f64::NAN);
                let r1 = |x: f64| (x * 10.0).round() / 10.0;
                out.push(PassRow {
                    norad_id: sj.norad,
                    name: sj.name.clone(),
                    orig_name: sj.orig.clone(),
                    group: sj.group.clone(),
                    sensor: sensor_label(&sj.sensor).into(),
                    site: tg.site.name.clone(),
                    start: at(t0, ws),
                    end: at(t0, we),
                    duration_s: (we - ws).round(),
                    tca,
                    max_el_deg: r1(gt.el),
                    az_tca_deg: r1(gt.az),
                    range_km: r1(gt.rng),
                    min_off_nadir_deg: r1(gb.off_nadir),
                    ground_dist_km: r1(gt.lam * RE),
                    sub_lat: (gt.sub_lat * 1e4).round() / 1e4,
                    sub_lon: (gt.sub_lon * 1e4).round() / 1e4,
                    alt_km: r1(gt.alt),
                    direction: dir,
                    look_deg: eta,
                    look_from: sj.look_from,
                    swath_radius_km: r1(lam_eta(gt.alt, eta) * RE),
                    coverable,
                    img_start: img_s.map(|x| at(t0, x)),
                    img_end: img_e.map(|x| at(t0, x)),
                    img_duration_s: match (img_s, img_e) {
                        (Some(a), Some(b)) => (b - a).round(),
                        _ => 0.0,
                    },
                    sun_el_deg: r1(sun),
                    sunlit,
                    tle_epoch: epoch,
                    lead_days: (lead * 100.0).round() / 100.0,
                    est_err_s: None,
                });
            }
        }
    }
    out
}

fn run(st: Arc<AppState>, req: Req, job: Job) -> anyhow::Result<Result_> {
    let analyzed = Utc::now();
    let t0 = match req.start.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(s) => DateTime::parse_from_rfc3339(s.trim()).map_err(|e| anyhow::anyhow!("開始時間格式錯誤：{e}"))?.with_timezone(&Utc),
        None => Utc::now(),
    };
    let span = req.days * 86400.0;
    let tz = FixedOffset::east_opt((req.tz_hours * 3600.0).round() as i32).unwrap_or(FixedOffset::east_opt(8 * 3600).unwrap());
    let sats = select_sats(&st, &req).map_err(|e| anyhow::anyhow!(e))?;
    let targets: Vec<Target> = req.sites.iter().cloned().map(Target::new).collect();
    *job.stage.lock() = format!("計算過頂（{} 顆 × {} 個中心點 × {} 天）", sats.len(), targets.len(), req.days);
    let done = job.done.clone();
    let mut passes: Vec<PassRow> = sats
        .par_iter()
        .flat_map_iter(|sj| {
            let r = sat_passes(sj, &targets, t0, span, &req);
            done.fetch_add(1, Ordering::Relaxed);
            r
        })
        .collect();
    passes.sort_by(|a, b| a.site.cmp(&b.site).then(a.tca.cmp(&b.tca)).then(a.norad_id.cmp(&b.norad_id)));

    // 歷史誤差
    let mut errors: Vec<(u32, String, ErrStat)> = Vec::new();
    let mut fleet_curve = Vec::new();
    let mut curves: HashMap<u32, Vec<ErrStat>> = HashMap::new();
    if req.error_estimate && !sats.is_empty() {
        *job.stage.lock() = format!("歷史誤差估算（近 {} 天 TLE）", req.history_days);
        let ids: Vec<u32> = sats.iter().map(|s| s.norad).collect();
        let hist = load_history(&st.cfg, &ids, req.history_days)?;
        let per: Vec<(u32, Vec<(usize, f64, f64)>)> = ids
            .par_iter()
            .filter_map(|n| hist.get(n).map(|h| (*n, sat_errors(h))))
            .collect();
        let mut all = Vec::new();
        let names: HashMap<u32, String> = sats.iter().map(|s| (s.norad, s.name.clone())).collect();
        for (n, smp) in &per {
            let c = summarize(smp);
            for e in &c {
                errors.push((*n, names.get(n).cloned().unwrap_or_default(), e.clone()));
            }
            if !c.is_empty() {
                curves.insert(*n, c);
            }
            all.extend_from_slice(smp);
        }
        fleet_curve = summarize(&all);
        for e in &fleet_curve {
            errors.push((0, "全部（合併）".into(), e.clone()));
        }
        errors.sort_by(|a, b| (a.0 == 0).cmp(&(b.0 == 0)).then(a.0.cmp(&b.0)).then(a.2.lead_days.partial_cmp(&b.2.lead_days).unwrap()));
        for p in passes.iter_mut() {
            let c = curves.get(&p.norad_id).filter(|c| c.len() >= 2).unwrap_or(&fleet_curve);
            if p.lead_days.is_finite() {
                p.est_err_s = est_err(c, p.lead_days.max(0.0)).map(|x| (x * 10.0).round() / 10.0);
            }
        }
    }

    // 日出日落
    *job.stage.lock() = "計算日出日落".into();
    let first_local = t0.with_timezone(&tz).date_naive();
    let last_local = at(t0, span).with_timezone(&tz).date_naive();
    let mut days = Vec::new();
    let mut dd = first_local;
    while dd <= last_local {
        days.push(dd);
        dd += Duration::days(1);
    }
    let mut sun: Vec<SunRow> = req
        .sites
        .par_iter()
        .flat_map_iter(|s| {
            days.iter()
                .map(|d| {
                    let day0 = tz.from_local_datetime(&d.and_time(NaiveTime::MIN)).single().map(|x| x.with_timezone(&Utc)).unwrap_or(t0);
                    let (r, e, note) = sun_events(s, day0);
                    let dl = match (r, e) {
                        (Some(r), Some(e)) if e > r => (e - r).num_seconds() as f64 / 3600.0,
                        _ => if note == "極晝" { 24.0 } else { 0.0 },
                    };
                    SunRow { site: s.name.clone(), date: d.format("%Y-%m-%d").to_string(), sunrise: r, sunset: e, daylight_h: (dl * 100.0).round() / 100.0, note }
                })
                .collect::<Vec<_>>()
        })
        .collect();
    sun.sort_by(|a, b| a.site.cmp(&b.site).then(a.date.cmp(&b.date)));

    let mut per_site: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for p in &passes {
        let e = per_site.entry(p.site.clone()).or_default();
        e.0 += 1;
        if p.coverable {
            e.1 += 1;
        }
        if p.sunlit {
            e.2 += 1;
        }
    }
    // 資料新鮮度
    let t_end = at(t0, span);
    let mut npass: HashMap<u32, usize> = HashMap::new();
    for p in &passes {
        *npass.entry(p.norad_id).or_default() += 1;
    }
    let days = |a: DateTime<Utc>, b: DateTime<Utc>| (a - b).num_milliseconds() as f64 / 86_400_000.0;
    let mut fresh: Vec<FreshRow> = sats
        .iter()
        .map(|s| {
            let ep = tle_epoch(&s.line1);
            let age_h = ep.map(|e| (analyzed - e).num_milliseconds() as f64 / 3_600_000.0).unwrap_or(f64::NAN);
            let lead_end = ep.map(|e| days(t_end, e)).unwrap_or(f64::NAN);
            let est = if req.error_estimate && lead_end.is_finite() {
                let c = curves.get(&s.norad).filter(|c| c.len() >= 2).unwrap_or(&fleet_curve);
                est_err(c, lead_end.max(0.0)).map(|x| (x * 10.0).round() / 10.0)
            } else {
                None
            };
            FreshRow {
                norad_id: s.norad,
                name: s.name.clone(),
                orig_name: s.orig.clone(),
                group: s.group.clone(),
                sensor: sensor_label(&s.sensor).to_string(),
                epoch_raw: s.line1.get(18..32).map(|x| x.trim().to_string()).unwrap_or_default(),
                tle_epoch: ep,
                age_h: r2(age_h),
                level: fresh_level(age_h),
                lead_start_d: r2(ep.map(|e| days(t0, e)).unwrap_or(f64::NAN)),
                lead_end_d: r2(lead_end),
                passes: npass.get(&s.norad).copied().unwrap_or(0),
                est_err_end_s: est,
            }
        })
        .collect();
    // 最舊（年齡最大）排前面，無法判讀的放最前
    fresh.sort_by(|a, b| {
        let ka = if a.age_h.is_finite() { a.age_h } else { f64::INFINITY };
        let kb = if b.age_h.is_finite() { b.age_h } else { f64::INFINITY };
        kb.partial_cmp(&ka).unwrap_or(std::cmp::Ordering::Equal).then(a.norad_id.cmp(&b.norad_id))
    });
    let fresh_counts: Vec<Value> = FRESH_LEVELS
        .iter()
        .map(|l| json!({"level": l, "n": fresh.iter().filter(|f| f.level == *l).count()}))
        .collect();
    let finite: Vec<&FreshRow> = fresh.iter().filter(|f| f.tle_epoch.is_some()).collect();
    let fresh_summary = json!({
        "analyzed": analyzed.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "tle_source": crate::stkdata::source_label(&st.cfg),
        "counts": fresh_counts,
        "oldest": finite.first().map(|f| json!({"norad_id": f.norad_id, "name": f.name, "tle_epoch": f.tle_epoch, "age_h": f.age_h})),
        "newest": finite.last().map(|f| json!({"norad_id": f.norad_id, "name": f.name, "tle_epoch": f.tle_epoch, "age_h": f.age_h})),
        "max_lead_end_d": finite.iter().map(|f| f.lead_end_d).fold(f64::NAN, f64::max),
    });

    let skipped: Vec<u32> = req.norads.iter().copied().filter(|n| !sats.iter().any(|s| s.norad == *n)).collect();
    let mut look_values: Vec<f64> = sats.iter().map(|s| s.look).collect();
    look_values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    look_values.dedup();
    let summary = json!({
        "start": t0.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "end": at(t0, span).to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "days": req.days, "sats": sats.len(), "sites": req.sites.len(), "passes": passes.len(),
        "per_site": per_site.iter().map(|(k, v)| json!({"site": k, "passes": v.0, "coverable": v.1, "sunlit": v.2})).collect::<Vec<_>>(),
        "not_in_catalog": skipped,
        "fleet_error": fleet_curve,
        "look_values": look_values,
        "fresh": fresh_summary,
    });
    let attrs: HashMap<u32, SatAttr> = load_attrs(&st.cfg).into_iter().map(|a| (a.norad, a)).collect();
    let idx = st.index();
    let sc = crate::ephemeris::satcat(&st.cfg);
    let owner_of = |n: u32| owner_label(idx.sats.get(&n).map(|i| i.country.as_str()).unwrap_or(""), sc.get(&n).map(|r| r.owner.as_str()).unwrap_or(""));
    let brief = sats
        .iter()
        .map(|s| {
            let a = attrs.get(&s.norad);
            let own = a.map(|a| a.owner.trim().to_string()).filter(|x| !x.is_empty())
                .unwrap_or_else(|| owner_of(s.norad));
            (s.norad, (own, a.map(|a| a.resolution.trim().to_string()).unwrap_or_default()))
        })
        .collect();
    let tles = sats.iter().map(|s| (s.norad, tle_title(s.norad, &s.orig, &s.name), s.line1.clone(), s.line2.clone())).collect();
    Ok(Result_ { passes, sun, errors, summary, tz, brief, tles, fresh })
}

// ── CSV ──────────────────────────────────────────────────────────────────────

fn esc(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

fn csv_resp(body: String, name: &str) -> Response {
    let mut r = Response::new(axum::body::Body::from(body));
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    r.headers_mut().insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")).unwrap());
    r
}

pub fn passes_csv(res: &Result_) -> String {
    let tz = res.tz;
    let off = tz.local_minus_utc() as f64 / 3600.0;
    let lt = |t: &DateTime<Utc>| t.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string();
    let ut = |t: &DateTime<Utc>| t.format("%Y-%m-%d %H:%M:%S").to_string();
    let sunmap: HashMap<(String, String), &SunRow> = res.sun.iter().map(|s| ((s.site.clone(), s.date.clone()), s)).collect();
    let hm = |t: &Option<DateTime<Utc>>| t.map(|t| t.with_timezone(&tz).format("%H:%M").to_string()).unwrap_or_default();
    let mut out = String::from("\u{FEFF}");
    out.push_str(&format!(
        "中心點,NORAD,名稱,Space-Track原名,群組,感測器,開始(UTC{off:+}),結束(UTC{off:+}),最高點時間TCA(UTC{off:+}),TCA(UTC),持續秒數,最高仰角,TCA方位角,斜距km,\
最小離天底角,偵照角度,偵照角度來源,偵照地面半徑km,可偵照,可偵照開始(UTC{off:+}),可偵照結束(UTC{off:+}),可偵照秒數,星下點距中心km,星下點緯度,星下點經度,高度km,升降軌,\
太陽仰角,日照,當日日出,當日日落,TLE曆元(UTC),距TLE曆元天數,預估時間誤差秒(p90)\n"
    ));
    for p in &res.passes {
        let date = p.tca.with_timezone(&tz).format("%Y-%m-%d").to_string();
        let s = sunmap.get(&(p.site.clone(), date));
        let cols: Vec<String> = vec![
            esc(&p.site), p.norad_id.to_string(), esc(&p.name), esc(&p.orig_name), esc(&p.group), p.sensor.clone(),
            lt(&p.start), lt(&p.end), lt(&p.tca), ut(&p.tca), p.duration_s.to_string(), p.max_el_deg.to_string(), p.az_tca_deg.to_string(),
            p.range_km.to_string(), p.min_off_nadir_deg.to_string(), p.look_deg.to_string(), p.look_from.into(), p.swath_radius_km.to_string(),
            if p.coverable { "是".into() } else { "否".into() },
            p.img_start.map(|t| lt(&t)).unwrap_or_default(), p.img_end.map(|t| lt(&t)).unwrap_or_default(), p.img_duration_s.to_string(),
            p.ground_dist_km.to_string(), p.sub_lat.to_string(), p.sub_lon.to_string(), p.alt_km.to_string(), p.direction.into(),
            p.sun_el_deg.to_string(), if p.sunlit { "日照".into() } else { "夜間".into() },
            s.map(|s| hm(&s.sunrise)).unwrap_or_default(), s.map(|s| hm(&s.sunset)).unwrap_or_default(),
            p.tle_epoch.map(|t| ut(&t)).unwrap_or_default(),
            if p.lead_days.is_finite() { p.lead_days.to_string() } else { String::new() },
            p.est_err_s.map(|x| x.to_string()).unwrap_or_default(),
        ];
        out.push_str(&cols.join(","));
        out.push('\n');
    }
    out
}

/// 簡要版排序用：電子偵察 → 光學 → 雷達 → 其他 → 未設定（依客戶樣本）
fn sensor_rank(s: &str) -> u8 {
    match s {
        "電子偵察" => 0,
        "光學" => 1,
        "雷達" => 2,
        "其他" => 3,
        _ => 4,
    }
}

/// 簡要版下載選項：`types`＝只列這些種類（逗號分隔；未設定或不在四類者算「其他」），`compact`＝檔案 B 只輸出前 4 欄
#[derive(Default, Clone)]
pub struct BriefOpt {
    pub types: Option<Vec<String>>,
    pub compact: bool,
}

impl BriefOpt {
    pub fn from_query(q: &HashMap<String, String>) -> Self {
        let types = q.get("types").map(|t| t.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect());
        let compact = matches!(q.get("compact").map(|s| s.as_str()), Some("1" | "true" | "yes"));
        BriefOpt { types, compact }
    }
    fn keep(&self, sensor: &str) -> bool {
        let k = if sensor_rank(sensor) >= 3 { "其他" } else { sensor };
        self.types.as_ref().map_or(true, |t| t.iter().any(|x| x == k))
    }
}

/// 可偵照的過頂（簡要版只列有可偵照時段者），再依種類篩選
fn brief_rows<'a>(res: &'a Result_, opt: &BriefOpt) -> Vec<(&'a PassRow, DateTime<Utc>, DateTime<Utc>)> {
    res.passes.iter().filter(|p| p.coverable && opt.keep(&p.sensor)).filter_map(|p| Some((p, p.img_start?, p.img_end?))).collect()
}

/// 簡要版檔案 A：經過日期、衛星隸屬、衛星種類、國際名稱、解析度、開始／結束時間（可偵照時段，CSV 時區）
pub fn brief_a_csv(res: &Result_, opt: &BriefOpt) -> String {
    let tz = res.tz;
    let mut rows = brief_rows(res, opt);
    let day = |t: &DateTime<Utc>| t.with_timezone(&tz).format("%Y-%m-%d").to_string();
    rows.sort_by(|a, b| {
        a.0.site.cmp(&b.0.site).then(day(&a.1).cmp(&day(&b.1))).then(sensor_rank(&a.0.sensor).cmp(&sensor_rank(&b.0.sensor)))
            .then(a.1.cmp(&b.1)).then(a.0.norad_id.cmp(&b.0.norad_id))
    });
    let mut out = String::from("\u{FEFF}經過日期,衛星隸屬,衛星種類,國際名稱,解析度,開始時間,結束時間,NORAD,中心點\n");
    let empty = (String::new(), String::new());
    for (p, a, b) in rows {
        let (own, reso) = res.brief.get(&p.norad_id).unwrap_or(&empty);
        let cols = [day(&a), esc(own), p.sensor.clone(), esc(&p.name), esc(reso),
            a.with_timezone(&tz).format("%H:%M:%S").to_string(), b.with_timezone(&tz).format("%H:%M:%S").to_string(),
            p.norad_id.to_string(), esc(&p.site)];
        out.push_str(&cols.join(","));
        out.push('\n');
    }
    out
}

/// 簡要版檔案 B：經過日期（M月D日）、國際名稱、過頂時間（HHMM-HHMM）、種類，依時間排序；compact 時不含 NORAD、中心點
pub fn brief_b_csv(res: &Result_, opt: &BriefOpt) -> String {
    let tz = res.tz;
    let mut rows = brief_rows(res, opt);
    rows.sort_by(|a, b| a.0.site.cmp(&b.0.site).then(a.1.cmp(&b.1)).then(a.0.norad_id.cmp(&b.0.norad_id)));
    let mut out = String::from(if opt.compact { "\u{FEFF}經過日期,國際名稱,過頂時間,種類\n" } else { "\u{FEFF}經過日期,國際名稱,過頂時間,種類,NORAD,中心點\n" });
    for (p, a, b) in rows {
        let (la, lb) = (a.with_timezone(&tz), b.with_timezone(&tz));
        let mut cols = vec![la.format("%-m月%-d日").to_string(), esc(&p.name), format!("{}-{}", la.format("%H%M"), lb.format("%H%M")), p.sensor.clone()];
        if !opt.compact {
            cols.push(p.norad_id.to_string());
            cols.push(esc(&p.site));
        }
        out.push_str(&cols.join(","));
        out.push('\n');
    }
    out
}

/// TLE 標題列：Space-Track 原名（自訂中文名稱時用原名），非 ASCII 時改用「NORAD n」；限 24 字元（三行 TLE 慣例）
fn tle_title(norad: u32, orig: &str, name: &str) -> String {
    let n = if orig.trim().is_empty() { name.trim() } else { orig.trim() };
    if n.is_empty() || !n.is_ascii() {
        return format!("NORAD {norad}");
    }
    n.chars().take(24).collect()
}

/// 三行 TLE（標題、line1、line2），CRLF 換行：STK「Insert From File」或 SGP4 傳播器的 TLE 檔可直接讀取，
/// 與本次預報用的是同一組 TLE
pub fn tle_file(res: &Result_) -> String {
    let mut out = String::new();
    for (_, title, l1, l2) in &res.tles {
        out.push_str(&format!("{title}\r\n{}\r\n{}\r\n", l1.trim_end(), l2.trim_end()));
    }
    out
}

/// 資料新鮮度 CSV：每顆衛星使用的 TLE 曆元（UTC，到毫秒）、分析當下的資料年齡與外推長度，最舊的排前面
pub fn fresh_csv(res: &Result_) -> String {
    let tz = res.tz;
    let off = tz.local_minus_utc() as f64 / 3600.0;
    let analyzed = res.summary["fresh"]["analyzed"].as_str().unwrap_or("").replace('T', " ").replace('Z', "");
    let num = |x: f64| if x.is_finite() { x.to_string() } else { String::new() };
    let mut out = format!(
        "\u{FEFF}NORAD,名稱,Space-Track原名,群組,感測器,TLE曆元(UTC),TLE曆元(UTC{off:+}),TLE曆元原值,分析時間(UTC),資料年齡(小時),資料年齡(天),新鮮度,\
預報開始距曆元天數,預報結束距曆元天數,本次過頂筆數,預報結束時預估時間誤差秒(p90)\n"
    );
    for f in &res.fresh {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            f.norad_id,
            esc(&f.name),
            esc(&f.orig_name),
            esc(&f.group),
            f.sensor,
            f.tle_epoch.map(|t| t.format("%Y-%m-%d %H:%M:%S%.3f").to_string()).unwrap_or_default(),
            f.tle_epoch.map(|t| t.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S%.3f").to_string()).unwrap_or_default(),
            f.epoch_raw,
            analyzed,
            num(f.age_h),
            num(r2(f.age_h / 24.0)),
            f.level,
            num(f.lead_start_d),
            num(f.lead_end_d),
            f.passes,
            f.est_err_end_s.map(|x| x.to_string()).unwrap_or_default(),
        ));
    }
    out
}

pub fn sun_csv(res: &Result_) -> String {
    let tz = res.tz;
    let off = tz.local_minus_utc() as f64 / 3600.0;
    let mut out = format!("\u{FEFF}中心點,日期(UTC{off:+}),日出,日落,日照時數,備註\n");
    let hm = |t: &Option<DateTime<Utc>>| t.map(|t| t.with_timezone(&tz).format("%H:%M:%S").to_string()).unwrap_or_default();
    for s in &res.sun {
        out.push_str(&format!("{},{},{},{},{},{}\n", esc(&s.site), s.date, hm(&s.sunrise), hm(&s.sunset), s.daylight_h, s.note));
    }
    out
}

pub fn errors_csv(res: &Result_) -> String {
    let mut out = String::from("\u{FEFF}NORAD,名稱,提前天數,樣本數,位置誤差中位數km,位置誤差p90km,時間誤差中位數秒,時間誤差p90秒\n");
    for (n, name, e) in &res.errors {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            if *n == 0 { "ALL".into() } else { n.to_string() },
            esc(name), e.lead_days, e.n, e.pos_med_km, e.pos_p90_km, e.time_med_s, e.time_p90_s
        ));
    }
    out
}

// ── API ──────────────────────────────────────────────────────────────────────

type St = State<Arc<AppState>>;

fn jerr(s: StatusCode, m: impl Into<String>) -> Response {
    (s, Json(json!({"error": m.into()}))).into_response()
}

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/forecast", get(page))
        .route("/api/forecast/sites", get(api_sites).put(api_sites_put))
        .route("/api/forecast/areas", get(api_areas).put(api_areas_put))
        .route("/api/forecast/attrs", get(api_attrs).put(api_attrs_put))
        .route("/api/forecast/run", post(api_run))
        .route("/api/forecast/jobs", get(api_jobs))
        .route("/api/forecast/jobs/{id}", get(api_job))
        .route("/api/forecast/jobs/{id}/{file}", get(api_job_file))
}

async fn page() -> Html<String> {
    let raw = crate::assets::get("ext/forecast.html").unwrap_or_default();
    Html(String::from_utf8_lossy(&raw).replace("__BUILD__", env!("CARGO_PKG_VERSION")))
}

/// 中心點：地面 POI 中的「關注地點」預先帶入；全部 POI 供「從地面 POI 加入」選單
async fn api_sites(State(st): St) -> Json<Value> {
    let pois = crate::obs::pois(&st.cfg);
    let as_site = |p: &serde_json::Map<String, Value>| {
        json!({"name": p.get("name"), "lat": p.get("lat"), "lon": p.get("lon"), "alt_m": p.get("alt_m").cloned().unwrap_or(json!(0)),
               "radius_km": p.get("radius_km").cloned().unwrap_or(json!(0)), "note": p.get("note").cloned().unwrap_or(json!("")), "kind": p.get("kind")})
    };
    let mut sites: Vec<Value> = pois.iter().filter(|p| p.get("kind").and_then(Value::as_str) == Some("site")).map(as_site).collect();
    if sites.is_empty() {
        sites = default_sites().iter().map(|s| json!(s)).collect();
    }
    Json(json!({"sites": sites, "pois": pois.iter().map(as_site).collect::<Vec<_>>()}))
}

async fn api_sites_put(State(st): St, Extension(c): Extension<Caller>, Json(b): Json<Vec<Site>>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    if b.len() > 200 {
        return jerr(StatusCode::BAD_REQUEST, "常用中心點最多 200 個");
    }
    for s in &b {
        if let Err(e) = check_site(s) {
            return jerr(StatusCode::BAD_REQUEST, e);
        }
    }
    let vals: Vec<Value> = b.iter().map(|s| json!(s)).collect();
    match crate::obs::upsert_sites(&st.cfg, &c.name(), &vals) {
        Ok((upd, add)) => {
            st.satadmin.audit(&c.name(), "常用中心點", &format!("寫入地面 POI：更新 {upd} 個、新增 {add} 個"));
            Json(json!({"ok": true, "updated": upd, "added": add})).into_response()
        }
        Err(e) => jerr(StatusCode::BAD_REQUEST, e),
    }
}

// ── 自訂範圍（多邊形區域）清單：存 user_private\forecast_areas.json ─────────────────────

const MAX_AREAS: usize = 50;

fn areas_file(cfg: &Config) -> std::path::PathBuf {
    cfg.home.join("user_private").join("forecast_areas.json")
}

async fn api_areas(State(st): St) -> Json<Value> {
    let v: Vec<Site> = std::fs::read(areas_file(&st.cfg)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    Json(json!({"areas": v}))
}

/// 整份取代區域清單（編輯者以上）
async fn api_areas_put(State(st): St, Extension(c): Extension<Caller>, Json(b): Json<Vec<Site>>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    if b.len() > MAX_AREAS {
        return jerr(StatusCode::BAD_REQUEST, format!("自訂範圍最多 {MAX_AREAS} 個"));
    }
    for a in &b {
        if a.rings.is_empty() {
            return jerr(StatusCode::BAD_REQUEST, format!("「{}」沒有範圍邊界", a.name));
        }
        if let Err(e) = check_site(a) {
            return jerr(StatusCode::BAD_REQUEST, e);
        }
    }
    let p = areas_file(&st.cfg);
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("json.part");
    let r = std::fs::write(&tmp, serde_json::to_vec(&b).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &p));
    match r {
        Ok(()) => {
            st.satadmin.audit(&c.name(), "過頂預報範圍", &format!("儲存自訂範圍 {} 個", b.len()));
            Json(json!({"ok": true, "count": b.len()})).into_response()
        }
        Err(e) => jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("無法寫入：{e}")),
    }
}

/// 衛星屬性表（附目前名稱與 SATCAT 預設隸屬，供頁面顯示）
async fn api_attrs(State(st): St) -> Json<Value> {
    let idx = st.index();
    let sc = crate::ephemeris::satcat(&st.cfg);
    let rows: Vec<Value> = load_attrs(&st.cfg)
        .into_iter()
        .map(|a| {
            let i = idx.sats.get(&a.norad);
            let dflt = owner_label(i.map(|i| i.country.as_str()).unwrap_or(""), sc.get(&a.norad).map(|r| r.owner.as_str()).unwrap_or(""));
            json!({"norad": a.norad, "owner": a.owner, "resolution": a.resolution, "note": a.note,
                   "name": i.map(|i| i.name.clone()).unwrap_or_default(), "default_owner": dflt})
        })
        .collect();
    Json(json!({"attrs": rows}))
}

/// 整份取代衛星屬性表（編輯者以上）
async fn api_attrs_put(State(st): St, Extension(c): Extension<Caller>, Json(mut b): Json<Vec<SatAttr>>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    for a in b.iter_mut() {
        a.owner = a.owner.trim().to_string();
        a.resolution = a.resolution.trim().to_string();
        a.note = a.note.trim().to_string();
    }
    b.retain(|a| !(a.owner.is_empty() && a.resolution.is_empty() && a.note.is_empty()));
    if let Err(e) = check_attrs(&b) {
        return jerr(StatusCode::BAD_REQUEST, e);
    }
    b.sort_by_key(|a| a.norad);
    let path = attrs_file(&st.cfg);
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let data = serde_json::to_vec_pretty(&b).unwrap_or_default();
    if let Err(e) = crate::auth::atomic_write(&path, &data) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("寫入失敗：{e}"));
    }
    st.satadmin.audit(&c.name(), "衛星屬性", &format!("儲存 {} 筆（隸屬／解析度）", b.len()));
    Json(json!({"ok": true, "count": b.len()})).into_response()
}

fn validate(req: &Req) -> Result<(), String> {
    if req.sites.is_empty() || req.sites.len() > MAX_TARGETS {
        return Err(format!("中心點需 1–{MAX_TARGETS} 個"));
    }
    for s in &req.sites {
        check_site(s)?;
    }
    if !(req.days > 0.0 && req.days <= MAX_DAYS) {
        return Err(format!("預報天數需介於 0–{MAX_DAYS} 天"));
    }
    if !(-5.0..=89.0).contains(&req.mask_deg) {
        return Err("仰角門檻需介於 −5–89 度".into());
    }
    if !(req.look_deg > 0.0 && req.look_deg <= 70.0) {
        return Err("偵照角度需介於 0–70 度".into());
    }
    if !(-14.0..=14.0).contains(&req.tz_hours) {
        return Err("時區需介於 −14～+14".into());
    }
    if !(-18.0..=60.0).contains(&req.sun_min_deg) {
        return Err("太陽仰角門檻需介於 −18–60 度".into());
    }
    if !(7.0..=365.0).contains(&req.history_days) {
        return Err("歷史天數需介於 7–365".into());
    }
    if req.groups.is_empty() && req.norads.is_empty() {
        return Err("請選擇群組或輸入 NORAD ID".into());
    }
    Ok(())
}

async fn api_run(State(st): St, Extension(c): Extension<Caller>, Json(req): Json<Req>) -> Response {
    if let Err(e) = validate(&req) {
        return jerr(StatusCode::BAD_REQUEST, e);
    }
    let sats = match select_sats(&st, &req) {
        Ok(s) => s,
        Err(e) => return jerr(StatusCode::BAD_REQUEST, e),
    };
    if sats.is_empty() {
        return jerr(StatusCode::BAD_REQUEST, "選取的衛星都不在目前目錄中");
    }
    if sats.len() > MAX_SATS {
        return jerr(StatusCode::BAD_REQUEST, format!("一次最多 {MAX_SATS} 顆衛星（目前 {} 顆）", sats.len()));
    }
    {
        let jobs = JOBS.lock();
        if jobs.iter().any(|j| j.result.lock().is_none() && j.error.lock().is_none()) {
            return jerr(StatusCode::CONFLICT, "已有預報在計算中，請稍候");
        }
    }
    let id = format!("f{}", Utc::now().format("%Y%m%d%H%M%S%3f"));
    let job = Job {
        id: id.clone(),
        by: c.name(),
        created: Utc::now(),
        total: sats.len(),
        done: Arc::new(AtomicUsize::new(0)),
        stage: Arc::new(Mutex::new("準備中".into())),
        error: Arc::new(Mutex::new(None)),
        result: Arc::new(Mutex::new(None)),
        params: json!({
            "sites": req.sites.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), "days": req.days, "mask_deg": req.mask_deg,
            "look_deg": req.look_deg, "look_override": req.look_override, "only_coverable": req.only_coverable,
            "daylight": req.daylight, "sun_min_deg": req.sun_min_deg, "tz_hours": req.tz_hours, "groups": req.groups.len(), "norads": req.norads.len(),
        }),
    };
    {
        let mut jobs = JOBS.lock();
        jobs.push(job.clone());
        while jobs.len() > 5 {
            jobs.remove(0);
        }
    }
    st.satadmin.audit(&c.name(), "過頂預報", &format!("{} 顆 × {} 個中心點 × {} 天", sats.len(), req.sites.len(), req.days));
    let st2 = st.clone();
    tokio::task::spawn_blocking(move || {
        let t = std::time::Instant::now();
        match run(st2, req, job.clone()) {
            Ok(r) => {
                tracing::info!("過頂預報 {} 完成：{} 筆，{:.1} s", job.id, r.passes.len(), t.elapsed().as_secs_f64());
                *job.result.lock() = Some(Arc::new(r));
            }
            Err(e) => *job.error.lock() = Some(format!("{e:#}")),
        }
    });
    Json(json!({"ok": true, "job_id": id, "sats": sats.len()})).into_response()
}

fn job_json(j: &Job, preview: usize) -> Value {
    let res = j.result.lock().clone();
    let err = j.error.lock().clone();
    let state = if res.is_some() { "done" } else if err.is_some() { "error" } else { "running" };
    let mut v = json!({
        "id": j.id, "by": j.by, "created": j.created.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "state": state, "stage": *j.stage.lock(), "done": j.done.load(Ordering::Relaxed), "total": j.total,
        "error": err, "params": j.params,
    });
    if let Some(r) = res {
        v["summary"] = r.summary.clone();
        v["fresh"] = json!(r.fresh);
        if preview > 0 {
            v["preview"] = json!(r.passes.iter().take(preview).collect::<Vec<_>>());
            v["sun_preview"] = json!(r.sun.iter().take(preview.min(62)).collect::<Vec<_>>());
        }
    }
    v
}

async fn api_jobs() -> Json<Value> {
    let jobs = JOBS.lock().clone();
    Json(json!({"jobs": jobs.iter().rev().map(|j| job_json(j, 0)).collect::<Vec<_>>()}))
}

async fn api_job(Path(id): Path<String>) -> Response {
    let j = JOBS.lock().iter().find(|j| j.id == id).cloned();
    match j {
        Some(j) => Json(job_json(&j, 300)).into_response(),
        None => jerr(StatusCode::NOT_FOUND, "找不到此預報（程式重新啟動後會清除，請重新計算）"),
    }
}

async fn api_job_file(Path((id, file)): Path<(String, String)>, Query(q): Query<HashMap<String, String>>) -> Response {
    let j = JOBS.lock().iter().find(|j| j.id == id).cloned();
    let Some(j) = j else { return jerr(StatusCode::NOT_FOUND, "找不到此預報") };
    let Some(r) = j.result.lock().clone() else { return jerr(StatusCode::CONFLICT, "預報尚未完成") };
    let stamp = j.created.with_timezone(&r.tz).format("%Y%m%d_%H%M");
    match file.as_str() {
        "passes.csv" => csv_resp(passes_csv(&r), &format!("passes_{stamp}.csv")),
        "sun.csv" => csv_resp(sun_csv(&r), &format!("sun_{stamp}.csv")),
        "errors.csv" => csv_resp(errors_csv(&r), &format!("tle_error_{stamp}.csv")),
        "freshness.csv" => csv_resp(fresh_csv(&r), &format!("freshness_{stamp}.csv")),
        "brief_a.csv" => csv_resp(brief_a_csv(&r, &BriefOpt::from_query(&q)), &format!("brief_A_{stamp}.csv")),
        "brief_b.csv" => csv_resp(brief_b_csv(&r, &BriefOpt::from_query(&q)), &format!("brief_B_{stamp}.csv")),
        "tle.tle" => {
            let mut resp = tle_file(&r).into_response();
            let h = resp.headers_mut();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=us-ascii"));
            if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"tle_{stamp}.tle\"")) {
                h.insert(header::CONTENT_DISPOSITION, v);
            }
            resp
        }
        _ => jerr(StatusCode::NOT_FOUND, "檔案需為 passes.csv／sun.csv／errors.csv／brief_a.csv／brief_b.csv／tle.tle"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn poly_distance() {
        // 1°×1° 方塊（121–122E、23–24N）
        let sq = vec![vec![[121.0, 23.0], [122.0, 23.0], [122.0, 24.0], [121.0, 24.0], [121.0, 23.0]]];
        let pg = Poly::new(&sq).unwrap();
        let d = |lat: f64, lon: f64| pg.dist(&unit_ll(lat, lon), lon, lat).to_degrees();
        assert_eq!(d(23.5, 121.5), 0.0, "內部");
        assert!((d(23.5, 120.5) - 0.458).abs() < 0.01, "西邊 0.5° 經度（cos 23.5° 縮短）：{}", d(23.5, 120.5));
        assert!((d(25.0, 121.5) - 1.0).abs() < 0.01, "北邊 1°：{}", d(25.0, 121.5));
        assert!((d(22.0, 121.5) - 1.0).abs() < 0.01, "南邊 1°");
        // 角落：到頂點的距離
        let corner = unit_ll(25.0, 123.0);
        assert!((pg.dist(&corner, 123.0, 25.0) - dot3(&corner, &unit_ll(24.0, 122.0)).acos()).abs() < 1e-3);
        // 挖洞（偶奇規則）
        let holed = vec![sq[0].clone(), vec![[121.4, 23.4], [121.6, 23.4], [121.6, 23.6], [121.4, 23.6]]];
        let ph = Poly::new(&holed).unwrap();
        assert!(ph.dist(&unit_ll(23.5, 121.5), 121.5, 23.5) > 0.0, "洞內不算區域");
        // 換日線附近
        let dl = vec![vec![[179.0, -1.0], [180.0, -1.0], [180.0, 1.0], [179.0, 1.0]]];
        let pd = Poly::new(&dl).unwrap();
        assert_eq!(pd.dist(&unit_ll(0.0, 179.5), 179.5, 0.0), 0.0);
        assert!((pd.dist(&unit_ll(0.0, -179.5), -179.5, 0.0).to_degrees() - 0.5).abs() < 0.01, "跨換日線的外側");
        // 遠處用下界
        assert!(pg.dist(&unit_ll(-60.0, -60.0), -60.0, -60.0) > 1.0);
        // 檢查
        assert!(check_rings("x", &sq).is_ok());
        assert!(check_rings("x", &[vec![[0.0, 0.0], [1.0, 1.0]]]).is_err(), "少於 3 點");
        assert!(check_rings("x", &[vec![[0.0, 0.0], [200.0, 0.0], [0.0, 1.0]]]).is_err(), "經度超界");
        assert!(check_rings("x", &[vec![[-170.0, 0.0], [170.0, 0.0], [170.0, 10.0], [-170.0, 10.0]]]).is_ok(), "跨換日線的小區域");
        assert!(check_rings("x", &[vec![[-100.0, 0.0], [100.0, 0.0], [100.0, 10.0], [-100.0, 10.0]]]).is_err(), "太大");
    }

    #[test]
    fn area_matches_circle() {
        // 以 72 邊形近似半徑 200 km 的圓：過頂時段應與「中心點＋半徑」幾乎相同
        let (lat0, lon0, rk) = (25.0f64, 121.5f64, 200.0f64);
        let ang = rk / RE;
        let mut ring = Vec::new();
        for i in 0..72 {
            let b = (i as f64 * 5.0).to_radians();
            let la = (lat0.to_radians().sin() * ang.cos() + lat0.to_radians().cos() * ang.sin() * b.cos()).asin();
            let lo = lon0.to_radians() + (b.sin() * ang.sin() * lat0.to_radians().cos()).atan2(ang.cos() - lat0.to_radians().sin() * la.sin());
            ring.push([lo.to_degrees(), la.to_degrees()]);
        }
        let circle = Site { name: "圓".into(), lat: lat0, lon: lon0, alt_m: 0.0, radius_km: rk, note: String::new(), rings: Vec::new() };
        let area = Site { name: "多邊形".into(), lat: 0.0, lon: 0.0, alt_m: 0.0, radius_km: 0.0, note: String::new(), rings: vec![ring] };
        let tc = Target::new(circle);
        let ta = Target::new(area);
        assert!((ta.site.lat - lat0).abs() < 0.05 && (ta.site.lon - lon0).abs() < 0.05, "區域中心");
        // 星下點掃過中心附近一條經線：判定值差異 < 0.05°（72 邊形與圓的差）
        for k in -40..=40 {
            let lat = lat0 + k as f64 * 0.1;
            let u = unit_ll(lat, lon0 + 1.0);
            let x = Geo { el: 0.0, az: 0.0, rng: 0.0, off_nadir: 0.0, lam: dot3(&u, &tc.unit).acos(), sub_lat: lat, sub_lon: lon0 + 1.0, alt: 500.0 };
            let xa = Geo { lam: ta.poly.as_ref().unwrap().dist(&u, lon0 + 1.0, lat), ..x };
            let (gc, ga) = (g_vis(&x, &tc, 10.0), g_vis(&xa, &ta, 10.0));
            if x.lam >= tc.r_rad {
                // 區域外：判定值（決定過頂起訖）應幾乎相同
                assert!((gc - ga).abs() < 0.05, "lat {lat}: 圓 {gc} 多邊形 {ga}");
            } else {
                // 區域內：兩者都在時段內（圓的判定值會繼續增加，多邊形固定為可見地心角）
                assert!(gc > 0.0 && ga > 0.0);
            }
        }
    }

    use super::*;

    fn brief_fixture() -> Result_ {
        let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let mk = |n: u32, name: &str, sensor: &str, a: &str, b: &str, cov: bool| PassRow {
            norad_id: n, name: name.into(), orig_name: String::new(), group: String::new(), sensor: sensor.into(), site: "台北".into(),
            start: t(a), end: t(b), duration_s: 0.0, tca: t(a), max_el_deg: 0.0, az_tca_deg: 0.0, range_km: 0.0, min_off_nadir_deg: 0.0,
            ground_dist_km: 0.0, sub_lat: 0.0, sub_lon: 0.0, alt_km: 0.0, direction: "升軌", look_deg: 30.0, look_from: "預設",
            swath_radius_km: 0.0, coverable: cov, img_start: if cov { Some(t(a)) } else { None }, img_end: if cov { Some(t(b)) } else { None },
            img_duration_s: 0.0, sun_el_deg: 0.0, sunlit: true, tle_epoch: None, lead_days: f64::NAN, est_err_s: None,
        };
        let mut brief = HashMap::new();
        brief.insert(1, ("中共".to_string(), "判優於1公尺".to_string()));
        brief.insert(2, ("中共".to_string(), String::new()));
        Result_ {
            passes: vec![
                mk(1, "四維高景2號02星", "光學", "2026-11-30T22:27:30Z", "2026-11-30T22:30:34Z", true),
                mk(2, "遙感32號2B星", "電子偵察", "2026-11-30T18:26:30Z", "2026-11-30T18:27:05Z", true),
                mk(3, "X, \"Y\"", "雷達", "2026-11-30T16:27:49Z", "2026-11-30T16:31:43Z", true),
                mk(4, "不可偵照", "光學", "2026-11-30T17:00:00Z", "2026-11-30T17:05:00Z", false),
            ],
            sun: vec![], errors: vec![], summary: json!({}), tz: FixedOffset::east_opt(8 * 3600).unwrap(), brief,
            tles: vec![(1, tle_title(1, "", "四維高景2號02星"), "1 00001U 24001A   26335.50000000  .00000000  00000-0  00000-0 0  9990".into(),
                        "2 00001  97.5000 100.0000 0001000  90.0000 270.0000 15.00000000    09".into()),
                       (2, tle_title(2, "YAOGAN-32 02B", "遙感32號2B星"), "1 00002U".into(), "2 00002".into())],
            fresh: vec![],
        }
    }

    #[test]
    fn freshness() {
        assert_eq!(fresh_level(5.0), "新鮮");
        assert_eq!(fresh_level(24.0), "新鮮");
        assert_eq!(fresh_level(48.0), "尚可");
        assert_eq!(fresh_level(100.0), "偏舊");
        assert_eq!(fresh_level(200.0), "過期");
        assert_eq!(fresh_level(f64::NAN), "無法判讀");
        let mut r = brief_fixture();
        let ep = tle_epoch("1 00001U 24001A   26335.50000000  .00000000  00000-0  00000-0 0  9990");
        assert_eq!(ep.map(|t| t.format("%Y-%m-%d %H:%M:%S%.3f").to_string()).as_deref(), Some("2026-12-01 12:00:00.000"));
        r.summary = json!({"fresh": {"analyzed": "2026-12-03T12:00:00Z"}});
        r.fresh = vec![FreshRow {
            norad_id: 1, name: "四維高景2號02星".into(), orig_name: "SUPERVIEW NEO-2 02".into(), group: "光學".into(), sensor: "光學".into(),
            epoch_raw: "26335.50000000".into(), tle_epoch: ep, age_h: 48.0, level: fresh_level(48.0),
            lead_start_d: 2.0, lead_end_d: 9.0, passes: 3, est_err_end_s: Some(12.5),
        }];
        let c = fresh_csv(&r);
        let lines: Vec<&str> = c.trim_start_matches('\u{FEFF}').lines().collect();
        assert!(lines[0].starts_with("NORAD,名稱,Space-Track原名,群組,感測器,TLE曆元(UTC),TLE曆元(UTC+8),TLE曆元原值,分析時間(UTC)"));
        assert_eq!(lines[1], "1,四維高景2號02星,SUPERVIEW NEO-2 02,光學,光學,2026-12-01 12:00:00.000,2026-12-01 20:00:00.000,26335.50000000,2026-12-03 12:00:00,48,2,尚可,2,9,3,12.5");
    }

    #[test]
    fn brief_csvs() {
        let r = brief_fixture();
        let a = brief_a_csv(&r, &BriefOpt::default());
        let lines: Vec<&str> = a.trim_start_matches('\u{FEFF}').lines().collect();
        assert_eq!(lines[0], "經過日期,衛星隸屬,衛星種類,國際名稱,解析度,開始時間,結束時間,NORAD,中心點");
        assert_eq!(lines[1], "2026-12-01,中共,電子偵察,遙感32號2B星,,02:26:30,02:27:05,2,台北");
        assert_eq!(lines[2], "2026-12-01,中共,光學,四維高景2號02星,判優於1公尺,06:27:30,06:30:34,1,台北");
        assert_eq!(lines[3], "2026-12-01,,雷達,\"X, \"\"Y\"\"\",,00:27:49,00:31:43,3,台北");
        assert_eq!(lines.len(), 4, "不可偵照的不列");
        let b = brief_b_csv(&r, &BriefOpt::default());
        let lines: Vec<&str> = b.trim_start_matches('\u{FEFF}').lines().collect();
        assert_eq!(lines[0], "經過日期,國際名稱,過頂時間,種類,NORAD,中心點");
        assert_eq!(lines[1], "12月1日,\"X, \"\"Y\"\"\",0027-0031,雷達,3,台北");
        assert_eq!(lines[3], "12月1日,四維高景2號02星,0627-0630,光學,1,台北");
        // 客戶「最終輸出格式」：只要光學、4 欄
        let mut q = HashMap::new();
        q.insert("types".to_string(), "光學".to_string());
        q.insert("compact".to_string(), "1".to_string());
        let opt = BriefOpt::from_query(&q);
        let b = brief_b_csv(&r, &opt);
        let lines: Vec<&str> = b.trim_start_matches('\u{FEFF}').lines().collect();
        assert_eq!(lines, vec!["經過日期,國際名稱,過頂時間,種類", "12月1日,四維高景2號02星,0627-0630,光學"]);
        assert_eq!(brief_a_csv(&r, &opt).lines().count(), 2, "檔案 A 也套用種類篩選（compact 只影響 B）");
        q.insert("types".to_string(), "雷達,其他".to_string());
        assert_eq!(brief_b_csv(&r, &BriefOpt::from_query(&q)).lines().count(), 2);
        assert_eq!(owner_label("中國", "CIS"), "中共");
        assert_eq!(owner_label("不明", ""), "");
        assert_eq!(owner_label("美國", "CIS"), "美國", "系統分類優先");
        assert_eq!(owner_label("其他", "PRC"), "中共", "未收錄的新物體用 SATCAT 代碼");
        assert_eq!(owner_label("其他", "TBD"), "");
        assert_eq!(owner_label("", "ORB"), "ORB");
        let t = tle_file(&r);
        assert!(t.starts_with("NORAD 1\r\n1 00001U"), "中文名稱改用 NORAD");
        assert!(t.contains("\r\nYAOGAN-32 02B\r\n1 00002U\r\n2 00002\r\n"), "更名過的用 Space-Track 原名");
        assert_eq!(tle_title(3, "", "A VERY LONG SATELLITE NAME 12345"), "A VERY LONG SATELLITE NA");
        assert!(check_attrs(&vec![SatAttr { norad: 5, owner: String::new(), resolution: String::new(), note: String::new() }; 2]).is_err(), "重複 NORAD");
    }

    #[test]
    fn footprint_geometry() {
        // 500 km 高度：離天底 15° ≈ 地面半徑 135 km；30° ≈ 290 km
        let r15 = lam_eta(500.0, 15.0) * RE;
        let r30 = lam_eta(500.0, 30.0) * RE;
        assert!((r15 - 135.0).abs() < 5.0, "{r15}");
        assert!((r30 - 290.0).abs() < 10.0, "{r30}");
        // 仰角 0° 地心角 ≈ 22°
        assert!((lam_eps(500.0, 0.0).to_degrees() - 22.0).abs() < 0.3);
        assert!(lam_eta(500.0, 80.0) <= lam_eps(500.0, 0.0) + 1e-9, "超過地平取地平");
    }

    #[test]
    fn solver_helpers() {
        let f = |x: f64| Some(-(x - 37.0).powi(2) + 100.0);
        let (t, v) = gmax(&f, 0.0, 100.0).unwrap();
        assert!((t - 37.0).abs() < 1.0 && (v - 100.0).abs() < 1.0);
        let r = root(&f, 0.0, 37.0);
        assert!((r - 27.0).abs() < 1.0, "{r}");
        let r = root(&f, 100.0, 37.0);
        assert!((r - 47.0).abs() < 1.0, "{r}");
    }

    #[test]
    fn error_curve() {
        let c = vec![
            ErrStat { lead_days: 1.0, n: 5, time_p90_s: 2.0, ..Default::default() },
            ErrStat { lead_days: 3.0, n: 5, time_p90_s: 10.0, ..Default::default() },
        ];
        assert_eq!(est_err(&c, 2.0), Some(6.0));
        assert_eq!(est_err(&c, 0.5), Some(1.0));
        assert_eq!(est_err(&c, 6.0), Some(20.0));
        assert_eq!(bucket_of(0.2), None);
        assert_eq!(bucket_of(1.2), Some(0));
        assert_eq!(bucket_of(4.0), Some(3));
        let s = summarize(&[(0, 1.0, 1.0), (0, 3.0, 2.0), (2, 9.0, 4.0)]);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].pos_med_km, 3.0);
    }

    #[test]
    fn iss_pass_over_taipei() {
        let l1 = "1 25544U 98067A   24001.50000000  .00016717  00000-0  10270-3 0  9005";
        let l2 = "2 25544  51.6416 247.4627 0006703 130.5360 325.0288 15.72125391563537";
        let sj = SatJob {
            norad: 25544, name: "ISS".into(), orig: String::new(), group: String::new(), sensor: "optical".into(),
            look: 30.0, look_from: "預設", line1: l1.into(), line2: l2.into(),
        };
        let site = Site { name: "台北".into(), lat: 25.033, lon: 121.565, alt_m: 10.0, radius_km: 0.0, note: String::new(), rings: Vec::new() };
        let tg = vec![Target::new(site.clone())];
        let req: Req = serde_json::from_value(json!({"sites": [site], "norads": [25544], "only_coverable": false, "daylight": "none"})).unwrap();
        let t0 = Utc.with_ymd_and_hms(2024, 1, 1, 12, 0, 0).unwrap();
        let ps = sat_passes(&sj, &tg, t0, 3.0 * 86400.0, &req);
        assert!(!ps.is_empty(), "3 天內台北應有 ISS 過頂");
        for p in &ps {
            assert!(p.max_el_deg >= 10.0 - 0.2 && p.end > p.start && p.tca >= p.start && p.tca <= p.end, "{p:?}");
            assert!(p.duration_s < 900.0);
            if p.coverable {
                assert!(p.min_off_nadir_deg <= 30.0 + 0.3 && p.img_duration_s > 0.0);
            }
            // 起點仰角 ≈ 門檻
            let pr = Propagator::from_tle(l1, l2).unwrap();
            let s = sat_state(&pr, &p.start).unwrap();
            assert!((geo(&s, &tg[0]).el - 10.0).abs() < 0.3);
        }
        // 半徑 300 km 的區域：可偵照次數 ≥ 單點
        let mut site2 = req.sites[0].clone();
        site2.radius_km = 300.0;
        let tg2 = vec![Target::new(site2)];
        let req2 = Req { only_coverable: true, ..req.clone() };
        let a = sat_passes(&sj, &tg, t0, 3.0 * 86400.0, &req2).len();
        let b = sat_passes(&sj, &tg2, t0, 3.0 * 86400.0, &req2).len();
        assert!(b >= a, "{a} {b}");
        // 日出日落：台北 2024-01-01 約 06:39／17:17（UTC+8）
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let day0 = tz.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap().with_timezone(&Utc);
        let (r, s, _) = sun_events(&req.sites[0], day0);
        let (r, s) = (r.unwrap().with_timezone(&tz), s.unwrap().with_timezone(&tz));
        assert_eq!(r.format("%H").to_string(), "06");
        assert_eq!(s.format("%H").to_string(), "17");
    }
}
