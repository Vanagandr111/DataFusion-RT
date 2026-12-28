"""Быстрые числовые ядра на Rust (labfast.dll, C ABI, без зависимостей).

Если DLL нет или она не загрузилась, все функции возвращают None,
и вызывающий код работает по старому пути на чистом Python.
"""

from __future__ import annotations

import ctypes
import math
import os
import sys
from datetime import datetime, timedelta
from typing import Sequence

_LIB = None
_LOAD_ERROR: str | None = None
_LOADED = False


def _candidate_paths() -> list[str]:
    paths: list[str] = []
    base = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    paths.append(os.path.join(base, "native", "labfast.dll"))
    frozen = getattr(sys, "_MEIPASS", None)
    if frozen:
        paths.append(os.path.join(frozen, "native", "labfast.dll"))
        paths.append(os.path.join(frozen, "labfast.dll"))
    exe_dir = os.path.dirname(os.path.abspath(sys.executable))
    paths.append(os.path.join(exe_dir, "native", "labfast.dll"))
    paths.append(os.path.join(exe_dir, "labfast.dll"))
    return paths


def _load():
    global _LIB, _LOAD_ERROR, _LOADED
    if _LOADED:
        return _LIB
    _LOADED = True
    for path in _candidate_paths():
        if not os.path.exists(path):
            continue
        try:
            lib = ctypes.CDLL(path)
            lib.labfast_version.restype = ctypes.c_uint32
            if lib.labfast_version() != 1:
                _LOAD_ERROR = "версия ядра не совпадает"
                continue
            ptr = ctypes.POINTER(ctypes.c_double)
            iptr = ctypes.POINTER(ctypes.c_int64)
            lib.labfast_moving_median.argtypes = [ptr, ctypes.c_size_t, ctypes.c_size_t, ptr]
            lib.labfast_noise_reduce.argtypes = [
                ptr, ctypes.c_size_t, ctypes.c_size_t, ctypes.c_double, ctypes.c_double, ptr
            ]
            lib.labfast_smooth_trailing.argtypes = [ptr, ctypes.c_size_t, ctypes.c_size_t, ptr]
            lib.labfast_cumulative_dtg.argtypes = [
                iptr, ptr, ctypes.c_size_t, ctypes.c_double, ctypes.c_int, ptr
            ]
            lib.labfast_dtg_raw.argtypes = [iptr, ptr, ctypes.c_size_t, ptr]
            lib.labfast_decimate_minmax.argtypes = [
                iptr, ptr, ctypes.c_size_t, ctypes.c_size_t, iptr, ptr
            ]
            lib.labfast_decimate_minmax.restype = ctypes.c_int
            lib.labfast_fit_kinetics.argtypes = [
                ptr, ptr, ctypes.c_size_t, ctypes.c_double, ctypes.c_double,
                ctypes.c_int, ctypes.c_int, ctypes.c_int, ptr, ptr, ptr,
            ]
            lib.labfast_fit_kinetics.restype = ctypes.c_int
            lib.labfast_eval_kinetics.argtypes = [
                ctypes.c_double, ctypes.c_double, ctypes.c_size_t, ctypes.c_double,
                ctypes.c_double, ctypes.c_double, ctypes.c_double, ctypes.c_double,
                ptr, ptr, ptr, ptr,
            ]
            lib.labfast_eval_kinetics.restype = ctypes.c_int
            lib.labfast_smooth_centered.argtypes = [ptr, ctypes.c_size_t, ctypes.c_size_t, ptr]
            lib.labfast_cumulative_dtg_centered.argtypes = [iptr, ptr, ctypes.c_size_t, ctypes.c_double, ptr]
            lib.labfast_smooth_centered.restype = ctypes.c_int
            for name in (
                "labfast_moving_median",
                "labfast_noise_reduce",
                "labfast_smooth_trailing",
                "labfast_cumulative_dtg",
                "labfast_dtg_raw",
            ):
                getattr(lib, name).restype = ctypes.c_int
            _LIB = lib
            return _LIB
        except Exception as exc:  # noqa: BLE001
            _LOAD_ERROR = f"{type(exc).__name__}: {exc}"
    return None


def available() -> bool:
    return _load() is not None


def load_error() -> str | None:
    _load()
    return _LOAD_ERROR


def _to_array(values: Sequence[float]):
    arr = (ctypes.c_double * len(values))()
    for i, v in enumerate(values):
        arr[i] = float("nan") if v is None else float(v)
    return arr


def _nan_list(values: Sequence[float]) -> list[float]:
    return [float("nan") if v is None else float(v) for v in values]


def moving_median(values: Sequence[float], window: int) -> list[float] | None:
    lib = _load()
    if lib is None or not values or window <= 0:
        return None
    src = _to_array(values)
    dst = (ctypes.c_double * len(values))()
    if lib.labfast_moving_median(src, len(values), int(window), dst) != 0:
        return None
    return list(dst)


def noise_reduce(values: Sequence[float], window: int, spike: float, step: float) -> list[float] | None:
    lib = _load()
    if lib is None or not values:
        return None
    src = _to_array(values)
    dst = (ctypes.c_double * len(values))()
    if lib.labfast_noise_reduce(src, len(values), int(window), float(spike), float(step), dst) != 0:
        return None
    return list(dst)


def smooth_trailing(values: Sequence[float], window: int) -> list[float] | None:
    lib = _load()
    if lib is None or not values or window <= 1:
        return None
    src = _to_array(values)
    dst = (ctypes.c_double * len(values))()
    if lib.labfast_smooth_trailing(src, len(values), int(window), dst) != 0:
        return None
    return list(dst)


def _to_us_array(stamps: Sequence["datetime"]):
    """Точные микросекунды от первой метки: datetime → int64."""
    base = None
    for s in stamps:
        if s is not None:
            base = s
            break
    arr = (ctypes.c_int64 * len(stamps))()
    if base is None:
        return arr
    for i, s in enumerate(stamps):
        if s is None:
            arr[i] = 0
            continue
        delta = s - base
        arr[i] = (delta.days * 86400 + delta.seconds) * 1_000_000 + delta.microseconds
    return arr


DTG_SMOOTH_WINDOW = 9


def cumulative_dtg(
    stamps: Sequence["datetime"],
    values: Sequence[float],
    window_seconds: float,
    smooth: bool,
    smooth_window: int = DTG_SMOOTH_WINDOW,
) -> list[float] | None:
    lib = _load()
    if lib is None or not values or len(stamps) != len(values):
        return None
    t = _to_us_array(stamps)
    v = _to_array(values)
    dst = (ctypes.c_double * len(values))()
    if lib.labfast_cumulative_dtg_centered(t, v, len(values), float(window_seconds), dst) != 0:
        return None
    out = list(dst)
    if smooth and smooth_window > 2:
        w = smooth_window | 1
        smoothed = smooth_centered(out, w)
        if smoothed is not None:
            out = smoothed
    return out


def dtg_raw(stamps: Sequence["datetime"], values: Sequence[float]) -> list[float] | None:
    lib = _load()
    if lib is None or not values or len(stamps) != len(values):
        return None
    t = _to_us_array(stamps)
    v = _to_array(values)
    dst = (ctypes.c_double * len(values))()
    if lib.labfast_dtg_raw(t, v, len(values), dst) != 0:
        return None
    return list(dst)


def decimate_minmax(stamps: Sequence["datetime"], values: Sequence[float], buckets: int):
    """Прореживание для отрисовки: минимум и максимум в каждом бакете.

    Возвращает (метки, значения) или None, если ядро недоступно.
    """
    lib = _load()
    if lib is None or not values or len(stamps) != len(values):
        return None
    base = None
    for s in stamps:
        if s is not None:
            base = s
            break
    if base is None:
        return None
    t = _to_us_array(stamps)
    v = _to_array(values)
    n = len(values)
    out_t = (ctypes.c_int64 * (n * 2))()
    out_v = (ctypes.c_double * (n * 2))()
    count = lib.labfast_decimate_minmax(t, v, n, int(buckets), out_t, out_v)
    if count <= 0:
        return None
    stamps_out = [base + timedelta(microseconds=int(out_t[i])) for i in range(count)]
    return stamps_out, [out_v[i] for i in range(count)]


def smooth_centered(values: Sequence[float], window: int) -> list[float] | None:
    """Центрированное скользящее среднее (окно), NaN пропускаются."""
    lib = _load()
    if lib is None or not values or window <= 1:
        return None
    src = _to_array(values)
    dst = (ctypes.c_double * len(values))()
    if lib.labfast_smooth_centered(src, len(values), int(window), dst) != 0:
        return None
    return list(dst)


def fit_kinetics(
    times_s: Sequence[float],
    masses_g: Sequence[float],
    t_start_s: float,
    t_end_s: float,
    model_id: int = 2,
    *,
    auto_skip: bool = True,
    non_negative_b: bool = True,
    pv: Sequence[float] | None = None,
    sv: Sequence[float] | None = None,
) -> dict | None:
    """Подгонка Аврами/Мидилли на Rust. Возвращает словарь или None."""
    lib = _load()
    n = min(len(times_s), len(masses_g))
    if lib is None or n < 6:
        return None
    t = _to_array(times_s[:n])
    m = _to_array(masses_g[:n])
    if pv is not None and len(pv) >= n:
        pv_arr = _to_array(pv[:n])
    else:
        pv_arr = None
    if sv is not None and len(sv) >= n:
        sv_arr = _to_array(sv[:n])
    else:
        sv_arr = None
    out = (ctypes.c_double * 12)()
    rc = lib.labfast_fit_kinetics(
        t, m, n, float(t_start_s), float(t_end_s), int(model_id),
        1 if auto_skip else 0, 1 if non_negative_b else 0,
        pv_arr, sv_arr, out,
    )
    if rc != 0:
        return {"status": rc}
    return {
        "status": int(out[0]),
        "a": out[1],
        "k": out[2],
        "n": out[3],
        "b": out[4],
        "r2": out[5],
        "rmse_pct": out[6],
        "rmse_g": out[7],
        "m0": out[8],
        "t_start_s": out[9],
        "model": int(out[10]),
        "points": int(out[11]),
    }


def eval_kinetics(
    t_start_s: float,
    t_end_s: float,
    n_points: int,
    m0: float,
    a: float,
    k: float,
    n: float,
    b: float,
):
    lib = _load()
    if lib is None or n_points < 2:
        return None
    ot = (ctypes.c_double * n_points)()
    om = (ctypes.c_double * n_points)()
    od = (ctypes.c_double * n_points)()
    og = (ctypes.c_double * n_points)()
    cnt = lib.labfast_eval_kinetics(
        float(t_start_s), float(t_end_s), int(n_points),
        float(m0), float(a), float(k), float(n), float(b),
        ot, om, od, og,
    )
    if cnt < 2:
        return None
    return list(ot), list(om), list(od), list(og)
