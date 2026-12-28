//! `/maneuver` 機動偵測工具頁與 `/api/maneuver/*`（maneuver_app_2026December.py 工具模式的移植）。
//!
//! - `/api/maneuver/search?q=`：NORAD（純數字）／萬用字元（`*?`）／名稱子字串搜尋，只回有 TLE 的衛星
//! - `/api/maneuver/range?norad=`：該星 TLE 的起訖日期與筆數
//! - `/api/maneuver/report?norad&d0&d1[&門檻參數]`：完整報表（report::to_json）＋圖表序列
//!
//! F10.7 與 Ap 資料：資料目錄 config\ 覆寫檔 → 往上層找 f107_cache.csv／space_weather_ap.csv → 內嵌副本。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{Duration, NaiveDate};
use serde_json::{json, Value};

use super::drag::SpaceWeather;
use super::report::{build_report, to_json, Context, Report};
use super::rules::{Params, StrategyResult};
use super::tle::{load_tle, utc_date, Tle, F107};
use super::trees::{HistGb, LightGbm};
use crate::index::open_ro;
use crate::orbit_history::page;
use crate::state::AppState;

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/maneuver", get(|| async { page("ext/maneuver.html") }))
        .route("/maneuver/plotly.js", get(plotly))
        .route("/api/maneuver/search", get(search))
        .route("/api/maneuver/range", get(range))
        .route("/api/maneuver/report", get(report))
        .route("/api/maneuver/l1", get(l1))
        .route("/api/maneuver/supgp", get(supgp))
        .route("/api/maneuver/unified", get(unified))
        .route("/api/maneuver/export", get(pdf))
        .route("/api/maneuver/pdf", get(pdf))
        .merge(super::tools_api::routes())
}

/// Plotly（plotly.js 3.x 完整版，預先 gzip 內嵌；瀏覽器皆支援 gzip）
async fn plotly() -> Response {
    match crate::assets::get("static/vendor/plotly/plotly.min.js.gz") {
        Some(b) => {
            let mut r = crate::assets::bytes_response(b, "application/javascript; charset=utf-8", 86400 * 7);
            r.headers_mut().insert(axum::http::header::CONTENT_ENCODING, axum::http::HeaderValue::from_static("gzip"));
            r.into_response()
        }
        None => bad(StatusCode::NOT_FOUND, "plotly 未內嵌"),
    }
}

// ── 共用資源 ────────────────────────────────────────────────────────────────

pub struct Engine {
    pub f107: F107,
    pub sw: SpaceWeather,
    pub fusion: Option<(HistGb, f64)>,
    pub ml: Option<(LightGbm, f64)>,
    pub model2: Option<super::model2::Model2>,
    pub forecast: Option<(LightGbm, f64)>,
    pub f107_src: String,
    pub sw_src: String,
}

const F107_EMBED: &str = include_str!("../../config/maneuver/f107_cache.csv");
const SW_EMBED: &str = include_str!("../../config/maneuver/space_weather_ap.csv");

/// 依序找外部 CSV：資料目錄 config\ → 目前目錄與執行檔目錄的每一層上層
pub(super) fn find_csv(home_cfg: Option<&Path>, name: &str) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(h) = home_cfg { c.push(h.join(name)); }
    if let Ok(cwd) = std::env::current_dir() {
        let mut cur = Some(cwd.as_path());
        while let Some(d) = cur { c.push(d.join(name)); cur = d.parent(); }
    }
    if let Some(exe) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        let mut cur = Some(exe.as_path());
        while let Some(d) = cur { c.push(d.join(name)); cur = d.parent(); }
    }
    c.into_iter().find(|p| p.is_file())
}

fn load_text(home_cfg: Option<&Path>, name: &str, embed: &'static str) -> (String, String) {
    if let Some(p) = find_csv(home_cfg, name) {
        if let Ok(t) = std::fs::read_to_string(&p) {
            return (t, p.display().to_string());
        }
    }
    (embed.to_string(), "embedded".into())
}

pub fn engine(home_cfg: Option<&Path>) -> &'static Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| {
        let (ft, fs) = load_text(home_cfg, "f107_cache.csv", F107_EMBED);
        let (st, ss) = load_text(home_cfg, "space_weather_ap.csv", SW_EMBED);
        let fusion = super::l3::fusion_model().map_err(|e| tracing::warn!("融合評分器載入失敗：{e}")).ok();
        let ml = super::l3::ml_model().map_err(|e| tracing::warn!("ML 模型載入失敗：{e}")).ok();
        let model2 = super::model2::model2_model().map_err(|e| tracing::warn!("Model 2 載入失敗：{e}")).ok();
        let forecast = super::forecast::forecast_model().map_err(|e| tracing::warn!("ML 預測模型載入失敗：{e}")).ok();
        Engine { f107: F107::from_csv(&ft), sw: SpaceWeather::from_csv(&st), fusion, ml, model2, forecast, f107_src: fs, sw_src: ss }
    })
}

pub(super) fn bad(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({"error": msg.into()}))).into_response()
}

/// 資料庫：HF_DATASET_REPO（遠端 Parquet stub，hf_remote.rs）→ MANEUVER_DB → 往上層找完整版 space_db.duckdb（TLE 歷史較長）→ 一般 resolve_db（slim）。
/// 完整版被其他程式鎖住、打不開時退回下一個。
fn db_candidates(st: &AppState) -> Vec<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(p) = super::hf_remote::stub(&st.cfg.home) { c.push(p); }
    if let Some(p) = std::env::var_os("MANEUVER_DB").map(PathBuf::from).filter(|p| p.is_file()) { c.push(p); }
    if let Some(p) = find_csv(None, "space_db.duckdb") { c.push(p); }
    if let Some(p) = st.cfg.resolve_db() { c.push(p); }
    c.dedup();
    c
}

pub(super) fn open_db(st: &AppState) -> anyhow::Result<(duckdb::Connection, PathBuf)> {
    let mut last = anyhow::anyhow!("找不到資料庫");
    for p in db_candidates(st) {
        match open_ro(&p) {
            Ok(con) if super::hf_remote::is_stub(&p) => {
                // 遠端 VIEW 需要 httpfs（建 stub 時已 INSTALL；read-only 連線明確 LOAD，不依賴自動載入）
                match con.execute_batch("LOAD httpfs;") {
                    Ok(()) if has_table(&con, "raw_tle_archive") => return Ok((con, p)),
                    Ok(()) => last = anyhow::anyhow!("{} 無 raw_tle_archive", p.display()),
                    Err(e) => last = anyhow::anyhow!("載入 httpfs 失敗：{e}"),
                }
            }
            Ok(con) if has_table(&con, "raw_tle_archive") => return Ok((con, p)),
            Ok(_) => last = anyhow::anyhow!("{} 無 raw_tle_archive", p.display()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// 有 TLE 的 NORAD 集合（每個 DB 路徑快取一次）
fn tle_norads(con: &duckdb::Connection, db: &Path) -> anyhow::Result<Arc<HashSet<u32>>> {
    static C: OnceLock<Mutex<HashMap<PathBuf, Arc<HashSet<u32>>>>> = OnceLock::new();
    let m = C.get_or_init(Default::default);
    if let Some(s) = m.lock().unwrap().get(db) { return Ok(s.clone()); }
    // HF 遠端：讀預先彙整的 catalog（避免對遠端全表 DISTINCT）
    let sql = if super::hf_remote::is_stub(db) { "SELECT norad_id FROM catalog" } else { "SELECT DISTINCT norad_id FROM raw_tle_archive" };
    let mut stmt = con.prepare(sql)?;
    let s: HashSet<u32> = stmt.query_map([], |r| r.get::<_, i64>(0))?.filter_map(Result::ok).map(|v| v as u32).collect();
    let s = Arc::new(s);
    m.lock().unwrap().insert(db.to_path_buf(), s.clone());
    Ok(s)
}

fn has_table(con: &duckdb::Connection, t: &str) -> bool {
    con.query_row("SELECT count(*) FROM information_schema.tables WHERE table_name = ?", [t], |r| r.get::<_, i64>(0))
        .map(|n| n > 0).unwrap_or(false)
}

fn clean_name(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s.strip_prefix("0 ").unwrap_or(s).trim();
    (!s.is_empty() && !s.eq_ignore_ascii_case("TBA") && !s.eq_ignore_ascii_case("nan")).then(|| s.to_string())
}

/// satellite_name：sat_n2yo_metadata.name_en → satcat.name（去掉開頭的 "0 "）
pub fn satellite_name(con: &duckdb::Connection, norad: u32) -> Option<String> {
    for (t, col) in [("sat_n2yo_metadata", "name_en"), ("satcat", "name")] {
        if !has_table(con, t) { continue; }
        let sql = format!("SELECT {col} FROM {t} WHERE norad_id = ? AND {col} IS NOT NULL LIMIT 1");
        if let Ok(n) = con.query_row(&sql, [norad as i64], |r| r.get::<_, String>(0)) {
            if let Some(n) = clean_name(&n) { return Some(n); }
        }
    }
    None
}

/// 名稱表（sat_n2yo_metadata 優先，satcat 補）
fn name_rows(con: &duckdb::Connection, pattern: &str) -> anyhow::Result<Vec<(u32, String)>> {
    let mut parts = Vec::new();
    if has_table(con, "sat_n2yo_metadata") { parts.push("SELECT norad_id, name_en AS name, 0 AS pri FROM sat_n2yo_metadata"); }
    if has_table(con, "satcat") { parts.push("SELECT norad_id, name, 1 AS pri FROM satcat"); }
    if parts.is_empty() { return Ok(Vec::new()); }
    let sql = format!(
        "SELECT norad_id, arg_min(name, pri) FROM ({}) WHERE name IS NOT NULL AND name ILIKE ? ESCAPE '\\'
         GROUP BY norad_id ORDER BY norad_id",
        parts.join(" UNION ALL "));
    let mut stmt = con.prepare(&sql)?;
    let rows = stmt.query_map([pattern], |r| Ok((r.get::<_, i64>(0)? as u32, r.get::<_, String>(1)?)))?;
    Ok(rows.filter_map(Result::ok).filter_map(|(n, s)| clean_name(&s).map(|s| (n, s))).collect())
}

fn like_escape(s: &str) -> String {
    s.chars().flat_map(|c| match c { '%' | '_' | '\\' => vec!['\\', c], _ => vec![c] }).collect()
}

/// resolve_query：純數字＝NORAD；含 `*?`＝萬用字元；其餘為名稱子字串（不分大小寫）
pub fn resolve_query(con: &duckdb::Connection, db: &Path, q: &str, limit: usize) -> anyhow::Result<Vec<(u32, Option<String>)>> {
    let q = q.trim();
    if q.is_empty() { return Ok(Vec::new()); }
    let have = tle_norads(con, db)?;
    if q.chars().all(|c| c.is_ascii_digit()) {
        let n: u32 = q.parse().unwrap_or(0);
        return Ok(if have.contains(&n) { vec![(n, satellite_name(con, n))] } else { Vec::new() });
    }
    let pat = if q.contains('*') || q.contains('?') {
        like_escape(q).replace('*', "%").replace('?', "_")
    } else {
        format!("%{}%", like_escape(q))
    };
    Ok(name_rows(con, &pat)?.into_iter().filter(|(n, _)| have.contains(n)).take(limit).map(|(n, s)| (n, Some(s))).collect())
}

// ── 端點 ────────────────────────────────────────────────────────────────────

async fn search(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let text = q.get("q").cloned().unwrap_or_default();
    let limit = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(50usize).clamp(1, 500);
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<(u32, Option<String>)>> {
        let (con, db) = open_db(&st)?;
        resolve_query(&con, &db, &text, limit)
    }).await;
    match r {
        Ok(Ok(v)) => Json(json!({"results": v.iter().map(|(n, s)| json!({"norad": n, "name": s})).collect::<Vec<_>>()})).into_response(),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) fn parse_norad(q: &HashMap<String, String>) -> Option<u32> {
    q.get("norad").and_then(|v| v.trim().parse::<u32>().ok())
}

async fn range(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (con, _) = open_db(&st)?;
        let (n, lo, hi) = con.query_row(
            "SELECT count(*), CAST(CAST(min(epoch_utc) AS DATE) AS VARCHAR), CAST(CAST(max(epoch_utc) AS DATE) AS VARCHAR)
             FROM raw_tle_archive WHERE norad_id = ?",
            [norad as i64], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)))?;
        Ok(json!({"norad": norad, "name": satellite_name(&con, norad), "n": n, "first": lo, "last": hi}))
    }).await;
    match r {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// 側欄互動門檻 → Params（未給的鍵用模組預設）
pub fn params_from_query(q: &HashMap<String, String>) -> Params {
    let mut p = Params::default();
    let g = |k: &str| q.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    if let Some(v) = g("p2_vertex") { p.p2.vertex = v; }
    if let Some(v) = g("p2_floor") { p.p2.floor = v; }
    if let Some(v) = g("p2_refy") { p.p2.ref_y = v; }
    if let Some(v) = g("p5_vertex") { p.p5.vertex = v; }
    if let Some(v) = g("p5_refy") { p.p5.ref_y = v; }
    if let Some(v) = g("p5_max") { p.p5_max = v; }
    if let Some(v) = g("p6_53deg") { p.p6.deg53 = v; }
    if let Some(v) = g("p6_sso") { p.p6.sso = v; }
    if let Some(v) = g("p6_mid") { p.p6.mid_inc = v; }
    if let Some(v) = g("p6_other") { p.p6.other = v; }
    if let Some(v) = g("hi_alt_km") { p.hi_alt_km = v; }
    if let Some(v) = g("hi_alt_thr_m") { p.hi_alt_thr = v / 1000.0; }
    if let Some(v) = g("thr_di") { p.thr_di = v; }
    if let Some(v) = g("thr_de") { p.thr_de = v; }
    p
}

pub fn params_json(p: &Params) -> Value {
    json!({
        "p2_vertex": p.p2.vertex, "p2_floor": p.p2.floor, "p2_refx": p.p2.ref_x, "p2_refy": p.p2.ref_y,
        "p5_vertex": p.p5.vertex, "p5_floor": p.p5.floor, "p5_refx": p.p5.ref_x, "p5_refy": p.p5.ref_y, "p5_max": p.p5_max,
        "p6_53deg": p.p6.deg53, "p6_sso": p.p6.sso, "p6_mid": p.p6.mid_inc, "p6_other": p.p6.other,
        "hi_alt_km": p.hi_alt_km, "hi_alt_thr_m": p.hi_alt_thr * 1000.0, "thr_di": p.thr_di, "thr_de": p.thr_de,
    })
}

pub(super) fn ms(ns: i64) -> i64 { ns.div_euclid(1_000_000) }

/// 非有限值 → null（JSON 不能放 NaN）
pub(super) fn fv(v: &[f64]) -> Value { Value::Array(v.iter().map(|x| if x.is_finite() { json!(x) } else { Value::Null }).collect()) }

/// L1 轉換序列＋各策略旗標（P1–P6 表、有效門檻曲線、D／E 節）
pub fn tr_json(l1: &super::rules::L1) -> Value {
    let tr = &l1.tr;
    let res = &l1.res;
    let mut flags = serde_json::Map::new();
    for k in StrategyResult::KEYS {
        if let Some(v) = res.by_key(k) { flags.insert(k.to_string(), json!(v)); }
    }
    flags.insert("combined".into(), json!(res.combined));
    let c = |f: fn(&super::rules::Transition) -> f64| fv(&tr.iter().map(f).collect::<Vec<_>>());
    json!({
        "t": tr.iter().map(|x| ms(x.epoch_ns)).collect::<Vec<_>>(),
        "alt_km": c(|x| x.alt_km), "sma_km": c(|x| x.sma_km), "inc_deg": c(|x| x.inc_deg),
        "da_km": c(|x| x.da_km), "di_deg": c(|x| x.di_deg), "de": c(|x| x.de),
        "draan_res_deg": c(|x| x.draan_res_deg), "dt_h": c(|x| x.dt_h), "f107": c(|x| x.f107),
        "thr_da": fv(&res.thr_da), "flags": flags,
        "orbit_class": l1.orbit_class, "inc_family": l1.inc_family,
        "fam": res.fam, "p6_mult": res.p6_mult, "median_mult": res.median_mult,
    })
}

/// 圖表用序列（時間一律為 Unix 毫秒）
pub fn series_json(r: &Report) -> Value {
    let df = &r.df;
    let col = |f: fn(&Tle) -> f64| fv(&df.iter().map(f).collect::<Vec<_>>());
    let tle = json!({
        "t": df.iter().map(|t| ms(t.epoch_ns)).collect::<Vec<_>>(),
        "sma_km": col(|t| t.sma_km), "inc_deg": col(|t| t.inc_deg), "ecc": col(|t| t.ecc),
        "raan_deg": col(|t| t.raan_deg), "argp_deg": col(|t| t.argp_deg), "bstar": col(|t| t.bstar),
    });
    let trj = tr_json(&r.l1);
    let mut l2 = serde_json::Map::new();
    for k in super::stats::L2::KEYS {
        if let Some(d) = r.l2.get(k) {
            l2.insert(k.to_string(), json!({"scores": fv(&d.scores), "events": d.events}));
        }
    }
    let drag = r.drag.as_ref().map(|d| json!({
        "t": d.epoch_ns.iter().map(|&x| ms(x)).collect::<Vec<_>>(), "da_km": fv(&d.da_km), "resid": fv(&d.resid), "reentry": d.reentry,
    }));
    let fusion = r.fusion.as_ref().map(|f| json!({
        "t": f.epoch_ns.iter().map(|&x| ms(x)).collect::<Vec<_>>(), "score": fv(&f.fusion), "thr": f.thr,
    }));
    let ml = r.ml.as_ref().map(|m| json!({
        "t": m.series.epoch_ns.iter().map(|&x| ms(x)).collect::<Vec<_>>(), "flag": m.series.flag,
        "prob": fv(&m.prob), "da_km": fv(&m.da_km), "p2_thr": fv(&m.p2_thr), "drag_resid_da": fv(&m.drag_resid_da), "thr": m.thr,
    }));
    json!({"tle": tle, "tr": trj, "l2": l2, "drag": drag, "fusion": fusion, "ml": ml})
}

/// 報表表格與固定文字（tables.rs，與 Python 報表逐字相同；表格為 [欄名, 列]）
pub fn tables_json(r: &Report) -> Value {
    use super::tables as tb;
    let (items, n_rest) = tb::focus_items(r);
    let (main, over) = tb::focus_split(&items, tb::P2_MAIN_MAX);
    json!({
        "kpis": tb::kpi_tiles(r),
        "sentences": tb::summary_sentences(r, "B 節"),
        "focus": tb::focus_table(&main, false, None, false),
        "focus_n": items.len(), "focus_rest": n_rest,
        "focus_over": over.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
        "events": tb::event_table(&r.events, false, false),
        "events_full": tb::event_table(&r.events, true, false),
        "assessment": tb::assessment_table(&r.events),
        "segments": tb::segment_table(&r.segments, false),
        "station_keeping": tb::station_keeping_table(&r.station_keeping, false),
        "catalog": tb::catalog_review_table(&r.events, false),
        "low_conf": tb::low_conf_table(r, false),
        "alt_summary": if r.alt_history.is_some() { json!(tb::altitude_summary(r)) } else { Value::Null },
        "alt_note": if r.alt_history.is_some() { json!(tb::alt_history_note(r)) } else { Value::Null },
        "method_text": tb::build_method_text(r, env!("CARGO_PKG_VERSION")),
    })
}

type ReportCache = Mutex<Vec<(String, Instant, Arc<Value>)>>;

fn report_cache() -> &'static ReportCache {
    static C: OnceLock<ReportCache> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// 計算報表（給 API 與 PDF 共用）。d0/d1 為 None 時以最後一筆 TLE 往前 30 天。
pub fn compute(st: &AppState, norad: u32, d0: Option<NaiveDate>, d1: Option<NaiveDate>, params: Params,
               sat_info: Option<Value>)
               -> anyhow::Result<Result<(Report, Value), String>> {
    let (con, db) = open_db(st)?;
    let rows = load_tle(&con, norad)?;
    if rows.is_empty() { return Ok(Err(format!("NORAD {norad} 查無 TLE 資料"))); }
    let last = utc_date(rows.last().unwrap().epoch_ns);
    let d1 = d1.unwrap_or(last);
    let d0 = d0.unwrap_or(d1 - Duration::days(30));
    if d0 > d1 { return Ok(Err("起日需早於迄日".into())); }
    // 本地編目查不到名稱時以外部基本資料（N2YO／KeepTrack）名稱補上（同 Python build_report_data）
    let name = satellite_name(&con, norad).or_else(|| sat_info.as_ref().and_then(super::sat_info::name_of));
    let home_cfg = st.cfg.override_file("");
    let e = engine(Some(&home_cfg));
    let ctx = Context {
        f107: &e.f107, sw: &e.sw,
        fusion: e.fusion.as_ref().map(|(m, t)| (m, *t)),
        ml: e.ml.as_ref().map(|(m, t)| (m, *t)),
        params,
    };
    match build_report(norad, name, &rows, d0, d1, &ctx) {
        Ok(mut r) => {
            r.sat_info = sat_info;
            let raw = super::tle::window(&rows, d0, d1);
            let m2 = e.model2.as_ref().and_then(|m| super::model2::compute_model2(&raw, &e.sw, m)).map(|m| json!({
                "t": m.epoch_ns.iter().map(|&x| ms(x)).collect::<Vec<_>>(), "z_drag": fv(&m.z_drag), "z_di": fv(&m.z_di),
                "z_de": fv(&m.z_de), "z_draan": fv(&m.z_draan), "decision": fv(&m.decision), "anomaly": m.anomaly,
            }));
            let fc = e.forecast.as_ref().and_then(|(m, _)| super::forecast::compute_forecast(&raw, &e.f107, m))
                .map(|f| json!({"t_from": ms(f.t_from_ns), "f107": f.f107, "prob": f.prob}));
            let meta = json!({
                "model2": m2, "forecast": fc,
                "first": utc_date(rows[0].epoch_ns).to_string(), "last": last.to_string(), "n_total": rows.len(),
                "f107_src": e.f107_src, "sw_src": e.sw_src,
                "fusion_model": e.fusion.is_some(), "ml_model": e.ml.is_some(),
                "db": db.file_name().map(|f| f.to_string_lossy().to_string()),
                "public": st.cfg.public, "sat_info_online": !st.cfg.public && super::sat_info::online_enabled(),
            });
            Ok(Ok((r, meta)))
        }
        Err(err) => Ok(Err(err.to_string())),
    }
}

async fn report(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let pd = |k: &str| q.get(k).filter(|s| !s.is_empty()).map(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d"));
    let d0 = match pd("d0") { Some(Ok(d)) => Some(d), Some(Err(_)) => return bad(StatusCode::BAD_REQUEST, "d0 需為 YYYY-MM-DD"), None => None };
    let d1 = match pd("d1") { Some(Ok(d)) => Some(d), Some(Err(_)) => return bad(StatusCode::BAD_REQUEST, "d1 需為 YYYY-MM-DD"), None => None };
    if let (Some(a), Some(b)) = (d0, d1) {
        if (b - a).num_days() > 3660 { return bad(StatusCode::BAD_REQUEST, "區間最長 10 年"); }
    }
    // 報表（結果摘要、A–C、F 節與 PDF）固定用預設門檻；互動門檻走 /api/maneuver/l1
    let params = Params::default();
    let key = format!("{norad}|{d0:?}|{d1:?}");
    {
        let c = report_cache().lock().unwrap();
        if let Some((_, _, v)) = c.iter().find(|(k, t, _)| *k == key && t.elapsed().as_secs() < 600) {
            return Json(v.as_ref().clone()).into_response();
        }
    }
    // 同時最多 2 份報表在算（公開站避免被大量請求拖垮）
    static SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    let _permit = match SEM.get_or_init(|| tokio::sync::Semaphore::new(2)).acquire().await {
        Ok(p) => p,
        Err(_) => return bad(StatusCode::SERVICE_UNAVAILABLE, "忙碌中"),
    };
    let t0 = Instant::now();
    let info = super::sat_info::get(st.cfg.public, norad).await;
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Result<Value, String>> {
        Ok(compute(&st, norad, d0, d1, params, info)?.map(|(rep, meta)| {
            let mut meta = meta;
            meta["params"] = params_json(&params);
            meta["defaults"] = params_json(&Params::default());
            json!({"report": to_json(&rep), "series": series_json(&rep), "tables": tables_json(&rep), "meta": meta})
        }))
    }).await;
    match r {
        Ok(Ok(Ok(mut v))) => {
            v["meta"]["elapsed_ms"] = json!(t0.elapsed().as_millis() as u64);
            let v = Arc::new(v);
            let mut c = report_cache().lock().unwrap();
            c.retain(|(k, t, _)| *k != key && t.elapsed().as_secs() < 600);
            if c.len() >= 16 { c.remove(0); }
            c.push((key, Instant::now(), v.clone()));
            Json(v.as_ref().clone()).into_response()
        }
        Ok(Ok(Err(msg))) => bad(StatusCode::NOT_FOUND, msg),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// 報表匯出：`/api/maneuver/export?norad&d0&d1&fmt=F1|F2|CSV|MD`（`/api/maneuver/pdf` 同義）。
/// 預設門檻，與結果摘要一致；CSV／Markdown 與 PDF 同一份計算。
async fn pdf(State(st): State<Arc<AppState>>, headers: axum::http::HeaderMap,
             Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let pd = |k: &str| q.get(k).filter(|s| !s.is_empty()).map(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d"));
    let d0 = match pd("d0") { Some(Ok(d)) => Some(d), Some(Err(_)) => return bad(StatusCode::BAD_REQUEST, "d0 需為 YYYY-MM-DD"), None => None };
    let d1 = match pd("d1") { Some(Ok(d)) => Some(d), Some(Err(_)) => return bad(StatusCode::BAD_REQUEST, "d1 需為 YYYY-MM-DD"), None => None };
    if let (Some(a), Some(b)) = (d0, d1) {
        if (b - a).num_days() > 3660 { return bad(StatusCode::BAD_REQUEST, "區間最長 10 年"); }
    }
    let fmt = match q.get("fmt").map(|s| s.to_ascii_uppercase()).as_deref() {
        None | Some("F2") => "F2", Some("F1") => "F1", Some("CSV") => "CSV", Some("MD") => "MD",
        _ => return bad(StatusCode::BAD_REQUEST, "fmt 需為 F1、F2、CSV 或 MD"),
    };
    // 重新產生本報表的連結（QR）：依請求的 Host／X-Forwarded-Proto 組出頁面深連結
    let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let host = h("x-forwarded-host").or_else(|| h("host"));
    let proto = h("x-forwarded-proto").unwrap_or_else(|| "http".into());
    static SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    let _permit = match SEM.get_or_init(|| tokio::sync::Semaphore::new(2)).acquire().await {
        Ok(p) => p,
        Err(_) => return bad(StatusCode::SERVICE_UNAVAILABLE, "忙碌中"),
    };
    let info = super::sat_info::get(st.cfg.public, norad).await;
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Result<(Vec<u8>, String, &'static str), String>> {
        let (rep, _) = match compute(&st, norad, d0, d1, Params::default(), info)? { Ok(x) => x, Err(m) => return Ok(Err(m)) };
        let ver = env!("CARGO_PKG_VERSION");
        let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let base = format!("maneuver_report_{norad}_{}_{}", rep.d0.format("%Y%m%d"), rep.d1.format("%Y%m%d"));
        Ok(Ok(match fmt {
            "CSV" => (super::tables::report_csv(&rep, ver).into_bytes(), format!("{base}.csv"), "text/csv; charset=utf-8"),
            "MD" => (super::tables::report_markdown(&rep, ver, &now).into_bytes(), format!("{base}.md"), "text/markdown; charset=utf-8"),
            _ => {
                let url = host.map(|hst| format!("{proto}://{hst}/maneuver?norad={norad}&d0={}&d1={}&report={fmt}", rep.d0, rep.d1));
                (super::pdf::render_pdf(&rep, fmt, url.as_deref(), &now, ver)?, format!("{base}_{fmt}.pdf"), "application/pdf")
            }
        }))
    }).await;
    match r {
        Ok(Ok(Ok((bytes, fname, ctype)))) => {
            let mut resp = bytes.into_response();
            let hd = resp.headers_mut();
            hd.insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static(ctype));
            if let Ok(v) = axum::http::HeaderValue::from_str(&format!("attachment; filename=\"{fname}\"")) {
                hd.insert(axum::http::header::CONTENT_DISPOSITION, v);
            }
            resp
        }
        Ok(Ok(Err(msg))) => bad(StatusCode::NOT_FOUND, msg),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// 互動門檻重算 L1（只影響 P1–P6 表與 D、E 節）
async fn l1(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let pd = |k: &str| q.get(k).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let (Some(d0), Some(d1)) = (pd("d0"), pd("d1")) else { return bad(StatusCode::BAD_REQUEST, "d0、d1 必填（YYYY-MM-DD）") };
    let params = params_from_query(&q);
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Result<Value, String>> {
        let (con, _) = open_db(&st)?;
        let rows = load_tle(&con, norad)?;
        let df = super::tle::dedup_near(&super::tle::window(&rows, d0, d1));
        if df.len() < 3 { return Ok(Err(format!("TLE 筆數不足（{} 筆）", df.len()))); }
        let home_cfg = st.cfg.override_file("");
        let e = engine(Some(&home_cfg));
        let l1 = super::rules::compute_l1(&df, &e.f107, &params);
        Ok(Ok(json!({"tr": tr_json(&l1), "params": params_json(&params)})))
    }).await;
    match r {
        Ok(Ok(Ok(v))) => Json(v).into_response(),
        Ok(Ok(Err(m))) => bad(StatusCode::NOT_FOUND, m),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// 統一偵測摘要（orbit_anomaly_detector.detect：全歷史、依軌域與領域路由）；每顆快取 10 分鐘
async fn unified(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    static C: OnceLock<Mutex<HashMap<u32, (Instant, Value)>>> = OnceLock::new();
    let cache = C.get_or_init(Default::default);
    if let Some((t, v)) = cache.lock().unwrap().get(&norad) {
        if t.elapsed().as_secs() < 600 { return Json(v.clone()).into_response(); }
    }
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (con, _) = open_db(&st)?;
        let rows = load_tle(&con, norad)?;
        let name = satellite_name(&con, norad).unwrap_or_default();
        let home_cfg = st.cfg.override_file("");
        let e = engine(Some(&home_cfg));
        let hist = super::routing::prepare_history(&rows);
        let m2 = e.model2.as_ref().and_then(|m| super::model2::count_anomalies(&hist, &e.sw, m));
        let s = super::routing::detect(norad, &name, &rows, &e.sw, e.fusion.as_ref().map(|(m, t)| (m, *t)), m2);
        let mut v = serde_json::to_value(&s)?;
        if let Some(p) = v.get("routed_primary").and_then(Value::as_str).map(|p| super::routing::primary_short(p).to_string()) {
            v["primary_short"] = json!(p);
        }
        Ok(v)
    }).await;
    match r {
        Ok(Ok(v)) => { cache.lock().unwrap().insert(norad, (Instant::now(), v.clone())); Json(v).into_response() }
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// P7：單顆衛星的 SupGP 參考事件與 TLE L1 比對（無 supgp_history.duckdb 時回 available=false）
async fn supgp(State(st): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(norad) = parse_norad(&q) else { return bad(StatusCode::BAD_REQUEST, "norad 參數必填且需為整數") };
    let pd = |k: &str| q.get(k).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let (Some(d0), Some(d1)) = (pd("d0"), pd("d1")) else { return bad(StatusCode::BAD_REQUEST, "d0、d1 必填（YYYY-MM-DD）") };
    let r = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let (con, db) = open_db(&st)?;
        let Some(sp) = super::supgp::find_db(Some(&db)) else { return Ok(json!({"available": false})) };
        let scon = open_ro(&sp)?;
        let fits = super::supgp::load_fits(&scon, norad)?;
        if fits.is_empty() { return Ok(json!({"available": true, "n_fits": 0})); }
        let rows = load_tle(&con, norad)?;
        let home_cfg = st.cfg.override_file("");
        let e = engine(Some(&home_cfg));
        let mut v = super::supgp::sat_json(&fits, &super::tle::window(&rows, d0, d1), &e.f107, d0, d1);
        v["available"] = json!(true);
        v["first"] = json!(super::tle::utc_date(fits[0].epoch_ns).to_string());
        v["last"] = json!(super::tle::utc_date(fits[fits.len() - 1].epoch_ns).to_string());
        Ok(v)
    }).await;
    match r {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// `SatDashboard supgp-eval [--file starlink] [--out 目錄] [--db TLE資料庫] [--supgp supgp_history.duckdb]`
pub fn supgp_eval_cli(args: Vec<String>) -> anyhow::Result<()> {
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let file = get("--file");
    let out = PathBuf::from(get("--out").unwrap_or_else(|| ".".into()));
    let tle_db = get("--db").map(PathBuf::from).or_else(|| find_csv(None, "space_db.duckdb"))
        .ok_or_else(|| anyhow::anyhow!("找不到 space_db.duckdb，請以 --db 指定"))?;
    let sup_db = get("--supgp").map(PathBuf::from).or_else(|| super::supgp::find_db(Some(&tle_db)))
        .ok_or_else(|| anyhow::anyhow!("找不到 supgp_history.duckdb，請以 --supgp 指定"))?;
    let e = engine(None);
    println!("TLE：{}\nSupGP：{}\nF10.7：{}", tle_db.display(), sup_db.display(), e.f107_src);
    let t0 = Instant::now();
    let r = super::supgp::evaluate(&open_ro(&tle_db)?, &open_ro(&sup_db)?, &e.f107, file.as_deref())?;
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let md = super::supgp::eval_markdown(&r, &now);
    std::fs::create_dir_all(&out)?;
    let tag = chrono::Utc::now().format("%Y%m%d").to_string();
    let suffix = file.map(|f| format!("_{f}")).unwrap_or_default();
    std::fs::write(out.join(format!("supgp_recall{suffix}_{tag}.md")), &md)?;
    std::fs::write(out.join(format!("supgp_episodes{suffix}_{tag}.csv")), super::supgp::eval_csv(&r))?;
    println!("{md}\n完成（{:.1} 秒），輸出於 {}", t0.elapsed().as_secs_f64(), out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_escape_and_clean() {
        assert_eq!(like_escape("A_B%"), "A\\_B\\%");
        assert_eq!(clean_name("0 STARLINK-1"), Some("STARLINK-1".into()));
        assert_eq!(clean_name("TBA"), None);
    }

    #[test]
    fn params_roundtrip() {
        let mut q = HashMap::new();
        q.insert("p2_floor".to_string(), "0.5".to_string());
        q.insert("hi_alt_thr_m".to_string(), "150".to_string());
        let p = params_from_query(&q);
        assert_eq!(p.p2.floor, 0.5);
        assert!((p.hi_alt_thr - 0.15).abs() < 1e-12);
        assert_eq!(params_from_query(&HashMap::new()), Params::default());
    }

    #[test]
    fn embedded_space_weather_parses() {
        let f = F107::from_csv(F107_EMBED);
        assert!(!f.is_empty());
        let s = SpaceWeather::from_csv(SW_EMBED);
        let t = chrono::NaiveDate::from_ymd_opt(2024, 6, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_nanos_opt().unwrap();
        assert!(s.day(t).0.is_finite());
    }
}
