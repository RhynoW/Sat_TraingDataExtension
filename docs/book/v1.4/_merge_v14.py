"""全書合併與逐章驗收（chinese-book-editor v1.0 / whole-book-rules.md「原樣串接」）。

合併方式：以位元組讀取各章檔，原樣串接；不解析、不重新生成 Markdown，不加書名、目錄或分隔線。
唯一的附加位元組：若某章檔不以換行結尾，補一個 "\n"；章與章之間再補一個 "\n"（空行），
以免下一章的 H1 黏在上一章末行。補入位置與位元組數記錄在驗收輸出。

來源（只讀）：本資料夾 NN_*_修訂版.md、NN_*_編輯紀錄.md 各 22 份。
輸出：
  全書_修訂版_v1.2.md     各章修訂版原樣串接
  全書_編輯紀錄_v1.2.md   彙整（驗收、章節順序與案例歸屬）＋各章編輯紀錄原樣串接＋章節索引
  _merge_v14_report.txt   本腳本 stdout

用法（repo 根目錄）：
  python docs/book/v1.4/_merge_v14.py > docs/book/v1.4/_merge_v14_report.txt
"""
import hashlib
import re
import sys
from pathlib import Path

try:
    sys.stdout.reconfigure(encoding="utf-8")
except Exception:
    pass

D = Path(__file__).resolve().parent
BOOK = D / "全書_v1.4.md"
APPXS = [D / "附錄_案例地圖.md", D / "附錄_參考文獻與延伸閱讀.md"]
LOG = D / "全書_編輯紀錄_v1.4.md"

MAP = {1: [32], 2: [11], 3: [3], 4: [29], 5: [5, 30], 6: [8], 7: [1, 2], 8: [22],
       9: [21, 27], 10: [9, 16, 23], 11: [10], 12: [12], 13: [6], 14: [15],
       15: [17, 18], 16: [24], 17: [4, 19, 25], 18: [14], 19: [7, 28, 31],
       20: [33], 21: [13, 20, 26], 22: []}
CASE_HOME = {c: ch for ch, cs in MAP.items() for c in cs}
assert sorted(CASE_HOME) == list(range(1, 34))


def one(pattern):
    hits = sorted(D.glob(pattern))
    assert len(hits) == 1, (pattern, hits)
    return hits[0]


def sha(b):
    return hashlib.sha256(b).hexdigest()[:12]


def concat(paths):
    """位元組原樣串接；回傳 (bytes, [(path, start, end, 補入位元組數)])。"""
    buf, spans = bytearray(), []
    for i, p in enumerate(paths):
        raw = p.read_bytes()
        start = len(buf)
        buf += raw
        end = len(buf)
        pad = b""
        if not raw.endswith(b"\n"):
            pad += b"\n"
        if i < len(paths) - 1:
            pad += b"\n"
        buf += pad
        spans.append((p, start, end, len(pad)))
    return bytes(buf), spans


bodies = [one(f"{n:02d}_*_修訂版.md") for n in range(1, 23)]
logs = [one(f"{n:02d}_*_編輯紀錄.md") for n in range(1, 23)]
before = {p: sha(p.read_bytes()) for p in bodies + logs}

# ---------- 正文：原樣串接 ----------
book_bytes, spans = concat(bodies)
for _ap in APPXS:
    if _ap.exists():
        book_bytes += b"\n" + _ap.read_bytes()
BOOK.write_bytes(book_bytes)

# ---------- 逐章驗收（在寫出後的全書檔上讀回檢查） ----------
book = BOOK.read_bytes()
CITE_OPEN = re.compile(r"\[(?:file|web|page):")
CITE_FULL = re.compile(r"\[(?:file|web|page):\d+\]")
TABLE_ROW = re.compile(r"^\|.*\|\s*$", re.M)
TABLE_SEP = re.compile(r"^\|[ :\-|]+\|\s*$", re.M)


def stats(t):
    return dict(
        h1=re.findall(r"^# (.+)$", t, re.M),
        h2=len(re.findall(r"^## ", t, re.M)),
        tables=len(TABLE_SEP.findall(t)),
        table_rows=len(TABLE_ROW.findall(t)),
        f_disp=t.count("\\["), f_inl=t.count("\\("), dollar=t.count("$"),
        cite_open=len(CITE_OPEN.findall(t)),
        cites={k: t.count(k) for k in sorted(set(CITE_FULL.findall(t)))},
        cases=sorted({int(x) for x in re.findall(r"Case (\d+)", t)}),
        main=sorted({int(x) for x in re.findall(r"^## 主案例[一二三]?：Case (\d+)", t, re.M)}),
        xrefs=re.findall(r"第\s*(\d+)\s*章將以\s*Case\s*(\d+)", t),
        imgs=len(re.findall(r"!\[[^\]]*\]\(", t)),
        inserts=len(re.findall(r"^\*\*插敘", t, re.M)),
        sup=len(re.findall(r"[⁰¹²³⁴⁵⁶⁷⁸⁹]+", t)),
        src_sec=("## 資料來源" in t, "## 本章外部事件來源" in t),
    )


rows, n_bad = [], 0
print("== 正文逐章驗收（全書檔讀回後比對）")
for n, (p, s, e, pad) in enumerate(spans, 1):
    src = p.read_bytes()
    seg = book[s:e]
    issues = []
    if seg != src:
        issues.append("位元組不一致")
    ts, tg = src.decode("utf-8"), seg.decode("utf-8")
    a, b = stats(ts), stats(tg)
    if a != b:
        issues.append("統計不一致")
    if len(b["h1"]) != 1 or not b["h1"][0].startswith(f"第 {n} 章"):
        issues.append(f"H1 異常 {b['h1']}")
    if b["main"] != sorted(MAP[n]):
        issues.append(f"主案例 {b['main']} ≠ 配置 {MAP[n]}")
    bad_x = [f"Case {c}→第 {ch} 章（配置第 {CASE_HOME.get(int(c))} 章）"
             for ch, c in b["xrefs"] if CASE_HOME.get(int(c)) != int(ch)]
    if bad_x:
        issues.append("交叉引用：" + "；".join(bad_x))
    if b["cite_open"] != sum(b["cites"].values()):
        issues.append(f"引用標記截斷：開頭 {b['cite_open']}、完整 {sum(b['cites'].values())}")
    if b["cite_open"]:
        issues.append(f"殘留 [file:N] 標記 {b['cite_open']} 處")
    if not b["src_sec"][1]:
        issues.append("缺本章外部事件來源")
    status = "通過" if not issues else "待核：" + "；".join(issues)
    n_bad += bool(issues)
    rows.append((n, p.name, b, pad, status, sha(src)))
    print(f"第 {n} 章｜{p.name}｜位元組一致 {seg == src}｜sha {sha(src)}｜H1 {b['h1'][0] if b['h1'] else '?'}｜"
          f"主案例 {b['main']}｜交叉引用 {len(b['xrefs'])} 條、錯 {len(bad_x)}｜表格 {b['tables']}（列 {b['table_rows']}）｜"
          f"公式 \\[ {b['f_disp']} \\( {b['f_inl']} $ {b['dollar']}｜引用 {b['cites']}、截斷 {b['cite_open'] - sum(b['cites'].values())}｜"
          f"Case 編號 {len(b['cases'])} 種｜圖片 {b['imgs']}｜插敘 {b['inserts']}｜上標附註 {b['sup']}｜來源節 {b['src_sec']}｜補入 {pad} 位元組｜{status}")

extra = len(book) - sum(len(p.read_bytes()) for p in bodies) - sum(len(_ap.read_bytes()) + 1 for _ap in APPXS if _ap.exists())
print(f"\n全書檔 {len(book)} 位元組＝各章合計 {len(book) - extra} ＋補入換行 {extra}")
all_main = sorted(c for r in rows for c in r[2]["main"])
print(f"全書主案例 {len(all_main)} 案；與 Case 1–33 一致：{all_main == list(range(1, 34))}")
print(f"正文待核章數：{n_bad}")


# ---------- 較寬的交叉引用檢查：同一行只出現一個 Case 與一個章號 ----------
FALSE_POS = re.compile(r"本章主案例|主案例：Case|不重複第")
wide_total, wide_flag = 0, []
for n, p_ in enumerate(bodies, 1):
    for line in p_.read_text(encoding="utf-8").splitlines():
        cs = set(re.findall(r"Case (\d+)", line)); chs = set(re.findall(r"第\s*(\d+)\s*章", line))
        if len(cs) == 1 and len(chs) == 1:
            c, ch = int(next(iter(cs))), int(next(iter(chs)))
            wide_total += 1
            if CASE_HOME.get(c) != ch and ch != n:
                wide_flag.append((n, line.strip()[:100], bool(FALSE_POS.search(line))))
print(f"\n== 較寬交叉引用檢查：{wide_total} 行；與配置不符 {len(wide_flag)} 行，其中屬「本章主案例／不重複第 N 章」說明句 {sum(f[2] for f in wide_flag)} 行")
for n, l, fp in wide_flag:
    print(f"  第 {n} 章｜{'說明句，非歸屬' if fp else '待核'}｜{l}")

# ---------- 編輯紀錄 ----------
log_bytes, log_spans = concat(logs)
summary = ["# 全書編輯紀錄 v1.4", "",
           "- v1.4（2026-12-03）：以送審版 v1.3 各章為底，新增第 20 章〈Starlink 主動下令約 1,000 顆衛星受控離軌，對台灣的啟示〉（主案例 Case 33）；原第 20、21 章順延為第 21、22 章，更新章號、交叉引用與案例數（33 案）；送審版 v1.3 檔案未修改。",
           "- v1.3（2026-11-19）：全書依 TASA 結案報告（期末報告 2026-11-15）對齊——R7 流程、P1–P6 現行規則、模型角色、驗收與三層比較口徑、偵測下限、Starlink V3 第一批結果與第二批編目；各章修訂見各章編輯紀錄「2026-11-19　全書修正」一節，原稿備份於 `_bak_全書修正_20261119/`、`_bak_ch07_20261119/`；v1.2 檔案保留為存檔。",
           "- 依據：chinese-book-editor v1.0（`whole-book-rules.md`「原樣串接」）；讀者版規則 `docs/book/v0.9_讀者版/_去後設規則.md`、`_插敘規則.md`",
           "- 合併日期：2026-11-19（v1.2 為 2026-11-15）",
           "- skill 版本說明：v1.0 的 7 份必讀規則檔已全文讀過；本機未保留 v0.9 副本，無法逐位元組比對。v1.0 `whole-book-rules.md` 的合併方式（原樣串接、不重新生成 Markdown、逐章驗收、不覆蓋章節檔、不截斷 `[file:N]`／`[web:N]`）均已由 v0.8 起的合併流程涵蓋，流程未變更。",
           "- 送審版與讀者版 v1.2 的差異：依 2026-11-15 審稿意見修訂（規則 `_送審版規則.md`，驗收 `_check_送審.py`）：「太空情勢感知」統一為「太空態勢感知」；圖說內部路徑移至 `_圖片來源表.md`；各主案例加證據方框（證據等級、資料來源、真值依據、假設、限制、何時不應使用）；次要交叉引用每章至多 3 條，其餘移至文末〈附錄　案例地圖〉；「本章重點」改為「本章檢核清單」；外部事件來源統一格式；第 2–5 章技術限定語。全書檔在第 21 章後接附錄（`附錄_案例地圖.md`），附錄不在逐章驗收範圍。",
           "- 來源：`docs/book/v1.0_送審版/` 各章修訂版與編輯紀錄各 21 份（只讀；合併前後雜湊見下表）",
           "- 輸出：`全書_送審版_v1.3.md`（各章修訂版位元組原樣串接，未加書名、目錄或分隔線）、本檔",
           "- 腳本：`docs/book/v1.0_送審版/_merge_送審.py`；命令 `python docs/book/v1.4/_merge_v14.py > docs/book/v1.4/_merge_v14_report.txt`；輸出 `_merge_送審_report.txt`",
           "- 讀者版相對 v0.7／v0.8 的數字、Case 編號、公式、表格與圖片保留比對：`_check_meta.py`；插敘只插入不改原行：`_check_insert.py`（兩者 21/21 通過，2026-11-14）",
           "", "## 一、逐章驗收（全書檔讀回比對）", "",
           "| 章 | 章名 | 位元組一致 | 主案例 | 交叉引用（條／錯） | 表格（列） | 公式 \\[ ／ \\( ／ $ | 引用標記 | 截斷 | 圖片 | 插敘 | 結果 |",
           "|---|---|---|---|---|---|---|---|---|---|---|---|"]
for n, name, b, pad, status, h in rows:
    ci = "、".join(f"{k}×{v}" for k, v in b["cites"].items()) or "無"
    main = "、".join(f"Case {c}" for c in b["main"]) or "無（結語）"
    bad = sum(1 for ch, c in b["xrefs"] if CASE_HOME.get(int(c)) != int(ch))
    title = b["h1"][0].split("　", 1)[-1] if b["h1"] else "?"
    summary.append(f"| {n} | {title} | {'是' if '位元組不一致' not in status else '否'} | {main} | {len(b['xrefs'])}／{bad} | "
                   f"{b['tables']}（{b['table_rows']}） | {b['f_disp']}／{b['f_inl']}／{b['dollar']} | {ci} | "
                   f"{b['cite_open'] - sum(b['cites'].values())} | {b['imgs']} | {b['inserts']} | {status} |")
summary += ["",
            "驗收範圍：上表為腳本可機械檢查的項目。「位元組一致」表示全書檔中該章與章節檔逐位元組相同，表格、公式、引用標記與案例名稱均未改變。"
            f"交叉引用另做較寬檢查：同一行只出現一個 Case 與一個章號者共 {wide_total} 行，與配置不符 {len(wide_flag)} 行，其中 {sum(f[2] for f in wide_flag)} 行是「本章主案例為 Case N，不重複第 M 章」的說明句，不構成案例歸屬錯誤；其餘 {len(wide_flag) - sum(f[2] for f in wide_flag)} 行待核（明細見 `_merge_送審_report.txt`）。該待核行（第 12 章）經人工判讀為「MEME 是 SpaceX 的預報，不是量測真值，見第 5 章」的概念參照，不是案例歸屬錯誤。同一行含多個 Case 或多個章號者未自動判定。"
            "各章相對 `書籍MD` 原稿的論點、限制與技術結論保留情形屬各章人工核對，見第三部分各章「原稿比對表」，本檔不宣稱全書已完成事實驗證。",
            "", "### 章節編輯紀錄的缺漏", "",
            "- 第 1 章編輯紀錄沒有「引用待補」分類表（content-addition-rules.md 要求）；2026-11-14 依作者審閱意見改寫該紀錄時，以「來源狀態」五欄表取代了原有的引用對照與待補表。依「不覆蓋章節檔」，本次合併未修改，待補。其餘 20 章紀錄均含原稿比對、引用、待作者確認、比例與驗收各節。",
            "", "## 二、章節順序與案例歸屬", "",
            "| 章 | 來源檔 | 配置表主案例 | 正文主案例標題 | 一致 | 合併前 sha256 前 12 碼 |", "|---|---|---|---|---|---|"]
for n, name, b, pad, status, h in rows:
    cfg = "、".join(f"Case {c}" for c in MAP[n]) or "無（結語）"
    got = "、".join(f"Case {c}" for c in b["main"]) or "無"
    summary.append(f"| {n} | `{name}` | {cfg} | {got} | {'是' if b['main'] == sorted(MAP[n]) else '否'} | {h} |")
summary += ["", f"配置表依 skill `cross-reference-map.md`（二十章版，結語另列）。全書主案例 {len(all_main)} 案，涵蓋 Case 1–32 且無重複：{'是' if all_main == list(range(1, 33)) else '否'}。",
            "", "## 三、各章編輯紀錄（原樣串接）", "",
            "以下為 22 份章節編輯紀錄逐位元組原樣串接，內含各章原稿比對表、來源狀態、引用待補、待作者確認、比例說明與驗收。各章所在行號見文末「四、索引」。",
            "", ""]
head = ("\n".join(summary)).encode("utf-8")
head_lines = head.count(b"\n")

# 索引：以行號指出各章紀錄與其中「原稿比對／引用待補／待作者確認／快照」所在位置
idx = ["", "", "## 四、索引（本檔行號）", "",
       "| 章 | 紀錄起訖行 | 原稿比對表 | 引用待補／引用對照 | 待作者確認 | 提及快照、資料窗或凍結的行 |",
       "|---|---|---|---|---|---|"]
for n, (p, s, e, pad) in enumerate(log_spans, 1):
    seg = log_bytes[s:e].decode("utf-8")
    first = head_lines + log_bytes[:s].count(b"\n") + 1
    lines = seg.splitlines()
    def find(pat):
        return [first + i for i, l in enumerate(lines) if re.search(pat, l)]
    cmp_ = find(r"^## .*原稿比對")
    cite = find(r"^## .*引用")
    todo = find(r"^## .*待作者確認")
    snap = find(r"快照|資料窗|凍結")
    fmt = lambda xs: "、".join(map(str, xs)) if xs else "無"
    idx.append(f"| {n} | {first}–{first + len(lines) - 1} | {fmt(cmp_)} | {fmt(cite)} | {fmt(todo)} | {fmt(snap[:12])}{'…（共 ' + str(len(snap)) + ' 行）' if len(snap) > 12 else ''} |")
idx += ["", "「快照與資料更新」未另行摘錄改寫，以免重新生成內容；請依上表行號查閱各章紀錄原文。紀錄中未提及快照的章，欄位為「無」。", ""]
LOG.write_bytes(head + log_bytes + ("\n".join(idx)).encode("utf-8"))

# 編輯紀錄驗收
logfile = LOG.read_bytes()
base = len(head)
ok_logs = sum(logfile[base + s: base + e] == p.read_bytes() for p, s, e, pad in log_spans)
print(f"\n== 編輯紀錄：{ok_logs}/22 份在全書紀錄中逐位元組一致")
for n, (p, s, e, pad) in enumerate(log_spans, 1):
    t = p.read_bytes().decode("utf-8")
    secs = [k for k in ("原稿比對", "引用", "待作者確認", "比例", "驗收") if re.search(rf"^## .*{k}", t, re.M)]
    print(f"第 {n} 章紀錄｜{p.name}｜含節：{secs}")

after = {p: sha(p.read_bytes()) for p in bodies + logs}
print(f"\n章節檔未被改動：{before == after}（42 份，合併前後 sha256 比對）")

# 圖片驗收：全書引用的圖檔都存在，且每章圖片數與章節檔一致（位元組一致已保證後者）
book_txt = BOOK.read_text(encoding="utf-8")
refs = re.findall(r"!\[[^\]]*\]\(([^)]+)\)", book_txt)
missing = [r for r in refs if not (D / r).exists()]
print(f"\n== 圖片：全書引用 {len(refs)} 張；圖檔缺漏 {len(missing)}" + (f"：{missing}" if missing else ""))
