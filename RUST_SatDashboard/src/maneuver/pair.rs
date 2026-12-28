//! 任兩顆衛星的相對運動重建（conjunction_viz.compute_pair_series 的移植）：
//! 兩者 TLE 重疊時間窗內逐時刻以「最近 elset」SGP4 傳播，算相對距離、range-rate、
//! primary RTN 下 secondary 位置 (R,T,N) 與 secondary RTN 下 primary 位置 (R2,T2,N2)，
//! 以及雙物體平均高度序列（a−R⊕）。輸出 JSON 結構與 Python 相同（rel／altP／altS／meta／summary）。
//!
//! 逐位重現要點：
//! - TLE 讀取 `ORDER BY epoch_utc, line1`（DuckDB 同值順序不固定，Python 端同步加 line1 定序），同 epoch 留第一筆；
//! - 時刻以微秒整數累加；步長依 datetime.timedelta(minutes=float) 的微秒捨入（整數部分精確、小數部分四捨六入五成雙）；
//! - 最近 elset：|ep − t|（秒，float）最小者，同距離取第一個（numpy argmin）；
//! - SGP4 同 Python Satrec（WGS72、improved 模式、jdsatepochF 捨入 8 位），jday 同 sgp4.api.jday；
//! - Python 不檢查 TLE 校驗碼，sgp4 crate 會；校驗碼不符時改用重算後的校驗碼解析。

use super::drag::{jday, Satrec};
use super::features::py_round;
use serde_json::{json, Value};

pub const RE: f64 = 6378.137;
const US_PER_MIN: i64 = 60_000_000;
const US_PER_DAY: i64 = 86_400_000_000;

/// 一筆 elset（raw_tle_archive）
#[derive(Debug, Clone)]
pub struct Elset {
    pub epoch_us: i64,
    pub line1: String,
    pub line2: String,
    pub sma_km: f64,
}

/// 參數（預設同 Python compute_pair_series）
#[derive(Debug, Clone, Copy)]
pub struct PairOpts {
    /// 起訖（UTC 微秒）；None 用兩者 TLE 重疊窗
    pub start_us: Option<i64>,
    pub end_us: Option<i64>,
    pub step_min: f64,
    pub max_pts: usize,
    pub alt_pad_days: f64,
    /// 伺服器端上限：實際時間窗超過此天數回錯誤（Python 無此限制）
    pub max_span_days: Option<f64>,
}

impl Default for PairOpts {
    fn default() -> Self {
        PairOpts { start_us: None, end_us: None, step_min: 30.0, max_pts: 1400, alt_pad_days: 20.0, max_span_days: None }
    }
}

/// _load_tles：(去重後 elset, 名稱)；名稱取排序後最後一列 object_name，去掉 TLE line-0 分類碼「0 」
pub fn load_tles(con: &duckdb::Connection, nid: u32) -> anyhow::Result<(Vec<Elset>, Option<String>)> {
    let mut stmt = con.prepare(
        "SELECT epoch_us(epoch_utc), object_name, line1, line2, sma_km FROM raw_tle_archive \
         WHERE norad_id=? AND line1 IS NOT NULL AND sma_km IS NOT NULL ORDER BY epoch_utc, line1")?;
    let rows = stmt.query_map(duckdb::params![nid as i64], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get::<_, f64>(4)?))
    })?.collect::<Result<Vec<_>, _>>()?;
    if rows.is_empty() { return Ok((Vec::new(), None)); }
    let raw = rows.last().unwrap().1.clone().unwrap_or_else(|| "None".into());
    let name = strip_line0(raw.trim()).to_string();
    let mut out: Vec<Elset> = Vec::with_capacity(rows.len());
    for (ep, _, l1, l2, a) in rows {
        if out.last().is_some_and(|e| e.epoch_us == ep) { continue; }
        out.push(Elset { epoch_us: ep, line1: l1, line2: l2, sma_km: a });
    }
    Ok((out, Some(name)))
}

/// re.sub(r"^0\s+", "", s)
fn strip_line0(s: &str) -> &str {
    match s.strip_prefix('0') {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => s,
    }
}

/// TLE 校驗碼（第 69 欄）：前 68 字元數字和＋「-」計 1，取個位
fn with_checksum(line: &str) -> Option<String> {
    let b = line.as_bytes();
    if b.len() < 68 { return None; }
    let sum: u32 = b[..68].iter().map(|c| match c { b'-' => 1, b'0'..=b'9' => (c - b'0') as u32, _ => 0 }).sum();
    Some(format!("{}{}", std::str::from_utf8(&b[..68]).ok()?, sum % 10))
}

/// Satrec.twoline2rv（不檢查校驗碼，同 Python sgp4）
fn satrec(l1: &str, l2: &str) -> Option<Satrec> {
    Satrec::new(l1, l2).or_else(|| Satrec::new(&with_checksum(l1)?, &with_checksum(l2)?))
}

/// datetime.timedelta(<unit>=x) 的微秒數：整數部分精確，小數部分 × 單位後四捨六入五成雙
pub fn timedelta_us(x: f64, us_per_unit: i64) -> i64 {
    let ip = x.trunc();
    let fp = x - ip;
    ip as i64 * us_per_unit + (fp * us_per_unit as f64).round_ties_even() as i64
}

/// 自動步長（分）：max(step_min, span_min / max_pts)；span_min 同 pandas Timedelta.total_seconds()/60
pub fn auto_step(span_us: i64, step_min: f64, max_pts: usize) -> f64 {
    let span_min = (span_us as f64 / 1e6) / 60.0;
    let s = span_min / max_pts as f64;
    if s > step_min { s } else { step_min }
}

/// 從 lo 每 step 分一個時刻，t ≤ hi（微秒）
pub fn time_grid(lo: i64, hi: i64, step_min: f64) -> Vec<i64> {
    let d = timedelta_us(step_min, US_PER_MIN).max(1);
    let mut v = Vec::new();
    let mut t = lo;
    while t <= hi { v.push(t); t += d; }
    v
}

/// np.argmin(np.abs(ep_ts − t))：同距離取第一個
pub fn nearest(ep_ts: &[f64], t: f64) -> usize {
    let mut best = 0;
    let mut bd = f64::INFINITY;
    for (i, e) in ep_ts.iter().enumerate() {
        let d = (e - t).abs();
        if d < bd { bd = d; best = i; }
    }
    best
}

/// numpy dot（BLAS 累加器自 +0.0 起算：全為 −0 的乘積和得 +0，與 Python 同號）
fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 { 0.0 + a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn norm(a: &[f64; 3]) -> f64 { dot(a, a).sqrt() }
fn cross(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn scale(a: &[f64; 3], d: f64) -> [f64; 3] { [a[0] / d, a[1] / d, a[2] / d] }
fn sub(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }

/// _rtn_basis：R = r/|r|，N = (r×v)/|r×v|，T = N×R
pub fn rtn_basis(r: &[f64; 3], v: &[f64; 3]) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let rr = scale(r, norm(r));
    let h = cross(r, v);
    let n = scale(&h, norm(&h));
    let t = cross(&n, &rr);
    (rr, t, n)
}

fn parts(us: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp(us.div_euclid(1_000_000), (us.rem_euclid(1_000_000) * 1000) as u32).unwrap().naive_utc()
}

/// datetime.isoformat()（UTC，微秒為 0 時省略），sep 為日期時間分隔
fn iso(us: i64, sep: char) -> String {
    let t = parts(us);
    let frac = us.rem_euclid(1_000_000);
    let base = t.format(&format!("%Y-%m-%d{sep}%H:%M:%S")).to_string();
    if frac == 0 { base } else { format!("{base}.{frac:06}") }
}

/// rel／meta 用的時刻字串：isoformat 後 +00:00 → Z
pub fn iso_z(us: i64) -> String { format!("{}Z", iso(us, 'T')) }

/// str(pd.Timestamp)（錯誤訊息用）
fn ts_str(us: i64) -> String { format!("{}+00:00", iso(us, ' ')) }

struct Track {
    recs: Vec<Satrec>,
    ep: Vec<f64>,
}

impl Track {
    fn new(rows: &[Elset]) -> Self {
        let mut recs = Vec::with_capacity(rows.len());
        let mut ep = Vec::with_capacity(rows.len());
        for r in rows {
            if let Some(s) = satrec(&r.line1, &r.line2) {
                recs.push(s);
                ep.push(r.epoch_us as f64 / 1e6);
            }
        }
        Track { recs, ep }
    }

    /// _prop：最近 elset 傳播到 t（微秒）
    fn prop(&self, t_us: i64) -> Option<([f64; 3], [f64; 3])> {
        if self.recs.is_empty() { return None; }
        let j = nearest(&self.ep, t_us as f64 / 1e6);
        let (jd, fr) = jday(t_us * 1000);
        self.recs[j].sgp4_rv(jd, fr)
    }
}

fn presets(p: u32, s: u32) -> Option<Value> {
    match (p, s) {
        (58573, 59884) => Some(json!({
            "title": "Shenlong Spaceplane — Secondary Object Deployment & Re-approach",
            "subtitle": "China's reusable spaceplane 58573 released 59884 near 605 km on 24 May 2024, departed to ~1,700 km, then re-approached to 1.4 km in June — a drift reversal that requires thrust.",
            "events": [
                {"t": "2024-05-24T16:30Z", "label": "DEPLOY", "color": "--crit"},
                {"t": "2024-05-25T08:33Z", "label": "1ST OBS", "color": "--sec"},
                {"t": "2024-06-06T00:00Z", "label": "RE-APPROACH", "color": "--crit"},
                {"t": "2024-06-14T10:13Z", "label": "TCA 1.4 km", "color": "--crit"},
            ],
            "timeline": [
                {"d": "14 Dec 2023", "c": "", "t": "<b>Launch.</b> Shenlong (58573) reaches LEO on its third mission (CASC)."},
                {"d": "Jan–Feb 2024", "c": "", "t": "<b>Maneuvers.</b> Repeated orbit changes over the mission's first months."},
                {"d": "24 May 2024", "c": "crit", "t": "<b>Deployment.</b> Secondary released in a 16:30–22:50 UTC window near 605 km."},
                {"d": "25 May 2024", "c": "sec", "t": "<b>First elset.</b> Object G (59884) catalogued 15:13 UTC — ~9–16 h after separation."},
                {"d": "25 May–5 Jun", "c": "", "t": "<b>Departure.</b> Along-track separation grows steadily to ~1,720 km."},
                {"d": "6–8 Jun 2024", "c": "crit", "t": "<b>Re-approach.</b> Separation collapses 1,439 km → 5.9 km in ~3 days. Natural along-track drift is monotonic — reversing it requires thrust."},
                {"d": "8–18 Jun 2024", "c": "crit", "t": "<b>Proximity operations.</b> Held within ~2–80 km for ~10 days; closest approach 1.41 km on 14 Jun 10:13 UTC. HCW residual peaks at 13.0 km (75× the debris-calibrated baseline), along-track dominated (T 12.2 / N 0.13 km) — the signature of an in-plane burn."},
                {"d": "19 Jun–21 Jul", "c": "", "t": "<b>Departure again.</b> Separation grows to 13,704 km by 21 Jul 2024."},
            ],
        })),
        (58204, 43874) => Some(json!({
            "title": "TJS-10 × TJS-3 — GEO East-to-West Repositioning Past a Sister Satellite",
            "subtitle": "TJS-10 (58204) sat 170–360 km east of TJS-3 (43874) at 173°E through spring 2024, raised SMA twice on 15–16 May to drift west, passed TJS-3 at ~15 km on 16/17 May, braked on 18–19 May and settled ~65–85 km west — the checkout-like behaviour described by COMSPOC. Distances are SGP4/TLE-grade (km-level at GEO).",
            "events": [
                {"t": "2024-05-15T13:56Z", "label": "SMA +11 km", "color": "--sec"},
                {"t": "2024-05-16T20:10Z", "label": "TCA ~15 km", "color": "--crit"},
                {"t": "2024-05-18T14:13Z", "label": "SMA -11 km", "color": "--sec"},
                {"t": "2024-05-27T15:31Z", "label": "TRIM", "color": "--sec"},
            ],
            "timeline": [
                {"d": "3 Nov 2023", "c": "", "t": "<b>Launch.</b> TJS-10 (CZ-7A) to GEO; mission undisclosed. Co-planar with TJS-3 near 173°E."},
                {"d": "Mar–14 May 2024", "c": "", "t": "<b>East-side loiter.</b> 170–360 km east of TJS-3 (Δlon +0.2°→+0.5°)."},
                {"d": "15–16 May", "c": "sec", "t": "<b>Drift start.</b> Two SMA raises (+11.4 / +11.8 km) initiate westward drift."},
                {"d": "16–17 May", "c": "crit", "t": "<b>Fly-past.</b> Closest ~15 km at 20:10 UTC; TJS-10 crosses from east to west of TJS-3."},
                {"d": "18–19 May", "c": "sec", "t": "<b>Brake.</b> Two SMA lowers (−11.1 / −11.8 km); overshoot to ~320 km west."},
                {"d": "20–27 May", "c": "", "t": "<b>Drift back.</b> 320 → 110 km; 27 May trim (−4.9 / +10.5 km) halts drift."},
                {"d": "Jun–Jul 2024", "c": "", "t": "<b>Station.</b> Holds 65–85 km west of TJS-3; ~40 km daily oscillation is relative e/i, not thrust."},
            ],
        })),
        _ => None,
    }
}

fn num(x: f64) -> Value { if x.is_finite() { json!(x) } else { Value::Null } }

/// compute_pair_series：外層 Err 為系統錯誤；內層 Err 為 Python 的 ValueError（訊息相同，API 回 404）
pub fn compute_pair_series(con: &duckdb::Connection, primary: u32, secondary: u32, o: &PairOpts)
    -> anyhow::Result<Result<Value, String>> {
    let (p, pname) = load_tles(con, primary)?;
    let (s, sname) = load_tles(con, secondary)?;
    if p.is_empty() || s.is_empty() {
        let miss = if p.is_empty() { primary } else { secondary };
        return Ok(Err(format!("raw_tle_archive 無 NORAD {miss} 的 TLE（可先用 backfill_tle_history.py 回補）")));
    }
    let (p0, p1, s0, s1) = (p[0].epoch_us, p.last().unwrap().epoch_us, s[0].epoch_us, s.last().unwrap().epoch_us);
    let mut lo = p0.max(s0);
    let mut hi = p1.min(s1);
    if let Some(a) = o.start_us { lo = lo.max(a); }
    if let Some(b) = o.end_us { hi = hi.min(b); }
    if hi <= lo {
        return Ok(Err(format!("兩顆 TLE 無時間重疊（{primary}:{}~{} vs {secondary}:{}~{}）",
            ts_str(p0), ts_str(p1), ts_str(s0), ts_str(s1))));
    }
    if let Some(mx) = o.max_span_days {
        let days = (hi - lo) as f64 / US_PER_DAY as f64;
        if days > mx {
            return Ok(Err(format!("時間窗 {days:.0} 天超過上限 {mx:.0} 天，請指定 d0、d1 縮小範圍")));
        }
    }
    let step = auto_step(hi - lo, o.step_min, o.max_pts);

    let (tp, ts) = (Track::new(&p), Track::new(&s));
    let mut rel: Vec<Value> = Vec::new();
    let mut dists: Vec<f64> = Vec::new();
    let mut times: Vec<String> = Vec::new();
    for t in time_grid(lo, hi, step) {
        let (Some((rp, vp)), Some((rs, vs))) = (tp.prop(t), ts.prop(t)) else { continue };
        let dr = sub(&rs, &rp);
        let ndr = [-dr[0], -dr[1], -dr[2]];
        let (rp_, tp_, np_) = rtn_basis(&rp, &vp);
        let (rs_, ts_, ns_) = rtn_basis(&rs, &vs);
        let dist = norm(&dr);
        let rr = if dist > 0.0 { dot(&dr, &sub(&vs, &vp)) / dist } else { 0.0 };
        let d = py_round(dist, 3);
        let tz = iso_z(t);
        rel.push(json!({
            "t": tz, "d": d,
            "R": py_round(dot(&dr, &rp_), 3), "T": py_round(dot(&dr, &tp_), 3), "N": py_round(dot(&dr, &np_), 3),
            "R2": py_round(dot(&ndr, &rs_), 3), "T2": py_round(dot(&ndr, &ts_), 3), "N2": py_round(dot(&ndr, &ns_), 3),
            "rr": py_round(rr, 5),
        }));
        dists.push(d);
        times.push(tz);
    }

    // 高度序列（窗 ±pad）
    let pad = timedelta_us(o.alt_pad_days, US_PER_DAY);
    let (a0, a1) = (lo - pad, hi + pad);
    let alt = |rows: &[Elset]| -> (Vec<Value>, Vec<f64>) {
        let v: Vec<(i64, f64)> = rows.iter().filter(|r| r.epoch_us >= a0 && r.epoch_us <= a1 && !r.sma_km.is_nan())
            .map(|r| (r.epoch_us, py_round(r.sma_km - RE, 3))).collect();
        (v.iter().map(|(e, a)| json!({"t": iso_z(*e), "a": a})).collect(),
         v.iter().map(|x| x.1).collect())
    };
    let (alt_p, ap) = alt(&p);
    let (alt_s, as_) = alt(&s);

    if rel.is_empty() { return Ok(Err("無有效傳播點（TLE 可能不足或 SGP4 失敗）。".into())); }

    let mut imin = 0;
    for (i, d) in dists.iter().enumerate() { if *d < dists[imin] { imin = i; } }
    let dmax = dists.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let preset = presets(primary, secondary);
    let pg = |k: &str| preset.as_ref().and_then(|v| v.get(k)).cloned();
    let pname = pname.unwrap_or_else(|| format!("NORAD {primary}"));
    let sname = sname.unwrap_or_else(|| format!("NORAD {secondary}"));
    let meta = json!({
        "primId": primary, "secId": secondary,
        "primName": if pname.is_empty() { format!("NORAD {primary}") } else { pname.clone() },
        "secName": if sname.is_empty() { format!("NORAD {secondary}") } else { sname.clone() },
        "title": pg("title").unwrap_or_else(|| json!(format!("Relative Motion — {pname} × {sname}"))),
        "subtitle": pg("subtitle").unwrap_or_else(|| json!(format!("SGP4 reconstruction of the relative geometry between {primary} and {secondary}."))),
        "events": pg("events").unwrap_or_else(|| json!([{"t": times[imin], "label": "TCA", "color": "--crit"}])),
        "timeline": pg("timeline").unwrap_or_else(|| json!([])),
        "window": [times[0], times[times.len() - 1]],
    });
    // np.nanmax／nanmin：空序列為 [nan] → nan（Python 輸出 NaN，這裡輸出 null）
    let span = |a: &[f64]| -> f64 {
        let v: Vec<f64> = a.iter().cloned().filter(|x| !x.is_nan()).collect();
        if v.is_empty() { return f64::NAN; }
        v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min)
    };
    let last = |a: &[f64]| a.last().copied().unwrap_or(f64::NAN);
    let summary = json!({
        "n": rel.len(), "step_min": py_round(step, 1),
        "d_first": dists[0], "d_last": dists[dists.len() - 1],
        "d_min": py_round(dists[imin], 3), "d_min_t": times[imin],
        "d_max": py_round(dmax, 3),
        "altP_span": num(py_round(span(&ap), 2)), "altS_span": num(py_round(span(&as_), 2)),
        "altP_last": num(py_round(last(&ap), 2)), "altS_last": num(py_round(last(&as_), 2)),
    });
    Ok(Ok(json!({"rel": rel, "altP": alt_p, "altS": alt_s, "meta": meta, "summary": summary})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtn_basis_orthonormal() {
        // 圓軌道：r 沿 x、v 沿 y → R=x̂、T=ŷ、N=ẑ
        let (r, t, n) = rtn_basis(&[7000.0, 0.0, 0.0], &[0.0, 7.5, 0.0]);
        assert_eq!(r, [1.0, 0.0, 0.0]);
        assert_eq!(t, [0.0, 1.0, 0.0]);
        assert_eq!(n, [0.0, 0.0, 1.0]);
        // 一般情形：正交、單位長、右手系
        let (r, t, n) = rtn_basis(&[-4321.5, 5123.25, 2011.0], &[-3.1, -4.4, 5.9]);
        for (a, b) in [(&r, &t), (&t, &n), (&n, &r)] { assert!(dot(a, b).abs() < 1e-14); }
        for a in [&r, &t, &n] { assert!((norm(a) - 1.0).abs() < 1e-14); }
        let c = cross(&r, &t);
        for k in 0..3 { assert!((c[k] - n[k]).abs() < 1e-14); }
    }

    #[test]
    fn nearest_first_on_ties() {
        let ep = [0.0, 10.0, 20.0, 30.0];
        assert_eq!(nearest(&ep, 5.0), 0); // 0 與 10 等距 → 取第一個
        assert_eq!(nearest(&ep, 15.0), 1);
        assert_eq!(nearest(&ep, 16.0), 2);
        assert_eq!(nearest(&ep, -100.0), 0);
        assert_eq!(nearest(&ep, 1e9), 3);
    }

    #[test]
    fn step_follows_timedelta_rounding() {
        // timedelta(minutes=30.0) = 1_800_000_000 µs；小數部分 × 6e7 後四捨六入五成雙
        assert_eq!(timedelta_us(30.0, US_PER_MIN), 1_800_000_000);
        assert_eq!(timedelta_us(1.0 / 6e7 * 0.5, US_PER_MIN), 0); // 0.5 µs → 0（偶數）
        assert_eq!(timedelta_us(1.5 / 6e7, US_PER_MIN), 2);       // 1.5 µs → 2
        assert_eq!(timedelta_us(20.0, US_PER_DAY), 20 * US_PER_DAY);
        // 自動步長：span/max_pts 大於 step_min 才放大
        assert_eq!(auto_step(10 * US_PER_DAY, 30.0, 1400), 30.0);
        let s = auto_step(200 * US_PER_DAY, 30.0, 1400);
        assert!((s - 200.0 * 1440.0 / 1400.0).abs() < 1e-9);
        // t ≤ hi 含端點
        assert_eq!(time_grid(0, 3 * US_PER_MIN, 1.0).len(), 4);
        assert_eq!(time_grid(0, 3 * US_PER_MIN - 1, 1.0).len(), 3);
    }

    #[test]
    fn iso_and_line0() {
        assert_eq!(iso_z(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_z(1_500_000), "1970-01-01T00:00:01.500000Z");
        assert_eq!(ts_str(1_000_001), "1970-01-01 00:00:01.000001+00:00");
        assert_eq!(strip_line0("0 ISS (ZARYA)"), "ISS (ZARYA)");
        assert_eq!(strip_line0("0ABC"), "0ABC");
        assert_eq!(with_checksum("1 25544U 98067A   08264.51782528 -.00002182  00000-0 -11606-4 0  2920").unwrap().as_bytes()[68], b'7');
    }

    /// 全庫比對：PAIR_PY_DIR 下 py_<p>_<s>.json（scratch 的 py_ref.py 產生）與 Rust 逐點比對
    #[test]
    #[ignore]
    fn pair_full_db_matches_python() {
        let Ok(dir) = std::env::var("PAIR_PY_DIR") else { return };
        let root = crate::maneuver::golden::dir().join("../../..");
        let con = crate::index::open_ro(&root.join("space_db.duckdb")).unwrap();
        let day = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
            .and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() * 1_000_000;
        let cases: [(u32, u32, Option<&str>, Option<&str>); 3] = [
            (58204, 43874, Some("2024-03-01"), Some("2024-07-31")),
            (25544, 68689, Some("2026-04-11"), Some("2026-04-19")),
            (58573, 59884, None, None)];
        for (p, s, a, b) in cases {
            let o = PairOpts { start_us: a.map(day), end_us: b.map(day), ..Default::default() };
            let t0 = std::time::Instant::now();
            let got = compute_pair_series(&con, p, s, &o).unwrap().unwrap();
            let el = t0.elapsed();
            if let Ok(out) = std::env::var("PAIR_RS_OUT") {
                std::fs::write(format!("{out}/rs_{p}_{s}.json"), serde_json::to_string(&got).unwrap()).unwrap();
            }
            let want: Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/py_{p}_{s}.json")).unwrap()).unwrap();
            let (gr, wr) = (got["rel"].as_array().unwrap(), want["rel"].as_array().unwrap());
            assert_eq!(gr.len(), wr.len(), "{p}×{s} rel 點數");
            let mut ndiff = 0;
            for (i, (g, w)) in gr.iter().zip(wr).enumerate() {
                if g != w { ndiff += 1; if ndiff <= 5 { eprintln!("{p}×{s} rel[{i}]\n  rs {g}\n  py {w}"); } }
            }
            eprintln!("{p}×{s}: {} 點，不同 {ndiff}，{:?}", gr.len(), el);
            assert_eq!(ndiff, 0);
            for k in ["altP", "altS", "meta", "summary"] { assert_eq!(got[k], want[k], "{p}×{s} {k}"); }
            // 逐字（含鍵順序與 ±0 號）：Python JSON 讀入後以同一序列化器輸出
            assert_eq!(serde_json::to_string(&got).unwrap(), serde_json::to_string(&want).unwrap(), "{p}×{s} 逐字");
        }
    }
}
