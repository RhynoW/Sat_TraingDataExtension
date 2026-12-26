//! 拍攝排程模擬（單機版專屬）：多個地面目標（預設 30 個中國大陸港口）× Vantor 光學衛星星系。
//!
//! 條件：
//! - 每顆衛星每天（台灣時間日曆日）最多拍 `per_day` 張（預設 1）；每個目標拍到 1 張即完成。
//! - 拍攝時刻目標的離天底角 ≤ `max_off_nadir`（預設 15°）、目標太陽仰角 ≥ `min_sun_el`（預設 10°，光學需白天）。
//! - 目標點雲量預報 < `max_cloud`（預設 20%）。來源可選 MET Norway（預設）、Open-Meteo（NOAA GFS）或兩者取較保守值，
//!   與任務規劃頁同一套快取（見 mission::WxSrc）。
//! - 除內建 Vantor 衛星外，請求可帶 `custom_sats` 自選任一 NORAD（需在資料庫有 TLE；GSD／高度／價格等級自填）。
//! - 解析度越高價格越貴：價格等級依天底全色 GSD 排序（WorldView-1 最便宜 … WorldView-3 最貴），可在請求中覆寫。
//!
//! 方案比較（`/api/tasking/compare`）：拍攝機會以最寬條件只算一次，再依各方案的角度、天數、雲量、名額重新指派。
//! 雲量預報可信度依預報時效分級（≤ 48 h 高、≤ 96 h 中、其餘低），標在每個拍攝機會上。
//!
//! 指派以最小成本最大流求解：先讓拍到的目標數最多，再讓價格等級總和最低（同等級再取離天底角小、雲量低者）。
//! 每個「衛星 × 日」是一個名額節點，名額 → 目標的邊取該日該衛星對該目標最好的一次拍攝機會。
//!
//! 拍攝機會搜尋：每 10 s 計算星下點，對每個目標找地心角的局部極小（門檻依離天底角上限換算，見 `lam_pre`），
//! 在前後兩步之間以黃金分割求離天底角最小時刻（站心幾何用橢球）。

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, SecondsFormat, TimeZone, Utc};
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::assets;
use crate::physics::{eci_to_llh, gmst_rad, teme_to_ecef, Observer, Propagator};
use crate::state::AppState;

/// Vantor 衛星規格：(NORAD, 名稱, 天底全色 GSD m, 規格對應運轉高度 h0 km, 預設價格等級 1=最便宜)
/// GSD／h0 與任務規劃頁 mission.js SENSOR 表相同（Vantor 公開規格，經 PGC 整理）。
/// 價格等級只依解析度排序，不是實際報價。
pub const SATS: &[(u32, &str, f64, f64, u8)] = &[
    (32060, "WorldView-1", 0.50, 496.0, 1),
    (35946, "WorldView-2", 0.46, 770.0, 2),
    (33331, "GeoEye-1", 0.41, 681.0, 3),
    (59625, "WorldView Legion 1", 0.34, 518.0, 4),
    (59626, "WorldView Legion 2", 0.34, 518.0, 4),
    (60452, "WorldView Legion 3", 0.34, 518.0, 4),
    (60453, "WorldView Legion 4", 0.34, 518.0, 4),
    (62900, "WorldView Legion 5", 0.34, 518.0, 4),
    (62901, "WorldView Legion 6", 0.34, 518.0, 4),
    (40115, "WorldView-3", 0.31, 617.0, 5),
];

/// 預設目標：中國大陸 30 個主要港口（港區代表點，依公開地理資訊整理之近似座標；頁面可修改）
pub const PORTS: &[(&str, f64, f64)] = &[
    ("大連港（大窯灣）", 39.050, 121.900),
    ("營口港（鮁魚圈）", 40.270, 122.100),
    ("丹東港", 39.820, 124.150),
    ("秦皇島港", 39.920, 119.620),
    ("唐山港（曹妃甸）", 38.950, 118.500),
    ("天津港", 38.980, 117.780),
    ("煙台港", 37.560, 121.400),
    ("威海港", 37.510, 122.130),
    ("青島港（前灣）", 36.020, 120.200),
    ("日照港", 35.380, 119.560),
    ("連雲港港", 34.750, 119.450),
    ("南通港", 31.980, 120.870),
    ("太倉港", 31.620, 121.230),
    ("上海外高橋港區", 31.360, 121.600),
    ("上海洋山港", 30.625, 122.065),
    ("寧波舟山港（北侖）", 29.930, 121.860),
    ("溫州港", 27.970, 120.730),
    ("福州港（江陰）", 25.450, 119.330),
    ("泉州港", 24.800, 118.720),
    ("廈門港（海滄）", 24.460, 118.040),
    ("汕頭港", 23.350, 116.700),
    ("深圳鹽田港", 22.570, 114.280),
    ("深圳蛇口港", 22.470, 113.890),
    ("廣州南沙港", 22.670, 113.670),
    ("珠海高欄港", 21.940, 113.230),
    ("湛江港", 21.200, 110.410),
    ("北海港", 21.480, 109.080),
    ("欽州港", 21.680, 108.620),
    ("防城港", 21.600, 108.350),
    ("海口港", 20.050, 110.150),
];

const STEP_S: f64 = 10.0;
/// 地心角局部極小的預篩門檻（rad）：最高衛星（約 800 km）在 `max_off` 離天底角下的地心角再加 0.01 rad 餘裕。
/// 15° 約 0.045 rad、25° 約 0.067 rad；超過地平線時取地平線地心角。
pub fn lam_pre(max_off: f64) -> f64 {
    let k = (crate::physics::R_EARTH_KM + 800.0) / crate::physics::R_EARTH_KM;
    let s = k * max_off.to_radians().sin();
    let lam = if s >= 1.0 { (1.0 / k).acos() } else { s.asin() - max_off.to_radians() };
    lam.max(0.0) + 0.01
}
const MAX_PORTS: usize = 60;
const MAX_DAYS: i64 = 7;
const MAX_CUSTOM_SATS: usize = 20;

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/tasking", get(page))
        .route("/api/tasking/config", get(config))
        .route("/api/tasking/sat_lookup", get(sat_lookup))
        .route("/api/tasking/plan", post(plan))
        .route("/api/tasking/compare", post(compare))
}

async fn page() -> Html<String> {
    let raw = assets::get("ext/tasking.html").unwrap_or_default();
    Html(String::from_utf8_lossy(&raw).replace("__BUILD__", env!("CARGO_PKG_VERSION")))
}

fn tz8() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).expect("tz")
}

fn iso(t: &DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

async fn config(State(st): State<Arc<AppState>>) -> Json<Value> {
    let idx = st.index();
    let tomorrow = (Utc::now().with_timezone(&tz8()).date_naive() + Duration::days(1)).to_string();
    Json(json!({
        "sats": SATS.iter().map(|&(n, label, gsd, h0, tier)| {
            let s = idx.sats.get(&n);
            json!({
                "norad_id": n, "label": label, "gsd_m": gsd, "h0_km": h0, "tier": tier,
                "in_index": s.and_then(|s| s.prop.as_ref()).is_some(),
                "tle_epoch": s.and_then(|s| s.prop.as_ref()).map(|p| p.epoch.and_utc().to_rfc3339()),
            })
        }).collect::<Vec<_>>(),
        "ports": PORTS.iter().map(|&(n, la, lo)| json!({"name": n, "lat": la, "lon": lo})).collect::<Vec<_>>(),
        "defaults": {"start": tomorrow, "days": 3, "per_day": 1, "max_cloud": 20.0, "max_off_nadir": 15.0, "min_sun_el": 10.0,
                     "cloud_src": "met"},
        "wx_sources": crate::mission::wx_sources_json(),
        "max_custom_sats": MAX_CUSTOM_SATS,
    }))
}

/// 自選衛星查詢：回傳名稱與是否有 TLE（頁面新增衛星時用）
async fn sat_lookup(State(st): State<Arc<AppState>>, axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>) -> Response {
    let Some(n) = q.get("norad").and_then(|v| v.trim().parse::<u32>().ok()) else {
        return jerr(StatusCode::BAD_REQUEST, "請輸入 NORAD 編號（數字）");
    };
    let idx = st.index();
    let Some(s) = idx.sats.get(&n) else {
        return Json(json!({"norad_id": n, "found": false, "in_index": false})).into_response();
    };
    let p = s.prop.as_ref();
    // TLE 第 2 行第 53–63 欄平均運動（圈／天）→ 半長軸 → 平均高度（km）
    let alt = s.line2.get(52..63).and_then(|x| x.trim().parse::<f64>().ok()).filter(|n| *n > 0.0).map(|n| {
        let n_rad_s = n * std::f64::consts::TAU / 86400.0;
        (398600.4418 / (n_rad_s * n_rad_s)).cbrt() - 6378.137
    });
    Json(json!({
        "norad_id": n, "found": true, "in_index": p.is_some(), "name": s.name,
        "tle_epoch": p.map(|p| p.epoch.and_utc().to_rfc3339()), "mean_alt_km": alt.map(r1),
    }))
    .into_response()
}

// ── 請求 ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct PortIn {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SatIn {
    pub norad: u32,
    #[serde(default = "d_true")]
    pub enabled: bool,
    pub tier: Option<u8>,
}

/// 自選衛星（不在內建清單者）
#[derive(Debug, Clone, Deserialize)]
pub struct CustomSat {
    pub norad: u32,
    #[serde(default)]
    pub label: String,
    /// 天底全色 GSD（m）
    pub gsd_m: f64,
    /// 規格對應運轉高度（km）；未填用 500
    pub h0_km: Option<f64>,
    pub tier: Option<u8>,
    #[serde(default = "d_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Req {
    /// 起始日（台灣時間 YYYY-MM-DD），預設明天
    pub start: Option<String>,
    #[serde(default = "d_days")]
    pub days: i64,
    #[serde(default = "d_per_day")]
    pub per_day: u32,
    #[serde(default = "d_cloud")]
    pub max_cloud: f64,
    #[serde(default = "d_off")]
    pub max_off_nadir: f64,
    #[serde(default = "d_sun")]
    pub min_sun_el: f64,
    /// 雲量預報缺資料時：false＝不可拍（預設）、true＝視為通過（純幾何模擬）
    #[serde(default)]
    pub allow_missing_cloud: bool,
    #[serde(default)]
    pub ports: Vec<PortIn>,
    #[serde(default)]
    pub sats: Vec<SatIn>,
    #[serde(default)]
    pub custom_sats: Vec<CustomSat>,
    /// 雲量來源：met（預設）／om／max
    #[serde(default)]
    pub cloud_src: Option<String>,
}

fn d_true() -> bool {
    true
}
fn d_days() -> i64 {
    3
}
fn d_per_day() -> u32 {
    1
}
fn d_cloud() -> f64 {
    20.0
}
fn d_off() -> f64 {
    15.0
}
fn d_sun() -> f64 {
    10.0
}

// ── 拍攝機會 ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Opp {
    pub sat: usize,
    pub port: usize,
    pub t: DateTime<Utc>,
    pub day: usize,
    pub off_nadir: f64,
    pub el: f64,
    pub az: f64,
    pub alt_km: f64,
    pub sun_el: f64,
    pub gsd_m: f64,
    pub sub_lat: f64,
    pub sub_lon: f64,
    pub cloud: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OppStatus {
    Ok,
    Night,
    Cloudy,
    NoCloud,
}

impl OppStatus {
    fn key(self) -> &'static str {
        match self {
            OppStatus::Ok => "ok",
            OppStatus::Night => "night",
            OppStatus::Cloudy => "cloudy",
            OppStatus::NoCloud => "no_cloud",
        }
    }
}

pub struct Target {
    pub lat: f64,
    pub lon: f64,
    obs: Observer,
    unit: [f64; 3],
}

impl Target {
    pub fn new(lat: f64, lon: f64) -> Self {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        Self { lat, lon, obs: Observer::new(lat, lon, 0.0), unit: [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()] }
    }
}

/// 某時刻衛星對目標的 (離天底角°, 仰角°, 方位°, 斜距 km, [lat, lon, alt])
fn geom(p: &Propagator, tg: &Target, t: &DateTime<Utc>) -> Option<(f64, f64, f64, f64, [f64; 3])> {
    let r = p.position(t)?;
    let g = gmst_rad(t);
    let (el, az, rng) = tg.obs.elaz(&r, g);
    let e = teme_to_ecef(&r, g);
    let v = [tg.obs.x0 - e[0], tg.obs.y0 - e[1], tg.obs.z0 - e[2]];
    let n1 = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
    let n2 = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    let c = (-(e[0] * v[0] + e[1] * v[1] + e[2] * v[2]) / (n1 * n2)).clamp(-1.0, 1.0);
    Some((c.acos().to_degrees(), el, az, rng, eci_to_llh(&r, g)))
}

fn at(t0: &DateTime<Utc>, s: f64) -> DateTime<Utc> {
    *t0 + Duration::milliseconds((s * 1000.0).round() as i64)
}

/// 一顆衛星在 [t0, t0+span] 對所有目標的拍攝機會（離天底角 ≤ max_off）
pub fn sat_opps(
    p: &Propagator,
    targets: &[Target],
    t0: &DateTime<Utc>,
    span_s: f64,
    max_off: f64,
) -> Vec<(usize, DateTime<Utc>, f64, f64, f64, f64, [f64; 3])> {
    let n = (span_s / STEP_S).ceil() as usize;
    let nt = targets.len();
    // 每個目標保留前兩步的地心角
    let mut prev2 = vec![f64::INFINITY; nt];
    let mut prev1 = vec![f64::INFINITY; nt];
    let lam_max = lam_pre(max_off);
    let mut out = Vec::new();
    for i in 0..=n {
        let s = (i as f64 * STEP_S).min(span_s);
        let t = at(t0, s);
        let cur: Vec<f64> = match p.position(&t) {
            Some(r) => {
                let llh = eci_to_llh(&r, gmst_rad(&t));
                let (la, lo) = (llh[0].to_radians(), llh[1].to_radians());
                let u = [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()];
                targets
                    .iter()
                    .map(|tg| (u[0] * tg.unit[0] + u[1] * tg.unit[1] + u[2] * tg.unit[2]).clamp(-1.0, 1.0).acos())
                    .collect()
            }
            None => vec![f64::INFINITY; nt],
        };
        if i >= 2 {
            for j in 0..nt {
                let (a, b, c) = (prev2[j], prev1[j], cur[j]);
                if b < lam_max && b <= a && b <= c {
                    // 局部極小在 i-1；於 [i-2, i] 以黃金分割求離天底角最小
                    let (lo, hi) = (((i - 2) as f64 * STEP_S).max(0.0), s);
                    let f = |x: f64| geom(p, &targets[j], &at(t0, x)).map(|g| if g.1 > 0.0 { g.0 } else { 180.0 }).unwrap_or(180.0);
                    let (mut a0, mut b0) = (lo, hi);
                    let gr = 0.618_033_988_75;
                    let mut x1 = b0 - gr * (b0 - a0);
                    let mut x2 = a0 + gr * (b0 - a0);
                    let (mut f1, mut f2) = (f(x1), f(x2));
                    for _ in 0..40 {
                        if f1 < f2 {
                            b0 = x2;
                            x2 = x1;
                            f2 = f1;
                            x1 = b0 - gr * (b0 - a0);
                            f1 = f(x1);
                        } else {
                            a0 = x1;
                            x1 = x2;
                            f1 = f2;
                            x2 = a0 + gr * (b0 - a0);
                            f2 = f(x2);
                        }
                        if b0 - a0 < 0.05 {
                            break;
                        }
                    }
                    let x = 0.5 * (a0 + b0);
                    let tt = at(t0, x);
                    if let Some((off, el, az, rng, llh)) = geom(p, &targets[j], &tt) {
                        if el > 0.0 && off <= max_off {
                            out.push((j, tt, off, el, az, rng, llh));
                        }
                    }
                }
            }
        }
        prev2 = std::mem::replace(&mut prev1, cur);
    }
    out
}

/// 估算目標點 GSD（m）：GSD 與斜距成正比、跨軌方向另除以入射角餘弦，取幾何平均（同 mission.js gsdAt）
pub fn gsd_at(gsd0: f64, h0: f64, rng_km: f64, el_deg: f64) -> f64 {
    let k = rng_km / h0;
    let inc = (90.0 - el_deg).to_radians();
    k * gsd0 / inc.cos().max(0.05).sqrt()
}

/// 雲量序列中時刻 t 的總雲量（%）
fn cloud_at(v: &Value, t: i64) -> Option<f64> {
    crate::mission::wx_row_at(v, t)?[1].as_f64()
}

// ── 最小成本最大流 ───────────────────────────────────────────────────────────

struct Edge {
    to: usize,
    cap: i64,
    cost: i64,
}

pub struct Mcmf {
    g: Vec<Vec<usize>>,
    e: Vec<Edge>,
}

impl Mcmf {
    pub fn new(n: usize) -> Self {
        Self { g: vec![Vec::new(); n], e: Vec::new() }
    }

    /// 加邊，回傳正向邊的索引
    pub fn add(&mut self, a: usize, b: usize, cap: i64, cost: i64) -> usize {
        let id = self.e.len();
        self.g[a].push(id);
        self.e.push(Edge { to: b, cap, cost });
        self.g[b].push(id + 1);
        self.e.push(Edge { to: a, cap: 0, cost: -cost });
        id
    }

    pub fn flow_on(&self, id: usize) -> i64 {
        self.e[id + 1].cap
    }

    /// 連續最短路（SPFA）：回傳 (最大流, 該流量下最小成本)
    pub fn run(&mut self, s: usize, t: usize) -> (i64, i64) {
        let n = self.g.len();
        let (mut flow, mut cost) = (0, 0);
        loop {
            let mut dist = vec![i64::MAX; n];
            let mut inq = vec![false; n];
            let mut pe = vec![usize::MAX; n];
            let mut q = std::collections::VecDeque::new();
            dist[s] = 0;
            q.push_back(s);
            while let Some(u) = q.pop_front() {
                inq[u] = false;
                for &id in &self.g[u] {
                    let ed = &self.e[id];
                    if ed.cap > 0 && dist[u] + ed.cost < dist[ed.to] {
                        dist[ed.to] = dist[u] + ed.cost;
                        pe[ed.to] = id;
                        if !inq[ed.to] {
                            inq[ed.to] = true;
                            q.push_back(ed.to);
                        }
                    }
                }
            }
            if dist[t] == i64::MAX {
                break;
            }
            let mut f = i64::MAX;
            let mut v = t;
            while v != s {
                let id = pe[v];
                f = f.min(self.e[id].cap);
                v = self.e[id ^ 1].to;
            }
            let mut v = t;
            while v != s {
                let id = pe[v];
                self.e[id].cap -= f;
                self.e[id ^ 1].cap += f;
                v = self.e[id ^ 1].to;
            }
            flow += f;
            cost += f * dist[t];
        }
        (flow, cost)
    }
}

/// 指派：slots = 衛星數 × 天數（每個名額容量 per_day），opps 中 status==Ok 者為候選。
/// 回傳被選中的 opp 索引。邊成本＝價格等級 × 100000 ＋ 離天底角×100 ＋ 雲量×10（等級優先，同等級取角度小、雲少）
pub fn assign(opps: &[Opp], ok: &[bool], tiers: &[u8], n_sats: usize, n_days: usize, n_ports: usize, per_day: u32) -> Vec<usize> {
    // 每個 (sat, day, port) 只留最好的一次
    let mut best: HashMap<(usize, usize, usize), usize> = HashMap::new();
    let score = |o: &Opp| (o.off_nadir * 100.0 + o.cloud.unwrap_or(50.0) * 10.0).round() as i64;
    for (i, o) in opps.iter().enumerate() {
        if !ok[i] {
            continue;
        }
        let k = (o.sat, o.day, o.port);
        match best.get(&k) {
            Some(&j) if score(&opps[j]) <= score(o) => {}
            _ => {
                best.insert(k, i);
            }
        }
    }
    let n_slots = n_sats * n_days;
    let (src, sink) = (n_slots + n_ports, n_slots + n_ports + 1);
    let mut g = Mcmf::new(n_slots + n_ports + 2);
    for s in 0..n_slots {
        g.add(src, s, per_day as i64, 0);
    }
    for p in 0..n_ports {
        g.add(n_slots + p, sink, 1, 0);
    }
    let mut keys: Vec<_> = best.into_iter().collect();
    keys.sort();
    let edges: Vec<(usize, usize)> = keys
        .iter()
        .map(|&((s, d, p), i)| {
            let o = &opps[i];
            (g.add(s * n_days + d, n_slots + p, 1, tiers[s] as i64 * 100_000 + score(o)), i)
        })
        .collect();
    g.run(src, sink);
    edges.into_iter().filter(|(id, _)| g.flow_on(*id) > 0).map(|(_, i)| i).collect()
}

// ── API ──────────────────────────────────────────────────────────────────────

fn jerr(s: StatusCode, m: impl Into<String>) -> Response {
    (s, Json(json!({"error": m.into()}))).into_response()
}

type SatRow = (u32, String, f64, f64, u8);

/// 驗證、夾限後的請求
struct Prep {
    now: DateTime<Utc>,
    start_d: NaiveDate,
    days: i64,
    per_day: u32,
    max_cloud: f64,
    max_off: f64,
    min_sun: f64,
    allow_missing: bool,
    ports: Vec<PortIn>,
    sats: Vec<SatRow>,
    src: crate::mission::WxSrc,
}

fn prep(req: &Req) -> Result<Prep, Response> {
    let tz = tz8();
    let now = Utc::now();
    let today = now.with_timezone(&tz).date_naive();
    let start_d = match req.start.as_deref().filter(|s| !s.is_empty()) {
        Some(s) => match NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            Ok(d) => d,
            Err(_) => return Err(jerr(StatusCode::BAD_REQUEST, "起始日格式應為 YYYY-MM-DD")),
        },
        None => today + Duration::days(1),
    };
    if start_d < today || start_d > today + Duration::days(10) {
        return Err(jerr(StatusCode::BAD_REQUEST, "起始日需在今天到 10 天內"));
    }
    let ports: Vec<PortIn> = if req.ports.is_empty() {
        PORTS.iter().map(|&(n, la, lo)| PortIn { name: n.into(), lat: la, lon: lo }).collect()
    } else {
        req.ports.clone()
    };
    if ports.len() > MAX_PORTS {
        return Err(jerr(StatusCode::BAD_REQUEST, format!("目標最多 {MAX_PORTS} 個")));
    }
    if let Some(p) = ports.iter().find(|p| !(-85.0..=85.0).contains(&p.lat) || !(-180.0..=180.0).contains(&p.lon)) {
        return Err(jerr(StatusCode::BAD_REQUEST, format!("「{}」座標超出範圍", p.name)));
    }
    // 衛星：預設全選、預設等級；請求可停用或改等級
    let over: HashMap<u32, &SatIn> = req.sats.iter().map(|s| (s.norad, s)).collect();
    let mut sats: Vec<SatRow> = SATS
        .iter()
        .filter(|s| over.get(&s.0).is_none_or(|o| o.enabled))
        .map(|&(n, l, g, h, t)| (n, l.to_string(), g, h, over.get(&n).and_then(|o| o.tier).unwrap_or(t).clamp(1, 9)))
        .collect();
    if req.custom_sats.len() > MAX_CUSTOM_SATS {
        return Err(jerr(StatusCode::BAD_REQUEST, format!("自選衛星最多 {MAX_CUSTOM_SATS} 顆")));
    }
    for c in req.custom_sats.iter().filter(|c| c.enabled) {
        if SATS.iter().any(|s| s.0 == c.norad) || sats.iter().any(|s| s.0 == c.norad) {
            continue; // 內建衛星用上面的勾選／等級；重複的自選只取第一筆
        }
        if c.norad == 0 || !(0.05..=100.0).contains(&c.gsd_m) {
            return Err(jerr(StatusCode::BAD_REQUEST, format!("自選衛星 {}：NORAD 需 > 0、GSD 需在 0.05–100 m", c.norad)));
        }
        let h0 = c.h0_km.unwrap_or(500.0);
        if !(150.0..=2000.0).contains(&h0) {
            return Err(jerr(StatusCode::BAD_REQUEST, format!("自選衛星 {}：高度需在 150–2000 km", c.norad)));
        }
        let label = if c.label.trim().is_empty() { format!("NORAD {}", c.norad) } else { c.label.trim().chars().take(40).collect() };
        sats.push((c.norad, label, c.gsd_m, h0, c.tier.unwrap_or(3).clamp(1, 9)));
    }
    if sats.is_empty() {
        return Err(jerr(StatusCode::BAD_REQUEST, "請至少選一顆衛星"));
    }
    Ok(Prep {
        now,
        start_d,
        days: req.days.clamp(1, MAX_DAYS),
        per_day: req.per_day.clamp(1, 5),
        max_cloud: req.max_cloud.clamp(0.0, 100.0),
        max_off: req.max_off_nadir.clamp(1.0, 45.0),
        min_sun: req.min_sun_el.clamp(-90.0, 60.0),
        allow_missing: req.allow_missing_cloud,
        ports,
        sats,
        src: crate::mission::WxSrc::parse(req.cloud_src.as_deref()),
    })
}

/// 拍攝機會＋雲量。`max_off`／`days` 可比請求寬（方案比較只算一次，再依各方案條件篩選）
struct Gath {
    t0: DateTime<Utc>,
    t_end: DateTime<Utc>,
    opps: Vec<Opp>,
    missing_sats: Vec<usize>,
    need: Vec<usize>,
    wx_missing: usize,
    updated: Option<String>,
    stale: bool,
    wx_err: Option<String>,
}

async fn gather(st: &Arc<AppState>, p: &Prep, max_off: f64, days: i64) -> Result<Gath, Response> {
    let tz = tz8();
    let start_d = p.start_d;
    let day0 = tz.from_local_datetime(&start_d.and_hms_opt(0, 0, 0).expect("t")).single().expect("tz").with_timezone(&Utc);
    let t_end = day0 + Duration::days(days);
    let t0 = day0.max(p.now);
    let span = (t_end - t0).num_milliseconds() as f64 / 1000.0;

    // 1) 幾何＋日照（衛星平行）
    let targets: Arc<Vec<Target>> = Arc::new(p.ports.iter().map(|q| Target::new(q.lat, q.lon)).collect());
    let sats2 = p.sats.clone();
    let tg2 = targets.clone();
    let st2 = st.clone();
    let geo = tokio::task::spawn_blocking(move || {
        let idx = st2.index();
        let per: Vec<Vec<Opp>> = sats2
            .par_iter()
            .enumerate()
            .map(|(si, &(n, _, gsd0, h0, _))| {
                let Some(pr) = idx.sats.get(&n).and_then(|s| s.prop.as_ref()) else { return Vec::new() };
                sat_opps(pr, &tg2, &t0, span, max_off)
                    .into_iter()
                    .filter_map(|(j, t, off, el, az, rng, llh)| {
                        let day = (t.with_timezone(&tz).date_naive() - start_d).num_days();
                        if !(0..days).contains(&day) {
                            return None;
                        }
                        Some(Opp {
                            sat: si,
                            port: j,
                            t,
                            day: day as usize,
                            off_nadir: off,
                            el,
                            az,
                            alt_km: llh[2],
                            sun_el: crate::lunar::sun_elevation(tg2[j].lat, tg2[j].lon, 0.0, &t),
                            gsd_m: gsd_at(gsd0, h0, rng, el),
                            sub_lat: llh[0],
                            sub_lon: llh[1],
                            cloud: None,
                        })
                    })
                    .collect()
            })
            .collect();
        let missing: Vec<usize> =
            (0..sats2.len()).filter(|&si| idx.sats.get(&sats2[si].0).and_then(|x| x.prop.as_ref()).is_none()).collect();
        (per.into_iter().flatten().collect::<Vec<Opp>>(), missing)
    })
    .await;
    let Ok((mut opps, missing_sats)) = geo else {
        return Err(jerr(StatusCode::INTERNAL_SERVER_ERROR, "內部錯誤"));
    };
    opps.sort_by_key(|o| o.t);

    // 2) 雲量：只查有白天機會的目標（每批 6 個並行，遵守 MET Norway／Open-Meteo 條款）
    let need: Vec<usize> = {
        let mut v: Vec<usize> = opps.iter().filter(|o| o.sun_el >= p.min_sun).map(|o| o.port).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let mut wx: HashMap<usize, Value> = HashMap::new();
    let mut wx_err = None;
    for chunk in need.chunks(6) {
        let mut set = tokio::task::JoinSet::new();
        for &j in chunk {
            let (la, lo) = (p.ports[j].lat, p.ports[j].lon);
            let src = p.src;
            set.spawn(async move { (j, crate::mission::wx_series_src(src, la, lo, 0, true).await) });
        }
        while let Some(Ok((j, r))) = set.join_next().await {
            match r {
                Ok(v) => {
                    wx.insert(j, v);
                }
                Err(e) => wx_err = Some(e),
            }
        }
    }
    let (mut updated, mut stale) = (None::<String>, false);
    for v in wx.values() {
        stale |= v["stale"].as_bool().unwrap_or(false);
        if let Some(u) = v["updated_at"].as_str() {
            if updated.as_deref().is_none_or(|x| u > x) {
                updated = Some(u.to_string());
            }
        }
    }
    for o in opps.iter_mut() {
        o.cloud = wx.get(&o.port).and_then(|v| cloud_at(v, o.t.timestamp()));
    }
    let wx_missing = need.iter().filter(|j| !wx.contains_key(j)).count();
    Ok(Gath { t0, t_end, opps, missing_sats, need, wx_missing, updated, stale, wx_err })
}

/// 單一機會在給定條件下的狀態（角度、日期超出條件者由呼叫端另行排除）
fn status_of(o: &Opp, min_sun: f64, max_cloud: f64, allow_missing: bool) -> OppStatus {
    if o.sun_el < min_sun {
        OppStatus::Night
    } else {
        match o.cloud {
            None if !allow_missing => OppStatus::NoCloud,
            Some(c) if c >= max_cloud => OppStatus::Cloudy,
            _ => OppStatus::Ok,
        }
    }
}

/// 雲量預報可信度（依距離現在的預報時效）：≤ 48 h 高、≤ 96 h 中、其餘低
pub fn conf_of(lead_h: f64) -> &'static str {
    if lead_h <= 48.0 {
        "high"
    } else if lead_h <= 96.0 {
        "mid"
    } else {
        "low"
    }
}

async fn plan(State(st): State<Arc<AppState>>, Json(req): Json<Req>) -> Response {
    let p = match prep(&req) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let g = match gather(&st, &p, p.max_off, p.days).await {
        Ok(g) => g,
        Err(r) => return r,
    };
    let tz = tz8();
    let (start_d, days, per_day, max_cloud, max_off, min_sun) = (p.start_d, p.days, p.per_day, p.max_cloud, p.max_off, p.min_sun);
    let (ports, sats, opps) = (&p.ports, &p.sats, &g.opps);
    let status: Vec<OppStatus> = opps.iter().map(|o| status_of(o, min_sun, max_cloud, p.allow_missing)).collect();

    // 3) 指派
    let ok: Vec<bool> = status.iter().map(|s| *s == OppStatus::Ok).collect();
    let tiers: Vec<u8> = sats.iter().map(|s| s.4).collect();
    let n_days = days as usize;
    let mut chosen = assign(opps, &ok, &tiers, sats.len(), n_days, ports.len(), per_day);
    chosen.sort_by_key(|&i| opps[i].t);
    let chosen_of_port: HashMap<usize, usize> = chosen.iter().map(|&i| (opps[i].port, i)).collect();
    let lead_h = |i: usize| (opps[i].t - p.now).num_seconds() as f64 / 3600.0;

    let date_of = |d: usize| (start_d + Duration::days(d as i64)).to_string();
    let opp_json = |i: usize| {
        let o = &opps[i];
        json!({
            "i": i, "sat": o.sat, "norad_id": sats[o.sat].0, "sat_label": sats[o.sat].1, "tier": sats[o.sat].4,
            "port": o.port, "port_name": ports[o.port].name,
            "t": iso(&o.t), "t_local": o.t.with_timezone(&tz).format("%m-%d %H:%M:%S").to_string(),
            "date": date_of(o.day), "day": o.day,
            "off_nadir": r1(o.off_nadir), "el": r1(o.el), "az": r1(o.az), "alt_km": r1(o.alt_km),
            "sun_el": r1(o.sun_el), "gsd_m": r2(o.gsd_m), "cloud": o.cloud.map(r1),
            "lead_h": r1(lead_h(i)), "conf": conf_of(lead_h(i)),
            "sub_lat": r2(o.sub_lat), "sub_lon": r2(o.sub_lon), "status": status[i].key(),
            "chosen": chosen_of_port.get(&o.port) == Some(&i),
        })
    };

    // 4) 各目標狀態與未排入原因
    let port_rows: Vec<Value> = ports
        .iter()
        .enumerate()
        .map(|(j, q)| {
            let mine: Vec<usize> = (0..opps.len()).filter(|&i| opps[i].port == j).collect();
            let n_day = mine.iter().filter(|&&i| status[i] != OppStatus::Night).count();
            let n_ok = mine.iter().filter(|&&i| status[i] == OppStatus::Ok).count();
            let n_cloudy = mine.iter().filter(|&&i| status[i] == OppStatus::Cloudy).count();
            let (s, reason) = if let Some(&i) = chosen_of_port.get(&j) {
                ("scheduled", format!("{} {} 拍攝", sats[opps[i].sat].1, opps[i].t.with_timezone(&tz).format("%m-%d %H:%M")))
            } else if mine.is_empty() {
                ("no_pass", format!("期間內沒有離天底角 ≤ {max_off}° 的過頂"))
            } else if n_day == 0 {
                ("night", format!("{} 次符合角度的過頂都在夜間（太陽仰角 < {min_sun}°）", mine.len()))
            } else if n_ok == 0 {
                if n_cloudy > 0 {
                    ("cloudy", format!("{n_day} 次白天過頂，雲量都 ≥ {max_cloud}% 或無預報"))
                } else {
                    ("no_cloud", format!("{n_day} 次白天過頂都沒有雲量預報（離線或超出預報期）"))
                }
            } else {
                ("conflict", format!("有 {n_ok} 次可拍，但該衛星當天名額已排給其他目標"))
            };
            json!({"i": j, "name": q.name, "lat": q.lat, "lon": q.lon, "status": s, "reason": reason,
                   "n_pass": mine.len(), "n_day": n_day, "n_ok": n_ok,
                   "chosen": chosen_of_port.get(&j)})
        })
        .collect();

    // 名額表：sats × days → 所拍目標
    let slots: Vec<Value> = sats
        .iter()
        .enumerate()
        .map(|(si, s)| {
            let used: Vec<Vec<usize>> = (0..n_days)
                .map(|d| chosen.iter().copied().filter(|&i| opps[i].sat == si && opps[i].day == d).collect())
                .collect();
            json!({"sat": si, "norad_id": s.0, "label": s.1, "gsd_m": s.2, "tier": s.4,
                   "in_index": !g.missing_sats.contains(&si),
                   "n_ok": (0..opps.len()).filter(|&i| opps[i].sat == si && ok[i]).count(),
                   "used": used})
        })
        .collect();

    let covered = chosen.len();
    let tier_sum: u32 = chosen.iter().map(|&i| sats[opps[i].sat].4 as u32).sum();
    let feasible_ports = port_rows.iter().filter(|q| q["n_ok"].as_u64().unwrap_or(0) > 0).count();
    let usable_slots = {
        let mut v: Vec<(usize, usize)> = (0..opps.len()).filter(|&i| ok[i]).map(|i| (opps[i].sat, opps[i].day)).collect();
        v.sort_unstable();
        v.dedup();
        v.len() * per_day as usize
    };
    let conf_n = |c: &str| chosen.iter().filter(|&&i| conf_of(lead_h(i)) == c).count();
    Json(json!({
        "window": {"start_date": start_d.to_string(), "days": days, "start": iso(&g.t0), "end": iso(&g.t_end),
                   "dates": (0..n_days).map(date_of).collect::<Vec<_>>(), "tz": "UTC+8", "now": iso(&p.now)},
        "params": {"per_day": per_day, "max_cloud": max_cloud, "max_off_nadir": max_off, "min_sun_el": min_sun,
                   "allow_missing_cloud": p.allow_missing},
        "summary": {"ports": ports.len(), "covered": covered, "feasible_ports": feasible_ports,
                    "slots": sats.len() * n_days * per_day as usize, "usable_slots": usable_slots, "tier_sum": tier_sum,
                    "candidates": opps.len(), "ok_candidates": ok.iter().filter(|x| **x).count(),
                    "conf": {"high": conf_n("high"), "mid": conf_n("mid"), "low": conf_n("low")}},
        "cloud": {"source": p.src.label(), "src": p.src.key(), "updated_at": g.updated, "stale": g.stale,
                  "queried_ports": g.need.len(), "missing_ports": g.wx_missing, "error": g.wx_err,
                  "conf_rule": "預報時效 ≤ 48 小時：高；48–96 小時：中；> 96 小時：低"},
        "sats": slots,
        "ports": port_rows,
        "schedule": chosen.iter().enumerate().map(|(k, &i)| { let mut v = opp_json(i); v["seq"] = json!(k + 1); v }).collect::<Vec<_>>(),
        "candidates": (0..opps.len()).map(opp_json).collect::<Vec<_>>(),
    }))
    .into_response()
}

/// 方案比較的一種條件
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub key: &'static str,
    pub label: String,
    pub days: i64,
    pub per_day: u32,
    pub max_cloud: f64,
    pub max_off: f64,
}

/// 依目前條件產生比較方案：目前條件、每天多 1 張、雲量 +10／+20%、離天底角 +5／+10°、多排 1 天（超出上限者略過）
pub fn variants(days: i64, per_day: u32, max_cloud: f64, max_off: f64) -> Vec<Variant> {
    let base = Variant { key: "base", label: "目前條件".into(), days, per_day, max_cloud, max_off };
    let mut v = vec![base.clone()];
    if per_day < 5 {
        v.push(Variant { key: "per_day", label: format!("每顆衛星每天 {} 張", per_day + 1), per_day: per_day + 1, ..base.clone() });
    }
    for (k, d) in [("cloud10", 10.0), ("cloud20", 20.0)] {
        let c = (max_cloud + d).min(100.0);
        if c > max_cloud && v.iter().all(|x| x.max_cloud != c) {
            v.push(Variant { key: k, label: format!("雲量門檻放寬到 {c}%"), max_cloud: c, ..base.clone() });
        }
    }
    for (k, d) in [("off5", 5.0), ("off10", 10.0)] {
        let o = (max_off + d).min(45.0);
        if o > max_off && v.iter().all(|x| x.max_off != o) {
            v.push(Variant { key: k, label: format!("離天底角放寬到 {o}°"), max_off: o, ..base.clone() });
        }
    }
    if days < MAX_DAYS {
        v.push(Variant { key: "days", label: format!("多排 1 天（共 {} 天）", days + 1), days: days + 1, ..base.clone() });
    }
    v
}

async fn compare(State(st): State<Arc<AppState>>, Json(req): Json<Req>) -> Response {
    let p = match prep(&req) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let vs = variants(p.days, p.per_day, p.max_cloud, p.max_off);
    let wide_off = vs.iter().map(|v| v.max_off).fold(p.max_off, f64::max);
    let wide_days = vs.iter().map(|v| v.days).max().unwrap_or(p.days);
    let g = match gather(&st, &p, wide_off, wide_days).await {
        Ok(g) => g,
        Err(r) => return r,
    };
    let opps = &g.opps;
    let tiers: Vec<u8> = p.sats.iter().map(|s| s.4).collect();
    let lead_h = |i: usize| (opps[i].t - p.now).num_seconds() as f64 / 3600.0;
    let mut base_set: Vec<usize> = Vec::new();
    let mut base_tier = 0u32;
    let rows: Vec<Value> = vs
        .iter()
        .map(|v| {
            let ok: Vec<bool> = opps
                .iter()
                .map(|o| {
                    o.off_nadir <= v.max_off
                        && (o.day as i64) < v.days
                        && status_of(o, p.min_sun, v.max_cloud, p.allow_missing) == OppStatus::Ok
                })
                .collect();
            let chosen = assign(opps, &ok, &tiers, p.sats.len(), v.days as usize, p.ports.len(), v.per_day);
            let mut ports_hit: Vec<usize> = chosen.iter().map(|&i| opps[i].port).collect();
            ports_hit.sort_unstable();
            let tier_sum: u32 = chosen.iter().map(|&i| tiers[opps[i].sat] as u32).sum();
            if v.key == "base" {
                base_set = ports_hit.clone();
                base_tier = tier_sum;
            }
            let added: Vec<&str> =
                ports_hit.iter().filter(|j| !base_set.contains(j)).map(|&j| p.ports[j].name.as_str()).collect();
            let n = chosen.len();
            json!({
                "key": v.key, "label": v.label,
                "params": {"days": v.days, "per_day": v.per_day, "max_cloud": v.max_cloud, "max_off_nadir": v.max_off},
                "covered": n, "delta": n as i64 - base_set.len() as i64,
                "tier_sum": tier_sum, "tier_delta": tier_sum as i64 - base_tier as i64,
                "tier_avg": if n > 0 { r2(tier_sum as f64 / n as f64) } else { 0.0 },
                "low_conf": chosen.iter().filter(|&&i| conf_of(lead_h(i)) == "low").count(),
                "added": added,
            })
        })
        .collect();
    Json(json!({
        "ports": p.ports.len(),
        "variants": rows,
        "cloud": {"source": p.src.label(), "src": p.src.key(), "updated_at": g.updated, "stale": g.stale, "missing_ports": g.wx_missing, "error": g.wx_err},
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opp(sat: usize, port: usize, day: usize, off: f64) -> Opp {
        Opp {
            sat, port, t: Utc.timestamp_opt(1_800_000_000 + (day * 86400 + sat * 100 + port) as i64, 0).unwrap(), day,
            off_nadir: off, el: 80.0, az: 0.0, alt_km: 500.0, sun_el: 40.0, gsd_m: 0.5,
            sub_lat: 0.0, sub_lon: 0.0, cloud: Some(5.0),
        }
    }

    #[test]
    fn assign_prefers_cheap_but_maximizes_coverage() {
        // 衛星 0 便宜（等級 1）、衛星 1 貴（等級 5）；只有 1 天、每天 1 張
        // 目標 0：兩顆都能拍；目標 1：只有衛星 0 能拍 → 最佳解：衛星 0 拍目標 1、衛星 1 拍目標 0（2 個都拍到）
        let opps = vec![opp(0, 0, 0, 5.0), opp(1, 0, 0, 5.0), opp(0, 1, 0, 5.0)];
        let ok = vec![true; 3];
        let mut c = assign(&opps, &ok, &[1, 5], 2, 1, 2, 1);
        c.sort();
        assert_eq!(c, vec![1, 2]);
        // 只有目標 0 時選便宜的衛星 0
        let c = assign(&opps[..2], &ok[..2], &[1, 5], 2, 1, 1, 1);
        assert_eq!(c, vec![0]);
    }

    #[test]
    fn assign_one_per_sat_per_day() {
        // 一顆衛星、兩個目標、同一天 → 只能拍 1 個；改成兩天則都拍得到
        let opps = vec![opp(0, 0, 0, 3.0), opp(0, 1, 0, 3.0)];
        let ok = vec![true; 2];
        assert_eq!(assign(&opps, &ok, &[1], 1, 1, 2, 1).len(), 1);
        let opps = vec![opp(0, 0, 0, 3.0), opp(0, 1, 1, 3.0)];
        assert_eq!(assign(&opps, &ok, &[1], 1, 2, 2, 1).len(), 2);
        // 不可拍的機會不會被選
        assert!(assign(&opps, &[false, false], &[1], 1, 2, 2, 1).is_empty());
    }

    #[test]
    fn gsd_scales_with_range() {
        // 天底、規格高度 → 規格 GSD
        assert!((gsd_at(0.31, 617.0, 617.0, 90.0) - 0.31).abs() < 1e-6);
        // 離天底 → 變大
        assert!(gsd_at(0.31, 617.0, 640.0, 75.0) > 0.32);
    }

    #[test]
    fn lam_pre_covers_off_nadir() {
        // 15° 在 800 km 的地心角約 2.0°（0.035 rad）＋ 0.01；放寬角度門檻要變大
        assert!((lam_pre(15.0) - 0.045).abs() < 0.003, "{}", lam_pre(15.0));
        assert!(lam_pre(25.0) > lam_pre(15.0) && lam_pre(45.0) > lam_pre(25.0));
        assert!(lam_pre(89.0).is_finite());
    }

    #[test]
    fn conf_by_lead_time() {
        assert_eq!(conf_of(10.0), "high");
        assert_eq!(conf_of(48.0), "high");
        assert_eq!(conf_of(60.0), "mid");
        assert_eq!(conf_of(120.0), "low");
    }

    #[test]
    fn variants_follow_current_params() {
        let v = variants(3, 1, 20.0, 15.0);
        let keys: Vec<_> = v.iter().map(|x| x.key).collect();
        assert_eq!(keys, ["base", "per_day", "cloud10", "cloud20", "off5", "off10", "days"]);
        assert_eq!(v[3].max_cloud, 40.0);
        assert_eq!(v[5].max_off, 25.0);
        assert_eq!(v[6].days, 4);
        // 已在上限：不產生重複或超限方案
        let v = variants(MAX_DAYS, 5, 95.0, 45.0);
        let keys: Vec<_> = v.iter().map(|x| x.key).collect();
        assert_eq!(keys, ["base", "cloud10"]);
        assert_eq!(v[1].max_cloud, 100.0);
    }

    #[test]
    fn default_ports_and_sats() {
        assert_eq!(PORTS.len(), 30);
        assert_eq!(SATS.len(), 10);
        // 價格等級與解析度反向：GSD 越小等級越高
        for w in SATS.windows(2) {
            assert!(w[0].2 >= w[1].2 && w[0].4 <= w[1].4);
        }
    }
}
