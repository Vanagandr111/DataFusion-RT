from __future__ import annotations

import logging

from app.models import AppConfig
from app.devices.interfaces import FurnaceReaderProtocol, ScaleReaderProtocol


def create_scale_reader(
    config: AppConfig,
    *,
    logger: logging.Logger,
) -> ScaleReaderProtocol:
    from app.devices.readers.scale_reader import ScaleReader

    return ScaleReader(
        config.scale,
        test_mode=_scale_test_mode_enabled(config),
        logger=logger.getChild("scale"),
        log_raw_data=config.app.log_device_raw_data,
    )


def create_furnace_reader(
    config: AppConfig,
    *,
    logger: logging.Logger,
) -> FurnaceReaderProtocol:
    driver = (config.furnace.driver or "modbus").lower()
    if driver == "dk518":
        from app.devices.readers.passive_furnace_reader import PassiveFurnaceReader

        return PassiveFurnaceReader(
            config.furnace,
            test_mode=_furnace_test_mode_enabled(config),
            logger=logger.getChild("furnace"),
            log_raw_data=config.app.log_device_raw_data,
        )
    from app.devices.readers.furnace_reader import FurnaceReader

    return FurnaceReader(
        config.furnace,
        test_mode=_furnace_test_mode_enabled(config),
        logger=logger.getChild("furnace"),
        log_raw_data=config.app.log_device_raw_data,
    )


def _scale_test_mode_enabled(config: AppConfig) -> bool:
    if not config.app.test_mode:
        return False
    return config.app.test_mode_scope in {"all", "scale"}


def _furnace_test_mode_enabled(config: AppConfig) -> bool:
    if not config.app.test_mode:
        return False
    return config.app.test_mode_scope in {"all", "furnace"}
