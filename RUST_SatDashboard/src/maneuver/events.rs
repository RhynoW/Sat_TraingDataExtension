//! 候選事件與事件評估（maneuver_report_builder.py 676–1180 行）：
//! L1 規則候選點 48 小時連鎖合併成事件，阻力殘差／融合／ML／L2 只作輔助通道；
//! R3–R7 評估（類型、SNR、證據等級、狀態、建議行動）、編目檢查、連續機動段、GEO 位置保持、
//! 抑制規則揭露與報表摘要欄位。時間一律 UTC 奈秒。

use super::num::{median, nanmedian, np_nansum, np_sum, percentile, robust_sigma};
use super::rules::{StrategyResult, Transition};
use super::stats::L2;
use super::tle::{utc_date, Tle};

pub const NS_H: i64 = 3_600_000_000_000;
pub const NS_DAY: i64 = 24 * NS_H;

pub const EVENT_MERGE_H: i64 = 48;
pub const EVIDENCE_PAD_H: i64 = 24;
pub const DRAG_EVENT_KM: f64 = 0.30;
pub const DRAG_ACCUM_RATIO: f64 = 0.5;
pub const GAP_LONG_D: f64 = 7.0;
pub const NOISE_KM: f64 = 0.05;
pub const BIG_JUMP_KM: f64 = 50.0;
pub const STATUS_SPIKE: &str = "回跳型態，資料品質待查";
pub const STATUS_NOISE: &str = "量級近 TLE 雜訊";
pub const STATUS_MULTI: &str = "多通道觸發";
pub const STATUS_SINGLE: &str = "單通道觸發";
pub const STATUS_RULE_ONLY: &str = "僅規則標記";

pub const SNR_WIN_D: i64 = 45;
pub const SIGMA_FLOOR_KM: f64 = 0.001;
pub const SNR_HIGH: f64 = 20.0;
pub const SNR_MED: f64 = 5.0;
pub const SEG_MIN_SPAN_D: f64 = 2.0;
pub const SEG_MIN_ACTIVE_D: usize = 3;
pub const SEG_SAME_SIGN: f64 = 0.8;
pub const JUMP_MAX_SPAN_D: f64 = 1.5;
pub const CAMPAIGN_GAP_D: i64 = 30;
pub const CAMPAIGN_MIN_KM: f64 = 10.0;
pub const ELEM_K: f64 = 6.0;
pub const E3_BIG_KM: f64 = 10.0;
pub const SYM_PAIR_D: i64 = 30;
pub const SYM_PAIR_TOL: f64 = 0.15;
pub const INC_JUMP_DEG: f64 = 0.2;
pub const TYPE_JUMP: &str = "單次跳變";
pub const TYPE_SEG: &str = "連續機動段";
pub const TYPE_MULTI: &str = "多筆變化";
pub const ACTION_SPIKE: &str = "核查資料品質（回跳型態）";
pub const STATE_DQ: &str = "資料品質待查";
pub const STATE_LOWSIG: &str = "低顯著性待觀察";
pub const STATE_WEAK: &str = "證據不足待觀察";
pub const STATE_CAND: &str = "候選機動";
pub const SK_GAP_D: f64 = 10.0;
pub const SK_MIN_N: usize = 3;
pub const NS_GAP_D: i64 = 30;
pub const HIGH_ORBIT_KM: f64 = 2000.0;
pub const R_E: f64 = 6378.137;

pub fn grade_rank(g: &str) -> u8 {
    match g { "D" => 0, "E3" => 1, "E2" => 2, _ => 3 }
}

/// pandas Timedelta.total_seconds()
fn secs(ns: i64) -> f64 { ns as f64 / 1e9 }
/// pandas Timedelta.days（向下取整）
fn days_floor(ns: i64) -> i64 { ns.div_euclid(NS_DAY) }
/// numpy.sign
fn sign(x: f64) -> f64 { if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else if x == 0.0 { 0.0 } else { f64::NAN } }
/// numpy.argmax（第一個最大值；NaN 視為最大）
fn argmax(v: &[f64]) -> usize {
    let mut b = 0;
    for (i, &x) in v.iter().enumerate() {
        if x.is_nan() { return i; }
        if x > v[b] { b = i; }
    }
    b
}

// ── 輔助通道序列 ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct DragSeries {
    pub epoch_ns: Vec<i64>,
    pub da_km: Vec<f64>,
    pub resid: Vec<f64>,
    pub reentry: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FusionSeries {
    pub epoch_ns: Vec<i64>,
    pub fusion: Vec<f64>,
    pub thr: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct MlSeries {
    pub epoch_ns: Vec<i64>,
    pub flag: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CatalogReview {
    pub trigger: String,
    pub status: String,
    pub result: String,
    pub interp: String,
}

#[derive(Debug, Clone, Default)]
pub struct Event {
    pub no: usize,
    pub t_start: i64,
    pub t_end: i64,
    pub n_flags: usize,
    pub main_epoch: i64,
    pub main_da: f64,
    pub net_da: f64,
    pub evidence: Vec<&'static str>,
    pub n_l2_channels: usize,
    pub channel_level: &'static str,
    pub quality_note: &'static str,
    pub status: &'static str,
    pub high_orbit: bool,
    // assess_events
    pub span_d: f64,
    pub active_days: usize,
    pub rate_km_d: Option<f64>,
    pub sigma_km: f64,
    pub snr: f64,
    pub significance: &'static str,
    pub same_sign: f64,
    pub elements: Vec<&'static str>,
    pub ev_type: &'static str,
    pub grade: &'static str,
    pub grade_if_ok: &'static str,
    pub state: &'static str,
    pub action: String,
    pub gap_d: f64,
    pub gap_drag: bool,
    pub e3_basis: Option<&'static str>,
    pub ml_capped: bool,
    // catalog_checks
    pub checks: Vec<String>,
    pub catalog_suspect: bool,
    pub catalog_hard: Vec<String>,
    pub catalog_review: Option<CatalogReview>,
    // build_segments／build_station_keeping
    pub segment: Option<usize>,
    pub sk: Vec<String>,
}

fn evidence_label(k: &str, high_orbit: bool, long: bool) -> &'static str {
    match (k, long) {
        ("drag", _) if high_orbit => if long { "NRLMSIS 模型殘差（高軌參考用）" } else { "攝動殘差" },
        ("drag", false) => "阻力",
        ("drag", true) => "阻力殘差",
        ("fusion", false) => "融合",
        ("fusion", true) => "L3 融合評分器",
        ("ml", false) => "ML",
        ("ml", true) => "ML 候選窗口",
        ("l2", false) => "L2",
        _ => "L2 ≥2 通道",
    }
}

/// ev_channels：事件輔助通道名稱串接，無則「—」
pub fn ev_channels(e: &Event, long: bool, sep: &str) -> String {
    let s: Vec<&str> = e.evidence.iter().map(|k| evidence_label(k, e.high_orbit, long)).collect();
    if s.is_empty() { "—".into() } else { s.join(sep) }
}

/// _merge_groups：與前一點相隔 ≤ gap_h 小時者連鎖併入同一組
pub fn merge_groups(times: &[i64], gap_h: i64) -> Vec<Vec<usize>> {
    let mut g: Vec<Vec<usize>> = Vec::new();
    for (i, &t) in times.iter().enumerate() {
        match g.last_mut() {
            Some(last) if secs(t - times[*last.last().unwrap()]) <= (gap_h * 3600) as f64 => last.push(i),
            _ => g.push(vec![i]),
        }
    }
    g
}

fn any_in(ts: &[i64], lo: i64, hi: i64) -> bool {
    ts.iter().any(|&t| t >= lo && t <= hi)
}

/// build_candidate_events：df 為去重後 TLE（L2 事件索引對 df）；tr／combined 為 L1 轉換與旗標
pub fn build_candidate_events(df: &[Tle], tr: &[Transition], combined: &[bool], l2: &L2,
                              drag: Option<&DragSeries>, fusion: Option<&FusionSeries>,
                              ml: Option<&MlSeries>) -> Vec<Event> {
    let hit_idx: Vec<usize> = (0..combined.len()).filter(|&i| combined[i]).collect();
    if tr.is_empty() || hit_idx.is_empty() {
        return vec![];
    }
    let hit_t: Vec<i64> = hit_idx.iter().map(|&i| tr[i].epoch_ns).collect();
    let da: Vec<f64> = tr.iter().map(|t| t.da_km).collect();
    let pad = EVIDENCE_PAD_H * NS_H;

    let l2_times: Vec<Vec<i64>> = L2::KEYS.iter().map(|k| {
        l2.get(k).map(|d| d.events.iter().filter(|&&i| i < df.len()).map(|&i| df[i].epoch_ns).collect())
            .unwrap_or_default()
    }).collect();
    let drag_t: Vec<i64> = match drag {
        Some(d) if !d.epoch_ns.is_empty() && !d.reentry =>
            (0..d.epoch_ns.len()).filter(|&i| d.resid[i].abs() > DRAG_EVENT_KM).map(|i| d.epoch_ns[i]).collect(),
        _ => vec![],
    };
    let fus_t: Vec<i64> = match fusion {
        Some(f) if !f.epoch_ns.is_empty() => {
            let thr = f.thr.unwrap_or(1.1);
            (0..f.epoch_ns.len()).filter(|&i| f.fusion[i] >= thr).map(|i| f.epoch_ns[i]).collect()
        }
        _ => vec![],
    };
    let ml_t: Vec<i64> = match ml {
        Some(m) => (0..m.epoch_ns.len()).filter(|&i| m.flag[i]).map(|i| m.epoch_ns[i]).collect(),
        None => vec![],
    };

    let mut events = Vec::new();
    for (k, grp) in merge_groups(&hit_t, EVENT_MERGE_H).into_iter().enumerate() {
        let rows: Vec<usize> = grp.iter().map(|&g| hit_idx[g]).collect();
        let (t0, t1) = (hit_t[grp[0]], hit_t[*grp.last().unwrap()]);
        let (lo, hi) = (t0 - pad, t1 + pad);
        let abs_rows: Vec<f64> = rows.iter().map(|&r| da[r].abs()).collect();
        let k_main = rows[argmax(&abs_rows)];
        let net = np_sum(&da[rows[0]..=*rows.last().unwrap()]);
        let maxabs = abs_rows.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let bigv: Vec<f64> = rows.iter().map(|&r| da[r]).filter(|v| v.abs() > 1.0).collect();
        let spike = bigv.len() >= 2 && bigv.iter().any(|&v| v > 0.0) && bigv.iter().any(|&v| v < 0.0)
            && net.abs() < 0.2 * maxabs;
        let mut ev = Vec::new();
        if any_in(&drag_t, lo, hi) { ev.push("drag"); }
        if any_in(&fus_t, lo, hi) { ev.push("fusion"); }
        if any_in(&ml_t, lo, hi) { ev.push("ml"); }
        let n_l2 = l2_times.iter().filter(|t| any_in(t, lo, hi)).count();
        if n_l2 >= 2 { ev.push("l2"); }
        let quality = if spike { STATUS_SPIKE } else if maxabs < NOISE_KM { STATUS_NOISE } else { "" };
        let level = if ev.len() >= 2 { STATUS_MULTI } else if !ev.is_empty() { STATUS_SINGLE } else { STATUS_RULE_ONLY };
        events.push(Event {
            no: k + 1, t_start: t0, t_end: t1, n_flags: rows.len(),
            main_epoch: tr[k_main].epoch_ns, main_da: da[k_main], net_da: net,
            evidence: ev, n_l2_channels: n_l2, channel_level: level, quality_note: quality,
            status: if quality.is_empty() { level } else { quality },
            ..Default::default()
        });
    }
    events
}

/// assess_events：就地補上 R3–R7 評估欄位。in_domain＝名稱為 STARLINK（ML／融合訓練範圍）。
pub fn assess_events(events: &mut [Event], tr: &[Transition], combined: &[bool], drag: Option<&DragSeries>,
                     in_domain: bool) {
    if events.is_empty() { return; }
    let ep: Vec<i64> = tr.iter().map(|t| t.epoch_ns).collect();
    let da: Vec<f64> = tr.iter().map(|t| t.da_km).collect();
    let dt_d: Vec<f64> = tr.iter().map(|t| t.dt_h / 24.0).collect();
    let win = SNR_WIN_D * NS_DAY;
    // 阻力殘差依轉換 epoch 對齊（重複 epoch 取最後一筆，查無為 NaN）
    let resid: Option<Vec<f64>> = drag.filter(|d| !d.epoch_ns.is_empty()).map(|d| {
        let mut m = std::collections::HashMap::new();
        for (i, &t) in d.epoch_ns.iter().enumerate() { m.insert(t, d.resid[i]); }
        ep.iter().map(|t| *m.get(t).unwrap_or(&f64::NAN)).collect()
    });
    let not_comb: Vec<f64> = (0..tr.len()).filter(|&i| !combined[i]).map(|i| da[i]).collect();
    let elem_cols: [(&str, &'static str, Vec<f64>); 3] = [
        ("di_deg", "Δi", tr.iter().map(|t| t.di_deg).collect()),
        ("de", "Δe", tr.iter().map(|t| t.de).collect()),
        ("draan_res_deg", "ΔΩ", tr.iter().map(|t| t.draan_res_deg).collect()),
    ];
    for e in events.iter_mut() {
        let (t0, t1) = (e.t_start, e.t_end);
        let inside: Vec<bool> = ep.iter().map(|&t| t >= t0 && t <= t1).collect();
        let near: Vec<bool> = (0..ep.len()).map(|i| ep[i] >= t0 - win && ep[i] <= t1 + win && !combined[i]).collect();
        let pick = |x: &[f64], m: &[bool]| -> Vec<f64> { (0..x.len()).filter(|&i| m[i]).map(|i| x[i]).collect() };
        let mut sig = robust_sigma(&pick(&da, &near));
        if !sig.is_finite() { sig = robust_sigma(&not_comb); }
        let sig = (if sig.is_finite() { sig } else { SIGMA_FLOOR_KM }).max(SIGMA_FLOOR_KM);
        let k = inside.iter().filter(|&&b| b).count().max(1);
        let snr = e.net_da.abs() / (sig * (k as f64).sqrt());
        let flagged: Vec<bool> = (0..ep.len()).map(|i| inside[i] && combined[i]).collect();
        let fl_da = pick(&da, &flagged);
        let same = if fl_da.is_empty() { 0.0 } else {
            let s = sign(e.net_da);
            let hits: Vec<f64> = fl_da.iter().map(|&v| if sign(v) == s { 1.0 } else { 0.0 }).collect();
            np_sum(&hits) / hits.len() as f64
        };
        let span_d = secs(t1 - t0) / 86400.0;
        let active = {
            let mut d: Vec<_> = (0..ep.len()).filter(|&i| flagged[i]).map(|i| utc_date(ep[i])).collect();
            d.sort(); d.dedup(); d.len()
        };
        let ev_type = if span_d >= SEG_MIN_SPAN_D && active >= SEG_MIN_ACTIVE_D && same >= SEG_SAME_SIGN { TYPE_SEG }
            else if span_d <= JUMP_MAX_SPAN_D { TYPE_JUMP } else { TYPE_MULTI };
        let mut elems = Vec::new();
        for (_, lab, x) in &elem_cols {
            let xn = pick(x, &near);
            let s = robust_sigma(&xn);
            let med = nanmedian(&xn);
            if s.is_finite() && s > 0.0 && pick(x, &flagged).iter().any(|v| (v - med).abs() > ELEM_K * s) {
                elems.push(*lab);
            }
        }
        let sigf = if snr >= SNR_HIGH { "高" } else if snr >= SNR_MED { "中" } else { "低" };
        let nch = e.evidence.len();
        let model_ch = e.evidence.iter().any(|k| *k == "fusion" || *k == "ml");
        let big = e.net_da.abs() >= E3_BIG_KM;
        let (mut e3_basis, mut ml_capped) = (None, false);
        let mut base = if e.quality_note == STATUS_NOISE || sigf == "低" { "E1" }
            else if sigf == "高" && (ev_type == TYPE_SEG || big) { e3_basis = Some("rule"); "E3" }
            else if sigf == "高" && nch >= 3 && model_ch {
                if in_domain { e3_basis = Some("ml_assisted"); "E3" } else { ml_capped = true; "E2" }
            }
            else if nch >= 2 { "E2" } else { "E1" };
        let (mut gap_d, mut gap_drag) = (0.0, false);
        let fl_idx: Vec<usize> = (0..ep.len()).filter(|&i| flagged[i]).collect();
        if !fl_idx.is_empty() {
            let dts: Vec<f64> = fl_idx.iter().map(|&i| dt_d[i]).collect();
            let k_gap = fl_idx[argmax(&dts)];
            gap_d = dt_d[k_gap];
            gap_drag = gap_d >= GAP_LONG_D && da[k_gap] < 0.0
                && resid.as_ref().is_some_and(|r| r[k_gap].abs() < DRAG_ACCUM_RATIO * da[k_gap].abs());
        }
        if gap_drag { base = "E1"; }
        else if gap_d >= GAP_LONG_D && base == "E3" { base = "E2"; e3_basis = None; }
        let spike = e.quality_note == STATUS_SPIKE;
        let grade = if spike { "D" } else { base };
        let state = if spike { STATE_DQ } else if base == "E2" || base == "E3" { STATE_CAND }
            else if sigf == "低" || !e.quality_note.is_empty() { STATE_LOWSIG } else { STATE_WEAK };
        let action = if spike { ACTION_SPIKE }
            else if e.main_da.abs() >= BIG_JUMP_KM { "先查編目／定軌；確認後再評估碰撞風險" }
            else if grade == "E3" {
                if ev_type == TYPE_SEG { "提高監視頻率；確認後再評估碰撞風險" } else { "立即複核；確認後再評估碰撞風險" }
            }
            else if ml_capped { "優先人工複核（ML 輔助）" }
            else if grade == "E2" { "人工複核" } else { "觀察" };
        e.span_d = span_d;
        e.active_days = active;
        e.rate_km_d = (span_d >= 0.5).then(|| e.net_da / span_d);
        e.sigma_km = sig;
        e.snr = snr;
        e.significance = sigf;
        e.same_sign = same;
        e.elements = elems;
        e.ev_type = ev_type;
        e.grade = grade;
        e.grade_if_ok = base;
        e.state = state;
        e.action = action.into();
        e.gap_d = gap_d;
        e.gap_drag = gap_drag;
        e.e3_basis = e3_basis;
        e.ml_capped = ml_capped;
    }
}

// ── 編目一致性 ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatalogSummary {
    pub catnum_mismatch: usize,
    pub intl_ids: Vec<String>,
    pub intl_changes: Vec<i64>,
}

/// Python 字串切片 s[a:b]（以字元計）
fn slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

/// Python round-half-even 的 f"{x:.Nf}"（Rust 格式化同為就近偶數）
fn fmt(x: f64, n: usize) -> String { format!("{x:.n$}") }

pub fn catalog_checks(df: &[Tle], tr: &[Transition], combined: &[bool], events: &mut [Event]) -> CatalogSummary {
    let mut summ = CatalogSummary::default();
    let l1: Vec<&str> = df.iter().map(|t| t.line1.as_deref().unwrap_or("")).collect();
    let l2: Vec<&str> = df.iter().map(|t| t.line2.as_deref().unwrap_or("")).collect();
    let ok: Vec<bool> = (0..df.len()).map(|i| l1[i].chars().count() >= 17 && l2[i].chars().count() >= 7).collect();
    let mut mismatch_t = Vec::new();
    for i in 0..df.len() {
        if ok[i] && slice(l1[i], 2, 7).trim() != slice(l2[i], 2, 7).trim() {
            summ.catnum_mismatch += 1;
            mismatch_t.push(df[i].epoch_ns);
        }
    }
    let intl: Vec<Option<String>> = (0..df.len()).map(|i| ok[i].then(|| slice(l1[i], 9, 17).trim().to_string())).collect();
    let mut ids: Vec<String> = intl.iter().flatten().filter(|s| !s.is_empty()).cloned().collect();
    ids.sort(); ids.dedup();
    summ.intl_ids = ids;
    for i in 1..df.len() {
        if let (Some(a), Some(b)) = (&intl[i], &intl[i - 1]) {
            if a != b { summ.intl_changes.push(df[i].epoch_ns); }
        }
    }
    let ep: Vec<i64> = tr.iter().map(|t| t.epoch_ns).collect();
    let di: Vec<f64> = tr.iter().map(|t| t.di_deg.abs()).collect();
    for e in events.iter_mut() {
        let (t0, t1) = (e.t_start, e.t_end);
        let sel: Vec<usize> = (0..ep.len()).filter(|&i| ep[i] >= t0 && ep[i] <= t1 && combined[i]).collect();
        let (mut ck, mut sus, mut hard) = (Vec::<String>::new(), false, Vec::<String>::new());
        if e.quality_note == STATUS_SPIKE {
            let g = e.grade_if_ok;
            ck.push(format!("回跳型態{}", if g == "E2" || g == "E3" { format!("（資料確認後 {g}）") } else { String::new() }));
        }
        if e.gap_d >= GAP_LONG_D {
            ck.push(format!("跨 {} 天 TLE 空窗{}", fmt(e.gap_d, 0),
                            if e.gap_drag { "（Δa 與阻力預期相當）" } else { "（時間無法定位）" }));
        }
        if e.main_da.abs() >= BIG_JUMP_KM {
            ck.push(format!("單筆 ≥{} km 大幅跳變", fmt(BIG_JUMP_KM, 0)));
            sus = true;
        }
        // np.nanmax：全 NaN 時為 NaN（比較為假）
        let dimax = if sel.is_empty() { 0.0 } else {
            sel.iter().map(|&i| di[i]).filter(|v| !v.is_nan()).fold(f64::NAN, |m, v| if m.is_nan() || v > m { v } else { m })
        };
        if dimax > INC_JUMP_DEG {
            ck.push(format!("單筆 |Δi| {}°（疑似他物件根數）", fmt(dimax, 2)));
            hard.push(format!("單筆 |Δi| {}°", fmt(dimax, 2)));
            sus = true;
        }
        let near_day = |ts: &[i64]| ts.iter().any(|&t| t0 - NS_DAY <= t && t <= t1 + NS_DAY);
        if near_day(&summ.intl_changes) {
            ck.push("國際編目號改變".into());
            hard.push("國際編目號改變".into());
            sus = true;
        }
        if near_day(&mismatch_t) {
            ck.push("line1／line2 編號不一致".into());
            hard.push("line1／line2 編號不一致".into());
            sus = true;
        }
        e.checks = ck;
        e.catalog_suspect = sus;
        e.catalog_hard = hard;
    }
    // 對稱升降
    let big: Vec<usize> = (0..events.len())
        .filter(|&i| events[i].net_da.abs() >= E3_BIG_KM && events[i].quality_note.is_empty()).collect();
    for &a in &big {
        for &b in &big {
            let (ea, eb) = (&events[a], &events[b]);
            let (na, nb) = (ea.net_da, eb.net_da);
            if eb.no > ea.no && sign(na) != sign(nb)
                && (na.abs() - nb.abs()).abs() <= SYM_PAIR_TOL * na.abs().max(nb.abs())
                && days_floor(eb.t_start - ea.t_end) <= SYM_PAIR_D {
                let (no_a, no_b) = (ea.no, eb.no);
                events[a].checks.insert(0, format!("與 #{no_b} 對稱升降"));
                events[a].catalog_suspect = true;
                events[b].checks.insert(0, format!("與 #{no_a} 對稱升降"));
                events[b].catalog_suspect = true;
            }
        }
    }
    for e in events.iter_mut() {
        if e.ev_type == TYPE_SEG { e.checks.push("連續同向 Δa".into()); }
        if e.evidence.len() >= 3 { e.checks.push(format!("多通道一致（{}）", ev_channels(e, false, "＋"))); }
        if e.elements.contains(&"Δi") && !e.checks.iter().any(|c| c.contains("Δi")) {
            e.checks.push("Δi 同步（平面外分量）".into());
        }
        if e.catalog_suspect && !(e.action.starts_with('先') || e.action.starts_with("核查")) {
            e.action = format!("先查編目＋{}", e.action);
        }
        e.catalog_review = None;
        if e.catalog_suspect {
            let trig: Vec<&str> = e.checks.iter().map(String::as_str)
                .filter(|c| c.contains("大幅") || c.contains("對稱") || c.contains('°') || c.contains("編目") || c.contains("編號"))
                .collect();
            e.catalog_review = Some(CatalogReview {
                trigger: trig.join("、"),
                status: "待檢查".into(),
                result: if e.catalog_hard.is_empty() { "—".into() } else { e.catalog_hard.join("、") },
                interp: if e.catalog_hard.is_empty() { "暫列候選機動" } else { "暫停機動解釋" }.into(),
            });
            if !e.catalog_hard.is_empty() { e.state = STATE_DQ; }
        }
    }
    summ
}

// ── 連續機動段與 GEO 位置保持 ───────────────────────────────────────────────

/// _sma_span：t0 之前最後一筆 TLE 到 t1（含）之前最後一筆的 (半長軸差, 天數, 末筆半長軸)
pub fn sma_span(df: &[Tle], t0: i64, t1: i64) -> (f64, f64, f64) {
    let i0 = (df.iter().filter(|t| t.epoch_ns < t0).count() as i64 - 1).max(0) as usize;
    let i1 = (df.iter().filter(|t| t.epoch_ns <= t1).count() as i64 - 1).max(0) as usize;
    let days = (secs(t1 - df[i0].epoch_ns) / 86400.0).max(1e-6);
    (df[i1].sma_km - df[i0].sma_km, days, df[i1].sma_km)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub no: usize,
    pub events: Vec<usize>,
    pub t_start: i64,
    pub t_end: i64,
    pub cum_da: f64,
    pub sum_net: f64,
    pub days: f64,
    pub rate_km_d: f64,
    pub sma_end: f64,
    pub grade: &'static str,
    pub high: bool,
}

pub fn build_segments(events: &mut [Event], df: &[Tle]) -> Vec<Segment> {
    let ok: Vec<usize> = (0..events.len()).filter(|&i| {
        let e = &events[i];
        e.quality_note.is_empty() && (e.ev_type == TYPE_SEG || e.net_da.abs() >= CAMPAIGN_MIN_KM)
    }).collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in ok {
        let join = groups.last().is_some_and(|g| {
            let (e, p) = (&events[i], &events[*g.last().unwrap()]);
            sign(e.net_da) == sign(p.net_da) && e.no == p.no + 1 && days_floor(e.t_start - p.t_end) <= CAMPAIGN_GAP_D
        });
        if join { groups.last_mut().unwrap().push(i); } else { groups.push(vec![i]); }
    }
    let mut out: Vec<Segment> = Vec::new();
    for g in groups {
        if g.len() < 2 { continue; }
        let (t0, t1) = (events[g[0]].t_start, events[*g.last().unwrap()].t_end);
        let (cum, days, sma_end) = sma_span(df, t0, t1);
        let grade = g.iter().map(|&i| if events[i].grade.is_empty() { "E1" } else { events[i].grade })
            .min_by_key(|x| grade_rank(x)).unwrap();
        let nets: Vec<f64> = g.iter().map(|&i| events[i].net_da).collect();
        // Python sum()：逐項累加（非 numpy）
        let sum_net = nets.iter().fold(0.0, |a, b| a + b);
        let no = out.len() + 1;
        out.push(Segment {
            no, events: g.iter().map(|&i| events[i].no).collect(), t_start: t0, t_end: t1,
            cum_da: cum, sum_net, days, rate_km_d: cum / days, sma_end, grade,
            high: grade == "E3" || cum.abs() >= E3_BIG_KM,
        });
        for &i in &g { events[i].segment = Some(no); }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct StationKeeping {
    pub id: String,
    pub kind: &'static str,
    pub events: Vec<usize>,
    pub t_start: i64,
    pub t_end: i64,
    pub cum_da: f64,
    pub cum_di: f64,
    pub days: f64,
    pub rate_km_d: f64,
    pub direction: &'static str,
}

pub fn build_station_keeping(events: &mut [Event], df: &[Tle], tr: &[Transition], orbit_class: &str) -> Vec<StationKeeping> {
    if orbit_class != "GEO" || events.is_empty() { return vec![]; }
    let ok = |e: &Event| e.segment.is_none() && e.quality_note.is_empty() && !e.catalog_suspect && e.net_da.abs() < CAMPAIGN_MIN_KM;
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for i in 0..events.len() {
        if !ok(&events[i]) { runs.push(vec![]); continue; }
        let join = runs.last().and_then(|g| g.last()).is_some_and(|&p| {
            let (e, p) = (&events[i], &events[p]);
            sign(e.net_da) == sign(p.net_da) && e.no == p.no + 1 && secs(e.t_start - p.t_end) <= SK_GAP_D * 86400.0
        });
        if join { runs.last_mut().unwrap().push(i); } else { runs.push(vec![i]); }
    }
    let mut ns_runs: Vec<Vec<usize>> = Vec::new();
    for i in 0..events.len() {
        let e = &events[i];
        if !e.elements.contains(&"Δi") || !e.quality_note.is_empty() || e.catalog_suspect { continue; }
        let join = ns_runs.last().is_some_and(|g| days_floor(e.t_start - events[*g.last().unwrap()].t_end) <= NS_GAP_D);
        if join { ns_runs.last_mut().unwrap().push(i); } else { ns_runs.push(vec![i]); }
    }
    let mut out = Vec::new();
    let ew: Vec<Vec<usize>> = runs.into_iter().filter(|g| g.len() >= SK_MIN_N).collect();
    for (kind, groups) in [("EW", ew), ("NS", ns_runs)] {
        for (k, g) in groups.iter().enumerate() {
            let (t0, t1) = (events[g[0]].t_start, events[*g.last().unwrap()].t_end);
            let (cum, days, _) = sma_span(df, t0, t1);
            let dsel: Vec<f64> = tr.iter().filter(|t| t.epoch_ns >= t0 && t.epoch_ns <= t1).map(|t| t.di_deg).collect();
            let cum_di = np_nansum(&dsel);
            let id = format!("{kind}{}", k + 1);
            out.push(StationKeeping {
                id: id.clone(), kind, events: g.iter().map(|&i| events[i].no).collect(), t_start: t0, t_end: t1,
                cum_da: cum, cum_di, days, rate_km_d: cum / days,
                direction: if kind == "EW" { if cum > 0.0 { "抬升" } else { "降低" } }
                           else if cum_di > 0.0 { "Δi 增" } else { "Δi 減" },
            });
            for &i in g { events[i].sk.push(id.clone()); }
        }
    }
    out
}

// ── 報表摘要欄位 ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Landing {
    pub epoch: i64,
    pub sma_delta: f64,
    pub sma_direction: &'static str,
    pub event_no: Option<usize>,
}

/// landing_events：每個 L1 候選轉換與所屬事件（多個事件重疊時取最後一個）
pub fn landing_events(tr: &[Transition], combined: &[bool], events: &[Event]) -> Vec<Landing> {
    (0..tr.len()).filter(|&i| combined[i]).map(|i| {
        let t = tr[i].epoch_ns;
        let d = tr[i].da_km;
        Landing { epoch: t, sma_delta: d, sma_direction: if d >= 0.0 { "raise" } else { "lower" },
                  event_no: events.iter().rev().find(|e| e.t_start <= t && t <= e.t_end).map(|e| e.no) }
    }).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaxJump {
    pub epoch: i64,
    pub da: f64,
    pub event_no: Option<usize>,
}

pub fn max_jump(tr: &[Transition], events: &[Event]) -> Option<MaxJump> {
    if tr.is_empty() { return None; }
    let a: Vec<f64> = tr.iter().map(|t| t.da_km.abs()).collect();
    let k = argmax(&a);
    let t = tr[k].epoch_ns;
    Some(MaxJump { epoch: t, da: tr[k].da_km, event_no: events.iter().find(|e| e.t_start <= t && t <= e.t_end).map(|e| e.no) })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suppression {
    pub n_tr: usize,
    pub n_p1: usize,
    pub n_p3: usize,
    pub n_sup: usize,
    pub n_removed: usize,
    pub sup_absda_p50: Option<f64>,
    pub sup_absda_p95: Option<f64>,
    pub sup_absda_max: Option<f64>,
    pub n_sup_drag_hi: Option<usize>,
}

/// suppression_stats：P1／P3 抑制旗標的漏檢風險揭露
pub fn suppression_stats(res: &StrategyResult, tr: &[Transition], drag: Option<&DragSeries>) -> Option<Suppression> {
    let n = tr.len();
    if n == 0 || res.combined.len() != n { return None; }
    let sup: Vec<bool> = (0..n).map(|i| res.p1_suppress[i] || res.p3_suppress[i]).collect();
    let det = |i: usize| res.p2[i] || res.p5[i] || res.p6[i] || res.p4[i] || res.other[i];
    let a: Vec<f64> = tr.iter().map(|t| t.da_km.abs()).collect();
    let sa: Vec<f64> = (0..n).filter(|&i| sup[i]).map(|i| a[i]).collect();
    let any = !sa.is_empty();
    let mut out = Suppression {
        n_tr: n,
        n_p1: res.p1_suppress.iter().filter(|&&b| b).count(),
        n_p3: res.p3_suppress.iter().filter(|&&b| b).count(),
        n_sup: sa.len(),
        n_removed: (0..n).filter(|&i| sup[i] && det(i)).count(),
        sup_absda_p50: any.then(|| median(&sa)),
        sup_absda_p95: any.then(|| percentile(&sa, 95.0)),
        sup_absda_max: any.then(|| sa.iter().cloned().fold(f64::NEG_INFINITY, f64::max)),
        n_sup_drag_hi: None,
    };
    if let Some(d) = drag.filter(|d| !d.epoch_ns.is_empty()) {
        if any {
            // merge_asof(direction="nearest", tolerance=1 分鐘)：右表依 epoch 穩定排序；等距取前者
            let mut idx: Vec<usize> = (0..d.epoch_ns.len()).collect();
            idx.sort_by_key(|&i| d.epoch_ns[i]);
            let tol = 60_000_000_000i64;
            let mut cnt = 0;
            for i in (0..n).filter(|&i| sup[i]) {
                let t = tr[i].epoch_ns;
                let p = idx.partition_point(|&j| d.epoch_ns[j] <= t);
                let back = (p > 0).then(|| idx[p - 1]);
                let q = idx.partition_point(|&j| d.epoch_ns[j] < t);
                let fwd = (q < idx.len()).then(|| idx[q]);
                let pick = match (back, fwd) {
                    (Some(b), Some(f)) => if t - d.epoch_ns[b] <= d.epoch_ns[f] - t { Some(b) } else { Some(f) },
                    (b, f) => b.or(f),
                };
                if let Some(j) = pick {
                    if (d.epoch_ns[j] - t).abs() <= tol && d.resid[j].abs() > DRAG_EVENT_KM { cnt += 1; }
                }
            }
            out.n_sup_drag_hi = Some(cnt);
        }
    }
    Some(out)
}

/// drag_pctl：|阻力殘差| 至少 20 筆時的 P95／P99
pub fn drag_pctl(drag: Option<&DragSeries>) -> Option<(f64, f64)> {
    let a: Vec<f64> = drag?.resid.iter().filter(|v| !v.is_nan()).map(|v| v.abs()).collect();
    (a.len() >= 20).then(|| (percentile(&a, 95.0), percentile(&a, 99.0)))
}

#[derive(Debug, Clone, PartialEq)]
pub struct DataQuality {
    pub n_raw: usize,
    pub n_dup: usize,
    pub n_tle: usize,
    pub n_transitions: usize,
    pub dt_median_h: Option<f64>,
}

pub fn data_quality(n_raw: usize, df: &[Tle], n_tr: usize) -> DataQuality {
    let dt: Vec<f64> = df.windows(2).map(|w| secs(w[1].epoch_ns - w[0].epoch_ns) / 3600.0).collect();
    DataQuality { n_raw, n_dup: n_raw - df.len(), n_tle: df.len(), n_transitions: n_tr,
                  dt_median_h: (!dt.is_empty()).then(|| median(&dt)) }
}

/// 平均高度（km）與是否高軌（> 2000 km：阻力通道改稱攝動殘差）
pub fn alt_avg(df: &[Tle]) -> (f64, bool) {
    let a: Vec<f64> = df.iter().map(|t| t.sma_km).collect();
    let alt = np_sum(&a) / a.len() as f64 - R_E;
    (alt, alt > HIGH_ORBIT_KM)
}

#[cfg(test)]
pub mod test_util {
    use super::*;
    use crate::maneuver::golden::{bools, col, f64s, i64s};
    use serde_json::{json, Value};

    pub fn drag_from(c: &Value) -> Option<DragSeries> {
        let d = &c["drag"];
        if d.is_null() { return None; }
        Some(DragSeries { epoch_ns: i64s(col(d, "epoch_ns")), da_km: f64s(col(d, "da_km")),
                          resid: f64s(col(d, "drag_resid_da")),
                          reentry: bools(col(d, "reentry")).first().copied().unwrap_or(false) })
    }
    pub fn fusion_from(c: &Value) -> Option<FusionSeries> {
        let d = &c["fusion"];
        if d.is_null() { return None; }
        Some(FusionSeries { epoch_ns: i64s(col(d, "epoch_ns")), fusion: f64s(col(d, "fusion")),
                            thr: d["attrs"]["thr"].as_f64() })
    }
    pub fn ml_from(c: &Value) -> Option<MlSeries> {
        let d = &c["ml"]["rows"];
        if d.is_null() { return None; }
        Some(MlSeries { epoch_ns: i64s(col(d, "epoch_ns")), flag: bools(col(d, "flag")) })
    }

    pub fn t(ns: i64) -> Value { json!({"__t": ns}) }
    fn of(x: Option<f64>) -> Value { x.map_or(Value::Null, |v| json!(v)) }

    pub fn event_json(e: &Event) -> Value {
        let mut v = json!({
            "no": e.no, "t_start": t(e.t_start), "t_end": t(e.t_end), "n_flags": e.n_flags,
            "main_epoch": t(e.main_epoch), "main_da": e.main_da, "net_da": e.net_da, "evidence": e.evidence,
            "n_l2_channels": e.n_l2_channels, "channel_level": e.channel_level, "quality_note": e.quality_note,
            "status": e.status, "high_orbit": e.high_orbit, "span_d": e.span_d, "active_days": e.active_days,
            "rate_km_d": of(e.rate_km_d), "sigma_km": e.sigma_km, "snr": e.snr, "significance": e.significance,
            "same_sign": e.same_sign, "elements": e.elements, "ev_type": e.ev_type, "grade": e.grade,
            "grade_if_ok": e.grade_if_ok, "state": e.state, "action": e.action, "gap_d": e.gap_d,
            "gap_drag": e.gap_drag, "e3_basis": e.e3_basis, "ml_capped": e.ml_capped, "checks": e.checks,
            "catalog_suspect": e.catalog_suspect, "catalog_hard": e.catalog_hard,
            "catalog_review": e.catalog_review.as_ref().map_or(Value::Null, |r| json!({
                "trigger": r.trigger, "status": r.status, "result": r.result, "interp": r.interp})),
        });
        if let Some(s) = e.segment { v["segment"] = json!(s); }
        if !e.sk.is_empty() { v["sk"] = json!(e.sk); }
        v
    }

    /// 遞迴比對；浮點相對誤差 ≤ tol（兩邊同為整數或 null 須相等）。回傳最大相對誤差。
    pub fn json_close(path: &str, got: &Value, want: &Value, tol: f64) -> f64 {
        match (got, want) {
            (Value::Number(a), Value::Number(b)) => {
                let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap());
                let r = if x == y { 0.0 } else { (x - y).abs() / y.abs().max(1e-300) };
                assert!(r <= tol, "{path}：Rust {x} vs Python {y}（相對誤差 {r:e}）");
                r
            }
            (Value::Object(a), Value::Object(b)) => {
                let ka: Vec<_> = a.keys().collect();
                let kb: Vec<_> = b.keys().collect();
                let mut sa = ka.clone(); sa.sort();
                let mut sb = kb.clone(); sb.sort();
                assert_eq!(sa, sb, "{path}：欄位不同");
                b.keys().map(|k| json_close(&format!("{path}.{k}"), &a[k], &b[k], tol)).fold(0.0, f64::max)
            }
            (Value::Array(a), Value::Array(b)) => {
                assert_eq!(a.len(), b.len(), "{path}：長度 Rust {} vs Python {}", a.len(), b.len());
                a.iter().zip(b).enumerate().map(|(i, (x, y))| json_close(&format!("{path}[{i}]"), x, y, tol)).fold(0.0, f64::max)
            }
            _ => { assert_eq!(got, want, "{path}"); 0.0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::*;
    use super::*;
    use crate::maneuver::golden::{case_ids, load_case};
    use crate::maneuver::rules::{compute_l1, Params};
    use crate::maneuver::stats::run_all;
    use crate::maneuver::tle::{dedup_near, test_util::*, window};
    use serde_json::{json, Value};

    /// 以 Python 的阻力／融合／ML 序列為輸入，事件表與各摘要欄位與 Python 報表相同
    #[test]
    fn events_match_python() {
        let f107 = f107_ref();
        let mut worst = 0.0f64;
        for id in case_ids() {
            let c = load_case(id);
            let r = &c["report"];
            let (d0, d1) = dates(&c);
            let raw = window(&rows_from(&c["input"]["tle_window"]), d0, d1);
            let df = dedup_near(&raw);
            let l1 = compute_l1(&df, &f107, &Params::default());
            let sma: Vec<f64> = df.iter().map(|t| t.sma_km).collect();
            let l2 = run_all(&sma);
            let (drag, fus, ml) = (drag_from(&c), fusion_from(&c), ml_from(&c));
            let comb = &l1.res.combined;
            let mut ev = build_candidate_events(&df, &l1.tr, comb, &l2, drag.as_ref(), fus.as_ref(), ml.as_ref());
            let (alt, high) = alt_avg(&df);
            for e in ev.iter_mut() { e.high_orbit = high; }
            let in_domain = r["name"].as_str().is_some_and(|n| n.to_uppercase().starts_with("STARLINK"));
            assess_events(&mut ev, &l1.tr, comb, drag.as_ref(), in_domain);
            let cat = catalog_checks(&df, &l1.tr, comb, &mut ev);
            let segs = build_segments(&mut ev, &df);
            let sk = build_station_keeping(&mut ev, &df, &l1.tr, l1.orbit_class);

            let mut w = 0.0f64;
            let p = |k: &str| format!("{id}.{k}");
            w = w.max(json_close(&p("alt_km_avg"), &json!(alt), &r["alt_km_avg"], 1e-12));
            assert_eq!(json!(high), r["high_orbit"]);
            w = w.max(json_close(&p("events"), &Value::Array(ev.iter().map(event_json).collect()), &r["events"], 1e-12));
            w = w.max(json_close(&p("catalog"), &json!({"catnum_mismatch": cat.catnum_mismatch, "intl_ids": cat.intl_ids,
                "intl_changes": cat.intl_changes.iter().map(|&x| t(x)).collect::<Vec<_>>()}), &r["catalog"], 0.0));
            let sj: Vec<Value> = segs.iter().map(|s| json!({"no": s.no, "events": s.events, "t_start": t(s.t_start),
                "t_end": t(s.t_end), "cum_da": s.cum_da, "sum_net": s.sum_net, "days": s.days, "rate_km_d": s.rate_km_d,
                "sma_end": s.sma_end, "grade": s.grade, "high": s.high})).collect();
            w = w.max(json_close(&p("segments"), &json!(sj), &r["segments"], 1e-12));
            let kj: Vec<Value> = sk.iter().map(|s| json!({"id": s.id, "kind": s.kind, "events": s.events,
                "t_start": t(s.t_start), "t_end": t(s.t_end), "cum_da": s.cum_da, "cum_di": s.cum_di, "days": s.days,
                "rate_km_d": s.rate_km_d, "direction": s.direction})).collect();
            w = w.max(json_close(&p("station_keeping"), &json!(kj), &r["station_keeping"], 1e-12));
            let lj: Vec<Value> = landing_events(&l1.tr, comb, &ev).iter().map(|l| json!({"epoch": t(l.epoch),
                "sma_delta": l.sma_delta, "sma_direction": l.sma_direction, "event_no": l.event_no})).collect();
            w = w.max(json_close(&p("landing"), &json!(lj), &r["landing_events"], 0.0));
            let mj = max_jump(&l1.tr, &ev).map_or(Value::Null, |m| json!({"epoch": t(m.epoch), "da": m.da, "event_no": m.event_no}));
            w = w.max(json_close(&p("max_jump"), &mj, &r["max_jump"], 0.0));
            w = w.max(json_close(&p("first_last_da"), &json!(df.last().unwrap().sma_km - df[0].sma_km), &r["first_last_da"], 0.0));
            let sj = suppression_stats(&l1.res, &l1.tr, drag.as_ref()).map_or(Value::Null, |s| json!({
                "n_tr": s.n_tr, "n_p1": s.n_p1, "n_p3": s.n_p3, "n_sup": s.n_sup, "n_removed": s.n_removed,
                "sup_absda_p50": s.sup_absda_p50, "sup_absda_p95": s.sup_absda_p95, "sup_absda_max": s.sup_absda_max,
                "n_sup_drag_hi": s.n_sup_drag_hi}));
            w = w.max(json_close(&p("suppression"), &sj, &r["suppression"], 1e-12));
            let dp = drag_pctl(drag.as_ref()).map_or(Value::Null, |(a, b)| json!({"p95": a, "p99": b}));
            w = w.max(json_close(&p("drag_pctl"), &dp, &r["drag_pctl"], 1e-12));
            let dq = data_quality(raw.len(), &df, l1.tr.len());
            w = w.max(json_close(&p("data_quality"), &json!({"n_raw": dq.n_raw, "n_dup": dq.n_dup, "n_tle": dq.n_tle,
                "n_transitions": dq.n_transitions, "dt_median_h": dq.dt_median_h}), &r["data_quality"], 1e-12));
            let cn = &r["counts"];
            assert_eq!(json!(comb.iter().filter(|&&b| b).count()), cn["l1_points"]);
            assert_eq!(json!(ev.len()), cn["events"]);
            assert_eq!(json!(ev.iter().filter(|e| e.channel_level == STATUS_MULTI).count()), cn["events_multi"]);
            assert_eq!(json!(ev.iter().filter(|e| e.quality_note == STATUS_SPIKE).count()), cn["events_spike"]);
            for g in ["E3", "E2", "E1", "D"] {
                assert_eq!(json!(ev.iter().filter(|e| e.grade == g).count()), cn["grades"][g], "{id} grades {g}");
            }
            eprintln!("{id}：事件 {}、機動段 {}、位置保持 {}，最大相對誤差 {w:e}", ev.len(), segs.len(), sk.len());
            worst = worst.max(w);
        }
        eprintln!("全部樣本最大相對誤差 {worst:e}");
    }
}
