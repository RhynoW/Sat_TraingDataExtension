#!/usr/bin/env python3
"""機動偵測 Rust 改寫 P0：把 Python 端的樹模型匯出成 Rust 可讀的 JSON，並附推論驗證集。

用法（在 repo 根目錄，需 py -3.13：lightgbm、scikit-learn、joblib）：
    py -3.13 RUST_SatDashboard/scripts/maneuver_golden/export_models.py

輸出：RUST_SatDashboard/config/maneuver/models/<name>.json
  kind = "lightgbm"   ：booster.dump_model() 原樣保留（tree_info）＋特徵名＋門檻
  kind = "hist_gb"    ：sklearn HistGradientBoostingClassifier 各樹節點（value／feature_idx／num_threshold／
                        missing_go_to_left／left／right／is_leaf）＋baseline；機率＝expit(baseline＋Σ葉值)
  kind = "iforest"    ：sklearn IsolationForest 各樹（children／feature／threshold）＋每節點路徑長
                        （深度＋c(n_node_samples)，葉節點才用）＋每樹特徵子集；輸入須先轉 float32
每個模型附 verify：輸入矩陣（含 NaN）與 Python 推論結果，供 Rust 單元測試逐筆比對。
模型重新訓練後須重跑本腳本（見 docs/maneuver_port_plan.md）。
"""
from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import joblib
import numpy as np

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "RUST_SatDashboard" / "config" / "maneuver" / "models"
N_VERIFY = 400
RNG = np.random.default_rng(20261228)


def _verify_matrix(n_feat: int, scale: np.ndarray | None = None, nan_frac: float = 0.08) -> np.ndarray:
    """驗證輸入：各欄依尺度抽常態與指數分布混合，再隨機挖 NaN（測缺值分支）。"""
    s = np.ones(n_feat) if scale is None else np.where(np.isfinite(scale) & (scale > 0), scale, 1.0)
    X = np.where(RNG.random((N_VERIFY, n_feat)) < 0.5,
                 RNG.normal(0, 1, (N_VERIFY, n_feat)),
                 RNG.exponential(1.0, (N_VERIFY, n_feat))) * s
    X[RNG.random(X.shape) < nan_frac] = np.nan
    return X


def _thresholds_scale(trees: list[np.ndarray], n_feat: int) -> np.ndarray:
    """由樹的分裂門檻估各特徵尺度，讓驗證輸入落在會走到不同分支的範圍。"""
    sc = np.full(n_feat, np.nan)
    for f in range(n_feat):
        v = np.concatenate([t[t[:, 0] == f, 1] for t in trees if len(t)]) if trees else np.array([])
        v = v[np.isfinite(v)]
        if len(v):
            sc[f] = max(np.percentile(np.abs(v), 75), 1e-6)
    return sc


def _clean(x):
    """JSON 不接受 NaN／inf：NaN 轉成 None（Rust 端讀成 f64::NAN）；±inf 轉成 ±f64 最大值
    （HistGB 的 num_threshold 可能是 +inf＝有值全部往左，與最大值比較結果相同；不可與 NaN 混用）。"""
    if isinstance(x, float) and not math.isfinite(x):
        if math.isnan(x):
            return None
        return math.copysign(sys.float_info.max, x)
    if isinstance(x, list):
        return [_clean(v) for v in x]
    if isinstance(x, dict):
        return {k: _clean(v) for k, v in x.items()}
    return x


def export_lightgbm(name: str, mdir: Path) -> dict:
    model = joblib.load(mdir / "lgbm_maneuver_v1.pkl")
    feats = json.loads((mdir / "feature_names.json").read_text(encoding="utf-8"))
    thr = json.loads((mdir / "threshold.json").read_text(encoding="utf-8")).get("threshold", 0.5)
    dump = model.booster_.dump_model()
    pairs = []

    def walk(node, acc):
        if "split_feature" in node:
            acc.append((node["split_feature"], float(node["threshold"])))
            walk(node["left_child"], acc)
            walk(node["right_child"], acc)
    for t in dump["tree_info"]:
        walk(t["tree_structure"], pairs)
    X = _verify_matrix(len(feats), _thresholds_scale([np.array(pairs, float)], len(feats)))
    import pandas as pd
    proba = model.predict_proba(pd.DataFrame(X, columns=feats))[:, 1]
    return {"kind": "lightgbm", "name": name, "source": str(mdir.relative_to(ROOT)).replace("\\", "/"),
            "features": feats, "threshold": float(thr), "objective": dump.get("objective"),
            "tree_info": dump["tree_info"],
            "verify": {"X": X.tolist(), "proba": proba.tolist()}}


def export_hist_gb(name: str, path: Path) -> dict:
    d = _hist_gb_bundle(joblib.load(path))
    d.update({"kind": "hist_gb", "name": name, "source": str(path.relative_to(ROOT)).replace("\\", "/")})
    return d


def _hist_gb_bundle(bundle: dict) -> dict:
    """bundle["clf"] 為 HistGB；其餘鍵放 meta，值若又是含 clf 的 dict（如 fallback_no_bstar）則遞迴匯出。"""
    out = _hist_gb_core(bundle["clf"])
    meta = {}
    for k, v in bundle.items():
        if k == "clf":
            continue
        meta[k] = _hist_gb_bundle(v) if isinstance(v, dict) and "clf" in v else _plain(v)
    out["meta"] = meta
    return out


def _plain(v):
    if isinstance(v, dict):
        return {str(k): _plain(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [_plain(x) for x in v]
    if isinstance(v, np.generic):
        return v.item()
    if isinstance(v, np.ndarray):
        return v.tolist()
    return v


def _hist_gb_core(clf) -> dict:
    assert clf.n_trees_per_iteration_ == 1, "只支援二元分類"
    trees, split_pairs = [], []
    for (pred,) in clf._predictors:
        nd = pred.nodes
        assert not nd["is_categorical"].any(), "不支援類別特徵"
        trees.append({k: nd[k].tolist() for k in ("value", "feature_idx", "num_threshold",
                                                    "missing_go_to_left", "left", "right", "is_leaf")})
        inner = nd[~nd["is_leaf"].astype(bool)]
        split_pairs.append(np.column_stack([inner["feature_idx"], inner["num_threshold"]]))
    n_feat = int(clf.n_features_in_)
    X = _verify_matrix(n_feat, _thresholds_scale(split_pairs, n_feat))
    proba = clf.predict_proba(X)[:, 1]
    return {"n_features": n_feat, "baseline": float(np.ravel(clf._baseline_prediction)[0]),
            "trees": trees, "verify": {"X": X.tolist(), "proba": proba.tolist()}}


def _avg_path_length(n: np.ndarray) -> np.ndarray:
    """sklearn.ensemble._iforest._average_path_length 的同一公式。"""
    n = np.asarray(n, float)
    out = np.zeros_like(n)
    m2 = n == 2
    big = n > 2
    out[m2] = 1.0
    out[big] = 2.0 * (np.log(n[big] - 1.0) + np.euler_gamma) - 2.0 * (n[big] - 1.0) / n[big]
    return out


def export_iforest(name: str, path: Path) -> dict:
    bundle = joblib.load(path)
    iso = bundle["model"]
    trees, split_pairs = [], []
    for est, feats in zip(iso.estimators_, iso.estimators_features_):
        t = est.tree_
        # 每節點深度
        depth = np.zeros(t.node_count, int)
        for i in range(t.node_count):
            for c in (t.children_left[i], t.children_right[i]):
                if c != -1:
                    depth[c] = depth[i] + 1
        path_len = depth + _avg_path_length(t.n_node_samples)
        trees.append({"features": [int(f) for f in feats],
                      "left": t.children_left.tolist(), "right": t.children_right.tolist(),
                      "feature": t.feature.tolist(), "threshold": t.threshold.tolist(),
                      "path_len": path_len.tolist()})
        inner = t.feature >= 0
        split_pairs.append(np.column_stack([np.asarray(feats)[t.feature[inner]], t.threshold[inner]]))
    n_feat = int(iso.n_features_in_)
    X = _verify_matrix(n_feat, _thresholds_scale(split_pairs, n_feat), nan_frac=0.0)
    return {"kind": "iforest", "name": name, "source": str(path.relative_to(ROOT)).replace("\\", "/"),
            "n_features": n_feat, "max_samples": int(iso.max_samples_),
            "c_max_samples": float(_avg_path_length(np.array([iso.max_samples_]))[0]),
            "offset": float(iso.offset_), "meta": _plain({k: v for k, v in bundle.items() if k != "model"}),
            "trees": trees,
            "verify": {"X": X.tolist(), "score_samples": iso.score_samples(X).tolist(),
                       "decision_function": iso.decision_function(X).tolist()}}


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    jobs = [
        ("lgbm_meme", lambda: export_lightgbm("lgbm_meme", ROOT / "Orbital_Maneuver_V2/models_meme")),
        ("lgbm_meme_forecast", lambda: export_lightgbm("lgbm_meme_forecast",
                                                       ROOT / "Orbital_Maneuver_V2/models_meme_forecast")),
        ("fusion_scorer", lambda: export_hist_gb("fusion_scorer", ROOT / "models_fusion/fusion_scorer.pkl")),
        ("l3_starlink", lambda: export_hist_gb("l3_starlink", ROOT / "models_fusion/l3_starlink.pkl")),
        ("l3_altimetry", lambda: export_hist_gb("l3_altimetry", ROOT / "models_fusion/l3_altimetry.pkl")),
        ("model2_iforest", lambda: export_iforest("model2_iforest",
                                                  ROOT / "Orbital_Maneuver_V2/models_meme_anomaly/model2.pkl")),
    ]
    import sklearn, lightgbm
    for name, fn in jobs:
        d = fn()
        d["exported_with"] = {"sklearn": sklearn.__version__, "lightgbm": lightgbm.__version__,
                              "numpy": np.__version__}
        p = OUT / f"{name}.json"
        p.write_text(json.dumps(_clean(d), ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
        print(f"{name:20} {d['kind']:9} → {p.relative_to(ROOT)}（{p.stat().st_size / 1e6:.2f} MB）")


if __name__ == "__main__":
    main()
