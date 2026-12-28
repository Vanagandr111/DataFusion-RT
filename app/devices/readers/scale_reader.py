from __future__ import annotations

import logging
import threading
import time

import serial

from app.devices.runtime.simulated_values import simulated_scale_mass
from app.devices.transport.serial_openers import open_scale_serial
from app.models import ScaleConfig
from app.utils.parsers import parse_mass_line, sanitize_ascii_line
from app.utils.serial_tools import (
    find_ports_with_signature,
    list_available_ports,
    usb_signature_from_hwid,
)


class ScaleReader:
    def __init__(
        self,
        config: ScaleConfig,
        test_mode: bool = False,
        logger: logging.Logger | None = None,
        log_raw_data: bool = False,
    ) -> None:
        self.config = config
        self.test_mode = test_mode
        self.logger = logger or logging.getLogger(__name__)
        self.log_raw_data = log_raw_data
        self._serial: serial.Serial | None = None
        self._test_started = time.monotonic()
        self._next_connect_attempt_at = 0.0
        self._unparsed_line_count = 0
        self._binary_stream_count = 0
        self._last_polled_mass: float | None = None
        self._last_poll_at = 0.0
        self._last_valid_mass_at = 0.0
        self._connected_hold_s = max(3.0, float(self.config.timeout) * 8.0)
        self._io_lock = threading.RLock()
        self._mass_buffer: list[float] = []
        self._buffer_size: int = 5
        # Устойчивое переподключение после USB-сбоя:
        # запоминаем USB-подпись (VID:PID) весов и ищем устройство заново,
        # если после обрыва Windows выдало ему другой номер COM.
        self._effective_port: str = str(self.config.port).strip()
        self._usb_signature: str | None = None
        self._connect_failures: int = 0
        self._last_failure_reason: str = ""
        self._disconnected: bool = False

        if self.config.enabled and not self.test_mode:
            self.connect()

    def connect(self) -> bool:
        if not self.config.enabled or self.test_mode:
            return False

        self.close()

        # Сначала настроенный порт (после переподключения USB Windows обычно
        # возвращает прежний номер), затем запомненный «переехавший» и
        # кандидаты с той же USB-подписью (VID:PID).
        ports_to_try: list[str] = []
        for candidate_port in (self.config.port.strip(), self._effective_port):
            if candidate_port and candidate_port not in ports_to_try:
                ports_to_try.append(candidate_port)
        if self._usb_signature:
            for candidate in find_ports_with_signature(
                self._usb_signature, exclude=self._effective_port
            ):
                if candidate.device not in ports_to_try:
                    ports_to_try.append(candidate.device)

        last_error: Exception | None = None
        for port_name in ports_to_try:
            try:
                self._serial = open_scale_serial(self.config, port_override=port_name)
            except (serial.SerialException, OSError) as exc:
                last_error = exc
                self._serial = None
                continue
            self._register_successful_connection(port_name)
            return True

        self._serial = None
        self._schedule_connect_retry(last_error)
        return False

    def _register_successful_connection(self, port_name: str) -> None:
        if port_name != self._effective_port:
            self.logger.warning(
                "Весы обнаружились заново на %s (USB-подпись %s) — переключаюсь с %s.",
                port_name,
                self._usb_signature or "неизвестна",
                self._effective_port,
            )
            self._effective_port = port_name
        elif self._disconnected:
            self.logger.info("Весы восстановлены на %s.", port_name)
        else:
            self.logger.info("Подключение к весам открыто на %s", port_name)
        self._remember_usb_signature(port_name)
        self._disconnected = False
        self._next_connect_attempt_at = 0.0
        self._unparsed_line_count = 0
        self._binary_stream_count = 0
        self._connect_failures = 0
        self._last_failure_reason = ""

    def _remember_usb_signature(self, port_name: str) -> None:
        if self._usb_signature:
            return
        wanted = port_name.strip().upper()
        for port in list_available_ports():
            if port.device.strip().upper() != wanted:
                continue
            signature = usb_signature_from_hwid(port.hwid or "")
            if signature:
                self._usb_signature = signature
                self.logger.info(
                    "Запомнил USB-подпись весов: %s (порт %s).",
                    signature,
                    port_name,
                )
            break

    def _schedule_connect_retry(self, error: Exception | None) -> None:
        self._disconnected = True
        self._connect_failures += 1
        self._next_connect_attempt_at = time.monotonic() + 5.0
        reason = self._classify_connect_failure(error)
        spam_suppressed = (
            reason == self._last_failure_reason
            and self._connect_failures > 3
            and self._connect_failures % 12 != 0
        )
        self._last_failure_reason = reason
        if spam_suppressed:
            return
        if reason == "missing_device":
            self.logger.warning(
                "Весы: устройство сейчас не видно в системе (порт %s отсутствует). "
                "Проверьте кабель и питание весов — жду появления, попытка №%s.",
                self._effective_port,
                self._connect_failures,
            )
        elif reason == "port_busy":
            self.logger.warning(
                "Весы: порт %s занят другим процессом. Закройте утилиту весов "
                "или второй экземпляр программы. Попытка №%s.",
                self._effective_port,
                self._connect_failures,
            )
        else:
            self.logger.warning(
                "Весы: не удалось открыть %s (%s). Повтор через 5 с, попытка №%s.",
                self._effective_port,
                error,
                self._connect_failures,
            )

    @staticmethod
    def _classify_connect_failure(error: Exception | None) -> str:
        if error is None:
            return "unknown"
        if isinstance(error, PermissionError):
            return "port_busy"
        text = str(error).lower()
        if any(
            token in text
            for token in ("access is denied", "access denied", "отказано", "занят")
        ):
            return "port_busy"
        if isinstance(error, FileNotFoundError) or any(
            token in text
            for token in ("file", "файл", "не удаётся найти", "не удается найти")
        ):
            return "missing_device"
        return "unknown"

    def read_mass(self) -> float | None:
        if not self.config.enabled:
            return None

        if self.test_mode:
            elapsed = time.monotonic() - self._test_started
            raw_mass = simulated_scale_mass(elapsed)
            return self._apply_median_filter(raw_mass)

        if not self._ensure_connection():
            return None

        mode = self.config.mode.lower()

        try:
            with self._io_lock:
                if self.config.p1_polling_enabled:
                    raw_mass = self._poll_mass_rate_limited()
                elif mode == "continuous":
                    raw_mass = self._read_from_stream()
                elif mode == "poll":
                    raw_mass = self._poll_mass()
                else:
                    raw_mass = self._read_from_stream()
                    if raw_mass is None:
                        raw_mass = self._poll_mass()
                return self._apply_median_filter(raw_mass)
        except serial.SerialException:
            self.logger.warning("Ошибка обмена данными с весами.")
            self.close()
            self._next_connect_attempt_at = time.monotonic() + 5.0
            return None
        except OSError:
            self.logger.warning("Порт весов вернул системную ошибку.")
            self.close()
            self._next_connect_attempt_at = time.monotonic() + 5.0
            return None

    @property
    def connected(self) -> bool:
        if self.test_mode:
            return True
        return (
            self._serial is not None
            and self._serial.is_open
            and (time.monotonic() - self._last_valid_mass_at) <= self._connected_hold_s
        )

    def tare(self) -> bool:
        return self._send_verified_zeroing("T\r\n", action_name="тары")

    def zero(self) -> bool:
        return self._send_verified_zeroing("Z\r\n", action_name="обнуления")

    def send_command(self, command: str) -> bool:
        if not self.config.enabled:
            return False

        if self.test_mode:
            self.logger.info("Тестовый режим весов: команда имитирована %r", command)
            return True

        if not self._ensure_connection() or self._serial is None:
            self.logger.warning("Команда весам пропущена: порт не подключён.")
            return False

        try:
            with self._io_lock:
                self._serial.write(command.encode("ascii"))
                self._serial.flush()
            self.logger.info("Команда весам отправлена: %r", command)
            return True
        except serial.SerialException:
            self.logger.warning("Не удалось отправить команду весам %r", command)
            self.close()
            self._next_connect_attempt_at = time.monotonic() + 5.0
            return False

    def _send_verified_zeroing(self, command: str, *, action_name: str) -> bool:
        if not self.config.enabled:
            return False

        last_mass: float | None = None
        for attempt in range(1, 3):
            if not self.send_command(command):
                return False
            if self.test_mode:
                return True
            time.sleep(min(0.45, max(0.18, self.config.timeout)))
            last_mass = self.read_mass()
            if last_mass is not None and abs(last_mass) <= 0.005:
                self.logger.info(
                    "Команда %s подтверждена после попытки %s.", action_name, attempt
                )
                return True
            if attempt == 1:
                self.logger.warning(
                    "После команды %s масса ещё не нулевая (%s). Повторяем один раз.",
                    action_name,
                    last_mass,
                )

        self.logger.warning(
            "Команда %s отправлена дважды, но масса осталась ненулевой: %s",
            action_name,
            last_mass,
        )
        return False

    def close(self) -> None:
        if self._serial is not None:
            try:
                self._serial.close()
            except Exception:
                self.logger.debug(
                    "Ошибка закрытия порта весов проигнорирована.", exc_info=True
                )
            finally:
                self._serial = None

    def _apply_median_filter(self, mass: float | None) -> float | None:
        if mass is None:
            return None
        with self._io_lock:
            self._mass_buffer.append(mass)
            if len(self._mass_buffer) > self._buffer_size:
                self._mass_buffer.pop(0)
            if not self._mass_buffer:
                return None
            sorted_buffer = sorted(self._mass_buffer)
            median = sorted_buffer[len(sorted_buffer) // 2]
            return median

    def _ensure_connection(self) -> bool:
        if self._serial is not None and self._serial.is_open:
            return True
        if time.monotonic() < self._next_connect_attempt_at:
            return False
        return self.connect()

    def _read_from_stream(self) -> float | None:
        if self._serial is None:
            return None

        latest_mass: float | None = None
        max_reads = 5 if self._serial.in_waiting else 1
        read_timeout = (
            0.05 if self._serial.in_waiting else min(0.2, self.config.timeout)
        )

        for _ in range(max_reads):
            raw_line = self._read_line(timeout_override=read_timeout)
            if not raw_line:
                continue
            mass = parse_mass_line(raw_line, self.logger)
            if mass is not None:
                self._unparsed_line_count = 0
                self._last_valid_mass_at = time.monotonic()
                latest_mass = mass
            else:
                self._log_bad_scale_payload(raw_line)

        return latest_mass

    def _poll_mass(self) -> float | None:
        if self._serial is None:
            return None

        try:
            self._serial.reset_input_buffer()
        except serial.SerialException:
            self.logger.debug("Не удалось очистить входной буфер весов.", exc_info=True)

        self._serial.write(self.config.request_command.encode("ascii"))
        self._serial.flush()

        response_timeout = max(0.25, self.config.timeout)
        for _ in range(3):
            raw_line = self._read_line(timeout_override=response_timeout)
            if not raw_line:
                continue
            mass = parse_mass_line(raw_line, self.logger)
            if mass is not None:
                self._unparsed_line_count = 0
                self._last_polled_mass = mass
                self._last_poll_at = time.monotonic()
                self._last_valid_mass_at = self._last_poll_at
                return mass
            self._log_bad_scale_payload(raw_line)

        self.logger.warning(
            "Весы не вернули распознаваемый ответ после команды %r",
            self.config.request_command,
        )
        return None

    def _poll_mass_rate_limited(self) -> float | None:
        now = time.monotonic()
        interval = max(0.02, float(self.config.p1_poll_interval_sec))
        if self._last_poll_at and (now - self._last_poll_at) < interval:
            return self._last_polled_mass
        return self._poll_mass()

    def _read_line(self, timeout_override: float | None = None) -> str | None:
        if self._serial is None:
            return None

        original_timeout = self._serial.timeout
        if timeout_override is not None:
            self._serial.timeout = timeout_override

        try:
            raw = self._serial.read_until(expected=b"\n", size=128)
        finally:
            if timeout_override is not None:
                self._serial.timeout = original_timeout

        if not raw:
            return None

        text = raw.decode("ascii", errors="ignore").strip()
        if text:
            if self._looks_like_binary_stream(text):
                self._log_binary_stream(text)
            elif self.log_raw_data:
                self.logger.info("[RAW SCALE] %r", text)
            else:
                self.logger.debug("Сырые данные весов: %r", text)
        return text or None

    def _log_bad_scale_payload(self, raw_line: str) -> None:
        if self._looks_like_binary_stream(raw_line):
            self._log_binary_stream(raw_line)
        else:
            self._log_unparsed_line(raw_line)

    def _looks_like_binary_stream(self, raw_line: str) -> bool:
        if not raw_line:
            return False
        control_count = sum(
            1 for char in raw_line if ord(char) < 32 and char not in "\r\n\t"
        )
        if control_count >= 3:
            return True
        return raw_line.startswith(("\x01\x03", "\x01\x04", "`")) and len(raw_line) > 8

    def _log_binary_stream(self, raw_line: str) -> None:
        self._binary_stream_count += 1
        message = (
            "Порт весов %s получает бинарный/Modbus-поток, а не текстовый ответ весов. "
            "Проверьте назначение COM-порта: возможно выбран порт печи или общий RS-485 канал. "
            "Фрагмент #%s: %r"
        )
        if self._binary_stream_count <= 3 or self._binary_stream_count % 20 == 0:
            self.logger.warning(
                message, self.config.port, self._binary_stream_count, raw_line[:80]
            )
        else:
            self.logger.debug(
                message, self.config.port, self._binary_stream_count, raw_line[:80]
            )

    def _log_unparsed_line(self, raw_line: str) -> None:
        self._unparsed_line_count += 1
        cleaned = sanitize_ascii_line(raw_line).upper()
        status_like = (
            cleaned in {"+", "-", "G", "KG", "MG", "OZ", "LB", "LBS"}
            or cleaned.endswith(" LLLLLL G")
            or cleaned == "LLLLLL G"
            or "LLLLLL" in cleaned
        )
        if status_like:
            message = "Статусная строка весов #%s: %r"
            if self._unparsed_line_count <= 5 or self._unparsed_line_count % 20 == 0:
                self.logger.info(message, self._unparsed_line_count, raw_line)
            else:
                self.logger.debug(message, self._unparsed_line_count, raw_line)
        else:
            message = "Не удалось распознать строку веса #%s: %r"
            if self._unparsed_line_count <= 5 or self._unparsed_line_count % 20 == 0:
                self.logger.warning(message, self._unparsed_line_count, raw_line)
            else:
                self.logger.debug(message, self._unparsed_line_count, raw_line)
