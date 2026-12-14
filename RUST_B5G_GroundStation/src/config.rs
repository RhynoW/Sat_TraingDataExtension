//! 設定與資料目錄。
//!
//! 資料目錄（依序）：`--data <dir>` → 環境變數 `B5GGS_DATA` → 執行檔所在資料夾往上找第一個含 `data\dem` 的 `data` →
//! 執行檔旁的 `data`（不存在就建立）。裡面放：
//! - `settings.json`：地面站位置、高度、遮蔽、追蹤衛星清單、自動更新開關
//! - `tle_cache.json`：各來源的 TLE（CelesTrak、AGI、手動）
//! - `agi\`：AGI DataUpdate.zip 與 meta.json
//! - `dem\moi20\*.zip`：內政部 20 m DTM 縣市分幅檔（data.gov.tw 175239，zip 直接讀不用解壓）
//! - `dem\copernicus\*.tif`：Copernicus GLO-30（缺的圖幅會自動從 AWS 開放資料下載）

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use chrono::Utc;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

/// 近場遮蔽（屋頂設備、樹、建物）：方位區間內仰角至少要高於 el
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Obstacle {
    pub az_from: f64,
    pub az_to: f64,
    pub el: f64,
    #[serde(default)]
    pub note: String,
}

/// 單顆衛星的下行／上行頻率（MHz）
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SatFreq {
    pub down_mhz: f64,
    pub up_mhz: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Station {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// 地面海拔（公尺，TWVD2001／EGM2008）；None＝由 DEM 自動取得
    #[serde(default)]
    pub ground_m: Option<f64>,
    /// 天線離地高度（公尺；含建物高度）
    pub mast_m: f64,
    /// 大地起伏 N（公尺）：橢球高＝海拔＋N。臺灣約 17–22 m
    #[serde(default = "d_geoid")]
    pub geoid_m: f64,
}

fn d_geoid() -> f64 {
    19.5
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub station: Station,
    /// 作業最低仰角（度）
    pub min_el: f64,
    /// 是否套用 DEM 地形遮蔽
    #[serde(default = "d_true")]
    pub use_terrain: bool,
    #[serde(default)]
    pub obstacles: Vec<Obstacle>,
    /// 方位-仰角座架 keyhole 警示仰角（度）
    #[serde(default = "d_keyhole")]
    pub keyhole_el: f64,
    /// 預設下行頻率（MHz，都卜勒計算用；0＝不算）
    #[serde(default = "d_freq")]
    pub freq_mhz: f64,
    /// 預設上行頻率（MHz，上行預補償用；0＝不算）
    #[serde(default = "d_up")]
    pub uplink_mhz: f64,
    /// 個別衛星的頻率（覆蓋預設值）
    #[serde(default)]
    pub sat_freqs: std::collections::BTreeMap<u32, SatFreq>,
    /// 追蹤的 NORAD ID（依優先順序；排程衝突時排前面的優先）
    pub sats: Vec<u32>,
    /// TLE 選用規則：newest（各來源取曆元最新）／agi／celestrak
    #[serde(default = "d_pref")]
    pub tle_pref: String,
    #[serde(default = "d_true")]
    pub auto_agi: bool,
    #[serde(default = "d_true")]
    pub auto_celestrak: bool,
    #[serde(default = "d_agi_url")]
    pub agi_url: String,
    /// 顯示時區（小時）
    #[serde(default = "d_tz")]
    pub tz_hours: f64,
}

fn d_true() -> bool {
    true
}
fn d_keyhole() -> f64 {
    85.0
}
fn d_freq() -> f64 {
    2200.0
}
fn d_up() -> f64 {
    2050.0
}
fn d_pref() -> String {
    "newest".into()
}
pub fn d_agi_url() -> String {
    "https://stk13-00-duu.agi.com/dist/DataUpdate.zip".into()
}
fn d_tz() -> f64 {
    8.0
}

/// 預設追蹤：福衛五號、福衛七號 ×6、福衛七號 R（獵風者）、福衛八號 A
pub const DEFAULT_SATS: [u32; 9] = [42920, 44343, 44349, 44350, 44351, 44353, 44358, 58017, 66666];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            station: Station {
                name: "中華大學頂樓（新竹市香山區）".into(),
                lat: 24.7600,
                lon: 120.9534,
                ground_m: None,
                mast_m: 20.0,
                geoid_m: d_geoid(),
            },
            min_el: 5.0,
            use_terrain: true,
            obstacles: vec![],
            keyhole_el: d_keyhole(),
            freq_mhz: d_freq(),
            uplink_mhz: d_up(),
            sat_freqs: Default::default(),
            sats: DEFAULT_SATS.to_vec(),
            tle_pref: d_pref(),
            auto_agi: true,
            auto_celestrak: true,
            agi_url: d_agi_url(),
            tz_hours: d_tz(),
        }
    }
}

impl Settings {
    /// 衛星實際使用的（下行, 上行）頻率 MHz
    pub fn freqs(&self, norad: u32) -> (f64, f64) {
        match self.sat_freqs.get(&norad) {
            Some(f) => (f.down_mhz, f.up_mhz),
            None => (self.freq_mhz, self.uplink_mhz),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let s = &self.station;
        if !(s.lat.is_finite() && (-89.9..=89.9).contains(&s.lat)) {
            return Err("緯度須在 −89.9～89.9 之間".into());
        }
        if !(s.lon.is_finite() && (-180.0..=180.0).contains(&s.lon)) {
            return Err("經度須在 −180～180 之間".into());
        }
        if let Some(g) = s.ground_m {
            if !(g.is_finite() && (-500.0..=9000.0).contains(&g)) {
                return Err("地面海拔須在 −500～9000 m".into());
            }
        }
        if !(s.mast_m.is_finite() && (0.0..=1000.0).contains(&s.mast_m)) {
            return Err("天線離地高度須在 0～1000 m".into());
        }
        if !(s.geoid_m.is_finite() && s.geoid_m.abs() <= 120.0) {
            return Err("大地起伏須在 ±120 m 內".into());
        }
        if !(self.min_el.is_finite() && (-5.0..=60.0).contains(&self.min_el)) {
            return Err("最低仰角須在 −5～60°".into());
        }
        if !(self.keyhole_el.is_finite() && (45.0..=90.0).contains(&self.keyhole_el)) {
            return Err("keyhole 仰角須在 45～90°".into());
        }
        let fok = |f: f64| f.is_finite() && (0.0..=100000.0).contains(&f);
        if !fok(self.freq_mhz) || !fok(self.uplink_mhz) || self.sat_freqs.values().any(|x| !fok(x.down_mhz) || !fok(x.up_mhz)) {
            return Err("頻率須在 0～100000 MHz".into());
        }
        for o in &self.obstacles {
            if !(o.az_from.is_finite() && o.az_to.is_finite() && o.el.is_finite() && (0.0..=90.0).contains(&o.el)) {
                return Err("近場遮蔽的方位／仰角無效".into());
            }
        }
        if self.sats.len() > 200 {
            return Err("追蹤衛星最多 200 顆".into());
        }
        if !["newest", "agi", "celestrak"].contains(&self.tle_pref.as_str()) {
            return Err("TLE 選用規則只能是 newest／agi／celestrak".into());
        }
        if !self.agi_url.starts_with("https://") {
            return Err("AGI 網址須為 https".into());
        }
        Ok(())
    }
}

pub struct Paths {
    pub data: PathBuf,
}

impl Paths {
    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }
    pub fn tle_cache(&self) -> PathBuf {
        self.data.join("tle_cache.json")
    }
    pub fn agi(&self) -> PathBuf {
        self.data.join("agi")
    }
    pub fn moi(&self) -> PathBuf {
        self.data.join("dem").join("moi20")
    }
    pub fn cop(&self) -> PathBuf {
        self.data.join("dem").join("copernicus")
    }
}

pub fn resolve_data_dir(arg: Option<PathBuf>) -> PathBuf {
    if let Some(p) = arg {
        return p;
    }
    if let Ok(p) = std::env::var("B5GGS_DATA") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    let mut d: Option<&Path> = Some(&exe_dir);
    while let Some(x) = d {
        if x.join("data").join("dem").is_dir() {
            return x.join("data");
        }
        d = x.parent();
    }
    exe_dir.join("data")
}

pub fn load_settings(p: &Paths) -> Settings {
    match std::fs::read(p.settings()) {
        Ok(b) => match serde_json::from_slice::<Settings>(&b) {
            Ok(s) if s.validate().is_ok() => s,
            _ => {
                log("warn", "settings.json 格式錯誤，改用預設值（原檔保留為 settings.json.bad）");
                let _ = std::fs::rename(p.settings(), p.data.join("settings.json.bad"));
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

pub fn save_settings(p: &Paths, s: &Settings) -> std::io::Result<()> {
    write_atomic(&p.settings(), &serde_json::to_vec_pretty(s).unwrap_or_default())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// 事件紀錄（畫面「資料更新」分頁顯示最近 200 筆）
#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub t: String,
    pub level: &'static str,
    pub msg: String,
}

static EVENTS: Lazy<Mutex<VecDeque<Event>>> = Lazy::new(|| Mutex::new(VecDeque::new()));

pub fn log(level: &'static str, msg: impl Into<String>) {
    let msg = msg.into();
    match level {
        "error" => tracing::error!("{msg}"),
        "warn" => tracing::warn!("{msg}"),
        _ => tracing::info!("{msg}"),
    }
    let mut q = EVENTS.lock();
    q.push_back(Event { t: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true), level, msg });
    while q.len() > 200 {
        q.pop_front();
    }
}

pub fn events() -> Vec<Event> {
    EVENTS.lock().iter().rev().cloned().collect()
}
