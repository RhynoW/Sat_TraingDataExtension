//! TLE 目錄：每顆追蹤衛星保存三種來源，依設定挑一組使用。
//!
//! - celestrak：`gp.php?CATNR=<NORAD>&FORMAT=tle` 逐顆下載（新增衛星時立刻抓；之後每 2 小時一次，遵守 CelesTrak
//!   「同一份資料 2 小時內不要重抓」的要求；手動強制更新也至少間隔 60 秒）
//! - agi：使用中 AGI DataUpdate.zip 的 `Databases/Satellite/stkAllTLE.tce`
//! - manual：使用者貼上的 TLE（例如 B5G 衛星發射前的設計軌道、或 TASA 提供的初始軌道），有的話一律優先
//!
//! 選用規則（tle_pref）：newest＝celestrak 與 agi 取曆元較新者；agi／celestrak＝指定來源優先，沒有才用另一個。

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TleRec {
    pub name: String,
    pub l1: String,
    pub l2: String,
    pub epoch: String,
    pub fetched: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SatEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub celestrak: Option<TleRec>,
    #[serde(default)]
    pub agi: Option<TleRec>,
    #[serde(default)]
    pub manual: Option<TleRec>,
    #[serde(default)]
    pub ct_last_try: Option<String>,
    #[serde(default)]
    pub ct_error: Option<String>,
}

pub type Cache = BTreeMap<u32, SatEntry>;

/// TLE 第一行的曆元（UTC）
pub fn tle_epoch(l1: &str) -> Option<DateTime<Utc>> {
    let s = l1.get(18..32)?.trim();
    let yy: i32 = s.get(..2)?.parse().ok()?;
    let doy: f64 = s.get(2..)?.trim().parse().ok()?;
    let year = if yy < 57 { 2000 + yy } else { 1900 + yy };
    let d0 = NaiveDate::from_ymd_opt(year, 1, 1)?.and_hms_opt(0, 0, 0)?;
    let t = d0 + Duration::microseconds(((doy - 1.0) * 86400e6).round() as i64);
    Some(DateTime::from_naive_utc_and_offset(t, Utc))
}

pub fn norad_of(l1: &str) -> Option<u32> {
    let s = l1.get(2..7)?.trim();
    // Alpha-5（A0001…）不支援，這裡只收純數字
    s.parse().ok()
}

fn valid_pair(l1: &str, l2: &str) -> bool {
    l1.len() >= 68 && l2.len() >= 68 && l1.starts_with("1 ") && l2.starts_with("2 ") && l1.get(2..7) == l2.get(2..7)
}

/// 解析 TLE 文字（二行或三行格式混合皆可）→ (NORAD, 名稱, l1, l2)
pub fn parse_tle_text(text: &str) -> Vec<(u32, String, String, String)> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches(['\r', ' ', '\t'])).filter(|l| !l.trim().is_empty()).collect();
    let mut out = vec![];
    let mut i = 0;
    while i + 1 < lines.len() {
        let (a, b) = (lines[i].trim_start(), lines[i + 1].trim_start());
        if valid_pair(a, b) {
            let name = if i > 0 && !lines[i - 1].trim_start().starts_with("1 ") && !lines[i - 1].trim_start().starts_with("2 ") {
                lines[i - 1].trim().trim_start_matches("0 ").to_string()
            } else {
                String::new()
            };
            if let Some(n) = norad_of(a) {
                out.push((n, name, a.to_string(), b.to_string()));
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

pub fn rec(name: &str, l1: &str, l2: &str) -> Option<TleRec> {
    let ep = tle_epoch(l1)?;
    crate::geo::Propagator::from_tle(l1, l2)?;
    Some(TleRec {
        name: name.to_string(),
        l1: l1.to_string(),
        l2: l2.to_string(),
        epoch: ep.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        fetched: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    })
}

/// 依規則挑出使用的 TLE 與來源名稱
pub fn choose<'a>(e: &'a SatEntry, pref: &str) -> Option<(&'a TleRec, &'static str)> {
    if let Some(m) = &e.manual {
        return Some((m, "manual"));
    }
    let c = e.celestrak.as_ref().map(|r| (r, "celestrak"));
    let a = e.agi.as_ref().map(|r| (r, "agi"));
    match pref {
        "agi" => a.or(c),
        "celestrak" => c.or(a),
        _ => match (c, a) {
            (Some(x), Some(y)) => Some(if y.0.epoch > x.0.epoch { y } else { x }),
            (x, y) => x.or(y),
        },
    }
}

pub fn load(path: &std::path::Path) -> Cache {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(path: &std::path::Path, c: &Cache) {
    if let Err(e) = crate::config::write_atomic(path, &serde_json::to_vec_pretty(c).unwrap_or_default()) {
        crate::config::log("warn", format!("tle_cache.json 寫入失敗：{e}"));
    }
}

pub fn celestrak_base() -> String {
    std::env::var("B5GGS_CELESTRAK_BASE").unwrap_or_else(|_| "https://celestrak.org".into())
}

/// 是否該向 CelesTrak 重抓（自動：2 小時；強制：60 秒）
pub fn ct_due(e: &SatEntry, force: bool) -> bool {
    let gap = if force { Duration::seconds(60) } else { Duration::hours(2) };
    match e.ct_last_try.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()) {
        Some(t) => Utc::now() - t.with_timezone(&Utc) >= gap,
        None => true,
    }
}

pub enum CtResult {
    Ok(TleRec),
    NotFound,
    Err(String),
}

pub async fn fetch_celestrak(client: &reqwest::Client, norad: u32) -> CtResult {
    let url = format!("{}/NORAD/elements/gp.php?CATNR={norad}&FORMAT=tle", celestrak_base());
    let r = match client.get(&url).send().await {
        Ok(r) => r,
        Err(e) => return CtResult::Err(format!("無法連線：{e}")),
    };
    if !r.status().is_success() {
        return CtResult::Err(format!("HTTP {}", r.status()));
    }
    let t = match r.text().await {
        Ok(t) => t,
        Err(e) => return CtResult::Err(e.to_string()),
    };
    match parse_tle_text(&t).into_iter().find(|x| x.0 == norad) {
        Some((_, name, l1, l2)) => match rec(&name, &l1, &l2) {
            Some(r) => CtResult::Ok(r),
            None => CtResult::Err("TLE 無法傳播".into()),
        },
        None if t.contains("No GP data") || t.trim().is_empty() => CtResult::NotFound,
        None => CtResult::Err("回應不是 TLE".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L1: &str = "1 42920U 17049A   26347.50000000  .00000100  00000-0  20000-4 0  9990";
    const L2: &str = "2 42920  98.2800 100.0000 0001000  90.0000 270.0000 14.50000000 99990";

    #[test]
    fn epoch_and_parse() {
        let e = tle_epoch(L1).unwrap();
        assert_eq!(e.to_rfc3339_opts(chrono::SecondsFormat::Secs, true), "2026-12-13T12:00:00Z");
        let v = parse_tle_text(&format!("FORMOSAT-5\n{L1}\n{L2}\n"));
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].0, 42920);
        assert_eq!(v[0].1, "FORMOSAT-5");
        let v2 = parse_tle_text(&format!("{L1}\r\n{L2}\r\n"));
        assert_eq!(v2[0].1, "");
    }

    #[test]
    fn choose_newest() {
        let mut e = SatEntry::default();
        let mut a = rec("A", L1, L2).unwrap();
        let mut c = a.clone();
        a.epoch = "2026-12-14T00:00:00Z".into();
        c.epoch = "2026-12-13T00:00:00Z".into();
        e.agi = Some(a);
        e.celestrak = Some(c);
        assert_eq!(choose(&e, "newest").unwrap().1, "agi");
        assert_eq!(choose(&e, "celestrak").unwrap().1, "celestrak");
    }
}
