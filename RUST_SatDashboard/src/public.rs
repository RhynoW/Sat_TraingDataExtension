//! 公開網站模式（`--public` 或環境變數 `SATDASH_PUBLIC=1`）：HF Space 等對外部署用。
//!
//! 單機版專用的功能不出現在公開網站上：
//! - 頁面與 API 回 404：任務規劃、拍攝排程、訂單管理、離線準備、STK 資料更新、登入與帳號管理、
//!   線上更新、網路圖磚代理（會耗用伺服器頻寬）、Space-Track 帳密、AIS 金鑰設定。
//!   `/api/auth/me` 保留（共用頁面以它判斷權限；沒有帳號時遠端連線一律是檢視者）。
//! - `/ext/net_tiles.js`、`/ext/agi_notice.js` 回空腳本（網路圖磚面板、啟動時的 AGI 星曆提示）。
//! - 每個 HTML 頁面注入 `window.ATRDC_PUBLIC=true` 與隱藏上述入口（按鈕、連結、帳號分頁）的 CSS。

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use once_cell::sync::OnceCell;

static ENABLED: OnceCell<bool> = OnceCell::new();

pub fn init(on: bool) {
    let _ = ENABLED.set(on);
}

pub fn enabled() -> bool {
    *ENABLED.get().unwrap_or(&false)
}

/// 單機版專用頁面（含其下的子路徑）
const PAGES: &[&str] = &["/mission", "/tasking", "/orders", "/offline", "/stkdata", "/login"];
/// 單機版專用 API（前綴）
const API_PREFIXES: &[&str] = &[
    "/api/mission/",
    "/api/tasking/",
    "/api/orders",
    "/api/offline/",
    "/api/stkdata",
    "/api/update/",
    "/api/tiles/",
    "/api/ephemeris/spacetrack",
    "/api/ais/key",
    "/api/auth/",
    "/api/maneuver/rag/",
    "/api/maneuver/dialogue",
    "/api/maneuver/tasa/",
];
/// 公開模式仍開放的例外
const API_ALLOW: &[&str] = &["/api/auth/me"];
/// 回空腳本的前端模組
const EMPTY_JS: &[&str] = &["/ext/net_tiles.js", "/ext/agi_notice.js"];

const HIDE_CSS: &str = "#mission-link,#orders-link,#auth-badge,#who,#btn-pw,#btn-logout,#ep-cred-card,#tabs button[data-t=\"users\"],\
a[href^=\"/mission\"],a[href^=\"/tasking\"],a[href^=\"/orders\"],a[href^=\"/offline\"],a[href^=\"/stkdata\"],\
a[href^=\"/login\"]{display:none!important}";

fn under(path: &str, p: &str) -> bool {
    path == p || path.strip_prefix(p).is_some_and(|r| r.starts_with('/'))
}

/// 這個路徑在公開模式下是否停用
pub fn blocked(path: &str) -> bool {
    let path = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    if API_ALLOW.contains(&path) {
        return false;
    }
    // 每個前綴都擋「本身與其下子路徑」，不誤擋同名開頭的其他路徑（如 /api/ordersx）
    PAGES.iter().chain(API_PREFIXES).any(|p| under(path, p.trim_end_matches('/')))
}

fn head_block() -> String {
    format!("<style id=\"atrdc-public\">{HIDE_CSS}</style><script>window.ATRDC_PUBLIC=true;</script>")
}

/// 模板裡寫給單機版的字樣（標題、noscript 介紹、按鈕提示）→ 公開網站版本
const WORDING: &[(&str, &str)] = &[("SatDashboard 單機版", "SatDashboard"), ("（單機版）", ""), ("，僅單機版", "")];

/// 注入到 </head> 之前並改掉單機版字樣（沒有 </head> 則原樣）
fn inject(html: &str) -> Option<String> {
    if !html.contains("</head>") {
        return None;
    }
    let mut out = html.replacen("</head>", &(head_block() + "</head>"), 1);
    for (a, b) in WORDING {
        out = out.replace(a, b);
    }
    Some(out)
}

/// 首頁導向路徑：SATDASH_HOME 須以 "/" 開頭、不是 "/" 本身、不含 "//" 與 "\\"（避免開放式轉址）
pub fn home_path() -> Option<String> {
    let h = std::env::var("SATDASH_HOME").ok()?;
    let h = h.trim();
    (h.starts_with('/') && h.len() > 1 && !h.contains("//") && !h.contains('\\') && !h.contains("://")).then(|| h.to_string())
}

/// 中介層：公開模式下擋單機版專用路徑、對 HTML 注入旗標與隱藏 CSS
pub async fn layer(req: Request, next: Next) -> Response {
    // SATDASH_HOME（如 /maneuver）：首頁導向指定頁（機動偵測 Space 用；保留查詢字串）
    if req.uri().path() == "/" {
        if let Some(h) = home_path() {
            let q = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
            return axum::response::Redirect::temporary(&format!("{h}{q}")).into_response();
        }
    }
    if !enabled() {
        return next.run(req).await;
    }
    let path = req.uri().path().to_string();
    if blocked(&path) {
        return if path.starts_with("/api/") {
            (StatusCode::NOT_FOUND, axum::Json(serde_json::json!({"error": "此功能僅提供於單機版"}))).into_response()
        } else {
            (StatusCode::NOT_FOUND, axum::response::Html(
                "<!DOCTYPE html><meta charset=\"utf-8\"><title>404</title>\
                 <p style=\"font-family:sans-serif\">此功能僅提供於 SatDashboard 單機版。<a href=\"/\">回 3D 地球儀</a></p>",
            )).into_response()
        };
    }
    if EMPTY_JS.contains(&path.as_str()) {
        return ([(header::CONTENT_TYPE, HeaderValue::from_static("application/javascript; charset=utf-8"))],
                "/* 公開網站模式停用 */\n").into_response();
    }
    let is_get = req.method() == Method::GET;
    let resp = next.run(req).await;
    let is_html = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if !is_get || !is_html || resp.status() != StatusCode::OK {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 32 * 1024 * 1024).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "回應讀取失敗").into_response();
    };
    match inject(&String::from_utf8_lossy(&bytes)) {
        Some(out) => {
            parts.headers.remove(header::CONTENT_LENGTH);
            Response::from_parts(parts, Body::from(out))
        }
        None => Response::from_parts(parts, Body::from(bytes)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_standalone_paths() {
        for p in ["/orders", "/orders/", "/tasking", "/mission", "/offline", "/stkdata", "/login",
                  "/api/orders", "/api/orders/ORD-2026-0001", "/api/orders/export", "/api/tasking/plan",
                  "/api/mission/weather", "/api/offline/status", "/api/stkdata", "/api/stkdata/current",
                  "/api/update/status", "/api/tiles/xyz/a/1/2", "/api/auth/users", "/api/auth/login",
                  "/api/ephemeris/spacetrack", "/api/ais/key", "/api/maneuver/tasa/block1", "/api/maneuver/tasa/status"] {
            assert!(blocked(p), "{p} 應停用");
        }
    }

    #[test]
    fn keeps_public_paths() {
        for p in ["/", "/taipei", "/games", "/game1", "/forecast", "/satadmin", "/story/x", "/missions-x",
                  "/api/auth/me", "/api/positions", "/api/forecast/run", "/api/ephemeris/refresh",
                  "/api/ephemeris/status", "/api/ais/ships", "/api/about", "/api/ordersx", "/ext/viewctl.js"] {
            assert!(!blocked(p), "{p} 應保留");
        }
    }

    #[test]
    fn injects_flag() {
        let out = inject("<html><head><title>x</title></head><body></body></html>").unwrap();
        assert!(out.contains("window.ATRDC_PUBLIC=true") && out.contains("#orders-link"));
        assert!(out.find("atrdc-public").unwrap() < out.find("</head>").unwrap());
        assert!(inject("no head").is_none());
        let t = inject("<html><head><title>太空態勢儀表板 SatDashboard 單機版 — 3D</title></head><h1>X（單機版）</h1></html>").unwrap();
        assert!(t.contains("<title>太空態勢儀表板 SatDashboard — 3D</title>") && t.contains("<h1>X</h1>"));
    }
}
