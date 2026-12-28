---
title: 衛星軌道機動偵測｜Satellite Maneuver Detection
emoji: 🛰️
colorFrom: blue
colorTo: indigo
sdk: docker
app_port: 7860
pinned: false
license: cc-by-4.0
short_description: Detect satellite maneuvers from TLE + 42 SSA case studies
tags:
  - satellite
  - orbital-mechanics
  - space-situational-awareness
  - space-domain-awareness
  - maneuver-detection
  - tle
  - starlink
  - anomaly-detection
  - time-series
  - rust
  - taiwan
---

# 衛星軌道機動偵測儀表板｜Satellite Maneuver Detection Dashboard

以公開 TLE（兩行軌道根數）偵測 LEO、MEO、GEO 衛星的軌道機動，並以 StoryMap 形式整理 42 個太空態勢感知（SSA）案例。介面支援中文、日文、英文。

An open research tool that detects orbital maneuvers of LEO, MEO and GEO satellites from public TLE (two-line element) data, with 42 space situational awareness (SSA / SDA) case studies. Interface in Traditional Chinese, Japanese and English.

## 主要功能｜Features

1. NORAD 編號或名稱查詢（支援萬用字元），檢視半長軸、傾角、離心率、RAAN 時序與差值。
   Search by NORAD ID or name; plot a / i / e / RAAN time series and deltas.
2. P1–P6 高度自適應機動偵測策略，P2 拋物線閾值、F10.7 自適應倍率可調。
   Altitude-adaptive semi-major-axis jump rules (P1–P6) with tunable thresholds.
3. CUSUM、BOCPD、SSA 統計偵測，以及機器學習機動機率與 NRLMSIS 大氣阻力物理閘門。
   CUSUM / BOCPD / SSA change-point statistics, ML maneuver probability and an NRLMSIS drag gate.
4. 艦隊級統計與 bootstrap 95% 信賴區間，可匯出 PDF 報告。
   Fleet-level statistics with bootstrap 95% confidence intervals and PDF reports.

## StoryMap 案例（節錄）｜Case studies (selection)

- 遙感五十號與遙感四十九號：142° 逆行偵察星座每天經過台灣上空的頻率
  Yaogan-50 / Yaogan-49: how often a 142° retrograde reconnaissance constellation passes over Taiwan
- 實驗三十二號、試驗三十三號、PRC TEST SPACECRAFT 4 等中國試驗衛星
  Shiyan-32, Shiyan-33 and PRC TEST SPACECRAFT 4
- COSMOS 2612 俄羅斯軍事衛星接近事件｜COSMOS 2612 proximity operations
- Starlink 主動下令約 1,000 顆衛星降軌｜Starlink lowering about 1,000 satellites
- 東方紅五號與 DFH-X、星眼太空感知星座｜DFH-5 / DFH-X and a Chinese space-surveillance constellation
- VCM 與 TLE 在碰撞評估上的差異、真實人工迴避機動｜VCM vs TLE in conjunction assessment; a real collision-avoidance maneuver

## 執行環境｜Runtime

本 Space 已改為 Rust 版（RUST_SatDashboard，axum 伺服器），原 Streamlit 版保留為 `Dockerfile.python` 供回復。
This Space now runs the Rust rewrite (RUST_SatDashboard, an axum server); the former Streamlit build is kept as `Dockerfile.python` for rollback.

- 偵測工具｜Detection tool：`/maneuver`
- StoryMap 案例｜Case studies：`/maneuver/story`
- 線上書｜Online book：`/maneuver/book`
- SupGP 參考事件表｜SupGP reference events：[`RhynoWu/supgp-maneuver-events`](https://huggingface.co/datasets/RhynoWu/supgp-maneuver-events)

> 公開模式不提供本機 RAG 問答與 TASA 研究支線重算；需要時請用單機版。
> Public mode omits the local RAG assistant and TASA research recomputation; use the desktop build for those.

## 資料後端｜Data backend

App 不含 14 GB 全庫；TLE 由 HuggingFace Dataset 以 DuckDB `httpfs` 遠端直查。
The app does not ship the 14 GB database; TLE data are queried remotely from a Hugging Face dataset via DuckDB `httpfs`.

- Dataset：[`RhynoWu/starlink-maneuver-db`](https://huggingface.co/datasets/RhynoWu/starlink-maneuver-db)
- 原始碼｜Source code：[GitHub](https://github.com/RhynoW/Sat_TraingDataExtension)

> 部分需要大型輔助資料的功能（MEME 精密星曆比較、合成 TLE 原始檔），在本 Space 未附該資料時會自動略過。

## 授權與資料來源｜License and data sources

程式與內容以 CC BY 4.0 授權。原始 TLE 來源（Space-Track、CelesTrak 等）的再散布限制，請使用者自行確認。
Code and content are licensed under CC BY 4.0. Users should check the redistribution terms of the original TLE sources (Space-Track, CelesTrak, etc.).
