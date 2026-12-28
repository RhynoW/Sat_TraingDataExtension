//! 附錄 B：阻力模型殘差（Starlink 為融合評分器分數）與候選事件時間序列（A4 橫向、深色主題）。
//! 對照 detection_timeline.py（merge_episodes／assign_lanes／draw_timeline）與報表的 _timeline_page。

use super::canvas::{wrap_chars, Canvas, Ha, LineStyle, Rgb, Va};
use super::chart::{ns_to_days, Axes};
use crate::maneuver::events::DRAG_EVENT_KM;
use crate::maneuver::report::Report;
use chrono::{DateTime, Utc};

fn bg() -> Rgb { Rgb::hex("#0E1B2E") }
fn panel() -> Rgb { Rgb::hex("#16273F") }
fn grid() -> Rgb { Rgb::hex("#2A3F5C") }
fn ink() -> Rgb { Rgb::hex("#ECF2F9") }
fn mute() -> Rgb { Rgb::hex("#9FB3C8") }
fn c_low() -> Rgb { Rgb::hex("#4FC3F7") }
fn c_mid() -> Rgb { Rgb::hex("#FFD54F") }
fn c_high() -> Rgb { Rgb::hex("#EF5350") }
fn leader() -> Rgb { Rgb::hex("#6E86A8") }

fn mix(a: Rgb, b: Rgb, alpha: f64) -> Rgb {
    let f = |x: u8, y: u8| (x as f64 * alpha + y as f64 * (1.0 - alpha)).round() as u8;
    Rgb(f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

#[derive(PartialEq, Clone, Copy)]
enum Kind { Fusion, Drag }

fn color_for(v: f64, k: Kind) -> Rgb {
    match k {
        Kind::Fusion => if v >= 0.659 { c_high() } else if v >= 0.3 { c_mid() } else { c_low() },
        Kind::Drag => if v >= 2.0 { c_high() } else if v >= 0.30 { c_mid() } else { c_low() },
    }
}

struct Rep { epoch: i64, yplot: f64, lane: usize }

/// merge_episodes：相隔 ≤ 48 h 的判定點合併為一次事件，取峰值點
fn merge_episodes(ep: &[i64], val: &[f64], yplot: &[f64], flagged: &[bool]) -> Vec<Rep> {
    let mut idx: Vec<usize> = (0..ep.len()).filter(|&i| flagged[i]).collect();
    idx.sort_by_key(|&i| ep[i]);
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in idx {
        match groups.last_mut() {
            Some(g) if (ep[i] - ep[*g.last().unwrap()]) as f64 / 3.6e12 <= 48.0 => g.push(i),
            _ => groups.push(vec![i]),
        }
    }
    groups.iter().map(|g| {
        let mut best = g[0];
        for &i in g { if val[i] > val[best] { best = i; } }
        Rep { epoch: ep[best], yplot: yplot[best], lane: 0 }
    }).collect()
}

/// assign_lanes：同車道內日期間隔 ≥ min_gap，至多 8 車道
fn assign_lanes(reps: &mut [Rep], xmin: i64, xmax: i64) -> usize {
    let span_days = (((xmax - xmin) as f64 / 8.64e13).floor() as i64).max(1) as f64;
    let min_gap = (span_days * 0.016).max(0.6);
    reps.sort_by_key(|r| r.epoch);
    let mut last: Vec<i64> = Vec::new();
    for r in reps.iter_mut() {
        if let Some(li) = last.iter().position(|&l| (r.epoch - l) as f64 / 8.64e13 >= min_gap) {
            last[li] = r.epoch;
            r.lane = li;
        } else if last.len() < 8 {
            last.push(r.epoch);
            r.lane = last.len() - 1;
        } else {
            let li = (0..last.len()).fold(0, |b, i| if r.epoch - last[i] > r.epoch - last[b] { i } else { b });
            last[li] = r.epoch;
            r.lane = li;
        }
    }
    last.len().max(1)
}

pub fn timeline_page(r: &Report, _sat_id: &str) -> Canvas {
    let mut c = Canvas::new(11.69, 8.27);
    c.rect(0.0, 0.0, c.w, c.h, Some(bg()), None);
    let label = format!("NORAD {}", r.norad);
    let name = r.name.clone().unwrap_or_default();
    let fus = r.fusion.as_ref().filter(|f| !f.fusion.is_empty());
    let drag = r.drag.as_ref().filter(|d| !d.epoch_ns.is_empty());
    let (kind, ep, y, what, src): (Kind, Vec<i64>, Vec<f64>, &str, String) =
        if name.to_uppercase().contains("STARLINK") && fus.is_some() {
            let f = fus.unwrap();
            (Kind::Fusion, f.epoch_ns.clone(), f.fusion.clone(), "融合評分器分數",
             "序列：融合評分器（L3）逐 epoch 分數；門檻以上、相隔 48 小時內之點合併為一次候選事件，標示峰值日期。\
              分數為模型輸出，未經本族群校準，不代表機動發生機率。".into())
        } else if let Some(d) = drag {
            (Kind::Drag, d.epoch_ns.clone(), d.resid.iter().map(|v| v.abs()).collect(), "阻力模型殘差",
             format!("序列：NRLMSIS 大氣阻力殘差（扣除阻力模型預測後之 Δa 殘差絕對值）；|殘差|＞{DRAG_EVENT_KM:.2} km、\
                      相隔 48 小時內合併為一次殘差候選事件。殘差異常不等同推進機動，色階依量級分級。"))
        } else {
            let ax = Axes::new(&c, [0.06, 0.1, 0.88, 0.8]);
            let (x, yy) = (ax.ax(0.0), ax.ay(0.95));
            c.text(x, yy, &format!("附錄 B　{label}\n\n本區間無可用之融合評分器或阻力殘差序列（資料筆數不足或太空天氣資料缺漏），略過此圖。"),
                   12.0, ink(), Ha::Left, Va::Top);
            return c;
        };
    let thr = fus.and_then(|f| f.thr).unwrap_or(0.659);
    let reentry = kind == Kind::Drag && drag.is_some_and(|d| d.reentry);
    let yplot: Vec<f64> = match kind { Kind::Fusion => y.clone(), Kind::Drag => y.iter().map(|v| v.max(1e-3).log10()).collect() };
    let flagged: Vec<bool> = match kind {
        Kind::Fusion => y.iter().map(|&v| v >= thr).collect(),
        Kind::Drag => y.iter().map(|&v| !reentry && v > 0.30).collect(),
    };
    let mut reps = merge_episodes(&ep, &y, &yplot, &flagged);
    let xmin = *ep.iter().min().unwrap();
    let xmax = *ep.iter().max().unwrap();
    let n_lanes = assign_lanes(&mut reps, xmin, xmax);

    let h_in = 6.4;
    let top = 1.0 - 0.95 / 8.27;
    let bottom = 1.0 - (h_in + 0.3) / 8.27;
    let mut ax = Axes::new(&c, [0.08, bottom, 0.89, top - bottom]);
    let xs: Vec<f64> = ep.iter().map(|&t| ns_to_days(t)).collect();
    ax.autoscale_x(ns_to_days(xmin), ns_to_days(xmax));
    c.rect(ax.x0, ax.y0, ax.w, ax.h, Some(panel()), None);

    // y 範圍、刻度與車道位置
    let (yticks, ylabels, lane_unit, lane_base): (Vec<f64>, Vec<String>, f64, f64);
    let ylab;
    let ylab_size;
    match kind {
        Kind::Fusion => {
            lane_unit = 0.085;
            ax.ylim = (-0.03 - lane_unit * n_lanes as f64, 1.03);
            yticks = vec![0.0, 0.2, 0.4, 0.6, 0.659, 0.8, 1.0];
            ylabels = yticks.iter().map(|v| format!("{v:.3}")).collect();
            lane_base = -0.03;
            ylab = "融合評分器信心指數（0–1 機率）";
            ylab_size = 11.0;
        }
        Kind::Drag => {
            let fin: Vec<f64> = yplot.iter().cloned().filter(|v| v.is_finite()).collect();
            let ymin = fin.iter().cloned().fold(f64::INFINITY, f64::min);
            let ymax = fin.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let (lo, hi) = (ymin.floor() as i64, ymax.ceil() as i64);
            yticks = (lo..=hi).map(|v| v as f64).collect();
            ylabels = (lo..=hi).map(|v| g_fmt(10f64.powi(v as i32))).collect();
            lane_unit = (ymax - lo as f64 + 0.4) / 10.0 + 0.42;
            lane_base = lo as f64 - 0.15;
            ax.ylim = (lane_base - lane_unit * n_lanes as f64, ymax + 0.5);
            ylab = "阻力殘差量級｜Δa 殘差絕對值（km，log10 座標）";
            ylab_size = 10.5;
        }
    }
    let lane_y = |li: usize| lane_base - lane_unit * (li + 1) as f64;

    // 格線（alpha 0.5 → 與底色混色）
    let gcol = mix(grid(), panel(), 0.5);
    let tw = ax.yticks(&mut c, &yticks, &ylabels, 9.0, mute(), Some((gcol, 0.5)));
    let has_off = ax.date_xaxis(&mut c, 9.0, true, mute(), true, Some((gcol, 0.5)), 5, Some(9));

    // 門檻線
    match kind {
        Kind::Fusion => {
            ax.axhline(&mut c, thr, LineStyle::new(c_high(), 1.1).alpha(0.8).dash(&[3.7 * 1.1, 1.6 * 1.1]));
            c.text(ax.px(xs[0]), ax.py(thr), &format!("  操作門檻 {thr:.3}"), 9.0, c_high(), Ha::Left, Va::Bottom);
        }
        Kind::Drag => {
            for lv in [0.30f64.log10(), 2.0f64.log10()] {
                ax.axhline(&mut c, lv, LineStyle::new(mute(), 0.9).alpha(0.6).dash(&[0.9, 1.65 * 0.9]).round());
            }
        }
    }
    // 引線（在散點下方）
    let small = if reps.len() > 20 { 7.6 } else if reps.len() > 10 { 8.3 } else { 9.2 };
    let dfmt = if reps.len() <= 14 { "%Y-%m-%d" } else { "%m-%d" };
    for rp in &reps {
        let x = ax.px(ns_to_days(rp.epoch));
        let ly = lane_y(rp.lane);
        c.line(vec![(x, ax.py(rp.yplot)), (x, ax.py(ly + lane_unit * 0.32))],
               LineStyle::new(leader(), 0.7).alpha(0.75).dash(&[2.0 * 0.7, 1.4 * 0.7]));
    }
    ax.plot(&mut c, &xs, &yplot, LineStyle::new(mute(), 0.5).alpha(0.5));
    ax.clip(&mut c);
    for (i, &x) in xs.iter().enumerate() {
        if yplot[i].is_finite() { c.circle(ax.px(x), ax.py(yplot[i]), 10f64.sqrt() / 2.0, color_for(y[i], kind), 1.0); }
    }
    c.unclip();
    for rp in &reps {
        let x = ax.px(ns_to_days(rp.epoch));
        let ly = lane_y(rp.lane);
        c.circle(x, ax.py(ly + lane_unit * 0.32), 1.3, leader(), 1.0);
        let lab = DateTime::<Utc>::from_timestamp_nanos(rp.epoch).format(dfmt).to_string();
        c.text_rot(x, ax.py(ly), &lab, small, ink(), Ha::Center, Va::Top, 55.0);
    }
    if reentry {
        c.text(ax.ax(0.01), ax.ay(0.98), "（偵測到自然再入衰減模式，物理閘門已抑制事件判定）", 9.0, c_mid(), Ha::Left, Va::Top);
    }
    // 外框（下緣隱藏）
    ax.frame(&mut c, grid(), 0.8, true, true, false, true);
    ax.ylabel(&mut c, ylab, ylab_size, tw, ink());
    // 圖例（右上、三欄、無框）
    let items: [(&str, Rgb); 3] = match kind {
        Kind::Fusion => [("低（<0.30）", c_low()), ("中（0.30–0.66）", c_mid()), ("高／已判定（0.66以上）", c_high())],
        Kind::Drag => [("低（<0.30km）", c_low()), ("中（0.30–2km）", c_mid()), ("高（2km以上）", c_high())],
    };
    let mut x = ax.x0 + ax.w - 6.0;
    let ly = ax.y0 + 6.0 + 9.0 * 0.6;
    for (lab, col) in items.iter().rev() {
        let w = super::canvas::text_width(lab, 9.0);
        x -= w;
        c.text(x, ly, lab, 9.0, ink(), Ha::Left, Va::Center);
        x -= 8.0 + 4.0;
        c.circle(x + 4.0, ly, 4.0, *col, 1.0);
        x -= 18.0;
    }
    // 標題（x 刻度在上方，標題置於其上）
    let title = format!("附錄 B　{label}　{what}與候選事件（共 {} 次{}候選事件）", reps.len(),
                        if kind == Kind::Drag { "殘差" } else { "超門檻" });
    c.text(ax.x0, ax.y0 - 7.0 - 9.0 * 1.1 - 8.0 - if has_off { 9.0 * 1.25 } else { 0.0 }, &title, 14.0, ink(), Ha::Left, Va::Bottom);
    let foot = wrap_chars(&format!("{src}\n本頁事件依上圖序列判定，與主頁「候選事件」（L1 規則式）口徑不同，數量可能不一致。"), 140);
    let fy = (bottom - 0.06).max(0.04);
    let (px, py) = (c.fx(0.08), c.fy(fy));
    c.text(px, py, &foot, 8.5, mute(), Ha::Left, Va::Top);
    c
}

/// Python f"{x:g}"（10 的整數次方）
fn g_fmt(v: f64) -> String {
    if (1e-4..1e6).contains(&v) {
        let s = format!("{v:.6}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    } else {
        let e = v.log10().round() as i32;
        format!("1e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
    }
}
