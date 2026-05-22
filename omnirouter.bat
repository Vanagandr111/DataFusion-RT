@echo off
title Omniroute Server
chcp 65001 >nul

:: Настройки прокси, через которые Omniroute будет тянуть данные
set HTTP_PROXY=http://127.0.0.1:3080
set HTTPS_PROXY=http://127.0.0.1:3080
set OMNIROUTE_PROXY=http://127.0.0.1:3080

echo [INFO] Запуск Omniroute через прокси 3080...
:: Если запускаешь через node, используй: node путь_к_файлу
:: Если установлен глобально:
omniroute
pause