//! 頁面繪圖清單（display list）與 krilla 輸出。
//!
//! 座標：PDF 點、原點在左上角、y 向下。`fx`／`fy` 把 matplotlib 圖面比例座標（原點左下）換成點。
//! 文字一律以內嵌的 Noto Sans TC（OFL）輸出為可選取文字（krilla 會自動子集化並附 ToUnicode）。
//! 字寬以 ttf-parser 讀 hmtx（逐字元、不做字距調整），供置中／靠右對齊與斷行用。
//!
//! 字型以 zstd 壓縮存放（config/maneuver/fonts/NotoSansTC-Regular.ttf.zst，6.9 MB → 3.5 MB），
//! 首次產製 PDF 時以 ruzstd 解壓並快取於記憶體。

use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, LineCap, Stroke, StrokeDash};
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::Document;
use std::sync::OnceLock;

static FONT_ZST: &[u8] = include_bytes!("../../../config/maneuver/fonts/NotoSansTC-Regular.ttf.zst");
static FONT: OnceLock<Vec<u8>> = OnceLock::new();
static FACE: OnceLock<ttf_parser::Face<'static>> = OnceLock::new();

pub fn font_bytes() -> &'static [u8] {
    FONT.get_or_init(|| {
        use std::io::Read;
        let mut dec = ruzstd::decoding::StreamingDecoder::new(FONT_ZST).expect("字型 zstd 標頭");
        let mut out = Vec::with_capacity(7 << 20);
        dec.read_to_end(&mut out).expect("字型解壓");
        out
    })
}

fn face() -> &'static ttf_parser::Face<'static> {
    FACE.get_or_init(|| ttf_parser::Face::parse(font_bytes(), 0).expect("字型解析"))
}

/// matplotlib（Noto Sans TC）實測：va=top 時第一行基線＝框頂＋0.796 em；多行行距 1.185 em。
pub const ASCENT: f64 = 0.796;
pub const DESCENT: f64 = 0.21;
pub const LINE_PITCH: f64 = 1.185;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(s: &str) -> Rgb {
        let s = s.trim_start_matches('#');
        let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
        Rgb(p(0), p(2), p(4))
    }
    pub const BLACK: Rgb = Rgb(0, 0, 0);
    pub const WHITE: Rgb = Rgb(255, 255, 255);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ha { Left, Center, Right }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Va { Top, Center, Bottom, Baseline }

#[derive(Clone, Debug)]
pub struct LineStyle {
    pub color: Rgb,
    pub width: f64,
    pub alpha: f64,
    pub dash: Option<Vec<f32>>,
    pub round: bool,
}

impl LineStyle {
    pub fn new(color: Rgb, width: f64) -> Self { LineStyle { color, width, alpha: 1.0, dash: None, round: false } }
    pub fn dash(mut self, d: &[f32]) -> Self { self.dash = Some(d.to_vec()); self }
    pub fn alpha(mut self, a: f64) -> Self { self.alpha = a; self }
    pub fn round(mut self) -> Self { self.round = true; self }
}

#[derive(Clone, Debug)]
enum Op {
    Rect { x: f64, y: f64, w: f64, h: f64, fill: Option<(Rgb, f64)>, stroke: Option<(Rgb, f64)>, radius: f64 },
    Poly { pts: Vec<(f64, f64)>, style: LineStyle },
    Circle { x: f64, y: f64, r: f64, color: Rgb, alpha: f64 },
    Triangle { x: f64, y: f64, r: f64, color: Rgb },
    Text { x: f64, y: f64, size: f64, color: Rgb, s: String, rot: f64 },
    Clip { x: f64, y: f64, w: f64, h: f64 },
    Unclip,
}

pub struct Canvas {
    pub w: f64,
    pub h: f64,
    ops: Vec<Op>,
}

/// 字串寬度（點）
pub fn text_width(s: &str, size: f64) -> f64 {
    let f = face();
    let upm = f.units_per_em() as f64;
    s.chars().map(|c| {
        f.glyph_index(c).and_then(|g| f.glyph_hor_advance(g)).map_or(0.5 * upm, |a| a as f64)
    }).sum::<f64>() / upm * size
}

impl Canvas {
    pub fn new(w_in: f64, h_in: f64) -> Self { Canvas { w: w_in * 72.0, h: h_in * 72.0, ops: Vec::new() } }
    /// 圖面比例 x → 點
    pub fn fx(&self, x: f64) -> f64 { x * self.w }
    /// 圖面比例 y（原點左下）→ 點（原點左上）
    pub fn fy(&self, y: f64) -> f64 { (1.0 - y) * self.h }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Option<Rgb>, stroke: Option<(Rgb, f64)>) {
        self.ops.push(Op::Rect { x, y, w, h, fill: fill.map(|c| (c, 1.0)), stroke, radius: 0.0 });
    }
    pub fn rect_alpha(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Rgb, alpha: f64) {
        self.ops.push(Op::Rect { x, y, w, h, fill: Some((fill, alpha)), stroke: None, radius: 0.0 });
    }
    pub fn round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, fill: Rgb, stroke: (Rgb, f64)) {
        self.ops.push(Op::Rect { x, y, w, h, fill: Some((fill, 1.0)), stroke: Some(stroke), radius: r });
    }
    pub fn line(&mut self, pts: Vec<(f64, f64)>, style: LineStyle) {
        if pts.len() >= 2 { self.ops.push(Op::Poly { pts, style }); }
    }
    pub fn circle(&mut self, x: f64, y: f64, r: f64, color: Rgb, alpha: f64) {
        self.ops.push(Op::Circle { x, y, r, color, alpha });
    }
    /// 上指三角形標記（matplotlib marker="^"），r＝外接半徑
    pub fn triangle(&mut self, x: f64, y: f64, r: f64, color: Rgb) { self.ops.push(Op::Triangle { x, y, r, color }); }
    pub fn clip(&mut self, x: f64, y: f64, w: f64, h: f64) { self.ops.push(Op::Clip { x, y, w, h }); }
    pub fn unclip(&mut self) { self.ops.push(Op::Unclip); }

    /// 多行文字；(x, y) 為對齊錨點（點）。回傳外框高度（點）。
    pub fn text(&mut self, x: f64, y: f64, s: &str, size: f64, color: Rgb, ha: Ha, va: Va) -> f64 {
        self.text_rot(x, y, s, size, color, ha, va, 0.0)
    }

    /// 旋轉文字（rot：逆時針角度；matplotlib rotation_mode="anchor"：先對齊再繞錨點旋轉）
    #[allow(clippy::too_many_arguments)]
    pub fn text_rot(&mut self, x: f64, y: f64, s: &str, size: f64, color: Rgb, ha: Ha, va: Va, rot: f64) -> f64 {
        let lines: Vec<&str> = s.split('\n').collect();
        let n = lines.len() as f64;
        let box_h = (ASCENT + DESCENT) * size + (n - 1.0) * LINE_PITCH * size;
        // 第一行基線相對錨點的 y 偏移（未旋轉座標，y 向下）
        let first = match va {
            Va::Top => ASCENT * size,
            Va::Bottom => -box_h + ASCENT * size,
            Va::Center => -box_h / 2.0 + ASCENT * size,
            Va::Baseline => 0.0,
        };
        let (sn, cs) = (-rot.to_radians()).sin_cos();
        for (i, ln) in lines.iter().enumerate() {
            if ln.is_empty() { continue; }
            let w = text_width(ln, size);
            let dx = match ha { Ha::Left => 0.0, Ha::Center => -w / 2.0, Ha::Right => -w };
            let dy = first + i as f64 * LINE_PITCH * size;
            // 繞錨點旋轉（y 向下座標系中逆時針＝角度取負）
            let (px, py) = (x + dx * cs - dy * sn, y + dx * sn + dy * cs);
            self.ops.push(Op::Text { x: px, y: py, size, color, s: ln.to_string(), rot });
        }
        box_h
    }

    pub fn render(&self, doc: &mut Document, font: &Font) {
        let mut page = doc.start_page_with(PageSettings::from_wh(self.w as f32, self.h as f32).unwrap());
        let mut sf = page.surface();
        let f = face();
        let upm = f.units_per_em() as f32;
        let fill = |c: Rgb, a: f64| Fill {
            paint: rgb::Color::new(c.0, c.1, c.2).into(),
            opacity: NormalizedF32::new(a.clamp(0.0, 1.0) as f32).unwrap(),
            rule: Default::default(),
        };
        for op in &self.ops {
            match op {
                Op::Rect { x, y, w, h, fill: fl, stroke, radius } => {
                    let mut pb = PathBuilder::new();
                    let (x, y, w, h, r) = (*x as f32, *y as f32, (*w as f32).max(0.01), (*h as f32).max(0.01), *radius as f32);
                    if r > 0.0 {
                        let r = r.min(w / 2.0).min(h / 2.0);
                        let k = 0.552_284_8 * r;
                        pb.move_to(x + r, y);
                        pb.line_to(x + w - r, y);
                        pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
                        pb.line_to(x + w, y + h - r);
                        pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
                        pb.line_to(x + r, y + h);
                        pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
                        pb.line_to(x, y + r);
                        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
                        pb.close();
                    } else {
                        pb.move_to(x, y);
                        pb.line_to(x + w, y);
                        pb.line_to(x + w, y + h);
                        pb.line_to(x, y + h);
                        pb.close();
                    }
                    let Some(path) = pb.finish() else { continue };
                    sf.set_fill(fl.map(|(c, a)| fill(c, a)));
                    sf.set_stroke(stroke.map(|(c, wd)| Stroke {
                        paint: rgb::Color::new(c.0, c.1, c.2).into(), width: wd as f32, ..Default::default() }));
                    sf.draw_path(&path);
                }
                Op::Poly { pts, style } => {
                    let mut pb = PathBuilder::new();
                    let mut started = false;
                    for &(px, py) in pts {
                        if !px.is_finite() || !py.is_finite() { started = false; continue; }
                        if started { pb.line_to(px as f32, py as f32); } else { pb.move_to(px as f32, py as f32); started = true; }
                    }
                    let Some(path) = pb.finish() else { continue };
                    sf.set_fill(None);
                    sf.set_stroke(Some(Stroke {
                        paint: rgb::Color::new(style.color.0, style.color.1, style.color.2).into(),
                        width: style.width as f32,
                        opacity: NormalizedF32::new(style.alpha.clamp(0.0, 1.0) as f32).unwrap(),
                        line_cap: if style.round { LineCap::Round } else { LineCap::Butt },
                        line_join: if style.round { krilla::paint::LineJoin::Round } else { krilla::paint::LineJoin::Miter },
                        dash: style.dash.clone().map(|array| StrokeDash { array, offset: 0.0 }),
                        ..Default::default()
                    }));
                    sf.draw_path(&path);
                }
                Op::Circle { x, y, r, color, alpha } => {
                    let (x, y, r) = (*x as f32, *y as f32, *r as f32);
                    let k = 0.552_284_8 * r;
                    let mut pb = PathBuilder::new();
                    pb.move_to(x + r, y);
                    pb.cubic_to(x + r, y + k, x + k, y + r, x, y + r);
                    pb.cubic_to(x - k, y + r, x - r, y + k, x - r, y);
                    pb.cubic_to(x - r, y - k, x - k, y - r, x, y - r);
                    pb.cubic_to(x + k, y - r, x + r, y - k, x + r, y);
                    pb.close();
                    let Some(path) = pb.finish() else { continue };
                    sf.set_stroke(None);
                    sf.set_fill(Some(fill(*color, *alpha)));
                    sf.draw_path(&path);
                }
                Op::Triangle { x, y, r, color } => {
                    let (x, y, r) = (*x as f32, *y as f32, *r as f32);
                    let mut pb = PathBuilder::new();
                    pb.move_to(x, y - r);
                    pb.line_to(x + r * 0.866, y + r * 0.5);
                    pb.line_to(x - r * 0.866, y + r * 0.5);
                    pb.close();
                    let Some(path) = pb.finish() else { continue };
                    sf.set_stroke(None);
                    sf.set_fill(Some(fill(*color, 1.0)));
                    sf.draw_path(&path);
                }
                Op::Text { x, y, size, color, s, rot } => {
                    let mut glyphs = Vec::with_capacity(s.len());
                    for (i, c) in s.char_indices() {
                        let g = f.glyph_index(c).unwrap_or(ttf_parser::GlyphId(0));
                        let adv = f.glyph_hor_advance(g).unwrap_or(0) as f32 / upm;
                        glyphs.push(KrillaGlyph::new(GlyphId::new(g.0 as u32), adv, 0.0, 0.0, 0.0, i..i + c.len_utf8(), None));
                    }
                    sf.set_stroke(None);
                    sf.set_fill(Some(fill(*color, 1.0)));
                    if *rot != 0.0 {
                        sf.push_transform(&Transform::from_rotate_at(-*rot as f32, *x as f32, *y as f32));
                    }
                    sf.draw_glyphs(Point::from_xy(*x as f32, *y as f32), &glyphs, font.clone(), s, *size as f32, false);
                    if *rot != 0.0 { sf.pop(); }
                }
                Op::Clip { x, y, w, h } => {
                    let mut pb = PathBuilder::new();
                    let (x, y, w, h) = (*x as f32, *y as f32, *w as f32, *h as f32);
                    pb.move_to(x, y);
                    pb.line_to(x + w, y);
                    pb.line_to(x + w, y + h);
                    pb.line_to(x, y + h);
                    pb.close();
                    if let Some(path) = pb.finish() { sf.push_clip_path(&path, &Default::default()); }
                }
                Op::Unclip => sf.pop(),
            }
        }
        sf.finish();
        page.finish();
    }
}

pub fn new_font() -> anyhow::Result<Font> {
    Font::new(font_bytes().into(), 0).ok_or_else(|| anyhow::anyhow!("內嵌字型載入失敗"))
}

/// 依顯示寬度斷行（maneuver_report_builder._wrap_display：全形字 1 em、其餘 0.56 em；行首禁則；英數不從中間斷）
pub fn wrap_display(text: &str, width_pt: f64, size: f64) -> String {
    fn cw(c: char) -> f64 { if is_wide(c) { 1.0 } else { 0.56 } }
    let limit = width_pt / size * 0.97;
    let mut out: Vec<String> = Vec::new();
    for para in text.split('\n') {
        let mut line: Vec<char> = Vec::new();
        let mut w = 0.0;
        for ch in para.chars() {
            if w + cw(ch) > limit && !line.is_empty() && !"，。、；：）」』！？".contains(ch) {
                let k = line.iter().rposition(|&c| c == ' ');
                let last = *line.last().unwrap();
                // Python：0 < k > len(line) - 12（k = -1 時不成立）
                let back = match k { Some(k) => k > 0 && (k as isize) > line.len() as isize - 12, None => false };
                if ch.is_ascii() && ch != ' ' && last.is_ascii() && back {
                    let k = k.unwrap();
                    out.push(line[..k].iter().collect());
                    line = line[k + 1..].to_vec();
                } else {
                    out.push(line.iter().collect());
                    line.clear();
                }
                w = line.iter().map(|&c| cw(c)).sum();
            }
            line.push(ch);
            w += cw(ch);
        }
        out.push(line.iter().collect());
    }
    out.join("\n")
}

/// textwrap.wrap(width, break_long_words=True, break_on_hyphens=False)：依字元數斷行（_wrap_cjk_text）
pub fn wrap_chars(text: &str, width: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for para in text.split('\n') {
        if para.trim().is_empty() { lines.push(String::new()); continue; }
        // 以空白分詞，詞過長則硬斷
        let mut cur = String::new();
        let mut cur_n = 0usize;
        for word in para.split_whitespace() {
            let mut wchars: Vec<char> = word.chars().collect();
            loop {
                let need = if cur_n == 0 { wchars.len() } else { cur_n + 1 + wchars.len() };
                if need <= width {
                    if cur_n > 0 { cur.push(' '); cur_n += 1; }
                    cur.extend(wchars.iter());
                    cur_n += wchars.len();
                    break;
                }
                let room = if cur_n == 0 { width } else { width.saturating_sub(cur_n + 1) };
                if room > 0 {
                    if cur_n > 0 { cur.push(' '); }
                    cur.extend(wchars[..room].iter());
                    wchars = wchars[room..].to_vec();
                }
                lines.push(std::mem::take(&mut cur));
                cur_n = 0;
                if wchars.is_empty() { break; }
            }
        }
        if cur_n > 0 { lines.push(cur); }
    }
    lines.join("\n")
}

/// unicodedata.east_asian_width ∈ {W, F}（涵蓋本報表會出現的區段）
pub fn is_wide(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF |
        0xA000..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 |
        0xFFE0..=0xFFE6 | 0x1F300..=0x1F64F | 0x20000..=0x3FFFD)
}
