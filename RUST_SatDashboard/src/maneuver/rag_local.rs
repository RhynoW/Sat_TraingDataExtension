//! 內建 RAG（單機版、不聯網）：llama.cpp `llama-server` 旁掛提供 Breeze2 生成與 bge-m3 向量，
//! 檢索、向量庫、提示詞都在 Rust。回應格式與 SSA-RAG `/ask` 相同（answer／confidence／sources），
//! 工具頁 ⑧ 問答與 F 節自動解說不需改動即可切換。
//!
//! 設定（環境變數）：
//! - `SATDASH_LLM_URL`（預設 http://127.0.0.1:8081）：生成模型（OpenAI 相容 /v1/chat/completions）
//! - `SATDASH_EMBED_URL`（預設 http://127.0.0.1:8082）：向量模型（/v1/embeddings，llama-server --embedding）
//! - `SATDASH_RAG_INDEX`：索引檔；未設時往上層找 `DB/rag_index.bin`
//! - 旁掛自動啟動（可選）：`SATDASH_LLAMA_SERVER`（llama-server 執行檔）、`SATDASH_LLM_MODEL`、`SATDASH_EMBED_MODEL`、
//!   `SATDASH_LLM_NGL`（GPU 層數，預設 99）、`SATDASH_LLM_CTX`（預設 8192）
//!
//! 索引：`SatDashboard rag-index --src <資料夾或檔案>… [--topic t] [--out DB/rag_index.bin]`，
//! 讀 .md／.txt，依標題與段落切塊（約 450 字），向量正規化後以餘弦相似度暴力搜尋。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const MAGIC: &[u8; 8] = b"SDRAG1\0\0";
const TARGET_CHARS: usize = 450;
const MAX_CHARS: usize = 900;
const TOP_K: usize = 5;
/// 低於此相似度的段落不採用；全部低於時直接回「資料不足」
const MIN_SCORE: f32 = 0.40;

/// Breeze2 官方預設系統提示詞（GGUF 內為 Llama 3.2 標準模板，未帶此句）
const SYS_BREEZE: &str = "You are a helpful AI assistant built by MediaTek Research. The user you are helping speaks Traditional Chinese and comes from Taiwan.";
const SYS_RULES: &str = "你是太空態勢感知（SSA）與衛星軌道機動偵測的知識助理，根據使用者提供的「參考資料」回答問題。";
/// 規則放在問題旁（3B 模型對靠近問題的指示遵循較好）
const RULES_ZH: &str = "回答規則：\n\
1. 使用繁體中文（台灣用語）。\n\
2. 根據參考資料回答；參考資料只要有部分相關，就用相關部分回答。只有參考資料完全沒有相關內容時，才回答「資料不足」。\n\
3. 不要加入參考資料以外的數字、日期、名稱；參考資料只回答一部分時，說明缺少的部分。\n\
4. 句末標註參考資料編號，例如 [1]、[2]。\n\
5. 先給一句結論，再列 2–4 點重點；每點不重複。";
const RULES_EN: &str = "Rules:\n\
1. Answer in English.\n\
2. Base the answer on the reference material; if it is only partly relevant, answer from the relevant part. Say \"Insufficient information\" only if nothing in it is relevant.\n\
3. Do not add numbers, dates or names that are not in the reference material; if it answers only part of the question, say what is missing.\n\
4. Cite reference numbers at the end of sentences, e.g. [1], [2].\n\
5. Give a one-sentence conclusion, then 2–4 non-repeating points.";
const RULES_JA: &str = "回答ルール：\n\
1. 日本語で回答してください。\n\
2. 参考資料に基づいて回答し、一部でも関連があればその部分から回答してください。まったく関連がない場合のみ「資料不足」と答えてください。\n\
3. 参考資料にない数字・日付・名称を加えないでください。一部しか答えられない場合は、不足している点を述べてください。\n\
4. 文末に参考資料の番号を付けてください（例：[1]、[2]）。\n\
5. 結論を一文で述べ、重複しない要点を 2〜4 点挙げてください。";

/// 解說模式（F 節自動解說）：narrative 的數據＋固定三段範本（3B 模型需要明確格式，否則會照抄輸入）
const EXPLAIN_TASK: &str = "請用繁體中文（台灣用語）寫三段，照下面格式，每段 2～3 句：\n\
【可直接觀察】只重述偵測結果裡最重要的數字（不要逐條列出全部事件）。\n\
【待驗證解釋】列出可能原因（例如大氣阻力、資料品質、TLE 擬合限制、主動機動），不要排序、不要下結論。\n\
【建議複核】說明還需要哪些資料或比對才能確認（例如營運者公告、精密星曆、相鄰 TLE），不要給操作指令。\n\
不要重複偵測結果原文，不要寫其他段落，不要使用背景知識裡其他衛星的數字。";

/// 提問語言：含假名→ja；幾乎全 ASCII→en；其餘 zh
pub fn detect_lang(q: &str) -> &'static str {
    if q.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) { return "ja"; }
    let n = q.chars().filter(|c| !c.is_whitespace()).count().max(1);
    let ascii = q.chars().filter(|c| c.is_ascii() && !c.is_whitespace()).count();
    if ascii * 10 >= n * 9 { "en" } else { "zh" }
}

/// 參考文獻、外部事件來源等段落不入索引（檢索時常排擠內文）
fn is_reference_heading(h: &str) -> bool {
    let last = h.rsplit(" > ").next().unwrap_or(h);
    ["外部事件來源", "參考文獻", "延伸閱讀", "資料來源", "References", "Sources", "Further reading", "参考文献", "出典"]
        .iter().any(|k| last.contains(k))
}

/// 去掉模型輸出中重複的行（小模型偶發的重複迴圈）
pub fn dedupe_lines(s: &str) -> String {
    let norm = |l: &str| l.trim().trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '、' | '-' | '*' | ' ' | '）' | ')')).trim().to_string();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for l in s.lines() {
        let k = norm(l);
        if k.chars().count() >= 8 && !seen.insert(k) { continue; }
        out.push(l);
    }
    out.join("\n").trim().to_string()
}

pub fn llm_url() -> String {
    std::env::var("SATDASH_LLM_URL").unwrap_or_else(|_| "http://127.0.0.1:8081".into()).trim_end_matches('/').to_string()
}

pub fn embed_url() -> String {
    std::env::var("SATDASH_EMBED_URL").unwrap_or_else(|_| "http://127.0.0.1:8082".into()).trim_end_matches('/').to_string()
}

/// 索引檔位置（存在才回傳）
pub fn index_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SATDASH_RAG_INDEX") {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    super::api::find_csv(None, "DB/rag_index.bin")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Chunk {
    pub source: String,
    pub topic: String,
    /// 內容語言（zh／en／ja）；舊索引沒有此欄時視為 zh
    #[serde(default = "zh")]
    pub lang: String,
    pub idx: usize,
    pub heading: String,
    pub text: String,
}

fn zh() -> String { "zh".into() }

#[derive(Serialize, Deserialize)]
struct Meta {
    dim: usize,
    model: String,
    created: String,
    chunks: Vec<Chunk>,
}

pub struct Index {
    pub dim: usize,
    pub model: String,
    pub created: String,
    pub chunks: Vec<Chunk>,
    /// 正規化後的向量（n × dim）
    pub vecs: Vec<f32>,
}

impl Index {
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let meta = serde_json::to_vec(&Meta { dim: self.dim, model: self.model.clone(), created: self.created.clone(), chunks: self.chunks.clone() })?;
        let mut out = Vec::with_capacity(16 + meta.len() + self.vecs.len() * 4);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(meta.len() as u64).to_le_bytes());
        out.extend_from_slice(&meta);
        for v in &self.vecs { out.extend_from_slice(&v.to_le_bytes()); }
        if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
        std::fs::write(path, out)?;
        Ok(())
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let b = std::fs::read(path)?;
        anyhow::ensure!(b.len() >= 16 && &b[..8] == MAGIC, "不是 RAG 索引檔：{}", path.display());
        let n = u64::from_le_bytes(b[8..16].try_into()?) as usize;
        anyhow::ensure!(b.len() >= 16 + n, "索引檔不完整");
        let m: Meta = serde_json::from_slice(&b[16..16 + n])?;
        let vb = &b[16 + n..];
        anyhow::ensure!(vb.len() == m.chunks.len() * m.dim * 4, "向量長度不符（{} 段 × {} 維）", m.chunks.len(), m.dim);
        let vecs = vb.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(Index { dim: m.dim, model: m.model, created: m.created, chunks: m.chunks, vecs })
    }

    /// 餘弦相似度前 k 名（查詢向量需已正規化）；topic 有指定且有該主題段落時只在其中搜尋
    /// lang 有指定且有該語言段落時只用同語言（小模型跨語言作答易忽略參考資料）
    pub fn search(&self, q: &[f32], topic: Option<&str>, lang: Option<&str>, k: usize) -> Vec<(usize, f32)> {
        let use_topic = topic.filter(|t| self.chunks.iter().any(|c| c.topic == *t));
        let use_lang = lang.filter(|l| self.chunks.iter().any(|c| c.lang == *l && use_topic.is_none_or(|t| c.topic == t)));
        let mut s: Vec<(usize, f32)> = (0..self.chunks.len())
            .filter(|&i| use_topic.is_none_or(|t| self.chunks[i].topic == t))
            .filter(|&i| use_lang.is_none_or(|l| self.chunks[i].lang == l))
            .map(|i| (i, dot(q, &self.vecs[i * self.dim..(i + 1) * self.dim])))
            .collect();
        s.sort_by(|a, b| b.1.total_cmp(&a.1));
        s.truncate(k);
        s
    }

    pub fn topics(&self) -> Vec<String> {
        let mut t: Vec<String> = self.chunks.iter().map(|c| c.topic.clone()).collect();
        t.sort();
        t.dedup();
        t
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 { v.iter_mut().for_each(|x| *x /= n); }
}

/// 索引快取（檔案修改時間變了就重讀）
fn cached_index() -> anyhow::Result<Option<std::sync::Arc<Index>>> {
    type Slot = Mutex<Option<(PathBuf, std::time::SystemTime, std::sync::Arc<Index>)>>;
    static C: OnceLock<Slot> = OnceLock::new();
    let Some(p) = index_path() else { return Ok(None) };
    let mt = std::fs::metadata(&p)?.modified()?;
    let mut g = C.get_or_init(Default::default).lock().unwrap();
    if let Some((pp, t, ix)) = g.as_ref() {
        if *pp == p && *t == mt { return Ok(Some(ix.clone())); }
    }
    let ix = std::sync::Arc::new(Index::load(&p)?);
    *g = Some((p, mt, ix.clone()));
    Ok(Some(ix))
}

pub fn available() -> bool {
    index_path().is_some()
}

// ── 切塊 ─────────────────────────────────────────────────────────────────────

/// Markdown／純文字切塊：追蹤 # 標題路徑；段落（空行分隔）累積到約 TARGET_CHARS 字；
/// 單一段落過長時依句號再切；相鄰塊重疊前一塊的最後一段（短於 200 字時）
pub fn chunk_text(text: &str) -> Vec<(String, String)> {
    let text = text.replace("\r\n", "\n");
    let mut heads: Vec<String> = Vec::new();
    let mut paras: Vec<(String, String)> = Vec::new(); // (heading 路徑, 段落)
    let mut buf: Vec<&str> = Vec::new();
    let path = |h: &Vec<String>| h.join(" > ");
    let flush = |buf: &mut Vec<&str>, heads: &Vec<String>, paras: &mut Vec<(String, String)>| {
        let p = buf.join("\n").trim().to_string();
        if !p.is_empty() && !p.starts_with("![") { paras.push((path(heads), p)); }
        buf.clear();
    };
    for line in text.lines() {
        let t = line.trim_start();
        let lvl = t.chars().take_while(|&c| c == '#').count();
        if (1..=4).contains(&lvl) && t[lvl..].starts_with(' ') {
            flush(&mut buf, &heads, &mut paras);
            heads.truncate(lvl - 1);
            while heads.len() < lvl - 1 { heads.push(String::new()); }
            heads.push(t[lvl..].trim().to_string());
            continue;
        }
        if t.is_empty() { flush(&mut buf, &heads, &mut paras); } else { buf.push(line); }
    }
    flush(&mut buf, &heads, &mut paras);
    // 過長段落依句號切開
    let mut pieces: Vec<(String, String)> = Vec::new();
    for (h, p) in paras {
        if p.chars().count() <= MAX_CHARS { pieces.push((h, p)); continue; }
        let mut cur = String::new();
        for ch in p.chars() {
            cur.push(ch);
            if matches!(ch, '。' | '！' | '？' | '\n') && cur.chars().count() >= TARGET_CHARS {
                pieces.push((h.clone(), std::mem::take(&mut cur)));
            }
        }
        if !cur.trim().is_empty() { pieces.push((h, cur)); }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let (mut cur_h, mut cur, mut last) = (String::new(), String::new(), String::new());
    for (h, p) in pieces {
        let n = cur.chars().count();
        if n > 0 && (h != cur_h || n + p.chars().count() > TARGET_CHARS) {
            out.push((cur_h.clone(), std::mem::take(&mut cur)));
            if h == cur_h && last.chars().count() < 200 { cur = last.clone() + "\n\n"; }
        }
        cur_h = h;
        cur.push_str(&p);
        cur.push_str("\n\n");
        last = p;
    }
    if !cur.trim().is_empty() { out.push((cur_h, cur)); }
    out.into_iter().map(|(h, t)| (h, t.trim().to_string())).filter(|(_, t)| t.chars().count() >= 20).collect()
}

// ── HTTP（OpenAI 相容）──────────────────────────────────────────────────────

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(std::time::Duration::from_secs(300)).build().expect("reqwest"))
}

async fn post_json(url: &str, body: &Value) -> anyhow::Result<Value> {
    let r = client().post(url).header("Content-Type", "application/json").body(body.to_string()).send().await?;
    let st = r.status();
    let t = r.text().await?;
    anyhow::ensure!(st.is_success(), "{url} 回應 {st}：{}", t.chars().take(300).collect::<String>());
    Ok(serde_json::from_str(&t)?)
}

async fn up(base: &str) -> bool {
    match client().get(format!("{base}/health")).timeout(std::time::Duration::from_secs(3)).send().await {
        Ok(r) => r.status().is_success(),
        Err(_) => false,
    }
}

/// 向量（已正規化）
pub async fn embed(texts: &[String]) -> anyhow::Result<Vec<Vec<f32>>> {
    let v = post_json(&format!("{}/v1/embeddings", embed_url()), &json!({"input": texts, "model": "embed"})).await?;
    let data = v["data"].as_array().ok_or_else(|| anyhow::anyhow!("向量服務回應缺 data"))?;
    let mut out: Vec<(usize, Vec<f32>)> = data.iter().enumerate().map(|(i, d)| {
        let idx = d["index"].as_u64().map(|x| x as usize).unwrap_or(i);
        let mut e: Vec<f32> = d["embedding"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
        normalize(&mut e);
        (idx, e)
    }).collect();
    out.sort_by_key(|x| x.0);
    anyhow::ensure!(out.len() == texts.len() && out.iter().all(|x| !x.1.is_empty()), "向量數量不符");
    Ok(out.into_iter().map(|x| x.1).collect())
}

pub async fn chat(messages: Value, max_tokens: u32) -> anyhow::Result<(String, String)> {
    let v = post_json(&format!("{}/v1/chat/completions", llm_url()),
                      &json!({"messages": messages, "temperature": 0.2, "max_tokens": max_tokens, "stream": false,
                              "repeat_penalty": 1.15, "repeat_last_n": 256})).await?;
    let txt = v["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string();
    let model = v["model"].as_str().unwrap_or("").to_string();
    Ok((txt, model))
}

// ── 問答 ─────────────────────────────────────────────────────────────────────

fn confidence(top: f32) -> &'static str {
    if top >= 0.62 { "high" } else if top >= 0.50 { "medium" } else { "low" }
}

fn file_name(s: &str) -> String {
    Path::new(s).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| s.to_string())
}

/// 檢索＋生成；回傳與 SSA-RAG /ask 相同欄位
pub async fn ask(question: &str, topic: Option<&str>) -> anyhow::Result<Value> {
    ask_mode(question, topic, false).await
}

/// explain＝true：F 節自動解說（narrative 含撰寫要求）
pub async fn ask_mode(question: &str, topic: Option<&str>, explain: bool) -> anyhow::Result<Value> {
    let ix = cached_index()?.ok_or_else(|| anyhow::anyhow!("找不到 RAG 索引（DB/rag_index.bin 或 SATDASH_RAG_INDEX）"))?;
    let q = embed(&[question.to_string()]).await?.remove(0);
    anyhow::ensure!(q.len() == ix.dim, "查詢向量 {} 維與索引 {} 維不符（向量模型不同？）", q.len(), ix.dim);
    let lang = detect_lang(question);
    let hits: Vec<(usize, f32)> = ix.search(&q, topic, Some(lang), TOP_K).into_iter().filter(|h| h.1 >= MIN_SCORE).collect();
    if hits.is_empty() {
        return Ok(json!({"answer": "資料不足：知識庫中找不到與此問題相關的內容。", "confidence": "low", "sources": [], "engine": "local"}));
    }
    let ctx: String = hits.iter().enumerate().map(|(n, (i, _))| {
        let c = &ix.chunks[*i];
        format!("[{}] 來源：{}｜{}\n{}", n + 1, file_name(&c.source), c.heading, c.text)
    }).collect::<Vec<_>>().join("\n\n");
    let user = if explain {
        // narrative 最後的撰寫要求改由固定範本取代；背景知識取前 3 段、各截 300 字
        let data: String = question.lines().filter(|l| !l.trim_start().starts_with("請分")).collect::<Vec<_>>().join("\n");
        let bg: String = hits.iter().take(3).map(|(i, _)| {
            let c = &ix.chunks[*i];
            format!("- {}：{}", c.heading.rsplit(" > ").next().unwrap_or(""), c.text.chars().take(300).collect::<String>().replace('\n', " "))
        }).collect::<Vec<_>>().join("\n");
        format!("偵測結果（系統輸出的候選事件，非已確認機動）：\n{data}\n\n背景知識（只用來說明可能原因）：\n{bg}\n\n{EXPLAIN_TASK}")
    } else {
        let (rules, qlabel) = match lang { "en" => (RULES_EN, "Question"), "ja" => (RULES_JA, "質問"), _ => (RULES_ZH, "問題") };
        format!("參考資料：\n\n{ctx}\n\n{rules}\n\n{qlabel}：{question}")
    };
    let msgs = json!([
        {"role": "system", "content": format!("{SYS_BREEZE}\n\n{SYS_RULES}")},
        {"role": "user", "content": user},
    ]);
    let (answer, model) = chat(msgs, 600).await?;
    let answer = dedupe_lines(&answer);
    let sources: Vec<Value> = hits.iter().map(|(i, s)| {
        let c = &ix.chunks[*i];
        json!({"file_name": file_name(&c.source), "chunk_index": c.idx, "score": s, "heading": c.heading})
    }).collect();
    Ok(json!({"answer": answer, "confidence": confidence(hits[0].1), "sources": sources, "engine": "local", "model": model}))
}

/// 健康狀態：索引＋兩個 llama-server 都在才算 ok
pub async fn health() -> Value {
    let ix = cached_index().ok().flatten();
    let (c, e) = (up(&llm_url()).await, up(&embed_url()).await);
    json!({
        "ok": ix.is_some() && c && e, "engine": "local", "url": "local",
        "llm_url": llm_url(), "embed_url": embed_url(), "llm_up": c, "embed_up": e,
        "index": ix.as_ref().map(|x| json!({"n_chunks": x.chunks.len(), "dim": x.dim, "model": x.model, "created": x.created,
                                             "path": index_path().map(|p| p.display().to_string())})),
        "topics": ix.as_ref().map(|x| x.topics()).unwrap_or_default(),
    })
}

// ── 建索引（CLI）────────────────────────────────────────────────────────────

fn collect_files(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_file() {
        if p.extension().is_some_and(|x| x == "md" || x == "txt") { out.push(p.to_path_buf()); }
    } else if let Ok(rd) = std::fs::read_dir(p) {
        let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        v.sort();
        for c in v { collect_files(&c, out); }
    }
}

/// `SatDashboard rag-index --src <路徑>…[--topic t][--out 檔][--append]`
pub async fn index_cli(args: &[String]) -> anyhow::Result<()> {
    let mut srcs: Vec<PathBuf> = Vec::new();
    let (mut topic, mut out, mut append) = ("general".to_string(), PathBuf::from("DB/rag_index.bin"), false);
    let mut lang_arg: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--src" => { i += 1; srcs.push(PathBuf::from(&args[i])); }
            "--topic" => { i += 1; topic = args[i].clone(); }
            "--out" => { i += 1; out = PathBuf::from(&args[i]); }
            "--append" => append = true,
            "--lang" => { i += 1; lang_arg = Some(args[i].clone()); }
            s => anyhow::bail!("未知參數：{s}（用法：rag-index --src <資料夾或檔案>… [--topic t] [--lang zh|en|ja] [--out DB/rag_index.bin] [--append]）"),
        }
        i += 1;
    }
    anyhow::ensure!(!srcs.is_empty(), "至少一個 --src");
    let mut files = Vec::new();
    for s in &srcs { collect_files(s, &mut files); }
    anyhow::ensure!(!files.is_empty(), "找不到 .md／.txt 檔");
    let mut chunks: Vec<Chunk> = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f)?;
        let src = f.display().to_string().replace('\\', "/");
        // 語言：--lang 指定，否則看路徑（…/en/…、…/ja/…）
        let lang = lang_arg.clone().unwrap_or_else(|| {
            if src.contains("/en/") { "en".into() } else if src.contains("/ja/") { "ja".into() } else { "zh".into() }
        });
        for (idx, (heading, t)) in chunk_text(&text).into_iter().enumerate() {
            if is_reference_heading(&heading) { continue; }
            chunks.push(Chunk { source: src.clone(), topic: topic.clone(), lang: lang.clone(), idx, heading, text: t });
        }
    }
    println!("{} 個檔案、{} 段；向量服務 {}", files.len(), chunks.len(), embed_url());
    anyhow::ensure!(up(&embed_url()).await, "向量服務未啟動：{}（llama-server -m bge-m3-q8_0.gguf --embedding --port 8082）", embed_url());
    let t0 = std::time::Instant::now();
    let mut vecs: Vec<f32> = Vec::with_capacity(chunks.len() * 1024);
    let mut dim = 0;
    for (b, batch) in chunks.chunks(16).enumerate() {
        // 向量輸入帶標題路徑，提高檢索命中
        let texts: Vec<String> = batch.iter().map(|c| if c.heading.is_empty() { c.text.clone() } else { format!("{}\n{}", c.heading, c.text) }).collect();
        for v in embed(&texts).await? { dim = v.len(); vecs.extend(v); }
        if b % 20 == 0 { println!("  {}/{} 段（{:.0} 秒）", (b + 1) * 16, chunks.len(), t0.elapsed().as_secs_f64()); }
    }
    let mut ix = Index { dim, model: "bge-m3".into(), created: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(), chunks, vecs };
    if append && out.is_file() {
        let old = Index::load(&out)?;
        anyhow::ensure!(old.dim == ix.dim, "既有索引 {} 維與新向量 {} 維不符", old.dim, ix.dim);
        let mut chunks = old.chunks;
        chunks.extend(ix.chunks);
        let mut vecs = old.vecs;
        vecs.extend(ix.vecs);
        ix = Index { chunks, vecs, ..ix };
    }
    ix.save(&out)?;
    println!("完成：{} 段 × {} 維 → {}（{:.0} 秒）", ix.chunks.len(), ix.dim, out.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

// ── 旁掛 llama-server（可選自動啟動）────────────────────────────────────────

static SIDECARS: Mutex<Vec<std::process::Child>> = Mutex::new(Vec::new());

/// 設了 SATDASH_LLAMA_SERVER 與模型路徑時啟動兩個 llama-server（只綁 127.0.0.1）；已在執行就略過
pub async fn spawn_sidecars() {
    let Ok(exe) = std::env::var("SATDASH_LLAMA_SERVER") else { return };
    let ngl = std::env::var("SATDASH_LLM_NGL").unwrap_or_else(|_| "99".into());
    let ctx = std::env::var("SATDASH_LLM_CTX").unwrap_or_else(|_| "8192".into());
    let port = |u: &str| u.rsplit(':').next().and_then(|p| p.trim_end_matches('/').parse::<u16>().ok());
    let jobs = [
        ("SATDASH_LLM_MODEL", llm_url(), vec!["-c".to_string(), ctx.clone(), "-ngl".into(), ngl.clone(), "--jinja".into()]),
        ("SATDASH_EMBED_MODEL", embed_url(), vec!["--embedding".into(), "-c".into(), "8192".into(), "-b".into(), "8192".into(), "-ub".into(), "8192".into(), "-ngl".into(), ngl.clone()]),
    ];
    for (var, url, extra) in jobs {
        let Ok(model) = std::env::var(var) else { continue };
        if up(&url).await { tracing::info!("llama-server 已在執行：{url}"); continue; }
        let Some(p) = port(&url) else { tracing::warn!("{url} 無法解析埠號"); continue };
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(["-m", &model, "--host", "127.0.0.1", "--port", &p.to_string()]).args(&extra)
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        match cmd.spawn() {
            Ok(c) => { tracing::info!("已啟動 llama-server（{var}）：{url}"); SIDECARS.lock().unwrap().push(c); }
            Err(e) => tracing::warn!("llama-server 啟動失敗（{exe}）：{e}"),
        }
    }
}

/// 關閉自己啟動的旁掛
pub fn stop_sidecars() {
    for mut c in SIDECARS.lock().unwrap().drain(..) {
        let _ = c.kill();
        let _ = c.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_refs_dedupe() {
        assert_eq!(detect_lang("What is the reentry guard?"), "en");
        assert_eq!(detect_lang("再入守門是什麼？"), "zh");
        assert_eq!(detect_lang("再突入ガードとは？"), "ja");
        assert_eq!(detect_lang("SSA 和 SDA 有什麼差別？"), "zh");
        assert!(is_reference_heading("第 12 章 > 本章外部事件來源"));
        assert!(!is_reference_heading("第 12 章 > 再入守門與其他層的分工"));
        assert_eq!(dedupe_lines("結論。\n1. 推力弧與滑行段交替出現。\n2. 推力弧與滑行段交替出現。\n3. 另一點內容在這裡。"),
                   "結論。\n1. 推力弧與滑行段交替出現。\n3. 另一點內容在這裡。");
    }

    #[test]
    fn chunking_keeps_headings_and_size() {
        let md = "# 第 5 章\n\n## 大氣阻力\n\n".to_string() + &"阻力使半長軸下降。".repeat(80) + "\n\n## 太空天氣\n\n地磁風暴使密度上升，衰減加快。這段文字夠長可以成為一個段落。\n";
        let c = chunk_text(&md);
        assert!(c.len() >= 2, "{c:?}");
        assert!(c.iter().all(|(_, t)| t.chars().count() <= MAX_CHARS + TARGET_CHARS));
        assert_eq!(c[0].0, "第 5 章 > 大氣阻力");
        assert_eq!(c.last().unwrap().0, "第 5 章 > 太空天氣");
    }

    #[test]
    fn index_roundtrip_and_search() {
        let mut v = vec![1.0f32, 0.0, 0.0, 0.6, 0.8, 0.0];
        normalize(&mut v[0..3]);
        let ix = Index { dim: 3, model: "t".into(), created: "c".into(), vecs: v, chunks: vec![
            Chunk { source: "a.md".into(), topic: "general".into(), lang: "zh".into(), idx: 0, heading: "h".into(), text: "x".into() },
            Chunk { source: "b.md".into(), topic: "tle".into(), lang: "en".into(), idx: 1, heading: "h".into(), text: "y".into() },
        ]};
        let p = std::env::temp_dir().join(format!("rag_ix_{}.bin", std::process::id()));
        ix.save(&p).unwrap();
        let ix2 = Index::load(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(ix2.chunks.len(), 2);
        let s = ix2.search(&[0.0, 1.0, 0.0], None, None, 2);
        assert_eq!(s[0].0, 1);
        assert!((s[0].1 - 0.8).abs() < 1e-6);
        assert_eq!(ix2.search(&[1.0, 0.0, 0.0], Some("tle"), None, 5).len(), 1);
        assert_eq!(ix2.search(&[1.0, 0.0, 0.0], Some("沒有"), None, 5).len(), 2);
        assert_eq!(ix2.search(&[1.0, 0.0, 0.0], None, Some("en"), 5)[0].0, 1);
        assert_eq!(ix2.search(&[1.0, 0.0, 0.0], None, Some("ja"), 5).len(), 2);
        assert_eq!(ix2.topics(), vec!["general".to_string(), "tle".to_string()]);
    }
}
