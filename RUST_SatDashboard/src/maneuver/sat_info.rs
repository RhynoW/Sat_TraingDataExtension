//! 衛星基本資料（N2YO／KeepTrack），對應 delivery_20261130/sat_info_fetch.py。
//!
//! - 快取：`data/cache/sat_info/{NORAD}.json`（與 Python 版同格式、同目錄，可共用；預設 7 天）。
//!   環境變數 `SAT_INFO_CACHE` 指定目錄、`SAT_INFO_TTL_S` 指定秒數。
//! - 連外查詢**預設關閉**（單機版預設不聯網）：設 `SATDASH_SAT_INFO=1` 才查 N2YO 網頁與 KeepTrack；
//!   未開啟時只讀既有快取（不論是否過期）。公開模式（`--public`）完全不查、也不讀快取。
//! - KeepTrack：有 `KEEPTRACK_API_KEY` 用官方 v4 API；否則只試一般 HTTP 取網頁，被 Cloudflare
//!   驗證頁擋下就如實回報（不做任何繞過；Python 版選用的 Selenium 不移植）。
//! - 任何失敗只記在 sources[*].status，不中斷報表。
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const N2YO_URL: &str = "https://www.n2yo.com/satellite/?s=";
const KT_PAGE_URL: &str = "https://keeptrack.space/satellite/";
const KT_API_URL: &str = "https://api.keeptrack.space/v4/sat/";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";
const CHALLENGE: [&str; 4] = ["Just a moment", "cf_chl_opt", "正在執行安全驗證", "Enable JavaScript and cookies"];

const KT_FIELDS: [(&str, &str); 22] = [("NAME", "名稱"), ("ALT_NAME", "別名"), ("OBJECT_ID", "國際編目號"), ("TYPE", "物件類型"),
    ("STATUS", "狀態"), ("COUNTRY", "國家"), ("OWNER", "營運者"), ("MANUFACTURER", "製造商"),
    ("BUS", "衛星平台"), ("MISSION", "任務"), ("PURPOSE", "用途"), ("CONSTELLATION_NAME", "星系"),
    ("LAUNCH_DATE", "發射日期"), ("LAUNCH_SITE", "發射場"), ("LAUNCH_VEHICLE", "運載火箭"),
    ("LAUNCH_MASS", "發射質量 (kg)"), ("DRY_MASS", "乾質量 (kg)"), ("LIFETIME", "設計壽命"),
    ("RCS", "雷達截面積 RCS (m²)"), ("SHAPE", "外形"), ("SPAN", "展開尺寸 (m)"), ("MOTOR", "推進")];

const N2YO_KEYS: [(&str, &str); 11] = [("NORAD ID", "NORAD"), ("Int'l Code", "國際編目號"), ("Launch date", "發射日期"),
    ("Source", "來源國"), ("Launch site", "發射場"), ("Decay date", "再入日期"),
    ("Period", "週期"), ("Perigee", "近地點"), ("Apogee", "遠地點"), ("Inclination", "傾角"), ("RCS", "雷達截面積 RCS")];

const N2YO_STOP: [&str; 20] = ["NORAD ID", "Int'l Code", "Launch date", "Source", "Launch site", "Decay date", "Period",
    "Perigee", "Apogee", "Inclination", "RCS", "Semi major", "Track ", "Your ", "(adsbygoogle", "Two Line", "Add ",
    "Uplink", "NASA's", "The "];

const ORDER: [&str; 26] = ["名稱", "別名", "國際編目號", "物件類型", "狀態", "國家", "來源國", "營運者", "製造商", "衛星平台", "任務",
    "用途", "星系", "發射日期", "發射場", "運載火箭", "發射質量 (kg)", "乾質量 (kg)", "設計壽命", "雷達截面積 RCS",
    "雷達截面積 RCS (m²)", "外形", "展開尺寸 (m)", "推進", "再入日期", "高度變化摘要"];

pub fn online_enabled() -> bool {
    std::env::var("SATDASH_SAT_INFO").map(|v| v.trim() == "1").unwrap_or(false)
}

fn ttl() -> Duration {
    let s = std::env::var("SAT_INFO_TTL_S").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(7.0 * 86400.0);
    Duration::from_secs_f64(s.max(0.0))
}

/// 快取目錄：SAT_INFO_CACHE → 目前目錄／執行檔目錄往上找既有的 data/cache/sat_info → 目前目錄下新建
fn cache_dir() -> PathBuf {
    if let Ok(p) = std::env::var("SAT_INFO_CACHE") { return PathBuf::from(p); }
    let rel = Path::new("data").join("cache").join("sat_info");
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(c) = std::env::current_dir() { starts.push(c); }
    if let Some(e) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) { starts.push(e); }
    for s in &starts {
        let mut cur = Some(s.as_path());
        while let Some(d) = cur {
            if d.join(&rel).is_dir() { return d.join(&rel); }
            cur = d.parent();
        }
    }
    starts.first().cloned().unwrap_or_default().join(rel)
}

fn read_cache(norad: u32, need_fresh: bool) -> Option<Value> {
    let p = cache_dir().join(format!("{norad}.json"));
    let meta = std::fs::metadata(&p).ok()?;
    if need_fresh {
        let age = SystemTime::now().duration_since(meta.modified().ok()?).unwrap_or_default();
        if age >= ttl() { return None; }
    }
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).ok()?).ok()?;
    v.get("sources").is_some().then_some(v)
}

/// get_sat_info：公開模式回 None；未開連外時只讀快取；開啟時快取新鮮就用、否則查詢（有欄位才寫快取）。
pub async fn get(public: bool, norad: u32) -> Option<Value> {
    if public { return None; }
    if !online_enabled() { return read_cache(norad, false); }
    if let Some(v) = read_cache(norad, true) { return Some(v); }
    let (n2, kt) = tokio::join!(fetch_n2yo(norad), fetch_keeptrack(norad));
    let out = json!({"norad": norad, "fetched_at": chrono::Utc::now().format("%Y-%m-%dT%H:%MZ").to_string(),
                     "sources": {"N2YO": n2, "KeepTrack": kt}});
    let any = out["sources"].as_object().is_some_and(|m| m.values().any(|s| s["fields"].as_object().is_some_and(|f| !f.is_empty())));
    if any {
        let d = cache_dir();
        if std::fs::create_dir_all(&d).is_ok() {
            if let Ok(s) = serde_json::to_string_pretty(&out) { let _ = std::fs::write(d.join(format!("{norad}.json")), s); }
        }
        Some(out)
    } else {
        // 查詢全失敗時退回過期快取（若有），仍附上本次狀態
        read_cache(norad, false).or(Some(out))
    }
}

/// 外部來源的名稱（本地編目查不到名稱時補用；N2YO 優先）
pub fn name_of(info: &Value) -> Option<String> {
    ["N2YO", "KeepTrack"].iter()
        .find_map(|s| info["sources"][s]["fields"]["名稱"].as_str().filter(|x| !x.is_empty()).map(str::to_string))
}

fn client() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(15)).user_agent(UA).build()
        .unwrap_or_else(|_| reqwest::Client::new()))
}

fn src(status: impl Into<String>, url: String, fields: Map<String, Value>) -> Value {
    json!({"status": status.into(), "url": url, "fields": fields})
}

async fn get_text(url: &str, extra: &[(&str, &str)]) -> Result<(u16, String), String> {
    let mut rq = client().get(url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9,zh-TW;q=0.8");
    for (k, v) in extra { rq = rq.header(*k, *v); }
    let r = rq.send().await.map_err(|e| if e.is_timeout() { "Timeout".to_string() } else { "ConnectionError".to_string() })?;
    let code = r.status().as_u16();
    Ok((code, r.text().await.unwrap_or_default()))
}

async fn fetch_n2yo(norad: u32) -> Value {
    let url = format!("{N2YO_URL}{norad}");
    match get_text(&url, &[]).await {
        Err(e) => src(format!("連線失敗：{e}"), url, Map::new()),
        Ok((c, _)) if c != 200 => src(format!("HTTP {c}"), url, Map::new()),
        Ok((_, page)) => {
            let f = parse_n2yo(&page);
            if let Some(n) = f.get("NORAD").and_then(Value::as_str) {
                if n != norad.to_string() { return src(format!("頁面編號不符（{n}）"), url, Map::new()); }
            }
            let st = if f.is_empty() { "解析失敗" } else { "ok" };
            src(st, url, f)
        }
    }
}

async fn fetch_keeptrack(norad: u32) -> Value {
    let page = format!("{KT_PAGE_URL}{norad}");
    let key = std::env::var("KEEPTRACK_API_KEY").unwrap_or_default().trim().to_string();
    if !key.is_empty() {
        let url = format!("{KT_API_URL}{norad}");
        return match get_text(&url, &[("Accept", "application/json"), ("X-API-Key", &key)]).await {
            Err(e) => src(format!("連線失敗：{e}"), page, Map::new()),
            Ok((c, _)) if c != 200 => src(format!("API HTTP {c}"), page, Map::new()),
            Ok((_, body)) => {
                let d: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let d = if d.is_object() { d.get("data").cloned().unwrap_or(d) } else { Value::Null };
                let mut f = Map::new();
                for (k, lab) in KT_FIELDS {
                    let s = match d.get(k) {
                        None | Some(Value::Null) => continue,
                        Some(Value::String(s)) if s.is_empty() => continue,
                        Some(Value::Array(a)) if a.is_empty() => continue,
                        Some(Value::Object(o)) if o.is_empty() => continue,
                        Some(Value::String(s)) => s.trim().to_string(),
                        Some(v) => py_str(v),
                    };
                    f.insert(lab.into(), Value::String(s));
                }
                src("ok（v4 API）", page, f)
            }
        };
    }
    match get_text(&page, &[]).await {
        Err(e) => src(format!("連線失敗：{e}"), page, Map::new()),
        Ok((c, body)) => {
            let challenged = CHALLENGE.iter().any(|x| body.contains(x));
            if c == 200 && !challenged {
                let f = parse_keeptrack_page(&flat_text(&body));
                let st = if f.is_empty() { "網頁無可解析欄位" } else { "ok（網頁）" };
                return src(st, page, f);
            }
            let st = if challenged { "網頁受 Cloudflare 驗證保護".to_string() } else { format!("網頁 HTTP {c}") };
            src(st + "；請設定 KEEPTRACK_API_KEY 使用官方 v4 API", page, Map::new())
        }
    }
}

/// Python str()：數字、布林照 Python 寫法
fn py_str(v: &Value) -> String {
    match v {
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

// ── 解析 ──────────────────────────────────────────────────────────────────

/// html.unescape(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", t))).strip()
pub fn flat_text(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            // <[^>]+>：至少一個非 '>' 字元後接 '>'
            let rest: String = chars.clone().take_while(|&x| x != '>').collect();
            let closed = chars.clone().nth(rest.chars().count()) == Some('>');
            if !rest.is_empty() && closed {
                for _ in 0..=rest.chars().count() { chars.next(); }
                s.push(' ');
                continue;
            }
        }
        s.push(c);
    }
    let mut out = String::with_capacity(s.len());
    let mut ws = false;
    for c in s.chars() {
        if c.is_whitespace() { if !ws { out.push(' '); } ws = true; } else { out.push(c); ws = false; }
    }
    unescape(&out).trim().to_string()
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        if b[i] == b'&' {
            if let Some(end) = s[i + 1..].find(';').filter(|&e| e > 0 && e <= 10) {
                let ent = &s[i + 1..i + 1 + end];
                let rep = match ent {
                    "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'),
                    "apos" | "#39" => Some('\''), "nbsp" => Some('\u{a0}'), "deg" => Some('°'), "sup2" => Some('²'),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
                    _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                    _ => None,
                };
                if let Some(c) = rep { out.push(c); i += end + 2; continue; }
            }
        }
        let c = s[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn n2yo_field(flat: &str, key: &str) -> Option<String> {
    let mut from = 0;
    while let Some(off) = flat[from..].find(key) {
        let k0 = from + off;
        from = k0 + key.len();
        let mut p = from;
        let rest = &flat[p..];
        let ws1 = rest.len() - rest.trim_start().len();
        p += ws1;
        if !flat[p..].starts_with(':') { continue; }
        p += 1;
        let rest = &flat[p..];
        p += rest.len() - rest.trim_start().len();
        // (.+?)(?=\s+(?:STOP))：最短內容（至少 1 字元），其後為空白＋停止詞
        let content = &flat[p..];
        let mut found = None;
        for (ci, c) in content.char_indices().skip(1) {
            if !c.is_whitespace() { continue; }
            let after = content[ci..].trim_start();
            if N2YO_STOP.iter().any(|w| after.starts_with(w)) { found = Some(ci); break; }
        }
        if let Some(ci) = found {
            let g = &content[..ci];
            if !g.trim().is_empty() && g.chars().count() <= 120 { return Some(g.trim().to_string()); }
            return None;
        }
    }
    None
}

pub fn parse_n2yo(page: &str) -> Map<String, Value> {
    let flat = flat_text(page);
    let mut out = Map::new();
    // Track (.{1,60}?) now!
    let mut from = 0;
    'outer: while let Some(off) = flat[from..].find("Track ") {
        let g0 = from + off + "Track ".len();
        from = from + off + 1;
        for (n, (ci, _)) in flat[g0..].char_indices().skip(1).enumerate() {
            if n >= 60 { break; }
            if flat[g0 + ci..].starts_with(" now!") {
                out.insert("名稱".into(), Value::String(flat[g0..g0 + ci].trim().to_string()));
                break 'outer;
            }
        }
    }
    for (key, lab) in N2YO_KEYS {
        if let Some(v) = n2yo_field(&flat, key) { out.insert(lab.into(), Value::String(v)); }
    }
    out
}

fn parse_num(s: &str) -> Option<(&str, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') { i += 1; }
    let st = i;
    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') { i += 1; }
    (i > st).then(|| (&s[..i], i))
}

fn ws_len(s: &str) -> usize { s.len() - s.trim_start().len() }

pub fn parse_keeptrack_page(text: &str) -> Map<String, Value> {
    let mut out = Map::new();
    // Apogee\s+([+-]?[\d.]+)\s*km,\s*perigee\s+([+-]?[\d.]+)\s*km\s+across the window
    let mut from = 0;
    while let Some(off) = text[from..].find("Apogee") {
        let mut p = from + off + 6;
        from = p;
        let m = (|| {
            let w = ws_len(&text[p..]); if w == 0 { return None; } p += w;
            let (a, n) = parse_num(&text[p..])?; p += n;
            p += ws_len(&text[p..]);
            if !text[p..].starts_with("km,") { return None; } p += 3;
            p += ws_len(&text[p..]);
            if !text[p..].starts_with("perigee") { return None; } p += 7;
            let w = ws_len(&text[p..]); if w == 0 { return None; } p += w;
            let (q, n) = parse_num(&text[p..])?; p += n;
            p += ws_len(&text[p..]);
            if !text[p..].starts_with("km") { return None; } p += 2;
            let w = ws_len(&text[p..]); if w == 0 { return None; } p += w;
            text[p..].starts_with("across the window").then(|| (a.to_string(), q.to_string()))
        })();
        if let Some((a, q)) = m {
            out.insert("高度變化摘要".into(), Value::String(format!("遠地點 {a} km、近地點 {q} km（整個時窗）")));
            break;
        }
    }
    // \b{key}\s*[:\n]\s*([^\n]+)
    for (key, lab) in [("Owner", "營運者"), ("Country", "國家"), ("Type", "物件類型"), ("Launch Vehicle", "運載火箭"),
                       ("Launch Site", "發射場"), ("RCS", "雷達截面積 RCS")] {
        let mut from = 0;
        while let Some(off) = text[from..].find(key) {
            let k0 = from + off;
            from = k0 + key.len();
            let boundary = text[..k0].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if !boundary { continue; }
            let mut p = from;
            p += text[p..].len() - text[p..].trim_start_matches([' ', '\t', '\r', '\x0b', '\x0c']).len();
            if !(text[p..].starts_with(':') || text[p..].starts_with('\n')) { continue; }
            p += 1;
            p += ws_len(&text[p..]);
            let line = text[p..].split('\n').next().unwrap_or("");
            if line.is_empty() { continue; }
            out.insert(lab.into(), Value::String(line.trim().to_string()));
            break;
        }
    }
    out
}

/// info_rows：合併兩來源成 [欄位, 值, 來源]；同欄位兩邊值相同只留 KeepTrack 那列
pub fn info_rows(info: Option<&Value>) -> Vec<[String; 3]> {
    let Some(info) = info else { return Vec::new() };
    let mut rows: Vec<[String; 3]> = Vec::new();
    let mut seen: std::collections::HashMap<String, String> = Default::default();
    for s in ["KeepTrack", "N2YO"] {
        let Some(f) = info["sources"][s]["fields"].as_object() else { continue };
        for (k, v) in f {
            if k == "TLE" || k == "NORAD" { continue; }
            let v = v.as_str().map(str::to_string).unwrap_or_else(|| py_str(v));
            if seen.get(k) == Some(&v) { continue; }
            seen.entry(k.clone()).or_insert_with(|| v.clone());
            rows.push([k.clone(), v, s.to_string()]);
        }
    }
    let rank = |k: &str| ORDER.iter().position(|x| *x == k).unwrap_or(99);
    rows.sort_by(|a, b| (rank(&a[0]), &a[2]).cmp(&(rank(&b[0]), &b[2])));
    rows
}

/// 查詢狀態句：「查詢狀態（fetched_at）：[N2YO](url) ok；[KeepTrack](url) …。外部資料僅供識別參考…」
pub fn status_line(info: &Value) -> String {
    let parts: Vec<String> = info["sources"].as_object().map(|m| m.iter().map(|(k, v)| {
        format!("[{k}]({}) {}", v["url"].as_str().unwrap_or(""), v["status"].as_str().unwrap_or(""))
    }).collect()).unwrap_or_default();
    format!("查詢狀態（{}）：{}。外部資料僅供識別參考，與本報表 TLE 分析結果無關。",
            info["fetched_at"].as_str().unwrap_or(""), parts.join("；"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n2yo_parse() {
        let page = r#"<html><h1>Track TOPEX/POSEIDON now!</h1><div><b>NORAD ID</b>: 22076 <br/>
            <b>Int'l Code</b>: 1992-052A<br/><b>Perigee</b>: 1,330.4 km<br/><b>Apogee</b>: 1,346.6 km<br/>
            <b>Launch date</b>: <a href="x">August 10, 1992</a><br/><b>Source</b>: United States (US)<br/>
            <b>Launch site</b>: FRENCH GUIANA (FRGUI) <br/> Your satellite &amp; more <b>Two Line</b> Element</div>"#;
        let f = parse_n2yo(page);
        assert_eq!(f["名稱"], "TOPEX/POSEIDON");
        assert_eq!(f["NORAD"], "22076");
        assert_eq!(f["國際編目號"], "1992-052A");
        assert_eq!(f["發射日期"], "August 10, 1992");
        assert_eq!(f["來源國"], "United States (US)");
        assert_eq!(f["發射場"], "FRENCH GUIANA (FRGUI)");
        assert_eq!(f["近地點"], "1,330.4 km");
        assert!(!f.contains_key("再入日期"));
    }

    #[test]
    fn keeptrack_and_rows() {
        let t = flat_text("<p>Apogee +5 km, perigee +3 km across the window.</p>");
        let f = parse_keeptrack_page(&t);
        assert_eq!(f["高度變化摘要"], "遠地點 +5 km、近地點 +3 km（整個時窗）");
        let info = json!({"fetched_at": "2026-11-18T09:15Z", "sources": {
            "N2YO": {"status": "ok", "url": "u1", "fields": {"名稱": "A", "NORAD": "1", "發射場": "X"}},
            "KeepTrack": {"status": "ok", "url": "u2", "fields": {"名稱": "A", "高度變化摘要": "s"}}}});
        let r = info_rows(Some(&info));
        assert_eq!(r, vec![["名稱".to_string(), "A".into(), "KeepTrack".into()],
                           ["發射場".to_string(), "X".into(), "N2YO".into()],
                           ["高度變化摘要".to_string(), "s".into(), "KeepTrack".into()]]);
        assert_eq!(name_of(&info).as_deref(), Some("A"));
        assert!(status_line(&info).contains("[N2YO](u1) ok"));
    }
}

#[cfg(test)]
mod live_tests {
    /// 以實際存下的 N2YO 頁面比對 Python parse_n2yo：SAT_INFO_HTML＝頁面檔、SAT_INFO_PY＝Python 結果 JSON
    #[test]
    #[ignore]
    fn n2yo_saved_page_matches_python() {
        let (Ok(h), Ok(p)) = (std::env::var("SAT_INFO_HTML"), std::env::var("SAT_INFO_PY")) else { return };
        let got = super::parse_n2yo(&std::fs::read_to_string(h).unwrap());
        let want: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        assert_eq!(serde_json::Value::Object(got), serde_json::Value::Object(want));
    }
}
