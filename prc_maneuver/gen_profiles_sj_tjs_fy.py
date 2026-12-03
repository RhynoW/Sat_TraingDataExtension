"""
SJ（實踐）/ TJS（通信技術試驗）/ FENGYUN 1/2/3/4 批次建立（88 顆）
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
df = con.execute('''
    SELECT norad_id, name_en, intl_code,
           CAST(launch_date AS DATE) as launch_date,
           launch_site,
           ROUND(inclination_deg,1) as inc,
           ROUND(perigee_km,0) as perigee,
           ROUND(apogee_km,0) as apogee
    FROM sat_n2yo_metadata
    WHERE (name_en LIKE '%SJ-%'
        OR name_en LIKE 'TJS-%'
        OR name_en LIKE '%FENGYUN%'
        OR name_en LIKE '%SHIJIAN%')
      AND name_en NOT LIKE '%DEB%'
    ORDER BY norad_id
''').df()
con.close()

existing = {int(p.stem.split('_')[0]) for p in OUT.glob('*.md')}
df = df[~df['norad_id'].isin(existing)]
print(f'待建: {len(df)} 顆')

site_map = {
    'XSC': '西昌衛星發射中心（XSC）', 'TSC': '太原衛星發射中心（TSC）',
    'JSC': '酒泉衛星發射中心（JSC）', 'WSC': '文昌航天發射場（WSC）',
}
def site_name(s):
    if not isinstance(s, str): return 'N/A'
    for k, v in site_map.items():
        if k in s: return v
    return s

def fval(v, fmt='.0f'):
    return 'N/A' if (v is None or (isinstance(v, float) and pd.isna(v))) else f'{v:{fmt}}'

# ═════════════════════════════════════════════════════════
# FENGYUN 1 A/B/C/D（SSO 極軌氣象）
# ═════════════════════════════════════════════════════════
FY1_BG = """\
## 任務背景
風雲一號（Fengyun-1，FY-1）是中國第一代極軌氣象衛星，1988~2002 年共發射
A/B/C/D 四顆，部署於 ~850~880 km / 99° SSO。搭載多通道可見光紅外掃描輻射計
（MVISR）提供每日全球雲系圖像，開啟中國業務氣象衛星時代。
FY-1A/1B 早期出現姿控故障，1C 運行穩定直到 2007 年中國反衛星測試（ASAT）
將其摧毀，留下龐大的碎片雲（>3,000 片）。1D 為備份星，現已退役。
"""

for _, row in df[df['name_en'].str.startswith('FENGYUN 1')].iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fval(row['inc']); alt = fval(row['perigee'])
    fname = name.replace(' ','_')
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 風雲一號（Fengyun-1），{name} |
| 運營商 | 中國氣象局（CMA）/ 國家衛星氣象中心（NSMC）|
| 任務類型 | 極軌氣象衛星（SSO 第一代）|
| 發射日期 | {launch} |
| 發射場 | {site} |
| 軌道 | SSO，~{alt} km，傾角 {inc}° |
{FY1_BG}
## 機動行為分析
老舊退役衛星（1988~2002），未出現於近期機動偵測 CSV。

## 參考來源
- https://space.skyrocket.de/doc_sdat/fy-1.htm
- https://www.n2yo.com/satellite/?s={norad}
""")

# ═════════════════════════════════════════════════════════
# FENGYUN 2 A~H（GEO 自旋掃描）及其 AKM 殘體
# ═════════════════════════════════════════════════════════
FY2_BG = """\
## 任務背景
風雲二號（Fengyun-2，FY-2）是中國第一代靜止氣象衛星（GEO），1997~2018 年
共發射 A/B/C/D/E/F/G/H 八顆，定點於東經 80°~123.5°（各顆定點位置不同）。
採用自旋穩定設計（自旋速率 ~100 rpm），搭載可見光/紅外雙通道自旋掃描輻射計
（S-VISSR），提供中國及周邊的靜止雲圖、海面溫度和大氣廓線。
FY-2G（2015 年入軌）和 FY-2H（2018 年入軌）現仍在軌服務（FY-2H 主要服務
非洲和印度洋，支援國際發展合作）。各顆 AKM（遠地點變軌發動機）殘體
在轉移軌道中被分離並留在不同的中間軌道。
"""

for _, row in df[df['name_en'].str.contains('FENGYUN 2')].iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    is_akm = 'AKM' in name
    orbit_type = '殘留在中間軌道（AKM 分離後）' if is_akm else 'GEO，~35,786 km，傾角 ~0~15°'
    task_type = '**AKM 殘體**（近地點變軌發動機殘件，非主動衛星）' if is_akm else 'GEO 靜止氣象衛星（自旋穩定）'
    fname = name.replace(' ','_')
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 風雲二號（Fengyun-2），{name} |
| 運營商 | 中國氣象局（CMA）|
| 任務類型 | {task_type} |
| 發射日期 | {launch} |
| 發射場 | {site} |
| 軌道 | {orbit_type} |
{FY2_BG}
## 機動行為分析
GEO 氣象衛星 / AKM 殘體，未出現於 LEO 機動偵測 CSV（軌道高度 >>35,000 km）。

## 參考來源
- https://space.skyrocket.de/doc_sdat/fy-2.htm
- https://www.n2yo.com/satellite/?s={norad}
""")

# ═════════════════════════════════════════════════════════
# FENGYUN 3 A/B/D/E/F（SSO 極軌業務衛星，3C 已建）
# ═════════════════════════════════════════════════════════
FY3_BG = """\
## 任務背景
風雲三號（Fengyun-3，FY-3）是中國第二代極軌氣象衛星，2008 年至今持續部署，
為 WMO 全球極地觀測系統（GOS）的正式成員。系統採用「上午星 + 下午星」雙星
組合（FY-3D 為下午，FY-3B/E 為上午，FY-3F 為黎明星），搭載多種載荷：
MERSI（中解析率光譜成像儀，250 m）、MWTS（微波溫度計）、MWHS（微波溼度計）、
HIRAS（高光譜紅外大氣探測儀），精度優於 FY-2 系列，垂直解析達 1 km（大氣廓線）。
FY-3E（2021 年，黎明星，~05:30 LST）是全球首顆黎明軌道氣象衛星。
"""

for _, row in df[df['name_en'].str.match(r'FENGYUN 3[A-Z]?$')].iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fval(row['inc']); alt = fval(row['perigee'])
    fname = name.replace(' ','_')
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 風雲三號（Fengyun-3），{name} |
| 運營商 | 中國氣象局（CMA）/ NSMC |
| 任務類型 | 極軌氣象衛星（SSO 第二代）|
| 發射日期 | {launch} |
| 發射場 | {site} |
| 軌道 | SSO，~{alt} km，傾角 {inc}° |
{FY3_BG}
## 機動行為分析
SSO 極軌氣象衛星，標準 LTAN 維持機動，未出現於 PRC 機動偵測 CSV（評分偏低或無數據覆蓋）。

## 參考來源
- https://space.skyrocket.de/doc_sdat/fy-3.htm
- https://www.n2yo.com/satellite/?s={norad}
""")

# ═════════════════════════════════════════════════════════
# FENGYUN 4 A/B/C（GEO 新一代掃描成像輻射計）
# ═════════════════════════════════════════════════════════
FY4_BG = """\
## 任務背景
風雲四號（Fengyun-4，FY-4）是中國第三代靜止氣象衛星（GEO），採用三軸穩定設計，
搭載 16 通道掃描成像輻射計（AGRI，250~4,000 m）和閃電成像儀（LMI）。
FY-4A（2016 年）是中國首顆高性能三軸穩定靜止氣象衛星，AGRI 解析度達 500 m，
FY-4B（2021 年）進一步升級；FY-4C（2025 年）為最新業務星。
FY-4 與美國 GOES-16 / 歐洲 Meteosat-12 同屬「新一代靜止氣象衛星」世代。
"""

for _, row in df[df['name_en'].str.contains('FENGYUN 4') | df['name_en'].str.contains('FENGYUNG-4')].iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    fname = name.replace(' ','_').replace('-','_')
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 風雲四號（Fengyun-4），{name} |
| 運營商 | 中國氣象局（CMA）/ NSMC |
| 任務類型 | GEO 靜止氣象衛星（三軸穩定，AGRI + LMI）|
| 發射日期 | {launch} |
| 發射場 | {site} |
| 軌道 | GEO，~35,786 km，傾角 ~0~3° |
{FY4_BG}
## 機動行為分析
GEO 靜止氣象衛星，不在 LEO 機動偵測範圍。

## 參考來源
- https://space.skyrocket.de/doc_sdat/fy-4.htm
- https://www.n2yo.com/satellite/?s={norad}
""")

# ═════════════════════════════════════════════════════════
# SJ（實踐）系列
# ═════════════════════════════════════════════════════════
# 個別敘述 dict
SJ_NOTES = {
    '22996':  ('SJ-4', 'LEO，~378 km，傾角 29.1°', '空間物理與輻射環境監測（較低傾角試驗）'),
    '25731':  ('SJ-5', 'SSO，~845 km，傾角 98.7°', '遙感技術試驗，搭乘 FENGYUN 1C 同批發射'),
    '28413':  ('SJ-6A', 'SSO，~517 km，傾角 97.6°', '雙星對技術試驗（與 SJ-6B 組成近距離編隊）'),
    '28414':  ('SJ-6B', 'SSO，~552 km，傾角 97.6°', '雙星對技術試驗（與 SJ-6A 同批）'),
    '29505':  ('SJ-6C', 'SSO，~522 km，傾角 97.6°', '第二對 SJ-6 雙星試驗（與 SJ-6D）'),
    '29506':  ('SJ-6D', 'SSO，~562 km，傾角 97.7°', '第二對 SJ-6 雙星試驗（與 SJ-6C）'),
    '33408':  ('SJ-6E', 'SSO，~517 km，傾角 97.9°', '第三對 SJ-6 雙星試驗（與 SJ-6F）'),
    '33409':  ('SJ-6F', 'SSO，~549 km，傾角 97.9°', '第三對 SJ-6 雙星試驗（與 SJ-6E）'),
    '37179':  ('SJ-6G', 'SSO，~509 km，傾角 97.8°', '第四對 SJ-6 雙星試驗（與 SJ-6H）'),
    '37180':  ('SJ-6H', 'SSO，~569 km，傾角 97.9°', '第四對 SJ-6 雙星試驗（與 SJ-6G）'),
    '49962':  ('SHIJIAN 6 05B', 'SSO，~538 km，傾角 97.4°', 'SJ-6 系列第 5 對，B 星，2021 年發射'),
    '28737':  ('SJ-7', 'SSO，~502 km，傾角 97.7°', '在軌機動技術試驗（曾接近 FENGYUN 1C），驗證近距離接觸能力'),
    '36088':  ('SJ-11-01', 'SSO，~682 km，傾角 98.0°', 'SJ-11 快速響應衛星系列首顆，2009 年'),
    '37765':  ('SJ-11-02', 'SSO，~678 km，傾角 98.3°', 'SJ-11 快速響應系列第 2 顆'),
    '37730':  ('SJ-11-03', 'SSO，~682 km，傾角 97.9°', 'SJ-11 快速響應系列第 3 顆'),
    '39202':  ('SJ-11-05', 'SSO，~677 km，傾角 98.3°', 'SJ-11 快速響應系列第 5 顆'),
    '39624':  ('SJ-11-06', 'SSO，~686 km，傾角 98.0°', 'SJ-11 快速響應系列第 6 顆'),
    '40261':  ('SJ-11-07', 'SSO，~680 km，傾角 98.0°', 'SJ-11 快速響應系列第 7 顆'),
    '40286':  ('SJ-11-08', 'SSO，~672 km，傾角 98.3°', 'SJ-11 快速響應系列第 8 顆'),
    '36596':  ('SJ-12', 'SSO，~520 km，傾角 97.8°', '中國首顆驗證在軌接近操作（RPO）的衛星，曾接近 SJ-6F 展示交會能力'),
    '39210':  ('SHIJIAN-15', 'SSO，~659 km，傾角 98.1°', '在軌實驗平台試驗'),
    '39358':  ('SHIJIAN-16', 'LEO，~587 km，傾角 75.0°', '空間環境與新技術試驗，75° 傾角較特殊'),
    '38860':  ('SJ-9A', 'SSO，~602 km，傾角 97.7°', '編隊飛行技術試驗（與 SJ-9B，驗證近距離自主交會）'),
    '38861':  ('SJ-9B', 'SSO，~590 km，傾角 97.6°', '編隊飛行技術試驗（與 SJ-9A）'),
    '41838':  ('SJ-17', 'GEO，~35,786 km，傾角 5.5°', 'GEO 衛星壽命延伸演示（Electric Orbit Raising / GEO 近距離接近操作）'),
    '44910':  ('SJ-20', 'GEO，~35,786 km，傾角 4.7°', '高通量 GEO 通信技術試驗（搭乘 CZ-5 成功首飛）'),
    '49330':  ('SJ-21', 'GEO，~35,786 km，傾角 4.9°', '⚠️ 在軌服務/碎片清除演示 — 2022 年曾拖帶 BEIDOU G2 老舊衛星，引發高度關注'),
    '49382':  ('SJ-21 AKM', '中間轉移軌道（AKM 殘體）', 'SJ-21 AKM 遠地點發動機殘件'),
    '55131':  ('SJ-23', 'GEO，~35,786 km，傾角 3.5°', '在軌試驗（推測為通信 / 軍事技術試驗），2023 年初入軌'),
    '55180':  ('SJ-23 AKM', '中間軌道（AKM 殘體）', 'SJ-23 AKM 殘件'),
    '62485':  ('SJ-25', 'GEO，~35,786 km，傾角 4.9°', '2025 年初 GEO 試驗衛星，任務未公開'),
    '66549':  ('SJ-28', 'GEO，~35,786 km，傾角 4.7°', '2025 年末 GEO 試驗衛星，任務未公開'),
    '61444':  ('SJ-19', 'GEO（推測）', '2024 年 9 月 SJ-19，任務未公開'),
    '67302':  ('SJ-29A', 'GEO，~35,786 km，傾角 3.2°', '2025 年末 SJ-29 雙星（A/B）之 A 星'),
    '67403':  ('SJ-29B', 'GEO，~35,786 km，傾角 3.2°', '2025 年末 SJ-29 雙星之 B 星（同批 A）'),
}

SJ11_BG = '試驗三十一號（SJ-11）是中國低軌快速響應衛星系列，採用 ~680 km / 98° SSO，主要用於空間環境試驗和新技術在軌驗證。'

for _, row in df[df['name_en'].str.contains(r'SJ-|SHIJIAN', regex=True)].iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    note_key = str(norad)
    if note_key in SJ_NOTES:
        short_name, orbit_str, specific_note = SJ_NOTES[note_key]
    else:
        short_name = name
        inc = fval(row['inc']); alt = fval(row['perigee'])
        orbit_str = f'~{alt} km，傾角 {inc}°'
        specific_note = '任務未公開（推測：技術試驗）'
    fname = name.replace(' ','_').replace('-','_').replace('(','').replace(')','')
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 實踐（Shijian / SJ）系列，{short_name} |
| 運營商 | 中國航天科技集團（CASC）/ CAST |
| 任務類型 | 空間技術試驗（在軌驗證）|
| 發射日期 | {launch} |
| 發射場 | {site} |
| 軌道 | {orbit_str} |

## 任務背景
{specific_note}。
「實踐」（SJ）系列是中國長期運行的技術試驗衛星計畫，從 1970 年代起延伸至今，
覆蓋各種新技術驗證。

## 機動行為分析
{'GEO / AKM 殘體，不在 LEO 機動偵測範圍。' if ('GEO' in orbit_str or 'AKM' in specific_note) else '未出現於近期機動偵測 CSV 或評分偏低。'}

## 參考來源
- https://www.n2yo.com/satellite/?s={norad}
- data_quality: inferred
""")

# ═════════════════════════════════════════════════════════
# TJS（通信技術試驗）系列
# ═════════════════════════════════════════════════════════
TJS_BG = """\
## 任務背景
通信技術試驗（TJS，Tongxin Jishu Shiyan）系列是中國用於測試新型通信技術
的靜止 / 準靜止衛星系列，主要服務中國軍事和政府通信系統的新技術驗證。

2015~2025 年密集發射（TJS-1 至 TJS-23+），涵蓋：
- **GEO 軌道（傾角 <6°）**：大多數 TJS，定點在特定經度，服務特定覆蓋區
- **高傾角軌道（63°）**：TJS-13（63.7°）、TJS-21（63.3°）——推測為高緯度
  通信試驗（類 Molniya 軌道架構或彈道分析任務）

AKM（遠地點發動機）是主衛星進入 GEO 後分離的推進殘件，留在中間軌道。
"""

for _, row in df[df['name_en'].str.startswith('TJS')].iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = row['inc'] if pd.notna(row['inc']) else 0.0
    is_akm = 'AKM' in name
    orbit_desc = ('殘留在中間轉移軌道（AKM 分離後）' if is_akm
                  else (f'高傾角準靜止，傾角 {inc}°（Molniya 類架構）' if inc > 45
                  else f'GEO，~35,786 km，傾角 {inc}°'))
    task = ('**AKM 殘體**（遠地點發動機分離件）' if is_akm
            else ('高傾角 GEO 軌道通信技術試驗' if inc > 45
            else 'GEO 通信技術試驗（軍事 / 政府）'))
    fname = name.replace(' ','_').replace('-','_')
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 通信技術試驗（TJS），{name} |
| 運營商 | 中國人民解放軍（PLA）/ CASC（推測）|
| 任務類型 | {task} |
| 發射日期 | {launch} |
| 發射場 | {site} |
| 運載火箭 | 長征三號乙（CZ-3B，推測）|
| 軌道 | {orbit_desc} |
{TJS_BG}
## 機動行為分析
GEO / 高軌衛星，不在 LEO 機動偵測範圍。

## 參考來源
- https://www.n2yo.com/satellite/?s={norad}
- data_quality: inferred
""")

print('\nSJ / TJS / FENGYUN 全部完成。')
