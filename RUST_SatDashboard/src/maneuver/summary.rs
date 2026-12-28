//! 報表摘要欄位（maneuver_report_builder.py 190–277、772–812、1125–1480 行；detection_timeline.merge_episodes）：
//! 阻力／融合事件合併計數、只見於阻力殘差的變化、低置信複核項（含 L2 補漏與診斷標記）、偵測能力、
//! 營運先驗、遠地點／近地點高度歷史（SGP4 大地高度）、相位殘差補充觀察指標。

use super::events::{DragSeries, Event, FusionSeries, EVIDENCE_PAD_H, NS_DAY, NS_H,
                    DRAG_ACCUM_RATIO, DRAG_EVENT_KM, R_E, SIGMA_FLOOR_KM, SNR_HIGH};
use super::num::{median, np_sum, percentile, robust_sigma};
use super::rules::{l1_base_threshold, Transition};
use super::stats::L2;
use super::tle::{utc_date, Tle, F107};

fn secs(ns: i64) -> f64 { ns as f64 / 1e9 }
fn days_floor(ns: i64) -> i64 { ns.div_euclid(NS_DAY) }
fn date_str(ns: i64) -> String { utc_date(ns).format("%Y-%m-%d").to_string() }

/// numpy.argmax（第一個最大值）
fn argmax(v: &[f64]) -> usize {
    let mut b = 0;
    for (i, &x) in v.iter().enumerate() {
        if x.is_nan() { return i; }
        if x > v[b] { b = i; }
    }
    b
}

/// 一次最小平方斜率（x 任意）。numpy.polyfit 走 LAPACK，末位可能不同。
fn polyfit_slope(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len() as f64;
    let xm = np_sum(x) / n;
    let ym = np_sum(y) / n;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for i in 0..x.len() {
        let dx = x[i] - xm;
        sxy += dx * (y[i] - ym);
        sxx += dx * dx;
    }
    sxy / sxx
}

// ── detection_timeline.merge_episodes ──────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Episode {
    pub epoch: i64,
    pub yplot: f64,
    pub val: f64,
    pub d0: String,
    pub d1: String,
    pub n: usize,
}

fn episodes_from(mut pts: Vec<(i64, f64, f64)>) -> Vec<Episode> {
    if pts.is_empty() { return vec![]; }
    pts.sort_by_key(|p| p.0);
    let mut groups: Vec<Vec<usize>> = vec![vec![0]];
    for i in 1..pts.len() {
        let last = *groups.last().unwrap().last().unwrap();
        if secs(pts[i].0 - pts[last].0) / 3600.0 <= 48.0 {
            groups.last_mut().unwrap().push(i);
        } else {
            groups.push(vec![i]);
        }
    }
    groups.iter().map(|g| {
        // idxmax：略過 NaN，取第一個最大值
        let mut best = None::<usize>;
        for &i in g {
            if pts[i].1.is_nan() { continue; }
            if best.map_or(true, |b| pts[i].1 > pts[b].1) { best = Some(i); }
        }
        let b = best.unwrap_or(g[0]);
        let (t0, t1) = (pts[g[0]].0, pts[*g.last().unwrap()].0);
        Episode { epoch: pts[b].0, yplot: pts[b].2, val: pts[b].1, d0: date_str(t0), d1: date_str(t1), n: g.len() }
    }).collect()
}

pub fn drag_episodes(d: &DragSeries) -> Vec<Episode> {
    if d.reentry { return vec![]; }
    episodes_from((0..d.epoch_ns.len()).filter(|&i| d.resid[i].abs() > DRAG_EVENT_KM).map(|i| {
        let v = d.resid[i].abs();
        (d.epoch_ns[i], v, v.max(1e-3).log10())
    }).collect())
}

/// 融合序列事件；thr 取報表 l3.fusion_thr（缺值時不標記）
pub fn fusion_episodes(f: &FusionSeries) -> Vec<Episode> {
    let thr = f.thr.unwrap_or(f64::NAN);
    episodes_from((0..f.epoch_ns.len()).filter(|&i| f.fusion[i] >= thr)
        .map(|i| (f.epoch_ns[i], f.fusion[i], f.fusion[i])).collect())
}

/// _episode_count：無序列回傳 None
pub fn drag_episode_count(d: Option<&DragSeries>) -> Option<usize> {
    d.filter(|d| !d.epoch_ns.is_empty()).map(|d| drag_episodes(d).len())
}
pub fn fusion_episode_count(f: Option<&FusionSeries>) -> Option<usize> {
    f.filter(|f| !f.epoch_ns.is_empty()).map(|f| fusion_episodes(f).len())
}

/// _drag_episode_is_accum：事件日期範圍內每筆超門檻轉換都是實測 |Δa| < 0.5 × |殘差|
pub fn drag_episode_is_accum(d: &DragSeries, rp: &Episode) -> bool {
    let mut n = 0;
    for i in 0..d.epoch_ns.len() {
        let day = date_str(d.epoch_ns[i]);
        if day.as_str() >= rp.d0.as_str() && day.as_str() <= rp.d1.as_str() && d.resid[i].abs() > DRAG_EVENT_KM {
            n += 1;
            if !(d.da_km[i].abs() < DRAG_ACCUM_RATIO * d.resid[i].abs()) { return false; }
        }
    }
    n > 0
}

fn overlaps_event(t: i64, events: &[Event]) -> bool {
    let pad = EVIDENCE_PAD_H * NS_H;
    events.iter().any(|e| e.t_start - pad <= t && t <= e.t_end + pad)
}

/// _drag_only_episodes：(實測有變化, 阻力預期累積) 兩組日期
pub fn drag_only_episodes(d: Option<&DragSeries>, events: &[Event]) -> (Vec<String>, Vec<String>) {
    let Some(d) = d.filter(|d| !d.epoch_ns.is_empty()) else { return (vec![], vec![]) };
    let (mut a, mut b) = (vec![], vec![]);
    for rp in drag_episodes(d).iter().filter(|rp| !overlaps_event(rp.epoch, events)) {
        if drag_episode_is_accum(d, rp) { b.push(date_str(rp.epoch)); } else { a.push(date_str(rp.epoch)); }
    }
    (a, b)
}

// ── 偵測能力 ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct DetectCap {
    pub sigma_med_m: f64,
    pub n_months: usize,
    pub n_unflagged: usize,
    pub p95_90d_m: Option<f64>,
    pub p95_all: bool,
    pub min_detect_m: f64,
    pub max_unlisted: Option<(f64, i64)>,
}

pub fn detection_capability(tr: &[Transition], combined: &[bool], events: &[Event]) -> Option<DetectCap> {
    if tr.len() < 5 { return None; }
    let ep: Vec<i64> = tr.iter().map(|t| t.epoch_ns).collect();
    let da: Vec<f64> = tr.iter().map(|t| t.da_km).collect();
    let mut by_m: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
    for i in (0..tr.len()).filter(|&i| !combined[i]) {
        by_m.entry(utc_date(ep[i]).format("%Y-%m").to_string()).or_default().push(da[i]);
    }
    let sig_m: Vec<f64> = by_m.values().map(|v| robust_sigma(v)).filter(|s| s.is_finite()).collect();
    let unflag: Vec<f64> = (0..tr.len()).filter(|&i| !combined[i]).map(|i| da[i]).collect();
    let s0 = if sig_m.is_empty() { robust_sigma(&unflag) } else { median(&sig_m) };
    // Python max(nan, floor) 仍為 nan
    if !s0.is_finite() { return None; }
    let sig = s0.max(SIGMA_FLOOR_KM);
    let last = *ep.last().unwrap();
    let in90: Vec<bool> = ep.iter().map(|&t| t >= last - 90 * NS_DAY).collect();
    let n_last90 = (0..tr.len()).filter(|&i| in90[i] && !combined[i]).count();
    let n_in90 = in90.iter().filter(|&&b| b).count();
    let p95_all = n_last90 < 5 && n_in90 >= 5;
    let sel: Vec<f64> = (0..tr.len()).filter(|&i| in90[i] && (p95_all || !combined[i])).map(|i| da[i].abs()).collect();
    let inside: Vec<bool> = ep.iter().map(|&t| events.iter().any(|e| t >= e.t_start && t <= e.t_end)).collect();
    let max_unlisted = inside.iter().any(|&b| !b).then(|| {
        let w: Vec<f64> = (0..tr.len()).map(|i| if inside[i] { -1.0 } else { da[i].abs() }).collect();
        let k = argmax(&w);
        (da[k], ep[k])
    });
    Some(DetectCap {
        sigma_med_m: sig * 1000.0, n_months: sig_m.len(), n_unflagged: unflag.len(),
        p95_90d_m: (sel.len() >= 5).then(|| percentile(&sel, 95.0) * 1000.0),
        p95_all, min_detect_m: SNR_HIGH * sig * 1000.0, max_unlisted,
    })
}

// ── 低置信複核項 ────────────────────────────────────────────────────────────

pub const LOW_CONF_P1_KM: f64 = 1.0;
pub const REVIEW_DUE: &str = "下次接近評估前";
pub const L2_BG_DAYS: f64 = 7.0;
pub const L2_MAX_SPAN_D: i64 = 3;
pub const LC_CASE_GAP_H: f64 = 72.0;
pub const LC_GAP_D: f64 = 2.0;
pub const LC_BSTAR_HIGH: f64 = 5e-4;
pub const LC_F107_HIGH: f64 = 150.0;

fn l2_label(k: &str) -> &'static str {
    match k { "cusum" => "CUSUM", "bocpd" => "BOCPD", "ssa" => "SSA", _ => "MAD3σ" }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LowConf {
    pub source: String,
    pub epoch: i64,
    pub value: String,
    pub peak: f64,
    pub priority: &'static str,
    pub due: &'static str,
    pub status: &'static str,
    // annotate_low_conf
    pub tle_gap_d: f64,
    pub bstar: f64,
    pub f107: f64,
    pub tags: Vec<&'static str>,
    pub case: String,
}

impl LowConf {
    fn new(source: String, epoch: i64, value: String, peak: f64, priority: &'static str) -> Self {
        LowConf { source, epoch, value, peak, priority, due: REVIEW_DUE, status: "待複核",
                  tle_gap_d: f64::NAN, bstar: f64::NAN, f107: f64::NAN, tags: vec![], case: String::new() }
    }
}

/// low_conf_items：回傳 (項目, 非 Starlink 略去的融合項數)
pub fn low_conf_items(drag: Option<&DragSeries>, fusion: Option<&FusionSeries>, events: &[Event], high_orbit: bool,
                      df: &[Tle], l2: &L2, min_net_km: Option<f64>, in_domain: bool) -> (Vec<LowConf>, usize) {
    let mut out = Vec::new();
    let mut suppressed = 0;
    if let Some(d) = drag.filter(|d| !d.epoch_ns.is_empty() && !d.reentry) {
        let src = if high_orbit { "攝動殘差" } else { "阻力殘差" };
        for rp in drag_episodes(d).iter().filter(|rp| !overlaps_event(rp.epoch, events)) {
            let accum = drag_episode_is_accum(d, rp);
            out.push(LowConf::new(format!("{src}{}", if accum { "（預期累積）" } else { "" }), rp.epoch,
                                  format!("{:.3} km", rp.val), rp.val,
                                  if rp.val.abs() >= LOW_CONF_P1_KM && !accum { "P1" } else { "P2" }));
        }
    }
    if let Some(f) = fusion.filter(|f| !f.epoch_ns.is_empty()) {
        for rp in fusion_episodes(f).iter().filter(|rp| !overlaps_event(rp.epoch, events)) {
            if !in_domain { suppressed += 1; continue; }
            out.push(LowConf::new("L3 融合評分器".into(), rp.epoch, format!("{:.3}", rp.val), rp.val, "P2"));
        }
    }
    out.extend(l2_only_items(df, l2, events, min_net_km));
    out.sort_by_key(|x| x.epoch);
    (out, suppressed)
}

/// _l2_only_items：L1 未標記時段 ≥2 種 L2 方法同時觸發、扣除背景變化率後淨 Δa 達下限者
pub fn l2_only_items(df: &[Tle], l2: &L2, events: &[Event], min_net_km: Option<f64>) -> Vec<LowConf> {
    let Some(min_net) = min_net_km.filter(|v| v.is_finite()) else { return vec![] };
    if df.is_empty() { return vec![]; }
    let mut hits: Vec<(i64, usize, usize)> = Vec::new();
    for (ci, k) in L2::KEYS.iter().enumerate() {
        if let Some(d) = l2.get(k) {
            for &i in d.events.iter().filter(|&&i| i < df.len()) { hits.push((df[i].epoch_ns, ci, i)); }
        }
    }
    if hits.is_empty() { return vec![]; }
    hits.sort_by_key(|h| h.0);
    let pad = EVIDENCE_PAD_H * NS_H;
    let (gap, span) = (48 * NS_H, L2_MAX_SPAN_D * NS_DAY);
    let mut groups: Vec<Vec<(i64, usize, usize)>> = Vec::new();
    let mut cur = vec![hits[0]];
    for &h in &hits[1..] {
        if h.0 - cur.last().unwrap().0 <= gap && h.0 - cur[0].0 <= span { cur.push(h); } else { groups.push(cur); cur = vec![h]; }
    }
    groups.push(cur);
    let sma: Vec<f64> = df.iter().map(|t| t.sma_km).collect();
    let ep: Vec<i64> = df.iter().map(|t| t.epoch_ns).collect();
    let tday: Vec<f64> = ep.iter().map(|&t| secs(t - ep[0]) / 86400.0).collect();
    let in_event: Vec<bool> = ep.iter().map(|&t| events.iter().any(|e| t >= e.t_start - pad && t <= e.t_end + pad)).collect();
    let mut out = Vec::new();
    for g in groups {
        let mut chans: Vec<usize> = g.iter().map(|h| h.1).collect();
        chans.sort(); chans.dedup();
        if chans.len() < 2 { continue; }
        let (t0, t1) = (g[0].0, g.last().unwrap().0);
        if events.iter().any(|e| e.t_start - pad <= t1 && t0 <= e.t_end + pad) { continue; }
        let mut rows: Vec<usize> = g.iter().map(|h| h.2).collect();
        rows.sort(); rows.dedup();
        let (lo, hi) = (rows[0].saturating_sub(1), *rows.last().unwrap());
        let (t_lo, t_hi) = (tday[lo], tday[hi]);
        let mut b_lo = f64::NEG_INFINITY;
        let mut b_hi = f64::INFINITY;
        for e in events {
            let m = (0..ep.len()).filter(|&i| ep[i] <= e.t_end + pad).map(|i| tday[i]).fold(f64::NAN, f64::max);
            if !m.is_nan() && m < t_lo { b_lo = b_lo.max(m); }
            let m = (0..ep.len()).filter(|&i| ep[i] >= e.t_start - pad).map(|i| tday[i]).fold(f64::NAN, f64::min);
            if !m.is_nan() && m > t_hi { b_hi = b_hi.min(m); }
        }
        let mut slopes = Vec::new();
        let sels: [Box<dyn Fn(usize) -> bool>; 2] = [
            Box::new(|i| tday[i] >= (t_lo - L2_BG_DAYS).max(b_lo) && tday[i] < t_lo && !in_event[i]),
            Box::new(|i| tday[i] > t_hi && tday[i] <= (t_hi + L2_BG_DAYS).min(b_hi) && !in_event[i]),
        ];
        for sel in &sels {
            let idx: Vec<usize> = (0..ep.len()).filter(|&i| sel(i)).collect();
            if idx.len() >= 4 {
                let x: Vec<f64> = idx.iter().map(|&i| tday[i]).collect();
                let y: Vec<f64> = idx.iter().map(|&i| sma[i]).collect();
                slopes.push(polyfit_slope(&x, &y));
            }
        }
        let bg = if slopes.is_empty() { 0.0 } else { np_sum(&slopes) / slopes.len() as f64 };
        let da = sma[hi] - sma[lo];
        let floor = min_net.max(l1_base_threshold(sma[lo] - R_E));
        let net = da - bg * (t_hi - t_lo);
        if net.abs() < floor { continue; }
        let k = if hi > lo {
            let steps: Vec<f64> = (lo..hi).map(|i| (sma[i + 1] - sma[i]).abs()).collect();
            lo + 1 + argmax(&steps)
        } else { rows[0] };
        let names: Vec<&str> = chans.iter().map(|&c| l2_label(L2::KEYS[c])).collect();
        out.push(LowConf::new(format!("L2 統計變點（{}）", names.join("＋")), ep[k],
                              format!("{da:+.3} km（扣除背景 {net:+.3} km）"), net.abs(), "P2"));
    }
    out
}

/// annotate_low_conf：診斷欄位與 72 小時案件合併
pub fn annotate_low_conf(items: &mut Vec<LowConf>, df: &[Tle], f107: &F107) {
    if items.is_empty() || df.is_empty() { return; }
    for x in items.iter_mut() {
        let cnt = df.iter().filter(|t| t.epoch_ns <= x.epoch).count() as i64;
        let k = ((cnt - 1).max(0) as usize).min(df.len() - 1);
        let gap = if k >= 1 { secs(df[k].epoch_ns - df[k - 1].epoch_ns) / 86400.0 } else { f64::NAN };
        let b = if df[k].bstar.is_finite() { df[k].bstar } else { f64::NAN };
        let fv = f107.get(x.epoch);
        let fv = if fv.is_finite() { fv } else { f64::NAN };
        let mut tags = vec![];
        if gap.is_finite() && gap >= LC_GAP_D { tags.push("資料缺口"); }
        if b.is_finite() && b >= LC_BSTAR_HIGH { tags.push("高阻力"); }
        if fv.is_finite() && fv >= LC_F107_HIGH { tags.push("太陽活躍"); }
        x.tle_gap_d = gap;
        x.bstar = b;
        x.f107 = fv;
        x.tags = tags;
    }
    items.sort_by_key(|x| x.epoch);
    let (mut cid, mut last) = (0, None::<i64>);
    for x in items.iter_mut() {
        if last.map_or(true, |l| secs(x.epoch - l) / 3600.0 > LC_CASE_GAP_H) { cid += 1; }
        x.case = format!("K{cid}");
        last = Some(x.epoch);
    }
    for c in 1..=cid {
        let id = format!("K{c}");
        let mem: Vec<usize> = (0..items.len()).filter(|&i| items[i].case == id).collect();
        if mem.len() >= 3 && days_floor(items[*mem.last().unwrap()].epoch - items[mem[0]].epoch) > 3 {
            for &i in &mem { items[i].tags.push("連續段"); }
        }
    }
}

// ── 營運先驗 ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct OperatorPrior {
    pub who: &'static str,
    pub text: &'static str,
    pub short: &'static str,
    pub raise: &'static str,
    pub lower: Option<&'static str>,
}

pub fn operator_prior(norad: u32, name: Option<&str>) -> Option<OperatorPrior> {
    let u = name.unwrap_or("").to_uppercase();
    if norad == 25544 || u.starts_with("ISS") {
        return Some(OperatorPrior { who: "ISS",
            text: "ISS 長期在軌，須定期再升軌（reboost）補償大氣阻力；半長軸抬升事件應優先考慮定期再升軌／軌道維持，其次為避碰機動。",
            short: "ISS 須定期再升軌補償大氣阻力，抬升事件宜優先視為疑似定期再升軌",
            raise: "定期再升軌（軌道維持）、避碰機動、資料異常", lower: None });
    }
    if u.contains("STARLINK") {
        return Some(OperatorPrior { who: "Starlink",
            text: "Starlink 衛星入軌後會分段爬升至工作軌道，運行期間另有相位調整、避碰機動，壽終前主動降軌離軌；連續同向抬升應優先考慮入軌後爬升或相位調整，連續降低應優先考慮離軌準備。",
            short: "Starlink 連續同向抬升宜優先考慮入軌後分段爬升或相位調整，連續降低宜優先考慮離軌準備",
            raise: "入軌後分段爬升至工作軌道、相位調整、資料異常",
            lower: Some("離軌準備或主動降軌、避碰機動、資料異常") });
    }
    if u.contains("FORMOSAT") {
        return Some(OperatorPrior { who: "FORMOSAT",
            text: "FORMOSAT 系列為任務型衛星，半長軸變化應優先考慮軌道維持（補償阻力）或任務性軌道調整。",
            short: "FORMOSAT 系列半長軸變化宜優先考慮軌道維持或任務性軌道調整",
            raise: "軌道維持（補償阻力）、任務性軌道調整、資料異常", lower: None });
    }
    None
}

// ── 遠地點／近地點高度歷史 ──────────────────────────────────────────────────

/// _geodetic_alt_range：SGP4 傳播一圈（每 0.5 分），WGS84 大地高度 (最大, 最小)
pub fn geodetic_alt_range(line1: &str, line2: &str) -> Option<(f64, f64)> {
    let el = sgp4::Elements::from_tle(None, line1.as_bytes(), line2.as_bytes()).ok()?;
    // 與 Python sgp4 Satrec.twoline2rv 預設相同：WGS72、improved 模式（IAU 恆星時）
    let d2r = std::f64::consts::PI / 180.0;
    let c = sgp4::Constants::new(sgp4::WGS72, sgp4::iau_epoch_to_sidereal_time, el.epoch(), el.drag_term,
        sgp4::Orbit::from_kozai_elements(&sgp4::WGS72, el.inclination * d2r, el.right_ascension * d2r, el.eccentricity,
            el.argument_of_perigee * d2r, el.mean_anomaly * d2r, el.mean_motion * (std::f64::consts::PI / 720.0)).ok()?).ok()?;
    let xpdotp = 1440.0 / (2.0 * std::f64::consts::PI);
    let no_kozai = el.mean_motion / xpdotp;
    let stop = 2.0 * std::f64::consts::PI / no_kozai + 0.5;
    let n = (stop / 0.5).ceil() as usize;
    let rr: Vec<[f64; 3]> = (0..n).filter_map(|i| c.propagate(sgp4::MinutesSinceEpoch(i as f64 * 0.5)).ok())
        .map(|p| p.position).collect();
    if rr.len() < 10 { return None; }
    let (a, f) = (6378.137, 1.0 / 298.257223563);
    let e2 = f * (2.0 - f);
    let (mut hmax, mut hmin) = (f64::NEG_INFINITY, f64::INFINITY);
    for r in rr {
        let (p, z) = (r[0].hypot(r[1]), r[2]);
        let mut lat = z.atan2(p * (1.0 - e2));
        for _ in 0..5 {
            let n = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
            let h = p / lat.cos() - n;
            lat = z.atan2(p * (1.0 - e2 * n / (n + h)));
        }
        let n = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        let h = p / lat.cos() - n;
        hmax = hmax.max(h);
        hmin = hmin.min(h);
    }
    Some((hmax, hmin))
}

#[derive(Debug, Clone, PartialEq)]
pub struct AltDay {
    pub day_ns: i64,
    pub epoch_ns: i64,
    pub apogee_km: f64,
    pub perigee_km: f64,
    pub apogee_mean_km: f64,
    pub perigee_mean_km: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AltHistory {
    pub daily: Vec<AltDay>,
    pub definition: &'static str,
    pub d_apogee: f64,
    pub d_perigee: f64,
    pub apogee_range: (f64, f64),
    pub perigee_range: (f64, f64),
    pub n_days: usize,
    pub n_tle: usize,
}

pub fn altitude_history(df: &[Tle]) -> Option<AltHistory> {
    if df.len() < 2 { return None; }
    // 每 UTC 日最後一筆（groupby.last：各欄取該日最後一個非空值）
    let mut days: Vec<(i64, i64, f64, f64, Option<String>, Option<String>)> = Vec::new();
    for t in df.iter().filter(|t| !t.sma_km.is_nan() && !t.ecc.is_nan()) {
        let day = t.epoch_ns.div_euclid(NS_DAY) * NS_DAY;
        match days.last_mut() {
            Some(d) if d.0 == day => {
                d.1 = t.epoch_ns; d.2 = t.sma_km; d.3 = t.ecc;
                if t.line1.is_some() { d.4 = t.line1.clone(); }
                if t.line2.is_some() { d.5 = t.line2.clone(); }
            }
            _ => days.push((day, t.epoch_ns, t.sma_km, t.ecc, t.line1.clone(), t.line2.clone())),
        }
    }
    if days.len() < 2 { return None; }
    let geo: Option<Vec<(f64, f64)>> = days.iter()
        .map(|d| geodetic_alt_range(d.4.as_deref()?, d.5.as_deref()?)).collect();
    let definition = if geo.is_some() { "geodetic" } else { "mean" };
    let daily: Vec<AltDay> = days.iter().enumerate().map(|(i, d)| {
        let (am, pm) = (d.2 * (1.0 + d.3) - R_E, d.2 * (1.0 - d.3) - R_E);
        let (ap, pe) = geo.as_ref().map_or((am, pm), |g| g[i]);
        AltDay { day_ns: d.0, epoch_ns: d.1, apogee_km: ap, perigee_km: pe, apogee_mean_km: am, perigee_mean_km: pm }
    }).collect();
    let rng = |f: fn(&AltDay) -> f64| daily.iter().map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let (first, last) = (&daily[0], daily.last().unwrap());
    Some(AltHistory {
        definition, d_apogee: last.apogee_km - first.apogee_km, d_perigee: last.perigee_km - first.perigee_km,
        apogee_range: rng(|d| d.apogee_km), perigee_range: rng(|d| d.perigee_km),
        n_days: daily.len(), n_tle: df.len(), daily,
    })
}

// ── 相位殘差補充觀察指標（實驗性，不併入任何判定） ─────────────────────────

pub const PHASE_RESIDUAL_MERGE_DAYS: f64 = 3.0;

#[derive(Debug, Clone, PartialEq)]
pub struct PhaseResidual {
    pub status: &'static str,
    pub n_flags: usize,
    pub max_abs_residual_km: Option<f64>,
    pub flagged_epochs: Vec<i64>,
}

pub fn phase_residual_experimental(df: &[Tle]) -> PhaseResidual {
    let k = 6.0;
    let insufficient = PhaseResidual { status: "insufficient_data", n_flags: 0, max_abs_residual_km: None, flagged_epochs: vec![] };
    if df.len() < 10 || df.iter().all(|t| t.mean_motion.is_nan()) { return insufficient; }
    let d: Vec<&Tle> = df.iter()
        .filter(|t| !t.ma_deg.is_nan() && !t.argp_deg.is_nan() && !t.mean_motion.is_nan() && !t.sma_km.is_nan()).collect();
    if d.len() < 10 { return insufficient; }
    let np = d.len();
    let u: Vec<f64> = d.iter().map(|t| (t.argp_deg + t.ma_deg).rem_euclid(360.0)).collect();
    let tsec: Vec<f64> = d.iter().map(|t| t.epoch_ns as f64 / 1e9).collect();
    let mut resid = vec![f64::NAN; np];
    for i in 1..np {
        let dt_days = (tsec[i] - tsec[i - 1]) / 86400.0;
        let pred_u = (u[i - 1] + d[i - 1].mean_motion * dt_days * 360.0).rem_euclid(360.0);
        let diff = (u[i] - pred_u + 180.0).rem_euclid(360.0) - 180.0;
        resid[i] = diff * (std::f64::consts::PI / 180.0) * d[i].sma_km;
    }
    let mad_of = |s: &[f64]| { let m = median(s); let a: Vec<f64> = s.iter().map(|x| (x - m).abs()).collect(); (m, 1.4826 * median(&a)) };
    let mut mask = vec![false; np];
    for _ in 0..3 {
        let s: Vec<f64> = (0..np).filter(|&i| resid[i].is_finite() && !mask[i]).map(|i| resid[i]).collect();
        if s.len() < 10 { break; }
        let (med, mad) = mad_of(&s);
        if !mad.is_finite() || mad == 0.0 { break; }
        let nm: Vec<bool> = resid.iter().map(|r| r.is_finite() && (r - med).abs() > k * mad).collect();
        let same = nm.iter().filter(|&&b| b).count() == mask.iter().filter(|&&b| b).count();
        mask = nm;
        if same { break; }
    }
    let valid: Vec<f64> = resid.iter().copied().filter(|r| r.is_finite()).collect();
    if valid.len() < 10 { return insufficient; }
    let (med, mad) = mad_of(&valid);
    let max_abs = valid.iter().map(|r| (r - med).abs()).fold(f64::NEG_INFINITY, f64::max);
    if !mad.is_finite() || mad == 0.0 {
        return PhaseResidual { status: "ok", n_flags: 0, max_abs_residual_km: Some(max_abs), flagged_epochs: vec![] };
    }
    let idx: Vec<usize> = (0..np).filter(|&i| resid[i].is_finite() && (resid[i] - med).abs() > k * mad).collect();
    let mut flagged = Vec::new();
    if !idx.is_empty() {
        let best = |g: &[usize]| { let a: Vec<f64> = g.iter().map(|&i| (resid[i] - med).abs()).collect(); g[argmax(&a)] };
        let mut grp = vec![idx[0]];
        for &j in &idx[1..] {
            if tsec[j] - tsec[*grp.last().unwrap()] <= PHASE_RESIDUAL_MERGE_DAYS * 86400.0 { grp.push(j); }
            else { flagged.push(d[best(&grp)].epoch_ns); grp = vec![j]; }
        }
        flagged.push(d[best(&grp)].epoch_ns);
    }
    flagged.sort();
    PhaseResidual { status: "ok", n_flags: flagged.len(), max_abs_residual_km: Some(max_abs), flagged_epochs: flagged }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::events::test_util::*;
    use crate::maneuver::events::*;
    use crate::maneuver::golden::{case_ids, load_case};
    use crate::maneuver::rules::{compute_l1, Params};
    use crate::maneuver::stats::run_all;
    use crate::maneuver::tle::{dedup_near, test_util::*, window};
    use serde_json::{json, Value};

    fn nn(x: f64) -> Value { if x.is_nan() { Value::Null } else { json!(x) } }

    #[test]
    fn summary_matches_python() {
        let f107 = f107_ref();
        let mut worst = 0.0f64;
        for id in case_ids() {
            let c = load_case(id);
            let r = &c["report"];
            let (d0, d1) = dates(&c);
            let df = dedup_near(&window(&rows_from(&c["input"]["tle_window"]), d0, d1));
            let l1 = compute_l1(&df, &f107, &Params::default());
            let sma: Vec<f64> = df.iter().map(|t| t.sma_km).collect();
            let l2 = run_all(&sma);
            let (drag, fus, ml) = (drag_from(&c), fusion_from(&c), ml_from(&c));
            let comb = &l1.res.combined;
            let mut ev = build_candidate_events(&df, &l1.tr, comb, &l2, drag.as_ref(), fus.as_ref(), ml.as_ref());
            let (_, high) = alt_avg(&df);
            for e in ev.iter_mut() { e.high_orbit = high; }
            let name = r["name"].as_str();
            let in_domain = name.is_some_and(|n| n.to_uppercase().starts_with("STARLINK"));
            assess_events(&mut ev, &l1.tr, comb, drag.as_ref(), in_domain);
            catalog_checks(&df, &l1.tr, comb, &mut ev);
            build_segments(&mut ev, &df);

            let p = |k: &str| format!("{id}.{k}");
            let mut w = 0.0f64;
            let cn = &r["counts"];
            assert_eq!(json!(drag_episode_count(drag.as_ref())), cn["drag_events"], "{id} drag_events");
            assert_eq!(json!(fusion_episode_count(fus.as_ref())), cn["fusion_events"], "{id} fusion_events");
            let (only, accum) = drag_only_episodes(drag.as_ref(), &ev);
            assert_eq!(json!(only), cn["drag_only"], "{id} drag_only");
            assert_eq!(json!(accum), cn["drag_accum"], "{id} drag_accum");

            let cap = detection_capability(&l1.tr, comb, &ev);
            let cj = cap.as_ref().map_or(Value::Null, |d| json!({"sigma_med_m": d.sigma_med_m, "n_months": d.n_months,
                "n_unflagged": d.n_unflagged, "p95_90d_m": d.p95_90d_m, "p95_all": d.p95_all, "min_detect_m": d.min_detect_m,
                "max_unlisted": d.max_unlisted.map_or(Value::Null, |(da, ep)| json!({"da": da, "epoch": t(ep)}))}));
            w = w.max(json_close(&p("detect_cap"), &cj, &r["detect_cap"], 1e-12));

            let (mut lc, sup) = low_conf_items(drag.as_ref(), fus.as_ref(), &ev, high, &df, &l2,
                                               cap.as_ref().map(|d| d.min_detect_m / 1000.0), in_domain);
            annotate_low_conf(&mut lc, &df, &f107);
            let lj: Vec<Value> = lc.iter().map(|x| json!({"source": x.source, "epoch": t(x.epoch), "value": x.value,
                "peak": x.peak, "priority": x.priority, "due": x.due, "status": x.status, "tle_gap_d": nn(x.tle_gap_d),
                "bstar": nn(x.bstar), "f107": nn(x.f107), "tags": x.tags, "case": x.case})).collect();
            w = w.max(json_close(&p("low_conf"), &json!(lj), &r["low_conf"], 1e-9));
            let sj = if sup > 0 { json!({"fusion_non_starlink": sup}) } else { json!({}) };
            assert_eq!(sj, r["low_conf_suppressed"], "{id} low_conf_suppressed");

            let op = operator_prior(id, name).map_or(Value::Null, |o| {
                let mut v = json!({"who": o.who, "text": o.text, "short": o.short, "raise": o.raise});
                if let Some(l) = o.lower { v["lower"] = json!(l); }
                v
            });
            assert_eq!(op, r["operator_prior"], "{id} operator_prior");

            let ah = altitude_history(&df).map_or(Value::Null, |a| {
                let col = |f: fn(&AltDay) -> Value| Value::Array(a.daily.iter().map(f).collect());
                json!({"daily": {"columns": {"day_ns": col(|d| json!(d.day_ns)), "epoch_ns": col(|d| json!(d.epoch_ns)),
                    "apogee_km": col(|d| json!(d.apogee_km)), "perigee_km": col(|d| json!(d.perigee_km)),
                    "apogee_mean_km": col(|d| json!(d.apogee_mean_km)), "perigee_mean_km": col(|d| json!(d.perigee_mean_km))},
                    "attrs": {}},
                    "definition": a.definition, "d_apogee": a.d_apogee, "d_perigee": a.d_perigee,
                    "apogee_range": [a.apogee_range.0, a.apogee_range.1], "perigee_range": [a.perigee_range.0, a.perigee_range.1],
                    "n_days": a.n_days, "n_tle": a.n_tle})
            });
            let wa = json_close(&p("alt_history"), &ah, &r["alt_history"], 1e-6);
            let ph = phase_residual_experimental(&df);
            let pj = json!({"status": ph.status, "n_flags": ph.n_flags, "max_abs_residual_km": ph.max_abs_residual_km,
                            "flagged_epochs": ph.flagged_epochs.iter().map(|&x| t(x)).collect::<Vec<_>>()});
            w = w.max(json_close(&p("phase_residual"), &pj, &r["phase_residual_experimental"], 1e-9));
            eprintln!("{id}：低置信 {}、阻力事件 {:?}，最大相對誤差 {w:e}（高度歷史 {wa:e}）", lc.len(), drag_episode_count(drag.as_ref()));
            worst = worst.max(w);
        }
        eprintln!("全部樣本最大相對誤差 {worst:e}");
    }
}
