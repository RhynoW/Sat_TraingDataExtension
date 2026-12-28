//! ⑤ MEME vs TLE（72 小時，不做長時程外推）：maneuver_app 工具頁 ⑤ 與
//! compare_tle_vs_ephemeris.{_meme_first_state, propagate_with_best_tles} 的移植。
//!
//! 每個 MEME 星曆檔（SpaceX 公開 Starlink 星曆，EME2000）取第一筆狀態向量，按時間排序後只留最早 72 小時；
//! 每個時刻選「epoch ≤ 該時刻的最近一筆 TLE」（沒有則用最早一筆），SGP4（WGS-72、opsmode i）傳播得 TEME，
//! 再以 phase2 的 TEME→GCRF（IAU 2006/2000A＋EOP）轉到與 MEME 相同的慣性座標，算位置差（km）。
//! Python 版以 skyfield 做 TEME→GCRS；兩者座標轉換差在公尺以下，相對 TLE 誤差（公里級）可忽略。
//!
//! 星曆檔只在本機 data/raw/<衛星名>/*.txt（公開網站沒有，回 status=no_meme）。

use std::path::{Path, PathBuf};

use super::tle::Tle;
use crate::phase2::eop::EopSource;
use crate::phase2::ephemeris::Sgp4Sat;
use crate::phase2::frames::{earth_rotation, teme_to_gcrf};
use crate::phase2::timescale::UtcTime;

const MJD_UNIX0: i64 = 40587;
const NS_DAY: i64 = 86_400_000_000_000;

/// 找 data/raw/<name>（工作目錄與執行檔往上層找）
pub fn find_sat_dir(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
        return None;
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    for start in [std::env::current_dir().ok(), std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf))]
        .into_iter().flatten()
    {
        let mut cur = Some(start.as_path());
        while let Some(d) = cur { roots.push(d.join("data").join("raw")); cur = d.parent(); }
    }
    roots.into_iter().map(|r| r.join(name)).find(|p| p.is_dir())
}

/// 同 _MEME_LINE_RE：`YYYYDDDHHMMSS.sss` 後接 6 個浮點數（位置 km、速度 km/s）；回傳 (UTC 奈秒, r)
pub fn parse_state_line(line: &str) -> Option<(i64, [f64; 3])> {
    let mut it = line.split_whitespace();
    let ts = it.next()?;
    let (whole, frac) = ts.split_once('.')?;
    if whole.len() != 13 || !whole.bytes().all(|b| b.is_ascii_digit()) || frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut f = [0.0; 6];
    for x in f.iter_mut() { *x = it.next()?.parse().ok()?; }
    let yr: i32 = whole[0..4].parse().ok()?;
    let doy: i64 = whole[4..7].parse().ok()?;
    let hh: i64 = whole[7..9].parse().ok()?;
    let mm: i64 = whole[9..11].parse().ok()?;
    let ss_f: f64 = format!("{}.{frac}", &whole[11..13]).parse().ok()?;
    let ss_i = ss_f.trunc() as i64;
    let us = ((ss_f - ss_i as f64) * 1e6).round() as i64;
    let jan1 = chrono::NaiveDate::from_ymd_opt(yr, 1, 1)?.and_hms_opt(0, 0, 0)?.and_utc().timestamp();
    let secs = jan1 + (doy - 1) * 86400 + hh * 3600 + mm * 60 + ss_i;
    Some((secs * 1_000_000_000 + us * 1000, [f[0], f[1], f[2]]))
}

/// _meme_first_state：檔內第一筆狀態向量
pub fn first_state(text: &str) -> Option<(i64, [f64; 3])> {
    text.lines().find_map(|l| parse_state_line(l.trim()))
}

fn utc(ns: i64) -> UtcTime {
    let d = ns.div_euclid(NS_DAY);
    UtcTime { mjd: MJD_UNIX0 + d, sec: ns.rem_euclid(NS_DAY) as f64 * 1e-9 }
}

pub struct MemeCmp {
    pub n_files: usize,
    /// 相對第一筆 MEME 的時數
    pub age_h: Vec<f64>,
    pub err_km: Vec<f64>,
    pub median: f64,
    pub p95: f64,
}

/// numpy.percentile（linear）
fn percentile(v: &[f64], q: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    if s.is_empty() { return f64::NAN; }
    let pos = q / 100.0 * (s.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    s[lo] + (s[hi] - s[lo]) * (pos - lo as f64)
}

/// MEME 第一筆狀態序列（已排序、限 72 小時）對 TLE 傳播的位置差
pub fn compare(states: &[(i64, [f64; 3])], tles: &[Tle], eop: &dyn EopSource) -> anyhow::Result<Option<MemeCmp>> {
    let mut st: Vec<(i64, [f64; 3])> = states.to_vec();
    st.sort_by_key(|s| s.0);
    let Some(&(t0, _)) = st.first() else { return Ok(None) };
    st.retain(|s| s.0 <= t0 + 72 * 3_600_000_000_000);
    let tl: Vec<&Tle> = tles.iter().filter(|t| t.line1.is_some() && t.line2.is_some()).collect();
    if tl.is_empty() { return Ok(None); }
    let mut age_h = Vec::new();
    let mut err = Vec::new();
    let mut cache: Option<(usize, Sgp4Sat)> = None;
    for &(t, r_m) in &st {
        // searchsorted(side=right) − 1，夾在 [0, n−1]
        let idx = tl.partition_point(|x| x.epoch_ns <= t).saturating_sub(1).min(tl.len() - 1);
        if cache.as_ref().map(|c| c.0) != Some(idx) {
            match Sgp4Sat::from_tle(tl[idx].line1.as_deref().unwrap(), tl[idx].line2.as_deref().unwrap()) {
                Ok(s) => cache = Some((idx, s)),
                Err(_) => { cache = None; continue; }
            }
        }
        let Some((_, sat)) = cache.as_ref() else { continue };
        let ut = utc(t);
        let Ok((r, v)) = sat.teme(&ut) else { continue };
        let (rg, _) = teme_to_gcrf(r, v, &earth_rotation(&ut, eop)?);
        let d = ((rg[0] - r_m[0]).powi(2) + (rg[1] - r_m[1]).powi(2) + (rg[2] - r_m[2]).powi(2)).sqrt();
        age_h.push((t - t0) as f64 / 3.6e12);
        err.push(d);
    }
    if err.is_empty() { return Ok(None); }
    Ok(Some(MemeCmp { n_files: states.len(), median: percentile(&err, 50.0), p95: percentile(&err, 95.0), age_h, err_km: err }))
}

/// 讀目錄內所有 .txt（依檔名排序）的第一筆狀態
pub fn load_states(dir: &Path) -> Vec<(i64, [f64; 3])> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt")).collect()).unwrap_or_default();
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    files.iter().filter_map(|f| {
        // 只讀檔頭（第一筆狀態在前幾行）
        use std::io::Read;
        let mut buf = vec![0u8; 4096];
        let n = std::fs::File::open(f).and_then(|mut h| h.read(&mut buf)).ok()?;
        first_state(&String::from_utf8_lossy(&buf[..n]))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_meme_line() {
        let l = "2026122105442.000 -1179.5908952055 -6604.3126773202 -646.4427831691 4.6473880690 -0.2377717110 -6.1256831288";
        let (t, r) = parse_state_line(l).unwrap();
        let dt = chrono::DateTime::from_timestamp_nanos(t);
        assert_eq!(dt.to_rfc3339(), "2026-05-02T10:54:42+00:00");
        assert_eq!(r, [-1179.5908952055, -6604.3126773202, -646.4427831691]);
        assert!(parse_state_line("4.7091744660e-07 -4.0173765216e-07 8.17e-07 1e-10 7.9e-12 1.28e-06 8.45e-10").is_none());
        assert!(first_state("created:2026-05-02 11:11:29 UTC\nUVW\n").is_none());
        assert!((percentile(&[1.0, 2.0, 3.0, 4.0], 95.0) - 3.85).abs() < 1e-12);
    }
}
