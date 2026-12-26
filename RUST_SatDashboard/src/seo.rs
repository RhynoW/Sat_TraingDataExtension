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
const PAGES: [(&str, &str, &str); 22] = [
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
    ("/manual", "SatDashboard 操作手冊", "ATRDC SatDashboard 太空態勢儀表板完整操作說明，另有可下載的 PDF 版。"),
];

/// sitemap 收錄頁面與相對優先度
const SITEMAP: [(&str, &str); 18] = [
    ("/", "1.0"), ("/tracker", "0.9"), ("/story", "0.9"), ("/forecast", "0.8"), ("/starlink", "0.8"),
    ("/games", "0.8"), ("/rpo/cases", "0.7"), ("/rpo", "0.6"), ("/lab", "0.6"), ("/orbit-tuner", "0.6"),
    ("/satadmin", "0.6"), ("/launch", "0.6"), ("/obs", "0.5"), ("/taipei", "0.5"), ("/cable", "0.5"),
    ("/orbit", "0.5"), ("/track", "0.5"), ("/manual", "0.7"),
];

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

fn meta_for(st: &AppState, path: &str) -> Option<(String, String)> {
    if let Some(sid) = path.strip_prefix("/story/") {
        return Some(match crate::story::find(&st.cfg, sid) {
            Some(d) => {
                let title = d["title"].as_str().filter(|s| !s.is_empty()).unwrap_or(sid);
                let desc = d["subtitle"].as_str().filter(|s| !s.is_empty()).unwrap_or(STORY_DESC);
                (format!("{title} — StoryMap"), desc.to_string())
            }
            None => ("StoryMap 太空事件案例".into(), STORY_DESC.into()),
        });
    }
    let p = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    PAGES.iter().find(|(k, _, _)| *k == p).map(|(_, t, d)| (t.to_string(), d.to_string()))
}

fn block(base: &str, path: &str, title: &str, desc: &str) -> String {
    let url = format!("{base}{path}");
    let img = format!("{base}/{OG_IMAGE}");
    let (t, d, img_e) = (esc(title), esc(desc), esc(&img));
    let mut parts = vec![
        format!(r#"<meta name="description" content="{d}">"#),
        format!(r#"<meta name="keywords" content="{}">"#, esc(KEYWORDS)),
        r#"<meta name="robots" content="index,follow,max-image-preview:large">"#.to_string(),
        r#"<meta property="og:type" content="website">"#.to_string(),
        format!(r#"<meta property="og:site_name" content="{}">"#, esc(SITE_NAME)),
        format!(r#"<meta property="og:title" content="{t}">"#),
        format!(r#"<meta property="og:description" content="{d}">"#),
        format!(r#"<meta property="og:url" content="{}">"#, esc(&url)),
        format!(r#"<meta property="og:image" content="{img_e}">"#),
        r#"<meta property="og:image:width" content="1200"><meta property="og:image:height" content="630">"#.to_string(),
        r#"<meta property="og:locale" content="zh_TW">"#.to_string(),
        r#"<meta name="twitter:card" content="summary_large_image">"#.to_string(),
        format!(r#"<meta name="twitter:title" content="{t}">"#),
        format!(r#"<meta name="twitter:description" content="{d}">"#),
        format!(r#"<meta name="twitter:image" content="{img_e}">"#),
    ];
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
            "name": SITE_NAME, "alternateName": "SatDashboard", "url": format!("{base}/"),
            "description": DEFAULT_DESC, "applicationCategory": "ScientificApplication",
            "operatingSystem": "Windows, Web browser", "inLanguage": ["zh-TW", "en", "ja"],
            "isAccessibleForFree": true, "image": img,
            "offers": {"@type": "Offer", "price": "0", "priceCurrency": "TWD"},
            "keywords": KEYWORDS,
        });
        // </ 跳脫，避免字串內容提前結束 <script>
        parts.push(format!(r#"<script type="application/ld+json">{}</script>"#, ld.to_string().replace("</", "<\\/")));
    }
    parts.join("\n") + "\n"
}

/// 把 SEO 區塊插入 HTML（已有 description 或無 </head> 則原樣返回）
fn inject_html(html: &str, base: &str, path: &str, title: &str, desc: &str) -> Option<String> {
    if !html.contains("</head>") || html.contains(r#"name="description""#) {
        return None;
    }
    let mut out = html.to_string();
    if path.starts_with("/story/") {
        // 各案例頁 <title> 改為案例標題（搜尋結果顯示用）
        if let (Some(a), Some(b)) = (out.find("<title>"), out.find("</title>")) {
            if a < b {
                out.replace_range(a..b + "</title>".len(), &format!("<title>{} | SatDashboard</title>", esc(title)));
            }
        }
    }
    Some(out.replacen("</head>", &(block(base, path, title, desc) + "</head>"), 1))
}

/// 中介層：對頁面 HTML 注入 SEO 區塊
pub async fn inject(State(st): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let is_get = req.method() == Method::GET;
    let base_url = base(req.headers());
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
    let Some((title, desc)) = meta_for(&st, &path) else { return resp };
    let (mut parts, body) = resp.into_parts();
    let bytes = match axum::body::to_bytes(body, 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "回應讀取失敗").into_response(),
    };
    let html = String::from_utf8_lossy(&bytes);
    match inject_html(&html, &base_url, &path, &title, &desc) {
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
        let out = inject_html(html, "http://127.0.0.1:5013", "/", "T", "D&<").unwrap();
        assert_eq!(out.matches(r#"name="description""#).count(), 1);
        assert!(out.contains(r#"content="D&amp;&lt;""#));
        assert!(out.contains("application/ld+json"));
        assert!(out.contains("http://127.0.0.1:5013/static/img/og_cover.jpg"));
        assert!(!out.contains(r#"rel="canonical""#));
        assert!(out.find("og:title").unwrap() < out.find("</head>").unwrap());
        // 已有 description 不重複注入
        assert!(inject_html(&out, "b", "/", "T", "D").is_none());
    }

    #[test]
    fn inject_story_title() {
        let html = "<head><title>Story — 太空態勢敘事</title></head>";
        let out = inject_html(html, "b", "/story/x", "案例 — StoryMap", "D").unwrap();
        assert!(out.contains("<title>案例 — StoryMap | SatDashboard</title>"));
        assert!(!out.contains("application/ld+json"));
    }

    #[test]
    fn public_paths() {
        assert!(is_public("/robots.txt"));
        assert!(is_public("/google0c97d983b6e0d700.html"));
        assert!(!is_public("/google0000000000000000.html"));
        assert!(!is_public("/sitemap.xml"));
    }
}
