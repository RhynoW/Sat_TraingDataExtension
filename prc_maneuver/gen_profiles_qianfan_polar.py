"""
QIANFAN 89° 近極軌批次（95 顆）
區別於 55° 中傾角批（已建）
直接從 DuckDB sat_n2yo_metadata 讀取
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
           ROUND(perigee_km,0) as perigee
    FROM sat_n2yo_metadata
    WHERE name_en LIKE '%QIANFAN%'
      AND ROUND(inclination_deg,0) = 89
    ORDER BY norad_id
''').df()
con.close()

existing = {int(p.stem.split('_')[0]) for p in OUT.glob('*.md')}
df = df[~df['norad_id'].isin(existing)]
print(f'待建 QIANFAN 89° 近極軌: {len(df)} 顆')

site_map = {
    'TSC': '太原衛星發射中心（TSC）',
    'JSC': '酒泉衛星發射中心（JSC）',
    'XSC': '西昌衛星發射中心（XSC）',
    'WSC': '文昌航天發射場（WSC）',
    'YSLA': '黃海發射場（YSLA）',
}

def site_name(s):
    if not isinstance(s, str): return 'N/A（未公開）'
    for k, v in site_map.items():
        if k in s:
            return v
    return s

BG = """\
## 任務背景
千帆（Qianfan）星座是由上海垣信衛星科技有限公司（SSST）運營的中國
低軌寬帶互聯網星座，目標 13,000 顆衛星的超大規模 LEO 系統。

星座採用**雙軌道面設計**：
- **55° 中傾角面**（已另行建立 profile）：覆蓋南北緯 55° 主要人口密集區
- **89° 近極軌面**（本衛星所屬）：覆蓋兩極及全球高緯度地區（北極航道、
  資源開採區、科考站），與 55° 批次協同形成全球無縫覆蓋

89° 批次部署於 ~800~900 km 軌道高度，比 55° 批次（~1,160 km）低，
有助於降低信號延遲並增加極區覆蓋密度。

**發射時程（89° 批次）：**
| 批次 COSPAR | 發射日期 | 衛星數 |
|-------------|----------|--------|
| 2024-140     | 2024-08-06 | 18 顆（QIANFAN 1~18）|
| 2024-185     | 2024-10-15 | 多顆（QIANFAN 27/29~36）|
| 2024-232     | 2024-12-05 | 18 顆（QIANFAN 37~54）|
| 2025-016     | 2025-01-23 | 18 顆（QIANFAN 55~72）|
| 2025-046     | 2025-03-11 | 18 顆（QIANFAN 73~90）|
| 2025-233     | 2025-10-17 | 18 顆（QIANFAN 91~108）|
"""

created = 0
for _, row in df.iterrows():
    norad   = int(row['norad_id'])
    name    = str(row['name_en'])
    cospar  = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch  = str(row['launch_date'])
    site    = site_name(row['launch_site'])
    inc     = float(row['inc']) if pd.notna(row['inc']) else 89.0
    perigee = int(row['perigee']) if pd.notna(row['perigee']) else None
    orbit_str = f'LEO，~{perigee} km，傾角 {inc}°（近極軌）' if perigee else f'LEO，軌道高度待確認，傾角 {inc}°（近極軌）'
    cospar_batch = '-'.join(cospar.split('-')[:2]) if cospar != 'N/A' else 'N/A'
    num = name.split('-')[-1].strip()

    write_profile(f'{norad}_QIANFAN-{num}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 千帆（Qianfan），第 {num} 顆，**89° 近極軌批次** |
| 運營商 | 上海垣信衛星科技有限公司（SSST）|
| 任務類型 | 低軌寬帶互聯網（LEO Broadband Internet）|
| 發射日期 | {launch}（COSPAR {cospar_batch} 批）|
| 發射場 | {site} |
| 運載火箭 | N/A（長征系列，未公開）|
| 軌道 | {orbit_str} |
| 質量 | ~200 kg（推測）|
{BG}
## 機動行為分析
本衛星目前無機動偵測評分，可能原因：相位展開機動未觸發偵測閾值，
或數據覆蓋期間尚未執行可偵測的軌道機動。

## 參考來源
- https://www.n2yo.com/satellite/?s={norad}
- data_quality: inferred
""")
    created += 1

print(f'\n完成：嘗試建立 {created} 顆 QIANFAN 89° 近極軌 profile。')
