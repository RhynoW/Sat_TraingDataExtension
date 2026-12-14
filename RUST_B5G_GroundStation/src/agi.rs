//! AGI STK DataUpdate.zip 自動抓取（做法同 RUST_SatDashboard stkdata.rs，精簡成「目前＋前一版」）。
//!
//! - 啟動時與之後每 6 小時：HEAD 取 Last-Modified／Content-Length，再讀同目錄 `.sha256`；和已收的版本不同才下載
//! - 下載到 `agi\DataUpdate.zip.part`，檢查 zip 檔頭、大小上限與 SHA-256（AGI 有公布時）後才換上；舊版移到 `agi\previous\`
//! - 解析 `Databases/Satellite/stkAllTLE.tce`（TLE）與 `stkAllTLE.sd`（名稱，固定欄寬：NORAD 5、通用名 15）
//! - 只在本機使用，不轉發（DataUpdate 是給有授權的 STK 使用者用的）

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_BYTES: u64 = 512 * 1024 * 1024;
const FILE: &str = "DataUpdate.zip";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    pub size: u64,
    pub sha256: String,
    pub sha_verified: bool,
    pub last_modified: Option<String>,
    pub url: String,
    pub downloaded_at: String,
    #[serde(default)]
    pub tle_count: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub running: bool,
    pub message: String,
    pub done: u64,
    pub total: u64,
    pub last_check: Option<String>,
}

pub static STATUS: once_cell::sync::Lazy<Mutex<Status>> = once_cell::sync::Lazy::new(|| Mutex::new(Status::default()));

fn set(f: impl FnOnce(&mut Status)) {
    f(&mut STATUS.lock());
}

pub fn meta_path(dir: &Path) -> PathBuf {
    dir.join("meta.json")
}

pub fn load_meta(dir: &Path) -> Option<Meta> {
    std::fs::read(meta_path(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// (NORAD → (名稱, l1, l2))
pub type Catalog = HashMap<u32, (String, String, String)>;

pub fn read_catalog(dir: &Path) -> anyhow::Result<Catalog> {
    let f = std::fs::File::open(dir.join(FILE))?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(f))?;
    let mut read = |name: &str| -> anyhow::Result<String> {
        let mut e = z.by_name(name)?;
        let mut b = Vec::new();
        e.read_to_end(&mut b)?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    };
    let tce = read("Databases/Satellite/stkAllTLE.tce")?;
    let sd = read("Databases/Satellite/stkAllTLE.sd").unwrap_or_default();
    Ok(parse(&tce, &sd))
}

pub fn parse(tce: &str, sd: &str) -> Catalog {
    let mut names: HashMap<u32, String> = HashMap::new();
    for l in sd.lines() {
        let Some(n) = l.get(..5).and_then(|x| x.trim().parse::<u32>().ok()) else { continue };
        let nm = l.get(5..20.min(l.len())).unwrap_or("").trim().to_string();
        names.insert(n, nm);
    }
    crate::tle::parse_tle_text(tce)
        .into_iter()
        .map(|(n, title, l1, l2)| {
            let name = names.remove(&n).filter(|s| !s.is_empty()).unwrap_or(title);
            (n, (name, l1, l2))
        })
        .collect()
}

fn parse_sha_file(s: &str) -> Option<String> {
    let h = s.split_whitespace().next()?.to_ascii_lowercase();
    (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then_some(h)
}

/// 檢查並（必要時）下載新版。回傳 (是否有新版, 訊息)
pub async fn check(dir: &Path, url: &str, client: &reqwest::Client) -> anyhow::Result<(bool, String)> {
    {
        let mut s = STATUS.lock();
        if s.running {
            anyhow::bail!("已有一個 AGI 檢查正在進行");
        }
        s.running = true;
        s.message = "檢查中…".into();
        s.done = 0;
        s.total = 0;
    }
    let r = check_inner(dir, url, client).await;
    set(|s| {
        s.running = false;
        s.last_check = Some(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        s.message = match &r {
            Ok((_, m)) => m.clone(),
            Err(e) => format!("失敗：{e}"),
        };
    });
    r
}

async fn check_inner(dir: &Path, url: &str, client: &reqwest::Client) -> anyhow::Result<(bool, String)> {
    std::fs::create_dir_all(dir)?;
    let head = client.head(url).send().await?;
    if !head.status().is_success() {
        anyhow::bail!("{url} 回應 {}", head.status());
    }
    let hd = head.headers();
    let last_mod: Option<String> = hd
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| DateTime::parse_from_rfc2822(v).ok())
        .map(|d| d.with_timezone(&Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    let length = hd.get(reqwest::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if length.is_some_and(|n| n > MAX_BYTES) {
        anyhow::bail!("檔案過大（{} MB），不下載", length.unwrap_or(0) >> 20);
    }
    let sha_remote = match client.get(format!("{url}.sha256")).send().await {
        Ok(r) if r.status().is_success() => r.text().await.ok().and_then(|t| parse_sha_file(&t)),
        _ => None,
    };
    if let Some(m) = load_meta(dir) {
        let same = match &sha_remote {
            Some(h) => &m.sha256 == h,
            None => m.last_modified.is_some() && m.last_modified == last_mod && Some(m.size) == length,
        };
        if same && dir.join(FILE).exists() {
            return Ok((false, format!("已是最新版本（AGI 發布 {}）", m.last_modified.unwrap_or_default())));
        }
    }

    let part = dir.join(format!("{FILE}.part"));
    let (size, sha) = match download(url, &part, length, client).await {
        Ok(x) => x,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    if let Some(h) = &sha_remote {
        if h != &sha {
            let _ = std::fs::remove_file(&part);
            anyhow::bail!("SHA-256 與 AGI 公布值不符，已捨棄");
        }
    }
    // 先確認新檔可解析再換上
    let tmpdir = dir.join("incoming");
    let _ = std::fs::remove_dir_all(&tmpdir);
    std::fs::create_dir_all(&tmpdir)?;
    std::fs::rename(&part, tmpdir.join(FILE))?;
    let cat = match read_catalog(&tmpdir) {
        Ok(c) if !c.is_empty() => c,
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&tmpdir);
            anyhow::bail!("DataUpdate.zip 內沒有 TLE")
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmpdir);
            anyhow::bail!("DataUpdate.zip 無法解析：{e}")
        }
    };
    let prev = dir.join("previous");
    if dir.join(FILE).exists() {
        let _ = std::fs::remove_dir_all(&prev);
        std::fs::create_dir_all(&prev)?;
        let _ = std::fs::rename(dir.join(FILE), prev.join(FILE));
        let _ = std::fs::rename(meta_path(dir), meta_path(&prev));
    }
    std::fs::rename(tmpdir.join(FILE), dir.join(FILE))?;
    let _ = std::fs::remove_dir_all(&tmpdir);
    let meta = Meta {
        size,
        sha256: sha,
        sha_verified: sha_remote.is_some(),
        last_modified: last_mod.clone(),
        url: url.to_string(),
        downloaded_at: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        tle_count: cat.len(),
    };
    crate::config::write_atomic(&meta_path(dir), &serde_json::to_vec_pretty(&meta)?)?;
    Ok((true, format!("已下載新版（AGI 發布 {}，{:.1} MB，{} 筆 TLE）", last_mod.unwrap_or_default(), size as f64 / 1048576.0, cat.len())))
}

async fn download(url: &str, part: &Path, length: Option<u64>, client: &reqwest::Client) -> anyhow::Result<(u64, String)> {
    let mut resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("{url} 回應 {}", resp.status());
    }
    let total = length.or(resp.content_length()).unwrap_or(0);
    set(|s| {
        s.total = total;
        s.message = "下載中…".into();
    });
    let mut f = std::fs::File::create(part)?;
    let mut h = Sha256::new();
    let mut done = 0u64;
    let mut head: Vec<u8> = Vec::with_capacity(4);
    while let Some(chunk) = resp.chunk().await? {
        if head.len() < 4 {
            head.extend(chunk.iter().take(4 - head.len()));
        }
        done += chunk.len() as u64;
        if done > MAX_BYTES {
            anyhow::bail!("檔案過大，已中止");
        }
        h.update(&chunk);
        f.write_all(&chunk)?;
        set(|s| s.done = done);
    }
    f.flush()?;
    drop(f);
    if total > 0 && done != total {
        anyhow::bail!("下載不完整：{done} / {total} bytes");
    }
    if head != b"PK\x03\x04" {
        anyhow::bail!("下載內容不是 zip 檔");
    }
    Ok((done, h.finalize().iter().map(|b| format!("{b:02x}")).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tce_sd() {
        let tce = "1 42920U 17049A   26347.50000000  .00000100  00000-0  20000-4 0  9990\n2 42920  98.2800 100.0000 0001000  90.0000 270.0000 14.50000000 99990\n";
        let sd = "42920FORMOSAT-5      FORMOSAT-5     2017-049A  TW\n";
        let c = parse(tce, sd);
        assert_eq!(c[&42920].0, "FORMOSAT-5");
        assert_eq!(parse_sha_file(&format!("{}  DataUpdate.zip", "a".repeat(64))), Some("a".repeat(64)));
    }
}
