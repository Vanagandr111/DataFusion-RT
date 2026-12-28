from __future__ import annotations

import logging
import math
import struct
import threading
import textwrap
import time
from datetime import datetime, timedelta
from pathlib import Path
from tkinter import Menu, Misc, ttk

import numpy as np
import matplotlib.dates as mdates
import matplotlib.ticker as mticker
from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg, NavigationToolbar2Tk
from matplotlib.figure import Figure
from matplotlib.patches import Rectangle

from app.models import MeasurementRecord
from app.services.heating_profile import (
    HeatingProfileResult,
    build_heating_profile,
    summarize_furnace_profile,
)
from app.services import fastmath
from app.services.noise_filter import (
    NoiseReductionConfig,
    apply_noise_reduction,
    auto_noise_reduction,
)
from app.services.plot_series_helpers import (
    append_series_sample,
    coerce_timestamp,
    cumulative_dtg_values as build_cumulative_dtg_values,
    detect_dtg_peaks,
    first_finite,
    first_finite_index,
    last_finite,
    last_finite_index,
    mass_series_values as build_mass_series_values,
    normalize_mass_values,
    series_values as build_series_values,
    delta_values as build_delta_values,
    dtg_values as build_dtg_values,
    smooth_values,
)
from app.services.plot_style_helpers import (
    legend_label as build_legend_label,
    sanitize_series_style,
    series_display_name,
    series_style,
)
from app.theme import PlotTheme


class LivePlotter:
    VIEW_COMBINED = "combined"
    VIEW_SPLIT = "split"
    VIEW_MASS = "mass"
    VIEW_TEMP = "temp"
    VIEW_DELTA = "delta"
    VIEW_DTG = "dtg"
    VIEW_DTG_VS_TEMP = "dtg_vs_temp"
    VIEW_DTDT = "dtdt"
    VIEW_FORECAST = "forecast"
    RANGE_SEGMENT = "segment"
    RANGE_FULL = "full"

    RENDER_LINE = "line"
    RENDER_POINTS = "points"
    RENDER_SMOOTH = "smooth"

    def __init__(self, master: Misc, max_points: int, *, plot_theme: PlotTheme, scale: float = 1.0, logger: logging.Logger | None = None) -> None:
        self.logger = logger or logging.getLogger(__name__)
        self._plot_theme = plot_theme
        self._scale = scale
        self._zoom_active = False
        self._pan_active = False
        self._view_mode = self.VIEW_COMBINED
        self._render_mode = self.RENDER_LINE
        self._points_enabled = False
        self._smooth_enabled = False
        self._dtg_abs_enabled = True
        self._normalization_enabled = False
        self._markers_enabled = False
        self._marker_indices: dict[str, int] = {}
        self._active_marker_label: str | None = None
        self._stage_analysis_enabled = False
        self._autoscale_enabled = True
        self._manual_x_seconds = 600.0
        self._manual_y_span = 250.0
        self._y_headroom = 50.0
        self._plot_range_mode = self.RANGE_FULL
        self._display_paused = False
        self._viewport_locked = False
        self._saved_xlim: tuple[float, float] | None = None
        self._saved_ylim_by_role: dict[str, tuple[float, float]] = {}
        self._sticky_y_limits: dict[str, tuple[float, float]] = {}
        self._x_pad_seconds = 2.0
        self._subplot_right_override: float | None = None
        self._subplot_resize_active = False
        self._series_style_overrides: dict[str, dict[str, object]] = {}
        self._relative_time_axis = True
        self._cursor_probe_enabled = False
        self._cursor_guides: dict[object, tuple[object, object, object]] = {}
        self._cursor_anchor_points: list[dict[str, object]] = []
        self._point_pick_callback = None
        self._time_span_pick_callback = None
        self._time_span_pick_start: datetime | None = None
        self._time_span_hover: datetime | None = None
        self._last_hover_label = ""
        self._last_hover_at = 0.0
        self._dtg_label_offsets: dict[str, tuple[float, float]] = {}
        self._dtg_label_artists: list[tuple[str, object]] = []
        self._active_dtg_label_key: str | None = None
        self._active_dtg_dragging = False
        self._dtg_deleted_peak_keys: set[str] = set()
        self._dtg_manual_markers: list[dict[str, object]] = []
        self._dtg_show_significant = True
        self._dtg_show_main_events = True
        self._dtg_mode = "decomposition"
        self._dtg_window_seconds = 60.0
        self._dtg_show_zones = True
        self._legend_locs: dict[str, object] = {}
        self._zone_label_slots: list[tuple[datetime, datetime]] = []
        self._series_visibility = {
            "mass": True,
            "dtg_raw": True,
            "dtg_cumulative": True,
            "dtg_peaks": True,
            "temperature": True,
            "thermocouple": True,
            "heating_profile": True,
        }
        self._heating_profile_enabled = False
        self._heating_profile_dirty = True
        self._heating_profile_result = HeatingProfileResult([], [], "temperature", ())
        self._display_max_points = max_points
        self._noise_reduction = NoiseReductionConfig()
        self._is_32bit_process = struct.calcsize("P") == 4

        # Буферизация для плавной отрисовки
        self._render_buffer_enabled = True
        self._render_buffer_delay_ms = 320 if self._is_32bit_process else 150
        self._render_pending = False
        self._last_render_time = 0.0
        self._draw_target_points = 1800 if self._is_32bit_process else 5000
        self._dtg_cache_key: tuple[object, ...] | None = None
        self._dtg_cache_result: dict[str, object] | None = None
        self._dtg_settings: tuple | None = None
        self._forecast = None
        self._dtg_compute_generation = 0
        # Быстрое перетаскивание: кэш фона осей для частичной перерисовки (blit).
        self._blit_bg = None
        self._blit_axes = None
        self._blit_artists: list = []
        self._dtg_compute_active = False

        self.timestamps: list[datetime] = []
        self.mass_timestamps: list[datetime] = []
        self.temperature_timestamps: list[datetime] = []
        self.thermocouple_timestamps: list[datetime] = []
        self.masses: list[float] = []
        self.temperatures: list[float] = []
        self.thermocouple_temperatures: list[float] = []

        self.container = ttk.Frame(master, style="Card.TFrame")
        self.figure = Figure(figsize=(10.4, 5.9), dpi=100)
        self.canvas = FigureCanvasTkAgg(self.figure, master=self.container)
        self.canvas_widget = self.canvas.get_tk_widget()
        self.canvas_widget.pack(fill="both", expand=True)
        self.canvas.mpl_connect("scroll_event", self._on_scroll)
        self.canvas.mpl_connect("motion_notify_event", self._on_mouse_move)
        self.canvas.mpl_connect("axes_leave_event", self._on_axes_leave)
        self.canvas.mpl_connect("button_press_event", self._on_mouse_click)
        self.canvas.mpl_connect("button_release_event", self._on_mouse_release)

        self._toolbar_host = ttk.Frame(self.container)
        self._toolbar = NavigationToolbar2Tk(self.canvas, self._toolbar_host, pack_toolbar=False)
        self._toolbar.update()

        self.ax_main = None
        self.ax_secondary = None
        self.axes: list = []
        self.apply_theme(plot_theme, scale=scale)

    def get_widget(self):
        return self.container

    @property
    def view_mode(self) -> str:
        return self._view_mode

    @property
    def render_mode(self) -> str:
        return self._render_mode

    @property
    def points_enabled(self) -> bool:
        return self._points_enabled

    @property
    def smooth_enabled(self) -> bool:
        return self._smooth_enabled

    @property
    def dtg_abs_enabled(self) -> bool:
        return self._dtg_abs_enabled

    @property
    def normalization_enabled(self) -> bool:
        return self._normalization_enabled

    @property
    def markers_enabled(self) -> bool:
        return self._markers_enabled

    @property
    def stage_analysis_enabled(self) -> bool:
        return self._stage_analysis_enabled

    @property
    def cursor_probe_enabled(self) -> bool:
        return self._cursor_probe_enabled

    @property
    def cursor_anchor_count(self) -> int:
        return len(self._cursor_anchor_points)

    @property
    def heating_profile_enabled(self) -> bool:
        return self._heating_profile_enabled

    @property
    def relative_time_axis_enabled(self) -> bool:
        return self._relative_time_axis

    @property
    def plot_range_mode(self) -> str:
        return self._plot_range_mode

    def set_max_points(self, max_points: int) -> None:
        if max_points <= 0 or max_points == self._display_max_points:
            return
        self._display_max_points = max_points
        self._request_view_render()

    def set_plot_range_mode(self, range_mode: str) -> None:
        if range_mode not in {self.RANGE_SEGMENT, self.RANGE_FULL}:
            return
        if range_mode == self._plot_range_mode:
            return
        self._plot_range_mode = range_mode
        self._viewport_locked = False
        self._saved_xlim = None
        self._request_view_render()

    def toggle_time_axis_mode(self) -> bool:
        self._relative_time_axis = not self._relative_time_axis
        self._request_view_render()
        return self._relative_time_axis

    def set_view_mode(self, view_mode: str) -> None:
        if view_mode == self._view_mode:
            return
        self._view_mode = view_mode
        if view_mode in {self.VIEW_DTG, self.VIEW_DTG_VS_TEMP}:
            self._smooth_enabled = True
            self._dtg_abs_enabled = True
            # Страхуемся от "пустого" DTG из-за скрытых серий в легенде.
            if not self._series_visibility.get("dtg_raw", False) and not self._series_visibility.get("dtg_cumulative", False):
                self._series_visibility["dtg_cumulative"] = True
            self._schedule_dtg_compute(force=True)
        self._reset_toolbar_modes()
        self._request_view_render()

    def set_render_mode(self, render_mode: str) -> None:
        if render_mode == self.RENDER_POINTS:
            self._points_enabled = True
            self._render_mode = self.RENDER_POINTS
        elif render_mode == self.RENDER_SMOOTH:
            self._smooth_enabled = True
        else:
            self._points_enabled = False
            self._render_mode = self.RENDER_LINE
        self._request_view_render()

    def toggle_points(self) -> bool:
        self._points_enabled = not self._points_enabled
        self._render_mode = self.RENDER_POINTS if self._points_enabled else self.RENDER_LINE
        self._request_view_render()
        return self._points_enabled

    def set_smoothing(self, enabled: bool) -> bool:
        if bool(self._smooth_enabled) != bool(enabled):
            self._smooth_enabled = bool(enabled)
            self._invalidate_dtg_cache()
            self._request_view_render()
        return self._smooth_enabled

    def toggle_smoothing(self) -> bool:
        self._smooth_enabled = not self._smooth_enabled
        self._invalidate_dtg_cache()
        self._request_view_render()
        return self._smooth_enabled

    def toggle_dtg_abs(self) -> bool:
        self._dtg_abs_enabled = not self._dtg_abs_enabled
        self._request_view_render()
        return self._dtg_abs_enabled

    def toggle_normalization(self) -> bool:
        self._normalization_enabled = not self._normalization_enabled
        self._invalidate_dtg_cache()
        self._request_view_render()
        return self._normalization_enabled

    def toggle_markers(self) -> bool:
        self._markers_enabled = not self._markers_enabled
        if self._markers_enabled:
            self._marker_indices.clear()
            self._ensure_marker_indices()
        else:
            self._active_marker_label = None
            self._marker_indices.clear()
        self._request_view_render()
        return self._markers_enabled

    def toggle_stage_analysis(self) -> bool:
        self._stage_analysis_enabled = not self._stage_analysis_enabled
        self._request_view_render()
        return self._stage_analysis_enabled

    def toggle_cursor_probe(self) -> bool:
        self._cursor_probe_enabled = not self._cursor_probe_enabled
        if not self._cursor_probe_enabled:
            self._hide_cursor_guides()
            self._last_hover_label = ""
        self.canvas.draw_idle()
        return self._cursor_probe_enabled

    def clear_cursor_anchors(self) -> None:
        self._cursor_anchor_points.clear()
        self._request_view_render()

    def toggle_heating_profile(self) -> bool:
        self._heating_profile_enabled = not self._heating_profile_enabled
        if self._heating_profile_enabled:
            self._series_visibility["heating_profile"] = True
            self._heating_profile_dirty = True
        self._request_view_render()
        return self._heating_profile_enabled

    def apply_series_styles(self, overrides: dict[str, dict[str, object]]) -> None:
        self._series_style_overrides = {key: self._sanitize_series_style(value) for key, value in overrides.items()}
        self._request_view_render()

    def configure_scale_mode(
        self,
        *,
        autoscale_enabled: bool,
        manual_x_seconds: float | None = None,
        manual_y_span: float | None = None,
        y_headroom: float | None = None,
    ) -> None:
        self._autoscale_enabled = autoscale_enabled
        if manual_x_seconds is not None:
            self._manual_x_seconds = max(10.0, float(manual_x_seconds))
        if manual_y_span is not None:
            self._manual_y_span = max(1.0, float(manual_y_span))
        if y_headroom is not None:
            self._y_headroom = max(0.0, float(y_headroom))
        self._viewport_locked = False
        self._sticky_y_limits.clear()
        self._request_view_render()

    @property
    def display_paused(self) -> bool:
        return self._display_paused

    def toggle_display_pause(self) -> bool:
        self._display_paused = not self._display_paused
        if self._display_paused:
            self._viewport_locked = True
            self._capture_current_viewport()
        else:
            self.resume_live_view()
        return self._display_paused

    def resume_live_view(self) -> None:
        self._display_paused = False
        self._viewport_locked = False
        self._saved_xlim = None
        self._saved_ylim_by_role.clear()
        self._sticky_y_limits.clear()
        self._request_view_render()

    def get_series_styles(self) -> dict[str, dict[str, object]]:
        result: dict[str, dict[str, object]] = {}
        for key in ("mass", "temperature", "thermocouple"):
            style = self._series_style(key)
            result[key] = {"color": style["color"], "linestyle": style["linestyle"], "linewidth": style["linewidth"]}
        return result

    def calculation_summary(self) -> dict[str, str]:
        markers = self._marker_metrics()
        dtg_summary = self._dtg_summary()
        return {
            "delta_mass": markers.get("delta_mass", "--"),
            "delta_mass_percent": markers.get("delta_mass_percent", "--"),
            "delta_temperature": markers.get("delta_temperature", "--"),
            "delta_time": markers.get("delta_time", "--"),
            "max_dtg": self._dtg_extreme(),
            "mean_dtg": dtg_summary["mean_dtg"],
            "main_peak_dtg": dtg_summary["main_peak_dtg"],
            "dtg_peak_count": dtg_summary["dtg_peak_count"],
            "dtg_peak_list": dtg_summary["dtg_peak_list"],
            "stage_range": self._stage_window(),
        }

    def furnace_summary(self) -> dict[str, str]:
        # В отчёте сводка печи должна считаться всегда, даже если линия профиля
        # нагрева скрыта в UI. Поэтому строим профиль напрямую по данным камеры.
        result = build_heating_profile(
            list(self.temperature_timestamps),
            list(self.temperatures),
            source_series="temperature",
        )
        summary = summarize_furnace_profile(result)
        if not result.has_data or not result.timestamps:
            return summary
        start_index = result.start_index if result.start_index is not None else 0
        peak_index = result.peak_index if result.peak_index is not None else len(result.timestamps) - 1
        stable_index = result.stable_index
        cooldown_index = result.cooldown_index
        summary["heat_start"] = self._format_summary_timestamp(result.timestamps[start_index])
        summary["peak_time"] = self._format_summary_timestamp(result.timestamps[peak_index])
        summary["cooldown_start"] = (
            self._format_summary_timestamp(result.timestamps[cooldown_index])
            if cooldown_index is not None
            else "идёт анализ"
        )
        summary["stable_time"] = (
            self._format_summary_timestamp(result.timestamps[stable_index])
            if stable_index is not None
            else "идёт анализ"
        )
        summary["dtdt_line"] = self._dtdt_report_line()
        return summary

    def _dtdt_report_line(self) -> str:
        """Строка отчёта: скорость нагрева (средняя, максимум, установившаяся)."""
        try:
            stamps = list(self.temperature_timestamps)
            temps = list(self.temperatures)
            if len(stamps) < 3:
                return "Скорость нагрева dT/dt: --"
            values = self._dtg_values(stamps, temps, smooth=None)
            finite = [(s, v) for s, v in zip(stamps, values) if not math.isnan(v)]
            if not finite:
                return "Скорость нагрева dT/dt: --"
            nums = [v for _, v in finite]
            avg = sum(nums) / len(nums)
            peak = max(nums)
            # Установившаяся: последняя четверть записи, медиана
            tail = sorted(v for _, v in finite[int(len(finite) * 0.75):])
            steady = tail[len(tail) // 2] if tail else avg
            return "Скорость нагрева dT/dt: средняя %.2f °C/мин | макс. %.2f °C/мин | установившаяся %.2f °C/мин" % (avg, peak, steady)
        except Exception:
            return "Скорость нагрева dT/dt: --"

    # ------------------------------------------------------------------
    # Кинетика изотермии: фазы по DTG + константы скорости стадий.
    # Метод многостадийной модели (Аррениус): при постоянной температуре
    # A и E неразделимы, поэтому считаем k, вклады стадий и время полураспада.
    # ------------------------------------------------------------------

    def kinetics_summary(self) -> list[tuple[str, str, list[tuple[str, str, str]]]]:
        """Секции отчёта «Кинетика»: фазы процесса и константы скорости."""
        key = None
        try:
            if len(self.mass_timestamps) > 1:
                key = (
                    len(self.mass_timestamps),
                    str(self.mass_timestamps[0]),
                    str(self.mass_timestamps[-1]),
                    round(float(self.masses[-1]), 4),
                )
        except Exception:
            key = None
        cached = getattr(self, "_kinetics_cache", None)
        if cached is not None and cached[0] == key:
            return cached[1]
        sections = self._kinetics_sections()
        try:
            self._kinetics_cache = (key, sections)
        except Exception:
            pass
        return sections

    @staticmethod
    def _kinetics_fit_exp(x: np.ndarray, y: np.ndarray) -> tuple[float, float, float]:
        """m = m0*exp(-k x) + C*(1-exp(-k x)); k по сетке, C аналитически.
        Возвращает (СКО, k [1/мин], C)."""
        if len(x) < 4:
            return (float("nan"), float("nan"), float("nan"))
        m0 = float(y[0])
        best: tuple[float, float, float] | None = None
        for k in np.logspace(-4, -0.7, 500):
            e = np.exp(-k * x)
            den = float(np.sum((1.0 - e) ** 2))
            if den <= 1e-12:
                continue
            c = float(np.sum((y - m0 * e) * (1.0 - e)) / den)
            pred = m0 * e + c * (1.0 - e)
            rms = float(np.sqrt(np.mean((y - pred) ** 2)))
            if best is None or rms < best[0]:
                best = (rms, float(k), c)
        if best is None:
            return (float("nan"), float("nan"), float("nan"))
        return best

    @staticmethod
    def _kinetics_fit_two(
        x: np.ndarray, y: np.ndarray
    ) -> tuple[float, float, float, tuple[float, float, float]]:
        """m = C + D1*exp(-k1 x) + D2*exp(-k2 x); k по сетке, C/D1/D2 -- lstsq.
        Возвращает (СКО, k1, k2, (C, D1, D2))."""
        if len(x) < 20:
            return (float("nan"), float("nan"), float("nan"), (float("nan"),) * 3)
        best: tuple[float, float, float, tuple[float, float, float]] | None = None
        for k1 in np.logspace(-2.3, -0.6, 45):
            e1 = np.exp(-k1 * x)
            for k2 in np.logspace(-3.4, -1.6, 45):
                e2 = np.exp(-k2 * x)
                design = np.column_stack([np.ones_like(x), e1, e2])
                coef, *_ = np.linalg.lstsq(design, y, rcond=None)
                rms = float(np.sqrt(np.mean((y - design @ coef) ** 2)))
                if best is None or rms < best[0]:
                    best = (
                        rms,
                        float(k1),
                        float(k2),
                        (float(coef[0]), float(coef[1]), float(coef[2])),
                    )
        if best is None:
            return (float("nan"), float("nan"), float("nan"), (float("nan"),) * 3)
        return best

    @staticmethod
    def _kinetics_subsample(x: np.ndarray, y: np.ndarray, limit: int = 600):
        if len(x) <= limit:
            return x, y
        idx = np.linspace(0, len(x) - 1, limit).astype(int)
        return x[idx], y[idx]

    @staticmethod
    def _kinetics_half_life(k: float) -> str:
        if not math.isfinite(k) or k <= 0:
            return "--"
        minutes = math.log(2) / k
        if minutes >= 120:
            return f"{minutes / 60:.1f} ч"
        if minutes >= 1:
            return f"{minutes:.1f} мин"
        return f"{minutes * 60:.0f} с"

    def _kinetics_sections(self) -> list[tuple[str, str, list[tuple[str, str, str]]]]:
        def fmt(seconds: float) -> str:
            total = max(0, int(round(seconds)))
            return f"{total // 3600}:{(total % 3600) // 60:02d}:{total % 60:02d}"

        try:
            times: list[datetime] = []
            values_list: list[float] = []
            for raw_ts, raw_val in zip(self.mass_timestamps, self.masses):
                ts = coerce_timestamp(raw_ts)
                if not isinstance(ts, datetime):
                    continue
                try:
                    val = float(raw_val)
                except Exception:
                    continue
                if math.isnan(val):
                    continue
                times.append(ts)
                values_list.append(val)
        except Exception:
            times, values_list = [], []

        title = "Кинетика (стадии и константы скорости)"
        hint = (
            "Фазы найдены по скорости DTG, для каждой стадии подобрана скорость "
            "экспоненциального затухания — метод многостадийной модели."
        )
        if len(times) < 60:
            return [
                (
                    title,
                    hint,
                    [
                        (
                            "Статус",
                            "данных недостаточно",
                            "Нужно не меньше часа непрерывной записи весов: тогда видны фазы процесса и их скорости.",
                        )
                    ],
                )
            ]

        t0 = times[0]
        t_minutes = np.array([(ts - t0).total_seconds() / 60.0 for ts in times])
        t_seconds = np.array([(ts - t0).total_seconds() for ts in times])
        values = np.array(values_list)
        n = len(values)

        # тренд DTG: окно настроек (по умолчанию 60 с) + сглаживание 5 точками
        window_min = max(5.0, float(getattr(self, "_dtg_window_seconds", 60.0))) / 60.0
        trend = np.full(n, np.nan)
        for i in range(n):
            j = int(np.searchsorted(t_minutes, t_minutes[i] - window_min, side="right")) - 1
            if j >= 0 and t_minutes[i] > t_minutes[j]:
                trend[i] = (values[i] - values[j]) / (t_minutes[i] - t_minutes[j])
        valid = ~np.isnan(trend)
        if int(valid.sum()) < 10:
            return [(title, hint, [("Статус", "нет данных DTG", "Скорость массы не посчиталась по текущей записи.")])]
        trend_s = np.convolve(np.where(np.isnan(trend), 0.0, trend), np.ones(5) / 5.0, mode="same")

        peak_abs = float(np.nanmax(np.abs(trend_s)))
        if not math.isfinite(peak_abs) or peak_abs <= 0:
            return [(title, hint, [("Статус", "нет изменений массы", "Масса не менялась — кинетика не определяется.")])]
        th1 = max(0.02, 0.25 * peak_abs)
        th2 = max(0.005, 0.05 * peak_abs)
        i_pk = int(np.nanargmax(np.abs(trend_s)))
        below1 = [i for i in range(i_pk + 1, n) if abs(trend_s[i]) <= th1]
        i1 = below1[0] if below1 else n - 1
        if i1 <= i_pk:
            i1 = min(i_pk + 1, n - 1)

        # средняя рабочая температура камеры
        temp_mean = float("nan")
        try:
            temps = [float(v) for v in self.temperatures if not math.isnan(float(v))]
            if temps:
                skip = len(temps) // 10
                tail = temps[skip:] if len(temps) - skip >= 10 else temps
                temp_mean = float(sum(tail) / len(tail))
        except Exception:
            temp_mean = float("nan")

        base = float(values[0])

        def pct(v: float) -> str:
            return f"{100.0 * v / base:.2f} %"

        def k_txt(k: float) -> str:
            if not math.isfinite(k) or k <= 0:
                return "k = --"
            return f"k = {k:.4f} 1/мин | t½ = {self._kinetics_half_life(k)}"

        specs: list[tuple[str, str, str]] = [
            (
                "Что такое k",
                "1/мин",
                "Константа скорости: насколько быстро идёт стадия при постоянной температуре. "
                "За каждую минуту остаток стадии уменьшается в e ≈ 2.7 раза. Чем больше k, тем быстрее идёт стадия.",
            ),
            (
                "Время полураспада t½",
                "0.693 / k",
                "За сколько остаток стадии уменьшается вдвое: k = 0.07 1/мин — примерно каждые 10 минут.",
            ),
            (
                "Рабочая температура",
                f"{temp_mean:.1f} °C" if math.isfinite(temp_mean) else "--",
                "Средняя температура печи в рабочей части записи — при ней и посчитаны все k.",
            ),
            (
                "Потеря массы за опыт",
                f"{base - float(values[-1]):.3f} г ({pct(base - float(values[-1]))})",
                "Изменение массы от начала записи до конца.",
            ),
        ]

        # --- фаза 1: сушка (по затухающей части после пика скорости) ---
        loss_dry = float(values[0] - values[i1]) if i1 > 0 else 0.0
        k_dry = float("nan")
        if 0 < i_pk < i1 - 8 and loss_dry > 0.001:
            x = t_minutes[i_pk : i1 + 1] - t_minutes[i_pk]
            y = values[i_pk : i1 + 1]
            xs, ys = self._kinetics_subsample(x, y)
            _rms_dry, k_dry, _c_dry = self._kinetics_fit_exp(xs, ys)
        if loss_dry > 0.001:
            specs.append(
                (
                    "Фаза 1 — влага (сушка)",
                    f"{fmt(t_seconds[0])}..{fmt(t_seconds[i1])} | {loss_dry:.3f} г ({pct(loss_dry)})",
                    "Влага уходит первой; её исключают из кинетики разложения (как в статье), "
                    "здесь — только границы и потери.",
                )
            )
            specs.append(
                (
                    "  скорость сушки",
                    k_txt(k_dry),
                    "Подобрана по затухающей части после пика скорости: кривая сушки сначала набирает "
                    "скорость (прогрев/диффузия), поэтому целиком одной экспонентой она не описывается.",
                )
            )

        # --- фаза 2+3: две скорости после сушки ---
        tail_loss = float(values[i1] - values[-1])
        k1 = k2 = float("nan")
        D1 = D2 = C = float("nan")
        rms_model = float("nan")
        if tail_loss > 0.001 and n - i1 >= 30:
            x = t_minutes[i1:] - t_minutes[i1]
            y = values[i1:]
            xs, ys = self._kinetics_subsample(x, y)
            rms_model, k1, k2, (C, D1, D2) = self._kinetics_fit_two(xs, ys)
            if math.isfinite(k1) and math.isfinite(k2) and k2 > k1:
                k1, k2 = k2, k1
                D1, D2 = D2, D1
            specs.append(
                (
                    "Фаза 2 — быстрый остаток после сушки",
                    f"{k_txt(k1)} | вклад {D1:.3f} г ({pct(D1)})" if math.isfinite(k1) else "k = --",
                    "Быстрая составляющая: хвост высыхания и лёгкие летучие. "
                    "Вклад — сколько массы уходит именно с этой скоростью.",
                )
            )
            specs.append(
                (
                    "Фаза 3 — медленная деструкция",
                    f"{k_txt(k2)} | вклад {D2:.3f} г ({pct(D2)})" if math.isfinite(k2) else "k = --",
                    "Основная медленная реакция при рабочей температуре: может идти часами и "
                    "обычно ещё не заканчивается к концу опыта.",
                )
            )
            if math.isfinite(rms_model):
                specs.append(
                    (
                        "Качество модели",
                        f"СКО {rms_model * 1000:.1f} мг",
                        "Среднее отклонение модели от точек. На уровне шума весов (шаг 1 мг) — "
                        "модель описывает данные хорошо.",
                    )
                )
            if math.isfinite(C):
                specs.append(
                    (
                        "Прогноз при продолжении опыта",
                        f"{C:.3f} г",
                        "Куда пойдёт масса по модели (асимптота). Это расчёт, а не измерение.",
                    )
                )
        elif i1 >= n - 1:
            specs.append(
                (
                    "Фаза после сушки",
                    "не обнаружена",
                    "Скорость массы после активной сушки не превышает шум — отдельной стадии нет.",
                )
            )

        energy_specs: list[tuple[str, str, str]] = [
            (
                "Энергия активации E",
                "не определяется",
                "Закон Аррениуса k = A·exp(−E/(R·T)) связывает скорость с температурой: чтобы посчитать E, "
                "нужны k при РАЗНЫХ температурах. Сейчас все данные при одной T — наклон посчитать не из чего.",
            ),
            (
                "Как получить E",
                "серия изотерм (напр. 230/250/270 °C)",
                "По одной изотерме на температуру -> три значения k -> график ln k от 1/T -> прямая, "
                "E = −tg·R. Для сравнения: у древесины из статьи E = 0.2..3.9·10⁵ Дж/моль.",
            ),
        ]
        return [
            (title, hint, specs),
            ("Энергия активация E", "Почему по одной температуре она не считается и как её получить.", energy_specs),
        ]

    def set_noise_reduction(self, config: NoiseReductionConfig) -> None:
        self._noise_reduction = config
        self._heating_profile_dirty = True
        self._invalidate_dtg_cache()
        self._request_view_render()

    def configure_dtg_options(
        self,
        *,
        mode: str | None = None,
        window_seconds: float | None = None,
        show_zones: bool | None = None,
        show_significant_peaks: bool | None = None,
        show_main_events: bool | None = None,
    ) -> None:
        if mode in {"decomposition", "bertin"}:
            self._dtg_mode = mode
        if window_seconds is not None:
            self._dtg_window_seconds = max(5.0, float(window_seconds))
        if show_zones is not None:
            self._dtg_show_zones = bool(show_zones)
        if show_significant_peaks is not None:
            self._dtg_show_significant = bool(show_significant_peaks)
            self._series_visibility["dtg_peaks"] = bool(show_significant_peaks)
        if show_main_events is not None:
            self._dtg_show_main_events = bool(show_main_events)
        self._invalidate_dtg_cache()
        self._request_view_render()

    def noise_reduction_config(self) -> NoiseReductionConfig:
        return self._noise_reduction

    def auto_configure_noise_reduction(self, target_series: str = "all") -> NoiseReductionConfig:
        config = auto_noise_reduction(self._series_for_noise_target(target_series))
        config.target_series = target_series
        self.set_noise_reduction(config)
        return config

    def _series_for_noise_target(self, target_series: str) -> list[float]:
        if target_series == "mass":
            return list(self.masses)
        if target_series == "temperature":
            return list(self.temperatures)
        if target_series == "thermocouple":
            return list(self.thermocouple_temperatures)
        return [
            value
            for series in (
                self.masses,
                self.temperatures,
                self.thermocouple_temperatures,
            )
            for value in series
        ]

    def begin_point_pick(self, callback) -> None:
        self._point_pick_callback = callback
        self._time_span_pick_callback = None
        self._time_span_pick_start = None
        self._time_span_hover = None

    def begin_time_span_pick(self, callback) -> None:
        self._time_span_pick_callback = callback
        self._point_pick_callback = None
        self._time_span_pick_start = None
        self._time_span_hover = None
        self._request_view_render()

    def cancel_interactive_pick(self) -> None:
        self._point_pick_callback = None
        self._time_span_pick_callback = None
        self._time_span_pick_start = None
        self._time_span_hover = None
        self._blit_finish()
        self._request_view_render()

    def sync_marker_a_to_timestamp(self, raw_timestamp: str | None) -> None:
        self._sync_marker_to_timestamp("A", raw_timestamp)

    def sync_marker_b_to_timestamp(self, raw_timestamp: str | None) -> None:
        self._sync_marker_to_timestamp("B", raw_timestamp)

    def _sync_marker_to_timestamp(self, label: str, raw_timestamp: str | None) -> None:
        if not raw_timestamp or not self.mass_timestamps:
            return
        target = self._coerce_datetime(raw_timestamp)
        if target is None:
            return
        candidates = [
            (index, abs((timestamp - target).total_seconds()))
            for index, timestamp in enumerate(self.mass_timestamps)
            if index < len(self.masses) and not math.isnan(self.masses[index])
        ]
        if not candidates:
            return
        self._marker_indices[label] = min(candidates, key=lambda item: item[1])[0]
        if self._markers_enabled:
            self._request_view_render()

    def update(self, record: MeasurementRecord, *, render: bool = True) -> None:
        timestamp = self._coerce_datetime(record.timestamp)
        if timestamp is None:
            return
        self.timestamps.append(timestamp)
        base_ts = record.timestamp
        self._append_series_sample(
            self.mass_timestamps,
            self.masses,
            record.mass_timestamp or base_ts,
            record.mass,
        )
        previous_temp_points = len(self.temperature_timestamps)
        previous_thermocouple_points = len(self.thermocouple_timestamps)
        self._append_series_sample(
            self.temperature_timestamps,
            self.temperatures,
            record.furnace_pv_timestamp or base_ts,
            record.furnace_pv,
        )
        self._append_series_sample(
            self.thermocouple_timestamps,
            self.thermocouple_temperatures,
            record.furnace_sv_timestamp or base_ts,
            record.furnace_sv,
        )
        if len(self.temperature_timestamps) != previous_temp_points or len(self.thermocouple_timestamps) != previous_thermocouple_points:
            self._heating_profile_dirty = True
        self._invalidate_dtg_cache()
        if self._view_mode == self.VIEW_DTG:
            self._schedule_dtg_compute()
        if not render:
            return
        self._request_view_render()

    def _request_view_render(self) -> None:
        if self._display_paused:
            return
        # Буферизованная отрисовка для плавности
        if self._render_buffer_enabled:
            current_time = time.time()
            time_since_last_render = (current_time - self._last_render_time) * 1000

            if time_since_last_render < self._render_buffer_delay_ms:
                # Запланировать отрисовку через задержку
                if not self._render_pending:
                    self._render_pending = True
                    remaining_delay = max(1, int(self._render_buffer_delay_ms - time_since_last_render))
                    self.canvas.get_tk_widget().after(remaining_delay, self._execute_buffered_render)
            else:
                # Достаточно времени прошло, рисуем сразу
                self._execute_buffered_render()
            return
        self._render_current_view()

    def _execute_buffered_render(self) -> None:
        """Выполняет отложенную отрисовку графика."""
        self._render_pending = False
        self._last_render_time = time.time()
        if not self._display_paused:
            self._render_current_view()

    def extend(self, records: list[MeasurementRecord]) -> None:
        if not records:
            return
        for record in records:
            self.update(record, render=False)
        if self._view_mode == self.VIEW_DTG:
            # Без force: если данные только дописаны, кэш досчитает хвост.
            self._schedule_dtg_compute()
        self._render_current_view()

    def clear(self) -> None:
        self.timestamps.clear()
        self.mass_timestamps.clear()
        self.temperature_timestamps.clear()
        self.thermocouple_timestamps.clear()
        self.masses.clear()
        self.temperatures.clear()
        self.thermocouple_temperatures.clear()
        self._invalidate_dtg_cache()
        self._heating_profile_dirty = True
        self._heating_profile_result = HeatingProfileResult([], [], "temperature", ())
        self._cursor_anchor_points.clear()
        self._marker_indices.clear()
        self._active_marker_label = None
        self._render_current_view()

    def set_series_visible(self, series_key: str, visible: bool) -> None:
        if series_key in self._series_visibility:
            self._series_visibility[series_key] = visible
            self._request_view_render()

    def is_series_visible(self, series_key: str) -> bool:
        return bool(self._series_visibility.get(series_key, True))

    def legend_items(self) -> list[dict[str, object]]:
        items: list[dict[str, object]] = []
        for key in self.available_series_keys():
            style = self._series_style(key)
            items.append({"key": key, "label": self._series_display_name(key), "color": style["color"], "linestyle": style["linestyle"], "linewidth": style["linewidth"], "visible": self.is_series_visible(key)})
        return items

    def available_series_keys(self) -> list[str]:
        if self._view_mode == self.VIEW_DTG:
            return ["dtg_raw", "dtg_cumulative", "dtg_peaks"]
        if self._view_mode == self.VIEW_DTDT:
            return ["temperature", "thermocouple"]
        if self._view_mode == self.VIEW_FORECAST:
            return ["forecast_fact", "forecast_midilli", "forecast_avrami", "forecast_bounds"]
        if self._view_mode == self.VIEW_MASS:
            return ["mass"]
        if self._view_mode in {self.VIEW_TEMP, self.VIEW_DELTA}:
            keys = ["temperature", "thermocouple"]
            if self._view_mode != self.VIEW_DELTA and self._has_visible_heating_profile():
                keys.append("heating_profile")
            return keys
        keys = ["mass", "temperature", "thermocouple"]
        if self._has_visible_heating_profile():
            keys.append("heating_profile")
        return keys

    def apply_theme(self, plot_theme: PlotTheme, *, scale: float | None = None) -> None:
        self._plot_theme = plot_theme
        if scale is not None:
            self._scale = scale
        self._render_current_view()

    def toggle_zoom(self) -> bool:
        if self._pan_active:
            self._toolbar.pan()
            self._pan_active = False
        self._viewport_locked = True
        self._capture_current_viewport()
        self._toolbar.zoom()
        self._zoom_active = not self._zoom_active
        return self._zoom_active

    def toggle_pan(self) -> bool:
        if self._zoom_active:
            self._toolbar.zoom()
            self._zoom_active = False
        self._viewport_locked = True
        self._capture_current_viewport()
        self._toolbar.pan()
        self._pan_active = not self._pan_active
        return self._pan_active

    def zoom_in(self) -> None:
        self._zoom_axes(0.8)

    def zoom_out(self) -> None:
        self._zoom_axes(1.25)

    def reset_view(self) -> None:
        self._reset_toolbar_modes()
        self._viewport_locked = False
        self._saved_xlim = None
        self._saved_ylim_by_role.clear()
        self._sticky_y_limits.clear()
        self._toolbar.home()
        self.autoscale(draw=True)

    def autoscale(self, *, draw: bool = True) -> None:
        if not self.axes:
            return
        self._viewport_locked = False
        self._saved_xlim = None
        self._saved_ylim_by_role.clear()
        self._sticky_y_limits.clear()
        for axis in self.axes:
            axis.relim()
        self._apply_scale_limits()
        if draw:
            self.canvas.draw_idle()

    def save_image(self, destination: Path) -> None:
        destination.parent.mkdir(parents=True, exist_ok=True)
        self.figure.savefig(destination, dpi=160, bbox_inches="tight")

    def close(self) -> None:
        try:
            self.canvas.get_tk_widget().destroy()
        except Exception:
            self.logger.debug("Ignoring plot widget close error.", exc_info=True)

    def _invalidate_dtg_cache(self) -> None:
        self._dtg_cache_key = None
        self._dtg_cache_result = None
        self._dtg_settings = None
        self._dtg_compute_generation += 1

    def set_forecast(self, forecast: dict | None) -> None:
        """Данные кинетического прогноза для отрисовки гладкой DTG модели."""
        self._forecast = forecast
        self._request_view_render()

    def forecast(self) -> dict | None:
        return self._forecast

    def _current_dtg_cache_key(self) -> tuple[object, ...]:
        last_mass_time = self.mass_timestamps[-1] if self.mass_timestamps else None
        last_mass_value = self.masses[-1] if self.masses else None
        noise = self._noise_reduction
        return (
            len(self.mass_timestamps),
            last_mass_time,
            last_mass_value,
            self._smooth_enabled,
            self._normalization_enabled,
            noise.enabled,
            noise.median_window,
            noise.spike_threshold,
            noise.step_threshold,
            noise.target_series,
        )

    def _dtg_settings_key(self) -> tuple:
        noise = self._noise_reduction
        return (
            self._smooth_enabled,
            self._normalization_enabled,
            float(self._dtg_window_seconds),
            noise.enabled,
            noise.median_window,
            noise.spike_threshold,
            noise.step_threshold,
            noise.target_series,
        )

    def _dtg_extend_info(self) -> tuple[bool, int]:
        """Можно ли досчитать только хвост: данные дописаны, настройки те же."""
        cached = self._dtg_cache_result
        if cached is None or self._dtg_settings != self._dtg_settings_key():
            return (False, 0)
        n_old = len(cached.get("timestamps", ()))
        total = len(self.mass_timestamps)
        if n_old == 0 or total <= n_old:
            return (False, 0)
        if len(cached.get("masses_raw", ())) != n_old:
            return (False, 0)
        if self.mass_timestamps[n_old - 1] != cached["timestamps"][-1]:
            return (False, 0)
        if self.masses[n_old - 1] != cached["masses_raw"][-1]:
            return (False, 0)
        return (True, n_old)

    def _prepare_mass_series(self, masses: list[float], baseline: float | None):
        noise = self._noise_reduction
        filtered = (
            apply_noise_reduction(list(masses), noise)
            if noise.target_series in {"all", "mass"}
            else list(masses)
        )
        if self._normalization_enabled:
            base = baseline if baseline is not None else first_finite(filtered)
            if base in (None, 0.0):
                values = list(filtered)
            else:
                values = [math.nan if math.isnan(v) else (v / base) * 100.0 for v in filtered]
        else:
            values = list(filtered)
        if self._smooth_enabled:
            values = smooth_values(values)
        return filtered, values

    def _build_dtg_result(self, timestamps: list, masses: list) -> dict:
        baseline = first_finite(masses) if self._normalization_enabled else None
        filtered, mass_values = self._prepare_mass_series(masses, baseline)
        raw_values = build_cumulative_dtg_values(timestamps, mass_values, window_seconds=self._dtg_window_seconds, smooth=False)
        trend_values = build_cumulative_dtg_values(
            timestamps,
            mass_values,
            window_seconds=self._dtg_window_seconds,
            smooth=self._smooth_enabled,
        )
        return {
            "timestamps": timestamps,
            "masses_raw": masses,
            "filtered": filtered,
            "mass_values": mass_values,
            "raw_values": raw_values,
            "trend_values": trend_values,
            "analysis": detect_dtg_peaks(timestamps, trend_values),
        }

    def _extend_dtg_result(self, n_old: int) -> dict:
        """Досчитывает хвост: старые точки берутся из кэша, новые считаются с прогревом."""
        cached = self._dtg_cache_result
        timestamps = list(self.mass_timestamps)
        masses = list(self.masses)
        start = n_old
        while start > 0 and (timestamps[n_old] - timestamps[start - 1]).total_seconds() < 65.0:
            start -= 1
        start = max(0, start - 12)
        baseline = first_finite(masses) if self._normalization_enabled else None
        seg_ts = timestamps[start:]
        seg_m = masses[start:]
        filtered_seg, mass_values_seg = self._prepare_mass_series(seg_m, baseline)
        raw_seg = build_cumulative_dtg_values(seg_ts, mass_values_seg, window_seconds=self._dtg_window_seconds, smooth=False)
        trend_seg = build_cumulative_dtg_values(
            seg_ts,
            mass_values_seg,
            window_seconds=self._dtg_window_seconds,
            smooth=self._smooth_enabled,
        )
        keep = n_old - start
        trend_values = list(cached["trend_values"]) + trend_seg[keep:]
        return {
            "timestamps": timestamps,
            "masses_raw": masses,
            "filtered": list(cached["filtered"]) + filtered_seg[keep:],
            "mass_values": list(cached["mass_values"]) + mass_values_seg[keep:],
            "raw_values": list(cached["raw_values"]) + raw_seg[keep:],
            "trend_values": trend_values,
            "analysis": detect_dtg_peaks(timestamps, trend_values),
        }

    def _schedule_dtg_compute(self, *, force: bool = False) -> None:
        if not force and self._dtg_compute_active:
            return
        cache_key = self._current_dtg_cache_key()
        if not force and self._dtg_cache_key == cache_key and self._dtg_cache_result is not None:
            return
        extend_ok, n_old = (False, 0) if force else self._dtg_extend_info()
        generation = self._dtg_compute_generation
        timestamps = list(self.mass_timestamps)
        masses = list(self.masses)
        smooth_enabled = self._smooth_enabled
        normalization_enabled = self._normalization_enabled
        noise_reduction = self._noise_reduction
        settings_key = self._dtg_settings_key()
        self._dtg_compute_active = True

        def worker() -> None:
            try:
                if extend_ok:
                    result = self._extend_dtg_result(n_old)
                else:
                    filtered = apply_noise_reduction(
                        list(masses),
                        noise_reduction,
                    ) if noise_reduction.target_series in {"all", "mass"} else list(masses)
                    mass_values = build_mass_series_values(
                        filtered,
                        normalized=normalization_enabled,
                        smooth=smooth_enabled,
                    )
                    raw_values = build_cumulative_dtg_values(timestamps, mass_values, window_seconds=self._dtg_window_seconds, smooth=False)
                    trend_values = build_cumulative_dtg_values(
                        timestamps,
                        mass_values,
                        window_seconds=self._dtg_window_seconds,
                        smooth=smooth_enabled,
                    )
                    analysis = detect_dtg_peaks(timestamps, trend_values)
                    result = {
                        "timestamps": timestamps,
                        "masses_raw": masses,
                        "filtered": filtered,
                        "mass_values": mass_values,
                        "raw_values": raw_values,
                        "trend_values": trend_values,
                        "analysis": analysis,
                    }
            except Exception as exc:
                result = {"error": exc}

            def finish() -> None:
                self._dtg_compute_active = False
                if "error" in result:
                    self.logger.exception("DTG background computation failed.", exc_info=result["error"])
                    return
                # Ключ берём тот, с которым считали: иначе результат, посчитанный
                # без сглаживания, был бы помечен как актуальный для новых настроек.
                self._dtg_cache_key = cache_key
                self._dtg_cache_result = result
                self._dtg_settings = settings_key
                if self._display_paused:
                    return
                if generation != self._dtg_compute_generation:
                    if self._view_mode in {self.VIEW_DTG, self.VIEW_DTG_VS_TEMP}:
                        self._request_view_render()
                    return
                if self._view_mode in {self.VIEW_DTG, self.VIEW_DTG_VS_TEMP}:
                    self._request_view_render()

            try:
                self.canvas.get_tk_widget().after(0, finish)
            except Exception:
                self._dtg_compute_active = False

        threading.Thread(
            target=worker,
            name="labforge-dtg-cache",
            daemon=True,
        ).start()

    def request_dtg_prepare(self, *, force: bool = False) -> None:
        self._schedule_dtg_compute(force=force)

    def dtg_compute_state(self) -> dict[str, bool]:
        cache_key = self._current_dtg_cache_key()
        ready = (
            self._dtg_cache_key == cache_key
            and self._dtg_cache_result is not None
            and not self._dtg_compute_active
        )
        return {
            "active": bool(self._dtg_compute_active),
            "ready": bool(ready),
        }

    def cancel_pending_dtg_compute(self) -> None:
        # Поток завершится сам, но его результат больше не будет считаться актуальным.
        self._dtg_compute_generation += 1
        self._dtg_compute_active = False

    def _get_dtg_result(self) -> dict[str, object] | None:
        cache_key = self._current_dtg_cache_key()
        if self._dtg_cache_key == cache_key and self._dtg_cache_result is not None:
            return self._dtg_cache_result
        if self._dtg_cache_result is not None or self._dtg_compute_active:
            # настройки поменялись (например, сглаживание): считаем сразу, без гонки потоков
            try:
                result = self._compute_dtg_result_sync()
                self._dtg_cache_key = cache_key
                self._dtg_settings = self._dtg_settings_key()
                self._dtg_cache_result = result
                return result
            except Exception:
                self.logger.debug("sync dtg compute failed", exc_info=True)
        self._schedule_dtg_compute(force=self._dtg_cache_result is None)
        return self._dtg_cache_result

    def _compute_dtg_result_sync(self) -> dict[str, object]:
        timestamps = list(self.mass_timestamps)
        masses = list(self.masses)
        noise_reduction = self._noise_reduction
        filtered = apply_noise_reduction(
            list(masses),
            noise_reduction,
        ) if noise_reduction.target_series in {"all", "mass"} else list(masses)
        mass_values = build_mass_series_values(
            filtered,
            normalized=self._normalization_enabled,
            smooth=self._smooth_enabled,
        )
        raw_values = build_cumulative_dtg_values(timestamps, mass_values, window_seconds=self._dtg_window_seconds, smooth=False)
        trend_values = build_cumulative_dtg_values(
            timestamps,
            mass_values,
            window_seconds=self._dtg_window_seconds,
            smooth=self._smooth_enabled,
        )
        analysis = detect_dtg_peaks(timestamps, trend_values)
        return {
            "timestamps": timestamps,
            "mass_values": mass_values,
            "raw_values": raw_values,
            "trend_values": trend_values,
            "analysis": analysis,
        }

    def _render_current_view(self) -> None:
        if self._viewport_locked:
            self._capture_current_viewport()
        self.figure.clear()
        self.axes = []
        self.ax_main = None
        self.ax_secondary = None
        self._cursor_guides.clear()
        self._dtg_label_artists.clear()
        if self._view_mode == self.VIEW_COMBINED:
            self._draw_combined_view()
        elif self._view_mode == self.VIEW_SPLIT:
            self._draw_split_view()
        elif self._view_mode == self.VIEW_MASS:
            self._draw_single_view(series="mass")
        elif self._view_mode == self.VIEW_TEMP:
            self._draw_single_view(series="temp")
        elif self._view_mode == self.VIEW_DTG:
            self._draw_dtg_view()
        elif self._view_mode == self.VIEW_DTG_VS_TEMP:
            self._draw_dtg_vs_temp_view()
        elif self._view_mode == self.VIEW_DTDT:
            self._draw_dtdt_view()
        elif self._view_mode == self.VIEW_FORECAST:
            self._draw_forecast_view()
        else:
            self._draw_delta_view()
        right_margin = self._subplot_right_override or (
            0.78 if self._view_mode == self.VIEW_DTG else 0.9
        )
        self.figure.subplots_adjust(
            left=0.08,
            right=right_margin,
            top=0.93,
            bottom=0.08,
            hspace=0.12,
        )
        if self._viewport_locked:
            self._apply_saved_viewport()
        self._restore_hover_guides()
        self.canvas.draw_idle()

    def _draw_combined_view(self) -> None:
        ax_mass = self.figure.add_subplot(111)
        ax_temp = ax_mass.twinx()
        self.axes = [ax_mass, ax_temp]
        self.ax_main = ax_mass
        self.ax_secondary = ax_temp
        self._set_axis_role(ax_mass, "mass")
        self._set_axis_role(ax_temp, "temp")
        self._style_axis(ax_mass, ylabel=self._mass_axis_label(), color=self._plot_theme.mass_label)
        self._style_axis(ax_temp, ylabel="Температура (°C)", color=self._plot_theme.temp_label, secondary=True)
        ax_mass.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        handles = []
        mass_values = self.mass_series_values()
        temp_values = self._series_values(list(self.temperatures), series_key="temperature")
        sv_values = self._series_values(list(self.thermocouple_temperatures), series_key="thermocouple")
        if self.is_series_visible("mass"):
            handles.append(self._draw_series(ax_mass, list(self.mass_timestamps), mass_values, "mass", self._legend_label("Масса", mass_values, self._mass_unit())))
        if self.is_series_visible("temperature"):
            handles.append(self._draw_series(ax_temp, list(self.temperature_timestamps), temp_values, "temperature", self._legend_label("t Камера PV", temp_values, "°C")))
        if self.is_series_visible("thermocouple"):
            handles.append(self._draw_series(ax_temp, list(self.thermocouple_timestamps), sv_values, "thermocouple", self._legend_label("Термопара", sv_values, "°C")))
        heating_profile_handle = self._draw_heating_profile(ax_temp)
        if heating_profile_handle is not None:
            handles.append(heating_profile_handle)
        self._style_time_axis(ax_mass)
        self._style_legend(ax_mass, handles)
        self._apply_analysis_overlays(ax_mass, ax_temp)
        self._draw_cursor_anchors()
        self.figure.suptitle("Общий график измерений", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

    def _draw_split_view(self) -> None:
        ax_mass = self.figure.add_subplot(211)
        ax_temp = self.figure.add_subplot(212, sharex=ax_mass)
        self.axes = [ax_mass, ax_temp]
        self.ax_main = ax_mass
        self.ax_secondary = ax_temp
        self._set_axis_role(ax_mass, "mass")
        self._set_axis_role(ax_temp, "temp")
        self._style_axis(ax_mass, ylabel=self._mass_axis_label(), color=self._plot_theme.mass_label)
        self._style_axis(ax_temp, ylabel="Температура (°C)", color=self._plot_theme.temp_label)
        ax_temp.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        mass_values = self.mass_series_values()
        temp_values = self._series_values(list(self.temperatures), series_key="temperature")
        sv_values = self._series_values(list(self.thermocouple_temperatures), series_key="thermocouple")
        mass_handles = []
        temp_handles = []
        if self.is_series_visible("mass"):
            mass_handles.append(self._draw_series(ax_mass, list(self.mass_timestamps), mass_values, "mass", self._legend_label("Масса", mass_values, self._mass_unit())))
        if self.is_series_visible("temperature"):
            temp_handles.append(self._draw_series(ax_temp, list(self.temperature_timestamps), temp_values, "temperature", self._legend_label("t Камера PV", temp_values, "°C")))
        if self.is_series_visible("thermocouple"):
            temp_handles.append(self._draw_series(ax_temp, list(self.thermocouple_timestamps), sv_values, "thermocouple", self._legend_label("Термопара", sv_values, "°C")))
        heating_profile_handle = self._draw_heating_profile(ax_temp)
        if heating_profile_handle is not None:
            temp_handles.append(heating_profile_handle)
        self._style_time_axis(ax_temp)
        ax_mass.tick_params(labelbottom=False)
        self._style_legend(ax_mass, mass_handles)
        self._style_legend(ax_temp, temp_handles)
        self._apply_analysis_overlays(ax_mass, ax_temp)
        self._draw_cursor_anchors()
        self.figure.suptitle("Раздельные графики: масса и температура", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

    def _draw_single_view(self, *, series: str) -> None:
        axis = self.figure.add_subplot(111)
        self.axes = [axis]
        self.ax_main = axis
        self._set_axis_role(axis, "mass" if series == "mass" else "temp")
        axis.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        handles = []
        if series == "mass":
            values = self.mass_series_values()
            self._style_axis(axis, ylabel=self._mass_axis_label(), color=self._plot_theme.mass_label)
            if self.is_series_visible("mass"):
                handles.append(self._draw_series(axis, list(self.mass_timestamps), values, "mass", self._legend_label("Масса", values, self._mass_unit())))
            self._apply_analysis_overlays(axis, None)
            title = "График массы"
        else:
            values = self._series_values(list(self.temperatures), series_key="temperature")
            sv_values = self._series_values(list(self.thermocouple_temperatures), series_key="thermocouple")
            self._style_axis(axis, ylabel="Температура (°C)", color=self._plot_theme.temp_label)
            if self.is_series_visible("temperature"):
                handles.append(self._draw_series(axis, list(self.temperature_timestamps), values, "temperature", self._legend_label("t Камера PV", values, "°C")))
            if self.is_series_visible("thermocouple"):
                handles.append(self._draw_series(axis, list(self.thermocouple_timestamps), sv_values, "thermocouple", self._legend_label("Термопара", sv_values, "°C")))
            heating_profile_handle = self._draw_heating_profile(axis)
            if heating_profile_handle is not None:
                handles.append(heating_profile_handle)
            self._apply_analysis_overlays(None, axis)
            title = "График температуры"
        self._style_time_axis(axis)
        self._style_legend(axis, handles)
        self._draw_cursor_anchors()
        self.figure.suptitle(title, fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

    def _draw_delta_view(self) -> None:
        ax_mass = self.figure.add_subplot(211)
        ax_temp = self.figure.add_subplot(212, sharex=ax_mass)
        self.axes = [ax_mass, ax_temp]
        self.ax_main = ax_mass
        self.ax_secondary = ax_temp
        self._set_axis_role(ax_mass, "delta_mass")
        self._set_axis_role(ax_temp, "delta_temp")
        mass_values = self._delta_values(self.mass_series_values())
        temp_values = self._delta_values(list(self.temperatures), series_key="temperature")
        sv_values = self._delta_values(list(self.thermocouple_temperatures), series_key="thermocouple")
        self._style_axis(ax_mass, ylabel=f"ΔМасса ({self._mass_unit()})", color=self._plot_theme.mass_label)
        self._style_axis(ax_temp, ylabel="ΔТемпература (°C)", color=self._plot_theme.temp_label)
        ax_temp.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        mass_handles = []
        temp_handles = []
        if self.is_series_visible("mass"):
            mass_handles.append(self._draw_series(ax_mass, list(self.mass_timestamps), mass_values, "mass", self._legend_label("ΔМасса", mass_values, self._mass_unit())))
        if self.is_series_visible("temperature"):
            temp_handles.append(self._draw_series(ax_temp, list(self.temperature_timestamps), temp_values, "temperature", self._legend_label("ΔТемпература камеры", temp_values, "°C")))
        if self.is_series_visible("thermocouple"):
            temp_handles.append(self._draw_series(ax_temp, list(self.thermocouple_timestamps), sv_values, "thermocouple", self._legend_label("ΔТермопара", sv_values, "°C")))
        ax_mass.axhline(0.0, color=self._plot_theme.spine, linewidth=1.0, linestyle="--")
        ax_temp.axhline(0.0, color=self._plot_theme.spine, linewidth=1.0, linestyle="--")
        self._style_time_axis(ax_temp)
        ax_mass.tick_params(labelbottom=False)
        self._style_legend(ax_mass, mass_handles)
        self._style_legend(ax_temp, temp_handles)
        self._apply_analysis_overlays(ax_mass, ax_temp)
        self._draw_cursor_anchors()
        self.figure.suptitle("Изменение параметров во времени", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

    def _draw_dtg_view(self) -> None:
        axis = self.figure.add_subplot(111)
        self.axes = [axis]
        self.ax_main = axis
        self._set_axis_role(axis, "dtg")
        self._zone_label_slots = []
        mass_values = self.mass_series_values()
        dtg_result = self._get_dtg_result()
        if not dtg_result:
            self._style_axis(axis, ylabel=f"DTG ({self._dtg_unit()})", color=self._plot_theme.mass_label)
            axis.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
            axis.axhline(0.0, color=self._plot_theme.spine, linewidth=1.0, linestyle="--")
            axis.text(
                0.5,
                0.5,
                "DTG рассчитывается...\nГрафик обновится автоматически.",
                ha="center",
                va="center",
                transform=axis.transAxes,
                fontsize=max(11, self._label_size),
                color=self._plot_theme.legend_text,
                bbox={"boxstyle": "round,pad=0.3", "fc": self._plot_theme.legend_bg, "ec": self._plot_theme.legend_edge, "alpha": 0.92},
            )
            self._style_time_axis(axis)
            self.figure.suptitle("DTG: скорость изменения массы", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
            self.autoscale(draw=False)
            return
        plot_timestamps = list(dtg_result["timestamps"])
        raw_values = list(dtg_result["raw_values"])
        trend_values = list(dtg_result["trend_values"])
        plot_timestamps, raw_values = self._downsample_for_draw(plot_timestamps, raw_values)
        _, trend_values = self._downsample_for_draw(list(dtg_result["timestamps"]), trend_values)
        dtg_analysis = dict(dtg_result["analysis"])
        raw_plot_values = [abs(value) if self._dtg_abs_enabled and not math.isnan(value) else value for value in raw_values]
        trend_plot_values = [abs(value) if self._dtg_abs_enabled and not math.isnan(value) else value for value in trend_values]

        self._style_axis(axis, ylabel=f"DTG ({self._dtg_unit()})", color=self._plot_theme.mass_label)
        axis.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        handles = []
        if self.is_series_visible("dtg_raw"):
            raw_style = self._series_style("dtg_raw")
            raw_handle = axis.plot(
                plot_timestamps,
                raw_plot_values,
                color=raw_style["color"],
                linewidth=float(raw_style["linewidth"]),
                alpha=0.42,
                linestyle=str(raw_style["linestyle"]),
                label=f"Исходные данные DTG, {self._dtg_unit()}",
            )[0]
            setattr(raw_handle, "_df_ignore_scale", False)
            handles.append(raw_handle)
        if self.is_series_visible("dtg_cumulative"):
            trend_style = self._series_style("dtg_cumulative")
            trend_handle = axis.plot(
                plot_timestamps,
                trend_plot_values,
                color=trend_style["color"],
                linewidth=float(trend_style["linewidth"]),
                alpha=0.96,
                linestyle=str(trend_style["linestyle"]),
                label="Накопительная DTG (окно 60 с)",
            )[0]
            setattr(trend_handle, "_df_ignore_scale", False)
            handles.append(trend_handle)
        if self.is_series_visible("dtg_cumulative") and self.is_series_visible("dtg_peaks"):
            peaks = list(dtg_analysis["peaks"])
            main_peak = dtg_analysis["main_peak"]
            main_peaks = list(dtg_analysis.get("main_peaks", []))
            total_span_seconds = 0.0
            if len(plot_timestamps) >= 2:
                total_span_seconds = max(
                    1.0,
                    (plot_timestamps[-1] - plot_timestamps[0]).total_seconds(),
                )
            if peaks and self._dtg_show_significant:
                base_mass = first_finite(mass_values)
                peak_times = [peak["timestamp"] for peak in peaks]
                peak_values = [
                    abs(float(peak["value"])) if self._dtg_abs_enabled else float(peak["value"])
                    for peak in peaks
                ]
                scatter = axis.scatter(
                    peak_times,
                    peak_values,
                    color="#C2410C",
                    edgecolors="#FFFFFF",
                    linewidths=0.6,
                    s=42,
                    zorder=5,
                    label=f"Значимые пики DTG: {len(peaks)}",
                )
                handles.append(scatter)
                annotation_lanes: list[tuple[float, int]] = []
                min_label_spacing = max(180.0, total_span_seconds * 0.08)
                y_min, y_max = axis.get_ylim()
                y_span = max(1e-9, y_max - y_min)
                for peak in peaks:
                    peak_key = self._dtg_peak_key(peak)
                    if peak_key in self._dtg_deleted_peak_keys:
                        continue
                    start = peak.get("start")
                    end = peak.get("end")
                    # В режиме бертинирования не рисуем полосы каждого пика:
                    # это создаёт "зебру" и мешает читать стадии.
                    if (
                        self._dtg_mode == "decomposition"
                        and start is not None
                        and end is not None
                        and start != end
                    ):
                        axis.axvspan(
                            start,
                            end,
                            color="#F97316",
                            alpha=0.07,
                            linewidth=0,
                            zorder=1,
                        )
                    if total_span_seconds > 0 and plot_timestamps:
                        peak_ratio = (
                            peak["timestamp"] - plot_timestamps[0]
                        ).total_seconds() / total_span_seconds
                    else:
                        peak_ratio = 0.0
                    right_side = peak_ratio >= 0.8
                    cumulative = float(peak.get("cumulative_change", 0.0))
                    peak_seconds = (
                        (peak["timestamp"] - plot_timestamps[0]).total_seconds()
                        if plot_timestamps
                        else 0.0
                    )
                    nearby_lanes = [
                        lane
                        for seconds, lane in annotation_lanes
                        if abs(peak_seconds - seconds) < min_label_spacing
                    ]
                    lane = 0
                    while lane in nearby_lanes:
                        lane += 1
                    annotation_lanes.append((peak_seconds, lane))
                    saved_offset = self._dtg_label_offsets.get(peak_key)
                    vertical_sign = -1 if lane % 2 == 0 else 1
                    if saved_offset is None:
                        vertical_offset = vertical_sign * (22 + min(lane, 2) * 12)
                        horizontal_offset = -10 if right_side else 10
                    else:
                        horizontal_offset, vertical_offset = saved_offset
                    shown_peak_value = (
                        abs(float(peak["value"]))
                        if self._dtg_abs_enabled
                        else float(peak["value"])
                    )
                    loss_percent_text = "--"
                    if base_mass is not None and abs(float(base_mass)) > 1e-9:
                        loss_percent = (-cumulative / float(base_mass)) * 100.0
                        loss_percent_text = f"{loss_percent:+.2f}%"
                    if saved_offset is None and shown_peak_value + (vertical_offset / 72.0) * y_span > y_max:
                        vertical_offset = -abs(vertical_offset)
                    elif saved_offset is None and shown_peak_value + (vertical_offset / 72.0) * y_span < y_min:
                        vertical_offset = abs(vertical_offset)
                    annotation = axis.annotate(
                        f"{shown_peak_value:.3f} {self._dtg_unit()}\nΔm {cumulative:+.3f} г\nПотеря {loss_percent_text}",
                        xy=(
                            peak["timestamp"],
                            abs(float(peak["value"])) if self._dtg_abs_enabled else float(peak["value"]),
                        ),
                        xytext=(horizontal_offset, vertical_offset),
                        textcoords="offset points",
                        ha="right" if right_side else "left",
                        va="top" if vertical_sign < 0 else "bottom",
                        arrowprops={
                            "arrowstyle": "-",
                            "color": "#DC2626",
                            "linestyle": (0, (2, 2)),
                            "linewidth": 0.9,
                            "alpha": 0.78,
                            "shrinkA": 2,
                            "shrinkB": 3,
                        },
                        fontsize=max(9, self._tick_size),
                        color=self._plot_theme.legend_text,
                        bbox={
                            "boxstyle": "round,pad=0.15",
                            "fc": self._plot_theme.legend_bg,
                            "ec": self._plot_theme.legend_edge,
                            "alpha": 0.92,
                        },
                    )
                    annotation.set_picker(True)
                    self._dtg_label_artists.append((peak_key, annotation))
            if main_peak is not None and self._dtg_show_main_events:
                main_marker_times = [peak["timestamp"] for peak in main_peaks] or [main_peak["timestamp"]]
                main_marker_values = [
                    abs(float(peak["value"])) if self._dtg_abs_enabled else float(peak["value"])
                    for peak in (main_peaks or [main_peak])
                ]
                strongest_text = float(main_peak["value"])
                main_marker = axis.scatter(
                    main_marker_times,
                    main_marker_values,
                    color="#7C2D12",
                    edgecolors="#F8FAFC",
                    linewidths=1.2,
                    s=96,
                    zorder=6,
                    label=(
                        f"Главные события: {len(main_peaks) or 1}\n"
                        f"макс. {abs(strongest_text) if self._dtg_abs_enabled else strongest_text:.3f} {self._dtg_unit()}\n"
                        f"Δm {float(main_peak.get('cumulative_change', 0.0)):+.3f} г"
                    ),
                )
                handles.append(main_marker)
            if self._dtg_manual_markers:
                marker_times = [item["timestamp"] for item in self._dtg_manual_markers]
                marker_values = [float(item["value"]) for item in self._dtg_manual_markers]
                manual = axis.scatter(
                    marker_times,
                    marker_values,
                    color="#0F766E",
                    edgecolors="#FFFFFF",
                    linewidths=0.8,
                    s=44,
                    zorder=6,
                    label=f"Ручные маркеры: {len(self._dtg_manual_markers)}",
                )
                handles.append(manual)
        axis.axhline(0.0, color=self._plot_theme.spine, linewidth=1.0, linestyle="--")
        # [зоны выключены] self._draw_dtg_zones(axis)
        if self._forecast and self.is_series_visible("dtg_cumulative"):
            try:
                fc = self._forecast
                model_dtg = list(fc["dtg"])
                if not self._normalization_enabled:
                    m0 = float(fc.get("m0", 0.0) or 0.0)
                    model_dtg = [v * m0 / 100.0 if v == v else v for v in model_dtg]
                if self._dtg_abs_enabled:
                    model_dtg = [abs(v) if v == v else v for v in model_dtg]
                line = axis.plot(
                    fc["timestamps"],
                    model_dtg,
                    color="#F59E0B",
                    linewidth=1.6,
                    linestyle="--",
                    alpha=0.95,
                    label="Гладкая DTG (модель)",
                )[0]
                handles.append(line)
                self._style_legend(axis, handles)
            except Exception:
                self.logger.debug("forecast overlay failed", exc_info=True)
        self._style_time_axis(axis)
        self._style_legend(axis, handles)
        self._apply_analysis_overlays(axis, None)
        self._draw_cursor_anchors()
        self.figure.suptitle("DTG: скорость изменения массы", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

    def _draw_dtg_vs_temp_view(self) -> None:
        axis = self.figure.add_subplot(111)
        self.axes = [axis]
        self.ax_main = axis
        self._set_axis_role(axis, "dtg")
        dtg_result = self._get_dtg_result()
        dtg_timestamps: list[datetime] = []
        trend_values: list[float] = []
        raw_values: list[float] = []
        if dtg_result:
            dtg_timestamps = list(dtg_result.get("timestamps", []))
            trend_values = list(dtg_result.get("trend_values", []))
            raw_values = list(dtg_result.get("raw_values", []))
        # Независимо от фильтров UI берём фактические ряды температуры.
        temp_timestamps = list(self.temperature_timestamps)
        temp_values = [(float(v) if v is not None else math.nan) for v in list(self.temperatures)]
        sv_timestamps = list(self.thermocouple_timestamps)
        sv_values = [(float(v) if v is not None else math.nan) for v in list(self.thermocouple_temperatures)]
        # Если кэш DTG пуст, считаем локально и сразу рисуем.
        if not trend_values:
            mass_values = self.mass_series_values()
            if self.mass_timestamps and mass_values:
                dtg_timestamps = list(self.mass_timestamps)
                trend_values = self._cumulative_dtg_values(self.mass_timestamps, mass_values, smooth=True)
                raw_values = self._dtg_values(self.mass_timestamps, mass_values, smooth=False)
        if not dtg_timestamps:
            dtg_timestamps = list(self.mass_timestamps)

        x: list[float] = []
        y: list[float] = []
        max_len = min(len(dtg_timestamps), len(trend_values))
        targets = dtg_timestamps[:max_len]
        near_temp = self._nearest_series_values(targets, temp_timestamps, temp_values)
        near_sv = self._nearest_series_values(targets, sv_timestamps, sv_values)
        for idx in range(max_len):
            tv = near_temp[idx]
            if math.isnan(tv):
                # fallback: если PV нет, пробуем термопару
                tv = near_sv[idx]
            if math.isnan(tv):
                continue
            dv = trend_values[idx]
            if math.isnan(dv) and idx < len(raw_values):
                dv = raw_values[idx]
            if math.isnan(dv):
                continue
            x.append(float(tv))
            y.append(abs(float(dv)) if self._dtg_abs_enabled else float(dv))
        self._style_axis(axis, ylabel=f"DTG ({self._dtg_unit()})", color=self._plot_theme.mass_label)
        axis.set_xlabel("Температура (°C)", color=self._plot_theme.x_label, fontsize=self._label_size)
        handles = []
        if x and y:
            # Для корректной непрерывной линии в DTG vs T строим по возрастанию температуры.
            points = sorted(zip(x, y), key=lambda item: item[0])
            x = [item[0] for item in points]
            y = [item[1] for item in points]
            trend_style = self._series_style("dtg_cumulative")
            handle = axis.plot(
                x, y,
                color=trend_style["color"],
                linewidth=float(trend_style["linewidth"]),
                alpha=0.96,
                linestyle=str(trend_style["linestyle"]),
                label="DTG по температуре",
            )[0]
            handles.append(handle)
        else:
            has_dtg = bool(trend_values or raw_values)
            has_temp = any(not math.isnan(v) for v in temp_values) or any(not math.isnan(v) for v in sv_values)
            empty_reason = (
                "Нет температурных данных (PV/SV)"
                if has_dtg and not has_temp
                else "Нет данных DTG"
                if has_temp and not has_dtg
                else "Нет данных для DTG vs T"
            )
            axis.text(
                0.5,
                0.5,
                empty_reason,
                ha="center",
                va="center",
                transform=axis.transAxes,
                fontsize=max(10, self._tick_size),
                color=self._plot_theme.legend_text,
                bbox={"boxstyle": "round,pad=0.25", "fc": self._plot_theme.legend_bg, "ec": self._plot_theme.legend_edge, "alpha": 0.9},
            )
        self._style_legend(axis, handles)
        self.figure.suptitle("DTG vs T", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

    def _draw_forecast_view(self) -> None:
        axis = self.figure.add_subplot(111)
        self.axes = [axis]
        self.ax_main = axis
        self._set_axis_role(axis, "forecast")
        fc = self._forecast or {}
        self._style_axis(axis, ylabel=fc.get("axis_label", "Масса (г)"), color=self._plot_theme.mass_label)
        axis.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        handles = []
        fact = fc.get("fact")
        if fact and self.is_series_visible("forecast_fact"):
            h = axis.plot(fact[0], fact[1], color=self._plot_theme.mass_line, linewidth=2.2, label="Факт (измерено)")[0]
            handles.append(h)
        for model in fc.get("models", []):
            if not self.is_series_visible(model["key"]):
                continue
            first = True
            for seg_ts, seg_vals, style in model.get("segments", []):
                if not seg_ts:
                    continue
                h = axis.plot(seg_ts, seg_vals, color=model["color"], linewidth=2.0, linestyle=style,
                              label=model["label"] if first else None)[0]
                if first:
                    handles.append(h)
                    first = False
        if self.is_series_visible("forecast_bounds"):
            for mark in fc.get("marks", []):
                axis.axvline(mark["ts"], color=mark.get("color", self._plot_theme.spine),
                             linestyle=mark.get("linestyle", "--"), linewidth=1.1, alpha=0.85)
                axis.text(mark["ts"], 0.985, " " + mark.get("label", ""),
                          transform=axis.get_xaxis_transform(), fontsize=max(8, self._tick_size),
                          color=self._plot_theme.legend_text, va="top", ha="left")
        info = fc.get("info") or ""
        if info:
            axis.text(0.985, 0.02, info, transform=axis.transAxes, ha="right", va="bottom",
                      fontsize=max(8, self._tick_size), color=self._plot_theme.legend_text,
                      bbox={"boxstyle": "round,pad=0.4", "fc": self._plot_theme.legend_bg,
                            "ec": self._plot_theme.legend_edge, "alpha": 0.92})
        # ось X: до самого далёкого горизонта + 3% запаса; ось Y по объединению
        x_right = fc.get("x_max")
        if x_right is not None:
            axis.set_xlim(fc.get("x_min") or self.timestamps[0], x_right)
        vals = []
        for series in [fact] + [seg for m in fc.get("models", []) for seg in [(s[0], s[1]) for s in m.get("segments", [])]]:
            if series:
                vals.extend([v for v in series[1] if isinstance(v, (int, float)) and v == v])
        if vals:
            lo, hi = min(vals), max(vals)
            pad = max(1e-9, (hi - lo) * 0.10)
            axis.set_ylim(lo - pad, hi + pad)
        self._style_time_axis(axis)
        self._style_legend(axis, handles)
        self.figure.suptitle(fc.get("title", "Прогноз"), fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)

    def _draw_dtdt_view(self) -> None:
        axis = self.figure.add_subplot(111)
        self.axes = [axis]
        self.ax_main = axis
        self._set_axis_role(axis, "dtdt")
        abs_mode = bool(self._dtg_abs_enabled)
        ylabel = "|dT/dt| (°C/мин)" if abs_mode else "dT/dt (°C/мин)"
        self._style_axis(axis, ylabel=ylabel, color=self._plot_theme.temp_label)
        axis.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        handles = []
        specs = []
        if self.is_series_visible("temperature") and self.temperature_timestamps:
            specs.append(("temperature", list(self.temperature_timestamps), list(self.temperatures), "dT/dt камеры"))
        if self.is_series_visible("thermocouple") and self.thermocouple_timestamps:
            specs.append(("thermocouple", list(self.thermocouple_timestamps), list(self.thermocouple_temperatures), "dT/dt уставки"))
        for series_key, stamps, temps, base_label in specs:
            values = self._dtg_values(stamps, temps, smooth=None)
            if abs_mode:
                clean = [math.nan if math.isnan(v) else abs(float(v)) for v in values]
            else:
                clean = [math.nan if math.isnan(v) else float(v) for v in values]
            handle = self._draw_series(axis, stamps, clean, series_key, self._legend_label(base_label, clean, "°C/мин"))
            handles.append(handle)
        axis.axhline(0.0, color=self._plot_theme.spine, linewidth=1.0, linestyle="--")
        self._style_time_axis(axis)
        self._style_legend(axis, handles)
        self.figure.suptitle("Скорость изменения температуры dT/dt", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

# [зоны выключены] функция отключена
#     def _draw_dtg_zones(self, axis) -> None:
#         if not self._dtg_show_zones or not self.mass_timestamps:
#             return
#         if self._dtg_mode == "decomposition":
#             # Разложение: единая активная область по DTG-активности.
#             self._draw_decomposition_zone(axis)
#             return
#         # Бертинирование: зоны по веществам, начиная с первых реальных изменений массы.
#         self._draw_bertin_substance_zones(axis)

# [зоны выключены] функция отключена
#     def _draw_decomposition_zone(self, axis) -> None:
#         dtg_result = self._get_dtg_result()
#         if not dtg_result:
#             return
#         timestamps = list(dtg_result.get("timestamps", []))
#         trend_values = list(dtg_result.get("trend_values", []))
#         if not timestamps or not trend_values:
#             return
#         finite = [abs(float(v)) for v in trend_values if not math.isnan(v)]
#         if not finite:
#             return
#         finite_sorted = sorted(finite)
#         idx = min(len(finite_sorted) - 1, max(0, int(len(finite_sorted) * 0.72)))
#         threshold = max(0.02, finite_sorted[idx] * 0.7)
#         active = [
#             i for i, v in enumerate(trend_values)
#             if not math.isnan(v) and abs(float(v)) >= threshold
#         ]
#         if not active:
#             return
#         start = timestamps[active[0]]
#         end = timestamps[active[-1]]
#         if end <= start:
#             return
#         axis.axvspan(start, end, color="#F59E0B", alpha=0.10, linewidth=0, zorder=0)
#         self._annotate_zone_label(axis, start, end, "Область разложения")

# [зоны выключены] функция отключена
#     def _draw_bertin_substance_zones(self, axis) -> None:
#         if not self.temperature_timestamps or not self.temperatures or not self.mass_timestamps:
#             return
#         temp_points = [
#             (ts, val) for ts, val in zip(self.temperature_timestamps, self.temperatures) if not math.isnan(val)
#         ]
#         if not temp_points:
#             return
#         process_start = self._detect_mass_process_start_time()
#         if process_start is None:
#             process_start = self._detect_process_start_time(temp_points)
#         if process_start is not None:
#             temp_points = [(ts, val) for ts, val in temp_points if ts >= process_start]
#             if not temp_points:
#                 return

#         # Бертинирование всегда рисуем в фиксированном порядке стадий:
#         # 1) влага, 2) сорбированные газы (в т.ч. CO2), 3) лёгкие летучие.
#         moisture_end = self._find_first_temp_cross_time(temp_points, 175.0)
#         gas_end = self._find_first_temp_cross_time(temp_points, 230.0, start_after=moisture_end)
#         final_end = self._find_first_temp_cross_time(temp_points, 320.0, start_after=gas_end)
#         series_end = temp_points[-1][0]

#         t0 = temp_points[0][0]
#         t1 = moisture_end or series_end
#         t2 = gas_end or series_end
#         t3 = final_end or series_end
#         # Гарантируем, что зона влаги существует первой и чуть расширена.
#         total_seconds = max(1.0, (series_end - t0).total_seconds())
#         min_moisture_seconds = max(90.0, total_seconds * 0.14)
#         min_moisture_end = t0 + timedelta(seconds=min_moisture_seconds)
#         if t1 < min_moisture_end:
#             t1 = min(min_moisture_end, series_end)
#         if t2 < t1:
#             t2 = t1
#         if t3 < t2:
#             t3 = t2
#         # Если диапазоны схлопнулись (например, не дошли до нужной температуры),
#         # всё равно показываем 3 понятные стадии в правильном порядке.
#         if t2 <= t1 or t3 <= t2:
#             span_seconds = max(1.0, (series_end - t0).total_seconds())
#             # Сужаем зоны: влага уменьшена в 1.5 раза от прежних 45% (~30%),
#             # CO2 тоже чуть уже.
#             t1 = t0 + timedelta(seconds=span_seconds * 0.24)
#             t2 = t0 + timedelta(seconds=span_seconds * 0.46)
#             t3 = series_end

#         segments = [
#             (t0, t1, "#60A5FA", 0.11, "Влага и водяной пар"),
#             (t1, t2, "#34D399", 0.10, "Сорбированные газы (CO2)"),
#             (t2, t3, "#F59E0B", 0.09, "Лёгкие летучие"),
#         ]
#         min_segment_seconds = 8.0
#         for seg_start, seg_end, color, alpha, title in segments:
#             if seg_end <= seg_start:
#                 continue
#             if (seg_end - seg_start).total_seconds() < min_segment_seconds:
#                 continue
#             axis.axvspan(seg_start, seg_end, color=color, alpha=alpha, linewidth=0, zorder=0)
#             self._annotate_zone_label(axis, seg_start, seg_end, title)

    def _find_first_temp_cross_time(
        self,
        temp_points: list[tuple[datetime, float]],
        threshold: float,
        *,
        start_after: datetime | None = None,
    ) -> datetime | None:
        for ts, temp in temp_points:
            if start_after is not None and ts <= start_after:
                continue
            if float(temp) >= threshold:
                return ts
        return None

    def _draw_temp_bands(self, axis, bands: list[tuple[float, float, str, float, str]]) -> None:
        if not self.temperature_timestamps or not self.temperatures or not self.mass_timestamps:
            return
        temp_points = [
            (ts, val) for ts, val in zip(self.temperature_timestamps, self.temperatures) if not math.isnan(val)
        ]
        if not temp_points:
            return
        process_start = self._detect_mass_process_start_time()
        if process_start is None:
            process_start = self._detect_process_start_time(temp_points)
        if process_start is not None:
            temp_points = [(ts, val) for ts, val in temp_points if ts >= process_start]
            if not temp_points:
                return
        max_gap_seconds = 90.0
        min_segment_seconds = 40.0
        for low, high, color, alpha, title in bands:
            raw_segments: list[tuple[datetime, datetime]] = []
            start = None
            prev = None
            for ts, val in temp_points:
                inside = low <= float(val) < high
                if inside and start is None:
                    start = ts
                if (not inside) and start is not None and prev is not None:
                    raw_segments.append((start, prev))
                    start = None
                prev = ts
            if start is not None and prev is not None:
                raw_segments.append((start, prev))
            if not raw_segments:
                continue
            merged: list[tuple[datetime, datetime]] = []
            cur_start, cur_end = raw_segments[0]
            for seg_start, seg_end in raw_segments[1:]:
                gap = (seg_start - cur_end).total_seconds()
                if gap <= max_gap_seconds:
                    cur_end = seg_end
                else:
                    merged.append((cur_start, cur_end))
                    cur_start, cur_end = seg_start, seg_end
            merged.append((cur_start, cur_end))
            first_drawn = True
            for seg_start, seg_end in merged:
                if (seg_end - seg_start).total_seconds() < min_segment_seconds:
                    continue
                axis.axvspan(seg_start, seg_end, color=color, alpha=alpha, linewidth=0, zorder=0)
                if first_drawn:
                    self._annotate_zone_label(axis, seg_start, seg_end, title)
                    first_drawn = False

    def _annotate_zone_label(self, axis, start: datetime, end: datetime, text: str) -> None:
        if end <= start:
            return
        try:
            y0, y1 = axis.get_ylim()
            y = y1 - (y1 - y0) * 0.0005
            x = start + (end - start) / 2
            # Анти-наложение: если подписи пересекаются по X, чередуем строки сверху вниз.
            lane = 0
            for slot_start, slot_end in self._zone_label_slots:
                overlap = not (end < slot_start or start > slot_end)
                if overlap:
                    lane += 1
            lane = min(lane, 3)
            y -= (y1 - y0) * (0.028 * lane)
            self._zone_label_slots.append((start, end))
            axis.text(
                x,
                y,
                text,
                ha="center",
                va="top",
                fontsize=max(8, self._tick_size - 1),
                color=self._plot_theme.legend_text,
                bbox={"boxstyle": "round,pad=0.12", "fc": self._plot_theme.legend_bg, "ec": self._plot_theme.legend_edge, "alpha": 0.62},
                zorder=7,
            )
        except Exception:
            return

    def _detect_process_start_time(self, temp_points: list[tuple[datetime, float]]) -> datetime | None:
        if len(temp_points) < 4:
            return temp_points[0][0] if temp_points else None
        baseline_window = max(3, min(30, len(temp_points) // 8))
        baseline_values = [float(v) for _, v in temp_points[:baseline_window]]
        baseline = sum(baseline_values) / len(baseline_values)
        abs_threshold = baseline + 8.0
        rise_threshold = max(2.0, baseline * 0.02)
        for idx in range(1, len(temp_points)):
            ts, val = temp_points[idx]
            prev_val = temp_points[idx - 1][1]
            if float(val) >= abs_threshold:
                return ts
            if float(val) >= baseline + rise_threshold and float(val) > float(prev_val):
                # требуем подтверждение ростом в следующих точках, чтобы отсечь шум
                tail = temp_points[idx : min(len(temp_points), idx + 3)]
                if len(tail) >= 2 and all(float(tail[i][1]) >= float(tail[i - 1][1]) - 0.3 for i in range(1, len(tail))):
                    return ts
        return temp_points[0][0]

    def _detect_mass_process_start_time(self) -> datetime | None:
        if len(self.mass_timestamps) < 4 or len(self.masses) < 4:
            return self.mass_timestamps[0] if self.mass_timestamps else None
        mass_points = [
            (ts, float(v))
            for ts, v in zip(self.mass_timestamps, self.masses)
            if not math.isnan(v)
        ]
        if len(mass_points) < 4:
            return mass_points[0][0] if mass_points else None

        base_window = max(3, min(40, len(mass_points) // 10))
        base_values = [v for _, v in mass_points[:base_window]]
        baseline = sum(base_values) / len(base_values)
        noise = 0.0
        if len(base_values) > 1:
            noise = max(abs(v - baseline) for v in base_values)
        # Порог первого реального изменения массы: выше базового шума.
        mass_delta_threshold = max(0.002, noise * 2.5)

        prev_v = mass_points[0][1]
        for idx in range(1, len(mass_points)):
            ts, v = mass_points[idx]
            delta_from_base = abs(v - baseline)
            delta_step = abs(v - prev_v)
            prev_v = v
            if delta_from_base >= mass_delta_threshold or delta_step >= mass_delta_threshold:
                # подтверждаем минимум следующей точкой, чтобы отсечь единичный глюк
                if idx + 1 < len(mass_points):
                    v2 = mass_points[idx + 1][1]
                    if abs(v2 - baseline) >= mass_delta_threshold * 0.7 or abs(v2 - v) >= mass_delta_threshold * 0.5:
                        return ts
                else:
                    return ts
        return mass_points[0][0]

    def _draw_series(self, axis, timestamps: list[datetime], values: list[float], series_key: str, label: str):
        if not timestamps or not values:
            return axis.plot([], [], label=label)[0]
        timestamps, values = self._downsample_for_draw(timestamps, values)
        render = {"marker": "", "markersize": 0.0, "alpha": 0.98} if series_key == "heating_profile" else self._render_style()
        style = self._series_style(series_key)
        (line,) = axis.plot(
            timestamps,
            values,
            color=style["color"],
            label=label,
            linewidth=style["linewidth"] if render["marker"] == "" else max(0.0, float(style["linewidth"]) - 0.2),
            linestyle=style["linestyle"],
            marker=render["marker"],
            markersize=render["markersize"],
            markerfacecolor=style["color"],
            markeredgewidth=0.0,
            alpha=render["alpha"],
        )
        return line

    def _downsample_for_draw(self, timestamps: list[datetime], values: list[float]) -> tuple[list[datetime], list[float]]:
        n = min(len(timestamps), len(values))
        target = max(600, int(self._draw_target_points))
        threshold = int(target * 1.2)
        if n <= threshold:
            return timestamps, values
        step = max(1, n // target)
        ts = timestamps[::step]
        ys = values[::step]
        if ts[-1] != timestamps[-1]:
            ts.append(timestamps[-1])
            ys.append(values[-1])
        return ts, ys

    def _style_axis(self, axis, *, ylabel: str, color: str, secondary: bool = False) -> None:
        axis.set_facecolor(self._plot_theme.axes_bg)
        axis.set_ylabel(ylabel, color=color, fontsize=self._label_size, labelpad=22 if secondary else 10)
        axis.tick_params(axis="y", colors=color, labelsize=self._tick_size)
        axis.tick_params(axis="x", colors=self._plot_theme.x_tick, labelsize=self._tick_size)
        axis.grid(True, color=self._plot_theme.grid, linewidth=0.8, alpha=0.72)
        for spine in axis.spines.values():
            spine.set_color(self._plot_theme.spine)
        if secondary:
            axis.yaxis.set_label_coords(1.09, 0.5)

    def _style_time_axis(self, axis) -> None:
        if self._relative_time_axis and self.timestamps:
            base = self._coerce_datetime(self.timestamps[0])
            if base is None:
                axis.xaxis.set_major_formatter(mdates.DateFormatter("%H:%M:%S"))
                return

            def formatter(x_value, _pos=None):
                current = self._coerce_datetime(mdates.num2date(x_value))
                if current is None:
                    return ""
                delta = max(0, int(round((current - base).total_seconds())))
                hours, rem = divmod(delta, 3600)
                minutes, seconds = divmod(rem, 60)
                return f"{hours:02d}:{minutes:02d}:{seconds:02d}"

            axis.xaxis.set_major_formatter(mticker.FuncFormatter(formatter))
        else:
            axis.xaxis.set_major_formatter(mdates.DateFormatter("%H:%M:%S"))

    def _time_axis_label(self) -> str:
        return "Время"

    def _style_legend(self, axis, handles) -> None:
        if not handles:
            return
        is_dtg = self._axis_role(axis) == "dtg"
        axis_role = self._axis_role(axis)
        legend_kwargs = {
            "handles": handles,
            "facecolor": self._plot_theme.legend_bg,
            "edgecolor": self._plot_theme.legend_edge,
            "framealpha": 0.9,
            "fontsize": max(8, self._tick_size - 2) if is_dtg else max(10, self._tick_size),
            "labelspacing": 0.28 if is_dtg else 0.45,
            "handlelength": 1.25 if is_dtg else 1.6,
            "borderpad": 0.35 if is_dtg else 0.4,
            "handletextpad": 0.45 if is_dtg else 0.8,
            "columnspacing": 0.6,
        }
        if axis_role in self._legend_locs:
            legend_kwargs.update({"loc": self._legend_locs[axis_role]})
        elif is_dtg:
            legend_kwargs.update({"loc": "center left", "bbox_to_anchor": (1.02, 0.5)})
        else:
            legend_kwargs.update({"loc": "upper left"})
        if is_dtg:
            for handle in handles:
                label = str(handle.get_label())
                if len(label) > 30:
                    handle.set_label("\n".join(textwrap.wrap(label, width=32)))
        legend = axis.legend(
            **legend_kwargs,
        )
        self._enable_legend_drag(legend)
        for text in legend.get_texts():
            text.set_color(self._plot_theme.legend_text)

    def _enable_legend_drag(self, legend) -> None:
        if legend is None:
            return
        try:
            legend.set_draggable(True, use_blit=True, update="loc")
        except Exception:
            return

    def _apply_analysis_overlays(self, mass_axis, temp_axis) -> None:
        # [стадии выключены] подсветка зон стадий убрана
        # if self._stage_analysis_enabled:
        #     self._draw_stage_overlay(mass_axis, temp_axis)
        if self._markers_enabled and mass_axis is not None:
            self._draw_markers(mass_axis)

    def _legend_label(self, base: str, values: list[float], unit: str) -> str:
        return build_legend_label(base, values, unit, self._last_finite(values))

    def _series_display_name(self, series_key: str) -> str:
        if self._view_mode == self.VIEW_DTDT:
            if series_key == "temperature":
                return "dT/dt камеры"
            if series_key == "thermocouple":
                return "dT/dt уставки"
        if self._view_mode == self.VIEW_FORECAST:
            names = {"forecast_fact": "Факт (измерено)", "forecast_midilli": "Прогноз Мидилли",
                     "forecast_avrami": "Прогноз Аврами", "forecast_bounds": "Границы обучения"}
            if series_key in names:
                return names[series_key]
        return series_display_name(
            self._view_mode, self._normalization_enabled, series_key, self.VIEW_DTG
        )

    def _series_style(self, series_key: str) -> dict[str, object]:
        return series_style(self._plot_theme, series_key, self._series_style_overrides)

    def _sanitize_series_style(self, style: dict[str, object] | None) -> dict[str, object]:
        return sanitize_series_style(style)

    def _mass_unit(self) -> str:
        return "%" if self._normalization_enabled else "г"

    def _mass_axis_label(self) -> str:
        return "Масса (%)" if self._normalization_enabled else "Масса (г)"

    def _dtg_unit(self) -> str:
        return "%/мин" if self._normalization_enabled else "г/мин"

    def _has_visible_heating_profile(self) -> bool:
        if not self._heating_profile_enabled:
            return False
        if self._view_mode in {self.VIEW_MASS, self.VIEW_DTG, self.VIEW_DELTA}:
            return False
        return self._get_heating_profile().has_data

    def _temperature_source_data(self) -> tuple[list[datetime], list[float], str]:
        camera_points = [
            (timestamp, value)
            for timestamp, value in zip(self.temperature_timestamps, self.temperatures)
            if not math.isnan(value)
        ]
        if len(camera_points) >= 6:
            return [item[0] for item in camera_points], [item[1] for item in camera_points], "temperature"
        thermocouple_points = [
            (timestamp, value)
            for timestamp, value in zip(self.thermocouple_timestamps, self.thermocouple_temperatures)
            if not math.isnan(value)
        ]
        if len(thermocouple_points) >= 6:
            return [item[0] for item in thermocouple_points], [item[1] for item in thermocouple_points], "thermocouple"
        return [], [], "temperature"

    def _get_heating_profile(self) -> HeatingProfileResult:
        if not self._heating_profile_enabled:
            return HeatingProfileResult([], [], "temperature", ())
        if not self._heating_profile_dirty:
            return self._heating_profile_result
        source_timestamps, source_values, source_series = self._temperature_source_data()
        self._heating_profile_result = build_heating_profile(
            source_timestamps,
            self._filtered_values(source_values, series_key=source_series),
            source_series=source_series,
        )
        self._heating_profile_dirty = False
        return self._heating_profile_result

    def _filtered_values(self, values: list[float], *, series_key: str = "all") -> list[float]:
        target = self._noise_reduction.target_series
        if target not in {"all", series_key}:
            return list(values)
        return apply_noise_reduction(values, self._noise_reduction)

    def _draw_heating_profile(self, axis):
        if not self.is_series_visible("heating_profile"):
            return None
        profile = self._get_heating_profile()
        if not profile.has_data:
            return None
        return self._draw_series(
            axis,
            list(profile.timestamps),
            list(profile.temperatures),
            "heating_profile",
            "Профиль нагрева",
        )

    def _normalize_mass_values(self, values: list[float]) -> list[float]:
        return normalize_mass_values(values)

    def _draw_markers(self, axis) -> None:
        marker_data = self._marker_positions()
        if marker_data is None:
            return
        if len(marker_data) == 2:
            (_, start_time, start_value), (_, end_time, end_value) = marker_data
            axis.plot(
                [start_time, end_time],
                [start_value, end_value],
                linestyle="--",
                linewidth=max(1.2, 1.5 * self._scale),
                color=self._plot_theme.grid,
                alpha=0.9,
                zorder=4,
            )
        colors = {"A": "#34C759", "B": "#FF9F0A"}
        for label, timestamp, value in marker_data:
            color = colors.get(label, self._plot_theme.title)
            marker_line = axis.axvline(timestamp, linestyle=":", linewidth=max(0.9, 1.1 * self._scale), color=color, alpha=0.55, zorder=3)
            setattr(marker_line, "_df_ignore_scale", True)
            axis.scatter([timestamp], [value], color=color, edgecolors=self._plot_theme.legend_edge, linewidths=0.8, s=max(62, 78 * self._scale), zorder=6)
            axis.annotate(
                label,
                xy=(timestamp, value),
                xytext=(0, 12 if label == "A" else -18),
                textcoords="offset points",
                ha="center",
                fontsize=max(10, self._tick_size + 1),
                fontweight="bold",
                color=self._plot_theme.title,
                bbox={"boxstyle": "round,pad=0.25", "fc": self._plot_theme.legend_bg, "ec": color, "alpha": 0.98},
            )

    def _draw_stage_overlay(self, mass_axis, temp_axis) -> None:
        bounds = self._stage_bounds()
        if bounds is None:
            return
        start_time, end_time = bounds
        for axis in (mass_axis, temp_axis):
            if axis is not None:
                axis.axvspan(start_time, end_time, color="#E8B04A", alpha=0.12)

    def _marker_positions(self) -> list[tuple[str, datetime, float]] | None:
        values = self.mass_series_values()
        self._ensure_marker_indices()
        first_idx = self._marker_indices.get("A")
        last_idx = self._marker_indices.get("B")
        if first_idx is None or last_idx is None:
            return None
        if not (0 <= first_idx < len(values)) or math.isnan(values[first_idx]):
            first_idx = self._first_finite_index(values)
        if not (0 <= last_idx < len(values)) or math.isnan(values[last_idx]):
            last_idx = self._last_finite_index(values)
        if first_idx is None or last_idx is None:
            return None
        self._marker_indices["A"] = first_idx
        self._marker_indices["B"] = last_idx
        if first_idx == last_idx:
            return [("A", self.mass_timestamps[first_idx], values[first_idx])]
        return [("A", self.mass_timestamps[first_idx], values[first_idx]), ("B", self.mass_timestamps[last_idx], values[last_idx])]

    def _marker_metrics(self) -> dict[str, str]:
        raw_mass = self._filtered_values(list(self.masses), series_key="mass")
        temps = self._filtered_values(list(self.temperatures), series_key="temperature")
        self._ensure_marker_indices()
        first_idx = self._marker_indices.get("A")
        last_idx = self._marker_indices.get("B")
        if first_idx is not None and (first_idx >= len(raw_mass) or math.isnan(raw_mass[first_idx])):
            first_idx = self._first_finite_index(raw_mass)
        if last_idx is not None and (last_idx >= len(raw_mass) or math.isnan(raw_mass[last_idx])):
            last_idx = self._last_finite_index(raw_mass)
        if first_idx is None or last_idx is None or first_idx == last_idx:
            return {}
        start_mass = raw_mass[first_idx]
        end_mass = raw_mass[last_idx]
        start_temp = temps[first_idx] if first_idx < len(temps) else math.nan
        end_temp = temps[last_idx] if last_idx < len(temps) else math.nan
        start_time = self.mass_timestamps[first_idx]
        end_time = self.mass_timestamps[last_idx]
        delta_mass = end_mass - start_mass
        delta_percent = ((delta_mass / start_mass) * 100.0) if start_mass and not math.isnan(start_mass) else math.nan
        delta_temp = end_temp - start_temp if not math.isnan(start_temp) and not math.isnan(end_temp) else math.nan
        delta_seconds = abs((end_time - start_time).total_seconds())
        return {
            "delta_mass": f"{delta_mass:.3f} г",
            "delta_mass_percent": f"{delta_percent:.2f} %",
            "delta_temperature": f"{delta_temp:.1f} °C" if not math.isnan(delta_temp) else "--",
            "delta_time": f"{delta_seconds:.1f} с",
        }

    def _ensure_marker_indices(self) -> None:
        values = list(self.masses)
        first_idx = self._first_finite_index(values)
        last_idx = self._last_finite_index(values)
        if first_idx is None or last_idx is None:
            self._marker_indices.clear()
            return
        self._marker_indices.setdefault("A", first_idx)
        self._marker_indices.setdefault("B", last_idx)
        for label in ("A", "B"):
            index = self._marker_indices.get(label)
            if index is None or index >= len(values) or math.isnan(values[index]):
                self._marker_indices[label] = first_idx if label == "A" else last_idx

    def _nearest_mass_index_by_x(self, x_value: float) -> int | None:
        if not self.mass_timestamps:
            return None
        target = self._coerce_datetime(mdates.num2date(x_value))
        if target is None:
            return None
        candidates = [
            (idx, abs((self._coerce_datetime(timestamp) - target).total_seconds()))
            for idx, timestamp in enumerate(self.mass_timestamps)
            if idx < len(self.masses) and not math.isnan(self.masses[idx]) and self._coerce_datetime(timestamp) is not None
        ]
        if not candidates:
            return None
        return min(candidates, key=lambda item: item[1])[0]

    def _pick_marker_label(self, event) -> str | None:
        marker_data = self._marker_positions()
        if marker_data is None or event.inaxes is None:
            return None
        for label, timestamp, value in marker_data:
            px, py = event.inaxes.transData.transform((mdates.date2num(timestamp), value))
            distance = math.hypot(px - event.x, py - event.y)
            if distance <= max(22.0, 26.0 * self._scale):
                return label
        return None

    def _dtg_extreme(self) -> str:
        analysis = self._dtg_analysis()
        main_peak = analysis.get("main_peak")
        if main_peak is None:
            return "идёт анализ"
        peak = float(main_peak["value"])
        return f"{peak:.4f} {self._dtg_unit()}"

    def _stage_bounds(self) -> tuple[datetime, datetime] | None:
        dtg = self._dtg_values(list(self.mass_timestamps), self.mass_series_values())
        finite = [(index, abs(value)) for index, value in enumerate(dtg) if not math.isnan(value)]
        if len(finite) >= 3 and self.mass_timestamps:
            peak_index, peak_value = max(finite, key=lambda item: item[1])
            threshold = peak_value * 0.18
            start = peak_index
            end = peak_index
            while start > 0 and not math.isnan(dtg[start - 1]) and abs(dtg[start - 1]) >= threshold:
                start -= 1
            while end < len(dtg) - 1 and not math.isnan(dtg[end + 1]) and abs(dtg[end + 1]) >= threshold:
                end += 1
            return self.mass_timestamps[start], self.mass_timestamps[end]
        profile = self._get_heating_profile()
        if profile.has_data and profile.start_index is not None and profile.stable_index is not None:
            return profile.timestamps[profile.start_index], profile.timestamps[profile.stable_index]
        return None

    def _stage_window(self) -> str:
        bounds = self._stage_bounds()
        if bounds is None:
            return "--"
        start, end = bounds
        return self._format_summary_range(start, end)

    def _first_finite(self, values: list[float]) -> float | None:
        return first_finite(values)

    def _first_finite_index(self, values: list[float]) -> int | None:
        return first_finite_index(values)

    def _last_finite_index(self, values: list[float]) -> int | None:
        return last_finite_index(values)

    def _sync_time_limits(self) -> None:
        if not self.axes:
            return
        # DTG vs T использует числовую ось температуры по X.
        # Временные xlim здесь недопустимы — иначе график становится пустым.
        if self._view_mode == self.VIEW_DTG_VS_TEMP:
            return
        if self._plot_range_mode == self.RANGE_SEGMENT and self.timestamps:
            right = self.timestamps[-1] + timedelta(seconds=self._x_pad_seconds)
            left = right - timedelta(seconds=max(10.0, self._manual_x_seconds))
            for axis in self.axes:
                axis.set_xlim(left, right)
            return
        if len(self.timestamps) == 1:
            center = self.timestamps[0]
            left = center - timedelta(seconds=max(1.0, self._x_pad_seconds))
            right = center + timedelta(seconds=max(1.0, self._x_pad_seconds))
        elif len(self.timestamps) > 1:
            left = self.timestamps[0] - timedelta(seconds=self._x_pad_seconds)
            right = self.timestamps[-1] + timedelta(seconds=self._x_pad_seconds)
        else:
            return
        for axis in self.axes:
            axis.set_xlim(left, right)

    def _apply_scale_limits(self) -> None:
        self._sync_time_limits()
        self._draw_selection_overlay()
        if not self.axes:
            return
        if self._autoscale_enabled:
            for axis in self.axes:
                self._apply_y_headroom(axis)
            return
        self._apply_manual_limits()

    def _apply_y_headroom(self, axis) -> None:
        role = self._axis_role(axis)
        lines = [line for line in axis.get_lines() if not getattr(line, "_df_ignore_scale", False)]
        finite_values: list[float] = []
        for line in lines:
            for value in line.get_ydata():
                try:
                    numeric = float(value)
                except (TypeError, ValueError):
                    continue
                if not math.isnan(numeric):
                    finite_values.append(numeric)
        if not finite_values:
            return
        ymin = min(finite_values)
        ymax = max(finite_values)
        headroom = self._y_headroom

        # Для температурных осей округляем до ближайших 50 вверх
        if role == "temp":
            # Округляем ymax до ближайших 50 вверх
            ymax_rounded = math.ceil(ymax / 50.0) * 50.0
            # Добавляем небольшой буфер (5%) чтобы избежать скачков при малых изменениях
            buffer = ymax_rounded * 0.05
            ymax = ymax_rounded
            ymin = min(ymin - max(0.0, headroom * 0.05), 0.0)
        elif role == "dtg" and ymin != ymax:
            # Запас ровно 15% от фактического максимума, но не меньше 0.02 г/мин.
            ymax = max(ymax * 1.15, 0.02)
            if ymin < 0.0:
                ymin -= (ymax - ymin) * 0.03
            else:
                ymin = 0.0
        elif role == "forecast" and ymax != ymin:
            span = ymax - ymin
            ymin -= span * 0.08
            ymax += span * 0.10
        elif role == "dtdt" and ymin != ymax:
            span = ymax - ymin
            if span < 1e-6:
                ymin, ymax = -1.0, 1.0
            else:
                ymin -= span * 0.10
                ymax += span * 0.12
        elif ymin == ymax:
            ymin -= max(1.0, headroom * 0.2)
            ymax += max(1.0, headroom)
        else:
            ymin -= max(0.0, headroom * 0.05)
            ymax += headroom

        ymin, ymax = self._stabilize_y_limits(role, ymin, ymax)
        axis.set_ylim(ymin, ymax)

    def _apply_manual_limits(self) -> None:
        if self._view_mode == self.VIEW_DTG_VS_TEMP:
            self._apply_manual_limits_dtg_vs_temp()
            return
        if not self.timestamps:
            return
        if self._plot_range_mode == self.RANGE_FULL:
            left = self.timestamps[0] - timedelta(seconds=self._x_pad_seconds)
            right = self.timestamps[-1] + timedelta(seconds=self._x_pad_seconds)
        else:
            right = self.timestamps[-1] + timedelta(seconds=self._x_pad_seconds)
            left = right - timedelta(seconds=self._manual_x_seconds)
        for axis in self.axes:
            axis.set_xlim(left, right)
            lines = [line for line in axis.get_lines() if not getattr(line, "_df_ignore_scale", False)]
            finite_values: list[float] = []
            for line in lines:
                x_values = line.get_xdata()
                y_values = line.get_ydata()
                for x_val, y_val in zip(x_values, y_values):
                    try:
                        x_num = float(x_val)
                        y_num = float(y_val)
                    except (TypeError, ValueError):
                        continue
                    if math.isnan(y_num):
                        continue
                    point_time = self._coerce_datetime(mdates.num2date(x_num))
                    if point_time is None:
                        continue
                    if left <= point_time <= right:
                        finite_values.append(y_num)
            if not finite_values:
                continue
            ymax = max(finite_values) + self._y_headroom
            ymin = ymax - self._manual_y_span
            if ymin >= ymax:
                ymin = ymax - max(1.0, self._manual_y_span)
            axis.set_ylim(ymin, ymax)

    def _apply_manual_limits_dtg_vs_temp(self) -> None:
        """Ручные лимиты для DTG vs T (числовая ось X = температура)."""
        for axis in self.axes:
            lines = [line for line in axis.get_lines() if not getattr(line, "_df_ignore_scale", False)]
            points: list[tuple[float, float]] = []
            for line in lines:
                for x_val, y_val in zip(line.get_xdata(), line.get_ydata()):
                    try:
                        x_num = float(x_val)
                        y_num = float(y_val)
                    except (TypeError, ValueError):
                        continue
                    if math.isnan(x_num) or math.isnan(y_num):
                        continue
                    points.append((x_num, y_num))
            if not points:
                continue
            x_values = [item[0] for item in points]
            y_values = [item[1] for item in points]
            left = min(x_values)
            right = max(x_values)
            if left == right:
                pad = max(1.0, abs(left) * 0.05)
                left -= pad
                right += pad
            axis.set_xlim(left, right)
            ymax = max(y_values) + self._y_headroom
            ymin = ymax - self._manual_y_span
            if ymin >= ymax:
                ymin = ymax - max(1.0, self._manual_y_span)
            axis.set_ylim(ymin, ymax)

    def _series_values(self, values: list[float], *, series_key: str = "all") -> list[float]:
        return build_series_values(
            self._filtered_values(values, series_key=series_key),
            smooth=self._smooth_enabled,
        )

    def mass_series_values(self) -> list[float]:
        return build_mass_series_values(
            self._filtered_values(list(self.masses), series_key="mass"),
            normalized=self._normalization_enabled,
            smooth=self._smooth_enabled,
        )

    def _delta_values(self, values: list[float], *, series_key: str = "all") -> list[float]:
        return build_delta_values(
            self._filtered_values(values, series_key=series_key),
            smooth=self._smooth_enabled,
        )

    def _dtg_values(self, timestamps: list[datetime], values: list[float], *, smooth: bool | None = None) -> list[float]:
        # DTG считается по окну усреднения: попиксельная производная на шаге 0.085 с
        # даёт только шум квантования весов.
        return build_cumulative_dtg_values(
            timestamps,
            values,
            window_seconds=self._dtg_window_seconds,
            smooth=self._smooth_enabled if smooth is None else smooth,
        )

    def _cumulative_dtg_values(
        self,
        timestamps: list[datetime],
        values: list[float],
        *,
        smooth: bool | None = None,
    ) -> list[float]:
        return build_cumulative_dtg_values(
            timestamps,
            values,
            window_seconds=float(self._dtg_window_seconds),
            smooth=self._smooth_enabled if smooth is None else smooth,
        )

    def _dtg_analysis(self) -> dict[str, object]:
        cached = self._get_dtg_result()
        if cached is not None:
            return dict(cached["analysis"])
        return {
            "peaks": [],
            "main_peak": None,
            "main_peaks": [],
            "mean": None,
        }

    def _dtg_summary(self) -> dict[str, str]:
        analysis = self._dtg_analysis()
        mean_value = analysis.get("mean")
        main_peak = analysis.get("main_peak")
        main_peaks = list(analysis.get("main_peaks", []))
        peaks = analysis.get("peaks", [])
        if mean_value is None:
            mean_text = "идёт анализ"
        else:
            mean_text = f"{float(mean_value):.4f} {self._dtg_unit()}"
        if main_peak is None:
            main_peak_text = "идёт анализ"
        else:
            lines = []
            for index, peak in enumerate(main_peaks or [main_peak], start=1):
                cumulative = float(peak.get("cumulative_change", 0.0))
                value = float(peak["value"])
                shown_value = abs(value) if self._dtg_abs_enabled else value
                lines.append(
                    f"{index}. {shown_value:.4f} {self._dtg_unit()} "
                    f"({self._format_summary_timestamp(peak['timestamp'])}, "
                    f"накопление {cumulative:+.4f} г)"
                )
            main_peak_text = "\n".join(lines)
        peak_lines = []
        for index, peak in enumerate(peaks, start=1):
            cumulative = float(peak.get("cumulative_change", 0.0))
            start = self._format_summary_timestamp(peak.get("start"))
            end = self._format_summary_timestamp(peak.get("end"))
            peak_lines.append(
                f"{index}. {(abs(float(peak['value'])) if self._dtg_abs_enabled else float(peak['value'])):.4f} {self._dtg_unit()} "
                f"в {self._format_summary_timestamp(peak['timestamp'])}; "
                f"накопление {cumulative:+.4f} г; участок {start} - {end}"
            )
        return {
            "mean_dtg": mean_text,
            "main_peak_dtg": main_peak_text,
            "dtg_peak_count": str(len(peaks)),
            "dtg_peak_list": "\n".join(peak_lines) if peak_lines else "идёт анализ",
        }

    def _format_summary_timestamp(self, raw_timestamp: datetime | str | None) -> str:
        current = self._coerce_datetime(raw_timestamp)
        if current is None:
            return "--"
        if self._relative_time_axis and self.timestamps:
            base = self._coerce_datetime(self.timestamps[0])
            if base is not None:
                delta = max(0, int(round((current - base).total_seconds())))
                hours, rem = divmod(delta, 3600)
                minutes, seconds = divmod(rem, 60)
                return f"{hours:02d}:{minutes:02d}:{seconds:02d}"
        return current.strftime("%H:%M:%S")

    def _format_summary_range(self, start: datetime, end: datetime) -> str:
        return f"{self._format_summary_timestamp(start)} - {self._format_summary_timestamp(end)}"

    def _append_series_sample(
        self,
        target_timestamps: deque[datetime],
        target_values: deque[float],
        raw_timestamp: str | None,
        raw_value: float | None,
    ) -> None:
        append_series_sample(target_timestamps, target_values, raw_timestamp, raw_value)

    def _smooth_values(self, values: list[float], window: int = 5) -> list[float]:
        return smooth_values(values, window=window)

    def _render_style(self) -> dict[str, float | str]:
        if self._points_enabled:
            return {"marker": "o", "markersize": max(3.8, 4.6 * self._scale), "alpha": 0.9}
        return {"marker": "", "markersize": 0.0, "alpha": 0.95}

    def _draw_selection_overlay(self) -> None:
        if not self.axes or self._time_span_pick_start is None:
            return
        end = self._time_span_hover or self._time_span_pick_start
        left = mdates.date2num(min(self._time_span_pick_start, end))
        right = mdates.date2num(max(self._time_span_pick_start, end))
        for axis in self.axes:
            axis.axvspan(left, right, color="#4AB8A1", alpha=0.12, zorder=1)

    def _zoom_axes(self, factor: float) -> None:
        if factor <= 0 or not self.axes:
            return
        self._viewport_locked = True
        for axis in self.axes:
            low, high = axis.get_ylim()
            delta = 1.0 if low == high else (high - low) * factor / 2.0
            center = (low + high) / 2.0
            axis.set_ylim(center - delta, center + delta)
        if self.ax_main is not None:
            left_num, right_num = self.ax_main.get_xlim()
            center_num = (left_num + right_num) / 2.0
            half_span = max((right_num - left_num) * factor / 2.0, 1e-6)
            self.ax_main.set_xlim(center_num - half_span, center_num + half_span)
        self._capture_current_viewport()
        self.canvas.draw_idle()

    def _on_scroll(self, event) -> None:
        if not self._zoom_active or event.inaxes is None:
            return
        if getattr(event, "button", "") == "up":
            self._zoom_axes(0.88)
        elif getattr(event, "button", "") == "down":
            self._zoom_axes(1.14)

    def _set_axis_role(self, axis, role: str) -> None:
        setattr(axis, "_df_role", role)

    def _axis_role(self, axis) -> str:
        return str(getattr(axis, "_df_role", "mass"))

    def _ensure_cursor_guides(self, axis):
        guides = self._cursor_guides.get(axis)
        if guides is not None:
            return guides
        vline = axis.axvline(0.0, color=self._plot_theme.spine, linestyle=":", linewidth=1.0, alpha=0.9, visible=False)
        hline = axis.axhline(0.0, color=self._plot_theme.spine, linestyle=":", linewidth=1.0, alpha=0.9, visible=False)
        setattr(vline, "_df_ignore_scale", True)
        setattr(hline, "_df_ignore_scale", True)
        label = axis.annotate("", xy=(0, 0), xytext=(12, 12), textcoords="offset points", fontsize=max(8, self._tick_size), color=self._plot_theme.legend_text, bbox={"boxstyle": "round,pad=0.2", "fc": self._plot_theme.legend_bg, "ec": self._plot_theme.legend_edge, "alpha": 0.96}, visible=False)
        self._cursor_guides[axis] = (vline, hline, label)
        return self._cursor_guides[axis]

    def _hide_cursor_guides(self) -> None:
        for vline, hline, label in self._cursor_guides.values():
            vline.set_visible(False)
            hline.set_visible(False)
            label.set_visible(False)

    def _cursor_text(self, axis, x_value: float, y_value: float) -> str:
        timestamp = self._coerce_datetime(mdates.num2date(x_value))
        if timestamp is None:
            return f"--\n{y_value:.3f}"
        if self._relative_time_axis and self.timestamps:
            base_time = self._coerce_datetime(self.timestamps[0])
            if base_time is None:
                time_text = timestamp.strftime("%H:%M:%S")
            else:
                delta = max(0, int(round((timestamp - base_time).total_seconds())))
                hours, rem = divmod(delta, 3600)
                minutes, seconds = divmod(rem, 60)
                time_text = f"{hours:02d}:{minutes:02d}:{seconds:02d}"
        else:
            time_text = timestamp.strftime("%H:%M:%S")
        lines = [f"Время: {time_text}"]
        metric_map = [
            ("mass", self.mass_timestamps, self.mass_series_values(), f"Масса: {{value:.3f}} {self._mass_unit()}"),
            ("temperature", self.temperature_timestamps, self._series_values(list(self.temperatures), series_key="temperature"), "t Камера PV: {value:.1f} °C"),
            ("thermocouple", self.thermocouple_timestamps, self._series_values(list(self.thermocouple_temperatures), series_key="thermocouple"), "Термопара SV: {value:.1f} °C"),
        ]
        for series_key, timestamps, values, template in metric_map:
            if not self.is_series_visible(series_key):
                continue
            nearest = self._nearest_series_value(timestamp, timestamps, values)
            if nearest is None or math.isnan(nearest):
                continue
            lines.append(template.format(value=nearest))
        return "\n".join(lines)

    def _nearest_series_value(self, target: datetime, timestamps: list[datetime], values: list[float]) -> float | None:
        result = self._nearest_series_values([target], timestamps, values)
        return result[0] if result else None

    def _nearest_series_values(
        self,
        targets: list[datetime],
        timestamps: list[datetime],
        values: list[float],
    ) -> list[float]:
        """Ближайшее по времени значение для каждого target за один проход O(N+M).

        NaN-значения пропускаются. При равном расстоянии берётся более ранняя точка,
        как и в прежней реализации через min().
        """
        result: list[float] = [math.nan] * len(targets)
        if not targets or not timestamps:
            return result
        valid: list[tuple[datetime, float]] = []
        for ts, value in zip(timestamps, values):
            if ts is None:
                continue
            if value is None or (isinstance(value, float) and math.isnan(value)):
                continue
            valid.append((ts, float(value)))
        if not valid:
            return result
        valid.sort(key=lambda item: item[0])
        position = 0
        last = len(valid) - 1
        for index, target in enumerate(targets):
            if target is None:
                continue
            while position < last and valid[position + 1][0] <= target:
                position += 1
            best = valid[position]
            best_delta = abs((best[0] - target).total_seconds())
            if position < last:
                following = valid[position + 1]
                delta = abs((following[0] - target).total_seconds())
                if delta < best_delta:
                    best, best_delta = following, delta
            result[index] = best[1]
        return result


    def _coerce_datetime(self, value: str | datetime | None) -> datetime | None:
        return coerce_timestamp(value)

    def _draw_cursor_anchors(self) -> None:
        for anchor in self._cursor_anchor_points:
            axis = next((item for item in self.axes if self._axis_role(item) == anchor["role"]), None)
            if axis is None:
                continue
            axis.scatter([anchor["x"]], [anchor["y"]], color=self._plot_theme.title, s=18, zorder=6)
            axis.annotate(str(anchor["text"]), xy=(anchor["x"], anchor["y"]), xytext=(10, -10), textcoords="offset points", fontsize=max(8, self._tick_size), color=self._plot_theme.legend_text, bbox={"boxstyle": "round,pad=0.2", "fc": self._plot_theme.legend_bg, "ec": self._plot_theme.legend_edge, "alpha": 0.96})

    def _restore_hover_guides(self) -> None:
        if not self._cursor_probe_enabled or not self._last_hover_label:
            return
        if (time.monotonic() - self._last_hover_at) > 0.8:
            return
        axis = self.ax_main or (self.axes[0] if self.axes else None)
        if axis is None:
            return
        guides = self._ensure_cursor_guides(axis)
        guides[2].set_text(self._last_hover_label)
        guides[2].xy = (0, 0)
        guides[2].set_position((12, 12))
        guides[2].set_visible(True)

    def _on_mouse_move(self, event) -> None:
        if self._active_dtg_label_key is not None:
            self._drag_dtg_label(event)
            return
        if self._subplot_resize_active:
            self._resize_subplot_right(event)
            return
        if self._time_span_pick_callback is not None and event.inaxes is not None and event.xdata is not None:
            hover = self._coerce_datetime(mdates.num2date(event.xdata))
            if hover is not None and hover != self._time_span_hover:
                self._time_span_hover = hover
                self._blit_selection(event.inaxes)
            return
        if self._pick_dtg_label(event) is not None:
            try:
                self.canvas_widget.configure(cursor="fleur")
            except Exception:
                pass
            return
        if self._is_near_subplot_right_edge(event):
            try:
                self.canvas_widget.configure(cursor="sb_h_double_arrow")
            except Exception:
                pass
            return
        if self._markers_enabled and event.inaxes is not None and event.x is not None and event.y is not None:
            picked = self._pick_marker_label(event)
            try:
                self.canvas_widget.configure(cursor="hand2" if picked is not None or self._active_marker_label else "")
            except Exception:
                pass
        if self._markers_enabled and self._active_marker_label and event.inaxes is not None and event.xdata is not None:
            nearest_idx = self._nearest_mass_index_by_x(event.xdata)
            if nearest_idx is not None:
                self._marker_indices[self._active_marker_label] = nearest_idx
                if event.inaxes is not None:
                    if self._blit_bg is None:
                        self._blit_prepare(event.inaxes)
                    self._blit_redraw()
            return
        elif not self._cursor_probe_enabled:
            try:
                self.canvas_widget.configure(cursor="")
            except Exception:
                pass
        if not self._cursor_probe_enabled or event.inaxes is None or event.xdata is None or event.ydata is None:
            if (time.monotonic() - self._last_hover_at) > 0.8:
                self._hide_cursor_guides()
                self.canvas.draw_idle()
            return
        self._hide_cursor_guides()
        vline, hline, label = self._ensure_cursor_guides(event.inaxes)
        vline.set_xdata([event.xdata, event.xdata])
        hline.set_ydata([event.ydata, event.ydata])
        label.xy = (event.xdata, event.ydata)
        hover_text = self._cursor_text(event.inaxes, event.xdata, event.ydata)
        label.set_text(hover_text)
        vline.set_visible(True)
        hline.set_visible(True)
        label.set_visible(True)
        self._last_hover_label = hover_text
        self._last_hover_at = time.monotonic()
        self.canvas.draw_idle()

    def _on_axes_leave(self, _event) -> None:
        if self._cursor_probe_enabled:
            self._hide_cursor_guides()
            self.canvas.draw_idle()

    def _on_mouse_click(self, event) -> None:
        if self._view_mode == self.VIEW_DTG and getattr(event, "button", None) == 3:
            self._open_dtg_context_menu(event)
            return
        if getattr(event, "button", None) == 1:
            picked_label = self._pick_dtg_label(event)
            if picked_label is not None:
                self._active_dtg_label_key = picked_label
                self._active_dtg_dragging = True
                try:
                    self.canvas_widget.configure(cursor="fleur")
                except Exception:
                    pass
                return
        if getattr(event, "button", None) == 1 and self._is_near_subplot_right_edge(event):
            self._subplot_resize_active = True
            try:
                self.canvas_widget.configure(cursor="sb_h_double_arrow")
            except Exception:
                pass
            return
        if getattr(event, "button", None) == 3 and self._zoom_active:
            self.reset_view()
            return
        if self._time_span_pick_callback is not None and event.inaxes is not None and event.xdata is not None:
            if getattr(event, "button", None) == 3:
                self.cancel_interactive_pick()
                return
            picked = self._coerce_datetime(mdates.num2date(event.xdata))
            if picked is None:
                return
            if self._time_span_pick_start is None:
                self._time_span_pick_start = picked
                self._time_span_hover = picked
                self._request_view_render()
                return
            callback = self._time_span_pick_callback
            start = self._time_span_pick_start
            self._time_span_pick_callback = None
            self._time_span_pick_start = None
            self._time_span_hover = None
            self._blit_finish()
            self._request_view_render()
            callback(min(start, picked), max(start, picked))
            return
        if self._point_pick_callback is not None and event.inaxes is not None and event.xdata is not None:
            nearest_idx = self._nearest_mass_index_by_x(event.xdata)
            if nearest_idx is None:
                return
            callback = self._point_pick_callback
            self._point_pick_callback = None
            callback(
                {
                    "index": nearest_idx,
                    "timestamp": self.mass_timestamps[nearest_idx],
                    "mass": self.masses[nearest_idx],
                }
            )
            return
        if self._markers_enabled and event.inaxes is not None and event.xdata is not None:
            picked = self._pick_marker_label(event)
            if getattr(event, "button", None) == 3 and picked is not None:
                self._marker_indices.clear()
                self._active_marker_label = None
                self._ensure_marker_indices()
                self._request_view_render()
                return
            if picked is not None:
                self._active_marker_label = picked
                nearest_idx = self._nearest_mass_index_by_x(event.xdata)
                if nearest_idx is not None:
                    self._marker_indices[picked] = nearest_idx
                    self._request_view_render()
                return
        if not self._cursor_probe_enabled or event.inaxes is None or event.xdata is None or event.ydata is None:
            return
        self._cursor_anchor_points.append({"role": self._axis_role(event.inaxes), "x": event.xdata, "y": event.ydata, "text": self._cursor_text(event.inaxes, event.xdata, event.ydata).replace("\n", " | ")})
        self._request_view_render()

    def _on_mouse_release(self, _event) -> None:
        if self._active_dtg_label_key is not None:
            self._active_dtg_label_key = None
            self._active_dtg_dragging = False
            was_blit = self._blit_bg is not None
            self._blit_finish()
            try:
                self.canvas_widget.configure(cursor="")
            except Exception:
                pass
            if was_blit:
                self._request_view_render()
            return
        if self._subplot_resize_active:
            self._subplot_resize_active = False
            try:
                self.canvas_widget.configure(cursor="")
            except Exception:
                pass
            return
        self._active_marker_label = None
        # Запоминаем позицию перетянутой легенды для каждого режима оси.
        try:
            for axis in self.axes:
                legend = axis.get_legend()
                if legend is None:
                    continue
                role = self._axis_role(axis)
                loc = getattr(legend, "_loc", None)
                if role and loc is not None:
                    self._legend_locs[role] = loc
        except Exception:
            pass
        if self._zoom_active or self._pan_active or self._viewport_locked:
            self._capture_current_viewport()

    def _dtg_peak_key(self, peak: dict[str, object]) -> str:
        timestamp = peak.get("timestamp")
        if isinstance(timestamp, datetime):
            return timestamp.isoformat()
        return str(timestamp)

    def _pick_dtg_label(self, event) -> str | None:
        if event is None or event.x is None or event.y is None:
            return None
        renderer = None
        try:
            renderer = self.canvas.get_renderer()
        except Exception:
            renderer = None
        for key, annotation in reversed(self._dtg_label_artists):
            try:
                contains, _ = annotation.contains(event)
                if contains:
                    return key
            except Exception:
                pass
            if renderer is None:
                continue
            try:
                bbox = annotation.get_window_extent(renderer=renderer).expanded(1.12, 1.25)
            except Exception:
                continue
            if bbox.contains(event.x, event.y):
                return key
            try:
                text_xy = annotation.get_window_extent(renderer=renderer).get_points().mean(axis=0)
                dx = float(event.x) - float(text_xy[0])
                dy = float(event.y) - float(text_xy[1])
                if (dx * dx + dy * dy) <= (26.0 * 26.0):
                    return key
            except Exception:
                pass
        return None

    def _blit_prepare(self, axes) -> bool:
        """Кэширует фон осей, чтобы при перетаскивании рисовать только подписи."""
        try:
            artists = [a for a in list(axes.texts) if a.get_visible()]
            for artist in artists:
                artist.set_animated(True)
            self.canvas.draw()
            self._blit_axes = axes
            self._blit_bg = self.canvas.copy_from_bbox(axes.bbox)
            self._blit_artists = artists
            return True
        except Exception:
            self.logger.debug("blit prepare failed", exc_info=True)
            self._blit_bg = None
            return False

    def _blit_redraw(self) -> None:
        if self._blit_bg is None or self._blit_axes is None:
            return
        try:
            self.canvas.restore_region(self._blit_bg)
            for artist in self._blit_artists:
                self._blit_axes.draw_artist(artist)
            self.canvas.blit(self._blit_axes.bbox)
        except Exception:
            self._blit_finish()

    def _blit_finish(self) -> None:
        artists = getattr(self, "_blit_artists", None) or []
        for artist in artists:
            try:
                artist.set_animated(False)
            except Exception:
                pass
        self._blit_artists = []
        self._blit_bg = None
        self._blit_axes = None
        self._span_patch = None

    def _blit_selection(self, axes) -> None:
        """Выделение области при обрезке рисуется поверх кэша фона, без полного ререндера."""
        try:
            if self._time_span_pick_start is None:
                return
            if self._blit_bg is None:
                self._blit_prepare(axes)
                self._span_patch = None
            end = self._time_span_hover or self._time_span_pick_start
            left = mdates.date2num(min(self._time_span_pick_start, end))
            right = mdates.date2num(max(self._time_span_pick_start, end))
            patch = getattr(self, "_span_patch", None)
            if patch is None or patch.axes is not axes:
                patch = Rectangle(
                    (left, 0.0),
                    max(1e-9, right - left),
                    1.0,
                    transform=axes.get_xaxis_transform(),
                    color="#4AB8A1",
                    alpha=0.20,
                    zorder=2,
                )
                patch.set_animated(True)
                axes.add_patch(patch)
                self._span_patch = patch
                self._blit_artists.append(patch)
            else:
                patch.set_x(left)
                patch.set_width(max(1e-9, right - left))
            self._blit_redraw()
        except Exception:
            self.logger.debug("blit selection failed", exc_info=True)

    def _drag_dtg_label(self, event) -> None:
        if event is None or event.x is None or event.y is None or self._active_dtg_label_key is None:
            return
        annotation = next(
            (artist for key, artist in self._dtg_label_artists if key == self._active_dtg_label_key),
            None,
        )
        if annotation is None or annotation.axes is None:
            return
        anchor_x, anchor_y = annotation.xy
        try:
            if isinstance(anchor_x, datetime):
                anchor_x = mdates.date2num(anchor_x)
            anchor_x = float(anchor_x)
            anchor_y = float(anchor_y)
            point_x, point_y = annotation.axes.transData.transform((anchor_x, anchor_y))
        except Exception:
            return
        dpi = max(1.0, float(self.figure.dpi))
        offset = ((event.x - point_x) * 72.0 / dpi, (event.y - point_y) * 72.0 / dpi)
        self._dtg_label_offsets[self._active_dtg_label_key] = offset
        annotation.set_position(offset)
        if self._blit_bg is None:
            self._blit_prepare(annotation.axes)
        self._blit_redraw()

    def _open_dtg_context_menu(self, event) -> None:
        try:
            menu = Menu(self.canvas_widget, tearoff=False)
            picked_key = self._pick_dtg_label(event)
            if picked_key is not None:
                menu.add_command(
                    label="Удалить маркер/подсказку",
                    command=lambda key=picked_key: self._delete_dtg_peak_marker(key),
                )
            else:
                menu.add_command(
                    label="Создать маркер",
                    command=lambda ev=event: self._create_dtg_manual_marker(ev),
                )
            menu.add_command(
                label="Сброс удалённых авто-маркеров",
                command=self._reset_deleted_dtg_markers,
            )
            menu.add_separator()
            menu.add_command(
                label=("Скрыть значимые пики" if self._dtg_show_significant else "Показать значимые пики"),
                command=self._toggle_dtg_significant_peaks,
            )
            menu.add_command(
                label=("Скрыть главные события" if self._dtg_show_main_events else "Показать главные события"),
                command=self._toggle_dtg_main_events,
            )
            menu.tk_popup(int(getattr(event, "guiEvent", None).x_root) if getattr(event, "guiEvent", None) else 0, int(getattr(event, "guiEvent", None).y_root) if getattr(event, "guiEvent", None) else 0)
            menu.grab_release()
        except Exception:
            pass

    def _delete_dtg_peak_marker(self, peak_key: str) -> None:
        self._dtg_deleted_peak_keys.add(peak_key)
        self._request_view_render()

    def _reset_deleted_dtg_markers(self) -> None:
        self._dtg_deleted_peak_keys.clear()
        self._request_view_render()

    def _toggle_dtg_significant_peaks(self) -> None:
        self._dtg_show_significant = not self._dtg_show_significant
        self._series_visibility["dtg_peaks"] = self._dtg_show_significant
        self._request_view_render()

    def _toggle_dtg_main_events(self) -> None:
        self._dtg_show_main_events = not self._dtg_show_main_events
        self._request_view_render()

    def _create_dtg_manual_marker(self, event) -> None:
        analysis = self._dtg_analysis()
        timestamps = list(analysis.get("timestamps", []))
        trend_values = list(analysis.get("trend_values", []))
        if not timestamps or not trend_values:
            return
        clicked = None
        if event is not None and event.xdata is not None:
            clicked = self._coerce_datetime(mdates.num2date(event.xdata))
        if clicked is None:
            return
        nearest_idx = min(range(len(timestamps)), key=lambda i: abs((timestamps[i] - clicked).total_seconds()))
        value = float(trend_values[nearest_idx]) if nearest_idx < len(trend_values) else 0.0
        self._dtg_manual_markers.append(
            {"timestamp": timestamps[nearest_idx], "value": value}
        )
        self._request_view_render()

    def _is_near_subplot_right_edge(self, event) -> bool:
        if event is None or event.x is None or event.y is None or not self.axes:
            return False
        axis = event.inaxes or self.axes[0]
        bbox = axis.bbox
        if not (bbox.y0 <= event.y <= bbox.y1):
            return False
        return abs(event.x - bbox.x1) <= max(7.0, 8.0 * self._scale)

    def _resize_subplot_right(self, event) -> None:
        if event is None or event.x is None:
            return
        width = max(1.0, float(self.figure.bbox.width))
        left = float(self.figure.subplotpars.left)
        maximum = 0.88 if self._view_mode == self.VIEW_DTG else 0.96
        minimum = min(maximum - 0.05, left + 0.38)
        right = min(maximum, max(minimum, event.x / width))
        self._subplot_right_override = right
        self.figure.subplots_adjust(right=right)
        self.canvas.draw_idle()

    def _reset_toolbar_modes(self) -> None:
        if self._zoom_active:
            self._toolbar.zoom()
            self._zoom_active = False
        if self._pan_active:
            self._toolbar.pan()
            self._pan_active = False

    def _capture_current_viewport(self) -> None:
        if self.ax_main is not None:
            left, right = self.ax_main.get_xlim()
            self._saved_xlim = (float(left), float(right))
        self._saved_ylim_by_role = {}
        for axis in self.axes:
            low, high = axis.get_ylim()
            self._saved_ylim_by_role[self._axis_role(axis)] = (float(low), float(high))

    def _apply_saved_viewport(self) -> None:
        if self._saved_xlim is not None:
            for axis in self.axes:
                axis.set_xlim(*self._saved_xlim)
        for axis in self.axes:
            saved = self._saved_ylim_by_role.get(self._axis_role(axis))
            if saved is not None:
                axis.set_ylim(*saved)

    def _stabilize_y_limits(self, role: str, ymin: float, ymax: float) -> tuple[float, float]:
        current = self._sticky_y_limits.get(role)
        if current is None:
            self._sticky_y_limits[role] = (ymin, ymax)
            return ymin, ymax
        low, high = current

        # Для температурных осей используем специальную логику с округлением до 50
        if role == "temp":
            # Округляем ymax до ближайших 50 вверх
            ymax_rounded = math.ceil(ymax / 50.0) * 50.0

            # Буферизация: меняем high только если новое значение отличается на 10+ единиц
            # Это предотвращает скачки при малых изменениях (например, 350 -> 351)
            if abs(ymax_rounded - high) >= 10.0:
                high = ymax_rounded

            # ymin остаётся как есть или 0
            low = min(ymin, 0.0)

            self._sticky_y_limits[role] = (low, high)
            return low, high

        # Для остальных осей (масса) используем старую логику
        margin = max(1.0, self._y_headroom * 0.35)
        shrink_margin = margin * 3.0

        # Гарантируем минимум headroom сверху от максимального значения
        min_high = ymax + self._y_headroom

        if ymax > high - margin:
            high = max(min_high, ymax + margin * 0.5)
        elif ymax < high - shrink_margin:
            high = max(min_high, ymax + margin)
        else:
            # Если значение в пределах - всё равно проверяем минимальный headroom
            high = max(high, min_high)

        if ymin < low + margin:
            low = ymin - margin * 0.5
        elif ymin > low + shrink_margin:
            low = ymin - margin
        if low >= high:
            high = low + max(1.0, self._manual_y_span)
        self._sticky_y_limits[role] = (low, high)
        return low, high

    @property
    def _label_size(self) -> int:
        return max(10, int(10 * self._scale))

    @property
    def _tick_size(self) -> int:
        return max(9, int(9 * self._scale))

    @property
    def _title_size(self) -> int:
        return max(13, int(15 * self._scale))

    @staticmethod
    def _last_finite(values: list[float]) -> float | None:
        return last_finite(values)
