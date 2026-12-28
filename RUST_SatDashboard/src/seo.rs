//! 搜尋引擎最佳化（SEO）：/robots.txt、/sitemap.xml，與每頁注入的 meta／Open Graph／JSON-LD。
//!
//! 與網路版 scenario04/api/seo.py 同一套內容：中介層對 text/html 回應在 </head> 前插入 SEO 區塊
//! （頁面已有 meta description 者略過），各模板不必逐一修改。不輸出 HTML canonical。
//! 單機版通常跑在 127.0.0.1，搜尋引擎爬不到；部署在公開主機時才有作用。
//!
//! 搜尋引擎驗證（選用，環境變數）：
//!   GOOGLE_SITE_VERIFICATION   Google Search Console「HTML 標記」的 content 值
//!   BING_SITE_VERIFICATION     Bing Webmaster msvalidate.01 的 content 值

use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use serde_json::{json, Value};

use crate::state::AppState;

const SITE_NAME: &str = "ATRDC SatDashboard 太空態勢儀表板";
const DEFAULT_DESC: &str = "免費線上太空態勢感知（SSA）儀表板：3D 地球即時顯示全目錄衛星位置（SGP4）、\
衛星接近與碰撞機率、過頂預報、單顆衛星追蹤、Starlink 台灣服務分析、\
StoryMap 太空事件案例與碎片連鎖模擬。";
const KEYWORDS: &str = "太空態勢感知, SSA, SDA, 衛星追蹤, 衛星即時位置, TLE, SGP4, 衛星過頂預報, \
衛星碰撞, 接近分析, Starlink, 低軌衛星, 太空碎片, 凱斯勒效應, CesiumJS, 台灣";
const OG_IMAGE: &str = "static/img/og_cover.jpg";
const STORY_DESC: &str = "以 3D 地球敘事呈現太空事件：導航與通訊星系、軌道機動、衛星解體、軍用偵察衛星、發射紀錄等案例。";
/// Google Search Console「HTML 檔案」驗證檔（與網路版同一個 token）
const GOOGLE_FILE: &str = "/google0c97d983b6e0d700.html";

/// 路徑 → (og:title, 描述)；與網路版 PAGES 同步（/games、/mission、/offline 為單機版路徑）
const PAGES: &[(&str, &str, &str)] = &[
    ("/", "太空態勢儀表板 — 3D 衛星即時位置與接近分析", DEFAULT_DESC),
    ("/tracker", "衛星追蹤 — 單顆衛星 3D 即時追蹤與過境倒數",
     "輸入衛星名稱或 NORAD 編號，3D 地球即時追蹤單顆衛星：軌道根數、地面軌跡、觀測站仰角、未來 24 小時過境與地影事件、附近接近目標。"),
    ("/track", "衛星地面軌跡 — 單顆衛星 2D 即時位置", "單顆衛星 2D 地面軌跡與即時位置、高度、速度，瀏覽器端 SGP4 計算。"),
    ("/forecast", "衛星過頂預報 — 多地點、最長 62 天",
     "多中心點衛星過頂預報：仰角門檻、可偵照判定、日照與日出日落，並以歷史 TLE 估算預報誤差，可匯出 CSV。"),
    ("/starlink", "Starlink 台灣服務能力分析",
     "Starlink 在台灣上空的幾何可用性、RTT 下限估算、天空密度、遮蔽模擬、顆數普查、V3 佈署與離軌名單。"),
    ("/story", "StoryMap 太空事件案例", STORY_DESC),
    ("/rpo", "RPO 相對接近 — 兩衛星 3D 接近與碰撞機率", "近距離衛星配對的 3D 相對運動、3σ 誤差橢球與碰撞機率（Pc），可切換衛星視角。"),
    ("/rpo/cases", "RPO 案例總覽 — 衛星近距離接近事件", "衛星近距離接近（RPO）案例總覽：相對距離、碰撞機率與 3D 重播。"),
    ("/games", "碎片連鎖 — 太空碎片與凱斯勒效應模擬遊戲",
     "以 NASA 標準解體模型與蒙地卡羅模擬衛星解體與凱斯勒連鎖，體驗太空碎片緩解決策。中／英／日。"),
    ("/lab", "會合與機動實驗室 — Conjunction & Maneuver Lab", "衛星會合篩選、碰撞機率與避撞機動的互動實驗室。"),
    ("/orbit", "衛星軌道要素歷史 — 半長軸、傾角、升交點", "單顆衛星軌道要素（SMA、傾角、RAAN、近地點幅角）歷史圖，觀察軌道機動與衰減。"),
    ("/orbit-tuner", "軌道六參數調整器 — Orbit Tuner", "互動調整古典軌道六要素（a、e、i、Ω、ω、ν），即時在 3D 地球繪出軌道並產生 STK 指令。"),
    ("/taipei", "台北上空衛星覆蓋分析", "各類衛星通過台北上空的時間軸、仰角分布與地面站覆蓋。"),
    ("/cable", "全球海纜態勢 — 台灣海纜與斷纜事件地圖", "全球海底電纜互動地圖，標示台灣海纜與斷纜事件。"),
    ("/satadmin", "衛星管理 — 名稱查詢、OBJECT A/B/C 命名推論", "依 NORAD 編號或名稱查詢衛星、OBJECT A/B/C 命名推論、群組管理與 SATCAT 每日異動。"),
    ("/obs", "衛星觀測與身分驗證", "觀測紀錄、軌道解與身分主張的交叉驗證：觀測殘差、軌道比對與同次發射物體判讀。"),
    ("/launch", "一箭多星軌道驗證", "同次發射物體依軌道分群、沿軌順序、升軌與衰減偵測，並以 SupGP 星曆比對編號互換。"),
    ("/mission", "任務規劃 — 觀測站與衛星過境排程", "設定觀測站與目標衛星，排出過境與觀測任務。"),
    ("/tasking", "拍攝排程模擬 — 多目標 × Vantor 光學衛星", "多個地面目標的光學衛星拍攝排程：每顆衛星每日名額、雲量、離天底角與價格等級，求最多目標、最低成本的拍攝順序。"),
    ("/orders", "訂單管理 — 拍攝訂單追蹤", "拍攝訂單的建立、狀態追蹤與匯入匯出，可一鍵帶入拍攝排程並回寫預計衛星與時刻。"),
    ("/offline", "離線準備 — 底圖與資料下載", "預先下載底圖與資料，供無網路環境使用。"),
    ("/maneuver", "衛星軌道機動偵測 — 公開 TLE 規則、統計、阻力殘差與 ML 融合",
     "以公開 TLE 偵測衛星軌道機動：P1–P6 高度自適應規則、CUSUM／BOCPD／SSA 統計偵測、NRLMSIS 大氣阻力殘差、機器學習與融合評分器、SupGP 參考事件；可產出 PDF 報告。中／英／日。"),
    ("/maneuver/story", "機動偵測 StoryMap — 40 多個太空態勢感知案例",
     "以真實資料回答衛星機動偵測的技術問題：演算法架構、AI 與非 AI 方法比較、外部標竿驗證、中國衛星與 Starlink 案例，以及 SupGP 參考標籤召回評估。"),
    ("/maneuver/book", "衛星軌道機動偵測專書（線上版）", "衛星軌道機動偵測專書線上閱讀：方法、驗證與案例，中／英／日三語。"),
    ("/manual", "SatDashboard 操作手冊", "ATRDC SatDashboard 太空態勢儀表板完整操作說明，另有可下載的 PDF 版。"),
    ("/game1", "天文觀測夢魘（兒童版）— 衛星越來越多，望遠鏡拍到什麼？",
     "給 12 歲兒童的太空小遊戲：選地點、望遠鏡與衛星數量，拍一張模擬星空照片，看衛星光跡。中／英／日／馬來文。"),
    ("/game2", "衛星相撞（兒童版）— 碎片會飛去哪裡？",
     "給 12 歲兒童的太空小遊戲：選擇誰撞誰、怎麼撞，看碎片數量、速度與 3D 碎片雲。中／英／日／馬來文。"),
    ("/game3", "碎片連鎖（兒童版）— 衛星爆炸會引發連鎖碰撞嗎？",
     "給 12 歲兒童的太空小遊戲：引爆一顆衛星，模擬 10 年內碎片與連鎖碰撞。中／英／日／馬來文。"),
    ("/game4", "百萬顆衛星的未來（兒童版）— 50 年後太空還安全嗎？",
     "給 12 歲兒童的太空小遊戲：當太空交通警察選一個規則，快轉 50 年看碎片變化。中／英／日／馬來文。"),
];

/// sitemap 收錄頁面與相對優先度
const SITEMAP: &[(&str, &str)] = &[
    ("/", "1.0"), ("/tracker", "0.9"), ("/story", "0.9"), ("/forecast", "0.8"), ("/starlink", "0.8"),
    ("/games", "0.8"), ("/game1", "0.7"), ("/game2", "0.7"), ("/game3", "0.7"), ("/game4", "0.7"),
    ("/rpo/cases", "0.7"), ("/rpo", "0.6"), ("/lab", "0.6"), ("/orbit-tuner", "0.6"),
    ("/satadmin", "0.6"), ("/launch", "0.6"), ("/obs", "0.5"), ("/taipei", "0.5"), ("/cable", "0.5"),
    ("/orbit", "0.5"), ("/track", "0.5"), ("/manual", "0.7"),
    ("/maneuver", "0.9"), ("/maneuver/story", "0.8"), ("/maneuver/book", "0.7"),
];

// ── 英文版（多語版 Space：主機名含 i18n，或 SEO_LANG=en）──────────────────────
const SITE_NAME_EN: &str = "ATRDC SatDashboard — Space Situational Awareness";
const DEFAULT_DESC_EN: &str = "Free online space situational awareness (SSA) dashboard: live 3D positions of the full \
satellite catalog (SGP4), conjunction screening and collision probability, satellite pass \
prediction, single-satellite tracker, Starlink coverage over Taiwan, StoryMap case studies \
and a Kessler-syndrome debris simulation. English, Chinese and Japanese.";
const KEYWORDS_EN: &str = "space situational awareness, SSA, SDA, satellite tracker, live satellite map, TLE, SGP4, \
satellite pass prediction, conjunction analysis, collision probability, Starlink, LEO, \
space debris, Kessler syndrome, CesiumJS, Taiwan";
const PAGES_EN: &[(&str, &str, &str)] = &[
    ("/", "SatDashboard — Live 3D Satellite Tracker & Conjunction Analysis", DEFAULT_DESC_EN),
    ("/tracker", "Satellite Tracker — Live 3D Tracking & Pass Countdown",
     "Track any satellite by name or NORAD ID on a 3D globe: orbital elements, ground track, station elevation, passes and eclipse events in the next 24 hours, and nearby objects."),
    ("/track", "Satellite Ground Track — Live 2D Position",
     "2D ground track and live position, altitude and speed of a single satellite, computed in the browser with SGP4."),
    ("/forecast", "Satellite Pass Prediction — Multiple Sites, Up to 62 Days",
     "Satellite pass forecasts for multiple sites: elevation mask, imaging opportunity, sunlight and sunrise/sunset, with forecast error estimated from historical TLEs. CSV export."),
    ("/starlink", "Starlink Coverage Analysis over Taiwan",
     "Starlink geometric availability over Taiwan, RTT lower bound, sky density, obstruction simulation, constellation census, V3 deployment and deorbit list."),
    ("/story", "StoryMap — Space Event Case Studies",
     "3D globe story maps of space events: navigation and communication constellations, orbital maneuvers, satellite breakups, military reconnaissance satellites and launches."),
    ("/rpo", "RPO — 3D Relative Approach & Collision Probability",
     "3D relative motion of close satellite pairs with 3-sigma covariance ellipsoids and collision probability (Pc)."),
    ("/rpo/cases", "RPO Case Studies — Close Approaches between Satellites",
     "Rendezvous and proximity operations (RPO) cases: miss distance, collision probability and 3D replay."),
    ("/games", "Debris Cascade — Space Debris & Kessler Syndrome Game",
     "Simulate satellite breakups (NASA Standard Breakup Model) and Kessler cascades with Monte Carlo, and try debris-mitigation decisions. English, Chinese and Japanese."),
    ("/game1", "Astronomer's Nightmare (Kids) — What Will Telescopes See with More Satellites?",
     "A space mini-game for kids aged 12: pick a place, a telescope and how many satellites, then take a simulated photo of the night sky. English, Chinese, Japanese and Malay."),
    ("/game2", "Satellite Crash (Kids) — Where Does the Debris Go?",
     "A space mini-game for kids aged 12: choose who crashes and how, then see the debris count, crash speed and a 3D debris cloud. English, Chinese, Japanese and Malay."),
    ("/game3", "Debris Chain Reaction (Kids) — Can One Explosion Start a Cascade?",
     "A space mini-game for kids aged 12: blow up a satellite and simulate 10 years of debris and chain-reaction crashes. English, Chinese, Japanese and Malay."),
    ("/game4", "A Million Satellites (Kids) — Will Space Be Safe in 50 Years?",
     "A space mini-game for kids aged 12: be the space traffic police, pick a rule and fast-forward 50 years. English, Chinese, Japanese and Malay."),
    ("/orbit", "Orbital Element History — SMA, Inclination, RAAN",
     "History of a satellite's orbital elements (SMA, inclination, RAAN, argument of perigee) to spot maneuvers and decay."),
    ("/orbit-tuner", "Orbit Tuner — Classical Orbital Elements",
     "Adjust the six classical orbital elements (a, e, i, Ω, ω, ν) and see the orbit on a 3D globe, with STK commands."),
    ("/taipei", "Satellite Coverage over Taipei",
     "Timeline of satellite passes over Taipei by category, elevation distribution and ground-station coverage."),
    ("/cable", "Global Submarine Cables — Taiwan Cables & Outages",
     "Interactive map of submarine cables with Taiwan cable routes and outage events."),
    ("/maneuver", "Satellite Maneuver Detection — Rules, Statistics, Drag Residuals & ML from Public TLEs",
     "Detect satellite orbital maneuvers from public TLE data: altitude-adaptive P1–P6 rules, CUSUM/BOCPD/SSA change-point detection, NRLMSIS drag residuals, machine learning and a fusion scorer, SupGP reference events and PDF reports. English, Chinese and Japanese."),
    ("/maneuver/story", "Maneuver Detection StoryMap — 40+ Space Situational Awareness Case Studies",
     "Technical questions on satellite maneuver detection answered with real data: algorithm architecture, AI vs non-AI methods, external benchmark validation, Chinese satellite and Starlink cases, and SupGP reference-label recall."),
    ("/maneuver/book", "Satellite Maneuver Detection — Online Book", "Read the satellite maneuver detection book online: methods, validation and case studies in English, Chinese and Japanese."),
];
/// 有英文介面的頁面：多語版預設英文介面（window.SITE_LANG_DEFAULT）且輸出英文 meta；其餘頁面介面為中文，meta 維持繁中
/// （/games 是單機版的多分頁遊戲頁，介面只有中文，不列入；網路版的 /game 有中英日）
const EN_UI: &[&str] = &["/", "/starlink", "/rpo", "/rpo/cases", "/game1", "/game2", "/game3", "/game4",
                         "/orbit", "/orbit-tuner", "/taipei", "/cable", "/track", "/tracker", "/forecast",
                         "/maneuver", "/maneuver/story", "/maneuver/book"];
const LANG_SCRIPT: &str = "<script>window.SITE_LANG_DEFAULT='en';</script>";

fn og_locale(lang: &str) -> &'static str {
    match lang { "en" => "en_US", "ja" => "ja_JP", _ => "zh_TW" }
}
fn html_lang(lang: &str) -> &'static str {
    match lang { "en" => "en", "ja" => "ja", _ => "zh-TW" }
}

/// meta 語言：SEO_LANG（zh／en）優先，否則多語版 Space（主機名含 i18n）為英文
fn site_lang(h: &HeaderMap) -> &'static str {
    match std::env::var("SEO_LANG").map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Ok("en") => return "en",
        Ok("zh") => return "zh",
        _ => {}
    }
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if host.to_ascii_lowercase().contains("i18n") { "en" } else { "zh" }
}

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/robots.txt", get(robots_txt))
        .route("/sitemap.xml", get(sitemap_xml))
        .route(GOOGLE_FILE, get(google_file))
}

/// 對外網址根：有 X-Forwarded-Proto 用之，否則本機 http、其他 https
fn base(h: &HeaderMap) -> String {
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("127.0.0.1");
    let name = host.rsplit_once(':').map(|(a, p)| if p.chars().all(|c| c.is_ascii_digit()) { a } else { host }).unwrap_or(host);
    let local = matches!(name, "localhost" | "127.0.0.1" | "[::1]" | "::1");
    let proto = h.get("x-forwarded-proto").and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next()).map(str::trim).filter(|s| !s.is_empty())
        .unwrap_or(if local { "http" } else { "https" });
    format!("{proto}://{host}")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

/// (og:title, 描述, meta 語言)
fn meta_for(st: &AppState, path: &str, lang: &'static str) -> Option<(String, String, &'static str)> {
    if let Some(sid) = path.strip_prefix("/story/") {
        return Some(match crate::story::find(&st.cfg, sid) {
            Some(d) => {
                let title = d["title"].as_str().filter(|s| !s.is_empty()).unwrap_or(sid);
                let desc = d["subtitle"].as_str().filter(|s| !s.is_empty()).unwrap_or(STORY_DESC);
                // 案例內容沒有英文版：沿用案例本身的語言（JSON 的 lang，預設繁中）
                let sl = d["lang"].as_str().unwrap_or("zh").to_ascii_lowercase();
                let slang = match sl.get(..2) { Some("en") => "en", Some("ja") => "ja", _ => "zh" };
                (format!("{title} — StoryMap"), desc.to_string(), slang)
            }
            None => ("StoryMap 太空事件案例".into(), STORY_DESC.into(), "zh"),
        });
    }
    let p = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    let (pages, lang) = if lang == "en" && EN_UI.contains(&p) { (PAGES_EN, "en") } else { (PAGES, "zh") };
    pages.iter().find(|(k, _, _)| *k == p).map(|(_, t, d)| (t.to_string(), d.to_string(), lang))
}

fn block(base: &str, path: &str, title: &str, desc: &str, lang: &str) -> String {
    let en = lang == "en";
    let (site, kw, ddesc) = if en { (SITE_NAME_EN, KEYWORDS_EN, DEFAULT_DESC_EN) } else { (SITE_NAME, KEYWORDS, DEFAULT_DESC) };
    let url = format!("{base}{path}");
    let img = format!("{base}/{OG_IMAGE}");
    let (t, d, img_e) = (esc(title), esc(desc), esc(&img));
    let mut parts = vec![
        format!(r#"<meta name="description" content="{d}">"#),
        format!(r#"<meta name="keywords" content="{}">"#, esc(kw)),
        r#"<meta name="robots" content="index,follow,max-image-preview:large">"#.to_string(),
        r#"<meta property="og:type" content="website">"#.to_string(),
        format!(r#"<meta property="og:site_name" content="{}">"#, esc(site)),
        format!(r#"<meta property="og:title" content="{t}">"#),
        format!(r#"<meta property="og:description" content="{d}">"#),
        format!(r#"<meta property="og:url" content="{}">"#, esc(&url)),
        format!(r#"<meta property="og:image" content="{img_e}">"#),
        r#"<meta property="og:image:width" content="1200"><meta property="og:image:height" content="630">"#.to_string(),
        format!(r#"<meta property="og:locale" content="{}">"#, og_locale(lang)),
    ];
    for l in ["zh", "en", "ja"] {
        if og_locale(l) != og_locale(lang) {
            parts.push(format!(r#"<meta property="og:locale:alternate" content="{}">"#, og_locale(l)));
        }
    }
    parts.extend([
        r#"<meta name="twitter:card" content="summary_large_image">"#.to_string(),
        format!(r#"<meta name="twitter:title" content="{t}">"#),
        format!(r#"<meta name="twitter:description" content="{d}">"#),
        format!(r#"<meta name="twitter:image" content="{img_e}">"#),
    ]);
    for (env, name) in [("GOOGLE_SITE_VERIFICATION", "google-site-verification"), ("BING_SITE_VERIFICATION", "msvalidate.01")] {
        if let Ok(v) = std::env::var(env) {
            let v = v.trim();
            if !v.is_empty() {
                parts.push(format!(r#"<meta name="{name}" content="{}">"#, esc(v)));
            }
        }
    }
    if path == "/" {
        let ld: Value = json!({
            "@context": "https://schema.org", "@type": "WebApplication",
            "name": site, "alternateName": "SatDashboard", "url": format!("{base}/"),
            "description": ddesc, "applicationCategory": "ScientificApplication",
            "operatingSystem": "Windows, Web browser",
            "inLanguage": if en { json!(["en", "zh-TW", "ja"]) } else { json!(["zh-TW", "en", "ja"]) },
            "isAccessibleForFree": true, "image": img,
            "offers": {"@type": "Offer", "price": "0", "priceCurrency": "TWD"},
            "keywords": kw,
        });
        // </ 跳脫，避免字串內容提前結束 <script>
        parts.push(format!(r#"<script type="application/ld+json">{}</script>"#, ld.to_string().replace("</", "<\\/")));
    }
    parts.join("\n") + "\n"
}

/// 在第一個 <head …> 標籤之後插入 s
fn after_head_tag(html: &str, s: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<head") {
        let i = from + i;
        let next = lower.as_bytes().get(i + 5).copied();
        if matches!(next, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')) {
            let j = i + lower[i..].find('>')? + 1;
            return Some(format!("{}{s}{}", &html[..j], &html[j..]));
        }
        from = i + 5;
    }
    None
}

/// 把 <html lang="…"> 換成實際語言
fn set_html_lang(html: &str, lang: &str) -> String {
    let Some(i) = html.find("<html lang=\"") else { return html.to_string() };
    let a = i + "<html lang=\"".len();
    let Some(n) = html[a..].find('"') else { return html.to_string() };
    format!("{}{}{}", &html[..a], html_lang(lang), &html[a + n..])
}

/// 依站台語言與頁面 meta 改寫 HTML：多語版預設英文介面、html lang、<title>、SEO 區塊。沒有變更時回傳 None
fn inject_html(html: &str, base: &str, path: &str, meta: Option<(String, String, &str)>, site: &str) -> Option<String> {
    let mut out = html.to_string();
    if site == "en" && !out.contains(LANG_SCRIPT) {
        // 多語版：沒有語言記錄時預設英文介面（各頁 JS 以 localStorage || SITE_LANG_DEFAULT || 'zh' 決定）
        if let Some(o) = after_head_tag(&out, LANG_SCRIPT) {
            out = o;
        }
    }
    if let Some((_, _, l)) = &meta {
        if *l != "zh" {
            // 模板一律寫 lang="zh-TW"；英文介面頁（或其他語言的案例頁）改成實際語言
            out = set_html_lang(&out, l);
        }
    }
    if let Some((title, desc, lang)) = meta {
        if out.contains("</head>") && !out.contains(r#"name="description""#) {
            if path.starts_with("/story/") || lang == "en" {
                // 案例頁改為案例標題；英文 meta 時 <title> 也換成英文（搜尋結果顯示用）
                if let (Some(a), Some(b)) = (out.find("<title>"), out.find("</title>")) {
                    if a < b {
                        let full = if title.contains("SatDashboard") { title.clone() } else { format!("{title} | SatDashboard") };
                        out.replace_range(a..b + "</title>".len(), &format!("<title>{}</title>", esc(&full)));
                    }
                }
            }
            out = out.replacen("</head>", &(block(base, path, &title, &desc, lang) + "</head>"), 1);
        }
    }
    (out != html).then_some(out)
}

/// 中介層：對頁面 HTML 注入 SEO 區塊（多語版另加英文介面預設與英文 meta）
pub async fn inject(State(st): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let is_get = req.method() == Method::GET;
    let base_url = base(req.headers());
    let site = site_lang(req.headers());
    let resp = next.run(req).await;
    if !is_get || resp.status() != StatusCode::OK || path.starts_with("/api/") || path.starts_with("/static/")
        || path.starts_with("/cesium/") || path.starts_with("/ext/")
    {
        return resp;
    }
    let is_html = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if !is_html {
        return resp;
    }
    let meta = meta_for(&st, &path, site);
    if meta.is_none() && site != "en" {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let bytes = match axum::body::to_bytes(body, 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "回應讀取失敗").into_response(),
    };
    let html = String::from_utf8_lossy(&bytes);
    match inject_html(&html, &base_url, &path, meta, site) {
        Some(out) => {
            parts.headers.remove(header::CONTENT_LENGTH);
            Response::from_parts(parts, Body::from(out))
        }
        None => Response::from_parts(parts, Body::from(bytes)),
    }
}

async fn robots_txt(h: HeaderMap) -> Response {
    let body = format!("User-agent: *\nAllow: /\nDisallow: /api/\nDisallow: /cesium/\nSitemap: {}/sitemap.xml\n", base(&h));
    ([(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8")),
      (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"))], body).into_response()
}

async fn sitemap_xml(State(st): State<Arc<AppState>>, h: HeaderMap) -> Response {
    let b = base(&h);
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let mut rows = String::new();
    for (p, pr) in SITEMAP {
        rows += &format!("<url><loc>{}</loc><lastmod>{today}</lastmod><priority>{pr}</priority></url>\n", esc(&format!("{b}{p}")));
    }
    for d in crate::story::load_all(&st.cfg) {
        let Some(id) = d["id"].as_str() else { continue };
        let upd: String = d["updated"].as_str().unwrap_or("").chars().take(10).collect();
        let ok = upd.len() == 10 && upd.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
        rows += &format!("<url><loc>{}</loc><lastmod>{}</lastmod><priority>0.8</priority></url>\n",
                         esc(&format!("{b}/story/{id}")), if ok { &upd } else { &today });
    }
    let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{rows}</urlset>\n");
    ([(header::CONTENT_TYPE, HeaderValue::from_static("application/xml")),
      (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600"))], xml).into_response()
}

async fn google_file() -> Response {
    ([(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"))],
     format!("google-site-verification: {}", &GOOGLE_FILE[1..])).into_response()
}

/// 公開路徑（不需登入）：robots.txt 與驗證檔
pub fn is_public(path: &str) -> bool {
    path == "/robots.txt" || path == GOOGLE_FILE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hm(host: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_str(host).unwrap());
        h
    }

    #[test]
    fn base_proto() {
        assert_eq!(base(&hm("127.0.0.1:5013")), "http://127.0.0.1:5013");
        assert_eq!(base(&hm("localhost:5013")), "http://localhost:5013");
        assert_eq!(base(&hm("x.hf.space")), "https://x.hf.space");
        let mut h = hm("example.com:8080");
        h.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        assert_eq!(base(&h), "http://example.com:8080");
    }

    #[test]
    fn inject_index() {
        let html = "<html><head><title>x</title></head><body></body></html>";
        let out = inject_html(html, "http://127.0.0.1:5013", "/", Some(("T".into(), "D&<".into(), "zh")), "zh").unwrap();
        assert_eq!(out.matches(r#"name="description""#).count(), 1);
        assert!(out.contains(r#"content="D&amp;&lt;""#));
        assert!(out.contains("application/ld+json"));
        assert!(out.contains("http://127.0.0.1:5013/static/img/og_cover.jpg"));
        assert!(!out.contains(r#"rel="canonical""#));
        assert!(out.find("og:title").unwrap() < out.find("</head>").unwrap());
        // 已有 description 不重複注入
        assert!(inject_html(&out, "b", "/", Some(("T".into(), "D".into(), "zh")), "zh").is_none());
    }

    #[test]
    fn inject_story_title() {
        let html = "<head><title>Story — 太空態勢敘事</title></head>";
        let out = inject_html(html, "b", "/story/x", Some(("案例 — StoryMap".into(), "D".into(), "zh")), "zh").unwrap();
        assert!(out.contains("<title>案例 — StoryMap | SatDashboard</title>"));
        assert!(!out.contains("application/ld+json"));
    }

    #[test]
    fn i18n_english() {
        let mut h = hm("rhynowu-atrdc-satdashboard-i18n.hf.space");
        assert_eq!(site_lang(&h), "en");
        h = hm("rhynowu-atrdc-satdashboard.hf.space");
        assert_eq!(site_lang(&h), "zh");
        let html = r#"<!DOCTYPE html><html lang="zh-TW"><head><meta charset="utf-8"><title>太空態勢儀表板</title></head><body></body></html>"#;
        let (t, d) = PAGES_EN.iter().find(|p| p.0 == "/taipei").map(|p| (p.1, p.2)).unwrap();
        let out = inject_html(html, "https://x-i18n.hf.space", "/taipei", Some((t.into(), d.into(), "en")), "en").unwrap();
        assert!(out.contains(r#"<html lang="en">"#));
        assert!(out.contains("<head><script>window.SITE_LANG_DEFAULT='en';</script>"));
        assert!(out.contains("<title>Satellite Coverage over Taipei | SatDashboard</title>"));
        assert!(out.contains(r#"og:locale" content="en_US""#) && out.contains(r#"og:locale:alternate" content="zh_TW""#));
        // 沒有 meta 的頁面也要預設英文介面；中文站不動
        let out2 = inject_html(html, "b", "/satadmin-x", None, "en").unwrap();
        assert!(out2.contains(LANG_SCRIPT) && out2.contains(r#"lang="zh-TW""#));
        assert!(inject_html(html, "b", "/satadmin-x", None, "zh").is_none());
        // 英文介面清單以外的頁面：meta 維持繁中
        assert!(PAGES.iter().any(|p| p.0 == "/satadmin") && !EN_UI.contains(&"/satadmin"));
        assert!(PAGES_EN.iter().all(|p| EN_UI.contains(&p.0) || p.0 == "/story" || p.0 == "/games"));
    }

    #[test]
    fn public_paths() {
        assert!(is_public("/robots.txt"));
        assert!(is_public("/google0c97d983b6e0d700.html"));
        assert!(!is_public("/google0000000000000000.html"));
        assert!(!is_public("/sitemap.xml"));
    }
}
