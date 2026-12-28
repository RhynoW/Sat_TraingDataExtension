//! 機動偵測儀表板（Rust 改寫，對照基準 maneuver_app_2026December.py；計畫見 docs/maneuver_port_plan.md）。
//!
//! 目前完成：
//! - `trees`：LightGBM／sklearn HistGB／IsolationForest 推論（模型由 scripts/maneuver_golden/export_models.py 匯出）
//! - `tle`（P1）：TLE 序列、期間篩選與去重、F10.7 查表
//! - `rules`（P2）：R7 規則 P1–P6、R7.1 高軌段（compute_l1）
//! - `stats`（P2）：CUSUM／BOCPD／SSA／3σ-MAD（run_all）
//! - `features`（P2）：ML 特徵 compute_features 與 LightGBM 40 欄輸入（compute_ml_detection）
//! - `msis21`：NRLMSIS 2.1 大氣模式（對照 pymsis 0.13 `version=2.1`，單精度，含風暴模式 ap(7)）
//! - `tables`：報表表格與文字（重點複核項目、各表格、執行摘要、附錄 C、明細 CSV、Markdown；與 Python 逐字相同）
//! - `num`：numpy／scipy 同語意的中位數、百分位、lgamma、SVD
//! - `golden`（測試）：讀取 Python 比對基準 testdata/maneuver/（scripts/maneuver_golden/export_golden.py）
#![allow(dead_code)]

pub mod api;
pub mod constellation;
pub mod drag;
pub mod events;
pub mod features;
pub mod fleet;
pub mod hf_remote;
pub mod forecast;
pub mod gbdt_train;
pub mod l3;
pub mod model2;
pub mod msis21;
pub mod nprng;
pub mod num;
pub mod pair;
pub mod pdf;
pub mod quality;
pub mod report;
pub mod routing;
pub mod rules;
pub mod stats;
pub mod story;
pub mod book;
pub mod meme;
pub mod rag_local;
pub mod sat_info;
pub mod summary;
pub mod supgp;
pub mod synth;
pub mod tables;
pub mod tasa;
pub mod tasa_l3;
pub mod tle;
pub mod tools_api;
pub mod trees;

#[cfg(test)]
pub mod golden;
