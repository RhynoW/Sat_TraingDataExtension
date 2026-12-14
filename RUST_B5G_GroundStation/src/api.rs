//! 共用狀態、背景工作與 HTTP API。
//!
//! 背景工作：
//! - 地形遮蔽：啟動時與地面站位置／高度變更時重算（先下載缺的 Copernicus 圖幅，再於 blocking 執行緒載入 DEM 並計算）
//! - AGI：啟動時檢查一次，之後每 6 小時（auto_agi 關閉或 --offline 時不自動連線）
//! - CelesTrak：每 10 分鐘檢查一次，各衛星距上次下載滿 2 小時才重抓（auto_celestrak 關閉或 --offline 時不自動連線）

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, Utc};
use parking_lot::{Mutex, RwLock};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::config::{self, log, Paths, Settings};
use crate::dem::Dem;
use crate::geo::{Observer, Propagator};
use crate::horizon::{self, EffMask, Horizon};
use crate::passes::{self, SatJob};
use crate::{agi, dem, tle};

pub struct AppState {
    pub paths: Paths,
    pub offline: bool,
    pub settings: RwLock<Settings>,
    pub dem: Mutex<Dem>,
    pub horizon: RwLock<Option<Horizon>>,
    pub horizon_busy: AtomicBool,
    pub horizon_msg: Mutex<String>,
    /// 地形重算代次：計算期間設定又變更時，舊結果不覆蓋
    pub horizon_gen: AtomicU64,
    /// 已完成（成功或失敗）的最新代次；horizon_done < horizon_gen 表示還有重算在排隊或進行中
    pub horizon_done: AtomicU64,
    pub tle: Mutex<tle::Cache>,
    pub agi_cat: RwLock<Option<agi::Catalog>>,
    pub client: reqwest::Client,
}

type St = State<Arc<AppState>>;

impl AppState {
    pub fn new(paths: Paths, offline: bool) -> Arc<Self> {
        let _ = std::fs::create_dir_all(&paths.data);
        let settings = config::load_settings(&paths);
        if !paths.settings().exists() {
            let _ = config::save_settings(&paths, &settings);
        }
        let cache = tle::load(&paths.tle_cache());
        let agi_cat = match agi::read_catalog(&paths.agi()) {
            Ok(c) => {
                log("info", format!("AGI DataUpdate：已載入 {} 筆 TLE", c.len()));
                Some(c)
            }
            Err(_) => None,
        };
        let client = reqwest::Client::builder()
            .user_agent(concat!("B5G-GroundStation/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .expect("http client");
        let st = Arc::new(AppState {
            paths,
            offline,
            settings: RwLock::new(settings),
            dem: Mutex::new(Dem::default()),
            horizon: RwLock::new(None),
            horizon_busy: AtomicBool::new(false),
            horizon_msg: Mutex::new("尚未計算".into()),
            horizon_gen: AtomicU64::new(0),
            horizon_done: AtomicU64::new(0),
            tle: Mutex::new(cache),
            agi_cat: RwLock::new(agi_cat),
            client,
        });
        st.apply_agi();
        st
    }

    /// 把 AGI 目錄套到追蹤清單
    pub fn apply_agi(&self) {
        let cat = self.agi_cat.read();
        let Some(cat) = cat.as_ref() else { return };
        let sats = self.settings.read().sats.clone();
        let mut c = self.tle.lock();
        let mut n = 0;
        for id in sats {
            if let Some((name, l1, l2)) = cat.get(&id) {
                let e = c.entry(id).or_default();
                if e.agi.as_ref().map(|r| &r.l1) != Some(l1) {
                    if let Some(r) = tle::rec(name, l1, l2) {
                        e.agi = Some(r);
                        n += 1;
                    }
                }
                if e.name.is_empty() {
                    e.name = name.clone();
                }
            }
        }
        if n > 0 {
            tle::save(&self.paths.tle_cache(), &c);
        }
    }

    pub fn horizon_pending(&self) -> bool {
        self.horizon_done.load(Ordering::SeqCst) < self.horizon_gen.load(Ordering::SeqCst)
    }

    fn observer(&self) -> Option<Observer> {
        let s = self.settings.read();
        let h = self.horizon.read();
        let st = &s.station;
        let ground = st.ground_m.or_else(|| h.as_ref().map(|h| h.ground_m))?;
        Some(Observer::new(st.lat, st.lon, (ground + st.mast_m + st.geoid_m) / 1000.0))
    }

    fn eff(&self) -> EffMask {
        EffMask::build(self.horizon.read().as_ref(), &self.settings.read())
    }

    fn jobs(&self) -> Vec<SatJob> {
        let s = self.settings.read();
        let c = self.tle.lock();
        s.sats
            .iter()
            .enumerate()
            .filter_map(|(prio, id)| {
                let e = c.get(id)?;
                let (r, src) = tle::choose(e, &s.tle_pref)?;
                let (down_mhz, up_mhz) = s.freqs(*id);
                Some(SatJob {
                    down_mhz,
                    up_mhz,
                    norad: *id,
                    name: if e.name.is_empty() { r.name.clone() } else { e.name.clone() },
                    src,
                    epoch: DateTime::parse_from_rfc3339(&r.epoch).ok()?.with_timezone(&Utc),
                    prop: Propagator::from_tle(&r.l1, &r.l2)?,
                    prio,
                })
            })
            .collect()
    }
}

// ───────────────────────── 背景工作 ─────────────────────────

pub fn spawn_horizon(st: Arc<AppState>) {
    let gen = st.horizon_gen.fetch_add(1, Ordering::SeqCst) + 1;
    tokio::spawn(async move {
        // 同時只跑一個；後到的等前一個結束（代次較新者才寫入結果）
        while st.horizon_busy.swap(true, Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        if st.horizon_gen.load(Ordering::SeqCst) != gen {
            st.horizon_busy.store(false, Ordering::SeqCst);
            return;
        }
        let s = st.settings.read().clone();
        *st.horizon_msg.lock() = "準備 DEM…".into();
        if !st.offline {
            *st.horizon_msg.lock() = "檢查／下載 Copernicus 圖幅…".into();
            dem::ensure_cop_files(&st.paths.cop(), s.station.lat, s.station.lon, &st.client).await;
        }
        let st2 = st.clone();
        let res = tokio::task::spawn_blocking(move || {
            let mut d = st2.dem.lock();
            *st2.horizon_msg.lock() = "載入內政部 20 m DTM…".into();
            d.ensure_moi(&st2.paths.moi(), s.station.lat, s.station.lon);
            *st2.horizon_msg.lock() = "載入 Copernicus GLO-30…".into();
            d.ensure_cop(&st2.paths.cop(), s.station.lat, s.station.lon);
            *st2.horizon_msg.lock() = "計算地形遮蔽…".into();
            horizon::compute(&d, &s)
        })
        .await;
        match res {
            Ok(h) if st.horizon_gen.load(Ordering::SeqCst) == gen => {
                let mx = h.mask.iter().cloned().fold(None::<horizon::MaskPt>, |a, b| match a {
                    Some(a) if a.el >= b.el => Some(a),
                    _ => Some(b),
                });
                let msg = format!(
                    "地形遮蔽完成：地面 {:.1} m（{}）、天線 {:.1} m；最大遮蔽 {:.2}°（方位 {:.0}°，{:.1} km）；{:.1} s",
                    h.ground_m,
                    if h.ground_auto { "DEM 自動" } else { "手動" },
                    h.antenna_m,
                    mx.as_ref().map(|m| m.el).unwrap_or(0.0),
                    mx.as_ref().map(|m| m.az).unwrap_or(0.0),
                    mx.as_ref().map(|m| m.dist_m / 1000.0).unwrap_or(0.0),
                    h.secs
                );
                log("info", &msg);
                *st.horizon_msg.lock() = msg;
                *st.horizon.write() = Some(h);
            }
            Ok(_) => {}
            Err(e) => {
                log("error", format!("地形遮蔽計算失敗：{e}"));
                *st.horizon_msg.lock() = format!("失敗：{e}");
            }
        }
        st.horizon_done.fetch_max(gen, Ordering::SeqCst);
        st.horizon_busy.store(false, Ordering::SeqCst);
    });
}

async fn run_agi(st: &Arc<AppState>) -> Result<String, String> {
    let url = st.settings.read().agi_url.clone();
    match agi::check(&st.paths.agi(), &url, &st.client).await {
        Ok((new, msg)) => {
            if new || st.agi_cat.read().is_none() {
                let dir = st.paths.agi();
                match tokio::task::spawn_blocking(move || agi::read_catalog(&dir)).await {
                    Ok(Ok(c)) => {
                        *st.agi_cat.write() = Some(c);
                        st.apply_agi();
                    }
                    Ok(Err(e)) => log("warn", format!("AGI 目錄讀取失敗：{e}")),
                    Err(e) => log("warn", format!("AGI 目錄讀取失敗：{e}")),
                }
            }
            log("info", format!("AGI DataUpdate：{msg}"));
            Ok(msg)
        }
        Err(e) => {
            log("warn", format!("AGI DataUpdate 檢查失敗：{e}"));
            Err(e.to_string())
        }
    }
}

/// 向 CelesTrak 抓（到期的）追蹤衛星；回傳 (成功, 找不到, 失敗)
async fn run_celestrak(st: &Arc<AppState>, only: Option<&[u32]>, force: bool) -> (usize, usize, usize) {
    let ids: Vec<u32> = match only {
        Some(v) => v.to_vec(),
        None => st.settings.read().sats.clone(),
    };
    let (mut ok, mut nf, mut err) = (0, 0, 0);
    for id in ids {
        let due = st.tle.lock().get(&id).map(|e| tle::ct_due(e, force)).unwrap_or(true);
        if !due {
            continue;
        }
        let r = tle::fetch_celestrak(&st.client, id).await;
        {
            let mut c = st.tle.lock();
            let e = c.entry(id).or_default();
            e.ct_last_try = Some(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
            match r {
                tle::CtResult::Ok(rec) => {
                    if e.name.is_empty() {
                        e.name = rec.name.clone();
                    }
                    e.celestrak = Some(rec);
                    e.ct_error = None;
                    ok += 1;
                }
                tle::CtResult::NotFound => {
                    e.ct_error = Some("CelesTrak 查無此 NORAD（未發射、已衰退或尚未公開）".into());
                    nf += 1;
                }
                tle::CtResult::Err(m) => {
                    e.ct_error = Some(m);
                    err += 1;
                }
            }
            tle::save(&st.paths.tle_cache(), &c);
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    if ok + nf + err > 0 {
        log(if err > 0 { "warn" } else { "info" }, format!("CelesTrak：更新 {ok} 顆、查無 {nf} 顆、失敗 {err} 顆"));
    }
    (ok, nf, err)
}

pub fn spawn_auto(st: Arc<AppState>) {
    if st.offline {
        log("info", "離線模式：不自動連線 AGI／CelesTrak／AWS");
        return;
    }
    let s1 = st.clone();
    tokio::spawn(async move {
        loop {
            if s1.settings.read().auto_agi {
                let _ = run_agi(&s1).await;
            }
            tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
        }
    });
    tokio::spawn(async move {
        loop {
            if st.settings.read().auto_celestrak {
                run_celestrak(&st, None, false).await;
            }
            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
        }
    });
}

// ───────────────────────── HTTP ─────────────────────────

#[derive(rust_embed::Embed)]
#[folder = "web/"]
struct Web;

fn jerr(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({"error": msg.into()}))).into_response()
}

pub fn router(st: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/status", get(api_status))
        .route("/api/events", get(|| async { Json(json!(config::events())) }))
        .route("/api/settings", get(api_settings_get).put(api_settings_put))
        .route("/api/horizon", get(api_horizon))
        .route("/api/horizon/recompute", post(api_horizon_recompute))
        .route("/api/sats", get(api_sats).post(api_sats_add))
        .route("/api/sats/manual", post(api_sats_manual))
        .route("/api/sats/{id}", delete(api_sats_del))
        .route("/api/sats/{id}/manual", delete(api_sats_del_manual))
        .route("/api/sats/order", post(api_sats_order))
        .route("/api/tle/refresh", post(api_tle_refresh))
        .route("/api/agi/check", post(api_agi_check))
        .route("/api/passes", get(api_passes))
        .route("/api/passes.csv", get(api_passes_csv))
        .route("/api/track", get(api_track))
        .route("/api/track.csv", get(api_track_csv))
        .route("/report", get(api_report))
        .route("/api/orbits", get(api_orbits))
        .route("/api/now", get(api_now))
        .fallback(static_file)
        .with_state(st)
}

async fn static_file(uri: Uri) -> Response {
    let mut p = uri.path().trim_start_matches('/').to_string();
    if p.is_empty() {
        p = "index.html".into();
    }
    match Web::get(&p) {
        Some(f) => {
            let mime = mime_guess::from_path(&p).first_or_octet_stream();
            let mut r = f.data.into_owned().into_response();
            r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_str(mime.as_ref()).unwrap_or(HeaderValue::from_static("application/octet-stream")));
            if p.starts_with("cesium/") {
                r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
            } else {
                r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            }
            r
        }
        None => jerr(StatusCode::NOT_FOUND, "找不到"),
    }
}

async fn api_status(State(st): St) -> Json<Value> {
    let agi_meta = agi::load_meta(&st.paths.agi());
    let agi_status = agi::STATUS.lock().clone();
    let dem = st.dem.try_lock().map(|d| d.summary()).unwrap_or(json!({"busy": true}));
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "now": Utc::now(),
        "data_dir": st.paths.data.display().to_string(),
        "offline": st.offline,
        "agi": {"meta": agi_meta, "status": agi_status, "catalog": st.agi_cat.read().as_ref().map(|c| c.len())},
        "dem": dem,
        "horizon": {"busy": st.horizon_pending(), "message": st.horizon_msg.lock().clone()},
    }))
}

async fn api_settings_get(State(st): St) -> Json<Settings> {
    Json(st.settings.read().clone())
}

async fn api_settings_put(State(st): St, Json(mut s): Json<Settings>) -> Response {
    s.station.name = s.station.name.trim().chars().take(80).collect();
    s.sats.dedup();
    if let Err(e) = s.validate() {
        return jerr(StatusCode::BAD_REQUEST, e);
    }
    let old = st.settings.read().clone();
    let moved = old.station.lat != s.station.lat || old.station.lon != s.station.lon || old.station.ground_m != s.station.ground_m || old.station.mast_m != s.station.mast_m;
    let sats_changed = old.sats != s.sats;
    if let Err(e) = config::save_settings(&st.paths, &s) {
        return jerr(StatusCode::INTERNAL_SERVER_ERROR, format!("設定寫入失敗：{e}"));
    }
    *st.settings.write() = s.clone();
    if moved {
        log("info", format!("地面站變更：{}（{:.5}, {:.5}），天線離地 {} m；重算地形遮蔽", s.station.name, s.station.lat, s.station.lon, s.station.mast_m));
        spawn_horizon(st.clone());
    }
    if sats_changed {
        st.apply_agi();
    }
    Json(json!({"ok": true, "recompute": moved})).into_response()
}

async fn api_horizon(State(st): St) -> Json<Value> {
    let s = st.settings.read().clone();
    let h = st.horizon.read().clone();
    let eff = EffMask::build(h.as_ref(), &s);
    let terr = EffMask::terrain_only(h.as_ref(), &s.obstacles);
    Json(json!({
        "busy": st.horizon_pending(),
        "message": st.horizon_msg.lock().clone(),
        "horizon": h,
        "eff": eff.el,
        "terrain": terr.el,
        "k_refraction": horizon::K_REFR,
        "max_dist_m": horizon::MAX_D,
    }))
}

async fn api_horizon_recompute(State(st): St) -> Json<Value> {
    spawn_horizon(st.clone());
    Json(json!({"ok": true}))
}

fn sat_rows(st: &AppState) -> Vec<Value> {
    let s = st.settings.read();
    let c = st.tle.lock();
    let now = Utc::now();
    let obs = st.observer();
    let eff = st.eff();
    s.sats
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let e = c.get(id).cloned().unwrap_or_default();
            let ch = tle::choose(&e, &s.tle_pref);
            let age = |r: &Option<tle::TleRec>| {
                r.as_ref().and_then(|r| DateTime::parse_from_rfc3339(&r.epoch).ok()).map(|t| ((now - t.with_timezone(&Utc)).num_seconds() as f64 / 86400.0 * 100.0).round() / 100.0)
            };
            let look = ch.and_then(|(r, _)| {
                let p = Propagator::from_tle(&r.l1, &r.l2)?;
                let (rr, vv) = p.ecef(&now)?;
                let o = obs?;
                let l = o.look(&rr, &vv);
                let llh = crate::geo::ecef_to_llh(&rr);
                Some(json!({"az": (l.az*10.0).round()/10.0, "el": (l.el*10.0).round()/10.0, "range_km": l.range_km.round(),
                            "visible": l.el >= eff.at(l.az), "alt_km": llh[2].round()}))
            });
            let (fd, fu) = s.freqs(*id);
            json!({
                "down_mhz": fd, "up_mhz": fu, "freq_custom": s.sat_freqs.contains_key(id),
                "prio": i, "norad": id,
                "name": if e.name.is_empty() { ch.map(|x| x.0.name.clone()).unwrap_or_default() } else { e.name.clone() },
                "src": ch.map(|x| x.1), "epoch": ch.map(|x| x.0.epoch.clone()),
                "age_d": ch.and_then(|x| DateTime::parse_from_rfc3339(&x.0.epoch).ok()).map(|t| ((now - t.with_timezone(&Utc)).num_seconds() as f64 / 86400.0 * 100.0).round() / 100.0),
                "celestrak_age_d": age(&e.celestrak), "agi_age_d": age(&e.agi), "manual": e.manual.is_some(),
                "ct_error": e.ct_error, "ct_last_try": e.ct_last_try,
                "l1": ch.map(|x| x.0.l1.clone()), "l2": ch.map(|x| x.0.l2.clone()),
                "now": look,
            })
        })
        .collect()
}

async fn api_sats(State(st): St) -> Json<Value> {
    Json(json!(sat_rows(&st)))
}

#[derive(Deserialize)]
struct AddReq {
    norad: Vec<u32>,
}

async fn api_sats_add(State(st): St, Json(b): Json<AddReq>) -> Response {
    let ids: Vec<u32> = b.norad.into_iter().filter(|n| (1..=99999).contains(n)).collect();
    if ids.is_empty() {
        return jerr(StatusCode::BAD_REQUEST, "NORAD ID 須為 1～99999 的整數");
    }
    let mut added = vec![];
    {
        let mut s = st.settings.write();
        for id in &ids {
            if !s.sats.contains(id) {
                s.sats.push(*id);
                added.push(*id);
            }
        }
        if s.sats.len() > 200 {
            s.sats.truncate(200);
        }
        let _ = config::save_settings(&st.paths, &s);
    }
    st.apply_agi();
    let (ok, nf, err) = if st.offline { (0, 0, 0) } else { run_celestrak(&st, Some(&ids), true).await };
    log("info", format!("新增追蹤 {:?}（CelesTrak 成功 {ok}、查無 {nf}、失敗 {err}）", added));
    Json(json!({"added": added, "celestrak": {"ok": ok, "not_found": nf, "error": err}, "sats": sat_rows(&st)})).into_response()
}

#[derive(Deserialize)]
struct ManualReq {
    text: String,
    #[serde(default)]
    name: String,
}

async fn api_sats_manual(State(st): St, Json(b): Json<ManualReq>) -> Response {
    let recs = tle::parse_tle_text(&b.text);
    if recs.is_empty() {
        return jerr(StatusCode::BAD_REQUEST, "找不到有效的 TLE（需要第 1、2 行，NORAD 欄位一致）");
    }
    let mut ids = vec![];
    for (n, title, l1, l2) in recs {
        let name = if !b.name.trim().is_empty() && ids.is_empty() { b.name.trim().to_string() } else if title.is_empty() { format!("NORAD {n}") } else { title };
        let Some(r) = tle::rec(&name, &l1, &l2) else {
            return jerr(StatusCode::BAD_REQUEST, format!("NORAD {n} 的 TLE 無法傳播"));
        };
        let mut c = st.tle.lock();
        let e = c.entry(n).or_default();
        e.name = name;
        e.manual = Some(r);
        tle::save(&st.paths.tle_cache(), &c);
        ids.push(n);
    }
    {
        let mut s = st.settings.write();
        for id in &ids {
            if !s.sats.contains(id) {
                s.sats.push(*id);
            }
        }
        let _ = config::save_settings(&st.paths, &s);
    }
    log("info", format!("手動 TLE：{ids:?}"));
    Json(json!({"ids": ids, "sats": sat_rows(&st)})).into_response()
}

async fn api_sats_del(State(st): St, Path(id): Path<u32>) -> Json<Value> {
    let mut s = st.settings.write();
    s.sats.retain(|x| *x != id);
    let _ = config::save_settings(&st.paths, &s);
    drop(s);
    Json(json!(sat_rows(&st)))
}

async fn api_sats_del_manual(State(st): St, Path(id): Path<u32>) -> Json<Value> {
    let mut c = st.tle.lock();
    if let Some(e) = c.get_mut(&id) {
        e.manual = None;
    }
    tle::save(&st.paths.tle_cache(), &c);
    drop(c);
    Json(json!(sat_rows(&st)))
}

#[derive(Deserialize)]
struct OrderReq {
    sats: Vec<u32>,
}

async fn api_sats_order(State(st): St, Json(b): Json<OrderReq>) -> Response {
    let mut s = st.settings.write();
    let mut a = b.sats.clone();
    a.sort();
    let mut c = s.sats.clone();
    c.sort();
    if a != c {
        return jerr(StatusCode::BAD_REQUEST, "順序清單必須和目前追蹤清單相同");
    }
    s.sats = b.sats;
    let _ = config::save_settings(&st.paths, &s);
    drop(s);
    Json(json!(sat_rows(&st))).into_response()
}

async fn api_tle_refresh(State(st): St) -> Response {
    if st.offline {
        return jerr(StatusCode::CONFLICT, "離線模式");
    }
    let (ok, nf, err) = run_celestrak(&st, None, true).await;
    Json(json!({"ok": ok, "not_found": nf, "error": err, "sats": sat_rows(&st)})).into_response()
}

async fn api_agi_check(State(st): St) -> Response {
    if st.offline {
        return jerr(StatusCode::CONFLICT, "離線模式");
    }
    match run_agi(&st).await {
        Ok(m) => Json(json!({"ok": true, "message": m, "sats": sat_rows(&st)})).into_response(),
        Err(e) => jerr(StatusCode::BAD_GATEWAY, e),
    }
}

fn q_f(q: &HashMap<String, String>, k: &str, d: f64, lo: f64, hi: f64) -> f64 {
    q.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(d).clamp(lo, hi)
}

fn q_t(q: &HashMap<String, String>, k: &str) -> Option<DateTime<Utc>> {
    q.get(k).and_then(|v| DateTime::parse_from_rfc3339(v).ok()).map(|t| t.with_timezone(&Utc))
}

async fn compute_passes(st: &Arc<AppState>, q: &HashMap<String, String>) -> Result<(DateTime<Utc>, f64, Vec<passes::Pass>), Response> {
    let Some(obs) = st.observer() else {
        return Err(jerr(StatusCode::SERVICE_UNAVAILABLE, "地形遮蔽尚未算完（需要地面海拔），請稍候"));
    };
    let days = q_f(q, "days", 3.0, 0.05, 14.0);
    // date=YYYY-MM-DD：以顯示時區該日 00:00 起算
    let tz = st.settings.read().tz_hours;
    let by_date = q.get("date").and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).and_then(|d| d.and_hms_opt(0, 0, 0)).and_then(|n| n.and_local_timezone(tz_offset(tz)).single()).map(|t| t.with_timezone(&Utc));
    let t0 = by_date.or_else(|| q_t(q, "start")).unwrap_or_else(Utc::now);
    let eff = st.eff();
    let jobs = st.jobs();
    let keyhole = st.settings.read().keyhole_el;
    let v = tokio::task::spawn_blocking(move || passes::all_passes(&jobs, &obs, &eff, t0, days * 86400.0, keyhole)).await.map_err(|e| jerr(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok((t0, days, v))
}

async fn api_passes(State(st): St, Query(q): Query<HashMap<String, String>>) -> Response {
    match compute_passes(&st, &q).await {
        Ok((t0, days, v)) => Json(json!({"start": t0, "days": days, "passes": v, "slew_s": passes::SLEW_S})).into_response(),
        Err(r) => r,
    }
}

fn csv_resp(body: String, name: &str) -> Response {
    let mut r = format!("\u{feff}{body}").into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    r
}

/// 報表與 CSV 共用的篩選：sats=逗號分隔 NORAD、usable=1 只列可用、sched=1 只列排入排程、min_el=最大仰角下限
pub fn filter_passes(q: &HashMap<String, String>, v: Vec<passes::Pass>) -> Vec<passes::Pass> {
    let ids: Vec<u32> = q.get("sats").map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or_default();
    let usable = q.get("usable").is_some_and(|x| x == "1");
    let sched = q.get("sched").is_some_and(|x| x == "1");
    let min_el = q_f(q, "min_el", -90.0, -90.0, 90.0);
    v.into_iter()
        .filter(|p| ids.is_empty() || ids.contains(&p.norad))
        .filter(|p| !usable || !p.segs.is_empty())
        .filter(|p| !sched || p.segs.iter().any(|s| s.scheduled))
        .filter(|p| p.max_el >= min_el)
        .collect()
}

pub fn tz_offset(tz: f64) -> chrono::FixedOffset {
    chrono::FixedOffset::east_opt((tz * 3600.0).round() as i32).unwrap_or(chrono::FixedOffset::east_opt(0).unwrap())
}

async fn api_passes_csv(State(st): St, Query(q): Query<HashMap<String, String>>) -> Response {
    let tz = st.settings.read().tz_hours;
    let off = tz_offset(tz);
    match compute_passes(&st, &q).await {
        Ok((_, _, v)) => {
            let v = filter_passes(&q, v);
            let f = |t: &DateTime<Utc>| t.with_timezone(&off).format("%Y-%m-%d %H:%M:%S").to_string();
            let mut s = format!("NORAD,名稱,TLE來源,優先序,幾何AOS(UTC{tz:+}),幾何LOS,TCA,最大仰角°,TCA方位°,可用AOS,可用LOS,AOS方位°,LOS方位°,可用秒,損失秒,排入排程,衝突對象,keyhole,下行MHz,最大都卜勒kHz,最大頻移變化率Hz/s,TLE外推天數(TCA−曆元)\n");
            for p in &v {
                let tail = |sch: &str, conf: &str| format!("{},{},{},{},{},{},{}", sch, conf, if p.keyhole { "是" } else { "" }, p.down_mhz, p.dop_max_khz, p.dop_rate_max, p.tle_age_d);
                let head = format!("{},{},{},{},{},{},{},{},{}", p.norad, p.name.replace(',', " "), p.src, p.prio + 1, f(&p.geo_aos), f(&p.geo_los), f(&p.tca), p.max_el, p.tca_az);
                if p.segs.is_empty() {
                    s += &format!("{head},,,,,0,{},{}\n", p.lost_s, tail("不可用", ""));
                }
                for g in &p.segs {
                    s += &format!(
                        "{head},{},{},{},{},{},{},{}\n",
                        f(&g.aos),
                        f(&g.los),
                        g.aos_az,
                        g.los_az,
                        g.dur_s,
                        p.lost_s,
                        tail(if g.scheduled { "是" } else { "否" }, &g.conflict.clone().unwrap_or_default().replace(',', " "))
                    );
                }
            }
            csv_resp(s, "passes.csv")
        }
        Err(r) => r,
    }
}

async fn track_rows(st: &Arc<AppState>, q: &HashMap<String, String>) -> Result<(SatJob, Vec<passes::TrackRow>), Response> {
    let norad: u32 = q.get("norad").and_then(|v| v.parse().ok()).ok_or_else(|| jerr(StatusCode::BAD_REQUEST, "缺 norad"))?;
    let (Some(a), Some(b)) = (q_t(q, "aos"), q_t(q, "los")) else {
        return Err(jerr(StatusCode::BAD_REQUEST, "缺 aos／los（RFC3339）"));
    };
    if b <= a || b - a > Duration::hours(2) {
        return Err(jerr(StatusCode::BAD_REQUEST, "時段須大於 0 且不超過 2 小時"));
    }
    let step = q_f(q, "step", 1.0, 0.1, 60.0);
    let obs = st.observer().ok_or_else(|| jerr(StatusCode::SERVICE_UNAVAILABLE, "地形遮蔽尚未算完"))?;
    let job = st.jobs().into_iter().find(|j| j.norad == norad).ok_or_else(|| jerr(StatusCode::NOT_FOUND, "此 NORAD 沒有可用 TLE"))?;
    let eff = st.eff();
    let rows = passes::track(&job.prop, &obs, &eff, a, b, step, job.down_mhz, job.up_mhz);
    Ok((job, rows))
}

async fn api_track(State(st): St, Query(q): Query<HashMap<String, String>>) -> Response {
    match track_rows(&st, &q).await {
        Ok((job, rows)) => {
            let vis: Vec<&passes::TrackRow> = rows.iter().filter(|r| r.visible).collect();
            let mx = |f: &dyn Fn(&passes::TrackRow) -> f64| vis.iter().map(|r| f(r)).fold(f64::NAN, f64::max);
            let mn = |f: &dyn Fn(&passes::TrackRow) -> f64| vis.iter().map(|r| f(r)).fold(f64::NAN, f64::min);
            let summary = json!({
                "down_mhz": job.down_mhz, "up_mhz": job.up_mhz,
                "down_max_hz": mx(&|r| r.doppler_hz), "down_min_hz": mn(&|r| r.doppler_hz),
                "up_max_hz": mx(&|r| r.up_offset_hz), "up_min_hz": mn(&|r| r.up_offset_hz),
                "rate_max_hz_s": mx(&|r| r.dop_rate_hz_s.abs()),
            });
            Json(json!({"name": job.name, "norad": job.norad, "summary": summary, "rows": rows})).into_response()
        }
        Err(r) => r,
    }
}

async fn api_track_csv(State(st): St, Query(q): Query<HashMap<String, String>>) -> Response {
    match track_rows(&st, &q).await {
        Ok((job, rows)) => {
            let mut s = format!(
                "# {} (NORAD {})  下行 {} MHz／上行 {} MHz；都卜勒一階近似：下行接收＝f_down×(1−ṙ/c)，上行發射＝f_up/(1−ṙ/c)\nUTC,方位°,仰角°,斜距km,斜距變化率km/s,下行都卜勒Hz,下行接收頻率MHz,上行預補償Hz,上行發射頻率MHz,頻移變化率Hz/s,可見\n",
                job.name, job.norad, job.down_mhz, job.up_mhz
            );
            for r in rows {
                s += &format!(
                    "{},{},{},{},{},{},{:.6},{},{:.6},{},{}\n",
                    r.t.format("%Y-%m-%dT%H:%M:%S%.3fZ"),
                    r.az,
                    r.el,
                    r.range_km,
                    r.rate_km_s,
                    r.doppler_hz,
                    job.down_mhz + r.doppler_hz / 1e6,
                    r.up_offset_hz,
                    job.up_mhz + r.up_offset_hz / 1e6,
                    r.dop_rate_hz_s,
                    if r.visible { 1 } else { 0 }
                );
            }
            csv_resp(s, &format!("track_{}.csv", job.norad))
        }
        Err(r) => r,
    }
}

/// 3D 用：各衛星 ECEF 取樣（公尺），從 start 起 hours 小時、每 step 秒
async fn api_orbits(State(st): St, Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    let hours = q_f(&q, "hours", 6.0, 0.5, 48.0);
    let step = q_f(&q, "step", 30.0, 5.0, 300.0);
    let t0 = q_t(&q, "start").unwrap_or_else(|| Utc::now() - Duration::minutes(30));
    let jobs = st.jobs();
    let v = tokio::task::spawn_blocking(move || {
        use rayon::prelude::*;
        let n = (hours * 3600.0 / step).ceil() as usize;
        jobs.par_iter()
            .map(|j| {
                let mut xyz = Vec::with_capacity((n + 1) * 3);
                let mut ok = true;
                for i in 0..=n {
                    let t = t0 + Duration::milliseconds((i as f64 * step * 1000.0) as i64);
                    match j.prop.ecef(&t) {
                        Some((r, _)) => xyz.extend(r.iter().map(|x| (x * 1000.0).round())),
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                json!({"norad": j.norad, "name": j.name, "src": j.src, "prio": j.prio, "ok": ok, "xyz": xyz})
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    Json(json!({"start": t0, "step": step, "sats": v}))
}

/// 衛星過頂時間報表（可列印／另存 PDF 的 HTML）
async fn api_report(State(st): St, Query(q): Query<HashMap<String, String>>) -> Response {
    let mut q = q;
    q.entry("usable".into()).or_insert_with(|| "1".into());
    match compute_passes(&st, &q).await {
        Ok((t0, days, v)) => {
            let v = filter_passes(&q, v);
            let s = st.settings.read().clone();
            let h = st.horizon.read().clone();
            let sats = sat_rows(&st);
            let html = crate::report::render(&crate::report::Ctx { settings: &s, horizon: h.as_ref(), sats: &sats, passes: &v, t0, days, query: &q });
            let mut r = html.into_response();
            r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
            r
        }
        Err(r) => r,
    }
}

async fn api_now(State(st): St) -> Json<Value> {
    Json(json!({"now": Utc::now(), "sats": sat_rows(&st)}))
}
