"""v1.4 第 20 章單章 PDF：自全書排版版 v1.4 取頁，不重新排版；頁界依章首標記判定（見 ../_book_pages.py）。

v1.4 新增第 20 章，原第 20、21 章順延為第 21、22 章（結語）；送審版 v1.3 的 social/ch20、ch21 不受影響。
用法（repo 根目錄）：python docs/book/social/ch20_v1.4/_build_ch20_pdf.py
"""
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
OUT = Path(__file__).resolve().parent
sys.path.insert(0, str(OUT.parent))
from _book_pages import BOOK_PDF_V14, build_single  # noqa: E402

build_single(20, "第 20 章　Starlink 主動下令約 1,000 顆衛星受控離軌，對台灣的啟示",
             OUT / "第20章_Starlink主動下令約1000顆衛星受控離軌對台灣的啟示_單章.pdf", book=BOOK_PDF_V14, epi=22)
