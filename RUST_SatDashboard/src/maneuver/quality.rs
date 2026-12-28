//! ⑥ 資料品質稽核（quality_flag：good／suspect／rejected）。對照 data_quality_audit.py
//! 的 audit_tles／summarize（Python 2026-12-28 起依 epoch 穩定排序）。
//! 比對基準：testdata/maneuver/tools/quality.json。

use super::tle::Tle;

pub const RE: f64 = 6378.137;
/// TLE 間隔 > 此 → suspect（同 app TLE_GAP_SUPPRESS_H）
pub const GAP_SUSPECT_H: f64 = 48.0;
/// 單步傾角變化（度）> 此 → suspect
pub const DI_STEP_SUSPECT: f64 = 3.0;
/// |B*| > 此 → suspect
pub const BSTAR_ABS_SUSPECT: f64 = 1.0;
/// sma 上限（km）
pub const SMA_MAX: f64 = 500_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Good,
    Suspect,
    Rejected,
}

impl Flag {
    pub fn as_str(self) -> &'static str {
        match self { Flag::Good => "good", Flag::Suspect => "suspect", Flag::Rejected => "rejected" }
    }
}

/// 稽核後一筆（去除 ≤60 s 重複後保留者）
#[derive(Debug, Clone)]
pub struct AuditedTle {
    pub tle: Tle,
    pub flag: Flag,
    /// 分號分隔，如 "gap=144h;bstar=2.5"
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct Audit {
    pub rows: Vec<AuditedTle>,
    /// 與前一筆相距 < 60 s 而捨棄的筆數
    pub n_dup: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QualitySummary {
    pub n: usize,
    pub good: usize,
    pub suspect: usize,
    pub rejected: usize,
    pub n_dup: usize,
    /// round(good/n, 4)；n=0 時 0.0
    pub frac_good: f64,
    /// 前 3 名原因（"=" 前的鍵）與次數；同次數依首次出現順序
    pub top_reason: Vec<(String, usize)>,
}

/// TLE 行檢查碼：各字元數字加總（'-'=1）mod 10 == 第 69 字元。無行或長度 < 69 → 視為通過。
pub fn tle_checksum_ok(line: Option<&str>) -> bool {
    let Some(line) = line else { return true };
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 69 {
        return true;
    }
    let mut s: u32 = 0;
    for &ch in &chars[..68] {
        if let Some(d) = ch.to_digit(10) {
            s += d;
        } else if ch == '-' {
            s += 1;
        }
    }
    match chars[68].to_digit(10) {
        Some(d) => s % 10 == d,
        None => false,
    }
}

/// Python f"{x:.2g}"
pub fn fmt_g2(x: f64) -> String {
    if x.is_nan() { return "nan".into(); }
    if x.is_infinite() { return if x > 0.0 { "inf".into() } else { "-inf".into() }; }
    if x == 0.0 { return if x.is_sign_negative() { "-0".into() } else { "0".into() }; }
    // 先以 2 位有效數字取得十進位指數（含進位後的指數）
    let e_str = format!("{x:.1e}");
    let (mant, exp) = e_str.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    if !(-4..2).contains(&exp) {
        let m = mant.trim_end_matches('0').trim_end_matches('.');
        format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        let prec = (1 - exp) as usize;
        let s = format!("{x:.prec$}");
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
    }
}

/// pandas（微秒解析度）Timedelta.total_seconds()：微秒整數 / 1e6
pub fn total_seconds(dns: i64) -> f64 {
    dns.div_euclid(1000) as f64 / 1e6
}

/// audit_tles：依 epoch 穩定排序 → 去除與前一筆相距 < 60 s 者 → 逐筆分級。
/// `has_lines`：輸入表是否含 line1/line2 欄（無欄時不做檢查碼）。
pub fn audit_tles(rows: &[Tle], has_lines: bool) -> Audit {
    let mut v: Vec<&Tle> = rows.iter().collect();
    v.sort_by_key(|t| t.epoch_ns); // 穩定排序，同 Python kind="stable"
    let mut kept: Vec<&Tle> = Vec::with_capacity(v.len());
    let mut n_dup = 0;
    for (i, t) in v.iter().enumerate() {
        if i == 0 || total_seconds(t.epoch_ns - v[i - 1].epoch_ns) >= 60.0 {
            kept.push(t);
        } else {
            n_dup += 1;
        }
    }
    let n = kept.len();
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let t = kept[k];
        let (a, e, inc, b) = (t.sma_km, t.ecc, t.inc_deg, t.bstar);
        let mut rs: Vec<(Flag, String)> = Vec::new();
        if !a.is_finite() || !e.is_finite() || !inc.is_finite() {
            rs.push((Flag::Rejected, "nan_field".into()));
        }
        if e.is_finite() && (e < 0.0 || e >= 1.0) {
            rs.push((Flag::Rejected, format!("ecc={e:.4}")));
        }
        if a.is_finite() && (a <= RE || a > SMA_MAX) {
            rs.push((Flag::Rejected, format!("sma={a:.0}")));
        }
        if inc.is_finite() && (inc < 0.0 || inc > 180.0) {
            rs.push((Flag::Rejected, format!("inc={inc:.2}")));
        }
        if has_lines && (!tle_checksum_ok(t.line1.as_deref()) || !tle_checksum_ok(t.line2.as_deref())) {
            rs.push((Flag::Rejected, "checksum".into()));
        }
        if k > 0 {
            let dt_h = total_seconds(t.epoch_ns - kept[k - 1].epoch_ns) / 3600.0;
            if dt_h.is_finite() && dt_h > GAP_SUSPECT_H {
                rs.push((Flag::Suspect, format!("gap={dt_h:.0}h")));
            }
            let di = (inc - kept[k - 1].inc_deg).abs();
            if di > DI_STEP_SUSPECT {
                rs.push((Flag::Suspect, format!("di={di:.2}deg")));
            }
        }
        if b.is_finite() && b.abs() > BSTAR_ABS_SUSPECT {
            rs.push((Flag::Suspect, format!("bstar={}", fmt_g2(b))));
        }
        let flag = if rs.iter().any(|(f, _)| *f == Flag::Rejected) {
            Flag::Rejected
        } else if rs.iter().any(|(f, _)| *f == Flag::Suspect) {
            Flag::Suspect
        } else {
            Flag::Good
        };
        let reason = rs.iter().map(|(_, r)| r.as_str()).collect::<Vec<_>>().join(";");
        out.push(AuditedTle { tle: t.clone(), flag, reason });
    }
    Audit { rows: out, n_dup }
}

/// summarize：各級筆數、good 比例（Python round 4 位）、前 3 名原因。
pub fn summarize(a: &Audit) -> QualitySummary {
    summarize_rows(&a.rows, a.n_dup)
}

pub fn summarize_rows(rows: &[AuditedTle], n_dup: usize) -> QualitySummary {
    let n = rows.len();
    let cnt = |f: Flag| rows.iter().filter(|r| r.flag == f).count();
    let good = cnt(Flag::Good);
    let mut keys: Vec<(String, usize)> = Vec::new();
    for r in rows {
        for part in r.reason.split(';').filter(|p| !p.is_empty()) {
            let k = part.split('=').next().unwrap_or("");
            match keys.iter_mut().find(|(kk, _)| kk == k) {
                Some(e) => e.1 += 1,
                None => keys.push((k.to_string(), 1)),
            }
        }
    }
    keys.sort_by(|x, y| y.1.cmp(&x.1)); // 穩定：同次數保留首次出現順序（pandas value_counts）
    keys.truncate(3);
    QualitySummary {
        n, good, suspect: cnt(Flag::Suspect), rejected: cnt(Flag::Rejected), n_dup,
        frac_good: if n > 0 { super::features::py_round(good as f64 / n as f64, 4) } else { 0.0 },
        top_reason: keys,
    }
}

#[cfg(test)]
pub mod test_util {
    use super::*;
    use crate::maneuver::golden::{f64s, i64s};
    use serde_json::Value;

    pub fn golden(name: &str) -> Value {
        let p = crate::maneuver::golden::dir().join("tools").join(format!("{name}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
    }

    pub fn strs(v: &Value) -> Vec<Option<String>> {
        v.as_array().map(|a| a.iter().map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
    }

    /// {"epoch_ns": [...], "sma_km": [...], ...} → Vec<Tle>（缺欄為 NaN／None）
    pub fn tles_from(c: &Value) -> Vec<Tle> {
        let ep = i64s(&c["epoch_ns"]);
        let n = ep.len();
        let g = |k: &str| { let v = f64s(&c[k]); if v.is_empty() { vec![f64::NAN; n] } else { v } };
        let (a, i, e, r, b) = (g("sma_km"), g("inclination_deg"), g("eccentricity"), g("raan_deg"), g("bstar"));
        let (l1, l2) = (strs(&c["line1"]), strs(&c["line2"]));
        (0..n).map(|k| Tle {
            epoch_ns: ep[k], sma_km: a[k], inc_deg: i[k], ecc: e[k], raan_deg: r[k], argp_deg: f64::NAN,
            ma_deg: f64::NAN, mean_motion: f64::NAN, bstar: b[k],
            line1: l1.get(k).cloned().flatten(), line2: l2.get(k).cloned().flatten(),
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::*;
    use super::*;
    use crate::maneuver::golden::{f64s, i64s};

    #[test]
    fn g2_format() {
        for (x, s) in [(2.5, "2.5"), (-150.0, "-1.5e+02"), (1.04999, "1"), (123456.0, "1.2e+05"), (99.6, "1e+02"),
                       (9.96, "10"), (0.00012345, "0.00012"), (1.2e-5, "1.2e-05"), (-1.25, "-1.2"), (1.35, "1.4")] {
            assert_eq!(fmt_g2(x), s, "{x}");
        }
    }

    #[test]
    fn audit_matches_python() {
        let g = golden("quality");
        let mut n_rows = 0;
        for c in g["cases"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            let rows = tles_from(&c["input"]);
            let au = audit_tles(&rows, c["has_lines"].as_bool().unwrap());
            let o = &c["output"];
            assert_eq!(au.rows.iter().map(|r| r.tle.epoch_ns).collect::<Vec<_>>(), i64s(&o["epoch_ns"]), "{name} epoch");
            let sma: Vec<f64> = au.rows.iter().map(|r| r.tle.sma_km).collect();
            assert_eq!(crate::maneuver::golden::max_abs_diff(&sma, &f64s(&o["sma_km"])), 0.0, "{name} 同 epoch 保留列");
            for (k, r) in au.rows.iter().enumerate() {
                assert_eq!(r.flag.as_str(), o["flag"][k].as_str().unwrap(), "{name} #{k}");
                assert_eq!(r.reason, o["reason"][k].as_str().unwrap(), "{name} #{k}");
            }
            let s = summarize(&au);
            let w = &c["summary"];
            assert_eq!((s.n, s.good, s.suspect, s.rejected, s.n_dup),
                       (w["n"].as_u64().unwrap() as usize, w["good"].as_u64().unwrap() as usize,
                        w["suspect"].as_u64().unwrap() as usize, w["rejected"].as_u64().unwrap() as usize,
                        w["n_dup"].as_u64().unwrap() as usize), "{name}");
            assert_eq!(s.frac_good, w["frac_good"].as_f64().unwrap(), "{name} frac_good");
            let top: Vec<(String, usize)> = w["top_reason"].as_array().unwrap().iter()
                .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_u64().unwrap() as usize)).collect();
            assert_eq!(s.top_reason, top, "{name} top_reason");
            n_rows += au.rows.len();
        }
        eprintln!("資料品質稽核：{n_rows} 筆旗標與原因逐字相同");
    }
}
