//! 衛星過頂時間報表：伺服器端產生的單頁 HTML（A4 橫式列印版面），瀏覽器「列印／另存 PDF」即可輸出。
//!
//! 內容：站址與計算條件、各衛星統計、依日期（顯示時區）分組的過頂明細（AOS／TCA／LOS、方位、最大仰角、可用與損失時間、
//! 最大都卜勒與頻移變化率、排程結果、備註）、名詞說明。篩選條件與 /api/passes.csv 相同（api::filter_passes）。

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::api::tz_offset;
use crate::config::Settings;
use crate::horizon::Horizon;
use crate::passes::Pass;

pub struct Ctx<'a> {
    pub settings: &'a Settings,
    pub horizon: Option<&'a Horizon>,
    pub sats: &'a [Value],
    pub passes: &'a [Pass],
    pub t0: DateTime<Utc>,
    pub days: f64,
    pub query: &'a HashMap<String, String>,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn pct_enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// 累計時間：1 h 05 m
fn hm(s: f64) -> String {
    let m = (s / 60.0).round() as i64;
    if m >= 60 {
        format!("{} h {:02} m", m / 60, m % 60)
    } else {
        format!("{m} m")
    }
}

fn dur(s: f64) -> String {
    let s = s.round() as i64;
    if s >= 60 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("0:{s:02}")
    }
}

pub fn render(c: &Ctx) -> String {
    let s = c.settings;
    let off = tz_offset(s.tz_hours);
    let tz = format!("UTC{:+}", s.tz_hours);
    let lt = |t: &DateTime<Utc>, f: &str| t.with_timezone(&off).format(f).to_string();
    let t1 = c.t0 + chrono::Duration::seconds((c.days * 86400.0) as i64);
    let now = Utc::now();

    // 篩選條件說明
    let mut cond = vec![];
    if let Some(v) = c.query.get("sats").filter(|v| !v.is_empty()) {
        cond.push(format!("衛星 NORAD {}", esc(v)));
    }
    if c.query.get("usable").is_some_and(|x| x == "1") {
        cond.push("只列可用過頂".into());
    }
    if c.query.get("sched").is_some_and(|x| x == "1") {
        cond.push("只列排入排程".into());
    }
    if let Some(v) = c.query.get("min_el").and_then(|v| v.parse::<f64>().ok()) {
        cond.push(format!("最大仰角 ≥ {v}°"));
    }
    let cond = if cond.is_empty() { "全部過頂".to_string() } else { cond.join("、") };

    let mask_txt = c
        .horizon
        .map(|h| {
            let m = h.mask.iter().fold(&h.mask[0], |a, b| if b.el > a.el { b } else { a });
            format!(
                "地面海拔 {:.1} m（{}）、天線離地 {} m、天線海拔 {:.1} m；最大地形遮蔽 {:.2}°（方位 {:.0}°，{:.1} km）",
                h.ground_m,
                if h.ground_auto { "DEM" } else { "手動" },
                h.mast_m,
                h.antenna_m,
                m.el,
                m.az,
                m.dist_m / 1000.0
            )
        })
        .unwrap_or_else(|| "地形遮蔽尚未計算".into());
    let obs_txt = if s.obstacles.is_empty() {
        "未設定（尚未實測）".to_string()
    } else {
        s.obstacles.iter().map(|o| format!("{:.0}–{:.0}° ≥ {:.1}°{}", o.az_from, o.az_to, o.el, if o.note.is_empty() { String::new() } else { format!("（{}）", esc(&o.note)) })).collect::<Vec<_>>().join("；")
    };

    // 各衛星統計
    let mut stat_rows = String::new();
    let only: Option<Vec<u32>> = c.query.get("sats").filter(|v| !v.is_empty()).map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect());
    for v in c.sats {
        let n = v["norad"].as_u64().unwrap_or(0) as u32;
        if only.as_ref().is_some_and(|o| !o.contains(&n)) {
            continue;
        }
        let ps: Vec<&Pass> = c.passes.iter().filter(|p| p.norad == n).collect();
        let usable: Vec<&&Pass> = ps.iter().filter(|p| !p.segs.is_empty()).collect();
        let sched = ps.iter().filter(|p| p.segs.iter().any(|g| g.scheduled)).count();
        let tot: f64 = usable.iter().map(|p| p.usable_s).sum::<f64>() + 0.0;
        let sched_s: f64 = ps.iter().flat_map(|p| p.segs.iter()).filter(|g| g.scheduled).map(|g| g.dur_s).sum::<f64>() + 0.0;
        let maxel = ps.iter().map(|p| p.max_el).fold(f64::NAN, f64::max);
        let dmax = usable.iter().map(|p| p.dop_max_khz).fold(f64::NAN, f64::max);
        let (fd, fu) = s.freqs(n);
        let src = v["src"].as_str().unwrap_or("無");
        let age = v["age_d"].as_f64().map(|a| format!("{a:.2} 天")).unwrap_or_else(|| "—".into());
        stat_rows += &format!(
            "<tr><td>{}</td><td>{}</td><td class=c>{}</td><td class=c>{}</td><td class=c>{}</td><td class=c>{}</td><td class=r>{}</td><td class=r>{}</td><td class=r>{:.1}</td><td class=r>{}</td><td class=r>{} / {}</td><td>{}</td><td>{src}（{age}）</td></tr>",
            n,
            esc(v["name"].as_str().unwrap_or("")),
            v["prio"].as_u64().map(|x| x + 1).unwrap_or(0),
            ps.len(),
            usable.len(),
            sched,
            hm(tot),
            hm(sched_s),
            if c.days > 0.0 { tot / 60.0 / c.days } else { 0.0 },
            if maxel.is_finite() { format!("{maxel:.1}°") } else { "—".into() },
            fd,
            fu,
            if dmax.is_finite() { format!("±{dmax:.1} kHz") } else { "—".into() },
        );
    }

    // 明細：依顯示時區日期分組
    let mut by_day: BTreeMap<String, Vec<&Pass>> = BTreeMap::new();
    for p in c.passes {
        let t = p.segs.first().map(|g| g.aos).unwrap_or(p.geo_aos);
        by_day.entry(lt(&t, "%Y-%m-%d（%a）")).or_default().push(p);
    }
    let mut detail = String::new();
    let mut idx = 0;
    for (day, ps) in &by_day {
        let nu = ps.iter().filter(|p| !p.segs.is_empty()).count();
        detail += &format!("<h3>{}　共 {} 次，可用 {} 次</h3>", day.replace("Mon", "週一").replace("Tue", "週二").replace("Wed", "週三").replace("Thu", "週四").replace("Fri", "週五").replace("Sat", "週六").replace("Sun", "週日"), ps.len(), nu);
        detail += "<table class=d><thead><tr><th>#</th><th>衛星</th><th>NORAD</th><th>AOS</th><th>方位</th><th>TCA</th><th>最大仰角</th><th>方位</th><th>LOS</th><th>方位</th><th>可用</th><th>損失</th><th>最大都卜勒</th><th>頻移變化率</th><th>排程</th><th>備註</th></tr></thead><tbody>";
        for p in ps {
            idx += 1;
            let (aos, los, aaz, laz) = match (p.segs.first(), p.segs.last()) {
                (Some(a), Some(b)) => (a.aos, b.los, a.aos_az, b.los_az),
                _ => (p.geo_aos, p.geo_los, f64::NAN, f64::NAN),
            };
            let sch = if p.segs.is_empty() {
                "<span class=na>不可用</span>".to_string()
            } else if p.segs.iter().all(|g| g.scheduled) {
                "<span class=ok>排入</span>".into()
            } else if p.segs.iter().any(|g| g.scheduled) {
                "<span class=warn>部分</span>".into()
            } else {
                format!("<span class=bad>衝突：{}</span>", esc(p.segs.iter().find_map(|g| g.conflict.as_deref()).unwrap_or("")))
            };
            let mut note = vec![];
            if p.keyhole {
                note.push("keyhole".to_string());
            }
            if p.segs.len() > 1 {
                note.push(format!("地形切成 {} 段", p.segs.len()));
            }
            if p.tle_age_d > 3.0 {
                note.push(format!("TLE {:.1} 天", p.tle_age_d));
            }
            if p.segs.is_empty() {
                note.push("全程低於有效遮蔽".into());
            }
            let az = |x: f64| if x.is_finite() { format!("{x:.0}°") } else { "—".into() };
            detail += &format!(
                "<tr><td class=c>{idx}</td><td>{}</td><td>{}</td><td>{}</td><td class=r>{}</td><td>{}</td><td class=r>{:.1}°</td><td class=r>{}</td><td>{}</td><td class=r>{}</td><td class=r>{}</td><td class=r>{}</td><td class=r>{}</td><td class=r>{}</td><td>{sch}</td><td>{}</td></tr>",
                esc(&p.name),
                p.norad,
                lt(&aos, "%H:%M:%S"),
                az(aaz),
                lt(&p.tca, "%H:%M:%S"),
                p.max_el,
                az(p.tca_az),
                lt(&los, "%H:%M:%S"),
                az(laz),
                dur(p.usable_s),
                dur(p.lost_s),
                if p.segs.is_empty() { "—".into() } else { format!("±{:.1} kHz", p.dop_max_khz) },
                if p.segs.is_empty() { "—".into() } else { format!("{:.0} Hz/s", p.dop_rate_max) },
                note.join("；")
            );
        }
        detail += "</tbody></table>";
    }
    if c.passes.is_empty() {
        detail = "<p>此條件下沒有過頂。</p>".into();
    }

    let qs: String = ["date", "start", "days", "sats", "usable", "sched", "min_el"]
        .iter()
        .filter_map(|k| c.query.get(*k).map(|v| format!("{k}={}", pct_enc(v))))
        .collect::<Vec<_>>()
        .join("&");
    let tot_u = c.passes.iter().filter(|p| !p.segs.is_empty()).count();
    let tot_s = c.passes.iter().filter(|p| p.segs.iter().any(|g| g.scheduled)).count();
    let tot_min: f64 = c.passes.iter().flat_map(|p| p.segs.iter()).filter(|g| g.scheduled).map(|g| g.dur_s).sum::<f64>() / 60.0;

    format!(
        r#"<!doctype html><html lang="zh-Hant"><head><meta charset="utf-8"><title>衛星過頂時間報表 {d0}～{d1}</title>
<style>
@page {{ size: A4 landscape; margin: 11mm 10mm; }}
body {{ font-family: "Microsoft JhengHei","Noto Sans TC",sans-serif; font-size: 9pt; color: #1f2328; margin: 0 auto; max-width: 1180px; padding: 10px; }}
h1 {{ font-size: 16pt; margin: 0; color: #0b3d91; }}
.hd {{ display: flex; align-items: center; gap: 3mm; margin: 0 0 2mm; }}
.hd img {{ width: 15mm; height: 15mm; }}
.hd .org {{ font-size: 10pt; color: #7b1d82; font-weight: 600; }}
h2 {{ font-size: 11.5pt; color: #0b3d91; border-bottom: 1.5px solid #0b3d91; margin: 5mm 0 2mm; padding-bottom: .5mm; break-after: avoid; }}
h3 {{ font-size: 10pt; margin: 4mm 0 1mm; break-after: avoid; }}
table {{ border-collapse: collapse; width: 100%; }}
th, td {{ border: 1px solid #c9d1d9; padding: .6mm 1.4mm; white-space: nowrap; }}
th {{ background: #eaf0fb; font-weight: 600; }}
thead {{ display: table-header-group; }}
tr {{ break-inside: avoid; }}
td.r {{ text-align: right; font-variant-numeric: tabular-nums; }} td.c {{ text-align: center; }}
table.kv td:first-child {{ background: #f6f8fa; width: 16%; }} table.kv td {{ white-space: normal; }}
table.d tbody tr:nth-child(even) td {{ background: #fafbfc; }}
.ok {{ color: #1a7f37; font-weight: 600; }} .bad {{ color: #cf222e; }} .warn {{ color: #9a6700; }} .na {{ color: #6e7781; }}
.bar {{ position: sticky; top: 0; background: #fff; padding: 6px 0; border-bottom: 1px solid #d0d7de; margin-bottom: 8px; display: flex; gap: 8px; align-items: center; }}
.bar button, .bar a {{ font: inherit; font-size: 10pt; padding: 4px 12px; border: 1px solid #0b3d91; background: #0b3d91; color: #fff; border-radius: 4px; cursor: pointer; text-decoration: none; }}
.bar a {{ background: #fff; color: #0b3d91; }}
.note {{ font-size: 8.5pt; color: #57606a; }} .note li {{ margin: .4mm 0; }}
.sum {{ font-size: 10pt; margin: 2mm 0; }}
@media print {{ .bar {{ display: none; }} body {{ padding: 0; max-width: none; }} }}
</style></head><body>
<div class="bar"><button onclick="window.print()">列印／存成 PDF</button><a href="/api/passes.csv?{qs}" download>下載 CSV</a><span class="note">提示：列印對話框選「另存為 PDF」、版面「橫向」即可輸出 PDF</span></div>
<div class="hd"><img src="/nthu_seal_256.png" alt="國立清華大學校徽"><img src="/nthu_ise_256.png" alt="清華大學太空工程研究所標誌"><div><div class="org">國立清華大學　太空工程研究所</div><h1>衛星過頂時間報表</h1></div></div>
<table class="kv">
<tr><td>地面站</td><td>{name}（{lat:.5}°N, {lon:.5}°E）</td><td>期間</td><td>{d0} ～ {d1}（{tz}，{days} 天）</td></tr>
<tr><td>天線與地形</td><td colspan="3">{mask}</td></tr>
<tr><td>可用判定</td><td>仰角 ≥ max(作業最低仰角 {minel}°, 地形遮蔽, 近場遮蔽)</td><td>近場遮蔽</td><td>{obs}</td></tr>
<tr><td>篩選條件</td><td>{cond}</td><td>產生時間</td><td>{gen}（{tz}）</td></tr>
</table>
<p class="sum">共 <b>{np}</b> 次過頂，可用 <b>{tot_u}</b> 次，排入單天線排程 <b>{tot_s}</b> 次，排程通聯時間合計 <b>{tot_min:.0}</b> 分鐘。</p>
<h2>一、各衛星統計</h2>
<table class="d"><thead><tr><th>NORAD</th><th>衛星</th><th>優先序</th><th>過頂</th><th>可用</th><th>排入</th><th>可用時間</th><th>排程時間</th><th>每日可用(分)</th><th>最高仰角</th><th>下行／上行 MHz</th><th>最大都卜勒</th><th>TLE 來源（曆元齡）</th></tr></thead><tbody>{stat_rows}</tbody></table>
<h2>二、過頂明細（時間為 {tz}；AOS／LOS 為扣除遮蔽後的可用起訖）</h2>
{detail}
<h2>三、說明</h2>
<ul class="note">
<li>AOS／LOS：仰角高於有效遮蔽的起訖時刻；TCA：最大仰角時刻。「損失」＝幾何過頂（仰角 ≥ 0°）時長 − 可用時長。</li>
<li>排程：單一天線，依追蹤清單順序（越前面越優先）指派，兩次接觸間保留 60 秒轉台回轉；「衝突」表示與優先序較高的衛星重疊。</li>
<li>都卜勒：下行接收頻率 = f<sub>down</sub>×(1−ṙ/c)，接近時為正；頻移變化率在最大仰角附近最大，接收機鎖相需能追上。上行預補償見天線指向表 CSV。</li>
<li>keyhole：最大仰角 ≥ {kh}°，方位-仰角座架接近天頂時方位轉速過快。TLE 齡超過 3 天者在備註標示，時間誤差可能達數秒至數十秒。</li>
<li>軌道：SGP4（TLE）；地形：內政部 20 m DTM＋Copernicus GLO-30，k=4/3 大氣折射。本報表由 B5G 地面站監控程式 v{ver} 產生。</li>
</ul>
</body></html>"#,
        d0 = lt(&c.t0, "%Y-%m-%d %H:%M"),
        d1 = lt(&t1, "%Y-%m-%d %H:%M"),
        name = esc(&s.station.name),
        lat = s.station.lat,
        lon = s.station.lon,
        days = (c.days * 100.0).round() / 100.0,
        mask = mask_txt,
        minel = s.min_el,
        obs = obs_txt,
        gen = lt(&now, "%Y-%m-%d %H:%M:%S"),
        np = c.passes.len(),
        kh = s.keyhole_el,
        ver = env!("CARGO_PKG_VERSION"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(dur(125.4), "2:05");
        assert_eq!(dur(9.0), "0:09");
        assert_eq!(pct_enc("2026-12-14T00:00:00+08:00"), "2026-12-14T00%3A00%3A00%2B08%3A00");
        assert_eq!(esc("<a&b>"), "&lt;a&amp;b&gt;");
    }
}
