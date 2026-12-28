//! 機動偵測儀表板（Rust 改寫，對照基準 maneuver_app_2026December.py；計畫見 docs/maneuver_port_plan.md）。
//!
//! 目前完成：
//! - `trees`：LightGBM／sklearn HistGB／IsolationForest 推論（模型由 scripts/maneuver_golden/export_models.py 匯出）
//! - `golden`（測試）：讀取 Python 比對基準 testdata/maneuver/（scripts/maneuver_golden/export_golden.py）
#![allow(dead_code)]

pub mod trees;

#[cfg(test)]
pub mod golden;
