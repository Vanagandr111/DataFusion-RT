from __future__ import annotations

import sys

from app.models import PortInfo

try:
    from serial.tools import list_ports as _list_ports
except Exception:
    _list_ports = None

try:
    import winreg
except Exception:
    winreg = None


def port_display_label(port: PortInfo) -> str:
    return f"{port.device} - {port.description}"


def guess_port_kind(port: PortInfo) -> str:
    haystack = f"{port.device} {port.description} {port.hwid}".lower()

    if "bluetooth" in haystack or "bthenum" in haystack:
        return "Bluetooth"
    if any(
        token in haystack
        for token in ("ftdi", "ch340", "cp210", "silicon labs", "pl2303", "prolific")
    ):
        return "USB-Serial адаптер"
    if any(
        token in haystack
        for token in ("usb serial", "wch", "rs-485", "rs485", "uart", "serial device")
    ):
        return "USB / UART / RS-485"
    if any(token in haystack for token in ("arduino", "cdc", "virtual com")):
        return "USB CDC устройство"
    return "Другое устройство"


def detect_preferred_ports(ports: list[PortInfo]) -> dict[str, PortInfo]:
    furnace_candidates: list[tuple[int, PortInfo]] = []
    scale_candidates: list[tuple[int, PortInfo]] = []
    serial_like_candidates: list[PortInfo] = []

    for port in ports:
        haystack = f"{port.device} {port.description} {port.hwid}".lower()
        furnace_score = 0
        scale_score = 0
        serial_like = False

        if any(token in haystack for token in ("rs-485", "rs485", "485")):
            furnace_score += 6
            serial_like = True
        if any(token in haystack for token in ("modbus", "converter", "adapter")):
            furnace_score += 2
        if any(token in haystack for token in ("usb-serial", "usb serial", "uart", "wch", "ch340", "qinheng", "ftdi")):
            furnace_score += 1
            serial_like = True
        if "bluetooth" in haystack:
            furnace_score -= 5

        if any(
            token in haystack
            for token in (
                "cp210",
                "silicon labs",
                "adam",
                "highland",
                "hcb",
                "balance",
                "scale",
                "weigh",
            )
        ):
            scale_score += 3
            serial_like = True
        if any(
            token in haystack
            for token in (
                "usb serial",
                "virtual com",
                "cdc",
                "usb/ uart/rs-485",
                "usb serial port",
            )
        ):
            scale_score += 2
            serial_like = True
        if any(token in haystack for token in ("ch340", "wch", "ftdi", "uart", "serial port", "usb-serial")):
            scale_score += 2
            serial_like = True
        if any(token in haystack for token in ("rs-485", "rs485", "485")):
            scale_score -= 2
        if "bluetooth" in haystack:
            scale_score -= 5

        if furnace_score > 0:
            furnace_candidates.append((furnace_score, port))
        if scale_score > 0:
            scale_candidates.append((scale_score, port))
        if serial_like and "bluetooth" not in haystack:
            serial_like_candidates.append(port)

    result: dict[str, PortInfo] = {}
    used_devices: set[str] = set()

    if furnace_candidates:
        furnace_candidates.sort(key=lambda item: (-item[0], item[1].device))
        result["furnace"] = furnace_candidates[0][1]
        used_devices.add(furnace_candidates[0][1].device.upper())

    if scale_candidates:
        scale_candidates.sort(key=lambda item: (-item[0], item[1].device))
        for _score, port in scale_candidates:
            if port.device.upper() not in used_devices:
                result["scale"] = port
                used_devices.add(port.device.upper())
                break

    if "furnace" not in result:
        for port in ports:
            haystack = f"{port.device} {port.description} {port.hwid}".lower()
            if any(
                token in haystack
                for token in ("ch340", "wch", "rs-485", "rs485", "usb serial", "uart")
            ):
                result["furnace"] = port
                used_devices.add(port.device.upper())
                break

    if "scale" not in result:
        for port in serial_like_candidates:
            if port.device.upper() not in used_devices:
                result["scale"] = port
                used_devices.add(port.device.upper())
                break

    if "scale" not in result:
        for port in ports:
            haystack = f"{port.device} {port.description} {port.hwid}".lower()
            if "bluetooth" in haystack:
                continue
            if port.device.upper() not in used_devices:
                result["scale"] = port
                used_devices.add(port.device.upper())
                break

    return result


def list_available_ports() -> list[PortInfo]:
    if _list_ports is None:
        return _list_available_ports_fallback()

    ports: list[PortInfo] = []
    for item in _list_ports.comports():
        ports.append(
            PortInfo(
                device=item.device,
                description=item.description or "n/a",
                hwid=item.hwid or "n/a",
            )
        )
    return ports


def _list_available_ports_fallback() -> list[PortInfo]:
    if sys.platform != "win32" or winreg is None:
        return []
    return _list_available_ports_from_registry()


def _list_available_ports_from_registry() -> list[PortInfo]:
    ports: list[PortInfo] = []
    try:
        key = winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DEVICEMAP\SERIALCOMM")
    except OSError:
        return ports

    seen: set[str] = set()
    index = 0
    while True:
        try:
            name, value, _kind = winreg.EnumValue(key, index)
        except OSError:
            break
        index += 1
        device = str(value).strip()
        if not device or device.upper() in seen:
            continue
        seen.add(device.upper())
        ports.append(
            PortInfo(
                device=device,
                description="COM-порт (fallback registry scan)",
                hwid=name or "registry",
            )
        )
    ports.sort(key=lambda port: port.device.upper())
    return ports


def format_port_listing(ports: list[PortInfo]) -> str:
    if not ports:
        return "COM-порты не обнаружены."

    lines = ["Обнаруженные COM-порты:"]
    for port in ports:
        lines.append(
            f"  {port.device} | {guess_port_kind(port)} | {port.description} | {port.hwid}"
        )
    return "\n".join(lines)


def port_exists(port_name: str) -> bool:
    wanted = port_name.strip().upper()
    return any(port.device.strip().upper() == wanted for port in list_available_ports())


def usb_signature_from_hwid(hwid: str) -> str | None:
    """Извлечь подпись 'XXXX:YYYY' (VID:PID) из hwid pyserial на Windows.

    Пример hwid: 'VID:PID=1A86:7523+SERIAL=5+LOCATION=1-1.3'.
    Подпись нужна, чтобы найти то же USB-устройство после переезда на другой COM.
    """
    if not hwid:
        return None
    for token in hwid.replace(";", " ").replace("+", " ").split():
        if token.upper().startswith("VID:PID="):
            signature = token.split("=", 1)[1].strip().upper()
            return signature or None
    return None


def find_ports_with_signature(signature: str, *, exclude: str = "") -> list[PortInfo]:
    """COM-порты с той же USB-подписью (не считая исключённого).

    Возвращает кандидатов на «переезд» устройства весов после USB-сбоя.
    """
    if not signature:
        return []
    exclude_upper = exclude.strip().upper()
    matches: list[PortInfo] = []
    for port in list_available_ports():
        if port.device.strip().upper() == exclude_upper:
            continue
        port_signature = usb_signature_from_hwid(port.hwid or "")
        if port_signature and port_signature == signature.upper():
            matches.append(port)
    return matches
