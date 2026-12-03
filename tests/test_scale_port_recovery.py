# -*- coding: utf-8 -*-
"""Устойчивое переподключение весов после USB-сбоя.

Сценарии:
1) после USB-сброса Windows выдала весам другой COM — читатель находит
   устройство по USB-подписи (VID:PID из hwid) и переключается;
2) устройство в системе пропало совсем — читатель ждёт появления и пишет
   понятный лог, не спамя каждые 5 секунд;
3) порт занят другим процессом — понятный лог «занят»;
4) парсинг подписи из hwid pyserial и поиск портов по подписи.
"""
from __future__ import annotations

import logging
from unittest.mock import patch

import pytest
import serial

from app.devices.readers.scale_reader import ScaleReader
from app.models import PortInfo, ScaleConfig
from app.utils.serial_tools import find_ports_with_signature, usb_signature_from_hwid


class FakeSerial:
    def __init__(self, port: str = "COM19") -> None:
        self.port = port
        self.is_open = True
        self.timeout = 0.3

    def close(self) -> None:
        self.is_open = False


def _config(port: str = "COM19") -> ScaleConfig:
    return ScaleConfig(
        enabled=True,
        port=port,
        baudrate=9600,
        timeout=0.3,
        mode="poll",
        request_command="W",
    )


def _logger() -> logging.Logger:
    return logging.getLogger("test_scale_recovery")


HWIN = "VID:PID=1A86:7523+SERIAL=5+LOCATION=1-1.3"
HWIN_OTHER = "VID:PID=1A86:7523+SERIAL=6+LOCATION=1-1.4"


def _patch_ports(ports: list[PortInfo]):
    return patch(
        "app.utils.serial_tools.list_available_ports", return_value=list(ports)
    )


def _patch_reader_ports(ports: list[PortInfo]):
    return patch(
        "app.devices.readers.scale_reader.list_available_ports",
        return_value=list(ports),
    )


def test_scale_finds_moved_usb_device_and_switches_com(caplog):
    """COM19 умер, весы появились как COM21 — читатель переключается."""
    ports_after_reset = [
        PortInfo("COM19", "USB-SERIAL CH340", "no-device"),
        PortInfo("COM21", "USB-SERIAL CH340", HWIN_OTHER),
    ]

    def open_serial(config, *, port_override=None):
        name = (port_override or "COM19").strip()
        if name == "COM19":
            raise serial.SerialException(
                "could not open port 'COM19': FileNotFoundError(2, "
                "'Не удаётся найти указанный файл.', None, 2)"
            )
        if name == "COM21":
            return FakeSerial(name)
        raise serial.SerialException(f"unexpected port {name}")

    with caplog.at_level(logging.WARNING, logger="test_scale_recovery"):
        with _patch_ports(
            [PortInfo("COM19", "USB-SERIAL CH340", HWIN)]
        ), _patch_reader_ports([PortInfo("COM19", "USB-SERIAL CH340", HWIN)]):
            with patch(
                "app.devices.readers.scale_reader.open_scale_serial",
                side_effect=lambda config, port_override=None: FakeSerial(
                    port_override or "COM19"
                ),
            ):
                # Первое подключение: COM19 открывается, подпись запоминается.
                reader = ScaleReader(_config(), logger=_logger())
                assert reader._serial is not None
                assert reader._usb_signature == "1A86:7523"

            # USB сбросился: COM19 больше нет, есть COM21 с той же подписью.
            with _patch_ports(
                ports_after_reset
            ), _patch_reader_ports(ports_after_reset), patch(
                "app.devices.readers.scale_reader.open_scale_serial",
                side_effect=open_serial,
            ):
                reader.close()
                ok = reader.connect()

    assert ok is True
    assert reader._effective_port == "COM21"
    assert reader._serial is not None
    assert any("переключаюсь" in record.getMessage() for record in caplog.records)


def test_scale_waits_when_usb_device_gone(caplog):
    """Устройства нет в системе — ждём появления, лог без спама."""
    with caplog.at_level(logging.WARNING, logger="test_scale_recovery"):
        with _patch_ports([]), _patch_reader_ports([]), patch(
            "app.devices.readers.scale_reader.open_scale_serial",
            side_effect=serial.SerialException(
                "could not open port 'COM19': FileNotFoundError(2, "
                "'Не удаётся найти указанный файл.', None, 2)"
            ),
        ):
            reader = ScaleReader(_config(), logger=_logger())

    assert reader._serial is None
    assert reader._connect_failures == 1
    assert any("не видно в системе" in record.message for record in caplog.records)


def test_scale_reports_busy_port(caplog):
    """Порт занят другим процессом — понятный лог."""
    with caplog.at_level(logging.WARNING, logger="test_scale_recovery"):
        with _patch_ports(
            [PortInfo("COM19", "USB-SERIAL CH340", HWIN)]
        ), _patch_reader_ports([]), patch(
            "app.devices.readers.scale_reader.open_scale_serial",
            side_effect=serial.SerialException(
                "could not open port 'COM19': PermissionError(13, "
                "'Отказано в доступе.', None, 5)"
            ),
        ):
            reader = ScaleReader(_config(), logger=_logger())

    assert reader._serial is None
    assert any("занят другим процессом" in record.message for record in caplog.records)


def test_scale_repeated_failures_are_quiet_after_burst(caplog):
    """После первых неудач повторы каждые 5 с не заливают лог."""
    with caplog.at_level(logging.WARNING, logger="test_scale_recovery"):
        with _patch_ports([]), _patch_reader_ports([]), patch(
            "app.devices.readers.scale_reader.open_scale_serial",
            side_effect=serial.SerialException(
                "could not open port 'COM19': FileNotFoundError(2, "
                "'Не удаётся найти указанный файл.', None, 2)"
            ),
        ):
            reader = ScaleReader(_config(), logger=_logger())
            warnings_before = len(caplog.records)
            for _ in range(20):
                reader.connect()

    warnings_after = len(caplog.records)
    new_warnings = warnings_after - warnings_before
    # Первые три попытки логируются + каждая 12-я; далее — тишина.
    assert new_warnings <= 4, f"слишком много повторных сообщений: {new_warnings}"


def test_usb_signature_parsing():
    assert usb_signature_from_hwid(HWIN) == "1A86:7523"
    assert usb_signature_from_hwid("FTDIBUS\\VID_0403+PID_6001+A50285EI000000") is None
    assert usb_signature_from_hwid("") is None


def test_find_ports_with_signature_filters_by_vid_pid():
    ports = [
        PortInfo("COM19", "scale", HWIN),
        PortInfo("COM21", "scale moved", HWIN_OTHER),
        PortInfo("COM3", "furnace", "VID:PID=067B+0230"),
    ]
    with _patch_ports(ports):
        matches = find_ports_with_signature("1A86:7523", exclude="COM19")
    assert [port.device for port in matches] == ["COM21"]
    assert find_ports_with_signature("", exclude="") == []
