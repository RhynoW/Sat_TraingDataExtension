# 第 20 章　Starlink 主動下令約 1,000 顆衛星受控離軌，對台灣的啟示

## 章前導讀

2026 年 12 月初，Starlink 在 X 上發布一則艦隊安全更新：它提高安全標準，要求每一顆衛星都必須與地面保持持續聯繫；做不到的衛星，約 1,000 顆，將受控離軌。Starlink 表示，這些衛星在下降過程中仍會主動避撞，再入地點規劃在遠離有人島嶼的公海上空。它沒有公布時間表，也沒有說明受影響的是哪些型號。¹

六、七天前，美國 FCC 剛有條件核准 SpaceX 部署最多 100 萬顆 Starmind 軌道資料中心衛星，同時暫緩 SpaceX 以「非大氣再入」方式處置衛星的豁免請求。²兩件事時間相近，網路上很快出現各種解讀：回應 FCC、建立法規護城河、替下一代衛星騰出位置。這些說法有的合理，但目前都沒有證據支持。

對台灣而言，這件事真正值得注意的不是「燒掉多少顆」，而是另一件事：大型低軌星座的營運商，已經把持續遙測、主動避撞、可控再入與安全協調變成自己的營運標準。台灣在 2026 年 7 月修法，為外資低軌衛星營運商打開大門；同一時間，台灣自主的通訊衛星仍是零。³⁴當通訊韌性要靠別人的星座，我們該要求什麼、驗證什麼、自己掌握什麼？

本章以 Case 33 整理事件本身，區分已報導的事實與推論，再把問題帶回台灣：法規框架、海纜風險、自主衛星的規模缺口，以及本書的方法能在哪個環節提供協助。

## 學習目標

- 能說明 Starlink 這次受控離軌的已知事實，並與推論分開。
- 理解「與地面持續聯繫」為什麼是碎片安全問題，而不只是營運問題。
- 以 Case 33 練習把外部報導、主管機關文件與本專案判讀分層標示。
- 理解台灣《電信管理法》修正對外資低軌衛星營運商的放寬與附帶條件。
- 理解海纜中斷與戰時通訊風險下，國際低軌服務與自主衛星各自的角色。
- 能說明公開 TLE 監測在審查外國星座營運行為時，能做什麼、不能做什麼。

## 事件：約 1,000 顆衛星的受控離軌

依 The Register 轉述的 Starlink 貼文，這次更新有四個重點：¹

| 項目 | 已知內容 | 未公布 |
|---|---|---|
| 規模 | 約 1,000 顆（未給精確數字）。 | 受影響的型號與軌道殼層。 |
| 原因 | 安全標準提高，要求所有衛星與地面持續聯繫。 | 不符合標準的具體原因。 |
| 下降方式 | 下降時持續主動避撞，再入落在遠離有人島嶼的公海上空。 | 每顆衛星的降軌速率。 |
| 時程 | 分批進行。 | 完成時間表。 |

The Register 說，目前在軌運作衛星約 17,000 顆，其中略多於 11,000 顆屬於 Starlink；Spaceflight Now 引述 Jonathan McDowell 的統計，Starlink 在軌將近 11,200 顆。¹²以此換算，約 1,000 顆大約是 Starlink 在軌數量的 9%。

這不是「一個下午燒掉 1,000 顆」。受控離軌的每顆衛星都要先以推進器降低軌道，再由大氣阻力完成再入；整個過程會延續數週到數月。Starlink 表示所有衛星都設計為再入時完全燒毀；報導也提到，研究人員關切衛星燒毀時留在高層大氣中的污染物。¹

這次更新是 SpaceX 自己的決定。報導沒有提到任何主管機關的要求，Starlink 的說法也只談安全標準。

## 時間線：FCC 核准與離軌宣布

| 日期 | 事件 | 出處 |
|---|---|---|
| 2026-01-30 | SpaceX 向 FCC 申請最多 100 萬顆 Starmind 衛星。 | Spaceflight Now² |
| 2026-07-21 | 立法院三讀通過《電信管理法》修正，衛星營運商經主管機關核准，可豁免外資持股與董事長國籍限制。 | Lee and Li、Taipei Times³⁵ |
| 2026-11-25 | FCC 有條件核准 Starmind：殼層每層 50 km、高度 500–1,002 km，傾角 30° 與太陽同步；2033-11-25 首顆、2038-11-25 部署 50%、2040-11-25 全數部署。 | Spaceflight Now² |
| 2026-11-25 | 同一命令暫緩 SpaceX 以非大氣再入方式（例如日心軌道）處置衛星的豁免請求；部署任何不以大氣再入處置的 Starmind 衛星前，須先申請修改授權。 | Spaceflight Now² |
| 2026-12-01／02 | Starlink 宣布約 1,000 顆衛星受控離軌。 | The Register¹ |

FCC 暫緩替代處置方式的理由，是 SpaceX 提供的資訊不足以判斷是否合規；Spaceflight Now 指出，這會影響在 600 km 以上運作的衛星。²「600 km 以上」是該報導的說明，本書未查核 FCC 命令原文。

## 主案例：Case 33

### 案例定位

Case 33 處理的問題是：一則營運商的自我宣布、一份主管機關的命令，加上一堆網路解讀，怎麼整理成可以被引用的事實？⁶本書把說法分成三類：已報導的事實、合理推論、不正確的說法。

### 事實與推論

| 說法 | 狀態 | 依據 |
|---|---|---|
| 約 1,000 顆因無法持續與地面聯繫而離軌。 | 已報導（他方口徑）。 | Starlink 貼文，經 The Register 轉述。 |
| 下降時持續避撞、再入落在公海。 | 已報導（他方口徑）。 | 同上。 |
| FCC 暫緩 600 km 以上的替代處置方式。 | 已報導（他方口徑）。 | Spaceflight Now 引 FCC 命令。 |
| 離軌是對 FCC 的回應。 | 未證實。 | 沒有官方說法，只有時間相近。 |
| 建立「法規護城河」。 | 推論。 | 市場評論的解讀，無直接證據。 |
| 為下一代衛星騰出軌道與頻率。 | 推論。 | 受影響型號未公布，無法驗證。 |
| 一個下午燒毀 1,000 顆。 | 不正確。 | 分批進行，未公布時間表。 |

這張表的用意，和第 19 章處理 Case 31 時把外部報導與本專案判讀分開相同：可以被引用的只有第一類；第二類可以討論，但必須標明是推論。

### 背景：Starship 量產與下一代 Starlink

「為下一代衛星騰位」之所以有人提出，是因為 SpaceX 正在擴大 Starship 的產能；依圖 20-1 所引的貼文，生產中的 Starship 多數用於部署下一代 Starlink V3 衛星。

![圖 20-1](../v1.4/img/ch20_starfactory.jpg)

圖 20-1　Starbase 的 Starfactory 內部，多艘 Starship 上面級與鼻錐同時組裝。依 X 帳號 XFreeze 的貼文，廠內每 2 週完成 1 艘 Starship 上面級、每 4 週完成 1 枚 Super Heavy 助推器，生產中的載具多數用於部署 Starlink V3 衛星，目標是 2027 年起約每週發射一次；這些數字為該貼文所述，本書未查證。來源：XFreeze（2026），X 貼文 https://x.com/XFreeze/status/2123815607993073888 ；原始拍攝者未標示。

![圖 20-2](../v1.4/img/ch20_starlink_v3_scale.jpg)

圖 20-2　下一代 Starlink 衛星與人的尺寸比較示意，圖中標示太陽能板展開全長 33 公尺。圖片取自 Mobile01 討論串，原始出處推論為 SpaceX 發布的示意圖，本書未查證；圖中衛星型號亦未經確認。來源：Mobile01（2026），https://www.mobile01.com/topicdetail.php?f=780&t=7264008 。

Starmind 衛星本身也比 Starlink 大得多。以下三張圖同樣取自 Mobile01 討論串的附圖，圖上的數據本書都未查證；GeekWire 報導，Starmind AI1 是第一顆這類衛星，運算酬載與 Nvidia 合作設計。

![圖 20-3](../v1.4/img/ch20_spacex_ai1.jpg)

圖 20-3　SpaceX 第一代 AI 衛星 AI1 說明圖：翼展 70 公尺、展開高度 20 公尺；運算酬載峰值 150 kW、平均 120 kW；110 平方公尺可展開液冷散熱器；150 kW 太陽能陣列。圖下方有 SpaceX 標誌，右下角另有 AI 影像工具常見的星形標記，可能經生成或編修。來源：Mobile01（2026）附圖，原始出處未查證。

![圖 20-4](../v1.4/img/ch20_ai_vs_starlink_scale.jpg)

圖 20-4　AI 衛星與 Starlink V3、V2、V1.5 的尺寸比較，標示 AI 衛星全長 70 公尺（229 英尺）。圖右上有 SpaceX 標誌。來源：Mobile01（2026）附圖，原始出處未查證。

![圖 20-5](../v1.4/img/ch20_starmind_infographic.jpg)

圖 20-5　Starmind 星座說明圖，標示規劃 1,000,000 顆以上，規格與圖 20-3 相同。右下角有 AI 影像工具常見的星形標記，可能是生成的示意圖，不一定是 SpaceX 官方發布。來源：Mobile01（2026）附圖，原始出處未查證。

產能擴大與受控離軌同時發生，讓「騰位」的解讀看起來合理；但受影響的型號未公布，兩者之間沒有可以引用的連結。這仍是推論。

### 為什麼「持續聯繫」是碎片安全問題

衛星失聯以後，既不能執行避撞，也不能在任務結束時主動離軌。就碰撞風險而言，它和一顆失效衛星沒有差別。巨型星座的長期風險，主要來自這些無法控制的物體：運作中的衛星可以彼此協調、互相閃避，失效的不行。

本專案的 Sat_Dashboard 線上版有一個「百萬顆衛星：長期風險與管控」模擬器，以平均場模型比較不同管控情境。⁷依模型的簡單算術：100 萬顆、壽命 5 年，每年約 20 萬顆退役；離軌成功率 90% 時，每年留下 2 萬顆失效衛星；99% 時 2,000 顆；99.9% 時 200 顆。可靠度每多一個 9，留在軌道上的失效衛星就少一個數量級。這是供政策討論的量級估計，不是預測。

從這個角度看，把失聯風險高的衛星提早降下來，等於直接減少未來的失效衛星。這和 Starlink 的說法方向一致；但這是本書的判讀，不是 Starlink 的說明。

### 在公開 TLE 上會看到什麼

以下是本書依過去 Starlink 離軌行為所做的推論，尚待之後的 TLE 驗證：

- **主動降軌**：半長軸持續下降，下降速率明顯快於同高度的自然衰減。第 5 章的阻力判讀與第 8 章的規則層可能把它判成機動。
- **批次特徵**：若同一軌道面多顆衛星同時開始降軌，會出現第 13 章所說的群體同步訊號。
- **訓練標籤**：受控離軌是真實的主動機動，但不是在軌維持。用來當機動標籤時應另外標記，以免混入站位保持的類別。
- **編目變化**：數週到數月內，這些衛星會陸續再入並從在軌目錄移除。第 12 章的再入守門會在這個階段發揮作用。

### 國安意涵

這次事件展示的是營運能力：一家公司可以自訂安全標準、找出不合格的衛星，並分批受控降下。對依賴外國星座的國家而言，這是好消息，也是提醒。好消息是，大型營運商有能力主動管理艦隊；提醒是，這些標準由營運商自己決定，使用者看到的只是結果。

## 對台灣的啟示

### 法規：開放不等於放手

2026 年 7 月 21 日，立法院通過《電信管理法》修正。依 Lee and Li 的整理，修正後的第 36 條與第 95 條讓低軌衛星等衛星營運商，經主管機關國家通訊傳播委員會（NCC）核准，可以不受董事長國籍與外資持股上限的限制；NCC 審查時要考量國家安全、網路安全、資源分配、整體規劃與產業發展。³附帶決議把「衛星地面接收站與資料設置於我國境內」列為必要條件，並要求在資安、資料治理、通訊監察與災害防救上協調配合。³⁵

這是一套安全框架，不是單純的市場開放。數位發展部長林宜敬則表示，Starlink 並沒有積極爭取台灣市場。⁵報導對修法前外資持股上限的數字說法不一（直接持股 40% 或 49%），本書不引用具體數字。

### 海纜與戰時通訊

海纜是台灣對外通訊的主幹，也一再受損。依鏡新聞〈軍傳媒〉的整理：2023 年 2 月，馬祖兩條海纜被懸掛中國大陸旗幟的船隻扯斷，約 1.4 萬名居民網路緩慢超過 50 天；2025 年 2 月，宏泰輪弄斷澎湖海纜，船長於同年 6 月被判刑 3 年。⁴該文也指出，若中共封鎖或進犯，台灣的對外連線很可能同時被切斷。⁴

在這樣的條件下，低軌衛星是重要的備援；但備援的前提是戰時仍然可用。烏克蘭的經驗常被引用：Starlink 終端在烏克蘭的指揮通訊中扮演關鍵角色，但該文也提到，2022 年 9 月馬斯克曾關閉克里米亞一帶的 Starlink 服務。⁴服務的開關掌握在營運商手中，這一點不會因為修法而改變。

### 自主衛星：從零到一百五十

國家太空中心的 B5G 低軌通訊衛星計畫，首期規劃 6 顆，首顆預計 2026 至 2027 年發射。⁴太空中心主任吳宗信坦言，要達到基本的通訊韌性，台灣大約需要 150 顆低軌衛星，但目前自主通訊衛星是零。⁴

目前的替代做法是多元合作：中華電信已與 OneWeb（低軌）、SES（中軌）及 Astranis（小型地球同步衛星）簽約，數位發展部也在各地布建約 700 個衛星接收站作為熱點。⁴Taipei Times 的社論主張，台灣長期最安全的選擇，可能是發展國內掌控的低軌衛星系統，包括戰時能限制軍事存取的能力。⁸

### 本書建議的行動重點

以下是本書依本章事件與上述資料提出的建議，不是政府政策：

| 面向 | 建議 | 本書方法可以協助的地方 |
|---|---|---|
| 營運審查 | 把持續遙測、異常處置、避撞協調與受控離軌，納入外國低軌服務的營運與資安審查條件。 | 以公開 TLE 獨立監看星座的降軌、批次機動與再入，交叉比對營運商的宣布。 |
| 自主能力 | 加速自主低軌通訊衛星、地面站、終端與頻譜規劃，避免戰時服務中斷或存取受限。 | 自主衛星上線後，以同一套偵測流程監看其軌道健康。 |
| 多元備援 | 與多家國際星座互通，不把通訊韌性押注在單一供應商。 | 比較不同星座的營運行為與資料品質，作為採購與審查參考。 |
| 演訓與許可 | 把衛星資安、資料落地、災防與關鍵基礎設施備援，寫入營運許可與演訓機制。 | 提供事件時間線與證據鏈格式，供演訓與事後檢討使用。 |

公開 TLE 能看到的是軌道行為：誰在降軌、何時開始、是否成批。它看不到衛星是否失聯、遙測是否正常，也無法判斷營運商的動機。這條界線與第 19 章相同：偵測到偏離常態，不等於確認原因。

一句話總結：台灣要回答的不是「能不能用 Starlink」，而是能否在平時整合國際低軌資源，戰時仍保有可控制、可驗證、可持續的通訊韌性。

## 次要交叉引用

- **Case 6 → 第 13 章**：一次調整一整批衛星的群體訊號。
- **Case 5 → 第 5 章**：主動機動與大氣阻力自然衰減的分辨。
- **Case 31 → 第 19 章**：外部報導與本專案判讀分開標示。

其餘相關案例見附錄〈案例地圖〉。

## 本章檢核清單

- [ ] 能說明 Starlink 這次受控離軌的已知事實，以及哪些資訊沒有公布。
- [ ] 能區分已報導的事實、合理推論與不正確的說法，並說明「回應 FCC」為什麼目前只是推論。
- [ ] 能說明衛星失聯為什麼等同失效衛星，以及離軌成功率對長期碎片風險的影響。
- [ ] 能說明《電信管理法》修正的放寬內容與附帶條件，以及它為什麼是安全框架而不是單純開放。
- [ ] 能說明國際低軌服務作為備援的價值與限制，以及自主衛星的規模缺口。
- [ ] 能說明公開 TLE 監測能看到星座的軌道行為，但不能判斷衛星是否失聯或營運商的動機。

## 本章外部事件來源

以下資料依撰寫時（2026-12-03）查閱的公開資料整理。Starlink 原始貼文（X）、PCMag 報導與 FCC 公告頁本書無法直接讀取，列為延伸閱讀，不引用其內容。

- Boyle, A. (2026, November 25). FCC clears SpaceX's plan for up to a million Starmind data-center satellites. *GeekWire*. https://www.geekwire.com/2026/fcc-clears-spacex-million-satellites-starmind-data-center/ （存取日期 2026-11-29；本章用於：Starmind 核准背景、AI1 為第一顆 Starmind 衛星）
- Federal Communications Commission. (2026, November 25). *FCC authorizes 1 million satellites for data centers in space* [延伸閱讀，未引用]. https://www.fcc.gov/document/fcc-authorizes-1-million-satellites-data-centers-space-0
- PCMag. (2026, December). *Another mass burn: Starlink to deorbit about 1,000 satellites* [延伸閱讀，未引用]. https://www.pcmag.com/news/another-mass-burn-starlink-to-deorbit-about-1000-satellites
- Mobile01. (2026). [Discussion thread with SpaceX satellite illustrations]. https://www.mobile01.com/topicdetail.php?f=780&t=7264008 （存取日期 2026-12-03；本章用於：圖 20-2～20-5；頁面本書無法直接讀取，圖片原始出處未查證）
- Spaceflight Now. (2026, November 26). *FCC green lights SpaceX's plan to launch 1 million Starmind data center satellites*. https://spaceflightnow.com/2026/11/26/fcc-green-lights-spacexs-plan-to-launch-1-million-starmind-data-center-satellites/ （存取日期 2026-12-03；本章用於：申請日期、殼層與里程碑、暫緩替代處置方式、Starlink 在軌數量）
- Starlink. (2026, December). [Post on X announcing controlled deorbit of about 1,000 satellites] [延伸閱讀，經 The Register 轉述]. https://x.com/Starlink/status/2127899959060222013
- Taipei Times. (2026, May 3). EDITORIAL: Sovereign satellites key to resilience. *Taipei Times*. https://www.taipeitimes.com/News/editorials/archives/2026/05/03/2003856650 （存取日期 2026-12-03；本章用於：自主低軌衛星系統的主張）
- Taipei Times. (2026, July 21). Bill passed easing Starlink entry to Taiwan. *Taipei Times*. https://www.taipeitimes.com/News/taiwan/archives/2026/07/21/2003861128 （存取日期 2026-12-03；本章用於：《電信管理法》三讀、附帶決議、數位部長發言）
- The Register. (2026, December 2). Starlink raises the safety bar, sending 1,000 satellites back to Earth. *The Register*. https://www.theregister.com/offbeat/2026/12/02/starlink-raises-the-safety-bar-sending-1000-satellites-back-to-earth/5314032 （存取日期 2026-12-03；本章用於：受控離軌的規模、原因、下降方式、在軌數量）
- Tseng, K.-Y., & Chien, V. (2026, August 28). Key amendments to Taiwan's telecommunications and broadcasting laws in 2026 and their practical implications. *Lee and Li*. https://www.leeandli.com/EN/Newsletters/7688.htm （存取日期 2026-12-03；本章用於：《電信管理法》第 36、95 條修正與 NCC 審查要素）
- XFreeze. (2026). [Post on X about Starship production inside Starfactory]. https://x.com/XFreeze/status/2123815607993073888 （存取日期 2026-12-03；本章用於：圖 20-1 與 Starship 產能數字；貼文內容由作者提供，本書未查證）
- 鏡新聞（2026 年 11 月 27 日）。「軍傳媒」海纜易斷、衛星不足、Starlink 不能用。*鏡新聞*。https://www.mnews.tw/story/20261127mil001 （存取日期 2026-12-03；本章用於：海纜受損事件、B5G 衛星計畫、吳宗信發言、中華電信合作、烏克蘭經驗）

## 資料來源

1. The Register（2026 年 12 月 2 日）。Starlink raises the safety bar, sending 1,000 satellites back to Earth。
2. Spaceflight Now（2026 年 11 月 26 日）。FCC green lights SpaceX's plan to launch 1 million Starmind data center satellites；引用 FCC 命令 DA-26-1273A1。
3. Tseng, K.-Y., & Chien, V.（2026 年 8 月 28 日）。Key amendments to Taiwan's telecommunications and broadcasting laws in 2026。Lee and Li。
4. 鏡新聞〈軍傳媒〉（2026 年 11 月 27 日）。海纜易斷、衛星不足、Starlink 不能用。
5. Taipei Times（2026 年 7 月 21 日）。Bill passed easing Starlink entry to Taiwan。
6. 本專案（2026）。*研究案例集*，Case 33。未出版內部資料。
7. 本專案（2026）。*Sat_Dashboard 線上版：百萬顆衛星長期風險與管控*。https://rhynowu-atrdc-satdashboard-i18n.hf.space/game
8. Taipei Times（2026 年 5 月 3 日）。EDITORIAL: Sovereign satellites key to resilience。
