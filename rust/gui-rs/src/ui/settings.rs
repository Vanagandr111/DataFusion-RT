//! Окно «Настройки» — 1:1 по spec_settings.json (дерево Tkinter, ui_scale 1.3).
//! Структура: окно → hero-карточка → полоса вкладок на app_bg → карточка вкладки со ScrollArea.
use super::theme::*;
use eframe::egui;
use eframe::egui::{vec2, Align2, Rect, Ui};

pub struct SettingsState {
    pub port_scale: String,
    pub port_furnace: String,
    pub test_mode: bool,
    pub tab: usize,
    pub saved: bool,
    pub save_failed: bool,
    pub scroll: f32,
}

const TABS: [&str; 5] = ["Устройства", "Весы", "Печь", "Приложение", "Интерфейс"];

struct Row {
    label: &'static str,
    hint: &'static str,
    value: &'static str,
    checked: bool,
    combo: bool,
    check: bool,
    values: &'static [&'static str],
}

fn rows_scale() -> Vec<Row> {
    vec![
        Row { label: "Использовать весы", hint: "Включает опрос лабораторных весов. По умолчанию: True", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { label: "Скорость связи", hint: "Для ускоренного режима обычно 9600 бод, если весы настроены так же. По умолчанию: 9600", value: "9600", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Таймаут, сек", hint: "Сколько ждать строку от весов перед повтором. По умолчанию: 1.0", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Режим чтения", hint: "Для P2 Con лучше continuous. auto оставляет резервный опрос, если поток пропадёт. По умолчанию: continuous", value: "continuous", checked: false, combo: true, check: false, values: &["auto", "continuous", "poll"] },
        Row { label: "Команда опроса", hint: "Обычно P\\r\\n. Тара и ноль задаются отдельными кнопками. По умолчанию: P", value: "P", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Режим P1 Prt", hint: "Принудительно читать весы по команде P в режиме P1 Prt. По умолчанию: False", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { label: "Тайминг опроса P1, сек", hint: "Интервал между командными опросами в P1 Prt. По умолчанию быстрый. По умолчанию: 0.1", value: "0.1", checked: false, combo: false, check: false, values: &[] },
    ]
}

fn rows_furnace() -> Vec<Row> {
    vec![
        Row { label: "Использовать печь", hint: "Включает чтение температуры по Modbus RTU. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { label: "Драйвер печи", hint: "Выберите профиль dk518 или ручной Modbus-режим для другого контроллера. По умолчанию: dk518", value: "dk518", checked: false, combo: true, check: false, values: &["dk518", "modbus"] },
        Row { label: "Скорость связи", hint: "Обычно 9600 бод для USB-RS485 адаптера. По умолчанию: 9600", value: "9600", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Биты данных", hint: "Для подтверждённого профиля DK518 используется 7 бит данных. По умолчанию: 7", value: "7", checked: false, combo: true, check: false, values: &["7", "8"] },
        Row { label: "Чётность", hint: "Для подтверждённого профиля DK518 используется E. По умолчанию: E", value: "E", checked: false, combo: true, check: false, values: &["N", "E", "O"] },
        Row { label: "Стоп-биты", hint: "Обычно 1. По умолчанию: 1", value: "1.0", checked: false, combo: true, check: false, values: &["1", "1.5", "2"] },
        Row { label: "Таймаут, сек", hint: "Сколько ждать ответ по Modbus RTU. По умолчанию: 1.0", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Адрес устройства", hint: "Modbus slave ID контроллера. По умолчанию: 1", value: "1", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Режим доступа", hint: "read_only для пассивного слушателя и безопасного режима. active_modbus для активного опроса универсального Modbus-устройства. По умолчанию: read_only", value: "read_only", checked: false, combo: true, check: false, values: &["read_only", "active_modbus"] },
        Row { label: "Регистр температуры камеры", hint: "Подтверждённый адрес для температуры внутри камеры: 90 / 0x005A. По умолчанию: 90", value: "90", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Регистр температуры термопары", hint: "Подтверждённый адрес для термопары: 91 / 0x005B. По умолчанию: 91", value: "91", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Функция PV", hint: "Как читать регистр температуры камеры: 3 = holding, 4 = input. По умолчанию: 4", value: "4", checked: false, combo: true, check: false, values: &["3", "4"] },
        Row { label: "Функция SV", hint: "Как читать регистр термопары: 3 = holding, 4 = input. По умолчанию: 4", value: "4", checked: false, combo: true, check: false, values: &["3", "4"] },
        Row { label: "Масштаб температуры", hint: "Например 0.1, если 253 означает 25.3 °C. По умолчанию: 0.1", value: "0.1", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Код входа датчика", hint: "С панели MCGS сейчас считан код 0. По умолчанию: 0", value: "0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Тип датчика", hint: "С панели MCGS сейчас считан тип K. По умолчанию: K", value: "K", checked: false, combo: true, check: false, values: &["K", "S", "R", "T", "E", "J", "B", "N", "WRe3-25", "WRe5-26", "Cu50", "Pt100"] },
        Row { label: "Верхний предел", hint: "С панели MCGS: HIAL = 1200. По умолчанию: 1200.0", value: "1200.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Верхняя тревога", hint: "С панели MCGS: DHAL = 999.9. По умолчанию: 999.9", value: "999.9", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Нижняя тревога", hint: "С панели MCGS: DLAL = 999.9. По умолчанию: 999.9", value: "999.9", checked: false, combo: false, check: false, values: &[] },
        Row { label: "PID: P", hint: "С панели MCGS: P = 10. По умолчанию: 10.0", value: "10.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "PID: T", hint: "С панели MCGS: T = 8. По умолчанию: 8.0", value: "8.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Режим CTRL", hint: "С панели MCGS: CTRL = 3. По умолчанию: 3", value: "3", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Предел выхода OPH", hint: "С панели MCGS: OPH = 100. По умолчанию: 100.0", value: "100.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Разрядность DL", hint: "С панели MCGS: DL = 2. По умолчанию: 2", value: "2", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Коррекция SC", hint: "С панели MCGS: SC = 0. По умолчанию: 0.0", value: "0.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Код OPT", hint: "С панели MCGS: OPT = 8. По умолчанию: 8", value: "8", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Код RUN", hint: "С панели MCGS: RUN = 27. По умолчанию: 27", value: "27", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Код ALOP", hint: "С панели MCGS: ALOP = 3333. По умолчанию: 3333", value: "3333", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Параметр M5", hint: "С панели MCGS: M5 = 420. По умолчанию: 420.0", value: "420.0", checked: false, combo: false, check: false, values: &[] },
    ]
}

fn rows_app() -> Vec<Row> {
    vec![
        Row { label: "Интервал опроса, сек", hint: "Как часто обновлять измерения и график. По умолчанию: 1.0", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Точек на графике", hint: "Сколько последних точек держать на экране. По умолчанию: 500", value: "500", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Автопоиск COM-портов", hint: "При запуске программа пытается найти и назначить печь и весы по именам COM-устройств. По умолчанию: True", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { label: "Тестовый режим", hint: "Генерирует данные без реального оборудования. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { label: "Что эмулировать", hint: "Можно эмулировать только весы, только печь или оба устройства сразу. По умолчанию: Весы и печь", value: "Весы и печь", checked: false, combo: true, check: false, values: &["Весы и печь", "Только весы", "Только печь"] },
    ]
}

fn rows_log() -> Vec<Row> {
    vec![
        Row { label: "Анти-спам фильтр", hint: "Удаляет одинаковые значения в течение заданного времени. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { label: "Окно анти-спама, сек", hint: "Время в секундах, в течение которого одинаковые значения игнорируются. По умолчанию: 0.5", value: "2.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Анти-глюк фильтр", hint: "Игнорирует резкие скачки значений (глюки датчиков). По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { label: "Порог глюка", hint: "Разница значений, при которой считается глюком (например, 10 для массы или температуры). По умолчанию: 10.0", value: "5.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Фильтр по шагу", hint: "Записывает данные с заданным минимальным интервалом. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { label: "Шаг записи, сек", hint: "Минимальный интервал между записями в секундах. По умолчанию: 5.0", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Окно загрузки DTG", hint: "Показывать модальное окно прогресса при переходе в DTG на больших данных. По умолчанию: True", value: "false", checked: false, combo: false, check: true, values: &[] },
    ]
}

fn rows_iface() -> Vec<Row> {
    vec![
        Row { label: "Тема оформления", hint: "Оформление окна программы. По умолчанию: dark", value: "dark", checked: false, combo: true, check: false, values: &["dark", "light"] },
        Row { label: "Формат времени", hint: "Отображение времени: текущее или от начала измерений. По умолчанию: absolute", value: "absolute", checked: false, combo: true, check: false, values: &["absolute", "relative"] },
        Row { label: "Старт развернутым", hint: "Рекомендуется включить для лабораторного ПК. По умолчанию: False", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { label: "Полный экран", hint: "Если включено, окно откроется на весь экран. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { label: "Файл CSV", hint: "Основной файл накопления измерений. По умолчанию: data/measurements.csv", value: "data/measurements.csv", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Файл журнала", hint: "Файл служебного журнала программы. По умолчанию: logs/app.log", value: "logs/app.log", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Формат сессии", hint: "Формат файлов сессии: v2 — новый оптимизированный, v1 — старый совместимый. По умолчанию: v2", value: "v2", checked: false, combo: true, check: false, values: &["v2", "v1"] },
        Row { label: "Включить автологирование", hint: "Записывать служебный журнал в файл на диске. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { label: "Логировать сырые данные устройств", hint: "Записывать в журнал сырые данные от весов и Modbus-трафик печи для отладки. По умолчанию: False", value: "true", checked: true, combo: false, check: true, values: &[] },
    ]
}

fn rows_font() -> Vec<Row> {
    vec![
        Row { label: "Масштаб интерфейса", hint: "", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { label: "Этот блок дублирует управление размером шрифта из главного окна. Изменение применяется ко всей программе.", hint: "", value: "false", checked: false, combo: false, check: false, values: &[] },
    ]
}

const DEVICES: [(&str, &str); 2] = [
    ("Для весов обычно выбирается USB-Serial адаптер без признака RS-485. Часто это CH340, WCH, USB-SERIAL, USB Serial или UART. Если весы настроены на текстовый режим, порт должен отдавать строки массы.", "COM20"),
    ("Для печи выбирайте USB-RS485 адаптер или порт, где идет Modbus/RS-485 трафик печи. В названии часто есть RS-485, RS485, 485, converter или adapter.", "COM11"),
];


/// Запись значений в config.yaml рядом с exe (или по FUSION_CONFIG).
fn save_config(scale_port: &str, furnace_port: &str, test_mode: bool) -> bool {
    let path = std::env::var("FUSION_CONFIG").unwrap_or_else(|_| {
        let mut p = std::env::current_exe().unwrap_or_default();
        p.pop();
        p.push("config");
        p.push("config.yaml");
        p.to_string_lossy().to_string()
    });
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return false,
    };
    let mut section = String::new();
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if !line.starts_with(' ') && trimmed.ends_with(':') {
            section = trimmed.trim_end_matches(':').to_string();
        }
        let mut new_line = line.to_string();
        if section == "scale" && trimmed.starts_with("port:") && !scale_port.is_empty() {
            new_line = format!("  port: {}", scale_port);
        } else if section == "furnace" && trimmed.starts_with("port:") && !furnace_port.is_empty() {
            new_line = format!("  port: {}", furnace_port);
        } else if section == "app" && trimmed.starts_with("test_mode:") {
            new_line = format!("  test_mode: {}", test_mode);
        }
        out.push(new_line);
    }
    std::fs::write(&path, out.join("\n") + "\n").is_ok()
}

fn gear(ui: &mut Ui, center: egui::Pos2, r: f32, col: egui::Color32) {
    let p = ui.painter();
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment(
            [center + d * (r * 0.55), center + d * (r * 1.0)],
            egui::Stroke::new(r * 0.42, col),
        );
    }
    p.circle_stroke(center, r * 0.62, egui::Stroke::new(r * 0.34, col));
    p.circle_filled(center, r * 0.2, col);
}

pub fn draw(ui: &mut Ui, panel: Rect, st: &mut SettingsState) -> bool {
    let o = panel.min;
    let px = |v: f32| v * SC;
    let mut close = false;

    // ---------- hero ----------
    gear(ui, o + vec2(px(36.0), px(31.0)), px(7.5), text());
    label_semi(
        ui,
        o + vec2(px(52.0), px(24.0)),
        "Параметры подключения и оформления",
        19.0,
        text(),
        Align2::LEFT_TOP,
    );
    label(
        ui,
        o + vec2(px(26.92), px(62.0)),
        "Выберите порты, проверьте связь с приборами, настройте тестовый режим и оформление интерфейса.",
        12.5,
        text(),
        Align2::LEFT_TOP,
    );
    // баннер тестового режима: спокойная плашка на всю ширину, янтарный текст, без яркой рамки
    let ban = Rect::from_min_size(o + vec2(px(26.92), px(92.3)), vec2(px(1363.85), px(40.0)));
    ui.painter().rect_filled(ban, 2.0, c(0x10, 0x18, 0x20));
    label(
        ui,
        ban.left_center() + vec2(px(12.0), 0.0),
        if st.test_mode {
            "Тестовый режим включён: весы и печь эмулируются, реальные приборы не опрашиваются."
        } else {
            "Тестовый режим выключен. Программа ожидает реальные весы и/или печь."
        },
        10.5,
        c(0xFB, 0xBF, 0x24),
        egui::Align2::LEFT_CENTER,
    );
    label(ui, o + vec2(px(26.92), px(132.92)), "Быстрые действия", 10.5, subtext(), Align2::LEFT_TOP);

    // ---------- быстрые действия: 3 равные колонки ----------
    let hc = o + vec2(px(26.92), px(171.92));
    let total = px(1363.85);
    let gap = px(10.0);
    let cw = (total - 2.0 * gap) / 3.0;
    let bh = px(49.23);
    // верхний ряд
    if button(ui, Rect::from_min_size(hc, vec2(cw, bh)), "s_reset", "Сброс по умолчанию", false, text(), 10.5) {
        st.port_scale.clear();
        st.port_furnace.clear();
        st.test_mode = false;
    }
    let r_save = Rect::from_min_size(hc + vec2(cw + gap, 0.0), vec2(cw, bh));
    let auto = std::env::var("FUSION_AUTOSAVE").map(|v| v == "1").unwrap_or(false);
    if auto && !st.saved && !st.save_failed {
        let ok = save_config(&st.port_scale, &st.port_furnace, st.test_mode);
        st.saved = ok;
        st.save_failed = !ok;
    }
    {
        // вид disabled, как в оригинале: приглушённая тёмно-бирюзовая заливка
        let p = ui.painter();
        p.rect_filled(r_save, 3.0, c(0x23, 0x4A, 0x49));
        p.rect_stroke(
            r_save,
            3.0,
            egui::Stroke::new(1.0, c(0x2E, 0x5F, 0x5C)),
            egui::StrokeKind::Inside,
        );
        p.text(
            r_save.center(),
            Align2::CENTER_CENTER,
            "Сохранить",
            egui::FontId::proportional(10.5 * fk()),
            c(0x4B, 0x5E, 0x6C),
        );
        let r = ui.interact(r_save, egui::Id::new("s_save"), egui::Sense::click());
        if r.clicked() {
            let ok = save_config(&st.port_scale, &st.port_furnace, st.test_mode);
            st.saved = ok;
            st.save_failed = !ok;
        }
    }
    if button(ui, Rect::from_min_size(hc + vec2(2.0 * (cw + gap), 0.0), vec2(cw, bh)), "s_exit", "Выход", false, text(), 10.5) {
        close = true;
    }
    // нижний ряд: кол.2 — чекбокс по левому краю, кол.3 — плашка ровно на 1/3, текст слева
    let y2 = hc.y + bh + px(10.0);
    let cb = Rect::from_min_size(egui::pos2(hc.x + cw + gap, y2), vec2(px(16.0), px(16.0)));
    checkbox(ui, cb, false, "Автосохранение", 10.0);
    let pl = Rect::from_min_size(egui::pos2(hc.x + 2.0 * (cw + gap), y2 - px(3.0)), vec2(cw, px(30.0)));
    ui.painter().rect_filled(pl, 3.0, accent());
    label(ui, egui::pos2(pl.left() + px(10.0), pl.center().y), "Автосохранение включено", 10.0, dark_on(), Align2::LEFT_CENTER);
    label(
        ui,
        o + vec2(px(26.92), px(266.92)),
        "Корректные изменения применяются и записываются в config.yaml сразу после редактирования.",
        10.0,
        subtext(),
        Align2::LEFT_TOP,
    );

    // ---------- полоса вкладок ----------
    let nb = Rect::from_min_size(o + vec2(px(15.38), px(333.85)), vec2(px(1386.92), px(407.69)));
    let tab_h = px(47.69);
    ui.painter().rect_filled(nb, 0.0, c(0x0B, 0x11, 0x17));
    ui.painter().rect_stroke(nb, 0.0, egui::Stroke::new(1.0, c(0xEE, 0xEB, 0xE7)), egui::StrokeKind::Inside);
    let tws = [126.15, 76.15, 75.38, 137.69, 121.54];
    let mut tx = nb.left() + px(6.15);
    for (i, name) in TABS.iter().enumerate() {
        let tw = px(tws[i]);
        let r = Rect::from_min_size(egui::pos2(tx, nb.top() + px(6.15)), vec2(tw, tab_h));
        let on = st.tab == i;
        let rad = egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 };
        let p = ui.painter();
        p.rect_filled(r, rad, if on { accent() } else { c(0x1C, 0x27, 0x33) });
        p.rect_stroke(r, rad, egui::Stroke::new(1.0, if on { accent() } else { border() }), egui::StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, *name, egui::FontId::new(14.0 * fk(), egui::FontFamily::Name("ss".into())), if on { dark_on() } else { text() });
        if ui.interact(r, ui.scope_id().with(format!("stab{i}")), egui::Sense::click()).clicked() {
            st.tab = i;
        }
        tx += tw + px(1.54);
    }

    // ---------- контейнер активной вкладки: рамка + ScrollArea ----------
    let cont = Rect::from_min_max(
        egui::pos2(nb.left() + px(1.54), nb.top() + px(6.15) + tab_h),
        egui::pos2(nb.right() - px(1.54), nb.bottom() - px(17.7)),
    );
    ui.painter().rect_stroke(cont, 0.0, egui::Stroke::new(1.0, c(0xEE, 0xEB, 0xE7)), egui::StrokeKind::Inside);
    let inner = Rect::from_min_max(cont.min + vec2(1.0, 1.0), cont.max - vec2(1.0, 1.0));
    let content_h = px(tab_content_h(st.tab));
    let max_scroll = (content_h - inner.height()).max(0.0);
    if ui.rect_contains_pointer(inner) {
        let d = ui.input(|i| i.smooth_scroll_delta.y);
        if d != 0.0 {
            st.scroll = (st.scroll - d).clamp(0.0, max_scroll);
        }
    }
    st.scroll = st.scroll.clamp(0.0, max_scroll);
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_clip_rect(inner);
            let content = Rect::from_min_size(inner.min - vec2(0.0, st.scroll), inner.size());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content));
            child.set_clip_rect(inner);
            match st.tab {
                0 => devices_tab(&mut child, content, inner.max.y - 1.0, st),
                1 => {
                    section(&mut child, content, inner.max.y - 1.0, "Весы", rows_scale(), false);
                }
                2 => {
                    section(&mut child, content, inner.max.y - 1.0, "Печь", rows_furnace(), true);
                }
                3 => {
                    section(&mut child, content, inner.max.y - 1.0, "Приложение", rows_app(), false);
                    let y2 = content.min.y + px(56.92 + 76.15 * rows_app().len() as f32 + 26.0);
                    section_at(&mut child, content, inner.max.y - 1.0, y2, "Запись", rows_log(), false);
                }
                _ => {
                    label(&mut child, content.min + vec2(px(13.08), px(24.0)), "Масштаб интерфейса", 10.5, text(), Align2::LEFT_TOP);
                    label_wrap(&mut child, content.min + vec2(px(13.08), px(52.0)), "Этот блок дублирует управление размером шрифта из главного окна. Изменение применяется ко всей программе.", 9.5, subtext(), px(500.0));
                    let top = content.min.y + px(96.0);
                    section_at(&mut child, content, inner.max.y - 1.0, top, "Размер шрифта", rows_font(), false);
                    let y2 = content.min.y + px(56.92 + 76.15 * 3.0 + 26.0);
                    section_at(&mut child, content, inner.max.y - 1.0, y2, "Интерфейс и файлы", rows_iface(), false);
                }
            }
        });
    });

    // вертикальный ползунок справа: рисуется и тянется мышью, как TScrollbar
    {
        let sb = Rect::from_min_max(
            egui::pos2(cont.left() + px(1356.15), cont.top() + px(2.0)),
            egui::pos2(cont.left() + px(1364.6), cont.bottom() - px(2.0)),
        );
        ui.painter().rect_filled(sb, 2.0, c(0x0B, 0x11, 0x17));
        let frac = (inner.height() / content_h.max(1.0)).clamp(0.10, 1.0);
        let th = (sb.height() * frac).max(24.0);
        let span = (sb.height() - th).max(1.0);
        let t_off = if max_scroll > 1.0 {
            (st.scroll / max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let thumb = Rect::from_min_size(sb.min + vec2(1.0, span * t_off), vec2(sb.width() - 2.0, th));
        ui.painter().rect_filled(thumb, 2.0, c(0x1C, 0x27, 0x33));
        let r = ui.interact(thumb, egui::Id::new("set_sb"), egui::Sense::click_and_drag());
        if (r.dragged() || r.clicked()) && max_scroll > 1.0 {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let t = ((pos.y - sb.top() - th * 0.5) / span).clamp(0.0, 1.0);
                st.scroll = t * max_scroll;
            }
        }
    }

    close
}

/// Карточка «Устройства»: LabelFrame с серой рамкой, заголовок внутри, три колонки в строке.
fn tab_content_h(tab: usize) -> f32 {
    let row = |n: usize| 56.92 + 76.15 * n as f32 + 30.0;
    match tab {
        0 => 760.0,
        1 => row(rows_scale().len()),
        2 => row(rows_furnace().len()),
        3 => row(rows_app().len()) + 26.0 + row(rows_log().len()),
        _ => 96.0 + row(rows_font().len()) + 26.0 + row(rows_iface().len()),
    }
}

fn devices_tab(ui: &mut Ui, area: Rect, vb: f32, st: &mut SettingsState) {
    let px = |v: f32| v * SC;
    let lf = Rect::from_min_size(
        area.min + vec2(px(9.23), px(9.23)),
        vec2(px(1352.31), px(352.31).min(area.height() - px(2.0))),
    );
    ui.painter().rect_filled(lf, 2.0, card());
    ui.painter().rect_stroke(lf, 2.0, egui::Stroke::new(1.0, c(0x4A, 0x5A, 0x6C)), egui::StrokeKind::Inside);
    // заголовок рамки «Устройства» на линии рамки
    let tp = egui::pos2(lf.left() + px(12.0), lf.top());
    ui.painter().rect_filled(Rect::from_min_size(tp - vec2(2.0, px(8.0)), vec2(px(96.0), px(16.0))), 0.0, card());
    label(ui, tp, "Устройства", 11.5, text(), Align2::LEFT_TOP);
    // вертикальный скроллбар справа, как Canvas+TScrollbar в оригинале
    let b = |dx: f32, dy: f32| lf.min + vec2(px(dx), px(dy));

    // строка 1: лейбл | ComboBox | пояснение
    label(ui, b(13.08, 72.31), "Порт весов", 13.0, text(), Align2::LEFT_TOP);
    let r1 = Rect::from_min_size(b(114.62, 44.62), vec2(px(673.85), px(38.46)));
    combo(ui, r1, &mut st.port_scale);
    label_wrap(ui, b(787.69, 41.54), DEVICES[0].0, 14.5, subtext(), px(560.0));
    // строка 2
    label(ui, b(13.08, 140.77), "Порт печи", 13.0, text(), Align2::LEFT_TOP);
    let r2 = Rect::from_min_size(b(114.62, 113.08), vec2(px(673.85), px(38.46)));
    combo_ph(ui, r2, &mut st.port_furnace, "COM11");
    label_wrap(ui, b(787.69, 121.54), DEVICES[1].0, 14.5, subtext(), px(560.0));
    // чекбокс + подзаголовок
    let cb = Rect::from_min_size(b(13.08, 186.92), vec2(px(16.0), px(16.0)));
        checkbox(ui, cb, false, "Автопоиск COM-портов при запуске", 13.2);
    label_wrap(ui, b(13.08, 211.54), "Автопоиск подбирает COM-порты отдельно для весов и печи и сразу показывает, что назначено, а что не найдено.", 11.0, subtext(), px(900.0));
    // 4 кнопки на всю ширину карточки
    let bf = Rect::from_min_size(b(13.08, 258.0), vec2(px(1326.15), px(43.85)));
    let g = px(10.0);
    let bw = (bf.width() - 3.0 * g) / 4.0;
    for (i, nm) in ["Обновить порты", "Автопоиск", "Проверить весы", "Проверить печь"].iter().enumerate() {
        let r = Rect::from_min_size(bf.min + vec2((bw + g) * i as f32, 0.0), vec2(bw, bf.height()));
        let _ = button(ui, r, &format!("sda{i}"), nm, false, text(), 11.5);
    }
    let status = if st.saved {
        "Сохранено в config.yaml"
    } else if st.save_failed {
        "Ошибка записи config.yaml"
    } else {
        "Автопоиск COM-портов выполняется..."
    };
    label(ui, b(13.08, 294.62), status, 12.0, subtext(), Align2::LEFT_TOP);
    label_clip(ui, b(13.08, 700.0), "Режим печи только для чтения. Отправка команд в контроллер из программы отключена, чтобы не конфликтовать с MCGS и не рисковать управлением печью.", 9.5, subtext(), area.max.y - px(8.0));
    label_clip(ui, b(13.08, 366.92), "Драйвер для Adam Highland HCB: HCB Highland USB Driver 64 Bit.\nСтраница загрузки: https://adamequipment.co.uk/support/software-downloads.html", 9.0, subtext(), area.max.y - px(8.0));
    let _ = button(ui, Rect::from_min_size(b(13.08, 411.54), vec2(px(303.08), px(49.23))), "sd_drv", "Открыть страницу драйвера Adam", false, text(), 10.0);
    label_clip(ui, b(13.08, 486.0), "Быстрая настройка весов Adam для живого графика:\n1. Во время самотестирования нажмите [Mode].\n2. Дойдите до меню F3 SEr.\n3. Выберите интерфейс S USB.\n4. Выберите режим P2 Con для непрерывной передачи.\n5. Установите скорость b 9600.\n6. Установите формат 8n1.\n7. Установите формат For2.\n8. Вернитесь в режим взвешивания кнопкой [Print].\n9. В программе используйте continuous. Если поток нестабилен, включите P1 Prt и опрос командой P.", 9.0, subtext(), area.max.y - px(8.0));
    ui.add_space(px(760.0));
}

fn label_clip(ui: &mut Ui, pos: egui::Pos2, text: &str, size: f32, col: egui::Color32, max_bottom: f32) {
    let lh = size * fk() * 1.32;
    let mut y = pos.y;
    for line in text.split('\n') {
        if y + lh > max_bottom {
            break;
        }
        label(ui, egui::pos2(pos.x, y), line, size, col, Align2::LEFT_TOP);
        y += lh;
    }
}

fn entry_show(ui: &mut Ui, rect: Rect, val: &str, size: f32) {
    ui.painter().rect_filled(rect, 3.0, c(0x0F, 0x18, 0x21));
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, border()), egui::StrokeKind::Inside);
    label(ui, rect.left_center() + vec2(10.0, 0.0), val, size, text(), Align2::LEFT_CENTER);
}

fn combo(ui: &mut Ui, rect: Rect, val: &mut String) {
    let _ = &val;
    ui.painter().rect_filled(rect, 3.0, c(0x0F, 0x18, 0x21));
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, border()), egui::StrokeKind::Inside);
    let txt: String = if val.is_empty() { "COM20".to_string() } else { val.clone() };
    label(ui, rect.left_center() + vec2(10.0, 0.0), &txt, 12.5, text(), Align2::LEFT_CENTER);
    let ax = rect.right() - 22.0;
    let cy = rect.center().y;
    let p = ui.painter();
    p.line_segment([egui::pos2(ax, cy - 3.0), egui::pos2(ax + 10.0, cy - 3.0)], egui::Stroke::new(1.5, subtext()));
    p.line_segment([egui::pos2(ax, cy - 3.0), egui::pos2(ax + 5.0, cy + 3.0)], egui::Stroke::new(1.5, subtext()));
    p.line_segment([egui::pos2(ax + 10.0, cy - 3.0), egui::pos2(ax + 5.0, cy + 3.0)], egui::Stroke::new(1.5, subtext()));
}


fn combo_ph(ui: &mut Ui, rect: Rect, val: &mut String, ph: &str) {
    ui.painter().rect_filled(rect, 3.0, c(0x0F, 0x18, 0x21));
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, border()), egui::StrokeKind::Inside);
    let txt: String = if val.is_empty() { ph.to_string() } else { val.clone() };
    label(ui, rect.left_center() + vec2(10.0, 0.0), &txt, 12.5, text(), Align2::LEFT_CENTER);
    let ax = rect.right() - 22.0;
    let cy = rect.center().y;
    let p = ui.painter();
    p.line_segment([egui::pos2(ax, cy - 3.0), egui::pos2(ax + 10.0, cy - 3.0)], egui::Stroke::new(1.5, subtext()));
    p.line_segment([egui::pos2(ax, cy - 3.0), egui::pos2(ax + 5.0, cy + 3.0)], egui::Stroke::new(1.5, subtext()));
    p.line_segment([egui::pos2(ax + 10.0, cy - 3.0), egui::pos2(ax + 5.0, cy + 3.0)], egui::Stroke::new(1.5, subtext()));
}


/// Блок вкладки: Labelframe с заголовком на рамке и формой внутри.
fn section(ui: &mut Ui, area: Rect, vb: f32, title: &str, rows: Vec<Row>, wide: bool) {
    section_at(ui, area, vb, area.min.y, title, rows, wide);
}

fn section_at(ui: &mut Ui, area: Rect, vb: f32, top: f32, title: &str, rows: Vec<Row>, wide: bool) {
    let px = |v: f32| v * SC;
    if top > vb - px(24.0) {
        return;
    }
    let lf = Rect::from_min_max(
        egui::pos2(area.min.x + px(2.0), top),
        egui::pos2(area.max.x - px(2.0), top + px(56.92 + 76.15 * rows.len() as f32 + 24.0)),
    );
    let lf_view = Rect::from_min_max(lf.min, egui::pos2(lf.max.x, lf.max.y.min(vb - 1.0)));
    ui.painter().rect_stroke(lf_view, 2.0, egui::Stroke::new(1.0, c(0x4A, 0x5A, 0x6C)), egui::StrokeKind::Inside);
    let tp = egui::pos2(lf.left() + px(12.0), lf.top());
    ui.painter().rect_filled(Rect::from_min_size(tp - vec2(2.0, px(8.0)), vec2(px(96.0), px(16.0))), 0.0, app_bg());
    label(ui, tp, title, 10.0, text(), Align2::LEFT_TOP);
    form_tab(ui, Rect::from_min_size(lf.min, lf.size()), vb, &rows, wide);
}

fn form_tab(ui: &mut Ui, area: Rect, vb: f32, rows: &[Row], wide: bool) {
    let px = |v: f32| v * SC;
    let cx = if wide { 281.54 } else { 223.08 };
    let hx = if wide { 501.54 } else { 443.08 };
    for (i, r) in rows.iter().enumerate() {
        let y = 56.92 + 76.15 * i as f32;
        let yy = area.min.y + px(y);
        if yy > vb - px(40.0) {
            continue;
        }
        label_wrap(
            ui,
            egui::pos2(area.min.x + px(13.08), yy),
            r.label,
            10.5,
            text(),
            px(cx - 17.0),
        );
        let cr = Rect::from_min_size(egui::pos2(area.min.x + px(cx), area.min.y + px(y - 6.15)), vec2(px(210.0), px(38.46)));
        if r.check {
            let c = Rect::from_min_size(egui::pos2(cr.left(), area.min.y + px(y)), vec2(px(16.0), px(16.0)));
            checkbox(ui, c, r.checked, "", 10.0);
        } else if r.combo {
            let mut tmp = r.value.to_string();
            combo(ui, cr, &mut tmp);
        } else {
            entry_show(ui, cr, r.value, 11.0);
        }
        let hint_w = (area.right() - px(13.0)) - (area.min.x + px(hx));
        label_wrap(ui, egui::pos2(area.min.x + px(hx), area.min.y + px(y - 15.38)), r.hint, 9.5, subtext(), hint_w);
    }
}
