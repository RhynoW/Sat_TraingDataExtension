"""
BeiDou 導航衛星（64 顆）
三個世代：北斗一號（BeiDou-1）、北斗二號（BeiDou-2）、北斗三號（BeiDou-3）
三種軌道類型：GEO、IGSO（傾斜地球同步）、MEO
直接從 DuckDB 讀取，用模板批次建立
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
           ROUND(perigee_km,0)  as perigee,
           ROUND(apogee_km,0)   as apogee
    FROM sat_n2yo_metadata
    WHERE name_en LIKE '%BEIDOU%'
    ORDER BY norad_id
''').df()
con.close()

existing = {int(p.stem.split('_')[0]) for p in OUT.glob('*.md')}
df = df[~df['norad_id'].isin(existing)]
print(f'待建 BeiDou: {len(df)} 顆')

# ─────────────────────────────────────────────────────────
# 軌道類型判別
# ─────────────────────────────────────────────────────────
def classify(name_en, inc):
    """返回 (gen, orbit_type, orbit_desc, mission_type)"""
    n = name_en.upper()
    # 世代
    if 'BEIDOU-3' in n or 'BEIDOU 3' in n or 'BEIDOU 3M' in n:
        gen = '3'
    elif 'BEIDOU-2' in n or 'BEIDOU 2' in n or 'BEIDOU M' in n or 'BEIDOU G' in n or 'BEIDOU IGSO' in n:
        gen = '2'
    elif any(x in n for x in ['I1-S','I2-S','M3-S','BEIDOU-3 M1','BEIDOU-3 M2']):
        gen = '3V'  # 驗證星
    else:
        gen = '1'

    # 軌道類型
    if 'GEO' in n or (inc is not None and not pd.isna(inc) and inc < 5.0):
        otype = 'GEO'
        odesc = 'GEO，~35,786 km，傾角 ~0°'
        mtype = '地球靜止軌道（GEO），長期駐守固定赤道位置'
    elif 'IGSO' in n or (inc is not None and not pd.isna(inc) and 45.0 <= inc <= 65.0 and 'M' not in n.split('BEIDOU')[-1][:5]):
        otype = 'IGSO'
        i = round(inc, 1) if inc and not pd.isna(inc) else 55.0
        odesc = f'IGSO（傾斜地球同步），~35,786 km，傾角 {i}°'
        mtype = '傾斜地球同步軌道（IGSO）/ 大橢圓 8 字形地面軌跡'
    else:
        otype = 'MEO'
        i = round(inc, 1) if inc and not pd.isna(inc) else 55.0
        odesc = f'MEO，~21,500 km，傾角 {i}°'
        mtype = '中圓地球軌道（MEO），24 顆全球均勻分布'
    return gen, otype, odesc, mtype

# 世代背景模板
BG = {
    '1': """\
## 任務背景
北斗一號（BeiDou-1）是中國第一代衛星導航系統（RDSS，雙向定位），
2000~2007 年間部署 4 顆 GEO 衛星（包含 1D 備份星）。
北斗一號採用有源（主動）定位：用戶向衛星發送信號，系統計算後回傳位置，
不同於 GPS 的無源接收模式。主要服務中國境內用戶，精度 20 m（水平）。
北斗一號現已停用，由北斗二號和三號接替。
""",
    '2': """\
## 任務背景
北斗二號（BeiDou-2）是中國第二代衛星導航系統，2007~2016 年部署，
提供亞太地區無源（被動）定位服務（RNSS），精度 10 m（公開）/ 0.2 m（授權）。
系統組成：5 顆 GEO + 5 顆 IGSO + 4 顆 MEO，2012 年正式開放亞太服務。
GEO 衛星定點在 58.75°E、80°E、110.5°E、140°E（G1~G5 各自定點）。
""",
    '3': """\
## 任務背景
北斗三號（BeiDou-3）是中國全球衛星導航系統（GNSS），2015~2020 年部署完成，
2020 年 6 月宣布全球服務（完整星座）。系統由 24 顆 MEO + 3 顆 IGSO + 3 顆 GEO 構成：
- **MEO（~21,500 km，55°）**：24 顆均勻分布 3 個軌道面，全球覆蓋
- **IGSO（~35,786 km，55° 傾角）**：3 顆 8 字形地面軌跡，增強亞太精度
- **GEO（赤道靜止）**：3 顆（G1/G2/G3），廣域增強 + RDSS 服務

BeiDou-3 提供兩項新功能：短報文通信（SMCS，14 KB 短訊）和國際搜救（SAR，
接入 COSPAS-SARSAT 系統）。民用 B1C/B2a 訊號精度 ~2.5 m。
""",
    '3V': """\
## 任務背景
此衛星為 **北斗三號驗證星（BeiDou-3 試驗）**，用於驗證北斗三號新型原子鐘、
星間鏈路（ISL）和信號體制，在 2015~2016 年先行部署，
為正式 BeiDou-3 星座（2017~2020 年大規模部署）奠定技術基礎。
""",
}

site_map = {
    'XSC': '西昌衛星發射中心（XSC）',
    'TSC': '太原衛星發射中心（TSC）',
    'JSC': '酒泉衛星發射中心（JSC）',
    'WSC': '文昌航天發射場（WSC）',
}

def site_name(s):
    if not isinstance(s, str): return 'N/A'
    for k, v in site_map.items():
        if k in s: return v
    return s

for _, row in df.iterrows():
    norad   = int(row['norad_id'])
    name    = str(row['name_en'])
    cospar  = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch  = str(row['launch_date'])
    site    = site_name(row['launch_site'])
    inc     = row['inc'] if pd.notna(row['inc']) else None
    perigee = row['perigee'] if pd.notna(row['perigee']) else None
    apogee  = row['apogee'] if pd.notna(row['apogee']) else None

    gen, otype, odesc, mtype = classify(name, inc)

    # 代際中文
    gen_cn = {'1': '北斗一號（BeiDou-1）', '2': '北斗二號（BeiDou-2）',
              '3': '北斗三號（BeiDou-3）', '3V': '北斗三號驗證星（BeiDou-3V）'}.get(gen, '北斗（BeiDou）')
    bg_text = BG.get(gen, BG['3'])

    # 安全文件名
    fname_base = name.replace(' ', '_').replace('-', '_').replace('/', '_')

    write_profile(f'{norad}_{fname_base}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | {gen_cn}，{name} |
| 運營商 | 中國衛星導航系統管理辦公室（CSNO）/ CASC |
| 任務類型 | 衛星導航（GNSS）— {mtype} |
| 發射日期 | {launch} |
| 發射場 | {site} |
| 運載火箭 | 長征三號乙（CZ-3B）/ 長征三號甲（CZ-3A，早期）|
| 軌道 | {odesc} |
| 質量 | ~1,000 kg（MEO）/ ~4,600 kg（GEO/IGSO）推測 |
{bg_text}
## 機動行為分析
BeiDou 導航衛星（{otype}）位於高軌（>20,000 km），未出現於 LEO 機動偵測 CSV。
LEO 機動偵測演算法不適用於 GEO/IGSO/MEO 軌道。

## 參考來源
- https://space.skyrocket.de/doc_sdat/beidou-3.htm
- https://www.n2yo.com/satellite/?s={norad}
""")

print('\nBeiDou 全部完成。')
