//! `/maneuver/book` 專書線上版（book_reader.py 的移植）。
//!
//! 內容：`scripts/sync_book.py` 把 data/book/（docs/book/web/_export_web.py 匯出）同步到
//! `config/maneuver/book/`，內嵌於執行檔：book.json、chapters/NN.md、en|ja/chapters/NN.md、img/。
//! 英日譯文為 AI 輔助翻譯，中文原稿為準；某章沒有譯文時顯示中文原稿並加註。
//!
//! - `/maneuver/book?ch=05&lang=zh|ja|en`：頁面（前端讀參數；不帶 ch 為封面與目錄）
//! - `/api/maneuver/book?ch=&lang=`：書目（各語言書名、章名）＋該章 HTML
//! - `/maneuver/book/img/{path}`：圖片
//!
//! Markdown 轉 HTML 在伺服器端（pulldown-cmark）。比照 Python 版：粗體先改成 `<strong>`
//! （CommonMark 規則下「？**」後接中文字時 ** 不會閉合）；圖片列＋其後段落為圖說；
//! 「**插敘：」開頭為插敘框。數學式（`$$…$$` 區塊、`$…$` 行內）先換成佔位符，前端以 KaTeX 繪製。

use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::orbit_history::page;
use crate::state::AppState;

#[derive(RustEmbed)]
#[folder = "config/maneuver/book/"]
struct Book;

const ASIDE_PREFIX: [&str; 3] = ["**插敘：", "**Sidebar: ", "**コラム："];

pub fn extend(r: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    r.route("/maneuver/book", get(|| async { page("ext/maneuver_book.html") }))
        .route("/maneuver/book/img/{*path}", get(img))
        .route("/api/maneuver/book", get(api))
}

#[derive(Deserialize)]
struct Q {
    ch: Option<String>,
    lang: Option<String>,
}

fn bad(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({"error": msg.into()}))).into_response()
}

fn text(path: &str) -> Option<String> {
    Book::get(path).map(|f| String::from_utf8_lossy(&f.data).into_owned())
}

fn meta() -> anyhow::Result<Value> {
    Ok(serde_json::from_str(&text("book.json").ok_or_else(|| anyhow::anyhow!("book.json 未內嵌"))?)?)
}

fn norm_lang(l: Option<&str>) -> &'static str {
    match l {
        Some("en") => "en",
        Some("ja") => "ja",
        _ => "zh",
    }
}

/// 章號正規化：`5` → `05`；不存在回 None
fn norm_ch(meta: &Value, ch: &str) -> Option<String> {
    let ids: Vec<&str> = meta["chapters"].as_array()?.iter().filter_map(|c| c["id"].as_str()).collect();
    let up = ch.to_ascii_uppercase();
    if ids.contains(&up.as_str()) {
        return Some(up);
    }
    let z = format!("0{up}");
    ids.contains(&z.as_str()).then_some(z)
}

/// 書目（依語言；缺譯文的章名退回中文）
fn index(meta: &Value, lang: &str) -> Value {
    let tr = if lang == "zh" { None } else { meta["i18n"].get(lang) };
    let pick = |k: &str| tr.and_then(|t| t.get(k)).and_then(|v| v.as_str()).or(meta[k].as_str()).unwrap_or("").to_string();
    let chapters: Vec<Value> = meta["chapters"].as_array().map(|a| a.iter().map(|c| {
        let id = c["id"].as_str().unwrap_or("");
        let name = tr.and_then(|t| t["chapters"].get(id)).and_then(|v| v.as_str())
            .or(c["title"].as_str()).unwrap_or(id);
        json!({"id": id, "name": name})
    }).collect()).unwrap_or_default();
    json!({
        "title": pick("title"), "subtitle": pick("subtitle"), "cover_credit": pick("cover_credit"),
        "author": meta["author"], "version": meta["version"], "date": meta["date"], "copyright": meta["copyright"],
        "chapters": chapters,
    })
}

async fn api(Query(q): Query<Q>) -> Response {
    let meta = match meta() { Ok(m) => m, Err(e) => return bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) };
    let lang = norm_lang(q.lang.as_deref());
    let mut out = index(&meta, lang);
    out["lang"] = json!(lang);
    if let Some(ch) = q.ch.as_deref().filter(|s| !s.is_empty() && *s != "cover") {
        let Some(id) = norm_ch(&meta, ch) else { return bad(StatusCode::NOT_FOUND, format!("無此章：{ch}")) };
        match chapter(&id, lang) {
            Some((title, html, translated)) => {
                out["chapter"] = json!({"id": id, "title": title, "html": html, "translated": translated});
            }
            None => return bad(StatusCode::NOT_FOUND, format!("章節檔不存在：{id}")),
        }
    }
    let mut r = Json(out).into_response();
    r.headers_mut().insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("public, max-age=600"));
    r
}

async fn img(Path(path): Path<String>) -> Response {
    if path.contains("..") {
        return bad(StatusCode::FORBIDDEN, "Forbidden");
    }
    match Book::get(&format!("img/{path}")) {
        Some(f) => {
            let ct = mime_guess::from_path(&path).first_or_octet_stream().essence_str().to_string();
            crate::assets::bytes_response(f.data.into_owned(), &ct, 86400).into_response()
        }
        None => bad(StatusCode::NOT_FOUND, format!("找不到圖片：{path}")),
    }
}

/// 回傳 (章名, HTML, 是否為譯文)
pub fn chapter(id: &str, lang: &str) -> Option<(String, String, bool)> {
    let (md, translated) = match (lang != "zh").then(|| text(&format!("{lang}/chapters/{id}.md"))).flatten() {
        Some(s) => (s, true),
        None => (text(&format!("chapters/{id}.md"))?, false),
    };
    let md = md.replace("\r\n", "\n");
    let (title, body) = md.split_once('\n').unwrap_or((md.as_str(), ""));
    let title = title.trim_start_matches('#').trim().to_string();
    Some((title, render_body(body, lang), translated))
}

fn aside_label(lang: &str) -> &'static str {
    match lang {
        "en" => "Background | external event, not a case analyzed by this project",
        "ja" => "背景｜外部の出来事であり、本プロジェクトの分析事例ではない",
        _ => "背景脈絡｜外部事件，非本專案分析案例",
    }
}

/// 章節本文：切成文字／圖片／插敘塊（同 book_reader._blocks）後逐塊轉 HTML
pub fn render_body(body: &str, lang: &str) -> String {
    let lines: Vec<&str> = body.split('\n').collect();
    let mut out = String::new();
    let mut buf: Vec<&str> = Vec::new();
    let flush = |buf: &mut Vec<&str>, out: &mut String| {
        if !buf.is_empty() {
            let t = buf.join("\n");
            if !t.trim().is_empty() {
                out.push_str(&md_html(&t));
            }
            buf.clear();
        }
    };
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if let Some((alt, src)) = image_line(l) {
            flush(&mut buf, &mut out);
            let mut j = i + 1;
            while j < lines.len() && lines[j].trim().is_empty() { j += 1; }
            let mut cap = Vec::new();
            while j < lines.len() && !lines[j].trim().is_empty() { cap.push(lines[j].trim_end()); j += 1; }
            out.push_str(&format!("<figure><img src=\"/maneuver/book/{}\" alt=\"{}\" loading=\"lazy\">",
                                  esc(src), esc(alt)));
            if !cap.is_empty() {
                out.push_str(&format!("<figcaption>{}</figcaption>", inline_html(&cap.join("  \n"))));
            }
            out.push_str("</figure>\n");
            i = j;
            continue;
        }
        if ASIDE_PREFIX.iter().any(|p| l.starts_with(p)) {
            flush(&mut buf, &mut out);
            let mut j = i + 1;
            while j < lines.len() && lines[j].trim().is_empty() { j += 1; }
            let mut k = j;
            while k < lines.len() && !lines[k].trim().is_empty() { k += 1; }
            let head = l.trim_matches(|c| c == '*' || c == ' ');
            out.push_str(&format!("<div class=\"aside\"><div class=\"aside-h\"><strong>{}</strong>　<span>{}</span></div>{}</div>\n",
                                  esc(head), aside_label(lang), md_html(&lines[j..k].join("\n"))));
            i = k;
            continue;
        }
        buf.push(l);
        i += 1;
    }
    flush(&mut buf, &mut out);
    out
}

/// `![alt](img/…)` 單獨一列
fn image_line(l: &str) -> Option<(&str, &str)> {
    let r = l.strip_prefix("![")?;
    let (alt, rest) = r.split_once("](")?;
    if alt.contains(']') { return None; }
    let (src, tail) = rest.split_once(')')?;
    (src.starts_with("img/") && tail.trim().is_empty()).then_some((alt, src))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const M0: char = '\u{E000}';
const M1: char = '\u{E001}';

/// Markdown 區塊 → HTML（含粗體前處理與數學佔位）
fn md_html(md: &str) -> String {
    let mut maths: Vec<(bool, String)> = Vec::new();
    let pre = extract_math(md, &mut maths);
    let pre = bold(&pre);
    let opts = pulldown_cmark::Options::ENABLE_TABLES;
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, pulldown_cmark::Parser::new_ext(&pre, opts));
    restore_math(&html, &maths)
}

/// 圖說等行內文字（不包段落）
fn inline_html(md: &str) -> String {
    let h = md_html(md);
    let t = h.trim();
    t.strip_prefix("<p>").and_then(|s| s.strip_suffix("</p>")).unwrap_or(t).to_string()
}

/// 粗體改 `<strong>`：同 Python `\*\*(?=\S)(.+?)(?<=\S)\*\*`（不跨行、取最短）
pub fn bold(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '*' && i + 1 < c.len() && c[i + 1] == '*' && i + 2 < c.len() && !c[i + 2].is_whitespace() {
            let mut found = None;
            let mut j = i + 3;
            while j + 1 < c.len() {
                if c[j] == '\n' { break; }
                if c[j] == '*' && c[j + 1] == '*' && !c[j - 1].is_whitespace() {
                    found = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(j) = found {
                out.push_str("<strong>");
                out.extend(&c[i + 2..j]);
                out.push_str("</strong>");
                i = j + 2;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// 數學式換成佔位符 `\u{E000}序號\u{E001}`；區塊式另起段落
fn extract_math(md: &str, maths: &mut Vec<(bool, String)>) -> String {
    let lines: Vec<&str> = md.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        if t == "$$" {
            if let Some(k) = (i + 1..lines.len()).find(|&k| lines[k].trim() == "$$") {
                maths.push((true, lines[i + 1..k].join("\n")));
                out.push(format!("{M0}{}{M1}", maths.len() - 1));
                i = k + 1;
                continue;
            }
        } else if t.len() > 4 && t.starts_with("$$") && t.ends_with("$$") {
            maths.push((true, t[2..t.len() - 2].to_string()));
            out.push(format!("{M0}{}{M1}", maths.len() - 1));
            i += 1;
            continue;
        }
        out.push(inline_math(lines[i], maths));
        i += 1;
    }
    out.join("\n")
}

/// 行內 `$…$`：開頭後非空白、結尾前非空白、結尾後不是數字；`\$` 與 `$$` 不算
fn inline_math(line: &str, maths: &mut Vec<(bool, String)>) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let is_open = c[i] == '$'
            && (i == 0 || (c[i - 1] != '\\' && c[i - 1] != '$'))
            && i + 1 < c.len() && c[i + 1] != '$' && !c[i + 1].is_whitespace();
        if is_open {
            let close = (i + 1..c.len()).find(|&j| c[j] == '$' && c[j - 1] != '\\');
            if let Some(j) = close {
                let ok = !c[j - 1].is_whitespace() && j > i + 1
                    && c.get(j + 1).is_none_or(|n| !n.is_ascii_digit() && *n != '$');
                if ok {
                    maths.push((false, c[i + 1..j].iter().collect()));
                    out.push_str(&format!("{M0}{}{M1}", maths.len() - 1));
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn restore_math(html: &str, maths: &[(bool, String)]) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(a) = rest.find(M0) {
        out.push_str(&rest[..a]);
        let after = &rest[a + M0.len_utf8()..];
        let Some(b) = after.find(M1) else { out.push_str(&rest[a..]); return out; };
        match after[..b].parse::<usize>().ok().and_then(|n| maths.get(n)) {
            Some((true, tex)) => out.push_str(&format!("<div class=\"math-d\" data-tex=\"{}\">{}</div>", esc(tex), esc(tex))),
            Some((false, tex)) => out.push_str(&format!("<span class=\"math-i\" data-tex=\"{}\">{}</span>", esc(tex), esc(tex))),
            None => out.push_str(&after[..b]),
        }
        rest = &after[b + M1.len_utf8()..];
    }
    out.push_str(rest);
    // 區塊式單獨成段：去掉外層 <p>（pulldown-cmark 不會自行產生 `</div></p>`）
    out.replace("<p><div class=\"math-d\"", "<div class=\"math-d\"").replace("</div></p>", "</div>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_matches_python_rule() {
        assert_eq!(bold("這是？**重點**的"), "這是？<strong>重點</strong>的");
        assert_eq!(bold("** 不算**"), "** 不算**");
        assert_eq!(bold("**a** 與 **bc**"), "<strong>a</strong> 與 <strong>bc</strong>");
        assert_eq!(bold("B\\* 與 **x"), "B\\* 與 **x");
    }

    #[test]
    fn math_placeholders() {
        let h = md_html("半長軸 $a$ 與 $5 和 $6\n\n$$\na = \\left(\\frac{\\mu}{n^2}\\right)^{1/3}\n$$\n\nMillion$$ Contract");
        assert!(h.contains("<span class=\"math-i\" data-tex=\"a\">"), "{h}");
        assert!(h.contains("math-d"), "{h}");
        assert!(h.contains("$5 和 $6"), "{h}");
        assert!(h.contains("Million$$ Contract"), "{h}");
    }

    #[test]
    fn all_chapters_render() {
        let m = meta().unwrap();
        let ids: Vec<String> = m["chapters"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect();
        assert!(ids.len() >= 20);
        assert!(Book::get("img/cover.jpg").is_some());
        for lang in ["zh", "en", "ja"] {
            let idx = index(&m, lang);
            assert_eq!(idx["chapters"].as_array().unwrap().len(), ids.len());
            for id in &ids {
                let (title, html, _) = chapter(id, lang).unwrap_or_else(|| panic!("{lang}/{id}"));
                assert!(!title.is_empty());
                assert!(!html.contains(M0) && !html.contains(M1), "{lang}/{id} 佔位符殘留");
                // 圖片都有內嵌
                for part in html.split("src=\"/maneuver/book/").skip(1) {
                    let src = &part[..part.find('"').unwrap()];
                    assert!(Book::get(src).is_some(), "{lang}/{id} 缺圖 {src}");
                }
            }
        }
        assert_eq!(norm_ch(&m, "5").as_deref(), Some("05"));
        assert_eq!(norm_ch(&m, "s1").as_deref(), Some("S1"));
        assert!(norm_ch(&m, "99").is_none());
    }
}
