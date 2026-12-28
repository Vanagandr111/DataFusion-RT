from __future__ import annotations

import math
from datetime import datetime
from typing import MutableSequence

from app.services import fastmath


def coerce_timestamp(raw_timestamp: str | datetime | None) -> datetime | None:
    if raw_timestamp is None:
        return None
    if isinstance(raw_timestamp, datetime):
        return raw_timestamp.replace(tzinfo=None) if raw_timestamp.tzinfo else raw_timestamp
    try:
        parsed = datetime.fromisoformat(raw_timestamp)
    except ValueError:
        return None
    return parsed.replace(tzinfo=None) if parsed.tzinfo else parsed


def format_timestamp(timestamp: datetime | str | None, start_time: datetime | str | None, time_format: str = "absolute") -> str:
    """Форматирует временную метку в зависимости от настройки.

    Args:
        timestamp: Временная метка для форматирования
        start_time: Время начала измерений (для relative формата), может быть строкой или datetime
        time_format: "absolute" для текущего времени, "relative" для времени от старта

    Returns:
        Отформатированная строка времени
    """
    dt = coerce_timestamp(timestamp)
    if dt is None:
        return "--:--:--"

    if time_format == "relative" and start_time is not None:
        start_dt = coerce_timestamp(start_time)
        if start_dt is not None:
            delta = max(0, int(round((dt - start_dt).total_seconds())))
            hours, rem = divmod(delta, 3600)
            minutes, seconds = divmod(rem, 60)
            return f"{hours:02d}:{minutes:02d}:{seconds:02d}"

    return dt.strftime("%H:%M:%S")


def smooth_values(values: list[float], window: int = 5) -> list[float]:
    if window <= 1:
        return values
    result: list[float] = []
    for index in range(len(values)):
        chunk = [value for value in values[max(0, index - window + 1): index + 1] if not math.isnan(value)]
        result.append(sum(chunk) / len(chunk) if chunk else math.nan)
    return result


def first_finite(values: list[float]) -> float | None:
    for value in values:
        if not math.isnan(value):
            return value
    return None


def last_finite(values: list[float]) -> float | None:
    for value in reversed(values):
        if not math.isnan(value):
            return value
    return None


def first_finite_index(values: list[float]) -> int | None:
    for index, value in enumerate(values):
        if not math.isnan(value):
            return index
    return None


def last_finite_index(values: list[float]) -> int | None:
    for index in range(len(values) - 1, -1, -1):
        if not math.isnan(values[index]):
            return index
    return None


def normalize_mass_values(values: list[float]) -> list[float]:
    baseline = first_finite(values)
    if baseline in {None, 0.0}:
        return values
    return [math.nan if math.isnan(value) else (value / baseline) * 100.0 for value in values]


def series_values(values: list[float], *, smooth: bool) -> list[float]:
    return smooth_values(values) if smooth else values


def mass_series_values(values: list[float], *, normalized: bool, smooth: bool) -> list[float]:
    result = list(values)
    if normalized:
        result = normalize_mass_values(result)
    return smooth_values(result) if smooth else result


def delta_values(values: list[float], *, smooth: bool) -> list[float]:
    result: list[float] = []
    previous: float | None = None
    for value in values:
        if math.isnan(value):
            result.append(math.nan)
            previous = None
            continue
        result.append(math.nan if previous is None else value - previous)
        previous = value
    return smooth_values(result) if smooth else result


def dtg_values(timestamps: list[datetime], values: list[float], *, smooth: bool) -> list[float]:
    result: list[float] = []
    previous_value: float | None = None
    previous_time: datetime | None = None
    for timestamp, value in zip(timestamps, values):
        if math.isnan(value):
            result.append(math.nan)
            previous_value = None
            previous_time = None
            continue
        if previous_value is None or previous_time is None:
            result.append(math.nan)
        else:
            delta_minutes = (timestamp - previous_time).total_seconds() / 60.0
            result.append(math.nan if delta_minutes <= 0 else (value - previous_value) / delta_minutes)
        previous_value = value
        previous_time = timestamp
    return smooth_values(result) if smooth else result


def cumulative_dtg_values(
    timestamps: list[datetime],
    values: list[float],
    *,
    window_seconds: float = 60.0,
    smooth: bool = False,
) -> list[float]:
    fast = fastmath.cumulative_dtg(timestamps, values, window_seconds, smooth)
    if fast is not None:
        return fast
    result: list[float] = []
    if window_seconds <= 0:
        window_seconds = 60.0

    for index, (timestamp, value) in enumerate(zip(timestamps, values)):
        if math.isnan(value):
            result.append(math.nan)
            continue

        base_index: int | None = None
        for probe in range(index - 1, -1, -1):
            if math.isnan(values[probe]):
                continue
            elapsed = (timestamp - timestamps[probe]).total_seconds()
            if elapsed <= 0:
                continue
            base_index = probe
            if elapsed >= window_seconds:
                break

        if base_index is None:
            result.append(math.nan)
            continue

        delta_minutes = (timestamp - timestamps[base_index]).total_seconds() / 60.0
        result.append(
            math.nan if delta_minutes <= 0 else (value - values[base_index]) / delta_minutes
        )

    return smooth_values(result, window=fastmath.DTG_SMOOTH_WINDOW) if smooth else result


def dtg_trend_values(values: list[float], *, window: int = 9) -> list[float]:
    return smooth_values(values, window=max(3, window))


def detect_dtg_peaks(
    timestamps: list[datetime],
    values: list[float],
    *,
    max_peaks: int = 6,
    min_spacing_seconds: float = 75.0,
) -> dict[str, object]:
    # [анализ пиков выключен] Автопоиск пиков убран: пики ставятся вручную кнопкой «Маркеры».
    return {
        "current": None,
        "mean": None,
        "main_peak": None,
        "main_peaks": [],
        "peaks": [],
        "peak_count": 0,
        "threshold": None,
    }
    finite_points = [
        (index, timestamp, float(value))
        for index, (timestamp, value) in enumerate(zip(timestamps, values))
        if not math.isnan(value)
    ]
    if not finite_points:
        return {
            "current": None,
            "mean": None,
            "main_peak": None,
            "main_peaks": [],
            "peaks": [],
            "peak_count": 0,
            "threshold": None,
        }

    current = finite_points[-1][2]
    mean_value = sum(value for _, _, value in finite_points) / len(finite_points)
    abs_values = sorted(abs(value) for _, _, value in finite_points)
    percentile_70 = _percentile(abs_values, 0.70)
    percentile_85 = _percentile(abs_values, 0.85)
    threshold = max(0.02, percentile_70 * 0.9, percentile_85 * 0.7)

    candidates = _dtg_peak_events(timestamps, values, threshold)
    total_seconds = (
        max(1.0, (timestamps[-1] - timestamps[0]).total_seconds())
        if len(timestamps) > 1
        else 1.0
    )
    min_duration_seconds = max(12.0, total_seconds * 0.003)
    min_cumulative_change = max(0.01, threshold * 0.65)
    candidates = [
        item
        for item in candidates
        if float(item.get("duration_seconds", 0.0)) >= min_duration_seconds
        and (
            abs(float(item.get("cumulative_change", 0.0))) >= min_cumulative_change
            or abs(float(item.get("value", 0.0))) >= threshold * 1.4
        )
    ]

    if not candidates:
        main_index, main_timestamp, main_value = max(
            finite_points, key=lambda item: abs(item[2])
        )
        main_peak = {
            "index": main_index,
            "timestamp": main_timestamp,
            "value": main_value,
            "start": main_timestamp,
            "end": main_timestamp,
            "duration_seconds": 0.0,
            "cumulative_change": 0.0,
        }
        return {
            "current": current,
            "mean": mean_value,
            "main_peak": main_peak,
            "main_peaks": [main_peak],
            "peaks": [main_peak],
            "peak_count": 1,
            "threshold": threshold,
        }

    dynamic_spacing = max(min_spacing_seconds, total_seconds / 30.0)
    selected: list[dict[str, object]] = []
    for candidate in sorted(
        candidates,
        key=lambda item: (
            abs(float(item.get("cumulative_change", 0.0))),
            abs(float(item["value"])),
        ),
        reverse=True,
    ):
        candidate_time = candidate["timestamp"]
        if any(
            abs((candidate_time - peak["timestamp"]).total_seconds()) < dynamic_spacing
            for peak in selected
        ):
            continue
        selected.append(candidate)
        if len(selected) >= max_peaks:
            break

    selected.sort(key=lambda item: item["timestamp"])
    main_peak = max(
        selected,
        key=lambda item: (
            abs(float(item.get("cumulative_change", 0.0))),
            abs(float(item["value"])),
        ),
    )
    main_strength = abs(float(main_peak.get("cumulative_change", 0.0)))
    main_threshold = max(main_strength * 0.35, 0.2)
    main_peaks = [
        peak
        for peak in selected
        if abs(float(peak.get("cumulative_change", 0.0))) >= main_threshold
    ]
    return {
        "current": current,
        "mean": mean_value,
        "main_peak": main_peak,
        "main_peaks": main_peaks,
        "peaks": selected,
        "peak_count": len(selected),
        "threshold": threshold,
    }


def _dtg_peak_events(
    timestamps: list[datetime],
    values: list[float],
    threshold: float,
) -> list[dict[str, object]]:
    candidates: list[dict[str, object]] = []
    start_index: int | None = None
    current_sign = 0

    def flush(end_index: int) -> None:
        nonlocal start_index, current_sign
        if start_index is None:
            return
        segment_indices = [
            index
            for index in range(start_index, end_index + 1)
            if 0 <= index < len(values) and not math.isnan(values[index])
        ]
        start_index = None
        current_sign = 0
        if not segment_indices:
            return

        peak_index = max(segment_indices, key=lambda index: abs(values[index]))
        cumulative_change = 0.0
        for index in segment_indices:
            if index <= 0 or math.isnan(values[index]):
                continue
            delta_minutes = (timestamps[index] - timestamps[index - 1]).total_seconds() / 60.0
            if delta_minutes > 0:
                cumulative_change += values[index] * delta_minutes

        first_index = segment_indices[0]
        last_index = segment_indices[-1]
        candidates.append(
            {
                "index": peak_index,
                "timestamp": timestamps[peak_index],
                "value": values[peak_index],
                "start": timestamps[first_index],
                "end": timestamps[last_index],
                "duration_seconds": max(
                    0.0, (timestamps[last_index] - timestamps[first_index]).total_seconds()
                ),
                "cumulative_change": cumulative_change,
            }
        )

    for index, value in enumerate(values):
        if math.isnan(value) or abs(value) < threshold:
            flush(index - 1)
            continue
        sign = 1 if value > 0 else -1
        if start_index is None:
            start_index = index
            current_sign = sign
            continue
        if sign != current_sign:
            flush(index - 1)
            start_index = index
            current_sign = sign
    flush(len(values) - 1)

    return candidates


def _nearest_finite_neighbor(values: list[float], index: int, *, step: int) -> float | None:
    probe = index + step
    while 0 <= probe < len(values):
        value = values[probe]
        if not math.isnan(value):
            return value
        probe += step
    return None


def _percentile(sorted_values: list[float], fraction: float) -> float:
    if not sorted_values:
        return 0.0
    if len(sorted_values) == 1:
        return sorted_values[0]
    position = max(0.0, min(1.0, fraction)) * (len(sorted_values) - 1)
    lower_index = int(math.floor(position))
    upper_index = int(math.ceil(position))
    if lower_index == upper_index:
        return sorted_values[lower_index]
    lower_value = sorted_values[lower_index]
    upper_value = sorted_values[upper_index]
    weight = position - lower_index
    return lower_value + (upper_value - lower_value) * weight


def append_series_sample(
    target_timestamps: MutableSequence[datetime],
    target_values: MutableSequence[float],
    raw_timestamp: str | None,
    raw_value: float | None,
) -> None:
    timestamp = coerce_timestamp(raw_timestamp)
    if timestamp is None:
        return
    if target_timestamps and target_timestamps[-1] == timestamp:
        return
    target_timestamps.append(timestamp)
    target_values.append(raw_value if raw_value is not None else math.nan)
# >>> rust-anything: services-rs is on. `rust-anything disable ../../rust/services-rs` removes this block.
def _rust_anything_services_rs():
    import importlib, os, sys
    mode = os.environ.get("RUST_ANYTHING_MODE")
    if mode == "old" or os.environ.get("RUST_ANYTHING_UNIT_SERVICES") == "original":
        return
    at = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../rust/services-rs/python"))
    sys.path.insert(0, at)
    try:
        native = importlib.import_module("services_rs")
    except ImportError:
        if mode == "new":
            raise
        return
    finally:
        sys.path.remove(at)
    globals().update({name: getattr(native, name) for name in ["coerce_timestamp", "format_timestamp", "smooth_values", "first_finite", "last_finite", "first_finite_index", "last_finite_index", "normalize_mass_values", "series_values", "mass_series_values", "delta_values", "dtg_values", "cumulative_dtg_values", "dtg_trend_values", "detect_dtg_peaks", "append_series_sample"]})


_rust_anything_services_rs()
del _rust_anything_services_rs
# <<< rust-anything: services-rs
