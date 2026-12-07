//! Окно «Настройки» — живые виджеты egui, адаптивная вёрстка на 100% окна.
//! Никаких абсолютных координат из JSON: только ui.* и нативный ScrollArea.
use super::theme::*;
use eframe::egui;
use eframe::egui::{vec2, Button, Checkbox, ComboBox, RichText, ScrollArea, TextEdit, Ui};

pub struct SettingsState {
    pub port_scale: String,
    pub port_furnace: String,
    pub test_mode: bool,
    pub tab: usize,
    pub saved: bool,
    pub save_failed: bool,
    pub msg: String,
    /// (имя порта, описание) — из SetupAPI/реестра.
    pub ports: Vec<(String, String)>,
    pub auto_detect: bool,
    pub autosave: bool,
    pub busy: bool,
    pub values: std::collections::HashMap<String, String>,
    /// Задания для фоновых потоков (I/O запрещён в UI-потоке).
    pub jobs: Vec<Job>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Ports,
    Scan,
    CheckScale,
    CheckFurnace,
    OpenAdam,
    Save,
}

/// Кегль виджетов относительно базового (совпадает по плотности с painter-текстом).
fn fs(base: f32) -> f32 {
    tf(base)
}

const TABS: [&str; 5] = ["Устройства", "Весы", "Печь", "Приложение", "Интерфейс"];

/// Диагностика для тестов: смещение скролла текущего кадра (f32 bits).
pub static SCROLL_OFFSET_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Диагностика для тестов: rect последнего ComboBox.
pub static COMBO_RECT: std::sync::Mutex<Option<[f32; 4]>> = std::sync::Mutex::new(None);

fn store_combo_rect(r: egui::Rect) {
    if let Ok(mut g) = COMBO_RECT.lock() {
        *g = Some([r.min.x, r.min.y, r.width(), r.height()]);
    }
}

struct Row {
    key: &'static str,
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
        Row { key: "scale.enabled", label: "Использовать весы", hint: "Включает опрос лабораторных весов. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { key: "scale.baudrate", label: "Скорость связи", hint: "Для ускоренного режима обычно 9600 бод, если весы настроены так же. По умолчанию: 9600", value: "9600", checked: false, combo: false, check: false, values: &[] },
        Row { key: "scale.timeout", label: "Таймаут, сек", hint: "Сколько ждать строку от весов перед повтором. По умолчанию: 1.0", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "scale.mode", label: "Режим чтения", hint: "Для P2 Con лучше continuous. auto оставляет резервный опрос, если поток пропадёт. По умолчанию: continuous", value: "continuous", checked: false, combo: true, check: false, values: &["auto", "continuous", "poll"] },
        Row { key: "scale.request_command", label: "Команда опроса", hint: "Обычно P\\r\\n. Тара и ноль задаются отдельными кнопками. По умолчанию: P\r\n", value: "P\\r\\n", checked: false, combo: false, check: false, values: &[] },
        Row { key: "scale.p1_polling_enabled", label: "Режим P1 Prt", hint: "Принудительно читать весы по команде P в режиме P1 Prt. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { key: "scale.p1_poll_interval_sec", label: "Тайминг опроса P1, сек", hint: "Интервал между командными опросами в P1 Prt. По умолчанию быстрый. По умолчанию: 0.1", value: "0.1", checked: false, combo: false, check: false, values: &[] },
    ]
}

fn rows_furnace() -> Vec<Row> {
    vec![
        Row { key: "furnace.enabled", label: "Использовать печь", hint: "Включает чтение температуры по Modbus RTU. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { key: "furnace.driver", label: "Драйвер печи", hint: "Выберите профиль dk518 или ручной Modbus-режим для другого контроллера. По умолчанию: dk518", value: "dk518", checked: false, combo: true, check: false, values: &["dk518", "modbus"] },
        Row { key: "furnace.baudrate", label: "Скорость связи", hint: "Обычно 9600 бод для USB-RS485 адаптера. По умолчанию: 9600", value: "9600", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.bytesize", label: "Биты данных", hint: "Для подтверждённого профиля DK518 используется 7 бит данных. По умолчанию: 7", value: "7", checked: false, combo: true, check: false, values: &["7", "8"] },
        Row { key: "furnace.parity", label: "Чётность", hint: "Для подтверждённого профиля DK518 используется E. По умолчанию: E", value: "E", checked: false, combo: true, check: false, values: &["N", "E", "O"] },
        Row { key: "furnace.stopbits", label: "Стоп-биты", hint: "Обычно 1. По умолчанию: 1", value: "1", checked: false, combo: true, check: false, values: &["1", "1.5", "2"] },
        Row { key: "furnace.timeout", label: "Таймаут, сек", hint: "Сколько ждать ответ по Modbus RTU. По умолчанию: 1.0", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.slave_id", label: "Адрес устройства", hint: "Modbus slave ID контроллера. По умолчанию: 1", value: "1", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.access_mode", label: "Режим доступа", hint: "read_only для пассивного слушателя и безопасного режима. active_modbus для активного опроса универсального Modbus-устройства. По умолчанию: read_only", value: "read_only", checked: false, combo: true, check: false, values: &["read_only", "active_modbus"] },
        Row { key: "furnace.register_pv", label: "Регистр температуры камеры", hint: "Подтверждённый адрес для температуры внутри камеры: 90 / 0x005A. По умолчанию: 90", value: "90", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.register_sv", label: "Регистр температуры термопары", hint: "Подтверждённый адрес для термопары: 91 / 0x005B. По умолчанию: 91", value: "91", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.register_mode_pv", label: "Функция PV", hint: "Как читать регистр температуры камеры: 3 = holding, 4 = input. По умолчанию: 4", value: "4", checked: false, combo: true, check: false, values: &["3", "4"] },
        Row { key: "furnace.register_mode_sv", label: "Функция SV", hint: "Как читать регистр термопары: 3 = holding, 4 = input. По умолчанию: 4", value: "4", checked: false, combo: true, check: false, values: &["3", "4"] },
        Row { key: "furnace.scale_factor", label: "Масштаб температуры", hint: "Например 0.1, если 253 означает 25.3 °C. По умолчанию: 0.1", value: "0.1", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.input_type_code", label: "Код входа датчика", hint: "С панели MCGS сейчас считан код 0. По умолчанию: 0", value: "0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.input_type_name", label: "Тип датчика", hint: "С панели MCGS сейчас считан тип K. По умолчанию: K", value: "K", checked: false, combo: true, check: false, values: &["K", "S", "R", "T", "E", "J", "B", "N", "WRe3-25", "WRe5-26", "Cu50", "Pt100"] },
        Row { key: "furnace.high_limit", label: "Верхний предел", hint: "С панели MCGS: HIAL = 1200. По умолчанию: 1200.0", value: "1200.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.high_alarm", label: "Верхняя тревога", hint: "С панели MCGS: DHAL = 999.9. По умолчанию: 999.9", value: "999.9", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.low_alarm", label: "Нижняя тревога", hint: "С панели MCGS: DLAL = 999.9. По умолчанию: 999.9", value: "999.9", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.pid_p", label: "PID: P", hint: "С панели MCGS: P = 10. По умолчанию: 10.0", value: "10.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.pid_t", label: "PID: T", hint: "С панели MCGS: T = 8. По умолчанию: 8.0", value: "8.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.ctrl_mode", label: "Режим CTRL", hint: "С панели MCGS: CTRL = 3. По умолчанию: 3", value: "3", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.output_high_limit", label: "Предел выхода OPH", hint: "С панели MCGS: OPH = 100. По умолчанию: 100.0", value: "100.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.display_decimals", label: "Разрядность DL", hint: "С панели MCGS: DL = 2. По умолчанию: 2", value: "2", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.sensor_correction", label: "Коррекция SC", hint: "С панели MCGS: SC = 0. По умолчанию: 0.0", value: "0.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.opt_code", label: "Код OPT", hint: "С панели MCGS: OPT = 8. По умолчанию: 8", value: "8", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.run_code", label: "Код RUN", hint: "С панели MCGS: RUN = 27. По умолчанию: 27", value: "27", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.alarm_output_code", label: "Код ALOP", hint: "С панели MCGS: ALOP = 3333. По умолчанию: 3333", value: "3333", checked: false, combo: false, check: false, values: &[] },
        Row { key: "furnace.m5_value", label: "Параметр M5", hint: "С панели MCGS: M5 = 420. По умолчанию: 420.0", value: "420.0", checked: false, combo: false, check: false, values: &[] },
    ]
}

fn rows_app() -> Vec<Row> {
    vec![
        Row { key: "app.poll_interval_sec", label: "Интервал опроса, сек", hint: "Как часто обновлять измерения и график. По умолчанию: 1.0", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "app.max_points_on_plot", label: "Точек на графике", hint: "Сколько последних точек держать на экране. По умолчанию: 500", value: "500", checked: false, combo: false, check: false, values: &[] },
        Row { key: "app.auto_detect_ports", label: "Автопоиск COM-портов", hint: "При запуске программа пытается найти и назначить печь и весы по именам COM-устройств. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { key: "app.test_mode", label: "Тестовый режим", hint: "Генерирует данные без реального оборудования. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { key: "app.test_mode_scope", label: "Что эмулировать", hint: "Можно эмулировать только весы, только печь или оба устройства сразу. По умолчанию: Весы и печь", value: "Весы и печь", checked: false, combo: true, check: false, values: &["Весы и печь", "Только весы", "Только печь"] },
    ]
}

fn rows_log() -> Vec<Row> {
    vec![
        Row { key: "app.filter_anti_spam_enabled", label: "Анти-спам фильтр", hint: "Удаляет одинаковые значения в течение заданного времени. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { key: "app.filter_anti_spam_window_sec", label: "Окно анти-спама, сек", hint: "Время в секундах, в течение которого одинаковые значения игнорируются. По умолчанию: 0.5", value: "0.5", checked: false, combo: false, check: false, values: &[] },
        Row { key: "app.filter_anti_glitch_enabled", label: "Анти-глюк фильтр", hint: "Игнорирует резкие скачки значений (глюки датчиков). По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { key: "app.filter_anti_glitch_threshold", label: "Порог глюка", hint: "Разница значений, при которой считается глюком (например, 10 для массы или температуры). По умолчанию: 10.0", value: "10.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "app.filter_step_enabled", label: "Фильтр по шагу", hint: "Записывает данные с заданным минимальным интервалом. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
        Row { key: "app.filter_step_interval_sec", label: "Шаг записи, сек", hint: "Минимальный интервал между записями в секундах. По умолчанию: 5.0", value: "5.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "app.dtg_show_loading_dialog", label: "Окно загрузки DTG", hint: "Показывать модальное окно прогресса при переходе в DTG на больших данных. По умолчанию: True", value: "true", checked: true, combo: false, check: true, values: &[] },
    ]
}

fn rows_iface() -> Vec<Row> {
    vec![
        Row { key: "app.theme", label: "Тема оформления", hint: "Оформление окна программы. По умолчанию: dark", value: "dark", checked: false, combo: true, check: false, values: &["dark", "light"] },
        Row { key: "app.time_format", label: "Формат времени", hint: "Отображение времени: текущее или от начала измерений. По умолчанию: absolute", value: "absolute", checked: false, combo: true, check: false, values: &["absolute", "relative"] },
        Row { key: "app.start_maximized", label: "Старт развернутым", hint: "Рекомендуется включить для лабораторного ПК. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { key: "app.fullscreen", label: "Полный экран", hint: "Если включено, окно откроется на весь экран. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { key: "app.csv_path", label: "Файл CSV", hint: "Основной файл накопления измерений. По умолчанию: data/measurements.csv", value: "data/measurements.csv", checked: false, combo: false, check: false, values: &[] },
        Row { key: "app.log_path", label: "Файл журнала", hint: "Файл служебного журнала программы. По умолчанию: logs/app.log", value: "logs/app.log", checked: false, combo: false, check: false, values: &[] },
        Row { key: "app.session_save_format", label: "Формат сессии", hint: "Формат файлов сессии: v2 — новый оптимизированный, v1 — старый совместимый. По умолчанию: v2", value: "v2", checked: false, combo: true, check: false, values: &["v2", "v1"] },
        Row { key: "app.enable_file_logging", label: "Включить автологирование", hint: "Записывать служебный журнал в файл на диске. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
        Row { key: "app.log_device_raw_data", label: "Логировать сырые данные устройств", hint: "Записывать в журнал сырые данные от весов и Modbus-трафик печи для отладки. По умолчанию: False", value: "false", checked: false, combo: false, check: true, values: &[] },
    ]
}

fn rows_font() -> Vec<Row> {
    vec![
        Row { key: "app.font_scale", label: "Масштаб интерфейса", hint: "", value: "1.0", checked: false, combo: false, check: false, values: &[] },
        Row { key: "", label: "Этот блок дублирует управление размером шрифта из главного окна. Изменение применяется ко всей программе.", hint: "", value: "false", checked: false, combo: false, check: false, values: &[] },
    ]
}

pub fn default_values() -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for rows in [
        rows_scale(),
        rows_furnace(),
        rows_app(),
        rows_log(),
        rows_iface(),
        rows_font(),
    ] {
        for r in rows {
            if !r.key.is_empty() {
                out.insert(r.key.to_string(), r.value.to_string());
            }
        }
    }
    out
}

/// Текущие значения из config.yaml: для каждого ключа берёт значение конфига,
/// иначе — дефолт схемы.
pub fn load_values(config_path: &std::path::Path) -> std::collections::HashMap<String, String> {
    let mut out = default_values();
    let text = match std::fs::read_to_string(config_path) {
        Ok(t) => t,
        Err(_) => return out,
    };
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if !line.starts_with(' ') && trimmed.ends_with(':') {
            section = trimmed.trim_end_matches(':').to_string();
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let k = k.trim();
            let v = v.trim().trim_matches('"').trim_matches('\'');
            if k.is_empty() || section.is_empty() {
                continue;
            }
            let key = format!("{}.{}", section, k);
            if out.contains_key(&key) {
                let v = match v {
                    "True" => "true".to_string(),
                    "False" => "false".to_string(),
                    other => other.to_string(),
                };
                out.insert(key, v);
            }
        }
    }
    out
}

const DEVICES: [(&str, &str); 2] = [
    ("Для весов обычно выбирается USB-Serial адаптер без признака RS-485. Часто это CH340, WCH, USB-SERIAL, USB Serial или UART. Если весы настроены на текстовый режим, порт должен отдавать строки массы.", "COM20"),
    ("Для печи выбирайте USB-RS485 адаптер или порт, где идет Modbus/RS-485 трафик печи. В названии часто есть RS-485, RS485, 485, converter или adapter.", "COM11"),
];

const INSTRUCTION: &str = "Быстрая настройка весов Adam для живого графика:\n1. Во время самотестирования нажмите [Mode].\n2. Дойдите до меню F3 SEr.\n3. Выберите интерфейс S USB.\n4. Выберите режим P2 Con для непрерывной передачи.\n5. Установите скорость b 9600.\n6. Установите формат 8n1.\n7. Установите формат For2.\n8. Вернитесь в режим взвешивания кнопкой [Print].\n9. В программе используйте continuous. Если поток нестабилен, включите P1 Prt и опрос командой P.";

/// Кандидаты расположения config: рядом с exe, в подпапке config, .yaml/.yml.
fn config_candidates() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut dir = std::env::current_exe().unwrap_or_default();
    dir.pop();
    let mut base = dir.clone();
    base.push("config");
    for name in ["config.yaml", "config.yml"] {
        let mut a = dir.clone();
        a.push(name);
        out.push(a);
        let mut b = base.clone();
        b.push(name);
        out.push(b);
    }
    let mut cwd = std::env::current_dir().unwrap_or_default();
    for name in ["config.yaml", "config/config.yaml", "config.yml", "config/config.yml"] {
        cwd.push(name);
        out.push(cwd.clone());
        cwd.pop();
        if name.contains('/') {
            cwd.pop();
        }
    }
    out
}

/// Путь существующего config: первый найденный кандидат, иначе основной вариант рядом с exe.
pub fn config_file_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("FUSION_CONFIG") {
        return std::path::PathBuf::from(p);
    }
    let cands = config_candidates();
    for c in &cands {
        if c.exists() {
            return c.clone();
        }
    }
    let mut p = std::env::current_exe().unwrap_or_default();
    p.pop();
    p.push("config");
    p.push("config.yaml");
    p
}

/// Запись значений в config.yaml. Вызывать только из фонового потока.
/// Новый config.yaml из значений полей: ключи вида «секция.поле» складываются в секции.
fn render_yaml(
    values: &std::collections::HashMap<String, String>,
    scale_port: &str,
    furnace_port: &str,
    test_mode: bool,
) -> String {
    let mut keys: Vec<&String> = values.keys().collect();
    keys.sort();
    let mut out = String::new();
    let mut cur = String::new();
    for k in keys {
        let (sec, field) = k.split_once('.').unwrap_or(("app", k.as_str()));
        if sec != cur {
            if !cur.is_empty() {
                out.push('\n');
            }
            out.push_str(sec);
            out.push_str(":\n");
            cur = sec.to_string();
        }
        let v: String = match k.as_str() {
            "scale.port" if !scale_port.is_empty() => scale_port.to_string(),
            "furnace.port" if !furnace_port.is_empty() => furnace_port.to_string(),
            "app.test_mode" => test_mode.to_string(),
            _ => values[k].clone(),
        };
        if v.contains(':') || v.contains('#') || v.contains(' ') || v.is_empty() {
            out.push_str(&format!("  {}: \"{}\"\n", field, v.replace('"', "\\\"")));
        } else {
            out.push_str(&format!("  {}: {}\n", field, v));
        }
    }
    out
}

pub fn save_values(
    scale_port: &str,
    furnace_port: &str,
    test_mode: bool,
    values: &std::collections::HashMap<String, String>,
) -> bool {
    let path_buf = config_file_path();
    let path = path_buf.to_string_lossy().to_string();
    // Файла рядом с программой может не быть вовсе: тогда создаём его из значений полей.
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut section = String::new();
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if !line.starts_with(' ') && trimmed.ends_with(':') {
            section = trimmed.trim_end_matches(':').to_string();
        }
        let mut new_line = line.to_string();
        let key = if trimmed.contains(':') && !section.is_empty() {
            let k = trimmed.split(':').next().unwrap_or("").trim();
            if k.is_empty() || k.contains(' ') {
                String::new()
            } else {
                format!("{}.{}", section, k)
            }
        } else {
            String::new()
        };
        if section == "scale" && trimmed.starts_with("port:") && !scale_port.is_empty() {
            new_line = format!("  port: {}", scale_port);
        } else if section == "furnace" && trimmed.starts_with("port:") && !furnace_port.is_empty() {
            new_line = format!("  port: {}", furnace_port);
        } else if section == "app" && trimmed.starts_with("test_mode:") {
            new_line = format!("  test_mode: {}", test_mode);
        } else if let Some(v) = values.get(&key) {
            let k = trimmed.split(':').next().unwrap_or("").trim();
            let indent = &line[..line.len() - trimmed.len()];
            new_line = format!("{}{}: {}", indent, k, v);
        }
        out.push(new_line);
    }
    let body = if text.is_empty() {
        render_yaml(values, scale_port, furnace_port, test_mode)
    } else {
        out.join("\n") + "\n"
    };
    if let Some(parent) = path_buf.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, body).is_ok()
}

/// Автопоиск: перебирает порты и ищет весы и печь. Только фоновый поток.
pub fn scan_devices(ports: &[(String, String)]) -> (String, String, String) {
    let mut found_scale = String::new();
    let mut found_furnace = String::new();
    for (name, _) in ports {
        if found_scale.is_empty() {
            let cfg = devices_rs::ScaleConfig { port: name.clone(), timeout: 0.4, ..Default::default() };
            let mut r = devices_rs::ScaleReader::new(cfg, false);
            if r.connect() && r.read_mass().is_some() {
                found_scale = name.clone();
            }
            r.close();
        }
        if found_furnace.is_empty() {
            let cfg = devices_rs::FurnaceConfig { port: name.clone(), timeout: 0.4, ..Default::default() };
            let mut r = devices_rs::FurnaceReader::new(cfg, false);
            if r.connect() {
                let (pv, sv) = r.read_temperatures();
                if pv.is_some() || sv.is_some() {
                    found_furnace = name.clone();
                }
            }
            r.close();
        }
    }
    let msg = if found_scale.is_empty() && found_furnace.is_empty() {
        "Автопоиск: приборы не отвечают. Проверьте кабели и питание.".to_string()
    } else {
        format!(
            "Автопоиск: весы = {}, печь = {}",
            if found_scale.is_empty() { "не найдены" } else { &found_scale },
            if found_furnace.is_empty() { "не найдена" } else { &found_furnace }
        )
    };
    (found_scale, found_furnace, msg)
}

/// Проверка весов на выбранном порту. Только фоновый поток.
pub fn check_scale(port: &str) -> String {
    let port = port.trim();
    if port.is_empty() {
        return "Укажите порт весов".to_string();
    }
    let cfg = devices_rs::ScaleConfig { port: port.to_string(), timeout: 1.0, ..Default::default() };
    let mut r = devices_rs::ScaleReader::new(cfg, false);
    if !r.connect() {
        let err = r.last_error.clone();
        r.close();
        return format!("Весы: порт {port} не открылся. {err}");
    }
    let mut mass = None;
    for _ in 0..20 {
        if let Some(m) = r.read_mass() {
            mass = Some(m);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    r.close();
    match mass {
        Some(m) => format!("Весы {port}: масса {m:.3} г"),
        None => format!("Весы {port}: порт открыт, но данные не пришли"),
    }
}

/// Проверка печи на выбранном порту. Только фоновый поток.
pub fn check_furnace(port: &str) -> String {
    let port = port.trim();
    if port.is_empty() {
        return "Укажите порт печи".to_string();
    }
    let cfg = devices_rs::FurnaceConfig { port: port.to_string(), timeout: 1.0, ..Default::default() };
    let mut r = devices_rs::FurnaceReader::new(cfg, false);
    if !r.connect() {
        r.close();
        return format!("Печь: порт {port} не открылся");
    }
    let (pv, sv) = r.read_temperatures();
    r.close();
    match (pv, sv) {
        (None, None) => format!("Печь {port}: порт открыт, ответа Modbus нет"),
        _ => format!(
            "Печь {port}: PV = {}, SV = {}",
            pv.map(|v| format!("{v:.1}")).unwrap_or_else(|| "--".into()),
            sv.map(|v| format!("{v:.1}")).unwrap_or_else(|| "--".into())
        ),
    }
}

pub fn open_adam() -> String {
    let url = "https://adamequipment.co.uk/support/software-downloads.html";
    let ok = std::process::Command::new("cmd")
        .args(["/c", "start", "", url])
        .spawn()
        .is_ok();
    if ok {
        "Открываю страницу драйвера Adam в браузере".to_string()
    } else {
        format!("Не удалось открыть браузер: {url}")
    }
}

// ---------------------------- отрисовка ----------------------------

fn gear_icon(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let center = rect.center();
    let r = size * 0.42;
    let p = ui.painter();
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment(
            [center + d * (r * 0.55), center + d * r],
            egui::Stroke::new(r * 0.42, text()),
        );
    }
    p.circle_stroke(center, r * 0.62, egui::Stroke::new(r * 0.34, text()));
    p.circle_filled(center, r * 0.2, text());
}

fn mutate(st: &mut SettingsState, key: &str, val: String) {
    st.values.insert(key.to_string(), val);
    if st.autosave && !st.jobs.contains(&Job::Save) {
        st.jobs.push(Job::Save);
    }
}

fn reset_defaults(st: &mut SettingsState) {
    st.port_scale.clear();
    st.port_furnace.clear();
    st.test_mode = false;
    st.autosave = false;
    st.auto_detect = true;
    st.values = default_values();
    st.saved = false;
    st.save_failed = false;
    if !st.jobs.contains(&Job::Save) {
        st.jobs.push(Job::Save);
    }
}

/// Ширины колонок как в оригинале: лейбл ~18%, контрол ~46%, пояснение — остаток.
fn dark_checkbox(ui: &mut Ui, on: &mut bool, text: Option<&str>) -> egui::Response {
    ui.scope(|ui| {
        let v = &mut ui.style_mut().visuals.widgets;
        v.inactive.bg_fill = header_bg();
        v.inactive.bg_stroke = egui::Stroke::new(1.0, widget_line());
        v.hovered.bg_fill = hover_fill();
        v.active.bg_fill = press_fill();
        match text {
            Some(t) => ui.add(Checkbox::new(on, RichText::new(t).size(fs(15.0)))),
            None => ui.add(Checkbox::without_text(on)),
        }
    })
    .inner
}

fn cols3(inner_w: f32) -> (f32, f32, f32) {
    let label_w = (inner_w * 0.14).clamp(120.0, 300.0);
    let ctrl_w = (inner_w * 0.46).clamp(240.0, 880.0);
    let hint_w = (inner_w - label_w - ctrl_w - 28.0).max(140.0);
    (label_w, ctrl_w, hint_w)
}

fn cell_label(ui: &mut Ui, text: &str, w: f32, h: f32, size: f32, col: egui::Color32) {
    ui.allocate_ui_with_layout(
        vec2(w, h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(vec2(w, h));
            ui.add(egui::Label::new(RichText::new(text).size(fs(size)).color(col)).wrap());
        },
    );
}

fn hint_cell(ui: &mut Ui, text: &str, w: f32) {
    ui.allocate_ui_with_layout(vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_min_width(w);
        ui.add(egui::Label::new(RichText::new(text).size(fs(13.5)).color(subtext())).wrap());
    });
}

fn row_widget(ui: &mut Ui, r: &Row, c3: (f32, f32, f32), st: &mut SettingsState) {
    let (label_w, ctrl_w, hint_w) = c3;
    let mut val = st
        .values
        .get(r.key)
        .cloned()
        .unwrap_or_else(|| r.value.to_string());
    let mut changed = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        cell_label(ui, r.label, label_w, 34.0, 15.0, text());
        if r.check {
            let mut on = val == "true";
            let (crect, _) = ui.allocate_exact_size(vec2(ctrl_w, 34.0), egui::Sense::hover());
            let box_rect = egui::Rect::from_min_size(
                crect.left_top() + vec2(0.0, 6.0),
                vec2(22.0, 22.0),
            );
            let resp = ui.scope(|ui| {
                let v = &mut ui.style_mut().visuals.widgets;
                v.inactive.bg_fill = header_bg();
                v.inactive.bg_stroke = egui::Stroke::new(1.0, widget_line());
                v.hovered.bg_fill = hover_fill();
                v.active.bg_fill = press_fill();
                ui.put(box_rect, Checkbox::without_text(&mut on))
            });
            if pointing(resp.inner).changed() {
                val = on.to_string();
                changed = true;
            }
        } else if r.combo {
            let cur = val.clone();
            let cell = ui.allocate_ui_with_layout(
                vec2(ctrl_w, 34.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_size(vec2(ctrl_w, 34.0));
                    ComboBox::from_id_salt(("set_combo", r.key))
                .width(ctrl_w - 12.0)
                .selected_text(RichText::new(cur.clone()).size(fs(15.0)))
                .show_ui(ui, |ui| {
                    for opt in r.values {
                        if ui
                            .selectable_label(cur == *opt, RichText::new(*opt).size(fs(15.0)))
                            .clicked()
                        {
                            val = (*opt).to_string();
                            changed = true;
                        }
                    }
                })
                .response
                },
            )
            .inner;
            store_combo_rect(cell.rect);
            pointing(cell);
        } else {
            let resp = ui.allocate_ui_with_layout(
                vec2(ctrl_w, 34.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_size(vec2(ctrl_w, 34.0));
                    ui.add_sized(
                        vec2(ctrl_w - 4.0, 32.0),
                        TextEdit::singleline(&mut val)
                            .font(egui::FontId::proportional(fs(15.0)))
                            .margin(egui::Margin::symmetric(9, 6)),
                    )
                },
            )
            .inner;
            if resp.changed() {
                changed = true;
            }
        }
        if !r.hint.is_empty() {
            hint_cell(ui, r.hint, hint_w);
        }
    });
    ui.add_space(20.0);
    if changed {
        mutate(st, r.key, val);
    }
}

fn section_block(ui: &mut Ui, title: &str, rows: &[Row], note_bottom: &str, st: &mut SettingsState) {
    ui.label(RichText::new(title).size(fs(17.0)).strong());
    ui.add_space(4.0);
    frame_section().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let c3 = cols3(ui.available_width());
        for r in rows {
            row_widget(ui, r, c3, st);
        }
        if !note_bottom.is_empty() {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(RichText::new(note_bottom).size(fs(13.0)).color(warning())).wrap(),
            );
        }
    });
    ui.add_space(12.0);
}

fn port_combo(
    ui: &mut Ui,
    id: &str,
    val: &mut String,
    ports: &[(String, String)],
    ctrl_w: f32,
) -> bool {
    let mut changed = false;
    let current = if val.is_empty() {
        "Выберите порт".to_string()
    } else {
        ports
            .iter()
            .find(|(n, _)| n == val)
            .map(|(n, d)| {
                if d.is_empty() {
                    n.clone()
                } else {
                    format!("{n} — {d}")
                }
            })
            .unwrap_or_else(|| val.clone())
    };
    let combo_resp = ComboBox::from_id_salt(("port_combo", id))
        .width(ctrl_w - 8.0)
        .selected_text(RichText::new(current).size(fs(15.0)))
        .show_ui(ui, |ui| {
            for (name, desc) in ports {
                let text = if desc.is_empty() {
                    name.clone()
                } else {
                    format!("{name} — {desc}")
                };
                if ui
                    .selectable_label(*val == *name, RichText::new(text).size(fs(15.0)))
                    .clicked()
                {
                    *val = name.clone();
                    changed = true;
                }
            }
            ui.separator();
            if ui
                .selectable_label(val.is_empty(), RichText::new("(не задан)").size(fs(14.0)))
                .clicked()
            {
                val.clear();
                changed = true;
            }
        })
        .response;
    store_combo_rect(combo_resp.rect);
    pointing(combo_resp);
    changed
}

fn port_row(
    ui: &mut Ui,
    title: &str,
    value: &mut String,
    ports: &[(String, String)],
    hint: &str,
    c3: (f32, f32, f32),
) -> bool {
    let (label_w, ctrl_w, hint_w) = c3;
    let mut changed = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        cell_label(ui, title, label_w, 34.0, 15.0, text());
        let cell = ui.allocate_ui_with_layout(
            vec2(ctrl_w, 34.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(vec2(ctrl_w, 34.0));
                port_combo(ui, title, value, ports, ctrl_w)
            },
        );
        changed = cell.inner;
        hint_cell(ui, hint, hint_w);
    });
    ui.add_space(20.0);
    changed
}

fn devices_tab(ui: &mut Ui, st: &mut SettingsState) {
    // Одна сплошная карточка, как в оригинале: без дробления на подсекции.
    ui.label(RichText::new("Устройства").size(fs(17.0)).strong());
    ui.add_space(4.0);
    frame_section().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let c3 = cols3(ui.available_width());

        if port_row(
            ui,
            "Порт весов",
            &mut st.port_scale,
            &st.ports,
            DEVICES[0].0,
            c3,
        ) {
            if st.autosave && !st.jobs.contains(&Job::Save) {
                st.jobs.push(Job::Save);
            }
        }
        if port_row(
            ui,
            "Порт печи",
            &mut st.port_furnace,
            &st.ports,
            DEVICES[1].0,
            c3,
        ) {
            if st.autosave && !st.jobs.contains(&Job::Save) {
                st.jobs.push(Job::Save);
            }
        }

        let ad_on = st
            .values
            .get("app.auto_detect_ports")
            .map(|v| v == "true")
            .unwrap_or(st.auto_detect);
        let mut ad = ad_on;
        if pointing(dark_checkbox(ui, &mut ad, Some("Автопоиск COM-портов при запуске"))).changed()
        {
            st.auto_detect = ad;
            mutate(st, "app.auto_detect_ports", ad.to_string());
        }
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Автопоиск подбирает COM-порты отдельно для весов и печи и сразу показывает, что назначено, а что не найдено.",
                )
                .size(fs(13.0))
                .color(subtext()),
            )
            .wrap(),
        );

        ui.add_space(12.0);
        let bw = (ui.available_width() - 3.0 * 10.0) / 4.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (i, name) in ["Обновить порты", "Автопоиск", "Проверить весы", "Проверить печь"]
                .iter()
                .enumerate()
            {
                let btn = soft_button(*name);
                if pointing(ui.add_sized([bw.max(60.0), 44.0], btn)).clicked() {
                    st.jobs.push(match i {
                        0 => Job::Ports,
                        1 => Job::Scan,
                        2 => Job::CheckScale,
                        _ => Job::CheckFurnace,
                    });
                }
            }
        });

        ui.add_space(10.0);
        let status = if st.busy {
            "Выполняется…".to_string()
        } else if !st.msg.is_empty() {
            st.msg.clone()
        } else if st.save_failed {
            "Ошибка записи config.yaml".to_string()
        } else if st.saved {
            "Сохранено в config.yaml".to_string()
        } else {
            "Проверка устройств ещё не выполнялась.".to_string()
        };
        let col = if status.contains("не открылся")
            || status.contains("Ошибка")
            || status.contains("не отвечают")
        {
            warning()
        } else if status.contains("Сохранено") || status.contains("масса") || status.contains("PV") {
            success()
        } else {
            subtext()
        };
        ui.add(egui::Label::new(RichText::new(status).size(fs(14.0)).color(col)).wrap());

        ui.add_space(12.0);
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Драйвер для Adam Highland HCB: HCB Highland USB Driver 64 Bit.\nСтраница загрузки: https://adamequipment.co.uk/support/software-downloads.html",
                )
                .size(fs(14.0))
                .color(subtext()),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        let label = "Открыть страницу драйвера Adam";
        let bw2 = btn_text_w(ui, label, 15.0) + 34.0;
        if pointing(ui.add_sized([bw2, 40.0], btn_text(label))).clicked() {
            st.jobs.push(Job::OpenAdam);
        }

        ui.add_space(14.0);
        for line in INSTRUCTION.lines() {
            let strong = line.ends_with(':');
            let mut rich = RichText::new(line).size(fs(14.0)).color(subtext());
            if strong {
                rich = RichText::new(line).size(fs(15.0)).color(text()).strong();
            }
            ui.add(egui::Label::new(rich).wrap());
        }
    });
    ui.add_space(12.0);
}

fn ui_factor() -> f32 {
    user_k()
}

/// Кнопки ±/Сброс меняют масштаб текста главного окна (дубль шапки), не геометрию.
fn set_ui_factor(_ui: &Ui, f: f32) {
    set_user_k(f);
}

/// Блок «Размер шрифта»: кнопки меняют реальный масштаб интерфейса программы.
fn font_scale_block(ui: &mut Ui) {
    ui.label(RichText::new("Размер шрифта").size(fs(17.0)).strong());
    ui.add_space(4.0);
    frame_section().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (label_w, ctrl_w, hint_w) = cols3(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            cell_label(ui, "Масштаб интерфейса", label_w, 36.0, 15.0, text());
            let (r1, _) = ui.allocate_exact_size(vec2(56.0, 36.0), egui::Sense::hover());
            if pointing(ui.put(r1, soft_button("-"))).clicked() {
                set_ui_factor(ui, ui_factor() * 0.9);
            }
            let rest = ctrl_w + hint_w - 10.0;
            let (r2, _) = ui.allocate_exact_size(vec2(rest, 36.0), egui::Sense::hover());
            let plus = egui::Rect::from_min_size(r2.left_top(), vec2(56.0, 36.0));
            if pointing(ui.put(plus, soft_button("+"))).clicked() {
                set_ui_factor(ui, ui_factor() * 1.1);
            }
            let reset_w = 170.0_f32.min(rest - 66.0).max(90.0);
            let reset = egui::Rect::from_min_size(
                egui::pos2(r2.right() - reset_w, r2.top()),
                vec2(reset_w, 36.0),
            );
            if pointing(ui.put(reset, soft_button("Сброс"))).clicked() {
                set_ui_factor(ui, 1.0);
            }
        });
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Этот блок дублирует управление размером шрифта из главного окна. Изменение применяется ко всей программе.",
                )
                .size(fs(13.5))
                .color(subtext()),
            )
            .wrap(),
        );
    });
    ui.add_space(12.0);
}

thread_local! {
    static TEXT_W_CACHE: std::cell::RefCell<std::collections::HashMap<(String, u32), f32>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn btn_text_w(ui: &Ui, s: &str, size: f32) -> f32 {
    let key = (s.to_owned(), size.to_bits());
    if let Some(v) = TEXT_W_CACHE.with(|c| c.borrow().get(&key).copied()) {
        return v;
    }
    let galley = ui
        .painter()
        .layout_no_wrap(s.to_string(), egui::FontId::proportional(fs(size)), text());
    let v = galley.size().x;
    TEXT_W_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() < 256 {
            c.insert(key, v);
        }
    });
    v
}

fn btn_text(s: &str) -> Button<'static> {
    Button::new(RichText::new(s.to_string()).size(fs(15.0)))
        .fill(soft_fill())
        .stroke(egui::Stroke::new(1.0, section_border()))
        .corner_radius(egui::CornerRadius::same(4))
}

/// Главная отрисовка окна. Возвращает true, если нажата «Выход».
pub fn draw(ui: &mut Ui, st: &mut SettingsState) -> bool {
    let mut close = false;
    let full = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full, 0.0, app_bg());
    ui.set_width(ui.available_width());

    // ---------- шапка ----------
    frame_card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            gear_icon(ui, 22.0);
            ui.add_space(4.0);
            let rich = RichText::new("Параметры подключения и оформления").size(fs(22.0));
            ui.add(egui::Label::new(rich).wrap());
        });
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Выберите порты, проверьте связь с приборами, настройте тестовый режим и оформление интерфейса.",
                )
                .size(fs(13.0))
                .color(subtext()),
            )
            .wrap(),
        );
    });
    ui.add_space(6.0);

    // ---------- баннер тестового режима ----------
    frame_banner().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let text = if st.test_mode {
            "Тестовый режим включён: весы и печь эмулируются, реальные приборы не опрашиваются."
        } else {
            "Тестовый режим выключен. Программа ожидает реальные весы и/или печь."
        };
        ui.add(egui::Label::new(RichText::new(text).size(fs(13.5)).color(amber())).wrap());
    });
    ui.add_space(8.0);

    // ---------- быстрые действия ----------
    ui.label(RichText::new("Быстрые действия").size(fs(15.0)).color(subtext()));
    ui.add_space(2.0);
    ui.columns(3, |cols| {
        let w = cols[0].available_width();
        if pointing(cols[0].add_sized([w, 48.0], soft_button("Сброс по умолчанию"))).clicked() {
            reset_defaults(st);
        }
        if st.autosave {
            let btn = Button::new(RichText::new("Сохранить").size(fs(15.0)).color(disabled_text()))
                .fill(accent_dim())
                .stroke(egui::Stroke::new(1.0, accent_dim_border()))
                .corner_radius(egui::CornerRadius::same(4));
            let _ = cols[1].add_sized([w, 48.0], btn);
        } else if pointing(cols[1].add_sized([w, 48.0], soft_button("Сохранить"))).clicked() {
            if !st.jobs.contains(&Job::Save) {
                st.jobs.push(Job::Save);
            }
        }
        if pointing(cols[2].add_sized([w, 48.0], soft_button("Выход"))).clicked() {
            close = true;
        }
    });

    // ---------- автосохранение ----------
    ui.add_space(6.0);
    ui.columns(3, |cols| {
        let mut au = st.autosave;
        if pointing(dark_checkbox(
            &mut cols[1],
            &mut au,
            Some("Автосохранение"),
        ))
        .changed()
        {
            st.autosave = au;
            st.saved = false;
            st.save_failed = false;
            if au {
                st.jobs.push(Job::Save);
            }
        }
        if st.autosave {
            let (rect, _) = cols[2].allocate_exact_size(vec2(cols[2].available_width(), 38.0), egui::Sense::hover());
            cols[2].painter().rect_filled(rect, 3.0, accent());
            cols[2].painter().text(
                rect.left_center() + vec2(10.0, 0.0),
                egui::Align2::LEFT_CENTER,
                "Автосохранение включено",
                egui::FontId::proportional(fs(13.0)),
                dark_on(),
            );
        }
    });
    ui.add_space(2.0);
    ui.add(
        egui::Label::new(
            RichText::new(
                "Корректные изменения применяются и записываются в config.yaml сразу после редактирования.",
            )
            .size(fs(12.0))
            .color(subtext()),
        )
        .wrap(),
    );
    ui.add_space(8.0);

    // ---------- вкладки: плоская лента ttk.Notebook вплотную к телу ----------
    let strip_w = ui.available_width();
    let tab_h = 40.0;
    let mut tab_w: Vec<f32> = TABS
        .iter()
        .map(|t| (btn_text_w(ui, t, 15.0) + 46.0).max(120.0))
        .collect();
    let total_w: f32 = tab_w.iter().sum();
    if total_w > strip_w {
        let k = strip_w / total_w;
        for w in tab_w.iter_mut() {
            *w *= k;
        }
    }
    let (band_rect, _) = ui.allocate_exact_size(vec2(strip_w, tab_h), egui::Sense::hover());
    ui.painter().rect_filled(band_rect, 0.0, card());
    {
        let mut strip_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(band_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        strip_ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        strip_ui.style_mut().spacing.button_padding = egui::vec2(12.0, 2.0);
        strip_ui.style_mut().spacing.interact_size.y = 0.0;
        {
            let v = &mut strip_ui.style_mut().visuals.widgets;
            v.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
            v.hovered.weak_bg_fill = hover_fill();
            v.active.weak_bg_fill = press_fill();
        }
        for (i, name) in TABS.iter().enumerate() {
            let on = st.tab == i;
            let mut btn = Button::new(
                RichText::new(*name)
                    .size(fs(15.0))
                    .color(if on { dark_on() } else { text() }),
            )
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::ZERO);
            if on {
                btn = btn.fill(accent());
            }
            if pointing(strip_ui.add_sized([tab_w[i], tab_h], btn)).clicked() {
                st.tab = i;
            }
        }
    }

    let body = egui::Rect::from_min_max(
        egui::pos2(ui.max_rect().left(), band_rect.bottom() - 1.0),
        egui::pos2(ui.max_rect().right(), ui.max_rect().bottom()),
    );
    ui.painter().rect_filled(body, 0.0, app_bg());
    ui.painter().rect_stroke(
        body,
        0.0,
        egui::Stroke::new(1.0, frame_line()),
        egui::StrokeKind::Inside,
    );
    let inner = body.shrink(3.0);
    {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(*ui.layout()),
        );
        child.set_width(inner.width());
        let scroll_out = ScrollArea::vertical()
            .id_salt("settings_tab_scroll")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .auto_shrink([false, false])
            .max_height(inner.height())
            .show(&mut child, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(10.0);
                match st.tab {
                    0 => devices_tab(ui, st),
                    1 => section_block(ui, "Весы", &rows_scale(), "", st),
                    2 => section_block(
                        ui,
                        "Печь",
                        &rows_furnace(),
                        "Режим печи только для чтения. Отправка команд в контроллер из программы отключена, чтобы не конфликтовать с MCGS и не рисковать управлением печью.",
                        st,
                    ),
                    3 => {
                        section_block(ui, "Приложение", &rows_app(), "", st);
                        section_block(ui, "Запись", &rows_log(), "", st);
                    }
                    _ => {
                        font_scale_block(ui);
                        section_block(ui, "Интерфейс и файлы", &rows_iface(), "", st);
                    }
                }
            });
        SCROLL_OFFSET_BITS.store(
            scroll_out.state.offset().y.to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    ui.allocate_rect(body, egui::Sense::hover());
    ui.spacing_mut().item_spacing.y = 10.0;

    close
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    fn state(tab: usize) -> SettingsState {
        SettingsState {
            port_scale: "COM6".to_string(),
            port_furnace: "COM20".to_string(),
            test_mode: false,
            tab,
            saved: false,
            save_failed: false,
            msg: String::new(),
            ports: vec![
                ("COM6".to_string(), "USB Serial Port".to_string()),
                ("COM20".to_string(), "Prolific USB-to-Serial Comm Port".to_string()),
            ],
            auto_detect: true,
            autosave: false,
            busy: false,
            values: default_values(),
            jobs: Vec::new(),
        }
    }

    fn frame(
        ctx: &egui::Context,
        st: &mut SettingsState,
        events: Vec<egui::Event>,
        size: egui::Vec2,
    ) -> bool {
        use std::sync::atomic::AtomicU64;
        static TICK: AtomicU64 = AtomicU64::new(0);
        let t = TICK.fetch_add(1, Ordering::Relaxed) as f64 / 60.0;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
        input.time = Some(t);
        input.predicted_dt = 1.0 / 60.0;
        input.events = events;
        let mut open = false;
        let mut out = ctx.run_ui(input, |ui| {
            draw(ui, st);
            open = ctx.any_popup_open();
        });
        out.textures_delta.clear();
        open
    }

    #[test]
    fn combo_opens_on_real_click() {
        let ctx = egui::Context::default();
        let mut st = state(1);
        frame(&ctx, &mut st, vec![], egui::vec2(1200.0, 700.0));
        let r = COMBO_RECT.lock().unwrap().expect("ComboBox не отрисован");
        let pos = egui::pos2(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
        let size = egui::vec2(1200.0, 700.0);
        let _ = frame(&ctx, &mut st, vec![egui::Event::PointerMoved(pos)], size);
        let _ = frame(
            &ctx,
            &mut st,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
            size,
        );
        let open = frame(
            &ctx,
            &mut st,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
            size,
        );
        assert!(open, "выпадающий список не открылся по клику");
    }

    #[test]
    fn scroll_moves_and_does_not_teleport_back() {
        let ctx = egui::Context::default();
        let mut st = state(2);
        let size = egui::vec2(1000.0, 600.0);
        let pos = egui::pos2(500.0, 450.0);
        let wheel = || {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Default::default(),
                },
            ]
        };
        // прогреваем: hover и раскладка
        for _ in 0..3 {
            let _ = frame(&ctx, &mut st, vec![egui::Event::PointerMoved(pos)], size);
        }
        let o1 = f32::from_bits(SCROLL_OFFSET_BITS.load(Ordering::Relaxed));
        for _ in 0..4 {
            let _ = frame(&ctx, &mut st, wheel(), size);
        }
        let o2 = f32::from_bits(SCROLL_OFFSET_BITS.load(Ordering::Relaxed));
        assert!(o2 > o1 + 5.0, "скролл не сдвинулся: {o1} -> {o2}");
        // без событий позиция должна остаться на месте (нет телепорта назад)
        for _ in 0..6 {
            let _ = frame(&ctx, &mut st, vec![], size);
        }
        for _ in 0..12 {
            let _ = frame(&ctx, &mut st, vec![], size);
        }
        let o4 = f32::from_bits(SCROLL_OFFSET_BITS.load(Ordering::Relaxed));
        let _ = frame(&ctx, &mut st, vec![], size);
        let o5 = f32::from_bits(SCROLL_OFFSET_BITS.load(Ordering::Relaxed));
        assert!(
            o5 + 0.5 >= o4,
            "скролл телепортировался назад: {o4} -> {o5}"
        );
        assert!(o5 > 5.0, "скролл сбросился в ноль: {o5}");
    }

    #[test]
    fn layout_survives_three_widths() {
        let ctx = egui::Context::default();
        let mut st = state(0);
        for w in [800.0f32, 1366.0, 1920.0] {
            frame(&ctx, &mut st, vec![], egui::vec2(w, 720.0));
        }
    }
}
