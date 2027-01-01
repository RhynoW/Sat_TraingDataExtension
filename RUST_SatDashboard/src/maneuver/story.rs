//! `/maneuver/story` StoryMap 41 個案例（maneuver_app_2026December.py StoryMap 模式的「錄製後重播」移植）。
//!
//! 內容由 `scripts/storymap_export/export_storymap.py` 以假 streamlit 模組錄下每個 `st.*` 呼叫，
//! 存成 `config/maneuver/storymap/<case>_<lang>.json.zst`（zstd）＋ `index.json`，內嵌於執行檔。
//! 前端 `web/ext/maneuver_story.html`／`maneuver_story.js` 依節點樹重播（文字、表格、Plotly 圖、欄位、展開區塊）。
//!
//! - `/maneuver/story?case=N&lang=zh|ja|en`：頁面（前端讀參數）
//! - `/api/maneuver/story?case=index`：案例清單（三語標題、副標、匯出狀態）
//! - `/api/maneuver/story?case=N&lang=xx`：單一案例節點樹（N=0 為 landing）

use std::io::Read;
use std::sync::Arc;

use axum::extract::Query;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::json;

use crate::orbit_history::page;
use crate::state::AppState;

#[derive(RustEmbed)]
#[folder = "config/maneuver/storymap/"]
#[include = "*.json.zst"]
#[include = "index.json"]
struct Story;

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/maneuver/story", get(|| async { page("ext/maneuver_story.html") }))
        .route("/api/maneuver/story", get(api))
}

#[derive(Deserialize)]
struct Q {
    case: Option<String>,
    lang: Option<String>,
}

fn bad(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({"error": msg.into()}))).into_response()
}

fn json_bytes(b: Vec<u8>) -> Response {
    let mut r = Response::new(axum::body::Body::from(b));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600"));
    r
}

/// 解壓內嵌的 zstd 檔
pub fn decompress(raw: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut dec = ruzstd::decoding::StreamingDecoder::new(raw).map_err(|e| anyhow::anyhow!("zstd：{e:?}"))?;
    let mut out = Vec::with_capacity(raw.len() * 4);
    dec.read_to_end(&mut out)?;
    Ok(out)
}

/// 取案例 JSON（未壓縮位元組）；case=0 為 landing
pub fn case_json(case: u32, lang: &str) -> Option<Vec<u8>> {
    let lang = match lang {
        "ja" | "en" => lang,
        _ => "zh",
    };
    let f = Story::get(&format!("{case}_{lang}.json.zst"))?;
    decompress(&f.data).ok()
}

/// 瀏覽器支援 zstd（Chromium 123+、Firefox 126+）時直接回傳內嵌的壓縮檔（Content-Encoding: zstd），
/// 否則伺服器端解壓（案例 27 的動畫圖解壓後約 10 MB，壓縮檔約 0.1 MB）。
fn accepts_zstd(h: &HeaderMap) -> bool {
    h.get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').any(|e| e.trim().split(';').next() == Some("zstd")))
        .unwrap_or(false)
}

async fn api(headers: HeaderMap, Query(q): Query<Q>) -> Response {
    let case = q.case.unwrap_or_else(|| "index".into());
    let case = case.trim().trim_start_matches("case");
    if case.is_empty() || case == "index" {
        return match Story::get("index.json") {
            Some(f) => json_bytes(f.data.into_owned()),
            None => bad(StatusCode::NOT_FOUND, "StoryMap 未內嵌（請先執行 export_storymap.py）"),
        };
    }
    let Ok(n) = case.parse::<u32>() else {
        return bad(StatusCode::BAD_REQUEST, "case 須為 0–44 或 index");
    };
    let lang = q.lang.unwrap_or_else(|| "zh".into());
    if accepts_zstd(&headers) {
        let l = if lang == "ja" || lang == "en" { lang.as_str() } else { "zh" };
        return match Story::get(&format!("{n}_{l}.json.zst")) {
            Some(f) => {
                let mut r = json_bytes(f.data.into_owned());
                r.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("zstd"));
                r.headers_mut().insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
                r
            }
            None => bad(StatusCode::NOT_FOUND, format!("找不到案例 {n}")),
        };
    }
    match tokio::task::spawn_blocking(move || case_json(n, &lang)).await {
        Ok(Some(b)) => {
            let mut r = json_bytes(b);
            r.headers_mut().insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
            r
        }
        _ => bad(StatusCode::NOT_FOUND, format!("找不到案例 {n}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_and_cases_decode() {
        let idx = Story::get("index.json").expect("index.json");
        let v: serde_json::Value = serde_json::from_slice(&idx.data).unwrap();
        let cases = v["cases"].as_array().unwrap();
        assert!(cases.len() >= 42, "應含 landing＋41 案例");
        for c in cases {
            let n = c["case"].as_u64().unwrap() as u32;
            for lang in ["zh", "ja", "en"] {
                let b = case_json(n, lang).unwrap_or_else(|| panic!("case {n} {lang}"));
                let d: serde_json::Value = serde_json::from_slice(&b).unwrap();
                assert_eq!(d["case"].as_u64(), Some(n as u64));
                assert!(d["nodes"].as_array().map(|a| !a.is_empty()).unwrap_or(false));
            }
        }
    }
}
