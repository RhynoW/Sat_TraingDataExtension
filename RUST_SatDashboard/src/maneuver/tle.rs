//! P1 資料層：TLE 序列、期間篩選與去重、F10.7 查表。
//! 對照 maneuver_report_builder.load_tle／build_report_data／load_f107。

use chrono::{DateTime, NaiveDate, Utc};
use std::collections::HashMap;

pub const R_E: f64 = 6378.137;

/// 一筆 TLE（raw_tle_archive 欄位）；bstar 缺值為 NaN。
#[derive(Debug, Clone)]
pub struct Tle {
    /// UTC 奈秒
    pub epoch_ns: i64,
    pub sma_km: f64,
    pub inc_deg: f64,
    pub ecc: f64,
    pub raan_deg: f64,
    pub argp_deg: f64,
    pub ma_deg: f64,
    /// 平均運動（圈／日）
    pub mean_motion: f64,
    pub bstar: f64,
    pub line1: Option<String>,
    pub line2: Option<String>,
}

/// 讀取單顆衛星全部 TLE。同一 epoch 多筆時固定順序：epoch、line1、line2（NULL 殿後）、sma_km
/// （與 maneuver_report_builder.load_tle 相同，2026-11-30）。epoch 以微秒取出再轉奈秒，與 pandas 相同。
pub fn load_tle(con: &duckdb::Connection, norad: u32) -> anyhow::Result<Vec<Tle>> {
    let mut stmt = con.prepare(
        "SELECT epoch_us(epoch_utc), sma_km, inclination_deg, eccentricity, raan_deg, argp_deg, mean_anomaly_deg, \
         mean_motion, bstar, line1, line2 FROM raw_tle_archive WHERE norad_id = ? \
         ORDER BY epoch_utc, line1 NULLS LAST, line2 NULLS LAST, sma_km")?;
    let f = |r: &duckdb::Row, i: usize| -> duckdb::Result<f64> { Ok(r.get::<_, Option<f64>>(i)?.unwrap_or(f64::NAN)) };
    let rows = stmt.query_map(duckdb::params![norad as i64], |r| {
        Ok(Tle {
            epoch_ns: r.get::<_, i64>(0)? * 1000,
            sma_km: f(r, 1)?, inc_deg: f(r, 2)?, ecc: f(r, 3)?, raan_deg: f(r, 4)?, argp_deg: f(r, 5)?,
            ma_deg: f(r, 6)?, mean_motion: f(r, 7)?, bstar: f(r, 8)?, line1: r.get(9)?, line2: r.get(10)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn utc_date(ns: i64) -> NaiveDate {
    DateTime::<Utc>::from_timestamp_nanos(ns).date_naive()
}

/// 期間篩選：UTC 日期落在 [d0, d1]（含兩端），保留原順序。
pub fn window(rows: &[Tle], d0: NaiveDate, d1: NaiveDate) -> Vec<Tle> {
    rows.iter().filter(|t| { let d = utc_date(t.epoch_ns); d >= d0 && d <= d1 }).cloned().collect()
}

/// 報表用去重（build_report_data）：依 epoch 穩定排序，與下一筆相距 < 1 秒者捨棄（保留較後一筆）。
pub fn dedup_near(rows: &[Tle]) -> Vec<Tle> {
    let mut v = rows.to_vec();
    v.sort_by_key(|t| t.epoch_ns); // sort_by_key 為穩定排序，同 pandas kind="stable"
    let n = v.len();
    let keep: Vec<bool> = (0..n).map(|i| i + 1 >= n || (v[i + 1].epoch_ns - v[i].epoch_ns) as f64 / 1e9 >= 1.0)
        .collect();
    v.into_iter().zip(keep).filter_map(|(t, k)| k.then_some(t)).collect()
}

/// F10.7 日值表（f107_cache.csv：epoch,f107）。同一日期多列時取最後一筆（同 Python dict(zip())）。
#[derive(Debug, Clone, Default)]
pub struct F107 {
    map: HashMap<NaiveDate, f64>,
}

impl F107 {
    pub fn from_csv(text: &str) -> Self {
        let mut map = HashMap::new();
        for line in text.lines().skip(1) {
            let mut it = line.split(',');
            let (Some(d), Some(v)) = (it.next(), it.next()) else { continue };
            // pandas to_datetime 後 strftime("%Y-%m-%d")：只取日期部分
            let d = d.trim();
            let Ok(date) = NaiveDate::parse_from_str(d.get(..10).unwrap_or(d), "%Y-%m-%d") else { continue };
            let v = v.trim().parse::<f64>().unwrap_or(f64::NAN);
            map.insert(date, v);
        }
        Self { map }
    }

    /// 該 UTC 日的 F10.7；無資料為 NaN
    pub fn get(&self, ns: i64) -> f64 {
        self.map.get(&utc_date(ns)).copied().unwrap_or(f64::NAN)
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
pub mod test_util {
    use super::*;
    use crate::maneuver::golden::{col, f64s, i64s};
    use serde_json::Value;

    /// 比對基準 input.tle_window → Vec<Tle>
    pub fn rows_from(df: &Value) -> Vec<Tle> {
        let ep = i64s(col(df, "epoch_ns"));
        let g = |k: &str| f64s(col(df, k));
        let (a, i, e, r, w, m, b) = (g("sma_km"), g("inclination_deg"), g("eccentricity"), g("raan_deg"),
                                     g("argp_deg"), g("mean_anomaly_deg"), g("bstar"));
        let mm = g("mean_motion");
        let l1 = col(df, "line1").as_array().cloned().unwrap_or_default();
        let l2 = col(df, "line2").as_array().cloned().unwrap_or_default();
        (0..ep.len()).map(|k| Tle {
            epoch_ns: ep[k], sma_km: a[k], inc_deg: i[k], ecc: e[k], raan_deg: r[k], argp_deg: w[k], ma_deg: m[k], mean_motion: mm[k],
            bstar: b[k],
            line1: l1.get(k).and_then(|v| v.as_str()).map(str::to_string),
            line2: l2.get(k).and_then(|v| v.as_str()).map(str::to_string),
        }).collect()
    }

    pub fn f107_ref() -> F107 {
        F107::from_csv(&std::fs::read_to_string(crate::maneuver::golden::dir().join("ref/f107_cache.csv")).unwrap())
    }

    pub fn dates(c: &Value) -> (NaiveDate, NaiveDate) {
        let p = |k: &str| NaiveDate::parse_from_str(c[k].as_str().unwrap(), "%Y-%m-%d").unwrap();
        (p("start_date"), p("end_date"))
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::*;
    use super::*;
    use crate::maneuver::golden::{case_ids, load_case};

    /// 需本機全庫（repo 根目錄 space_db.duckdb）：load_tle 期間內列與比對基準輸入逐列相同。
    /// 執行：cargo test --release --bin SatDashboard load_tle_matches -- --ignored
    #[test]
    #[ignore]
    fn load_tle_matches_full_db() {
        let db = crate::maneuver::golden::dir().join("../../../space_db.duckdb");
        let con = duckdb::Connection::open_with_flags(&db, duckdb::Config::default()
            .access_mode(duckdb::AccessMode::ReadOnly).unwrap()).unwrap();
        for id in case_ids() {
            let c = load_case(id);
            let (d0, d1) = dates(&c);
            let got = window(&load_tle(&con, id).unwrap(), d0, d1);
            let want = rows_from(&c["input"]["tle_window"]);
            assert_eq!(got.len(), want.len(), "{id} 筆數");
            for (g, w) in got.iter().zip(&want) {
                assert_eq!((g.epoch_ns, g.line1.as_deref(), g.line2.as_deref()),
                           (w.epoch_ns, w.line1.as_deref(), w.line2.as_deref()), "{id}");
                assert!(g.sma_km == w.sma_km && (g.mean_motion == w.mean_motion || (g.mean_motion.is_nan() && w.mean_motion.is_nan())) && (g.bstar == w.bstar || (g.bstar.is_nan() && w.bstar.is_nan())), "{id}");
            }
        }
    }

    /// 去重後筆數與 Python 報表 n_tle／n_dup 相同
    #[test]
    fn dedup_matches_report() {
        for id in case_ids() {
            let c = load_case(id);
            let raw = rows_from(&c["input"]["tle_window"]);
            let (d0, d1) = dates(&c);
            let w = window(&raw, d0, d1);
            assert_eq!(w.len(), raw.len(), "{id}：期間篩選");
            let df = dedup_near(&w);
            let dq = &c["report"]["data_quality"];
            assert_eq!(df.len() as u64, dq["n_tle"].as_u64().unwrap(), "{id}：n_tle");
            assert_eq!((w.len() - df.len()) as u64, dq["n_dup"].as_u64().unwrap(), "{id}：n_dup");
        }
    }
}
