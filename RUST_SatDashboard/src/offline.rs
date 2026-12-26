//! 離線準備（/offline，管理者）：在可連網的電腦先下載，再把整個 data 資料夾複製到沒有網路的電腦。
//!
//! 資料庫更新與星歷重抓沿用 /api/update/*、/api/ephemeris/refresh（頁面依序呼叫）；本模組負責：
//!   POST /api/offline/wx      雲量預報：指定衛星（WorldView-1/2/3、GeoEye-1）在地面 POI 的過頂軌跡兩側網格 ＋ POI 單點
//!   POST /api/offline/tiles   圖磚：指定圖層 × 範圍 × 縮放層級（先估算張數）
//!   POST /api/offline/cancel  中止進行中的工作
//!   GET  /api/offline/status  工作進度與 data 資料夾內各項離線資料的狀態

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, SecondsFormat, Utc};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::state::AppState;

type St = State<Arc<AppState>>;

#[derive(Debug, Clone, Default, Serialize)]
struct Job {
    kind: String,
    running: bool,
    phase: String,
    done: u64,
    total: u64,
    fetched: u64,
    skipped: u64,
    failed: u64,
    message: String,
    started_at: String,
    finished_at: String,
    ok: Option<bool>,
}

static JOB: Lazy<parking_lot::Mutex<Job>> = Lazy::new(|| parking_lot::Mutex::new(Job::default()));
static CANCEL: AtomicBool = AtomicBool::new(false);

const MAX_TILES: u64 = 200_000;
/// MET Norway 條款：每個用戶端每秒 < 20 次；預先下載用 8 個並行、每次啟動間隔 80 ms（約 12 次／秒）
const WX_PAR: usize = 8;
const WX_GAP_MS: u64 = 80;

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn start_job(kind: &str, total: u64, phase: &str) -> Result<(), Response> {
    let mut j = JOB.lock();
    if j.running {
        return Err((StatusCode::CONFLICT, Json(json!({"error": format!("已有離線準備工作進行中（{}）", j.kind)}))).into_response());
    }
    CANCEL.store(false, Ordering::SeqCst);
    *j = Job { kind: kind.into(), running: true, phase: phase.into(), total, started_at: now_iso(), ..Default::default() };
    Ok(())
}

fn finish(ok: bool, msg: String) {
    let mut j = JOB.lock();
    j.running = false;
    j.ok = Some(ok);
    j.phase = if ok { "done".into() } else { "error".into() };
    j.message = msg;
    j.finished_at = now_iso();
}

fn bump(fetched: bool, skipped: bool, failed: bool) {
    let mut j = JOB.lock();
    j.done += 1;
    j.fetched += u64::from(fetched);
    j.skipped += u64::from(skipped);
    j.failed += u64::from(failed);
}

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/offline", get(page))
        .route("/api/offline/status", get(api_status))
        .route("/api/offline/wx", post(api_wx))
        .route("/api/offline/tiles", post(api_tiles))
        .route("/api/offline/cancel", post(api_cancel))
}

async fn page() -> Html<String> {
    let raw = crate::assets::get("ext/offline.html").unwrap_or_default();
    Html(String::from_utf8_lossy(&raw).replace("__BUILD__", env!("CARGO_PKG_VERSION")))
}

async fn api_cancel() -> Json<Value> {
    CANCEL.store(true, Ordering::SeqCst);
    Json(json!({"ok": true}))
}

// ── 雲量預報 ─────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct WxReq {
    #[serde(default = "d_days")]
    days: f64,
    #[serde(default = "d_mask")]
    mask: f64,
    #[serde(default = "d_step")]
    step: f64,
    /// true＝只估算格點數
    #[serde(default)]
    estimate: bool,
    /// 雲量來源：met（預設）／om／max（兩者都下載）
    #[serde(default)]
    src: Option<String>,
}
fn d_days() -> f64 {
    9.0
}
fn d_mask() -> f64 {
    15.0
}
fn d_step() -> f64 {
    1.0
}

fn poi_targets(st: &AppState) -> Vec<(f64, f64, f64, String)> {
    crate::obs::pois(&st.cfg)
        .iter()
        .filter_map(|p| {
            let lat = p.get("lat")?.as_f64()?;
            let lon = p.get("lon")?.as_f64()?;
            let alt = p.get("alt_m").and_then(Value::as_f64).unwrap_or(0.0);
            let name = p.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon, alt, name))
        })
        .collect()
}

async fn api_wx(State(st): St, Json(b): Json<WxReq>) -> Response {
    let days = b.days.clamp(1.0, 10.0);
    let mask = b.mask.clamp(0.0, 85.0);
    let step = if b.step <= 0.5 { 0.5 } else if b.step <= 1.0 { 1.0 } else { 2.0 };
    let targets = poi_targets(&st);
    if targets.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "尚無地面 POI。請先在「觀測與身分驗證」或過頂預報建立 POI（過頂預報中心點）"}))).into_response();
    }
    let st2 = st.clone();
    let tg: Vec<(f64, f64, f64)> = targets.iter().map(|t| (t.0, t.1, t.2)).collect();
    let plan = match tokio::task::spawn_blocking(move || crate::mission::wx_plan(&st2, &tg, days, mask, step)).await {
        Ok(p) => p,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))).into_response(),
    };
    let src = crate::mission::WxSrc::parse(b.src.as_deref());
    let summary = json!({
        "targets": targets.iter().map(|t| &t.3).collect::<Vec<_>>(), "passes": plan.passes,
        "cells": plan.cells.len(), "points": plan.points.len(), "missing_sats": plan.missing_sats,
        "sats": crate::mission::PREFETCH_SATS.iter().map(|s| s.1).collect::<Vec<_>>(),
        "days": days, "mask": mask, "step": step, "src": src.key(), "source": src.label(),
        "est_minutes": ((plan.cells.len() + plan.points.len()) as f64 * WX_GAP_MS as f64 / 60000.0 * 1.2
            * if src == crate::mission::WxSrc::Max { 2.0 } else { 1.0 }).ceil(),
    });
    if b.estimate {
        return Json(summary).into_response();
    }
    let total = (plan.cells.len() + plan.points.len()) as u64;
    if let Err(r) = start_job("wx", total, "雲量預報下載中") {
        return r;
    }
    tokio::spawn(async move {
        let mut set = tokio::task::JoinSet::new();
        let jobs: Vec<(f64, f64, i64, bool)> = plan
            .points
            .iter()
            .map(|&(la, lo, h)| (la, lo, h, false))
            .chain(plan.cells.iter().map(|&(la, lo)| (la, lo, 0, true)))
            .collect();
        let mut last_err = String::new();
        for (la, lo, h, compact) in jobs {
            if CANCEL.load(Ordering::SeqCst) {
                break;
            }
            while set.len() >= WX_PAR {
                if let Some(Ok(r)) = set.join_next().await {
                    record_wx(r, &mut last_err);
                }
            }
            set.spawn(async move { crate::mission::wx_series_src(src, la, lo, h, compact).await });
            tokio::time::sleep(Duration::from_millis(WX_GAP_MS)).await;
        }
        while let Some(Ok(r)) = set.join_next().await {
            record_wx(r, &mut last_err);
        }
        let j = JOB.lock().clone();
        let cancelled = CANCEL.load(Ordering::SeqCst);
        let ok = !cancelled && j.failed == 0;
        let msg = if cancelled {
            format!("已中止：完成 {} / {}", j.done, j.total)
        } else {
            format!("完成 {} 筆（下載 {}、失敗 {}）{}", j.done, j.fetched, j.failed, if last_err.is_empty() { String::new() } else { format!("；最後錯誤：{last_err}") })
        };
        finish(ok, msg);
    });
    Json(json!({"ok": true, "plan": summary})).into_response()
}

fn record_wx(r: Result<Value, String>, last_err: &mut String) {
    match r {
        Ok(v) if !v["stale"].as_bool().unwrap_or(false) => bump(true, false, false),
        Ok(_) => {
            *last_err = "上游無回應，沿用舊資料".into();
            bump(false, false, true)
        }
        Err(e) => {
            *last_err = e;
            bump(false, false, true)
        }
    }
}

// ── 圖磚 ─────────────────────────────────────────────────────────────────

#[derive(Deserialize, Clone)]
struct TileLayer {
    /// 代理網址樣板：/api/tiles/xyz/{z}/{x}/{y}?t=… 或 /api/tiles/wms/{z}/{x}/{y}?t=…
    url: String,
    #[serde(default)]
    tiling: String,
    #[serde(default)]
    label: String,
    /// 圖層本身的範圍 [西, 南, 東, 北]（與下載範圍取交集）
    #[serde(default)]
    rect: Option<[f64; 4]>,
    #[serde(default)]
    max: Option<u32>,
}

#[derive(Deserialize)]
struct TilesReq {
    layers: Vec<TileLayer>,
    bbox: [f64; 4],
    zmin: u32,
    zmax: u32,
    #[serde(default)]
    estimate: bool,
}

/// 範圍內的圖磚索引範圍（含端點）：(x0, x1, y0, y1)
fn tile_range(bbox: [f64; 4], z: u32, geographic: bool) -> (u64, u64, u64, u64) {
    let (w, s, e, n) = (bbox[0], bbox[1].max(-85.05), bbox[2], bbox[3].min(85.05));
    if geographic {
        let (nx, ny) = (1u64 << (z + 1), 1u64 << z);
        let fx = |lon: f64| (((lon + 180.0) / 360.0 * nx as f64).floor() as i64).clamp(0, nx as i64 - 1) as u64;
        let fy = |lat: f64| (((90.0 - lat) / 180.0 * ny as f64).floor() as i64).clamp(0, ny as i64 - 1) as u64;
        (fx(w), fx(e), fy(n), fy(s))
    } else {
        let nn = 1u64 << z;
        let fx = |lon: f64| (((lon + 180.0) / 360.0 * nn as f64).floor() as i64).clamp(0, nn as i64 - 1) as u64;
        let fy = |lat: f64| {
            let r = lat.to_radians();
            let y = (1.0 - (r.tan() + 1.0 / r.cos()).ln() / std::f64::consts::PI) / 2.0 * nn as f64;
            (y.floor() as i64).clamp(0, nn as i64 - 1) as u64
        };
        (fx(w), fx(e), fy(n), fy(s))
    }
}

fn intersect(a: [f64; 4], b: Option<[f64; 4]>) -> Option<[f64; 4]> {
    let Some(b) = b else { return Some(a) };
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

fn plan_tiles(rq: &TilesReq) -> Vec<(usize, u32, u64, u64, u64, u64)> {
    let mut out = Vec::new();
    for (i, l) in rq.layers.iter().enumerate() {
        let Some(bb) = intersect(rq.bbox, l.rect) else { continue };
        let zmax = rq.zmax.min(l.max.unwrap_or(24));
        for z in rq.zmin..=zmax {
            let (x0, x1, y0, y1) = tile_range(bb, z, l.tiling == "geographic");
            out.push((i, z, x0, x1, y0, y1));
        }
    }
    out
}

async fn api_tiles(Json(rq): Json<TilesReq>) -> Response {
    let bad = |m: &str| (StatusCode::BAD_REQUEST, Json(json!({"error": m}))).into_response();
    let b = rq.bbox;
    if !(b.iter().all(|x| x.is_finite()) && b[0] < b[2] && b[1] < b[3] && b[0] >= -180.0 && b[2] <= 180.0 && b[1] >= -90.0 && b[3] <= 90.0) {
        return bad("範圍需為 [西, 南, 東, 北]（度），且西 < 東、南 < 北");
    }
    if rq.layers.is_empty() || rq.layers.len() > 20 {
        return bad("請選 1–20 個圖層");
    }
    if rq.zmax > 20 || rq.zmin > rq.zmax {
        return bad("縮放層級需在 0–20，且最小不大於最大");
    }
    for l in &rq.layers {
        if crate::tiles::upstream_of(&l.url, 0, 0, 0).is_none() {
            return bad("圖層網址不是本機圖磚代理網址");
        }
    }
    let plan = plan_tiles(&rq);
    let total: u64 = plan.iter().map(|(_, _, x0, x1, y0, y1)| (x1 - x0 + 1) * (y1 - y0 + 1)).sum();
    let per_layer: Vec<Value> = rq
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let n: u64 = plan.iter().filter(|p| p.0 == i).map(|(_, _, x0, x1, y0, y1)| (x1 - x0 + 1) * (y1 - y0 + 1)).sum();
            json!({"label": l.label, "tiles": n})
        })
        .collect();
    let summary = json!({"total": total, "layers": per_layer, "max": MAX_TILES});
    if rq.estimate {
        return Json(summary).into_response();
    }
    if total > MAX_TILES {
        return bad(&format!("共 {total} 張，超過單次上限 {MAX_TILES} 張；請縮小範圍或降低最大層級"));
    }
    if let Err(r) = start_job("tiles", total, "圖磚下載中") {
        return r;
    }
    let layers = rq.layers.clone();
    tokio::spawn(async move {
        let mut set = tokio::task::JoinSet::new();
        let mut last_err = String::new();
        let mut consecutive_fail = 0u32;
        'outer: for (i, z, x0, x1, y0, y1) in plan {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    if CANCEL.load(Ordering::SeqCst) || consecutive_fail >= 200 {
                        break 'outer;
                    }
                    let Some(url) = crate::tiles::upstream_of(&layers[i].url, z, x as u32, y as u32) else { continue };
                    while set.len() >= 8 {
                        if let Some(Ok(r)) = set.join_next().await {
                            record_tile(r, &mut last_err, &mut consecutive_fail);
                        }
                    }
                    set.spawn(crate::tiles::prefetch(url));
                }
            }
        }
        while let Some(Ok(r)) = set.join_next().await {
            record_tile(r, &mut last_err, &mut consecutive_fail);
        }
        let j = JOB.lock().clone();
        let cancelled = CANCEL.load(Ordering::SeqCst);
        let msg = if cancelled {
            format!("已中止：完成 {} / {}", j.done, j.total)
        } else if consecutive_fail >= 200 {
            format!("連續 200 張失敗，已停止（{last_err}）")
        } else {
            format!("完成 {} 張（新下載 {}、已有快取 {}、失敗 {}）{}", j.done, j.fetched, j.skipped, j.failed,
                if last_err.is_empty() { String::new() } else { format!("；最後錯誤：{last_err}") })
        };
        finish(!cancelled && consecutive_fail < 200, msg);
    });
    Json(json!({"ok": true, "plan": summary})).into_response()
}

fn record_tile(r: Result<bool, String>, last_err: &mut String, consecutive_fail: &mut u32) {
    match r {
        Ok(new) => {
            *consecutive_fail = 0;
            bump(new, !new, false)
        }
        Err(e) => {
            *consecutive_fail += 1;
            *last_err = e;
            bump(false, false, true)
        }
    }
}

// ── 狀態 ─────────────────────────────────────────────────────────────────

fn mtime_iso(p: &std::path::Path) -> Option<String> {
    let t: DateTime<Utc> = std::fs::metadata(p).ok()?.modified().ok()?.into();
    Some(t.to_rfc3339_opts(SecondsFormat::Secs, true))
}

fn wx_cache_summary() -> Value {
    let dir = crate::tiles::data_cache("wx");
    let (mut n, mut bytes) = (0u64, 0u64);
    let (mut newest, mut oldest): (Option<String>, Option<String>) = (None, None);
    let mut last_valid: Option<i64> = None;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            n += 1;
            bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            let Ok(t) = std::fs::read_to_string(&p) else { continue };
            let Ok(j) = serde_json::from_str::<Value>(&t) else { continue };
            if let Some(f) = j["v"]["fetched_at"].as_str() {
                if newest.as_deref().is_none_or(|x| f > x) {
                    newest = Some(f.to_string());
                }
                if oldest.as_deref().is_none_or(|x| f < x) {
                    oldest = Some(f.to_string());
                }
            }
            if let Some(last) = j["v"]["series"].as_array().and_then(|s| s.last()).and_then(|r| r[0].as_i64()) {
                last_valid = Some(last_valid.map_or(last, |x| x.min(last)));
            }
        }
    }
    json!({
        "dir": dir.display().to_string(), "files": n, "bytes": bytes,
        "fetched_newest": newest, "fetched_oldest": oldest,
        "valid_until": last_valid.and_then(|t| DateTime::from_timestamp(t, 0)).map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true)),
    })
}

async fn api_status(State(st): St) -> Json<Value> {
    let job = JOB.lock().clone();
    let st2 = st.clone();
    let summary = tokio::task::spawn_blocking(move || {
        let tdir = crate::tiles::cache_dir();
        let (tn, tb) = crate::tiles::cache_stats(&tdir);
        let db = st2.cfg.resolve_db();
        let eph = crate::ephemeris::dir(&st2.cfg);
        json!({
            "data_home": crate::tiles::data_home().map(|p| p.display().to_string()),
            "db": db.as_ref().map(|p| json!({"path": p.display().to_string(), "modified": mtime_iso(p),
                "bytes": std::fs::metadata(p).map(|m| m.len()).unwrap_or(0),
                "inside_data": crate::tiles::data_home().is_some_and(|h| p.starts_with(h))})),
            "ephemeris": {"dir": eph.display().to_string(),
                "gp_modified": mtime_iso(&eph.join("gp_latest.tle")), "satcat_modified": mtime_iso(&eph.join("satcat.json"))},
            "wx": wx_cache_summary(),
            "tiles": {"dir": tdir.display().to_string(), "files": tn, "bytes": tb,
                "inside_data": crate::tiles::data_home().is_some_and(|h| tdir.starts_with(h))},
            "custom_tiles": crate::tiles::data_home().map(|h| h.join("user_private").join("custom_tiles.json").exists()),
            "pois": poi_targets(&st2).iter().map(|t| json!({"name": t.3, "lat": t.0, "lon": t.1})).collect::<Vec<_>>(),
            "net_offline": crate::tiles::net_offline(),
        })
    })
    .await
    .unwrap_or_else(|e| json!({"error": e.to_string()}));
    Json(json!({"job": job, "summary": summary}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_ranges() {
        // 全球第 0 層：Mercator 1 張、經緯度 2 張
        assert_eq!(tile_range([-180.0, -85.0, 180.0, 85.0], 0, false), (0, 0, 0, 0));
        assert_eq!(tile_range([-180.0, -90.0, 180.0, 90.0], 0, true), (0, 1, 0, 0));
        // 台灣第 7 層（Mercator）：x 106–107、y 54–56
        let (x0, x1, y0, y1) = tile_range([119.0, 21.5, 122.5, 25.5], 7, false);
        assert_eq!((x0, x1), (106, 107));
        assert!(y0 <= 55 && y1 >= 56 && y1 - y0 <= 2, "{y0}-{y1}");
        assert_eq!(intersect([0.0, 0.0, 10.0, 10.0], Some([5.0, 5.0, 20.0, 20.0])), Some([5.0, 5.0, 10.0, 10.0]));
        assert_eq!(intersect([0.0, 0.0, 1.0, 1.0], Some([5.0, 5.0, 6.0, 6.0])), None);
    }
}
