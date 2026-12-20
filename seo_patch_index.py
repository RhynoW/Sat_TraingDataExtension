#!/usr/bin/env python3
"""
seo_patch_index.py — Docker 建置時改寫 Streamlit 內建 index.html 的 SEO 標頭。

Streamlit 的頁面內容靠 JS + WebSocket 載入，爬蟲讀到的只有 static/index.html：
預設 <title>Streamlit</title>、lang="en"、沒有 meta description。
本腳本在 pip install 之後執行一次，寫入：
  - lang、<title>、meta description / keywords、Open Graph、Twitter card
  - JSON-LD（schema.org WebApplication）
  - <noscript> 與 #root 內的靜態介紹文字（React 掛載時 #root 內容會被 App 取代，
    使用者看到的仍是 App 本身；爬蟲與停用 JS 的讀者則讀得到這段文字）
可重複執行（以 SEO-PATCHED 標記判斷是否已改過）。
"""
from __future__ import annotations

import html
import json
import re
from pathlib import Path

import streamlit

SPACE_URL = "https://huggingface.co/spaces/RhynoWu/maneuver-detection-i18n"
OG_IMAGE = ("https://cdn-thumbnails.huggingface.co/social-thumbnails/"
            "spaces/RhynoWu/maneuver-detection-i18n.png")
GITHUB_URL = "https://github.com/RhynoW/Sat_TraingDataExtension"

TITLE = "衛星軌道機動偵測儀表板｜Satellite Maneuver Detection & SSA StoryMap"
DESC = ("以公開 TLE 偵測衛星軌道機動：半長軸跳變、CUSUM／BOCPD 統計偵測、"
        "NRLMSIS 大氣阻力殘差與機器學習融合，另有 40 多個太空態勢感知案例。"
        "Detect satellite orbital maneuvers from public TLE data with "
        "statistical, physics and ML methods, plus 40+ SSA case studies.")
KEYWORDS = ("衛星軌道機動, 機動偵測, 太空態勢感知, TLE, 兩行軌道根數, Starlink, 遙感衛星, "
            "台灣, satellite maneuver detection, orbital maneuver, space situational awareness, "
            "space domain awareness, SSA, SDA, TLE, Starlink, Yaogan, conjunction analysis")

BODY_ZH = [
    ("功能", [
        "以 NORAD 編號或名稱查詢衛星，檢視半長軸、傾角、離心率、RAAN 時序與差值",
        "P1–P6 高度自適應機動偵測策略，CUSUM、BOCPD、SSA 統計偵測",
        "NRLMSIS 大氣阻力殘差物理閘門與機器學習機動機率",
        "艦隊級統計與 bootstrap 95% 信賴區間，可匯出 PDF 報告",
        "中文、日文、英文三語介面",
    ]),
    ("StoryMap 太空態勢感知案例（節錄）", [
        "遙感五十號與遙感四十九號：142° 逆行偵察星座每天經過台灣上空的頻率",
        "實驗三十二號、試驗三十三號、PRC TEST SPACECRAFT 4 等中國試驗衛星",
        "COSMOS 2612 俄羅斯軍事衛星接近事件",
        "Starlink 主動下令約 1,000 顆衛星降軌",
        "東方紅五號與 DFH-X、星眼太空感知星座",
        "VCM 與 TLE 在碰撞評估上的差異、真實人工迴避機動",
    ]),
]
BODY_EN = ("Satellite Maneuver Detection Dashboard: an open research tool that "
           "detects orbital maneuvers of LEO, MEO and GEO satellites from public "
           "TLE (two-line element) data, combining semi-major-axis jump rules, "
           "CUSUM/BOCPD change-point statistics, NRLMSIS drag residuals and "
           "machine learning. Includes 40+ space situational awareness case "
           "studies such as the Yaogan-50 retrograde constellation over Taiwan, "
           "Starlink fleet-wide orbit lowering and COSMOS 2612 proximity operations.")

MARK = "<!-- SEO-PATCHED -->"

# Google Search Console 驗證檔（網址前置字元資源 https://rhynowu-maneuver-detection-i18n.hf.space/）
GSC_VERIFY_FILES = {
    "google0c97d983b6e0d700.html": "google-site-verification: google0c97d983b6e0d700.html",
}

# sitemap.xml／robots.txt：Streamlit 對不存在的路徑一律回 index.html，
# GSC 會報「Sitemap 是 HTML」，故建置時寫成 static/ 內的實體檔。
# 只列首頁：?mode=storymap&case=… 等深連結回傳的 HTML 與首頁相同，列出只會被判為重複內容。
APP_URL = "https://rhynowu-maneuver-detection-i18n.hf.space/"
SITEMAP_XML = (
    '<?xml version="1.0" encoding="UTF-8"?>\n'
    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
    f"  <url><loc>{APP_URL}</loc><changefreq>weekly</changefreq></url>\n"
    "</urlset>\n"
)
ROBOTS_TXT = f"User-agent: *\nAllow: /\n\nSitemap: {APP_URL}sitemap.xml\n"
GSC_VERIFY_FILES.update({"sitemap.xml": SITEMAP_XML, "robots.txt": ROBOTS_TXT})


def _static_block() -> str:
    e = html.escape
    parts = [f'<main style="font-family:sans-serif;max-width:860px;margin:2rem auto;'
             f'padding:0 1rem;line-height:1.6">',
             f"<h1>{e(TITLE)}</h1>", f"<p>{e(DESC)}</p>"]
    for head, items in BODY_ZH:
        parts.append(f"<h2>{e(head)}</h2><ul>")
        parts += [f"<li>{e(x)}</li>" for x in items]
        parts.append("</ul>")
    parts.append(f'<p lang="en">{e(BODY_EN)}</p>')
    parts.append(f'<p><a href="{SPACE_URL}">Hugging Face Space</a> ・ '
                 f'<a href="{GITHUB_URL}">GitHub</a></p></main>')
    return "".join(parts)


def _head_block() -> str:
    e = lambda s: html.escape(s, quote=True)  # noqa: E731
    ld = {
        "@context": "https://schema.org",
        "@type": "WebApplication",
        "name": TITLE,
        "description": DESC,
        "url": SPACE_URL,
        "applicationCategory": "ScientificApplication",
        "operatingSystem": "Web",
        "inLanguage": ["zh-Hant", "ja", "en"],
        "license": "https://creativecommons.org/licenses/by/4.0/",
        "isAccessibleForFree": True,
        "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
    }
    return "\n".join([
        MARK,
        f'<meta name="description" content="{e(DESC)}" />',
        f'<meta name="keywords" content="{e(KEYWORDS)}" />',
        '<meta name="robots" content="index, follow" />',
        '<meta property="og:type" content="website" />',
        f'<meta property="og:title" content="{e(TITLE)}" />',
        f'<meta property="og:description" content="{e(DESC)}" />',
        f'<meta property="og:url" content="{SPACE_URL}" />',
        f'<meta property="og:image" content="{OG_IMAGE}" />',
        '<meta property="og:locale" content="zh_TW" />',
        '<meta property="og:locale:alternate" content="en_US" />',
        '<meta property="og:locale:alternate" content="ja_JP" />',
        '<meta name="twitter:card" content="summary_large_image" />',
        f'<meta name="twitter:title" content="{e(TITLE)}" />',
        f'<meta name="twitter:description" content="{e(DESC)}" />',
        f'<meta name="twitter:image" content="{OG_IMAGE}" />',
        '<script type="application/ld+json">'
        + json.dumps(ld, ensure_ascii=False) + "</script>",
    ])


def patch(text: str) -> str:
    if MARK in text:
        return text
    text, n1 = re.subn(r'<html lang="[^"]*">', '<html lang="zh-Hant">', text, count=1)
    text, n2 = re.subn(r"<title>.*?</title>",
                       f"<title>{html.escape(TITLE)}</title>\n" + _head_block(),
                       text, count=1, flags=re.S)
    block = _static_block()
    text, n3 = re.subn(r"<noscript>.*?</noscript>", f"<noscript>{block}</noscript>",
                       text, count=1, flags=re.S)
    text, n4 = re.subn(r'<div id="root">\s*</div>', f'<div id="root">{block}</div>',
                       text, count=1)
    if not (n1 and n2 and n3 and n4):
        raise SystemExit(f"index.html 結構不符，未改寫（lang={n1} title={n2} "
                         f"noscript={n3} root={n4}）")
    return text


def main() -> None:
    p = Path(streamlit.__file__).parent / "static" / "index.html"
    src = p.read_text(encoding="utf-8")
    out = patch(src)
    if out != src:
        p.write_text(out, encoding="utf-8")
        print(f"SEO patched: {p}")
    else:
        print(f"already patched: {p}")
    # Google Search Console 擁有權驗證檔（HTML 檔方式）。Streamlit 會原樣送出
    # static/ 內實際存在的檔案，故放這裡即可在站台根目錄取得；驗證後也不可移除。
    for name, body in GSC_VERIFY_FILES.items():
        (p.parent / name).write_text(body, encoding="utf-8")
        print(f"static file: {name}")


if __name__ == "__main__":
    main()
