from __future__ import annotations

import json
import logging
import sys
import time
import traceback
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path

import pandas as pd

if __package__ in {None, ""}:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from app.config import load_config, resolve_path
from app.logger_setup import setup_logging
from app.models import MeasurementRecord
from app.services.plotter import LivePlotter
from app.ui import LabForgeApp
from app.ui_support.session_manager import _load_records_from_session_payload


@dataclass
class TestResult:
    name: str
    ok: bool
    details: str


class DialogCapture:
    def __init__(self) -> None:
        self.messages: list[tuple[str, str, tuple, dict]] = []
        self.ask_values: list[str | None] = []

    def showwarning(self, *args, **kwargs):
        self.messages.append(("warning", "showwarning", args, kwargs))
        return None

    def showerror(self, *args, **kwargs):
        self.messages.append(("error", "showerror", args, kwargs))
        return None

    def showinfo(self, *args, **kwargs):
        self.messages.append(("info", "showinfo", args, kwargs))
        return None

    def askyesno(self, *args, **kwargs):
        self.messages.append(("question", "askyesno", args, kwargs))
        return True

    def askstring(self, *args, **kwargs):
        self.messages.append(("input", "askstring", args, kwargs))
        if self.ask_values:
            return self.ask_values.pop(0)
        return None


@contextmanager
def patch_dialogs(dialog_capture: DialogCapture):
    from tkinter import messagebox, simpledialog

    orig_warning = messagebox.showwarning
    orig_error = messagebox.showerror
    orig_info = messagebox.showinfo
    orig_yesno = messagebox.askyesno
    orig_askstring = simpledialog.askstring
    try:
        messagebox.showwarning = dialog_capture.showwarning  # type: ignore[assignment]
        messagebox.showerror = dialog_capture.showerror  # type: ignore[assignment]
        messagebox.showinfo = dialog_capture.showinfo  # type: ignore[assignment]
        messagebox.askyesno = dialog_capture.askyesno  # type: ignore[assignment]
        simpledialog.askstring = dialog_capture.askstring  # type: ignore[assignment]
        yield
    finally:
        messagebox.showwarning = orig_warning  # type: ignore[assignment]
        messagebox.showerror = orig_error  # type: ignore[assignment]
        messagebox.showinfo = orig_info  # type: ignore[assignment]
        messagebox.askyesno = orig_yesno  # type: ignore[assignment]
        simpledialog.askstring = orig_askstring  # type: ignore[assignment]


def run() -> int:
    out_dir = Path("artifacts")
    out_dir.mkdir(parents=True, exist_ok=True)
    screenshot_path = out_dir / "dtg_vs_t_smoke_2026-05-12.png"
    report_path = out_dir / "smoke_report_2026-05-12.json"

    config_path = resolve_path("config/config.yaml")
    config = load_config(config_path)
    logger = setup_logging(resolve_path(config.app.log_path), enable_file_logging=False)

    results: list[TestResult] = []
    dialogs = DialogCapture()

    with patch_dialogs(dialogs):
        app = LabForgeApp(config=config, config_path=config_path, logger=logger)
        try:
            # 1) App smoke start
            try:
                app.update_idletasks()
                app.update()
                if not app.winfo_exists():
                    raise RuntimeError("Main window does not exist after startup.")
                results.append(TestResult("1_smoke_start", True, "App started, main window exists."))
            except Exception:
                results.append(TestResult("1_smoke_start", False, traceback.format_exc()))

            # seed records for table edit tests
            base = datetime(2026, 5, 12, 14, 0, 0)
            sample_records = [
                MeasurementRecord(timestamp=(base + timedelta(seconds=0)).isoformat(), mass=10.0, furnace_pv=20.0, furnace_sv=19.0),
                MeasurementRecord(timestamp=(base + timedelta(seconds=5)).isoformat(), mass=9.9, furnace_pv=21.0, furnace_sv=20.0),
                MeasurementRecord(timestamp=(base + timedelta(seconds=10)).isoformat(), mass=9.8, furnace_pv=22.0, furnace_sv=21.0),
            ]
            app._load_records_into_ui(sample_records)
            app.config_data.app.time_format = "relative"
            app._refresh_table_timestamps()
            app.update_idletasks()
            app.update()

            # 2) Zoom button smoke
            try:
                if app.plot_zoom_button.cget("text") != "Приблизить":
                    raise RuntimeError(f"Unexpected zoom button text: {app.plot_zoom_button.cget('text')}")
                app.toggle_plot_zoom()
                app.toggle_plot_zoom()
                app.update_idletasks()
                app.update()
                results.append(TestResult("2_zoom_button", True, "Button text is 'Приблизить' and toggle works."))
            except Exception:
                results.append(TestResult("2_zoom_button", False, traceback.format_exc()))

            # 3) DTG vs T smoke + screenshot
            try:
                session_path = Path("sessions/filtr.json")
                with session_path.open("r", encoding="utf-8") as f:
                    payload = json.load(f)
                records = _load_records_from_session_payload(payload, logger)
                app._load_records_into_ui(records)
                app.plotter.set_view_mode(LivePlotter.VIEW_DTG_VS_TEMP)
                app.update_idletasks()
                app.update()
                ax = app.plotter.ax_main
                if ax is None:
                    raise RuntimeError("DTG vs T axis is None.")
                if ax.get_xlabel() != "Температура (°C)":
                    raise RuntimeError(f"Unexpected X label: {ax.get_xlabel()}")
                if "DTG" not in ax.get_ylabel():
                    raise RuntimeError(f"Unexpected Y label: {ax.get_ylabel()}")
                if not ax.lines:
                    raise RuntimeError("DTG vs T line not drawn.")
                points = len(ax.lines[0].get_xdata())
                if points <= 0:
                    raise RuntimeError("DTG vs T line has no points.")
                app.plotter.save_image(screenshot_path)
                results.append(TestResult("3_dtg_vs_t", True, f"Rendered with {points} points; screenshot: {screenshot_path}"))
            except Exception:
                results.append(TestResult("3_dtg_vs_t", False, traceback.format_exc()))

            # Prepare compact records again for table edit tests
            app._load_records_into_ui(sample_records)
            app.config_data.app.time_format = "relative"
            app._refresh_table_timestamps()
            app.update_idletasks()
            app.update()

            # helpers for row selection/context column
            def select_row_2() -> tuple[list[str], str]:
                children_local = list(app.measurements_table.get_children())
                row_local = children_local[1]
                app.measurements_table.selection_set(row_local)
                app.measurements_table.focus(row_local)
                return children_local, row_local

            children, _row = select_row_2()

            # 4) Edit primary time
            try:
                dialogs.ask_values = ["00:00:07"]
                app._table_context_column_id = "#2"  # timestamp
                app.edit_selected_table_cell()
                children, _row = select_row_2()
                updated_ts = app.measurement_records[1].timestamp
                updated_dt = datetime.fromisoformat(updated_ts)
                expected_dt = datetime.fromisoformat(app.measurement_records[0].timestamp) + timedelta(seconds=7)
                if updated_dt != expected_dt:
                    raise RuntimeError(f"Timestamp not updated as expected: {updated_dt} != {expected_dt}")
                results.append(TestResult("4_edit_main_time", True, "Primary time edited in selected display format."))
            except Exception:
                results.append(TestResult("4_edit_main_time", False, traceback.format_exc()))

            # 5) Edit seconds and reverse sync
            try:
                dialogs.ask_values = ["8"]
                app._table_context_column_id = "#3"  # elapsed_seconds
                app.edit_selected_table_cell()
                children, _row = select_row_2()
                dt_after_seconds = datetime.fromisoformat(app.measurement_records[1].timestamp)
                base_dt = datetime.fromisoformat(app.measurement_records[0].timestamp)
                if int((dt_after_seconds - base_dt).total_seconds()) != 8:
                    raise RuntimeError("Editing elapsed seconds did not update primary timestamp.")

                dialogs.ask_values = ["00:00:09"]
                app._table_context_column_id = "#2"  # timestamp
                app.edit_selected_table_cell()
                children, _row = select_row_2()
                app._refresh_table_timestamps()
                row_values = list(app.measurements_table.item(children[1], "values"))
                sec_idx = app.table_column_order.index("elapsed_seconds")
                if not str(row_values[sec_idx]).startswith("9.000"):
                    raise RuntimeError(f"Seconds were not back-synced from main time: {row_values[sec_idx]}")
                results.append(TestResult("5_edit_seconds_bidirectional", True, "Bidirectional sync between timestamp and elapsed seconds works."))
            except Exception:
                results.append(TestResult("5_edit_seconds_bidirectional", False, traceback.format_exc()))

            # 6) Invalid time input smoke
            try:
                failures = []
                invalid_cases = [
                    ("empty_timestamp", lambda: app._parse_table_timestamp_input("", row_index=1, current_raw_timestamp=app.measurement_records[1].timestamp)),
                    ("text_seconds", lambda: app._parse_elapsed_seconds_input("abc")),
                    ("negative_seconds", lambda: app._parse_elapsed_seconds_input("-1")),
                    ("too_big_seconds", lambda: app._parse_elapsed_seconds_input("999999999999999")),
                    ("wrong_time_format", lambda: app._parse_table_timestamp_input("25:99:99", row_index=1, current_raw_timestamp=app.measurement_records[1].timestamp)),
                    ("too_small_first_row", lambda: app._timestamp_from_elapsed_seconds(1.0, row_index=0)),
                ]
                for case_name, fn in invalid_cases:
                    try:
                        fn()
                        failures.append(case_name)
                    except Exception:
                        pass
                if failures:
                    raise RuntimeError(f"Invalid inputs unexpectedly accepted: {', '.join(failures)}")
                results.append(TestResult("6_invalid_input", True, "Invalid inputs are rejected safely without crash."))
            except Exception:
                results.append(TestResult("6_invalid_input", False, traceback.format_exc()))

            # 7) Engine safety while running (time edit should be blocked)
            try:
                app.config_data.scale.enabled = False
                app.config_data.furnace.enabled = False
                if "scale.enabled" in app.setting_vars:
                    app.setting_vars["scale.enabled"].set(False)
                if "furnace.enabled" in app.setting_vars:
                    app.setting_vars["furnace.enabled"].set(False)
                before_ts = app.measurement_records[1].timestamp
                app.start_acquisition()
                time.sleep(0.25)
                app.update_idletasks()
                app.update()
                if not app.controller.running:
                    raise RuntimeError("Controller did not start in smoke run.")
                dialogs.ask_values = ["00:00:11"]
                app._table_context_column_id = "#2"
                children, _row = select_row_2()
                app.edit_selected_table_cell()
                after_ts = app.measurement_records[1].timestamp
                if after_ts != before_ts:
                    raise RuntimeError("Timestamp changed while acquisition running; expected safe block.")
                app.stop_acquisition()
                if app.controller.running:
                    raise RuntimeError("Controller did not stop cleanly.")
                results.append(TestResult("7_engine_safety", True, "Time edits are safely blocked while engine is running."))
            except Exception:
                results.append(TestResult("7_engine_safety", False, traceback.format_exc()))
                try:
                    if app.controller.running:
                        app.stop_acquisition()
                except Exception:
                    pass

            # 8) Minimal regression: load old session, render key views, export/import
            try:
                if not app.load_session(Path("sessions/filtr.json")):
                    raise RuntimeError("Failed to load legacy session.")
                if not app.measurement_records:
                    raise RuntimeError("No records after loading session.")
                for view in (
                    LivePlotter.VIEW_COMBINED,
                    LivePlotter.VIEW_SPLIT,
                    LivePlotter.VIEW_MASS,
                    LivePlotter.VIEW_TEMP,
                    LivePlotter.VIEW_DELTA,
                    LivePlotter.VIEW_DTG,
                    LivePlotter.VIEW_DTG_VS_TEMP,
                ):
                    app.plotter.set_view_mode(view)
                    app.update_idletasks()
                    app.update()
                frame = app._build_table_export_frame()
                if frame.empty:
                    raise RuntimeError("Export frame is empty.")
                csv_out = out_dir / "smoke_export.csv"
                xlsx_out = out_dir / "smoke_export.xlsx"
                ok_csv, _ = app.export_service.export_frame(frame, csv_out)
                ok_xlsx, _ = app.export_service.export_frame(frame, xlsx_out)
                if not ok_csv or not ok_xlsx:
                    raise RuntimeError("Export failed.")
                df = pd.read_excel(xlsx_out)
                imported_records, _compat = app._build_import_records_from_frame(df)
                if not imported_records:
                    raise RuntimeError("Import parser produced no records from exported xlsx.")
                autosaved = app.autosave_session()
                if autosaved is None or not autosaved.exists():
                    raise RuntimeError("Autosave did not produce file.")
                results.append(TestResult("8_regression", True, "Legacy load, key views, export/import and autosave are operational."))
            except Exception:
                results.append(TestResult("8_regression", False, traceback.format_exc()))

        finally:
            try:
                if app.controller.running:
                    app.stop_acquisition()
            except Exception:
                pass
            app.destroy()

    summary = {
        "timestamp": datetime.now().isoformat(timespec="seconds"),
        "total": len(results),
        "passed": sum(1 for r in results if r.ok),
        "failed": sum(1 for r in results if not r.ok),
        "results": [r.__dict__ for r in results],
        "screenshot": str(screenshot_path),
        "hardware_check": "RS-485/Modbus real hardware not tested in this environment.",
    }
    report_path.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    return 0 if summary["failed"] == 0 else 1


if __name__ == "__main__":
    raise SystemExit(run())
