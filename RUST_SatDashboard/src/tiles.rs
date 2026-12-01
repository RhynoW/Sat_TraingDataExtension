//! 網路圖磚疊圖代理（圖資目錄沿用 Rust_WMTS_Server 的 static/layers.js）。
//!
//! Cesium 把圖磚當 WebGL 貼圖，遠端未回 CORS 標頭就無法使用（Leaflet 用 <img> 沒有此限制），
//! 因此由本機後端代理：補 CORS、磁碟快取（看過的區域離線可用）、同時連線數上限。
//! 只放行 map_layers.js 內出現的網域，避免成為開放代理。
//!
//!   GET /api/tiles/xyz/{z}/{x}/{y}?t=<base64url 樣板>                  XYZ / WMTS RESTful 樣板
//!   GET /api/tiles/wms/{z}/{x}/{y}?t=<base64url 服務網址>&layers=…     WMS GetMap（EPSG:3857）

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, Response, StatusCode};
use axum::routing::get;
use axum::Router;
use base64::Engine;
use once_cell::sync::Lazy;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::state::AppState;

type Resp = Response<Body>;

const CATALOG_JS: &str = include_str!("../web/static/js/map_layers.js");
const CACHE_TTL: Duration = Duration::from_secs(30 * 86400);
const UPSTREAM_CONCURRENCY: usize = 8;
const TRANSPARENT_PNG: [u8; 68] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31,
    21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2, 0, 0, 5, 0, 1, 122, 94, 171, 63, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// 放行網域：map_layers.js 中所有 http(s) 網址的主機（排除 localhost）
static ALLOWED_HOSTS: Lazy<HashSet<String>> = Lazy::new(|| {
    let mut set = HashSet::new();
    for scheme in ["https://", "http://"] {
        for part in CATALOG_JS.split(scheme).skip(1) {
            let host: String = part
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == ':')
                .collect();
            let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
            if host.contains('.') && host != "localhost" && !host.starts_with("127.") {
                set.insert(host);
            }
        }
    }
    for h in EXTRA_HOSTS {
        set.insert((*h).to_string());
    }
    set
});

/// 圖資目錄以外、本程式內建圖層使用之網域（Himawari：NASA GIBS）
const EXTRA_HOSTS: &[&str] = &["gibs.earthdata.nasa.gov"];

/// Himawari AHI 全圓盤（NASA GIBS 重投影為 Web Mercator，每 10 分鐘）
pub const HIMAWARI_LAYERS: &[(&str, &str)] = &[
    (
        "Himawari_AHI_Band13_Clean_Infrared",
        "GoogleMapsCompatible_Level6",
    ),
    (
        "Himawari_AHI_Band3_Red_Visible_1km",
        "GoogleMapsCompatible_Level7",
    ),
    ("Himawari_AHI_Air_Mass", "GoogleMapsCompatible_Level6"),
];
const GIBS: &str = "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best";

static HIMA_LATEST: Lazy<parking_lot::Mutex<HashMap<String, (std::time::Instant, String)>>> =
    Lazy::new(|| parking_lot::Mutex::new(HashMap::new()));

static CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!(
            "SatDashboard-Rust/",
            env!("CARGO_PKG_VERSION"),
            " (standalone tile viewer)"
        ))
        .build()
        .expect("reqwest client")
});

/// 代理使用者提供的圖磚網址專用（資安檢測 M-1）：每一次轉址都重新檢查允許清單，最多 5 次
static TILE_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 5 || !host_allowed(a.url().as_str()) {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .user_agent(concat!(
            "SatDashboard-Rust/",
            env!("CARGO_PKG_VERSION"),
            " (standalone tile viewer)"
        ))
        .build()
        .expect("reqwest client")
});

static LIMIT: Lazy<Semaphore> = Lazy::new(|| Semaphore::new(UPSTREAM_CONCURRENCY));

/// 資料目錄（啟動時由 init 設定）；離線用的快取都放在 <資料目錄>\cache\ 下，複製 data 資料夾即可帶走
static DATA_HOME: once_cell::sync::OnceCell<PathBuf> = once_cell::sync::OnceCell::new();

pub fn data_home() -> Option<&'static PathBuf> {
    DATA_HOME.get()
}

/// <資料目錄>\cache\<sub>（資料目錄尚未設定時用暫存目錄）
pub fn data_cache(sub: &str) -> PathBuf {
    DATA_HOME.get().cloned().unwrap_or_else(std::env::temp_dir).join("cache").join(sub)
}

/// 圖磚快取：SATDASH_TILE_CACHE ＞ <資料目錄>\cache\tiles（v0.1.38 起；舊版在 %LOCALAPPDATA%，讀不到時仍會去舊位置找）
pub fn cache_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("SATDASH_TILE_CACHE") {
        return PathBuf::from(d);
    }
    if DATA_HOME.get().is_some() {
        return data_cache("tiles");
    }
    legacy_cache_dir()
}

fn legacy_cache_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("SatDashboard")
        .join("tile_cache")
}

// ── 離線斷路：上游連線失敗後 60 秒內不再嘗試（離線環境不必每張圖磚等逾時），直接用快取 ──────────
static OFFLINE_UNTIL: Lazy<parking_lot::Mutex<Option<std::time::Instant>>> = Lazy::new(|| parking_lot::Mutex::new(None));

pub fn net_offline() -> bool {
    OFFLINE_UNTIL.lock().is_some_and(|t| t > std::time::Instant::now())
}

pub fn mark_offline() {
    *OFFLINE_UNTIL.lock() = Some(std::time::Instant::now() + Duration::from_secs(60));
}

pub fn mark_online() {
    *OFFLINE_UNTIL.lock() = None;
}

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/api/tiles/xyz/{z}/{x}/{y}", get(xyz))
        .route("/api/tiles/wms/{z}/{x}/{y}", get(wms))
        .route("/api/tiles/info", get(info))
        .route("/api/tiles/custom", get(custom_list).post(custom_add))
        .route("/api/tiles/custom/caps", get(custom_caps))
        .route("/api/tiles/custom/{id}", axum::routing::delete(custom_del))
        .route("/api/himawari/latest", get(himawari_latest))
        .route("/api/himawari/jma_latest", get(jma_latest))
        .route("/api/himawari/jma_img", get(jma_img))
}

// ── JMA 氣象衛星中心（MSC）全圓盤影像：約落後 10~20 分鐘 ───────────────────────────
// https://www.data.jma.go.jp/mscweb/data/himawari/list_fd_.html
// 檔名只有時分（img/fd_/fd__<band>_HHMM.jpg），每天覆蓋；以 Last-Modified 判斷哪一格是今天的最新影像。
// 影像為 601×601 的地球同步視角（已畫海岸線與經緯網），不重投影到地球儀上，只在面板顯示與下載。
const JMA_FD: &str = "https://www.data.jma.go.jp/mscweb/data/himawari/img/fd_";

/// 面板提供的波段（JMA 代碼, 說明）
pub const JMA_BANDS: &[(&str, &str)] = &[
    ("b13", "紅外 B13（10.4 µm，晝夜皆可）"),
    ("b03", "可見光 B03（0.64 µm，僅白天）"),
    ("b08", "水氣 B08（6.2 µm）"),
    ("b07", "短波紅外 B07（3.9 µm）"),
    ("tre", "真彩色 True Color Reproduction（白天）"),
    ("dnc", "日間自然色 Day Natural Color"),
    ("arm", "氣團 RGB（Airmass）"),
    ("snd", "Sandwich（對流雲頂）"),
    ("ngt", "夜間微物理 Night Microphysics"),
    ("dst", "沙塵 RGB（Dust）"),
];

static JMA_LATEST: Lazy<parking_lot::Mutex<HashMap<String, (std::time::Instant, serde_json::Value)>>> =
    Lazy::new(|| parking_lot::Mutex::new(HashMap::new()));

fn jma_band(q: &HashMap<String, String>) -> &'static str {
    let b = q.get("band").map(String::as_str).unwrap_or("b13");
    JMA_BANDS.iter().find(|(k, _)| *k == b).map(|(k, _)| *k).unwrap_or("b13")
}

/// 最新一格：從現在往回逐格（10 分鐘）HEAD，Last-Modified 落在該格時刻之後 0~60 分鐘者即今天的影像（快取 2 分鐘）
async fn jma_latest(Query(q): Query<HashMap<String, String>>) -> axum::Json<serde_json::Value> {
    use chrono::{DateTime, Duration as CDur, Timelike, Utc};
    let band = jma_band(&q);
    if let Some(v) = JMA_LATEST
        .lock()
        .get(band)
        .filter(|(at, _)| at.elapsed() < Duration::from_secs(120))
        .map(|(_, v)| v.clone())
    {
        return axum::Json(v);
    }
    let now = Utc::now();
    let base = now.with_second(0).and_then(|t| t.with_nanosecond(0)).unwrap_or(now)
        - CDur::minutes((now.minute() % 10) as i64);
    let mut found = serde_json::Value::Null;
    for k in 0..12 {
        let slot = base - CDur::minutes(10 * k);
        let hhmm = slot.format("%H%M").to_string();
        let url = format!("{JMA_FD}/fd__{band}_{hhmm}.jpg");
        let Ok(r) = CLIENT.head(&url).send().await else { continue };
        if !r.status().is_success() {
            continue;
        }
        let lm = r
            .headers()
            .get(header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| DateTime::parse_from_rfc2822(s).ok())
            .map(|t| t.with_timezone(&Utc));
        if let Some(lm) = lm {
            let lag = lm - slot;
            if lag >= CDur::zero() && lag < CDur::minutes(60) {
                found = serde_json::json!({
                    "slot": slot.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    "hhmm": hhmm,
                    "published": lm.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    "age_min": (now - slot).num_minutes(),
                });
                break;
            }
        }
    }
    let v = serde_json::json!({
        "band": band,
        "bands": JMA_BANDS.iter().map(|(k, d)| serde_json::json!({"id": k, "label": d})).collect::<Vec<_>>(),
        "latest": found,
        "source": "JMA 氣象衛星中心 Himawari 全圓盤（https://www.data.jma.go.jp/mscweb/data/himawari/list_fd_.html）",
    });
    if !v["latest"].is_null() {
        JMA_LATEST.lock().insert(band.to_string(), (std::time::Instant::now(), v.clone()));
    }
    axum::Json(v)
}

/// 代理一張 JMA 全圓盤影像；dl=1 時以附件下載（檔名含 UTC 日期與時刻）
async fn jma_img(Query(q): Query<HashMap<String, String>>) -> Resp {
    let band = jma_band(&q);
    let hhmm: String = q.get("hhmm").cloned().unwrap_or_default();
    if hhmm.len() != 4 || !hhmm.bytes().all(|c| c.is_ascii_digit()) {
        return (StatusCode::BAD_REQUEST, "hhmm 需為 4 位數字（UTC 時分）").into_response_compat();
    }
    let url = format!("{JMA_FD}/fd__{band}_{hhmm}.jpg");
    let Ok(r) = CLIENT.get(&url).send().await else {
        return (StatusCode::BAD_GATEWAY, "無法連線 JMA（離線？）").into_response_compat();
    };
    if !r.status().is_success() {
        return (StatusCode::NOT_FOUND, "JMA 沒有這張影像").into_response_compat();
    }
    let day = q.get("date").filter(|d| d.len() == 8 && d.bytes().all(|c| c.is_ascii_digit())).cloned()
        .unwrap_or_else(|| chrono::Utc::now().format("%Y%m%d").to_string());
    let Ok(bytes) = r.bytes().await else {
        return (StatusCode::BAD_GATEWAY, "JMA 影像下載中斷").into_response_compat();
    };
    let mut resp = Response::new(Body::from(bytes));
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=120"));
    if q.get("dl").is_some_and(|v| v == "1") {
        if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"himawari9_{band}_{day}_{hhmm}UTC.jpg\"")) {
            h.insert(header::CONTENT_DISPOSITION, v);
        }
    }
    resp
}

fn decode_template(q: &HashMap<String, String>) -> Option<String> {
    let t = q.get("t")?;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(t.trim_end_matches('='))
        .ok()?;
    String::from_utf8(raw).ok()
}

/// 圖磚網址是否放行（資安檢測 M-1）：用與 reqwest 相同的 WHATWG URL 解析器取主機，避免 `\`、`@` 等解析差異；
/// 只允許 https、預設埠、不帶帳密、主機為網域名稱（不接受 IP 位址）且在圖資目錄允許清單內
fn host_allowed(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    if u.scheme() != "https" || u.port().is_some() {
        return custom_allowed(&u);
    }
    let Some(h) = u.host_str() else { return false };
    // IPv4／IPv6 位址（含 127.0.0.1、169.254.169.254、內網；WHATWG 會把 2130706433、0x7f.1 等寫法正規化為 IPv4）一律拒絕
    if h.starts_with('[') || h.parse::<std::net::IpAddr>().is_ok() {
        return custom_allowed(&u);
    }
    ALLOWED_HOSTS.contains(&h.trim_end_matches('.').to_ascii_lowercase()) || custom_allowed(&u)
}

fn png_blank() -> Resp {
    tile_response(TRANSPARENT_PNG.to_vec(), "image/png", "blank", 3600)
}

fn tile_response(data: Vec<u8>, ct: &str, src: &str, max_age: u32) -> Resp {
    let mut r = Response::new(Body::from(data));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(ct).unwrap_or(HeaderValue::from_static("image/png")),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_str(&format!("public, max-age={max_age}")).unwrap(),
    );
    h.insert(
        "X-Tile-Source",
        HeaderValue::from_str(src).unwrap_or(HeaderValue::from_static("?")),
    );
    r
}

fn cache_rel(url: &str) -> PathBuf {
    let hex: String = Sha256::digest(url.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    PathBuf::from(&hex[..2]).join(&hex[2..])
}

fn cache_path(url: &str) -> PathBuf {
    cache_dir().join(cache_rel(url))
}

/// 讀快取：新位置 → 舊位置（%LOCALAPPDATA%，讀到就複製到新位置）
fn read_cache_any(url: &str) -> Option<(Vec<u8>, String, bool)> {
    let p = cache_path(url);
    if let Some(c) = read_cache(&p) {
        return Some(c);
    }
    let legacy = legacy_cache_dir().join(cache_rel(url));
    if legacy == p {
        return None;
    }
    let c = read_cache(&legacy)?;
    write_cache(&p, &c.0, &c.1);
    Some(c)
}

/// 快取檔格式：第一行 content-type，其後為原始位元組
fn read_cache(p: &PathBuf) -> Option<(Vec<u8>, String, bool)> {
    let meta = std::fs::metadata(p).ok()?;
    let fresh = meta
        .modified()
        .ok()
        .and_then(|m| SystemTime::now().duration_since(m).ok())
        .map(|age| age < CACHE_TTL)
        .unwrap_or(false);
    let raw = std::fs::read(p).ok()?;
    let nl = raw.iter().position(|b| *b == b'\n')?;
    let ct = String::from_utf8_lossy(&raw[..nl]).to_string();
    Some((raw[nl + 1..].to_vec(), ct, fresh))
}

fn write_cache(p: &PathBuf, data: &[u8], ct: &str) {
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut buf = Vec::with_capacity(data.len() + ct.len() + 1);
    buf.extend_from_slice(ct.as_bytes());
    buf.push(b'\n');
    buf.extend_from_slice(data);
    let tmp = p.with_extension("part");
    if std::fs::write(&tmp, &buf).is_ok() {
        let _ = std::fs::rename(&tmp, p);
    }
}

/// 取圖磚：新鮮快取 → 上游 → 過期快取（離線）→ 透明圖磚
async fn fetch_tile(url: String) -> Resp {
    if !host_allowed(&url) {
        return (StatusCode::FORBIDDEN, "此網域不在圖資目錄（map_layers.js）內").into_response_compat();
    }
    let path = cache_path(&url);
    let cached = {
        let u = url.clone();
        tokio::task::spawn_blocking(move || read_cache_any(&u))
            .await
            .ok()
            .flatten()
    };
    if let Some((data, ct, true)) = &cached {
        return tile_response(data.clone(), ct, "cache", 86400);
    }
    if net_offline() {
        return match cached {
            Some((data, ct, _)) => tile_response(data, &ct, "offline-cache", 600),
            None => png_blank(),
        };
    }
    let upstream = async {
        let _permit = LIMIT.acquire().await.ok()?;
        let resp = match TILE_CLIENT.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                if e.is_connect() || e.is_timeout() {
                    mark_offline();
                }
                return None;
            }
        };
        let status = resp.status();
        let ct = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = resp.bytes().await.ok()?;
        Some((status, ct, bytes))
    }
    .await;
    match upstream {
        Some((st, ct, bytes)) if st.is_success() && ct.starts_with("image/") && !bytes.is_empty() => {
            let data = bytes.to_vec();
            let (p, d, c) = (path, data.clone(), ct.clone());
            tokio::task::spawn_blocking(move || write_cache(&p, &d, &c));
            tile_response(data, &ct, "upstream", 86400)
        }
        other => {
            if let Some((data, ct, _)) = cached {
                return tile_response(data, &ct, "stale-cache", 600);
            }
            if let Some((st, ct, _)) = other {
                tracing::debug!("圖磚上游無影像（{st}，{ct}）：{url}");
            } else {
                tracing::debug!("圖磚上游連線失敗：{url}");
            }
            png_blank()
        }
    }
}

trait IntoRespCompat {
    fn into_response_compat(self) -> Resp;
}
impl IntoRespCompat for (StatusCode, &'static str) {
    fn into_response_compat(self) -> Resp {
        let mut r = Response::new(Body::from(self.1));
        *r.status_mut() = self.0;
        r.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        );
        r
    }
}

async fn xyz(Path((z, x, y)): Path<(u32, u32, u32)>, Query(q): Query<HashMap<String, String>>) -> Resp {
    match xyz_url(z, x, y, &q) {
        Some(url) => fetch_tile(url).await,
        None => (StatusCode::BAD_REQUEST, "缺少或無效的 t 參數").into_response_compat(),
    }
}

fn xyz_url(z: u32, x: u32, y: u32, q: &HashMap<String, String>) -> Option<String> {
    let t = decode_template(q)?;
    let n = 1u64 << z.min(30);
    let url = t
        .replace("{z}", &z.to_string())
        .replace("{x}", &x.to_string())
        .replace("{y}", &y.to_string())
        .replace("{-y}", &(n.saturating_sub(1 + y as u64)).to_string())
        .replace("{TileMatrix}", &z.to_string())
        .replace("{TileCol}", &x.to_string())
        .replace("{TileRow}", &y.to_string());
    Some(url)
}

const ORIGIN_SHIFT: f64 = 20_037_508.342_789_244;

/// 圖磚 (z, x, y) 之 EPSG:3857 範圍 (minx, miny, maxx, maxy)
fn tile_bbox(z: u32, x: u32, y: u32) -> (f64, f64, f64, f64) {
    let size = 2.0 * ORIGIN_SHIFT / (1u64 << z.min(30)) as f64;
    let minx = -ORIGIN_SHIFT + x as f64 * size;
    let maxy = ORIGIN_SHIFT - y as f64 * size;
    (minx, maxy - size, minx + size, maxy)
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' | b':' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

async fn wms(Path((z, x, y)): Path<(u32, u32, u32)>, Query(q): Query<HashMap<String, String>>) -> Resp {
    match wms_url(z, x, y, &q) {
        Some(url) => fetch_tile(url).await,
        None => (StatusCode::BAD_REQUEST, "缺少或無效的 t 參數").into_response_compat(),
    }
}

fn wms_url(z: u32, x: u32, y: u32, q: &HashMap<String, String>) -> Option<String> {
    let base = decode_template(q)?;
    let g = |k: &str, d: &str| q.get(k).cloned().unwrap_or_else(|| d.to_string());
    let version = g("version", "1.1.1");
    let (minx, miny, maxx, maxy) = tile_bbox(z, x, y);
    let crs_key = if version.starts_with("1.3") { "CRS" } else { "SRS" };
    let sep = if base.contains('?') { '&' } else { '?' };
    let url = format!(
        "{base}{sep}SERVICE=WMS&REQUEST=GetMap&VERSION={}&LAYERS={}&STYLES={}&FORMAT={}&TRANSPARENT={}&{crs_key}=EPSG:3857&BBOX={minx:.6},{miny:.6},{maxx:.6},{maxy:.6}&WIDTH=256&HEIGHT=256",
        enc(&version),
        enc(&g("layers", "")),
        enc(&g("styles", "")),
        enc(&g("format", "image/png")),
        if g("transparent", "true") == "false" { "FALSE" } else { "TRUE" },
    );
    Some(url)
}

/// 代理網址（/api/tiles/xyz|wms/{z}/{x}/{y}?…）→ 上游網址；不是代理網址回傳 None
pub fn upstream_of(proxy: &str, z: u32, x: u32, y: u32) -> Option<String> {
    let (path, query) = proxy.split_once('?')?;
    let q: HashMap<String, String> = url_query(query);
    if path.starts_with("/api/tiles/xyz/") {
        xyz_url(z, x, y, &q)
    } else if path.starts_with("/api/tiles/wms/") {
        wms_url(z, x, y, &q)
    } else {
        None
    }
}

fn url_query(q: &str) -> HashMap<String, String> {
    reqwest::Url::parse(&format!("http://x/?{q}"))
        .map(|u| u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect())
        .unwrap_or_default()
}

/// 預先下載一張圖磚（離線準備）：Ok(true)＝新下載、Ok(false)＝快取已新鮮
pub async fn prefetch(url: String) -> Result<bool, String> {
    if !host_allowed(&url) {
        return Err("網域不在允許清單".into());
    }
    let path = cache_path(&url);
    let fresh = {
        let u = url.clone();
        tokio::task::spawn_blocking(move || read_cache_any(&u).is_some_and(|c| c.2)).await.unwrap_or(false)
    };
    if fresh {
        return Ok(false);
    }
    let _permit = LIMIT.acquire().await.map_err(|e| e.to_string())?;
    let resp = TILE_CLIENT.get(&url).send().await.map_err(|e| format!("連線失敗：{e}"))?;
    let st = resp.status();
    let ct = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let bytes = resp.bytes().await.map_err(|e| format!("下載中斷：{e}"))?;
    if !st.is_success() || !ct.starts_with("image/") || bytes.is_empty() {
        return Err(format!("上游回應 {st}（{ct}）"));
    }
    mark_online();
    let data = bytes.to_vec();
    tokio::task::spawn_blocking(move || write_cache(&path, &data, &ct)).await.map_err(|e| e.to_string())?;
    Ok(true)
}

/// 快取統計（檔案數、位元組）
pub fn cache_stats(dir: &std::path::Path) -> (u64, u64) {
    let (mut n, mut b) = (0u64, 0u64);
    let Ok(rd) = std::fs::read_dir(dir) else { return (0, 0) };
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            let (n2, b2) = cache_stats(&e.path());
            n += n2;
            b += b2;
        } else {
            n += 1;
            b += m.len();
        }
    }
    (n, b)
}

/// 各 Himawari 圖層最新可用時刻：以 Time=default 取一張圖磚，讀回應標頭 layer-time-actual（快取 5 分鐘）
async fn himawari_latest(Query(q): Query<HashMap<String, String>>) -> axum::Json<serde_json::Value> {
    let want = q.get("layer").cloned();
    let mut out = Vec::new();
    for (layer, tms) in HIMAWARI_LAYERS {
        if want.as_deref().is_some_and(|w| w != *layer) {
            continue;
        }
        let hit = HIMA_LATEST
            .lock()
            .get(*layer)
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(300))
            .map(|(_, t)| t.clone());
        let time = match hit {
            Some(t) => Some(t),
            None => {
                let url = format!("{GIBS}/{layer}/default/default/{tms}/0/0/0.png");
                let t = CLIENT.get(&url).send().await.ok().and_then(|r| {
                    r.headers()
                        .get("layer-time-actual")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string)
                });
                if let Some(t) = &t {
                    HIMA_LATEST
                        .lock()
                        .insert(layer.to_string(), (std::time::Instant::now(), t.clone()));
                }
                t
            }
        };
        let max_level: u32 = tms
            .trim_start_matches("GoogleMapsCompatible_Level")
            .parse()
            .unwrap_or(6);
        out.push(serde_json::json!({
            "layer": layer,
            "tms": tms,
            "max_level": max_level,
            "latest": time,
            "template": format!("{GIBS}/{layer}/default/{{time}}/{tms}/{{z}}/{{y}}/{{x}}.png"),
        }));
    }
    axum::Json(serde_json::json!({
        "source": "NASA GIBS（Himawari-9 AHI，JMA；GIBS 圖層名沿用 Himawari_AHI）",
        "cadence_min": 10,
        "layers": out,
    }))
}

async fn info(State(_st): State<Arc<AppState>>) -> axum::Json<serde_json::Value> {
    let dir = cache_dir();
    let mut hosts: Vec<&String> = ALLOWED_HOSTS.iter().collect();
    hosts.sort();
    axum::Json(serde_json::json!({
        "cache_dir": dir.display().to_string(),
        "cache_ttl_days": CACHE_TTL.as_secs() / 86400,
        "upstream_concurrency": UPSTREAM_CONCURRENCY,
        "allowed_hosts": hosts,
        "catalog": "Rust_WMTS_Server/static/layers.js → web/static/js/map_layers.js",
    }))
}

// ── 自訂圖磚服務（管理者登錄；存 <資料目錄>\user_private\custom_tiles.json）──────────────────
// 放行規則（host_allowed 的延伸）：網址的「協定＋主機＋埠」須與某個已登錄服務相同；可用 http 與非預設埠。
// IP 位址：回送（127.x、::1）、鏈路本地（169.254.x，含雲端中繼資料位址）、未指定、多播一律拒絕；
// 私有網段（10.x、172.16–31.x、192.168.x、100.64/10、fc00::/7）須該服務勾選「允許內網位址」。主機名稱 localhost 一律拒絕。

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CustomSvc {
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// "xyz"（XYZ／WMTS RESTful 樣板）或 "wms"
    pub kind: String,
    /// xyz：含 {z}{x}{y}{-y}{TileMatrix}{TileCol}{TileRow} 的樣板；wms：服務網址
    pub template: String,
    #[serde(default)]
    pub wms_layers: String,
    #[serde(default)]
    pub wms_version: String,
    #[serde(default)]
    pub format: String,
    /// "mercator"（EPSG:3857）或 "geographic"（EPSG:4326，第 0 層 2×1）
    #[serde(default)]
    pub tiling: String,
    #[serde(default)]
    pub min_level: u32,
    #[serde(default)]
    pub max_level: u32,
    /// 範圍 [西, 南, 東, 北]（度），只請求此範圍內的圖磚
    #[serde(default)]
    pub bbox: Option<[f64; 4]>,
    #[serde(default)]
    pub allow_private: bool,
    #[serde(default)]
    pub caps_url: String,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub at: String,
}

static CUSTOM: Lazy<parking_lot::RwLock<Vec<CustomSvc>>> = Lazy::new(|| parking_lot::RwLock::new(Vec::new()));
static CUSTOM_FILE: once_cell::sync::OnceCell<PathBuf> = once_cell::sync::OnceCell::new();
const CUSTOM_MAX: usize = 50;

/// 啟動時載入自訂圖磚服務
pub fn custom_init(home: &std::path::Path) {
    let _ = DATA_HOME.set(home.to_path_buf());
    let p = home.join("user_private").join("custom_tiles.json");
    if let Ok(t) = std::fs::read_to_string(&p) {
        match serde_json::from_str::<Vec<CustomSvc>>(&t) {
            Ok(v) => *CUSTOM.write() = v.into_iter().filter(|s| check_svc(s).is_ok()).collect(),
            Err(e) => tracing::warn!("custom_tiles.json 格式錯誤，已略過：{e}"),
        }
    }
    let _ = CUSTOM_FILE.set(p);
}

fn custom_save(v: &[CustomSvc]) -> Result<(), String> {
    let p = CUSTOM_FILE.get().ok_or("資料目錄未初始化")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.part");
    std::fs::write(&tmp, serde_json::to_string_pretty(v).unwrap_or_default()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}

fn origin_key(u: &reqwest::Url) -> Option<String> {
    let h = u.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    Some(format!("{}://{}:{}", u.scheme(), h, u.port_or_known_default()?))
}

/// IP 位址的放行判斷：Some(true)＝私有網段、Some(false)＝公網、None＝一律拒絕
fn ip_class(ip: std::net::IpAddr) -> Option<bool> {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            if v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_multicast() || v.is_broadcast() || o[0] == 0 {
                None
            } else {
                Some(v.is_private() || (o[0] == 100 && (64..128).contains(&o[1])))
            }
        }
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return ip_class(IpAddr::V4(m));
            }
            let s0 = v.segments()[0];
            if v.is_loopback() || v.is_unspecified() || v.is_multicast() || (s0 & 0xffc0) == 0xfe80 {
                None
            } else {
                Some((s0 & 0xfe00) == 0xfc00)
            }
        }
    }
}

/// 網址的主機是否可連（不看是否已登錄）：http(s)、不帶帳密、非 localhost、IP 位址依 ip_class
fn url_target_ok(u: &reqwest::Url, allow_private: bool) -> Result<(), String> {
    if !matches!(u.scheme(), "http" | "https") {
        return Err("只支援 http 或 https".into());
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("網址不可含帳號密碼".into());
    }
    let h = u.host_str().ok_or("網址缺少主機")?;
    let hn = h.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    if hn == "localhost" || hn.ends_with(".localhost") {
        return Err("不可使用本機位址（localhost）".into());
    }
    if let Ok(ip) = hn.parse::<std::net::IpAddr>() {
        match ip_class(ip) {
            None => return Err("不可使用回送、鏈路本地（169.254.x）、未指定或多播位址".into()),
            Some(true) if !allow_private => return Err("這是內網位址，請勾選「允許內網位址」".into()),
            _ => {}
        }
    }
    Ok(())
}

fn custom_allowed(u: &reqwest::Url) -> bool {
    let Some(k) = origin_key(u) else { return false };
    let list = CUSTOM.read();
    list.iter().any(|s| {
        reqwest::Url::parse(&sample_url(&s.template)).ok().and_then(|t| origin_key(&t)).as_deref() == Some(k.as_str())
            && url_target_ok(u, s.allow_private).is_ok()
    })
}

/// 把樣板代號換成 0，供解析網址
fn sample_url(t: &str) -> String {
    let mut s = t.to_string();
    for k in ["{z}", "{x}", "{y}", "{-y}", "{TileMatrix}", "{TileCol}", "{TileRow}"] {
        s = s.replace(k, "0");
    }
    s
}

fn check_svc(s: &CustomSvc) -> Result<(), String> {
    if s.name.trim().is_empty() || s.name.chars().count() > 64 {
        return Err("名稱需為 1–64 字".into());
    }
    if !matches!(s.kind.as_str(), "xyz" | "wms") {
        return Err("類型需為 xyz 或 wms".into());
    }
    if !matches!(s.tiling.as_str(), "mercator" | "geographic") {
        return Err("格網需為 mercator 或 geographic".into());
    }
    if s.template.len() > 2000 {
        return Err("網址過長".into());
    }
    let sample = sample_url(&s.template);
    if s.kind == "xyz" {
        let t = &s.template;
        let has = |a: &str, b: &str| t.contains(a) || t.contains(b);
        let ok = has("{z}", "{TileMatrix}") && has("{x}", "{TileCol}") && (has("{y}", "{TileRow}") || t.contains("{-y}"));
        if !ok || sample.contains('{') {
            return Err("樣板需含 {z}/{x}/{y}（或 {TileMatrix}/{TileCol}/{TileRow}），且不可有其他 {…} 代號".into());
        }
    } else if sample.contains('{') {
        return Err("WMS 服務網址不可含 {…} 代號".into());
    }
    let u = reqwest::Url::parse(&sample).map_err(|_| "網址格式錯誤".to_string())?;
    url_target_ok(&u, s.allow_private)?;
    if s.max_level > 24 || s.min_level > s.max_level {
        return Err("縮放層級需在 0–24，且最小不大於最大".into());
    }
    if let Some(b) = s.bbox {
        let ok = b.iter().all(|x| x.is_finite())
            && (-180.0..=180.0).contains(&b[0])
            && (-180.0..=180.0).contains(&b[2])
            && (-90.0..=90.0).contains(&b[1])
            && (-90.0..=90.0).contains(&b[3])
            && b[1] < b[3];
        if !ok {
            return Err("範圍需為 [西, 南, 東, 北]（度）".into());
        }
    }
    for f in [&s.wms_layers, &s.wms_version, &s.format, &s.caps_url] {
        if f.len() > 2000 {
            return Err("欄位過長".into());
        }
    }
    Ok(())
}

async fn custom_list() -> axum::Json<serde_json::Value> {
    let v = CUSTOM.read().clone();
    axum::Json(serde_json::json!({"services": v}))
}

fn json_resp(st: StatusCode, v: serde_json::Value) -> Resp {
    let mut r = Response::new(Body::from(v.to_string()));
    *r.status_mut() = st;
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    r
}

/// 新增或更新（id 相同時取代）；權限由 auth::guard 限管理者
async fn custom_add(
    axum::Extension(c): axum::Extension<crate::auth::Caller>,
    axum::Json(mut s): axum::Json<CustomSvc>,
) -> Resp {
    s.name = s.name.trim().to_string();
    s.template = s.template.trim().to_string();
    if s.tiling.is_empty() {
        s.tiling = "mercator".into();
    }
    if s.max_level == 0 {
        s.max_level = 18;
    }
    if let Err(e) = check_svc(&s) {
        return json_resp(StatusCode::BAD_REQUEST, serde_json::json!({"error": e}));
    }
    s.by = c.name();
    s.at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let saved = {
        let mut list = CUSTOM.write();
        if s.id.is_empty() || !list.iter().any(|x| x.id == s.id) {
            if list.len() >= CUSTOM_MAX {
                return json_resp(StatusCode::BAD_REQUEST, serde_json::json!({"error": format!("最多 {CUSTOM_MAX} 個自訂服務")}));
            }
            let n = list.iter().filter_map(|x| x.id.strip_prefix('c').and_then(|d| d.parse::<u32>().ok())).max().unwrap_or(0) + 1;
            s.id = format!("c{n}");
            list.push(s.clone());
        } else if let Some(x) = list.iter_mut().find(|x| x.id == s.id) {
            *x = s.clone();
        }
        custom_save(&list)
    };
    if let Err(e) = saved {
        return json_resp(StatusCode::INTERNAL_SERVER_ERROR, serde_json::json!({"error": format!("無法寫入 custom_tiles.json：{e}")}));
    }
    tracing::info!("自訂圖磚服務 {}：{}（{}）by {}", s.id, s.name, s.template, s.by);
    json_resp(StatusCode::OK, serde_json::json!({"ok": true, "service": s}))
}

async fn custom_del(Path(id): Path<String>) -> Resp {
    let saved = {
        let mut list = CUSTOM.write();
        let n0 = list.len();
        list.retain(|x| x.id != id);
        if list.len() == n0 {
            return json_resp(StatusCode::NOT_FOUND, serde_json::json!({"error": "找不到此服務"}));
        }
        custom_save(&list)
    };
    match saved {
        Ok(()) => json_resp(StatusCode::OK, serde_json::json!({"ok": true})),
        Err(e) => json_resp(StatusCode::INTERNAL_SERVER_ERROR, serde_json::json!({"error": e})),
    }
}

/// 取 GetCapabilities（管理者；不跟隨轉址、最多 5 MB），回傳 XML 原文由瀏覽器解析
static CAPS_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("SatDashboard-Rust/", env!("CARGO_PKG_VERSION"), " (standalone tile viewer)"))
        .build()
        .expect("reqwest client")
});

const CAPS_MAX: usize = 5_000_000;

async fn custom_caps(Query(q): Query<HashMap<String, String>>) -> Resp {
    let err = |m: String| json_resp(StatusCode::BAD_REQUEST, serde_json::json!({"error": m}));
    let Some(raw) = q.get("url") else { return err("缺少 url".into()) };
    let Ok(u) = reqwest::Url::parse(raw.trim()) else { return err("網址格式錯誤".into()) };
    if let Err(e) = url_target_ok(&u, q.get("allow_private").is_some_and(|v| v == "1")) {
        return err(e);
    }
    let mut r = match CAPS_CLIENT.get(u).send().await {
        Ok(r) => r,
        Err(e) => return json_resp(StatusCode::BAD_GATEWAY, serde_json::json!({"error": format!("無法連線：{e}")})),
    };
    if r.status().is_redirection() {
        let loc = r.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        return err(format!("服務回應轉址，請改填轉址後的網址：{loc}"));
    }
    if !r.status().is_success() {
        return json_resp(StatusCode::BAD_GATEWAY, serde_json::json!({"error": format!("服務回應 {}", r.status())}));
    }
    if r.content_length().is_some_and(|n| n as usize > CAPS_MAX) {
        return err("GetCapabilities 超過 5 MB".into());
    }
    let mut body = Vec::new();
    loop {
        match r.chunk().await {
            Ok(Some(c)) => {
                body.extend_from_slice(&c);
                if body.len() > CAPS_MAX {
                    return err("GetCapabilities 超過 5 MB".into());
                }
            }
            Ok(None) => break,
            Err(e) => return json_resp(StatusCode::BAD_GATEWAY, serde_json::json!({"error": format!("下載中斷：{e}")})),
        }
    }
    let mut resp = Response::new(Body::from(body));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_from_catalog() {
        assert!(ALLOWED_HOSTS.contains("wmts.nlsc.gov.tw"));
        assert!(ALLOWED_HOSTS.contains("gis.sinica.edu.tw"));
        assert!(!ALLOWED_HOSTS.contains("localhost"));
        assert!(host_allowed(
            "https://wmts.nlsc.gov.tw/wmts/EMAP/default/GoogleMapsCompatible/1/1/1"
        ));
        assert!(!host_allowed("https://evil.example.com/x.png"));
        assert!(!host_allowed("https://wmts.nlsc.gov.tw.evil.com/x"));
        assert!(!host_allowed("file:///c:/windows"));
        // M-1：解析差異與內網
        assert!(!host_allowed("http://127.0.0.1:8080\\@wmts.nlsc.gov.tw/x"), "反斜線繞過");
        assert!(!host_allowed("https://127.0.0.1:8080\\@wmts.nlsc.gov.tw/x"), "反斜線繞過（https）");
        assert!(!host_allowed("https://wmts.nlsc.gov.tw@127.0.0.1/x"), "帳密欄偽裝");
        assert!(!host_allowed("https://user:pw@wmts.nlsc.gov.tw/x"), "不接受帶帳密");
        assert!(!host_allowed("http://wmts.nlsc.gov.tw/x"), "只允許 https");
        assert!(!host_allowed("https://wmts.nlsc.gov.tw:8443/x"), "只允許預設埠");
        assert!(!host_allowed("https://169.254.169.254/latest/meta-data"), "雲端中繼資料位址");
        assert!(!host_allowed("https://[::1]/x") && !host_allowed("https://10.0.0.1/x"), "IP 位址");
        assert!(host_allowed("https://WMTS.NLSC.GOV.TW./wmts/x"), "大小寫與結尾點正規化");
        assert!(host_allowed("https://wmts.nlsc.gov.tw:443/wmts/x"), "明寫 443 等同預設埠");
        assert!(!host_allowed("https://2130706433/x") && !host_allowed("https://0x7f.1/x"), "十進位／十六進位 IPv4 寫法");
    }

    #[test]
    fn custom_rules() {
        let svc = |t: &str, p: bool| CustomSvc {
            name: "x".into(),
            kind: "xyz".into(),
            template: t.into(),
            tiling: "mercator".into(),
            max_level: 18,
            allow_private: p,
            ..Default::default()
        };
        // 樣板與主機檢查
        assert!(check_svc(&svc("http://10.1.2.3:8080/wmts/L/default/GoogleMapsCompatible/{TileMatrix}/{TileRow}/{TileCol}.png", true)).is_ok());
        assert!(check_svc(&svc("http://10.1.2.3/t/{z}/{x}/{y}.png", false)).is_err(), "內網未勾選");
        assert!(check_svc(&svc("http://192.168.0.5/t/{z}/{x}/{y}.png", true)).is_ok());
        assert!(check_svc(&svc("http://169.254.169.254/{z}/{x}/{y}", true)).is_err(), "中繼資料位址一律拒絕");
        assert!(check_svc(&svc("http://127.0.0.1/{z}/{x}/{y}", true)).is_err(), "回送一律拒絕");
        assert!(check_svc(&svc("http://2130706433/{z}/{x}/{y}", true)).is_err(), "十進位寫法的回送");
        assert!(check_svc(&svc("http://localhost/{z}/{x}/{y}", true)).is_err(), "localhost 一律拒絕");
        assert!(check_svc(&svc("http://[::1]/{z}/{x}/{y}", true)).is_err());
        assert!(check_svc(&svc("http://[fe80::1]/{z}/{x}/{y}", true)).is_err());
        assert!(check_svc(&svc("http://[::ffff:169.254.169.254]/{z}/{x}/{y}", true)).is_err(), "IPv4 映射");
        assert!(check_svc(&svc("http://u:p@gis.example.org/{z}/{x}/{y}", true)).is_err(), "帶帳密");
        assert!(check_svc(&svc("https://gis.example.org/{z}/{x}/{y}/{evil}", false)).is_err(), "未知代號");
        assert!(check_svc(&svc("https://gis.example.org/static.png", false)).is_err(), "缺 z/x/y");
        assert!(check_svc(&svc("file:///c:/{z}/{x}/{y}", true)).is_err());
        // 登錄後放行：只放行同一協定＋主機＋埠
        *CUSTOM.write() = vec![
            svc("http://10.1.2.3:8080/wmts/{z}/{x}/{y}.png", true),
            svc("http://gis.example.org/{z}/{x}/{y}.png", false),
        ];
        assert!(host_allowed("http://10.1.2.3:8080/wmts/5/1/2.png"));
        assert!(!host_allowed("http://10.1.2.3:8081/wmts/5/1/2.png"), "不同埠");
        assert!(!host_allowed("https://10.1.2.3:8080/x"), "不同協定");
        assert!(!host_allowed("http://10.1.2.4:8080/x"), "不同主機");
        assert!(host_allowed("http://gis.example.org/x/y.png"));
        assert!(!host_allowed("http://gis.example.org@10.1.2.3:8081/x"), "帳密欄偽裝");
        assert!(!host_allowed("http://169.254.169.254/latest/meta-data"));
        assert!(host_allowed("https://wmts.nlsc.gov.tw/wmts/x"), "內建目錄照舊");
        CUSTOM.write().clear();
        assert!(!host_allowed("http://10.1.2.3:8080/wmts/5/1/2.png"), "刪除後不再放行");
    }

    #[test]
    fn bbox_world() {
        let (a, b, c, d) = tile_bbox(0, 0, 0);
        assert!((a + ORIGIN_SHIFT).abs() < 1e-6 && (d - ORIGIN_SHIFT).abs() < 1e-6);
        assert!((c - ORIGIN_SHIFT).abs() < 1e-6 && (b + ORIGIN_SHIFT).abs() < 1e-6);
    }
}
