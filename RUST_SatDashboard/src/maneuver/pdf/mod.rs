//! P4：PDF 報表 F1（摘要版：主頁＋高度／基本資料頁）與 F2（技術完整版：再加附錄 A–F）。
//!
//! 對照 maneuver_report_builder.py `_render_pdf_unlocked`（matplotlib PdfPages、A4 直式、72 DPI）：
//! 頁序、標題、段落、表格欄位與欄寬比例、顏色與大致位置照 Python；圖表由本模組自繪（chart.rs），
//! 不求逐像素相同。文字內容一律取自 tables.rs（與 Python 逐字相同）。
//! 外部基本資料（sat_info）由 Report.sat_info 帶入（sat_info.rs）；生成式摘要（SSA-RAG）不接，附錄 F 註明未連線。

mod canvas;
mod chart;
mod timeline;

use super::events::{Event, STATUS_SPIKE};
use super::report::{fmt_da, Report};
use super::tables::*;
use canvas::{text_width, wrap_display, Canvas, Ha, LineStyle, Rgb, Va};
use chart::{ns_to_days, nice_ticks, y_nbins, Axes};
use chrono::{DateTime, Utc};

const A4: (f64, f64) = (8.27, 11.69);
const PAGE_W_PT: f64 = A4.0 * 72.0;
/// 每 1 pt 字級的行高（圖面比例；Python line_h）
const LINE_H: f64 = 1.32 / 72.0 / A4.1;

fn head() -> Rgb { Rgb::hex("#1f4e79") }
fn mute() -> Rgb { Rgb::hex("#666666") }
fn spike() -> Rgb { Rgb::hex("#8e44ad") }

fn tf(ns: i64, f: &str) -> String { DateTime::<Utc>::from_timestamp_nanos(ns).format(f).to_string() }

fn drag_label(high_orbit: bool) -> &'static str { if high_orbit { "攝動殘差" } else { "阻力殘差" } }

/// 圖面比例座標的文字
#[allow(clippy::too_many_arguments)]
fn ftext(c: &mut Canvas, x: f64, y: f64, s: &str, size: f64, color: Rgb, ha: Ha, va: Va) {
    let (px, py) = (c.fx(x), c.fy(y));
    c.text(px, py, s, size, color, ha, va);
}

/// 產生 PDF。fmt："F1"（摘要版）或 "F2"（技術完整版）；source_url：主頁右下角 QR code（重新產生本報表）；
/// generated_at：報表產生時間字串；pipeline_version：分析流程版本（偵測程式與模型短雜湊）。
pub fn render_pdf(r: &Report, fmt: &str, source_url: Option<&str>, generated_at: &str, pipeline_version: &str)
                  -> anyhow::Result<Vec<u8>> {
    let f2 = fmt.trim().eq_ignore_ascii_case("F2");
    let ctx = Ctx::new(r, f2);
    let mut pages: Vec<Canvas> = Vec::new();
    let (summary, shown) = ctx.summary_page(source_url, generated_at);
    pages.push(summary);
    pages.push(ctx.alt_info_page());
    if f2 {
        pages.extend(ctx.appendix_a(shown));
        pages.push(timeline::timeline_page(r, &ctx.sat_id));
        pages.extend(ctx.text_pages("附錄 C　計數口徑與判定流程", &build_method_text(r, pipeline_version), 8.5));
        pages.push(ctx.scores_page());
        pages.push(ctx.elements_page());
        pages.extend(ctx.text_pages("附錄 F　分析註記", &notes_text(r), 9.0));
    }
    let footer = format!("NORAD {}｜{}～{}｜{}｜報表版本 {REPORT_VERSION}｜分析流程 {pipeline_version}",
                         r.norad, r.d0, r.d1, if f2 { "技術完整版" } else { "摘要版" });
    let n = pages.len();
    let font = canvas::new_font()?;
    let mut doc = krilla::Document::new();
    for (i, pg) in pages.iter_mut().enumerate() {
        let s = format!("{footer}｜第 {}／{n} 頁", i + 1);
        ftext(pg, 0.5, 0.012, &s, 6.5, Rgb::hex("#888888"), Ha::Center, Va::Bottom);
        pg.render(&mut doc, &font);
    }
    doc.finish().map_err(|e| anyhow::anyhow!("PDF 輸出失敗：{e:?}"))
}

/// 附錄 F 文字（_notes_text；Rust 版無 SSA-RAG，source＝skipped）
fn notes_text(r: &Report) -> String {
    ["（以下三段由系統依本報表數字以固定規則產生，不經大型語言模型。）", "", &r.analysis_notes, "",
     "【自動摘要（大型語言模型）】", "本次 AI 解說服務未連線，未產生自動摘要。"].join("\n")
}

struct Ctx<'a> {
    r: &'a Report,
    f2: bool,
    sat_id: String,
    tag: String,
    epochs: Vec<f64>,
    sma: Vec<f64>,
}

/// 表格分頁區塊
struct Block {
    subtitle: String,
    cols: Vec<String>,
    rows: Vec<Vec<String>>,
    widths: Vec<f64>,
    color_col: Option<usize>,
    split: usize,
    group: Option<usize>,
}

impl Block {
    fn new(subtitle: String, t: Table, widths: &[f64], color_col: Option<usize>) -> Block {
        Block { subtitle, cols: t.0, rows: t.1, widths: widths.to_vec(), color_col, split: 1, group: None }
    }
}

/// matplotlib table（bbox 撐滿 rect；欄寬依比例縮放、列高均分；儲存格置中、不換行）
#[allow(clippy::too_many_arguments)]
fn draw_table(c: &mut Canvas, rect: [f64; 4], cols: &[String], rows: &[Vec<String>], widths: &[f64], size: f64,
              color_col: Option<usize>) {
    let (x0, y0) = (c.fx(rect[0]), c.fy(rect[1] + rect[3]));
    let (w, h) = (rect[2] * c.w, rect[3] * c.h);
    let tot: f64 = widths.iter().sum();
    let n = rows.len() + 1;
    let rh = h / n as f64;
    let edge = (Rgb::BLACK, 0.3);
    // matplotlib 依 (列, 欄) 順序逐格畫底色再畫字：溢出右側的文字會被下一格底色蓋住
    for ri in 0..n {
        let y = y0 + ri as f64 * rh;
        let mut x = x0;
        for (ci, wf) in widths.iter().enumerate() {
            let cw = wf / tot * w;
            let fill = if ri == 0 { Rgb::hex("#e8eef5") } else { Rgb::WHITE };
            c.rect(x, y, cw, rh, Some(fill), Some(edge));
            let cell = if ri == 0 { cols.get(ci) } else { rows[ri - 1].get(ci) };
            if let Some(s) = cell {
                let color = if ri > 0 && color_col == Some(ci) && s.contains("回跳") { spike() } else { Rgb::BLACK };
                c.text(x + cw / 2.0, y + rh / 2.0, s, size, color, Ha::Center, Va::Center);
            }
            x += cw;
        }
    }
}

impl<'a> Ctx<'a> {
    fn new(r: &'a Report, f2: bool) -> Ctx<'a> {
        let disp = display_name(r.name.as_deref());
        let named = r.name.as_deref().is_some_and(|n| !n.is_empty() && n == disp);
        let sat_id = format!("NORAD {}", r.norad) + &if named { format!("｜{disp}") } else { String::new() };
        Ctx {
            r, f2, tag: format!("［{sat_id}］"), sat_id,
            epochs: r.df.iter().map(|t| ns_to_days(t.epoch_ns)).collect(),
            sma: r.df.iter().map(|t| t.sma_km).collect(),
        }
    }

    fn new_page(&self, title: &str) -> Canvas {
        let mut c = Canvas::new(A4.0, A4.1);
        ftext(&mut c, 0.06, 0.965, title, 13.0, head(), Ha::Left, Va::Top);
        ftext(&mut c, 0.94, 0.962, &self.sat_id, 10.0, head(), Ha::Right, Va::Top);
        c
    }

    /// 數值 y 軸＋時間 x 軸＋外框（matplotlib 預設樣式）
    #[allow(clippy::too_many_arguments)]
    fn std_axes(&self, c: &mut Canvas, ax: &Axes, ylabel: &str, ylabel_size: f64, tick_size: f64, x_labels: bool,
                grid: bool, spines_tr: bool) {
        let (ticks, labels) = nice_ticks(ax.ylim.0, ax.ylim.1, y_nbins(ax.h, tick_size));
        let tw = ax.yticks(c, &ticks, &labels, tick_size, Rgb::BLACK, grid.then(|| (Rgb::hex("#e5e7eb"), 0.6)));
        if !ylabel.is_empty() { ax.ylabel(c, ylabel, ylabel_size, tw, Rgb::BLACK); }
        let _ = ax.date_xaxis(c, tick_size, x_labels, Rgb::BLACK, false, None, 5, None);
        ax.frame(c, Rgb::BLACK, 0.8, spines_tr, spines_tr, true, true);
    }

    // ── 主頁 ─────────────────────────────────────────────────────────────
    fn summary_page(&self, source_url: Option<&str>, generated_at: &str) -> (Canvas, usize) {
        let r = self.r;
        let f2 = self.f2;
        let events = &r.events;
        let mut c = Canvas::new(A4.0, A4.1);
        ftext(&mut c, 0.5, 0.972, &format!("衛星軌道變化分析摘要 — NORAD {}", r.norad), 14.0, Rgb::BLACK, Ha::Center, Va::Top);
        let mut y = 0.938;
        let put = |c: &mut Canvas, y: &mut f64, text: &str, size: f64, color: Rgb, width: f64| {
            let t = wrap_display(text, width * PAGE_W_PT, size);
            ftext(c, 0.06, *y, &t, size, color, Ha::Left, Va::Top);
            *y -= (t.matches('\n').count() + 1) as f64 * size * LINE_H + 0.005;
        };
        let dq = &r.data_quality;
        let disp = display_name(r.name.as_deref());
        put(&mut c, &mut y, &format!("NORAD {}｜{disp}", r.norad), 10.0, Rgb::BLACK, 0.88);
        put(&mut c, &mut y, &format!("分析期間：{}～{}｜軌道：{}｜平均高度：約 {:.0} km", r.d0, r.d1, r.l1.orbit_class, r.alt_km_avg),
            9.0, Rgb::BLACK, 0.88);
        put(&mut c, &mut y, &format!("資料：{} 筆原始 TLE → {} 筆有效 TLE → {} 筆相鄰轉換", dq.n_raw, dq.n_tle, dq.n_transitions),
            9.0, Rgb::BLACK, 0.88);
        let mut note: Vec<String> = Vec::new();
        if dq.n_dup > 0 { note.push(format!("同一 epoch 重複收錄 {} 筆已去除", dq.n_dup)); }
        if let Some(h) = dq.dt_median_h { note.push(format!("TLE 間隔中位數約 {h:.1} 小時")); }
        note.push(if f2 { "細節見附錄 C" } else { "細節見技術完整版附錄 C" }.into());
        put(&mut c, &mut y, &format!("（{}）", note.join("；")), 7.5, mute(), 0.88);
        y -= 0.008;

        // 三個重點指標
        let (tile_h, tile_w, gap) = (0.072, 0.284, 0.014);
        for (i, (lab, val, sub)) in kpi_tiles(r).iter().enumerate() {
            let x0 = 0.06 + i as f64 * (tile_w + gap);
            let (px, py) = (c.fx(x0), c.fy(y));
            c.round_rect(px, py, tile_w * c.w, tile_h * c.h, 4.0, Rgb::hex("#f3f6fa"), (Rgb::hex("#c9d6e3"), 0.6));
            ftext(&mut c, x0 + 0.012, y - 0.010, lab, 8.0, mute(), Ha::Left, Va::Top);
            ftext(&mut c, x0 + 0.012, y - 0.026, val, 15.0, head(), Ha::Left, Va::Top);
            ftext(&mut c, x0 + 0.012, y - tile_h + 0.008, sub, 7.0, mute(), Ha::Left, Va::Bottom);
        }
        y -= tile_h + 0.014;

        for s in summary_sentences(r, if f2 { "附錄 B" } else { "技術完整版附錄 B" }) {
            put(&mut c, &mut y, &format!("‧ {s}"), 9.2, Rgb::BLACK, 0.88);
        }
        y -= 0.006;

        // 主圖：半長軸時序＋事件時段＋事件編號＋主要跳變標註
        put(&mut c, &mut y, &format!("{}半長軸時序與候選事件", self.tag), 10.5, head(), 0.88);
        if !events.is_empty() || !r.drag_only.is_empty() {
            let mut s = String::from("淡色帶＝事件時段；紫色虛線＝回跳型態（資料品質待查）；上緣數字＝事件編號；\
                                      標註為事件淨 Δa 最大的事件（括號內為最大單筆相鄰 TLE Δa）");
            if !r.segments.is_empty() { s += "；青色橫條＝連續機動段"; }
            if !r.drag_only.is_empty() { s += &format!("；底部灰色三角＝未與候選事件重疊的{}事件", drag_label(r.high_orbit)); }
            put(&mut c, &mut y, &s, 7.5, mute(), 0.88);
        }
        let (items, n_rest) = focus_items(r);
        let (main_items, _overflow) = focus_split(&items, P2_MAIN_MAX);
        let n_main = main_items.len();
        let mut ch_h: f64 = if n_main <= 4 { 0.20 } else { 0.15 };
        let (row_h, bottom_reserved) = (0.0175, 0.195);
        if !events.is_empty() {
            let v = y - bottom_reserved - 18.0 * LINE_H - 0.042 - row_h * (n_main.min(4) + 1) as f64;
            ch_h = v.max(0.13).min(ch_h);
        }
        let mut ax = Axes::new(&c, [0.10, y - ch_h, 0.86, ch_h - 0.03]);
        let span_ns = (r.df.last().unwrap().epoch_ns - r.df[0].epoch_ns) as f64;
        let span_s = if span_ns > 0.0 { span_ns / 1e9 } else { 1.0 };
        let span_d = span_s / 86400.0;
        let min_band = span_d * 0.004;
        // x 範圍：TLE＋事件色帶＋阻力三角（matplotlib axvspan／blended plot 也計入資料界限）
        let mut xlo = self.epochs[0];
        let mut xhi = *self.epochs.last().unwrap();
        for e in events {
            let t0 = ns_to_days(e.t_start);
            xlo = xlo.min(t0 - min_band / 2.0);
            xhi = xhi.max(ns_to_days(e.t_end).max(t0 + min_band / 2.0));
        }
        let drag_x: Vec<f64> = r.drag_only.iter().filter_map(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .map(|d| ns_to_days(d.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp_nanos_opt().unwrap())).collect();
        for &x in &drag_x { xlo = xlo.min(x); xhi = xhi.max(x); }
        ax.autoscale_x(xlo, xhi);
        let (ylo, yhi) = minmax(&self.sma);
        ax.autoscale_y(ylo, yhi);

        // 主表容量
        let title_y = y - ch_h - 0.035;
        let mut ty = title_y - (10.5 * LINE_H + 0.005 + if events.is_empty() { 0.0 } else { 7.5 * LINE_H + 0.002 });
        let max_rows = (((ty - bottom_reserved) / row_h).trunc() as i64 - 1).max(0) as usize;
        let shown = if main_items.len() <= max_rows { main_items.clone() } else { prioritize(&main_items, max_rows) };
        let shown_no: Vec<usize> = shown.iter().filter_map(|x| x.ev.map(|e| e.no)).collect();

        // 事件色帶與垂直線
        for e in events {
            let t0 = ns_to_days(e.t_start);
            let t1 = ns_to_days(e.t_end);
            ax.axvspan(&mut c, t0 - min_band / 2.0, t1.max(t0 + min_band / 2.0), Rgb::hex("#f5b041"), 0.25);
        }
        for e in events {
            let te = ns_to_days(e.main_epoch);
            let sp = e.quality_note == STATUS_SPIKE;
            let st = if sp { LineStyle::new(spike(), 0.7).dash(&[3.7 * 0.7, 1.6 * 0.7]) } else { LineStyle::new(Rgb::hex("#bbbbbb"), 0.5) };
            ax.axvline(&mut c, te, st);
        }
        ax.plot(&mut c, &self.epochs, &self.sma, LineStyle::new(Rgb::hex("#0072B2"), 1.4).round());
        // 事件編號（三列交錯）
        let mut lane_last: [Option<f64>; 3] = [None, None, None];
        for e in events {
            if !shown_no.contains(&e.no) { continue; }
            let te = ns_to_days(e.main_epoch);
            let sp = e.quality_note == STATUS_SPIKE;
            let gaps: Vec<f64> = lane_last.iter().map(|t| t.map_or(f64::INFINITY, |t| (te - t) / span_d)).collect();
            let li = gaps.iter().position(|&g| g > 0.025)
                .unwrap_or_else(|| gaps.iter().enumerate().fold(0, |b, (i, &g)| if g > gaps[b] { i } else { b }));
            lane_last[li] = Some(te);
            let px = ax.px(te);
            let py = ax.ay(1.01 + 0.075 * li as f64);
            c.text(px, py, &e.no.to_string(), 6.5, if sp { spike() } else { Rgb::hex("#333333") }, Ha::Center, Va::Bottom);
        }
        for &x in &drag_x {
            c.triangle(ax.px(x), ax.ay(0.02), 2.5 * 1.15, Rgb::hex("#888888"));
        }
        for sg in &r.segments {
            let (a, b) = (ax.px(ns_to_days(sg.t_start)), ax.px(ns_to_days(sg.t_end)));
            let yy = ax.ay(0.97);
            c.line(vec![(a, yy), (b, yy)], LineStyle::new(Rgb::hex("#16a085"), 3.0));
            c.text(a, ax.ay(0.93), &format!("C{} 累計 {:+.1} km", sg.no, sg.cum_da), 6.5, Rgb::hex("#16a085"), Ha::Left, Va::Top);
        }
        // 主要跳變標註（|淨 Δa| 前三大、≥ 1 km）
        let mut order: Vec<&Event> = events.iter().collect();
        order.sort_by(|a, b| b.net_da.abs().partial_cmp(&a.net_da.abs()).unwrap_or(std::cmp::Ordering::Equal));
        let mut annotated: Vec<f64> = Vec::new();
        for e in order.into_iter().take(3) {
            let te = ns_to_days(e.main_epoch);
            if e.net_da.abs() < 1.0 || annotated.iter().any(|t| (te - t).abs() / span_d < 0.06) { continue; }
            let tier = annotated.iter().filter(|t| (te - *t).abs() / span_d < 0.25).count() as f64;
            annotated.push(te);
            let ya = r.df.iter().rev().find(|t| ns_to_days(t.epoch_ns) <= te).map_or(self.sma[0], |t| t.sma_km);
            let right = (te - self.epochs[0]) / span_d < 0.75;
            let mut lab = format!("#{} 淨 {} km", e.no, fmt_da(e.net_da));
            if (e.net_da - e.main_da).abs() > 0.1 * e.net_da.abs() { lab += &format!("（單筆 {}）", fmt_da(e.main_da)); }
            let dx = if right { 6.0 } else { -6.0 };
            let dy = if e.net_da > 0.0 { -12.0 - 13.0 * tier } else { 10.0 + 13.0 * tier };
            let (bx, by) = (ax.px(te) + dx, ax.py(ya) - dy);
            let w = text_width(&lab, 7.0);
            let lx = if right { bx } else { bx - w };
            let pad = 0.15 * 7.0;
            c.rect_alpha(lx - pad, by - 0.796 * 7.0 - pad, w + 2.0 * pad, (0.796 + 0.21) * 7.0 + 2.0 * pad, Rgb::WHITE, 0.85);
            c.text(bx, by, &lab, 7.0, Rgb::hex("#333333"), if right { Ha::Left } else { Ha::Right }, Va::Baseline);
        }
        ax.fig_tag(&mut c, &self.sat_id);
        self.std_axes(&mut c, &ax, "半長軸 (km)", 8.0, 7.0, true, false, true);

        // 重點複核項目
        let app_a = if f2 { "附錄 A" } else { "技術完整版附錄 A" };
        let mut notes = vec![format!("候選事件共 {} 次", events.len())];
        if shown.len() < items.len() { notes.push(format!("依優先序列出前 {} 項，其餘見{app_a}", shown.len())); }
        if n_rest > 0 { notes.push(format!("其餘 {n_rest} 個待觀察事件見{app_a}")); }
        let title = if events.is_empty() { "候選事件（共 0 次）".to_string() } else { format!("重點複核項目（{} 項）", items.len()) };
        ftext(&mut c, 0.06, title_y, &format!("{}{title}", self.tag), 10.5, head(), Ha::Left, Va::Top);
        if !events.is_empty() {
            ftext(&mut c, 0.06, title_y - 10.5 * LINE_H - 0.004, &format!("{}。", notes.join("；")), 7.5, mute(), Ha::Left, Va::Top);
        }
        if !shown.is_empty() {
            let tab_h = row_h * (shown.len() + 1) as f64;
            let (cols, rows) = focus_table(&shown, false, Some(15), true);
            draw_table(&mut c, [0.06, ty - tab_h, 0.88, tab_h], &cols, &rows, &[0.09, 0.15, 0.07, 0.12, 0.22, 0.24, 0.11], 7.3, Some(4));
        } else if !events.is_empty() {
            let s = if items.is_empty() { format!("本期無重點複核項目；待觀察事件見{app_a}。") } else { format!("主頁版面不足，重點複核項目見{app_a}。") };
            ftext(&mut c, 0.06, ty, &s, 9.0, Rgb::BLACK, Ha::Left, Va::Top);
        } else if !r.low_conf.is_empty() {
            let (lc_cols, lc_rows) = low_conf_table(r, false);
            ftext(&mut c, 0.06, ty, &format!("本期間無候選事件。低置信複核項（未列為候選事件，{} 筆）：", lc_rows.len()), 9.0, Rgb::BLACK, Ha::Left, Va::Top);
            ty -= 9.0 * LINE_H + 0.008;
            let keep = (max_rows as i64 - 1).max(1) as usize;
            let lc_rows: Vec<Vec<String>> = lc_rows.into_iter().take(keep).collect();
            let tab_h = row_h * (lc_rows.len() + 1) as f64;
            draw_table(&mut c, [0.06, ty - tab_h, 0.88, tab_h], &lc_cols, &lc_rows, &[0.06, 0.06, 0.20, 0.16, 0.18, 0.07, 0.15, 0.12], 7.3, None);
            ty -= tab_h + 0.006;
            ftext(&mut c, 0.06, ty, &format!("檢查步驟：{LOW_CONF_STEP}。"), 7.5, mute(), Ha::Left, Va::Top);
        } else {
            ftext(&mut c, 0.06, ty, "本期間無候選事件。", 9.0, Rgb::BLACK, Ha::Left, Va::Top);
        }

        // 限制說明＋QR（固定在頁底）
        let mut y = 0.185;
        put(&mut c, &mut y, &format!("{}限制說明", self.tag), 9.5, head(), 0.88);
        for s in ["‧ 未取得營運者公告或獨立精密星曆，所有事件皆為候選、非已確認推進機動；證據等級僅代表複核優先順序。",
                  "‧ 各輔助通道可能共享資料與特徵，多通道一致觸發不代表獨立觀測驗證。",
                  "‧ 依公開 TLE 分析，時間解析度受 TLE 更新頻率限制；TLE 相對真實軌道的誤差可達數百公尺以上，\
                   SNR 只衡量相鄰 TLE 間的隨機起伏。"] {
            put(&mut c, &mut y, s, 7.8, Rgb::BLACK, 0.70);
        }
        put(&mut c, &mut y, &format!("報表產生時間：{generated_at}"), 7.0, mute(), 0.88);

        if let Some(url) = source_url {
            draw_qr(&mut c, url, [0.80, 0.035, 0.14, 0.14]);
        }
        (c, shown.len())
    }

    // ── 第 2 頁：遠地點／近地點高度歷史與衛星基本資料 ──────────────────────
    fn alt_info_page(&self) -> Canvas {
        let r = self.r;
        let mut c = self.new_page("衛星基本資料與遠地點／近地點高度歷史");
        let t = wrap_display(&format!("{}{}", self.tag, altitude_summary(r)), 0.88 * PAGE_W_PT, 9.0);
        ftext(&mut c, 0.06, 0.928, &t, 9.0, Rgb::BLACK, Ha::Left, Va::Top);
        if let Some(ah) = &r.alt_history {
            let mut ax = Axes::new(&c, [0.10, 0.55, 0.76, 0.32]);
            let days: Vec<f64> = ah.daily.iter().map(|d| ns_to_days(d.day_ns)).collect();
            let apo: Vec<f64> = ah.daily.iter().map(|d| d.apogee_km).collect();
            let per: Vec<f64> = ah.daily.iter().map(|d| d.perigee_km).collect();
            let (mut xlo, mut xhi) = minmax(&days);
            let bands: Vec<(f64, f64)> = r.events.iter().map(|e| {
                let t0 = ns_to_days(e.t_start);
                (t0, ns_to_days(e.t_end).max(t0 + 0.5))
            }).collect();
            for &(a, b) in &bands { xlo = xlo.min(a); xhi = xhi.max(b); }
            ax.autoscale_x(xlo, xhi);
            let (a0, a1) = minmax(&apo);
            let (p0, p1) = minmax(&per);
            ax.autoscale_y(a0.min(p0), a1.max(p1));
            let (ticks, labels) = nice_ticks(ax.ylim.0, ax.ylim.1, y_nbins(ax.h, 7.0));
            let tw = ax.yticks(&mut c, &ticks, &labels, 7.0, Rgb::BLACK, Some((Rgb::hex("#e5e7eb"), 0.6)));
            for &(a, b) in &bands { ax.axvspan(&mut c, a, b, Rgb::hex("#f5b041"), 0.18); }
            for (ys, color, lab) in [(&apo, "#2563eb", "遠地點"), (&per, "#dc2626", "近地點")] {
                ax.plot(&mut c, &days, ys, LineStyle::new(Rgb::hex(color), 1.6).round());
                if let Some(&last) = ys.last() {
                    c.text(ax.ax(1.01), ax.py(last), lab, 8.5, Rgb::hex(color), Ha::Left, Va::Center);
                }
            }
            ax.ylabel(&mut c, "高度 (km)", 8.0, tw, Rgb::BLACK);
            ax.fig_tag(&mut c, &self.sat_id);
            let _ = ax.date_xaxis(&mut c, 7.0, true, Rgb::BLACK, false, None, 5, None);
            ax.frame(&mut c, Rgb::BLACK, 0.8, false, false, true, true);
            let t = wrap_display(&format!("藍線＝遠地點、紅線＝近地點、淡色帶＝候選事件時段。{}", alt_history_note(r)), 0.88 * PAGE_W_PT, 7.5);
            ftext(&mut c, 0.06, 0.515, &t, 7.5, mute(), Ha::Left, Va::Top);
        }
        let mut y = 0.465;
        ftext(&mut c, 0.06, y, &format!("{}衛星基本資料（外部公開來源自動查詢）", self.tag), 10.5, head(), Ha::Left, Va::Top);
        y -= 0.03;
        let info = r.sat_info.as_ref();
        let rows: Vec<Vec<String>> = crate::maneuver::sat_info::info_rows(info).into_iter().take(16).map(|[k, v, s]| {
            let v = if v.chars().count() <= 60 { v } else { format!("{}…", v.chars().take(59).collect::<String>()) };
            vec![k, v, s]
        }).collect();
        if !rows.is_empty() {
            let h = 0.0175 * (rows.len() + 1) as f64;
            let cols: Vec<String> = ["欄位", "值", "來源"].iter().map(|s| s.to_string()).collect();
            draw_table(&mut c, [0.06, y - h, 0.88, h], &cols, &rows, &[0.20, 0.62, 0.18], 7.3, None);
            y -= h + 0.015;
        } else {
            ftext(&mut c, 0.06, y, "未取得外部基本資料。", 9.0, Rgb::BLACK, Ha::Left, Va::Top);
            y -= 0.03;
        }
        if let Some(info) = info {
            let st: Vec<String> = info["sources"].as_object().map(|m| m.iter().map(|(k, v)| {
                format!("{k}：{}（{}）", v["status"].as_str().unwrap_or(""), v["url"].as_str().unwrap_or(""))
            }).collect()).unwrap_or_default();
            let t = wrap_display(&format!("查詢狀態（{}）：{}。外部資料僅供識別參考，與本報表 TLE 分析結果無關；欄位以來源網站原文呈現。",
                                          info["fetched_at"].as_str().unwrap_or(""), st.join("；")), 0.88 * PAGE_W_PT, 7.5);
            ftext(&mut c, 0.06, y, &t, 7.5, mute(), Ha::Left, Va::Top);
        }
        c
    }

    // ── 附錄共用：文字分頁、表格分頁 ────────────────────────────────────
    fn text_pages(&self, title: &str, text: &str, size: f64) -> Vec<Canvas> {
        let wrapped = wrap_display(text, 0.88 * PAGE_W_PT, size);
        let lines: Vec<&str> = wrapped.split('\n').collect();
        let cap = ((0.85 / (size * LINE_H)) as usize).max(1);
        let mut out = Vec::new();
        let mut k = 0;
        while k < lines.len().max(1) {
            let mut c = self.new_page(&format!("{title}{}", if k > 0 { "（續）" } else { "" }));
            let end = (k + cap).min(lines.len());
            ftext(&mut c, 0.06, 0.93, &lines[k..end].join("\n"), size, Rgb::BLACK, Ha::Left, Va::Top);
            out.push(c);
            k += cap;
        }
        out
    }

    fn table_pages(&self, title: &str, blocks: &[Block]) -> Vec<Canvas> {
        let (top, bottom, row_h, sub_h): (f64, f64, f64, f64) = (0.925, 0.06, 0.0165, 0.03);
        let mut figs = vec![self.new_page(title)];
        let mut y = top;
        for b in blocks {
            let rows = &b.rows;
            let split = b.split.max(1);
            let (mut k, mut first) = (0usize, true);
            while k < rows.len() || first {
                let fit = ((y - sub_h - bottom) / row_h).trunc() as i64 - 1;
                if fit < 3 {
                    figs.push(self.new_page(&format!("{title}（續）")));
                    y = top;
                    continue;
                }
                let cap = fit as usize * split;
                let mut cut = rows.len().min(k + cap);
                if let Some(g) = b.group {
                    if cut < rows.len() {
                        let mut c2 = cut;
                        while c2 > k && rows[c2][g] == rows[c2 - 1][g] { c2 -= 1; }
                        if c2 - k >= cap / 2 { cut = c2; }
                    }
                }
                let chunk = &rows[k..cut];
                let fig = figs.last_mut().unwrap();
                let sub = wrap_display(&format!("{}{}{}", self.tag, b.subtitle, if first { "" } else { "（續）" }), 0.88 * PAGE_W_PT, 9.5);
                ftext(fig, 0.06, y, &sub, 9.5, head(), Ha::Left, Va::Top);
                y -= sub_h + sub.matches('\n').count() as f64 * 9.5 * LINE_H;
                let per = if chunk.is_empty() { 0 } else { chunk.len().div_ceil(split) };
                let col_w = (0.88 - 0.03 * (split - 1) as f64) / split as f64;
                for s in 0..split {
                    let lo = (s * per).min(chunk.len());
                    let hi = ((s + 1) * per).min(chunk.len());
                    let part = &chunk[lo..hi];
                    if part.is_empty() { continue; }
                    let h = row_h * (part.len() + 1) as f64;
                    draw_table(fig, [0.06 + s as f64 * (col_w + 0.03), y - h, col_w, h], &b.cols, part, &b.widths, 7.3, b.color_col);
                }
                y -= row_h * (per + 1) as f64 + 0.025;
                k = cut;
                first = false;
                if rows.is_empty() { break; }
            }
        }
        figs
    }

    // ── 附錄 A ────────────────────────────────────────────────────────────
    fn appendix_a(&self, shown: usize) -> Vec<Canvas> {
        let r = self.r;
        let events = &r.events;
        let (ev_cols, mut ev_rows) = event_table(events, true, false);
        for row in ev_rows.iter_mut() {
            let last = row.last_mut().unwrap();
            if last.chars().count() > 18 { *last = format!("{}…", last.chars().take(17).collect::<String>()); }
        }
        let pt_rows: Vec<Vec<String>> = r.landing.iter().map(|p| vec![
            tf(p.epoch, "%Y-%m-%d %H:%M"), format!("{:+.3}", p.sma_delta),
            p.event_no.map_or("—".to_string(), |n| format!("#{n}"))]).collect();
        let mut extra: Vec<Block> = Vec::new();
        let sg = segment_table(&r.segments, false);
        if !sg.1.is_empty() {
            extra.push(Block::new("連續機動段（同向、相鄰事件合併；累計 Δa 含段間漂移）".into(), sg,
                                  &[0.08, 0.22, 0.16, 0.13, 0.10, 0.15, 0.16], None));
        }
        let sk = station_keeping_table(&r.station_keeping, false);
        if !sk.1.is_empty() {
            extra.push(Block::new("GEO 位置保持段（東西＝同向小幅 Δa 群組，段間轉折為候選修正時點；南北＝Δi 同步線索）".into(), sk,
                                  &[0.05, 0.15, 0.17, 0.12, 0.06, 0.09, 0.09, 0.07, 0.11, 0.09], None));
        }
        let cr = catalog_review_table(events, false);
        if !cr.1.is_empty() {
            extra.push(Block::new("編目複核紀錄（狀態於人工核對後更新為「已排除／疑似交叉標記／維持候選」）".into(), cr,
                                  &[0.06, 0.24, 0.28, 0.10, 0.17, 0.15], None));
        }
        let n_extra = extra.len();
        for (i, b) in extra.iter_mut().enumerate() { b.subtitle = format!("A-{} {}", i + 3, b.subtitle); }
        let mut blocks: Vec<Block> = Vec::new();
        let (f_items, _) = focus_items(r);
        if shown < f_items.len() {
            blocks.push(Block::new(format!("A-0 重點複核項目完整清單（{} 項；主頁列出前 {shown} 項）", f_items.len()),
                                   focus_table(&f_items, false, Some(24), true), &[0.09, 0.15, 0.07, 0.12, 0.26, 0.20, 0.11], Some(4)));
        }
        blocks.push(Block::new(format!("A-1 候選事件（{} 次；事件淨 Δa＝事件首個候選轉換前至末個候選轉換後的半長軸變化）", events.len()),
                               (ev_cols, ev_rows), &[0.05, 0.18, 0.07, 0.07, 0.08, 0.05, 0.12, 0.07, 0.11, 0.20], Some(9)));
        blocks.push(Block::new("A-2 事件評估（定義見附錄 C；外部複核狀態：均為「無」）".into(), assessment_table(events),
                               &[0.05, 0.07, 0.07, 0.09, 0.07, 0.06, 0.06, 0.10, 0.17, 0.26], Some(9)));
        blocks.extend(extra);
        let mut pt = Block::new(format!("A-{} 規則候選點（L1 標記之相鄰 TLE 轉換，{} 筆；Δa 單位 km）", 3 + n_extra, pt_rows.len()),
                                (vec!["時間 (UTC)".into(), "Δa (km)".into(), "事件".into()], pt_rows), &[0.5, 0.3, 0.2], None);
        pt.split = 2;
        pt.group = Some(2);
        blocks.push(pt);
        self.table_pages("附錄 A　候選事件、事件評估與規則候選點清單", &blocks)
    }

    // ── 附錄 D：各通道原始輸出 ──────────────────────────────────────────
    fn scores_page(&self) -> Canvas {
        let r = self.r;
        let mut c = self.new_page("附錄 D　L2 統計通道與 L3 融合評分器原始輸出");
        let panels = ["cusum", "bocpd", "ssa", "mad3sig"];
        let n = panels.len() + 1;
        let (top, bottom, gap) = (0.90, 0.07, 0.018);
        let h = (top - bottom - gap * (n - 1) as f64) / n as f64;
        let fus = r.fusion.as_ref().filter(|f| !f.fusion.is_empty());
        // sharex：所有子圖共用 x 範圍（TLE 與融合序列的聯集）
        let (mut xlo, mut xhi) = minmax(&self.epochs);
        if let Some(f) = fus {
            for &t in &f.epoch_ns { let d = ns_to_days(t); xlo = xlo.min(d); xhi = xhi.max(d); }
        }
        for (i, ch) in panels.iter().enumerate() {
            let mut ax = Axes::new(&c, [0.11, top - (i + 1) as f64 * h - i as f64 * gap, 0.85, h]);
            ax.autoscale_x(xlo, xhi);
            let ys: Vec<f64> = r.l2.get(ch).map_or(vec![], |d| d.scores.iter().map(|v| v.abs()).collect());
            let (a, b) = minmax(&ys);
            ax.autoscale_y(a, b);
            let n = ys.len().min(self.epochs.len());
            ax.plot(&mut c, &self.epochs[..n], &ys[..n], LineStyle::new(Rgb::hex("#555555"), 0.7));
            ax.fig_tag(&mut c, &self.sat_id);
            self.std_axes(&mut c, &ax, ch, 8.0, 7.0, false, false, true);
        }
        let mut axf = Axes::new(&c, [0.11, top - n as f64 * h - (n - 1) as f64 * gap, 0.85, h]);
        axf.autoscale_x(xlo, xhi);
        axf.ylim = (0.0, 1.02);
        if let Some(f) = fus {
            let xs: Vec<f64> = f.epoch_ns.iter().map(|&t| ns_to_days(t)).collect();
            axf.plot(&mut c, &xs, &f.fusion, LineStyle::new(Rgb::hex("#555555"), 0.7));
            if let Some(thr) = f.thr { axf.axhline(&mut c, thr, LineStyle::new(Rgb::hex("#c0392b"), 0.9).dash(&[3.7 * 0.9, 1.6 * 0.9])); }
        } else {
            c.text(axf.ax(0.01), axf.ay(0.5), "本次無可用之融合評分器模型。", 8.0, Rgb::BLACK, Ha::Left, Va::Baseline);
        }
        axf.fig_tag(&mut c, &self.sat_id);
        self.std_axes(&mut c, &axf, "L3 融合", 8.0, 7.0, true, false, true);
        let thr = r.fusion.as_ref().and_then(|f| f.thr);
        let cap = format!("上四圖為 L2 各通道分數絕對值（各自縱軸，尺度不可互比）；最下圖為 L3 融合評分器分數{}",
                          thr.map_or(String::new(), |t| format!("（虛線＝操作門檻 {t:.3}；未經本族群校準，不代表機動發生機率）")));
        ftext(&mut c, 0.06, 0.925, &cap, 7.5, mute(), Ha::Left, Va::Top);
        c
    }

    // ── 附錄 E：軌道根數連續變化與差值 ───────────────────────────────────
    fn elements_page(&self) -> Canvas {
        let r = self.r;
        let mut c = Canvas::new(A4.0, A4.1);
        ftext(&mut c, 0.5, 0.98, &format!("附錄 E　軌道根數連續變化與差值　{}", self.tag), 13.0, head(), Ha::Center, Va::Top);
        let tr = &r.l1.tr;
        let tr_x: Vec<f64> = tr.iter().map(|t| ns_to_days(t.epoch_ns)).collect();
        let left: [(&str, Vec<f64>); 4] = [
            ("半長軸 a (km)", r.df.iter().map(|t| t.sma_km).collect()),
            ("傾角 i (deg)", r.df.iter().map(|t| t.inc_deg).collect()),
            ("離心率 e", r.df.iter().map(|t| t.ecc).collect()),
            ("RAAN (deg)", r.df.iter().map(|t| t.raan_deg).collect()),
        ];
        let right: [(&str, Vec<f64>); 4] = [
            ("Δa (km)", tr.iter().map(|t| t.da_km).collect()),
            ("Δi (deg)", tr.iter().map(|t| t.di_deg).collect()),
            ("Δe", tr.iter().map(|t| t.de).collect()),
            ("ΔRAAN 殘差 (deg)", tr.iter().map(|t| t.draan_res_deg).collect()),
        ];
        let (row_top, pitch, h) = (0.905, 0.2215, 0.175);
        for i in 0..4 {
            let yb = row_top - i as f64 * pitch - h;
            for (j, (title, xs, ys, color, lw)) in [
                (left[i].0, &self.epochs, &left[i].1, "#0072B2", 0.7),
                (right[i].0, &tr_x, &right[i].1, "#888888", 0.6),
            ].into_iter().enumerate() {
                let rect = if j == 0 { [0.115, yb, 0.375, h] } else { [0.595, yb, 0.37, h] };
                let mut ax = Axes::new(&c, rect);
                if xs.is_empty() {
                    ax.xlim = (0.0, 1.0);
                } else {
                    let (a, b) = minmax(xs);
                    ax.autoscale_x(a, b);
                    let (ya, yb2) = minmax(ys);
                    ax.autoscale_y(ya, yb2);
                    ax.plot(&mut c, xs, ys, LineStyle::new(Rgb::hex(color), lw));
                }
                c.text(ax.x0 + ax.w / 2.0, ax.y0 - 6.0, title, 9.0, Rgb::BLACK, Ha::Center, Va::Bottom);
                ax.fig_tag(&mut c, &self.sat_id);
                if xs.is_empty() { ax.frame(&mut c, Rgb::BLACK, 0.8, true, true, true, true); }
                else { self.std_axes(&mut c, &ax, "", 8.0, 7.0, true, false, true); }
            }
        }
        c
    }
}

fn minmax(v: &[f64]) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &x in v { if x.is_finite() { lo = lo.min(x); hi = hi.max(x); } }
    if lo > hi { (0.0, 1.0) } else { (lo, hi) }
}

/// QR code（qrcode.make：ECC M、邊界 4 模組），在 rect（圖面比例）內置中、等比例；上方標題「重新產生本報表」
fn draw_qr(c: &mut Canvas, url: &str, rect: [f64; 4]) {
    let Ok(code) = qrcode::QrCode::new(url.as_bytes()) else { return };
    let n = code.width();
    let colors = code.to_colors();
    let total = n + 8;
    let (bw, bh) = (rect[2] * c.w, rect[3] * c.h);
    let side = bw.min(bh);
    let x0 = c.fx(rect[0]) + (bw - side) / 2.0;
    let y0 = c.fy(rect[1] + rect[3]) + (bh - side) / 2.0;
    let m = side / total as f64;
    c.rect(x0, y0, side, side, Some(Rgb::WHITE), None);
    for yy in 0..n {
        // 同列連續深色模組合併為一個矩形
        let mut xx = 0;
        while xx < n {
            if colors[yy * n + xx] == qrcode::Color::Dark {
                let s = xx;
                while xx < n && colors[yy * n + xx] == qrcode::Color::Dark { xx += 1; }
                c.rect(x0 + (s + 4) as f64 * m, y0 + (yy + 4) as f64 * m, (xx - s) as f64 * m + 0.05, m + 0.05, Some(Rgb::BLACK), None);
            } else {
                xx += 1;
            }
        }
    }
    c.text(x0 + side / 2.0, y0 - 2.0, "重新產生本報表", 6.5, Rgb::BLACK, Ha::Center, Va::Bottom);
}

#[cfg(test)]
mod tests;
