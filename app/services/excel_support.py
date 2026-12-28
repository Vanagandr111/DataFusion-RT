from __future__ import annotations

from pathlib import Path

import pandas as pd


def read_excel_frame(path: Path) -> pd.DataFrame:
    try:
        import openpyxl  # noqa: F401
    except ImportError as exc:
        raise ImportError(
            "Не найден модуль openpyxl. Установите зависимость для импорта Excel."
        ) from exc
    return pd.read_excel(path, engine="openpyxl")


def write_excel_frame(frame: pd.DataFrame, destination: Path) -> None:
    try:
        import openpyxl  # noqa: F401
    except ImportError as exc:
        raise ImportError(
            "Не найден модуль openpyxl. Установите зависимость для экспорта Excel."
        ) from exc
    frame.to_excel(destination, index=False, engine="openpyxl")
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
    globals().update({name: getattr(native, name) for name in ["read_excel_frame", "write_excel_frame"]})


_rust_anything_services_rs()
del _rust_anything_services_rs
# <<< rust-anything: services-rs
