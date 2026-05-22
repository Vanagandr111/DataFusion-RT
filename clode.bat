@echo off
title Claude Code CLI
chcp 65001 >nul

:: Указываем Claude слать запросы на локальный адрес (где его ждет Omniroute/Kiro)
set ANTHROPIC_BASE_URL=http://localhost:20128/v1
set ANTHROPIC_AUTH_TOKEN=sk-c37e33dbe92f5a71-0a1e54-4d41eb42

:: Заглушка ключа (обязательна для работы CLI)
set ANTHROPIC_API_KEY=
:: Настройка моделей
set ANTHROPIC_MODEL=kr/claude-sonnet-4.5
set ANTHROPIC_SMALL_FAST_MODEL=kr/claude-sonnet-4.5

:: Отключаем лишний мусор в трафике
set CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1

:: Прокси для самого Claude (если ему нужно качать обновления или зависимости напрямую)
set HTTP_PROXY=http://127.0.0.1:3080
set HTTPS_PROXY=http://127.0.0.1:3080
:: Исключаем локальный адрес, чтобы Claude не искал Omniroute через внешний прокси
set NO_PROXY=localhost,127.0.0.1,20128

echo [INFO] Запуск Claude Code...
claude %*