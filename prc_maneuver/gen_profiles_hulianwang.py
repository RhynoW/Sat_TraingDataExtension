"""
互聯網低軌（HULIANWANG DIGUI）154 顆批次 profile 生成
兩個軌道面：86.5°（近極軌）/ 50°（中傾角）
資料來源：sat_n2yo_metadata（直接從 DuckDB 讀取）
"""
import sys; sys.stdout.reconfigure(encoding='utf-8')
from pathlib import Path
import duckdb, pandas as pd

OUT = Path('sat_profiles')
OUT.mkdir(exist_ok=True)

def write_profile(filename, content):
    p = OUT / filename
    if p.exists():
        print(f'SKIP (exists): {filename}')
        return
    p.write_text(content, encoding='utf-8')
    print(f'CREATED: {filename}')

# 從 DuckDB 讀取完整清單
con = duckdb.connect('../space_db.duckdb', read_only=True)
df = con.execute('''
    SELECT norad_id, name_en, intl_code,
           CAST(launch_date AS DATE) as launch_date,
           launch_site,
           ROUND(inclination_deg,1) as inc
    FROM sat_n2yo_metadata
    WHERE name_en LIKE '%HULIANWANG%'
    ORDER BY norad_id
''').df()
con.close()

print(f'讀取 HULIANWANG DIGUI：{len(df)} 顆')

# 背景模板：按傾角選擇
BG_POLAR = """\
## 任務背景
互聯網低軌（HULIANWANG DIGUI，字面意為「互聯網低軌道」）是中國新興的
LEO 寬帶互聯網星座，目前已部署超過 154 顆（截至 2026 年 1 月），
以約每月 1~2 次批次發射持續擴充。

星座採用**雙軌道面設計**：
- **86.5° 近極軌**（本衛星所屬）：覆蓋南北兩極及高緯度地區，
  搭配 50° 中傾角軌道面形成全球覆蓋
- **50° 中傾角軌道面**：覆蓋南北緯 50° 的主要人口密集區

運營商和詳細技術規格尚未完全公開，推測屬中國國有或商業航天企業
（可能為中國電科、中國電信系統整合商或新型商業衛星公司）。
批次發射規模（每批 5~10 顆）顯示使用長征系列火箭搭車或單批專用發射。

目前軌道高度未記錄於目錄（衛星發射後軌道仍在穩定中），
根據同類 LEO 互聯網星座推測部署高度為 ~600~900 km。
"""

BG_MID = """\
## 任務背景
互聯網低軌（HULIANWANG DIGUI，字面意為「互聯網低軌道」）是中國新興的
LEO 寬帶互聯網星座，目前已部署超過 154 顆（截至 2026 年 1 月），
以約每月 1~2 次批次發射持續擴充。

星座採用**雙軌道面設計**：
- **50° 中傾角軌道面**（本衛星所屬）：覆蓋南北緯 50° 的主要人口密集區
  和主要航運通道（亞太、歐洲、北美、東南亞）
- **86.5° 近極軌**：補充高緯度及兩極覆蓋

運營商和詳細技術規格尚未完全公開，推測屬中國國有或商業航天企業。
批次發射規模（每批 5~10 顆）顯示使用長征系列火箭搭車或單批專用發射。

目前軌道高度未記錄於目錄（衛星發射後軌道仍在穩定中），
根據同類 LEO 互聯網星座推測部署高度為 ~600~900 km。
"""

# 發射場全名對照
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

created = 0
for _, row in df.iterrows():
    norad   = int(row['norad_id'])
    name    = str(row['name_en'])
    cospar  = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch  = str(row['launch_date'])
    site    = site_name(row['launch_site'])
    inc     = float(row['inc']) if pd.notna(row['inc']) else 0.0

    orbit_desc = (
        f'LEO，軌道高度待確認，傾角 {inc}°（近極軌）'
        if inc > 80 else
        f'LEO，軌道高度待確認，傾角 {inc}°（中傾角）'
    )
    bg = BG_POLAR if inc > 80 else BG_MID

    # 批次編號：從 COSPAR 取年份批次
    # 例：2024-240K → 批次 2024-240
    cospar_batch = '-'.join(cospar.split('-')[:2]) if cospar != 'N/A' else 'N/A'

    filename = f'{norad}_HULIANWANG_DIGUI_{name.split("-")[-1].strip()}.md'

    write_profile(filename, f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | 互聯網低軌（HULIANWANG DIGUI），第 {name.split("-")[-1].strip()} 顆 |
| 運營商 | 未公開（推測：中國商業 / 國有航天）|
| 任務類型 | 低軌寬帶互聯網通信（LEO Broadband Internet）|
| 發射日期 | {launch}（COSPAR {cospar_batch} 批）|
| 發射場 | {site} |
| 運載火箭 | N/A（未公開，長征系列搭車或專用發射）|
| 軌道 | {orbit_desc} |
| 質量 | N/A（未公開）|
{bg}
## 機動行為分析
本衛星目前無機動偵測評分（尚未出現於 PRC 機動 CSV 資料集），
可能原因：（1）部署時間較短，數據期間外；（2）星座相位展開機動尚未觸發
偵測演算法；（3）軌道維持策略與偵測閾值不符。

## 參考來源
- https://www.n2yo.com/satellite/?s={norad}
- data_quality: inferred
""")
    created += 1

print(f'\n全部完成：嘗試建立 {created} 顆 HULIANWANG DIGUI profile。')
