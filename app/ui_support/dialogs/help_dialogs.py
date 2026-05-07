from __future__ import annotations

import tkinter as tk
import webbrowser
from tkinter import ttk
from tkinter.scrolledtext import ScrolledText


def _configure_help_text(app, text: ScrolledText) -> None:
    palette = app.theme_manager.palette
    scale = app.ui_scale
    text.configure(
        background=palette.input_bg,
        foreground=palette.text,
        insertbackground=palette.text,
        font=("Segoe UI", max(11, int(12 * scale))),
        padx=app._pad_x(14),
        pady=app._pad_y(12),
        spacing1=2,
        spacing2=2,
        spacing3=8,
    )
    text.tag_configure(
        "h1",
        foreground=palette.text,
        font=("Segoe UI Semibold", max(15, int(17 * scale))),
        spacing1=8,
        spacing3=8,
    )
    text.tag_configure(
        "h2",
        foreground=palette.accent,
        font=("Segoe UI Semibold", max(12, int(13 * scale))),
        spacing1=8,
        spacing3=4,
    )
    text.tag_configure(
        "body",
        foreground=palette.text,
        font=("Segoe UI", max(11, int(12 * scale))),
    )
    text.tag_configure(
        "muted",
        foreground=palette.subtext,
        font=("Segoe UI", max(10, int(11 * scale))),
    )
    text.tag_configure(
        "formula",
        foreground=palette.text,
        background=palette.card_alt_bg,
        font=("Consolas", max(11, int(12 * scale))),
        lmargin1=app._pad_x(12),
        lmargin2=app._pad_x(12),
        spacing1=6,
        spacing3=8,
    )
    text.tag_configure(
        "warn",
        foreground=palette.warning,
        font=("Segoe UI Semibold", max(11, int(12 * scale))),
    )


def _add_help_tab(
    notebook: ttk.Notebook,
    app,
    title: str,
    blocks: list[tuple[str, str]],
) -> ScrolledText:
    tab = ttk.Frame(notebook, style="Card.TFrame", padding=app._pad(8, 8))
    tab.grid_rowconfigure(0, weight=1)
    tab.grid_columnconfigure(0, weight=1)
    notebook.add(tab, text=title)

    text = ScrolledText(tab, wrap="word", relief="flat", borderwidth=0)
    text.grid(row=0, column=0, sticky="nsew")
    _configure_help_text(app, text)
    for tag, value in blocks:
        text.insert("end", value, tag)
        if not value.endswith("\n"):
            text.insert("end", "\n", tag)
    text.configure(state="disabled")
    return text


def show_help_dialog(app) -> None:
    help_window = tk.Toplevel(app)
    help_window.title("Инструкция")
    help_window.transient(app)
    help_window.grab_set()
    help_window.geometry(f"{int(860 * app.ui_scale)}x{int(660 * app.ui_scale)}")

    outer = ttk.Frame(help_window, style="Card.TFrame", padding=app._pad(18, 18))
    outer.pack(fill="both", expand=True)
    ttk.Label(outer, text="Инструкция", style="CardTitle.TLabel").pack(anchor="w")
    ttk.Label(
        outer,
        text="Кратко по запуску, работе с данными и расчетам. Формулы вынесены отдельно.",
        style="CardText.TLabel",
    ).pack(anchor="w", pady=(app._pad_y(4), app._pad_y(12)))

    notebook = ttk.Notebook(outer)
    notebook.pack(fill="both", expand=True)
    text_widgets = [
        _add_help_tab(
            notebook,
            app,
            "Быстрый старт",
            [
                ("h1", "Подключение\n"),
                ("body", "1. Подключите весы и/или печь к компьютеру.\n"),
                ("body", "2. Откройте «Настройки» и выберите COM-порты.\n"),
                ("body", "3. Если порты неизвестны, нажмите «Автопоиск»: он проверяет печь и весы отдельно.\n"),
                ("h1", "Запуск измерения\n"),
                ("body", "1. Нажмите «Старт».\n"),
                ("body", "2. График и таблица начнут обновляться автоматически.\n"),
                ("body", "3. Карточки под графиком показывают массу, температуру, статус и время.\n"),
                ("h1", "Сохранение и загрузка\n"),
                ("body", "• «Изображение» сохраняет текущий график как PNG.\n"),
                ("body", "• «Экспорт / импорт» сохраняет CSV/Excel или загружает сессию.\n"),
                ("body", "• В CSV/Excel есть столбец «Время, с», чтобы заказчик мог считать формулы напрямую.\n"),
            ],
        ),
        _add_help_tab(
            notebook,
            app,
            "График",
            [
                ("h1", "Виды графика\n"),
                ("body", "• «Период» переключает показ: текущий фрагмент или весь график от начала записи.\n"),
                ("body", "• «Время» переключает ось X: от начала записи или реальные часы.\n"),
                ("body", "• «Кривая» переключает линии и точки.\n"),
                ("body", "• «Сглаж.» работает отдельно от линий/точек.\n"),
                ("h1", "Инструменты\n"),
                ("body", "• «Курсор» показывает значения всех видимых линий под мышью.\n"),
                ("body", "• «Вырезать» удаляет интервал вручную или через выделение на графике.\n"),
                ("body", "• «Лупа» увеличивает область, правая кнопка мыши сбрасывает зум.\n"),
                ("body", "• «Авто / сброс» возвращает удобный автоматический масштаб.\n"),
                ("h1", "Легенда\n"),
                ("body", "Нижняя легенда управляет видимостью линий текущего режима. В DTG отдельно отключаются исходные данные, основная DTG и пики с подписями.\n"),
            ],
        ),
        _add_help_tab(
            notebook,
            app,
            "DTG",
            [
                ("h1", "Что показывает DTG\n"),
                ("body", "DTG — скорость изменения массы во времени. Единица в программе: г/мин.\n"),
                ("body", "Отрицательное значение означает потерю массы. Чем ниже пик, тем быстрее идет потеря.\n"),
                ("body", "Кнопка «Модуль» показывает DTG вверх как положительную величину. Расчеты накопления массы при этом остаются со знаком.\n"),
                ("h1", "Сырой DTG\n"),
                ("formula", "DTG_raw(i) = (M(i) - M(i-1)) / ((T(i) - T(i-1)) / 60)\n"),
                ("muted", "M — масса в граммах. T — время в секундах. Деление на 60 переводит секунды в минуты.\n"),
                ("h1", "Накопительная DTG\n"),
                ("formula", "DTG_window(i) = (M(i) - M(i-window)) / Δt_min\n"),
                ("muted", "Берется масса сейчас и масса на интервале окна накопления (по умолчанию 60 с или заданное вами значение). Это делает ступенчатые данные весов читаемой кривой, а не набором нулей и игл.\n"),
                ("h1", "События и пики\n"),
                ("formula", "Δm_event = Σ(DTG(i) * Δt(i))\n"),
                ("body", "Соседние точки выше порога объединяются в событие. Главный пик выбирается по накопленному изменению массы, а не по одной случайной игле.\n"),
                ("h1", "Повторить в Excel\n"),
                ("formula", "Δt_min = (A2 - A1) * 1440\nΔM = B2 - B1\nDTG_raw = IF(Δt_min<=0,\"\",ΔM/Δt_min)\n"),
                ("formula", "DTG_window = (B_now - B_window_ago) / ((A_now - A_window_ago) * 1440)\n"),
                ("muted", "Если используется столбец «Время, с», то Δt_min = (Seconds_now - Seconds_prev) / 60.\n"),
            ],
        ),
        _add_help_tab(
            notebook,
            app,
            "Проблемы",
            [
                ("h1", "Нет COM-порта\n"),
                ("body", "• Проверьте кабель и питание устройства.\n"),
                ("body", "• Установите драйвер USB-Serial или USB-RS485.\n"),
                ("body", "• Убедитесь, что порт не занят другой программой.\n"),
                ("h1", "Устройство не отвечает\n"),
                ("body", "• Проверьте скорость связи и таймаут.\n"),
                ("body", "• Для печи проверьте slave ID, регистры и линии A/B.\n"),
                ("body", "• Для весов проверьте режим передачи данных и команду опроса.\n"),
                ("warn", "Если данные выглядят как одиночные выбросы, сначала проверьте контакт RS-485/USB и настройки шумоподавления.\n"),
            ],
        ),
    ]
    for text in text_widgets:
        _configure_help_text(app, text)
    app._apply_theme_to_toplevel(help_window)


def show_tools_dialog(app) -> None:
    tools_window = tk.Toplevel(app)
    tools_window.title("Инструменты")
    tools_window.transient(app)
    tools_window.grab_set()
    tools_window.geometry(f"{int(860 * app.ui_scale)}x{int(660 * app.ui_scale)}")

    outer = ttk.Frame(tools_window, style="Card.TFrame", padding=app._pad(18, 18))
    outer.pack(fill="both", expand=True)
    ttk.Label(outer, text="Инструменты и расчёты", style="CardTitle.TLabel").pack(anchor="w")
    ttk.Label(
        outer,
        text="Краткая карта кнопок правой панели и режимов расчётов.",
        style="CardText.TLabel",
    ).pack(anchor="w", pady=(app._pad_y(4), app._pad_y(12)))

    notebook = ttk.Notebook(outer)
    notebook.pack(fill="both", expand=True)
    text_widgets = [
        _add_help_tab(
            notebook,
            app,
            "Инструменты",
            [
                ("h1", "Курсор\n"),
                ("body", "Показывает время и значения всех видимых линий под мышью. Клик ставит якорную метку.\n"),
                ("h1", "Вырезать\n"),
                ("body", "Удаляет интервал по времени. Можно выбрать все данные или одну ось, а границы отметить прямо на графике.\n"),
                ("h1", "Лупа / Сдвиг / Масштаб\n"),
                ("body", "Лупа выделяет область. Правая кнопка мыши сбрасывает зум. Сдвиг перемещает увеличенный участок. «Авто / сброс» возвращает масштаб.\n"),
                ("h1", "Сброс меток\n"),
                ("body", "Удаляет все закрепленные координатные метки курсора.\n"),
            ],
        ),
        _add_help_tab(
            notebook,
            app,
            "Виды",
            [
                ("h1", "Период\n"),
                ("body", "Переключает текущий сегмент и полный график от начала записи.\n"),
                ("h1", "Время\n"),
                ("body", "Переключает ось X между временем от старта и реальными часами.\n"),
                ("h1", "Кривая\n"),
                ("body", "Переключает линии и точки. Это не отключает сглаживание.\n"),
                ("h1", "Сглаж.\n"),
                ("body", "Включает сглаженный режим отображения. В DTG включается автоматически, но его можно отключить вручную.\n"),
            ],
        ),
        _add_help_tab(
            notebook,
            app,
            "Расчёты",
            [
                ("h1", "DTG\n"),
                ("body", "Показывает скорость изменения массы. «Модуль» разворачивает DTG вверх, нижняя легенда отдельно скрывает исходные данные, основную DTG и пики с подписями.\n"),
                ("formula", "DTG_window = (M_now - M_window_ago) / Δt_min\n"),
                ("h1", "Нормализация\n"),
                ("body", "Переводит массу в проценты от начальной массы.\n"),
                ("h1", "Маркеры\n"),
                ("body", "Открывают меню A/B. Можно задать интервал вручную или работать с маркерами на графике.\n"),
                ("h1", "Профиль нагрева\n"),
                ("body", "Строит черную эталонную линию нагрева по данным камеры PV.\n"),
                ("h1", "Шум\n"),
                ("body", "Фильтрует выбросы и мелкие шумовые шаги. Можно выбрать все линии или конкретную серию.\n"),
                ("h1", "Стадии\n"),
                ("body", "Выделяет этапы процесса по форме кривой и DTG-событиям.\n"),
            ],
        ),
        _add_help_tab(
            notebook,
            app,
            "Отчёт",
            [
                ("h1", "Где находится\n"),
                ("body", "Вкладка «Отчёт» находится рядом с графиком и таблицей.\n"),
                ("h1", "Что считает\n"),
                ("body", "• Расчеты от начальной точки до конца.\n"),
                ("body", "• Расчеты по маркерам A/B, если они включены.\n"),
                ("body", "• DTG-анализ: средний DTG, главное событие, число событий и список пиков.\n"),
                ("body", "• Данные печи и весов, включая максимум/минимум и время экстремумов.\n"),
                ("h1", "Настройка отчета\n"),
                ("body", "Бургер-меню отчета включает или скрывает отдельные секции перед сохранением текста.\n"),
            ],
        ),
    ]
    for text in text_widgets:
        _configure_help_text(app, text)
    app._apply_theme_to_toplevel(tools_window)


def show_about_dialog(app) -> None:
    about_window = tk.Toplevel(app)
    about_window.title("Об авторе")
    about_window.transient(app)
    about_window.grab_set()
    about_window.geometry(f"{int(560 * app.ui_scale)}x{int(340 * app.ui_scale)}")

    outer = ttk.Frame(about_window, style="Card.TFrame", padding=app._pad(18, 18))
    outer.pack(fill="both", expand=True)
    outer.grid_columnconfigure(0, weight=1)

    ttk.Label(outer, text="DataFusion RT", style="CardTitle.TLabel").grid(row=0, column=0, sticky="w")
    ttk.Label(
        outer,
        text="Разработчик:\nДенчик Артур Станиславович\n\nНа базе:\nФИЦ УУХ СО РАН",
        style="CardText.TLabel",
        justify="left",
    ).grid(row=1, column=0, sticky="w", pady=(app._pad_y(8), app._pad_y(14)))

    links = ttk.Frame(outer, style="Card.TFrame")
    links.grid(row=2, column=0, sticky="ew")
    links.grid_columnconfigure(0, weight=1)
    links.grid_columnconfigure(1, weight=1)
    ttk.Button(
        links,
        text="ВКонтакте",
        style="Soft.TButton",
        command=lambda: webbrowser.open("https://vk.com/id391500377"),
    ).grid(row=0, column=0, sticky="ew", padx=(0, app._pad_x(6)))
    ttk.Button(
        links,
        text="Исходный код",
        style="Soft.TButton",
        command=lambda: webbrowser.open("https://github.com/Vanagandr111/DataFusion-RT"),
    ).grid(row=0, column=1, sticky="ew", padx=(app._pad_x(6), 0))

    ttk.Button(outer, text="Закрыть", style="Accent.TButton", command=about_window.destroy).grid(row=3, column=0, sticky="ew", pady=(app._pad_y(18), 0))
    app._apply_theme_to_toplevel(about_window)
