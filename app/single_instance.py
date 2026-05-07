from __future__ import annotations

import atexit
import hashlib
import os
import time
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
    fd = _create_lock_file(lock_path, flags)
    if fd is None:
        if _remove_stale_lock(lock_path):
            fd = _create_lock_file(lock_path, flags)
        if fd is None:
            return False, None
    elif fd < 0:
        return True, None

    try:
        os.write(fd, str(os.getpid()).encode("ascii", errors="ignore"))
    except OSError:
        pass

    guard = SingleInstanceGuard(lock_path=lock_path, fd=fd)
    atexit.register(guard.release)
    return True, guard


def _create_lock_file(lock_path: Path, flags: int) -> int | None:
    try:
        return os.open(str(lock_path), flags)
    except FileExistsError:
        return None
    except OSError:
        return -1


def _remove_stale_lock(lock_path: Path) -> bool:
    pid = _read_lock_pid(lock_path)
    if pid is not None and _pid_is_running(pid):
        return False
    try:
        if pid is None:
            age = time.time() - lock_path.stat().st_mtime
            if age < 10.0:
                return False
        lock_path.unlink()
        return True
    except OSError:
        return False


def _read_lock_pid(lock_path: Path) -> int | None:
    try:
        raw = lock_path.read_text(encoding="ascii", errors="ignore").strip()
        pid = int(raw)
    except (OSError, ValueError):
        return None
    return pid if pid > 0 else None


def _pid_is_running(pid: int) -> bool:
    if pid == os.getpid():
        return True
    if os.name == "nt":
        return _pid_is_running_windows(pid)
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def _pid_is_running_windows(pid: int) -> bool:
    try:
        import ctypes

        process = ctypes.windll.kernel32.OpenProcess(0x1000, False, int(pid))
        if not process:
            return False
        ctypes.windll.kernel32.CloseHandle(process)
        return True
    except Exception:
        return False


def _lock_filename(name: str) -> str:
    digest = hashlib.sha1(name.encode("utf-8", errors="ignore")).hexdigest()
    return f"datafusionrt_{digest}.lock"
