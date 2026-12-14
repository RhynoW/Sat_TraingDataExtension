//! 數值高程：內政部 20 m DTM（主要）＋ Copernicus GLO-30（內政部沒涵蓋的地方）。
//!
//! - 內政部 DTM：`dem\moi20\*.zip`（data.gov.tw 資料集 175239 的縣市分幅檔，zip 內每個 `*.grd` 是「E N H」ASCII，
//!   TWD97 TM2、TWVD2001，20 m 格點）。只載入站點半徑 LOAD_R 內的分幅；站點移動超過 RELOAD_D 才重新載入。
//!   取樣時四個格點都有值才用雙線性內插，否則改用 Copernicus。
//! - Copernicus GLO-30 DSM：`dem\copernicus\Copernicus_DSM_COG_10_N24_00_E120_00_DEM.tif`（1°×1°，浮點預測器的 COG）。
//!   缺的圖幅自動從 AWS 開放資料（copernicus-dem-30m）下載；純海面的圖幅 AWS 沒有（404），記成 `.none` 當作 0 m。
//!   GLO-30 是 DSM（含建物、樹），高程基準 EGM2008，和 TWVD2001 差異在公尺級，對遠方山稜遮蔽角影響可忽略。
//! - 都沒有資料的地方視為 0 m（海面）。

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::config::log;
use crate::geo;

const CELL: f64 = 20.0;
const BLK: i32 = 256;
/// 載入半徑（公尺）：遮蔽計算取到 150 km
pub const LOAD_R: f64 = 165_000.0;
const RELOAD_D: f64 = 25_000.0;
/// Copernicus 圖幅涵蓋半徑（度，約 150 km）
pub const COP_R_DEG: f64 = 1.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Src {
    Moi,
    Cop,
    Sea,
}

struct CopTile {
    w: usize,
    h: usize,
    z: Vec<i16>,
}

#[derive(Default)]
pub struct Dem {
    moi: HashMap<(i32, i32), Box<[f32]>>,
    moi_center: Option<(f64, f64)>,
    pub moi_files: usize,
    pub moi_sheets: usize,
    cop: HashMap<(i32, i32), Option<CopTile>>,
}

fn blk_of(ci: i32, ri: i32) -> ((i32, i32), usize) {
    let (bx, by) = (ci.div_euclid(BLK), ri.div_euclid(BLK));
    let (x, y) = (ci.rem_euclid(BLK), ri.rem_euclid(BLK));
    ((bx, by), (y * BLK + x) as usize)
}

pub fn cop_name(lat_f: i32, lon_f: i32) -> String {
    let ns = if lat_f >= 0 { format!("N{:02}", lat_f) } else { format!("S{:02}", -lat_f) };
    let ew = if lon_f >= 0 { format!("E{:03}", lon_f) } else { format!("W{:03}", -lon_f) };
    format!("Copernicus_DSM_COG_10_{ns}_00_{ew}_00_DEM")
}

/// 站點周圍需要的 Copernicus 圖幅（緯度、經度下界）
pub fn cop_tiles_needed(lat: f64, lon: f64) -> Vec<(i32, i32)> {
    let dlon = COP_R_DEG / lat.to_radians().cos().max(0.2);
    let mut v = vec![];
    for la in ((lat - COP_R_DEG).floor() as i32)..=((lat + COP_R_DEG).floor() as i32) {
        for lo in ((lon - dlon).floor() as i32)..=((lon + dlon).floor() as i32) {
            if !(-90..90).contains(&la) {
                continue;
            }
            // 圖幅上離站點最近的點超過遮蔽計算距離就不需要
            let (nla, nlo) = (lat.clamp(la as f64, la as f64 + 1.0), lon.clamp(lo as f64, lo as f64 + 1.0));
            let dn = (nla - lat) * 111_195.0;
            let de = (nlo - lon) * 111_195.0 * lat.to_radians().cos();
            if (dn * dn + de * de).sqrt() > crate::horizon::MAX_D + 2_000.0 {
                continue;
            }
            v.push((la, lo.rem_euclid(360) - if lo.rem_euclid(360) >= 180 { 360 } else { 0 }));
        }
    }
    v
}

impl Dem {
    /// 站點移動超過 RELOAD_D 或尚未載入時，重新載入內政部 DTM
    pub fn ensure_moi(&mut self, dir: &Path, lat: f64, lon: f64) {
        let (e0, n0) = geo::tm2(lat, lon);
        if let Some((e, n)) = self.moi_center {
            if ((e - e0).powi(2) + (n - n0).powi(2)).sqrt() < RELOAD_D {
                return;
            }
        }
        self.moi.clear();
        self.moi_files = 0;
        self.moi_sheets = 0;
        self.moi_center = Some((e0, n0));
        // TM2 只適用臺灣本島附近（中央經線 121°E）
        if !(21.0..=26.5).contains(&lat) || !(119.0..=123.0).contains(&lon) {
            return;
        }
        let t0 = std::time::Instant::now();
        let mut zips: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip"))).collect())
            .unwrap_or_default();
        zips.sort();
        let mut pts = 0usize;
        for z in &zips {
            match self.load_zip(z, e0, n0) {
                Ok((s, n)) => {
                    self.moi_files += 1;
                    self.moi_sheets += s;
                    pts += n;
                }
                Err(e) => log("warn", format!("內政部 DTM {} 讀取失敗：{e}", z.display())),
            }
        }
        log(
            "info",
            format!("內政部 20 m DTM：{} 個縣市檔、{} 個分幅、{} 萬格點（{:.1} s）", self.moi_files, self.moi_sheets, pts / 10000, t0.elapsed().as_secs_f64()),
        );
    }

    fn load_zip(&mut self, z: &Path, e0: f64, n0: f64) -> anyhow::Result<(usize, usize)> {
        let f = std::fs::File::open(z)?;
        let mut ar = zip::ZipArchive::new(std::io::BufReader::new(f))?;
        let (mut sheets, mut pts) = (0, 0);
        let mut buf = String::new();
        for i in 0..ar.len() {
            let mut ent = ar.by_index(i)?;
            if !ent.name().map(|n| n.to_ascii_lowercase().ends_with(".grd")).unwrap_or(false) {
                continue;
            }
            buf.clear();
            let mut raw = Vec::with_capacity(ent.size() as usize);
            ent.read_to_end(&mut raw)?;
            buf.push_str(&String::from_utf8_lossy(&raw));
            // 分幅約 3 km 見方：第一點離站點太遠就整幅跳過
            let mut it = buf.split_ascii_whitespace();
            let first = (it.next().and_then(|x| x.parse::<f64>().ok()), it.next().and_then(|x| x.parse::<f64>().ok()));
            let (Some(fe), Some(fn_)) = first else { continue };
            if ((fe - e0).powi(2) + (fn_ - n0).powi(2)).sqrt() > LOAD_R + 5000.0 {
                continue;
            }
            sheets += 1;
            let mut it = buf.split_ascii_whitespace();
            loop {
                let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) else { break };
                let (Ok(e), Ok(n), Ok(h)) = (a.parse::<f64>(), b.parse::<f64>(), c.parse::<f32>()) else { continue };
                if !(-200.0..9000.0).contains(&h) {
                    continue;
                }
                let (ci, ri) = ((e / CELL).round() as i32, (n / CELL).round() as i32);
                let (k, idx) = blk_of(ci, ri);
                let b = self.moi.entry(k).or_insert_with(|| vec![f32::NAN; (BLK * BLK) as usize].into_boxed_slice());
                b[idx] = h;
                pts += 1;
            }
        }
        Ok((sheets, pts))
    }

    fn moi_node(&self, ci: i32, ri: i32) -> f32 {
        let (k, idx) = blk_of(ci, ri);
        self.moi.get(&k).map(|b| b[idx]).unwrap_or(f32::NAN)
    }

    fn moi_at(&self, lat: f64, lon: f64) -> Option<f64> {
        if self.moi.is_empty() {
            return None;
        }
        let (e, n) = geo::tm2(lat, lon);
        let (x, y) = (e / CELL, n / CELL);
        let (cx, cy) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - cx as f64, y - cy as f64);
        let q = [self.moi_node(cx, cy), self.moi_node(cx + 1, cy), self.moi_node(cx, cy + 1), self.moi_node(cx + 1, cy + 1)];
        if q.iter().any(|v| v.is_nan()) {
            return None;
        }
        let q: Vec<f64> = q.iter().map(|&v| v as f64).collect();
        Some(q[0] * (1.0 - fx) * (1.0 - fy) + q[1] * fx * (1.0 - fy) + q[2] * (1.0 - fx) * fy + q[3] * fx * fy)
    }

    /// 載入站點周圍的 Copernicus 圖幅（下載由 ensure_cop_files 先做）
    pub fn ensure_cop(&mut self, dir: &Path, lat: f64, lon: f64) {
        let need = cop_tiles_needed(lat, lon);
        self.cop.retain(|k, _| need.contains(k));
        for k in need {
            if self.cop.contains_key(&k) {
                continue;
            }
            let p = dir.join(format!("{}.tif", cop_name(k.0, k.1)));
            let t = if p.exists() {
                match read_cop(&p) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        log("warn", format!("Copernicus {} 讀取失敗：{e}", p.display()));
                        None
                    }
                }
            } else {
                None
            };
            self.cop.insert(k, t);
        }
    }

    fn cop_at(&self, lat: f64, lon: f64) -> Option<f64> {
        let (la, lo) = (lat.floor() as i32, lon.floor() as i32);
        let t = self.cop.get(&(la, lo))?.as_ref()?;
        // 第一個像素中心在圖幅左上角（lon_f, lat_f+1）
        let y = (la as f64 + 1.0 - lat) * t.h as f64;
        let x = (lon - lo as f64) * t.w as f64;
        let (y0, x0) = ((y.floor() as usize).min(t.h - 2), (x.floor() as usize).min(t.w - 2));
        let (fy, fx) = ((y - y0 as f64).clamp(0.0, 1.0), (x - x0 as f64).clamp(0.0, 1.0));
        let g = |r: usize, c: usize| t.z[r * t.w + c] as f64;
        Some(g(y0, x0) * (1.0 - fx) * (1.0 - fy) + g(y0, x0 + 1) * fx * (1.0 - fy) + g(y0 + 1, x0) * (1.0 - fx) * fy + g(y0 + 1, x0 + 1) * fx * fy)
    }

    pub fn elev(&self, lat: f64, lon: f64) -> (f64, Src) {
        if let Some(h) = self.moi_at(lat, lon) {
            return (h, Src::Moi);
        }
        if let Some(h) = self.cop_at(lat, lon) {
            return (h.max(0.0), Src::Cop);
        }
        (0.0, Src::Sea)
    }

    pub fn summary(&self) -> serde_json::Value {
        let cop_loaded = self.cop.values().filter(|t| t.is_some()).count();
        serde_json::json!({
            "moi_files": self.moi_files, "moi_sheets": self.moi_sheets, "moi_blocks": self.moi.len(),
            "cop_tiles": cop_loaded, "cop_sea_tiles": self.cop.len() - cop_loaded,
        })
    }
}

fn read_cop(p: &Path) -> anyhow::Result<CopTile> {
    use tiff::decoder::{Decoder, DecodingResult, Limits};
    let f = std::fs::File::open(p)?;
    let mut d = Decoder::new(std::io::BufReader::with_capacity(1 << 16, f))?.with_limits(Limits::unlimited());
    let (w, h) = d.dimensions()?;
    let z: Vec<i16> = match d.read_image()? {
        DecodingResult::F32(v) => v.into_iter().map(|x| if x.is_finite() { x.round().clamp(-500.0, 9000.0) as i16 } else { 0 }).collect(),
        DecodingResult::I16(v) => v,
        _ => anyhow::bail!("不支援的像素格式"),
    };
    anyhow::ensure!(z.len() == w as usize * h as usize && w >= 2 && h >= 2, "影像大小不符");
    Ok(CopTile { w: w as usize, h: h as usize, z })
}

/// 下載站點周圍缺少的 Copernicus 圖幅（AWS 開放資料；不需帳號）。回傳新下載數
pub async fn ensure_cop_files(dir: &Path, lat: f64, lon: f64, client: &reqwest::Client) -> usize {
    let _ = std::fs::create_dir_all(dir);
    let mut n = 0;
    for (la, lo) in cop_tiles_needed(lat, lon) {
        let name = cop_name(la, lo);
        let tif = dir.join(format!("{name}.tif"));
        let none = dir.join(format!("{name}.none"));
        if tif.exists() || none.exists() {
            continue;
        }
        let url = format!("https://copernicus-dem-30m.s3.amazonaws.com/{name}/{name}.tif");
        match client.get(&url).send().await {
            Ok(r) if r.status() == reqwest::StatusCode::NOT_FOUND || r.status() == reqwest::StatusCode::FORBIDDEN => {
                let _ = std::fs::write(&none, b"no tile (sea)\n");
                log("info", format!("Copernicus {name}：AWS 沒有此圖幅（海面），以 0 m 處理"));
            }
            Ok(r) if r.status().is_success() => match r.bytes().await {
                Ok(b) if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") => {
                    let part = tif.with_extension("part");
                    if std::fs::write(&part, &b).and_then(|_| std::fs::rename(&part, &tif)).is_ok() {
                        n += 1;
                        log("info", format!("已下載 Copernicus {name}（{:.1} MB）", b.len() as f64 / 1048576.0));
                    }
                }
                Ok(_) => log("warn", format!("Copernicus {name}：下載內容不是 TIFF")),
                Err(e) => log("warn", format!("Copernicus {name} 下載失敗：{e}")),
            },
            Ok(r) => log("warn", format!("Copernicus {name}：HTTP {}", r.status())),
            Err(e) => {
                log("warn", format!("Copernicus {name} 無法連線（離線？）：{e}"));
                break;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_around_chu() {
        let v = cop_tiles_needed(24.76, 120.9534);
        assert!(v.contains(&(24, 120)) && v.contains(&(24, 121)) && v.contains(&(23, 121)) && v.contains(&(25, 120)));
        assert_eq!(cop_name(24, 120), "Copernicus_DSM_COG_10_N24_00_E120_00_DEM");
        assert_eq!(cop_name(-1, -71), "Copernicus_DSM_COG_10_S01_00_W071_00_DEM");
    }
}
