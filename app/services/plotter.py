from __future__ import annotations

import logging
import math
import time
from datetime import datetime, timedelta
from pathlib import Path
from tkinter import Misc, ttk

import matplotlib.dates as mdates
import matplotlib.ticker as mticker
from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg, NavigationToolbar2Tk
from matplotlib.figure import Figure

from app.models import MeasurementRecord
from app.services.heating_profile import (
    HeatingProfileResult,
    build_heating_profile,
    summarize_furnace_profile,
)
from app.services.noise_filter import (
    NoiseReductionConfig,
    apply_noise_reduction,
    auto_noise_reduction,
)
from app.services.plot_series_helpers import (
    append_series_sample,
    coerce_timestamp,
    detect_dtg_peaks,
    dtg_trend_values,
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
        self._normalization_enabled = False
        self._markers_enabled = False
        self._marker_indices: dict[str, int] = {}
        self._active_marker_label: str | None = None
        self._stage_analysis_enabled = False
        self._autoscale_enabled = True
        self._manual_x_seconds = 600.0
        self._manual_y_span = 250.0
        self._y_headroom = 50.0
        self._plot_range_mode = self.RANGE_SEGMENT
        self._display_paused = False
        self._viewport_locked = False
        self._saved_xlim: tuple[float, float] | None = None
        self._saved_ylim_by_role: dict[str, tuple[float, float]] = {}
        self._sticky_y_limits: dict[str, tuple[float, float]] = {}
        self._x_pad_seconds = 2.0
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
        self._series_visibility = {"mass": True, "temperature": True, "thermocouple": True, "heating_profile": True}
        self._heating_profile_enabled = False
        self._heating_profile_dirty = True
        self._heating_profile_result = HeatingProfileResult([], [], "temperature", ())
        self._display_max_points = max_points
        self._noise_reduction = NoiseReductionConfig()

        # Буферизация для плавной отрисовки
        self._render_buffer_enabled = True
        self._render_buffer_delay_ms = 150
        self._render_pending = False
        self._last_render_time = 0.0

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
        self._render_current_view()

    def set_plot_range_mode(self, range_mode: str) -> None:
        if range_mode not in {self.RANGE_SEGMENT, self.RANGE_FULL}:
            return
        if range_mode == self._plot_range_mode:
            return
        self._plot_range_mode = range_mode
        self._viewport_locked = False
        self._saved_xlim = None
        self._render_current_view()

    def toggle_time_axis_mode(self) -> bool:
        self._relative_time_axis = not self._relative_time_axis
        self._render_current_view()
        return self._relative_time_axis

    def set_view_mode(self, view_mode: str) -> None:
        if view_mode == self._view_mode:
            return
        self._view_mode = view_mode
        if view_mode == self.VIEW_DTG:
            self._smooth_enabled = True
        self._reset_toolbar_modes()
        self._render_current_view()

    def set_render_mode(self, render_mode: str) -> None:
        if render_mode == self.RENDER_POINTS:
            self._points_enabled = True
            self._render_mode = self.RENDER_POINTS
        elif render_mode == self.RENDER_SMOOTH:
            self._smooth_enabled = True
        else:
            self._points_enabled = False
            self._render_mode = self.RENDER_LINE
        self._render_current_view()

    def toggle_points(self) -> bool:
        self._points_enabled = not self._points_enabled
        self._render_mode = self.RENDER_POINTS if self._points_enabled else self.RENDER_LINE
        self._render_current_view()
        return self._points_enabled

    def toggle_smoothing(self) -> bool:
        self._smooth_enabled = not self._smooth_enabled
        self._render_current_view()
        return self._smooth_enabled

    def toggle_normalization(self) -> bool:
        self._normalization_enabled = not self._normalization_enabled
        self._render_current_view()
        return self._normalization_enabled

    def toggle_markers(self) -> bool:
        self._markers_enabled = not self._markers_enabled
        if self._markers_enabled:
            self._marker_indices.clear()
            self._ensure_marker_indices()
        else:
            self._active_marker_label = None
            self._marker_indices.clear()
        self._render_current_view()
        return self._markers_enabled

    def toggle_stage_analysis(self) -> bool:
        self._stage_analysis_enabled = not self._stage_analysis_enabled
        self._render_current_view()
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
        self._render_current_view()

    def toggle_heating_profile(self) -> bool:
        self._heating_profile_enabled = not self._heating_profile_enabled
        if self._heating_profile_enabled:
            self._series_visibility["heating_profile"] = True
            self._heating_profile_dirty = True
        self._render_current_view()
        return self._heating_profile_enabled

    def apply_series_styles(self, overrides: dict[str, dict[str, object]]) -> None:
        self._series_style_overrides = {key: self._sanitize_series_style(value) for key, value in overrides.items()}
        self._render_current_view()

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
        self._render_current_view()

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
        self._render_current_view()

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
        result = self._get_heating_profile()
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
        return summary

    def set_noise_reduction(self, config: NoiseReductionConfig) -> None:
        self._noise_reduction = config
        self._heating_profile_dirty = True
        self._render_current_view()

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
        self._render_current_view()

    def cancel_interactive_pick(self) -> None:
        self._point_pick_callback = None
        self._time_span_pick_callback = None
        self._time_span_pick_start = None
        self._time_span_hover = None
        self._render_current_view()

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
            self._render_current_view()

    def update(self, record: MeasurementRecord, *, render: bool = True) -> None:
        timestamp = self._coerce_datetime(record.timestamp)
        if timestamp is None:
            return
        self.timestamps.append(timestamp)
        self._append_series_sample(self.mass_timestamps, self.masses, record.mass_timestamp, record.mass)
        previous_temp_points = len(self.temperature_timestamps)
        previous_thermocouple_points = len(self.thermocouple_timestamps)
        self._append_series_sample(self.temperature_timestamps, self.temperatures, record.furnace_pv_timestamp, record.furnace_pv)
        self._append_series_sample(self.thermocouple_timestamps, self.thermocouple_temperatures, record.furnace_sv_timestamp, record.furnace_sv)
        if len(self.temperature_timestamps) != previous_temp_points or len(self.thermocouple_timestamps) != previous_thermocouple_points:
            self._heating_profile_dirty = True
        if not render:
            return

        # Буферизованная отрисовка для плавности
        if self._render_buffer_enabled and not self._display_paused:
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
        else:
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
        self._render_current_view()

    def clear(self) -> None:
        self.timestamps.clear()
        self.mass_timestamps.clear()
        self.temperature_timestamps.clear()
        self.thermocouple_timestamps.clear()
        self.masses.clear()
        self.temperatures.clear()
        self.thermocouple_temperatures.clear()
        self._heating_profile_dirty = True
        self._heating_profile_result = HeatingProfileResult([], [], "temperature", ())
        self._cursor_anchor_points.clear()
        self._marker_indices.clear()
        self._active_marker_label = None
        self._render_current_view()

    def set_series_visible(self, series_key: str, visible: bool) -> None:
        if series_key in self._series_visibility:
            self._series_visibility[series_key] = visible
            self._render_current_view()

    def is_series_visible(self, series_key: str) -> bool:
        return bool(self._series_visibility.get(series_key, True))

    def legend_items(self) -> list[dict[str, object]]:
        items: list[dict[str, object]] = []
        for key in self.available_series_keys():
            style = self._series_style(key)
            items.append({"key": key, "label": self._series_display_name(key), "color": style["color"], "linestyle": style["linestyle"], "linewidth": style["linewidth"], "visible": self.is_series_visible(key)})
        return items

    def available_series_keys(self) -> list[str]:
        if self._view_mode in {self.VIEW_MASS, self.VIEW_DTG}:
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

    def _render_current_view(self) -> None:
        if self._viewport_locked:
            self._capture_current_viewport()
        self.figure.clear()
        self.axes = []
        self.ax_main = None
        self.ax_secondary = None
        self._cursor_guides.clear()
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
        else:
            self._draw_delta_view()
        self.figure.subplots_adjust(left=0.08, right=0.9, top=0.93, bottom=0.08, hspace=0.12)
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
        raw_mass_values = self._filtered_values(list(self.masses), series_key="mass")
        raw_values = self._dtg_values(list(self.mass_timestamps), raw_mass_values, smooth=False)
        trend_values = dtg_trend_values(raw_values, window=5) if self._smooth_enabled else raw_values
        dtg_analysis = detect_dtg_peaks(list(self.mass_timestamps), raw_values)

        self._style_axis(axis, ylabel=f"DTG ({self._dtg_unit()})", color=self._plot_theme.mass_label)
        axis.set_xlabel(self._time_axis_label(), color=self._plot_theme.x_label, fontsize=self._label_size)
        handles = []
        if self.is_series_visible("mass"):
            raw_handle = axis.plot(
                list(self.mass_timestamps),
                raw_values,
                color=self._series_style("mass")["color"],
                linewidth=1.15,
                alpha=0.42,
                linestyle="-",
                label=f"Исходные данные DTG, {self._dtg_unit()}",
            )[0]
            setattr(raw_handle, "_df_ignore_scale", False)
            handles.append(raw_handle)
            if self._smooth_enabled:
                trend_handle = axis.plot(
                    list(self.mass_timestamps),
                    trend_values,
                    color="#0F766E",
                    linewidth=2.2,
                    alpha=0.96,
                    linestyle="-",
                    label="DTG тренд (сглаживание 5 т.)",
                )[0]
                setattr(trend_handle, "_df_ignore_scale", False)
                handles.append(trend_handle)
            peaks = list(dtg_analysis["peaks"])
            main_peak = dtg_analysis["main_peak"]
            total_span_seconds = 0.0
            if len(self.mass_timestamps) >= 2:
                total_span_seconds = max(
                    1.0,
                    (self.mass_timestamps[-1] - self.mass_timestamps[0]).total_seconds(),
                )
            if peaks:
                peak_times = [peak["timestamp"] for peak in peaks]
                peak_values = [float(peak["value"]) for peak in peaks]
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
                for peak in peaks:
                    if total_span_seconds > 0 and self.mass_timestamps:
                        peak_ratio = (
                            peak["timestamp"] - self.mass_timestamps[0]
                        ).total_seconds() / total_span_seconds
                    else:
                        peak_ratio = 0.0
                    right_side = peak_ratio >= 0.8
                    axis.annotate(
                        f"{float(peak['value']):.3f} {self._dtg_unit()}",
                        xy=(peak["timestamp"], float(peak["value"])),
                        xytext=(-12, -16) if right_side else (10, -16),
                        textcoords="offset points",
                        ha="right" if right_side else "left",
                        fontsize=max(9, self._tick_size),
                        color=self._plot_theme.legend_text,
                        bbox={
                            "boxstyle": "round,pad=0.15",
                            "fc": self._plot_theme.legend_bg,
                            "ec": self._plot_theme.legend_edge,
                            "alpha": 0.92,
                        },
                    )
            if main_peak is not None:
                main_marker = axis.scatter(
                    [main_peak["timestamp"]],
                    [float(main_peak["value"])],
                    color="#7C2D12",
                    edgecolors="#F8FAFC",
                    linewidths=1.2,
                    s=96,
                    zorder=6,
                    label=f"Главный пик DTG: {float(main_peak['value']):.3f} {self._dtg_unit()}",
                )
                handles.append(main_marker)
        axis.axhline(0.0, color=self._plot_theme.spine, linewidth=1.0, linestyle="--")
        self._style_time_axis(axis)
        self._style_legend(axis, handles)
        self._apply_analysis_overlays(axis, None)
        self._draw_cursor_anchors()
        self.figure.suptitle("DTG: скорость изменения массы", fontsize=self._title_size, fontweight="bold", color=self._plot_theme.title)
        self.autoscale(draw=False)

    def _draw_series(self, axis, timestamps: list[datetime], values: list[float], series_key: str, label: str):
        if not timestamps or not values:
            return axis.plot([], [], label=label)[0]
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
        legend = axis.legend(
            handles=handles,
            loc="upper left",
            facecolor=self._plot_theme.legend_bg,
            edgecolor=self._plot_theme.legend_edge,
            framealpha=0.95,
            fontsize=max(10, self._tick_size),
            labelspacing=0.45,
            handlelength=1.6,
        )
        for text in legend.get_texts():
            text.set_color(self._plot_theme.legend_text)

    def _apply_analysis_overlays(self, mass_axis, temp_axis) -> None:
        if self._stage_analysis_enabled:
            self._draw_stage_overlay(mass_axis, temp_axis)
        if self._markers_enabled and mass_axis is not None:
            self._draw_markers(mass_axis)

    def _legend_label(self, base: str, values: list[float], unit: str) -> str:
        return build_legend_label(base, values, unit, self._last_finite(values))

    def _series_display_name(self, series_key: str) -> str:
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
        main_peak = self._dtg_analysis().get("main_peak")
        if main_peak is None:
            return "--"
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
            ymin -= max(0.0, headroom * 0.06)
            ymax += max(0.18, headroom * 0.35)
        elif ymin == ymax:
            ymin -= max(1.0, headroom * 0.2)
            ymax += max(1.0, headroom)
        else:
            ymin -= max(0.0, headroom * 0.05)
            ymax += headroom

        ymin, ymax = self._stabilize_y_limits(role, ymin, ymax)
        axis.set_ylim(ymin, ymax)

    def _apply_manual_limits(self) -> None:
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
        return build_dtg_values(
            timestamps, values, smooth=self._smooth_enabled if smooth is None else smooth
        )

    def _dtg_analysis(self) -> dict[str, object]:
        return detect_dtg_peaks(
            list(self.mass_timestamps),
            self._dtg_values(
                list(self.mass_timestamps),
                self._filtered_values(list(self.masses), series_key="mass"),
                smooth=False,
            ),
        )

    def _dtg_summary(self) -> dict[str, str]:
        analysis = self._dtg_analysis()
        mean_value = analysis.get("mean")
        main_peak = analysis.get("main_peak")
        peaks = analysis.get("peaks", [])
        if mean_value is None:
            mean_text = "--"
        else:
            mean_text = f"{float(mean_value):.4f} {self._dtg_unit()}"
        if main_peak is None:
            main_peak_text = "--"
        else:
            main_peak_text = (
                f"{float(main_peak['value']):.4f} {self._dtg_unit()} "
                f"({self._format_summary_timestamp(main_peak['timestamp'])})"
            )
        peak_lines = []
        for index, peak in enumerate(peaks, start=1):
            peak_lines.append(
                f"{index}. {float(peak['value']):.4f} {self._dtg_unit()} "
                f"в {self._format_summary_timestamp(peak['timestamp'])}"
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
        candidates = [
            (abs((timestamp - target).total_seconds()), value)
            for timestamp, value in zip(timestamps, values)
            if not math.isnan(value)
        ]
        if not candidates:
            return None
        return min(candidates, key=lambda item: item[0])[1]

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
        if self._time_span_pick_callback is not None and event.inaxes is not None and event.xdata is not None:
            hover = self._coerce_datetime(mdates.num2date(event.xdata))
            if hover is not None and hover != self._time_span_hover:
                self._time_span_hover = hover
                self._render_current_view()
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
                self._render_current_view()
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
                self._render_current_view()
                return
            callback = self._time_span_pick_callback
            start = self._time_span_pick_start
            self._time_span_pick_callback = None
            self._time_span_pick_start = None
            self._time_span_hover = None
            self._render_current_view()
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
                self._render_current_view()
                return
            if picked is not None:
                self._active_marker_label = picked
                nearest_idx = self._nearest_mass_index_by_x(event.xdata)
                if nearest_idx is not None:
                    self._marker_indices[picked] = nearest_idx
                    self._render_current_view()
                return
        if not self._cursor_probe_enabled or event.inaxes is None or event.xdata is None or event.ydata is None:
            return
        self._cursor_anchor_points.append({"role": self._axis_role(event.inaxes), "x": event.xdata, "y": event.ydata, "text": self._cursor_text(event.inaxes, event.xdata, event.ydata).replace("\n", " | ")})
        self._render_current_view()

    def _on_mouse_release(self, _event) -> None:
        self._active_marker_label = None
        if self._zoom_active or self._pan_active or self._viewport_locked:
            self._capture_current_viewport()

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
