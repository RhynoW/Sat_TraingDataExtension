"""StoryMap 案例 44：從地面入侵 Starlink——使用者終端的區域網路攻擊鏈（Rust 原生案例）。

事件內容來自研究者（Gerfalk）、40C3 議程、TU Wien 新聞稿與媒體報導，出處寫在頁面的參考資料；
只有 Starlink 衛星數由本腳本從本地資料庫 space_db.duckdb（tle_raw）計算，重跑即更新：
    py -3.13 scripts/storymap_export/make_case44_starlink_terminal.py
輸出 config/maneuver/storymap/44_{zh,ja,en}.json.zst，並在 index.json 加入／更新案例 44。
"""
from __future__ import annotations

import json
from pathlib import Path

import duckdb
import zstandard

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "config" / "maneuver" / "storymap"
DB = ROOT.parent / "space_db.duckdb"
CASE = 44
M0 = "2026-05-01"          # 本地資料庫從 2026-04 起；第一個月不完整，不畫


def analyse() -> dict:
    c = duckdb.connect(str(DB), read_only=True)
    now30 = c.execute("""select count(distinct norad_id) from tle_raw where name ilike '%STARLINK%'
                         and tle_epoch > now() - interval 30 day and tle_epoch <= now()""").fetchone()[0]
    end = c.execute("select max(tle_epoch) from tle_raw where name ilike '%STARLINK%' and tle_epoch <= now()").fetchone()[0]
    mon = c.execute(f"""select strftime(date_trunc('month', tle_epoch), '%Y-%m') m, count(distinct norad_id) from tle_raw
                        where name ilike '%STARLINK%' and tle_epoch >= '{M0}'
                          and tle_epoch < date_trunc('month', now()::timestamp) group by 1 order by 1""").fetchall()
    c.close()
    return dict(n=int(now30), end=end.strftime("%Y-%m-%d"), mon=mon)


# ── 文字 ──────────────────────────────────────────────────────────────
REFS = [  # (zh, ja, en, url)
    ("研究者 Gerfalk 的漏洞簡報，2026-12-27", "研究者 Gerfalk による脆弱性の概要、2026-12-27", "Gerfalk (the researchers), vulnerability brief, 2026-12-27",
     "https://gerfalk.com/briefs/hacking-the-starlink-user-terminal/"),
    ("Gerfalk 的研究論文摘要，2026-12", "Gerfalk の研究論文要旨、2026-12", "Gerfalk, research paper abstract, December 2026",
     "https://gerfalk.com/research/security-analysis-of-the-starlink-user-terminal/"),
    ("40C3 議程〈A SpaceX Odyssey: Hacking the Starlink User Terminal〉，2026-12-27", "40C3 プログラム「A SpaceX Odyssey: Hacking the Starlink User Terminal」2026-12-27",
     "40C3 programme, \"A SpaceX Odyssey: Hacking the Starlink User Terminal\", 2026-12-27",
     "https://events.ccc.de/congress/2026/hub/en/event/40c3-3336-a-spacex-odyssey-hacking-the-starlink-user-terminal/"),
    ("TU Wien 新聞稿（德文），2026-12-27", "ウィーン工科大学のプレスリリース（ドイツ語）、2026-12-27", "TU Wien press release (German), 2026-12-27",
     "https://www.tuwien.at/tu-wien/aktuelles/news/news/starlink-gehackt-studierende-der-tu-wien-uebernehmen-die-volle-kontrolle-ueber-die-satellitenantenne"),
    ("heise online（德文），2026-12-28", "heise online（ドイツ語）、2026-12-28", "heise online (German), 2026-12-28",
     "https://www.heise.de/news/40C3-Erfolgreicher-Root-Zugriff-auf-Starlink-Nutzerterminal-demonstriert-11572662.html"),
    ("futurezone（德文，獎金金額與研究緣起），2026-12-27", "futurezone（ドイツ語、報奨金の額と研究の経緯）、2026-12-27", "futurezone (German; bounty amount and origin of the research), 2026-12-27",
     "https://futurezone.at/amp/digital-life/starlink-hack-tu-wien-2026-georg-felber-johannes-berndorfer-40c3/403215255"),
    ("Threadlinqs 威脅情資整理（sxtftpd 的用途、轉述 The Register 的 Wi-Fi 條件），2026-12-28", "Threadlinqs の脅威情報まとめ（sxtftpd の用途、The Register の Wi-Fi 条件の紹介）、2026-12-28",
     "Threadlinqs threat-intelligence entry (purpose of sxtftpd; relays The Register on Wi-Fi), 2026-12-28",
     "https://intel.threadlinqs.com/threat/TL-2026-9119"),
    ("Pasquale Pillitteri 的整理報導（通報日、韌體取出時間），2026-12-29", "Pasquale Pillitteri によるまとめ記事（報告日、ファームウェア抽出の時期）、2026-12-29",
     "Pasquale Pillitteri, summary article (report date; when the firmware was extracted), 2026-12-29",
     "https://pasqualepillitteri.it/en/news/49624/two-students-hacked-starlink-flaw-fixed"),
    ("NVD，CVE-2025-40364", "NVD、CVE-2025-40364", "NVD, CVE-2025-40364", "https://nvd.nist.gov/vuln/detail/CVE-2025-40364"),
]

T = {
    "title": {"zh": "案例四十四：從地面入侵 Starlink——只靠區域網路，就拿下使用者終端",
              "ja": "事例四十四：地上から Starlink に侵入——ローカルネットワークだけでユーザー端末を掌握",
              "en": "Case 44: Breaking into Starlink from the Ground — Taking Over a User Terminal from the Local Network"},
    "subtitle": {"zh": "維也納工業大學（TU Wien）兩位學生於 2026-12-27 在漢堡 40C3 展示：只要能連上終端所在的區域網路，不必拆機，就能取得 Starlink 使用者終端的完整控制權。漏洞在 2026 年 3 月通報，SpaceX 當天修補。",
                 "ja": "ウィーン工科大学（TU Wien）の学生 2 人が 2026-12-27、ハンブルクの 40C3 で、端末のローカルネットワークに接続できれば、分解せずに Starlink ユーザー端末を完全に制御できることを示した。脆弱性は 2026 年 3 月に報告され、SpaceX は当日に修正した。",
                 "en": "At 40C3 in Hamburg on 2026-12-27, two TU Wien students showed that access to a Starlink user terminal's local network is enough to take full control of it, without opening the device. They reported the flaw in March 2026 and SpaceX fixed it the same day."},
    "lead": {"zh": "**先講結論**：被拿下的是地面上的終端，不是衛星。攻擊者必須先能直接連到終端的網路，所以這不是從網際網路直接入侵。研究者沒有宣稱能進一步控制衛星或影響其他用戶，漏洞也已在公開前修補。這個案例要說的是：衛星網路的安全，從地面的終端開始。",
             "ja": "**結論から**：掌握されたのは地上の端末であり、衛星ではない。攻撃者はまず端末のネットワークに直接接続できる必要があり、インターネットから直接侵入するものではない。研究者は衛星の制御や他の利用者への影響を主張しておらず、脆弱性は公表前に修正済みである。この事例が示すのは、衛星ネットワークの安全は地上の端末から始まるということだ。",
             "en": "**Bottom line**: what was taken over is the terminal on the ground, not a satellite. The attacker must first be able to reach the terminal's network directly, so this is not a break-in from the open internet. The researchers did not claim control of satellites or any effect on other customers, and the flaw was fixed before it was made public. The lesson: the security of a satellite network starts with the terminal on the ground."},
    "h_chain": {"zh": "攻擊鏈：兩個漏洞接在一起", "ja": "攻撃チェーン：2 つの脆弱性の組み合わせ", "en": "The attack chain: two flaws joined together"},
    "chain_cols": {"zh": ["階段", "用到什麼", "結果"], "ja": ["段階", "使うもの", "結果"], "en": ["Stage", "What is used", "Result"]},
    "chain": {"zh": [["前提", "直接連上終端的網路：接乙太網路線，或透過設為旁路模式（bypass mode）的隨附路由器", "能與終端上的服務通訊"],
                     ["第一步", "CVE-2026-90478：SpaceX 自家檔案傳輸服務 sxtftpd 的堆疊溢位；該服務用來把韌體更新送給進階電源供應單元", "遠端執行程式碼，但仍被關在 AppArmor 沙箱內"],
                     ["第二步", "CVE-2025-40364：已公開的 Linux 核心 io_uring 漏洞，由研究者改造", "逃出沙箱，取得不受限的 root 權限"]],
              "ja": [["前提", "端末のネットワークに直接接続：イーサネットケーブル、またはバイパスモードにした付属ルーター経由", "端末上のサービスと通信できる"],
                     ["第 1 段階", "CVE-2026-90478：SpaceX 独自のファイル転送サービス sxtftpd のスタックオーバーフロー。高機能電源ユニットへのファームウェア更新の配信に使われる", "リモートでコードを実行できるが、まだ AppArmor のサンドボックス内"],
                     ["第 2 段階", "CVE-2025-40364：公開済みの Linux カーネル io_uring の脆弱性を研究者が応用", "サンドボックスを抜け出し、制限のない root 権限を取得"]],
              "en": [["Precondition", "A direct connection to the terminal's network: an Ethernet cable, or the supplied router set to bypass mode", "Can talk to services on the terminal"],
                     ["Step 1", "CVE-2026-90478: a stack overflow in sxtftpd, SpaceX's own file-transfer service, which delivers firmware updates to the advanced power supply unit", "Remote code execution, still confined by the AppArmor sandbox"],
                     ["Step 2", "CVE-2025-40364: an already public Linux kernel io_uring flaw, adapted by the researchers", "Escape from the sandbox and unrestricted root access"]]},
    "chain_md": {"zh": "- **新的利用技術**：研究者針對終端所用 musl C 函式庫的 mallocng 記憶體配置器，開發了新的利用技術，並繞過位址隨機化（ASLR）。\n- **漏洞種類**：研究者特別說明，第一個漏洞是「堆疊溢位」（stack overflow），不是常見的「堆疊緩衝區溢位」（stack buffer overflow）。有些報導把兩者混用。\n- **驗證範圍**：在三台裝置、兩代系統晶片（研究者稱 Catson 與 Catapult）上驗證成功。\n- **「首個」的說法**：研究者的原文是「就我們所知」，這是針對 Starlink 使用者終端的第一個遠端完整攻擊鏈。",
                 "ja": "- **新しい攻撃技術**：研究者は、端末が使う musl C ライブラリのメモリアロケーター mallocng に対する新しい攻撃技術を開発し、アドレス空間のランダム化（ASLR）も回避した。\n- **脆弱性の種類**：研究者は、最初の脆弱性は「スタックオーバーフロー」であり、よくある「スタックバッファオーバーフロー」ではないと明記している。両者を混同した報道もある。\n- **検証範囲**：3 台の機器、2 世代のシステムチップ（研究者の呼び名は Catson と Catapult）で成功を確認した。\n- **「初」という表現**：研究者の原文は「我々の知る限り」、Starlink ユーザー端末に対する初のリモート・フルチェーン攻撃、である。",
                 "en": "- **New exploitation techniques**: the researchers developed new techniques against mallocng, the memory allocator of the musl C library used on the terminal, and defeated address randomization (ASLR).\n- **Type of flaw**: they stress that the first flaw is a stack overflow, not the more familiar stack buffer overflow. Some reports mix the two up.\n- **Where it was verified**: on three devices spanning two generations of system-on-chip, which they call Catson and Catapult.\n- **The \"first\" claim**: in their words, \"to our knowledge\" this is the first remote full-chain exploit against the Starlink user terminal."},
    "h_limit": {"zh": "「遠端」是什麼意思？", "ja": "「リモート」とはどういう意味か", "en": "What does \"remote\" mean here?"},
    "limit": {"zh": "這裡的「遠端」指不必碰觸或拆開終端，不是指可以從世界任何地方發動。\n\n- **需要**：能直接連到終端的網路。研究者列出的條件是乙太網路，或旁路模式的隨附路由器。\n- **只連上 Wi-Fi 不夠**：這是 The Register 的說法，本頁經 Threadlinqs 的整理轉述，未讀到原文。\n- **和先前攻擊的差別**：2022 年比利時魯汶大學（KU Leuven）的 Lennert Wouters 用電壓突波攻擊（voltage glitching）攻破終端，必須拆開機器、在電路板上動手。這次不必。\n- **沒有展示的事**：研究者沒有宣稱能從終端進入衛星或其他用戶的連線。本頁查到的資料也沒有提到有人在現實中利用這個漏洞。",
              "ja": "ここでの「リモート」は、端末に触れたり分解したりする必要がないという意味で、世界のどこからでも攻撃できるという意味ではない。\n\n- **必要なもの**：端末のネットワークへの直接接続。研究者が挙げる条件は、イーサネット、またはバイパスモードの付属ルーターである。\n- **Wi-Fi に接続するだけでは不十分**：The Register の説明を Threadlinqs のまとめから紹介したもので、原文は確認できていない。\n- **従来の攻撃との違い**：2022 年、ベルギーのルーヴェン大学（KU Leuven）の Lennert Wouters は電圧グリッチ攻撃で端末を破ったが、分解して基板に手を加える必要があった。今回は不要である。\n- **示されていないこと**：研究者は、端末から衛星や他の利用者の通信に入れるとは主張していない。本ページで確認した資料にも、実際に悪用されたという記述はない。",
              "en": "\"Remote\" here means the attacker does not have to touch or open the terminal. It does not mean the attack works from anywhere in the world.\n\n- **What is needed**: a direct connection to the terminal's network. The researchers list Ethernet, or the supplied router in bypass mode.\n- **Wi-Fi access alone is not enough**: this is The Register's account, relayed here through the Threadlinqs entry; we could not read the original.\n- **How earlier attacks differ**: in 2022 Lennert Wouters of KU Leuven broke into a terminal with voltage glitching, which meant opening it and working on the circuit board. That is not needed this time.\n- **What was not shown**: the researchers did not claim they could reach satellites or other customers' connections from the terminal. None of the sources we checked reports real-world abuse of the flaw."},
    "h_tl": {"zh": "從發現到公開", "ja": "発見から公表まで", "en": "From discovery to disclosure"},
    "tl_cols": {"zh": ["時間", "事件"], "ja": ["時期", "出来事"], "en": ["When", "What happened"]},
    "tl": {"zh": [["2022-08", "Wouters 在 Black Hat USA 發表需要拆機的終端攻擊"],
                  ["2025-04", "Linux 核心漏洞 CVE-2025-40364 公開"],
                  ["2025-11", "兩人從終端取出韌體。起點是 Felber 為一項與歐洲太空總署（ESA）合作的教學專案設計衛星駭客題目；之後他找 Berndorfer 一起，在奧地利買了兩台二手天線拆解研究"],
                  ["2026-03", "兩人向 SpaceX 通報（一篇報導寫 3 月 1 日）；SpaceX 當天修補。研究者表示韌體 2026.02.25（3 月 1 日）已修補"],
                  ["2026-08 底", "兩人受邀到西雅圖附近的雷德蒙德（Redmond），向 Starlink 工程師簡報"],
                  ["2026-12-27", "在漢堡 40C3 公開發表"]],
           "ja": [["2022-08", "Wouters が Black Hat USA で、分解を要する端末攻撃を発表"],
                  ["2025-04", "Linux カーネルの脆弱性 CVE-2025-40364 が公開"],
                  ["2025-11", "2 人が端末からファームウェアを取り出す。きっかけは、Felber が欧州宇宙機関（ESA）との教育プロジェクトで衛星ハッキングの課題を作ったこと。その後 Berndorfer を誘い、オーストリアで中古アンテナを 2 台買って分解した"],
                  ["2026-03", "2 人が SpaceX に報告（3 月 1 日とする記事もある）。SpaceX は当日に修正。研究者によればファームウェア 2026.02.25（3 月 1 日）は修正済み"],
                  ["2026-08 末", "シアトル近郊のレドモンドに招かれ、Starlink の技術者に説明"],
                  ["2026-12-27", "ハンブルクの 40C3 で公表"]],
           "en": [["2022-08", "Wouters presents a terminal attack at Black Hat USA that requires opening the device"],
                  ["2025-04", "Linux kernel flaw CVE-2025-40364 is published"],
                  ["2025-11", "The two extract the terminal's firmware. It began with satellite hacking exercises Felber designed for a teaching project with the European Space Agency (ESA); he then brought in Berndorfer, and they bought two used antennas in Austria and took them apart"],
                  ["2026-03", "The two report to SpaceX (one article says March 1); SpaceX fixes it the same day. The researchers list firmware 2026.02.25 (March 1) as patched"],
                  ["End of 2026-08", "They are invited to Redmond, near Seattle, to brief Starlink engineers"],
                  ["2026-12-27", "Public talk at 40C3 in Hamburg"]]},
    "h_resp": {"zh": "SpaceX 的回應", "ja": "SpaceX の対応", "en": "How SpaceX responded"},
    "resp": {"zh": "- **修補與加固**：除了修掉漏洞，研究者說 SpaceX 還加上 seccomp 沙箱、堆疊保護值（stack canary）、指標驗證（PAC），以及禁止記憶體同時可寫又可執行（MDWE）。\n- **獎金**：TU Wien 只說是「可觀的漏洞獎金」，沒有公布金額；Felber 向奧地利媒體 futurezone 證實是 10 萬美元。\n- **後續合作**：SpaceX 寄送開放研究權限的安全硬體。TU Wien 表示兩人現在和 Starlink 合作，讓裝置更安全。",
             "ja": "- **修正と強化**：研究者によると、SpaceX は脆弱性の修正に加え、seccomp サンドボックス、スタックカナリア、ポインター認証（PAC）、書き込みと実行を同時に許さないメモリ保護（MDWE）を導入した。\n- **報奨金**：ウィーン工科大学は「相当額の報奨金」とだけ述べ、金額は公表していないが、Felber はオーストリアのメディア futurezone に 10 万ドルだと認めた。\n- **その後の協力**：SpaceX は研究用アクセス権のあるセキュリティ機器を送った。大学によると、2 人は現在 Starlink と協力して機器の安全性向上に取り組んでいる。",
             "en": "- **Fix and hardening**: besides fixing the flaw, the researchers say SpaceX added seccomp sandboxes, stack canaries, pointer authentication (PAC) and a ban on memory that is both writable and executable (MDWE).\n- **Bounty**: TU Wien speaks only of a \"substantial\" bug bounty and gives no amount; Felber confirmed to the Austrian outlet futurezone that it was US$100,000.\n- **Working together since**: SpaceX sent them security hardware with research access. TU Wien says the two now work with Starlink on making the devices safer."},
    "h_why": {"zh": "為什麼一台終端值得注意", "ja": "なぜ 1 台の端末が重要なのか", "en": "Why one terminal matters"},
    "why": {"zh": "TU Wien 把終端形容為「通往整個衛星星座的入口」。截至 {end}，本地資料庫中最近 30 天有公開 TLE 的 Starlink 衛星有 **{n} 顆**。衛星在軌道上，一般人碰不到；終端卻放在屋頂、船上和車上，任何人都能買一台回家研究。\n\n- **對研究者**：取得 root 權限後，可以從內部觀察終端怎麼運作，為後續安全研究提供新的切入點。這不等於已經能攻擊星座。\n- **對使用者**：確認終端已更新到 2026.02.25 或更新的韌體，並管好誰能接上終端的網路，特別是使用旁路模式或直接接乙太網路時。\n- **對衛星營運者**：太空系統的防護要同時涵蓋衛星、地面站和使用者終端。這次第一步的入口，是一個替電源配件送韌體的小服務。",
            "ja": "ウィーン工科大学は端末を「衛星コンステレーション全体への入口」と表現している。{end} 時点で、ローカルデータベースで過去 30 日間に公開 TLE がある Starlink 衛星は **{n} 機**。軌道上の衛星に一般の人は触れられないが、端末は屋根や船、車に置かれ、誰でも購入して調べることができる。\n\n- **研究者にとって**：root 権限があれば端末の動作を内部から観察でき、今後の安全性研究の新しい足がかりになる。コンステレーションを攻撃できるようになったという意味ではない。\n- **利用者にとって**：端末のファームウェアが 2026.02.25 以降であることを確認し、端末のネットワークに誰が接続できるかを管理する。バイパスモードやイーサネット直結の場合は特に注意する。\n- **衛星運用者にとって**：宇宙システムの防護は、衛星、地上局、ユーザー端末のすべてを対象にする必要がある。今回の最初の入口は、電源の付属機器にファームウェアを送る小さなサービスだった。",
            "en": "TU Wien calls the terminal the access point to the entire satellite constellation. As of {end}, the local database holds **{n} Starlink satellites** with a public TLE in the last 30 days. Few people can touch a satellite in orbit, but terminals sit on roofs, boats and vehicles, and anyone can buy one to study.\n\n- **For researchers**: root access lets them watch how the terminal works from the inside, a new starting point for security research. It does not mean the constellation can now be attacked.\n- **For users**: check that the terminal runs firmware 2026.02.25 or later, and control who can connect to its network, especially in bypass mode or with direct Ethernet.\n- **For satellite operators**: protecting a space system means covering satellites, ground stations and user terminals alike. The way in here was a small service that sends firmware to a power accessory."},
    "fig": {"zh": "每月有公開 TLE 的 Starlink 衛星數（含升軌與離軌中的衛星）", "ja": "公開 TLE がある Starlink 衛星の月別機数（軌道上昇中・離脱中を含む）", "en": "Starlink satellites with a public TLE, by month (including those raising orbit or deorbiting)"},
    "figy": {"zh": "衛星數", "ja": "機数", "en": "Satellites"},
    "note": {"zh": "**這個案例和軌道資料的關係**：TLE 只描述衛星在哪裡，看不到網路攻擊。上圖只用來說明終端背後星座的規模，不是攻擊的證據。想看 Starlink 的軌道動作，請看[案例三十三](/maneuver/story?case=33&lang=zh)。",
             "ja": "**軌道データとの関係**：TLE が示すのは衛星の位置だけで、サイバー攻撃は見えない。上の図は端末の背後にあるコンステレーションの規模を示すもので、攻撃の証拠ではない。Starlink の軌道上の動きは[事例三十三](/maneuver/story?case=33&lang=ja)を参照。",
             "en": "**How this relates to orbital data**: TLEs only describe where satellites are; they cannot show a cyberattack. The chart above shows the size of the constellation behind the terminal and is not evidence of the attack. For Starlink's orbital moves, see [Case 33](/maneuver/story?case=33&lang=en)."},
    "h_ref": {"zh": "致敬與參考資料", "ja": "謝辞と参考資料", "en": "Credits and references"},
    "credit": {"zh": "研究者：維也納工業大學的 Georg Felber 與 Johannes Berndorfer，研究團隊為 Gerfalk。", "ja": "研究者：ウィーン工科大学の Georg Felber と Johannes Berndorfer、研究チーム Gerfalk。", "en": "Researchers: Georg Felber and Johannes Berndorfer of TU Wien, working as the team Gerfalk."},
    "src": {"zh": "事件內容整理自上列公開資料（查閱日 2027-01-01）；本頁不提供漏洞利用細節。Starlink 衛星數由 `scripts/storymap_export/make_case44_starlink_terminal.py` 從本地資料庫的公開 TLE 計算，資料至 {end}。",
            "ja": "出来事の内容は上記の公開資料による（2027-01-01 閲覧）。本ページは脆弱性の悪用方法の詳細を扱わない。Starlink の機数は `scripts/storymap_export/make_case44_starlink_terminal.py` がローカルデータベースの公開 TLE から計算（{end} まで）。",
            "en": "The account of the event is drawn from the public sources above (read on 2027-01-01); this page gives no exploitation details. Starlink counts are computed from public TLEs in the local database by `scripts/storymap_export/make_case44_starlink_terminal.py`, data to {end}."},
}
LANGS = ("zh", "ja", "en")


def build(lang: str, r: dict) -> dict:
    fm = {"n": f"{r['n']:,}", "end": r["end"]}
    s = lambda k: T[k][lang]
    head = lambda k: {"t": "header", "s": s(k), "html": False}
    md = lambda x: {"t": "markdown", "s": x, "html": False}
    table = lambda c, k: {"t": "table", "cols": s(c), "rows": s(k), "n_total": len(s(k)), "static": True}
    k = LANGS.index(lang)
    link = {"zh": "連結", "ja": "リンク", "en": "link"}[lang]
    sep = ": " if lang == "en" else "："
    refs = "\n".join(f"- {x[k]}{sep}[{link}]({x[3]})" for x in REFS)
    fig = {"data": [{"type": "bar", "x": [m for m, _ in r["mon"]], "y": [n for _, n in r["mon"]],
                     "text": [f"{n:,}" for _, n in r["mon"]], "textposition": "outside", "cliponaxis": False, "marker": {"color": "#58a6ff"}}],
           "layout": {"title": {"text": s("fig")}, "height": 360, "showlegend": False, "xaxis": {"type": "category"},
                      "yaxis": {"title": {"text": s("figy")}, "rangemode": "tozero"}}}
    nodes = [
        {"t": "title", "s": s("title"), "html": False},
        {"t": "subheader", "s": s("subtitle"), "html": False},
        {"t": "alert", "kind": "info", "s": s("lead")},
        head("h_chain"), table("chain_cols", "chain"), md(s("chain_md")),
        head("h_limit"), md(s("limit")),
        head("h_tl"), table("tl_cols", "tl"),
        head("h_resp"), md(s("resp")),
        head("h_why"), md(s("why").format(**fm)),
        {"t": "plotly", "fig": fig},
        {"t": "alert", "kind": "info", "s": s("note")},
        head("h_ref"), md(s("credit") + "\n\n" + refs),
        {"t": "caption", "s": s("src").format(**fm), "html": False},
    ]
    return {"case": CASE, "lang": lang, "exported": r["end"], "nodes": nodes}


def main():
    r = analyse()
    cctx = zstandard.ZstdCompressor(level=19)
    langs = {}
    for lang in LANGS:
        doc = build(lang, r)
        raw = json.dumps(doc, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        zst = cctx.compress(raw)
        (OUT / f"{CASE}_{lang}.json.zst").write_bytes(zst)
        cnt: dict = {}
        for n in doc["nodes"]:
            cnt[n["t"]] = cnt.get(n["t"], 0) + 1
        langs[lang] = {"status": "ok", "error": None, "raw": len(raw), "zst": len(zst), "downsampled_traces": 0, "nodes": cnt}
    ip = OUT / "index.json"
    idx = json.loads(ip.read_text(encoding="utf-8"))
    ent = {"case": CASE, "native": True, "title": T["title"], "subtitle": T["subtitle"], "langs": langs}
    idx["cases"] = [c for c in idx["cases"] if c.get("case") != CASE] + [ent]
    ip.write_text(json.dumps(idx, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"案例 {CASE}：Starlink 30 天內 {r['n']:,} 顆（至 {r['end']}）；每月 {r['mon']}；index.json 共 {len(idx['cases'])} 筆")


if __name__ == "__main__":
    main()
