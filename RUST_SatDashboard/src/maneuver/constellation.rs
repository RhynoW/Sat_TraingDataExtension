//! ⑦ 星系級異常分析：軌道面 Δi 標準差、同日批量機動、陣型相位誤差。
//! 對照 constellation_anomaly.py（analyze、load_constellation）與 app 的 _detect_constellation／_cached_constellation。
//! Python 2026-12-28 起三張表改穩定排序、載入加 sma_km 次序鍵。比對基準：testdata/maneuver/tools/constellation.json。

use super::features::py_round;
use super::num::{median, np_sum};
use super::tle::utc_date;
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap, HashSet};

/// 已知星系 → object_name LIKE 樣式（順序即偵測優先序，同 Python dict）
pub const CONSTELLATIONS: [(&str, &str); 21] = [
    ("Starlink", "%STARLINK-%"), ("OneWeb", "%ONEWEB%"), ("Kuiper", "%KUIPER%"),
    ("Qianfan", "%QIANFAN%"), ("Yaogan", "%YAOGAN%"), ("Flock", "%FLOCK%"),
    ("Iridium", "%IRIDIUM%"), ("Globalstar", "%GLOBALSTAR%"), ("Spire", "%LEMUR%"),
    ("Orbcomm", "%ORBCOMM%"), ("Gaofen", "%GAOFEN%"), ("Hawk", "%HAWK%"),
    ("Fengyun", "%FENGYUN%"), ("Tianqi", "%TIANQI%"), ("Jilin", "%JILIN%"),
    ("Tianhui", "%TIANHUI%"), ("SpaceMobile", "%SPACEMOBILE%"), ("NuSat", "%NUSAT%"),
    ("SkySat", "%SKYSAT%"), ("Pelican", "%PELICAN%"), ("RapidEye", "%RAPIDEYE%"),
];
/// ② 單步 |Δa| 判顯著機動門檻（km）
pub const DA_MANEUVER_KM: f64 = 2.0;
/// 傾角殼層分群間隙（度）
pub const SHELL_GAP_DEG: f64 = 0.5;
/// 殼層內 RAAN 平面分箱寬（度）
pub const RAAN_BIN_DEG: f64 = 5.0;

/// 一筆星系 TLE（raw_tle_archive）；缺值為 NaN
#[derive(Debug, Clone)]
pub struct CRow {
    pub norad: u32,
    pub epoch_ns: i64,
    pub sma_km: f64,
    pub inc_deg: f64,
    pub raan_deg: f64,
    pub argp_deg: f64,
    pub ma_deg: f64,
}

/// 每顆首／末快照（已去除 raan、inc1、u 任一為 NaN 者）
#[derive(Debug, Clone)]
pub struct Snap {
    pub norad: u32,
    pub inc0: f64,
    pub inc1: f64,
    pub raan: f64,
    pub sma1: f64,
    pub di: f64,
    pub u: f64,
    pub plane: String,
}

#[derive(Debug, Clone)]
pub struct PlaneRow {
    pub plane: String,
    pub n: usize,
    pub raan_mean: f64,
    pub inc_mean: f64,
    pub di_std_deg: f64,
    pub di_absmax_deg: f64,
    pub flag_plane_incoherent: bool,
}

#[derive(Debug, Clone)]
pub struct BatchRow {
    pub day: NaiveDate,
    pub n_maneuvering: usize,
    pub flag_batch: bool,
}

#[derive(Debug, Clone)]
pub struct FormationRow {
    pub plane: String,
    pub n: usize,
    pub slot_deg: f64,
    pub phase_resid_std_deg: f64,
    pub n_outliers: usize,
}

#[derive(Debug, Clone)]
pub struct ConstellationResult {
    pub snap: Vec<Snap>,
    /// 依 di_std_deg 降冪（同值保留平面名稱順序）
    pub planes: Vec<PlaneRow>,
    /// 依 n_maneuvering 降冪（同值依日期）
    pub batch: Vec<BatchRow>,
    /// 依 phase_resid_std_deg 降冪
    pub formation: Vec<FormationRow>,
    pub k: f64,
}

/// Python／numpy 的 x % m（m>0）：結果與 m 同號，0 為 +0.0
pub fn py_mod(x: f64, m: f64) -> f64 {
    let r = x % m;
    if r != 0.0 {
        if (m < 0.0) != (r < 0.0) { r + m } else { r }
    } else {
        0.0f64.copysign(m)
    }
}

/// Python max(a, b)：b > a 才取 b（NaN 時保留 a）
fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// 母體標準差（pandas／numpy，ddof=0，成對加總）
pub fn std0(x: &[f64]) -> f64 {
    let n = x.len() as f64;
    let m = np_sum(x) / n;
    let sq: Vec<f64> = x.iter().map(|v| (v - m) * (v - m)).collect();
    (np_sum(&sq) / n).sqrt()
}

fn mean(x: &[f64]) -> f64 {
    np_sum(x) / x.len() as f64
}

/// 1D 間隙分群：排序後相鄰差 > gap 換群；回傳與輸入等長標籤
pub fn gap_cluster(x: &[f64], gap: f64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..x.len()).collect();
    order.sort_by(|&a, &b| x[a].partial_cmp(&x[b]).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![0usize; x.len()];
    let mut cur = 0;
    for i in 1..order.len() {
        if x[order[i]] - x[order[i - 1]] > gap {
            cur += 1;
        }
        out[order[i]] = cur;
    }
    out
}

/// 軌道面 id = "S{傾角殼層}-R{RAAN 5° 分箱}"
pub fn assign_planes(inc: &[f64], raan: &[f64]) -> Vec<String> {
    let shell = gap_cluster(inc, SHELL_GAP_DEG);
    shell.iter().zip(raan).map(|(s, r)| format!("S{s}-R{}", (py_mod(*r, 360.0) / RAAN_BIN_DEG).floor() as i64))
        .collect()
}

/// 依名稱判斷所屬星系（第一個樣式子字串命中者）
pub fn detect_constellation(name: &str) -> Option<&'static str> {
    let up = name.to_uppercase();
    CONSTELLATIONS.iter().find(|(_, pat)| up.contains(pat.trim_matches('%'))).map(|(cn, _)| *cn)
}

pub fn pattern_of(cn: &str) -> Option<&'static str> {
    CONSTELLATIONS.iter().find(|(c, _)| *c == cn).map(|(_, p)| *p)
}

/// 降冪穩定排序（NaN 殿後），同 pandas sort_values(ascending=False, kind="stable")
fn sort_desc_stable<T>(v: &mut [T], key: impl Fn(&T) -> f64) {
    v.sort_by(|a, b| {
        let (x, y) = (key(a), key(b));
        match (x.is_nan(), y.is_nan()) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            _ => y.partial_cmp(&x).unwrap(),
        }
    });
}

/// constellation_anomaly.analyze。`rows` 依 (norad, epoch) 排序（同 load_constellation）；
/// `k` 為批量門檻，None 時用 mean+3σ（σ 為 ddof=0）；結果為 0 或無批次時改 5。
/// Python 在平面數為 0 時會拋例外，這裡回傳空表。
pub fn analyze(rows: &[CRow], k: Option<f64>) -> ConstellationResult {
    // 每顆首／末快照：各欄各自取第一個／最後一個非 NaN（pandas groupby.first/last）
    struct Acc { inc0: f64, inc1: f64, raan: f64, argp: f64, ma: f64, sma1: f64 }
    let mut acc: BTreeMap<u32, Acc> = BTreeMap::new();
    for r in rows {
        let a = acc.entry(r.norad).or_insert(Acc { inc0: f64::NAN, inc1: f64::NAN, raan: f64::NAN, argp: f64::NAN,
                                                     ma: f64::NAN, sma1: f64::NAN });
        if a.inc0.is_nan() { a.inc0 = r.inc_deg; }
        let last = |slot: &mut f64, v: f64| if !v.is_nan() { *slot = v; };
        last(&mut a.inc1, r.inc_deg);
        last(&mut a.raan, r.raan_deg);
        last(&mut a.argp, r.argp_deg);
        last(&mut a.ma, r.ma_deg);
        last(&mut a.sma1, r.sma_km);
    }
    let mut snap: Vec<Snap> = acc.into_iter().filter_map(|(norad, a)| {
        let u = py_mod(a.argp + a.ma, 360.0);
        (!a.raan.is_nan() && !a.inc1.is_nan() && !u.is_nan()).then(|| Snap {
            norad, inc0: a.inc0, inc1: a.inc1, raan: a.raan, sma1: a.sma1, di: a.inc1 - a.inc0, u, plane: String::new(),
        })
    }).collect();
    let planes_id = assign_planes(&snap.iter().map(|s| s.inc1).collect::<Vec<_>>(),
                                  &snap.iter().map(|s| s.raan).collect::<Vec<_>>());
    for (s, p) in snap.iter_mut().zip(planes_id) {
        s.plane = p;
    }
    let mut groups: BTreeMap<&str, Vec<&Snap>> = BTreeMap::new();
    for s in &snap {
        groups.entry(s.plane.as_str()).or_default().push(s);
    }

    // ① 軌道面一致性
    let mut planes: Vec<PlaneRow> = groups.iter().filter(|(_, g)| g.len() >= 3).map(|(pid, g)| {
        let col = |f: fn(&Snap) -> f64| g.iter().map(|s| f(s)).collect::<Vec<f64>>();
        let di = col(|s| s.di);
        let absmax = di.iter().filter(|v| !v.is_nan()).fold(f64::NAN, |m, v| if m.is_nan() || v.abs() > m { v.abs() } else { m });
        PlaneRow {
            plane: pid.to_string(), n: g.len(),
            raan_mean: py_round(mean(&col(|s| s.raan)), 2),
            inc_mean: py_round(mean(&col(|s| s.inc1)), 3),
            di_std_deg: py_round(std0(&di), 4),
            di_absmax_deg: py_round(absmax, 4),
            flag_plane_incoherent: false,
        }
    }).collect();
    sort_desc_stable(&mut planes, |p| p.di_std_deg);
    if !planes.is_empty() {
        let v: Vec<f64> = planes.iter().map(|p| p.di_std_deg).collect();
        let thr = median(&v) + 3.0 * std0(&v);
        let thr = py_max(thr, 0.01);
        for p in &mut planes {
            p.flag_plane_incoherent = p.di_std_deg > thr;
        }
    }

    // ② 批量機動：同顆相鄰 Δa（列順序），|Δa| > 2 km 的 UTC 日期 → 不重複顆數
    let mut prev: HashMap<u32, f64> = HashMap::new();
    let mut by_day: BTreeMap<NaiveDate, HashSet<u32>> = BTreeMap::new();
    for r in rows {
        if let Some(p) = prev.insert(r.norad, r.sma_km) {
            if (r.sma_km - p).abs() > DA_MANEUVER_KM {
                by_day.entry(utc_date(r.epoch_ns)).or_default().insert(r.norad);
            }
        }
    }
    let mut batch: Vec<BatchRow> = by_day.into_iter()
        .map(|(day, s)| BatchRow { day, n_maneuvering: s.len(), flag_batch: false }).collect();
    batch.sort_by(|a, b| b.n_maneuvering.cmp(&a.n_maneuvering));
    let mut kk = k;
    if kk.is_none() && !batch.is_empty() {
        let v: Vec<f64> = batch.iter().map(|b| b.n_maneuvering as f64).collect();
        kk = Some(mean(&v) + 3.0 * std0(&v));
    }
    // Python `K = K or 5`：None 或 0 → 5（NaN 為真值，保留）
    let k = match kk { Some(x) if x != 0.0 => x, _ => 5.0 };
    for b in &mut batch {
        b.flag_batch = b.n_maneuvering as f64 > k;
    }

    // ③ 陣型誤差
    let mut formation: Vec<FormationRow> = groups.iter().filter(|(_, g)| g.len() >= 4).map(|(pid, g)| {
        let mut u: Vec<f64> = g.iter().map(|s| s.u).collect();
        u.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = u.len();
        let mut ext = u.clone();
        ext.push(u[0] + 360.0);
        let gaps: Vec<f64> = ext.windows(2).map(|w| w[1] - w[0]).collect();
        let exp = median(&gaps);
        let resid: Vec<f64> = u.iter().enumerate()
            .map(|(i, &ui)| py_mod(ui - (u[0] + exp * i as f64) + 180.0, 360.0) - 180.0).collect();
        let rstd = std0(&resid);
        let lim = py_max(3.0 * rstd, 2.0);
        FormationRow {
            plane: pid.to_string(), n, slot_deg: py_round(exp, 2), phase_resid_std_deg: py_round(rstd, 3),
            n_outliers: resid.iter().filter(|r| r.abs() > lim).count(),
        }
    }).collect();
    sort_desc_stable(&mut formation, |f| f.phase_resid_std_deg);

    ConstellationResult { snap, planes, batch, formation, k }
}

/// 有無欄位（slim DB 的 raw_tle_archive 無 object_name）
fn has_column(con: &duckdb::Connection, table: &str, col: &str) -> bool {
    con.query_row(
        "SELECT count(*) FROM information_schema.columns WHERE table_name = ? AND column_name = ?",
        duckdb::params![table, col], |r| r.get::<_, i64>(0)).map(|n| n > 0).unwrap_or(false)
}

/// 名稱來源：完整版用 raw_tle_archive.object_name；slim 版改接 satcat.name
fn name_source(con: &duckdb::Connection) -> (&'static str, &'static str) {
    if has_column(con, "raw_tle_archive", "object_name") {
        ("raw_tle_archive r", "r.object_name")
    } else {
        ("raw_tle_archive r JOIN satcat s ON s.norad_id = r.norad_id", "s.name")
    }
}

/// 樣式最新 epoch（UTC 奈秒，微秒解析度）
pub fn max_epoch_ns(con: &duckdb::Connection, pattern: &str) -> anyhow::Result<Option<i64>> {
    let (from, name) = name_source(con);
    let v: Option<i64> = con.query_row(
        &format!("SELECT epoch_us(MAX(r.epoch_utc)) FROM {from} WHERE UPPER({name}) LIKE ?"),
        duckdb::params![pattern], |r| r.get(0))?;
    Ok(v.map(|us| us * 1000))
}

/// load_constellation：[d0, d1]（含兩端）內樣式命中且 sma_km 非 NULL 的 TLE，依 norad、epoch、sma_km 排序
pub fn load_constellation(con: &duckdb::Connection, pattern: &str, d0_ns: i64, d1_ns: i64) -> anyhow::Result<Vec<CRow>> {
    let (from, name) = name_source(con);
    let mut stmt = con.prepare(&format!(
        "SELECT r.norad_id, epoch_us(r.epoch_utc), r.sma_km, r.inclination_deg, r.raan_deg, r.argp_deg, r.mean_anomaly_deg \
         FROM {from} WHERE UPPER({name}) LIKE ? AND r.sma_km IS NOT NULL \
         AND r.epoch_utc BETWEEN make_timestamp(?) AND make_timestamp(?) ORDER BY r.norad_id, r.epoch_utc, r.sma_km"))?;
    let f = |r: &duckdb::Row, i: usize| -> duckdb::Result<f64> { Ok(r.get::<_, Option<f64>>(i)?.unwrap_or(f64::NAN)) };
    let rows = stmt.query_map(duckdb::params![pattern, d0_ns.div_euclid(1000), d1_ns.div_euclid(1000)], |r| {
        Ok(CRow {
            norad: r.get::<_, i64>(0)? as u32, epoch_ns: r.get::<_, i64>(1)? * 1000,
            sma_km: f(r, 2)?, inc_deg: f(r, 3)?, raan_deg: f(r, 4)?, argp_deg: f(r, 5)?, ma_deg: f(r, 6)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// app _cached_constellation：以星系最新 epoch 往前 `days` 天為窗；衛星 < 5 顆回 None。
/// 回傳 (結果, 衛星數, 窗起 ns, 窗迄 ns)。
pub fn run_constellation(con: &duckdb::Connection, cn: &str, days: i64)
    -> anyhow::Result<Option<(ConstellationResult, usize, i64, i64)>> {
    let pat = pattern_of(cn).ok_or_else(|| anyhow::anyhow!("未知星系 {cn}"))?;
    let Some(d1) = max_epoch_ns(con, pat)? else { return Ok(None) };
    let d0 = d1 - days * 86_400_000_000_000;
    let rows = load_constellation(con, pat, d0, d1)?;
    let nsat = rows.iter().map(|r| r.norad).collect::<HashSet<_>>().len();
    if nsat < 5 {
        return Ok(None);
    }
    Ok(Some((analyze(&rows, None), nsat, d0, d1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::golden::{f64s, i64s};
    use crate::maneuver::quality::test_util::golden;
    use serde_json::Value;

    fn rows_from(c: &Value) -> Vec<CRow> {
        let ids = i64s(&c["norad_id"]);
        let ep = i64s(&c["epoch_ns"]);
        let g = |k: &str| f64s(&c[k]);
        let (a, i, r, w, m) = (g("sma_km"), g("inclination_deg"), g("raan_deg"), g("argp_deg"), g("mean_anomaly_deg"));
        (0..ids.len()).map(|k| CRow { norad: ids[k] as u32, epoch_ns: ep[k], sma_km: a[k], inc_deg: i[k],
                                      raan_deg: r[k], argp_deg: w[k], ma_deg: m[k] }).collect()
    }

    /// 需本機全庫：load_constellation 與比對基準輸入逐列相同；slim DB（satcat.name）也能載入。
    /// 執行：cargo test --release --bin SatDashboard constellation_loader -- --ignored
    #[test]
    #[ignore]
    fn constellation_loader_full_db() {
        let root = crate::maneuver::golden::dir().join("../../..");
        let con = crate::index::open_ro(&root.join("space_db.duckdb")).unwrap();
        let g = golden("constellation");
        for c in g["cases"].as_array().unwrap().iter().filter(|c| c["pattern"].is_string()) {
            let pat = c["pattern"].as_str().unwrap();
            let want = rows_from(&c["input"]);
            let d1 = max_epoch_ns(&con, pat).unwrap().unwrap();
            let days = if c["constellation"] == "Kuiper" { 5 } else { 7 };
            let got = load_constellation(&con, pat, d1 - days * 86_400_000_000_000, d1).unwrap();
            assert_eq!(got.len(), want.len(), "{pat}");
            for (a, b) in got.iter().zip(&want) {
                assert_eq!((a.norad, a.epoch_ns), (b.norad, b.epoch_ns), "{pat}");
                assert!(a.sma_km == b.sma_km && (a.raan_deg == b.raan_deg || a.raan_deg.is_nan()), "{pat}");
            }
        }
        let slim = root.join("scenario-advanced01/DB/space_db_slim.duckdb");
        if slim.exists() {
            let con = crate::index::open_ro(&slim).unwrap();
            let r = run_constellation(&con, "Iridium", 7).unwrap();
            let (res, nsat, _, _) = r.expect("slim DB Iridium");
            eprintln!("slim DB Iridium 7 天：{nsat} 顆、平面 {}", res.planes.len());
        }
    }

    fn eq(a: f64, b: &Value) -> bool {
        match b.as_f64() { Some(b) => a == b, None => a.is_nan() }
    }

    #[test]
    fn analyze_matches_python() {
        let g = golden("constellation");
        let mut tot = (0, 0, 0, 0);
        for c in g["cases"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            let rows = rows_from(&c["input"]);
            let res = analyze(&rows, c["K_in"].as_f64());
            let s = &c["snap"];
            assert_eq!(res.snap.iter().map(|x| x.norad as i64).collect::<Vec<_>>(), i64s(&s["norad_id"]), "{name} snap");
            for (k, x) in res.snap.iter().enumerate() {
                assert!(eq(x.di, &s["di"][k]) && eq(x.u, &s["u"][k]), "{name} snap #{k}");
                assert_eq!(x.plane, s["plane"][k].as_str().unwrap(), "{name} plane #{k}");
            }
            let p = &c["planes"];
            assert_eq!(res.planes.len(), p["plane"].as_array().unwrap().len(), "{name} planes");
            for (k, x) in res.planes.iter().enumerate() {
                assert_eq!(x.plane, p["plane"][k].as_str().unwrap(), "{name} planes #{k}");
                assert_eq!(x.n as u64, p["n"][k].as_u64().unwrap());
                assert!(eq(x.raan_mean, &p["raan_mean"][k]) && eq(x.inc_mean, &p["inc_mean"][k])
                        && eq(x.di_std_deg, &p["di_std_deg"][k]) && eq(x.di_absmax_deg, &p["di_absmax_deg"][k]),
                        "{name} planes #{k} {x:?}");
                assert_eq!(x.flag_plane_incoherent, p["flag"][k].as_bool().unwrap(), "{name} planes flag #{k}");
            }
            let b = &c["batch"];
            assert_eq!(res.batch.len(), b["day"].as_array().unwrap().len(), "{name} batch");
            for (k, x) in res.batch.iter().enumerate() {
                assert_eq!(x.day.to_string(), b["day"][k].as_str().unwrap(), "{name} batch #{k}");
                assert_eq!(x.n_maneuvering as u64, b["n"][k].as_u64().unwrap());
                assert_eq!(x.flag_batch, b["flag"][k].as_bool().unwrap());
            }
            assert_eq!(res.k, c["K"].as_f64().unwrap(), "{name} K");
            let f = &c["formation"];
            assert_eq!(res.formation.len(), f["plane"].as_array().unwrap().len(), "{name} formation");
            for (k, x) in res.formation.iter().enumerate() {
                assert_eq!(x.plane, f["plane"][k].as_str().unwrap(), "{name} formation #{k}");
                assert_eq!((x.n as u64, x.n_outliers as u64), (f["n"][k].as_u64().unwrap(), f["n_outliers"][k].as_u64().unwrap()));
                assert!(eq(x.slot_deg, &f["slot_deg"][k]) && eq(x.phase_resid_std_deg, &f["phase_resid_std_deg"][k]),
                        "{name} formation #{k} {x:?}");
            }
            tot.0 += rows.len();
            tot.1 += res.planes.len();
            tot.2 += res.batch.len();
            tot.3 += res.formation.len();
        }
        eprintln!("星系異常：{} 筆 TLE → 平面 {}、批量日 {}、陣型 {} 列全部相同", tot.0, tot.1, tot.2, tot.3);
        for d in g["detect"].as_array().unwrap() {
            assert_eq!(detect_constellation(d[0].as_str().unwrap()), d[1].as_str(), "{d}");
        }
        let cs: Vec<(String, String)> = g["constellations"].as_array().unwrap().iter()
            .map(|p| (p[0].as_str().unwrap().into(), p[1].as_str().unwrap().into())).collect();
        assert_eq!(cs, CONSTELLATIONS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>());
    }
}
