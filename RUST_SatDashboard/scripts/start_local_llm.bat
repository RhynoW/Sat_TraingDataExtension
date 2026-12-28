@echo off
rem 啟動 SatDashboard 內建 RAG 用的兩個 llama-server（只綁 127.0.0.1，不聯網）
rem   8081：Breeze2-3B 生成模型　　8082：bge-m3 向量模型
rem 先把下面三個路徑改成實際位置；說明見 docs\local_llm.md
rem 也可不用本檔：設定環境變數 SATDASH_LLAMA_SERVER／SATDASH_LLM_MODEL／SATDASH_EMBED_MODEL，SatDashboard 啟動時會自動帶起

set LLAMA_DIR=C:\llama.cpp
set LLM_MODEL=C:\models\Llama-Breeze2-3B-Instruct-Text.Q8_0.gguf
set EMBED_MODEL=C:\models\bge-m3-q8_0.gguf

rem GPU 層數：99＝全部放 GPU（6 GB 顯卡可放下 3B Q8_0＋8K 上下文）；沒有 NVIDIA 顯卡改成 0
set NGL=99

start "Breeze2 8081" "%LLAMA_DIR%\llama-server.exe" -m "%LLM_MODEL%" --host 127.0.0.1 --port 8081 -c 8192 -ngl %NGL% --jinja
start "bge-m3 8082" "%LLAMA_DIR%\llama-server.exe" -m "%EMBED_MODEL%" --host 127.0.0.1 --port 8082 --embedding -c 8192 -b 8192 -ub 8192 -ngl %NGL%

echo 已啟動。確認：瀏覽 http://127.0.0.1:8081/health 與 http://127.0.0.1:8082/health 皆回 {"status":"ok"}
