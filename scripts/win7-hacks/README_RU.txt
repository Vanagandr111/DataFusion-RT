Папка для DLL-совместимости Windows 7.

Если вы используете метод с api-ms-win-core-path-HACK:

1. Положите DLL по архитектурам:
   x86\api-ms-win-core-path-l1-1-0.dll
   x64\api-ms-win-core-path-l1-1-0.dll

2. Build-скрипты сами выберут нужную DLL:
   - x86 legacy build возьмёт `scripts\win7-hacks\x86\...`
   - x64 legacy build возьмёт `scripts\win7-hacks\x64\...`

3. После этого запустите сборку:
   scripts\build_win7_x86.bat

или:
   scripts\build_exe.bat win7

Что произойдёт:
- build-скрипт автоматически подхватит DLL
- положит её рядом с DataFusion-RT.exe в legacy Win7 пакет

Важно:
- этот путь нужен только для Windows 7 legacy build
- на Windows 10/11 он не используется
- modern build он не меняет и не должен ломать
