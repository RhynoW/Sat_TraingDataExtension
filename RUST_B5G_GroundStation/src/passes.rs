//! 過頂預報、單天線排程、天線指向表。
//!
//! - 幾何過頂：仰角 ≥ 0°（20 s 粗掃，二分法細化到 0.1 s）
//! - 可用時段：幾何過頂內「仰角 ≥ 有效遮蔽(方位)」的區段（2 s 掃描＋二分法）。地形可能把一次過頂切成幾段
//! - 損失時間：幾何過頂時長 − 可用時長（作業最低仰角、地形、近場遮蔽合計造成）
//! - 排程：只有一副天線，依追蹤清單順序（越前面越優先）貪婪指派，兩次接觸之間保留轉台回轉時間 SLEW_S
//! - 指向表：每 step 秒的方位、仰角、斜距、斜距變化率與都卜勒頻移
//! - 都卜勒（一階近似，LEO 的二階項在 2 GHz 約 1 Hz，可忽略）：
//!   下行接收頻率 f_rx = f_down·(1 − ṙ/c)，頻移 Δf = −ṙ/c·f_down（接近時為正）；
//!   上行預補償：地面發射 f_tx = f_up / (1 − ṙ/c)，讓衛星收到的正好是 f_up；
//!   頻移變化率 dΔf/dt = −f/c·dṙ/dt（過頂最高點附近最大，接收機鎖相迴路要追得上）

use chrono::{DateTime, Duration, Utc};
use rayon::prelude::*;
use serde::Serialize;

use crate::geo::{Look, Observer, Propagator};
use crate::horizon::EffMask;

const C_KM_S: f64 = 299_792.458;
pub const SLEW_S: f64 = 60.0;

pub struct SatJob {
    pub norad: u32,
    pub name: String,
    pub src: &'static str,
    pub epoch: DateTime<Utc>,
    pub prop: Propagator,
    pub prio: usize,
    pub down_mhz: f64,
    pub up_mhz: f64,
}

/// 下行都卜勒頻移（Hz）
pub fn down_shift_hz(rate_km_s: f64, f_mhz: f64) -> f64 {
    -rate_km_s / C_KM_S * f_mhz * 1e6
}

/// 上行預補償：地面發射頻率相對標稱值的偏移（Hz）
pub fn up_offset_hz(rate_km_s: f64, f_mhz: f64) -> f64 {
    let b = rate_km_s / C_KM_S;
    f_mhz * 1e6 * b / (1.0 - b)
}

#[derive(Debug, Clone, Serialize)]
pub struct Seg {
    pub aos: DateTime<Utc>,
    pub los: DateTime<Utc>,
    pub aos_az: f64,
    pub los_az: f64,
    pub max_el: f64,
    pub dur_s: f64,
    pub scheduled: bool,
    pub conflict: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pass {
    pub norad: u32,
    pub name: String,
    pub src: &'static str,
    pub prio: usize,
    pub geo_aos: DateTime<Utc>,
    pub geo_los: DateTime<Utc>,
    pub tca: DateTime<Utc>,
    pub tca_az: f64,
    pub max_el: f64,
    pub geo_dur_s: f64,
    pub usable_s: f64,
    pub lost_s: f64,
    pub keyhole: bool,
    pub tle_age_d: f64,
    pub down_mhz: f64,
    /// 可用時段內下行都卜勒頻移最大值（kHz，絕對值）
    pub dop_max_khz: f64,
    /// 可用時段內下行頻移變化率最大值（Hz/s，絕對值）
    pub dop_rate_max: f64,
    pub segs: Vec<Seg>,
}

fn at(t0: DateTime<Utc>, s: f64) -> DateTime<Utc> {
    t0 + Duration::milliseconds((s * 1000.0).round() as i64)
}

fn look(p: &Propagator, o: &Observer, t: &DateTime<Utc>) -> Option<Look> {
    let (r, v) = p.ecef(t)?;
    Some(o.look(&r, &v))
}

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// f(s) ≥ 0 與 < 0 的交界（a、b 分在兩側），精度 0.1 s
fn bisect(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let fa = f(a) >= 0.0;
    while b - a > 0.1 {
        let m = 0.5 * (a + b);
        if (f(m) >= 0.0) == fa {
            a = m;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}

fn golden_max(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    const G: f64 = 0.618_033_988_749_895;
    let mut c = b - G * (b - a);
    let mut d = a + G * (b - a);
    let (mut fc, mut fd) = (f(c), f(d));
    while b - a > 0.2 {
        if fc > fd {
            b = d;
            d = c;
            fd = fc;
            c = b - G * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + G * (b - a);
            fd = f(d);
        }
    }
    0.5 * (a + b)
}

pub fn sat_passes(sj: &SatJob, o: &Observer, eff: &EffMask, t0: DateTime<Utc>, span_s: f64, keyhole_el: f64) -> Vec<Pass> {
    let el = |s: f64| look(&sj.prop, o, &at(t0, s)).map(|l| l.el).unwrap_or(-90.0);
    let fm = |s: f64| look(&sj.prop, o, &at(t0, s)).map(|l| l.el - eff.at(l.az)).unwrap_or(-90.0);
    const STEP: f64 = 20.0;
    let n = (span_s / STEP).ceil() as usize;
    let mut out = vec![];
    let mut prev = el(0.0);
    let mut start: Option<f64> = if prev >= 0.0 { Some(0.0) } else { None };
    for i in 1..=n {
        let s = (i as f64 * STEP).min(span_s);
        let cur = el(s);
        if start.is_none() && prev < 0.0 && cur >= 0.0 {
            start = Some(bisect(&el, s - STEP, s));
        }
        let end = if start.is_some() && prev >= 0.0 && cur < 0.0 {
            Some(bisect(&el, s - STEP, s))
        } else if start.is_some() && i == n && cur >= 0.0 {
            Some(span_s)
        } else {
            None
        };
        if let (Some(a), Some(b)) = (start, end) {
            if b - a >= 1.0 {
                out.push(build_pass(sj, o, eff, t0, a, b, &el, &fm, keyhole_el));
            }
            start = None;
        }
        prev = cur;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn build_pass(sj: &SatJob, o: &Observer, _eff: &EffMask, t0: DateTime<Utc>, a: f64, b: f64, el: &dyn Fn(f64) -> f64, fm: &dyn Fn(f64) -> f64, keyhole_el: f64) -> Pass {
    let tca_s = golden_max(el, a, b);
    let tl = look(&sj.prop, o, &at(t0, tca_s));
    let max_el = tl.map(|l| l.el).unwrap_or(0.0);
    // 可用區段
    let mut segs = vec![];
    const ST: f64 = 2.0;
    let mut s = a;
    let mut inside = fm(a) >= 0.0;
    let mut seg_a = if inside { Some(a) } else { None };
    while s < b {
        let s2 = (s + ST).min(b);
        let now_in = fm(s2) >= 0.0;
        if now_in != inside {
            let x = bisect(fm, s, s2);
            if now_in {
                seg_a = Some(x);
            } else if let Some(sa) = seg_a.take() {
                segs.push((sa, x));
            }
            inside = now_in;
        }
        s = s2;
    }
    if let Some(sa) = seg_a {
        segs.push((sa, b));
    }
    let segs: Vec<Seg> = segs
        .into_iter()
        .filter(|(x, y)| y - x >= 1.0)
        .map(|(x, y)| {
            let la = look(&sj.prop, o, &at(t0, x));
            let lb = look(&sj.prop, o, &at(t0, y));
            let m = if tca_s >= x && tca_s <= y { max_el } else { el(x).max(el(y)) };
            Seg {
                aos: at(t0, x),
                los: at(t0, y),
                aos_az: r1(la.map(|l| l.az).unwrap_or(0.0)),
                los_az: r1(lb.map(|l| l.az).unwrap_or(0.0)),
                max_el: r2(m),
                dur_s: r1(y - x),
                scheduled: false,
                conflict: None,
            }
        })
        .collect();
    let usable: f64 = segs.iter().map(|s| s.dur_s).sum();
    // 都卜勒：|ṙ| 在可用區段兩端（仰角最低）最大；|dṙ/dt| 在最高點附近最大
    let rr = |s: f64| look(&sj.prop, o, &at(t0, s)).map(|l| l.rate_km_s).unwrap_or(0.0);
    let acc = |s: f64| (rr(s + 0.5) - rr(s - 0.5)).abs();
    let (mut rmax, mut amax) = (0f64, 0f64);
    for g in &segs {
        let (x, y) = ((g.aos - t0).num_milliseconds() as f64 / 1000.0, (g.los - t0).num_milliseconds() as f64 / 1000.0);
        rmax = rmax.max(rr(x).abs()).max(rr(y).abs());
        let c = tca_s.clamp(x, y);
        amax = amax.max(acc(c)).max(acc(x)).max(acc(y));
    }
    let f = sj.down_mhz * 1e6 / C_KM_S;
    Pass {
        norad: sj.norad,
        name: sj.name.clone(),
        src: sj.src,
        prio: sj.prio,
        geo_aos: at(t0, a),
        geo_los: at(t0, b),
        tca: at(t0, tca_s),
        tca_az: r1(tl.map(|l| l.az).unwrap_or(0.0)),
        max_el: r2(max_el),
        geo_dur_s: r1(b - a),
        usable_s: r1(usable),
        lost_s: r1((b - a) - usable),
        keyhole: max_el >= keyhole_el,
        tle_age_d: r2((at(t0, tca_s) - sj.epoch).num_seconds() as f64 / 86400.0),
        down_mhz: sj.down_mhz,
        dop_max_khz: r2(rmax * f / 1000.0),
        dop_rate_max: r1(amax * f),
        segs,
    }
}

pub fn all_passes(jobs: &[SatJob], o: &Observer, eff: &EffMask, t0: DateTime<Utc>, span_s: f64, keyhole_el: f64) -> Vec<Pass> {
    let mut v: Vec<Pass> = jobs.par_iter().flat_map(|j| sat_passes(j, o, eff, t0, span_s, keyhole_el)).collect();
    v.sort_by_key(|p| p.geo_aos);
    schedule(&mut v);
    v
}

/// 單天線排程：依優先序（prio 小者優先）、同優先序依時間，貪婪指派；與已指派區段需間隔 SLEW_S
pub fn schedule(passes: &mut [Pass]) {
    let mut idx: Vec<(usize, usize)> = vec![];
    for (i, p) in passes.iter().enumerate() {
        for j in 0..p.segs.len() {
            idx.push((i, j));
        }
    }
    idx.sort_by(|a, b| {
        let (pa, pb) = (&passes[a.0], &passes[b.0]);
        pa.prio.cmp(&pb.prio).then(pa.segs[a.1].aos.cmp(&pb.segs[b.1].aos))
    });
    let mut taken: Vec<(DateTime<Utc>, DateTime<Utc>, String)> = vec![];
    for (i, j) in idx {
        let (aos, los) = (passes[i].segs[j].aos, passes[i].segs[j].los);
        let gap = Duration::seconds(SLEW_S as i64);
        let clash = taken.iter().find(|(a, b, _)| aos < *b + gap && los + gap > *a).map(|x| x.2.clone());
        match clash {
            Some(who) => passes[i].segs[j].conflict = Some(who),
            None => {
                passes[i].segs[j].scheduled = true;
                taken.push((aos, los, passes[i].name.clone()));
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TrackRow {
    pub t: DateTime<Utc>,
    pub az: f64,
    pub el: f64,
    pub range_km: f64,
    pub rate_km_s: f64,
    /// 下行都卜勒頻移（Hz）
    pub doppler_hz: f64,
    /// 上行預補償偏移（Hz，地面發射頻率＝標稱上行頻率＋此值）
    pub up_offset_hz: f64,
    /// 下行頻移變化率（Hz/s）
    pub dop_rate_hz_s: f64,
    pub visible: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn track(p: &Propagator, o: &Observer, eff: &EffMask, a: DateTime<Utc>, b: DateTime<Utc>, step_s: f64, down_mhz: f64, up_mhz: f64) -> Vec<TrackRow> {
    let span = (b - a).num_milliseconds() as f64 / 1000.0;
    let n = (span / step_s).floor() as usize;
    (0..=n)
        .filter_map(|i| {
            let t = at(a, (i as f64 * step_s).min(span));
            let l = look(p, o, &t)?;
            // 頻移變化率：前後 0.5 秒的斜距變化率差分
            let lp = look(p, o, &(t + Duration::milliseconds(500)));
            let lm = look(p, o, &(t - Duration::milliseconds(500)));
            let drr = match (lp, lm) {
                (Some(x), Some(y)) => x.rate_km_s - y.rate_km_s,
                _ => 0.0,
            };
            Some(TrackRow {
                t,
                az: (l.az * 1000.0).round() / 1000.0,
                el: (l.el * 1000.0).round() / 1000.0,
                range_km: (l.range_km * 1000.0).round() / 1000.0,
                rate_km_s: (l.rate_km_s * 10000.0).round() / 10000.0,
                doppler_hz: (down_shift_hz(l.rate_km_s, down_mhz) * 10.0).round() / 10.0,
                up_offset_hz: (up_offset_hz(l.rate_km_s, up_mhz) * 10.0).round() / 10.0,
                dop_rate_hz_s: (-drr / C_KM_S * down_mhz * 1e6 * 100.0).round() / 100.0,
                visible: l.el >= eff.at(l.az),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doppler_signs() {
        // 接近（ṙ < 0）時下行頻率升高、上行要往下補償；7 km/s 在 2200 MHz 約 51.4 kHz
        let d = down_shift_hz(-7.0, 2200.0);
        assert!((d - 51_367.0).abs() < 5.0, "{d}");
        let u = up_offset_hz(-7.0, 2050.0);
        assert!(u < 0.0 && (u + 47_865.0).abs() < 5.0, "{u}");
        // 預補償後衛星收到的頻率＝標稱值
        let b = -7.0 / C_KM_S;
        assert!(((2050e6 + u) * (1.0 - b) - 2050e6).abs() < 1e-3);
    }

    #[test]
    fn schedule_priority() {
        let t = Utc::now();
        let seg = |a: i64, b: i64| Seg {
            aos: t + Duration::seconds(a),
            los: t + Duration::seconds(b),
            aos_az: 0.0,
            los_az: 0.0,
            max_el: 30.0,
            dur_s: (b - a) as f64,
            scheduled: false,
            conflict: None,
        };
        let mk = |name: &str, prio: usize, s: Seg| Pass {
            norad: prio as u32,
            name: name.into(),
            src: "manual",
            prio,
            geo_aos: s.aos,
            geo_los: s.los,
            tca: s.aos,
            tca_az: 0.0,
            max_el: 30.0,
            geo_dur_s: s.dur_s,
            usable_s: s.dur_s,
            lost_s: 0.0,
            keyhole: false,
            tle_age_d: 0.0,
            down_mhz: 2200.0,
            dop_max_khz: 0.0,
            dop_rate_max: 0.0,
            segs: vec![s],
        };
        let mut v = vec![mk("LOW", 1, seg(0, 600)), mk("HIGH", 0, seg(300, 900)), mk("LATE", 1, seg(1000, 1200))];
        schedule(&mut v);
        assert!(!v[0].segs[0].scheduled && v[0].segs[0].conflict.as_deref() == Some("HIGH"));
        assert!(v[1].segs[0].scheduled);
        assert!(v[2].segs[0].scheduled, "900+60 ≤ 1000，不衝突");
    }
}
