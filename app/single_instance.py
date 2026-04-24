from __future__ import annotations

import atexit
import hashlib
import os
import tempfile
from dataclasses import dataclass
from pathlib import Path


@dataclass
class SingleInstanceGuard:
    lock_path: Path
    fd: int | None

    def release(self) -> None:
        if self.fd is not None:
            try:
                os.close(self.fd)
            except OSError:
                pass
            self.fd = None
        try:
            if self.lock_path.exists():
                self.lock_path.unlink()
        except OSError:
            pass


def acquire_single_instance(name: str) -> tuple[bool, SingleInstanceGuard | None]:
    lock_name = _lock_filename(name)
    lock_path = Path(tempfile.gettempdir()) / lock_name
    flags = os.O_CREAT | os.O_EXCL | os.O_RDWR
    try:
        fd = os.open(str(lock_path), flags)
    except FileExistsError:
        return False, None
    except OSError:
        return True, None

    try:
        os.write(fd, str(os.getpid()).encode("ascii", errors="ignore"))
    except OSError:
        pass

    guard = SingleInstanceGuard(lock_path=lock_path, fd=fd)
    atexit.register(guard.release)
    return True, guard


def _lock_filename(name: str) -> str:
    digest = hashlib.sha1(name.encode("utf-8", errors="ignore")).hexdigest()
    return f"datafusionrt_{digest}.lock"
