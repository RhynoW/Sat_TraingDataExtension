//! 訂單管理（單機版專屬）：拍攝訂單的建立、修改、狀態追蹤、匯入匯出，並與拍攝排程頁串接。
//!
//! - 資料檔：<資料目錄>\user_private\orders.json（{"next_seq", "orders"}；原子寫入）。
//! - 狀態：new 新建 → scheduled 已排程 → captured 已拍攝 → done 完成；cancelled 取消（任何狀態都可改回其他狀態）。
//! - 查詢免權限；新增／修改／刪除／匯入／回寫需要編輯者以上（與觀測資料相同）。
//! - 拍攝排程頁「帶入排程」由前端把未結案訂單轉成目標清單；模擬完成後 POST /api/orders/schedule 回寫預計衛星與時刻。
//! - 匯出：CSV（Excel 可直接開，UTF-8 BOM）或 JSON；匯入：JSON 陣列或 CSV（前端解析成陣列後送出），可附加或取代。

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use chrono::{FixedOffset, NaiveDate, SecondsFormat, Utc};
use once_cell::sync::OnceCell;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::assets;
use crate::auth::{atomic_write, Caller};
use crate::state::AppState;

type St = State<Arc<AppState>>;

pub const STATUSES: &[(&str, &str)] =
    &[("new", "新建"), ("scheduled", "已排程"), ("captured", "已拍攝"), ("done", "完成"), ("cancelled", "取消")];
const MAX_ORDERS: usize = 5000;
const MAX_HISTORY: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Order {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub customer: String,
    pub target: String,
    pub lat: f64,
    pub lon: f64,
    /// 截止日（台灣時間 YYYY-MM-DD），可空
    #[serde(default)]
    pub due: String,
    /// 1 最高 … 5 最低
    #[serde(default = "d_pri")]
    pub priority: u8,
    /// 雲量上限（%），可空＝依排程頁條件
    #[serde(default)]
    pub max_cloud: Option<f64>,
    /// GSD 需求（m，越小越清楚），可空
    #[serde(default)]
    pub max_gsd_m: Option<f64>,
    #[serde(default = "d_status")]
    pub status: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_by: String,
    /// 最近一次排程結果（衛星、時刻、雲量…）
    #[serde(default)]
    pub plan: Option<Value>,
    #[serde(default)]
    pub history: Vec<Value>,
}

fn d_pri() -> u8 {
    3
}
fn d_status() -> String {
    "new".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Data {
    #[serde(default)]
    next_seq: u32,
    #[serde(default)]
    orders: Vec<Order>,
}

struct Store {
    path: PathBuf,
    data: Mutex<Data>,
    broken: bool,
}

static STORE: OnceCell<Store> = OnceCell::new();

fn store(st: &AppState) -> &'static Store {
    STORE.get_or_init(|| {
        let path = st.cfg.home.join("user_private").join("orders.json");
        let exists = path.exists();
        let d = std::fs::read(&path).ok().and_then(|b| match serde_json::from_slice::<Data>(&b) {
            Ok(d) => Some(d),
            Err(e) => {
                tracing::error!("訂單資料檔格式錯誤（{}）：{e}", path.display());
                None
            }
        });
        Store { broken: exists && d.is_none(), data: Mutex::new(d.unwrap_or_default()), path }
    })
}

impl Store {
    fn save(&self, d: &Data) -> Result<(), String> {
        if self.broken {
            return Err(format!("訂單資料檔 {} 格式錯誤，為避免覆蓋已停止寫入；請先修正或移走該檔", self.path.display()));
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("建立資料夾失敗：{e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(d).map_err(|e| e.to_string())?;
        atomic_write(&self.path, &bytes).map_err(|e| format!("寫入訂單資料檔失敗：{e}"))
    }
}

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/orders", get(page))
        .route("/api/orders", get(api_list).post(api_create))
        .route("/api/orders/export", get(api_export))
        .route("/api/orders/import", post(api_import))
        .route("/api/orders/schedule", post(api_schedule))
        .route("/api/orders/{id}", put(api_update).delete(api_delete))
}

async fn page() -> Html<String> {
    let raw = assets::get("ext/orders.html").unwrap_or_default();
    Html(String::from_utf8_lossy(&raw).replace("__BUILD__", env!("CARGO_PKG_VERSION")))
}

fn jerr(s: StatusCode, m: impl Into<String>) -> Response {
    (s, Json(json!({"error": m.into()}))).into_response()
}

fn now_iso() -> String {
    Utc::now().with_timezone(&FixedOffset::east_opt(8 * 3600).expect("tz")).to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn forbid(c: &Caller) -> Option<Response> {
    (!c.can_edit()).then(|| jerr(StatusCode::FORBIDDEN, "需要編輯者以上權限（新增／修改訂單）"))
}

fn clean(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\n').take(n).collect::<String>().trim().to_string()
}

/// 驗證並正規化可編輯欄位（id、時間戳、歷史由伺服器管理）
fn normalize(o: &mut Order) -> Result<(), String> {
    o.target = clean(&o.target, 80);
    o.customer = clean(&o.customer, 80);
    o.notes = clean(&o.notes, 500);
    if o.target.is_empty() {
        return Err("目標名稱不可空白".into());
    }
    if !(-85.0..=85.0).contains(&o.lat) || !(-180.0..=180.0).contains(&o.lon) || !o.lat.is_finite() || !o.lon.is_finite() {
        return Err(format!("「{}」座標超出範圍（緯度 ±85°、經度 ±180°）", o.target));
    }
    o.due = o.due.trim().to_string();
    if !o.due.is_empty() && NaiveDate::parse_from_str(&o.due, "%Y-%m-%d").is_err() {
        return Err(format!("「{}」截止日格式應為 YYYY-MM-DD", o.target));
    }
    o.priority = o.priority.clamp(1, 5);
    o.max_cloud = o.max_cloud.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 100.0));
    o.max_gsd_m = o.max_gsd_m.filter(|v| v.is_finite() && *v > 0.0).map(|v| v.min(1000.0));
    if !STATUSES.iter().any(|s| s.0 == o.status) {
        return Err(format!("狀態「{}」不存在（可用：new、scheduled、captured、done、cancelled）", o.status));
    }
    Ok(())
}

fn push_hist(o: &mut Order, by: &str, action: String) {
    o.history.push(json!({"t": now_iso(), "by": by, "action": action}));
    if o.history.len() > MAX_HISTORY {
        let cut = o.history.len() - MAX_HISTORY;
        o.history.drain(..cut);
    }
}

fn new_id(d: &mut Data) -> String {
    let year = &now_iso()[..4];
    loop {
        d.next_seq += 1;
        let id = format!("ORD-{year}-{:04}", d.next_seq);
        if !d.orders.iter().any(|o| o.id == id) {
            return id;
        }
    }
}

fn status_label(k: &str) -> &'static str {
    STATUSES.iter().find(|s| s.0 == k).map(|s| s.1).unwrap_or("?")
}

async fn api_list(State(st): St, Extension(c): Extension<Caller>) -> Json<Value> {
    let s = store(&st);
    let d = s.data.lock();
    Json(json!({
        "orders": d.orders,
        "statuses": STATUSES.iter().map(|(k, l)| json!({"key": k, "label": l})).collect::<Vec<_>>(),
        "can_edit": c.can_edit(),
        "broken": s.broken,
        "path": s.path.display().to_string(),
    }))
}

async fn api_create(State(st): St, Extension(c): Extension<Caller>, Json(mut o): Json<Order>) -> Response {
    if let Some(r) = forbid(&c) {
        return r;
    }
    if let Err(e) = normalize(&mut o) {
        return jerr(StatusCode::BAD_REQUEST, e);
    }
    let s = store(&st);
    let mut d = s.data.lock();
    if d.orders.len() >= MAX_ORDERS {
        return jerr(StatusCode::BAD_REQUEST, format!("訂單最多 {MAX_ORDERS} 筆，請先刪除或匯出封存舊訂單"));
    }
    let mut nd = d.clone();
    o.id = new_id(&mut nd);
    o.created_at = now_iso();
    o.updated_at = o.created_at.clone();
    o.created_by = c.name();
    o.plan = None;
    o.history.clear();
    push_hist(&mut o, &c.name(), "建立".into());
    nd.orders.push(o.clone());
    if let Err(e) = s.save(&nd) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    *d = nd;
    Json(json!({"ok": true, "order": o})).into_response()
}

async fn api_update(State(st): St, Extension(c): Extension<Caller>, Path(id): Path<String>, Json(mut o): Json<Order>) -> Response {
    if let Some(r) = forbid(&c) {
        return r;
    }
    if let Err(e) = normalize(&mut o) {
        return jerr(StatusCode::BAD_REQUEST, e);
    }
    let s = store(&st);
    let mut d = s.data.lock();
    let mut nd = d.clone();
    let Some(cur) = nd.orders.iter_mut().find(|x| x.id == id) else {
        return jerr(StatusCode::NOT_FOUND, format!("找不到訂單 {id}"));
    };
    let mut changes = Vec::new();
    if cur.status != o.status {
        changes.push(format!("狀態 {} → {}", status_label(&cur.status), status_label(&o.status)));
    }
    if (cur.lat, cur.lon) != (o.lat, o.lon) {
        changes.push("座標".into());
        cur.plan = None; // 位置變了，舊排程不再適用
    }
    for (name, a, b) in [("目標", &cur.target, &o.target), ("客戶", &cur.customer, &o.customer), ("截止日", &cur.due, &o.due), ("備註", &cur.notes, &o.notes)] {
        if a != b {
            changes.push(name.to_string());
        }
    }
    if cur.priority != o.priority || cur.max_cloud != o.max_cloud || cur.max_gsd_m != o.max_gsd_m {
        changes.push("需求條件".into());
    }
    cur.customer = o.customer;
    cur.target = o.target;
    cur.lat = o.lat;
    cur.lon = o.lon;
    cur.due = o.due;
    cur.priority = o.priority;
    cur.max_cloud = o.max_cloud;
    cur.max_gsd_m = o.max_gsd_m;
    cur.status = o.status;
    cur.notes = o.notes;
    cur.updated_at = now_iso();
    if !changes.is_empty() {
        push_hist(cur, &c.name(), format!("修改：{}", changes.join("、")));
    }
    let out = cur.clone();
    if let Err(e) = s.save(&nd) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    *d = nd;
    Json(json!({"ok": true, "order": out})).into_response()
}

async fn api_delete(State(st): St, Extension(c): Extension<Caller>, Path(id): Path<String>) -> Response {
    if let Some(r) = forbid(&c) {
        return r;
    }
    let s = store(&st);
    let mut d = s.data.lock();
    let mut nd = d.clone();
    let n0 = nd.orders.len();
    nd.orders.retain(|x| x.id != id);
    if nd.orders.len() == n0 {
        return jerr(StatusCode::NOT_FOUND, format!("找不到訂單 {id}"));
    }
    if let Err(e) = s.save(&nd) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    *d = nd;
    Json(json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct ImportReq {
    orders: Vec<Order>,
    /// append（預設）＝附加；replace＝清空後匯入
    #[serde(default)]
    mode: String,
}

async fn api_import(State(st): St, Extension(c): Extension<Caller>, Json(b): Json<ImportReq>) -> Response {
    if let Some(r) = forbid(&c) {
        return r;
    }
    let s = store(&st);
    let mut d = s.data.lock();
    let mut nd = d.clone();
    let replace = b.mode == "replace";
    if replace {
        nd.orders.clear();
    }
    let (mut added, mut updated) = (0, 0);
    let mut errors = Vec::new();
    for (k, mut o) in b.orders.into_iter().enumerate() {
        if let Err(e) = normalize(&mut o) {
            errors.push(format!("第 {} 筆：{e}", k + 1));
            continue;
        }
        let now = now_iso();
        // 編號已存在＝更新該筆（保留歷史）；沒有編號或編號不存在＝新增
        if let Some(cur) = (!o.id.trim().is_empty()).then(|| nd.orders.iter_mut().find(|x| x.id == o.id.trim())).flatten() {
            let hist = std::mem::take(&mut cur.history);
            let (created_at, created_by) = (cur.created_at.clone(), cur.created_by.clone());
            *cur = Order { history: hist, created_at, created_by, updated_at: now, ..o };
            push_hist(cur, &c.name(), "匯入更新".into());
            updated += 1;
            continue;
        }
        if nd.orders.len() >= MAX_ORDERS {
            errors.push(format!("超過上限 {MAX_ORDERS} 筆，其餘未匯入"));
            break;
        }
        let keep_id = o.id.trim().to_string();
        o.id = if keep_id.is_empty() || keep_id.chars().count() > 40 { new_id(&mut nd) } else { keep_id };
        if o.created_at.is_empty() {
            o.created_at = now.clone();
        }
        o.updated_at = now;
        if o.created_by.is_empty() {
            o.created_by = c.name();
        }
        push_hist(&mut o, &c.name(), "匯入".into());
        nd.orders.push(o);
        added += 1;
    }
    if added + updated > 0 || replace {
        if let Err(e) = s.save(&nd) {
            return jerr(StatusCode::INTERNAL_SERVER_ERROR, e);
        }
        *d = nd;
    }
    errors.truncate(20);
    Json(json!({"ok": true, "added": added, "updated": updated, "errors": errors})).into_response()
}

fn csv_q(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub const CSV_HEAD: &str = "id,customer,target,lat,lon,due,priority,max_cloud,max_gsd_m,status,notes,plan_sat,plan_time_utc,plan_cloud,created_at,updated_at";

pub fn to_csv(orders: &[Order]) -> String {
    let opt = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    let mut out = String::from("\u{feff}");
    out.push_str(CSV_HEAD);
    out.push_str("\r\n");
    for o in orders {
        let p = o.plan.as_ref();
        let ps = |k: &str| p.and_then(|p| p[k].as_str()).unwrap_or("").to_string();
        let row = [
            csv_q(&o.id),
            csv_q(&o.customer),
            csv_q(&o.target),
            o.lat.to_string(),
            o.lon.to_string(),
            o.due.clone(),
            o.priority.to_string(),
            opt(o.max_cloud),
            opt(o.max_gsd_m),
            o.status.clone(),
            csv_q(&o.notes),
            csv_q(&ps("sat_label")),
            ps("t"),
            p.and_then(|p| p["cloud"].as_f64()).map(|x| x.to_string()).unwrap_or_default(),
            o.created_at.clone(),
            o.updated_at.clone(),
        ];
        out.push_str(&row.join(","));
        out.push_str("\r\n");
    }
    out
}

async fn api_export(State(st): St, Query(q): Query<std::collections::HashMap<String, String>>) -> Response {
    let d = store(&st).data.lock().clone();
    let stamp = now_iso()[..10].replace('-', "");
    if q.get("fmt").map(String::as_str) == Some("json") {
        let body = serde_json::to_string_pretty(&json!({"format": "atrdc-orders", "version": 1, "exported_at": now_iso(), "orders": d.orders}))
            .unwrap_or_default();
        return (
            [(header::CONTENT_TYPE, "application/json; charset=utf-8".to_string()),
             (header::CONTENT_DISPOSITION, format!("attachment; filename=\"orders_{stamp}.json\""))],
            body,
        )
            .into_response();
    }
    (
        [(header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
         (header::CONTENT_DISPOSITION, format!("attachment; filename=\"orders_{stamp}.csv\""))],
        to_csv(&d.orders),
    )
        .into_response()
}

#[derive(Deserialize)]
struct SchedReq {
    #[serde(default)]
    items: Vec<Value>,
    #[serde(default)]
    unscheduled: Vec<String>,
    #[serde(default)]
    cloud_src: Option<String>,
}

/// 拍攝排程頁回寫：items 每筆 {id, sat_label, norad_id, t, cloud, off_nadir, gsd_m, conf}
async fn api_schedule(State(st): St, Extension(c): Extension<Caller>, Json(b): Json<SchedReq>) -> Response {
    if let Some(r) = forbid(&c) {
        return r;
    }
    let s = store(&st);
    let mut d = s.data.lock();
    let mut nd = d.clone();
    let (mut sch, mut uns, mut skip) = (0, 0, 0);
    let now = now_iso();
    let open = |o: &Order| o.status == "new" || o.status == "scheduled";
    for it in &b.items {
        let id = it["id"].as_str().unwrap_or("");
        match nd.orders.iter_mut().find(|o| o.id == id) {
            Some(o) if open(o) => {
                let mut p = it.clone();
                p["planned_at"] = json!(now);
                p["cloud_src"] = json!(b.cloud_src);
                if let Some(obj) = p.as_object_mut() {
                    obj.remove("id");
                }
                let msg = format!(
                    "排程：{} {}",
                    it["sat_label"].as_str().unwrap_or("?"),
                    it["t"].as_str().map(|t| t.replace('T', " ").chars().take(16).collect::<String>()).unwrap_or_default()
                );
                o.plan = Some(p);
                o.status = "scheduled".into();
                o.updated_at = now.clone();
                push_hist(o, &c.name(), format!("{msg} UTC"));
                sch += 1;
            }
            _ => skip += 1,
        }
    }
    for id in &b.unscheduled {
        match nd.orders.iter_mut().find(|o| &o.id == id) {
            Some(o) if open(o) => {
                o.plan = None;
                o.status = "new".into();
                o.updated_at = now.clone();
                push_hist(o, &c.name(), "排程模擬未排入".into());
                uns += 1;
            }
            _ => skip += 1,
        }
    }
    if sch + uns > 0 {
        if let Err(e) = s.save(&nd) {
            return jerr(StatusCode::INTERNAL_SERVER_ERROR, e);
        }
        *d = nd;
    }
    Json(json!({"ok": true, "scheduled": sch, "unscheduled": uns, "skipped": skip})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ord(t: &str, lat: f64, lon: f64) -> Order {
        Order { target: t.into(), lat, lon, priority: 3, status: "new".into(), ..Default::default() }
    }

    #[test]
    fn normalize_checks() {
        let mut o = ord("  高雄港 ", 22.6, 120.28);
        o.priority = 9;
        o.max_cloud = Some(150.0);
        assert!(normalize(&mut o).is_ok());
        assert_eq!(o.target, "高雄港");
        assert_eq!(o.priority, 5);
        assert_eq!(o.max_cloud, Some(100.0));
        assert!(normalize(&mut ord("", 0.0, 0.0)).is_err());
        assert!(normalize(&mut ord("x", 89.0, 0.0)).is_err());
        let mut b = ord("x", 0.0, 0.0);
        b.due = "2026/12/31".into();
        assert!(normalize(&mut b).is_err());
        let mut s = ord("x", 0.0, 0.0);
        s.status = "lost".into();
        assert!(normalize(&mut s).is_err());
    }

    #[test]
    fn ids_and_csv() {
        let mut d = Data::default();
        let a = new_id(&mut d);
        let b = new_id(&mut d);
        assert_ne!(a, b);
        assert!(a.starts_with("ORD-") && a.ends_with("0001"));
        let mut o = ord("A, \"B\"", 1.0, 2.0);
        o.id = a;
        o.plan = Some(json!({"sat_label": "WorldView-3", "t": "2026-12-27T02:00:00Z", "cloud": 5.0}));
        let csv = to_csv(&[o]);
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("\"A, \"\"B\"\"\""));
        assert!(csv.contains("WorldView-3,2026-12-27T02:00:00Z,5"));
        assert_eq!(csv.lines().count(), 2);
    }
}
