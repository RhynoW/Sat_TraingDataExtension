//! AGI STK DataUpdate.zip 分日版本管理（/stkdata）
//!
//! - 定期（啟動 90 秒後一次，之後每 6 小時）檢查發布位址（預設 STK 13：`stk13-00-duu.agi.com/dist/DataUpdate.zip`），
//!   以 AGI 同目錄的 `.sha256` 比對，沒有收過的版本才下載；下載後驗證 SHA-256
//! - 依 AGI 發布日期（HTTP Last-Modified，UTC）分資料夾存放：`<資料目錄>\stk_dataupdate\YYYY-MM-DD\DataUpdate.zip`
//!   ＋ `meta.json`；同一天重新發布時資料夾加 `_2`、`_3`…；預設保留最近 30 版
//! - 設定存 `user_private\stk_dataupdate.json`；`--no-update`／`SATDASH_NO_UPDATE` 會停用背景自動檢查（手動檢查仍可用）
//! - 可指定「使用中版本」（未指定＝最新版）；固定網址 `/api/stkdata/current/DataUpdate.zip` 永遠回傳使用中版本，
//!   使用中版本不會被自動清理，也不能直接刪除
//! - 只在本機保存與提供下載，不轉發到其他地方（DataUpdate 是給有授權的 STK 使用者用的）

use std::io::Write;
use std::path::PathBuf;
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
}

impl Default for Settings {
    fn default() -> Self {
        Settings { url: DEFAULT_URL.into(), keep: 30, auto: true, pinned: None }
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

fn root(st: &AppState) -> PathBuf {
    st.cfg.home.join("stk_dataupdate")
}

fn settings_path(st: &AppState) -> PathBuf {
    st.cfg.home.join("user_private").join("stk_dataupdate.json")
}

pub fn load_settings(st: &AppState) -> Settings {
    std::fs::read(settings_path(st)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_settings(st: &AppState, s: &Settings) -> std::io::Result<()> {
    let p = settings_path(st);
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

pub fn list_versions(st: &AppState) -> Vec<Meta> {
    let mut v: Vec<Meta> = std::fs::read_dir(root(st))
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
fn prune(st: &AppState, keep: usize) -> usize {
    let pinned = load_settings(st).pinned;
    let mut n = 0;
    for m in list_versions(st).into_iter().skip(keep.max(1)) {
        if pinned.as_deref() == Some(m.id.as_str()) {
            continue;
        }
        if valid_id(&m.id) && std::fs::remove_dir_all(root(st).join(&m.id)).is_ok() {
            n += 1;
        }
    }
    n
}

/// 為新版本挑資料夾：發布日期；同日已有不同內容時加 _2、_3…
fn pick_id(st: &AppState, date: &str) -> String {
    let base = root(st);
    if !base.join(date).exists() {
        return date.to_string();
    }
    (2..1000).map(|i| format!("{date}_{i}")).find(|id| !base.join(id).exists()).unwrap_or_else(|| format!("{date}_999"))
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
    let cfg = load_settings(st);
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
    let have = list_versions(st);
    let same = have.iter().find(|m| match &sha_remote {
        Some(h) => &m.sha256 == h,
        None => m.last_modified.is_some() && m.last_modified == lm_s && Some(m.size) == length,
    });
    if let Some(m) = same {
        return Ok(format!("已是最新版本（{}）", m.id));
    }

    let date = last_mod.unwrap_or_else(Utc::now).format("%Y-%m-%d").to_string();
    let id = pick_id(st, &date);
    let dir = root(st).join(&id);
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
    let removed = prune(st, cfg.keep);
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

/// 背景自動檢查：啟動 90 秒後一次，之後每 6 小時（設定可關閉；--no-update 時不啟動）
pub fn spawn_auto(st: Arc<AppState>) {
    if !st.cfg.update_auto {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(90)).await;
        loop {
            if load_settings(&st).auto {
                if let Err(e) = check_now(st.clone()).await {
                    tracing::warn!("STK DataUpdate 檢查失敗：{e:#}");
                }
            }
            tokio::time::sleep(CHECK_EVERY).await;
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
    let cfg = load_settings(&st);
    let versions = list_versions(&st);
    let cur = current(&cfg, &versions);
    let s = STATUS.lock();
    Json(json!({
        "current": cur.as_ref().map(|(m, _)| m.id.clone()),
        "pinned": cur.as_ref().is_some_and(|(_, p)| *p),
        "pin_missing": cfg.pinned.is_some() && !cur.as_ref().is_some_and(|(_, p)| *p),
        "settings": cfg,
        "default_url": DEFAULT_URL,
        "auto_disabled_by_cli": !st.cfg.update_auto,
        "dir": root(&st).display().to_string(),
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
    let mut s = load_settings(&st);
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
    if let Err(e) = save_settings(&st, &s) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("無法儲存設定：{e}"));
    }
    let removed = prune(&st, s.keep);
    Json(json!({"ok": true, "settings": s, "removed": removed})).into_response()
}

async fn api_delete(State(st): St, Extension(c): Extension<Caller>, Path(id): Path<String>) -> Response {
    if !c.can_edit() {
        return jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限");
    }
    if !valid_id(&id) {
        return jerr(StatusCode::BAD_REQUEST, "版本代號錯誤");
    }
    if load_settings(&st).pinned.as_deref() == Some(id.as_str()) {
        return jerr(StatusCode::CONFLICT, "此版本已指定為使用中，請先取消指定再刪除");
    }
    match std::fs::remove_dir_all(root(&st).join(&id)) {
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
        if !list_versions(&st).iter().any(|m| &m.id == id) {
            return jerr(StatusCode::NOT_FOUND, "找不到此版本");
        }
    }
    let mut s = load_settings(&st);
    s.pinned = id;
    if let Err(e) = save_settings(&st, &s) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("無法儲存設定：{e}"));
    }
    tracing::info!("STK DataUpdate：使用中版本 {}（{}）", s.pinned.as_deref().unwrap_or("最新版"), c.name());
    let removed = prune(&st, s.keep); // 取消或改指定後，原本因指定而保留的舊版依保留版數清理
    let cur = current(&s, &list_versions(&st));
    Json(json!({"ok": true, "pinned": s.pinned, "current": cur.map(|(m, _)| m.id), "removed": removed})).into_response()
}

/// 使用中版本的資訊（給 STK 端或其他電腦確認目前是哪一天的版本）
async fn api_current(State(st): St) -> Response {
    let cfg = load_settings(&st);
    match current(&cfg, &list_versions(&st)) {
        Some((m, pinned)) => Json(json!({"id": m.id, "pinned": pinned, "meta": m, "url": "/api/stkdata/current/DataUpdate.zip"})).into_response(),
        None => jerr(StatusCode::NOT_FOUND, "尚未保存任何版本"),
    }
}

async fn api_current_file(State(st): St) -> Response {
    let cfg = load_settings(&st);
    let Some((m, pinned)) = current(&cfg, &list_versions(&st)) else {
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
    let p = root(st).join(id).join(FILE);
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
    }
}
