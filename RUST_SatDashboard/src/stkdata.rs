//! AGI STK DataUpdate.zip 分日版本管理（/stkdata）
//!
//! - 程式啟動時與之後每 6 小時檢查發布位址（預設 STK 13：`stk13-00-duu.agi.com/dist/DataUpdate.zip`），
//!   以 AGI 同目錄的 `.sha256` 比對，沒有收過的版本才下載；下載後驗證 SHA-256
//! - 依 AGI 發布日期（HTTP Last-Modified，UTC）分資料夾存放：`<資料目錄>\stk_dataupdate\YYYY-MM-DD\DataUpdate.zip`
//!   ＋ `meta.json`；同一天重新發布時資料夾加 `_2`、`_3`…；預設保留最近 30 版
//! - 設定存 `user_private\stk_dataupdate.json`；`--no-update`／`SATDASH_NO_UPDATE` 會停用背景自動檢查（手動檢查仍可用）
//! - 可指定「使用中版本」（未指定＝最新版）；固定網址 `/api/stkdata/current/DataUpdate.zip` 永遠回傳使用中版本，
//!   使用中版本不會被自動清理，也不能直接刪除
//! - TLE 來源（`tle_source`）：`db`＝發布的資料庫（預設）；`agi`＝使用中版本 DataUpdate.zip 內的 `stkAllTLE.tce`
//!   （名稱、國別沿用資料庫，AGI 才有的衛星用 `stkAllTLE.sd`），由 index::build_index 套用
//! - 每次程式啟動先檢查一次 AGI 新版（`--no-update` 時不連線），前端第一次開頁面時以對話框提示結果，
//!   並提醒 AGI 資料可能落後最新 TLE（`/api/stkdata/notice`）
//! - 只在本機保存與提供下載，不轉發到其他地方（DataUpdate 是給有授權的 STK 使用者用的）

use std::io::Write;
use std::path::PathBuf;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::auth::Caller;
use crate::config::Config;
use crate::state::AppState;

type St = State<Arc<AppState>>;

pub const DEFAULT_URL: &str = "https://stk13-00-duu.agi.com/dist/DataUpdate.zip";
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
const MAX_BYTES: u64 = 512 * 1024 * 1024;
const FILE: &str = "DataUpdate.zip";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub url: String,
    pub keep: usize,
    pub auto: bool,
    /// 指定使用中的版本；None＝自動使用最新版
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<String>,
    /// TLE 來源：db（發布的資料庫，預設）或 agi（AGI DataUpdate 星曆）
    #[serde(default = "default_source")]
    pub tle_source: String,
}

fn default_source() -> String {
    "db".into()
}

impl Default for Settings {
    fn default() -> Self {
        Settings { url: DEFAULT_URL.into(), keep: 30, auto: true, pinned: None, tle_source: default_source() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    pub id: String,
    pub size: u64,
    pub sha256: String,
    /// AGI 有提供 .sha256 且與下載內容相符
    pub sha_verified: bool,
    pub last_modified: Option<String>,
    pub url: String,
    pub downloaded_at: String,
}

#[derive(Default)]
struct Status {
    checking: bool,
    last_check: Option<String>,
    message: String,
    error: bool,
    done: u64,
    total: u64,
}

static STATUS: Lazy<Mutex<Status>> = Lazy::new(|| Mutex::new(Status::default()));

static CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .user_agent(concat!("SatDashboard-Rust/", env!("CARGO_PKG_VERSION"), " (stkdata)"))
        .build()
        .expect("reqwest client")
});

fn root(cfg: &Config) -> PathBuf {
    cfg.home.join("stk_dataupdate")
}

fn settings_path(cfg: &Config) -> PathBuf {
    cfg.home.join("user_private").join("stk_dataupdate.json")
}

pub fn load_settings(cfg: &Config) -> Settings {
    std::fs::read(settings_path(cfg)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_settings(cfg: &Config, s: &Settings) -> std::io::Result<()> {
    let p = settings_path(cfg);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(p, serde_json::to_vec_pretty(s).unwrap_or_default())
}

/// 版本代號＝資料夾名稱：YYYY-MM-DD 或 YYYY-MM-DD_N（同一天重新發布）
pub fn valid_id(id: &str) -> bool {
    let (d, n) = match id.split_once('_') {
        Some((d, n)) => (d, Some(n)),
        None => (id, None),
    };
    d.len() == 10
        && chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
        && n.map_or(true, |n| !n.is_empty() && n.len() <= 3 && n.bytes().all(|c| c.is_ascii_digit()))
}

/// 來源網址只接受 https 且指向 .zip
pub fn check_url(u: &str) -> Result<(), String> {
    let p = reqwest::Url::parse(u.trim()).map_err(|_| "網址格式錯誤".to_string())?;
    if p.scheme() != "https" || p.host_str().map_or(true, |h| h.is_empty()) {
        return Err("來源網址必須是 https".into());
    }
    if !p.path().to_ascii_lowercase().ends_with(".zip") {
        return Err("來源網址需指向 .zip 檔".into());
    }
    Ok(())
}

pub fn list_versions(cfg: &Config) -> Vec<Meta> {
    let mut v: Vec<Meta> = std::fs::read_dir(root(cfg))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().to_string();
            if !valid_id(&id) || !e.path().join(FILE).is_file() {
                return None;
            }
            std::fs::read(e.path().join("meta.json")).ok().and_then(|b| serde_json::from_slice::<Meta>(&b).ok()).filter(|m| m.id == id)
        })
        .collect();
    v.sort_by(|a, b| sort_key(&b.id).cmp(&sort_key(&a.id)));
    v
}

fn sort_key(id: &str) -> (String, u32) {
    match id.split_once('_') {
        Some((d, n)) => (d.to_string(), n.parse().unwrap_or(0)),
        None => (id.to_string(), 1),
    }
}

/// 使用中版本：有指定且仍存在就用指定的，否則用最新版。回傳（版本, 是否為指定）
pub fn current(cfg: &Settings, versions: &[Meta]) -> Option<(Meta, bool)> {
    if let Some(p) = &cfg.pinned {
        if let Some(m) = versions.iter().find(|m| &m.id == p) {
            return Some((m.clone(), true));
        }
    }
    versions.first().map(|m| (m.clone(), false))
}

/// 保留最新 keep 版，其餘刪除（指定使用中的版本一律保留）
fn prune(cfg: &Config, keep: usize) -> usize {
    let pinned = load_settings(cfg).pinned;
    let mut n = 0;
    for m in list_versions(cfg).into_iter().skip(keep.max(1)) {
        if pinned.as_deref() == Some(m.id.as_str()) {
            continue;
        }
        if valid_id(&m.id) && std::fs::remove_dir_all(root(cfg).join(&m.id)).is_ok() {
            n += 1;
        }
    }
    n
}

/// 為新版本挑資料夾：發布日期；同日已有不同內容時加 _2、_3…
fn pick_id(cfg: &Config, date: &str) -> String {
    let base = root(cfg);
    if !base.join(date).exists() {
        return date.to_string();
    }
    (2..1000).map(|i| format!("{date}_{i}")).find(|id| !base.join(id).exists()).unwrap_or_else(|| format!("{date}_999"))
}

/// AGI 星曆中的一顆衛星
pub struct AgiSat {
    pub name: String,
    pub line1: String,
    pub line2: String,
    /// SATCAT 擁有者代碼（US、PRC、CIS…）
    pub owner: String,
    pub intl: String,
}

/// 讀取使用中版本 DataUpdate.zip 的 AGI 星曆：回傳（版本代號, NORAD → 衛星）
pub fn agi_catalog(cfg: &Config) -> anyhow::Result<(String, std::collections::BTreeMap<u32, AgiSat>)> {
    let s = load_settings(cfg);
    let (m, _) = current(&s, &list_versions(cfg)).ok_or_else(|| anyhow::anyhow!("尚未下載任何 AGI DataUpdate 版本"))?;
    let f = std::fs::File::open(root(cfg).join(&m.id).join(FILE))?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(f))?;
    let read = |z: &mut zip::ZipArchive<_>, name: &str| -> anyhow::Result<String> {
        let mut e = z.by_name(name)?;
        let mut b = Vec::new();
        std::io::Read::read_to_end(&mut e, &mut b)?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    };
    let tce = read(&mut z, "Databases/Satellite/stkAllTLE.tce")?;
    let sd = read(&mut z, "Databases/Satellite/stkAllTLE.sd").unwrap_or_default();
    Ok((m.id, parse_agi(&tce, &sd)))
}

/// stkAllTLE.tce（二行 TLE）＋ stkAllTLE.sd（固定欄寬：NORAD 5、通用名 15、正式名 15、國際編號 11、擁有者 10…）
pub fn parse_agi(tce: &str, sd: &str) -> std::collections::BTreeMap<u32, AgiSat> {
    let mut meta: HashMap<u32, (String, String, String)> = HashMap::new();
    for l in sd.lines() {
        let Some(n) = l.get(..5).and_then(|x| crate::userdata::tle_norad_id(&format!("1 {x}"))) else { continue };
        let f = |a: usize, b: usize| l.get(a..b.min(l.len())).unwrap_or("").trim().to_string();
        meta.insert(n, (f(5, 20), f(35, 46), f(46, 56)));
    }
    crate::userdata::parse_tle_text(tce, "stkAllTLE.tce")
        .into_iter()
        .map(|(n, t)| {
            let (name, intl, owner) = meta.remove(&n).unwrap_or_default();
            (n, AgiSat { name, line1: t.line1.trim().to_string(), line2: t.line2.trim().to_string(), owner, intl })
        })
        .collect()
}

/// TLE 資料年齡統計（小時）：中位數、p90、顆數
pub fn age_stats<'a>(line1s: impl Iterator<Item = &'a str>, now: DateTime<Utc>) -> Value {
    let mut v: Vec<f64> = line1s
        .filter_map(crate::satadmin::tle_epoch)
        .map(|e| (now - e).num_seconds() as f64 / 3600.0)
        .filter(|h| h.is_finite() && *h > -48.0)
        .collect();
    if v.is_empty() {
        return json!(null);
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| ((v[((v.len() - 1) as f64 * p).round() as usize]) * 10.0).round() / 10.0;
    json!({"n": v.len(), "median_h": q(0.5), "p90_h": q(0.9)})
}

static BOOT_ID: Lazy<String> = Lazy::new(|| Utc::now().format("%Y%m%d%H%M%S").to_string());
/// 啟動檢查是否已完成（對話框等它完成再顯示結果）
static BOOT_CHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// 統計快取：AGI 依版本代號、資料庫依檔案修改時間
static AGI_STATS: Lazy<Mutex<Option<(String, Value)>>> = Lazy::new(|| Mutex::new(None));
static DB_STATS: Lazy<Mutex<Option<(Option<std::time::SystemTime>, Value)>>> = Lazy::new(|| Mutex::new(None));

fn rebuild_if_agi(st: &Arc<AppState>) {
    if load_settings(&st.cfg).tle_source == "agi" {
        let st = st.clone();
        std::thread::spawn(move || st.rebuild_index_now());
    }
}

fn parse_sha_file(s: &str) -> Option<String> {
    let t = s.split_whitespace().next()?.to_ascii_lowercase();
    (t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit())).then_some(t)
}

fn set(f: impl FnOnce(&mut Status)) {
    f(&mut STATUS.lock());
}

/// 檢查一次；有新版就下載。回傳結果說明
pub async fn check_now(st: Arc<AppState>) -> anyhow::Result<String> {
    {
        let mut s = STATUS.lock();
        if s.checking {
            return Ok("檢查中".into());
        }
        s.checking = true;
        s.done = 0;
        s.total = 0;
        s.message = "檢查中…".into();
        s.error = false;
    }
    let r = check_inner(&st).await;
    set(|s| {
        s.checking = false;
        s.last_check = Some(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        match &r {
            Ok(m) => {
                s.message = m.clone();
                s.error = false;
            }
            Err(e) => {
                s.message = format!("{e:#}");
                s.error = true;
            }
        }
    });
    r
}

async fn check_inner(st: &Arc<AppState>) -> anyhow::Result<String> {
    let cfg = load_settings(&st.cfg);
    check_url(&cfg.url).map_err(|e| anyhow::anyhow!(e))?;
    let url = cfg.url.trim().to_string();
    let head = CLIENT.head(&url).send().await?;
    if !head.status().is_success() {
        anyhow::bail!("{url} 回應 {}", head.status());
    }
    let last_mod: Option<DateTime<Utc>> = head
        .headers()
        .get(header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| DateTime::parse_from_rfc2822(v).ok())
        .map(|d| d.with_timezone(&Utc));
    let length = head.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if length.is_some_and(|n| n > MAX_BYTES) {
        anyhow::bail!("檔案過大（{} MB），不下載", length.unwrap_or(0) >> 20);
    }
    let sha_remote = match CLIENT.get(format!("{url}.sha256")).send().await {
        Ok(r) if r.status().is_success() => r.text().await.ok().and_then(|t| parse_sha_file(&t)),
        _ => None,
    };
    let lm_s = last_mod.map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    let have = list_versions(&st.cfg);
    let same = have.iter().find(|m| match &sha_remote {
        Some(h) => &m.sha256 == h,
        None => m.last_modified.is_some() && m.last_modified == lm_s && Some(m.size) == length,
    });
    if let Some(m) = same {
        return Ok(format!("已是最新版本（{}）", m.id));
    }

    let date = last_mod.unwrap_or_else(Utc::now).format("%Y-%m-%d").to_string();
    let id = pick_id(&st.cfg, &date);
    let dir = root(&st.cfg).join(&id);
    std::fs::create_dir_all(&dir)?;
    let part = dir.join(format!("{FILE}.part"));
    let res = download(&url, &part, length).await;
    let (size, sha) = match res {
        Ok(x) => x,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
    };
    if let Some(h) = &sha_remote {
        if h != &sha {
            let _ = std::fs::remove_dir_all(&dir);
            anyhow::bail!("SHA-256 與 AGI 公布值不符（下載不完整或被竄改），已捨棄");
        }
    }
    // 重新發布可能剛好與已收過的版本相同（沒有 .sha256 時）
    if let Some(m) = have.iter().find(|m| m.sha256 == sha) {
        let _ = std::fs::remove_dir_all(&dir);
        return Ok(format!("已是最新版本（{}）", m.id));
    }
    std::fs::rename(&part, dir.join(FILE))?;
    let meta = Meta {
        id: id.clone(),
        size,
        sha256: sha,
        sha_verified: sha_remote.is_some(),
        last_modified: lm_s,
        url,
        downloaded_at: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    };
    std::fs::write(dir.join("meta.json"), serde_json::to_vec_pretty(&meta)?)?;
    let removed = prune(&st.cfg, cfg.keep);
    rebuild_if_agi(st);
    tracing::info!("STK DataUpdate：已下載新版 {id}（{:.1} MB）", size as f64 / 1048576.0);
    Ok(format!("已下載新版 {id}（{:.1} MB）{}", size as f64 / 1048576.0, if removed > 0 { format!("，刪除較舊 {removed} 版") } else { String::new() }))
}

async fn download(url: &str, part: &std::path::Path, length: Option<u64>) -> anyhow::Result<(u64, String)> {
    let mut resp = CLIENT.get(url).send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("{url} 回應 {}", resp.status());
    }
    let total = length.or(resp.content_length()).unwrap_or(0);
    set(|s| {
        s.total = total;
        s.message = "下載中…".into();
    });
    let mut f = std::fs::File::create(part)?;
    let mut h = Sha256::new();
    let mut done = 0u64;
    let mut head: Vec<u8> = Vec::with_capacity(4);
    while let Some(chunk) = resp.chunk().await? {
        if head.len() < 4 {
            head.extend(chunk.iter().take(4 - head.len()));
        }
        done += chunk.len() as u64;
        if done > MAX_BYTES {
            anyhow::bail!("檔案過大，已中止");
        }
        h.update(&chunk);
        f.write_all(&chunk)?;
        set(|s| s.done = done);
    }
    f.flush()?;
    drop(f);
    if total > 0 && done != total {
        anyhow::bail!("下載不完整：{done} / {total} bytes");
    }
    if head != b"PK\x03\x04" {
        anyhow::bail!("下載內容不是 zip 檔");
    }
    Ok((done, h.finalize().iter().map(|b| format!("{b:02x}")).collect()))
}

/// 啟動時先檢查一次 AGI 新版（--no-update 時不連線），之後每 6 小時（「自動檢查」設定可關閉定期檢查）
pub fn spawn_auto(st: Arc<AppState>) {
    Lazy::force(&BOOT_ID);
    if !st.cfg.update_auto {
        BOOT_CHECKED.store(true, Ordering::SeqCst);
        set(|s| s.message = "以 --no-update 啟動，未檢查 AGI 新版".into());
        return;
    }
    tokio::spawn(async move {
        if let Err(e) = check_now(st.clone()).await {
            tracing::warn!("STK DataUpdate 啟動檢查失敗：{e:#}");
        }
        BOOT_CHECKED.store(true, Ordering::SeqCst);
        loop {
            tokio::time::sleep(CHECK_EVERY).await;
            if load_settings(&st.cfg).auto {
                if let Err(e) = check_now(st.clone()).await {
                    tracing::warn!("STK DataUpdate 檢查失敗：{e:#}");
                }
            }
        }
    });
}

// ── HTTP ─────────────────────────────────────────────────────────────────────

fn jerr(s: StatusCode, m: impl Into<String>) -> Response {
    (s, Json(json!({"error": m.into()}))).into_response()
}

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/stkdata", get(page))
        .route("/api/stkdata", get(api_status))
        .route("/api/stkdata/check", post(api_check))
        .route("/api/stkdata/settings", put(api_settings))
        .route("/api/stkdata/pin", put(api_pin))
        .route("/api/stkdata/source", put(api_source))
        .route("/api/stkdata/notice", get(api_notice))
        .route("/api/stkdata/current", get(api_current))
        .route("/api/stkdata/current/DataUpdate.zip", get(api_current_file))
        .route("/api/stkdata/files/{id}", delete(api_delete))
        .route("/api/stkdata/files/{id}/DataUpdate.zip", get(api_file))
}

async fn page() -> Html<String> {
    let raw = crate::assets::get("ext/stkdata.html").unwrap_or_default();
    Html(String::from_utf8_lossy(&raw).replace("__BUILD__", env!("CARGO_PKG_VERSION")))
}

async fn api_status(State(st): St) -> Json<Value> {
    let cfg = load_settings(&st.cfg);
    let versions = list_versions(&st.cfg);
    let cur = current(&cfg, &versions);
    let s = STATUS.lock();
    Json(json!({
        "current": cur.as_ref().map(|(m, _)| m.id.clone()),
        "tle_source": cfg.tle_source,
        "pinned": cur.as_ref().is_some_and(|(_, p)| *p),
        "pin_missing": cfg.pinned.is_some() && !cur.as_ref().is_some_and(|(_, p)| *p),
        "settings": cfg,
        "default_url": DEFAULT_URL,
        "auto_disabled_by_cli": !st.cfg.update_auto,
        "dir": root(&st.cfg).display().to_string(),
        "versions": versions,
        "status": {"checking": s.checking, "last_check": s.last_check, "message": s.message, "error": s.error, "done": s.done, "total": s.total},
    }))
}

async fn api_check(State(st): St, Extension(c): Extension<Caller>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    if STATUS.lock().checking {
        return Json(json!({"ok": true, "message": "檢查中"})).into_response();
    }
    tokio::spawn(async move {
        let _ = check_now(st).await;
    });
    Json(json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct SettingsReq {
    url: Option<String>,
    keep: Option<usize>,
    auto: Option<bool>,
}

async fn api_settings(State(st): St, Extension(c): Extension<Caller>, Json(b): Json<SettingsReq>) -> Response {
    let mut s = load_settings(&st.cfg);
    if let Some(u) = &b.url {
        // 來源網址決定下載什麼：只有管理者能改
        if !c.is_admin() && u.trim() != s.url {
            return jerr(StatusCode::FORBIDDEN, "變更來源網址需要管理者權限");
        }
        let u = if u.trim().is_empty() { DEFAULT_URL.to_string() } else { u.trim().to_string() };
        if let Err(e) = check_url(&u) {
            return jerr(StatusCode::BAD_REQUEST, e);
        }
        s.url = u;
    }
    if b.keep.is_some() || b.auto.is_some() {
        if !c.can_edit() {
            return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
        }
    }
    if let Some(k) = b.keep {
        if !(1..=365).contains(&k) {
            return jerr(StatusCode::BAD_REQUEST, "保留版數需為 1–365");
        }
        s.keep = k;
    }
    if let Some(a) = b.auto {
        s.auto = a;
    }
    if let Err(e) = save_settings(&st.cfg, &s) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("無法儲存設定：{e}"));
    }
    let removed = prune(&st.cfg, s.keep);
    Json(json!({"ok": true, "settings": s, "removed": removed})).into_response()
}

async fn api_delete(State(st): St, Extension(c): Extension<Caller>, Path(id): Path<String>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    if !valid_id(&id) {
        return jerr(StatusCode::BAD_REQUEST, "版本代號錯誤");
    }
    if load_settings(&st.cfg).pinned.as_deref() == Some(id.as_str()) {
        return jerr(StatusCode::CONFLICT, "此版本已指定為使用中，請先取消指定再刪除");
    }
    match std::fs::remove_dir_all(root(&st.cfg).join(&id)) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(_) => jerr(StatusCode::NOT_FOUND, "找不到此版本"),
    }
}

#[derive(Deserialize)]
struct PinReq {
    /// 版本代號；null 或空字串＝取消指定（改用最新版）
    id: Option<String>,
}

async fn api_pin(State(st): St, Extension(c): Extension<Caller>, Json(b): Json<PinReq>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    let id = b.id.map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(id) = &id {
        if !valid_id(id) {
            return jerr(StatusCode::BAD_REQUEST, "版本代號錯誤");
        }
        if !list_versions(&st.cfg).iter().any(|m| &m.id == id) {
            return jerr(StatusCode::NOT_FOUND, "找不到此版本");
        }
    }
    let mut s = load_settings(&st.cfg);
    s.pinned = id;
    if let Err(e) = save_settings(&st.cfg, &s) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("無法儲存設定：{e}"));
    }
    tracing::info!("STK DataUpdate：使用中版本 {}（{}）", s.pinned.as_deref().unwrap_or("最新版"), c.name());
    rebuild_if_agi(&st);
    let removed = prune(&st.cfg, s.keep); // 取消或改指定後，原本因指定而保留的舊版依保留版數清理
    let cur = current(&s, &list_versions(&st.cfg));
    Json(json!({"ok": true, "pinned": s.pinned, "current": cur.map(|(m, _)| m.id), "removed": removed})).into_response()
}

#[derive(Deserialize)]
struct SourceReq {
    source: String,
}

/// 切換 TLE 來源（db／agi），切換後重建衛星索引
async fn api_source(State(st): St, Extension(c): Extension<Caller>, Json(b): Json<SourceReq>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    let src = b.source.trim().to_ascii_lowercase();
    if src != "db" && src != "agi" {
        return jerr(StatusCode::BAD_REQUEST, "來源需為 db 或 agi");
    }
    if src == "agi" {
        let cfg = st.cfg.clone();
        let ok = tokio::task::spawn_blocking(move || agi_catalog(&cfg).map(|(id, m)| (id, m.len()))).await;
        match ok {
            Ok(Ok((_, n))) if n > 0 => {}
            Ok(Ok(_)) => return jerr(StatusCode::CONFLICT, "AGI 星曆內沒有可用的 TLE"),
            Ok(Err(e)) => return jerr(StatusCode::CONFLICT, format!("無法使用 AGI 星曆：{e:#}")),
            Err(e) => return jerr(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        }
    }
    let mut s = load_settings(&st.cfg);
    s.tle_source = src.clone();
    if let Err(e) = save_settings(&st.cfg, &s) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("無法儲存設定：{e}"));
    }
    tracing::info!("TLE 來源改為 {}（{}）", if src == "agi" { "AGI 星曆" } else { "發布的資料庫" }, c.name());
    let st2 = st.clone();
    let _ = tokio::task::spawn_blocking(move || st2.rebuild_index_now()).await;
    let idx = st.index();
    Json(json!({"ok": true, "tle_source": src, "sats": idx.sats.len(), "label": source_label(&st.cfg)})).into_response()
}

/// 目前 TLE 來源的說明文字（過頂預報摘要、對話框用）
pub fn source_label(cfg: &Config) -> String {
    let s = load_settings(cfg);
    if s.tle_source == "agi" {
        match current(&s, &list_versions(cfg)) {
            Some((m, _)) => format!("AGI 星曆（DataUpdate {}）", m.id),
            None => "發布的資料庫（AGI 尚無版本，暫用資料庫）".into(),
        }
    } else {
        "發布的資料庫".into()
    }
}

/// 啟動提示：AGI 檢查結果、目前來源、AGI 與資料庫的 TLE 資料年齡
async fn api_notice(State(st): St) -> Json<Value> {
    let cfg = load_settings(&st.cfg);
    let versions = list_versions(&st.cfg);
    let cur = current(&cfg, &versions);
    let (checking, message, error, last_check) = {
        let s = STATUS.lock();
        (s.checking, s.message.clone(), s.error, s.last_check.clone())
    };
    let ready = BOOT_CHECKED.load(Ordering::SeqCst) && !checking;
    let now = Utc::now();
    let mut agi = json!(null);
    if let Some((m, pinned)) = &cur {
        let cached = AGI_STATS.lock().as_ref().filter(|(id, _)| id == &m.id).map(|(_, v)| v.clone());
        let stats = match cached {
            Some(v) => v,
            None if ready => {
                let c2 = st.cfg.clone();
                let v = tokio::task::spawn_blocking(move || {
                    agi_catalog(&c2).map(|(_, m)| age_stats(m.values().map(|a| a.line1.as_str()), Utc::now())).unwrap_or(json!(null))
                })
                .await
                .unwrap_or(json!(null));
                *AGI_STATS.lock() = Some((m.id.clone(), v.clone()));
                v
            }
            None => json!(null),
        };
        agi = json!({"id": m.id, "pinned": pinned, "last_modified": m.last_modified, "downloaded_at": m.downloaded_at, "age": stats});
    }
    // 資料庫的 TLE 年齡：目前來源是資料庫就用現行索引，否則查一次資料庫（依檔案修改時間快取）
    let db_stats = if cfg.tle_source != "agi" {
        let idx = st.index();
        age_stats(idx.sats.values().filter(|s| !s.user_defined).map(|s| s.line1.as_str()), now)
    } else {
        let mt = st.cfg.resolve_db().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok());
        let cached = DB_STATS.lock().as_ref().filter(|(t, _)| *t == mt).map(|(_, v)| v.clone());
        match cached {
            Some(v) => v,
            None => {
                let c2 = st.cfg.clone();
                let v = tokio::task::spawn_blocking(move || crate::index::db_line1s(&c2).map(|l| age_stats(l.iter().map(|x| x.as_str()), Utc::now())).unwrap_or(json!(null)))
                    .await
                    .unwrap_or(json!(null));
                *DB_STATS.lock() = Some((mt, v.clone()));
                v
            }
        }
    };
    Json(json!({
        "boot": *BOOT_ID,
        "ready": ready,
        "checking": checking,
        "message": message,
        "error": error,
        "last_check": last_check,
        "no_update": !st.cfg.update_auto,
        "tle_source": cfg.tle_source,
        "label": source_label(&st.cfg),
        "agi": agi,
        "db": {"age": db_stats},
    }))
}

/// 使用中版本的資訊（給 STK 端或其他電腦確認目前是哪一天的版本）
async fn api_current(State(st): St) -> Response {
    let cfg = load_settings(&st.cfg);
    match current(&cfg, &list_versions(&st.cfg)) {
        Some((m, pinned)) => Json(json!({"id": m.id, "pinned": pinned, "meta": m, "url": "/api/stkdata/current/DataUpdate.zip"})).into_response(),
        None => jerr(StatusCode::NOT_FOUND, "尚未保存任何版本"),
    }
}

async fn api_current_file(State(st): St) -> Response {
    let cfg = load_settings(&st.cfg);
    let Some((m, pinned)) = current(&cfg, &list_versions(&st.cfg)) else {
        return jerr(StatusCode::NOT_FOUND, "尚未保存任何版本");
    };
    let mut r = send_zip(&st, &m.id, "DataUpdate.zip".into()).await;
    let h = r.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&m.id) {
        h.insert("x-dataupdate-version", v);
    }
    h.insert("x-dataupdate-pinned", HeaderValue::from_static(if pinned { "1" } else { "0" }));
    if let Ok(v) = HeaderValue::from_str(&format!("\"{}\"", m.sha256)) {
        h.insert(header::ETAG, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    r
}

async fn api_file(State(st): St, Path(id): Path<String>) -> Response {
    if !valid_id(&id) {
        return jerr(StatusCode::BAD_REQUEST, "版本代號錯誤");
    }
    let name = format!("DataUpdate_{id}.zip");
    send_zip(&st, &id, name).await
}

async fn send_zip(st: &AppState, id: &str, name: String) -> Response {
    let p = root(&st.cfg).join(id).join(FILE);
    match tokio::task::spawn_blocking(move || std::fs::read(p)).await {
        Ok(Ok(b)) => {
            let mut r = b.into_response();
            let h = r.headers_mut();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
            if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
                h.insert(header::CONTENT_DISPOSITION, v);
            }
            r
        }
        _ => jerr(StatusCode::NOT_FOUND, "找不到此版本"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_urls_sha() {
        assert!(valid_id("2026-12-09"));
        assert!(valid_id("2026-12-09_2"));
        assert!(!valid_id("2026-12-9"));
        assert!(!valid_id("2026-13-01"));
        assert!(!valid_id("2026-12-09_"));
        assert!(!valid_id("../2026-12-09"));
        assert!(!valid_id("2026-12-09_2/.."));
        assert!(check_url(DEFAULT_URL).is_ok());
        assert!(check_url("http://stk13-00-duu.agi.com/dist/DataUpdate.zip").is_err(), "只收 https");
        assert!(check_url("https://example.com/x.exe").is_err());
        assert_eq!(
            parse_sha_file("094839357ccdbb608fb57089d39eac66ea1947701fa7226858479be8055664bc  DataUpdate.zip\n").as_deref(),
            Some("094839357ccdbb608fb57089d39eac66ea1947701fa7226858479be8055664bc")
        );
        assert!(parse_sha_file("<html>").is_none());
        let mut ids = vec!["2026-12-08", "2026-12-09_2", "2026-12-09", "2026-12-10"];
        ids.sort_by(|a, b| sort_key(b).cmp(&sort_key(a)));
        assert_eq!(ids, vec!["2026-12-10", "2026-12-09_2", "2026-12-09", "2026-12-08"]);
    }

    #[test]
    fn current_version() {
        let mk = |id: &str| Meta { id: id.into(), size: 1, sha256: String::new(), sha_verified: false, last_modified: None, url: String::new(), downloaded_at: String::new() };
        let vs = vec![mk("2026-12-10"), mk("2026-12-09")];
        let mut cfg = Settings::default();
        assert!(current(&cfg, &[]).is_none());
        assert_eq!(current(&cfg, &vs).map(|(m, p)| (m.id, p)), Some(("2026-12-10".into(), false)));
        cfg.pinned = Some("2026-12-09".into());
        assert_eq!(current(&cfg, &vs).map(|(m, p)| (m.id, p)), Some(("2026-12-09".into(), true)));
        cfg.pinned = Some("2026-11-01".into()); // 指定的版本已不存在 → 退回最新版
        assert_eq!(current(&cfg, &vs).map(|(m, p)| (m.id, p)), Some(("2026-12-10".into(), false)));
        // 舊設定檔沒有 pinned 欄位也能讀
        let old: Settings = serde_json::from_str(r#"{"url":"https://a/b.zip","keep":5,"auto":false}"#).unwrap();
        assert_eq!(old.pinned, None);
        assert_eq!(old.tle_source, "db", "舊設定檔預設用資料庫");
    }

    #[test]
    fn agi_parse() {
        let tce = "1 00005U 58002B   26343.11656193  .00000269  00000-0  31959-3 0  9997\r\n2 00005  34.2482 134.3449 1839708 207.3678 141.6918 10.86112974462301\r\n\
1 A0000U 26067CY  26343.61277788  .00008844  00000-0  38105-3 0  9999\r\n2 A0000  97.4000 100.0000 0001000  90.0000 270.0000 15.20000000    05\r\n";
        let sd = "00005VANGUARD 1     VANGUARD 1     1958-002B  US        Earth Sci AFE195803171215\nA0000SARAMAGO       SARAMAGO       2026-067CY POR       Unknown   AFW202603300000\n";
        let m = parse_agi(tce, sd);
        assert_eq!(m.len(), 2);
        assert_eq!(m[&5].name, "VANGUARD 1");
        assert_eq!(m[&5].owner, "US");
        assert_eq!(m[&5].intl, "1958-002B");
        assert_eq!(m[&100000].name, "SARAMAGO", "Alpha-5：A0000 = 100000");
        assert_eq!(m[&100000].owner, "POR");
        let st = age_stats(m.values().map(|a| a.line1.as_str()), DateTime::parse_from_rfc3339("2026-12-10T00:00:00Z").unwrap().with_timezone(&Utc));
        assert_eq!(st["n"], 2);
    }
}
