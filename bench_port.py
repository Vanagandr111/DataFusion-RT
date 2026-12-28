# -*- coding: utf-8 -*-
"""Демо-бенд labforge: Python-оригинал vs Rust-порт (services_rs).

Одна и та же нагрузка (50к точек с длинными дырами весов), 3 прогона каждой
функции, плюс побайтовая сверка результатов.
"""
import sys
import time

sys.path.insert(0, r"D:\projects\labforge-rust")
sys.path.insert(0, r"D:\projects\labforge-rust\rust\services-rs\python")

from workload_profile import make_series  # noqa: E402
from app.services.plot_series_helpers import (  # noqa: E402
    cumulative_dtg_values, dtg_values, smooth_values,
)
from app.services.noise_filter import (  # noqa: E402
    NoiseReductionConfig, apply_noise_reduction,
)
import services_rs as rs  # noqa: E402

RUNS = 3


def same(a, b):
    """NaN-aware сравнение: NaN == NaN в этом сравнении."""
    if len(a) != len(b):
        return False
    for x, y in zip(a, b):
        if x != y and not (isinstance(x, float) and isinstance(y, float)
                           and x != x and y != y):
            return False
    return True


def bench(label, fn):
    t0 = time.perf_counter()
    out = None
    for _ in range(RUNS):
        out = fn()
    dt = time.perf_counter() - t0
    print(f"  {label:34s} {dt*1000:9.1f} мс")
    return out


def main():
    times, values = make_series()
    cfg = NoiseReductionConfig(
        enabled=True, median_window=25, spike_threshold=0.02,
        step_threshold=0.0005, target_series="mass",
    )
    cfg_dict = {"enabled": True, "median_window": 25, "spike_threshold": 0.02,
                "step_threshold": 0.0005, "target_series": "mass"}

    print(f"Нагрузка: {len(values)} точек, {RUNS} прогона каждой функции\n")

    print("ШУМОДАВ (apply_noise_reduction):")
    a = bench("Python", lambda: apply_noise_reduction(list(values), cfg))
    b = bench("Rust", lambda: rs.apply_noise_reduction(list(values), cfg_dict))
    print(f"  сверка: {'OK' if same(a, b) else 'РАСХОЖДЕНИЕ!'}\n")

    print("СГЛАЖИВАНИЕ (smooth_values, окно 5):")
    a = bench("Python", lambda: smooth_values(list(values)))
    b = bench("Rust", lambda: rs.smooth_values(list(values), 5))
    print(f"  сверка: {'OK' if same(a, b) else 'РАСХОЖДЕНИЕ!'}\n")

    print("DTG (dtg_values, со сглаживанием):")
    a = bench("Python", lambda: dtg_values(list(times), list(values), smooth=True))
    b = bench("Rust", lambda: rs.dtg_values(list(times), list(values), smooth=True))
    print(f"  сверка: {'OK' if same(a, b) else 'РАСХОЖДЕНИЕ!'}\n")

    print("КУМУЛЯТИВНОЕ DTG (cumulative_dtg_values, 60с окно):")
    a = bench("Python", lambda: cumulative_dtg_values(
        list(times), list(values), window_seconds=60.0, smooth=True))
    b = bench("Rust", lambda: rs.cumulative_dtg_values(
        list(times), list(values), window_seconds=60.0, smooth=True))
    print(f"  сверка: {'OK' if same(a, b) else 'РАСХОЖДЕНИЕ!'}\n")


if __name__ == "__main__":
    main()
