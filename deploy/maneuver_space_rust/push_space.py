"""把 Rust 版 Dockerfile／README 推到 HF Space RhynoWu/maneuver-detection-i18n，等到 RUNNING 再驗證。

用法：
  py -3.13 deploy/maneuver_space_rust/push_space.py            # 部署 Rust 版
  py -3.13 deploy/maneuver_space_rust/push_space.py --rollback # 用 Dockerfile.python 回復 Streamlit 版

只上傳 Dockerfile、Dockerfile.python、README.md，不刪 Space 內的 Python 檔，回復時只要換回 Dockerfile。
"""
import argparse, sys, time, urllib.request
from pathlib import Path
from huggingface_hub import HfApi, CommitOperationAdd

REPO = "RhynoWu/maneuver-detection-i18n"
HOST = "https://rhynowu-maneuver-detection-i18n.hf.space"
HERE = Path(__file__).resolve().parent


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rollback", action="store_true")
    ap.add_argument("--timeout", type=int, default=3600)
    a = ap.parse_args()
    api = HfApi()
    docker = HERE / ("Dockerfile.python" if a.rollback else "Dockerfile")
    ops = [CommitOperationAdd("Dockerfile", str(docker))]
    if not a.rollback:
        ops += [CommitOperationAdd("Dockerfile.python", str(HERE / "Dockerfile.python")),
                CommitOperationAdd("README.md", str(HERE / "README.md"))]
    msg = "Rollback to Streamlit build" if a.rollback else "Switch to Rust build (RUST_SatDashboard)"
    info = api.create_commit(REPO, ops, commit_message=msg, repo_type="space")
    sha = info.oid
    print("commit", sha)
    t0 = time.time()
    while time.time() - t0 < a.timeout:
        rt = api.get_space_runtime(REPO)
        raw = rt.raw or {}
        cur = raw.get("sha")
        print(f"{int(time.time()-t0):5d}s stage={rt.stage} sha={str(cur)[:10]}", flush=True)
        if rt.stage in ("BUILD_ERROR", "RUNTIME_ERROR", "CONFIG_ERROR"):
            sys.exit(f"失敗：{rt.stage}")
        if rt.stage == "RUNNING" and cur == sha:
            break
        time.sleep(30)
    else:
        sys.exit("逾時")
    paths = ["/"] if a.rollback else ["/maneuver", "/maneuver/story", "/maneuver/book", "/sitemap.xml"]
    for p in paths:
        try:
            with urllib.request.urlopen(HOST + p, timeout=60) as r:
                print(p, r.status, len(r.read()))
        except Exception as e:
            print(p, "ERROR", e)


if __name__ == "__main__":
    main()
