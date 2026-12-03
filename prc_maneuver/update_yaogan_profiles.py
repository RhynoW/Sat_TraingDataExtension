"""
update_yaogan_profiles.py
依據 Wikipedia https://en.wikipedia.org/wiki/Yaogan
更新 sat_profiles/ 中 168 個 YAOGAN .md 的：
  1. 任務類型（基本資訊表）— 加入 Jianbing 編號與 SAR/EO/ELINT 分類
  2. 任務背景 — 追加精確說明段落
  3. Decayed 衛星在標題和任務背景加警示
"""
import sys, re
sys.stdout.reconfigure(encoding='utf-8')
from pathlib import Path

PROFILES = Path('sat_profiles')

# ─── Wikipedia 資料（NORAD → (任務類型中文, Jianbing, 狀態, 英文說明)）───────────
# 狀態: 'OP'=Operational, 'DEC'=Decayed, 'FAIL'=Launch failure
WIKI: dict[int, tuple] = {

    # ── JB-5 (Jianbing-5) SAR L-band ~5m resolution ──────────────
    29092: ('SAR 合成孔徑雷達偵察（Jianbing-5 / JB-5-1，L-band，解析度 ~5 m）',
            'JB-5', 'DEC',
            'Jianbing-5 SAR L-band reconnaissance; decayed 2010'),
    32289: ('SAR 合成孔徑雷達偵察（Jianbing-5 / JB-5-2，L-band，解析度 ~5 m）',
            'JB-5', 'OP',
            'Jianbing-5 SAR L-band reconnaissance satellite'),
    36834: ('SAR 合成孔徑雷達偵察（Jianbing-5 / JB-5-3，L-band，解析度 ~5 m）',
            'JB-5', 'OP',
            'Jianbing-5 SAR L-band reconnaissance satellite'),

    # ── JB-6 (Jianbing-6) EO optical ~1.5m ──────────────────────
    31490: ('光學偵察（Jianbing-6 / JB-6-1，解析度 ~1.5 m，SSO）',
            'JB-6', 'OP', 'Jianbing-6 electro-optical ~1.5m resolution'),
    33446: ('光學偵察（Jianbing-6 / JB-6-2，解析度 ~1.5 m，SSO）',
            'JB-6', 'OP', 'Jianbing-6 electro-optical ~1.5m resolution'),
    36110: ('光學偵察（Jianbing-6 / JB-6-3，解析度 ~1.5 m，SSO）',
            'JB-6', 'OP', 'Jianbing-6 electro-optical ~1.5m resolution'),
    37165: ('光學偵察（Jianbing-6 / JB-6-4，解析度 ~1.5 m，SSO）',
            'JB-6', 'OP', 'Jianbing-6 electro-optical ~1.5m resolution'),
    40310: ('光學偵察（Jianbing-6 / JB-6-5，解析度 ~1.5 m，SSO）',
            'JB-6', 'OP', 'Jianbing-6 electro-optical ~1.5m resolution'),
    41473: ('光學偵察（Jianbing-6 / JB-6-6，解析度 ~1.5 m，SSO）',
            'JB-6', 'OP', 'Jianbing-6 electro-optical ~1.5m resolution'),

    # ── JB-7 (Jianbing-7) SAR ────────────────────────────────────
    34839: ('SAR 合成孔徑雷達偵察（Jianbing-7 / JB-7-1，SSO）',
            'JB-7', 'OP', 'Jianbing-7 radar reconnaissance satellite'),
    37941: ('SAR 合成孔徑雷達偵察（Jianbing-7 / JB-7-2，SSO）— ⚠️ 已再入大氣（Decayed）',
            'JB-7', 'DEC', 'Jianbing-7 radar recon; reentered atmosphere ~2021'),
    39363: ('SAR 合成孔徑雷達偵察（Jianbing-7 / JB-7-3，SSO）— ⚠️ 已再入大氣（Decayed）',
            'JB-7', 'DEC', 'Jianbing-7 radar recon; reentered atmosphere'),
    40305: ('SAR 合成孔徑雷達偵察（Jianbing-7 / JB-7-4，SSO）',
            'JB-7', 'OP', 'Jianbing-7 radar reconnaissance satellite'),

    # ── JB-8 (Jianbing-8) ELINT 63.4° triplets ──────────────────
    # YG-9
    36413: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-1A，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    36414: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-1B，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    36415: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-1C，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-16
    39011: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-2A，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    39012: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-2B，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    39013: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-2C，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-17
    39239: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-3A，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    39240: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-3B，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    39241: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-3C，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-20
    40109: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-4A，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    40110: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-4B，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    40111: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-4C，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-25
    40338: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-5A，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    40339: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-5B，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    40340: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-5C，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-31 A-C
    43275: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6A，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    43276: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6B，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    43277: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6C，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-31 D-F
    47532: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6D，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    47533: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6E，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    47536: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6F，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-31 G-J
    47691: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6G，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    47692: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6H，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    47695: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6J，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    # YG-31 K-M
    47855: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6K，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),
    47857: ('電子偵察 ELINT/SIGINT（Jianbing-8 JB-8-6M，三星 TDOA 編隊，63.4°）',
            'JB-8', 'OP', 'Jianbing-8 ELINT ocean surveillance triplet, 63.4° inc'),

    # ── JB-9 (Jianbing-9) EO area survey ~1200 km ────────────────
    36121: ('光學偵察—廣域監視（Jianbing-9 / JB-9-1，高軌 ~1200 km，SSO）',
            'JB-9', 'OP', 'Jianbing-9 lower-resolution area surveillance at ~1200 km alt'),
    38354: ('光學偵察—廣域監視（Jianbing-9 / JB-9-2，高軌 ~1200 km，SSO）',
            'JB-9', 'OP', 'Jianbing-9 lower-resolution area surveillance at ~1200 km alt'),
    39410: ('光學偵察—廣域監視（Jianbing-9 / JB-9-3，高軌 ~1200 km，SSO）',
            'JB-9', 'OP', 'Jianbing-9 lower-resolution area surveillance at ~1200 km alt'),
    40275: ('光學偵察—廣域監視（Jianbing-9 / JB-9-4，高軌 ~1200 km，SSO）',
            'JB-9', 'OP', 'Jianbing-9 lower-resolution area surveillance at ~1200 km alt'),
    40878: ('光學偵察—廣域監視（Jianbing-9 / JB-9-5，高軌 ~1200 km，SSO）',
            'JB-9', 'OP', 'Jianbing-9 lower-resolution area surveillance at ~1200 km alt'),

    # ── JB-10 (Jianbing-10) EO ───────────────────────────────────
    33456: ('光學偵察（Jianbing-10 / JB-10-1，SSO）— ⚠️ 已再入大氣（Decayed）',
            'JB-10', 'DEC', 'Jianbing-10 EO optical reconnaissance; decayed'),
    37875: ('光學偵察（Jianbing-10 / JB-10-2，SSO）',
            'JB-10', 'OP', 'Jianbing-10 EO optical reconnaissance'),
    40143: ('光學偵察（Jianbing-10 / JB-10-3，SSO）',
            'JB-10', 'OP', 'Jianbing-10 EO optical reconnaissance'),

    # ── JB-11 (Jianbing-11) EO ───────────────────────────────────
    38257: ('光學偵察（Jianbing-11 / JB-11-1，SSO）',
            'JB-11', 'OP', 'Jianbing-11 EO optical reconnaissance'),
    41026: ('光學偵察（Jianbing-11 / JB-11-2，SSO）',
            'JB-11', 'OP', 'Jianbing-11 EO optical reconnaissance'),

    # ── JB-12 (Jianbing-12) EO ───────────────────────────────────
    40362: ('光學偵察（Jianbing-12 / JB-12-1，SSO）',
            'JB-12', 'OP', 'Jianbing-12 EO optical reconnaissance'),

    # ── Yaogan-29 SAR (JB-?-1) ───────────────────────────────────
    41038: ('SAR 合成孔徑雷達偵察（Yaogan-29，SSO，97.9°）',
            'YG-29 SAR', 'OP', 'SAR reconnaissance satellite'),

    # ── CX-5 (Chuangxin-5) ELINT 35° triplets ────────────────────
    # YG-30-1
    42945: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-1A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    42946: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-1B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    42947: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-1C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-2
    43028: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-2A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    43029: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-2B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    43030: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-2C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-3
    43081: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-3A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    43082: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-3B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    43083: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-3C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-4
    43170: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-4A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    43171: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-4B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    43172: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-4C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-5
    44449: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-5A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    44450: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-5B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    44451: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-5C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-6
    45460: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-6A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    45461: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-6B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    45462: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-6C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-7
    46807: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-7A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    46808: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-7B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    46809: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-7C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-8
    48423: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-8A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    48424: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-8B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    48425: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-8C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-9
    48860: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-9A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    48861: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-9B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    48863: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-9C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    # YG-30-10
    49026: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-10A，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    49027: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-10B，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),
    49028: ('電子偵察 ELINT/SIGINT（CX-5 Yaogan 30-10C，三星 TDOA 編隊，35°）',
            'CX-5', 'OP', 'CX-5 ELINT triplet, 35° inc, ocean surveillance'),

    # ── Yaogan-32 EO/SIGINT pair SSO ─────────────────────────────
    43642: ('光學偵察 / SIGINT（Yaogan-32 32A，SSO，雙星編隊）',
            'YG-32', 'OP', 'Dual EO/SIGINT satellite pair in SSO'),
    43643: ('光學偵察 / SIGINT（Yaogan-32 32B，SSO，雙星編隊）',
            'YG-32', 'OP', 'Dual EO/SIGINT satellite pair in SSO'),
    49383: ('光學偵察 / SIGINT（Yaogan-32-2A，SSO，雙星編隊）',
            'YG-32', 'OP', 'Dual EO/SIGINT satellite pair in SSO'),
    49384: ('光學偵察 / SIGINT（Yaogan-32-2B，SSO，雙星編隊）',
            'YG-32', 'OP', 'Dual EO/SIGINT satellite pair in SSO'),

    # ── Yaogan-33 SAR ─────────────────────────────────────────────
    47302: ('SAR 合成孔徑雷達偵察（Yaogan-33R，SSO — 替補2019年失敗發射）',
            'YG-33 SAR', 'OP', 'SAR recon, replacement for Yaogan-33 launch failure (2019)'),
    53698: ('SAR 合成孔徑雷達偵察（Yaogan-33-02，SSO，98.18°）',
            'YG-33 SAR', 'OP', 'SAR reconnaissance satellite'),
    57797: ('SAR 合成孔徑雷達偵察（Yaogan-33-03，SSO，98.2°）',
            'YG-33 SAR', 'OP', 'SAR reconnaissance satellite'),
    57958: ('SAR 合成孔徑雷達偵察（Yaogan-33-04，SSO，98.1°）',
            'YG-33 SAR', 'OP', 'SAR reconnaissance satellite'),

    # ── Yaogan-34 EO 63.4° ────────────────────────────────────────
    48340: ('光學偵察（Yaogan-34，LEO，63.4°）',
            'YG-34', 'OP', 'EO optical recon, LEO 63.4° inclination'),
    52084: ('光學偵察（Yaogan-34-2，LEO，63.4°）',
            'YG-34', 'OP', 'EO optical recon, LEO 63.4° inclination'),
    54249: ('軍事偵察（Yaogan-34-3，LEO，63.4°—任務分類未公開）',
            'YG-34', 'OP', 'Military reconnaissance, LEO 63.4° inclination'),
    56157: ('軍事偵察（Yaogan-34-4，LEO，63.4°—任務分類未公開）',
            'YG-34', 'OP', 'Military reconnaissance, LEO 63.4° inclination'),

    # ── Yaogan-35 ELINT 35° ───────────────────────────────────────
    49390: ('電子偵察 ELINT/SIGINT（Yaogan-35-1A，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    49391: ('電子偵察 ELINT/SIGINT（Yaogan-35-1B，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    49392: ('電子偵察 ELINT/SIGINT（Yaogan-35-1C，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    52907: ('電子偵察 ELINT/SIGINT（Yaogan-35-02A，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    52908: ('電子偵察 ELINT/SIGINT（Yaogan-35-02B，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    52909: ('電子偵察 ELINT/SIGINT（Yaogan-35-02C，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53316: ('電子偵察 ELINT/SIGINT（Yaogan-35-03A，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53317: ('電子偵察 ELINT/SIGINT（Yaogan-35-03B，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53318: ('電子偵察 ELINT/SIGINT（Yaogan-35-03C，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53522: ('電子偵察 ELINT/SIGINT（Yaogan-35-04A，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53523: ('電子偵察 ELINT/SIGINT（Yaogan-35-04B，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53524: ('電子偵察 ELINT/SIGINT（Yaogan-35-04C，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53760: ('電子偵察 ELINT/SIGINT（Yaogan-35-05A，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53761: ('電子偵察 ELINT/SIGINT（Yaogan-35-05B，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53762: ('電子偵察 ELINT/SIGINT（Yaogan-35-05C，三星 TDOA 編隊，35°）',
            'YG-35 ELINT', 'OP', 'ELINT triplet, 35° inc'),

    # ── Yaogan-36 ELINT 35° ───────────────────────────────────────
    53943: ('電子偵察 ELINT/SIGINT（Yaogan-36-01A，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53946: ('電子偵察 ELINT/SIGINT（Yaogan-36-01B，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    53947: ('電子偵察 ELINT/SIGINT（Yaogan-36-01C，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54042: ('電子偵察 ELINT/SIGINT（Yaogan-36-02A，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54043: ('電子偵察 ELINT/SIGINT（Yaogan-36-02B，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54044: ('電子偵察 ELINT/SIGINT（Yaogan-36-02C，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54372: ('電子偵察 ELINT/SIGINT（Yaogan-36-03A，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54373: ('電子偵察 ELINT/SIGINT（Yaogan-36-03B，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54374: ('電子偵察 ELINT/SIGINT（Yaogan-36-03C，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54746: ('電子偵察 ELINT/SIGINT（Yaogan-36-04A，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54747: ('電子偵察 ELINT/SIGINT（Yaogan-36-04B，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    54748: ('電子偵察 ELINT/SIGINT（Yaogan-36-04C，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57452: ('電子偵察 ELINT/SIGINT（Yaogan-36-05A，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57454: ('電子偵察 ELINT/SIGINT（Yaogan-36-05B，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57456: ('電子偵察 ELINT/SIGINT（Yaogan-36-05C，三星 TDOA 編隊，35°）',
            'YG-36 ELINT', 'OP', 'ELINT triplet, 35° inc'),

    # ── Yaogan-37 unknown 43.2° ───────────────────────────────────
    55244: ('軍事偵察（Yaogan-37，LEO，43.2°—任務分類未公開）',
            'YG-37', 'OP', 'Military reconnaissance, LEO 43.2° inclination'),

    # ── Yaogan-39 ELINT 35° ───────────────────────────────────────
    57727: ('電子偵察 ELINT/SIGINT（Yaogan-39-01A，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57728: ('電子偵察 ELINT/SIGINT（Yaogan-39-01B，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57731: ('電子偵察 ELINT/SIGINT（Yaogan-39-01C，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57886: ('電子偵察 ELINT/SIGINT（Yaogan-39-02A，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57887: ('電子偵察 ELINT/SIGINT（Yaogan-39-02B，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57888: ('電子偵察 ELINT/SIGINT（Yaogan-39-02C，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57986: ('電子偵察 ELINT/SIGINT（Yaogan-39-03A，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57987: ('電子偵察 ELINT/SIGINT（Yaogan-39-03B，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    57988: ('電子偵察 ELINT/SIGINT（Yaogan-39-03C，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    58141: ('電子偵察 ELINT/SIGINT（Yaogan-39-04A，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    58143: ('電子偵察 ELINT/SIGINT（Yaogan-39-04B，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    58145: ('電子偵察 ELINT/SIGINT（Yaogan-39-04C，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    58557: ('電子偵察 ELINT/SIGINT（Yaogan-39-05A，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    58558: ('電子偵察 ELINT/SIGINT（Yaogan-39-05B，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),
    58559: ('電子偵察 ELINT/SIGINT（Yaogan-39-05C，三星 TDOA 編隊，35°）',
            'YG-39 ELINT', 'OP', 'ELINT triplet, 35° inc'),

    # ── Yaogan-40 polar 86° (unknown) ────────────────────────────
    57830: ('軍事偵察（Yaogan-40-01A，LEO，86.0°—近極軌三星，任務分類未公開）',
            'YG-40', 'OP', 'Near-polar orbit triplet, 86° inc, mission unknown'),
    57832: ('軍事偵察（Yaogan-40-01B，LEO，86.0°—近極軌三星，任務分類未公開）',
            'YG-40', 'OP', 'Near-polar orbit triplet, 86° inc, mission unknown'),
    57833: ('軍事偵察（Yaogan-40-01C，LEO，86.0°—近極軌三星，任務分類未公開）',
            'YG-40', 'OP', 'Near-polar orbit triplet, 86° inc, mission unknown'),

    # ── Yaogan-41 GEO/near-GEO EO ────────────────────────────────
    58582: ('光學偵察（Yaogan-41，近地靜止 GEO，傾角 4.97°—高軌廣域監視）',
            'YG-41', 'OP', 'Near-GEO optical surveillance satellite, ~4.97° inc'),

    # ── Yaogan-42 35° ─────────────────────────────────────────────
    59395: ('電子偵察 ELINT/SIGINT（Yaogan-42-01，35°）',
            'YG-42 ELINT', 'OP', 'ELINT, 35° inc'),
    59557: ('電子偵察 ELINT/SIGINT（Yaogan-42-02，35°）',
            'YG-42 ELINT', 'OP', 'ELINT, 35° inc'),

    # ── Yaogan-43 35° multi-sat ───────────────────────────────────
    60458: ('電子偵察 ELINT/SIGINT（Yaogan-43-01A，35°，大型星座批次）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc, large constellation batch'),
    60459: ('電子偵察 ELINT/SIGINT（Yaogan-43-01B，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60460: ('電子偵察 ELINT/SIGINT（Yaogan-43-01C，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60461: ('電子偵察 ELINT/SIGINT（Yaogan-43-01D，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60462: ('電子偵察 ELINT/SIGINT（Yaogan-43-01E，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60463: ('電子偵察 ELINT/SIGINT（Yaogan-43-01F，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60464: ('電子偵察 ELINT/SIGINT（Yaogan-43-01G，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60465: ('電子偵察 ELINT/SIGINT（Yaogan-43-01H，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60466: ('電子偵察 ELINT/SIGINT（Yaogan-43-01J，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60945: ('電子偵察 ELINT/SIGINT（Yaogan-43-02A，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60946: ('電子偵察 ELINT/SIGINT（Yaogan-43-02B，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60947: ('電子偵察 ELINT/SIGINT（Yaogan-43-02C，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60948: ('電子偵察 ELINT/SIGINT（Yaogan-43-02D，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60949: ('電子偵察 ELINT/SIGINT（Yaogan-43-02E，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    60950: ('電子偵察 ELINT/SIGINT（Yaogan-43-02F，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    61617: ('電子偵察 ELINT/SIGINT（Yaogan-43-03A，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    61618: ('電子偵察 ELINT/SIGINT（Yaogan-43-03B，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),
    61619: ('電子偵察 ELINT/SIGINT（Yaogan-43-03C，35°）',
            'YG-43 ELINT', 'OP', 'ELINT, 35° inc'),

    # ── Yaogan-45/46 MEO ──────────────────────────────────────────
    65563: ('軍事偵察（Yaogan-45，MEO，20.0°—任務分類未公開）',
            'YG-45', 'OP', 'MEO orbit satellite, mission unknown'),
    66313: ('軍事偵察（Yaogan-46，MEO，20.0°—任務分類未公開）',
            'YG-46', 'OP', 'MEO orbit satellite, mission unknown'),

    # ── Yaogan-47 SAR ────────────────────────────────────────────
    66988: ('SAR 合成孔徑雷達偵察（Yaogan-47，SSO，97.52°）',
            'YG-47 SAR', 'OP', 'SAR reconnaissance satellite, SSO'),

    # ── Yaogan-50 SAR retrograde ──────────────────────────────────
    67433: ('SAR 合成孔徑雷達偵察（Yaogan-50-01，逆行 SSO，傾角 142°）',
            'YG-50 SAR', 'OP', 'SAR reconnaissance, retrograde SSO 142° inc'),
}

# ─── Decayed status note text ────────────────────────────────────────────────
DECAYED_NOTE = {
    29092: '⚠️ **衛星狀態**：已再入大氣層（Decayed，2010 年）。',
    33456: '⚠️ **衛星狀態**：已再入大氣層（Decayed）。',
    37941: '⚠️ **衛星狀態**：已再入大氣層（Decayed，約 2021 年）。',
    39363: '⚠️ **衛星狀態**：已再入大氣層（Decayed）。',
}


def update_profile(path: Path, norad: int, data: tuple, note: str | None) -> bool:
    """更新單個 .md profile，回傳是否有變更"""
    mission_type, jb_class, status, en_desc = data
    content = path.read_text(encoding='utf-8')
    original = content

    # ── 1. 更新任務類型欄位 ──
    content = re.sub(
        r'(\| 任務類型 \| )(.+?)(\|)',
        rf'\g<1>{mission_type}\3',
        content
    )

    # ── 2. 對 Decayed 衛星，在 任務背景 開頭插入警示（若尚未有）──
    if note and note not in content:
        bg_start = content.find('## 任務背景')
        if bg_start >= 0:
            # 找到 ## 任務背景 後面第一個非空行的位置
            after_header = content.find('\n', bg_start) + 1
            # 在 ## 任務背景 後插入一行警示
            content = content[:after_header] + note + '\n\n' + content[after_header:]

    if content != original:
        path.write_text(content, encoding='utf-8')
        return True
    return False


def main():
    import os
    os.chdir(Path(__file__).parent)

    print('=' * 55)
    print(' update_yaogan_profiles.py — Yaogan Wiki 資料更新')
    print('=' * 55)

    # 掃描所有 YAOGAN profile
    files = sorted(PROFILES.glob('*YAOGAN*'))
    print(f'找到 {len(files)} 個 YAOGAN profile\n')

    updated = 0
    skipped = 0
    not_in_wiki = []

    for f in files:
        norad_str = f.stem.split('_')[0]
        if not norad_str.isdigit():
            continue
        norad = int(norad_str)

        if norad not in WIKI:
            not_in_wiki.append((norad, f.name))
            skipped += 1
            continue

        data = WIKI[norad]
        note = DECAYED_NOTE.get(norad)
        changed = update_profile(f, norad, data, note)
        status_sym = '✅' if changed else '○ '
        print(f'  {status_sym} {f.name} [{data[1]}] {data[2]}')
        if changed:
            updated += 1

    print(f'\n═══ 結果 ═══')
    print(f'  更新：{updated} 個')
    print(f'  無需更動：{len(files) - updated - skipped} 個')
    if not_in_wiki:
        print(f'  未在 Wiki 資料中（{len(not_in_wiki)} 個，保持原樣）：')
        for n, name in not_in_wiki[:10]:
            print(f'    {n}: {name}')
        if len(not_in_wiki) > 10:
            print(f'    ... 共 {len(not_in_wiki)} 個')


if __name__ == '__main__':
    main()
