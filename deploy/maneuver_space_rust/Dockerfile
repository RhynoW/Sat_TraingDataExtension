# HF Space RhynoWu/maneuver-detection-i18n：Rust 版 SatDashboard（公開網站模式），首頁導向 /maneuver。
# 原始碼：GitHub RhynoW/Sat_TraingDataExtension 的 RUST_SatDashboard/（RUST_REF 指定 commit；更新線上版時改這行）。
# 舊的 Python（Streamlit）映像檔見 Dockerfile.python：退回時把它改名回 Dockerfile（Python 程式檔仍在 Space 內）。
#
# 資料：機動偵測走 HF 遠端 Parquet（HF_DATASET_REPO，完整 TLE 歷史；Space 變數已設定）；
# 另下載 slim DB 供其他頁面與遠端失敗時退回。DuckDB 連結官方預編 libduckdb 1.5.6（HF 建置上限 30 分鐘）。
FROM rust:1-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends g++ make pkg-config curl unzip git ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN mkdir -p /opt/duckdb && cd /opt/duckdb \
    && curl -fL --retry 3 -o l.zip https://github.com/duckdb/duckdb/releases/download/v1.5.6/libduckdb-linux-amd64.zip \
    && unzip -q l.zip && rm l.zip
ARG RUST_REPO=https://github.com/RhynoW/Sat_TraingDataExtension.git
ARG RUST_REF=f43cb0ad158be8aa25b3ffbf45196e6208c86b65
WORKDIR /repo
RUN git init -q . && git remote add origin "$RUST_REPO" \
    && git sparse-checkout init --cone && git sparse-checkout set RUST_SatDashboard \
    && git fetch -q --depth 1 --filter=blob:none origin "$RUST_REF" && git checkout -q FETCH_HEAD \
    && git log -1 --format='Rust 原始碼 %H %s'
WORKDIR /repo/RUST_SatDashboard
ENV DUCKDB_LIB_DIR=/opt/duckdb DUCKDB_INCLUDE_DIR=/opt/duckdb LD_LIBRARY_PATH=/opt/duckdb \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
RUN sed -i 's/duckdb = { version = "=1.10506.1", features = \["bundled"\] }/duckdb = { version = "=1.10506.1" }/' Cargo.toml \
    && grep -q '^duckdb = { version = "=1.10506.1" }' Cargo.toml \
    && cargo build --release && cp target/release/SatDashboard /SatDashboard

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
RUN useradd -m -u 1000 user
COPY --from=build /opt/duckdb/libduckdb.so /usr/local/lib/libduckdb.so
RUN ldconfig
COPY --from=build --chown=user /SatDashboard /home/user/SatDashboard
USER user
WORKDIR /home/user
ENV HOME=/home/user SATDASH_DATA=/home/user/data SATDASH_PUBLIC=1 HOST=0.0.0.0 PORT=7860 \
    SATDASH_HOME=/maneuver \
    HF_DATASET_REPO=RhynoWu/starlink-maneuver-db \
    SATDASH_ALLOWED_HOSTS=rhynowu-maneuver-detection-i18n.hf.space \
    SATDASH_FRAME_ANCESTORS=https://huggingface.co \
    DB_URL=https://huggingface.co/datasets/RhynoWu/satdashboard-db/resolve/main/space_db_slim.duckdb
EXPOSE 7860
CMD ["sh", "-c", "mkdir -p data/DB && echo \"下載資料庫 $DB_URL\" && curl -fsSL --retry 5 -o data/DB/space_db_slim.duckdb.part \"$DB_URL\" && mv data/DB/space_db_slim.duckdb.part data/DB/space_db_slim.duckdb; exec /home/user/SatDashboard"]
