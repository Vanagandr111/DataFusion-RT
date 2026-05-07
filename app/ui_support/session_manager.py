from __future__ import annotations

import json
import logging
import threading
import time
from datetime import datetime
from pathlib import Path
from tkinter import filedialog, messagebox
import re

import pandas as pd

from app.models import MeasurementRecord


def _next_session_key(directory: Path, day_stamp: str) -> str:
    pattern = re.compile(rf"autosave_{re.escape(day_stamp)}_(\d{{3}})\.json$", re.IGNORECASE)
    used: set[int] = set()
    for file in directory.glob(f"autosave_{day_stamp}_*.json"):
        match = pattern.match(file.name)
        if match:
            used.add(int(match.group(1)))
    candidate = 1
    while candidate in used:
        candidate += 1
    return f"{candidate:03d}"


def ensure_autosave_session_path(app) -> Path:
    current = getattr(app, "_autosave_session_path", None)
    if current is not None:
        return current
    now = datetime.now()
    day_stamp = now.strftime("%Y%m%d")
    session_key = _next_session_key(app.session_autosave_dir, day_stamp)
    app._autosave_session_key = session_key
    app._autosave_session_day = day_stamp
    app._autosave_session_path = (
        app.session_autosave_dir / f"autosave_{day_stamp}_{session_key}.json"
    )
    return app._autosave_session_path


def build_table_export_frame(app) -> pd.DataFrame:
    """Строит DataFrame для экспорта с учетом формата времени и видимых колонок таблицы."""
    from app.services.plot_series_helpers import format_timestamp, coerce_timestamp

    # Получаем формат времени
    time_format = getattr(app.config_data.app, "time_format", "absolute")
    start_time = app._session_started_at if hasattr(app, "_session_started_at") else None

    # Экспорт должен сохранять фактические данные сессии без дополнительной
    # пост-фильтрации, иначе в файле может остаться только несколько точек.
    records_lock = getattr(app, "_measurement_records_lock", None)
    if records_lock is not None:
        with records_lock:
            records = list(app.measurement_records)
    else:
        records = list(app.measurement_records)

    # Отладочный вывод
    app.logger.info(f"build_table_export_frame: time_format={time_format}, start_time={start_time}, records_count={len(records)}")

    include_elapsed_seconds = bool(
        getattr(getattr(app, "table_elapsed_seconds_var", None), "get", lambda: True)()
    )
    start_dt = coerce_timestamp(start_time) if start_time else None
    if start_dt is None and records:
        start_dt = coerce_timestamp(records[0].timestamp)

    rows: list[dict[str, object]] = []
    for row_index, record in enumerate(records, start=1):
        # Форматируем время в зависимости от настройки
        if time_format == "relative" and start_time:
            time_str = format_timestamp(record.timestamp, start_time, time_format)
        else:
            # Для absolute тоже используем format_timestamp для единообразия
            time_str = format_timestamp(record.timestamp, start_time, "absolute")

        row = {
            "№": row_index,
            "Время": time_str,
        }
        if include_elapsed_seconds:
            current_dt = coerce_timestamp(record.timestamp)
            row["Время, с"] = (
                round(max(0.0, (current_dt - start_dt).total_seconds()), 3)
                if current_dt is not None and start_dt is not None
                else ""
            )
        row.update(
            {
                "Масса, г": record.mass if record.mass is not None else "",
                "Камера PV, °C": record.furnace_pv if record.furnace_pv is not None else "",
                "Термопара SV, °C": record.furnace_sv if record.furnace_sv is not None else "",
            }
        )
        rows.append(row)
    frame = pd.DataFrame(rows)

    # Синхронизация с видимостью колонок в режиме таблицы:
    # экспортируем только те столбцы, которые пользователь оставил видимыми.
    key_to_label = {
        "row_number": "№",
        "timestamp": "Время",
        "elapsed_seconds": "Время, с",
        "mass": "Масса, г",
        "pv": "Камера PV, °C",
        "sv": "Термопара SV, °C",
    }
    table_vars = getattr(app, "table_column_vars", {}) or {}
    visible_labels: list[str] = []
    for key, label in key_to_label.items():
        if key == "elapsed_seconds":
            # Эта колонка управляется отдельной кнопкой/переменной.
            visible = include_elapsed_seconds
        else:
            var = table_vars.get(key)
            visible = bool(var.get()) if var is not None else True
        if visible:
            visible_labels.append(label)

    export_columns = [col for col in visible_labels if col in frame.columns]
    if export_columns:
        return frame[export_columns]
    return frame


def build_session_data(app) -> dict:
    plotter = app.plotter
    autosave_path = getattr(app, "_autosave_session_path", None)
    records_lock = getattr(app, "_measurement_records_lock", None)
    if records_lock is not None:
        with records_lock:
            records = list(app.measurement_records)
    else:
        records = list(app.measurement_records)
    save_format = str(getattr(getattr(app, "config_data", None), "app", object()).session_save_format).strip().lower() if hasattr(getattr(app, "config_data", None), "app") else "v2"
    if save_format not in {"v1", "v2"}:
        save_format = "v2"

    columns = {
        "timestamp": [record.timestamp for record in records],
        "mass": [record.mass for record in records],
        "furnace_pv": [record.furnace_pv for record in records],
        "furnace_sv": [record.furnace_sv for record in records],
        "mass_timestamp": [record.mass_timestamp for record in records],
        "furnace_pv_timestamp": [record.furnace_pv_timestamp for record in records],
        "furnace_sv_timestamp": [record.furnace_sv_timestamp for record in records],
    }
    payload = {
        "metadata": {
            "version": "2.0",
            "session_format_version": 2,
            "created_at": datetime.now().isoformat(),
            "records_count": len(records),
            "session_key": getattr(app, "_autosave_session_key", ""),
            "autosave_file": autosave_path.name if autosave_path else "",
        },
        "records": columns,
        "plot_state": {
            "view_mode": plotter.view_mode,
            "render_mode": plotter.render_mode,
            "normalization_enabled": plotter.normalization_enabled,
            "markers_enabled": plotter.markers_enabled,
            "heating_profile_enabled": plotter.heating_profile_enabled,
            "cursor_probe_enabled": plotter.cursor_probe_enabled,
            "stage_analysis_enabled": plotter.stage_analysis_enabled,
            "series_visibility": plotter._series_visibility,
        },
        "config": {
            "scale_port": app.scale_port_var.get(),
            "furnace_port": app.furnace_port_var.get(),
            "scale_enabled": app.config_data.scale.enabled,
            "furnace_enabled": app.config_data.furnace.enabled,
        },
    }
    if save_format == "v1":
        payload["metadata"]["version"] = "1.0"
        payload["metadata"]["session_format_version"] = 1
        payload["records"] = [record.as_dict() for record in records]
    return payload


def _load_records_from_session_payload(session_data: dict, logger: logging.Logger) -> list[MeasurementRecord]:
    records_data = session_data.get("records", [])
    if isinstance(records_data, list):
        # Legacy v1 format (deprecated, keep compatibility for existing projects)
        logger.info("Loading session in legacy v1 format (deprecated).")
        records: list[MeasurementRecord] = []
        for rec_dict in records_data:
            records.append(
                MeasurementRecord(
                    timestamp=rec_dict.get("timestamp"),
                    mass=rec_dict.get("mass"),
                    furnace_pv=rec_dict.get("furnace_pv"),
                    furnace_sv=rec_dict.get("furnace_sv"),
                    mass_timestamp=rec_dict.get("mass_timestamp"),
                    furnace_pv_timestamp=rec_dict.get("furnace_pv_timestamp"),
                    furnace_sv_timestamp=rec_dict.get("furnace_sv_timestamp"),
                )
            )
        return records
    if not isinstance(records_data, dict):
        raise ValueError("Неверный формат records в файле сессии.")

    timestamps = records_data.get("timestamp", [])
    masses = records_data.get("mass", [])
    pv_values = records_data.get("furnace_pv", [])
    sv_values = records_data.get("furnace_sv", [])
    mass_timestamps = records_data.get("mass_timestamp", [])
    pv_timestamps = records_data.get("furnace_pv_timestamp", [])
    sv_timestamps = records_data.get("furnace_sv_timestamp", [])

    count = len(timestamps)
    for column_name, values in (
        ("mass", masses),
        ("furnace_pv", pv_values),
        ("furnace_sv", sv_values),
        ("mass_timestamp", mass_timestamps),
        ("furnace_pv_timestamp", pv_timestamps),
        ("furnace_sv_timestamp", sv_timestamps),
    ):
        if len(values) != count:
            raise ValueError(f"Колонка '{column_name}' имеет длину {len(values)}, ожидалась {count}.")

    records: list[MeasurementRecord] = []
    for index in range(count):
        records.append(
            MeasurementRecord(
                timestamp=timestamps[index],
                mass=masses[index],
                furnace_pv=pv_values[index],
                furnace_sv=sv_values[index],
                mass_timestamp=mass_timestamps[index],
                furnace_pv_timestamp=pv_timestamps[index],
                furnace_sv_timestamp=sv_timestamps[index],
            )
        )
    return records


def save_session(app) -> None:
    target = filedialog.asksaveasfilename(
        parent=app,
        title="Сохранить сессию",
        defaultextension=".json",
        initialfile=f"session_{datetime.now().strftime('%Y%m%d_%H%M%S')}.json",
        filetypes=[("JSON", "*.json")],
    )
    if not target:
        return
    destination = Path(target)
    if not destination.suffix:
        destination = destination.with_suffix(".json")
    session_data = build_session_data(app)
    try:
        with open(destination, "w", encoding="utf-8") as f:
            json.dump(session_data, f, indent=2, ensure_ascii=False)
        app._set_status(f"Сессия сохранена: {destination.name}", logging.INFO)
        messagebox.showinfo("Сохранение сессии", f"Сессия сохранена в {destination.name}", parent=app)
    except Exception as e:
        app.logger.exception("Ошибка сохранения сессии")
        app._set_status(f"Ошибка сохранения сессии: {e}", logging.ERROR)
        messagebox.showerror("Сохранение сессии", f"Ошибка: {e}", parent=app)


def autosave_session(app) -> Path | None:
    if not app.measurement_records:
        return None
    filename = ensure_autosave_session_path(app)
    session_data = build_session_data(app)
    try:
        with open(filename, "w", encoding="utf-8") as f:
            json.dump(session_data, f, indent=2, ensure_ascii=False)
        cleanup_autosaves(app, max_count=5)
        app.logger.info(f"Сессия автосохранена: {filename.name}")
        return filename
    except Exception:
        app.logger.exception("Ошибка автосохранения сессии")
        return None

def autosave_action_session(app, action_name: str = "action") -> Path | None:
    if not app.measurement_records:
        return None
    action_dir = getattr(app, "session_action_autosave_dir", None)
    if action_dir is None:
        action_dir = app.session_autosave_dir / "actions"
        action_dir.mkdir(parents=True, exist_ok=True)
        app.session_action_autosave_dir = action_dir
    stamp = datetime.now().strftime("%Y%m%d_%H%M%S_%f")
    safe_action = re.sub(r"[^a-zA-Z0-9а-яА-Я_-]+", "_", str(action_name)).strip("_") or "action"
    filename = action_dir / f"action_{stamp}_{safe_action}.json"
    session_data = build_session_data(app)
    session_data.setdefault("metadata", {})
    session_data["metadata"]["autosave_type"] = "action"
    session_data["metadata"]["action_name"] = action_name
    try:
        with open(filename, "w", encoding="utf-8") as f:
            json.dump(session_data, f, indent=2, ensure_ascii=False)
        files = sorted(action_dir.glob("action_*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
        for old in files[5:]:
            old.unlink(missing_ok=True)
        app.logger.info(f"Action-автосейв: {filename.name}")
        return filename
    except Exception:
        app.logger.exception("Ошибка action-автосохранения")
        return None


def cleanup_autosaves(app, max_count: int = 5) -> None:
    try:
        files = list(app.session_autosave_dir.glob("autosave_*.json"))
        files.sort(key=lambda p: p.stat().st_mtime, reverse=True)
        for file in files[max_count:]:
            file.unlink()
            app.logger.debug(f"Удалён старый автосейв: {file.name}")
    except Exception:
        app.logger.exception("Ошибка очистки автосейвов")


def autosave_timer(app) -> None:
    thread = getattr(app, "_autosave_thread", None)
    if thread is not None and thread.is_alive():
        return
    stop_event = getattr(app, "_autosave_stop_event", None)
    if stop_event is None:
        stop_event = threading.Event()
        app._autosave_stop_event = stop_event

    interval_seconds = 60.0
    poll_seconds = 1.0
    app._autosave_interval_seconds = interval_seconds
    if getattr(app, "_autosave_next_ts", None) is None:
        app._autosave_next_ts = time.monotonic() + interval_seconds

    def worker() -> None:
        while not stop_event.wait(poll_seconds):
            try:
                if not app.controller.running:
                    continue
                next_ts = float(getattr(app, "_autosave_next_ts", 0.0))
                if time.monotonic() < next_ts:
                    continue
                records_lock = getattr(app, "_measurement_records_lock", None)
                if records_lock is not None:
                    with records_lock:
                        has_records = bool(app.measurement_records)
                else:
                    has_records = bool(app.measurement_records)
                if not has_records:
                    continue
                saved = autosave_session(app)
                if saved is not None:
                    app.logger.debug(f"Периодическое автосохранение: {saved.name}")
                app._autosave_next_ts = time.monotonic() + interval_seconds
            except Exception:
                app.logger.exception("Ошибка фонового автосохранения")

    app._autosave_thread = threading.Thread(
        target=worker,
        name="labforge-autosave",
        daemon=True,
    )
    app._autosave_thread.start()


def load_session(app, filepath: Path) -> bool:
    try:
        with open(filepath, "r", encoding="utf-8") as f:
            session_data = json.load(f)
        if app.controller.running:
            app.controller.stop()

        records = _load_records_from_session_payload(session_data, app.logger)
        app._load_records_into_ui(
            records,
            preserve_live_mass_correction=True,
            materialize_live_mass_correction=True,
        )

        plot_state = session_data.get("plot_state", {})
        if plot_state:
            view_mode = plot_state.get("view_mode")
            if view_mode and hasattr(app.plotter, "set_view_mode"):
                app.plotter.set_view_mode(view_mode)
            render_mode = plot_state.get("render_mode")
            if render_mode and hasattr(app.plotter, "set_render_mode"):
                app.plotter.set_render_mode(render_mode)
            normalization = plot_state.get("normalization_enabled")
            if normalization and app.plotter.normalization_enabled != normalization:
                app.plotter.toggle_normalization()
            markers = plot_state.get("markers_enabled")
            if markers and app.plotter.markers_enabled != markers:
                app.plotter.toggle_markers()
            heating_profile_enabled = plot_state.get("heating_profile_enabled")
            if heating_profile_enabled and app.plotter.heating_profile_enabled != heating_profile_enabled:
                app.plotter.toggle_heating_profile()
            cursor_probe = plot_state.get("cursor_probe_enabled")
            if cursor_probe and app.plotter.cursor_probe_enabled != cursor_probe:
                app.plotter.toggle_cursor_probe()
            stage_analysis = plot_state.get("stage_analysis_enabled")
            if stage_analysis and app.plotter.stage_analysis_enabled != stage_analysis:
                app.plotter.toggle_stage_analysis()
            for series_key, visible in plot_state.get("series_visibility", {}).items():
                app.plotter.set_series_visible(series_key, visible)
        if app.plotter.view_mode == app.plotter.VIEW_DTG:
            if not app.plotter.smooth_enabled:
                app.plotter.toggle_smoothing()
            if hasattr(app.plotter, "dtg_abs_enabled") and not app.plotter.dtg_abs_enabled:
                app.plotter.toggle_dtg_abs()
        if hasattr(app, "sync_plot_controls"):
            app.sync_plot_controls()

        # Автоматически переключаем в режим "от старта" при загрузке сессии
        if app.config_data.app.time_format != "relative":
            app.config_data.app.time_format = "relative"
            app.export_service.time_format = "relative"
            if not app.plotter.relative_time_axis_enabled:
                app.plotter.toggle_time_axis_mode()
            app._update_time_format_button()
            app._refresh_table_timestamps()

        app._set_status(f"Сессия загружена: {filepath.name} ({len(records)} записей)", logging.INFO)
        messagebox.showinfo("Загрузка сессии", f"Сессия загружена: {len(records)} записей", parent=app)
        return True
    except Exception as e:
        app.logger.exception(f"Ошибка загрузки сессии: {filepath}")
        app._set_status(f"Ошибка загрузки сессии: {e}", logging.ERROR)
        messagebox.showerror("Загрузка сессии", f"Ошибка: {e}", parent=app)
        return False


def update_restore_session_menu(app) -> None:
    if not hasattr(app, "restore_session_menu"):
        return
    menu = app.restore_session_menu
    menu.delete(0, "end")
    try:
        files = list(app.session_autosave_dir.glob("autosave_*.json"))
        files.sort(key=lambda p: p.stat().st_mtime, reverse=True)
        if not files:
            menu.add_command(label="(пусто)", state="disabled")
            return
        for file in files[:5]:
            raw = file.stem.replace("autosave_", "")
            try:
                if re.fullmatch(r"\d{8}_\d{3}", raw):
                    day_stamp, session_key = raw.split("_")
                    dt = datetime.strptime(day_stamp, "%Y%m%d")
                    label = f"{dt.strftime('%Y-%m-%d')} | сессия {session_key}"
                else:
                    dt = datetime.strptime(raw, "%Y%m%d_%H%M%S")
                    label = dt.strftime("%Y-%m-%d %H:%M:%S")
            except ValueError:
                label = file.name
            menu.add_command(label=label, command=lambda path=file: app.load_session(path))
    except Exception:
        app.logger.exception("Ошибка обновления меню восстановления сессий")
