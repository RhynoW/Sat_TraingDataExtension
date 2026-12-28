//! HF 遠端 Parquet 模式（對應 Python maneuver_app 的 `_bootstrap_db`／`_build_hf_stub`）。
//!
//! 設定 `HF_DATASET_REPO`（例：`RhynoWu/starlink-maneuver-db`）時，在資料目錄建立只含 VIEW 定義的
//! stub DuckDB（`HF_STUB_PATH`，預設 `{資料目錄}/DB/space_hf.duckdb`），VIEW 指向
//! `hf://datasets/<repo>/...` 的 Parquet；查詢時 httpfs 依 row-group 統計只抓需要的區塊，不落地資料。
//! 佈局須與 export_to_hf_parquet.py 一致。`HF_TOKEN` 存在時建立持久化 secret（讀 private dataset）。
//! 另建 `satcat` VIEW（取自 catalog 的名稱），讓既有名稱查詢不必改寫；衛星清單改讀 catalog
//! （避免對約 2,000 萬列的 raw_tle_archive 做 DISTINCT）。
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const LAYOUT: [(&str, &str, bool); 7] = [
    ("raw_tle_archive", "raw_tle_archive/**/*.parquet", true),
    ("catalog", "catalog.parquet", true),
    ("sat_n2yo_metadata", "sat_n2yo_metadata/**/*.parquet", false),
    ("maneuver_labels", "maneuver_labels/**/*.parquet", false),
    ("conjunction_events", "conjunction_events/**/*.parquet", false),
    ("training_samples", "training_samples/**/*.parquet", false),
    ("training_samples_plan_b", "training_samples_plan_b/**/*.parquet", false),
];

pub fn repo() -> Option<String> {
    std::env::var("HF_DATASET_REPO").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn stub_path(home: &Path) -> PathBuf {
    std::env::var_os("HF_STUB_PATH").map(PathBuf::from).unwrap_or_else(|| home.join("DB").join("space_hf.duckdb"))
}

/// 本程序第一次呼叫時建立／更新 stub，之後回傳同一路徑；失敗回 None（呼叫端退回本機 DB）
pub fn stub(home: &Path) -> Option<PathBuf> {
    static S: OnceLock<Option<PathBuf>> = OnceLock::new();
    S.get_or_init(|| {
        let repo = repo()?;
        let p = stub_path(home);
        match build_stub(&p, &repo) {
            Ok(()) => { eprintln!("[maneuver] HF 遠端模式：{repo} → {}", p.display()); Some(p) }
            Err(e) => { eprintln!("[maneuver] HF 遠端 stub 建立失敗：{e:#}"); None }
        }
    }).clone()
}

/// 是否為 HF stub（衛星清單改讀 catalog）
pub fn is_stub(db: &Path) -> bool {
    repo().is_some() && db.file_name().is_some_and(|f| {
        std::env::var_os("HF_STUB_PATH").map(PathBuf::from).and_then(|p| p.file_name().map(|x| x.to_os_string()))
            .map_or(f == "space_hf.duckdb", |x| f == x)
    })
}

fn build_stub(p: &Path, repo: &str) -> anyhow::Result<()> {
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    let base = format!("hf://datasets/{repo}");
    let con = duckdb::Connection::open(p)?;
    con.execute_batch("INSTALL httpfs; LOAD httpfs;")?;
    if let Ok(tok) = std::env::var("HF_TOKEN") {
        let tok = tok.trim();
        if !tok.is_empty() {
            if let Err(e) = con.execute("CREATE OR REPLACE PERSISTENT SECRET hf_token (TYPE huggingface, TOKEN ?)", [tok]) {
                eprintln!("[maneuver] HF secret 建立失敗：{e}");
            }
        }
    }
    for (view, rel, required) in LAYOUT {
        let url = format!("{base}/{rel}").replace('\'', "''");
        let sql = format!("CREATE OR REPLACE VIEW {view} AS SELECT * FROM read_parquet('{url}', union_by_name=true)");
        if let Err(e) = con.execute_batch(&sql) {
            if required { anyhow::bail!("必要表 {view} 建 VIEW 失敗（{url}）：{e}"); }
        }
    }
    // 名稱：catalog.name → satcat VIEW（既有 satellite_name／name_rows 直接可用）
    con.execute_batch("CREATE OR REPLACE VIEW satcat AS SELECT norad_id, name FROM catalog")?;
    Ok(())
}
