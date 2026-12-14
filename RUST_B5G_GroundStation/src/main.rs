//! B5G／福衛系列衛星地面站監控程式（單機版）。
//!
//! 用法：B5G_GroundStation.exe [--port 8780] [--data <資料目錄>] [--offline] [--no-browser]
//! - 只綁定 127.0.0.1（本機使用，沒有帳號機制）；連接埠被占用時往後找 20 個
//! - 啟動後自動開啟瀏覽器；`--offline` 不連線 AGI／CelesTrak／AWS（用已下載的資料）

mod agi;
mod api;
mod config;
mod dem;
mod geo;
mod horizon;
mod passes;
mod report;
mod tle;

use std::path::PathBuf;

struct Args {
    port: u16,
    data: Option<PathBuf>,
    offline: bool,
    browser: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { port: 8780, data: None, offline: false, browser: true };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--port" => a.port = it.next().and_then(|v| v.parse().ok()).ok_or("--port 需要 1～65535 的數字")?,
            "--data" => a.data = Some(PathBuf::from(it.next().ok_or("--data 需要資料夾路徑")?)),
            "--offline" => a.offline = true,
            "--no-browser" => a.browser = false,
            "-h" | "--help" => {
                println!("B5G_GroundStation {}\n用法：B5G_GroundStation.exe [--port 8780] [--data <資料目錄>] [--offline] [--no-browser]", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            o => return Err(format!("不認得的參數：{o}（--help 看用法）")),
        }
    }
    Ok(a)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_target(false)
        .init();
    std::panic::set_hook(Box::new(|p| {
        let msg = format!("程式錯誤：{p}");
        eprintln!("{msg}");
        let _ = std::fs::write("B5G_GroundStation_panic.txt", msg);
    }));
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let data = config::resolve_data_dir(args.data);
    config::log("info", format!("B5G_GroundStation {}，資料目錄：{}", env!("CARGO_PKG_VERSION"), data.display()));
    let st = api::AppState::new(config::Paths { data }, args.offline);
    api::spawn_horizon(st.clone());
    api::spawn_auto(st.clone());

    let mut listener = None;
    for p in args.port..args.port.saturating_add(20) {
        if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", p)).await {
            listener = Some(l);
            break;
        }
    }
    let listener = listener.ok_or_else(|| anyhow::anyhow!("連接埠 {}～{} 都被占用", args.port, args.port.saturating_add(19)))?;
    let url = format!("http://127.0.0.1:{}/", listener.local_addr()?.port());
    config::log("info", format!("請用瀏覽器開啟 {url}（Ctrl+C 結束）"));
    if args.browser {
        let _ = open::that(&url);
    }
    axum::serve(listener, api::router(st))
        .with_graceful_shutdown(async {
            // 沒有主控台（例如背景執行）時 ctrl_c 註冊會失敗並立即回傳；這時改成永遠等待，不要誤關
            match tokio::signal::ctrl_c().await {
                Ok(()) => config::log("info", "收到 Ctrl+C，結束程式"),
                Err(e) => {
                    config::log("info", format!("無法註冊 Ctrl+C（{e}），改為持續執行"));
                    std::future::pending::<()>().await;
                }
            }
        })
        .await?;
    Ok(())
}
