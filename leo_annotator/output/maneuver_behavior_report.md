# LEO 衛星機動行為分析報告

**資料期間：** 2026-05-01 ～ 2026-06-23（54 天，P1–P3 改進版）
**分析樣本：** 2883 顆（maneuver_detected=True）
**機動偵測閾值：** Δa > 1.0 km | Δi > 0.02° | Δe > 0.001 | RAAN_res > 0.1°

## 1. 行為類別總覽

| 類別代號 | 中文名稱 | 顆數 | 佔比 |
|---------|---------|------|------|
| DragMakeup | 大氣阻力補償 | 1157 | 40.1% |
| OrbitLowering | 軌道降低 / 離軌 | 805 | 27.9% |
| InclinationChange | 傾角調整 | 421 | 14.6% |
| OrbitRaising | 軌道抬升 | 158 | 5.5% |
| UnknownFP | 未知 FP | 140 | 4.9% |
| PhasingManeuver | 相位調整 | 107 | 3.7% |
| Stationkeeping | 站位保持 | 40 | 1.4% |
| ComplexManeuver | 複合機動 | 37 | 1.3% |
| UnknownRAANAnomaly | RAAN 異常（身份待查） | 13 | 0.5% |
| RAANMaintenance | RAAN 維持 | 3 | 0.1% |
| DragDecay | 大氣阻力衰減（無推進） | 2 | 0.1% |

## 2. 推進類別 × 行為分佈

| 推進類別 | DragMakeup | OrbitLowering | InclinationChange | OrbitRaising | UnknownFP | PhasingManeuver | Stationkeeping | ComplexManeuver | UnknownRAANAnomaly | RAANMaintenance | DragDecay |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Chemical | 6 | 0 | 0 | 6 | 0 | 0 | 0 | 1 | 0 | 2 | 0 |
| Electric_EP | 1149 | 804 | 421 | 152 | 0 | 106 | 40 | 36 | 0 | 1 | 0 |
| Hybrid/Other | 2 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 0 |
| Micro/ColdGas | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 未標註 | 0 | 0 | 0 | 0 | 140 | 0 | 0 | 0 | 13 | 0 | 2 |

## 3. 各行為類別詳細說明與代表案例

### 3.1 DragMakeup（大氣阻力補償）— 1157 顆

**說明：** 電推或小推力系統持續補償大氣阻力造成的軌道衰減，da 呈現週期性小幅正向修正，累積 da 接近零或微正。

- 平均 |Δa| 最大值：3.35 km
- 平均淨 Δa（26 天）：-3.88 km
- 平均旗標次數：3.4 次
- 平均旗標率（flags/transitions）：2.4%
- 平均軌道高度（SMA）：501 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 64543 | W-SERIES 4 | Chemical | -420.1 | 63.94 | 13 | da+de |
| 63440 | STARLINK-33743 | Electric_EP | -1.4 | 34.42 | 14 | da+de+draan |
| 56147 | STARLINK-5140 | Electric_EP | -219.4 | 23.02 | 1 | da+draan |
| 66358 | STARLINK-35807 | Electric_EP | -4.5 | 16.79 | 8 | da+de |
| 67855 | STARLINK-36838 | Electric_EP | -4.5 | 16.65 | 4 | da+de |
| 65324 | STARLINK-34196 | Electric_EP | -0.1 | 15.81 | 6 | da+de |
| 46076 | STARLINK-1552 | Electric_EP | -4.5 | 15.12 | 4 | da+de |
| 65347 | STARLINK-34881 | Electric_EP | -0.0 | 14.71 | 10 | da+de |
| 62758 | STARLINK-33596 | Electric_EP | +0.0 | 14.68 | 7 | da+de |
| 57077 | STARLINK-6194 | Electric_EP | +0.0 | 14.35 | 4 | da |
| 61955 | STARLINK-32583 | Electric_EP | -21.3 | 13.82 | 4 | da+de |
| 64118 | STARLINK-33964 | Electric_EP | -4.5 | 13.37 | 11 | da+de |
| 66260 | STARLINK-35420 | Electric_EP | -4.5 | 13.03 | 7 | da+de |
| 57076 | STARLINK-6155 | Electric_EP | -2.5 | 12.43 | 5 | da+de |
| 65410 | STARLINK-35024 | Electric_EP | -0.0 | 12.43 | 12 | da+de |
| … | （另 1142 顆） | | | | | |

### 3.2 OrbitLowering（軌道降低 / 離軌）— 805 顆

**說明：** 衛星執行主動降軌或離軌機動，半長軸淨減 >5 km。可能為任務結束降軌、再入燃燒或碰撞規避後的軌道修正。

- 平均 |Δa| 最大值：6.93 km
- 平均淨 Δa（26 天）：-12.47 km
- 平均旗標次數：3.8 次
- 平均旗標率（flags/transitions）：2.8%
- 平均軌道高度（SMA）：474 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 47487 | ASTROCAST-0103 | Micro/ColdGas | -47.7 | 34.64 | 3 | da |
| 61957 | STARLINK-32359 | Electric_EP | -21.0 | 21.63 | 17 | da+de+draan |
| 63438 | STARLINK-33681 | Electric_EP | -21.1 | 21.06 | 3 | da+de+draan |
| 63434 | STARLINK-33710 | Electric_EP | -21.0 | 21.02 | 1 | da+draan |
| 68043 | STARLINK-36902 | Electric_EP | -12.5 | 19.56 | 4 | da+de |
| 64772 | STARLINK-34652 | Electric_EP | -12.5 | 17.39 | 10 | da+de |
| 64106 | STARLINK-33970 | Electric_EP | -12.5 | 17.12 | 7 | da+de |
| 62771 | STARLINK-33598 | Electric_EP | -12.5 | 15.56 | 5 | da+de |
| 62856 | STARLINK-32860 | Electric_EP | -12.5 | 15.49 | 7 | da+de |
| 63503 | STARLINK-33583 | Electric_EP | -21.1 | 14.43 | 18 | da+de |
| 65685 | STARLINK-35145 | Electric_EP | -12.5 | 14.11 | 6 | da+de |
| 55340 | STARLINK-5675 | Electric_EP | -18.5 | 13.46 | 4 | da+de |
| 64915 | STARLINK-34636 | Electric_EP | -12.5 | 13.37 | 6 | da |
| 66167 | STARLINK-35641 | Electric_EP | -12.5 | 13.15 | 11 | da+de |
| 65826 | STARLINK-35381 | Electric_EP | -12.4 | 12.96 | 9 | da |
| … | （另 790 顆） | | | | | |

### 3.3 InclinationChange（傾角調整）— 421 顆

**說明：** 僅 di 旗標觸發，衛星執行軌道傾角變更，典型於任務轉換或初始部署後的面調整。

- 平均 |Δa| 最大值：0.07 km
- 平均淨 Δa（26 天）：-0.07 km
- 平均旗標次數：1.6 次
- 平均旗標率（flags/transitions）：1.4%
- 平均軌道高度（SMA）：485 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 58672 | STARLINK-31104 | Electric_EP | -28.2 | 0.88 | 1 | di |
| 62846 | STARLINK-32804 | Electric_EP | +0.1 | 0.73 | 2 | di+de |
| 53043 | STARLINK-4362 | Electric_EP | -0.1 | 0.58 | 1 | di |
| 53060 | STARLINK-4305 | Electric_EP | -0.0 | 0.47 | 1 | di |
| 59474 | STARLINK-31581 | Electric_EP | -0.0 | 0.39 | 2 | di |
| 66807 | STARLINK-36000 | Electric_EP | +0.0 | 0.36 | 2 | di |
| 53081 | STARLINK-4326 | Electric_EP | -0.6 | 0.35 | 1 | di |
| 62890 | STARLINK-11431 | Electric_EP | +0.7 | 0.35 | 3 | di |
| 57781 | STARLINK-30369 | Electric_EP | -0.0 | 0.32 | 1 | di |
| 61933 | STARLINK-32361 | Electric_EP | +0.0 | 0.27 | 1 | di |
| 66473 | STARLINK-35568 | Electric_EP | +0.1 | 0.26 | 1 | di |
| 62142 | STARLINK-32454 | Electric_EP | +0.0 | 0.26 | 2 | di |
| 63421 | STARLINK-33606 | Electric_EP | +0.0 | 0.24 | 2 | di |
| 67428 | STARLINK-36464 | Electric_EP | +0.0 | 0.24 | 3 | di |
| 58056 | STARLINK-30553 | Electric_EP | -0.0 | 0.24 | 2 | di |
| … | （另 406 顆） | | | | | |

### 3.4 OrbitRaising（軌道抬升）— 158 顆

**說明：** 衛星執行主動升軌機動，半長軸淨增 >5 km。常見於新星座部署、任務相位調整或規避目標後返回工作軌道。

- 平均 |Δa| 最大值：9.68 km
- 平均淨 Δa（26 天）：+38.75 km
- 平均旗標次數：18.5 次
- 平均旗標率（flags/transitions）：11.3%
- 平均軌道高度（SMA）：484 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 63443 | STARLINK-33753 | Electric_EP | +19.9 | 41.57 | 17 | da+de+draan |
| 63518 | STARLINK-33807 | Electric_EP | +23.2 | 31.59 | 25 | da+de |
| 66628 | STARLINK-35862 | Electric_EP | +22.8 | 23.01 | 1 | da |
| 66625 | STARLINK-35929 | Electric_EP | +22.9 | 22.17 | 1 | da |
| 67873 | STARLINK-36783 | Electric_EP | +23.0 | 21.79 | 2 | da |
| 63450 | STARLINK-33736 | Electric_EP | +20.0 | 21.76 | 23 | da |
| 63444 | STARLINK-33747 | Electric_EP | +20.3 | 21.44 | 38 | da |
| 65104 | STARLINK-34481 | Electric_EP | +23.0 | 20.96 | 11 | da+draan |
| 63449 | STARLINK-33798 | Electric_EP | +23.2 | 20.93 | 19 | da+de+draan |
| 65084 | STARLINK-34601 | Electric_EP | +22.8 | 20.90 | 38 | da+de+draan |
| 63435 | STARLINK-33733 | Electric_EP | +23.3 | 20.89 | 24 | da+de+draan |
| 66631 | STARLINK-35965 | Electric_EP | +22.9 | 20.10 | 4 | da |
| 66637 | STARLINK-35953 | Electric_EP | +22.9 | 20.09 | 2 | da |
| 66633 | STARLINK-35948 | Electric_EP | +22.9 | 20.06 | 2 | da |
| 66623 | STARLINK-35920 | Electric_EP | +22.9 | 20.03 | 2 | da |
| … | （另 143 顆） | | | | | |

### 3.5 UnknownFP（未知 FP）— 140 顆

**說明：** 無推進標註但觸發機動旗標，可能為資料噪聲、TLE 品質問題或推進系統標註遺漏。

- 平均 |Δa| 最大值：3.11 km
- 平均淨 Δa（26 天）：-0.02 km
- 平均旗標次數：2.2 次
- 平均旗標率（flags/transitions）：2.4%
- 平均軌道高度（SMA）：539 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 48864 | TIANQI-14 | — | -1.7 | 53.93 | 2 | da+di+de+draan |
| 65981 | SDA_1671 | — | +10.1 | 43.08 | 10 | da |
| 62693 | SKYLINK-1 | — | -29.6 | 22.00 | 2 | da |
| 51657 | INSPIRESAT-1 | — | -26.6 | 15.60 | 2 | da |
| 63208 | SUPERVIEW NEO 3-02 | — | +7.0 | 9.70 | 1 | da |
| 59510 | SUPERVIEW NEO-3 01 | — | +7.0 | 9.66 | 1 | da |
| 66300 | ICEYE-X65 | — | +2.5 | 8.45 | 2 | da |
| 58960 | HBTSS-SV1 | — | -17.7 | 7.97 | 5 | da+di |
| 51844 | OBJECT W | — | -7.1 | 7.15 | 1 | da |
| 66297 | SEMI-1N | — | +3.7 | 6.89 | 2 | da |
| 57037 | OBJECT AK | — | +15.9 | 6.82 | 13 | da |
| 56232 | FENGYUN 3G | — | -0.4 | 6.36 | 1 | da |
| 63432 | TIANPING-3A02 | — | +5.9 | 6.22 | 2 | da |
| 65557 | GEESAT 5-08 | — | +5.5 | 6.06 | 1 | da |
| 64627 | OBJECT C | — | +3.5 | 5.80 | 1 | da |
| … | （另 125 顆） | | | | | |

### 3.6 PhasingManeuver（相位調整）— 107 顆

**說明：** 少量旗標（≤3 次）但 da 幅度大，表示衛星在短時間內執行一次或數次明顯的軌道相位調整，後續軌道趨於穩定。

- 平均 |Δa| 最大值：7.21 km
- 平均淨 Δa（26 天）：-0.33 km
- 平均旗標次數：2.2 次
- 平均旗標率（flags/transitions）：1.7%
- 平均軌道高度（SMA）：498 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 64194 | STARLINK-34237 | Electric_EP | -0.1 | 14.62 | 3 | da+de |
| 63722 | STARLINK-33767 | Electric_EP | +0.0 | 12.96 | 3 | da+de |
| 64117 | STARLINK-34122 | Electric_EP | -4.5 | 12.63 | 3 | da+de |
| 62027 | STARLINK-32512 | Electric_EP | +0.0 | 12.50 | 2 | da+de |
| 57104 | STARLINK-6130 | Electric_EP | -2.4 | 12.47 | 3 | da+de |
| 65023 | STARLINK-34858 | Electric_EP | +0.0 | 12.26 | 2 | da+de |
| 48107 | STARLINK-2443 | Electric_EP | -0.3 | 11.57 | 2 | da+de |
| 62784 | STARLINK-33581 | Electric_EP | +0.1 | 11.54 | 2 | da+de |
| 65919 | STARLINK-35519 | Electric_EP | -0.1 | 11.54 | 2 | da+de |
| 48380 | STARLINK-2614 | Electric_EP | +0.1 | 11.46 | 2 | da+de |
| 66083 | STARLINK-35291 | Electric_EP | -0.0 | 11.44 | 2 | da+de |
| 65371 | STARLINK-34869 | Electric_EP | +0.0 | 11.20 | 2 | da+de |
| 61952 | STARLINK-32572 | Electric_EP | +0.1 | 11.14 | 2 | da+de |
| 66115 | STARLINK-35428 | Electric_EP | +0.1 | 11.12 | 3 | da |
| 63701 | STARLINK-33950 | Electric_EP | -4.5 | 10.46 | 3 | da+de |
| … | （另 92 顆） | | | | | |

### 3.7 Stationkeeping（站位保持）— 40 顆

**說明：** 衛星在觀測窗口內頻繁執行小幅機動（旗標率 >25%），維持精確工作軌道高度或相位。典型於 EO/SAR 星座的重訪週期維持。

- 平均 |Δa| 最大值：0.96 km
- 平均淨 Δa（26 天）：+0.11 km
- 平均旗標次數：5.0 次
- 平均旗標率（flags/transitions）：3.4%
- 平均軌道高度（SMA）：509 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 55282 | STARLINK-5330 | Electric_EP | +0.1 | 7.73 | 40 | da |
| 55284 | STARLINK-5337 | Electric_EP | +1.3 | 5.67 | 29 | da |
| 56321 | STARLINK-5876 | Electric_EP | +0.2 | 5.04 | 35 | da |
| 55623 | STARLINK-5698 | Electric_EP | -0.1 | 4.28 | 33 | da |
| 53416 | STARLINK-4480 | Electric_EP | -0.0 | 0.94 | 2 | de |
| 63724 | KUIPER-00008 | Electric_EP | +1.5 | 0.85 | 3 |  |
| 65152 | KUIPER-00115 | Electric_EP | +0.0 | 0.84 | 2 |  |
| 48127 | STARLINK-2468 | Electric_EP | -0.9 | 0.83 | 1 | de |
| 65039 | STARLINK-34721 | Electric_EP | +0.0 | 0.80 | 2 | de |
| 62991 | STARLINK-11583 | Electric_EP | +0.2 | 0.80 | 2 | de |
| 66146 | STARLINK-35318 | Electric_EP | +0.0 | 0.78 | 4 | de |
| 65962 | KUIPER-00136 | Electric_EP | -0.2 | 0.78 | 1 |  |
| 63725 | KUIPER-00009 | Electric_EP | +0.3 | 0.72 | 1 |  |
| 48355 | STARLINK-2635 | Electric_EP | +0.1 | 0.71 | 1 | de |
| 67501 | STARLINK-36433 | Electric_EP | -0.0 | 0.70 | 2 | de |
| … | （另 25 顆） | | | | | |

### 3.8 ComplexManeuver（複合機動）— 37 顆

**說明：** 同時觸發 da 與 di 旗標，衛星在觀測期間執行了包含軌道面變換在內的複合機動。

- 平均 |Δa| 最大值：3.44 km
- 平均淨 Δa（26 天）：-0.62 km
- 平均旗標次數：6.2 次
- 平均旗標率（flags/transitions）：4.5%
- 平均軌道高度（SMA）：489 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 55786 | STARLINK-5823 | Electric_EP | -0.1 | 24.84 | 67 | da+di+de+draan |
| 56105 | STARLINK-6066 | Electric_EP | -2.5 | 19.78 | 22 | da+di+de+draan |
| 59929 | STARLINK-31932 | Electric_EP | -0.1 | 8.67 | 13 | da+di+de |
| 64388 | STARLINK-34198 | Electric_EP | +0.1 | 7.57 | 5 | da+di |
| 57364 | STARLINK-6338 | Electric_EP | -2.5 | 6.20 | 12 | da+di |
| 62673 | IMPULSE-2 MIRA | Chemical | +5.0 | 3.70 | 6 | da+di+draan |
| 57372 | STARLINK-5975 | Electric_EP | -2.5 | 2.85 | 3 | da+di |
| 67948 | STARLINK-36873 | Electric_EP | +2.6 | 2.65 | 3 | da+di |
| 63846 | STARLINK-34044 | Electric_EP | +0.1 | 2.61 | 3 | da+di+de |
| 56337 | STARLINK-5561 | Electric_EP | +0.5 | 2.54 | 4 | da+di |
| 57347 | STARLINK-6378 | Electric_EP | -4.9 | 2.48 | 3 | da+di |
| 66809 | STARLINK-35979 | Electric_EP | -0.0 | 2.45 | 5 | da+di |
| 57084 | STARLINK-6240 | Electric_EP | -2.5 | 2.42 | 4 | da+di |
| 59676 | STARLINK-31884 | Electric_EP | +0.0 | 2.36 | 4 | da+di |
| 62262 | STARLINK-32632 | Electric_EP | -4.6 | 2.15 | 3 | da+di |
| … | （另 22 顆） | | | | | |

### 3.9 UnknownRAANAnomaly（RAAN 異常（身份待查））— 13 顆

**說明：** 觸發 RAAN 殘差但無 da/di，物體身份或推進系統不確定，需進一步研究。

- 平均 |Δa| 最大值：0.09 km
- 平均淨 Δa（26 天）：-0.91 km
- 平均旗標次數：15.8 次
- 平均旗標率（flags/transitions）：8.5%
- 平均軌道高度（SMA）：598 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 41166 | VELOX C1 | — | -5.6 | 0.48 | 1 | draan |
| 56310 | TELEOS 2 | — | -0.0 | 0.21 | 1 | draan |
| 52939 | POEM | — | -1.7 | 0.18 | 2 | draan |
| 41167 | KENT RIDGE 1 | — | -0.9 | 0.10 | 1 | draan |
| 33393 | DEMOSAT/FALCON 1 | — | -0.7 | 0.06 | 1 | draan |
| 42921 | ORS 5 SENSORSAT | — | -0.5 | 0.04 | 45 | draan |
| 22109 | DELTA 2 R/B(1) | — | -0.3 | 0.04 | 1 | draan |
| 49954 | IXPE | — | -1.4 | 0.03 | 147 | draan |
| 40930 | ASTROSAT | — | -0.3 | 0.02 | 2 | draan |
| 35578 | RAZAKSAT | — | -0.1 | 0.02 | 1 | draan |
| 64754 | CZ-4C R/B | — | -0.1 | 0.01 | 1 | draan |
| 65234 | CZ-4C R/B | — | -0.1 | 0.01 | 1 | draan |
| 65226 | OBJECT A | — | -0.1 | 0.01 | 1 | draan |

### 3.10 RAANMaintenance（RAAN 維持）— 3 顆

**說明：** RAAN 殘差（去除 J2 進動後）超過閾值，衛星可能正在維持太陽同步或特定地面軌跡的升交點赤經。

- 平均 |Δa| 最大值：0.09 km
- 平均淨 Δa（26 天）：-0.43 km
- 平均旗標次數：1.3 次
- 平均旗標率（flags/transitions）：1.2%
- 平均軌道高度（SMA）：565 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 44353 | FORMOSAT7-6/COSMIC2-6 | Chemical | -0.7 | 0.09 | 1 | draan |
| 44349 | FORMOSAT7-1/COSMIC2-1 | Chemical | -0.7 | 0.09 | 1 | draan |
| 52306 | STARLINK-3747 | Electric_EP | -0.0 | 0.08 | 2 | draan |

### 3.11 DragDecay（大氣阻力衰減（無推進））— 2 顆

**說明：** 無推進衛星在低軌道因大氣阻力導致半長軸持續單調下降，非主動機動，為 FP 誤判目標。

- 平均 |Δa| 最大值：15.88 km
- 平均淨 Δa（26 天）：-121.00 km
- 平均旗標次數：1.0 次
- 平均旗標率（flags/transitions）：1.0%
- 平均軌道高度（SMA）：320 km

**代表衛星：**

| NORAD | 衛星名稱 | 推進類別 | 淨Δa (km) | |Δa|max (km) | 旗標數 | 觸發維度 |
|-------|---------|---------|-----------|----------|--------|---------|
| 62393 | OBJECT S | — | -174.1 | 25.81 | 1 | da+draan |
| 41340 | HORYU 4 | — | -68.0 | 5.95 | 1 | da+draan |

## 4. 特殊案例分析

### 4.1 半長軸最大變化量（前 5 顆）

| norad_id | sat_name | propulsion_class | behavior | max_da_km | net_da_km | n_flagged |
|---|---|---|---|---|---|---|
| 64543 | W-SERIES 4 | Chemical | DragMakeup | 63.94 | -420.09 | 13 |
| 48864 | TIANQI-14 | None | UnknownFP | 53.931 | -1.66 | 2 |
| 65981 | SDA_1671 | None | UnknownFP | 43.079 | 10.1 | 10 |
| 63443 | STARLINK-33753 | Electric_EP | OrbitRaising | 41.574 | 19.85 | 17 |
| 47487 | ASTROCAST-0103 | Micro/ColdGas | OrbitLowering | 34.642 | -47.69 | 3 |

### 4.2 旗標次數最多（前 5 顆）

| norad_id | sat_name | propulsion_class | behavior | n_flagged | flag_rate | max_da_km |
|---|---|---|---|---|---|---|
| 49954 | IXPE | None | UnknownRAANAnomaly | 147 | 0.656 | 0.025 |
| 67769 | KUIPER-00197 | Electric_EP | OrbitRaising | 94 | 0.497 | 7.516 |
| 67144 | KUIPER-00196 | Electric_EP | OrbitRaising | 93 | 0.46 | 6.549 |
| 67783 | KUIPER-00223 | Electric_EP | OrbitRaising | 91 | 0.469 | 9.994 |
| 67779 | KUIPER-00215 | Electric_EP | OrbitRaising | 83 | 0.446 | 6.837 |

### 4.3 高頻機動衛星（>1 次/天，前 10 顆）

| norad_id | sat_name | propulsion_class | behavior | burn_freq_per_day | n_flagged |
|---|---|---|---|---|---|
| 49954 | IXPE | None | UnknownRAANAnomaly | 2.722 | 147 |
| 67769 | KUIPER-00197 | Electric_EP | OrbitRaising | 1.741 | 94 |
| 67144 | KUIPER-00196 | Electric_EP | OrbitRaising | 1.722 | 93 |
| 67783 | KUIPER-00223 | Electric_EP | OrbitRaising | 1.685 | 91 |
| 67779 | KUIPER-00215 | Electric_EP | OrbitRaising | 1.537 | 83 |
| 67774 | KUIPER-00205 | Electric_EP | OrbitRaising | 1.5 | 81 |
| 67153 | KUIPER-00248 | Electric_EP | OrbitRaising | 1.444 | 78 |
| 67790 | KUIPER-00268 | Electric_EP | OrbitRaising | 1.426 | 77 |
| 67793 | KUIPER-00275 | Electric_EP | OrbitRaising | 1.407 | 76 |
| 67787 | KUIPER-00260 | Electric_EP | OrbitRaising | 1.296 | 70 |

## 5. 殘餘 FP 分析（無推進標註但觸發機動旗標）

共 155 顆殘餘 FP，細分如下：

| 子類別 | 顆數 | 主要特徵 |
|-------|------|---------|
| 未知 FP | 140 | 無推進標註但觸發機動旗標，可能為資料噪聲、TLE 品質問題或推進系統標註遺漏。… |
| RAAN 異常（身份待查） | 13 | 觸發 RAAN 殘差但無 da/di，物體身份或推進系統不確定，需進一步研究。… |
| 大氣阻力衰減（無推進） | 2 | 無推進衛星在低軌道因大氣阻力導致半長軸持續單調下降，非主動機動，為 FP 誤判目標。… |

**殘餘 FP 完整列表：**

| NORAD | 衛星名稱 | 行為 | |Δa|max (km) | 旗標數 | 觸發 |
|-------|---------|------|----------|--------|------|
| 48864 | TIANQI-14 | 未知 FP | 53.93 | 2 | da+di+de+draan |
| 65981 | SDA_1671 | 未知 FP | 43.08 | 10 | da |
| 62393 | OBJECT S | 大氣阻力衰減（無推進） | 25.81 | 1 | da+draan |
| 62693 | SKYLINK-1 | 未知 FP | 22.00 | 2 | da |
| 51657 | INSPIRESAT-1 | 未知 FP | 15.60 | 2 | da |
| 63208 | SUPERVIEW NEO 3-02 | 未知 FP | 9.70 | 1 | da |
| 59510 | SUPERVIEW NEO-3 01 | 未知 FP | 9.66 | 1 | da |
| 66300 | ICEYE-X65 | 未知 FP | 8.45 | 2 | da |
| 58960 | HBTSS-SV1 | 未知 FP | 7.97 | 5 | da+di |
| 51844 | OBJECT W | 未知 FP | 7.15 | 1 | da |
| 66297 | SEMI-1N | 未知 FP | 6.89 | 2 | da |
| 57037 | OBJECT AK | 未知 FP | 6.82 | 13 | da |
| 56232 | FENGYUN 3G | 未知 FP | 6.36 | 1 | da |
| 63432 | TIANPING-3A02 | 未知 FP | 6.22 | 2 | da |
| 65557 | GEESAT 5-08 | 未知 FP | 6.06 | 1 | da |
| 41340 | HORYU 4 | 大氣阻力衰減（無推進） | 5.95 | 1 | da+draan |
| 64627 | OBJECT C | 未知 FP | 5.80 | 1 | da |
| 57036 | OBJECT AJ | 未知 FP | 5.50 | 9 | da |
| 57988 | YAOGAN-39 03B | 未知 FP | 5.30 | 1 | da |
| 56166 | CHECKMATE 7 | 未知 FP | 5.04 | 2 | da+di+de+draan |
| 57454 | YAOGAN-36 05B | 未知 FP | 4.97 | 1 | da+de |
| 64545 | ION SCV-020 | 未知 FP | 4.05 | 1 | da |
| 67380 | AETHER-9 | 未知 FP | 3.78 | 5 | da |
| 66174 | HTV-X1 | 未知 FP | 3.46 | 1 | da |
| 64572 | ICEYE-X52 | 未知 FP | 3.37 | 1 | da+di+de+draan |
| 49321 | OBJECT G | 未知 FP | 3.33 | 3 | da+di+de+draan |
| 61192 | JILIN-01 KUANFU 02B 4 | 未知 FP | 3.31 | 1 | da |
| 65939 | OBJECT B | 未知 FP | 3.21 | 1 | da |
| 66379 | SHIYAN 32-03 | 未知 FP | 3.10 | 1 | da |
| 65318 | CAPELLA-16 (ACADIA) | 未知 FP | 3.06 | 1 | da |
| 39574 | GPM | 未知 FP | 3.06 | 1 | da |
| 59444 | CAPELLA-14 (ACADIA) | 未知 FP | 3.03 | 2 | da |
| 66378 | SHIYAN 32-02 | 未知 FP | 2.91 | 1 | da |
| 65984 | SDA_1674 | 未知 FP | 2.90 | 2 | da |
| 63991 | OBJECT K | 未知 FP | 2.86 | 1 | da |
| 63992 | OBJECT L | 未知 FP | 2.79 | 1 | da |
| 61193 | JILIN-01 KUANFU 02B 5 | 未知 FP | 2.77 | 1 | da |
| 61194 | JILIN-01 KUANFU 02B 6 | 未知 FP | 2.69 | 1 | da |
| 59806 | OBJECT B | 未知 FP | 2.63 | 1 | da |
| 67382 | AETHER-11 | 未知 FP | 2.57 | 3 | da |
| 49387 | SDGSAT 1 | 未知 FP | 2.46 | 1 | da |
| 65980 | SDA_1670 | 未知 FP | 2.45 | 1 | da |
| 43900 | OBJECT AA | 未知 FP | 2.43 | 3 | da |
| 62756 | USA 485 | 未知 FP | 2.39 | 2 | da |
| 59805 | OBJECT A | 未知 FP | 2.35 | 1 | da |
| 52443 | JILIN-01 KUANFU 01C | 未知 FP | 2.35 | 1 | da |
| 67377 | AETHER-6 | 未知 FP | 2.30 | 1 | da |
| 61190 | JILIN-01 KUANFU 02B 2 | 未知 FP | 2.29 | 2 | da |
| 59626 | LEGION 2 | 未知 FP | 2.21 | 1 | da |
| 65979 | SDA_1669 | 未知 FP | 2.21 | 4 | da |
| 64884 | OBJECT J | 未知 FP | 2.19 | 3 | da |
| 59921 | OBJECT E | 未知 FP | 2.13 | 19 | da |
| 65978 | SDA_1668 | 未知 FP | 2.11 | 1 | da |
| 67379 | AETHER-8 | 未知 FP | 2.10 | 5 | da |
| 59442 | TSAT-1A | 未知 FP | 2.08 | 1 | da |
| 66988 | YAOGAN-47 | 未知 FP | 2.07 | 1 | da |
| 46818 | CE-SAT IIB | 未知 FP | 2.05 | 1 | da |
| 58321 | PROTOMETHEE | 未知 FP | 2.05 | 2 | da |
| 63431 | HJS-6D | 未知 FP | 2.03 | 13 | da |
| 40298 | ASNARO | 未知 FP | 2.02 | 1 | da |
| 32060 | WORLDVIEW 1 | 未知 FP | 2.01 | 1 | da |
| 63430 | HJS-6C | 未知 FP | 1.98 | 11 | da |
| 62261 | SENTINEL 1C | 未知 FP | 1.92 | 1 | da |
| 67646 | OBJECT A | 未知 FP | 1.86 | 1 | da |
| 63429 | HJS-6B | 未知 FP | 1.85 | 12 | da |
| 67385 | CAPELLA-18 (ACADIA) | 未知 FP | 1.82 | 1 | da |
| 62640 | NUSAT-45 (UZMASAT-1) | 未知 FP | 1.81 | 1 | da |
| 60249 | GAOFEN 11-05 | 未知 FP | 1.77 | 1 | da |
| 63982 | OBJECT A | 未知 FP | 1.76 | 2 | da |
| 59588 | ACS 3 | 未知 FP | 1.76 | 3 | da |
| 55982 | GLOBAL-19 | 未知 FP | 1.72 | 1 | da |
| 28485 | SWIFT | 未知 FP | 1.72 | 1 | da+draan |
| 66666 | FORMOSAT-8A | 未知 FP | 1.68 | 1 | da |
| 43194 | ZHANGHENG-1 | 未知 FP | 1.63 | 1 | da |
| 63027 | GLOBAL-31 | 未知 FP | 1.63 | 1 | da |
| 62387 | OBJECT L | 未知 FP | 1.61 | 1 | da |
| 65976 | SDA_1666 | 未知 FP | 1.59 | 2 | da |
| 44883 | OBJECT E | 未知 FP | 1.58 | 3 | da+di |
| 60500 | NUSAT-49(K.VON NEUMANN) | 未知 FP | 1.56 | 2 | da |
| 25575 | ISS (UNITY) | 未知 FP | 1.55 | 1 | da |
| 49044 | ISS (NAUKA) | 未知 FP | 1.55 | 1 | da |
| 66664 | SOYUZ MS-28 | 未知 FP | 1.55 | 1 | da |
| 67796 | DRAGON FREEDOM 3 | 未知 FP | 1.55 | 1 | da |
| 26700 | ISS (DESTINY) | 未知 FP | 1.55 | 1 | da |
| 26400 | ISS (ZVEZDA) | 未知 FP | 1.55 | 1 | da |
| 63987 | OBJECT F | 未知 FP | 1.49 | 2 | da |
| 59122 | NUSAT-44 MARIA MITCHELL | 未知 FP | 1.49 | 1 | da |
| 56944 | NUSAT-41 (C PAYNE-G) | 未知 FP | 1.45 | 2 | da |
| 59625 | LEGION 1 | 未知 FP | 1.45 | 1 | da |
| 62395 | OBJECT U | 未知 FP | 1.44 | 1 | da |
| 62385 | OBJECT J | 未知 FP | 1.41 | 1 | da |
| 58463 | KORSAT 7 | 未知 FP | 1.41 | 1 | da |
| 58018 | ANSER-FLW2 | 未知 FP | 1.39 | 1 | da |
| 63986 | OBJECT E | 未知 FP | 1.37 | 1 | da |
| 54818 | GAOFEN 11 04 | 未知 FP | 1.35 | 1 | da |
| 56171 | BB 1 | 未知 FP | 1.27 | 1 | da |
| 66751 | ICEYE-X58 | 未知 FP | 1.24 | 1 | da |
| 62394 | CROCUBE | 未知 FP | 1.21 | 1 | da |
| 58918 | OBJECT B | 未知 FP | 1.21 | 1 | da |
| 66175 | OBJECT A | 未知 FP | 1.21 | 2 | da |
| 55983 | GLOBAL-5 | 未知 FP | 1.20 | 1 | da |
| 67751 | OBJECT F | 未知 FP | 1.17 | 1 | da |
| 67381 | AETHER-10 | 未知 FP | 1.16 | 5 | da+di |
| 65983 | SDA_1673 | 未知 FP | 1.16 | 3 | da |
| 67375 | AETHER-4 | 未知 FP | 1.15 | 6 | da |
| 66298 | SEMI-1P | 未知 FP | 1.12 | 1 | da |
| 60460 | YAOGAN-43 O1C | 未知 FP | 1.12 | 1 | da |
| 66753 | ICEYE SAR-2 | 未知 FP | 1.11 | 1 | da |
| 62399 | OBJECT Y | 未知 FP | 1.10 | 1 | da |
| 60947 | YAOGAN-43 02C | 未知 FP | 1.09 | 2 | da |
| 60946 | YAOGAN-43 02B | 未知 FP | 1.09 | 2 | da |
| 55844 | HORUS 2 | 未知 FP | 1.08 | 1 | da |
| 62402 | DJIBOUTI-1B | 未知 FP | 1.06 | 1 | da |
| 49049 | TIANHUI 1-04 | 未知 FP | 1.05 | 1 | da |
| 58309 | FLOCK 4Q 35 | 未知 FP | 1.04 | 1 | da |
| 51948 | OBJECT C | 未知 FP | 1.03 | 2 | da |
| 62083 | KINEIS-5E | 未知 FP | 1.03 | 1 | da |
| 55690 | HORUS 1 | 未知 FP | 1.03 | 1 | da |
| 44703 | GAOFEN 7 | 未知 FP | 1.02 | 1 | da |
| 63292 | OBJECT B | 未知 FP | 1.01 | 1 | da |
| 65489 | OBJECT-B | 未知 FP | 1.00 | 9 | da+di+de+draan |
| 49003 | OBJECT A | 未知 FP | 1.00 | 1 | da |
| 41857 | YUNHAI 1 | 未知 FP | 0.94 | 1 |  |
| 67376 | AETHER-5 | 未知 FP | 0.93 | 6 |  |
| 44528 | ZY-1 02D | 未知 FP | 0.82 | 3 | di |
| 64537 | OTTER PUP 2 | 未知 FP | 0.71 | 5 | di |
| 66299 | FGN-100-D2 | 未知 FP | 0.69 | 2 | di |
| 41184 | ORBCOMM FM112 | 未知 FP | 0.61 | 1 |  |
| 59919 | OBJECT C | 未知 FP | 0.56 | 1 | de |
| 67478 | TIANQI 39 | 未知 FP | 0.54 | 3 | di |
| 63301 | KINEIS-4C | 未知 FP | 0.54 | 1 |  |
| 49050 | nan | 未知 FP | 0.52 | 1 |  |
| 35946 | WORLDVIEW 2 | 未知 FP | 0.50 | 1 |  |
| 41166 | VELOX C1 | RAAN 異常（身份待查） | 0.48 | 1 | draan |
| 62932 | KINEIS-2A | 未知 FP | 0.32 | 2 | di |
| 56310 | TELEOS 2 | RAAN 異常（身份待查） | 0.21 | 1 | draan |
| 52939 | POEM | RAAN 異常（身份待查） | 0.18 | 2 | draan |
| 58435 | COSMOS 2572 | 未知 FP | 0.12 | 2 | di+de |
| 43484 | GAOFEN 6 | 未知 FP | 0.11 | 3 | di |
| 64231 | GLOBAL-32 | 未知 FP | 0.11 | 1 | di |
| 41167 | KENT RIDGE 1 | RAAN 異常（身份待查） | 0.10 | 1 | draan |
| 58929 | COSMOS 2575 | 未知 FP | 0.09 | 2 | de |
| 49260 | LANDSAT 9 | 未知 FP | 0.07 | 1 | di |
| 39084 | LANDSAT 8 | 未知 FP | 0.06 | 1 | di |
| 33393 | DEMOSAT/FALCON 1 | RAAN 異常（身份待查） | 0.06 | 1 | draan |
| 42921 | ORS 5 SENSORSAT | RAAN 異常（身份待查） | 0.04 | 45 | draan |
| 22109 | DELTA 2 R/B(1) | RAAN 異常（身份待查） | 0.04 | 1 | draan |
| 67674 | COSMOS 2600 | 未知 FP | 0.04 | 2 | di |
| 49954 | IXPE | RAAN 異常（身份待查） | 0.03 | 147 | draan |
| 40930 | ASTROSAT | RAAN 異常（身份待查） | 0.02 | 2 | draan |
| 35578 | RAZAKSAT | RAAN 異常（身份待查） | 0.02 | 1 | draan |
| 61221 | KINEIS-3D | 未知 FP | 0.01 | 1 | di |
| 64754 | CZ-4C R/B | RAAN 異常（身份待查） | 0.01 | 1 | draan |
| 65234 | CZ-4C R/B | RAAN 異常（身份待查） | 0.01 | 1 | draan |
| 65226 | OBJECT A | RAAN 異常（身份待查） | 0.01 | 1 | draan |

## 6. 訓練資料建議

### 6.1 高品質正例（TP）建議使用策略

| 行為類別 | 推薦使用 | 建議標籤 |
|---------|---------|---------|
| OrbitRaising | ✅ 高信心 | `maneuver=True, type=raising` |
| OrbitLowering | ✅ 高信心 | `maneuver=True, type=lowering` |
| PhasingManeuver | ✅ 高信心 | `maneuver=True, type=phasing` |
| ComplexManeuver | ✅ 中信心 | `maneuver=True, type=complex` |
| Stationkeeping | ✅ 中信心 | `maneuver=True, type=stationkeeping` |
| DragMakeup | ⚠️ 低信心 | `maneuver=True, type=drag_makeup (區分困難)` |
| DragDecay | ❌ 排除 | `非機動，建議從 TP 集移除` |
| UnknownFP | ❌ 排除或查明 | `身份未確認，不納入訓練` |

### 6.2 Recall 偏低原因分析

本次驗證 Recall ≈ 12.4%，主要原因：

1. **觀測窗口（26 天）**：電推衛星每次燃燒僅 1–3 km，26 天內不一定執行機動。
2. **閾值偏高**：THR_DA_SM=1.0 km 過濾掉微小機動；低軌 Starlink 電推量約 0.1–0.5 km/burn。
3. **TLE 更新頻率不足**：機動發生於兩個 TLE epoch 之間無法偵測。
4. **多機動抵消**：升軌後降軌的累積 da 趨近零，被視為無機動。

---
*Generated by analyze_maneuver_behavior.py — 分析日期：2026-05-01～2026-06-23*