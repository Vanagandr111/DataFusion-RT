from __future__ import annotations


def sanitize_series_style(style: dict[str, object] | None) -> dict[str, object]:
    if not style:
        return {}
    sanitized: dict[str, object] = {}
    color = str(style.get("color", "")).strip()
    if color:
        sanitized["color"] = color
    linestyle = str(style.get("linestyle", "")).strip().lower()
    if linestyle in {"-", "--", "solid", "dashed"}:
        sanitized["linestyle"] = "-" if linestyle in {"-", "solid"} else "--"
    try:
        linewidth = float(style.get("linewidth", 2.15))
    except (TypeError, ValueError):
        linewidth = 2.15
    sanitized["linewidth"] = min(4.5, max(0.8, linewidth))
    return sanitized


def series_style(plot_theme, series_key: str, overrides: dict[str, dict[str, object]]) -> dict[str, object]:
    styles = {
        "mass": {"color": plot_theme.mass_line, "linestyle": "-", "linewidth": 2.15},
        "dtg_raw": {"color": plot_theme.mass_line, "linestyle": "-", "linewidth": 1.15},
        "dtg_cumulative": {"color": "#0F766E", "linestyle": "-", "linewidth": 2.2},
        "dtg_peaks": {"color": "#C2410C", "linestyle": "-", "linewidth": 1.4},
        "temperature": {"color": plot_theme.temp_line, "linestyle": "-", "linewidth": 2.15},
        "thermocouple": {"color": "#F6A04D", "linestyle": "-", "linewidth": 2.15},
        "heating_profile": {"color": "#101010", "linestyle": "-", "linewidth": 2.85},
    }
    result = styles.get(series_key, styles["temperature"]).copy()
    if series_key != "heating_profile":
        result.update(sanitize_series_style(overrides.get(series_key, {})))
    return result


def series_display_name(view_mode: str, normalization_enabled: bool, series_key: str, dtg_view: str) -> str:
    if view_mode == dtg_view:
        if series_key == "dtg_raw":
            return "Исходные данные DTG"
        if series_key == "dtg_cumulative":
            return "Основная DTG"
        if series_key == "dtg_peaks":
            return "Пики и подписи DTG"
    names = {
        "mass": "Масса, %" if normalization_enabled else "Масса",
        "temperature": "t Камера PV",
        "thermocouple": "Термопара",
        "heating_profile": "Профиль нагрева",
    }
    return names.get(series_key, series_key)


def legend_label(base: str, values: list[float], unit: str, last_value: float | None) -> str:
    if last_value is None:
        return f"{base}: -- {unit}"
    digits = 1 if unit == "°C" else 2 if "%" in unit else 3
    return f"{base}: {last_value:.{digits}f} {unit}"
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
    globals().update({name: getattr(native, name) for name in ["sanitize_series_style", "series_style", "series_display_name", "legend_label"]})


_rust_anything_services_rs()
del _rust_anything_services_rs
# <<< rust-anything: services-rs
