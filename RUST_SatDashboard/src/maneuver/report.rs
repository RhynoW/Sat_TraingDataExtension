//! 單一衛星＋日期區間 → 報表資料（maneuver_report_builder.build_report_data，with_ai=False、with_external=False）。
//! 串接 L1／L2／阻力殘差／融合／ML → 候選事件與評估 → 摘要欄位與固定式文字敘述；
//! `to_json` 輸出與 Python 報表相同鍵名與順序（時間為 {"__t": 奈秒}），供 API、頁面與 PDF 共用。

use super::drag::{compute_drag_series, SpaceWeather};
use super::events::*;
use super::l3::compute_fusion;
use super::rules::{compute_l1, Params, StrategyResult, L1};
use super::stats::{run_all, L2};
use super::summary::*;
use super::tle::{dedup_near, utc_date, window, Tle, F107};
use super::trees::HistGb;
use chrono::NaiveDate;
use serde_json::{json, Value};

/// ML 逐窗偵測結果（compute_ml_detection）
#[derive(Debug, Clone, Default)]
pub struct MlResult {
    pub series: MlSeries,
    pub prob: Vec<f64>,
    pub da_km: Vec<f64>,
    pub p2_thr: Vec<f64>,
    pub drag_resid_da: Vec<f64>,
    pub thr: f64,
}

pub struct Context<'a> {
    pub f107: &'a F107,
    pub sw: &'a SpaceWeather,
    pub fusion: Option<(&'a HistGb, f64)>,
    pub ml: Option<(&'a super::trees::LightGbm, f64)>,
    pub params: Params,
}

pub struct Report {
    pub norad: u32,
    pub name: Option<String>,
    pub d0: NaiveDate,
    pub d1: NaiveDate,
    pub df: Vec<Tle>,
    pub n_raw: usize,
    pub l1: L1,
    pub l2: L2,
    pub drag: Option<DragSeries>,
    pub fusion: Option<FusionSeries>,
    pub ml: Option<MlResult>,
    pub events: Vec<Event>,
    pub segments: Vec<Segment>,
    pub station_keeping: Vec<StationKeeping>,
    pub catalog: CatalogSummary,
    pub alt_km_avg: f64,
    pub high_orbit: bool,
    pub in_domain: bool,
    pub prior: Option<OperatorPrior>,
    pub landing: Vec<Landing>,
    pub first_last_da: f64,
    pub max_jump: Option<MaxJump>,
    pub drag_only: Vec<String>,
    pub drag_accum: Vec<String>,
    pub drag_events: Option<usize>,
    pub fusion_events: Option<usize>,
    pub detect_cap: Option<DetectCap>,
    pub low_conf: Vec<LowConf>,
    pub low_conf_suppressed: usize,
    pub alt_history: Option<AltHistory>,
    pub data_quality: DataQuality,
    pub suppression: Option<Suppression>,
    pub drag_pctl: Option<(f64, f64)>,
    pub phase_residual: PhaseResidual,
    pub narrative: String,
    pub analysis_notes: String,
    /// 外部基本資料（sat_info.rs；由呼叫端填入，build_report 一律 None）
    pub sat_info: Option<Value>,
}

#[derive(Debug)]
pub enum ReportError {
    NotFound(String),
}

impl std::fmt::Display for ReportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { ReportError::NotFound(s) => f.write_str(s) }
    }
}

/// build_report_data。df_full：該星全部 TLE（load_tle 排序）。
pub fn build_report(norad: u32, name: Option<String>, df_full: &[Tle], d0: NaiveDate, d1: NaiveDate,
                    ctx: &Context) -> Result<Report, ReportError> {
    if df_full.is_empty() {
        return Err(ReportError::NotFound(format!("NORAD {norad} 查無 TLE 資料")));
    }
    let raw = window(df_full, d0, d1);
    let df = dedup_near(&raw);
    if df.len() < 3 {
        return Err(ReportError::NotFound(format!("NORAD {norad} 在 {d0}~{d1} 區間內 TLE 筆數不足（{} 筆，需至少 3 筆）", df.len())));
    }
    let l1 = compute_l1(&df, ctx.f107, &ctx.params);
    let sma: Vec<f64> = df.iter().map(|t| t.sma_km).collect();
    let l2 = run_all(&sma);
    // ML／融合用未去重的期間資料（與 Python 相同）
    let ml = match ctx.ml { Some((m, thr)) => super::l3::compute_ml(&raw, ctx.f107, ctx.sw, m, thr), None => None };
    let fusion = match ctx.fusion { Some((m, thr)) => compute_fusion(&raw, ctx.sw, m, thr), None => None };
    let drag = compute_drag_series(&df, ctx.sw).map(|(s, _)| s);
    let comb = l1.res.combined.clone();
    let mut events = build_candidate_events(&df, &l1.tr, &comb, &l2, drag.as_ref(), fusion.as_ref(), ml.as_ref().map(|m| &m.series));
    let (alt_km_avg, high_orbit) = alt_avg(&df);
    for e in events.iter_mut() { e.high_orbit = high_orbit; }
    let in_domain = name.as_deref().is_some_and(|n| n.to_uppercase().starts_with("STARLINK"));
    assess_events(&mut events, &l1.tr, &comb, drag.as_ref(), in_domain);
    let catalog = catalog_checks(&df, &l1.tr, &comb, &mut events);
    let segments = build_segments(&mut events, &df);
    let station_keeping = build_station_keeping(&mut events, &df, &l1.tr, l1.orbit_class);
    let prior = operator_prior(norad, name.as_deref());
    let landing = landing_events(&l1.tr, &comb, &events);
    let first_last_da = df.last().unwrap().sma_km - df[0].sma_km;
    let mj = max_jump(&l1.tr, &events);
    let (drag_only, drag_accum) = drag_only_episodes(drag.as_ref(), &events);
    let detect_cap = detection_capability(&l1.tr, &comb, &events);
    let (mut low_conf, low_conf_suppressed) = low_conf_items(drag.as_ref(), fusion.as_ref(), &events, high_orbit, &df, &l2,
                                                             detect_cap.as_ref().map(|d| d.min_detect_m / 1000.0), in_domain);
    annotate_low_conf(&mut low_conf, &df, ctx.f107);
    let narrative = report_narrative(norad, alt_km_avg, d0, d1, &events, first_last_da, &segments, prior.as_ref());
    let analysis_notes = rule_based_explanation(alt_km_avg, &events, first_last_da, mj.as_ref(), &drag_only, &segments, prior.as_ref());
    Ok(Report {
        norad, name, d0, d1, n_raw: raw.len(),
        data_quality: data_quality(raw.len(), &df, l1.tr.len()),
        suppression: suppression_stats(&l1.res, &l1.tr, drag.as_ref()),
        drag_pctl: drag_pctl(drag.as_ref()),
        phase_residual: phase_residual_experimental(&df),
        alt_history: altitude_history(&df),
        drag_events: drag_episode_count(drag.as_ref()),
        fusion_events: fusion_episode_count(fusion.as_ref()),
        l1, l2, drag, fusion, ml, events, segments, station_keeping, catalog, alt_km_avg, high_orbit, in_domain, prior,
        landing, first_last_da, max_jump: mj, drag_only, drag_accum, detect_cap, low_conf, low_conf_suppressed,
        narrative, analysis_notes, df, sat_info: None,
    })
}

// ── 固定式文字敘述 ─────────────────────────────────────────────────────────

pub const GRADE_TEXT: [(&str, &str); 4] = [("E3", "E3 高優先"), ("E2", "E2 人工複核"), ("E1", "E1 待觀察"), ("D", "D 資料品質待查")];
const MU_KM3_S2: f64 = 398600.4418;

fn day(ns: i64) -> String { utc_date(ns).format("%Y-%m-%d").to_string() }

/// _fmt_da：百公里級一位小數，其餘三位
pub fn fmt_da(x: f64) -> String { if x.abs() >= 10.0 { format!("{x:+.1}") } else { format!("{x:+.3}") } }

fn ev_list(evs: &[&Event]) -> String { evs.iter().map(|e| format!("#{}", e.no)).collect::<Vec<_>>().join("、") }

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

/// build_report_narrative（送 SSA-RAG 的問句）
pub fn report_narrative(norad: u32, alt: f64, d0: NaiveDate, d1: NaiveDate, events: &[Event], first_last_da: f64,
                        segments: &[Segment], prior: Option<&OperatorPrior>) -> String {
    let mut lines = vec![format!("衛星 NORAD {norad}（平均軌道高度約 {alt:.0} km）{d0} 至 {d1} 的 TLE 半長軸分析結果\
        （候選，非已確認機動）：全期間首末半長軸差 {first_last_da:+.2} km；候選事件 {} 次。", events.len())];
    let mut top: Vec<&Event> = events.iter().collect();
    top.sort_by(|a, b| b.net_da.abs().partial_cmp(&a.net_da.abs()).unwrap());
    top.truncate(10);
    top.sort_by_key(|e| e.no);
    for e in top {
        lines.push(format!("- {}：事件淨 Δa {} km（{}，證據等級 {}）{}", day(e.t_start), fmt_da(e.net_da), e.ev_type, e.grade,
                           if e.quality_note.is_empty() { String::new() } else { format!("，{}", e.quality_note) }));
    }
    if events.len() > 10 { lines.push(format!("-（另有 {} 次量級較小的事件未列）", events.len() - 10)); }
    for sg in segments {
        lines.push(format!("- 事件 #{}–#{} 為同向連續機動段，累計 {:+.1} km、約 {:+.2} km/天",
                           sg.events[0], sg.events.last().unwrap(), sg.cum_da, sg.rate_km_d));
    }
    if let Some(p) = prior { lines.push(format!("- 營運先驗：{}", p.text)); }
    lines.push("請分「可直接觀察」「待驗證解釋」「建議複核」三段、每段 2～3 句說明。\
        可直接觀察只重述上列數字；待驗證解釋列出可能原因但不要依可能性排序、不要下結論；\
        不要給出操作指令；標準 TLE 不含協變異資訊。".into());
    lines.join("\n")
}

/// build_rule_based_explanation（附錄 F 分析註記）
pub fn rule_based_explanation(alt: f64, events: &[Event], first_last_da: f64, max_jump: Option<&MaxJump>,
                              drag_only: &[String], segments: &[Segment], prior: Option<&OperatorPrior>) -> String {
    let mut obs: Vec<String> = vec!["【可直接觀察】".into(), format!("‧ 全期間首末半長軸差 {first_last_da:+.2} km。")];
    if let Some(m) = max_jump {
        obs.push(format!("‧ 最大單筆相鄰 TLE Δa：{} {} km{}", day(m.epoch), fmt_da(m.da),
            m.event_no.map_or("（未列入候選事件）。".to_string(), |n| format!("（候選事件 #{n}）。"))));
    }
    if events.is_empty() {
        let mut v = obs;
        v.extend(["‧ 規則式偵測未標記任何候選事件。", "", "【待驗證解釋（未排序）】",
                  "‧ 衛星未執行機動（例如處於任務穩定期，或推進系統已停用）。",
                  "‧ 機動量小於 TLE 逐筆擬合雜訊（約數十至數百公尺），無法由本方法偵測。",
                  "‧ TLE 更新稀疏或中斷，機動效果與其他攝動混在一起而無法分辨。", "", "【建議複核】"].map(String::from));
        if !drag_only.is_empty() {
            v.push(format!("‧ 阻力殘差有 {} 次事件（{}），規則式未標記，建議核對該時段 TLE（附錄 B）。", drag_only.len(), drag_only.join("、")));
        }
        v.push("‧ 未偵測到不代表未機動；如需確認，請比對營運者公告或其他軌道資料。".into());
        return v.join("\n");
    }
    let spikes: Vec<&Event> = events.iter().filter(|e| e.quality_note == STATUS_SPIKE).collect();
    let valid: Vec<&Event> = events.iter().filter(|e| e.quality_note != STATUS_SPIKE).collect();
    obs.push(format!("‧ 候選事件 {} 次{}。", events.len(),
        if spikes.is_empty() { String::new() } else { format!("；其中 {} 次呈回跳型態（{}），以下解釋不納入", spikes.len(), ev_list(&spikes)) }));
    let grades: Vec<String> = GRADE_TEXT.iter().filter_map(|(g, t)| {
        let n = events.iter().filter(|e| e.grade == *g).count();
        (n > 0 || *g != "D").then(|| format!("{t} {n} 件"))
    }).collect();
    let k = events.iter().filter(|e| e.ml_capped).count();
    obs.push(format!("‧ 證據等級：{}{}。", grades.join("、"),
                     if k > 0 { format!("（E2 中 {k} 件為非 Starlink 衛星因 ML 輔助由 E3 改列）") } else { String::new() }));
    for sg in segments {
        obs.push(format!("‧ 事件 #{}–#{} 為同向連續機動段 C{}：{}～{}，累計半長軸 {:+.1} km（含段間漂移），平均約 {:+.2} km/天。",
                         sg.events[0], sg.events.last().unwrap(), sg.no, day(sg.t_start), day(sg.t_end), sg.cum_da, sg.rate_km_d));
    }
    let nets: Vec<f64> = valid.iter().map(|e| e.net_da).collect();
    if !valid.is_empty() {
        // np.argmax／argmin：第一個極值
        let (mut iu, mut idn) = (0, 0);
        for i in 0..nets.len() { if nets[i] > nets[iu] { iu = i; } if nets[i] < nets[idn] { idn = i; } }
        if nets[iu] > 0.0 {
            obs.push(format!("‧ 事件淨 Δa 最大抬升：#{}（{}）{} km。", valid[iu].no, day(valid[iu].t_start), fmt_da(nets[iu])));
        }
        if nets[idn] < 0.0 {
            obs.push(format!("‧ 事件淨 Δa 最大降低：#{}（{}）{} km。", valid[idn].no, day(valid[idn].t_start), fmt_da(nets[idn])));
        }
    }
    let amax = nets.iter().map(|v| v.abs()).fold(0.0, f64::max);
    let kind = if valid.is_empty() {
        "排除回跳型態後無其他事件；跳變可能來自 TLE 資料問題，也可能是真實軌道變化，需核查原始資料。".to_string()
    } else {
        let n = nets.len();
        let n_raise = nets.iter().filter(|&&v| v > 0.0).count();
        let n_lower = n - n_raise;
        let up = nets.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let dn = nets.iter().cloned().fold(f64::INFINITY, f64::min);
        let tot = super::num::np_sum(&nets);
        let raise = prior.map(|p| p.raise);
        let lower = prior.and_then(|p| p.lower);
        if amax < NOISE_KM {
            "事件幅度均小於 50 m，與 TLE 逐筆擬合雜訊同量級。可能原因包括：雜訊、極小的軌道修正。".into()
        } else if up >= 5.0 && dn <= -5.0 {
            "同時存在大幅抬升與大幅降低。可能原因包括：軌道轉移後再降軌、任務性軌道調整、資料異常（例如編目交叉標記）。".into()
        } else if n_lower == n && alt < 350.0 && tot < -5.0 {
            "事件全部為降低，且軌道低於 350 km。可能原因包括：主動降軌或離軌、資料異常。".into()
        } else if tot > 5.0 || (n_raise as f64 >= 0.8 * n as f64 && amax > 2.0) {
            format!("以抬升為主。可能原因包括：{}。", raise.unwrap_or("入軌後爬升至工作軌道、任務性軌道調升、資料異常"))
        } else if n_lower == n && lower.is_some() {
            format!("事件全部為降低。可能原因包括：{}。", lower.unwrap())
        } else if n_raise == n && raise.is_some() {
            format!("事件全部為抬升。可能原因包括：{}。", raise.unwrap())
        } else if amax <= 1.0 && n >= 2 {
            "多次小幅變化。可能原因包括：補償大氣阻力的軌道維持、TLE 擬合雜訊。".into()
        } else if n == 1 {
            "單次跳變。可能原因包括：軌道維持、避碰機動、資料異常。".into()
        } else {
            "抬升與降低交錯。可能原因包括：軌道維持、避碰機動、任務性調整、資料異常。".into()
        }
    };
    // sorted(valid or events, key=-|net|)[:3]（穩定排序）
    let mut top: Vec<&Event> = if valid.is_empty() { events.iter().collect() } else { valid.clone() };
    top.sort_by(|a, b| b.net_da.abs().partial_cmp(&a.net_da.abs()).unwrap());
    top.truncate(3);
    let e3: Vec<&Event> = events.iter().filter(|e| e.grade == "E3").collect();
    let mut rec: Vec<String> = vec!["【建議複核】".into()];
    if !e3.is_empty() {
        rec.push(format!("‧ 優先複核 E3 事件（{}{}）：核對前後原始 TLE 與軌道根數連續性（附錄 E），並以更新後軌道資料重算接近事件評估。",
                         ev_list(&e3[..e3.len().min(10)]), if e3.len() > 10 { "等" } else { "" }));
    }
    if top.iter().any(|t| !e3.iter().any(|e| e.no == t.no)) {
        let mut ts = top.clone();
        ts.sort_by_key(|e| e.no);
        rec.push(format!("‧ 核對事件淨 Δa 量級最大者（{}）前後的原始 TLE 與軌道根數連續性（附錄 E）。", ev_list(&ts)));
    }
    if !segments.is_empty() {
        rec.push("‧ 連續機動段應以整段（起訖、累計 Δa、平均速率）而非逐一離散事件解讀；段內 TLE 外推可信度持續偏低，建議提高監視頻率。".into());
    }
    if !spikes.is_empty() {
        rec.push(format!("‧ 核對回跳型態事件（{}）：確認是少數 TLE 的資料問題，或真實的軌道變化。", ev_list(&spikes)));
    }
    if events.iter().any(|e| e.main_da.abs() > BIG_JUMP_KM) {
        rec.push(format!("‧ 單筆 |Δa| 超過 {BIG_JUMP_KM:.0} km 的跳變，建議排除編目交叉標記等資料問題。"));
    }
    if !drag_only.is_empty() {
        rec.push(format!("‧ 阻力殘差另有 {} 次事件未被規則式標記（{}），建議一併核對該時段 TLE（附錄 B）。", drag_only.len(), drag_only.join("、")));
    }
    rec.push("‧ 比對營運者公告、其他軌道資料（如精密星曆）或同時段的接近事件紀錄；僅憑 TLE 無法區分避碰機動與軌道維持。".into());
    if amax >= NOISE_KM {
        let a = R_E + alt;
        let n_rad = (MU_KM3_S2 / a.powf(3.0)).sqrt();
        let drift = 1.5 * n_rad * amax * 86400.0;
        let f = |x: f64| if x >= 1000.0 { format!("{} km", thousands0(x)) } else { format!("{x:.1} km") };
        rec.push(format!("‧ 沿軌相位漂移量級估計（僅考慮 Δa）：以最大事件 |淨 Δa| {amax:.3} km、高度約 {alt:.0} km，\
            Δn ≈ 1.5·n·Δa／a、沿軌漂移 ≈ a·Δn·t：1 天約 {}、3 天約 {}、7 天約 {}。假設機動後無後續控制，\
            不含 TLE 本身誤差、大氣預報誤差與姿態／面質比變化；線性外推僅在數天內有參考價值，超過約一週後其他攝動與後續機動主導。\
            屬量級估計，用於判斷是否需要立即更新接近評估，不是碰撞機率或預測誤差保證；不宜僅憑候選旗標自動停止預警。",
            f(drift), f(3.0 * drift), f(7.0 * drift)));
    }
    let mut out = obs;
    out.push(String::new());
    out.push("【待驗證解釋（未排序）】".into());
    if let Some(p) = prior { out.push(format!("‧ 營運先驗（{}，依公開營運模式的一般知識，非本期資料證據）：{}", p.who, p.text)); }
    out.push(format!("‧ {kind}"));
    out.push("‧ 以上原因未依可能性排序（營運先驗除外）。本報告未取得營運者機動公告或獨立精密星曆，因此未將任何事件判定為已確認推進機動。".into());
    out.push(String::new());
    out.extend(rec);
    out.join("\n")
}

// ── JSON（與 Python 報表相同鍵名與順序） ───────────────────────────────────

pub fn t(ns: i64) -> Value { json!({"__t": ns}) }
fn nn(x: f64) -> Value { if x.is_finite() { json!(x) } else { Value::Null } }
fn of(x: Option<f64>) -> Value { x.map_or(Value::Null, nn) }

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

pub fn to_json(r: &Report) -> Value {
    let comb = &r.l1.res.combined;
    let sc: serde_json::Map<String, Value> = StrategyResult::KEYS.iter()
        .map(|k| (k.to_string(), json!(r.l1.res.by_key(k).unwrap().iter().filter(|&&b| b).count()))).collect();
    let l2: serde_json::Map<String, Value> = L2::KEYS.iter()
        .map(|k| (k.to_string(), json!({"n_events": r.l2.get(k).unwrap().events.len()}))).collect();
    let fmax = r.fusion.as_ref().filter(|f| !f.fusion.is_empty())
        .map(|f| f.fusion.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    let dq = &r.data_quality;
    let span = r.df.last().unwrap().epoch_ns - r.df[0].epoch_ns;
    json!({
        "norad": r.norad, "name": r.name, "start_date": r.d0.to_string(), "end_date": r.d1.to_string(),
        "orbit_class": r.l1.orbit_class, "inc_family": r.l1.inc_family, "alt_km_avg": r.alt_km_avg, "n_tle": r.df.len(),
        "data_quality": {"n_raw": dq.n_raw, "n_dup": dq.n_dup, "n_tle": dq.n_tle, "n_transitions": dq.n_transitions,
                         "dt_median_h": dq.dt_median_h},
        "l1": {"n_flagged": comb.iter().filter(|&&b| b).count(), "n_transitions": r.l1.tr.len(), "strategy_counts": sc},
        "l2": l2,
        "l3": {"ml_available": r.ml.is_some(),
               "ml_n_flagged": r.ml.as_ref().map(|m| m.series.flag.iter().filter(|&&b| b).count()),
               "fusion_available": r.fusion.is_some(), "fusion_max_prob": fmax,
               "fusion_thr": r.fusion.as_ref().and_then(|f| f.thr)},
        "counts": {"l1_points": comb.iter().filter(|&&b| b).count(), "events": r.events.len(),
                   "events_multi": r.events.iter().filter(|e| e.channel_level == STATUS_MULTI).count(),
                   "events_spike": r.events.iter().filter(|e| e.quality_note == STATUS_SPIKE).count(),
                   "drag_events": r.drag_events, "drag_only": r.drag_only, "drag_accum": r.drag_accum,
                   "fusion_events": r.fusion_events,
                   "grades": {"E3": r.events.iter().filter(|e| e.grade == "E3").count(),
                              "E2": r.events.iter().filter(|e| e.grade == "E2").count(),
                              "E1": r.events.iter().filter(|e| e.grade == "E1").count(),
                              "D": r.events.iter().filter(|e| e.grade == "D").count()}},
        "events": r.events.iter().map(event_json).collect::<Vec<_>>(),
        "segments": r.segments.iter().map(|s| json!({"no": s.no, "events": s.events, "t_start": t(s.t_start),
            "t_end": t(s.t_end), "cum_da": s.cum_da, "sum_net": s.sum_net, "days": s.days, "rate_km_d": s.rate_km_d,
            "sma_end": s.sma_end, "grade": s.grade, "high": s.high})).collect::<Vec<_>>(),
        "station_keeping": r.station_keeping.iter().map(|s| json!({"id": s.id, "kind": s.kind, "events": s.events,
            "t_start": t(s.t_start), "t_end": t(s.t_end), "cum_da": s.cum_da, "cum_di": s.cum_di, "days": s.days,
            "rate_km_d": s.rate_km_d, "direction": s.direction})).collect::<Vec<_>>(),
        "high_orbit": r.high_orbit,
        "detect_cap": r.detect_cap.as_ref().map_or(Value::Null, |d| json!({"sigma_med_m": d.sigma_med_m, "n_months": d.n_months,
            "n_unflagged": d.n_unflagged, "p95_90d_m": d.p95_90d_m, "p95_all": d.p95_all, "min_detect_m": d.min_detect_m,
            "max_unlisted": d.max_unlisted.map_or(Value::Null, |(da, ep)| json!({"da": da, "epoch": t(ep)}))})),
        "alt_history": r.alt_history.as_ref().map_or(Value::Null, |a| {
            let col = |f: fn(&AltDay) -> Value| Value::Array(a.daily.iter().map(f).collect());
            json!({"daily": {"columns": {"day_ns": col(|d| json!(d.day_ns)), "epoch_ns": col(|d| json!(d.epoch_ns)),
                "apogee_km": col(|d| json!(d.apogee_km)), "perigee_km": col(|d| json!(d.perigee_km)),
                "apogee_mean_km": col(|d| json!(d.apogee_mean_km)), "perigee_mean_km": col(|d| json!(d.perigee_mean_km))},
                "attrs": {}},
                "definition": a.definition, "d_apogee": a.d_apogee, "d_perigee": a.d_perigee,
                "apogee_range": [a.apogee_range.0, a.apogee_range.1], "perigee_range": [a.perigee_range.0, a.perigee_range.1],
                "n_days": a.n_days, "n_tle": a.n_tle})
        }),
        "sat_info": r.sat_info.clone().unwrap_or(Value::Null),
        "catalog": {"catnum_mismatch": r.catalog.catnum_mismatch, "intl_ids": r.catalog.intl_ids,
                    "intl_changes": r.catalog.intl_changes.iter().map(|&x| t(x)).collect::<Vec<_>>()},
        "period_days": ((r.d1 - r.d0).num_days() + 1).max(1),
        "tle_span_days": (span as f64 / 1e9 / 86400.0).max(1.0),
        "low_conf": r.low_conf.iter().map(|x| json!({"source": x.source, "epoch": t(x.epoch), "value": x.value,
            "peak": x.peak, "priority": x.priority, "due": x.due, "status": x.status, "tle_gap_d": nn(x.tle_gap_d),
            "bstar": nn(x.bstar), "f107": nn(x.f107), "tags": x.tags, "case": x.case})).collect::<Vec<_>>(),
        "low_conf_suppressed": if r.low_conf_suppressed > 0 { json!({"fusion_non_starlink": r.low_conf_suppressed}) } else { json!({}) },
        "operator_prior": r.prior.as_ref().map_or(Value::Null, |o| {
            let mut v = json!({"who": o.who, "text": o.text, "short": o.short, "raise": o.raise});
            if let Some(l) = o.lower { v["lower"] = json!(l); }
            v
        }),
        "suppression": r.suppression.as_ref().map_or(Value::Null, |s| json!({
            "n_tr": s.n_tr, "n_p1": s.n_p1, "n_p3": s.n_p3, "n_sup": s.n_sup, "n_removed": s.n_removed,
            "sup_absda_p50": s.sup_absda_p50, "sup_absda_p95": s.sup_absda_p95, "sup_absda_max": s.sup_absda_max,
            "n_sup_drag_hi": s.n_sup_drag_hi})),
        "drag_pctl": r.drag_pctl.map_or(Value::Null, |(a, b)| json!({"p95": a, "p99": b})),
        "first_last_da": r.first_last_da,
        "max_jump": r.max_jump.as_ref().map_or(Value::Null, |m| json!({"epoch": t(m.epoch), "da": m.da, "event_no": m.event_no})),
        "phase_residual_experimental": json!({"status": r.phase_residual.status, "n_flags": r.phase_residual.n_flags,
            "max_abs_residual_km": r.phase_residual.max_abs_residual_km,
            "flagged_epochs": r.phase_residual.flagged_epochs.iter().map(|&x| t(x)).collect::<Vec<_>>()}),
        "landing_events": r.landing.iter().map(|l| json!({"epoch": t(l.epoch), "sma_delta": l.sma_delta,
            "sma_direction": l.sma_direction, "event_no": l.event_no})).collect::<Vec<_>>(),
        "landing_source": "l1_combined",
        "narrative": r.narrative,
        "ai_explanation": {"answer": r.analysis_notes, "confidence": "n/a", "source": "skipped"},
        "analysis_notes": r.analysis_notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maneuver::drag::SpaceWeather;
    use crate::maneuver::events::test_util::json_close;
    use crate::maneuver::golden::{case_ids, dir, load_case};
    use crate::maneuver::l3::fusion_model;
    use crate::maneuver::tle::test_util::*;

    /// 端到端：阻力殘差、融合、ML 全由 Rust 計算，整份報表與 Python 相同
    #[test]
    fn report_matches_python() {
        let f107 = f107_ref();
        let sw = SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap());
        let (fm, thr) = fusion_model().unwrap();
        let (mm, mthr) = crate::maneuver::l3::ml_model().unwrap();
        let ctx = Context { f107: &f107, sw: &sw, fusion: Some((&fm, thr)), ml: Some((&mm, mthr)), params: Params::default() };
        for id in case_ids() {
            let c = load_case(id);
            let want = &c["report"];
            let (d0, d1) = dates(&c);
            let rows = rows_from(&c["input"]["tle_window"]);
            let name = want["name"].as_str().map(String::from);
            let r = build_report(id, name, &rows, d0, d1, &ctx).unwrap();
            let got = to_json(&r);
            let w = json_close(&format!("{id}"), &got, want, 1e-5);
            eprintln!("{id}：事件 {}，最大相對誤差 {w:e}", r.events.len());
        }
    }
}
