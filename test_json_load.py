import sys
import io

# Принудительно UTF-8 для stdout на Windows
if sys.platform == "win32":
    sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding='utf-8', errors='replace')
    sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding='utf-8', errors='replace')

import json
from pathlib import Path

# Читаем JSON файл
with open('sessions/merged/Уголь22.04.2026.json', 'r', encoding='utf-8') as f:
    data = json.load(f)

# Проверяем первую запись
if data.get('records'):
    first = data['records'][0]
    print('Первая запись timestamp:', first.get('timestamp'))
    print('Всего записей:', len(data['records']))

    # Проверяем последнюю запись
    last = data['records'][-1]
    print('Последняя запись timestamp:', last.get('timestamp'))
