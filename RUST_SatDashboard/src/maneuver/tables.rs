//! 報表表格與文字（maneuver_report_builder.py 1412–1432、1483–1631、2027–2660 行）：
//! 重點複核項目（優先序 D／P1／P2）、各表格 (欄名, 列)、重點指標、執行摘要、附錄 C 計數口徑、
//! 偵測能力條列、明細 CSV 與 Markdown。網頁工具頁與 PDF 共用，文字須與 Python 逐字相同：
//! f-string 的 `:+.1f`／`:.0%`／`:,.0f`、NaN 顯示（nan）、pandas to_csv 的浮點 repr 與引號規則都照 Python。
//! 分析流程版本（_pipeline_version）與產生時間（generated_at）由呼叫端傳入；外部基本資料（sat_info）由 Report.sat_info 帶入（未取得時照 Python 寫「未取得」）。

use super::events::*;
use super::report::{fmt_da, Report};
use super::rules::StrategyResult;
use super::stats::L2;
use chrono::{DateTime, Utc};
use std::collections::HashMap;

pub type Table = (Vec<String>, Vec<Vec<String>>);

pub const REPORT_VERSION: &str = "R7.1（2026-11-29）";
pub const FOCUS_MIN_KM: f64 = 1.0;
pub const P2_MAIN_MAX: usize = 6;
pub const STATE_EXCL: &str = "已排除資料異常";
pub const LOW_CONF_STEP: &str = "比對前後 7 天 TLE 與 F10.7／Ap，確認有無未標記的小幅 Δa";

// ── Python 格式化語意 ──────────────────────────────────────────────────────

/// f"{x:.{p}f}"（NaN／無窮大照 Python 顯示 nan／inf）
fn fx(x: f64, p: usize) -> String {
    if x.is_nan() { "nan".into() } else if x.is_infinite() { if x > 0.0 { "inf".into() } else { "-inf".into() } }
    else { format!("{x:.p$}") }
}

/// f"{x:+.{p}f}"
fn fxs(x: f64, p: usize) -> String {
    if x.is_nan() { "+nan".into() } else if x.is_infinite() { if x > 0.0 { "+inf".into() } else { "-inf".into() } }
    else { format!("{x:+.p$}") }
}

/// f"{x:.0%}"：Python 先乘 100 再以 f 格式化
fn pct0(x: f64) -> String { format!("{}%", fx(x * 100.0, 0)) }

/// repr(float)：最短可逆位數；指數 < -4 或 ≥ 16 改科學記號（1e-05、1.5e+16）
pub fn py_repr(x: f64) -> String {
    if x.is_nan() { return "nan".into(); }
    if x.is_infinite() { return if x > 0.0 { "inf".into() } else { "-inf".into() }; }
    let s = format!("{x:e}");
    let (mant, exp) = s.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let (neg, mant) = mant.strip_prefix('-').map_or((false, mant), |m| (true, m));
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let sign = if neg { "-" } else { "" };
    if (-4..16).contains(&exp) {
        let body = if exp >= 0 {
            let e = exp as usize;
            if digits.len() <= e + 1 { format!("{digits}{}.0", "0".repeat(e + 1 - digits.len())) }
            else { format!("{}.{}", &digits[..e + 1], &digits[e + 1..]) }
        } else {
            format!("0.{}{digits}", "0".repeat((-exp - 1) as usize))
        };
        format!("{sign}{body}")
    } else {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits };
        format!("{sign}{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// round(x, n)：十進位正確捨入（與 Python 相同，捨入精確二進位值）
fn py_round(x: f64, n: usize) -> f64 {
    if !x.is_finite() { return x; }
    format!("{x:.n$}").parse().unwrap()
}

/// f"{x:,.0f}"
fn thousands0(x: f64) -> String {
    let s = format!("{x:.0}");
    let (neg, digits) = s.strip_prefix('-').map_or((false, s.as_str()), |d| (true, d));
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 { out.push(','); }
        out.push(ch);
    }
    if neg { format!("-{out}") } else { out }
}

fn tf(ns: i64, f: &str) -> String { DateTime::<Utc>::from_timestamp_nanos(ns).format(f).to_string() }
const F_ISO_MIN: &str = "%Y-%m-%dT%H:%MZ";
const F_DAY: &str = "%Y-%m-%d";

fn grade_text(g: &str) -> Option<&'static str> {
    match g { "D" => Some("D 資料品質待查"), "E1" => Some("E1 待觀察"), "E2" => Some("E2 人工複核"),
              "E3" => Some("E3 高優先"), _ => None }
}

/// GRADE_RANK.get(g, 9)
fn grade_rank9(g: &str) -> u8 {
    match g { "D" => 0, "E3" => 1, "E2" => 2, "E1" => 3, _ => 9 }
}

fn drag_label(high_orbit: bool) -> &'static str { if high_orbit { "攝動殘差" } else { "阻力殘差" } }

fn s<T: AsRef<str>>(v: &[T]) -> Vec<String> { v.iter().map(|x| x.as_ref().to_string()).collect() }

// ── 小型顯示輔助 ────────────────────────────────────────────────────────────

/// _display_name：編目佔位名（TBA - TO BE ASSIGNED）改為「名稱未指派」
pub fn display_name(name: Option<&str>) -> String {
    match name {
        None | Some("") => "名稱未取得".into(),
        Some(n) => {
            let u = n.to_uppercase();
            if u.contains("TO BE ASSIGNED") || u.starts_with("TBA") { "名稱未指派".into() } else { n.into() }
        }
    }
}

/// ev_when：一般「YYYY-MM-DD HH:MM～MM-DD HH:MM」；iso「…T…Z／…T…Z」
pub fn ev_when(e: &Event, iso: bool) -> String {
    let (t0, t1) = (e.t_start, e.t_end);
    if iso {
        format!("{}{}", tf(t0, F_ISO_MIN), if t1 != t0 { format!("／{}", tf(t1, F_ISO_MIN)) } else { String::new() })
    } else {
        format!("{}{}", tf(t0, "%Y-%m-%d %H:%M"), if t1 != t0 { format!("～{}", tf(t1, "%m-%d %H:%M")) } else { String::new() })
    }
}

/// _fmt_snr：≥1000 為顯示上限（NaN 亦落入此分支，與 Python `x < 1000` 判斷相同）
pub fn fmt_snr(x: f64) -> String { if x < 1000.0 { fx(x, 0) } else { "≥1000".into() } }

/// _fmt_elems：Δi 標★
pub fn fmt_elems(el: &[&str]) -> String {
    let v: Vec<&str> = el.iter().map(|&x| if x == "Δi" { "Δi★" } else { x }).collect();
    if v.is_empty() { "—".into() } else { v.join("、") }
}

/// _ev_checks：主要疑點；無則複核註記；皆無為「—」
pub fn ev_checks(e: &Event) -> String {
    let v: Vec<&str> = if !e.checks.is_empty() { e.checks.iter().map(|x| x.as_str()).collect() }
        else if !e.quality_note.is_empty() { vec![e.quality_note] } else { vec![] };
    if v.is_empty() { "—".into() } else { v.join("、") }
}

/// _seg_when：機動段／位置保持段起訖
pub fn seg_when(t_start: i64, t_end: i64, iso: bool) -> String {
    let f = if iso { F_ISO_MIN } else { F_DAY };
    format!("{}{}{}", tf(t_start, f), if iso { "／" } else { "～" }, tf(t_end, f))
}

pub fn is_focus(e: &Event) -> bool {
    matches!(e.grade, "D" | "E2" | "E3") || e.net_da.abs() >= FOCUS_MIN_KM || e.catalog_suspect
}

pub fn review_status(e: &Event) -> &'static str {
    if e.grade == "D" { return "待查資料品質"; }
    match &e.catalog_review {
        Some(cr) => if cr.interp == "暫停機動解釋" { "暫停機動解釋" } else { "待查編目" },
        None => "待複核",
    }
}

/// _ev_groups：所屬連續機動段（C）與 GEO 位置保持段（EW／NS）
pub fn ev_groups(e: &Event) -> String {
    let mut g: Vec<String> = e.segment.map(|n| vec![format!("C{n}")]).unwrap_or_default();
    g.extend(e.sk.iter().cloned());
    if g.is_empty() { "—".into() } else { g.join("／") }
}

/// grade_label：非 Starlink 因 ML 輔助由 E3 改列 E2 者加註
pub fn grade_label(e: &Event) -> String {
    if e.ml_capped { return "E2（ML輔助）".into(); }
    grade_text(e.grade).unwrap_or("—").into()
}

fn grade_cell(e: &Event) -> String {
    let t = grade_label(e);
    if e.grade == "D" && !e.grade_if_ok.is_empty() { format!("{t}（確認後 {}）", e.grade_if_ok) } else { t }
}

// ── 重點複核項目 ────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct FocusItem<'a> {
    pub pid: String,
    pub id: String,
    pub t: i64,
    pub net: f64,
    pub grade: &'static str,
    pub tier: &'static str,
    pub checks: String,
    pub action: String,
    pub status: &'static str,
    pub seg: Option<&'a Segment>,
    pub ev: Option<&'a Event>,
}

fn tier_rank(t: &str) -> u8 { match t { "D" => 0, "P1" => 1, _ => 2 } }

/// focus_items：回傳 (依優先序排列並編號的項目, 其餘待觀察事件數)
pub fn focus_items(r: &Report) -> (Vec<FocusItem<'_>>, usize) {
    let mut items: Vec<FocusItem> = Vec::new();
    for g in &r.segments {
        items.push(FocusItem {
            pid: String::new(), id: format!("C{}", g.no), t: g.t_start, net: g.cum_da, grade: g.grade,
            tier: if g.high { "P1" } else { "P2" },
            checks: format!("機動段 #{}–#{}，{} km/天", g.events[0], g.events.last().unwrap(), fxs(g.rate_km_d, 2)),
            action: if g.high { "提高監視頻率；確認後再評估碰撞風險" } else { "觀察" }.into(),
            status: "待複核", seg: Some(g), ev: None,
        });
    }
    let mut n_rest = 0;
    for e in &r.events {
        if e.segment.is_some() { continue; }
        if !is_focus(e) { n_rest += 1; continue; }
        let g = e.grade;
        let tier = if g == "D" { "D" }
            else if g == "E3" || e.net_da.abs() >= E3_BIG_KM || e.catalog_suspect { "P1" } else { "P2" };
        items.push(FocusItem {
            pid: String::new(), id: format!("#{}", e.no), t: e.t_start, net: e.net_da, grade: g, tier,
            checks: ev_checks(e), action: e.action.clone(), status: review_status(e), seg: None, ev: Some(e),
        });
    }
    // sort(key=(tier, GRADE_RANK, -|net|))：穩定排序
    items.sort_by(|a, b| (tier_rank(a.tier), grade_rank9(a.grade)).cmp(&(tier_rank(b.tier), grade_rank9(b.grade)))
        .then(b.net.abs().partial_cmp(&a.net.abs()).unwrap_or(std::cmp::Ordering::Equal)));
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for x in items.iter_mut() {
        let n = seen.entry(x.tier).or_insert(0);
        *n += 1;
        x.pid = if x.tier == "D" { format!("D{n}") } else { format!("{}-{n}", x.tier) };
    }
    (items, n_rest)
}

/// focus_split：主表（D、P1 全列＋P2 前 p2_max 項）與溢出
pub fn focus_split<'a>(items: &[FocusItem<'a>], p2_max: usize) -> (Vec<FocusItem<'a>>, Vec<FocusItem<'a>>) {
    let mut main: Vec<FocusItem> = items.iter().filter(|x| x.tier != "P2").cloned().collect();
    let p2: Vec<FocusItem> = items.iter().filter(|x| x.tier == "P2").cloned().collect();
    let k = p2_max.min(p2.len());
    main.extend(p2[..k].iter().cloned());
    (main, p2[k..].to_vec())
}

/// _prioritize：版面容量不足時取優先序最前的 limit 項
pub fn prioritize<'a>(items: &[FocusItem<'a>], limit: usize) -> Vec<FocusItem<'a>> {
    items[..limit.min(items.len())].to_vec()
}

/// focus_table：compact＝優先序與項目併成一欄（PDF 主頁）；short＝主要疑點截斷字數
pub fn focus_table(items: &[FocusItem], iso: bool, short: Option<usize>, compact: bool) -> Table {
    let cut = |t: &str| -> String {
        match short {
            Some(n) if t.chars().count() > n => format!("{}…", t.chars().take(n - 1).collect::<String>()),
            _ => t.to_string(),
        }
    };
    let when = |x: &FocusItem| -> String {
        if let Some(g) = x.seg { return seg_when(g.t_start, g.t_end, iso); }
        let e = x.ev.unwrap();
        if compact && e.t_end != e.t_start { return format!("{}～{}", tf(e.t_start, F_DAY), tf(e.t_end, "%m-%d")); }
        ev_when(e, iso)
    };
    let tail = |x: &FocusItem| -> Vec<String> {
        vec![when(x), fmt_da(x.net),
             x.ev.map_or_else(|| grade_text(x.grade).unwrap_or("—").to_string(), grade_label),
             cut(&x.checks), x.action.clone(), x.status.to_string()]
    };
    let rest = ["時間 (UTC)", "淨 Δa (km)", "證據等級", "主要疑點", "建議行動", "複核狀態"];
    if compact {
        let mut cols = vec!["優先序／項目".to_string()];
        cols.extend(s(&rest));
        let rows = items.iter().map(|x| { let mut v = vec![format!("{} {}", x.pid, x.id)]; v.extend(tail(x)); v }).collect();
        return (cols, rows);
    }
    let mut cols = s(&["優先序", "項目"]);
    cols.extend(s(&rest));
    let rows = items.iter().map(|x| { let mut v = vec![x.pid.clone(), x.id.clone()]; v.extend(tail(x)); v }).collect();
    (cols, rows)
}

// ── 表格 ────────────────────────────────────────────────────────────────────

/// catalog_review_table：編目複核紀錄
pub fn catalog_review_table(events: &[Event], iso: bool) -> Table {
    let cols = s(&["項目", "時間 (UTC)", "觸發原因", "編目檢查狀態", "自動檢查結果", "判讀狀態"]);
    let rows = events.iter().filter_map(|e| e.catalog_review.as_ref().map(|cr| vec![
        format!("#{}", e.no), ev_when(e, iso), if cr.trigger.is_empty() { "—".into() } else { cr.trigger.clone() },
        cr.status.clone(), cr.result.clone(), cr.interp.clone()])).collect();
    (cols, rows)
}

/// station_keeping_table：GEO 東西段／南北組
pub fn station_keeping_table(sk: &[StationKeeping], iso: bool) -> Table {
    let cols = s(&["段", "類別", "起訖 (UTC)", "涵蓋事件", "事件數", "累計 Δa (km)", "累計 Δi (°)", "時距 (天)",
                   "平均速率 (km/天)", "主要方向"]);
    let rows = sk.iter().map(|x| vec![
        x.id.clone(), if x.kind == "EW" { "東西位置保持" } else { "南北線索（Δi 同步）" }.into(),
        seg_when(x.t_start, x.t_end, iso),
        if x.events.len() > 2 { format!("#{}–#{}", x.events[0], x.events.last().unwrap()) }
        else { x.events.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join("、") },
        x.events.len().to_string(), fmt_da(x.cum_da), fxs(x.cum_di, 3), fx(x.days, 1), fxs(x.rate_km_d, 3),
        x.direction.to_string()]).collect();
    (cols, rows)
}

/// event_table：full＝附錄 A-1 十欄；否則六欄精簡表
pub fn event_table(events: &[Event], full: bool, iso: bool) -> Table {
    if full {
        let cols = s(&["事件", "偵測時段 (UTC)", "類型", "事件淨 Δa", "最大單筆 Δa", "規則標記", "輔助通道", "所屬段",
                       "事件狀態", "主要疑點／複核註記"]);
        let rows = events.iter().map(|e| vec![
            format!("#{}", e.no), ev_when(e, iso), e.ev_type.into(), fmt_da(e.net_da), fmt_da(e.main_da),
            e.n_flags.to_string(), ev_channels(e, false, "、"), ev_groups(e), e.state.into(), ev_checks(e)]).collect();
        (cols, rows)
    } else {
        let cols = s(&["事件", "偵測時段 (UTC)", "類型", "淨 Δa (km)", "證據等級", "建議行動"]);
        let rows = events.iter().map(|e| vec![
            format!("#{}", e.no), ev_when(e, iso), e.ev_type.into(), fmt_da(e.net_da), grade_label(e), e.action.clone()])
            .collect();
        (cols, rows)
    }
}

/// assessment_table：附錄 A-2 事件評估
pub fn assessment_table(events: &[Event]) -> Table {
    let cols = s(&["事件", "跨度 (天)", "活躍日數", "速率 (km/天)", "σΔa (m)", "SNR", "顯著性", "根數一致性註記", "證據等級",
                   "建議行動"]);
    let rows = events.iter().map(|e| vec![
        format!("#{}", e.no), fx(e.span_d, 1), e.active_days.to_string(),
        e.rate_km_d.map_or("—".into(), |v| fxs(v, 2)), fx(e.sigma_km * 1000.0, 1), fmt_snr(e.snr),
        e.significance.into(), fmt_elems(&e.elements), grade_cell(e), e.action.clone()]).collect();
    (cols, rows)
}

/// segment_table：附錄 A-3 連續機動段
pub fn segment_table(segments: &[Segment], iso: bool) -> Table {
    let cols = s(&["機動段", "起訖 (UTC)", "涵蓋事件", "累計 Δa (km)", "時距 (天)", "平均速率 (km/天)", "證據等級（最高）"]);
    let rows = segments.iter().map(|g| vec![
        format!("C{}", g.no), seg_when(g.t_start, g.t_end, iso),
        format!("#{}–#{}（{} 個）", g.events[0], g.events.last().unwrap(), g.events.len()),
        fmt_da(g.cum_da), fx(g.days, 1), fxs(g.rate_km_d, 2), grade_text(g.grade).unwrap_or("—").into()]).collect();
    (cols, rows)
}

/// low_conf_table：低置信複核項
pub fn low_conf_table(r: &Report, iso: bool) -> Table {
    let f = if iso { F_ISO_MIN } else { "%Y-%m-%d %H:%M" };
    let cols = s(&["項目", "案件", "來源", "時間 (UTC)", "峰值", "優先序", "診斷標記", "狀態"]);
    let rows = r.low_conf.iter().enumerate().map(|(i, x)| vec![
        format!("R{}", i + 1), x.case.clone(), x.source.clone(), tf(x.epoch, f), x.value.clone(), x.priority.into(),
        if x.tags.is_empty() { "—".into() } else { x.tags.join("、") }, x.status.into()]).collect();
    (cols, rows)
}

// ── 文字 ────────────────────────────────────────────────────────────────────

/// altitude_summary：遠地點／近地點高度歷史一句話摘要
pub fn altitude_summary(r: &Report) -> String {
    let Some(ah) = &r.alt_history else { return "TLE 不足，未計算遠地點／近地點高度歷史。".into() };
    format!("公開 TLE 推算之遠地點／近地點高度（{}～{}，{} 筆 TLE、每日一點共 {} 點）：整個時窗遠地點 {} km、近地點 {} km；\
             遠地點 {}–{} km、近地點 {}–{} km。",
            r.d0, r.d1, ah.n_tle, ah.n_days, fxs(ah.d_apogee, 1), fxs(ah.d_perigee, 1),
            fx(ah.apogee_range.0, 0), fx(ah.apogee_range.1, 0), fx(ah.perigee_range.0, 0), fx(ah.perigee_range.1, 0))
}

pub const ALT_HISTORY_NOTE: &str = "高度＝每 UTC 日最後一筆 TLE 以 SGP4 傳播一圈之 WGS84 大地高度最大／最小值（與 KeepTrack \
    Altitude History 同口徑；地球扁率使中緯度軌道的大地高度沿軌起伏可達十餘公里）。\
    TLE 平均根數 a(1±e) − 6378.137 km 的數值另列於 CSV（apogee_mean_km／perigee_mean_km）。";
pub const ALT_HISTORY_NOTE_MEAN: &str = "高度＝a(1±e) − 6378.137 km（TLE 平均根數，每 UTC 日取最後一筆；本次未能以 SGP4 計算大地高度）。";

pub fn alt_history_note(r: &Report) -> &'static str {
    if r.alt_history.as_ref().is_some_and(|a| a.definition == "geodetic") { ALT_HISTORY_NOTE } else { ALT_HISTORY_NOTE_MEAN }
}

/// detect_cap_lines：偵測能力四項
pub fn detect_cap_lines(r: &Report) -> Vec<String> {
    let Some(dc) = &r.detect_cap else { return vec![] };
    let few = dc.n_months < 3;
    let mut out = vec![
        format!("σΔa 中位數（未標記轉換、逐月）：{} m{}", fx(dc.sigma_med_m, 1),
                if few { format!("（未標記轉換僅 {} 筆、有效月份 {} 個，僅供參考）", dc.n_unflagged, dc.n_months) } else { String::new() }),
        format!("{}{}", if dc.p95_all { "近 90 天全部轉換 P95 |Δa|（未標記樣本不足，含已標記轉換）：" } else { "近 90 天未標記轉換 P95 |Δa|：" },
                dc.p95_90d_m.map_or("樣本不足".into(), |v| format!("{} m", fx(v, 0)))),
        format!("單次事件最低可辨識量級（SNR ≥ 20）：約 {} m", fx(dc.min_detect_m, 0)),
    ];
    if let Some((da, ep)) = dc.max_unlisted {
        out.push(format!("本期最大未列入事件之單筆 Δa：{} km（{}）", fmt_da(da), tf(ep, F_DAY)));
    }
    out
}

/// kpi_tiles：主頁三個重點指標 (標題, 數值, 副標)
pub fn kpi_tiles(r: &Report) -> Vec<(String, String, String)> {
    let events = &r.events;
    let gc = |g: &str| events.iter().filter(|e| e.grade == g).count();
    let mj = r.max_jump.as_ref();
    let mj_txt = mj.map_or("—".to_string(), |m| format!("{} km", fmt_da(m.da)));
    let segs = &r.segments;
    let t1 = if !segs.is_empty() {
        let hi: Vec<String> = segs.iter().filter(|x| x.high).map(|x| format!("C{}", x.no)).collect();
        ("主要分析單位：連續機動段".to_string(), format!("{} 段", segs.len()),
         format!("共 {} 個候選事件｜高優先 {}", events.len(), if hi.is_empty() { "無".into() } else { hi.join("、") }))
    } else if !events.is_empty() {
        ("候選事件".to_string(), format!("{} 次", events.len()),
         format!("E3 高優先 {}｜E2 {}｜E1 {}{}", gc("E3"), gc("E2"), gc("E1"),
                 if gc("D") > 0 { format!("｜D {}", gc("D")) } else { String::new() }))
    } else {
        let n_low = r.low_conf.len();
        ("候選事件".to_string(), "0 次".to_string(),
         if n_low > 0 { format!("低置信複核項 {n_low} 筆") } else { "L1 規則式未觸發".into() })
    };
    let t2 = if let Some(top) = max_abs_net(events) {
        ("最大事件淨 Δa".to_string(), format!("{} km", fmt_da(top.net_da)),
         format!("事件 #{}｜最大單筆相鄰 TLE Δa {mj_txt}", top.no))
    } else {
        ("最大單筆相鄰 TLE Δa".to_string(), mj_txt,
         mj.map_or(String::new(), |m| format!("{}（未列入事件）", tf(m.epoch, F_DAY))))
    };
    vec![t1, t2, ("全期間首末差".into(), format!("{} km", fxs(r.first_last_da, 2)), "末筆 − 首筆 TLE 半長軸".into())]
}

/// max(events, key=|net_da|)：第一個最大值
fn max_abs_net(events: &[Event]) -> Option<&Event> {
    let mut best: Option<&Event> = None;
    for e in events {
        if best.is_none_or(|b| e.net_da.abs() > b.net_da.abs()) { best = Some(e); }
    }
    best
}

/// summary_sentences：執行摘要（PDF 主頁、App、Markdown 共用）
pub fn summary_sentences(r: &Report, appendix_ref: &str) -> Vec<String> {
    let events = &r.events;
    let mj = r.max_jump.as_ref();
    let dd = &r.drag_only;
    let ext = "外部複核狀態：無；未取得營運者公告、精密星曆或接近事件資料。".to_string();
    if events.is_empty() {
        let lc = &r.low_conf;
        // dict 依首次出現順序
        let mut by: Vec<(&str, usize)> = Vec::new();
        for x in lc {
            match by.iter_mut().find(|(k, _)| *k == x.source) { Some(p) => p.1 += 1, None => by.push((&x.source, 1)) }
        }
        let s1 = if !lc.is_empty() {
            format!("L1 規則式未觸發；但存在 {} 筆低置信複核項（{}），未列為候選事件，見下表與{appendix_ref}。", lc.len(),
                    by.iter().map(|(k, v)| format!("{k} {v} 次")).collect::<Vec<_>>().join("、"))
        } else { "L1 規則式未觸發，本期無候選事件。".into() };
        let mut out = vec![s1, format!("全期間首末半長軸差 {} km。", fxs(r.first_last_da, 2))];
        if let Some(dc) = &r.detect_cap {
            out.push(format!("偵測能力：σΔa 中位數 {} m，單次事件最低可辨識量級（SNR ≥ 20）約 {} m{}。",
                             fx(dc.sigma_med_m, 1), fx(dc.min_detect_m, 0),
                             dc.max_unlisted.map_or(String::new(), |(da, _)| format!("；本期最大單筆 Δa {} km，未達規則門檻", fmt_da(da)))));
        }
        out.push("未偵測到不代表未機動：機動量小於上述界限、或 TLE 更新稀疏時，本方法可能無法分辨。".into());
        out.push(ext);
        return out;
    }
    let gc = |g: &str| events.iter().filter(|e| e.grade == g).count();
    let l1_points = r.l1.res.combined.iter().filter(|&&b| b).count();
    let days = tle_span_days(r);
    let mut out = vec![format!("候選事件 {} 個（E3 {}、E2 {}、E1 {}{}；由 {l1_points} 筆規則候選點合併），密度 {} 件／{} 天{}。",
        events.len(), gc("E3"), gc("E2"), gc("E1"),
        if gc("D") > 0 { format!("、D 資料品質待查 {}", gc("D")) } else { String::new() },
        events.len(), fx(days, 0),
        if days >= 30.0 { format!("（約 {} 次/月）", fx(events.len() as f64 / days * 30.0, 2)) } else { String::new() })];
    let segs = &r.segments;
    if !segs.is_empty() {
        let n_in: usize = segs.iter().map(|x| x.events.len()).sum();
        let hi: Vec<String> = segs.iter().filter(|x| x.high).map(|x| format!("C{}", x.no)).collect();
        let desc = if segs.len() <= 2 {
            segs.iter().map(|x| format!("C{} {}，累計 {} km、平均約 {} km/天", x.no, seg_when(x.t_start, x.t_end, false),
                                        fmt_da(x.cum_da), fxs(x.rate_km_d, 2))).collect::<Vec<_>>().join("；")
        } else {
            segs.iter().map(|x| format!("C{} {} km", x.no, fmt_da(x.cum_da))).collect::<Vec<_>>().join("、") + "；起訖與速率見附錄 A-3"
        };
        out.push(format!("主要分析單位：連續機動段 {} 段（{desc}），涵蓋 {n_in} 個候選事件{}。建議以機動段而非離散事件解讀；經人工確認後，再評估是否更新碰撞風險產品。",
                         segs.len(), if hi.is_empty() { String::new() } else { format!("；高優先機動段：{}", hi.join("、")) }));
    }
    let top = max_abs_net(events).unwrap();
    out.push(format!("最大事件淨 Δa {} km（{}，事件 #{}）；全期間首末半長軸差 {} km。", fmt_da(top.net_da), tf(top.t_start, F_DAY),
                     top.no, fxs(r.first_last_da, 2)));
    let n_spike = events.iter().filter(|e| e.quality_note == STATUS_SPIKE).count();
    let mut st = format!("所有事件均為候選，非已確認推進機動{}。",
        if n_spike > 0 { format!("；其中 {n_spike} 件呈回跳型態（D），需先排除 TLE 擬合異常、編目交叉標記或定軌更新") } else { String::new() });
    if let Some(m) = mj {
        // not mj.get("event_no")：None 或 0 皆為假
        if m.event_no.unwrap_or(0) == 0 && m.da.abs() >= 5.0 { st += "最大單筆跳變未被規則標記，建議複核。"; }
    }
    out.push(st);
    let (items, n_rest) = focus_items(r);
    let ids = |xs: &[&FocusItem]| xs.iter().map(|x| x.id.as_str()).collect::<Vec<_>>().join("、");
    let d_it: Vec<&FocusItem> = items.iter().filter(|x| x.tier == "D").collect();
    let p1: Vec<&FocusItem> = items.iter().filter(|x| x.tier == "P1").collect();
    let p2: Vec<&FocusItem> = items.iter().filter(|x| x.tier == "P2").collect();
    let mut rec: Vec<String> = Vec::new();
    if !d_it.is_empty() { rec.push(format!("資料品質優先（D）{}：先確認資料再重算等級", ids(&d_it))); }
    if !p1.is_empty() { rec.push(format!("立即複核（P1）{} 項：{}", p1.len(), ids(&p1))); }
    if !p2.is_empty() {
        rec.push(format!("排程複核（P2）{} 項{}", p2.len(),
                         if p2.len() > P2_MAIN_MAX { format!("（主表列前 {P2_MAIN_MAX} 項）") } else { String::new() }));
    }
    let cr: Vec<&Event> = events.iter().filter(|e| e.catalog_review.is_some()).collect();
    if !cr.is_empty() {
        let stop: Vec<&&Event> = cr.iter().filter(|e| e.catalog_review.as_ref().unwrap().interp == "暫停機動解釋").collect();
        rec.push(format!("{} 先查編目{}", cr.iter().take(6).map(|e| format!("#{}", e.no)).collect::<Vec<_>>().join("、"),
                         if stop.is_empty() { String::new() }
                         else { format!("（{} 暫停機動解釋）", stop.iter().map(|e| format!("#{}", e.no)).collect::<Vec<_>>().join("、")) }));
    }
    out.push(format!("{}{}", if rec.is_empty() { "無需優先複核之項目".to_string() } else { rec.join("；") + "，優先序見下表" },
                     if n_rest > 0 { format!("。其餘 {n_rest} 個待觀察事件見附錄 A。") } else { "。".into() }));
    let dq = &r.data_quality;
    if r.l1.orbit_class == "GEO" {
        let ew: Vec<&StationKeeping> = r.station_keeping.iter().filter(|x| x.kind == "EW").collect();
        let ns: Vec<&StationKeeping> = r.station_keeping.iter().filter(|x| x.kind == "NS").collect();
        let mut t = format!("GEO 定點保持會產生週期性小幅 Δa{}。",
            match dq.dt_median_h { Some(h) if h != 0.0 => format!("（本期 TLE 間隔中位數約 {} 小時、更新稀疏）", fx(h, 0)), _ => String::new() });
        if !ew.is_empty() {
            let n_in: usize = ew.iter().map(|x| x.events.len()).sum();
            t += &format!("位置保持節奏：東西 {} 段（涵蓋 {n_in} 個小幅事件）{}；段間方向轉折為候選東西修正時點，見附錄 A 位置保持段。",
                          ew.len(), if ns.is_empty() { String::new() } else { format!("、南北線索 {} 組（Δi 同步）", ns.len()) });
        } else {
            t += "相鄰 TLE 差值易累積大量 E1 事件，宜以機動段與 E2／E3 為主判讀。";
        }
        out.push(t);
    }
    let lone: Vec<&Event> = events.iter().filter(|e| e.ev_type == TYPE_SEG && e.segment.is_none()).collect();
    if !lone.is_empty() {
        out.push(format!("事件 {} 為連續機動段，建議以整段解讀。", lone.iter().take(4)
            .map(|e| format!("#{}（跨 {} 天、淨 {} km）", e.no, fx(e.span_d, 1), fmt_da(e.net_da))).collect::<Vec<_>>().join("、")));
    }
    if let Some(p) = &r.prior { out.push(format!("營運先驗（非本期資料證據）：{}。", p.short)); }
    if !dd.is_empty() {
        out.push(format!("另有 {} 次{}事件未與候選事件重疊（{}{}），可能是規則式門檻未涵蓋的小幅變化，建議一併複核（{appendix_ref}）。",
                         dd.len(), drag_label(r.high_orbit), dd[..dd.len().min(6)].join("、"), if dd.len() > 6 { "等" } else { "" }));
    }
    if !r.drag_accum.is_empty() {
        out.push(format!("另 {} 次殘差屬預期累積（實測幾乎不變），非離散變化。", r.drag_accum.len()));
    }
    out.push(ext);
    out
}

/// tle_span_days（報表 JSON 同名欄位）：TLE 首末筆涵蓋天數，至少 1
fn tle_span_days(r: &Report) -> f64 {
    let span = r.df.last().unwrap().epoch_ns - r.df[0].epoch_ns;
    (span as f64 / 1e9 / 86400.0).max(1.0)
}

/// _suppression_lines：抑制規則漏檢風險與固定殘差門檻揭露
pub fn suppression_lines(r: &Report) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(sp) = r.suppression.as_ref().filter(|s| s.n_sup > 0) {
        let mut t = format!("‧ 抑制規則漏檢風險：抑制旗標涵蓋 {}／{} 筆轉換（{}，多數本來就未達偵測門檻）；其中原已被偵測規則標記、因抑制而扣除者 \
            {} 筆。被抑制轉換的 |Δa| 中位數 {} m、P95 {} m、最大 {} km",
            sp.n_sup, sp.n_tr, pct0(sp.n_sup as f64 / sp.n_tr as f64), sp.n_removed,
            fx(sp.sup_absda_p50.unwrap() * 1000.0, 0), fx(sp.sup_absda_p95.unwrap() * 1000.0, 0), fx(sp.sup_absda_max.unwrap(), 3));
        if let Some(n) = sp.n_sup_drag_hi {
            t += &format!("；其中阻力殘差仍 > 0.30 km 者 {n} 筆（可能被壓掉的小幅變化）");
        }
        out.push(t + "。抑制規則對本星的召回率／誤報率需逐星標註資料，本報表未提供。");
    }
    if let Some((p95, p99)) = r.drag_pctl {
        out.push(format!("‧ 殘差門檻：本星 |阻力殘差| P95 {} km、P99 {} km。附錄 B 採跨星固定門檻 \
            0.30 km 以維持可比性；固定門檻對低軌、阻力大的目標較易觸發，對高軌目標較易漏檢。\
            依各星分位數或高度、B*、F10.7 調整的自適應門檻尚未完成驗證，未採用。", fx(p95, 3), fx(p99, 3)));
    }
    out
}

fn strategy_label(k: &str) -> &'static str {
    match k {
        "P2" => "P2 高度自適應 Δa 閾值",
        "P5" => "P5 F10.7 太陽活動強度調整",
        "P6" => "P6 星座／傾角族群基準倍率",
        "P4" => "P4 相鄰窗口補充判定",
        "other(di/de/dΩ)" => "其他根數（Δi／Δe）異常",
        "P1_suppress" => "P1 單調衰減抑制（判為大氣阻力自然衰減）",
        _ => "P3 高 B* 抑制（2026-11-15 起停用）",
    }
}

/// build_method_text：附錄 C「計數口徑與判定流程」。pipeline_version＝_pipeline_version()（程式與模型檔雜湊）
pub fn build_method_text(r: &Report, pipeline_version: &str) -> String {
    let cnt = |k: &str| r.l1.res.by_key(k).map_or(0, |v| v.iter().filter(|&&b| b).count());
    let sc_has = |k: &str| StrategyResult::KEYS.contains(&k);
    let detect: Vec<String> = ["P2", "P5", "P6", "P4", "other(di/de/dΩ)"].iter().filter(|k| sc_has(k))
        .map(|k| format!("{} {} 次", strategy_label(k), cnt(k))).collect();
    let suppress: Vec<String> = ["P1_suppress", "P3_suppress"].iter().filter(|k| sc_has(k))
        .map(|k| format!("{} {} 次", strategy_label(k), cnt(k))).collect();
    let l1_points = r.l1.res.combined.iter().filter(|&&b| b).count();
    let dq = &r.data_quality;
    let mut lines: Vec<String> = vec![
        "【各項計數的意義：口徑不同，不可相加，也不應直接當作機動次數比較】".into(),
        format!("‧ 規則候選點 {l1_points}：L1 規則式（P1–P6）標記的相鄰 TLE 轉換數。"),
        format!("‧ 候選事件 {}：上述候選點依時間合併而成；本報表主頁以此為主要事件數。\
            事件密度＝候選事件數 ÷ TLE 首末筆實際涵蓋天數，次/月以 30 天換算；涵蓋不足 30 天時只列件數與天數。", r.events.len()),
    ];
    if let Some(n) = r.drag_events {
        let mut t = format!("‧ 殘差候選事件 {n}：|阻力模型殘差| > 0.30 km 的時點，以同一規則合併（附錄 B）。殘差異常不等同推進機動。");
        if !r.drag_only.is_empty() {
            t += &format!("其中 {} 次未與任何候選事件重疊（{}）：L1 的高度自適應門檻會漏掉分成數筆、單筆未達門檻的小幅變化，\
                此類日期列於主頁供複核，但不併入候選事件。", r.drag_only.len(), r.drag_only.join("、"));
        }
        if !r.drag_accum.is_empty() {
            t += &format!("另有 {} 次屬「預期累積」（{}）：事件內每筆 |實測 Δa| 都小於殘差的 50%，殘差主要來自阻力預期值，\
                常見於軌道維持中的衛星遇到較長 TLE 空窗，不代表發生離散變化。", r.drag_accum.len(), r.drag_accum.join("、"));
        }
        lines.push(t);
    }
    if let Some(m) = &r.ml {
        lines.push(format!("‧ ML 候選窗口 {}：逐窗 ML 模型（7 天窗）分數超過其門檻、且阻力殘差 > 0.30 km 的窗口數。",
                           m.series.flag.iter().filter(|&&b| b).count()));
    }
    if let Some(f) = &r.fusion {
        if !f.fusion.is_empty() {
            let fmax = f.fusion.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            lines.push(format!("‧ L3 融合評分器：期間最高分數 {}，操作門檻 {}{}。此分數為模型輸出，未針對本衛星所屬族群校準，不可解讀為「機動發生機率」。",
                fx(fmax, 3), f.thr.map_or("nan".into(), |t| fx(t, 3)),
                r.fusion_events.map_or(String::new(), |n| format!("，超門檻點合併後 {n} 次"))));
        }
    }
    let nt = dq.n_transitions.max(1);
    lines.push(format!("‧ L2 統計變點通道（僅作輔助證據、不作事件計數；逐點觸發、未合併，單一通道對雜訊敏感）。觸發密度（每 100 筆相鄰轉換）：{}。",
        L2::KEYS.iter().map(|k| {
            let n = r.l2.get(k).unwrap().events.len();
            format!("{k} {}（{n} 次）", fx((100 * n) as f64 / nt as f64, 1))
        }).collect::<Vec<_>>().join("、")));
    lines.extend([
        String::new(),
        "【判定流程】".into(),
        "‧ 主判為 L1 規則式：候選事件清單完全由 L1 規則候選點產生。".into(),
        "‧ 時間合併：候選點依時間排序，與前一點相隔 ≤ 48 小時即併入同一事件（連鎖合併），因此單一事件的總跨度可以超過 48 小時。".into(),
        "‧ 輔助通道：阻力殘差、L3 融合、ML 窗口、L2 不增刪事件；事件起訖前後 24 小時內有觸發即記一類，L2 需至少 2 個通道同時觸發才記一類。".into(),
        "‧ 各通道並非獨立觀測：ML 窗口的判定含阻力殘差條件，L3 融合評分器的輸入含 L2 分數與阻力殘差。\
         多通道一致觸發是值得優先複核的理由，不代表獨立驗證，也不是推進機動的確認。".into(),
        "‧ 長 TLE 空窗：事件內候選轉換跨 7 天以上時不列 E3，且發生時間無法定位；下降量可由阻力預期解釋者列 E1。".into(),
        format!("‧ 複核註記（依時間序列型態，與輔助通道多寡無關）：「{STATUS_SPIKE}」＝事件內有方向相反、\
                 幅度大於 1 km 且淨變化不到最大跳變 20% 的跳變；「{STATUS_NOISE}」＝事件內單筆 |Δa| 均小於 50 m。"),
        String::new(),
        "【事件評估欄位（R3）】".into(),
        format!("‧ 事件類型：「{TYPE_SEG}」＝跨度 ≥ 2 天、有候選點的日期 ≥ 3 天，且 ≥ 80% 候選點與淨 Δa 同向；\
                 「{TYPE_JUMP}」＝跨度 ≤ 1.5 天；其餘為「{TYPE_MULTI}」。"),
        "‧ 雜訊基線與 SNR：σΔa＝事件前後各 45 天內未被標記之相鄰轉換 Δa 的穩健標準差（1.4826 × MAD，\
         下限 1 m）；SNR＝|事件淨 Δa| ÷（σΔa × √k），k 為事件涵蓋的轉換數。\
         顯著性：SNR ≥ 20 為高、5–20 為中、< 5 為低。\
         σΔa 衡量的是相鄰 TLE 之間的隨機起伏；SNR 高只表示變化不是相鄰 TLE 的隨機抖動，\
         不能排除定軌更新造成的系統性跳變。報表中「≥1000」為顯示上限（σΔa 觸及 1 m 下限或量級極大時常見），\
         不代表無限大或計算錯誤；原始值見 CSV 的 snr 欄。".into(),
        "‧ 根數一致性註記：事件內任一候選轉換的 Δi、Δe 或 ΔRAAN 殘差偏離鄰近中位數超過 6 倍穩健標準差。\
         Δi★ 獨立意義較高（需平面外分量）；Δe 與切向推進相容、ΔΩ 可能為 Δa 改變節點進動率所致，皆非獨立證據。\
         僅列為資訊、不計入證據等級，也不能作為機動確認。".into(),
        "‧ 證據等級：E3 高優先複核＝顯著性高，且（至少 3 類輔助通道一致並含 L3 融合或 ML 模型通道、或屬連續機動段、\
         或 |淨 Δa| ≥ 10 km）；ML 窗口模型與 L3 融合評分器只以 Starlink 訓練，非 Starlink 衛星僅因\
         「≥3 類輔助通道含 ML／融合」而達 E3 者改列 E2 並標「ML 輔助」；E2 人工複核＝顯著性中以上且至少 2 類輔助通道一致，但未達 E3；\
         E1 待觀察＝其餘（含顯著性低、量級近 TLE 雜訊或輔助通道不足者）；\
         D 資料品質待查＝呈「回跳型態」者——可能是 TLE 擬合異常、編目交叉標記或定軌更新，\
         也可能是真實且劇烈的軌道變化，故不與低顯著性事件同列 E1，並附「資料確認後等級」（假設資料無誤時依上列規則重算）。\
         等級反映的是複核優先順序，不是機動發生機率。".into(),
        format!("‧ 事件狀態（與等級分開記錄）：「{STATE_DQ}」＝回跳型態或編目硬證據（國際編目號改變、單筆 |Δi| 異常、\
                 line1／line2 編號不一致）；「{STATE_LOWSIG}」＝顯著性低或量級近 TLE 雜訊；「{STATE_WEAK}」＝顯著性中以上但輔助\
                 通道不足；「{STATE_CAND}」＝E2／E3。「{STATE_EXCL}」只在人工複核確認後更新，本報表不自動給出。"),
        "‧ 重點複核項目（主頁）依優先序排列：D＝資料品質優先複核；P1 立即複核＝E3、|淨 Δa| ≥ 10 km、\
         有編目疑點，或高優先機動段；P2 排程複核＝其餘 E2、|淨 Δa| ≥ 1 km 的事件或機動段。\
         D 與 P1 全數列出，P2 主表最多 6 項（依等級、量級），其餘見完整清單。連續機動段以段為單位列出。".into(),
        "‧ 編目複核紀錄：有編目疑點的事件記錄觸發原因、編目檢查狀態（初始「待檢查」）、自動檢查結果與判讀狀態；\
         自動檢查命中編號類硬證據者「暫停機動解釋」，僅有大幅跳變或對稱升降者「暫列候選機動」。\
         人工核對後應將狀態更新為「已排除」「疑似交叉標記」或「維持候選」。".into(),
        format!("‧ 低置信複核項：殘差峰值 ≥ 1 km 列 P1、其餘 P2；複核期限預設「下次接近評估前」，狀態初始為「待複核」。\
                 相隔 72 小時內者合併為同一複核案件，並標註資料缺口、高阻力、太陽活躍、連續段。\
                 非 Starlink 衛星之 L3 融合評分器超門檻時點不列入（真值驗證於營運方認證安靜期內全為誤報）{}。",
                if r.low_conf_suppressed > 0 { format!("，本期略去 {} 筆", r.low_conf_suppressed) } else { String::new() }),
        "‧ 偵測能力：σΔa 中位數＝未標記轉換逐月穩健標準差的中位數；單次可辨識量級＝\
         20 × σΔa（單筆轉換 SNR ≥ 20）；近 90 天 P95＝期末 90 天未標記轉換 |Δa| 的 95 百分位。\
         量級低於此界限的機動，本方法可能無法與 TLE 雜訊區分。".into(),
        "‧ 編目一致性與主要疑點：單筆 |Δa| ≥ 50 km、單筆 |Δi| > 0.2°、國際編目號在事件前後改變，\
         或 30 天內出現量級相近（差 ≤ 15%）的反向大幅事件（對稱升降），均標為「先查編目」：\
         應先核對 NORAD 編號、國際編目號與根數族群連續性，排除編目交叉標記或定軌更新後再進入機動解釋。\
         此標記不改變證據等級——真實的升軌–降軌相位調整也會呈現對稱升降。".into(),
        format!("‧ 連續機動段：相鄰、同向，且各自為「{TYPE_SEG}」或 |淨 Δa| ≥ 10 km 的事件，\
                 彼此相隔 ≤ 30 天者合為一段；累計 Δa 取段首事件前最後一筆 TLE 至段末事件末筆 TLE \
                 的半長軸差（含段間漂移），平均速率＝累計 Δa ÷ 該時距。"),
    ]);
    if r.l1.orbit_class == "GEO" {
        lines.push("‧ GEO 位置保持段：東西（EW）＝不屬機動段、無複核註記與編目疑點、|淨 Δa| < 10 km 的事件，\
            編號相鄰、同向且相隔 ≤ 10 天者合為一段（≥ 3 個）；同向小幅 Δa 的累積可能是經度漂移本身，\
            也可能是小幅推進序列，方向轉折處才是候選的東西修正時點。南北（NS）＝根數一致性註記含 Δi 的事件，\
            相隔 ≤ 30 天合為一組，僅作線索（Δi 改變需平面外推力）。".into());
        lines.push("‧ GEO 的「攝動殘差」通道：計算方式與低軌的阻力殘差相同（NRLMSIS），但 GEO 的大氣阻力可忽略，\
            此殘差主要反映模型、定軌與 TLE 擬合差異，只作參考，不代表顯著大氣阻力。".into());
    } else if r.high_orbit {
        lines.push("‧ 高軌目標的「攝動殘差」通道：計算方式與低軌的阻力殘差相同（NRLMSIS），但大氣阻力可忽略，\
            殘差主要反映模型與 TLE 擬合差異，只作參考。".into());
    }
    lines.extend([
        "‧ 外部複核狀態：本報表未取得營運者機動公告、精密星曆或接近事件資料，所有事件的外部複核狀態均為「無」。".to_string(),
        String::new(),
        "【L1 規則細項】".into(),
        format!("本期 {} 筆相鄰 TLE 轉換中，各判定規則各自標記的次數（可重疊）：{}。", r.l1.tr.len(), detect.join("、")),
        format!("抑制判定（判為大氣阻力自然衰減而扣除）：{}。", suppress.join("、")),
        "判定以 P2 高度門檻依序乘 P5（F10.7，倍率 1.0–1.8）與 P6（傾角族群）倍率之有效門檻為準\
         （MEO／GEO 為 0.05 km），加上其他根數與 P4 相鄰窗口補標；上列 P2、P5、P6 次數為各門檻單獨計算之參考值。".into(),
        format!("扣除抑制後，標記 {l1_points} 個規則候選點。"),
    ]);
    lines.extend(suppression_lines(r));
    lines.extend([
        String::new(),
        "【資料處理】".into(),
        format!("‧ 編目名稱：{}。", r.name.as_deref().filter(|n| !n.is_empty()).unwrap_or("（未取得）")),
        format!("‧ 原始 TLE {} 筆{}；有效 TLE {} 筆{}", dq.n_raw,
                if dq.n_dup > 0 { format!("；同一 epoch 重複收錄 {} 筆已去除（保留最後一筆）", dq.n_dup) } else { String::new() },
                dq.n_tle, dq.dt_median_h.map_or("。".into(), |h| format!("；TLE 間隔中位數約 {} 小時。", fx(h, 1)))),
        format!("‧ 有效相鄰轉換 {} 筆（N 筆 TLE 最多 N−1 筆轉換；時間差 ≤ 0 者略過）。", dq.n_transitions),
        "‧ 首末半長軸差＝期間最後一筆與第一筆 TLE 的半長軸差，描述整段期間的淨變化；\
         與各事件 Δa 的加總不同，後者只涵蓋被標記的轉換。".into(),
        format!("‧ 報表版本 {REPORT_VERSION}；分析流程版本 {pipeline_version}（偵測程式與模型檔內容的雜湊，\
                 同一版本的輸入資料應得到相同結果）。"),
    ]);
    lines.join("\n")
}

// ── CSV ─────────────────────────────────────────────────────────────────────

/// CSV 儲存格：對應 pandas 欄位型別的輸出（字串原樣、浮點 repr、整數、布林 True／False；NaN 為空）
enum Cell { S(String), F(f64), I(i64), B(bool) }

impl Cell {
    fn render(&self) -> String {
        match self {
            Cell::S(s) => s.clone(),
            Cell::F(x) => if x.is_nan() { String::new() } else { py_repr(*x) },
            Cell::I(i) => i.to_string(),
            Cell::B(b) => if *b { "True".into() } else { "False".into() },
        }
    }
}

/// csv.QUOTE_MINIMAL：含逗號、引號或換行才加引號，引號重複
fn csv_quote(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

const CSV_COLS: [&str; 45] = ["norad", "name", "period_start", "period_end", "report_version", "pipeline_version",
    "record_type", "id", "t_start_utc", "t_end_utc", "ev_type", "net_da_km", "max_da_km",
    "n_rule_flags", "aux_channels", "quality_note", "span_d", "active_days", "rate_km_d",
    "sigma_da_m", "snr", "significance", "elements_sync", "grade", "action", "segment",
    "checks", "catalog_suspect", "focus", "priority", "state", "grade_if_ok", "sk_group",
    "catalog_check_status", "catalog_check_result", "interpretation", "review_status",
    "review_due", "event_ref", "value", "apogee_km", "perigee_km", "apogee_mean_km",
    "perigee_mean_km", "external_review"];

/// report_csv：報表明細長表（record_type 區分 event／segment／sk_segment／low_conf／alt_daily／
/// detection_capability／rule_point），UTF-8 含 BOM，行尾 \n（同 Linux 上的 pandas）。
/// 外部基本資料（sat_info）有取得時以 record_type=sat_info 列輸出（id＝欄位、value＝值、aux_channels＝來源）。
pub fn report_csv(r: &Report, pipeline_version: &str) -> String {
    let cols = &CSV_COLS;
    let base = |m: &mut HashMap<&'static str, Cell>| {
        m.insert("norad", Cell::I(r.norad as i64));
        m.insert("name", Cell::S(r.name.clone().unwrap_or_default()));
        m.insert("period_start", Cell::S(r.d0.to_string()));
        m.insert("period_end", Cell::S(r.d1.to_string()));
        m.insert("report_version", Cell::S(REPORT_VERSION.into()));
        m.insert("pipeline_version", Cell::S(pipeline_version.into()));
    };
    let ts = |ns: i64| Cell::S(tf(ns, "%Y-%m-%dT%H:%M:%SZ"));
    let st = |x: &str| Cell::S(x.to_string());
    let (items, _) = focus_items(r);
    let pid: HashMap<String, String> = items.iter().map(|x| (x.id.clone(), x.pid.clone())).collect();
    let mut rows: Vec<HashMap<&'static str, Cell>> = Vec::new();
    for e in &r.events {
        let mut m = HashMap::new();
        base(&mut m);
        let id = format!("#{}", e.no);
        let p = pid.get(&id).cloned().unwrap_or_default();
        let cr = e.catalog_review.as_ref();
        m.insert("record_type", st("event"));
        m.insert("t_start_utc", ts(e.t_start));
        m.insert("t_end_utc", ts(e.t_end));
        m.insert("ev_type", st(e.ev_type));
        m.insert("net_da_km", Cell::F(py_round(e.net_da, 4)));
        m.insert("max_da_km", Cell::F(py_round(e.main_da, 4)));
        m.insert("n_rule_flags", Cell::I(e.n_flags as i64));
        m.insert("aux_channels", Cell::S(e.evidence.join("|")));
        m.insert("quality_note", st(e.quality_note));
        m.insert("span_d", Cell::F(py_round(e.span_d, 3)));
        m.insert("active_days", Cell::I(e.active_days as i64));
        if let Some(v) = e.rate_km_d { m.insert("rate_km_d", Cell::F(py_round(v, 4))); }
        m.insert("sigma_da_m", Cell::F(py_round(e.sigma_km * 1000.0, 2)));
        m.insert("snr", Cell::F(py_round(e.snr, 1)));
        m.insert("significance", st(e.significance));
        m.insert("elements_sync", Cell::S(e.elements.join("|")));
        m.insert("grade", st(e.grade));
        m.insert("action", Cell::S(e.action.clone()));
        m.insert("segment", Cell::S(e.segment.map_or(String::new(), |n| format!("C{n}"))));
        m.insert("checks", Cell::S(e.checks.join("|")));
        m.insert("catalog_suspect", Cell::B(e.catalog_suspect));
        m.insert("focus", Cell::B(is_focus(e) && e.segment.is_none()));
        m.insert("state", st(e.state));
        m.insert("grade_if_ok", st(e.grade_if_ok));
        m.insert("sk_group", Cell::S(e.sk.join("|")));
        m.insert("catalog_check_status", Cell::S(cr.map_or(String::new(), |c| c.status.clone())));
        m.insert("catalog_check_result", Cell::S(cr.map_or(String::new(), |c| c.result.clone())));
        m.insert("interpretation", Cell::S(cr.map_or(String::new(), |c| c.interp.clone())));
        m.insert("review_status", st(if p.is_empty() { "" } else { review_status(e) }));
        m.insert("priority", Cell::S(p));
        m.insert("id", Cell::S(id));
        m.insert("external_review", st("none"));
        rows.push(m);
    }
    let refs = |v: &[usize]| v.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(",");
    for g in &r.segments {
        let mut m = HashMap::new();
        base(&mut m);
        let id = format!("C{}", g.no);
        m.insert("record_type", st("segment"));
        m.insert("t_start_utc", ts(g.t_start));
        m.insert("t_end_utc", ts(g.t_end));
        m.insert("ev_type", st(TYPE_SEG));
        m.insert("net_da_km", Cell::F(py_round(g.cum_da, 4)));
        m.insert("span_d", Cell::F(py_round(g.days, 3)));
        m.insert("rate_km_d", Cell::F(py_round(g.rate_km_d, 4)));
        m.insert("grade", st(g.grade));
        m.insert("focus", Cell::B(true));
        m.insert("priority", Cell::S(pid.get(&id).cloned().unwrap_or_default()));
        m.insert("review_status", st("待複核"));
        m.insert("event_ref", Cell::S(refs(&g.events)));
        m.insert("id", Cell::S(id));
        rows.push(m);
    }
    for x in &r.station_keeping {
        let mut m = HashMap::new();
        base(&mut m);
        m.insert("record_type", st("sk_segment"));
        m.insert("id", Cell::S(x.id.clone()));
        m.insert("t_start_utc", ts(x.t_start));
        m.insert("t_end_utc", ts(x.t_end));
        m.insert("ev_type", st(if x.kind == "EW" { "東西位置保持" } else { "南北線索" }));
        m.insert("net_da_km", Cell::F(py_round(x.cum_da, 4)));
        m.insert("span_d", Cell::F(py_round(x.days, 3)));
        m.insert("rate_km_d", Cell::F(py_round(x.rate_km_d, 4)));
        m.insert("value", Cell::S(format!("cum_di_deg={}", fxs(x.cum_di, 4))));
        m.insert("action", st(x.direction));
        m.insert("event_ref", Cell::S(refs(&x.events)));
        rows.push(m);
    }
    for (i, x) in r.low_conf.iter().enumerate() {
        let mut m = HashMap::new();
        base(&mut m);
        m.insert("record_type", st("low_conf"));
        m.insert("id", Cell::S(format!("R{}", i + 1)));
        m.insert("t_start_utc", ts(x.epoch));
        m.insert("aux_channels", Cell::S(x.source.clone()));
        m.insert("value", Cell::S(x.value.clone()));
        m.insert("action", st(LOW_CONF_STEP));
        m.insert("priority", st(x.priority));
        m.insert("review_due", st(x.due));
        m.insert("review_status", st(x.status));
        rows.push(m);
    }
    if let Some(ah) = &r.alt_history {
        for a in &ah.daily {
            let mut m = HashMap::new();
            base(&mut m);
            m.insert("record_type", st("alt_daily"));
            m.insert("t_start_utc", ts(a.epoch_ns));
            m.insert("apogee_km", Cell::F(py_round(a.apogee_km, 3)));
            m.insert("perigee_km", Cell::F(py_round(a.perigee_km, 3)));
            m.insert("apogee_mean_km", Cell::F(py_round(a.apogee_mean_km, 3)));
            m.insert("perigee_mean_km", Cell::F(py_round(a.perigee_mean_km, 3)));
            m.insert("value", Cell::S(format!("definition={}", ah.definition)));
            rows.push(m);
        }
    }
    for [k, v, s] in super::sat_info::info_rows(r.sat_info.as_ref()) {
        let mut m = HashMap::new();
        base(&mut m);
        m.insert("record_type", st("sat_info"));
        m.insert("id", Cell::S(k));
        m.insert("value", Cell::S(v));
        m.insert("aux_channels", Cell::S(s));
        rows.push(m);
    }
    if let Some(dc) = &r.detect_cap {
        let mut m = HashMap::new();
        base(&mut m);
        m.insert("record_type", st("detection_capability"));
        m.insert("id", st("DC"));
        m.insert("sigma_da_m", Cell::F(py_round(dc.sigma_med_m, 2)));
        m.insert("value", Cell::S(format!("min_detect_m={}{}{}", fx(dc.min_detect_m, 0),
            dc.p95_90d_m.map_or(String::new(), |v| format!(";p95_90d_m={}", fx(v, 0))),
            dc.max_unlisted.map_or(String::new(), |(da, _)| format!(";max_unlisted_da_km={}", fxs(da, 4))))));
        m.insert("t_start_utc", dc.max_unlisted.map_or(st(""), |(_, ep)| ts(ep)));
        rows.push(m);
    }
    for p in &r.landing {
        let mut m = HashMap::new();
        base(&mut m);
        m.insert("record_type", st("rule_point"));
        m.insert("t_start_utc", ts(p.epoch));
        m.insert("max_da_km", Cell::F(py_round(p.sma_delta, 4)));
        m.insert("event_ref", Cell::S(p.event_no.filter(|&n| n != 0).map_or(String::new(), |n| format!("#{n}"))));
        rows.push(m);
    }
    if rows.is_empty() {
        let mut m = HashMap::new();
        base(&mut m);
        m.insert("record_type", st("none"));
        rows.push(m);
    }
    let mut out = String::from("\u{feff}");
    out += &cols.join(",");
    out.push('\n');
    for m in &rows {
        out += &cols.iter().map(|c| m.get(c).map_or(String::new(), |v| csv_quote(&v.render()))).collect::<Vec<_>>().join(",");
        out.push('\n');
    }
    out
}

// ── Markdown ────────────────────────────────────────────────────────────────

pub const VERSION_NOTES: [&str; 7] = [
    "R7.1（2026-11-29）：對應 2026-11-27 完成之修約（800 公里軌道高度以下半長軸變化偵測下限 2 公里、800 公里以上 100 公尺），\
     平均高度 ≥ 800 km 之轉換，L1 有效門檻上限改為 100 m（|Δa| ≥ 100 m 即標記），L2 補漏之單步門檻下限同步；800 km 以下規則不變。",
    "R7（2026-11-15）：L1 改以 P2×P5×P6 有效門檻判定（舊版取聯集使 P5、P6 無作用），P5 倍率上限 1.8；\
     依大樣本消融與福衛七號精密真值驗證，移除 ΔΩ 標記（只增誤報）與 P3 抑制（無作用）；非 Starlink 衛星之 ML 輔助 E3 改列 E2（ML 輔助）；非 Starlink 衛星之 L3 融合評分器不列入低置信複核項；\
     低置信複核項合併為複核案件並加診斷標記；E3 建議處置改為確認後再評估碰撞風險；低置信複核項新增「L2 統計變點」來源——L1 規則未標記的時段，若 ≥2 種 L2 方法\
     （CUSUM／BOCPD／SSA／MAD3σ）在 48 小時內同時觸發，且扣除背景衰減後淨 Δa 達該星 20σ 與 L1 單步門檻之較大值，\
     列為 P2 待複核，不併入候選事件、不影響證據等級。",
    "R6（2026-10-31）：ML 窗口可能標記的時點一律評分（舊版超過 220 筆時僅等距抽樣，長期間會漏掉 ML 通道、等級偏低）；\
     阻力殘差事件區分「實測有變化」與「預期累積」；事件密度改為件數／TLE 涵蓋天數＋次/月；\
     候選轉換跨 7 天以上 TLE 空窗的事件不列 E3 並加註，主頁主圖隨摘要長度縮放。",
    "R5（2026-10-30）：重點複核項目改依優先序（D 資料品質／P1 立即／P2 排程）排列並編號，P2 主表上限 \
     6 項，執行摘要建議與主表同源；回跳型態改列 D 並附資料確認後等級；新增事件狀態、編目複核紀錄、\
     GEO 東西／南北位置保持段、偵測能力、低置信項優先序／期限／狀態；多通道一致列出實際通道；\
     高軌目標阻力通道改稱「攝動殘差」；Markdown 目錄改用固定英文錨點。",
    "R4（2026-10-30）：證據等級納入量級（|淨 Δa| ≥ 10 km 且顯著性高即列 E3）；主頁改為「重點複核項目」\
     （連續機動段＋E2／E3 或 |淨 Δa| ≥ 1 km），其餘待觀察事件收合；新增事件密度、GEO 位置保持說明、編目一致性檢查與\
     主要疑點、SNR 顯示上限 ≥1000、根數一致性註記（Δi★）、沿軌相位漂移 1／3／7 天量級。",
    "R3（2026-10-30）：新增證據等級、雜訊基線 SNR、連續機動段、營運先驗、抑制漏檢風險、沿軌漂移假設，以及 CSV／Markdown 匯出。",
    "R2（2026-10-29）：L1 規則候選事件與輔助通道紀錄；主頁一頁摘要＋附錄 A–F。",
];

fn md_table(cols: &[String], rows: &[Vec<String>], right: &[&str]) -> String {
    let esc = |v: &str| v.replace('|', "\\|").replace('\n', " ");
    let mut out = vec![
        format!("| {} |", cols.iter().map(|c| esc(c)).collect::<Vec<_>>().join(" | ")),
        format!("|{}", cols.iter().map(|c| if right.contains(&c.as_str()) { "---:|" } else { "---|" }).collect::<String>()),
    ];
    for row in rows { out.push(format!("| {} |", row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(" | "))); }
    out.join("\n")
}

/// 【小標】轉粗體段落標題、‧ 條列轉 Markdown 清單
fn as_md(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for ln in text.split('\n') {
        let s = ln.trim();
        if s.starts_with('【') && s.ends_with('】') {
            let inner = &s['【'.len_utf8()..s.len() - '】'.len_utf8()];
            lines.extend([String::new(), format!("**{inner}**"), String::new()]);
        } else if let Some(rest) = s.strip_prefix('‧') {
            lines.push(format!("- {}", rest.trim()));
        } else {
            lines.push(s.to_string());
        }
    }
    lines.join("\n")
}

/// report_markdown：報表 Markdown 版（與 PDF 同源文字）。generated_at＝報表產生時間字串（Python datetime.isoformat＋Z）
pub fn report_markdown(r: &Report, pipeline_version: &str, generated_at: &str) -> String {
    let num = ["淨 Δa (km)", "事件淨 Δa", "最大單筆 Δa", "累計 Δa (km)", "時距 (天)", "平均速率 (km/天)", "跨度 (天)",
               "活躍日數", "速率 (km/天)", "σΔa (m)", "SNR", "規則標記", "累計 Δi (°)", "事件數", "峰值"];
    let dq = &r.data_quality;
    let events = &r.events;
    let segs = &r.segments;
    let sk = &r.station_keeping;
    let (cr_cols, cr_rows) = catalog_review_table(events, true);
    let (items, n_rest) = focus_items(r);
    let (main, overflow) = focus_split(&items, P2_MAIN_MAX);
    let mut sec: Vec<(&str, &str)> = vec![("summary", "執行摘要"), ("metrics", "重點指標"), ("satellite-info", "衛星基本資料"),
        ("altitude-history", "遠地點／近地點高度歷史"), ("detection-capability", "偵測能力"), ("focus", "重點複核項目")];
    if !cr_rows.is_empty() { sec.push(("catalog-review", "編目複核紀錄")); }
    if !segs.is_empty() { sec.push(("segments", "連續機動段")); }
    if !sk.is_empty() { sec.push(("station-keeping", "GEO 位置保持段")); }
    if !events.is_empty() { sec.push(("events", "完整候選事件")); }
    if !r.low_conf.is_empty() { sec.push(("low-confidence", "低置信複核項")); }
    sec.extend([("appendix-c", "附錄 C：計數口徑與判定流程"), ("appendix-f", "附錄 F：分析註記"),
                ("limitations", "資料品質與限制"), ("version-history", "版本變更")]);
    let title: HashMap<&str, &str> = sec.iter().cloned().collect();
    let head = |k: &str| vec![format!("<a id=\"{k}\"></a>"), String::new(), format!("## {}", title[k]), String::new()];
    let e = String::new;
    let mut out: Vec<String> = vec![
        format!("# 衛星軌道機動候選事件報告 — NORAD {}", r.norad), e(),
        format!("**NORAD {}｜{}｜{}｜{}～{}**  ", r.norad, display_name(r.name.as_deref()), r.l1.orbit_class, r.d0, r.d1),
        format!("平均高度約 {} km｜資料：{} 筆原始 TLE → {} 筆有效 TLE → {} 筆相鄰轉換{}｜報表版本 {REPORT_VERSION}",
                fx(r.alt_km_avg, 0), dq.n_raw, dq.n_tle, dq.n_transitions,
                if dq.n_dup > 0 { format!("（同一 epoch 重複收錄 {} 筆已去除）", dq.n_dup) } else { String::new() }),
        e(), "## 目錄".into(), e(),
    ];
    out.extend(sec.iter().map(|(k, h)| format!("- [{h}](#{k})")));
    out.push(e());
    out.extend(head("summary"));
    out.extend(summary_sentences(r, "附錄 B").iter().map(|x| format!("- {x}")));
    out.push(e());
    out.extend(head("metrics"));
    let kpi: Vec<Vec<String>> = kpi_tiles(r).into_iter().map(|(a, b, c)| vec![a, b, c]).collect();
    out.push(md_table(&s(&["指標", "數值", "說明"]), &kpi, &[]));
    out.push(e());
    out.extend(head("satellite-info"));
    let irows: Vec<Vec<String>> = super::sat_info::info_rows(r.sat_info.as_ref()).into_iter().map(|x| x.to_vec()).collect();
    if irows.is_empty() {
        out.extend(["未取得外部基本資料。".to_string(), e()]);
    } else {
        out.extend([md_table(&s(&["欄位", "值", "來源"]), &irows, &[]), e()]);
    }
    if let Some(info) = &r.sat_info {
        out.extend([super::sat_info::status_line(info), e()]);
    }
    out.extend(head("altitude-history"));
    out.extend([altitude_summary(r), e()]);
    if let Some(ah) = &r.alt_history {
        let rows: Vec<Vec<String>> = ah.daily.iter()
            .map(|a| vec![tf(a.day_ns, F_DAY), fx(a.apogee_km, 2), fx(a.perigee_km, 2)]).collect();
        out.extend([format!("*{}逐日數值見下方或 CSV（record_type=alt_daily）。*", alt_history_note(r)), e(),
                    "<details>".into(), format!("<summary>逐日遠地點／近地點高度（{} 點）</summary>", ah.n_days), e(),
                    md_table(&s(&["日期 (UTC)", "遠地點 (km)", "近地點 (km)"]), &rows, &["遠地點 (km)", "近地點 (km)"]),
                    e(), "</details>".into(), e()]);
    }
    out.extend(head("detection-capability"));
    let dcl = detect_cap_lines(r);
    if !dcl.is_empty() {
        out.extend(dcl.iter().map(|x| format!("- {x}")));
        out.extend([e(), "量級低於「單次事件最低可辨識量級」的機動，本方法可能無法與 TLE 雜訊區分（定義見附錄 C）。".into(), e()]);
    } else {
        out.extend(["本期轉換筆數不足，未計算偵測能力。".into(), e()]);
    }
    out.extend(head("focus"));
    if !items.is_empty() {
        let (c, rw) = focus_table(&main, true, None, false);
        out.extend(["依優先序排列：**D** 資料品質優先複核（先確認資料，再重算證據等級）；**P1** 立即複核（E3、|淨 Δa| ≥ \
                     10 km、有編目疑點或高優先機動段）；**P2** 排程複核（E2 或 |淨 Δa| ≥ 1 km）。連續機動段以段為單位列出。".into(), e(),
                    md_table(&c, &rw, &num), e()]);
        if !overflow.is_empty() {
            out.extend([format!("另有 P2 {} 項（{}）未列入主表，見「完整候選事件」。", overflow.len(),
                                overflow.iter().map(|x| x.id.as_str()).collect::<Vec<_>>().join("、")), e()]);
        }
        if n_rest > 0 {
            out.extend([format!("其餘 {n_rest} 個待觀察事件（E1、|淨 Δa| < 1 km）列於「完整候選事件」。"), e()]);
        }
    } else {
        out.extend(["本期無重點複核項目。".into(), e()]);
    }
    if !cr_rows.is_empty() {
        out.extend(head("catalog-review"));
        out.extend(["編目檢查狀態初始為「待檢查」；人工核對 NORAD 編號、國際編目號與根數族群連續性後，\
                     請於下次報表更新時改為「已排除」「疑似交叉標記」或「維持候選」。".into(), e(),
                    md_table(&cr_cols, &cr_rows, &[]), e()]);
    }
    if !segs.is_empty() {
        let (c, rw) = segment_table(segs, true);
        out.extend(head("segments"));
        out.extend(["同向、相鄰事件合併；累計 Δa 含段間漂移。".into(), e(), md_table(&c, &rw, &num), e()]);
    }
    if !sk.is_empty() {
        let (c, rw) = station_keeping_table(sk, true);
        out.extend(head("station-keeping"));
        out.extend(["東西段＝同向、相鄰的小幅 Δa 事件群組（可能是經度漂移累積或小幅推進序列，段間方向轉折為候選東西修正時點）；\
                     南北線索＝Δi 同步事件。累計 Δa 含段內未標記轉換。".into(), e(), md_table(&c, &rw, &num), e()]);
    }
    if !events.is_empty() {
        let (c1, r1) = event_table(events, true, true);
        let (c2, r2) = assessment_table(events);
        out.extend(head("events"));
        out.extend(["<details>".into(), format!("<summary>展開完整候選事件清單與事件評估（{} 筆）</summary>", events.len()), e(),
                    "**A-1 候選事件**（事件淨 Δa＝事件首個候選轉換前至末個候選轉換後的半長軸變化）".into(), e(),
                    md_table(&c1, &r1, &num), e(),
                    "**A-2 事件評估**（定義見附錄 C；SNR「≥1000」為顯示上限，原始值見 CSV；Δi★＝獨立意義較高，\
                     Δe 與切向推進相容、ΔΩ 可能由 Δa 改變進動率引起，皆非獨立證據）".into(), e(),
                    md_table(&c2, &r2, &num), e(), "</details>".into(), e(),
                    format!("規則候選點逐筆清單（{} 筆）見同名 CSV（record_type=rule_point）。", r.landing.len()), e()]);
    }
    if !r.low_conf.is_empty() {
        let (c, rw) = low_conf_table(r, true);
        out.extend(head("low-confidence"));
        out.extend([format!("未列為候選事件。檢查步驟：{LOW_CONF_STEP}。"), e(), md_table(&c, &rw, &num), e()]);
    }
    out.extend(head("appendix-c"));
    out.extend([as_md(&build_method_text(r, pipeline_version)), e()]);
    out.extend(head("appendix-f"));
    out.extend(["（以下由系統依本報表數字以固定規則產生，不經大型語言模型。）".into(), e(), as_md(&r.analysis_notes), e()]);
    // ai_explanation 來源為 skipped，_ai_passes 為假：不附自動摘要
    let cat = &r.catalog;
    let ids = &cat.intl_ids;
    let cat_line = format!("- 編目一致性：line1／line2 衛星編號不一致 {} 筆；國際編目號 {}{}。", cat.catnum_mismatch,
        if ids.is_empty() { "（未取得）".into() } else { ids.join("、") },
        if cat.intl_changes.is_empty() { "，期間未改變".to_string() } else {
            format!("，期間改變 {} 次（{}）", cat.intl_changes.len(),
                    cat.intl_changes.iter().take(5).map(|&t| tf(t, F_DAY)).collect::<Vec<_>>().join("、"))
        });
    out.extend(head("limitations"));
    out.extend([
        "- 所有事件均為候選，非已確認推進機動；證據等級代表複核優先順序，不代表機動發生機率。".to_string(),
        "- 各輔助通道可能共享資料與特徵，多通道一致觸發不代表獨立觀測驗證。".into(),
        "- SNR 只衡量相鄰 TLE 間的隨機起伏，不能排除定軌更新造成的系統性跳變；TLE 相對真實軌道的誤差可達數百公尺以上。".into(),
        "- 大幅單筆 Δa 應先排除編目交叉標記、TLE 擬合異常與定軌更新，再進入機動解釋。".into(),
        cat_line, e(),
    ]);
    out.extend(head("version-history"));
    out.extend(VERSION_NOTES.iter().map(|v| format!("- {v}")));
    out.extend([e(), "---".into(), format!("報表版本 {REPORT_VERSION}｜分析流程 {pipeline_version}｜產生時間 {generated_at}"), e()]);
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::drag::SpaceWeather;
    use crate::maneuver::golden::{case_ids, dir, load_case};
    use crate::maneuver::l3::fusion_model;
    use crate::maneuver::report::{build_report, Context};
    use crate::maneuver::rules::Params;
    use crate::maneuver::tle::test_util::*;
    use serde_json::{json, Value};

    fn tj(t: &Table) -> Value { json!({"cols": t.0, "rows": t.1}) }

    /// 字串逐字比對；不同時列出第一個相異位置
    fn same(id: u32, key: &str, got: &Value, want: &Value, bad: &mut Vec<String>) {
        if got == want { return; }
        let (g, w) = (got.to_string(), want.to_string());
        let k = g.chars().zip(w.chars()).take_while(|(a, b)| a == b).count();
        let ctx = |s: &str| s.chars().skip(k.saturating_sub(40)).take(120).collect::<String>();
        bad.push(format!("{id}.{key}：第 {k} 字起不同\n  Rust  ：{}\n  Python：{}", ctx(&g), ctx(&w)));
    }

    #[test]
    fn py_format_semantics() {
        for (x, want) in [(0.1, "0.1"), (1e-5, "1e-05"), (1.23456789e17, "1.23456789e+17"), (-0.0, "-0.0"),
                          (5.0, "5.0"), (1e16, "1e+16"), (123456.0, "123456.0"), (0.0001, "0.0001"), (-2.5e-7, "-2.5e-07")] {
            assert_eq!(py_repr(x), want);
        }
        assert_eq!(py_round(0.125, 2), 0.12);
        assert_eq!(fx(0.5, 0), "0");
        assert_eq!(fx(2.5, 0), "2");
        assert_eq!(pct0(0.5), "50%");
        assert_eq!(fxs(-0.0001, 1), "-0.0");
        assert_eq!(thousands0(1234567.4), "1,234,567");
    }

    /// 每個樣本：以 Rust 報表重算各表格與文字，與 Python 匯出之 "tables" 逐字相同
    #[test]
    fn tables_match_python() {
        let f107 = f107_ref();
        let sw = SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap());
        let (fm, thr) = fusion_model().unwrap();
        let (mm, mthr) = crate::maneuver::l3::ml_model().unwrap();
        let ctx = Context { f107: &f107, sw: &sw, fusion: Some((&fm, thr)), ml: Some((&mm, mthr)), params: Params::default() };
        let mut bad: Vec<String> = Vec::new();
        let mut n_cmp = 0usize;
        for id in case_ids() {
            let c = load_case(id);
            let w = &c["tables"];
            assert!(!w.is_null(), "{id}：golden 缺 tables（請重跑 export_golden.py）");
            let (d0, d1) = dates(&c);
            let rows = rows_from(&c["input"]["tle_window"]);
            let name = c["report"]["name"].as_str().map(String::from);
            let r = build_report(id, name, &rows, d0, d1, &ctx).unwrap();
            let pv = w["pipeline_version"].as_str().unwrap();
            let ga = w["generated_at"].as_str().unwrap();
            let mut chk = |key: &str, got: Value, want: &Value| { n_cmp += 1; same(id, key, &got, want, &mut bad); };

            chk("display_name", json!(display_name(r.name.as_deref())), &w["display_name"]);
            let (items, n_rest) = focus_items(&r);
            let ij: Vec<Value> = items.iter().map(|x| json!({"pid": x.pid, "id": x.id, "tier": x.tier, "grade": x.grade,
                "net": x.net, "checks": x.checks, "action": x.action, "status": x.status, "t": {"__t": x.t}})).collect();
            chk("focus_items", json!({"n_rest": n_rest, "items": ij}), &w["focus_items"]);
            let (main, over) = focus_split(&items, P2_MAIN_MAX);
            chk("focus_split", json!({"main": main.iter().map(|x| &x.pid).collect::<Vec<_>>(),
                                      "overflow": over.iter().map(|x| &x.pid).collect::<Vec<_>>()}), &w["focus_split"]);
            for iso in [false, true] {
                for short in [None, Some(15), Some(24)] {
                    for compact in [false, true] {
                        let k = format!("iso={},short={},compact={}", iso as u8, short.map_or("None".into(), |v: usize| v.to_string()), compact as u8);
                        chk(&format!("focus_table[{k}]"), tj(&focus_table(&items, iso, short, compact)), &w["focus_table"][&k]);
                    }
                }
                let k = format!("iso={}", iso as u8);
                chk(&format!("focus_table_main[{k}]"), tj(&focus_table(&main, iso, None, false)), &w["focus_table_main"][&k]);
                chk(&format!("catalog_review_table[{k}]"), tj(&catalog_review_table(&r.events, iso)), &w["catalog_review_table"][&k]);
                chk(&format!("station_keeping_table[{k}]"), tj(&station_keeping_table(&r.station_keeping, iso)), &w["station_keeping_table"][&k]);
                chk(&format!("segment_table[{k}]"), tj(&segment_table(&r.segments, iso)), &w["segment_table"][&k]);
                chk(&format!("low_conf_table[{k}]"), tj(&low_conf_table(&r, iso)), &w["low_conf_table"][&k]);
                for full in [false, true] {
                    let k = format!("full={},iso={}", full as u8, iso as u8);
                    chk(&format!("event_table[{k}]"), tj(&event_table(&r.events, full, iso)), &w["event_table"][&k]);
                }
            }
            chk("assessment_table", tj(&assessment_table(&r.events)), &w["assessment_table"]);
            chk("kpi_tiles", json!(kpi_tiles(&r).into_iter().map(|(a, b, c)| vec![a, b, c]).collect::<Vec<_>>()), &w["kpi_tiles"]);
            for a in ["附錄 B", "B 節"] {
                chk(&format!("summary_sentences[{a}]"), json!(summary_sentences(&r, a)), &w["summary_sentences"][a]);
            }
            chk("build_method_text", json!(build_method_text(&r, pv)), &w["build_method_text"]);
            chk("detect_cap_lines", json!(detect_cap_lines(&r)), &w["detect_cap_lines"]);
            chk("suppression_lines", json!(suppression_lines(&r)), &w["suppression_lines"]);
            chk("altitude_summary", json!(altitude_summary(&r)), &w["altitude_summary"]);
            chk("alt_history_note", json!(alt_history_note(&r)), &w["alt_history_note"]);
            chk("report_csv", json!(report_csv(&r, pv)), &w["report_csv"]);
            chk("report_markdown", json!(report_markdown(&r, pv, ga)), &w["report_markdown"]);
            eprintln!("{id}：事件 {}、重點複核 {}", r.events.len(), items.len());
        }
        eprintln!("比對 {n_cmp} 項，不同 {} 項", bad.len());
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
