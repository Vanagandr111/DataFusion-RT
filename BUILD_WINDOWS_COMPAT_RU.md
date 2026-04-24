# Совместимость Windows-сборок

## Коротко

Один и тот же EXE для:

- Windows 11
- Windows 7
- Windows XP

на текущем стекe сделать нельзя.

Причина:

- сборка сейчас делается на Python 3.14
- такой runtime не совместим с Windows 7
- Windows XP не поддерживается современными Python, PyInstaller, pandas, matplotlib

## Что поддерживается реально

### Современная сборка

- целевые системы: Windows 10 / 11
- сборка: `scripts\build_exe.bat modern`
- среда: текущая `.venv`
- запуск исходников: `scripts\start_win10_11.bat`

### Legacy-сборка для Windows 7

- целевая система: Windows 7
- установка toolchain: `scripts\install_win7.bat`
- сборка: `scripts\build_win7.bat`
- прямой x86 build script: `scripts\build_win7_x86.bat`
- обязательная среда: отдельный Python `3.8.x`
- текущий контур использует `Python 3.8.10 x86`
- результат:
  - папка: `dist-win7-x86/DataFusion-RT`
  - zip: `dist-win7-x86/DataFusion-RT-win7-x86.zip`

Рекомендуемая схема:

1. создать отдельную среду под Win7
2. поставить туда совместимые версии зависимостей
3. собирать Win7-бинарь отдельно

В проекте это уже автоматизировано:

1. `scripts\install_win7.bat`
2. `scripts\build_win7.bat`
3. `scripts\start_win7.bat` для запуска исходников именно через `.venv-win7-32`

### Альтернативная Win7-сборка на PythonWindows

- целевая система: Windows 7 x86
- установка toolchain: `scripts\install_win7_pythonwindows.bat`
- запуск исходников: `scripts\start_win7_pythonwindows.bat`
- сборка: `scripts\build_win7_pythonwindows_x86.bat`
- обязательная среда: отдельный PythonWindows `3.9.x x86`
- текущий контур использует `PythonWindows 3.9.23 x86`
- результат:
  - папка: `dist-win7-pw-x86/DataFusion-RT`
  - zip: `dist-win7-pw-x86/DataFusion-RT-win7-pythonwindows-x86.zip`

Этот путь нужен, если обычный legacy-контур на официальном `Python 3.8.10 x86`
упирается в Win7 x86 ошибки вроде:

- `_ctypes`
- `pyserial`
- `serialwin32`
- другие DLL-барьеры официального runtime

Важно:

- запускать только папку `dist-win7-x86/DataFusion-RT` целиком
- не запускать `exe` прямо из zip
- не переносить один `exe` без соседних DLL и `base_library.zip`
- не запускать ничего из `build-win7-x86`, это временная папка сборки
- legacy пакет дополнительно кладёт рядом UCRT DLL:
  - `ucrtbase.dll`
  - `api-ms-win-crt-*.dll`
- дополнительно можно использовать Win7 path-hack DLL:
  - положить `api-ms-win-core-path-l1-1-0.dll` в:
    - `scripts\win7-hacks\x86\`
    - `scripts\win7-hacks\x64\`
  - build сам выберет нужную DLL по архитектуре пакета
  - после этого `scripts\build_win7_x86.bat` и `scripts\build_exe.bat win7` автоматически положат её рядом с `DataFusion-RT.exe`
- это дополнительный слой совместимости для Win7, а не замена всей legacy toolchain-схемы
- в build добавлен `hidden-import secrets`, чтобы stdlib-модуль не терялся в legacy сборке
- для legacy `Win7` сборки из PyInstaller исключён `multiprocessing`, потому что приложению он не нужен, а его runtime hook тянет `_socket` и может падать на старом Win7 ещё до запуска GUI
- для legacy `Win7` сборки также исключены `pkg_resources` / `setuptools`, потому что их runtime hook тоже может тянуть `email -> socket -> _socket` и падать на старом Win7 ещё до старта интерфейса
- runtime hook `pyi_rth_mplconfig` заменён на упрощённый локальный вариант без `ctypes`, чтобы не ловить ранний crash на `_ctypes` ещё до запуска интерфейса

## Что с Windows XP

Windows XP сейчас не поддерживается.

Для XP нужна отдельная legacy-ветка:

- старый Python
- старый PyInstaller
- старые версии `pandas`, `matplotlib`, `PyYAML`
- отдельное тестирование на XP

То есть XP нельзя закрыть простым переключением флага в текущем build-скрипте.

## Практическое правило

- `modern` build: для Win10/11
- `win7` build: отдельная сборка из Python 3.8.x x86
- `win7 + PythonWindows`: отдельная сборка из PythonWindows 3.9.x x86
- `xp`: только отдельный legacy-проект или legacy-ветка
