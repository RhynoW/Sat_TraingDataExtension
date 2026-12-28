//! 工具頁「其他分析工具」與頁首艦隊 KPI 的 API：
//! - `/api/maneuver/quality?norad&d0&d1`：⑥ TLE 資料品質稽核（data_quality_audit）
//! - `/api/maneuver/constellation?norad&days`：⑦ 星系級異常（constellation_anomaly；依名稱判斷所屬星系）
//! - `/api/maneuver/kpi`：頁首艦隊 KPI（url_registry.csv 艦隊；MEME 真值另附檔，缺檔時對應卡片顯示無資料）
//! - `/api/maneuver/fleet_stats`：④ 艦隊機動率＋bootstrap 95% CI（Python 版目前隱藏，保留 API）
//! - `/api/maneuver/pair?p&s&d0&d1&step`：任兩顆衛星相對運動重建（conjunction_viz.compute_pair_series；pair.rs）
//! - `/api/maneuver/synth?…`：⑩ 合成 TLE（numpy default_rng 同序列，結果與 Python 逐字相同）
//! - `/api/maneuver/rag/{health,ask}`：⑧ SSA-RAG 知識問答代理（僅單機版；只轉送本機或 SSA_RAG_URL 指定的服務）

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use axum::extract::{Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::NaiveDate;
use serde_json::{json, Value};

use super::api::{bad, find_csv, fv, ms, open_db, parse_norad, satellite_name};
use super::tle::{load_tle, window};
use crate::state::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/maneuver/quality", get(quality))
        .route("/api/maneuver/meme", get(meme))
        .route("/api/maneuver/constellation", get(constellation))
        .route("/api/maneuver/kpi", get(kpi))
        .route("/api/maneuver/fleet_stats", get(fleet_stats))
        .route("/api/maneuver/synth", get(synth))
        .route("/api/maneuver/pair", get(pair))
        .route("/api/maneuver/rag/health", get(rag_health))
        .route("/api/maneuver/rag/ask", axum::routing::post(rag_ask))
        .route("/api/maneuver/dialogue", get(dialogue_read).post(dialogue_send))
        .merge(super::tasa::routes())
}

fn reply(r: Result<anyhow::Result<Value>, tokio::task::JoinError>) -> Response {
    match r {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

fn iso_min(ns: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_nanos(ns).format("%Y-%m-%d %H:%M").to_string()
}

/// ⑤ MEME vs TLE（72 小時）：`/api/maneuver/meme?norad&d0&d1`；星曆檔只在本機 data/raw/<衛星名>/
async fn meme(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let pd = |k: &str| q.get(k).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let (Some(d0), Some(d1)) = (pd("d0"), pd("d1")) else { return bad(StatusCode::BAD_REQUEST, "d0、d1 必填（YYYY-MM-DD）") };
    reply(tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (con, _) = open_db(&st)?;
        let name = satellite_name(&con, norad).unwrap_or_else(|| norad.to_string());
        let Some(dir) = super::meme::find_sat_dir(&name) else { return Ok(json!({"status": "no_meme", "sat": name})) };
        let states = super::meme::load_states(&dir);
        let rows = window(&load_tle(&con, norad)?, d0, d1);
        let eop = crate::lab::default_eop(&st);
        Ok(match super::meme::compare(&states, &rows, eop.as_ref())? {
            Some(c) => json!({"status": "ok", "sat": name, "n_files": c.n_files, "age_h": fv(&c.age_h), "err_km": fv(&c.err_km),
                              "median": c.median, "p95": c.p95}),
            None => json!({"status": "no_meme", "sat": name}),
        })
    }).await)
}

async fn quality(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let pd = |k: &str| q.get(k).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let (Some(d0), Some(d1)) = (pd("d0"), pd("d1")) else { return bad(StatusCode::BAD_REQUEST, "d0、d1 必填（YYYY-MM-DD）") };
    reply(tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (con, _) = open_db(&st)?;
        let rows = window(&load_tle(&con, norad)?, d0, d1);
        let a = super::quality::audit_tles(&rows, true);
        let s = super::quality::summarize(&a);
        let pts = |f: super::quality::Flag| {
            let v: Vec<&super::quality::AuditedTle> = a.rows.iter().filter(|r| r.flag == f).collect();
            json!({"t": v.iter().map(|r| ms(r.tle.epoch_ns)).collect::<Vec<_>>(),
                   "sma_km": fv(&v.iter().map(|r| r.tle.sma_km).collect::<Vec<_>>()),
                   "reason": v.iter().map(|r| r.reason.clone()).collect::<Vec<_>>()})
        };
        use super::quality::Flag;
        let bad_rows: Vec<Vec<String>> = a.rows.iter().filter(|r| r.flag != Flag::Good).map(|r| vec![
            iso_min(r.tle.epoch_ns), format!("{:.3}", r.tle.sma_km), format!("{:.4}", r.tle.inc_deg),
            if r.tle.bstar.is_finite() { format!("{:.3e}", r.tle.bstar) } else { "—".into() },
            r.flag.as_str().to_string(), r.reason.clone()]).collect();
        Ok(json!({
            "summary": {"n": s.n, "good": s.good, "suspect": s.suspect, "rejected": s.rejected, "n_dup": s.n_dup,
                        "frac_good": s.frac_good, "top_reason": s.top_reason},
            "points": {"good": pts(Flag::Good), "suspect": pts(Flag::Suspect), "rejected": pts(Flag::Rejected)},
            "bad": [["epoch", "sma_km", "inclination_deg", "bstar", "quality_flag", "quality_reason"], bad_rows],
        }))
    }).await)
}

async fn constellation(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let days = q.get("days").and_then(|v| v.parse::<i64>().ok()).unwrap_or(30).clamp(7, 60);
    static C: OnceLock<Mutex<HashMap<(String, i64), (Instant, Value)>>> = OnceLock::new();
    reply(tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (con, _) = open_db(&st)?;
        let name = satellite_name(&con, norad).unwrap_or_default();
        let known: Vec<&str> = super::constellation::CONSTELLATIONS.iter().map(|(n, _)| *n).collect();
        let Some(cn) = super::constellation::detect_constellation(&name) else {
            return Ok(json!({"constellation": null, "name": name, "known": known}));
        };
        let key = (cn.to_string(), days);
        let cache = C.get_or_init(Default::default);
        if let Some((t, v)) = cache.lock().unwrap().get(&key) {
            if t.elapsed().as_secs() < 1800 { return Ok(v.clone()); }
        }
        let v = match super::constellation::run_constellation(&con, cn, days)? {
            None => json!({"constellation": cn, "name": name, "insufficient": true}),
            Some((r, nsat, d0, d1)) => {
                let day = |ns: i64| super::tle::utc_date(ns).to_string();
                let f4 = |x: f64| if x.is_finite() { format!("{x:.4}") } else { "nan".into() };
                json!({
                    "constellation": cn, "name": name, "nsat": nsat, "d0": day(d0), "d1": day(d1), "k": r.k,
                    "n_planes": r.planes.len(),
                    "n_incoherent": r.planes.iter().filter(|p| p.flag_plane_incoherent).count(),
                    "n_batch": r.batch.iter().filter(|b| b.flag_batch).count(),
                    "n_outliers": r.formation.iter().map(|f| f.n_outliers).sum::<usize>(),
                    "planes": [["plane", "n", "raan_mean", "inc_mean", "di_std_deg", "di_absmax_deg", "flag_plane_incoherent"],
                        r.planes.iter().take(15).map(|p| vec![p.plane.clone(), p.n.to_string(), f4(p.raan_mean), f4(p.inc_mean),
                            f4(p.di_std_deg), f4(p.di_absmax_deg), p.flag_plane_incoherent.to_string()]).collect::<Vec<_>>()],
                    "batch": [["day", "n_maneuvering", "flag_batch"],
                        r.batch.iter().take(15).map(|b| vec![b.day.to_string(), b.n_maneuvering.to_string(), b.flag_batch.to_string()]).collect::<Vec<_>>()],
                    "formation": [["plane", "n", "slot_deg", "phase_resid_std_deg", "n_outliers"],
                        r.formation.iter().take(15).map(|f| vec![f.plane.clone(), f.n.to_string(), f4(f.slot_deg),
                            f4(f.phase_resid_std_deg), f.n_outliers.to_string()]).collect::<Vec<_>>()],
                })
            }
        };
        cache.lock().unwrap().insert(key, (Instant::now(), v.clone()));
        Ok(v)
    }).await)
}

/// url_registry.csv 與 meme_truth 目錄：往上層找 data\
fn data_paths() -> (Option<PathBuf>, Option<PathBuf>) {
    let reg = find_csv(None, "data/url_registry.csv").or_else(|| find_csv(None, "url_registry.csv"));
    let truth = find_csv(None, "data/meme_truth").filter(|p| p.is_dir())
        .or_else(|| {
            // find_csv 只認檔案；目錄另找
            let mut cur = std::env::current_dir().ok();
            while let Some(d) = cur {
                let p = d.join("data").join("meme_truth");
                if p.is_dir() { return Some(p); }
                cur = d.parent().map(PathBuf::from);
            }
            None
        });
    (reg, truth)
}

async fn kpi(State(st): State<Arc<AppState>>) -> Response {
    static C: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    let cache = C.get_or_init(Default::default);
    if let Some((t, v)) = cache.lock().unwrap().as_ref() {
        if t.elapsed().as_secs() < 3600 { return Json(v.clone()).into_response(); }
    }
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (reg, truth_dir) = data_paths();
        let ids: Vec<u32> = match &reg { Some(p) => super::fleet::load_registry_names(p)?.into_keys().collect(), None => Vec::new() };
        let truth = match &truth_dir { Some(d) => super::fleet::load_truth(d).unwrap_or_default(), None => Vec::new() };
        let fleet = if ids.is_empty() { Vec::new() } else {
            let (con, _) = open_db(&st)?;
            super::fleet::load_fleet_recent_tle(&con, &ids, 30)?
        };
        let now = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0);
        let k = super::fleet::fleet_kpi(&fleet, &truth, now);
        Ok(json!({
            "n_fleet": ids.len(), "registry": reg.is_some(), "truth": truth_dir.is_some(),
            "n_events": k.n_events, "n_sats_with_events": k.n_sats_with_events,
            "latest_truth": k.latest_truth_ns.map(|t| super::tle::utc_date(t).to_string()),
            "truth_stale": k.truth_stale, "truth_empty": k.truth_empty,
            "good_pct": if k.good_pct.is_finite() { json!(k.good_pct) } else { Value::Null }, "n_audited": k.n_audited,
            "n_deorbit": k.n_deorbit, "n_checked": k.n_checked,
        }))
    }).await;
    if let Ok(Ok(v)) = &r { *cache.lock().unwrap() = Some((Instant::now(), v.clone())); }
    reply(r)
}

async fn fleet_stats() -> Response {
    reply(tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (_, truth_dir) = data_paths();
        let Some(d) = truth_dir else { return Ok(json!({"available": false})) };
        let truth = super::fleet::load_truth(&d)?;
        let rates = super::fleet::episode_rates(&truth);
        let (m, lo, hi) = super::fleet::bootstrap_ci(&rates, 2000, 0.05, 0);
        Ok(json!({"available": true, "n": rates.len(), "mean": m, "lo": lo, "hi": hi, "rates": fv(&rates)}))
    }).await)
}

/// 相對運動重建：`/api/maneuver/pair?p&s&d0&d1&step`（d0、d1 為 YYYY-MM-DD，省略用兩者 TLE 重疊窗；
/// 時間窗上限 400 天、最多 1400 點；Python ValueError 對應 404，訊息相同）
async fn pair(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let pn = |k: &str| q.get(k).and_then(|s| s.trim().parse::<u32>().ok());
    let (Some(p), Some(s)) = (pn("p"), pn("s")) else { return bad(StatusCode::BAD_REQUEST, "p、s 參數必填且需為 NORAD 整數") };
    let day = |k: &str| -> Result<Option<i64>, ()> {
        match q.get(k).map(|v| v.trim()).filter(|v| !v.is_empty()) {
            None => Ok(None),
            Some(v) => NaiveDate::parse_from_str(v, "%Y-%m-%d").map(|d| Some(d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() * 1_000_000))
                .map_err(|_| ()),
        }
    };
    let (Ok(d0), Ok(d1)) = (day("d0"), day("d1")) else { return bad(StatusCode::BAD_REQUEST, "d0、d1 需為 YYYY-MM-DD") };
    let step = q.get("step").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(30.0).clamp(1.0, 1440.0);
    let o = super::pair::PairOpts { start_us: d0, end_us: d1, step_min: step, max_pts: 1400, alt_pad_days: 20.0, max_span_days: Some(400.0) };
    static SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    let Ok(_permit) = SEM.get_or_init(|| tokio::sync::Semaphore::new(2)).acquire().await else {
        return bad(StatusCode::SERVICE_UNAVAILABLE, "忙碌中");
    };
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Result<Value, String>> {
        let (con, _) = open_db(&st)?;
        super::pair::compute_pair_series(&con, p, s, &o)
    }).await;
    match r {
        Ok(Ok(Ok(v))) => Json(v).into_response(),
        Ok(Ok(Err(msg))) => bad(StatusCode::NOT_FOUND, msg),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn synth(Query(q): Query<HashMap<String, String>>) -> Response {
    let mut p = super::synth::SynthParams::default();
    let g = |k: &str| q.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    if let Some(v) = g("n_sat") { p.n_sat = (v as usize).clamp(1, 500); }
    if let Some(v) = g("n_days") { p.n_days = (v as u32).clamp(3, 120); }
    if let Some(v) = g("cadence_h") { p.cadence_h = v.clamp(1.0, 24.0); }
    if let Some(v) = g("man_frac") { p.man_frac = v.clamp(0.0, 1.0); }
    if let Some(v) = g("alt_lo") { p.alt_lo = v.clamp(300.0, 1200.0); }
    if let Some(v) = g("alt_hi") { p.alt_hi = v.clamp(300.0, 1200.0); }
    if let Some(v) = g("inc_lo") { p.inc_lo = v.clamp(0.0, 100.0); }
    if let Some(v) = g("inc_hi") { p.inc_hi = v.clamp(0.0, 100.0); }
    if let Some(v) = g("dv_lo") { p.dv_lo = v.clamp(0.1, 50.0); }
    if let Some(v) = g("dv_hi") { p.dv_hi = v.clamp(0.1, 50.0); }
    if let Some(v) = g("seed") { p.seed = (v as u64).min(99_999); }
    if let Some(n) = q.get("noise").and_then(|s| super::synth::NoiseLevel::parse(s)) { p.noise = n; }
    let info = q.contains_key("info");
    let r = tokio::task::spawn_blocking(move || super::synth::generate_batch(&p)).await;
    match r {
        Ok(res) if info => Json(json!({"n_man": res.n_man, "n_tles": res.n_tles, "bytes": res.text.len()})).into_response(),
        Ok(res) => {
            let mut resp = res.text.into_response();
            let h = resp.headers_mut();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment; filename=\"synthetic.tle\""));
            h.insert("x-synth-n-man", HeaderValue::from(res.n_man as u64));
            h.insert("x-synth-n-tles", HeaderValue::from(res.n_tles as u64));
            resp
        }
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ── ⑧ SSA-RAG 知識問答（ssa_rag_client.SSARAGClient 的轉送）───────────────────

const RAG_DEFAULT: &str = "http://127.0.0.1:8000";

/// 只允許本機服務或環境變數 SSA_RAG_URL 指定的網址（避免被當成任意轉送代理）
fn rag_base(req: Option<&str>) -> Result<String, String> {
    let env = std::env::var("SSA_RAG_URL").ok().map(|s| s.trim_end_matches('/').to_string());
    let want = req.map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty())
        .or_else(|| env.clone()).unwrap_or_else(|| RAG_DEFAULT.to_string());
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter()
        .any(|p| want == *p || want.starts_with(&format!("{p}:")) || want.starts_with(&format!("{p}/")));
    if local || env.as_deref() == Some(want.as_str()) { Ok(want) } else {
        Err("只允許本機 SSA-RAG 服務（127.0.0.1／localhost）或環境變數 SSA_RAG_URL 指定的網址".into())
    }
}

fn rag_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build().expect("reqwest"))
}

fn rag_auth(b: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    match std::env::var("SSA_RAG_TOKEN") { Ok(t) if !t.is_empty() => b.bearer_auth(t), _ => b }
}

/// url＝"local"，或留空且有內建索引 → 內建 RAG（rag_local）；否則轉送 SSA-RAG 服務
fn use_local(url: Option<&str>) -> bool {
    match url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(u) => u.eq_ignore_ascii_case("local"),
        None => super::rag_local::available(),
    }
}

async fn rag_health(Query(q): Query<HashMap<String, String>>) -> Response {
    if use_local(q.get("url").map(String::as_str)) { return Json(super::rag_local::health().await).into_response(); }
    let base = match rag_base(q.get("url").map(String::as_str)) { Ok(b) => b, Err(e) => return bad(StatusCode::BAD_REQUEST, e) };
    let ok = match rag_auth(rag_client().get(format!("{base}/health")).timeout(std::time::Duration::from_secs(5))).send().await {
        Ok(r) if r.status().is_success() => r.text().await.ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.get("status").cloned()) == Some(json!("ok")),
        _ => false,
    };
    Json(json!({"ok": ok, "url": base, "engine": "proxy",
        "topics": ["sda", "cdm", "cola", "tle", "orbit", "od", "debris", "space_weather", "maneuver", "constellation", "general"]})).into_response()
}

async fn rag_ask(Json(body): Json<Value>) -> Response {
    let Some(question) = body.get("question").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
        return bad(StatusCode::BAD_REQUEST, "question 必填");
    };
    if question.chars().count() > 4000 { return bad(StatusCode::BAD_REQUEST, "問題最長 4000 字"); }
    if use_local(body.get("url").and_then(Value::as_str)) {
        let topic = body.get("topic").and_then(Value::as_str).filter(|s| !s.is_empty());
        let explain = body.get("mode").and_then(Value::as_str) == Some("explain");
        return match super::rag_local::ask_mode(question, topic, explain).await {
            Ok(v) => Json(v).into_response(),
            Err(e) => bad(StatusCode::BAD_GATEWAY, format!("內建 RAG：{e:#}")),
        };
    }
    let base = match rag_base(body.get("url").and_then(Value::as_str)) { Ok(b) => b, Err(e) => return bad(StatusCode::BAD_REQUEST, e) };
    let mut payload = json!({"question": question, "client_id": "satdashboard_maneuver"});
    if let Some(t) = body.get("topic").and_then(Value::as_str).filter(|s| !s.is_empty()) { payload["topic"] = json!(t); }
    match rag_auth(rag_client().post(format!("{base}/ask")).header(header::CONTENT_TYPE, "application/json").body(payload.to_string())).send().await {
        Ok(r) if r.status().is_success() => match r.text().await.map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())) {
            Ok(v) => Json(json!({"answer": v.get("answer"), "confidence": v.get("confidence"),
                                 "sources": v.get("sources").cloned().unwrap_or(json!([]))})).into_response(),
            Err(e) => bad(StatusCode::BAD_GATEWAY, e.to_string()),
        },
        Ok(r) => bad(StatusCode::BAD_GATEWAY, format!("SSA-RAG 回應 {}", r.status())),
        Err(e) => bad(StatusCode::BAD_GATEWAY, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::rag_base;

    #[test]
    fn rag_base_only_local() {
        assert_eq!(rag_base(Some("http://127.0.0.1:8000/")).unwrap(), "http://127.0.0.1:8000");
        assert!(rag_base(Some("http://localhost:9000")).is_ok());
        assert!(rag_base(Some("http://127.0.0.1.evil.com")).is_err());
        assert!(rag_base(Some("https://example.com")).is_err());
    }
}

// ── App 對話信箱（↔ SSA-RAG Server；app_dialogue_client.py 的移植）──────────────────
// 純 JSONL 信箱，雙方各自 append 與輪詢；不碰 RAG 管線。路徑：SSA_RAG_DIALOGUE_LOG，預設同 Python 版。
// 記錄：{"timestamp": ISO-8601 UTC, "sender": "client"|"server", "message": str}；"#Over#" 結束、"#Echo#" 為送達確認。
// 公開網站模式由 public.rs 封鎖（單機版專用）。

fn dialogue_path() -> PathBuf {
    std::env::var("SSA_RAG_DIALOGUE_LOG").map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"F:\GitHub\SSA-RAG\logs\app_dialogue.jsonl"))
}

/// 讀全部記錄（損壞行跳過，同 DialogueClient.read_all）
fn dialogue_records(p: &std::path::Path) -> Vec<Value> {
    let Ok(text) = std::fs::read(p) else { return Vec::new() };
    String::from_utf8_lossy(&text).lines()
        .map(|l| l.trim().trim_matches('\0'))
        .filter(|l| !l.is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v.is_object())
        .collect()
}

async fn dialogue_read(Query(q): Query<HashMap<String, String>>) -> Response {
    let n: usize = q.get("n").and_then(|s| s.parse().ok()).unwrap_or(12).clamp(1, 200);
    let p = dialogue_path();
    let recs = dialogue_records(&p);
    let total = recs.len();
    let last: Vec<Value> = recs.into_iter().skip(total.saturating_sub(n)).collect();
    Json(json!({"path": p.display().to_string(), "exists": p.is_file(), "total": total, "records": last})).into_response()
}

async fn dialogue_send(Json(body): Json<Value>) -> Response {
    let msg = body["message"].as_str().unwrap_or("").trim().to_string();
    if msg.is_empty() { return bad(StatusCode::BAD_REQUEST, "message 必填"); }
    if msg.chars().count() > 2000 { return bad(StatusCode::BAD_REQUEST, "訊息最長 2000 字"); }
    let p = dialogue_path();
    let rec = json!({
        "timestamp": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, false),
        "sender": "client", "message": msg,
    });
    let r = (|| -> std::io::Result<()> {
        use std::io::Write;
        if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p)?;
        writeln!(f, "{}", serde_json::to_string(&rec).unwrap_or_default())
    })();
    match r {
        Ok(()) => Json(json!({"ok": true, "record": rec})).into_response(),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, format!("寫入信箱失敗（{}）：{e}", p.display())),
    }
}

#[cfg(test)]
mod dialogue_tests {
    use super::*;

    #[test]
    fn records_skip_corrupt_lines() {
        let d = std::env::temp_dir().join(format!("dlg_test_{}.jsonl", std::process::id()));
        std::fs::write(&d, "{\"timestamp\":\"t\",\"sender\":\"server\",\"message\":\"#Echo#\"}\n{broken\n\n[1]\n{\"sender\":\"client\",\"message\":\"hi\"}\n").unwrap();
        let r = dialogue_records(&d);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1]["message"], "hi");
        let _ = std::fs::remove_file(&d);
    }
}
