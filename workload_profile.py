# -*- coding: utf-8 -*-
"""Workload для rust-anything profile: горячие функции расчётов labforge.

Имитирует 2-дневную сессию: ~50к точек массы с дырками (отвалившиеся весы),
прогоняет три функции, которые в реальном опыте считались часами.
"""
import math
import random
import sys
from datetime import datetime, timedelta

sys.path.insert(0, r"D:\projects\labforge-rust")

from app.services.plot_series_helpers import cumulative_dtg_values, dtg_values  # noqa: E402
from app.services.noise_filter import apply_noise_reduction, NoiseReductionConfig  # noqa: E402


def make_series(n: int = 50000, hole_ratio: float = 0.12):
    """Данные как в опыте: экспоненциальный распад + шум + ДЛИННЫЕ дыры.

    Дыры блоками (5-40 минут обрыва весов) — именно на них квадратичный
    cumulative_dtg_values уходит в часы в реальных сессиях.
    """
    rnd = random.Random(42)
    start = datetime(2026, 10, 13, 6, 0, 0)
    times, values = [], []
    hole_until = -1
    for i in range(n):
        ts = start + timedelta(seconds=i * 5)  # 0.2 Гц, ~70 часов
        if i <= hole_until:
            times.append(ts)
            values.append(math.nan)  # дыра: весы отвалились надолго
            continue
        if rnd.random() < hole_ratio:
            hole_until = i + rnd.randint(60, 480)  # обрыв на 5-40 минут
            times.append(ts)
            values.append(math.nan)
            continue
        base = 41.28 * math.exp(-i / 40000.0)
        times.append(ts)
        values.append(base + rnd.gauss(0, 0.0008))
    return times, values


def main() -> None:
    times, values = make_series()
    noise = NoiseReductionConfig(
        enabled=True, median_window=25, spike_threshold=0.02,
        step_threshold=0.0005, target_series="mass",
    )
    # 3 полных прогона каждой функции
    for _ in range(3):
        filtered = apply_noise_reduction(list(values), noise)
        dtg_values(times, filtered, smooth=True)
        cumulative_dtg_values(times, filtered, window_seconds=60.0, smooth=True)
    print("workload done:", len(values), "points")


if __name__ == "__main__":
    main()
