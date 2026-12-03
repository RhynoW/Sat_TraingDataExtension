"""
雜項命名衛星大批次（199 顆）
群組：APSTAR / CHINASAT / STTW / DFH / TIANTONG / TIANLIAN /
      NINGXIA-1 / YUNHAI 2 / HAIYANG 2 / HJ / HJS /
      GAOFEN 3 / GEESAT 2 / CENTISPACE / TIANMU-1 /
      SZ / TIANHUI / JILIN-01 / SUPERVIEW-1 /
      ZHUHAI-1 / HEAD / XW / XJS / SHIYAN 20/27 / CHUANG XIN
"""
import sys; sys.stdout.reconfigure(encoding='utf-8')
from pathlib import Path
import duckdb, pandas as pd

OUT = Path('sat_profiles')
OUT.mkdir(exist_ok=True)

def write_profile(filename, content):
    p = OUT / filename
    if p.exists():
        print(f'SKIP: {filename}')
        return
    p.write_text(content, encoding='utf-8')
    print(f'CREATED: {filename}')

con = duckdb.connect('../space_db.duckdb', read_only=True)
df_all = con.execute('''
    SELECT norad_id, name_en, intl_code,
           CAST(launch_date AS DATE) as launch_date,
           launch_site,
           ROUND(inclination_deg,1) as inc,
           ROUND(perigee_km,0) as perigee,
           ROUND(apogee_km,0) as apogee
    FROM sat_n2yo_metadata
    WHERE name_en NOT LIKE '%DEB%'
      AND name_en NOT LIKE '%R/B%'
''').df()
con.close()

existing = {int(p.stem.split('_')[0]) for p in OUT.glob('*.md')}

def get_missing(pattern):
    sub = df_all[df_all['name_en'].str.contains(pattern, regex=True, na=False)]
    return sub[~sub['norad_id'].isin(existing)]

def fv(v, unit=''):
    if v is None or (isinstance(v, float) and pd.isna(v)): return 'N/A'
    return f'{int(v)}{unit}'

def site_name(s):
    if not isinstance(s, str): return 'N/A'
    m = {'XSC': '西昌衛星發射中心（XSC）', 'TSC': '太原衛星發射中心（TSC）',
         'JSC': '酒泉衛星發射中心（JSC）', 'WSC': '文昌航天發射場（WSC）',
         'YSLA': '黃海發射場（YSLA）'}
    for k, v in m.items():
        if k in s: return v
    return s

def make_profile(norad, name, cospar, launch, site, orbit_str, series_cn, op, mission, bg, maneuver_note):
    fname = name.replace(' ', '_').replace('-', '_').replace('(', '').replace(')', '').replace('/', '_').replace('.', '')
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | {series_cn} |
| 運營商 | {op} |
| 任務類型 | {mission} |
| 發射日期 | {launch} |
| 發射場 | {site} |
| 軌道 | {orbit_str} |

## 任務背景
{bg}

## 機動行為分析
{maneuver_note}

## 參考來源
- https://www.n2yo.com/satellite/?s={norad}
- data_quality: inferred
""")

# ─────────────────────────────────────────────────────────
# APSTAR（亞太通信衛星，GEO）
# ─────────────────────────────────────────────────────────
APSTAR_BG = "亞太通信衛星有限公司（APT Satellite Holdings）是香港上市的 GEO 通信衛星運營商（中國衛通旗下），服務亞太、中東、澳洲等地區的廣播、寬帶和政府通信。衛星由中國、歐洲或美國廠商製造，以 CZ-3B 或商業發射服務入軌。"
for _, row in get_missing(r'^APSTAR').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    is_akm = 'SPS' in name
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit = ('中間轉移軌道（SPS 分離殘件）' if is_akm
             else f'GEO，~35,786 km，傾角 {inc}°')
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'亞太通信（APT / APSTAR），{name}',
                 '亞太通信衛星有限公司（APT Satellite，中國衛通控股）',
                 'GEO 商業通信（廣播 / 寬帶 / 政府）',
                 APSTAR_BG,
                 'GEO 衛星，不在 LEO 機動偵測範圍。')

# ─────────────────────────────────────────────────────────
# CHINASAT（中星系列，國家級 GEO 通信）
# ─────────────────────────────────────────────────────────
CHINASAT_BG = "中星（Chinasat / Zhongxing，ZX）系列是中國國家級 GEO 通信衛星，由中國衛通集團（China Satcom）運營，覆蓋廣播、政府固定和移動通信。部分衛星兼具軍民兩用功能。CHINASAT-18（2019）因入軌故障被置於錯誤軌道，是罕見的商業通信衛星軌道異常案例。"
for _, row in get_missing(r'CHINASAT').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = row['inc'] if pd.notna(row['inc']) else 0.0
    perigee = row['perigee'] if pd.notna(row['perigee']) else None
    is_akm = 'AKM' in name
    special = ' ⚠️ 2019-053A 入軌異常，近地點僅 175 km（CZ-3B 故障）' if norad == 44493 else ''
    orbit = ('中間轉移軌道（AKM 殘件）' if is_akm
             else (f'異常中間軌道，近地點 ~{int(perigee)} km，傾角 {inc}°{special}' if perigee and perigee < 1000
             else f'GEO，~35,786 km，傾角 {inc}°'))
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'中星（Chinasat / ZX）系列，{name}',
                 '中國衛通集團（China Satcom）/ 中國航天科技集團',
                 'GEO 國家通信衛星（廣播 / 政府 / 軍民兩用）',
                 CHINASAT_BG,
                 'GEO 衛星，不在 LEO 機動偵測範圍。')

# ─────────────────────────────────────────────────────────
# STTW（早期 DFH-2/2A GEO，1984~1991）
# ─────────────────────────────────────────────────────────
STTW_BG = "STTW（實用通信/廣播衛星，Shiyong Tongxin Tongbo Weixing）是中國東方紅二號（DFH-2/2A）GEO 通信衛星的別稱，1984~1991 年發射 7 顆（含 2 顆試驗型 T1/T2），是中國首批業務靜止通信衛星。由中國空間技術研究院（CAST）製造，採用自旋穩定設計。"
for _, row in get_missing(r'^STTW').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit = f'GEO，~35,786 km，傾角 {inc}°' if alt == 'N/A' else f'退化軌道或廢棄 GEO，近地點 ~{alt} km，傾角 {inc}°'
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'東方紅二號（DFH-2/2A / STTW），{name}',
                 '中國航天科技集團（CASC）/ 中國衛通（現退役）',
                 'GEO 通信衛星（早期業務型，已退役）',
                 STTW_BG,
                 '退役 GEO 衛星（1984~1991 年），不在 LEO 機動偵測範圍。')

# ─────────────────────────────────────────────────────────
# DFH（東方紅原型衛星）
# ─────────────────────────────────────────────────────────
for _, row in get_missing(r'^DFH-').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee']); apo = fv(row['apogee'])
    is_dfh1 = norad == 4382
    if is_dfh1:
        orbit = f'LEO，~{alt}/{apo} km，傾角 {inc}°（橢圓 LEO）'
        bg_txt = '東方紅一號（DFH-1，COSPAR 1970-034A）是中國首顆人造衛星，1970 年 4 月 24 日由長征一號火箭從酒泉發射，播放《東方紅》樂曲，成為中國航天的標誌性事件。目前仍在軌道，但已無訊號（「空間遺產」衛星）。'
        orbit_geo = False
    else:
        orbit = f'GEO，~35,786 km，傾角 {inc}°'
        bg_txt = '東方紅三號（DFH-3）是中國第一代三軸穩定 GEO 通信衛星平台，1994~1997 年部署，提供商業通信服務，後被更先進的 DFH-4 平台取代。'
        orbit_geo = True
    maneuver = ('LEO 歷史衛星，目前無訊號，不出現於機動偵測。' if is_dfh1
                else 'GEO 衛星，不在 LEO 機動偵測範圍。')
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'東方紅（DFH）系列，{name}',
                 '中國航天科技集團（CASC）/ CAST',
                 '試驗 / 業務通信（歷史衛星）',
                 bg_txt, maneuver)

# ─────────────────────────────────────────────────────────
# TIANTONG（天通一號，GEO 移動通信）
# ─────────────────────────────────────────────────────────
TT_BG = "天通一號（Tiantong-1）是中國第一個自主研製的衛星移動通信系統，提供語音、數據和短訊服務，頻段 1.980~2.010 GHz / 2.170~2.200 GHz（S 波段）。主要服務海事、航空、應急和野外作業用戶，覆蓋中國及周邊海域（天通-1 01/02/03 定點於東亞地區 GEO 軌道位置）。"
for _, row in get_missing(r'TIANTONG').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc'])
    make_profile(norad, name, cospar, launch, site,
                 f'GEO，~35,786 km，傾角 {inc}°',
                 f'天通一號（Tiantong-1），{name}',
                 '中國航天科技集團（CASC）/ 中國電信',
                 'GEO 衛星移動通信（S 波段 MSS）',
                 TT_BG,
                 'GEO 衛星，不在 LEO 機動偵測範圍。')

# ─────────────────────────────────────────────────────────
# TIANLIAN（天鏈，GEO 中繼衛星）
# ─────────────────────────────────────────────────────────
TL_BG = "天鏈（Tianlian）是中國的跟蹤與數據中繼衛星系統（TDRSS，類美國 TDRS），為載人太空任務（神舟/天宮）、LEO 遙感衛星和對地觀測任務提供高速測控和數據中繼。天鏈一號 01~05（2008~2021）覆蓋全球；天鏈二號（2019~2025）採用更大功率 Ka 波段。"
for _, row in get_missing(r'TIANLIAN').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc'])
    make_profile(norad, name, cospar, launch, site,
                 f'GEO，~35,786 km，傾角 {inc}°',
                 f'天鏈（Tianlian）中繼衛星，{name}',
                 '中國航天科技集團（CASC）/ 解放軍戰略支援部隊',
                 'GEO 跟蹤與數據中繼（TDRSS）',
                 TL_BG,
                 'GEO 中繼衛星，不在 LEO 機動偵測範圍。')

# ─────────────────────────────────────────────────────────
# NINGXIA-1（寧夏一號，LEO 導航增強，10 顆，45°/880 km）
# ─────────────────────────────────────────────────────────
NX_BG = "寧夏一號（Ningxia-1）星座是部署於 ~45°/880 km 的低軌衛星系統，共 10 顆（分 2 批：2019 年 5 顆，2021 年 5 顆）。推測功能為 LEO 導航增強或寬帶通信，具體任務未完全公開。45° 傾角覆蓋南北緯 45° 帶，服務重要的中低緯度地區。"
for _, row in get_missing(r'NINGXIA').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    alt = fv(row['perigee']); num = name.split()[-1]
    make_profile(norad, name, cospar, launch, site,
                 f'LEO，~{alt} km，傾角 45.0°',
                 f'寧夏一號（Ningxia-1），第 {num} 顆',
                 '未公開（推測：中國商業或政府通信 / 導航）',
                 'LEO 導航增強 / 通信（45°，推測）',
                 NX_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低未記錄）。')

# ─────────────────────────────────────────────────────────
# YUNHAI 2（雲海二號，50° LEO，6 顆）
# ─────────────────────────────────────────────────────────
YH2_BG = "雲海二號（Yunhai-2）是 6 顆衛星組成的 50° 傾角 LEO 星座，部署於 ~800 km，與雲海一號（SSO 98°）不同。50° 傾角使其覆蓋南北緯 50° 之間的中低緯度地區，推測功能為大氣掩星探測或 SIGINT/ELINT（相關資訊未完全公開）。"
for _, row in get_missing(r'YUNHAI 2').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    alt = fv(row['perigee']); num = name.split()[-1]
    make_profile(norad, name, cospar, launch, site,
                 f'LEO，~{alt} km，傾角 50.0°',
                 f'雲海二號（Yunhai-2），第 {num} 顆',
                 '中國氣象局（CMA）/ 解放軍（推測軍民兩用）',
                 'LEO 大氣環境觀測（50°，推測 / 軍民兩用）',
                 YH2_BG,
                 '未出現於 PRC 機動偵測 CSV。')

# ─────────────────────────────────────────────────────────
# HAIYANG 2（海洋二號，99°/66°）
# ─────────────────────────────────────────────────────────
HY2_BG = "海洋二號（Haiyang-2，HY-2）是中國海洋動力環境衛星系列，搭載雷達高度計（ALT）、微波散射計（SCAT）和掃描微波輻射計（SMR），監測海面高度、有效波高、海面風場和海面溫度。HY-2A/B（99°）為太陽同步，HY-2C/D（66°）採用更高傾角以提升全球覆蓋效率。"
for _, row in get_missing(r'HAIYANG 2').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'LEO，~{alt} km，傾角 {inc}°',
                 f'海洋二號（Haiyang-2），{name}',
                 '國家衛星海洋應用中心（NSOAS）/ 自然資源部',
                 'LEO 海洋動力環境衛星（ALT + SCAT + SMR）',
                 HY2_BG,
                 f'{"SSO" if float(fv(row["inc"]) or 0) > 90 else "非 SSO"} 海洋衛星，未出現於 PRC 機動偵測 CSV。')

# ─────────────────────────────────────────────────────────
# HJ-1A/1B/2A/2B（環境一號/二號，光學環境監測）
# ─────────────────────────────────────────────────────────
HJ_BG = "環境（HJ）系列是中國環境與災害監測衛星，提供中解析度可見光（HJ-1A/B: CCD 30 m; HJ-2A/B: VNIC 16 m）和紅外成像。HJ-1A/B（2008）和 HJ-2A/B（2020）均採 SSO 雙星組合，實現 ~2 天重訪週期，服務生態環境部和自然資源部的業務監測。"
for _, row in get_missing(r'^HJ-1|^HJ-2').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'SSO，~{alt} km，傾角 {inc}°',
                 f'環境（HJ）系列，{name}',
                 '中國資源衛星應用中心（CRESDA）/ 生態環境部',
                 'LEO 環境與災害監測（CCD + 紅外）',
                 HJ_BG,
                 '環境監測 SSO 衛星，未出現於 PRC 機動偵測 CSV。')

# HJS-4A/B/C / HJS-6A / HJS-7A-D
HJS_BG2 = "環境減災（HJS）新一代系列，承接 HJ-1/2 的環境監測任務，採用更高解析度和新軌道設計（HJS-4/6/7：50° 傾角）。"
for _, row in get_missing(r'^HJS-').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit = f'LEO，{"~"+alt+" km，" if alt!="N/A" else ""}傾角 {inc}°'
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'環境減災（HJS）新一代，{name}',
                 'CRESDA / 生態環境部',
                 'LEO 環境監測新一代',
                 HJS_BG2,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# GAOFEN 3（高分三號，X 波段 SAR 系列）
# ─────────────────────────────────────────────────────────
GF3_BG = "高分三號（Gaofen-3，GF-3）是中國首顆 C 波段 SAR 衛星，全天候 1 m 解析度，部署於 ~757 km / 98.4° SSO（嚴格 C 波段 SAR 的常用高度）。GF-3-01（NORAD 41727）、02（49495）、03（52200）三顆形成多星聯合觀測系統，縮短重訪週期，用於海洋監視、應急響應和城市監測。"
for _, row in get_missing(r'GAOFEN 3').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    make_profile(norad, name, cospar, launch, site,
                 'SSO，~757 km，傾角 98.4°',
                 f'高分三號（Gaofen-3 / GF-3），{name}',
                 '中國資源衛星應用中心（CRESDA）/ CNSA',
                 'C 波段 SAR，~1 m（全天候），SSO',
                 GF3_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# GEESAT 2-03/04/06（50° IoT）
# ─────────────────────────────────────────────────────────
GS2_BG = "極星（GEESAT）2 系列是 50° 傾角 LEO IoT 星座（GEESAT-1 為 SSO），部署於 ~560~580 km，提供中低緯度物聯網數據收集。GEESAT 系列背景詳見 61014_GEESAT_3-04.md 或同系列已建 profile。"
for _, row in get_missing(r'GEESAT 2').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'LEO，~{alt} km，傾角 50.0°',
                 f'極星（GEESAT）2 系列，{name}',
                 '北京軌道視野科技有限公司（OrbitView）',
                 'LEO IoT 數據收集（50°）',
                 GS2_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# CENTISPACE-1（定位一號，LEO 導航增強）
# ─────────────────────────────────────────────────────────
CS_BG = "定位一號（CentiSpace-1）是中國低軌導航增強衛星，搭載 GPS/BeiDou 訊號增強載荷，通過低軌 LEO 訊號增強 GNSS 精度（星基增強，SBAS）。S1（97.9°，694 km）與 S3-S6（53-55°，685-689 km）採用不同傾角以優化全球覆蓋。詳見已建 profile：62584_CENTISPACE-1_S15.md。"
for _, row in get_missing(r'CENTISPACE').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'LEO，~{alt} km，傾角 {inc}°',
                 f'定位一號（CentiSpace-1），{name}',
                 '深圳市天測科技有限公司（CentiSpace）',
                 'LEO 導航增強（SBAS）',
                 CS_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# TIANMU-1（天目一號，剩餘 07~22 批次）
# ─────────────────────────────────────────────────────────
TM_BG = "天目一號（TIANMU-1）商業氣象小衛星背景詳見 55973_TIANMU-1_03.md（已建）。07~22 號均屬 2023 年集中發射的擴充批次，部署於 ~470~490 km SSO。"
for _, row in get_missing(r'TIANMU-1 (?!0[1-6]$|1[7-9]|2[012])').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee']); num = name.split()[-1]
    make_profile(norad, name, cospar, launch, site,
                 f'SSO，~{alt} km，傾角 {inc}°',
                 f'天目一號（TIANMU-1），第 {num} 顆',
                 '成都國星宇航科技（Spacesight）',
                 '無線電掩星大氣探測（LEO 商業氣象）',
                 TM_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# SZ（神舟 Shenzhou）載人飛船及其 MODULE
# ─────────────────────────────────────────────────────────
SZ_BG = "神舟（Shenzhou，SZ）是中國載人太空飛船系列，自 1999 年（SZ-1 試驗）至今持續飛行，用於往返中國空間站（CSS，Tiangong-3）。每艘飛船含返回艙、推進艙、軌道艙，飛行週期 5~6 個月（2021 年後改為長期駐留）。MODULE 為飛船留軌艙段，在分離後短期保留軌道。"
for _, row in get_missing(r'^SZ-').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    is_mod = 'MODULE' in name
    orbit = f'LEO，~{alt} km，傾角 {inc}°' if alt != 'N/A' else 'LEO，CSS 軌道（~390 km，41.5°）'
    task = '載人飛船留軌艙（推進艙短期在軌）' if is_mod else '中國載人太空飛船（CSS 對接）'
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'神舟（Shenzhou），{name}',
                 '中國載人航天工程辦公室（CMSA）/ CASC',
                 task,
                 SZ_BG,
                 'CSS 軌道（~390 km），未出現於標準 PRC 機動偵測 CSV。')

# ─────────────────────────────────────────────────────────
# TIANHUI（天繪，1/2/4/5 系列測繪衛星）
# ─────────────────────────────────────────────────────────
TH_BG = "天繪（Tianhui，TH）系列是中國測繪衛星，用於地形圖繪製和三維建模。天繪-1（TH-1，2010~2015，3 顆，推掃光學）、天繪-2（TH-2，2019~2021，雙星立體）、天繪-4（TH-4，2021，89°/430 km，近極地測繪）、天繪-5（TH-5，2023~2024，98°/610 km）各批次升級解析度和機動能力。"
for _, row in get_missing(r'TIANHUI').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'SSO，{"~"+alt+" km，" if alt!="N/A" else ""}傾角 {inc}°',
                 f'天繪（Tianhui），{name}',
                 '中國人民解放軍測繪信息中心（PLA）',
                 '軍事測繪衛星（光學 / 立體攝影）',
                 TH_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# JILIN-01 剩餘批次（光學商業遙感）
# ─────────────────────────────────────────────────────────
JILIN_BG = "吉林一號（JILIN-01）是長光衛星技術（Chang Guang Satellite）商業光學遙感星座，提供 0.5~2 m 全色和多光譜影像。系列涵蓋 Gaofen / Gaofen-3D / Gaofen-4A 等多種型號，2015~2025 年持續擴充，已超過 100 顆。"
for _, row in get_missing(r'JILIN').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'SSO，{"~"+alt+" km，" if alt!="N/A" else ""}傾角 {inc}°',
                 f'吉林一號（JILIN-01），{name}',
                 '長光衛星技術有限公司（Chang Guang Satellite）',
                 '商業光學遙感（0.5~2 m，SSO）',
                 JILIN_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# SUPERVIEW-1（超景一號，0.5 m 光學）
# ─────────────────────────────────────────────────────────
SV_BG = "超景一號（SuperView-1）是北京二十一世紀空間技術應用有限公司（21AT）的商業亞米級光學衛星，全色 0.5 m / 多光譜 2 m，SSO。SuperView Neo 系列（01/02/03/04）是升級版本，詳見已建 profile。"
for _, row in get_missing(r'SUPERVIEW-1').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    make_profile(norad, name, cospar, launch, site,
                 'SSO，~450~500 km，傾角 97.3°（推測）',
                 f'超景一號（SuperView-1），{name}',
                 '北京二十一世紀空間技術（21AT）',
                 '商業亞米級光學遙感（0.5 m）',
                 SV_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# ZHUHAI-1（珠海一號，超光譜 + 視頻）
# ─────────────────────────────────────────────────────────
ZH_BG = "珠海一號（Zhuhai-1）是珠海歐比特宇航科技（OHS-Orbit Horizon Sat）的商業高光譜 + 視頻衛星星座。OHS 系列（超光譜，32 波段，10 m）和 OVS 視頻衛星提供地物分類、礦物識別和視頻監視服務。"
for _, row in get_missing(r'ZHUHAI').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    make_profile(norad, name, cospar, launch, site,
                 'SSO，~500~530 km，傾角 97°（推測）',
                 f'珠海一號（Zhuhai-1），{name}',
                 '珠海歐比特宇航科技股份有限公司（OHS）',
                 '商業高光譜 + 視頻遙感',
                 ZH_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# HEAD（航天驅動，AIS + 光學）
# ─────────────────────────────────────────────────────────
HEAD_BG = "HEAD（航天驅動 HEAD Aerospace）是中國商業航天公司，主要運營 AIS 船舶監測和光學遙感小衛星。HEAD-1 / HEAD-3B~E（45°）/ HEAD-4 是不同代次。"
for _, row in get_missing(r'^HEAD-').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit = f'LEO，{"~"+alt+" km，" if alt!="N/A" else ""}傾角 {inc}°'
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'HEAD 商業衛星，{name}',
                 '北京航天驅動科技（HEAD Aerospace）',
                 '商業 AIS / 光學遙感',
                 HEAD_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# XW（希望號 CubeSat 系列，中國業餘無線電）
# ─────────────────────────────────────────────────────────
XW_BG = "希望號（XW / CAS-xx）是中國業餘無線電協會（CAMSAT / CAS）研製的教育性 CubeSat，搭載業餘無線電轉發器（VHF/UHF/HF 信標），服務全球業餘無線電愛好者。XW-2 系列（B~F，2015 年）和 XW-3（CAS 9，2021 年）均為非商業技術教育衛星。"
for _, row in get_missing(r'^XW-').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit = f'LEO，{"~"+alt+" km，" if alt!="N/A" else ""}傾角 {inc}°'
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'希望號（XW / CAS）CubeSat，{name}',
                 '中國業餘無線電協會（CAMSAT）',
                 '業餘無線電 CubeSat（教育 / 轉發器）',
                 XW_BG,
                 '業餘無線電 CubeSat，不在 PRC 機動偵測分析範疇。')

# ─────────────────────────────────────────────────────────
# XJS（未知分類衛星）
# ─────────────────────────────────────────────────────────
for _, row in get_missing(r'^XJS ').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'SSO，{"~"+alt+" km，" if alt!="N/A" else ""}傾角 {inc}°',
                 f'XJS 系列，{name}',
                 '未公開（推測：軍事技術試驗）',
                 '未公開（推測：在軌技術試驗）',
                 'XJS 系列（星際），任務細節未公開。推測為先進技術試驗，可能涉及近距離接近操作（RPO）。',
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# SHIYAN 20 A/B/C（試驗二十號）
# ─────────────────────────────────────────────────────────
SY20_BG = "試驗二十號（Shiyan-20，SY-20）A/B/C 三星部署於 60° 傾角 ~790 km 軌道，2022 年 10~12 月分兩批入軌。60° 傾角兼顧中高緯度地區覆蓋（至北緯 60° / 俄羅斯、加拿大），可能用於 SIGINT / 通信試驗。"
for _, row in get_missing(r'SHIYAN 20').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'LEO，~{alt} km，傾角 {inc}°',
                 f'試驗二十號（Shiyan-20），{name}',
                 '未公開（推測：CASC / PLA）',
                 '空間技術試驗（60° 中高傾角）',
                 SY20_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# SHIYAN 27 A-F（試驗二十七號，SSO 99.7°，2025）
SY27_BG = "試驗二十七號（Shiyan-27）A/B/C/D/E/F 六星，2025 年 4 月同批發射（COSPAR 2025-078），部署於 99.7° 高傾角 SSO（接近 100° 的「太陽同步逆行」軌道）。六星星座可能用於遙感技術試驗或先進 ELINT/SAR 系統測試。資料極少。"
for _, row in get_missing(r'SHIYAN 27').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    make_profile(norad, name, cospar, launch, site,
                 'SSO（逆行），傾角 99.7°',
                 f'試驗二十七號（Shiyan-27），{name}',
                 '未公開（推測：CASC）',
                 '空間技術試驗（六星，99.7°）',
                 SY27_BG,
                 '未出現於 PRC 機動偵測 CSV（2025 年 4 月最新批次）。')

# ─────────────────────────────────────────────────────────
# CHUANG XIN 1 系列 / CX-19 / CX-20 A/B/C
# ─────────────────────────────────────────────────────────
CX1_BG = "創新一號（CX-1）系列是中國科學院微小衛星創新研究院（SITP）研製的技術試驗小衛星，1988~2014 年共 4 顆（01/02/03/04），部署於 ~780 km / 98.5~98.7° SSO，用於空間技術和有效載荷驗證。"
CX19_BG = "創新十九號（CX-19，NORAD 58505）採用 86.5° 近極軌（與 HULIANWANG DIGUI 同傾角）；創新二十號（CX-20 A/B/C，NORAD 58425~58427）採用 50° 中傾角，三星同批發射（2023 年 11 月）。這些衛星可能是 HULIANWANG 星座的早期技術驗證版本。"
for _, row in get_missing(r'CHUANG XIN').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit = f'SSO，~{alt} km，傾角 {inc}°' if alt != 'N/A' else f'LEO，傾角 {inc}°'
    if '19' in name or '20' in name:
        bg = CX19_BG
    else:
        bg = CX1_BG
    make_profile(norad, name, cospar, launch, site, orbit,
                 f'創新（Chuang Xin / CX）衛星，{name}',
                 '中國科學院微小衛星創新研究院（CAS SITP）',
                 '空間技術試驗 / 驗證',
                 bg,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

print('\n雜項大批次全部完成。')
