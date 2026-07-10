# DataFusion RT — Сборки для Windows

## Ветки

| Ветка | Python | Целевая система | Статус |
|-------|--------|----------------|--------|
| `main` | 3.8.10 x86 | Win10/11, Win7 64-bit, Win7 32-bit (с обновлениями) | ✅ |
| `win7-py36` | 3.6.8 x86 | Win7 32-bit (чистая, без обновлений) | ✅ |

## Как переключаться

```bash
# Оригинальная сборка (Win10/11 + Win7 с обновлениями)
git checkout main
scripts\build_win7_x86.bat

# Сборка для чистой Win7 32-bit
git checkout win7-py36
scripts\build_win7_py36.bat
```

## Ключевые скрипты

| Скрипт | Ветка | Описание |
|--------|-------|----------|
| `scripts/build_win7_x86.bat` | main | Сборка PyInstaller (Python 3.8 x86) |
| `scripts/build_win7_py36.bat` | win7-py36 | Сборка PyInstaller (Python 3.6 x86) |
| `scripts/adapt_for_python36.py` | win7-py36 | Автоадаптация кода под Python 3.6 |

## Почему два билда?

**Корневая проблема:** UCRT (Universal C Runtime).

- **Python 3.8** (MSVC 2019) требует UCRT ≥ 10.0.14393.
  На чистой Win7 32-bit UCRT = 10.0.10240.0 → ошибка `_tkinter DLL load failed`.
  На Win10/11 UCRT свежая → всё работает.

- **Python 3.6** (MSVC 2017) работает с UCRT 10.0.10240.0.
  На чистой Win7 32-bit — ок. На Win10/11 — возможны проблемы со старым рантаймом.

## Бекапы

Текущие бекапы рабочих билдов:
```
backups/2026-07-08/
  dist-win7-x86-clean/    ← Python 3.8 билд (smoke-check OK)
  dist-win7-x86/           ← Python 3.8 билд + все UCRT шимы
  .venv-win7-32/           ← Python 3.8 venv
```

## Тестирование

### Smoke-check (CLI)
```bash
DataFusion-RT.exe --smoke-check
# Ожидаемый результат: "smoke-check: ok"
```

### GUI запуск
```bash
DataFusion-RT.exe
# Ожидаемое: окно приложения отображается
```

### Тестирование в VirtualBox (VM)
VM `Win7Test-x86`: Windows 7 Ultimate SP1 x86, чистая установка.
```
VBoxManage guestcontrol Win7Test-x86 run \
  --username user --password test123 \
  --exe "C:\Windows\System32\cmd.exe" -- /c "Z:\DataFusion-RT\DataFusion-RT.exe --smoke-check"
```
