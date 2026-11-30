from __future__ import annotations
import numpy as np
import pandas as pd
try:
    from astropy.coordinates import TEME, ITRS, CartesianRepresentation, CartesianDifferential
    from astropy.time import Time
    import astropy.units as u
except (ImportError, AttributeError) as _e:   # 斷點一拋的是 AttributeError，只攔 ImportError 會漏接
    raise ImportError(
        f"""astropy 子模組載入失敗：{type(_e).__name__}: {_e}
若 astropy 已安裝，這通常是版本與 numpy 不相容，而不是缺套件。
已知 astropy 7.1.1 + numpy 2.5.0 不相容，且是兩個互相獨立的斷點：
  (1) np.in1d 於 numpy 2.0 移除                        -> 擋住 astropy.units
  (2) astropy 直接 import numpy 私有符號
      _check_interpolation_as_method，numpy 2.5 改掉了  -> 擋住 astropy.time / coordinates / table
補 np.in1d = np.isin 只能過第一關，第二關照樣死，而軌道計算要的正好在第二關後面。
修法：pip install -U astropy   （>= 8.0；8.0.1 已實測與 numpy 2.5.0 相容）"""
    ) from _e

# IERS 地球自轉角速度 (rad/s)
OMEGA_EARTH_RAD_S = 7.292115e-5


def ecef_vel_to_inertial(r_ecef_km: np.ndarray, v_ecef_km_s: np.ndarray) -> np.ndarray:
    """地固速度 -> 慣性速度（仍以 ITRF 軸表示）：v_i = v_ecef + omega_E x r。

    SP3 的 V 記錄是**地固**速度，不含地球自轉牽連速度。直接拿它建 RIC 基底，
    in-track 軸會歪約 3.7 度（|omega_E x r| 約 0.49 km/s vs |v| 約 7.11 km/s），
    把沿跡誤差漏進法向分量。

    因為 dr 以 ITRF 分量表示，基底也必須是 ITRF 分量，所以這裡只補牽連速度、
    不做座標旋轉（v_ECI = R (v_ECEF + omega_E x r)，R 對 dr 與基底同時作用可約去）。
    """
    omega = np.array([0.0, 0.0, OMEGA_EARTH_RAD_S])
    return np.asarray(v_ecef_km_s, dtype=float) + np.cross(omega, np.asarray(r_ecef_km, dtype=float))

from utils import load_config, parse_dt, daterange, ensure_dir
from tle_db import load_tle_catalog
from propagate_tle import propagate_catalog_piecewise, eci_to_ric_basis


def teme_to_itrs(
    x_km: float, y_km: float, z_km: float,
    vx_km_s: float, vy_km_s: float, vz_km_s: float,
    epoch: pd.Timestamp,
) -> tuple[np.ndarray, np.ndarray]:
    """Convert SGP4 TEME position/velocity to ITRS (Earth-fixed, matches SP3 ITRF)."""
    t = Time(epoch.to_pydatetime(), scale='utc')
    teme_pos = CartesianRepresentation(x_km * u.km, y_km * u.km, z_km * u.km)
    teme_vel = CartesianDifferential(vx_km_s * u.km / u.s, vy_km_s * u.km / u.s, vz_km_s * u.km / u.s)
    teme_coord = TEME(teme_pos.with_differentials(teme_vel), obstime=t)
    itrs_coord = teme_coord.transform_to(ITRS(obstime=t))
    pos = itrs_coord.cartesian.xyz.to(u.km).value
    vel = itrs_coord.cartesian.differentials['s'].d_xyz.to(u.km / u.s).value
    return pos, vel


def compute_residuals(tle_states: pd.DataFrame, ids_states: pd.DataFrame) -> pd.DataFrame:
    df = tle_states.merge(ids_states, on='epoch', suffixes=('_tle', '_ids'))
    rows = []
    for _, row in df.iterrows():
        # Convert SGP4 TEME → ITRS to match SP3 ITRF frame
        r_itrs, v_itrs = teme_to_itrs(
            row['x_km_tle'], row['y_km_tle'], row['z_km_tle'],
            row.get('vx_km_s_tle', 0.0), row.get('vy_km_s_tle', 0.0), row.get('vz_km_s_tle', 0.0),
            row['epoch'],
        )
        r_ids = np.array([row['x_km_ids'], row['y_km_ids'], row['z_km_ids']])
        # SP3 速度單位是 dm/s（分米每秒）-> km/s 須除以 10000，不是 10
        if {'vx_dm_s', 'vy_dm_s', 'vz_dm_s'}.issubset(df.columns):
            v_ids_ecef = np.array([row['vx_dm_s'], row['vy_dm_s'], row['vz_dm_s']]) / 10000.0
        else:
            v_ids_ecef = v_itrs   # teme_to_itrs 的輸出同樣是地固速度

        dr = r_itrs - r_ids
        # RIC 基底須以慣性速度定義；SP3/ITRS 給的是地固速度，補上 omega_E x r
        v_ids = ecef_vel_to_inertial(r_ids, v_ids_ecef)
        basis = eci_to_ric_basis(r_ids, v_ids)
        ric = basis.T @ dr
        rows.append({
            'epoch':             row['epoch'],
            'dr_km':             float(np.linalg.norm(dr)),
            'radial_km':         float(ric[0]),
            'in_track_km':       float(ric[1]),
            'cross_track_km':    float(ric[2]),
            'tle_epoch_used':    row['tle_epoch_used'],
            'sgp4_error':        row['sgp4_error'],
        })
    out = pd.DataFrame(rows).sort_values('epoch')
    out['dr_diff_km'] = out['dr_km'].diff()
    return out


def build_epoch_grid(config_path: str) -> list[pd.Timestamp]:
    cfg = load_config(config_path)
    start = pd.Timestamp(parse_dt(cfg['analysis']['start']))
    end = pd.Timestamp(parse_dt(cfg['analysis']['end']))
    step = int(cfg['analysis']['step_seconds'])
    return [pd.Timestamp(t) for t in daterange(start.to_pydatetime(), end.to_pydatetime(), step)]


def run_compare(config_path: str, satellite: str, ids_states: pd.DataFrame) -> pd.DataFrame:
    cfg = load_config(config_path)
    tle_df = load_tle_catalog(config_path, satellite)
    epochs = sorted(set(pd.to_datetime(ids_states['epoch'], utc=True)))
    tle_states = propagate_catalog_piecewise(tle_df, epochs)
    residuals = compute_residuals(tle_states, ids_states)
    out_dir = ensure_dir(f"{cfg['project']['output_dir']}/residuals/{satellite}")
    residuals.to_csv(out_dir / 'residuals.csv', index=False)
    return residuals
