//! Окно «Настройки» — координаты из spec_settings.json (логические единицы Tkinter × SC).
//! Структура: фон окна → hero-карточка сверху → панель вкладок на app_bg → карточка вкладки.
use super::theme::*;
use eframe::egui;
use eframe::egui::{vec2, Align2, Rect, Ui};

pub struct SettingsState {
    pub port_scale: String,
    pub port_furnace: String,
    pub test_mode: bool,
    pub tab: usize,
}

const TABS: [&str; 7] = [
    "Устройства",
    "Весы",
    "Печь",
    "Приложение",
    "Запись",
    "Размер шрифта",
    "Интерфейс и файлы",
];

/// Поле формы: подпись | контрол | пояснение.
struct Row {
    label: &'static str,
    hint: &'static str,
    combo: bool,
    check: bool,
}

const DEVICES: [(&str, &str); 2] = [
    ("Для весов обычно выбирается USB-Serial адаптер без признака RS-485. Часто это CH340, WCH, USB-SERIAL, USB Serial или UART. Если весы настроены на текстовый режим, порт должен отдавать строки массы.", "COM20"),
    ("Для печи выбирайте USB-RS485 адаптер или порт, где идет Modbus/RS-485 трафик печи. В названии часто есть RS-485, RS485, 485, converter или adapter.", "COM11"),
];

fn rows_scale() -> Vec<Row> {
    vec![
        Row { label: "Использовать весы", hint: "Включает опрос лабораторных весов. По умолчанию: True", combo: false, check: true },
        Row { label: "Скорость связи", hint: "Для ускоренного режима обычно 9600 бод, если весы настроены так же. По умолчанию: 9600", combo: false, check: false },
        Row { label: "Таймаут, сек", hint: "Сколько ждать строку от весов перед повтором. По умолчанию: 1.0", combo: false, check: false },
        Row { label: "Режим чтения", hint: "Для P2 Con лучше continuous. auto оставляет резервный опрос, если поток пропадёт. По умолчанию: continuous", combo: true, check: false },
        Row { label: "Команда опроса", hint: "Обычно P\r\n. Тара и ноль задаются отдельными кнопками. По умолчанию: P", combo: false, check: false },
        Row { label: "Режим P1 Prt", hint: "Принудительно читать весы по команде P в режиме P1 Prt. По умолчанию: False", combo: false, check: true },
        Row { label: "Тайминг опроса P1, сек", hint: "Интервал между командными опросами в P1 Prt. По умолчанию быстрый. По умолчанию: 0.1", combo: false, check: false },
    ]
}

fn rows_furnace() -> Vec<Row> {
    vec![
        Row { label: "Использовать печь", hint: "Включает чтение температуры по Modbus RTU. По умолчанию: True", combo: false, check: true },
        Row { label: "Драйвер печи", hint: "Выберите профиль dk518 или ручной Modbus-режим для другого контроллера. По умолчанию: dk518", combo: true, check: false },
        Row { label: "Скорость связи", hint: "Обычно 9600 бод для USB-RS485 адаптера. По умолчанию: 9600", combo: false, check: false },
        Row { label: "Биты данных", hint: "Для подтверждённого профиля DK518 используется 7 бит данных. По умолчанию: 7", combo: true, check: false },
        Row { label: "Чётность", hint: "Для подтверждённого профиля DK518 используется E. По умолчанию: E", combo: true, check: false },
        Row { label: "Стоп-биты", hint: "Обычно 1. По умолчанию: 1", combo: true, check: false },
        Row { label: "Таймаут, сек", hint: "Сколько ждать ответ по Modbus RTU. По умолчанию: 1.0", combo: false, check: false },
        Row { label: "Адрес устройства", hint: "Modbus slave ID контроллера. По умолчанию: 1", combo: false, check: false },
        Row { label: "Режим доступа", hint: "read_only для пассивного слушателя и безопасного режима. active_modbus для активного опроса универсального Modbus-устройства. По умолчанию: read_only", combo: true, check: false },
        Row { label: "Регистр температуры камеры", hint: "Подтверждённый адрес для температуры внутри камеры: 90 / 0x005A. По умолчанию: 90", combo: false, check: false },
        Row { label: "Регистр температуры термопары", hint: "Подтверждённый адрес для термопары: 91 / 0x005B. По умолчанию: 91", combo: false, check: false },
        Row { label: "Функция PV", hint: "Как читать регистр температуры камеры: 3 = holding, 4 = input. По умолчанию: 4", combo: true, check: false },
        Row { label: "Функция SV", hint: "Как читать регистр термопары: 3 = holding, 4 = input. По умолчанию: 4", combo: true, check: false },
        Row { label: "Масштаб температуры", hint: "Например 0.1, если 253 означает 25.3 °C. По умолчанию: 0.1", combo: false, check: false },
        Row { label: "Код входа датчика", hint: "С панели MCGS сейчас считан код 0. По умолчанию: 0", combo: false, check: false },
        Row { label: "Тип датчика", hint: "С панели MCGS сейчас считан тип K. По умолчанию: K", combo: true, check: false },
        Row { label: "Верхний предел", hint: "С панели MCGS: HIAL = 1200. По умолчанию: 1200.0", combo: false, check: false },
        Row { label: "Верхняя тревога", hint: "С панели MCGS: DHAL = 999.9. По умолчанию: 999.9", combo: false, check: false },
        Row { label: "Нижняя тревога", hint: "С панели MCGS: DLAL = 999.9. По умолчанию: 999.9", combo: false, check: false },
        Row { label: "PID: P", hint: "С панели MCGS: P = 10. По умолчанию: 10.0", combo: false, check: false },
        Row { label: "PID: T", hint: "С панели MCGS: T = 8. По умолчанию: 8.0", combo: false, check: false },
        Row { label: "Режим CTRL", hint: "С панели MCGS: CTRL = 3. По умолчанию: 3", combo: false, check: false },
        Row { label: "Предел выхода OPH", hint: "С панели MCGS: OPH = 100. По умолчанию: 100.0", combo: false, check: false },
        Row { label: "Разрядность DL", hint: "С панели MCGS: DL = 2. По умолчанию: 2", combo: false, check: false },
        Row { label: "Коррекция SC", hint: "С панели MCGS: SC = 0. По умолчанию: 0.0", combo: false, check: false },
        Row { label: "Код OPT", hint: "С панели MCGS: OPT = 8. По умолчанию: 8", combo: false, check: false },
        Row { label: "Код RUN", hint: "С панели MCGS: RUN = 27. По умолчанию: 27", combo: false, check: false },
        Row { label: "Код ALOP", hint: "С панели MCGS: ALOP = 3333. По умолчанию: 3333", combo: false, check: false },
        Row { label: "Параметр M5", hint: "С панели MCGS: M5 = 420. По умолчанию: 420.0", combo: false, check: false },
    ]
}

fn rows_app() -> Vec<Row> {
    vec![
        Row { label: "Интервал опроса, сек", hint: "Как часто обновлять измерения и график. По умолчанию: 1.0", combo: false, check: false },
        Row { label: "Точек на графике", hint: "Сколько последних точек держать на экране. По умолчанию: 500", combo: false, check: false },
        Row { label: "Автопоиск COM-портов", hint: "При запуске программа пытается найти и назначить печь и весы по именам COM-устройств. По умолчанию: True", combo: false, check: true },
        Row { label: "Тестовый режим", hint: "Генерирует данные без реального оборудования. По умолчанию: False", combo: false, check: true },
        Row { label: "Что эмулировать", hint: "Можно эмулировать только весы, только печь или оба устройства сразу. По умолчанию: Весы и печь", combo: true, check: false },
    ]
}

fn rows_log() -> Vec<Row> {
    vec![
        Row { label: "Анти-спам фильтр", hint: "Удаляет одинаковые значения в течение заданного времени. По умолчанию: True", combo: false, check: true },
        Row { label: "Окно анти-спама, сек", hint: "Время в секундах, в течение которого одинаковые значения игнорируются. По умолчанию: 0.5", combo: false, check: false },
        Row { label: "Анти-глюк фильтр", hint: "Игнорирует резкие скачки значений (глюки датчиков). По умолчанию: True", combo: false, check: true },
        Row { label: "Порог глюка", hint: "Разница значений, при которой считается глюком (например, 10 для массы или температуры). По умолчанию: 10.0", combo: false, check: false },
        Row { label: "Фильтр по шагу", hint: "Записывает данные с заданным минимальным интервалом. По умолчанию: True", combo: false, check: true },
        Row { label: "Шаг записи, сек", hint: "Минимальный интервал между записями в секундах. По умолчанию: 5.0", combo: false, check: false },
        Row { label: "Окно загрузки DTG", hint: "Показывать модальное окно прогресса при переходе в DTG на больших данных. По умолчанию: True", combo: false, check: true },
    ]
}

fn rows_iface() -> Vec<Row> {
    vec![
        Row { label: "Тема оформления", hint: "Оформление окна программы. По умолчанию: dark", combo: true, check: false },
        Row { label: "Формат времени", hint: "Отображение времени: текущее или от начала измерений. По умолчанию: absolute", combo: true, check: false },
        Row { label: "Старт развернутым", hint: "Рекомендуется включить для лабораторного ПК. По умолчанию: False", combo: false, check: true },
        Row { label: "Полный экран", hint: "Если включено, окно откроется на весь экран. По умолчанию: False", combo: false, check: true },
        Row { label: "Файл CSV", hint: "Основной файл накопления измерений. По умолчанию: data/measurements.csv", combo: false, check: false },
        Row { label: "Файл журнала", hint: "Файл служебного журнала программы. По умолчанию: logs/app.log", combo: false, check: false },
        Row { label: "Формат сессии", hint: "Формат файлов сессии: v2 — новый оптимизированный, v1 — старый совместимый. По умолчанию: v2", combo: true, check: false },
        Row { label: "Включить автологирование", hint: "Записывать служебный журнал в файл на диске. По умолчанию: False", combo: false, check: true },
        Row { label: "Логировать сырые данные устройств", hint: "Записывать в журнал сырые данные от весов и Modbus-трафик печи для отладки. По умолчанию: False", combo: false, check: true },
    ]
}

pub fn draw(ui: &mut Ui, panel: Rect, st: &mut SettingsState) -> bool {
    let o = panel.min;
    let px = |v: f32| v * SC;
    let mut close = false;

    // ---------- hero-карточка (spec: 15.38,15.38 1386.92x308.46) ----------
    label_semi(
        ui,
        o + vec2(px(26.92), px(23.07)),
        "⚙ Параметры подключения и оформления",
        21.0,
        text(),
        Align2::LEFT_TOP,
    );
    label(
        ui,
        o + vec2(px(26.92), px(64.0)),
        "Выберите порты, проверьте связь с приборами, настройте тестовый режим и оформление интерфейса.",
        12.5,
        text(),
        Align2::LEFT_TOP,
    );
    // баннер тестового режима (spec: Label 11.54,76.92 1363.85x40, relief solid)
    let ban = Rect::from_min_size(o + vec2(px(26.92), px(97.0)), vec2(px(1363.85), px(40.0)));
    let p = ui.painter();
    p.rect_filled(ban, 0.0, card());
    p.rect_stroke(ban, 0.0, egui::Stroke::new(1.0, warning()), egui::StrokeKind::Inside);
    p.text(
        ban.left_center() + vec2(px(12.0), 0.0),
        Align2::LEFT_CENTER,
        if st.test_mode {
            "Тестовый режим включён: весы и печь эмулируются, реальные приборы не опрашиваются."
        } else {
            "Тестовый режим выключен. Программа ожидает реальные весы и/или печь."
        },
        egui::FontId::proportional(10.5 * fk()),
        warning(),
    );
    label(
        ui,
        o + vec2(px(26.92), px(147.0)),
        "Быстрые действия",
        11.0,
        subtext(),
        Align2::LEFT_TOP,
    );
    // три кнопки (spec: 0,0 443.85x49.23 / 451.54,1.54 441.54x46.15 / 900.77,0 463.08x49.23)
    let hc = o + vec2(px(26.92), px(172.3));
    if button(ui, Rect::from_min_size(hc, vec2(px(443.85), px(49.23))), "s_reset", "Сброс по умолчанию", false, text(), 10.0) {
        st.port_scale.clear();
        st.port_furnace.clear();
        st.test_mode = false;
    }
    let _ = button(ui, Rect::from_min_size(hc + vec2(px(451.54), px(1.54)), vec2(px(441.54), px(46.15))), "s_save", "Сохранить", true, dark_on(), 10.0);
    if button(ui, Rect::from_min_size(hc + vec2(px(900.77), 0.0), vec2(px(463.08), px(49.23))), "s_exit", "Выход", false, text(), 10.0) {
        close = true;
    }
    // чекбокс автосохранения (spec: 449.23,61.54) и плашка (895.38,56.92 468.46x35.38)
    let cb = Rect::from_min_size(hc + vec2(px(449.23), px(61.54)), vec2(px(16.0), px(16.0)));
    checkbox(ui, cb, true, "Автосохранение", 10.0);
    let pl = Rect::from_min_size(hc + vec2(px(895.38), px(56.92)), vec2(px(468.46), px(35.38)));
    let p = ui.painter();
    p.rect_filled(pl, 3.0, accent());
    p.text(pl.center(), Align2::CENTER_CENTER, "Автосохранение включено", egui::FontId::new(10.0 * fk(), egui::FontFamily::Name("ss".into())), dark_on());
    label(
        ui,
        o + vec2(px(26.92), px(270.0)),
        "Корректные изменения применяются и записываются в config.yaml сразу после редактирования.",
        10.0,
        subtext(),
        Align2::LEFT_TOP,
    );

    // ---------- панель вкладок (spec: notebook 15.38,333.85 1386.92x407.69) ----------
    let nb = Rect::from_min_size(o + vec2(px(15.38), px(333.85)), vec2(px(1386.92), px(407.69)));
    let tab_h = px(53.85);
    let pane = Rect::from_min_max(nb.min, egui::pos2(nb.right(), nb.bottom()));
    ui.painter().rect_filled(pane, 0.0, app_bg());
    ui.painter().rect_stroke(pane, 0.0, egui::Stroke::new(1.0, c(0xEE, 0xEB, 0xE7)), egui::StrokeKind::Inside);
    let mut tx = nb.left();
    for (i, name) in TABS.iter().enumerate() {
        let tw = ui
            .ctx()
            .fonts_mut(|f| {
                f.layout_no_wrap(
                    (*name).to_string(),
                    egui::FontId::new(10.0 * fk(), egui::FontFamily::Name("ss".into())),
                    text(),
                )
                .size()
                .x
            }) + px(36.0);
        let r = Rect::from_min_size(egui::pos2(tx, nb.top() + 1.0), vec2(tw, tab_h - 1.0));
        let on = st.tab == i;
        let rad = egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 };
        let p = ui.painter();
        p.rect_filled(r, rad, if on { accent() } else { c(0x1C, 0x27, 0x33) });
        p.rect_stroke(r, rad, egui::Stroke::new(1.0, if on { accent() } else { border() }), egui::StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, *name, egui::FontId::new(10.0 * fk(), egui::FontFamily::Name("ss".into())), if on { dark_on() } else { text() });
        if ui.interact(r, ui.scope_id().with(format!("stab{i}")), egui::Sense::click()).clicked() {
            st.tab = i;
        }
        tx += tw;
    }
    // карточка контента: начинается под вкладками (spec: 1.54,53.85)
    let card = Rect::from_min_max(
        egui::pos2(nb.left() + px(1.54), nb.top() + tab_h),
        egui::pos2(nb.right() - px(1.54), nb.bottom()),
    );
    ui.painter().rect_filled(card, 0.0, card_bg());
    ui.painter().rect_stroke(card, 0.0, egui::Stroke::new(1.0, c(0xEE, 0xEB, 0xE7)), egui::StrokeKind::Inside);

    // ---------- содержимое вкладки ----------
    if st.tab == 0 {
        devices_tab(ui, card, st);
    } else {
        let rows = match st.tab {
            1 => rows_scale(),
            2 => rows_furnace(),
            3 => rows_app(),
            4 => rows_log(),
            6 => rows_iface(),
            _ => Vec::new(),
        };
        if st.tab == 5 {
            label(ui, card.min + vec2(px(13.08), px(50.0)), "Масштаб интерфейса", 10.5, text(), Align2::LEFT_TOP);
            label(ui, card.min + vec2(px(13.08), px(94.62)), "Этот блок дублирует управление размером шрифта из главного окна. Изменение применяется ко всей программе.", 10.0, subtext(), Align2::LEFT_TOP);
        } else {
            form_tab(ui, card, &rows, st.tab == 2);
        }
    }

    close
}

fn card_bg() -> egui::Color32 {
    card()
}

/// Вкладка «Устройства»: LabelFrame с двумя полями, пояснениями и кнопками проверки.
/// Координаты абсолютные от карточки вкладки (spec: labelframe 7.69,7.69).
fn devices_tab(ui: &mut Ui, card: Rect, st: &mut SettingsState) {
    let px = |v: f32| v * SC;
    let b = card.min + vec2(px(7.69), px(7.69));
    let at = |dx: f32, dy: f32| b + vec2(px(dx), px(dy));

    label(ui, at(13.08, 65.38), "Порт весов", 10.5, subtext(), Align2::LEFT_TOP);
    let r1 = Rect::from_min_size(at(110.77, 58.46), vec2(px(688.46), px(38.46)));
    entry(ui, r1, &mut st.port_scale, 10.5);
    label(ui, at(810.77, 37.69), DEVICES[0].0, 9.5, subtext(), Align2::LEFT_TOP);

    label(ui, at(13.08, 133.85), "Порт печи", 10.5, subtext(), Align2::LEFT_TOP);
    let r2 = Rect::from_min_size(at(110.77, 126.92), vec2(px(688.46), px(38.46)));
    entry(ui, r2, &mut st.port_furnace, 10.5);
    label(ui, at(810.77, 117.69), DEVICES[1].0, 9.5, subtext(), Align2::LEFT_TOP);

    let cb = Rect::from_min_size(at(13.08, 180.0), vec2(px(16.0), px(16.0)));
    checkbox(ui, cb, true, "Автопоиск COM-портов при запуске", 10.0);
    label(ui, at(13.08, 211.54), "Автопоиск подбирает COM-порты отдельно для весов и печи и сразу показывает, что назначено, а что не найдено.", 9.5, subtext(), Align2::LEFT_TOP);

    let bf = Rect::from_min_size(at(13.08, 253.08), vec2(px(1326.15), px(49.23)));
    let bw = (bf.width() - px(21.0)) / 4.0;
    for (i, nm) in ["Обновить порты", "Автопоиск", "Проверить весы", "Проверить печь"].iter().enumerate() {
        let r = Rect::from_min_size(bf.min + vec2((bw + px(7.0)) * i as f32, 0.0), vec2(bw, bf.height()));
        let _ = button(ui, r, &format!("sda{i}"), nm, false, text(), 10.0);
    }
    label(ui, at(13.08, 312.31), "Проверка устройств ещё не выполнялась.", 10.5, subtext(), Align2::LEFT_TOP);
    label(ui, at(13.08, 336.92), "Режим печи только для чтения. Отправка команд в контроллер из программы отключена, чтобы не конфликтовать с MCGS и не рисковать управлением печью.", 9.5, subtext(), Align2::LEFT_TOP);
}

/// Универсальная форма вкладки: подпись, контрол, пояснение. Шаг строки 76.15 (spec).
fn form_tab(ui: &mut Ui, card: Rect, rows: &[Row], wide: bool) {
    let px = |v: f32| v * SC;
    let cx = if wide { 281.54 } else { 223.08 };
    let hx = if wide { 501.54 } else { 443.08 };
    for (i, r) in rows.iter().enumerate() {
        let y = 56.92 + 76.15 * i as f32;
        let yy = card.min.y + px(y);
        label(ui, egui::pos2(card.min.x + px(13.08), yy), r.label, 10.5, text(), Align2::LEFT_TOP);
        let cr = Rect::from_min_size(
            egui::pos2(card.min.x + px(cx), card.min.y + px(y - 6.15)),
            vec2(px(210.0), px(38.46)),
        );
        if r.check {
            let c = Rect::from_min_size(egui::pos2(cr.left(), card.min.y + px(y)), vec2(px(16.0), px(16.0)));
            checkbox(ui, c, true, "", 10.0);
        } else if r.combo {
            let p = ui.painter();
            p.rect_filled(cr, 3.0, card_alt());
            p.rect_stroke(cr, 3.0, egui::Stroke::new(1.0, border()), egui::StrokeKind::Inside);
            p.text(cr.left_center() + vec2(px(8.0), 0.0), Align2::LEFT_CENTER, "—", egui::FontId::proportional(10.5 * fk()), text());
            let ax = cr.right() - px(20.0);
            let cy = cr.center().y;
            p.line_segment([egui::pos2(ax, cy - px(3.0)), egui::pos2(ax + px(9.0), cy - px(3.0))], egui::Stroke::new(1.0, subtext()));
            p.line_segment([egui::pos2(ax, cy - px(3.0)), egui::pos2(ax + px(4.5), cy + px(2.0))], egui::Stroke::new(1.0, subtext()));
            p.line_segment([egui::pos2(ax + px(9.0), cy - px(3.0)), egui::pos2(ax + px(4.5), cy + px(2.0))], egui::Stroke::new(1.0, subtext()));
        } else {
            let mut tmp = String::new();
            entry(ui, cr, &mut tmp, 10.5);
        }
        label(ui, egui::pos2(card.min.x + px(hx), card.min.y + px(y - 15.38)), r.hint, 9.5, subtext(), Align2::LEFT_TOP);
    }
}
