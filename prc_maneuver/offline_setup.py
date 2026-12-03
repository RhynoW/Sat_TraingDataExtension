"""
offline_setup.py
將 Docsify 網站轉換為完全離線版（本地 JS/CSS，無需 CDN）

用法：
  python offline_setup.py --test   轉換 docsify_test/  （小批量測試）
  python offline_setup.py --full   轉換 sat_profiles/  （完整版）
"""
import sys, urllib.request, argparse, shutil
sys.stdout.reconfigure(encoding='utf-8')
from pathlib import Path

# ── CDN URL  →  本地相對路徑 ──────────────────────────────
ASSETS = [
    (
        'https://cdn.jsdelivr.net/npm/docsify@4/lib/themes/vue.css',
        '_assets/vue.css',
    ),
    (
        'https://cdn.jsdelivr.net/npm/docsify@4/lib/docsify.min.js',
        '_assets/docsify.min.js',
    ),
    (
        'https://cdn.jsdelivr.net/npm/docsify@4/lib/plugins/search.min.js',
        '_assets/search.min.js',
    ),
    (
        'https://cdn.jsdelivr.net/npm/docsify-copy-code@2/dist/docsify-copy-code.min.js',
        '_assets/copy-code.min.js',
    ),
]

# vue.css 內部可能引用 Prism 高亮 CSS（選用）
PRISM_ASSETS = [
    (
        'https://cdn.jsdelivr.net/npm/prismjs@1/themes/prism.min.css',
        '_assets/prism.min.css',
    ),
    (
        'https://cdn.jsdelivr.net/npm/prismjs@1/prism.min.js',
        '_assets/prism.min.js',
    ),
]

HEADERS = {'User-Agent': 'Mozilla/5.0 (compatible; offline-setup)'}


def download_file(url: str, dest: Path) -> bool:
    try:
        req = urllib.request.Request(url, headers=HEADERS)
        with urllib.request.urlopen(req, timeout=30) as resp:
            data = resp.read()
        dest.write_bytes(data)
        print(f'  ✅ {dest.name:<35} {len(data)/1024:>7.1f} KB')
        return True
    except Exception as e:
        print(f'  ❌ {dest.name:<35} 失敗：{e}')
        return False


def patch_css_cdn(css_path: Path):
    """處理 vue.css 內部可能有的 CDN 字型參照（改為不顯示字型或系統字型）"""
    css = css_path.read_text(encoding='utf-8')
    # 移除 @import Google Fonts（如有）
    import re
    patched = re.sub(r"@import\s+url\(['\"]?https://fonts\.googleapis[^)]+\)['\"]?;?", '', css)
    if patched != css:
        css_path.write_text(patched, encoding='utf-8')
        print(f'  🛠  已移除 vue.css 內的 Google Fonts 引用')


def convert_offline(target_dir: Path):
    if not target_dir.exists():
        print(f'❌ 目錄不存在：{target_dir}')
        return False

    index_path = target_dir / 'index.html'
    if not index_path.exists():
        print(f'❌ 找不到 index.html in {target_dir}')
        return False

    print(f'\n📁 目標目錄：{target_dir.resolve()}')

    # ── 1. 建立 _assets/ ───────────────────────────────────
    assets_dir = target_dir / '_assets'
    assets_dir.mkdir(exist_ok=True)

    # ── 2. 下載所有資源 ────────────────────────────────────
    print('\n📥 下載 CDN 資源...')
    all_ok = True
    for url, rel_path in ASSETS:
        dest = target_dir / rel_path
        ok = download_file(url, dest)
        all_ok = all_ok and ok

    if not all_ok:
        print('\n⚠️  部分下載失敗，請檢查網路後重試。')
        return False

    # ── 3. 修補 vue.css（移除外部字型）────────────────────
    patch_css_cdn(target_dir / '_assets' / 'vue.css')

    # ── 4. 備份原始 index.html（CDN 版）──────────────────
    cdn_backup = target_dir / 'index_cdn.html'
    original_html = index_path.read_text(encoding='utf-8')
    if not cdn_backup.exists():
        cdn_backup.write_text(original_html, encoding='utf-8')
        print(f'\n💾 CDN 版備份：index_cdn.html')

    # ── 5. 替換 CDN URL → 本地相對路徑 ───────────────────
    offline_html = original_html
    for url, rel_path in ASSETS:
        # 同時處理帶 https: 和不帶協定前綴的 URL
        cdn_no_scheme = '//' + url.split('//', 1)[1]   # //cdn.jsdelivr.net/...
        offline_html = offline_html.replace(cdn_no_scheme, rel_path)
        offline_html = offline_html.replace(url, rel_path)

    index_path.write_text(offline_html, encoding='utf-8')
    print(f'✅ index.html → 已替換為本地路徑')

    # ── 6. 驗證替換結果 ────────────────────────────────────
    remaining = [url for url, _ in ASSETS if url.split('//', 1)[1] in offline_html]
    if remaining:
        print(f'⚠️  未替換完全：{remaining}')
    else:
        print('✅ 所有 CDN 參照已移除')

    # ── 7. 顯示離線使用說明 ────────────────────────────────
    print(f"""
╔══════════════════════════════════════════════════════╗
║  離線版就緒！                                        ║
╠══════════════════════════════════════════════════════╣
║  啟動本地伺服器（仍需 http://，不能直接雙擊）：      ║
║                                                      ║
║    cd "{target_dir.resolve()}"
║    python -m http.server 3000                        ║
║                                                      ║
║  瀏覽器：http://localhost:3000                       ║
║                                                      ║
║  ⚠️  注意：Docsify 需要 HTTP 伺服器（不能 file://）  ║
║  但 JS/CSS/圖示已全部本地化，無需連網。              ║
╚══════════════════════════════════════════════════════╝
""")
    return True


def verify_offline(target_dir: Path):
    """驗證 index.html 是否完全無 CDN 參照"""
    html = (target_dir / 'index.html').read_text(encoding='utf-8')
    cdns = ['cdn.jsdelivr.net', 'fonts.googleapis.com', 'unpkg.com']
    found = [c for c in cdns if c in html]
    if found:
        print(f'⚠️  仍有外部連結：{found}')
    else:
        print('✅ index.html 完全無外部 CDN 參照')

    assets_dir = target_dir / '_assets'
    for _, rel_path in ASSETS:
        f = target_dir / rel_path
        status = f'✅ {f.stat().st_size/1024:.1f} KB' if f.exists() else '❌ 不存在'
        print(f'  {f.name:<35} {status}')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--test',   action='store_true', help='轉換 docsify_test/')
    parser.add_argument('--full',   action='store_true', help='轉換 sat_profiles/')
    parser.add_argument('--verify', action='store_true', help='僅驗證離線化狀態')
    args = parser.parse_args()

    if args.test:
        target = Path('docsify_test')
    elif args.full:
        target = Path('sat_profiles')
    else:
        parser.print_help()
        print('\n提示：先用 --test 轉換小批量版本測試，確認後再 --full')
        return

    if args.verify:
        verify_offline(target)
    else:
        ok = convert_offline(target)
        if ok:
            print('\n🔍 驗證離線化結果：')
            verify_offline(target)


if __name__ == '__main__':
    main()
