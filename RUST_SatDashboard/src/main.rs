//! ATRDC SatDashboard — Rust 單機版（Windows x86_64 / ARM64）
//!
//! 單一執行檔：內嵌前端（CesiumJS 3D 地球）+ axum 後端 + DuckDB 讀取 + 平行 SGP4。
//! 啟動後自動開啟瀏覽器；關閉主控台視窗或按 Ctrl+C 結束。

mod about;
mod ais;
mod api;
mod api_phase2;
mod assets;
mod auth;
mod classify;
mod config;
mod coverage;
mod games;
mod games_astro;
mod debris_engine;
mod ephemeris;
mod forecast;
mod games_debris;
mod games_mega;
mod games_war;
mod index;
mod lab;
mod lunar;
mod maneuver;
mod mission;
mod orbit_history;
mod phase2;
mod physics;
mod starlink;
mod stkdata;
mod story;
mod rpo;
mod satadmin;
mod seo;
mod suggest;
mod tasking;
mod changes;
mod obs;
mod orders;
mod public;
mod offline;
mod launch;
mod state;
mod tiles;
mod update;
mod userdata;

use std::net::SocketAddr;

use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Windows 10 舊版主控台（conhost）預設不解讀 ANSI 色碼，會印出「←[2m」之類亂碼：
    // 先嘗試開啟虛擬終端處理，失敗就改用無色輸出。
    #[cfg(windows)]
    let ansi_ok = nu_ansi_term::enable_ansi_support().is_ok();
    #[cfg(not(windows))]
    let ansi_ok = true;
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_env("LOG_LEVEL").unwrap_or_else(|_| EnvFilter::new("info")))
        .with_target(false)
        .with_ansi(ansi_ok && std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .init();

    // 子命令：SupGP 參考事件 × TLE L1 召回評估（P7），不啟動伺服器
    if std::env::args().nth(1).as_deref() == Some("supgp-eval") {
        return maneuver::api::supgp_eval_cli(std::env::args().skip(2).collect());
    }
    // 子命令：建內建 RAG 索引（需先啟動 bge-m3 的 llama-server --embedding）
    if std::env::args().nth(1).as_deref() == Some("rag-index") {
        return maneuver::rag_local::index_cli(&std::env::args().skip(2).collect::<Vec<_>>()).await;
    }
    let cfg = config::Config::from_args()?;
    public::init(cfg.public);
    println!("══════════════════════════════════════════════════════");
    println!(
        " ATRDC SatDashboard — Rust 單機版 v{}（版本日期 {}，{}）",
        about::VERSION,
        about::BUILD_DATE,
        std::env::consts::ARCH
    );
    println!(" 聯絡：{}（LinkedIn）{}", about::CONTACT_NAME, about::CONTACT_URL);
    println!("══════════════════════════════════════════════════════");
    if cfg.public {
        tracing::info!("公開網站模式：已停用單機版專用功能（任務規劃、拍攝排程、訂單、離線準備、STK 資料更新、帳號、線上更新、網路圖磚）");
    }
    tracing::info!("資料目錄：{}", cfg.home.display());
    match cfg.resolve_db() {
        Some(db) => tracing::info!("資料庫：{}", db.display()),
        None if cfg.update_auto => tracing::info!(
            "第一次執行：尚未有衛星資料庫，啟動後自動從 HuggingFace 下載（約 237 MB，一般網路約 1 分鐘）"
        ),
        None => tracing::warn!(
            "尚未有衛星資料庫：請在頁面右下角按「檢查更新」→「更新」下載，或以 --db 指定、放到 <資料目錄>\\DB\\"
        ),
    }

    update::cleanup_old_exe();
    let state = state::AppState::new(cfg.clone());
    {
        let st = state.clone();
        tokio::task::spawn_blocking(move || st.rebuild_index_now()).await?;
    }

    update::spawn_first_run(state.clone());
    update::spawn_auto_check(state.clone());
    if !state.cfg.public {
        stkdata::spawn_auto(state.clone());
        // 內建 RAG 的 llama-server 旁掛（設了 SATDASH_LLAMA_SERVER 才啟動）
        maneuver::rag_local::spawn_sidecars().await;
    }
    // 前端與 API 同源，不設 CORS（資安檢測 H-2）
    let setup_code = (!state.auth.enabled()).then(|| state.auth.setup_code());
    let app = api::router(state);

    // 埠被占用時往後找
    let host: std::net::IpAddr = cfg.host.parse()?;
    let mut listener = None;
    if let Some(pid) = cfg.restart_wait {
        // 線上更新後的重新啟動：等舊程式結束、釋出原埠（最多 15 秒）
        tracing::info!("等待舊版程式（PID {pid}）結束…");
        for _ in 0..60 {
            if let Ok(l) = tokio::net::TcpListener::bind(SocketAddr::new(host, cfg.port)).await {
                listener = Some(l);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }
    for p in cfg.port..cfg.port.saturating_add(20) {
        if listener.is_some() {
            break;
        }
        if let Ok(l) = tokio::net::TcpListener::bind(SocketAddr::new(host, p)).await {
            listener = Some(l);
            break;
        }
    }
    let listener = listener.ok_or_else(|| anyhow::anyhow!("埠 {}–{} 皆被占用", cfg.port, cfg.port + 19))?;
    let addr = listener.local_addr()?;
    let shown = if host.is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        addr.ip().to_string()
    };
    let url = format!("http://{shown}:{}/", addr.port());
    println!("\n  ▶ 儀表板網址：{url}");
    if let Some(code) = setup_code {
        println!("  尚未建立帳號。在「衛星管理 → 帳號管理」建立第一個管理者時，請輸入一次性代碼：{code}");
    }
    println!("  （關閉此視窗或按 Ctrl+C 結束）\n");
    if cfg.open_browser {
        if let Err(e) = open::that_detached(&url) {
            tracing::warn!("無法自動開啟瀏覽器：{e}");
        }
    }

    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("收到結束訊號，關閉中…");
        })
        .await?;
    maneuver::rag_local::stop_sidecars();
    Ok(())
}
