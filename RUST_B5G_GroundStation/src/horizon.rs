//! 地形遮蔽角（地平線輪廓）。
//!
//! 每 1° 方位一格，每格用 4 條子射線（±0.125°、±0.375°）取最大值，避免窄山峰落在格與格之間被漏掉。
//! 射線取樣：5 km 內每 20 m、30 km 內每 40 m、150 km 內每 100 m。
//! 遮蔽角 = atan((h − h0 − d²/(2kR)) / d)，k = 4/3（標準大氣折射等效地球半徑），h0 = 地面海拔 + 天線離地高度。
//! 有效遮蔽 = max(作業最低仰角, 地形遮蔽, 近場遮蔽)。

use rayon::prelude::*;
use serde::Serialize;

use crate::config::{Obstacle, Settings};
use crate::dem::{Dem, Src};
use crate::geo;

const R_EARTH: f64 = 6371008.8;
pub const K_REFR: f64 = 4.0 / 3.0;
pub const MAX_D: f64 = 150_000.0;

#[derive(Debug, Clone, Serialize)]
pub struct MaskPt {
    pub az: f64,
    pub el: f64,
    pub dist_m: f64,
    pub h_m: f64,
    pub src: Src,
}

#[derive(Debug, Clone, Serialize)]
pub struct Horizon {
    pub lat: f64,
    pub lon: f64,
    pub ground_m: f64,
    pub ground_src: Src,
    pub ground_auto: bool,
    pub mast_m: f64,
    pub antenna_m: f64,
    pub mask: Vec<MaskPt>,
    /// 各資料來源佔取樣比例（%）
    pub share: serde_json::Value,
    pub computed_at: String,
    pub secs: f64,
}

fn dists() -> Vec<f64> {
    let mut v = vec![];
    let mut d = 20.0;
    while d <= MAX_D {
        v.push(d);
        d += if d < 5_000.0 {
            20.0
        } else if d < 30_000.0 {
            40.0
        } else {
            100.0
        };
    }
    v
}

pub fn compute(dem: &Dem, s: &Settings) -> Horizon {
    let t0 = std::time::Instant::now();
    let st = &s.station;
    let (g_dem, g_src) = dem.elev(st.lat, st.lon);
    let ground = st.ground_m.unwrap_or(g_dem);
    let h0 = ground + st.mast_m;
    let ds = dists();
    let res: Vec<(MaskPt, [usize; 3])> = (0..360)
        .into_par_iter()
        .map(|k| {
            let mut best = MaskPt { az: k as f64, el: -90.0, dist_m: 0.0, h_m: 0.0, src: Src::Sea };
            let mut cnt = [0usize; 3];
            for off in [-0.375, -0.125, 0.125, 0.375] {
                let az = (k as f64 + off).rem_euclid(360.0);
                for &d in &ds {
                    let (la, lo) = geo::destination(st.lat, st.lon, az, d);
                    let (h, src) = dem.elev(la, lo);
                    cnt[match src {
                        Src::Moi => 0,
                        Src::Cop => 1,
                        Src::Sea => 2,
                    }] += 1;
                    let ang = ((h - h0 - d * d / (2.0 * K_REFR * R_EARTH)) / d).atan().to_degrees();
                    if ang > best.el {
                        best = MaskPt { az: k as f64, el: ang, dist_m: d, h_m: h, src };
                    }
                }
            }
            best.el = (best.el * 1000.0).round() / 1000.0;
            best.h_m = (best.h_m * 10.0).round() / 10.0;
            (best, cnt)
        })
        .collect();
    let mut tot = [0usize; 3];
    for (_, c) in &res {
        for i in 0..3 {
            tot[i] += c[i];
        }
    }
    let n = (tot[0] + tot[1] + tot[2]).max(1) as f64;
    let pct = |x: usize| (x as f64 / n * 1000.0).round() / 10.0;
    Horizon {
        lat: st.lat,
        lon: st.lon,
        ground_m: (ground * 10.0).round() / 10.0,
        ground_src: g_src,
        ground_auto: st.ground_m.is_none(),
        mast_m: st.mast_m,
        antenna_m: (h0 * 10.0).round() / 10.0,
        mask: res.into_iter().map(|x| x.0).collect(),
        share: serde_json::json!({"moi": pct(tot[0]), "cop": pct(tot[1]), "sea": pct(tot[2])}),
        computed_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        secs: t0.elapsed().as_secs_f64(),
    }
}

fn in_range(az: f64, a: f64, b: f64) -> bool {
    let (az, a, b) = (az.rem_euclid(360.0), a.rem_euclid(360.0), b.rem_euclid(360.0));
    if a <= b {
        az >= a && az <= b
    } else {
        az >= a || az <= b
    }
}

/// 有效遮蔽查表（360 格，畫面與過頂計算共用）
#[derive(Debug, Clone, Serialize)]
pub struct EffMask {
    pub el: Vec<f64>,
}

impl EffMask {
    pub fn build(h: Option<&Horizon>, s: &Settings) -> Self {
        let el = (0..360)
            .map(|k| {
                let az = k as f64;
                let mut e = s.min_el;
                if s.use_terrain {
                    if let Some(h) = h {
                        e = e.max(h.mask[k].el);
                    }
                }
                for o in &s.obstacles {
                    if in_range(az, o.az_from, o.az_to) {
                        e = e.max(o.el);
                    }
                }
                e
            })
            .collect();
        EffMask { el }
    }

    /// 方位 az 的有效遮蔽仰角（取所在 1° 格）
    pub fn at(&self, az: f64) -> f64 {
        self.el[(az.round() as i64).rem_euclid(360) as usize]
    }

    /// 只有地形＋近場（不含作業最低仰角）的遮蔽：用來計算「地形造成的損失」
    pub fn terrain_only(h: Option<&Horizon>, obstacles: &[Obstacle]) -> Self {
        let el = (0..360)
            .map(|k| {
                let mut e = h.map(|h| h.mask[k].el).unwrap_or(0.0).max(0.0);
                for o in obstacles {
                    if in_range(k as f64, o.az_from, o.az_to) {
                        e = e.max(o.el);
                    }
                }
                e
            })
            .collect();
        EffMask { el }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_range() {
        assert!(in_range(355.0, 350.0, 10.0));
        assert!(in_range(5.0, 350.0, 10.0));
        assert!(!in_range(20.0, 350.0, 10.0));
        assert!(in_range(100.0, 90.0, 120.0));
    }
}
