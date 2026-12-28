//! 簡易圖表元件：座標軸、刻度（matplotlib AutoDateLocator＋ConciseDateFormatter、MaxNLocator 近似）、
//! 折線、淡色帶、垂直／水平線、標記與標註。座標換算一律在此完成，頁面程式只給資料值。

use super::canvas::{text_width, Canvas, Ha, LineStyle, Rgb, Va};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, Timelike, Utc};

pub const NS_PER_S: f64 = 1e9;

/// 時間軸以「天」為單位的浮點數（自 Unix epoch）
pub fn ns_to_days(ns: i64) -> f64 { ns as f64 / NS_PER_S / 86400.0 }

fn days_to_dt(d: f64) -> NaiveDateTime {
    DateTime::<Utc>::from_timestamp_nanos((d * 86400.0 * NS_PER_S).round() as i64).naive_utc()
}

fn dt_to_days(t: NaiveDateTime) -> f64 { t.and_utc().timestamp_nanos_opt().unwrap_or(0) as f64 / NS_PER_S / 86400.0 }

/// 座標軸：rect 為圖面比例 [左, 下, 寬, 高]，換成點後保存
pub struct Axes {
    pub x0: f64,
    pub y0: f64, // 上緣（點，y 向下）
    pub w: f64,
    pub h: f64,
    pub xlim: (f64, f64),
    pub ylim: (f64, f64),
}

const MUTE_TAG: &str = "#666666";

impl Axes {
    pub fn new(c: &Canvas, rect: [f64; 4]) -> Axes {
        let x0 = c.fx(rect[0]);
        let y0 = c.fy(rect[1] + rect[3]);
        Axes { x0, y0, w: rect[2] * c.w, h: rect[3] * c.h, xlim: (0.0, 1.0), ylim: (0.0, 1.0) }
    }
    /// 以點為單位建立（上緣 y、y 向下）
    pub fn from_pt(x0: f64, y0: f64, w: f64, h: f64) -> Axes { Axes { x0, y0, w, h, xlim: (0.0, 1.0), ylim: (0.0, 1.0) } }

    pub fn px(&self, x: f64) -> f64 { self.x0 + (x - self.xlim.0) / (self.xlim.1 - self.xlim.0) * self.w }
    pub fn py(&self, y: f64) -> f64 { self.y0 + self.h - (y - self.ylim.0) / (self.ylim.1 - self.ylim.0) * self.h }
    /// 軸面比例座標
    pub fn ax(&self, fx: f64) -> f64 { self.x0 + fx * self.w }
    pub fn ay(&self, fy: f64) -> f64 { self.y0 + self.h - fy * self.h }

    /// 依資料範圍設定界限（matplotlib 預設邊界 5%）
    pub fn autoscale_x(&mut self, lo: f64, hi: f64) { self.xlim = margin(lo, hi, 0.05); }
    pub fn autoscale_y(&mut self, lo: f64, hi: f64) { self.ylim = margin(lo, hi, 0.05); }

    pub fn clip(&self, c: &mut Canvas) { c.clip(self.x0, self.y0, self.w, self.h); }

    pub fn plot(&self, c: &mut Canvas, xs: &[f64], ys: &[f64], style: LineStyle) {
        self.clip(c);
        let pts: Vec<(f64, f64)> = xs.iter().zip(ys).map(|(&x, &y)| (self.px(x), self.py(y))).collect();
        c.line(pts, style);
        c.unclip();
    }

    pub fn axvspan(&self, c: &mut Canvas, x0: f64, x1: f64, color: Rgb, alpha: f64) {
        let (a, b) = (self.px(x0).max(self.x0), self.px(x1).min(self.x0 + self.w));
        if b > a { c.rect_alpha(a, self.y0, b - a, self.h, color, alpha); }
    }
    pub fn axvline(&self, c: &mut Canvas, x: f64, style: LineStyle) {
        let p = self.px(x);
        if p >= self.x0 - 0.01 && p <= self.x0 + self.w + 0.01 { c.line(vec![(p, self.y0), (p, self.y0 + self.h)], style); }
    }
    pub fn axhline(&self, c: &mut Canvas, y: f64, style: LineStyle) {
        let p = self.py(y);
        if p >= self.y0 - 0.01 && p <= self.y0 + self.h + 0.01 { c.line(vec![(self.x0, p), (self.x0 + self.w, p)], style); }
    }

    /// 外框（spines）
    pub fn frame(&self, c: &mut Canvas, color: Rgb, lw: f64, top: bool, right: bool, bottom: bool, left: bool) {
        let (l, t, r, b) = (self.x0, self.y0, self.x0 + self.w, self.y0 + self.h);
        let s = LineStyle::new(color, lw);
        if top { c.line(vec![(l, t), (r, t)], s.clone()); }
        if right { c.line(vec![(r, t), (r, b)], s.clone()); }
        if bottom { c.line(vec![(l, b), (r, b)], s.clone()); }
        if left { c.line(vec![(l, t), (l, b)], s); }
    }

    /// 圖內左上角衛星識別（_fig_tag）
    pub fn fig_tag(&self, c: &mut Canvas, sat_id: &str) {
        let size = 6.5;
        let w = text_width(sat_id, size);
        let x = self.ax(0.005);
        let y = self.ay(0.99);
        let pad = 0.15 * size;
        c.rect_alpha(x - pad, y - pad, w + 2.0 * pad, (0.796 + 0.21) * size + 2.0 * pad, Rgb::WHITE, 0.8);
        c.text(x, y, sat_id, size, Rgb::hex(MUTE_TAG), Ha::Left, Va::Top);
    }

    /// y 軸數值刻度（ticks 為資料值、labels 為顯示文字）
    pub fn yticks(&self, c: &mut Canvas, ticks: &[f64], labels: &[String], size: f64, color: Rgb, grid: Option<(Rgb, f64)>) -> f64 {
        let mut maxw: f64 = 0.0;
        for (t, l) in ticks.iter().zip(labels) {
            let p = self.py(*t);
            if p < self.y0 - 0.5 || p > self.y0 + self.h + 0.5 { continue; }
            if let Some((gc, gw)) = grid { c.line(vec![(self.x0, p), (self.x0 + self.w, p)], LineStyle::new(gc, gw)); }
            c.line(vec![(self.x0 - 3.5, p), (self.x0, p)], LineStyle::new(color, 0.8));
            c.text(self.x0 - 3.5 - 3.5, p, l, size, color, Ha::Right, Va::Center);
            maxw = maxw.max(text_width(l, size));
        }
        maxw + 7.0
    }

    /// 縱軸標題（旋轉 90°，置於刻度文字左側）
    pub fn ylabel(&self, c: &mut Canvas, s: &str, size: f64, tick_w: f64, color: Rgb) {
        let x = self.x0 - tick_w - 4.0;
        c.text_rot(x, self.y0 + self.h / 2.0, s, size, color, Ha::Center, Va::Bottom, 90.0);
    }

    /// x 軸時間刻度（下方或上方）；ConciseDateFormatter 的 offset（年月）印在軸端，回傳是否有 offset
    pub fn date_xaxis(&self, c: &mut Canvas, size: f64, labels: bool, color: Rgb, top: bool, grid: Option<(Rgb, f64)>,
                      minticks: usize, maxticks: Option<usize>) -> bool {
        let ticks = auto_date_ticks(self.xlim.0, self.xlim.1, minticks, maxticks);
        let (labs, offset) = concise_labels(&ticks);
        let yb = if top { self.y0 } else { self.y0 + self.h };
        for (t, l) in ticks.iter().zip(&labs) {
            let p = self.px(*t);
            if let Some((gc, gw)) = grid { c.line(vec![(p, self.y0), (p, self.y0 + self.h)], LineStyle::new(gc, gw)); }
            let d = if top { -3.5 } else { 3.5 };
            c.line(vec![(p, yb), (p, yb + d)], LineStyle::new(color, 0.8));
            if labels {
                if top { c.text(p, yb - 7.0, l, size, color, Ha::Center, Va::Bottom); }
                else { c.text(p, yb + 7.0, l, size, color, Ha::Center, Va::Top); }
            }
        }
        if labels && !offset.is_empty() {
            if top { c.text(self.x0 + self.w, yb - 7.0 - size * 1.25, &offset, size, color, Ha::Right, Va::Bottom); }
            else { c.text(self.x0 + self.w, yb + 7.0 + size * 1.25, &offset, size, color, Ha::Right, Va::Top); }
        }
        labels && !offset.is_empty()
    }
}

fn margin(lo: f64, hi: f64, m: f64) -> (f64, f64) {
    if !lo.is_finite() || !hi.is_finite() { return (0.0, 1.0); }
    let d = hi - lo;
    if d <= 0.0 {
        let pad = if lo == 0.0 { 0.05 } else { lo.abs() * 0.05 };
        // matplotlib 對單一值以 ±0.05·|x| 展開（x=0 時 ±0.05）
        return (lo - pad.max(1e-9), hi + pad.max(1e-9));
    }
    (lo - d * m, hi + d * m)
}

/// 數值刻度（MaxNLocator steps=[1, 2, 2.5, 5, 10]、nbins 依軸長）＋ ScalarFormatter（無偏移、無科學記號）
pub fn nice_ticks(lo: f64, hi: f64, nbins: usize) -> (Vec<f64>, Vec<String>) {
    if !(hi > lo) { return (vec![lo], vec![fmt_tick(lo, 1.0)]); }
    let nb = nbins.max(1) as f64;
    let raw = (hi - lo) / nb;
    let mag = 10f64.powf(raw.log10().floor());
    // MaxNLocator：取 ≥ raw_step 的最小「好看」步長（steps=[1, 2, 2.5, 5, 10]）
    let mut step = 10.0 * mag;
    for s in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if s * mag >= raw * (1.0 - 1e-9) { step = s * mag; break; }
    }
    let first = (lo / step - 1e-9).ceil();
    let mut ticks = Vec::new();
    let mut k = first;
    while k * step <= hi + step * 1e-9 {
        let v = k * step;
        ticks.push(if v.abs() < step * 1e-9 { 0.0 } else { v });
        k += 1.0;
    }
    let labels = ticks.iter().map(|&v| fmt_tick(v, step)).collect();
    (ticks, labels)
}

fn fmt_tick(v: f64, step: f64) -> String {
    let mut dec = 0i32;
    while dec < 10 {
        let p = 10f64.powi(dec);
        if ((step * p).round() - step * p).abs() < 1e-6 * (step * p).max(1.0) { break; }
        dec += 1;
    }
    format!("{:.*}", dec as usize, v)
}

/// y 軸 nbins：matplotlib 'auto' ＝ 軸長 ÷（刻度字級 × 2），上限 9
pub fn y_nbins(h_pt: f64, size: f64) -> usize { ((h_pt / (size * 2.0)).floor() as usize).clamp(1, 9) }

// ── AutoDateLocator（interval_multiples=True）────────────────────────────────

#[derive(Clone, Copy, PartialEq, Debug)]
enum Freq { Year, Month, Day, Hour, Minute, Second }

/// matplotlib.dates.AutoDateLocator 的簡化實作：依跨度選頻率與間隔，刻度落在整數倍日期。
pub fn auto_date_ticks(lo: f64, hi: f64, minticks: usize, maxticks: Option<usize>) -> Vec<f64> {
    if !(hi > lo) { return vec![]; }
    let (dmin, dmax) = (days_to_dt(lo), days_to_dt(hi));
    // relativedelta(dmax, dmin)
    let mut months = (dmax.year() - dmin.year()) * 12 + dmax.month() as i32 - dmin.month() as i32;
    let anchor = add_months(dmin, months);
    if anchor > dmax { months -= 1; }
    let years = months / 12;
    let tdelta = dmax - dmin;
    let num_days = tdelta.num_days();
    let num_hours = (tdelta.num_seconds() as f64 / 3600.0).floor() as i64;
    let num_minutes = (tdelta.num_seconds() as f64 / 60.0).floor() as i64;
    let num_seconds = tdelta.num_seconds();
    let nums = [(Freq::Year, years as i64), (Freq::Month, months as i64), (Freq::Day, num_days),
                (Freq::Hour, num_hours), (Freq::Minute, num_minutes), (Freq::Second, num_seconds)];
    let default_max = |f: Freq| match f { Freq::Year => 11, Freq::Month => 12, Freq::Day => 11, Freq::Hour => 12,
                                           Freq::Minute => 11, Freq::Second => 11 };
    let intervals = |f: Freq| -> Vec<i64> {
        match f {
            Freq::Year => vec![1, 2, 4, 5, 10, 20, 40, 50, 100, 200, 400, 500, 1000],
            Freq::Month => vec![1, 2, 3, 4, 6],
            Freq::Day => vec![1, 2, 3, 7, 14, 21],
            Freq::Hour => vec![1, 2, 3, 4, 6, 12],
            Freq::Minute => vec![1, 5, 10, 15, 30],
            Freq::Second => vec![1, 5, 10, 15, 30],
        }
    };
    let mut chosen = (Freq::Second, 1i64);
    for &(f, num) in &nums {
        if num < minticks as i64 { continue; }
        let mt = maxticks.unwrap_or(default_max(f)) as i64;
        let ivs = intervals(f);
        let mut iv = *ivs.last().unwrap();
        for &i in &ivs { if num <= i * (mt - 1) { iv = i; break; } }
        chosen = (f, iv);
        break;
    }
    let (f, iv) = chosen;
    let mut out = Vec::new();
    let push = |t: NaiveDateTime, out: &mut Vec<f64>| { let d = dt_to_days(t); if d >= lo - 1e-9 && d <= hi + 1e-9 { out.push(d); } };
    match f {
        Freq::Year => {
            let y0 = dmin.year() - dmin.year().rem_euclid(iv as i32);
            let mut y = y0;
            while y <= dmax.year() {
                push(NaiveDate::from_ymd_opt(y, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap(), &mut out);
                y += iv as i32;
            }
        }
        Freq::Month => {
            let months_sel: Vec<u32> = (1..=12).step_by(iv as usize).collect();
            let (mut y, mut m) = (dmin.year(), 1u32);
            loop {
                if months_sel.contains(&m) {
                    let t = NaiveDate::from_ymd_opt(y, m, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
                    if t > dmax { break; }
                    push(t, &mut out);
                }
                m += 1;
                if m > 12 { m = 1; y += 1; }
                if y > dmax.year() + 1 { break; }
            }
        }
        Freq::Day => {
            let days_sel: Vec<u32> = match iv { 7 => vec![1, 8, 15, 22], 14 => vec![1, 15], _ => (1..=31).step_by(iv as usize).collect() };
            let mut d = dmin.date();
            while d <= dmax.date() {
                if days_sel.contains(&d.day()) { push(d.and_hms_opt(0, 0, 0).unwrap(), &mut out); }
                d += Duration::days(1);
            }
        }
        Freq::Hour => {
            let mut t = dmin.date().and_hms_opt(0, 0, 0).unwrap();
            while t <= dmax {
                if t.hour() as i64 % iv == 0 { push(t, &mut out); }
                t += Duration::hours(1);
            }
        }
        Freq::Minute | Freq::Second => {
            let unit = if f == Freq::Minute { 60 } else { 1 };
            let step = iv * unit;
            let s0 = (dmin.and_utc().timestamp() / step) * step;
            let mut s = s0;
            while s <= dmax.and_utc().timestamp() {
                push(DateTime::<Utc>::from_timestamp(s, 0).unwrap().naive_utc(), &mut out);
                s += step;
            }
        }
    }
    out
}

fn add_months(t: NaiveDateTime, m: i32) -> NaiveDateTime {
    let total = t.year() * 12 + t.month() as i32 - 1 + m;
    let (y, mo) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    let mut d = t.day();
    loop {
        if let Some(nd) = NaiveDate::from_ymd_opt(y, mo, d) { return nd.and_time(t.time()); }
        d -= 1;
    }
}

const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// ConciseDateFormatter：回傳 (刻度文字, offset 文字)
pub fn concise_labels(ticks: &[f64]) -> (Vec<String>, String) {
    if ticks.is_empty() { return (vec![], String::new()); }
    let dts: Vec<NaiveDateTime> = ticks.iter().map(|&d| days_to_dt(d)).collect();
    let tt = |t: &NaiveDateTime| -> [i64; 6] {
        [t.year() as i64, t.month() as i64, t.day() as i64, t.hour() as i64, t.minute() as i64, t.second() as i64]
    };
    let tup: Vec<[i64; 6]> = dts.iter().map(tt).collect();
    let mut level = 5usize;
    let mut show_offset = true;
    for lv in (0..6).rev() {
        let mut u: Vec<i64> = tup.iter().map(|x| x[lv]).collect();
        u.sort();
        u.dedup();
        if u.len() > 1 {
            if lv < 2 && u.contains(&1) { show_offset = false; }
            level = lv;
            break;
        } else if lv == 0 {
            level = 5;
        }
    }
    let zero = [1i64, 1, 1, 0, 0, 0];
    let fmt = |t: &NaiveDateTime, f: &str| -> String {
        match f {
            "%Y" => format!("{}", t.year()),
            "%b" => MON[t.month0() as usize].to_string(),
            "%d" => format!("{:02}", t.day()),
            "%b-%d" => format!("{}-{:02}", MON[t.month0() as usize], t.day()),
            "%H:%M" => format!("{:02}:{:02}", t.hour(), t.minute()),
            "%S" => format!("{:02}", t.second()),
            "%Y-%b" => format!("{}-{}", t.year(), MON[t.month0() as usize]),
            "%Y-%b-%d" => format!("{}-{}-{:02}", t.year(), MON[t.month0() as usize], t.day()),
            "%Y-%b-%d %H:%M" => format!("{}-{}-{:02} {:02}:{:02}", t.year(), MON[t.month0() as usize], t.day(), t.hour(), t.minute()),
            _ => String::new(),
        }
    };
    let formats = ["%Y", "%b", "%d", "%H:%M", "%H:%M", "%S"];
    let zero_formats = ["", "%Y", "%b", "%b-%d", "%H:%M", "%H:%M"];
    let offset_formats = ["", "%Y", "%Y-%b", "%Y-%b-%d", "%Y-%b-%d", "%Y-%b-%d %H:%M"];
    let labels = dts.iter().zip(&tup).map(|(t, x)| {
        if x[level] == zero[level] { fmt(t, zero_formats[level]) } else { fmt(t, formats[level]) }
    }).collect();
    let offset = if show_offset { fmt(dts.last().unwrap(), offset_formats[level]) } else { String::new() };
    (labels, offset)
}
