"""
雜項命名衛星第三批次（最終清場）
群組：外國客星 / 大學 CubeSat / 商業小衛星 / 早期試驗 / 其他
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

def fv(v):
    if v is None or (isinstance(v, float) and pd.isna(v)): return 'N/A'
    return str(int(v))

def site_name(s):
    if not isinstance(s, str): return 'N/A'
    m = {'XSC': '西昌衛星發射中心（XSC）', 'TSC': '太原衛星發射中心（TSC）',
         'JSC': '酒泉衛星發射中心（JSC）', 'WSC': '文昌航天發射場（WSC）',
         'YSLA': '黃海發射場（YSLA）'}
    for k, v in m.items():
        if k in s: return v
    return s

def mk(norad, name, cospar, launch, site, orbit, series, op, mission, bg, mote):
    fname = (name.replace(' ', '_').replace('-', '_').replace('(', '').replace(')', '')
             .replace('/', '_').replace('.', '').replace('\'', '').replace(',', ''))
    write_profile(f'{norad}_{fname}.md', f"""\
# {name}  (NORAD {norad})

## 基本資訊
| 欄位 | 值 |
|------|-----|
| COSPAR ID | {cospar} |
| 星座 / 系列 | {series} |
| 運營商 | {op} |
| 任務類型 | {mission} |
| 發射日期 | {launch} |
| 發射場 | {site} |
| 軌道 | {orbit} |

## 任務背景
{bg}

## 機動行為分析
{mote}

## 參考來源
- https://www.n2yo.com/satellite/?s={norad}
- data_quality: inferred
""")

def row_for(norad):
    r = df_all[df_all['norad_id'] == norad]
    return r.iloc[0] if not r.empty else None

# 快速建立輔助函數
def auto(norad, series, op, mission, bg, mote, orbit_override=None):
    if norad in existing: print(f'SKIP: {norad}'); return
    r = row_for(norad)
    if r is None: print(f'NOT_IN_DB: {norad}'); return
    cospar = str(r['intl_code']) if pd.notna(r['intl_code']) else 'N/A'
    launch = str(r['launch_date']); site = site_name(r['launch_site'])
    inc = fv(r['inc']); alt = fv(r['perigee'])
    if orbit_override:
        orbit = orbit_override
    elif pd.notna(r['inc']) and r['inc'] < 5.0:
        orbit = f'GEO，~35,786 km，傾角 {inc}°'
    elif alt != 'N/A':
        orbit = f'LEO，~{alt} km，傾角 {inc}°'
    else:
        orbit = f'LEO，傾角 {inc}°（高度未確認）'
    mk(norad, str(r['name_en']), cospar, launch, site, orbit, series, op, mission, bg, mote)

# ─────────────────────────────────────────────────────────
# 外國 GEO / 商業衛星（由 CZ 火箭從中國發射）
# ─────────────────────────────────────────────────────────
INTL = '此衛星由外國機構委託中國發射（使用 CZ 商業發射服務），非中國業主，不在 PRC 機動偵測分析範疇。'
for norad, series, op in [
    (23754, 'EchoStar-1（美國商業 GEO 通信）', 'EchoStar / HCI（美國）'),
    (23756, 'EchoStar-1 PKM（分離推力器）',    'EchoStar（美國）'),
    (37836, 'EUTE 16A (W3C)（歐衛 GEO）',      'Eutelsat（法國）'),
    (31577, 'EUTE 3A / SINOSAT-3（中歐合作）', 'Eutelsat + 鑫諾衛星（合作）'),
    (23723, 'AMOS 5I / ASIASAT-2（香港商業）', 'AsiaSat（香港）'),
    (20558, 'ASIASAT-1（香港商業）',            'AsiaSat（香港）'),
    (23725, 'ASIASAT-2 PKM（分離推力器）',      'AsiaSat（香港）'),
    (24901, 'ABS-3（亞洲廣播衛星）',            'ABS（百慕大）'),
    (22087, 'OPTUS B1（澳洲電信 GEO）',         'Optus（澳洲）'),
    (23227, 'OPTUS B3（澳洲電信 GEO）',         'Optus（澳洲）'),
    (23229, 'OPTUS B3 PKM（分離推力器）',        'Optus（澳洲）'),
    (32779, 'CTDRS（中國-泰國 DRS 試驗）',      '未公開（泰國 / 中泰合作）'),
]:
    auto(norad, series, op, '外國客星（CZ 商業發射）',
         '外國商業或政府機構委託中國長征火箭發射的通信或試驗衛星，業主為外方。', INTL,
         orbit_override='GEO，~35,786 km')

# IRIDIUM 系列（由 TSC CZ-2C 發射的 5 顆 Iridium 早期版）
for norad, name in [(25077,'IRIDIUM 42'),(25078,'IRIDIUM 44'),(25262,'IRIDIUM 51'),(25319,'IRIDIUM 69'),(25320,'IRIDIUM 71')]:
    if norad in existing: continue
    r = row_for(norad)
    if r is None: continue
    cospar = str(r['intl_code']) if pd.notna(r['intl_code']) else 'N/A'
    launch = str(r['launch_date']); site = site_name(r['launch_site'])
    alt = fv(r['perigee'])
    orbit = f'LEO，~{alt} km，傾角 86.4°' if alt != 'N/A' else 'LEO，~780 km，傾角 86.4°'
    mk(norad, name, cospar, launch, site, orbit,
       f'Iridium（銥星），{name}',
       'Motorola / Iridium LLC（美國）',
       'LEO 全球語音 / 數據通信（86.4°，~66 顆星座）',
       '銥星（Iridium）1997 年發射的早期一代衛星，由美國摩托羅拉主導，部分批次（含本顆）由中國 CZ-2C 從太原發射。銥星一代（NORAD 2xxxx）已於 2019 年前逐步停用，由 Iridium NEXT（2017~2019 SpaceX 發射）取代。',
       '美國商業 LEO 通信衛星，不在 PRC 機動偵測分析範疇。')

# SAUDISAT 5A/B（沙烏地阿拉伯衛星，CZ 發射）
for norad, name in [(43831,'SAUDISAT 5A'),(43833,'SAUDISAT 5B')]:
    auto(norad, f'SaudiSat-5（沙烏地遙感）', 'KACST（沙烏地阿拉伯）',
         '外國客星（SSO 遙感，CZ 搭載）',
         '沙烏地阿拉伯科技城（KACST）委託製造的 SSO 遙感 CubeSat，由中國 CZ 火箭搭載發射。', INTL)

# VRSS（委內瑞拉遙感）
for norad, name in [(38782,'VRSS-1'),(42954,'VRSS-2')]:
    auto(norad, f'{name}（委內瑞拉遙感）', '委內瑞拉 ABAE / CASC 製造',
         '委內瑞拉 SSO 光學遙感衛星（CZ 發射）',
         '委內瑞拉遙感衛星 VRSS-1/2 由 CASC 設計製造並以 CZ-2D 從太原發射，轉交委國 ABAE 運營，用於國土監察。', INTL)

# GOKTURK-2（土耳其，CZ 發射）
auto(39030, 'Gokturk-2（土耳其軍事遙感）',
     '土耳其國防部 SSM / CASC 製造',
     '土耳其軍事 SSO 光學遙感衛星',
     'Gokturk-2（2012-073A）由中國製造並以 CZ-2D 從酒泉發射，為土耳其第一顆國產軍事遙感衛星（土方負責部分元件），運行於 SSO ~650 km。', INTL)

# MISRSAT-2（埃及）
auto(58497, 'MISRSAT-2（埃及 SSO 遙感）',
     '埃及 NARSS / CASC 製造',
     'SSO 多光譜遙感（埃及國家遙感衛星）',
     'MISRSAT-2（2023-187B）是埃及第二顆遙感衛星，由中國製造以 CZ-2C 發射，提供埃及國家遙感與空間科學局（NARSS）農業、城市和基礎設施監測所需影像。', INTL)

# ALSAT 3A（阿爾及利亞）
auto(67474, 'ALSAT 3A（阿爾及利亞遙感）',
     '阿爾及利亞 ASAL',
     'SSO 光學遙感（阿爾及利亞 2026）',
     'ALSAT 3A（2026-009A，2026 年 1 月 15 日）是阿爾及利亞最新一顆 SSO 遙感衛星，由中國協助製造並發射，延續中阿航天合作。', INTL)

# OL-1 OMANLENS-1（阿曼）
auto(61899, 'OL-1 (OMANLENS-1)（阿曼遙感）',
     '阿曼國家遙感中心',
     'SSO 光學遙感',
     'OMANLENS-1（2024-205F）由阿曼委託、以中國 CZ 火箭發射，為阿曼第一顆 SSO 遙感衛星，提供國土監測影像。', INTL)

# ION-SCV-021（義大利 D-Orbit，CZ 搭載）
auto(67483, 'ION-SCV-021（D-Orbit 太空拖船）',
     'D-Orbit（義大利）',
     'LEO 衛星部署服務（太空拖船）',
     'ION-SCV-021（D-Orbit）是義大利公司 D-Orbit 的 ION 系列衛星部署服務平台（太空拖船），2026 年以中國 CZ 火箭搭載入軌，可攜帶多顆小衛星分別精確部署至指定軌道。', INTL)

# PRSS-1（巴基斯坦遙感）
auto(43530, 'PRSS 1（巴基斯坦遙感）',
     '巴基斯坦 SUPARCO / CASC 製造',
     'SSO 0.5 m 光學遙感（巴基斯坦第一顆高解析衛星）',
     'PRSS-1（Pakistan Remote Sensing Satellite-1，2018-056B）由 CASC 製造、CZ-2D 從酒泉發射，是巴基斯坦首顆 0.5 m 解析度光學遙感衛星，象徵中巴航天合作深化。',
     '外國客星（PRC 製造 + 發射），不在 PRC 機動偵測分析範疇。')

# PAKTES 1A（巴基斯坦技術試驗）
auto(43529, 'PAKTES 1A（巴基斯坦技術試驗）',
     '巴基斯坦 IST / SUPARCO',
     'LEO 技術試驗 CubeSat（巴基斯坦）',
     'PAKTES-1A（2018-056A）是巴基斯坦空間技術研究所（IST）的 CubeSat，與 PRSS-1 同批次發射，進行國內航天技術驗證。', INTL)

# ─────────────────────────────────────────────────────────
# 大學 / 學術 CubeSat（中國高校研製，CZ 搭載）
# ─────────────────────────────────────────────────────────
UNI_BG = '大學 CubeSat，由中國高校自主研製，以長征火箭搭載發射，用於航天工程教育和小型技術驗證。'
for norad, name, univ, note in [
    (37166, 'ZHEDA PIXING 1B', '浙江大學（ZJU）', '皮星一號 B（2010），浙大微納衛星系列，搭載微推進試驗'),
    (37167, 'ZHEDA PIXING 1C', '浙江大學（ZJU）', '皮星一號 C（2010），浙大微納衛星'),
    (45795, 'ZHEDA PIXING 3A', '浙江大學（ZJU）', '皮星三號 A（2020），浙大第三代皮星技術驗證'),
    (44529, 'BNU-1',           '北京師範大學（BNU）', 'BNU-1（2019），北師大 3U CubeSat，遙感教育'),
    (40119, 'BRITE-PL 2',      '波蘭理工（與 TU Wien 合作）', 'BRITE-PL2（波蘭，CZ 搭載），恆星光度計 CubeSat'),
    (39153, 'CUBEBUG 1',       '阿根廷 / 多機構', 'CUBEBUG-1（阿根廷），以 CZ 發射的外國教育 CubeSat'),
    (43666, 'CUBEBEL-1(BSUSAT-1)', '白俄羅斯國立大學（BSU）', '白俄羅斯大學 CubeSat（2018，與 HuaXia 合作）'),
    (40901, 'ZDPS 2A', '浙江大學（ZJU）', '之江大學皮星 2A（2015），學生衛星計畫'),
    (40902, 'ZDPS 2B', '浙江大學（ZJU）', '之江大學皮星 2B（2015），學生衛星計畫'),
    (40908, 'LILACSAT 2', '哈爾濱工業大學（HIT）', 'LilacSat-2（2015），哈工大業餘無線電 CubeSat（CAS-3H）'),
    (44885, 'FLORIPASAT-1', '巴西 UFSC', 'FloripaSat-1（巴西 UFSC，CZ 搭載），功率條件管理試驗 CubeSat'),
    (43197, 'GOMX4-A', '丹麥 GomSpace', 'GomX-4A（丹麥，CZ 搭載），軟體定義無線電 / 星間鏈路試驗'),
    (43196, 'GOMX4-B', '丹麥 GomSpace', 'GomX-4B（丹麥，CZ 搭載），與 4A 協同星間鏈路'),
    (43195, 'NUSAT 4', '阿根廷 SATE', 'NuSat-4（阿根廷，CZ 搭載），ADS-B 航班追蹤'),
    (42760, 'NUSAT-3', '阿根廷 SATE', 'NuSat-3（阿根廷，CZ 搭載），ADS-B'),
    (45017, 'NUSAT-7 (SOPHIE)', '阿根廷 SATE', 'NuSat-7（阿根廷，CZ 搭載），ADS-B'),
    (39152, 'TURKSAT 3U', '土耳其 ITU', 'Turksat 3U（土耳其理工大學，CZ 搭載），業餘無線電 CubeSat'),
    (39151, 'NEE 01 PEGASUS', '厄瓜多爾 EXA', 'NEE-01 Pegasus（厄瓜多爾，CZ 搭載），拉美首顆 CubeSat'),
    (25941, 'SACI 1', '巴西 INPE', 'SACI-1（巴西，搭載 CBERS-1 發射），磁層粒子探測'),
]:
    if norad in existing: continue
    r = row_for(norad)
    if r is None: continue
    cospar = str(r['intl_code']) if pd.notna(r['intl_code']) else 'N/A'
    launch = str(r['launch_date']); site_s = site_name(r['launch_site'])
    inc = fv(r['inc']); alt = fv(r['perigee'])
    orbit = f'SSO，~{alt} km，傾角 {inc}°' if alt != 'N/A' else f'LEO，傾角 {inc}°'
    mk(norad, name, cospar, launch, site_s, orbit,
       f'{name}（大學 / 教育 CubeSat）',
       univ,
       '教育 CubeSat / 技術試驗（搭載 CZ 入軌）',
       f'{note}。{UNI_BG}',
       '大學 / 外國 CubeSat，不在 PRC 機動偵測分析範疇。')

# FREJA（瑞典磁層衛星，CZ-2C 發射）
auto(22161, 'FREJA（瑞典磁層物理衛星）',
     '瑞典 SNSB / 德國 DLR',
     '磁層粒子 + 電磁場探測（63°，~600 km）',
     'FREJA（1992-064A）是瑞典 / 德國合作的磁層探測衛星，1992 年以 CZ-2C 從酒泉發射，63° 傾角 ~600 km，研究北極光和磁暴期間的粒子加速機制。', INTL)

# ─────────────────────────────────────────────────────────
# 中國商業 / 科研小衛星
# ─────────────────────────────────────────────────────────

# XIAOXIANG 系列（湖南航天商業 CubeSat）
XS_BG = '湘天（XIAOXIANG）系列是湖南省衛星產業推動下的商業小衛星，主要由 2016~2019 年發射，用於 AIS 船舶監測、對地觀測技術驗證等目的，部分為 6U CubeSat。'
for norad, name in [(41842,'XIAOXIANG 1'),(43155,'XIAOXIANG 2 (TY-2)'),(43944,'XIAOXIANG 3'),(43664,'XIAOXIANG-3'),(43669,'XIAOXIANG-4'),(44519,'XAIOXIANG-1 07')]:
    auto(norad, f'{name}（湘天商業衛星）',
         '湖南省航天推動辦 / 中電（CETC）相關',
         '商業小衛星（AIS / 技術試驗）',
         XS_BG,
         '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# WEINA 系列（緯納遙感，多軌道）
WN_BG = '緯納（WEINA）遙感衛星系列，WEINA 1A（35°）、1B（63.4°）和 2（SSO），不同傾角組合可提升中低緯度回訪率，可能服務於天氣監測或 AIS 之外的對地觀測任務。'
auto(43169, 'WEINA 1A', '未公開（推測 CASC 相關）', 'LEO 遙感 / 環境監測（35°）', WN_BG, '未出現於 PRC 機動偵測 CSV。')
auto(43279, 'WEINA 1B', '未公開', 'LEO 遙感（63.4°，~896 km）', WN_BG, '未出現於 PRC 機動偵測 CSV。')
auto(47303, 'WEINA 2',  '未公開', 'SSO 遙感（~680 km）', WN_BG, '未出現於 PRC 機動偵測 CSV。')

# LINGQIAO 系列（靈鵲，視頻）
LQ_BG = '靈鵲（LINGQIAO）是中科院微小衛星中心的視頻遙感小衛星試驗項目，LQ-SAT（2015-057A）主星 + VIDEO A/B 視頻衛星，部署於 SSO ~635 km。LING QIAO（2014-051A）為先期技術試驗星。'
for norad, name in [(40136,'LING QIAO'),(40958,'LQSAT'),(40959,'LINGQIAO VIDEO A'),(40960,'LINGQIAO VIDEO B')]:
    auto(norad, name, '中科院微小衛星創新研究院（SITP）', '視頻遙感 / 技術試驗（SSO）', LQ_BG, '未出現於 PRC 機動偵測 CSV。')

# SPARK 1/2（TanSat 同批次）
auto(41900, 'SPARK 1', 'Planet / TU Dresden（德國，CZ 搭載）', '商業 SSO 多光譜遙感', 'SPARK 1/2（2016-081C/D）是 Planet Labs 的早期小型光學衛星，與 TanSat 同批次以 CZ-2D 發射，用於全球多光譜覆蓋。', '未出現於 PRC 機動偵測 CSV。')
auto(41901, 'SPARK 2', 'Planet / TU Dresden（德國，CZ 搭載）', '商業 SSO 多光譜遙感', 'SPARK 1/2 詳見 41900。', '未出現於 PRC 機動偵測 CSV。')

# SUPERVIEW NEO-2 01/02（超景 NEO-2）
SV_BG = '超景 NEO-2（SuperView Neo-2）是北京二十一世紀空間技術（21AT）0.5 m 全色商業衛星的第二代型號，詳見已建 52320_SUPERVIEW_NEO-1_01 profile。NEO-2 02（53130）和 O1（53128）均於 2022 年 7 月 15 日同批次入軌，SSO ~498 km。'
auto(53130, 'SUPERVIEW NEO-2 02', '21AT', '商業 0.5 m 光學遙感（NEO-2 02）', SV_BG, '未出現於 PRC 機動偵測 CSV。')
auto(53128, 'SUPERVIEW NEO-2 O1', '21AT', '商業 0.5 m 光學遙感（NEO-2 O1）', SV_BG, '未出現於 PRC 機動偵測 CSV。')

# XINGCHI-1 02A/02B（星池一號）
XC_BG = '星池一號（XINGCHI-1）是 SSO ~615 km 商業遙感衛星，XINGCHI-1 02A/02B 同批次（2023-187A/C）與 SUPERVIEW NEO-2 同發射，具體任務細節未完全公開。'
auto(58496, 'XINGCHI-1 02A', '未公開', '商業 SSO 遙感', XC_BG, '未出現於 PRC 機動偵測 CSV。')
auto(58498, 'XINGCHI-1 02B', '未公開', '商業 SSO 遙感', XC_BG, '未出現於 PRC 機動偵測 CSV。')

# HORUS 1/2（埃及商業光學）
HORUS_BG = 'HORUS 1/2（2023 年）是埃及 NileSat 委託或商業方運營的 SSO 光學遙感衛星，以中國 CZ 火箭發射，部署於 SSO ~501 km / 97.4°，提供埃及及周邊地區中高解析度影像服務。'
auto(55690, 'HORUS 1', 'NileSat / 外國商業', 'SSO 光學遙感（埃及）', HORUS_BG, INTL)
auto(55844, 'HORUS 2', 'NileSat / 外國商業', 'SSO 光學遙感（埃及）', HORUS_BG, INTL)

# GEESAT 1-05/1-09（極星一號，50° IoT 早期版）
GS1_BG = '極星一號（GEESAT-1）是 50° 傾角 ~570 km 的 IoT 星座早期版，GEESAT-1-05/09 為 2022 年 6 月發射批次，服務中低緯度 IoT 數據收集。詳見 GEESAT 2 系列 profile。'
auto(52789, 'GEESAT 1-05', 'OrbitView', 'LEO IoT 50°', GS1_BG, '未出現於 PRC 機動偵測 CSV。')
auto(52793, 'GEESAT 1-09', 'OrbitView', 'LEO IoT 50°', GS1_BG, '未出現於 PRC 機動偵測 CSV。')

# LUOJIA-1 01（珞珈一號，夜光遙感）
auto(43485, 'LUOJIA-1 01',
     '武漢大學（WHU）',
     'SSO 夜光遙感（130 m，城市燈光圖）',
     '珞珈一號（Luojia-1，2018-048B）是武漢大學自主研製的夜光遙感衛星，搭載 GAOFEN-6 同批次（CZ-2D 從酒泉，2018 年 6 月 2 日），130 m 解析度夜光圖像，用於城市化、漁業活動和能源消耗研究。',
     '未出現於 PRC 機動偵測 CSV（低軌 SSO 608 km）。')

# TANSAT（已用 41898 建立，此處處理舊 ID 41317 若出現）
# GJZ 01（機動偵測 CSV 中出現）
auto(62290, 'GJZ 01',
     '未公開（推測：解放軍或國防科工委）',
     'LEO，~973 km，傾角 59.9°（中傾角高 LEO）',
     'GJZ 01（NORAD 62290，COSPAR 2024-238A，2024 年 12 月 12 日），59.9° 中傾角 ~973 km，任務細節未公開。GJZ（可能「高軌截獲」或「跟蹤探索」縮寫）似乎為對地或對空感知衛星。',
     '未出現於 PRC 機動偵測 CSV（已建 profile 的 GJZ 03/04/05 有評分）。')

# ZHIHUI TIANWANG 01A/01B（智慧天網）
ZTW_BG = '智慧天網（ZHIHUI TIANWANG）01A/01B 是 2024 年 5 月 9 日發射的雙星，53.1° 中傾角，任務未公開，可能為 LEO 寬帶通信或 IoT 服務。智慧天網可能是中國航天科工「虹雲」或類似 LEO 通信計畫的一部分。'
auto(59705, 'ZHIHUI TIANWANG-1 01A', '未公開（推測：CASIC）', 'LEO 通信（53.1°，2024）', ZTW_BG, '未出現於 PRC 機動偵測 CSV。')
auto(59706, 'ZHIHUI TIANWANG-1 01B', '未公開（推測：CASIC）', 'LEO 通信（53.1°，2024）', ZTW_BG, '未出現於 PRC 機動偵測 CSV。')

# HONGYUN 1（虹雲一號，LEO 通信試驗，99.8° 逆行）
auto(43871, 'HONGYUN 1',
     '中國航天科工集團（CASIC）',
     'LEO 寬帶通信試驗（99.8° 近逆行，~600 km）',
     '虹雲（HONGYUN）工程是 CASIC 規劃的 156 顆 LEO 通信星座（Ka 波段），HONGYUN-1（2018-108A，2018 年 12 月 21 日）為首顆技術驗證衛星，採用近逆行 SSO（99.8°）~600 km 軌道，驗證 LEO 寬帶終端互聯互通。',
     '未出現於 PRC 機動偵測 CSV（技術試驗星）。')

# HONGYAN 1（鴻雁一號，LEO 通信試驗，50°）
auto(43914, 'HONGYAN 1',
     '中國航天科技集團（CASC）/ 中電科航星科技',
     'LEO 通信試驗（50°，~1,100 km）',
     '鴻雁（HONGYAN）是 CASC 規劃的 300 顆 LEO 通信星座，HONGYAN-1（2018-112F，2018 年 12 月 29 日，50°）為首顆技術驗證星，與 YUNHAI 2 同批次發射。鴻雁一號用於窄帶 IoT 數據中繼和 AIS 探測。',
     '未出現於 PRC 機動偵測 CSV。')

# HONGHU 1（鴻鵠一號）
auto(58554, 'HONGHU 1',
     '未公開（推測：商業）',
     '商業試驗衛星（未公開）',
     'HONGHU 1（2023-193B）與 TIANYI 33 同批次（2023 年 12 月 8 日），任務未公開，可能為商業衛星服務試驗。',
     '未出現於 PRC 機動偵測 CSV。')

# TIANYI 33（天儀三十三號）
auto(58553, 'TIANYI 33',
     '天儀研究院（Spacety）',
     '商業 SAR / 遙感試驗衛星',
     '天儀三十三號（TIANYI 33，2023-193A），由長沙天儀研究院（Spacety）運營，屬商業 SAR 或多功能技術試驗系列，與 HONGHU 1 同批次發射（2023 年 12 月 8 日）。',
     '未出現於 PRC 機動偵測 CSV。')

# TIANPING 系列（天平）
TP_BG = '天平（TIANPING）系列是在軌技術試驗衛星，TIANPING 1A/1B（2018）和 TIANPING-3A02（2025）分別為不同批次，主要驗證推進、通信或姿態控制技術。TIANPING 3B-01 已在 batch8 中建立 profile。'
auto(43712, 'TIANPING 1A', '未公開', '在軌技術試驗（未公開）', TP_BG, '未出現於 PRC 機動偵測 CSV。')
auto(43714, 'TIANPING 1B', '未公開', '在軌技術試驗（未公開）', TP_BG, '未出現於 PRC 機動偵測 CSV。')
auto(63432, 'TIANPING-3A02', '未公開', 'LEO 技術試驗（43°，2025）', TP_BG, '未出現於 PRC 機動偵測 CSV。')

# TIANZHI 1（天智一號）
auto(43710, 'TIANZHI 1',
     '中科院空間應用工程與技術中心',
     '在軌智能計算試驗（AI + 自主決策）',
     '天智一號（TIANZHI-1，2018-094A）搭載智能計算平台，驗證在軌機器學習和自主決策能力，與 TIANPING 1A/B、JIADING 1 同批次發射（CZ-2D，JSC，2018 年 11 月 19 日）。',
     '未出現於 PRC 機動偵測 CSV。')

# JIADING 1（嘉定一號，技術試驗）
auto(43713, 'JIADING 1',
     '上海嘉定區 / 高校合作',
     '在軌技術試驗（小衛星）',
     'JIADING 1（2018-094D）是上海嘉定區推動的教育 / 技術試驗小衛星，與 TIANZHI 1 同批次發射，搭載教育性載荷。',
     '未出現於 PRC 機動偵測 CSV。')

# TIANTUO 2（天拓二號，哈工大）
auto(40144, 'TIANTUO 2',
     '國防科技大學（NUDT）',
     '在軌技術試驗（SSO / 低傾角）',
     '天拓二號（TIANTUO-2，2014-053B）是國防科技大學的微小衛星，搭載多模式通信試驗載荷，包括 AIS 和短信收發，2014 年 9 月 8 日以 CZ-4B 從太原發射。',
     '未出現於 PRC 機動偵測 CSV。')

# TANSUO 1/2（探索一 / 二號，中科院）
TS_BG = '探索（TANSUO）系列是中科院微小衛星的早期技術試驗，TANSUO-1（2004-012A）和 TANSUO-2（2004-046A）均為 SSO ~475~675 km，驗證微型推進、姿態和通信系統。'
auto(28220, 'TANSUO 1', 'CASC / 中科院', 'SSO 技術試驗（~475 km）', TS_BG, '未出現於 PRC 機動偵測 CSV。')
auto(28479, 'TANSUO 2', 'CASC / 中科院', 'SSO 技術試驗（~675 km）', TS_BG, '未出現於 PRC 機動偵測 CSV。')

# NAXING 1（納星一號，清華 + 中科院）
auto(28221, 'NAXING 1',
     '清華大學（THU）/ 中科院',
     'LEO 技術試驗（納米衛星，~549 km SSO）',
     '納星一號（NAXING-1，2004-012B）是清華大學研製的國內首顆大學納衛星，與 TANSUO-1 同批次以 CZ-2C 從酒泉發射，SSO ~549 km，驗證微型姿態控制和通信技術。',
     '未出現於 PRC 機動偵測 CSV。')

# XPNAV-1（羲和 X 射線導航）
auto(41841, 'XPNAV-1',
     '中國航天科工集團（CASIC）',
     'X 射線脈衝星導航試驗（SSO）',
     'XPNAV-1（2016-066A，2016 年 11 月 9 日）是全球首顆 X 射線脈衝星導航（XNAV）試驗衛星，驗證利用毫秒脈衝星計時實現自主導航定位，與 XIAOXIANG-1 同批次以 CZ-11 固體火箭發射。',
     '未出現於 PRC 機動偵測 CSV。')

# XIWANG-1（希望一號，業餘無線電）
auto(36122, 'XIWANG-1 (HOPE-1)',
     '中國業餘無線電協會（CAMSAT）',
     '業餘無線電（VHF/UHF，100.4° SSO）',
     '希望一號（XIWANG-1 / CAS-1，2009-072B）是中國業餘無線電協會的首顆業餘無線電衛星，搭載 VHF/UHF 轉發器，與 CBERS-2B 同批次以 CZ-4B 從太原發射，服務全球業餘無線電通聯。',
     '業餘無線電 CubeSat，不在 PRC 機動偵測分析範疇。')

# XINGSHIDAI-16（星時代十六號，視頻衛星）
auto(57421, 'XINGSHIDAI-16',
     '長沙天儀研究院（Spacety）/ 星時代',
     '商業視頻遙感衛星',
     '星時代十六號（2023-103A）是商業視頻小衛星，提供全球地面目標視頻服務，與 QIANKUN-1 同批次（2023 年 7 月 22 日）以 CZ-2D 從酒泉發射。',
     '未出現於 PRC 機動偵測 CSV。')

# QIANKUN-1（乾坤一號，~226 km 超低軌）
auto(57422, 'QIANKUN-1',
     '未公開（推測：CASC 或軍方）',
     '超低軌道技術試驗（~226 km，96.2°）',
     'QIANKUN-1（2023-103B）部署於 ~226 km 極低軌道（接近大氣層上邊界），可能驗證超低軌道氣動控制技術或高解析對地成像能力。226 km 高度意味著非常短的軌道壽命（僅數天至數週），屬於短暫任務。',
     '超低軌道短暫任務，未出現於 PRC 機動偵測 CSV（任務結束後再入大氣）。')

# JB-3 C（尖兵三號 C，SAR 偵察）
auto(28470, 'JB-3 C',
     '解放軍（PLA）',
     'SSO SAR 偵察衛星（尖兵三號系列，~493 km）',
     '尖兵三號（JB-3，Jianbing-3）是中國早期 SAR 偵察衛星系列（2002~2004 年）。JB-3 C（2004-044A）是第三顆，部署於 SSO ~493 km / 97.3°，提供全天候 SAR 成像情報。',
     '未出現於 PRC 機動偵測 CSV（老衛星，或評分偏低）。')

# SJ 16-02（實踐十六號 02，分類任務）
auto(41634, 'SJ 16-02',
     '解放軍 / CASC',
     'LEO 75° 分類技術試驗（~590 km）',
     '實踐十六號 02（SJ 16-02，2016-043A，75° 傾角）是中國分類試驗衛星，75° 傾角覆蓋較高緯度，可能用於電子情報（ELINT）或通信試驗。',
     '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# SHIYUAN 3/4（試元，CAST 早期試驗）
SY3_BG = '試元（SHIYUAN）系列是 CASC 早期小衛星試驗平台，SHIYUAN-3（2008-056A，98.6°）和 SHIYUAN-4（2011-068B，98.7°）均部署於 SSO ~780~790 km，用於衛星總裝技術和新型元件在軌驗證。'
auto(33433, 'SHIYUAN 3 (SY-3)', 'CAST', 'SSO 技術試驗（~786 km）', SY3_BG, '未出現於 PRC 機動偵測 CSV。')
auto(37931, 'SHIYUAN 4',        'CAST', 'SSO 技術試驗（~779 km）', SY3_BG, '未出現於 PRC 機動偵測 CSV。')

# RSW-01/02 + PAYLOAD B（2021-076 批次，86.4°）
RSW_BG = 'RSW-01/02 和 PAYLOAD B（NORAD 49112~49114，2021-076A/B/C，86.4°）是 2021 年 8 月 24 日 CZ-2C 同批次發射的三顆衛星，86.4° 近極傾角（同 Iridium / GlobalStar 軌道帶），任務細節未公開，可能為通信中繼或 SIGINT 技術試驗。'
auto(49112, 'RSW-01', '未公開', 'LEO 86.4°（~850 km）技術試驗', RSW_BG, '未出現於 PRC 機動偵測 CSV。')
auto(49114, 'RSW-02', '未公開', 'LEO 86.4°（~850 km）技術試驗', RSW_BG, '未出現於 PRC 機動偵測 CSV。')
auto(49113, 'PAYLOAD B', '未公開', 'LEO 86.4°（~853 km）試驗載荷', RSW_BG, '未出現於 PRC 機動偵測 CSV。')

# YUANGUANG（遠光，2020-102A）
auto(47296, 'YUANGUANG',
     '未公開（推測：商業或軍方）',
     'LEO 技術試驗（未公開）',
     'YUANGUANG（遠光，2020-102A，2020 年 12 月 22 日），與 XJY-7、HAISI 1、TIANQI-8 同批次，任務細節未公開。',
     '未出現於 PRC 機動偵测 CSV。')

# XJY-7（星際榮耀七號？或其他）
auto(47298, 'XJY-7',
     '未公開',
     'LEO 技術試驗（未公開）',
     'XJY-7（2020-102C，2020 年 12 月 22 日），任務未公開，可能為商業通信或技術驗證微衛星。',
     '未出現於 PRC 機動偵測 CSV。')

# HAISI 1（海思一號，Hisilicon 衛星）
auto(47297, 'HAISI 1',
     '海思（Hisilicon）/ 華為相關',
     '在軌 AI 晶片驗證（未公開）',
     'HAISI 1（2020-102B）推測是海思半導體（Hisilicon，華為子公司）資助的在軌處理器試驗衛星，驗證其 AI 晶片在太空輻射環境下的可靠性。資訊未完全公開。',
     '未出現於 PRC 機動偵測 CSV。')

# PUJIANG 1/2（浦江一號 / 二號）
PJ_BG = '浦江（PUJIANG）是上海推動的技術試驗小衛星，PJ-1（2015-051A）由上海工程技術大學 / SAST 研製，PJ-2（2022-031B）是後續更新版本，均用於高性能元件在軌驗證，象徵上海航天工業發展。'
auto(40925, 'PUJIANG 1 (PJ-1)', 'SAST / 上海航天', '在軌技術試驗（上海）', PJ_BG, '未出現於 PRC 機動偵測 CSV。')
auto(52151, 'PUJIANG 2 (PJ-2)', 'SAST / 上海航天', '在軌技術試驗（上海，2022）', PJ_BG, '未出現於 PRC 機動偵測 CSV。')

# TK-2（同批次 PUJIANG 2）
auto(52150, 'TK-2', '未公開（SAST 相關）', 'SSO 技術試驗（~553 km，2022）',
     'TK-2（2022-031A，與 PUJIANG 2 同批次，2022 年 3 月 29 日），任務未公開，可能為電推進或通信系統試驗。',
     '未出現於 PRC 機動偵測 CSV。')

# KAITUO 1A/1B（開拓者，工業 IoT？）
KT_BG = '開拓者（KAITUO）系列是商業小衛星試驗，KAITUO 1A/1B（2015-049F/P，2015 年 9 月 19 日，與 XW-2 同批次 CZ-6 首發），任務可能為工業 IoT 數據收集或技術驗證。CZ-6 是中國小型固液混合火箭的首飛任務。'
auto(40904, 'KAITUO 1A', '未公開（商業）', 'LEO 技術試驗（CZ-6 首發搭載）', KT_BG, '未出現於 PRC 機動偵測 CSV。')
auto(40912, 'KAITUO 1B', '未公開（商業）', 'LEO 技術試驗（CZ-6 首發搭載）', KT_BG, '未出現於 PRC 機動偵測 CSV。')

# KAIDUN 1（開墩一號）
auto(41915, 'KAIDUN 1', '未公開', 'LEO 技術試驗', '開墩一號（2017-002C，與 XY S 1 同批次），任務細節未公開，推測為商業小衛星試驗。', '未出現於 PRC 機動偵測 CSV。')

# XY S 1（星圖地球 S1）
auto(41913, 'XY S 1', '星圖地球（未來宇航 / 21AT 相關）', '商業光學遙感試驗', 'XY S 1（2017-002A，CZ-2D，2017 年 1 月 9 日），可能為星圖地球（SIWEI）早期光學試驗衛星。', '未出現於 PRC 機動偵測 CSV。')

# KEPLER-0 / KIPP（加拿大）
auto(43157, 'KEPLER-0 (KIPP)', 'Kepler Communications（加拿大）', 'LEO IoT / 通信試驗（加拿大，CZ 搭載）',
     'KEPLER-0（KIPP，2018-008C）是加拿大 Kepler Communications 的首顆 IoT 通信試驗衛星，以 CZ-2D 從酒泉搭載發射，驗證 S 波段 LEO 非地球同步通信服務。', INTL)

# ZHOU ENLAI（周恩來，教育衛星）
auto(43156, 'ZHOU ENLAI', '中學教育 / CAMSAT（業餘無線電）', '業餘無線電 / 教育',
     'ZHOU ENLAI（2018-008B），以中國開國總理周恩來命名的教育 / 業餘無線電衛星，與 KEPLER-0 同批次（2018 年 1 月 19 日，CZ-2D，JSC）。',
     '未出現於 PRC 機動偵測 CSV。')

# QUANTUTONG 1（全圖通一號）
auto(43158, 'QUANTUTONG 1', '未公開（商業）', '商業技術試驗 / 通信',
     'QUANTUTONG-1（2018-008D），全圖通遙感或通信技術試驗衛星，與 KEPLER-0 同批次發射，具體功能未公開。',
     '未出現於 PRC 機動偵測 CSV。')

# TAURUS-1（BNU 相關）
auto(44530, 'TAURUS-1', 'BNU / 未公開', 'SSO 教育試驗衛星',
     'TAURUS-1（2019-059C，與 BNU-1 同批次，2019 年 9 月 12 日），推測為教育 / 業餘無線電或技術試驗衛星。',
     '未出現於 PRC 機動偵測 CSV。')

# KX-09（可能為快舟 / 空間 X 試驗）
auto(44520, 'KX-09', '未公開', 'SSO 技術試驗（~579 km，97.8°）',
     'KX-09（2019-058B，與 XAIOXIANG-1 07 同批次，2019 年 8 月 30 日），任務未公開，可能為空間環境測量或技術驗證 CubeSat。',
     '未出現於 PRC 機動偵測 CSV。')

# JIAOTONG VDES（交通 VDES）
auto(54588, 'JIAOTONG VDES', '中國海事局（MCS）/ 交通運輸部',
     'SSO AIS + VDES（甚高頻數據交換系統）海事衛星',
     'JIAOTONG VDES（2022-164A，2022 年 12 月 7 日，SSO ~739 km）搭載新一代甚高頻數據交換系統（VDES）接收器，是中國首顆 VDES 試驗衛星，用於支援 IMO 新一代智慧船舶交通管理系統（S-AIS 升級版）。',
     '未出現於 PRC 機動偵測 CSV。')

# DUMMY MASS 1/2（1997 年配重塊）
auto(24925, 'DUMMY MASS 1', 'CASC（配重）', 'LEO 配重塊（86.3°，~610 km）',
     'DUMMY MASS 1/2（1997-048A/B，1997 年 9 月 1 日）是 CZ-2C 入軌試驗時搭載的配重模塊，無實際任務功能，僅用於平衡火箭有效載荷質量分布。兩顆均部署於 86.3° / ~610 km 軌道，目前仍在軌（太空垃圾）。',
     '空間廢棄物（配重塊），不在 PRC 機動偵測分析範疇。')
auto(24926, 'DUMMY MASS 2', 'CASC（配重）', 'LEO 配重塊（86.3°，~611 km）', '詳見 DUMMY MASS 1（24925）。', '空間廢棄物，不在分析範疇。')

# JINZIJING 1 03（錦繡一號）
auto(49813, 'JINZIJING 1 03', '未公開（商業）', '商業試驗衛星（未公開）',
     'JINZIJING 1 03（2021-117B，2021 年 12 月 7 日），任務細節未公開，推測為商業遙感或通信試驗。', '未出現於 PRC 機動偵測 CSV。')

# BY70-2（業餘無線電）
auto(45857, 'BY70-2', '中國業餘無線電協會（CAMSAT）', '業餘無線電 CubeSat（2020）',
     'BY70-2 是 CAMSAT 的業餘無線電微衛星，2020 年以 CZ 火箭搭載入軌，提供 VHF/UHF 轉發器。', '業餘無線電 CubeSat，不在 PRC 機動偵測分析範疇。')

# CTDRS（中泰 DRS 試驗）
auto(32779, 'CTDRS', '泰國 / 中國合作（THEOS 相關）', 'GEO 中繼試驗（~10° 傾角）',
     'CTDRS（China-Thailand Data Relay Satellite，2008-019A，2008 年 4 月 25 日，10°）是中泰合作的 GEO 中繼通信試驗，搭載 S / Ka 波段轉發器，驗證 LEO-GEO 數據中繼技術。', '近 GEO 軌道，不在 LEO 機動偵測 CSV 範疇。')

# PRC TEST SPACECRAFT 3
auto(58573, 'PRC TEST SPACECRAFT 3', '未公開（解放軍）', '分類技術試驗（2023 年）',
     'PRC TEST SPACECRAFT 3（2023-195A，2023 年 12 月 14 日）是美國太空司令部（USSC）追蹤並公開命名的中國試驗飛行器。任務細節嚴格保密，外界無法確認功能。',
     '未出現於 PRC 機動偵測 CSV（或評分偏低）。')

# DEAR-1（太空軌道試驗）
auto(58586, 'DEAR-1', '未公開（商業，DEAR Aerospace）', '商業 LEO 試驗（2023 年）',
     'DEAR-1（2023-199A，2023 年 12 月 17 日）是 DEAR Aerospace（北京）的商業技術試驗衛星，任務細節未完全公開，可能為先進推進系統或通信試驗。',
     '未出現於 PRC 機動偵測 CSV。')

# DALIAN-1 LIANLI（大連一號聯力）
auto(58816, 'DALIAN-1 LIANLI', '大連市 / 哈爾濱工業大學（HIT）', 'LEO 技術試驗（大連 + 哈工大）',
     'DALIAN-1 LIANLI（2023-063C，與 TIANZHOU 6 同批次，2023 年 5 月 10 日，JSC）是大連市和哈工大合作的技術試驗小衛星，搭載科技試驗載荷，象徵地方推動航天產業發展。',
     '未出現於 PRC 機動偵測 CSV。')

# ICECUBE-Q（冰立方 Q）
auto(59629, 'ICECUBE-Q', '未公開（可能：中科大 / 商業）', '試驗 CubeSat（2024）',
     'ICECUBE-Q（2024-082C，2024 年 5 月 3 日）任務細節未公開，推測為技術驗證或教育 CubeSat。',
     '未出現於 PRC 機動偵測 CSV。')

# HG 系列（可能為 HuaGuo 或類似商業 GEO）
HG_BG = 'HG-01/02/03（2024 年多批次）是部署於 GEO 附近的衛星（近赤道，傾角 ~0°），任務細節未公開，可能為 GEO 通信商業衛星或政府通信試驗。'
auto(59069, 'HG-01', '未公開', 'GEO 附近（0.1°），2024 年 2 月', HG_BG, '未出現於 PRC 機動偵測 CSV。')
auto(60327, 'HG-02', '未公開', 'GEO（0.0°），2024 年 8 月',       HG_BG, '未出現於 PRC 機動偵測 CSV。')
auto(61503, 'HG-03', '未公開', 'GEO（0.0°），2024 年 10 月',      HG_BG, '未出現於 PRC 機動偵測 CSV。')

# ENSHI XIDA SHANQUAN（恩施喜達山泉）
auto(64962, 'ENSHI XIDA SHANQUAN', '湖北恩施 / 商業', 'SSO ~457 km 商業小衛星（2025）',
     'ENSHI XIDA SHANQUAN（恩施喜達山泉，2025-160A，2025 年 7 月 29 日），以湖北恩施地名命名的商業小衛星，任務細節未公開，可能為農業遙感或地方政府推動項目。',
     '未出現於 PRC 機動偵測 CSV。')

# TSINGHUA SCIENCE（清華科學號）
auto(46026, 'TSINGHUA SCIENCE', '清華大學（THU）', 'LEO 科學試驗（2020）',
     '清華科學號（2020-054B，2020 年 8 月 6 日），清華大學自主研製的科學試驗小衛星，可能搭載空間環境感知或通信試驗載荷。',
     '未出現於 PRC 機動偵測 CSV。')

# ASO-S（已在 batch2 建立，此處為可能的殘留）
# TIANYAN 23（天眼二十三號，SAR？）
auto(63209, 'TIANYAN 23', '未公開（商業或軍方）', 'SSO ~440 km 技術試驗（2025）',
     'TIANYAN 23（2025-051B，2025 年 3 月 15 日，SSO ~440 km / 97.5°），任務未公開，「天眼」系列可能為商業遙感或 SIGINT 試驗衛星。',
     '未出現於 PRC 機動偵測 CSV。')

# FENGNIAO 1（鳳鳥一號）
auto(38998, 'FENGNIAO 1 (FN-1)', '未公開', 'LEO 技術試驗（2012）',
     '鳳鳥一號（FENGNIAO-1，2012-064B，2012 年 11 月 18 日），與 CBERS-2B 後續任務同批次，任務細節未公開。',
     '未出現於 PRC 機動偵測 CSV。')

# JIAOTONG VDES 已上

# STARLINK-35352（SpaceX Starlink 混入 PRC 發射記錄—可能是 DB 資料問題）
auto(66177, 'STARLINK-35352', 'SpaceX（美國）', 'LEO 53° Starlink 寬帶（53.2°）',
     'STARLINK-35352（2025-242C，53.2°，2025 年 10 月 26 日）在 DuckDB 中以 PRC 發射場標記，但 Starlink 衛星由 SpaceX Falcon 9 從美國發射。此記錄可能為資料庫錯誤（launch_site 欄位誤植），並非中國衛星。',
     '美國 Starlink 衛星（資料庫 launch_site 可能有誤），不在 PRC 機動偵測分析範疇。')

# LUDI TANCE-4 已建；TANSAT（41317/41898）已建
# 清除 MISSING：TANSAT NORAD 41317（不在 DB 中，直接跳過）

print('\n雜項第三批次（最終清場）完成。')
