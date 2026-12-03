"""
雜項命名衛星第二大批次
群組：GAOFEN (1/4/5/6/9/11/13) / SHIYAN-5~29 / TIANQI剩餘 / ZY /
      HAIYANG 1/1B / YUNHAI 3 / 科學衛星 (DAMPE/QSS/TANSAT/GECAM/ASO-S/Einstein/Doublestar) /
      LT-1 / 國際合作衛星(CBERS/PAKSAT/VENESAT等) / 其他命名雜項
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

def get_missing(pattern, regex=True):
    sub = df_all[df_all['name_en'].str.contains(pattern, regex=regex, na=False)]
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
    fname = (name.replace(' ', '_').replace('-', '_').replace('(', '').replace(')', '')
             .replace('/', '_').replace('.', '').replace('\'', ''))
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
# GAOFEN 系列（高分衛星，剩餘未建）
# ─────────────────────────────────────────────────────────
GF_NOTES = {
    r'GAOFEN 1$':   ('GF-1，2 m 全色 / 8 m 多光譜 + 寬覆蓋 WFV 16 m，SSO ~645 km', '2 m 全色光學遙感（CCD，SSO）'),
    r'GAOFEN 4$':   ('GF-4，GEO 靜止 50 m 全色 / 400 m 中波紅外，0.4° GEO，實現 20 秒重訪', 'GEO 光電遙感（50 m / 20 s 重訪）'),
    r'GAOFEN 5$':   ('GF-5 高光譜衛星，可見 ~ SWIR 330 波段 / 熱紅外，SSO ~705 km', '高光譜遙感（VNIC + TIR，SSO）'),
    r'GAOFEN 5 01A': ('GF-5 01A，GF-5 更新版，搭載大氣微量氣體監測儀，SSO ~705 km', '高光譜 + 大氣成分探測（SSO）'),
    r'GAOFEN 6$':   ('GF-6，寬幅 800 km 農業遙感（8 波段，16 m），與 GF-1 編隊縮短重訪', '農業廣域遙感（16 m，SSO）'),
    r'GAOFEN 9$':   ('GF-9，亞米級高解析度光學衛星（0.5~1 m），主要服務軍方偵察需求', '軍民兩用高解析光學（<1 m，SSO）'),
    r'GAOFEN 11$':  ('GF-11，高解析度光學衛星（0.1~0.3 m 推測），詳細參數未公開', '軍民兩用極高解析光學（推測 < 0.5 m）'),
    r'GAOFEN 13$':  ('GF-13，GEO 高分辨率光學衛星（~0.3°GEO），為中國首顆 GEO 亞米級衛星', 'GEO 高解析光學（推測 ~0.5 m，0.3°）'),
    r'GAOFEN 13 02': ('GF-13-02，GF-13 的後續星，延續 GEO 高解析光學能力', 'GEO 高解析光學（後續衛星）'),
}
GF_BG = '高分（Gaofen）衛星系列是中國高解析度對地觀測系統（CHEOS）的核心，由 CASC 製造。包含可見光（全色 + 多光譜）、SAR、高光譜和 GEO 等多種類型，提供國土資源、農業、災害、環境和國防多用途遙感服務。'
for pattern, (orbit_note, mission_type) in GF_NOTES.items():
    for _, row in get_missing(pattern).iterrows():
        norad = int(row['norad_id']); name = str(row['name_en'])
        cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
        launch = str(row['launch_date']); site = site_name(row['launch_site'])
        inc = fv(row['inc']); alt = fv(row['perigee'])
        orbit_str = f'GEO，~35,786 km，傾角 {inc}°' if 'GEO' in orbit_note else f'SSO，~{alt} km，傾角 {inc}°'
        make_profile(norad, name, cospar, launch, site, orbit_str,
                     f'高分（Gaofen）系列，{name}',
                     'CASC / 中國資源衛星應用中心（CRESDA）',
                     mission_type, GF_BG,
                     '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# SHIYAN 剩餘（試驗系列，SY-5/6/7/9/10/11/12/13/19/22/25/29）
# ─────────────────────────────────────────────────────────
SY_NOTES = {
    49258:  ('SHIYAN 10 (SY-10)', '63.1°，GEO 輔助試驗，任務未公開（~600 km）', '在軌試驗（63.1°，機動能力待確認）'),
    54878:  ('SHIYAN 10 02 (SY-10 02)', '任務未公開，可能為 SY-10 後續', '在軌試驗（後續型）'),
    49501:  ('SHIYAN 11 (SY-11)', '任務未公開，可能為通信或技術試驗', '在軌試驗（未公開）'),
    50321:  ('SHIYAN 12 01 (SY-12 01)', '3.5° 低傾角 GEO 轉移試驗，可能為 GEO 電推進試驗衛星', '電推進 / GEO 機動試驗（3.5°）'),
    50322:  ('SHIYAN 12 02 (SY-12 02)', '3.5° 低傾角，SY-12 雙星任務', '電推進 / GEO 機動試驗（3.5°，雙星）'),
    51102:  ('SHIYAN 13 (SY-13)', 'SSO ~395 km 極低軌道，可能為大氣密度/氣動試驗', '極低軌道大氣/氣動試驗（SSO ~395 km）'),
    55861:  ('SHIYAN 19 (SY-19)', 'SSO ~411 km 極低軌道，延續 SY-13 類任務', '極低軌道試驗（SSO ~411 km）'),
    55242:  ('SHIYAN 22A (SY-22A)', '雙星任務，任務未公開', '在軌試驗（雙星，未公開）'),
    55243:  ('SHIYAN 22B (SY-22B)', '雙星任務，任務未公開', '在軌試驗（雙星，未公開）'),
    57047:  ('SHIYAN 25 (SY-25)', 'SSO ~269 km 超低軌道（離大氣層邊緣約 100 km），短期任務', '超低軌道試驗（~269 km，短壽命）'),
    65486:  ('SHIYAN 29', '28.7° 低傾角，2025 年最新試驗衛星', '在軌試驗（28.7°，2025 年）'),
    45859:  ('SHIYAN 6 02 (SY-6 02)', 'SSO ~606 km，SY-6 系列第 2 顆', 'SSO 技術試驗（~606 km）'),
    48157:  ('SHIYAN 6 03 (SY-6 03)', 'SSO ~946 km 高軌 SSO，SY-6 系列第 3 顆', 'SSO 技術試驗（~946 km）'),
    47851:  ('SHIYAN 9 (SY-9)', '16.7° 中低傾角，任務未公開', '在軌試驗（16.7°，未公開）'),
    39455:  ('SHIYAN-5 (SY-5)', 'SSO ~744 km，SY-5 技術試驗', 'SSO 技術試驗（~744 km）'),
    39209:  ('CHUANGXIN-3 (CX-3)', 'SSO ~651 km，創新三號', '技術試驗（SSO ~651 km）'),
    39208:  ('SHIYAN-7 (SY-7)', 'SSO ~655 km，SY-7（曾釋放小型機械臂，疑似 RPO 試驗）⚠️ RPO 能力驗證', '⚠️ SSO RPO 試驗（~655 km，曾操作機械臂接近其他衛星）'),
}
SY_BG = '試驗（Shiyan）系列是中國廣義「技術試驗」衛星，涵蓋多種任務類型（空間環境測量、推進技術、載荷驗證、在軌服務 RPO）。因任務多屬機密或半公開，任務細節以軌道特徵和公開情報推斷。SY-7（NORAD 39208）已知在 2013 年釋放小衛星並操作機械臂，具備近距離接近操作（RPO）能力。'
for _, row in df_all[df_all['norad_id'].isin(SY_NOTES) & ~df_all['norad_id'].isin(existing)].iterrows():
    norad = int(row['norad_id']); cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    disp_name, orbit_note, mission_type = SY_NOTES[norad]
    orbit_str = f'LEO/SSO，~{alt} km，傾角 {inc}°' if alt != 'N/A' else f'LEO，傾角 {inc}°（高度待確認）'
    make_profile(norad, disp_name, cospar, launch, site, orbit_str,
                 f'試驗（Shiyan / SY）系列，{disp_name}',
                 'CASC / 解放軍（多屬機密任務）',
                 mission_type, SY_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# 剩餘未知 SHIYAN（用通用模板）
for _, row in get_missing(r'SHIYAN').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit_str = f'LEO，~{alt} km，傾角 {inc}°' if alt != 'N/A' else f'傾角 {inc}°（高度未知）'
    make_profile(norad, name, cospar, launch, site, orbit_str,
                 f'試驗（Shiyan）系列，{name}',
                 'CASC / 解放軍',
                 '在軌技術試驗（未公開）',
                 SY_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# TIANQI 剩餘（天啟，IoT 35° 和 50° 批次）
# ─────────────────────────────────────────────────────────
TQ_BG = '天啟（Tianqi）物聯網星座詳見已建 profile（64058_TIANQI_16 等）。本衛星為天啟星座擴充批次，IoT 數據收集（35° 或 50° 傾角，~540~820 km）。'
for _, row in get_missing(r'TIANQI').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee']); num = name.split('-')[-1].strip()
    orbit_str = f'LEO，~{alt} km，傾角 {inc}°' if alt != 'N/A' else f'LEO，傾角 {inc}°'
    make_profile(norad, name, cospar, launch, site, orbit_str,
                 f'天啟（Tianqi）IoT 星座，第 {num} 顆',
                 '北京國電高科科技有限公司（GUODIAN GAOKE）',
                 'LEO IoT 數據收集',
                 TQ_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# ZY 資源系列（ZY-1/3/02D/02E）
# ─────────────────────────────────────────────────────────
ZY_NOTES = {
    38038: ('ZY 1（資源一號 02C）', 'SSO ~767 km', '5 m 全色 + 10 m 多光譜遙感'),
    38046: ('ZY 3（資源三號）', 'SSO，立體測繪', '2.1 m 正下視立體測繪衛星'),
    44528: ('ZY-1 02D（資源一號 02D）', 'SSO ~779 km，高光譜（166 波段）', '高光譜遙感（166 波段，10 m）'),
    50465: ('ZY-1 02E（資源一號 02E）', 'SSO ~780 km，多光譜 + 熱紅外', '多光譜 + 熱紅外遙感'),
}
ZY_BG = '資源（ZY）系列是中國國土資源觀測衛星，由 CNSA / 自然資源部運營，提供對地調查、礦產勘測、城市規劃所需的中高解析度影像。ZY-3（資源三號）是第一顆 1:50000 測繪精度的三線陣立體衛星。'
for _, row in df_all[df_all['norad_id'].isin(ZY_NOTES) & ~df_all['norad_id'].isin(existing)].iterrows():
    norad = int(row['norad_id']); cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    disp_name, orbit_note, mission_type = ZY_NOTES[norad]
    orbit_str = f'SSO，~{alt} km，傾角 {inc}°'
    make_profile(norad, disp_name, cospar, launch, site, orbit_str,
                 f'資源（ZY）系列，{disp_name}',
                 'CNSA / 中國資源衛星應用中心（CRESDA）/ 自然資源部',
                 mission_type, ZY_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# HAIYANG 1/1B（海洋一號，海洋水色遙感）
# ─────────────────────────────────────────────────────────
HY1_BG = '海洋一號（Haiyang-1）A/B 是中國首批海洋水色遙感衛星，搭載海洋水色掃描儀（COCTS，10 波段）和海岸帶成像儀（CZI），監測葉綠素、懸浮泥沙和海表溫度。HY-1A（2002）和 HY-1B（2007）均部署於 SSO ~785 km / 98°。'
for _, row in get_missing(r'^HAIYANG 1').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'SSO，~{alt} km，傾角 {inc}°',
                 f'海洋一號（Haiyang-1），{name}',
                 'NSOAS / 自然資源部',
                 '海洋水色遙感（COCTS + CZI）',
                 HY1_BG,
                 '未出現於 PRC 機動偵測 CSV。')

# ─────────────────────────────────────────────────────────
# YUNHAI 3（雲海三號，SSO ~855 km / 98.8°）
# ─────────────────────────────────────────────────────────
for _, row in get_missing(r'^YUNHAI 3$').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site,
                 f'SSO，~{alt} km，傾角 98.8°',
                 '雲海三號（Yunhai-3），高軌 SSO 氣象 / 空間環境',
                 '解放軍 / 中國氣象局（推測）',
                 'SSO 大氣探測 / 空間環境（98.8°）',
                 '雲海三號（NORAD 54235）部署於 98.8° SSO ~855 km，比雲海一號（98°）和二號（50°）傾角更高，可能側重極地大氣掩星或空間環境探測。',
                 '未出現於 PRC 機動偵測 CSV。')

# ─────────────────────────────────────────────────────────
# 科學衛星群（DAMPE / QSS / TANSAT / GECAM / ASO-S / Einstein Probe / Doublestar）
# ─────────────────────────────────────────────────────────
SCI_DB = {
    41173: ('DAMPE', 'SSO ~475 km，傾角 97.5°',
            '悟空號（DAMPE，Dark Matter Particle Explorer）',
            'CNSA / 中國科學院',
            '暗物質粒子探測（高能粒子 100 GeV~10 TeV）',
            '悟空號（DAMPE，Wukong）是中國首顆暗物質天文衛星，2015 年 12 月 17 日發射。搭載 BGO 電磁量能器、矽微條徑跡探測器和塑料閃爍體，探測高能宇宙線電子和 γ 射線，尋找暗物質湮滅 / 衰變訊號。2017 年發表首個高能電子能譜，在 ~1.4 TeV 附近發現疑似 spectral break，引起廣泛關注。'),
    41731: ('QSS', 'SSO，傾角 97.2°（~500 km）',
            '墨子號（QSS，Quantum Science Satellite）',
            'CNSA / 中國科學院',
            '量子糾纏衛星通信（QKD + 貝爾不等式驗證）',
            '墨子號（Micius/Mozi，QSS）是世界首顆量子通信實驗衛星，2016 年 8 月 15 日發射。實驗成就：（1）2017 年首次衛星到地面 1,200 km 量子金鑰分發（QKD）；（2）2017 年驗證貝爾不等式（量子糾纏）；（3）2017 年與奧地利維也納地面站實現跨洲量子保密通話。'),
    44881: ('CAS-6 (TO-108)', 'SSO ~607 km，傾角 97.8°',
            'CAS-6（業餘無線電 + AIS）',
            '中國業餘無線電協會（CAMSAT）',
            '業餘無線電（VHF/UHF）+ AIS 船舶監測',
            'CAS-6（NORAD 44881，別稱 TO-108）是業餘無線電轉發器衛星，搭載 VHF/UHF 線性轉發器和 AIS（自動識別系統）接收器，供全球業餘無線電愛好者通聯及海上目標監測。'),
    47234: ('GECAM-A', 'LEO ~566 km，傾角 29°',
            'GECAM-A（引力波電磁對應體全天監測器 A）',
            'CNSA / 中國科學院',
            'γ 射線暴全天監測（NaI 探測器，29° 低傾角）',
            'GECAM（Gravitational wave high-energy Electromagnetic Counterpart All-sky Monitor）A/B 是一對 γ 射線暴監測衛星，2020 年 12 月 9 日發射。29° 低傾角保證每 2 軌覆蓋一次赤道附近廣域天空，用於捕捉重力波事件的電磁對應體（伽馬射線閃光）。'),
    47235: ('GECAM-B', 'LEO ~562 km，傾角 29°',
            'GECAM-B（引力波電磁對應體全天監測器 B）',
            'CNSA / 中國科學院',
            'γ 射線暴全天監測（NaI 探測器，29°，與 GECAM-A 協同）',
            '詳見 GECAM-A（47234）背景介紹。B 星與 A 星協同觀測，增加天空覆蓋率。'),
    41317: ('TANSAT', 'SSO ~700 km，傾角 98.5°（推測）',
            'TanSat（碳衛星，全球碳通量監測）',
            'CNSA / 中國氣象局 / 中國科學院',
            'SSO 大氣 CO₂ 柱濃度遙感（XCO₂±1 ppm 精度）',
            'TanSat（NORAD 41317，COSPAR 2016-081A 為 TANSAT）是中國首顆碳監測衛星，2016 年 12 月 21 日發射。搭載二氧化碳探測儀（ACGS，O₂ A 波段 + CO₂ 1.61/2.06 μm）和雲與氣溶膠偏振成像儀（CAPI），提供全球 XCO₂ 分布與碳通量估算，支持《巴黎協定》碳監測需求。'),
    54029: ('ASO-S', 'SSO ~720 km，傾角 98.3°',
            '先進天基太陽天文台（ASO-S / 誇父一號）',
            'CNSA / 中國科學院',
            'SSO 太陽爆發多波段同步觀測（Lyman-α + 硬 X 射線 + 磁場）',
            '先進天基太陽天文台（ASO-S，Advanced Space-based Solar Observatory，別名「誇父一號」），2022 年 10 月 8 日發射，部署於 SSO ~720 km / 98.3°。搭載全日面矢量磁像儀（FMG）、硬 X 射線成像儀（HXI，3~300 keV）和太陽 Lyman-α 太陽望遠鏡（LST），實現耀斑—磁場—日冕物質拋射（CME）的因果鏈聯合觀測。'),
    58753: ('EINSTEIN PROBE', 'LEO ~563 km，傾角 29°',
            '愛因斯坦探針（Einstein Probe）',
            'CNSA / 中國科學院 / ESA / MPE',
            'X 射線瞬變天文事件全天監測（WXT + FXT，0.5~4 keV）',
            '愛因斯坦探針（Einstein Probe，EP）由中科院主導，ESA 和德國 MPE 合作，2024 年 1 月 9 日發射。搭載龍蝦眼 X 射線望遠鏡（WXT，寬視場，3.4 keV）和後隨觀測望遠鏡（FXT）；WXT 採用仿龍蝦眼的微孔光學，每軌掃描 ~1/11 天球，捕捉 X 射線瞬變源（潮汐瓦解事件 TDE、γ 暴餘暉、活動星系核爆發、中子星合併）。'),
    28382: ('DOUBLESTAR (TC-2)', 'LEO ~247 km 近地點（大橢圓），傾角 87.9°',
            '雙星計劃 TC-2（中歐合作磁層探測）',
            'CNSA / ESA',
            '大橢圓 LEO，地球磁層極區磁場 / 等離子體探測',
            '雙星計劃（Double Star，TC-1 赤道星 + TC-2 極地星）是中歐合作磁層探測任務，與 ESA Cluster 四星協同，形成史上最複雜的磁層探測組合。TC-2（2004 年 7 月 25 日）為極地大橢圓（近地點 ~700 km / 遠地點 ~39,000 km，87.9°），重點探測磁尾重聯和極光區粒子加速。TC-1（赤道，2003 年）已退役。'),
}
for norad, (disp_name, orbit_str, series_cn, op, mission, bg) in SCI_DB.items():
    row = df_all[df_all['norad_id'] == norad]
    if row.empty or norad in existing: continue
    row = row.iloc[0]
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    make_profile(norad, disp_name, cospar, launch, site, orbit_str,
                 series_cn, op, mission, bg,
                 '科學衛星，不在 LEO 機動偵測 CSV 分析範疇（或評分偏低）。')

# TANSAT specific (may have different NORAD)
for _, row in get_missing(r'^TANSAT$').iterrows():
    norad = int(row['norad_id']); cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, 'TANSAT', cospar, launch, site, f'SSO，~{alt} km，傾角 {inc}°',
                 'TanSat（碳衛星）',
                 'CNSA / 中國氣象局 / 中國科學院',
                 'SSO 大氣 CO₂ 監測',
                 'TanSat 是中國首顆碳監測衛星（2016 年），用 ACGS 探測儀測量 XCO₂。',
                 '科學衛星，不在機動偵測 CSV。')

# ─────────────────────────────────────────────────────────
# LT-1（陸探一號，L 波段 InSAR 雙星）
# ─────────────────────────────────────────────────────────
LT1_BG = '陸探一號（LT-1，Land Exploration-1）A/B 是中國首對 L 波段 InSAR 雙星，2022 年 1~2 月分別發射，以極小間距飛行實現單程 SAR 干涉測量（InSAR）。L 波段（23 cm）穿透力強，可穿透植被進行地表形變監測（地震、火山、礦區沉降），解析度 3 m。'
for _, row in get_missing(r'^LT-1').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    make_profile(norad, name, cospar, launch, site, f'SSO，~{alt} km，傾角 {inc}°',
                 f'陸探一號（LT-1），{name}',
                 'CASC / 自然資源部',
                 'L 波段 SAR InSAR 地表形變監測',
                 LT1_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# 國際合作 / 外國客戶衛星（使用中國發射服務，非 PRC 業主）
# ─────────────────────────────────────────────────────────
FOREIGN_SATS = {
    # NORAD: (name, operator_country, op_desc, bg)
    25940: ('CBERS 1',  'CBERS 1（中巴地球資源衛星一號）',  '中國（CASC）/ 巴西（INPE）',  '20 m CCD + IRMSS 多光譜，SSO'),
    28057: ('CBERS 2',  'CBERS 2',  '中國（CASC）/ 巴西（INPE）',  '20 m CCD，SSO'),
    32062: ('CBERS 2B', 'CBERS 2B', '中國（CASC）/ 巴西（INPE）', '2.7 m HRC + CCD + WFI，SSO'),
    37779: ('PAKSAT 1R', 'PAKSAT 1R（巴基斯坦通信 GEO）',      '巴基斯坦 SUPARCO / 中國製造', 'GEO 通信衛星'),
    59915: ('PAKSAT MM1R', 'PAKSAT MM1R',  '巴基斯坦 SUPARCO', 'GEO 通信衛星（後繼）'),
    43450: ('CHINASAT 18', 'CHINASAT 18', '中國衛通', 'GEO'),  # already built
    33414: ('VENESAT-1',  'VENESAT-1（委內瑞拉通信）', '委內瑞拉 ABAE / 中國製造', 'GEO 通信，委內瑞拉'),
    39157: ('CHINASAT 11', 'CHINASAT 11', '中國衛通', 'GEO'),  # already built
    38014: ('NIGCOMSAT 1R','NIGCOMSAT 1R（奈及利亞通信）', '奈及利亞 NIGCOMSAT / 中國製造', 'GEO 通信，奈及利亞'),
    31395: ('NIGCOMSAT 1', 'NIGCOMSAT 1',  '奈及利亞 NIGCOMSAT / 中國製造', 'GEO 通信，奈及利亞（2008 年故障，1R 為替代）'),
    41238: ('BELINTERSAT 1','BELINTERSAT-1（白俄羅斯通信）','白俄羅斯 BELINTERSAT / 中國製造', 'GEO 通信，白俄羅斯'),
    43039: ('ALCOMSAT 1',  'ALCOMSAT-1（阿爾及利亞通信）', '阿爾及利亞 ASAL / 中國製造', 'GEO 通信，阿爾及利亞'),
    41034: ('LAOSAT 1',    'LAOSAT-1（寮國通信）',          '寮國 LNTA / 中國製造', 'GEO 通信，寮國'),
    35812: ('PALAPA D',    'PALAPA D（印尼通信）',           '印尼 Indosat / CZ-3B 發射', 'GEO 通信，印度尼西亞'),
    39481: ('TUPAC KATARI','TUPAC KATARI（玻利維亞通信）',   '玻利維亞 ABE / 中國製造', 'GEO 通信，玻利維亞'),
    43611: ('TELSTAR 18V', 'TELSTAR 18V（商業 GEO）',        'Telesat / SpaceX（CZ-3B 不用）→ 實際 SpaceX Falcon 9 發射', 'GEO 商業通信（Ku / C 波段）'),
    44067: ('CHINASAT 6C', 'CHINASAT 6C', '中國衛通', 'GEO'),  # already built
    38352: ('CHINASAT 2A', 'CHINASAT 2A', '中國衛通', 'GEO'),  # already built
}
CBERS_BG = '中巴地球資源衛星（CBERS，China-Brazil Earth Resources Satellite）是中國與巴西合作的遙感衛星，1999~2007 年共 3 顆（CBERS-1/2/2B），搭載 CCD、IRMSS（紅外多光譜）和 WFI（廣角成像儀），服務拉丁美洲國土調查和環境監測。由 CASC 主導設計製造，CZ-4B 從太原發射。'
INTL_COMMS_BG = '此衛星為國際客戶透過中國航天科技（CASC）或商業發射服務採購製造及 / 或發射的 GEO 通信衛星，使用中國發射場（通常西昌 XSC），但業主和運營權屬於購買方國家或公司。'

for norad, (disp_name, series_cn, op, mission_hint) in FOREIGN_SATS.items():
    if norad in existing: continue
    row = df_all[df_all['norad_id'] == norad]
    if row.empty: continue
    row = row.iloc[0]
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    if 'CBERS' in disp_name:
        orbit_str = f'SSO，~{alt} km，傾角 {inc}°' if alt != 'N/A' else f'SSO，傾角 {inc}°'
        bg = CBERS_BG
    elif 'GEO' in mission_hint:
        orbit_str = f'GEO，~35,786 km，傾角 {inc}°'
        bg = INTL_COMMS_BG
    else:
        orbit_str = f'軌道 ~{alt} km，傾角 {inc}°' if alt != 'N/A' else f'傾角 {inc}°'
        bg = INTL_COMMS_BG
    make_profile(norad, disp_name, cospar, launch, site, orbit_str,
                 series_cn, op, mission_hint,
                 bg,
                 'GEO 或非 LEO 衛星，不在 PRC 機動偵測 CSV 範疇。')

# ─────────────────────────────────────────────────────────
# 其他雜項命名衛星
# ─────────────────────────────────────────────────────────
MISC = [
    # (norad, name, orbit_str, series_cn, op, mission, bg, maneuver_note)
    (57624, 'LUDI TANCE-4 01A', 'LEO ~15°（低傾角）',
     '陸地探測四號（Ludi Tance-4）01A',
     'CASC / 自然資源部',
     '高軌 SAR（01A）或 L-SAR（低傾角）',
     '陸地探測四號（LT-4）01A 採用異常低傾角（~15.2°），可能為 L 波段或 P 波段 SAR，用於熱帶雨林 / 低緯度地表形變監測，或為空間技術試驗衛星。',
     '未出現於 PRC 機動偵測 CSV。'),
    (29516, 'SINOSAT 2', 'GEO，~35,786 km，傾角 ~14°（傾斜退化）',
     'SINOSAT-2（中星九號前身）',
     '鑫諾衛星通信（SinoSat）',
     'GEO 通信（2006 年天線故障，部分功能喪失）',
     'SINOSAT-2（2006-048A）因太陽能電池板展開故障，導致天線無法正常部署，最終以失敗告終。此案例推動了中國對後續 GEO 衛星品管的加強。',
     'GEO 失敗星，不在 LEO 機動偵測範疇。'),
    (43585, 'GAOFEN 11', 'SSO，~414 km 極低軌道，傾角 97.1°',
     '高分十一號（Gaofen-11），高解析光學遙感',
     'CASC / PLA',
     '軍民兩用高解析光學（<0.5 m 推測，極低 SSO）',
     '高分十一號（GF-11，NORAD 43585）部署於異常低的 ~414 km SSO，接近大氣阻力明顯的高度（典型 GF 衛星在 ~600~700 km），推測為高解析偵察衛星（軍方），通過極低軌道降低衛星到地面距離以提升成像解析度。由 CZ-4B 從太原發射（2018 年 7 月 31 日）。',
     '極低 SSO 衛星，可能因頻繁軌道維持出現機動訊號，但未超出偵測閾值。'),
    (46610, 'GAOFEN 13', 'GEO，~35,786 km，傾角 0.3°',
     '高分十三號（Gaofen-13），GEO 高解析光學',
     'CASC / 解放軍',
     'GEO 光電遙感（推測 <1 m，0.3° GEO）',
     '高分十三號（GF-13，2020 年 10 月 11 日，WSC）是中國首顆具備公里級成像精度的 GEO 衛星，推測解析度 ~0.3~0.5 m（GEO 距離 35,786 km）。GEO 靜止軌道使其可對固定區域持續成像（不受 SSO 重訪週期限制），特別適合戰場監視。',
     'GEO 衛星，不在 LEO 機動偵測範疇。'),
    (55912, 'GAOFEN 13 02', 'GEO，~35,786 km，傾角 ~1°',
     '高分十三號 02 星（Gaofen-13 02）',
     'CASC / 解放軍',
     'GEO 光電遙感（後繼衛星）',
     'GF-13 02（2023 年 3 月 17 日）是 GF-13 的後繼衛星，延續 GEO 高解析成像能力，可能搭載更先進的探測器。',
     'GEO 衛星，不在 LEO 機動偵測範疇。'),
    (47097, 'CHANG\'E 5', '月球轉移 / 月球軌道 / 返回軌道（暫態任務）',
     '嫦娥五號（Chang\'e-5）月球採樣返回',
     'CNSA',
     '月球軌道採樣返回（1,731 克月壤，2020 年 12 月）',
     '嫦娥五號（CE-5，NORAD 47097）是中國首次月球採樣返回任務，2020 年 11 月 23 日從文昌發射，12 月 17 日返回艙在內蒙古著陸，帶回 1,731 克月壤。這是人類自 1976 年蘇聯 Luna-24 以來首次月球採樣返回。NORAD 記錄的是在軌器，任務完成後已無信號。',
     '月球任務，非 LEO 軌道，不在機動偵測範疇。'),
    (54684, 'CAS-5A (FO-118)', '未知（可能 SSO 或退役）',
     'CAS-5A（FO-118），業餘無線電衛星',
     '中國業餘無線電協會（CAMSAT）',
     '業餘無線電線性轉發器（FO-118）',
     'CAS-5A（FO-118）是 CAMSAT 的業餘無線電衛星，搭載 V/U 波段線性轉發器，供全球業餘無線電愛好者進行 SSB 通信，與 2022 年 12 月 9 日同批次衛星一同發射。',
     '業餘無線電 CubeSat，不在 PRC 機動偵測分析範疇。'),
    (1241, 'YIJIAN', 'SSO ~684 km，傾角 98.5°',
     '益健（YIJIAN，NORAD 41899 在此記錄 1241 疑似舊 ID）',
     'CASC',
     '技術試驗',
     '益健衛星（YIJIAN，2016-081B，與 TANSAT 同批次），任務細節未公開，可能為技術試驗或搭載載荷。',
     '未出現於 PRC 機動偵測 CSV。'),
    (41899, 'YIJIAN', 'SSO ~684 km，傾角 98.5°',
     '益健（YIJIAN，2016-081B）',
     'CASC',
     '技術試驗（2016 年）',
     '益健衛星（YIJIAN，2016-081B，COSPAR 2016-081B），與 TanSat / SPARK 同批次（CZ-2D，JSC，2016 年 12 月 21 日），任務細節未公開。',
     '未出現於 PRC 機動偵測 CSV。'),
    (44209, 'TIANHUI 2 01B', 'SSO ~600 km（推測），傾角 ~97°',
     '天繪二號（Tianhui-2）01B',
     'PLA 測繪信息中心',
     '立體測繪衛星（雙星，01A + 01B）',
     '天繪二號（TH-2）01A/01B 是雙星組合立體測繪衛星，01A（NORAD 44208）和 01B（44209）同步飛行，提供 1:10000 精度立體地圖測繪能力，服務解放軍數字戰場建設。',
     '未出現於 PRC 機動偵測 CSV。'),
    (40988, 'TIANHUI 1 03', 'SSO ~615 km（推測），傾角 97.7°',
     '天繪一號（Tianhui-1）03 星',
     'PLA 測繪信息中心',
     '光學推掃測繪（第 3 顆）',
     '天繪一號 01/02/03（2010/2011/2015）是中國第一代 1:50000 測繪衛星，01/02/03 均部署於 SSO，使用三線陣 CCD（前 / 正 / 後視）實現立體測繪。',
     '未出現於 PRC 機動偵測 CSV。'),
    (38256, 'TIANHUI 1 02', 'SSO ~616 km，傾角 97.7°',
     '天繪一號（Tianhui-1）02 星',
     'PLA 測繪信息中心',
     '光學推掃測繪（第 2 顆）',
     '詳見 TIANHUI 1 03（40988）背景。',
     '未出現於 PRC 機動偵測 CSV。'),
    (36985, 'TIANHUI 1', 'SSO ~601 km，傾角 97.6°',
     '天繪一號（Tianhui-1）01 星',
     'PLA 測繪信息中心',
     '光學推掃測繪（第 1 顆，2010 年）',
     '天繪一號 01（2010 年 8 月 24 日，TSC），是中國第一顆具備 1:50000 測繪精度的衛星，搭載三線陣 CCD（2.5 m 正視）、多光譜和 RPC 校準相機。開創中國衛星測繪新時代。',
     '未出現於 PRC 機動偵測 CSV。'),
    (59228, 'DRO-A', '深遠軌道（DRO，月球共振軌道，~450,000 km）',
     'DRO-A（近月逆行軌道驗證 A）',
     'CASC / 國防科技大學',
     '深空 DRO 軌道驗證（近月逆行軌道，與 DRO-B 雙星）',
     'DRO-A/B（NORAD 59228/60058，COSPAR 2024-048A/D）是中國首次近月逆行軌道（DRO）飛行技術驗證雙星，2024 年 3 月 13 日由 CZ-2C 從西昌發射入月球 DRO。DRO 是繞月球繞地球的特殊軌道（月地距 2/3 處），長期穩定，適合深空後勤中繼站。',
     '非 LEO 深空任務，不在機動偵測 CSV 範疇。'),
    (60058, 'DRO-B', '深遠軌道（DRO，月球共振軌道）',
     'DRO-B（近月逆行軌道驗證 B）',
     'CASC / 國防科技大學',
     '深空 DRO 軌道驗證（與 DRO-A 雙星）',
     '詳見 DRO-A（59228）背景介紹。',
     '非 LEO 深空任務，不在機動偵測 CSV 範疇。'),
    (58756, 'TIANXING-1 02', 'LEO（高度未知）',
     '天星一號 02（TIANXING-1 02）',
     '未公開（推測：航天科工）',
     '在軌技術試驗（未公開）',
     '天星一號 02（2024-008A，2024 年 1 月 11 日）任務未公開。天星系列可能為電磁環境監測或空間目標感知衛星。',
     '未出現於 PRC 機動偵測 CSV（或評分偏低）。'),
    (64197, 'TIANWEN-2', '日心轉移軌道（2025 年 5 月發射，探測 469219 Kamo\'oalewa）',
     '天問二號（Tianwen-2）近地小行星採樣返回',
     'CNSA',
     '小行星採樣返回（469219 Kamo\'oalewa 及主帶彗星）',
     '天問二號（Tianwen-2，2025 年 5 月 28 日發射）是中國首次小行星採樣返回任務，目標為地球准衛星 469219 Kamo\'oalewa（可能為月球碎片）和主帶彗星 311P/PANSTARRS。任務週期約 10 年（2035 年返回）。',
     '深空任務，非 LEO 軌道，不在機動偵測 CSV 範疇。'),
    (59677, 'HAIWANGXING 01 (NEPTUNE)', 'LEO / GTO（高度未知）',
     '海王星一號（Haiwangxing-01），海洋監測試驗',
     '未公開（推測：商業）',
     '海洋環境監測試驗（未公開）',
     '海王星一號（NORAD 59677）任務細節未公開。中文名「海王星」（Neptune），推測為海洋環境或海面目標監測技術試驗衛星。',
     '未出現於 PRC 機動偵測 CSV。'),
    (41317, 'TANSAT', 'SSO ~684 km，傾角 98.5°',
     'TanSat（碳衛星，全球碳通量監測）',
     'CNSA / 中國氣象局 / 中國科學院',
     'SSO 大氣 CO₂ 柱濃度遙感（XCO₂±1 ppm）',
     'TanSat（2016-081A，2016 年 12 月 21 日）是中國首顆碳監測衛星。搭載 ACGS（O₂ A 波段 + CO₂ 1.61/2.06 μm）和雲與氣溶膠偏振成像儀（CAPI），提供全球 XCO₂ 分布與碳通量估算。',
     '科學衛星，未出現於 PRC 機動偵測 CSV（~684 km SSO）。'),
    (57792, 'TIANQI 21', 'LEO ~813 km，傾角 50.0°',
     '天啟 21（Tianqi-21），IoT 50° 批次',
     '北京國電高科科技',
     'LEO IoT 數據收集',
     '天啟 21~24 為同批次（2023-135，2023 年 9 月 5 日），50° 傾角 IoT 星座擴充。',
     '未出現於 PRC 機動偵測 CSV。'),
    (57793, 'TIANQI 22', 'LEO ~813 km，傾角 50.0°',
     '天啟 22（Tianqi-22）', '北京國電高科科技', 'LEO IoT 數據收集',
     '詳見 TIANQI 21（57792）。', '未出現於 PRC 機動偵測 CSV。'),
    (57794, 'TIANQI 23', 'LEO ~812 km，傾角 50.0°',
     '天啟 23（Tianqi-23）', '北京國電高科科技', 'LEO IoT 數據收集',
     '詳見 TIANQI 21（57792）。', '未出現於 PRC 機動偵測 CSV。'),
    (57795, 'TIANQI 24', 'LEO ~812 km，傾角 50.0°',
     '天啟 24（Tianqi-24）', '北京國電高科科技', 'LEO IoT 數據收集',
     '詳見 TIANQI 21（57792）。', '未出現於 PRC 機動偵測 CSV。'),
    (48426, 'TIANQI-12', 'LEO ~537 km，傾角 35.0°',
     '天啟 12（Tianqi-12）', '北京國電高科科技', 'LEO IoT 數據收集（35°）',
     '天啟 35° 傾角批次（詳見 64058_TIANQI_16 profile）。', '未出現於 PRC 機動偵測 CSV。'),
    (49027, 'TIANQI-15', 'LEO ~541 km，傾角 35.0°',
     '天啟 15（Tianqi-15）', '北京國電高科科技', 'LEO IoT 數據收集（35°）',
     '天啟 35° 傾角批次。', '未出現於 PRC 機動偵測 CSV。'),
    (46810, 'TIANQI-6', 'LEO ~547 km，傾角 35.0°',
     '天啟 6（Tianqi-6）', '北京國電高科科技', 'LEO IoT 數據收集（35°）',
     '天啟 35° 傾角批次，早期衛星。', '未出現於 PRC 機動偵測 CSV。'),
    (47299, 'TIANQI-8', 'LEO（高度未知），傾角 N/A',
     '天啟 8（Tianqi-8）', '北京國電高科科技', 'LEO IoT 數據收集',
     '天啟系列，詳見系列 profile。', '未出現於 PRC 機動偵測 CSV。'),
    (45602, 'XINGYUN-2 01', 'SSO ~532 km，傾角 97.5°',
     '行雲二號 01（Xingyun-2），IoT SSO', '中國航天科工（CASIC）', 'LEO IoT SSO 通信（Ka 波段）',
     '行雲工程（Xingyun）是 CASIC 的 LEO IoT 星座（計畫 80 顆），行雲二號 01/02（2020 年）是首批業務驗證衛星，採用 SSO。',
     '未出現於 PRC 機動偵測 CSV。'),
    (45603, 'XINGYUN-2 02', 'SSO ~532 km，傾角 97.5°',
     '行雲二號 02', '中國航天科工（CASIC）', 'LEO IoT SSO 通信（Ka 波段）',
     '詳見行雲二號 01（45602）。', '未出現於 PRC 機動偵測 CSV。'),
    (45024, 'YINHE-1', 'LEO ~632 km，傾角 86.4°',
     '銀河航天一號（Yinhe-1）', '銀河航天（Galaxy Space）', 'LEO 寬帶通信（Q/V + Ka，86.4°）',
     '銀河航天一號（2020 年 1 月 16 日）是中國首顆通信速率達 10 Gbps 的商業 LEO 衛星，採用 Q/V 和 Ka 波段，驗證寬帶 LEO 通信技術。銀河航天計畫後續建立大型 LEO 通信星座。',
     '未出現於 PRC 機動偵測 CSV。'),
    (44779, 'KL-ALPHA A', 'LEO 88.9° ~1,000 km（推測）',
     'KL-ALPHA A（可能為量子 / 通信試驗）', '未公開', '未公開（量子通信或空間試驗）',
     'KL-ALPHA A/B（2019 年 11 月 17 日，88.9°）任務細節未公開，可能為量子通信或新型通信試驗衛星。',
     '未出現於 PRC 機動偵測 CSV。'),
    (44786, 'KL-ALPHA B', 'LEO 88.9°',
     'KL-ALPHA B', '未公開', '未公開（量子通信或空間試驗）',
     '詳見 KL-ALPHA A（44785）。', '未出現於 PRC 機動偵測 CSV。'),
    (29516, 'SINOSAT 2', 'GEO（2006 年入軌故障，傾斜軌道）',
     'SINOSAT-2（2006 年 GEO 發射失敗）', '鑫諾衛星通信', 'GEO 通信（失敗）',
     'SINOSAT-2（2006-048A）因太陽能電池板和天線展開故障，被迫以部分功能模式運行，最終成為傾斜退化軌道廢棄衛星。',
     'GEO 廢棄衛星，不在 LEO 機動偵測範疇。'),
    (51284, 'LT-1 O1A', 'SSO ~609 km，傾角 97.8°',
     '陸探一號（LT-1）O1A', 'CASC / 自然資源部', 'L 波段 SAR InSAR（O1A 主星）',
     '陸探一號（LT-1）A/B 雙星（2022 年 1~2 月），L 波段 InSAR 地表形變監測，詳見 gen_profiles_misc_batch.py 中的 LT-1 說明。',
     '未出現於 PRC 機動偵測 CSV。'),
    (51822, 'LT-1 O1B', 'SSO ~609 km，傾角 97.8°',
     '陸探一號（LT-1）O1B', 'CASC / 自然資源部', 'L 波段 SAR InSAR（O1B 從星）',
     '詳見 LT-1 O1A（51284）背景介紹。',
     '未出現於 PRC 機動偵測 CSV。'),
    (44785, 'KL-ALPHA A', 'LEO 88.9°（~1,000 km 推測）',
     'KL-ALPHA A', '未公開', '未公開（量子 / 通信試驗）',
     'KL-ALPHA A/B 詳細任務未公開。88.9° 近極軌，可能為量子密鑰分發（QKD）路徑試驗。',
     '未出現於 PRC 機動偵測 CSV。'),
]

for entry in MISC:
    norad, name, orbit_str, series_cn, op, mission, bg, maneuver_note = entry
    if norad in existing:
        print(f'SKIP: {norad} {name}')
        continue
    row = df_all[df_all['norad_id'] == norad]
    if row.empty:
        print(f'NOT_IN_DB: {norad} {name}')
        continue
    row = row.iloc[0]
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    make_profile(norad, name, cospar, launch, site, orbit_str,
                 series_cn, op, mission, bg, maneuver_note)

# ─────────────────────────────────────────────────────────
# 剩餘 GAOFEN 通用（未被上面 pattern 命中）
# ─────────────────────────────────────────────────────────
for _, row in get_missing(r'^GAOFEN').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee'])
    orbit_str = 'GEO，~35,786 km' if (row['inc'] is not None and not pd.isna(row['inc']) and row['inc'] < 5.0) else f'SSO，~{alt} km，傾角 {inc}°'
    make_profile(norad, name, cospar, launch, site, orbit_str,
                 f'高分（Gaofen）系列，{name}',
                 'CASC / CRESDA',
                 '對地遙感',
                 GF_BG,
                 '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# ─────────────────────────────────────────────────────────
# 剩餘 TIANZHOU（天舟貨運飛船）
# ─────────────────────────────────────────────────────────
TZ_BG = '天舟（Tianzhou）是中國載人航天工程的貨運飛船，用於向天宮空間站（Tiangong-3 / CSS）運送物資、燃料和設備，並帶走廢料在大氣層中燒毀。每艘貨運船任務週期 3~6 個月，對接完成後再入大氣層受控銷毀。NORAD 記錄的是任務期間在軌的 ID。'
for _, row in get_missing(r'^TIANZHOU').iterrows():
    norad = int(row['norad_id']); name = str(row['name_en'])
    cospar = str(row['intl_code']) if pd.notna(row['intl_code']) else 'N/A'
    launch = str(row['launch_date']); site = site_name(row['launch_site'])
    inc = fv(row['inc']); alt = fv(row['perigee']); num = name.split()[-1]
    orbit_str = f'LEO，~{alt} km，傾角 {inc}°（CSS 對接軌道）' if alt != 'N/A' else 'LEO，CSS 軌道（~390 km，41.5°）'
    make_profile(norad, name, cospar, launch, site, orbit_str,
                 f'天舟（Tianzhou）貨運飛船，第 {num} 號',
                 'CMSA / CASC',
                 'CSS 貨運補給飛船',
                 TZ_BG,
                 'CSS 軌道（~390 km），不在標準 PRC 機動偵測 CSV 分析範疇。')

print('\n雜項第二批次全部完成。')
