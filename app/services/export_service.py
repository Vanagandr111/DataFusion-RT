from __future__ import annotations

import logging
from pathlib import Path

import pandas as pd
from app.services.excel_support import write_excel_frame
from app.services.plot_series_helpers import format_timestamp


class MeasurementExportService:
    def __init__(self, logger: logging.Logger | None = None, time_format: str = "absolute") -> None:
        self.logger = logger or logging.getLogger(__name__)
        self.time_format = time_format

    def export(self, source_csv: Path, destination: Path) -> tuple[bool, str]:
        try:
            frame = self._load_frame(source_csv)
        except FileNotFoundError:
            return False, f"Файл измерений не найден: {source_csv}"
        except ValueError as exc:
            return False, str(exc)
        except Exception as exc:
            self.logger.error("Не удалось подготовить данные для экспорта: %s", exc)
            return False, f"Не удалось подготовить данные для экспорта: {exc}"

        destination.parent.mkdir(parents=True, exist_ok=True)
        extension = destination.suffix.lower()

        try:
            if extension == ".csv":
                # Используем точку с запятой для Excel в русской локали
                frame.to_csv(destination, index=False, encoding="utf-8-sig", sep=";", decimal=",")
            elif extension == ".xlsx":
                write_excel_frame(frame, destination)
            elif extension == ".xml":
                # Для XML нужно заменить недопустимые символы в названиях колонок
                xml_frame = frame.copy()
                xml_frame.columns = [
                    col.replace(',', '').replace(' ', '_').replace('°', 'deg')
                    for col in xml_frame.columns
                ]
                xml_frame.to_xml(destination, index=False, root_name="measurements", row_name="measurement")
            else:
                return False, f"Неподдерживаемый формат экспорта: {destination.suffix}"
        except ImportError as exc:
            self.logger.warning("Не хватает зависимости для экспорта %s: %s", destination.suffix, exc)
            return False, f"Для экспорта в {destination.suffix} не хватает зависимости: {exc}"
        except Exception as exc:
            self.logger.error("Ошибка экспорта в %s: %s", destination, exc)
            return False, f"Ошибка экспорта: {exc}"

        self.logger.info("Measurements exported to %s", destination)
        return True, f"Данные экспортированы: {destination}"

    def export_frame(self, frame: pd.DataFrame, destination: Path) -> tuple[bool, str]:
        if frame.empty:
            return False, "Нет данных для экспорта."

        destination.parent.mkdir(parents=True, exist_ok=True)
        extension = destination.suffix.lower()

        try:
            if extension == ".csv":
                # Используем точку с запятой для Excel в русской локали
                frame.to_csv(destination, index=False, encoding="utf-8-sig", sep=";", decimal=",")
            elif extension == ".xlsx":
                write_excel_frame(frame, destination)
            elif extension == ".xml":
                # Для XML нужно заменить недопустимые символы в названиях колонок
                xml_frame = frame.copy()
                xml_frame.columns = [
                    col.replace(',', '').replace(' ', '_').replace('°', 'deg')
                    for col in xml_frame.columns
                ]
                xml_frame.to_xml(destination, index=False, root_name="measurements", row_name="measurement")
            else:
                return False, f"Неподдерживаемый формат экспорта: {destination.suffix}"
        except ImportError as exc:
            self.logger.warning("Не хватает зависимости для экспорта %s: %s", destination.suffix, exc)
            return False, f"Для экспорта в {destination.suffix} не хватает зависимости: {exc}"
        except Exception as exc:
            self.logger.error("Ошибка экспорта в %s: %s", destination, exc)
            return False, f"Ошибка экспорта: {exc}"

        self.logger.info("Measurements exported to %s", destination)
        return True, f"Данные экспортированы: {destination}"

    def export_excel_with_charts(self, frame: pd.DataFrame, destination: Path) -> tuple[bool, str]:
        if frame.empty:
            return False, "Нет данных для экспорта."
        try:
            import openpyxl
            from openpyxl.chart import LineChart, ScatterChart, Series, Reference
        except ImportError as exc:
            return False, f"Для экспорта Excel с графиком не хватает зависимости: {exc}"

        try:
            destination.parent.mkdir(parents=True, exist_ok=True)
            wb = openpyxl.Workbook()
            ws = wb.active
            ws.title = "Данные"

            df = frame.copy()
            if "Время, с" not in df.columns:
                df.insert(2, "Время, с", [float(i) for i in range(len(df))])

            base_columns = [
                "№",
                "Время",
                "Время, с",
                "Масса, г",
                "Камера PV, °C",
                "Термопара SV, °C",
            ]
            for col in base_columns:
                if col not in df.columns:
                    df[col] = None
            df = df[base_columns]

            ws.append(list(df.columns))
            for row in df.itertuples(index=False, name=None):
                ws.append(list(row))

            dtg_col = ws.max_column + 1
            ws.cell(row=1, column=dtg_col, value="DTG, г/мин (окно)")
            dtg_abs_col = dtg_col + 1
            ws.cell(row=1, column=dtg_abs_col, value="|DTG|, г/мин (окно)")
            window_col = ws.max_column + 1
            ws.cell(row=1, column=window_col, value="Окно DTG, c")
            dtg_window_sec = 60.0
            window_col_letter = openpyxl.utils.get_column_letter(window_col)
            for row_idx in range(2, ws.max_row + 1):
                ws.cell(row=row_idx, column=window_col, value=float(dtg_window_sec))
                if row_idx == 2:
                    ws.cell(row=row_idx, column=dtg_col, value=0.0)
                else:
                    # DTG по окну: ищем точку примерно на (t - window) через MATCH.
                    # Если окно недоступно (ранний участок), fallback на предыдущую точку.
                    mass_cur = f"D{row_idx}"
                    t_cur = f"C{row_idx}"
                    win_sec = f"{window_col_letter}{row_idx}"
                    prev_mass = f"D{row_idx - 1}"
                    prev_time = f"C{row_idx - 1}"
                    # MATCH возвращает позицию в диапазоне C2:C{row_idx}; +1 => абсолютный индекс строки.
                    idx_expr = f"MATCH({t_cur}-{win_sec},$C$2:C{row_idx},1)+1"
                    ws.cell(
                        row=row_idx,
                        column=dtg_col,
                        value=(
                            f"=IFERROR("
                            f"({mass_cur}-INDEX($D:$D,{idx_expr}))/"
                            f"(({t_cur}-INDEX($C:$C,{idx_expr}))/60),"
                            f"IFERROR(({mass_cur}-{prev_mass})/(({t_cur}-{prev_time})/60),0)"
                            f")"
                        ),
                    )
                dtg_cell = f"{openpyxl.utils.get_column_letter(dtg_col)}{row_idx}"
                ws.cell(row=row_idx, column=dtg_abs_col, value=f"=ABS({dtg_cell})")

            chart_sheet = wb.create_sheet("Графики")
            max_row = ws.max_row

            main_chart = LineChart()
            main_chart.title = "Общий график"
            main_chart.y_axis.title = "Масса / Температура"
            main_chart.x_axis.title = "Время, с"
            xref = Reference(ws, min_col=3, min_row=2, max_row=max_row)
            for col in (4, 5, 6):
                data_ref = Reference(ws, min_col=col, min_row=1, max_row=max_row)
                main_chart.add_data(data_ref, titles_from_data=True)
            main_chart.set_categories(xref)
            main_chart.height = 10
            main_chart.width = 18
            chart_sheet.add_chart(main_chart, "A1")

            dtg_chart = LineChart()
            dtg_chart.title = "DTG график (со знаком)"
            dtg_chart.y_axis.title = "DTG, г/мин"
            dtg_chart.x_axis.title = "Время, с"
            dtg_chart.varyColors = False
            dtg_ref = Reference(ws, min_col=dtg_col, min_row=1, max_row=max_row)
            dtg_chart.add_data(dtg_ref, titles_from_data=True)
            dtg_chart.set_categories(xref)
            if dtg_chart.series:
                dtg_chart.series[0].graphicalProperties.line.solidFill = "0F766E"
                dtg_chart.series[0].graphicalProperties.line.width = 19050
                dtg_chart.series[0].marker.symbol = "none"
            dtg_chart.height = 10
            dtg_chart.width = 18
            chart_sheet.add_chart(dtg_chart, "A22")

            dtg_abs_chart = LineChart()
            dtg_abs_chart.title = "DTG график (по модулю)"
            dtg_abs_chart.y_axis.title = "|DTG|, г/мин"
            dtg_abs_chart.x_axis.title = "Время, с"
            dtg_abs_chart.varyColors = False
            dtg_abs_ref = Reference(ws, min_col=dtg_abs_col, min_row=1, max_row=max_row)
            dtg_abs_chart.add_data(dtg_abs_ref, titles_from_data=True)
            dtg_abs_chart.set_categories(xref)
            if dtg_abs_chart.series:
                dtg_abs_chart.series[0].graphicalProperties.line.solidFill = "0B8F87"
                dtg_abs_chart.series[0].graphicalProperties.line.width = 19050
                dtg_abs_chart.series[0].marker.symbol = "none"
            dtg_abs_chart.height = 10
            dtg_abs_chart.width = 18
            chart_sheet.add_chart(dtg_abs_chart, "A43")

            # dT/dt по реальным ячейкам: (ΔT/Δt)*60
            dtdt_col = ws.max_column + 1
            ws.cell(row=1, column=dtdt_col, value="dT/dt, °C/мин")
            for row_idx in range(2, ws.max_row + 1):
                if row_idx == 2:
                    ws.cell(row=row_idx, column=dtdt_col, value=0.0)
                else:
                    t_cur = f"C{row_idx}"
                    t_prev = f"C{row_idx - 1}"
                    pv_cur = f"E{row_idx}"
                    pv_prev = f"E{row_idx - 1}"
                    ws.cell(
                        row=row_idx,
                        column=dtdt_col,
                        value=f"=IFERROR(({pv_cur}-{pv_prev})/({t_cur}-{t_prev})*60,0)",
                    )

            dtdt_chart = LineChart()
            dtdt_chart.title = "dT/dt график"
            dtdt_chart.y_axis.title = "dT/dt, °C/мин"
            dtdt_chart.x_axis.title = "Время, с"
            dtdt_chart.varyColors = False
            dtdt_ref = Reference(ws, min_col=dtdt_col, min_row=1, max_row=max_row)
            dtdt_chart.add_data(dtdt_ref, titles_from_data=True)
            dtdt_chart.set_categories(xref)
            if dtdt_chart.series:
                dtdt_chart.series[0].graphicalProperties.line.solidFill = "C2410C"
                dtdt_chart.series[0].graphicalProperties.line.width = 19050
                dtdt_chart.series[0].marker.symbol = "none"
            dtdt_chart.height = 10
            dtdt_chart.width = 18
            chart_sheet.add_chart(dtdt_chart, "A64")

            # Таблица для DTG vs T (X=Температура камеры, Y=DTG)
            dtg_t_sheet = wb.create_sheet("DTG_vs_T")
            dtg_t_sheet.append(["Температура, °C", "DTG, г/мин"])
            for row_idx in range(2, max_row + 1):
                dtg_t_sheet.cell(row=row_idx, column=1, value=f"=Данные!E{row_idx}")
                dtg_t_sheet.cell(row=row_idx, column=2, value=f"=Данные!{openpyxl.utils.get_column_letter(dtg_col)}{row_idx}")

            dtg_vs_t_chart = ScatterChart()
            dtg_vs_t_chart.title = "DTG vs T"
            dtg_vs_t_chart.x_axis.title = "Температура, °C"
            dtg_vs_t_chart.y_axis.title = "DTG, г/мин"
            dtg_vs_t_chart.varyColors = False
            xvalues = Reference(dtg_t_sheet, min_col=1, min_row=2, max_row=max_row)
            yvalues = Reference(dtg_t_sheet, min_col=2, min_row=2, max_row=max_row)
            series = Series(yvalues, xvalues, title="DTG vs T")
            series.marker.symbol = "none"
            series.graphicalProperties.line.solidFill = "0F766E"
            series.graphicalProperties.line.width = 19050
            dtg_vs_t_chart.series.append(series)
            dtg_vs_t_chart.height = 10
            dtg_vs_t_chart.width = 18
            dtg_t_sheet.add_chart(dtg_vs_t_chart, "D2")

            # Отдельный график массы от времени (без температурных серий),
            # чтобы тренд убывания массы был хорошо виден.
            mass_sheet = wb.create_sheet("Масса_TG")
            mass_sheet.append(["Время, с", "Масса, г"])
            for row_idx in range(2, max_row + 1):
                mass_sheet.cell(row=row_idx, column=1, value=f"=Данные!C{row_idx}")
                mass_sheet.cell(row=row_idx, column=2, value=f"=Данные!D{row_idx}")

            mass_chart = LineChart()
            mass_chart.title = "Масса от времени (TG)"
            mass_chart.y_axis.title = "Масса, г"
            mass_chart.x_axis.title = "Время, с"
            mass_chart.varyColors = False
            mass_x = Reference(mass_sheet, min_col=1, min_row=2, max_row=max_row)
            mass_y = Reference(mass_sheet, min_col=2, min_row=1, max_row=max_row)
            mass_chart.add_data(mass_y, titles_from_data=True)
            mass_chart.set_categories(mass_x)
            if mass_chart.series:
                mass_chart.series[0].graphicalProperties.line.solidFill = "0F766E"
                mass_chart.series[0].graphicalProperties.line.width = 25400
                mass_chart.series[0].marker.symbol = "none"
            mass_chart.height = 11
            mass_chart.width = 20
            mass_sheet.add_chart(mass_chart, "D2")

            wb.save(destination)
            return True, f"Данные и графики Excel экспортированы: {destination}"
        except Exception as exc:
            self.logger.error("Ошибка экспорта Excel с графиком в %s: %s", destination, exc)
            return False, f"Ошибка экспорта Excel с графиком: {exc}"

    def _load_frame(self, source_csv: Path) -> pd.DataFrame:
        if not source_csv.exists():
            raise FileNotFoundError(source_csv)

        # Автоопределение разделителя
        try:
            frame = pd.read_csv(source_csv, sep=None, engine='python', encoding='utf-8')
        except Exception:
            # Fallback на стандартный разделитель
            frame = pd.read_csv(source_csv, encoding='utf-8')

        if frame.empty:
            raise ValueError("Нет данных для экспорта.")

        normalized = pd.DataFrame()
        normalized["№"] = range(1, len(frame) + 1)

        # Форматируем время в зависимости от настройки
        if self.time_format == "relative" and "timestamp" in frame.columns and not frame.empty:
            start_time = frame["timestamp"].iloc[0]
            normalized["Время"] = frame["timestamp"].apply(
                lambda ts: format_timestamp(ts, start_time, self.time_format)
            )
        else:
            normalized["Время"] = frame.get("timestamp")

        normalized["Масса, г"] = frame.get("mass")
        normalized["Температура камеры PV, °C"] = frame.get("furnace_pv")
        normalized["Температура термопары SV, °C"] = frame.get("furnace_sv")
        return normalized
