"""dataset.py — Combine TLE features + maneuver labels, time-split, handle class imbalance."""

from __future__ import annotations

import logging
from pathlib import Path
from typing import Optional

import numpy as np
import pandas as pd

logger = logging.getLogger(__name__)

# ── Shared constants ──────────────────────────────────────────────────────────
TRAIN_END = "2026-05-15"
VAL_END   = "2026-05-20"
TEST_END  = "2026-05-25"

LABEL_NOMINAL     = 0
LABEL_MANEUVERING = 1
LABEL_EXCLUDED    = -1

FEATURE_COLS: list[str] = [
    "sma_km",
    "eccentricity",
    "inclination",
    "bstar",
    "d_sma_km",
    "d_ecc",
    "d_inc_deg",
    "d_raan_res_deg",
    "tle_gap_hours",
    "d_sma_per_day",
    "d_bstar",
    "sma_slope_km_day",
    "sma_std_km",
    "bstar_mean",
    "max_gap_h",
    "tle_count_7d",
    "da_monotonic_decay",     # 1 = pure drag decay (not a maneuver); reduces solar-max FP
    "bstar_f107_normalized",  # bstar / (F10.7/100); absent (not NaN) when F10.7 unavailable
]

# Plan B: 26-day window aggregate features (per-satellite, bstar_mean/std excluded — 100% NaN in local DB)
PLAN_B_FEATURE_COLS: list[str] = [
    "alt_km",
    "inc_deg",
    "ecc",
    "inc_family_enc",
    "net_da_km",
    "max_da_km",
    "da_std",
    "da_abs_mean",
    "max_di_deg",
    "max_draan_res_deg",
    "neg_streak",
    "total_drop_km",
    "monotone_decay",
    "n_transitions",
    # n_flagged / flag_rate / burn_freq_per_day / n_windows_flagged intentionally
    # excluded: same detection algorithm as label_binary (maneuver_detected) →
    # tautological predictor, causes AUC=1.0 leakage.
    "n_tle",
    "mean_tle_gap_h",
    "max_tle_gap_h",
    "dv_net_ms",
    "da_monotonic_decay",     # enhanced version: frac_neg + no-jump + B*>0 + slope<0
    "bstar_f107_normalized",  # bstar_mean / (F10.7_obs_mean/100); NaN when F10.7 unavailable
]

# Plan A (MEME-truth, epoch-level sliding window) feature set.
# 標籤來源為 MEME 精密星曆（label_source=meme_ephemeris），與 TLE 規則脫鉤，
# 因此「無同義洩漏」問題——全部 32 個特徵皆為 TLE-only、推論時可得。
# 注意：Plan B 的 4 個「洩漏特徵」(n_flagged/flag_rate/burn_freq_per_day/
# n_windows_flagged) 是 26 天『整段』聚合量，與本設計的「逐 epoch 滑動視窗」不相容，
# 故此處不使用；其資訊由 da_std_7d / da_abs_max_7d 等滾動統計以 epoch 對齊的方式承擔。
PLAN_A_FEATURE_COLS: list[str] = [
    # current state
    "alt_km", "inc_deg", "ecc", "inc_family_enc", "f107",
    # delta @ 1/3/7-day look-back
    "da_1d_km", "di_1d_deg", "de_1d", "draan_res_1d_deg",
    "da_rate_1d_km_h", "di_rate_1d_deg_h", "draan_res_rate_1d_deg_h",
    "da_3d_km", "di_3d_deg", "de_3d", "draan_res_3d_deg",
    "da_rate_3d_km_h", "di_rate_3d_deg_h", "draan_res_rate_3d_deg_h",
    "da_7d_km", "di_7d_deg", "de_7d", "draan_res_7d_deg",
    "da_rate_7d_km_h", "di_rate_7d_deg_h", "draan_res_rate_7d_deg_h",
    # rolling 7-day stats
    "da_std_7d", "da_abs_max_7d", "da_abs_mean_7d", "n_tle_7d",
    # dv estimates
    "dv_intrack_1d_ms", "dv_crosstrack_1d_ms",
    # 契約具名統計層變點統計量（as-of 對齊；add_stat_features.py 併入）
    # SSA/BOCPD 之 gain 重要度居前段；小幅提升 forecast AUC（Phase 2）。
    "cusum_stat", "bocpd_cp_prob", "ssa_resid_z",
    # 阻力衰減辨識（根治對衰減軌 OOD 誤報；da_frac_neg 為主、bstar 輔助）
    "da_frac_neg_7d", "da_monotonic_decay", "bstar_mean",
    # NRLMSIS 物理阻力殘差（扣大氣阻力後的 Δa；regime-agnostic 機動訊號，最強根治特徵）
    "drag_resid_da", "drag_resid_absmax_7d",
]


# ── Public API ────────────────────────────────────────────────────────────────

def build_dataset(feature_df: pd.DataFrame, label_df: pd.DataFrame) -> pd.DataFrame:
    """Merge features and labels; drop excluded rows and NaN feature rows.

    Parameters
    ----------
    feature_df:
        DataFrame with at least columns ``norad_id``, ``epoch_utc``, and all
        ``FEATURE_COLS``.
    label_df:
        DataFrame with at least columns ``norad_id``, ``epoch_utc``, ``label``
        (values: LABEL_NOMINAL, LABEL_MANEUVERING, LABEL_EXCLUDED).

    Returns
    -------
    Merged DataFrame, inner-joined on [norad_id, epoch_utc], with excluded and
    NaN-feature rows removed.
    """
    logger.info(
        "build_dataset: feature_df=%d rows, label_df=%d rows",
        len(feature_df),
        len(label_df),
    )

    # Ensure epoch_utc is tz-aware UTC in both frames for consistent join
    feature_df = feature_df.copy()
    label_df = label_df.copy()
    feature_df["epoch_utc"] = pd.to_datetime(feature_df["epoch_utc"], utc=True)
    label_df["epoch_utc"] = pd.to_datetime(label_df["epoch_utc"], utc=True)

    merged = feature_df.merge(
        label_df[["norad_id", "epoch_utc", "label"]],
        on=["norad_id", "epoch_utc"],
        how="inner",
    )
    logger.info("After inner join: %d rows", len(merged))

    # Drop LABEL_EXCLUDED rows
    before_excl = len(merged)
    merged = merged[merged["label"] != LABEL_EXCLUDED].copy()
    logger.info(
        "Dropped %d LABEL_EXCLUDED rows → %d remaining",
        before_excl - len(merged),
        len(merged),
    )

    # Drop rows where any feature column is NaN (rolling-window warm-up)
    present_features = [c for c in FEATURE_COLS if c in merged.columns]
    missing_features = [c for c in FEATURE_COLS if c not in merged.columns]
    if missing_features:
        logger.warning("Feature columns not present in data: %s", missing_features)

    before_nan = len(merged)
    merged = merged.dropna(subset=present_features)
    logger.info(
        "Dropped %d rows with NaN features → %d remaining",
        before_nan - len(merged),
        len(merged),
    )

    logger.info(
        "build_dataset done: %d rows  |  class distribution: %s",
        len(merged),
        merged["label"].value_counts().to_dict(),
    )
    return merged.reset_index(drop=True)


def time_split(
    df: pd.DataFrame,
) -> tuple[pd.DataFrame, pd.DataFrame, pd.DataFrame]:
    """Split DataFrame into train / val / test by epoch_utc.

    Boundaries (non-overlapping, contiguous):
        train : epoch_utc < TRAIN_END
        val   : TRAIN_END <= epoch_utc < VAL_END
        test  : VAL_END   <= epoch_utc < TEST_END

    Parameters
    ----------
    df:
        Merged dataset from ``build_dataset()``, must contain ``epoch_utc``.

    Returns
    -------
    (train_df, val_df, test_df) tuple.
    """
    df = df.copy()
    df["epoch_utc"] = pd.to_datetime(df["epoch_utc"], utc=True)

    train_end = pd.Timestamp(TRAIN_END, tz="UTC")
    val_end   = pd.Timestamp(VAL_END,   tz="UTC")
    test_end  = pd.Timestamp(TEST_END,  tz="UTC")

    train = df[df["epoch_utc"] < train_end].copy()
    val   = df[(df["epoch_utc"] >= train_end) & (df["epoch_utc"] < val_end)].copy()
    test  = df[(df["epoch_utc"] >= val_end)   & (df["epoch_utc"] < test_end)].copy()

    for split_name, split_df in [("train", train), ("val", val), ("test", test)]:
        dist = split_df["label"].value_counts().to_dict() if len(split_df) > 0 else {}
        logger.info(
            "time_split [%s]: %d rows  |  class distribution: %s",
            split_name,
            len(split_df),
            dist,
        )

    return train, val, test


SEVERITY_RANK = {"none": 0, "small": 1, "medium": 2, "large": 3}


def forward_maneuver_label(
    df: pd.DataFrame,
    epoch_col: str = "epoch_utc",
    severity_col: str = "label_severity",
    min_severity: str = "medium",
    horizon_days: float = 3.0,
) -> pd.Series:
    """Forward-looking maneuver label: 1 if a significant maneuver occurs in
    the window (t, t+horizon] for the same satellite — an early-warning target.

    Reframes the task from "is THIS 8h window a maneuver" (hard to pin down at
    8h cadence) to "will this satellite maneuver within the next N days", which
    matches the persistence signal TLE features actually carry.

    Requires columns: ``sat_name``, ``epoch_col``, ``severity_col``.
    Returns an int Series aligned to df.index (0/1).
    """
    thr = SEVERITY_RANK[min_severity]
    horizon_ns = int(horizon_days * 86_400 * 1e9)

    d = df.copy()
    d[epoch_col] = pd.to_datetime(d[epoch_col], utc=True)
    d["_sig"] = (d[severity_col].map(SEVERITY_RANK).fillna(0) >= thr).astype(int)

    out = pd.Series(0, index=d.index, dtype=int)
    for _, g in d.groupby("sat_name"):
        g = g.sort_values(epoch_col)
        t = g[epoch_col].astype("int64").to_numpy()
        sig = g["_sig"].to_numpy()
        csum = np.concatenate([[0], np.cumsum(sig)])
        # for each i, count significant maneuvers strictly after t[i] up to t[i]+H
        lo = np.searchsorted(t, t, side="right")
        hi = np.searchsorted(t, t + horizon_ns, side="right")
        labels = (csum[hi] - csum[lo]) > 0
        out.loc[g.index] = labels.astype(int)
    return out


def time_split_quantile(
    df: pd.DataFrame,
    epoch_col: str = "epoch_utc",
    train_frac: float = 0.70,
    val_frac:   float = 0.15,
) -> tuple[pd.DataFrame, pd.DataFrame, pd.DataFrame]:
    """Chronological split by epoch quantile — adapts to any date range.

    Unlike ``time_split`` (fixed May-2026 boundaries), this derives the
    train/val cut-points from the data's own epoch distribution, so it works
    for the full-range MEME dataset (May–Jul 2026). Still leak-free in time:
    every val/test epoch is strictly later than every train epoch.

    Returns (train, val, test).
    """
    df = df.copy()
    df[epoch_col] = pd.to_datetime(df[epoch_col], utc=True)
    df = df.sort_values(epoch_col)

    q_tr  = df[epoch_col].quantile(train_frac)
    q_val = df[epoch_col].quantile(train_frac + val_frac)

    train = df[df[epoch_col] <= q_tr].copy()
    val   = df[(df[epoch_col] > q_tr) & (df[epoch_col] <= q_val)].copy()
    test  = df[df[epoch_col] > q_val].copy()

    label_col = "label" if "label" in df.columns else "label_binary"
    for name, split in [("train", train), ("val", val), ("test", test)]:
        dist = split[label_col].value_counts().to_dict() if len(split) else {}
        logger.info("time_split_quantile [%s]: %d rows  |  cut≤%s  |  %s",
                    name, len(split),
                    q_tr if name == "train" else (q_val if name == "val" else "end"),
                    dist)
    return train, val, test


def random_split(
    df: pd.DataFrame,
    train_frac: float = 0.70,
    val_frac:   float = 0.15,
    seed:       int   = 42,
) -> tuple[pd.DataFrame, pd.DataFrame, pd.DataFrame]:
    """Satellite-level stratified random split for Plan B (no epoch_utc).

    Splits on unique ``norad_id`` so the same satellite never spans splits,
    preserving the label ratio in each split.

    Returns
    -------
    (train_df, val_df, test_df)  — test_frac = 1 − train_frac − val_frac
    """
    rng        = np.random.default_rng(seed)
    label_col  = "label" if "label" in df.columns else "label_binary"

    # Unique satellite-label pairs for stratification
    sat_labels = df.groupby("norad_id")[label_col].max().reset_index()
    sat_labels = sat_labels.sample(frac=1, random_state=seed).reset_index(drop=True)

    pos = sat_labels[sat_labels[label_col] == 1]["norad_id"].tolist()
    neg = sat_labels[sat_labels[label_col] == 0]["norad_id"].tolist()

    def _split_ids(ids: list) -> tuple[list, list, list]:
        n     = len(ids)
        n_tr  = max(1, round(n * train_frac))
        n_val = max(1, round(n * val_frac))
        return ids[:n_tr], ids[n_tr:n_tr + n_val], ids[n_tr + n_val:]

    pos_tr, pos_val, pos_te = _split_ids(pos)
    neg_tr, neg_val, neg_te = _split_ids(neg)

    def _select(ids: list) -> pd.DataFrame:
        return df[df["norad_id"].isin(ids)].copy().reset_index(drop=True)

    train = _select(pos_tr + neg_tr)
    val   = _select(pos_val + neg_val)
    test  = _select(pos_te + neg_te)

    for name, split in [("train", train), ("val", val), ("test", test)]:
        dist = split[label_col].value_counts().to_dict() if len(split) > 0 else {}
        logger.info("random_split [%s]: %d rows  |  %s", name, len(split), dist)

    return train, val, test


def get_class_weights(y_train: np.ndarray | pd.Series) -> dict[int, float]:
    """Compute balanced class weights for LightGBM.

    Formula: w_i = n_total / (n_classes * n_i)

    Parameters
    ----------
    y_train:
        1-D array-like of integer labels (0, 1) for the training split.

    Returns
    -------
    dict ``{0: w0, 1: w1}`` suitable for ``class_weight`` parameter.
    """
    y = np.asarray(y_train, dtype=int)
    classes = np.unique(y)
    n_total = len(y)
    n_classes = len(classes)
    weights: dict[int, float] = {}

    for cls in classes:
        n_i = int((y == cls).sum())
        weights[int(cls)] = float(n_total) / (n_classes * n_i)

    logger.info("Class weights: %s", weights)
    return weights


def save_dataset(df: pd.DataFrame, path: str | Path) -> None:
    """Save DataFrame to Parquet (pyarrow engine), preserving dtypes.

    Parameters
    ----------
    df:
        DataFrame to persist.
    path:
        Destination file path (.parquet recommended).
    """
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    df.to_parquet(path, engine="pyarrow", index=False)
    logger.info("Dataset saved → %s  (%d rows)", path, len(df))


def load_dataset(path: str | Path) -> pd.DataFrame:
    """Load DataFrame from Parquet (pyarrow engine).

    Parameters
    ----------
    path:
        Source file path (.parquet).

    Returns
    -------
    DataFrame with dtypes preserved (including datetime columns).
    """
    path = Path(path)
    df = pd.read_parquet(path, engine="pyarrow")
    logger.info("Dataset loaded ← %s  (%d rows)", path, len(df))
    return df
