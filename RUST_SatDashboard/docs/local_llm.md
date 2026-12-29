# 內建 RAG（本機 LLM，不聯網）

單機版工具頁的「⑧ SSA-RAG 知識問答」與「F 節自動解說」可以改由 SatDashboard 內建的 RAG 回答，不需要 Python SSA-RAG 服務。
公開網站模式一律封鎖這些端點。

## 架構

```
瀏覽器 ──► SatDashboard（Rust）
              ├─ 檢索：DB/rag_index.bin（段落＋bge-m3 向量，餘弦相似度）
              ├─ http://127.0.0.1:8082  llama-server --embedding（bge-m3）  ← 問題轉向量
              └─ http://127.0.0.1:8081  llama-server（Breeze2-3B）          ← 依參考資料作答
```

- 兩個 llama-server 只綁 127.0.0.1。
- SatDashboard 不內含 CUDA，GPU 推論交給 llama.cpp 官方建置。
- 頁面上 SSA-RAG 網址的填法：
  - 留空：自動判斷，有本機索引就用內建 RAG。
  - 填 `local`：強制使用內建 RAG。
  - 填 `http://127.0.0.1:8000`：改用 Python SSA-RAG。

## 硬體

| 項目 | 建議 |
|---|---|
| 顯示卡 | NVIDIA 6 GB 以上 |
| 記憶體 | 16 GB 以上（建議 32 GB） |
| 顯存估算 | Breeze2-3B Q8_0＋8K 上下文約 4.8–5.2 GB；bge-m3 Q8_0 約 0.7 GB |

如果兩者合計放不下 GPU，有兩種做法：

- 把向量模型那一行的 `-ngl` 改成 0，向量改在 CPU 上算。
- 把生成模型的上下文改為 `-c 4096`，約可省 0.5 GB。

## 下載（一次，之後不需要網路）

| 檔案 | 來源 | SHA-256 |
|---|---|---|
| llama.cpp（Windows x64 CUDA 12.4） | GitHub ggml-org/llama.cpp Releases：`llama-bXXXX-bin-win-cuda-12.4-x64.zip`＋`cudart-llama-bin-win-cuda-12.4-x64.zip`（解壓到同一資料夾） | — |
| Llama-Breeze2-3B-Instruct-Text.Q8_0.gguf（3.84 GB） | Hugging Face `mradermacher/Llama-Breeze2-3B-Instruct-Text-GGUF` | d0ca62383b851a1bf18ad2bb76ea3ecf74e2d0ee31e85f8dc1f525a2d8e0d7cb |
| bge-m3-q8_0.gguf（635 MB） | Hugging Face `ggml-org/bge-m3-Q8_0-GGUF` | aa473d51f451a22f0fcf39ba3330c14bed38a385712b1113440f69df4047a173 |
| 知識庫索引 rag_index.bin（約 14 MB，專書段落） | Hugging Face dataset `RhynoWu/Rust_SatDashboard` 的 `rag/rag_index.bin`（v0.6.1 起；發布：`publish_hf.py --rag-index DB\rag_index.bin`）；放到 `DB\rag_index.bin` 即可略過下方建索引步驟 | — |

- **Breeze2 版本**：官方最新版仍是 2025-03-02 的 `MediaTek-Research/Llama-Breeze2-3B-Instruct`（v0_1）。官方權重是含視覺模組的多模態格式，llama.cpp 不能直接使用，所以採用第三方抽出的純文字 GGUF。
- **授權**：Breeze2 為 Llama 3.2 Community License，對外發布須標示「Built with Llama」；bge-m3 為 MIT。

## 啟動

1. 啟動 llama-server，以下兩種方式擇一：
   - **手動**：編輯 `scripts\start_local_llm.bat` 開頭的三個路徑後執行。
   - **由 SatDashboard 自動帶起**：設定下列環境變數後再啟動 SatDashboard。結束時（Ctrl+C）會一併關閉自己啟動的 llama-server。

     ```
     set SATDASH_LLAMA_SERVER=C:\llama.cpp\llama-server.exe
     set SATDASH_LLM_MODEL=C:\models\Llama-Breeze2-3B-Instruct-Text.Q8_0.gguf
     set SATDASH_EMBED_MODEL=C:\models\bge-m3-q8_0.gguf
     ```

     可選設定：`SATDASH_LLM_NGL`（GPU 層數，預設 99）、`SATDASH_LLM_CTX`（預設 8192），以及改埠用的 `SATDASH_LLM_URL`、`SATDASH_EMBED_URL`。
2. 建知識庫索引（第一次，或文件更新後；需要向量服務在執行）：

   ```
   SatDashboard rag-index --src config\maneuver\book --topic book --out DB\rag_index.bin
   SatDashboard rag-index --src D:\SSA-RAG\docs --topic sda --append
   ```

   - 讀取 .md 與 .txt，依標題與段落切成約 450 字的段落。
   - 路徑含 `\en\` 或 `\ja\` 時標為英文或日文；也可以用 `--lang` 指定。
   - 「本章外部事件來源、參考文獻」這類段落不收入索引。
   - 索引預設找 `DB\rag_index.bin`；也可以用 `SATDASH_RAG_INDEX` 指定位置。
3. 確認狀態：瀏覽 `http://127.0.0.1:<埠>/api/maneuver/rag/health`，應回 `"engine":"local","ok":true`。

## 行為

- **⑧ 問答**：
  - 檢索前 5 段，相似度低於 0.40 的段落不採用；全部低於門檻時直接回「資料不足」，不呼叫模型。
  - 依提問語言回答，並優先使用同語言的段落。小模型拿中文資料回答英文問題時，容易忽略資料自己編。
  - 信心度依最高相似度判定：0.62 以上為 high，0.50 以上為 medium，其餘為 low。
- **F 節自動解說**（`mode=explain`）：把偵測結果的數據套進固定的三段範本（可直接觀察／待驗證解釋／建議複核）；背景知識只取 3 段，用來說明可能原因。
- **生成參數**：temperature 0.2、repeat_penalty 1.15、最多 600 token；輸出後會刪除重複的行。

評估結果見 `docs/eval/local_rag_breeze2_20261228.md`。
