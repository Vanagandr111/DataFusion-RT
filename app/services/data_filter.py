from __future__ import annotations

from datetime import datetime, timedelta
from typing import Optional

from app.models import MeasurementRecord
from app.services.plot_series_helpers import coerce_timestamp


class DataFilter:
    """Фильтр данных для удаления шума, дублей и глюков."""

    def __init__(
        self,
        anti_spam_enabled: bool = True,
        anti_spam_window_sec: float = 0.5,
        anti_glitch_enabled: bool = True,
        anti_glitch_threshold: float = 10.0,
        step_filter_enabled: bool = False,
        step_interval_sec: float = 1.0,
    ):
        self.anti_spam_enabled = anti_spam_enabled
        self.anti_spam_window_sec = anti_spam_window_sec
        self.anti_glitch_enabled = anti_glitch_enabled
        self.anti_glitch_threshold = anti_glitch_threshold
        self.step_filter_enabled = step_filter_enabled
        self.step_interval_sec = step_interval_sec

        # Состояние фильтров
        self._last_accepted: Optional[MeasurementRecord] = None
        self._last_accepted_time: Optional[datetime] = None
        self._prev_mass: Optional[float] = None
        self._prev_furnace_pv: Optional[float] = None
        self._prev_furnace_sv: Optional[float] = None

    def filter_records(self, records: list[MeasurementRecord]) -> list[MeasurementRecord]:
        """Фильтрует список записей и возвращает отфильтрованный список."""
        if not records:
            return []

        self.reset()
        filtered: list[MeasurementRecord] = []

        for record in records:
            if self.should_accept(record):
                filtered.append(record)

        return filtered

    def should_accept(self, record: MeasurementRecord) -> bool:
        """Проверяет, нужно ли принять запись."""
        current_time = coerce_timestamp(record.timestamp)
        if current_time is None:
            return True

        # Фильтр по шагу времени
        if self.step_filter_enabled and self._last_accepted_time is not None:
            delta = (current_time - self._last_accepted_time).total_seconds()
            if delta < self.step_interval_sec:
                return False

        # Анти-спам фильтр (одинаковые значения)
        if self.anti_spam_enabled and self._last_accepted is not None:
            if self._last_accepted_time is not None:
                delta = (current_time - self._last_accepted_time).total_seconds()
                if delta < self.anti_spam_window_sec:
                    # Проверяем, изменились ли значения
                    if (
                        record.mass == self._last_accepted.mass
                        and record.furnace_pv == self._last_accepted.furnace_pv
                        and record.furnace_sv == self._last_accepted.furnace_sv
                    ):
                        return False

        # Анти-глюк фильтр (резкие скачки)
        if self.anti_glitch_enabled:
            if not self._is_glitch(record):
                # Обновляем предыдущие значения только если не глюк
                self._prev_mass = record.mass
                self._prev_furnace_pv = record.furnace_pv
                self._prev_furnace_sv = record.furnace_sv
            else:
                return False

        # Принимаем запись
        self._last_accepted = record
        self._last_accepted_time = current_time
        return True

    def _is_glitch(self, record: MeasurementRecord) -> bool:
        """Проверяет, является ли запись глюком (резкий скачок с возвратом)."""
        if self._prev_mass is None:
            return False

        # Проверяем массу
        if record.mass is not None and self._prev_mass is not None:
            delta = abs(record.mass - self._prev_mass)
            if delta > self.anti_glitch_threshold:
                # Это может быть глюк, но нужно проверить следующую запись
                # Пока считаем глюком
                return True

        # Проверяем температуру камеры
        if record.furnace_pv is not None and self._prev_furnace_pv is not None:
            delta = abs(record.furnace_pv - self._prev_furnace_pv)
            if delta > self.anti_glitch_threshold:
                return True

        # Проверяем температуру термопары
        if record.furnace_sv is not None and self._prev_furnace_sv is not None:
            delta = abs(record.furnace_sv - self._prev_furnace_sv)
            if delta > self.anti_glitch_threshold:
                return True

        return False

    def reset(self) -> None:
        """Сбрасывает состояние фильтра."""
        self._last_accepted = None
        self._last_accepted_time = None
        self._prev_mass = None
        self._prev_furnace_pv = None
        self._prev_furnace_sv = None
