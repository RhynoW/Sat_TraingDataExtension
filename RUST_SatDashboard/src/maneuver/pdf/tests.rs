use super::*;
use crate::maneuver::drag::SpaceWeather;
use crate::maneuver::golden::{dir, load_case};
use crate::maneuver::l3::{fusion_model, ml_model};
use crate::maneuver::report::{build_report, Context};
use crate::maneuver::rules::Params;
use crate::maneuver::tle::test_util::*;

fn report_for(id: u32) -> Report {
    let f107 = f107_ref();
    let sw = SpaceWeather::from_csv(&std::fs::read_to_string(dir().join("ref/space_weather_ap.csv")).unwrap());
    let (fm, thr) = fusion_model().unwrap();
    let (mm, mthr) = ml_model().unwrap();
    let ctx = Context { f107: &f107, sw: &sw, fusion: Some((&fm, thr)), ml: Some((&mm, mthr)), params: Params::default() };
    let c = load_case(id);
    let (d0, d1) = dates(&c);
    let rows = rows_from(&c["input"]["tle_window"]);
    let name = c["report"]["name"].as_str().map(String::from);
    build_report(id, name, &rows, d0, d1, &ctx).unwrap()
}

/// 事件＋機動段（58573）、GEO 位置保持（44910）、無事件＋低置信（25544）、Starlink 融合（53667）
const CASES: [u32; 4] = [58573, 44910, 25544, 53667];

#[test]
fn pdf_renders_f1_f2() {
    for id in [58573u32, 25544] {
        let r = report_for(id);
        for fmt in ["F1", "F2"] {
            let pdf = render_pdf(&r, fmt, Some("https://example.org/maneuver?norad=1"), "2026-12-28T00:00:00Z", "testpv01").unwrap();
            assert!(pdf.starts_with(b"%PDF-"), "{id} {fmt}");
            let n_pages = pdf.windows(10).filter(|w| w == b"/Type /Page" || w.starts_with(b"/Type/Page")).count();
            assert!(pdf.len() > 20_000, "{id} {fmt}：{} bytes", pdf.len());
            eprintln!("{id} {fmt}：{} KB，頁物件 {n_pages}", pdf.len() / 1024);
        }
    }
}

/// 對照用：MANEUVER_PDF_OUT=<目錄> cargo test --release pdf_export -- --ignored
#[test]
#[ignore]
fn pdf_export() {
    let out = std::env::var("MANEUVER_PDF_OUT").expect("設定 MANEUVER_PDF_OUT");
    for id in CASES {
        let r = report_for(id);
        for fmt in ["F1", "F2"] {
            let t = std::time::Instant::now();
            let pdf = render_pdf(&r, fmt, Some(&format!("https://example.org/maneuver?norad={id}&report={fmt}")),
                                 "2026-12-28T00:00:00Z", "testpv01").unwrap();
            let p = std::path::Path::new(&out).join(format!("rs_{id}_{fmt}.pdf"));
            std::fs::write(&p, &pdf).unwrap();
            eprintln!("{} {} KB {:?}", p.display(), pdf.len() / 1024, t.elapsed());
        }
    }
}
