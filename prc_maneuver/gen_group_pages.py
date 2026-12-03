"""
gen_group_pages.py
為每個衛星系列生成 sat_profiles/_groups/{slug}.md 索引頁
並修補 sat_profiles/README.md 加入系列連結、_sidebar.md 加入「系列總覽」
"""
import sys, re, shutil
sys.stdout.reconfigure(encoding='utf-8')
from pathlib import Path
from collections import defaultdict, Counter
import duckdb, pandas as pd

# ── 匯入 make_docsify 的分組規則 ─────────────────────────────
from make_docsify import GROUP_MAP, get_group

PROFILES   = Path('sat_profiles')
GROUPS_DIR = PROFILES / '_groups'


# ──────────────────────────────────────────────────────────────
# Slug 工具
# ──────────────────────────────────────────────────────────────
def slugify_base(group_name: str) -> str:
    """
    從群組顯示名稱提取所有 ASCII 英數字 token 組成 base slug。
    Examples:
      'BeiDou 北斗（導航）'      → 'beidou'
      'CZ 火箭殘骸（R/B）'       → 'cz_r_b'
      '外國客星（CZ 發射）'       → 'cz'
      '業餘無線電 / 大學 CubeSat' → 'cubesat'
      '商業遙感 / 雜項'           → 'other'   ← 中文only fallback
    """
    parts = re.findall(r'[A-Za-z][A-Za-z0-9]*|[0-9]+', group_name)
    return '_'.join(p.lower() for p in parts).strip('_') or 'other'


def build_slug_map(group_names: list[str]) -> dict[str, str]:
    """
    為所有群組建立唯一 slug 映射。
    同 base slug 的群組按字母順序附加 _2, _3, ...
    """
    base_of = {gn: slugify_base(gn) for gn in group_names}
    counts   = Counter(base_of.values())
    seen: dict[str, int] = {}
    result: dict[str, str] = {}

    for gn in sorted(group_names):          # 確保字母序決定後綴
        base = base_of[gn]
        if counts[base] == 1:               # 唯一，直接使用
            result[gn] = base
        else:                               # 重複，加計數後綴
            seen[base] = seen.get(base, 0) + 1
            result[gn] = f'{base}_{seen[base]}'

    return result


# ──────────────────────────────────────────────────────────────
# 軌道簡述
# ──────────────────────────────────────────────────────────────
def orbit_brief(row: dict) -> str:
    try:
        inc     = float(row['inc'])     if pd.notna(row.get('inc'))     else None
        perigee = float(row['perigee']) if pd.notna(row.get('perigee')) else None
        apogee  = float(row['apogee'])  if pd.notna(row.get('apogee'))  else None
    except (TypeError, ValueError):
        return 'N/A'

    if perigee is None and inc is None:
        return 'N/A'
    if perigee is not None and perigee > 30_000:
        inc_s = f'{inc:.1f}°' if inc is not None else '?°'
        return f'GEO，{inc_s}'
    if apogee is not None and apogee > 30_000 and perigee is not None:
        inc_s = f'{inc:.1f}°' if inc is not None else '?°'
        return f'HEO，~{int(perigee)}~{int(apogee)} km，{inc_s}'
    if perigee is not None and inc is not None:
        alt = int(perigee)
        if 96 <= inc <= 101:
            otype = 'SSO'
        elif inc > 101:
            otype = 'SSO（逆行）'
        else:
            otype = 'LEO'
        return f'{otype}，~{alt} km，{inc:.1f}°'
    if inc is not None:
        return f'{inc:.1f}°（高度未知）'
    return 'N/A'


# ──────────────────────────────────────────────────────────────
# 主要功能
# ──────────────────────────────────────────────────────────────
def gen_groups() -> dict[str, str]:
    """
    掃描 sat_profiles/，生成所有 _groups/ 索引頁。
    回傳 {group_display_name: slug}。
    """
    # ── 1. DuckDB 元資料 ─────────────────────────────────────
    db_path = Path('../space_db.duckdb')
    if db_path.exists():
        con = duckdb.connect(str(db_path), read_only=True)
        df_meta = con.execute('''
            SELECT norad_id,
                   name_en,
                   intl_code,
                   CAST(launch_date AS DATE)  AS launch_date,
                   ROUND(inclination_deg, 1)  AS inc,
                   ROUND(perigee_km, 0)       AS perigee,
                   ROUND(apogee_km, 0)        AS apogee
            FROM sat_n2yo_metadata
            ORDER BY norad_id
        ''').df()
        con.close()
        meta: dict[int, dict] = {
            int(r['norad_id']): r.to_dict()
            for _, r in df_meta.iterrows()
        }
        print(f'DuckDB 載入：{len(meta)} 筆元資料')
    else:
        meta = {}
        print('⚠️  找不到 space_db.duckdb，軌道欄位將留空')

    # ── 2. 掃描 profile 檔案 ─────────────────────────────────
    skip = {'README.md', '_sidebar.md', 'index.html', 'index_cdn.html', '.nojekyll'}
    profile_files = [
        f for f in sorted(PROFILES.glob('*.md'))
        if f.name not in skip
    ]
    print(f'找到 {len(profile_files)} 個衛星 profile')

    # ── 3. 分組 ─────────────────────────────────────────────
    groups: dict[str, list] = defaultdict(list)
    for f in profile_files:
        gname = get_group(f.stem)
        parts = f.stem.split('_', 1)
        norad = int(parts[0]) if parts[0].isdigit() else 0
        dname = parts[1].replace('_', ' ') if len(parts) > 1 else f.stem
        groups[gname].append((norad, dname, f))

    # ── 4. 建立唯一 slug 映射 ────────────────────────────────
    group_slugs = build_slug_map(list(groups.keys()))
    print(f'\n群組數：{len(group_slugs)}')

    # ── 5. 清空並重建 _groups/ ───────────────────────────────
    if GROUPS_DIR.exists():
        shutil.rmtree(GROUPS_DIR)
    GROUPS_DIR.mkdir()

    # ── 6. 逐群組生成 .md ────────────────────────────────────
    for gname in sorted(groups.keys()):
        items = sorted(groups[gname], key=lambda x: x[0])   # 按 NORAD
        slug  = group_slugs[gname]

        rows = []
        for norad, dname, f in items:
            m = meta.get(norad, {})
            cospar = str(m.get('intl_code',   'N/A')) if m else 'N/A'
            _ld    = m.get('launch_date', None) if m else None
            launch = str(_ld)[:10] if _ld is not None and str(_ld) not in ('N/A', 'None', 'nan') else 'N/A'
            orbit  = orbit_brief(m) if m else 'N/A'
            short  = dname if len(dname) <= 40 else dname[:37] + '…'
            rows.append(
                f'| [{norad}](/{f.stem}) | {short} | `{cospar}` | {launch} | {orbit} |'
            )

        content = (
            f'# {gname}\n\n'
            f'[← 返回首頁](/)\n\n'
            f'> 共 **{len(items)}** 顆衛星\n\n'
            f'| NORAD | 衛星名稱 | COSPAR ID | 發射日期 | 軌道 |\n'
            f'|-------|----------|-----------|----------|------|\n'
            + '\n'.join(rows) + '\n'
        )
        out = GROUPS_DIR / f'{slug}.md'
        out.write_text(content, encoding='utf-8')
        print(f'  ✅ _groups/{slug}.md   ({len(items)} 顆)')

    print(f'\n共生成 {len(group_slugs)} 個系列索引頁')
    return group_slugs


def patch_readme(group_slugs: dict[str, str]):
    """
    更新 README.md 的系列統計表：
    - 純文字行  → 加入連結
    - 已有連結行 → 更新連結（idempotent）
    """
    readme = PROFILES / 'README.md'
    if not readme.exists():
        print('⚠️  找不到 README.md，跳過')
        return

    content = readme.read_text(encoding='utf-8')
    patched = content
    replaced = 0

    for gname, slug in group_slugs.items():
        new_cell = f'[{gname}](_groups/{slug})'
        # 同時處理純文字列與已有連結列
        # plain:   | BeiDou 北斗（導航） | 64 |
        # linked:  | [BeiDou 北斗（導航）](_groups/beidou) | 64 |
        pattern = re.compile(
            r'\| \[?' + re.escape(gname) + r'\]?(?:\([^)]*\))? \| (\d+) \|'
        )
        def _replace(m, cell=new_cell):
            return f'| {cell} | {m.group(1)} |'
        new = pattern.sub(_replace, patched)
        if new != patched:
            replaced += 1
        patched = new

    readme.write_text(patched, encoding='utf-8')
    print(f'✅ README.md 已更新：{replaced}/{len(group_slugs)} 個系列加入連結')


def patch_sidebar(group_slugs: dict[str, str]):
    """
    在 _sidebar.md 每個系列標題後插入「📋 系列總覽」連結（idempotent）。
    """
    sidebar = PROFILES / '_sidebar.md'
    if not sidebar.exists():
        return

    content = sidebar.read_text(encoding='utf-8')
    patched = content
    inserted = 0

    for gname, slug in group_slugs.items():
        overview = f'  * [📋 系列總覽](_groups/{slug})\n'
        header   = f'* **{gname}**\n'
        if header not in patched:
            continue
        # 移除舊的（可能 slug 不同）再插入新的
        old_overview_pat = re.compile(
            r'  \* \[📋 系列總覽\]\(_groups/[^)]+\)\n'
        )
        # 找到 header 後面可能的舊連結並移除
        header_idx = patched.index(header)
        after = patched[header_idx + len(header):]
        m = old_overview_pat.match(after)
        if m:
            # 已有（可能舊 slug）：替換
            patched = (
                patched[:header_idx + len(header)]
                + overview
                + after[m.end():]
            )
        else:
            # 尚未有：插入
            patched = patched.replace(header, header + overview, 1)
        inserted += 1

    sidebar.write_text(patched, encoding='utf-8')
    print(f'✅ _sidebar.md 已更新：{inserted} 個系列加入「系列總覽」連結')


# ──────────────────────────────────────────────────────────────
if __name__ == '__main__':
    import os
    os.chdir(Path(__file__).parent)

    print('=' * 55)
    print(' gen_group_pages.py — 生成系列索引頁')
    print('=' * 55)

    group_slugs = gen_groups()
    print()
    patch_readme(group_slugs)
    patch_sidebar(group_slugs)

    print(f"""
完成！
  _groups/    : {len(group_slugs)} 個系列索引頁
  README.md   : 系列統計表已加入連結
  _sidebar.md : 每個系列新增「📋 系列總覽」連結

重新整理 http://localhost:3000 即可生效。
""")
