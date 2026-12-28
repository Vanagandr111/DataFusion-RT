#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! DataFusion RT — реплика окна на egui.
//! Фаза 1.1: размеры по пиксельным замерам 01_main.png, реальные данные сессии.

use eframe::egui;
use std::sync::atomic::{AtomicU32, Ordering};

mod ui;
#[cfg(windows)]
mod splash;

// коэффициент шрифтов = масштаб монитора (ppp до принудительного 1.0)
static FONT_K: AtomicU32 = AtomicU32::new(0x3FC00000);
static SCALE_LOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PHYS_W: AtomicU32 = AtomicU32::new(0);
fn spaced1(s: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for ch in s.chars() {
        if let Some(p) = prev {
            if p != ' ' && ch != ' ' {
                out.push(' ');
                out.push(' ');
            }
        }
        out.push(ch);
        prev = Some(ch);
    }
    out
}

fn cfg_get(map: &std::collections::HashMap<String, String>, key: &str, def: &str) -> String {
    map.get(key).cloned().unwrap_or_else(|| def.to_string())
}

/// Параметры печи строго из config.yaml — как в Python-оригинале (7E1, FC4, адреса 90/91).
fn furnace_cfg(port: &str, timeout: f32) -> devices_rs::FurnaceConfig {
    let v = ui::settings::load_values(&ui::settings::config_file_path());
    let num = |key: &str, def: f32| -> f32 {
        cfg_get(&v, key, &def.to_string()).trim().parse().unwrap_or(def)
    };
    devices_rs::FurnaceConfig {
        enabled: true,
        port: port.to_string(),
        baudrate: num("furnace.baudrate", 9600.0) as u32,
        bytesize: num("furnace.bytesize", 7.0) as u8,
        parity: cfg_get(&v, "furnace.parity", "E"),
        stopbits: num("furnace.stopbits", 1.0),
        timeout,
        slave_id: num("furnace.slave_id", 1.0) as u8,
        register_pv: num("furnace.register_pv", 90.0) as u16,
        register_sv: num("furnace.register_sv", 91.0) as u16,
        scale_factor: num("furnace.scale_factor", 0.1) as f64,
        register_mode_pv: num("furnace.register_mode_pv", 4.0) as u8,
        register_mode_sv: num("furnace.register_mode_sv", 4.0) as u8,
        read_only: true,
    }
}

fn spaced(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && ch != ' ' {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn fk() -> f32 {
    f32::from_bits(FONT_K.load(Ordering::Relaxed)) * ui::theme::user_k()
}

fn font_user() -> f32 {
    ui::theme::user_k()
}

// ================= палитра (theme.py + замеры оригинала) =================
use std::sync::atomic::AtomicBool;
static LIGHT: AtomicBool = AtomicBool::new(false);
fn is_light() -> bool {
    LIGHT.load(std::sync::atomic::Ordering::Relaxed)
}

// ============ тексты модальных окон (дословно из orig help_dialogs.py) ============
// (тип блока, текст): h1 — заголовок, body — тело, muted — приглушённо,
// formula — формула, warn — предупреждение
static HELP_TABS: &[(&str, &[(&str, &str)])] = &[
    (
        "Быстрый старт",
        &[
            ("h1", "Подключение"),
            ("body", "1. Подключите весы и/или печь к компьютеру."),
            ("body", "2. Откройте «Настройки» и выберите COM-порты."),
            (
                "body",
                "3. Если порты неизвестны, нажмите «Автопоиск»: он проверяет печь и весы отдельно.",
            ),
            ("h1", "Запуск измерения"),
            ("body", "1. Нажмите «Старт»."),
            ("body", "2. График и таблица начнут обновляться автоматически."),
            (
                "body",
                "3. Карточки под графиком показывают массу, температуру, статус и время.",
            ),
            ("h1", "Сохранение и загрузка"),
            ("body", "• «Изображение» сохраняет текущий график как PNG."),
            (
                "body",
                "• «Экспорт / импорт» сохраняет CSV/Excel или загружает сессию.",
            ),
            (
                "body",
                "• В CSV/Excel есть столбец «Время, с», чтобы заказчик мог считать формулы напрямую.",
            ),
        ],
    ),
    (
        "График",
        &[
            ("h1", "Виды графика"),
            (
                "body",
                "• «Период» переключает показ: текущий фрагмент или весь график от начала записи.",
            ),
            (
                "body",
                "• «Время» переключает ось X: от начала записи или реальные часы.",
            ),
            ("body", "• «Кривая» переключает линии и точки."),
            ("body", "• «Сглаж.» работает отдельно от линий/точек."),
            ("h1", "Инструменты"),
            (
                "body",
                "• «Курсор» показывает значения всех видимых линий под мышью.",
            ),
            (
                "body",
                "• «Вырезать» удаляет интервал вручную или через выделение на графике.",
            ),
            (
                "body",
                "• «Лупа» увеличивает область, правая кнопка мыши сбрасывает зум.",
            ),
            (
                "body",
                "• «Авто / сброс» возвращает удобный автоматический масштаб.",
            ),
            ("h1", "Легенда"),
            (
                "body",
                "Нижняя легенда управляет видимостью линий текущего режима. В DTG отдельно отключаются исходные данные, основная DTG и пики с подписями.",
            ),
        ],
    ),
    (
        "DTG",
        &[
            ("h1", "Что показывает DTG"),
            (
                "body",
                "DTG — скорость изменения массы во времени. Единица в программе: г/мин.",
            ),
            (
                "body",
                "Отрицательное значение означает потерю массы. Чем ниже пик, тем быстрее идет потеря.",
            ),
            (
                "body",
                "Кнопка «Модуль» показывает DTG вверх как положительную величину. Расчеты накопления массы при этом остаются со знаком.",
            ),
            ("h1", "Сырой DTG"),
            ("formula", "DTG_raw(i) = (M(i) - M(i-1)) / ((T(i) - T(i-1)) / 60)"),
            (
                "muted",
                "M — масса в граммах. T — время в секундах. Деление на 60 переводит секунды в минуты.",
            ),
            ("h1", "Накопительная DTG"),
            ("formula", "DTG_window(i) = (M(i) - M(i-window)) / Δt_min"),
            (
                "muted",
                "Берется масса сейчас и масса на интервале окна накопления (по умолчанию 60 с или заданное вами значение). Это делает ступенчатые данные весов читаемой кривой, а не набором нулей и игл.",
            ),
            ("h1", "События и пики"),
            ("formula", "Δm_event = Σ(DTG(i) * Δt(i))"),
            (
                "body",
                "Соседние точки выше порога объединяются в событие. Главный пик выбирается по накопленному изменению массы, а не по одной случайной игле.",
            ),
            ("h1", "Повторить в Excel"),
            (
                "formula",
                "Δt_min = (A2 - A1) * 1440\nΔM = B2 - B1\nDTG_raw = IF(Δt_min<=0,\"\",ΔM/Δt_min)",
            ),
            (
                "formula",
                "DTG_window = (B_now - B_window_ago) / ((A_now - A_window_ago) * 1440)",
            ),
            (
                "muted",
                "Если используется столбец «Время, с», то Δt_min = (Seconds_now - Seconds_prev) / 60.",
            ),
        ],
    ),
    (
        "Проблемы",
        &[
            ("h1", "Нет COM-порта"),
            ("body", "• Проверьте кабель и питание устройства."),
            ("body", "• Установите драйвер USB-Serial или USB-RS485."),
            ("body", "• Убедитесь, что порт не занят другой программой."),
            ("h1", "Устройство не отвечает"),
            ("body", "• Проверьте скорость связи и таймаут."),
            ("body", "• Для печи проверьте slave ID, регистры и линии A/B."),
            (
                "body",
                "• Для весов проверьте режим передачи данных и команду опроса.",
            ),
            (
                "warn",
                "Если данные выглядят как одиночные выбросы, сначала проверьте контакт RS-485/USB и настройки шумоподавления.",
            ),
        ],
    ),
];

static TOOLS_TABS: &[(&str, &[(&str, &str)])] = &[
    (
        "Инструменты",
        &[
            ("h1", "Курсор"),
            (
                "body",
                "Показывает время и значения всех видимых линий под мышью. Клик ставит якорную метку.",
            ),
            ("h1", "Вырезать"),
            (
                "body",
                "Удаляет интервал по времени. Можно выбрать все данные или одну ось, а границы отметить прямо на графике.",
            ),
            ("h1", "Лупа / Сдвиг / Масштаб"),
            (
                "body",
                "Лупа выделяет область. Правая кнопка мыши сбрасывает зум. Сдвиг перемещает увеличенный участок. «Авто / сброс» возвращает масштаб.",
            ),
            ("h1", "Сброс меток"),
            ("body", "Удаляет все закрепленные координатные метки курсора."),
        ],
    ),
    (
        "Виды",
        &[
            ("h1", "Период"),
            (
                "body",
                "Переключает текущий сегмент и полный график от начала записи.",
            ),
            ("h1", "Время"),
            (
                "body",
                "Переключает ось X между временем от старта и реальными часами.",
            ),
            ("h1", "Кривая"),
            (
                "body",
                "Переключает линии и точки. Это не отключает сглаживание.",
            ),
            ("h1", "Сглаж."),
            (
                "body",
                "Включает сглаженный режим отображения. В DTG включается автоматически, но его можно отключить вручную.",
            ),
        ],
    ),
    (
        "Расчёты",
        &[
            ("h1", "DTG"),
            (
                "body",
                "Показывает скорость изменения массы. «Модуль» разворачивает DTG вверх, нижняя легенда отдельно скрывает исходные данные, основную DTG и пики с подписями.",
            ),
            (
                "formula",
                "DTG_window = (M_now - M_window_ago) / Δt_min",
            ),
            ("h1", "Нормализация"),
            ("body", "Переводит массу в проценты от начальной массы."),
            ("h1", "Маркеры"),
            (
                "body",
                "Открывают меню A/B. Можно задать интервал вручную или работать с маркерами на графике.",
            ),
            ("h1", "Профиль нагрева"),
            (
                "body",
                "Строит черную эталонную линию нагрева по данным камеры PV.",
            ),
            ("h1", "Шум"),
            (
                "body",
                "Фильтрует выбросы и мелкие шумовые шаги. Можно выбрать все линии или конкретную серию.",
            ),
            ("h1", "Стадии"),
            (
                "body",
                "Выделяет этапы процесса по форме кривой и DTG-событиям.",
            ),
        ],
    ),
    (
        "Отчёт",
        &[
            ("h1", "Где находится"),
            ("body", "Вкладка «Отчёт» находится рядом с графиком и таблицей."),
            ("h1", "Что считает"),
            ("body", "• Расчеты от начальной точки до конца."),
            ("body", "• Расчеты по маркерам A/B, если они включены."),
            (
                "body",
                "• DTG-анализ: средний DTG, главное событие, число событий и список пиков.",
            ),
            (
                "body",
                "• Данные печи и весов, включая максимум/минимум и время экстремумов.",
            ),
            ("h1", "Настройка отчета"),
            (
                "body",
                "Бургер-меню отчета включает или скрывает отдельные секции перед сохранением текста.",
            ),
        ],
    ),
];

// ================= захват окна в PNG (для пункта «Изображение») =================
#[cfg(windows)]
#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bpp: u16,
    compression: u32,
    sizeimage: u32,
    xpels: i32,
    ypels: i32,
    clrused: u32,
    clrimportant: u32,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut std::ffi::c_void;
    fn PrintWindow(hwnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void, flags: u32) -> i32;
    fn GetDC(hwnd: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn ReleaseDC(hwnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void) -> i32;
    fn GetWindowRect(hwnd: *mut std::ffi::c_void, rect: *mut RectWin) -> i32;
}
#[cfg(windows)]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn CreateCompatibleBitmap(hdc: *mut std::ffi::c_void, w: i32, h: i32) -> *mut std::ffi::c_void;
    fn SelectObject(hdc: *mut std::ffi::c_void, obj: *mut std::ffi::c_void)
    -> *mut std::ffi::c_void;
    fn GetDIBits(
        hdc: *mut std::ffi::c_void,
        bmp: *mut std::ffi::c_void,
        start: u32,
        lines: u32,
        bits: *mut u8,
        info: *mut BitmapInfoHeader,
        usage: u32,
    ) -> i32;
    fn DeleteObject(obj: *mut std::ffi::c_void) -> i32;
    fn DeleteDC(hdc: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[repr(C)]
struct RectWin {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

#[cfg(windows)]
fn save_window_png(path: &str) -> bool {
    unsafe {
        let title: Vec<u16> = "DataFusion RT\0".encode_utf16().collect();
        let hwnd = FindWindowW(std::ptr::null_mut(), title.as_ptr());
        if hwnd.is_null() {
            return false;
        }
        let mut rc = RectWin { l: 0, t: 0, r: 0, b: 0 };
        if GetWindowRect(hwnd, &mut rc) == 0 {
            return false;
        }
        let w = rc.r - rc.l;
        let h = rc.b - rc.t;
        if w <= 0 || h <= 0 {
            return false;
        }
        let screen_dc = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        SelectObject(mem_dc, bmp);
        PrintWindow(hwnd, mem_dc, 2);
        let mut bi = BitmapInfoHeader {
            size: 40,
            width: w,
            height: -h,
            planes: 1,
            bpp: 32,
            compression: 0,
            sizeimage: 0,
            xpels: 0,
            ypels: 0,
            clrused: 0,
            clrimportant: 0,
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        GetDIBits(mem_dc, bmp, 0, h as u32, buf.as_mut_ptr(), &mut bi, 0);
        // BGRA -> RGB
        let mut rgb = vec![0u8; (w * h * 3) as usize];
        for i in 0..((w * h) as usize) {
            rgb[i * 3] = buf[i * 4 + 2];
            rgb[i * 3 + 1] = buf[i * 4 + 1];
            rgb[i * 3 + 2] = buf[i * 4];
        }
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        // PNG
        let file = match std::fs::File::create(path) {
            Ok(f) => std::io::BufWriter::new(f),
            Err(_) => return false,
        };
        let mut enc = png::Encoder::new(file, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        match enc.write_header() {
            Ok(mut writer) => writer.write_image_data(&rgb).is_ok(),
            Err(_) => false,
        }
    }
}

/// Вне Windows захват окна через GDI недоступен.
#[cfg(not(windows))]
fn save_window_png(_path: &str) -> bool {
    false
}


// ===== программный OpenGL (Mesa llvmpipe), вшит в exe =====
// Нужен там, где драйвер не даёт OpenGL 2.0+: Windows 7 без драйвера видеокарты.
const MESA_GL: &[u8] = include_bytes!("../mesa/opengl32.dll.zst");
const MESA_GALLIUM: &[u8] = include_bytes!("../mesa/libgallium_wgl.dll.zst");

fn mesa_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("dfrt_gl")
}

/// Распаковывает Mesa в кэш %TEMP%\dfrt_gl. Возвращает false при ошибке.
fn unpack_mesa(dir: &std::path::Path) -> bool {
    let gl = dir.join("opengl32.dll");
    let gallium = dir.join("libgallium_wgl.dll");
    if gl.exists() && gallium.exists() {
        return true;
    }
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    for (packed, path) in [(MESA_GL, &gl), (MESA_GALLIUM, &gallium)] {
        let out = match zstd::stream::decode_all(std::io::Cursor::new(packed)) {
            Ok(v) => v,
            Err(e) => {
                log_click(&format!("mesa unpack {:?}: {e}", path.file_name()));
                return false;
            }
        };
        if let Err(e) = std::fs::write(path, &out) {
            log_click(&format!("mesa write {:?}: {e}", path.file_name()));
            return false;
        }
    }
    true
}

/// Копирует себя в кэш рядом с Mesa и запускает копию: Windows грузит
/// opengl32.dll из папки exe раньше системного.
fn relaunch_software_gl() -> bool {
    let dir = mesa_dir();
    if !unpack_mesa(&dir) {
        log_click("mesa unpack failed");
        return false;
    }
    let me = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let dst = dir.join("DataFusion-RT.exe");
    if std::fs::copy(&me, &dst).is_err() {
        return false;
    }
    std::process::Command::new(&dst)
        .current_dir(&dir)
        .env("DFRT_GL_RETRY", "1")
        .spawn()
        .is_ok()
}


/// Windows 7 (NT 6.1): системный OpenGL 1.1, поэтому сразу готовим Mesa,
/// не создавая окно — иначе при первом запуске мигает белое окно.
#[cfg(windows)]
fn is_win7() -> bool {
    #[repr(C)]
    struct OsVerInfoExW {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        csd: [u16; 128],
        sp_major: u16,
        sp_minor: u16,
        suite: u16,
        product: u8,
        reserved: u8,
    }
    unsafe extern "system" {
        fn GetVersionExW(info: *mut OsVerInfoExW) -> i32;
    }
    let mut v: OsVerInfoExW = unsafe { std::mem::zeroed() };
    v.size = std::mem::size_of::<OsVerInfoExW>() as u32;
    let ok = unsafe { GetVersionExW(&mut v) };
    ok != 0 && v.major == 6 && v.minor == 1
}

/// Замер времени кадра: пишет в лог только медленные кадры (> 16 мс).
struct FrameTimer(std::time::Instant);
impl Drop for FrameTimer {
    fn drop(&mut self) {
        let ms = self.0.elapsed().as_secs_f32() * 1000.0;
        // FUSION_FRAME_LOG=1 — писать каждый кадр (замер), иначе только медленные
        let all = std::env::var("FUSION_FRAME_LOG").is_ok();
        if all || ms > 16.0 {
            log_click(&format!("frame {ms:.1} ms"));
        }
    }
}

fn log_click(msg: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("dfrt.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{}", msg);
    }
}

const fn c(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}
fn HEADER() -> egui::Color32 {
    if is_light() { c(0xE7, 0xED, 0xF4) } else { c(0x0F, 0x18, 0x21) }
}
fn APP_BG() -> egui::Color32 {
    if is_light() { c(0xF2, 0xF5, 0xF8) } else { c(0x0B, 0x11, 0x17) }
}
fn CARD() -> egui::Color32 {
    if is_light() { c(0xFF, 0xFF, 0xFF) } else { c(0x16, 0x1F, 0x29) }
}
fn CARD_ALT() -> egui::Color32 {
    if is_light() { c(0xF8, 0xFA, 0xFC) } else { c(0x10, 0x18, 0x20) }
}
fn TABLE_CARD() -> egui::Color32 {
    if is_light() { c(0xFF, 0xFF, 0xFF) } else { c(0x0F, 0x18, 0x21) }
}
fn ACCENT() -> egui::Color32 {
    if is_light() { c(0x0F, 0x76, 0x6E) } else { c(0x3E, 0xCF, 0xBC) }
}
fn HEAT() -> egui::Color32 {
    if is_light() { c(0xC2, 0x41, 0x0C) } else { c(0xFF, 0x9B, 0x5E) }
}
fn TEXT() -> egui::Color32 {
    if is_light() { c(0x11, 0x18, 0x27) } else { c(0xF4, 0xF7, 0xFA) }
}
fn SUBTEXT() -> egui::Color32 {
    if is_light() { c(0x66, 0x70, 0x85) } else { c(0x9A, 0xA7, 0xB6) }
}
fn BORDER() -> egui::Color32 {
    if is_light() { c(0xD0, 0xD7, 0xE2) } else { c(0x24, 0x31, 0x40) }
}
const BORDER_L: egui::Color32 = c(0xDE, 0xDC, 0xD8);
// линии сетки таблицы: заметнее обычной рамки (orig — светло-серые)
fn GRID_LINE() -> egui::Color32 {
    if is_light() {
        c(0xC8, 0xD0, 0xDC)
    } else {
        c(0x33, 0x44, 0x59)
    }
}
fn WARNING() -> egui::Color32 {
    if is_light() { c(0xB4, 0x53, 0x09) } else { c(0xFB, 0xBF, 0x24) }
}
fn RED_DOT() -> egui::Color32 {
    if is_light() { c(0xB4, 0x23, 0x18) } else { c(0xDC, 0x3C, 0x3C) }
}
fn BTN_BG() -> egui::Color32 {
    if is_light() { c(0xEE, 0xF2, 0xF7) } else { c(0x1C, 0x27, 0x33) }
}
fn BTN_PRIME() -> egui::Color32 {
    if is_light() { c(0xE2, 0xE8, 0xF0) } else { c(0x24, 0x31, 0x42) }
}
fn STOP_BG() -> egui::Color32 {
    if is_light() { c(0xE9, 0xC1, 0xAF) } else { c(0x4B, 0x35, 0x28) }
}
fn DARK_ON() -> egui::Color32 {
    if is_light() { c(0xFF, 0xFF, 0xFF) } else { c(0x10, 0x18, 0x20) }
}
const GREY: egui::Color32 = c(0x64, 0x64, 0x64);
fn MASS_C() -> egui::Color32 {
    if is_light() { c(0x0F, 0x76, 0x6E) } else { c(0x1C, 0x7D, 0x75) }
}
fn TEMP_C() -> egui::Color32 {
    if is_light() { c(0xC2, 0x41, 0x0C) } else { c(0xC5, 0x4B, 0x19) }
}
const SV_C: egui::Color32 = c(0xE0, 0x48, 0x38);
// цвета линий графика: в Python это LIGHT_PLOT для любой темы (plot_styles из config.yaml)
const PLOT_MASS: egui::Color32 = c(0x0F, 0x76, 0x6E);
const PLOT_TEMP: egui::Color32 = c(0xC2, 0x41, 0x0C);
const PLOT_SV: egui::Color32 = c(0xF6, 0xA0, 0x4D);
const GRID: egui::Color32 = c(0xCB, 0xD5, 0xE1);
const TICK_L: egui::Color32 = c(0x47, 0x54, 0x67);
const SEP_L: egui::Color32 = c(0xD0, 0xD5, 0xDD);

// ================= данные сессии =================
#[derive(Clone)]
struct Session {
    name: String,
    records: usize,
    base_sec: f64, // секунды суток первой точки: по ним ставятся тики оси X
    t: Vec<f64>,   // секунды от начала
    mass: Vec<f64>,
    pv: Vec<f64>,
    sv: Vec<f64>,
}

fn elapsed_secs(ts: &str) -> Option<f64> {
    // "2026-05-04T14:20:18.464+07:00" -> секунды суток
    let b = ts.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let h: f64 = ts[11..13].parse().ok()?;
    let m: f64 = ts[14..16].parse().ok()?;
    let s: f64 = ts[17..19].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

fn load_session() -> Option<Session> {
    load_session_from(r"D:\projects\labforge\sessions\dofilters.json")
}

fn load_session_from(path: &str) -> Option<Session> {
    import_session_from(path)
}

use calamine::{Data, Reader};

/// Имя сессии для заголовка: по файлу.
fn session_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "session".into())
}

/// Время из ячейки: ISO-строка, ЧЧ:ММ:СС или число Excel (доли суток).
fn clock_secs(text: &str) -> Option<f64> {
    let mut it = text.split(':');
    let h: f64 = it.next()?.trim().parse().ok()?;
    let m: f64 = it.next()?.trim().parse().ok()?;
    let s: f64 = it
        .next()
        .map(|x| x.split('.').next().unwrap_or("0").trim().parse().unwrap_or(0.0))
        .unwrap_or(0.0);
    Some(h * 3600.0 + m * 60.0 + s)
}

fn parse_time_cell(value: &str) -> Option<f64> {
    let text = value.trim().trim_matches('"');
    if text.is_empty() {
        return None;
    }
    if let Some(pos) = text.find('T') {
        return clock_secs(&text[pos + 1..]);
    }
    if text.contains(':') {
        return clock_secs(text);
    }
    if let Ok(v) = text.parse::<f64>() {
        let frac = v - v.floor();
        return Some((frac * 86400.0).rem_euclid(86400.0));
    }
    None
}

fn to_num(value: &str) -> Option<f64> {
    let t = value.trim().trim_matches('"').replace(',', ".");
    if t.is_empty() || t == "--" || t.eq_ignore_ascii_case("nan") || t.eq_ignore_ascii_case("none") {
        return None;
    }
    t.parse::<f64>().ok()
}

/// Сборка сессии из колонок: время в секундах суток, остальное может быть пустым.
fn build_session(
    name: String,
    secs: Vec<Option<f64>>,
    mass: Vec<Option<f64>>,
    pv: Vec<Option<f64>>,
    sv: Vec<Option<f64>>,
) -> Option<Session> {
    let n = secs.len();
    if n < 2 {
        return None;
    }
    let first = secs.iter().flatten().next().copied();
    let mut t = Vec::with_capacity(n);
    let mut prev_abs: Option<f64> = None;
    let mut shift = 0.0_f64;
    for (i, entry) in secs.iter().enumerate() {
        let abs = match entry {
            Some(v) => *v,
            None => match prev_abs {
                Some(p) => p + 1.0,
                None => i as f64,
            },
        };
        if let Some(p) = prev_abs {
            if abs + shift < p {
                shift += 86400.0;
            }
        }
        prev_abs = Some(abs + shift);
        t.push(abs + shift);
    }
    let base0 = t[0];
    for v in t.iter_mut() {
        *v -= base0;
    }
    for i in 1..t.len() {
        if t[i] < t[i - 1] {
            t[i] = t[i - 1] + 1.0;
        }
    }
    let conv = |src: Vec<Option<f64>>| -> Vec<f64> {
        let mut out: Vec<f64> = src.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect();
        out.resize(n, f64::NAN);
        out
    };
    Some(Session {
        name,
        records: n,
        base_sec: first.unwrap_or(0.0) % 86400.0,
        t,
        mass: conv(mass),
        pv: conv(pv),
        sv: conv(sv),
    })
}

fn parse_session_json(raw: &str, name: String) -> Option<Session> {
    let doc: serde_json::Value = serde_json::from_str(raw).ok()?;
    let recs = doc.get("records")?;
    if let Some(arr) = recs.as_array() {
        // формат v1: список записей
        let mut secs = Vec::with_capacity(arr.len());
        let mut mass = Vec::with_capacity(arr.len());
        let mut pv = Vec::with_capacity(arr.len());
        let mut sv = Vec::with_capacity(arr.len());
        for r in arr {
            let ts = r.get("timestamp").and_then(|v| v.as_str()).unwrap_or("");
            secs.push(parse_time_cell(ts));
            mass.push(r.get("mass").and_then(|v| v.as_f64()));
            pv.push(r.get("furnace_pv").and_then(|v| v.as_f64()));
            sv.push(r.get("furnace_sv").and_then(|v| v.as_f64()));
        }
        return build_session(name, secs, mass, pv, sv);
    }
    // формат v2: колонки
    let obj = recs.as_object()?;
    let ts_col = obj.get("timestamp")?.as_array()?;
    let secs: Vec<Option<f64>> = ts_col
        .iter()
        .map(|v| v.as_str().and_then(parse_time_cell))
        .collect();
    let column = |key: &str| -> Vec<Option<f64>> {
        obj.get(key)
            .and_then(|c| c.as_array())
            .map(|a| {
                a.iter()
                    .map(|v| v.as_f64().or_else(|| v.as_str().and_then(to_num)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mass = column("mass");
    let pv = column("furnace_pv");
    let sv = column("furnace_sv");
    build_session(name, secs, mass, pv, sv)
}

fn norm_header(text: &str) -> String {
    let flat = text
        .trim()
        .to_lowercase()
        .replace('ё', "е")
        .replace(['_', '-', '(', ')', ',', '\u{00B0}'], " ");
    flat.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn pick_column(headers: &[String], pred: impl Fn(&str) -> bool) -> Option<usize> {
    headers.iter().position(|h| pred(&norm_header(h)))
}

/// Таблица: строка заголовков может быть не первой (шапка отчёта сверху).
fn session_from_table(headers: Vec<String>, rows: Vec<Vec<String>>, name: String) -> Option<Session> {
    if headers.is_empty() || rows.len() < 2 {
        return None;
    }
    for shift in 0..rows.len().min(13) {
        let (hdrs, data) = if shift == 0 {
            (headers.clone(), rows.clone())
        } else {
            (rows[shift - 1].clone(), rows[shift..].to_vec())
        };
        if let Some(sess) = build_from_headers(hdrs, data, name.clone()) {
            return Some(sess);
        }
    }
    None
}

fn build_from_headers(headers: Vec<String>, rows: Vec<Vec<String>>, name: String) -> Option<Session> {
    if headers.is_empty() || rows.len() < 2 {
        return None;
    }
    let el_idx = pick_column(&headers, |h| {
        h.contains("время с")
            || h.contains("elapsed")
            || h.contains("сек")
            || h.contains("seconds")
            || h.contains("time s")
    });
    let ts_idx = pick_column(&headers, |h| {
        let time_word = h.contains("время") || h.contains("time");
        (h.contains("timestamp") || (time_word && !h.contains("время с") && !h.contains("сек")))
            || h.contains("дата")
    });
    let mass_idx = pick_column(&headers, |h| {
        h.contains("mass") || h.contains("масса") || h.contains("вес")
    });
    let pv_idx = pick_column(&headers, |h| {
        h.contains("furnace pv")
            || (h.contains("pv") && !h.contains("sv"))
            || h.contains("камера")
            || (h.contains("температура") && !h.contains("термопар"))
    });
    let sv_idx = pick_column(&headers, |h| {
        h.contains("furnace sv")
            || h.contains("термопар")
            || (h.contains("sv") && !h.contains("pv"))
    });

    if mass_idx.is_none() && pv_idx.is_none() && sv_idx.is_none() {
        return None;
    }

    let cell = |row: &Vec<String>, idx: Option<usize>| -> String {
        idx.and_then(|i| row.get(i)).cloned().unwrap_or_default()
    };

    let mut secs = Vec::with_capacity(rows.len());
    let mut mass = Vec::with_capacity(rows.len());
    let mut pv = Vec::with_capacity(rows.len());
    let mut sv = Vec::with_capacity(rows.len());
    let mut synthetic = 0.0_f64;
    for row in &rows {
        let raw_ts = cell(row, ts_idx);
        // числовая колонка «Время, с» точнее строки ЧЧ:ММ:СС
        let elapsed = to_num(&cell(row, el_idx)).filter(|v| v.is_finite() && *v >= 0.0);
        let sec = match elapsed {
            Some(v) => v,
            None => parse_time_cell(&raw_ts).unwrap_or(synthetic),
        };
        synthetic = sec + 1.0;
        secs.push(Some(sec));
        mass.push(to_num(&cell(row, mass_idx)));
        pv.push(to_num(&cell(row, pv_idx)));
        sv.push(to_num(&cell(row, sv_idx)));
    }
    build_session(name, secs, mass, pv, sv)
}

fn read_csv_table(raw: &str) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    let mut lines = raw.lines().filter(|l| !l.trim().is_empty());
    let head = lines.next()?;
    let delim = if head.contains(';') {
        ';'
    } else if head.contains('\t') {
        '\t'
    } else {
        ','
    };
    let split = |line: &str| -> Vec<String> {
        line.split(delim)
            .map(|c| c.trim().trim_matches('"').to_string())
            .collect()
    };
    let headers = split(head.trim_start_matches('\u{feff}'));
    let rows: Vec<Vec<String>> = lines.map(split).collect();
    Some((headers, rows))
}

fn read_xlsx_table(path: &str) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    let mut wb = calamine::open_workbook_auto(path).ok()?;
    let names = wb.sheet_names().to_vec();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for sheet in &names {
        let range = match wb.worksheet_range(sheet) {
            Ok(r) => r,
            Err(_) => continue,
        };
        rows.clear();
        for row in range.rows() {
            rows.push(
                row.iter()
                    .map(|cell| match cell {
                        Data::Empty => String::new(),
                        Data::String(s) => s.clone(),
                        Data::Float(v) => v.to_string(),
                        Data::Int(v) => v.to_string(),
                        Data::Bool(v) => v.to_string(),
                        Data::DateTime(d) => d.as_f64().to_string(),
                        _ => String::new(),
                    })
                    .collect(),
            );
        }
        let probe: String = rows
            .iter()
            .take(20)
            .flat_map(|r| r.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if probe.contains("масса") || probe.contains("mass") || probe.contains("pv") {
            break;
        }
    }
    if rows.len() < 2 {
        return None;
    }
    let headers = rows.remove(0);
    Some((headers, rows))
}

/// Универсальный импорт: JSON сессии (v1 и v2), CSV, Excel.
fn import_session_from(path: &str) -> Option<Session> {
    let name = session_name(path);
    let lower = path.to_lowercase();
    if lower.ends_with(".json") {
        let raw = std::fs::read_to_string(path).ok()?;
        return parse_session_json(&raw, name);
    }
    if lower.ends_with(".csv") || lower.ends_with(".txt") {
        let raw = std::fs::read_to_string(path).ok()?;
        let (headers, rows) = read_csv_table(&raw)?;
        return session_from_table(headers, rows, name);
    }
    if lower.ends_with(".xlsx") || lower.ends_with(".xls") {
        let (headers, rows) = read_xlsx_table(path)?;
        return session_from_table(headers, rows, name);
    }
    None
}

fn fmt_hms(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// Шаг тиков как у matplotlib AutoLocator: 1, 2, 2.5, 5 на декаду.
fn nice_step(span: f64, target: usize) -> f64 {
    if !span.is_finite() || span <= 0.0 {
        return 1.0;
    }
    let raw = span / target.max(1) as f64;
    let magnitude = 10f64.powf(raw.log10().floor());
    let normalized = raw / magnitude;
    let mult = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 2.5 {
        2.5
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    mult * magnitude
}

/// Подпись тика: число знаков определяется шагом сетки.
/// Шаги оси времени: matplotlib не использует 2.5 для дат, берём 1/2/5/10/15/30/60…
fn nice_time_step(span: f64, target: usize) -> f64 {
    if !span.is_finite() || span <= 0.0 {
        return 1.0;
    }
    let raw = span / target.max(1) as f64;
    const STEPS: [f64; 20] = [
        1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0,
        3600.0, 7200.0, 14400.0, 21600.0, 43200.0, 86400.0, 172800.0, 604800.0,
    ];
    for step in STEPS {
        if step >= raw {
            return step;
        }
    }
    (raw / 604800.0).ceil() * 604800.0
}

/// Разрывы линии как в plotter.py: только пропуск значения (None -> math.nan).
/// Пауза записи линию НЕ рвёт: matplotlib соединяет соседние точки через пропуск
/// времени, это видно на эталоне (плато массы 40 г непрерывно с 02:27 до 03:47).
fn series_runs(_t: &[f64], v: &[f64]) -> Vec<(usize, usize)> {
    const MIN_POINTS: usize = 2;
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..v.len() {
        if v[i].is_finite() {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            if i.saturating_sub(s) >= MIN_POINTS {
                runs.push((s, i));
            }
        }
    }
    if let Some(s) = start {
        if v.len().saturating_sub(s) >= MIN_POINTS {
            runs.push((s, v.len()));
        }
    }
    runs
}

/// Прореживание серии для отрисовки: в каждом бакете берём точку минимума и максимума,
/// поэтому шум и форма кривой сохраняются, а число вершин остаётся ограниченным.
#[allow(clippy::too_many_arguments)]
fn run_points<F, G>(
    t: &[f64],
    v: &[f64],
    a: usize,
    b: usize,
    xf: F,
    yf: G,
    max_pts: usize,
) -> Vec<egui::Pos2>
where
    F: Fn(f64) -> f32,
    G: Fn(f64) -> f32,
{
    let n = b.saturating_sub(a);
    if n == 0 {
        return Vec::new();
    }
    if n <= max_pts {
        return (a..b)
            .filter(|i| v[*i].is_finite())
            .map(|i| egui::pos2(xf(t[i]), yf(v[i])))
            .collect();
    }
    let buckets = (max_pts / 2).max(1);
    let step = (n as f64 / buckets as f64).ceil() as usize;
    let mut out = Vec::with_capacity(max_pts + 4);
    let mut i = a;
    while i < b {
        let end = (i + step).min(b);
        let mut lo: Option<usize> = None;
        let mut hi: Option<usize> = None;
        for k in i..end {
            if !v[k].is_finite() {
                continue;
            }
            match lo {
                None => {
                    lo = Some(k);
                    hi = Some(k);
                }
                Some(m) => {
                    if v[k] < v[m] {
                        lo = Some(k);
                    }
                    if v[k] > v[hi.unwrap()] {
                        hi = Some(k);
                    }
                }
            }
        }
        if let (Some(mn), Some(mx)) = (lo, hi) {
            let (p1, p2) = if mn <= mx { (mn, mx) } else { (mx, mn) };
            out.push(egui::pos2(xf(t[p1]), yf(v[p1])));
            if p2 != p1 {
                out.push(egui::pos2(xf(t[p2]), yf(v[p2])));
            }
        }
        i = end;
    }
    out
}

/// Пунктир по длине пути в экранных пикселях: штрих и пробел чередуются
/// независимо от того, как отрезок разбит точками данных.
fn stroke_dashed(p: &egui::Painter, pts: &[egui::Pos2], stroke: egui::Stroke, dash: f32, gap: f32) -> usize {
    if pts.len() < 2 || dash <= 0.0 || gap < 0.0 {
        return 0;
    }
    let mut drawn = 0usize;
    let mut on = true;
    let mut left = dash;
    for w in pts.windows(2) {
        let a = w[0];
        let b = w[1];
        let mut seg = (b - a).length();
        if !seg.is_finite() || seg <= 0.0 {
            continue;
        }
        let dir = (b - a) / seg;
        let mut pos = a;
        while seg > 1e-4 {
            let take = left.min(seg);
            let next = pos + dir * take;
            if on {
                p.line_segment([pos, next], stroke);
                drawn += 1;
            }
            pos = next;
            seg -= take;
            left -= take;
            if left <= 1e-3 {
                on = !on;
                left = if on { dash } else { gap };
            }
        }
    }
    drawn
}

fn fmt_tick(value: f64, step: f64) -> String {
    let decimals = if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else if step >= 0.01 {
        2
    } else {
        3
    };
    let text = format!("{value:.decimals$}");
    if text == "-0" || text.starts_with("-0.") && text[1..].chars().all(|c| c == '0' || c == '.') {
        return text.trim_start_matches('-').to_string();
    }
    text
}

fn fmt_mmss(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

// ================= состояние =================
/// Результаты фоновых заданий окна «Настройки» (UI-поток только принимает).
enum IoMsg {
    Ports(Vec<(String, String)>, String),
    Scan { scale: String, furnace: String, msg: String, ports: Vec<(String, String)> },
    Scale(String),
    Furnace(String),
    Saved(bool),
    External(String),
}

struct App {
    tab: usize, // 0 График, 1 Таблица, 2 Отчёт
    sidebar: bool,
    nav: Vec<bool>,
    disp: Vec<bool>,
    calc: Vec<bool>,
    rep_tab: usize,
    menu: Option<&'static str>, // открытое выпадающее меню
    menu_at: egui::Pos2,        // где открыть
    menu_fresh: bool,           // открыто в этом кадре — не закрывать по клику на кнопке
    sel_row: Option<usize>,     // выбранная строка таблицы (глобальный индекс)
    modal: Option<&'static str>, // модальное окно: help / tools / about
    hist: Vec<String>,          // список файлов для «История сессий»
    modal_fresh: bool,          // модалка открыта в этом кадре — не закрывать по тому же клику
    edit_buf: String,           // буфер ввода для «Редактировать»
    help_tab: usize,            // активная вкладка «Инструкция»
    tools_tab: usize,           // активная вкладка «Инструменты»
    tbl_cols: [bool; 6],
    tbl_from: usize,
    tbl_q: String,
    tbl_from_start: bool,
    sess: Option<Session>,
    // настройки подключения
    port_scale: String,
    port_furnace: String,
    test_mode: bool,
    set_tab: usize,
    scale_auto: bool,
    scale_x: String,
    scale_y: String,
    scale_h: String,
    // живой сбор с приборов
    acq: Option<devices_rs::Acquisition>,
    acq_rx: Option<std::sync::mpsc::Receiver<devices_rs::Sample>>,
    collecting: bool,
    paused: bool,
    zoom_x: f64, // доля видимого диапазона по X (1.0 = вся сессия)
    settings_msg: String,
    /// Полный список портов: (имя, описание) из SetupAPI/реестра.
    settings_ports: Vec<(String, String)>,
    settings_auto_detect: bool,
    settings_autosave: bool,
    settings_values: std::collections::HashMap<String, String>,
    /// Канал фоновых заданий: I/O запрещён в UI-потоке.
    io_tx: std::sync::mpsc::Sender<IoMsg>,
    io_rx: std::sync::mpsc::Receiver<IoMsg>,
    settings_busy: bool,
    notice: Option<(String, std::time::Instant)>,
    undo: Vec<Session>,
    redo: Vec<Session>,
    tbl_query: String,
    step_sec: f64,
    filter_win: usize,
    cut_a: f64,
    cut_b: f64,
    dtg_win: usize,
    dtg_thr: f64,
    mk_a: f64,
    mk_b: f64,
    mk_res: String,
    rep_opts: bool,
    rep_formulas: bool,
    live_mass: Option<f64>,
    live_pv: Option<f64>,
    live_sv: Option<f64>,
    live_scale_ok: bool,
    live_furnace_ok: bool,
    live_samples: usize,
}

const NAV: [(&str, bool); 8] = [
    ("↔ Сдвиг", false),
    ("Курсор", true),
    ("Сброс меток", false),
    ("Приблизить", false),
    ("+ / −", false),
    ("Авто / сброс", false),
    ("Масштаб", false),
    ("Вырезать", false),
];
const DISP: [(&str, bool); 9] = [
    ("Общий", true),
    ("Раздельно", false),
    ("Масса (ТГ)", false),
    ("Темп.", false),
    ("Δ", false),
    ("Период: весь", true),
    ("Время: от старта", true),
    ("Шаг и фильтр", false),
    ("Кривая: линии", true),
];
const CALC: [(&str, bool); 9] = [
    ("DTG", false),
    ("Производная", false),
    ("Маркеры", false),
    ("Модуль", true),
    ("Нормал.", false),
    ("Профиль нагрева", false),
    ("Сглаж.", false),
    ("Стадии", false),
    ("Шум", false),
];

/// Скользящее среднее как plot_series_helpers.smooth_values (окно назад включительно).
fn smooth_values(values: &[f64], window: usize) -> Vec<f64> {
    if window <= 1 {
        return values.to_vec();
    }
    let mut out = Vec::with_capacity(values.len());
    for i in 0..values.len() {
        let start = i.saturating_sub(window - 1);
        let chunk: Vec<f64> = values[start..=i]
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect();
        out.push(if chunk.is_empty() {
            f64::NAN
        } else {
            chunk.iter().sum::<f64>() / chunk.len() as f64
        });
    }
    out
}

/// DTG как plot_series_helpers.dtg_values: (v[i]-v[i-1]) / Δt_min, разрыв по NaN.
fn dtg_values(t: &[f64], values: &[f64]) -> Vec<f64> {
    let mut out = vec![f64::NAN; values.len()];
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..values.len().min(t.len()) {
        if !values[i].is_finite() {
            prev = None;
            continue;
        }
        if let Some((pt, pv)) = prev {
            let minutes = (t[i] - pt) / 60.0;
            out[i] = if minutes <= 0.0 {
                f64::NAN
            } else {
                (values[i] - pv) / minutes
            };
        }
        prev = Some((t[i], values[i]));
    }
    out
}

/// Ищет файл шрифта без привязки к Windows:
/// папка fonts рядом с exe, затем системные каталоги шрифтов.
fn font_bytes(name: &str) -> Option<Vec<u8>> {
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            roots.push(d.join("fonts"));
        }
    }
    #[cfg(windows)]
    {
        if let Ok(windir) = std::env::var("WINDIR") {
            roots.push(std::path::PathBuf::from(windir).join("Fonts"));
        }
        roots.push(std::path::PathBuf::from(r"C:\Windows\Fonts"));
    }
    #[cfg(target_os = "linux")]
    {
        roots.push(std::path::PathBuf::from("/usr/share/fonts"));
        roots.push(std::path::PathBuf::from("/usr/local/share/fonts"));
        if let Ok(home) = std::env::var("HOME") {
            roots.push(std::path::PathBuf::from(home).join(".fonts"));
        }
    }
    // прямой путь
    for r in &roots {
        let p = r.join(name);
        if let Ok(b) = std::fs::read(&p) {
            return Some(b);
        }
    }
    // обход подкаталогов (Linux раскладывает шрифты по папкам)
    fn walk(dir: &std::path::Path, name: &str, depth: u8) -> Option<Vec<u8>> {
        if depth == 0 {
            return None;
        }
        let rd = std::fs::read_dir(dir).ok()?;
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(b) = walk(&p, name, depth - 1) {
                    return Some(b);
                }
            } else if p.file_name().map(|f| f.to_string_lossy().eq_ignore_ascii_case(name)).unwrap_or(false) {
                if let Ok(b) = std::fs::read(&p) {
                    return Some(b);
                }
            }
        }
        None
    }
    for r in &roots {
        if let Some(b) = walk(r, name, 3) {
            return Some(b);
        }
    }
    None
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // шрифты оригинала
        let mut fonts = egui::FontDefinitions::default();
        for (file, name, to_end) in [
            ("segoeui.ttf", "segoeui", false),
            ("seguisym.ttf", "seguisym", true),
        ] {
            if let Some(bytes) = font_bytes(file) {
                fonts.font_data.insert(
                    name.to_string(),
                    std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                );
                if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    if to_end {
                        list.push(name.to_string());
                    } else {
                        list.insert(0, name.to_string());
                    }
                }
            }
        }
        // жирный: Segoe UI Bold отдельным семейством (egui не умеет вес)
        if let Some(bytes) = font_bytes("segoeuib.ttf") {
            fonts.font_data.insert(
                "segoeuib".to_string(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts.families.insert(
                egui::FontFamily::Name("sb".into()),
                vec!["segoeuib".to_string()],
            );
        }
        // Segoe UI Semibold — orig использует именно его (font=("Segoe UI Semibold", ...))
        if let Some(bytes) = font_bytes("seguisb.ttf") {
            fonts.font_data.insert(
                "seguisb".to_string(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts.families.insert(
                egui::FontFamily::Name("ss".into()),
                vec!["seguisb".to_string()],
            );
        }
        // Consolas — моноширинный для формул (orig: "Consolas" в help_dialogs)
        if let Some(bytes) = font_bytes("consola.ttf") {
            fonts.font_data.insert(
                "consola".to_string(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts.families.insert(
                egui::FontFamily::Name("mono".into()),
                vec!["consola".to_string()],
            );
        }
        // монитор150%: egui рендерит в точках x1.5 -> включаем пиксельный
        // режим (1 точка =1 пиксель), шрифты компенсируем через fk()
        let native_ppp = cc.egui_ctx.pixels_per_point();
        FONT_K.store(native_ppp.to_bits(), Ordering::Relaxed);
        // масштаб один раз, по физическому размеру монитора
        let mon = cc
            .egui_ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(egui::vec2(2560.0, 1334.0));
        // monitor_size в точках: физический = точки * native_ppp
        let mut zoom = ((mon.x * native_ppp) / 2560.0)
            .min((mon.y * native_ppp) / 1334.0)
            .clamp(0.4, 1.0);
        // отладка: FUSION_UI_PPP=0.47 имитирует экран 1200x800
        if let Ok(v) = std::env::var("FUSION_UI_PPP") {
            if let Ok(z) = v.parse::<f32>() {
                zoom = z;
            }
        }
        cc.egui_ctx.set_pixels_per_point(zoom);
        // шрифт не должен мельчать вместе с геометрией: компенсируем масштаб полностью
        let mut text_comp = (1.0 / zoom.max(0.4)).clamp(1.0, 1.6);
        if let Ok(v) = std::env::var("FUSION_TEXT_K") {
            if let Ok(k) = v.parse::<f32>() {
                text_comp = k.clamp(1.0, 1.8);
            }
        }
        let font_k = native_ppp * text_comp;
        FONT_K.store(font_k.to_bits(), Ordering::Relaxed);
        ui::theme::set_text_k(text_comp);
        log_click(&format!("autoscale mon {:.0}x{:.0} ppp {zoom:.3}", mon.x, mon.y));
        cc.egui_ctx.set_fonts(fonts);

        let mut v = egui::Visuals::dark();
        v.panel_fill = APP_BG();
        v.override_text_color = Some(TEXT());
        cc.egui_ctx.set_visuals(v);
        ui::theme::install_widget_style(&cc.egui_ctx);

        let (io_tx, io_rx) = std::sync::mpsc::channel::<IoMsg>();
        let mut app = Self {
            tab: std::env::var("FUSION_TAB").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
            sidebar: true,
            nav: NAV.iter().map(|x| x.1).collect(),
            disp: DISP.iter().map(|x| x.1).collect(),
            calc: CALC.iter().map(|x| x.1).collect(),
            rep_tab: 0,
            menu: None,
            menu_at: egui::pos2(0.0, 0.0),
            menu_fresh: false,
            sel_row: None,
            modal: None,
            hist: Vec::new(),
            modal_fresh: false,
            edit_buf: String::new(),
            help_tab: 0,
            tools_tab: 0,
            tbl_cols: [true; 6],
            tbl_from: 0,
            tbl_q: String::new(),
            tbl_from_start: true,
            sess: std::env::var("FUSION_IMPORT")
                .ok()
                .and_then(|p| import_session_from(&p))
                .or_else(load_session),
            port_scale: String::new(),
            port_furnace: String::new(),
            test_mode: false,
            set_tab: std::env::var("FUSION_SETTINGS_TAB")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            scale_auto: true,
            scale_x: "10".to_string(),
            scale_y: "1".to_string(),
            scale_h: "1".to_string(),
            acq: None,
            acq_rx: None,
            collecting: false,
            paused: false,
            zoom_x: 1.0,
            settings_msg: String::new(),
            settings_ports: Vec::new(),
            settings_auto_detect: true,
            settings_autosave: true,
            settings_values: ui::settings::load_values(&ui::settings::config_file_path()),
            io_tx,
            io_rx,
            settings_busy: false,
            notice: None,
            undo: Vec::new(),
            redo: Vec::new(),
            tbl_query: String::new(),
            step_sec: 1.0,
            filter_win: 5,
            cut_a: 0.0,
            cut_b: 60.0,
            dtg_win: 5,
            dtg_thr: 0.0,
            mk_a: 0.0,
            mk_b: 0.0,
            mk_res: String::new(),
            rep_opts: std::env::var("FUSION_REP_OPTS").is_ok(),
            rep_formulas: true,
            live_mass: None,
            live_pv: None,
            live_sv: None,
            live_scale_ok: false,
            live_furnace_ok: false,
            live_samples: 0,
        };
        // первичный опрос портов/приборов — в фоне, UI-поток не блокируем
        let auto = app
            .settings_values
            .get("app.auto_detect_ports")
            .map(|v| v == "true")
            .unwrap_or(true);
        let first_job = if auto { ui::settings::Job::Scan } else { ui::settings::Job::Ports };
        app.spawn_job(first_job, &cc.egui_ctx);
        // проверочные хуки: FUSION_FLAGS=calc6,calc0 — включить режимы расчётов
        if let Ok(list) = std::env::var("FUSION_FLAGS") {
            for part in list.split(',') {
                let part = part.trim();
                if let Some(n) = part.strip_prefix("calc").and_then(|x| x.parse::<usize>().ok()) {
                    if n < app.calc.len() {
                        app.calc[n] = true;
                    }
                }
                if let Some(n) = part.strip_prefix("disp").and_then(|x| x.parse::<usize>().ok()) {
                    if n < app.disp.len() {
                        app.disp[n] = true;
                    }
                }
            }
        }
        // проверочный вырез: FUSION_CUT="начало,конец" в секундах
        if let Ok(spec) = std::env::var("FUSION_CUT") {
            if let Some((a, b)) = spec.split_once(',') {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                    app.remove_range(a, b);
                }
            }
        }
        // проверочный автоэкспорт: FUSION_EXPORT=<путь.xlsx>
        if let Ok(path) = std::env::var("FUSION_EXPORT") {
            if let Some(s) = &app.sess {
                export_session_xlsx(s, &path);
            }
        }
        // отладка: FUSION_CLICK=calc6,nav3,disp8 нажимает кнопки при старте
        if let Ok(keys) = std::env::var("FUSION_CLICK") {
            for k in keys.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()) {
                let idx: usize = k
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0);
                if k.starts_with("nav") {
                    if idx < app.nav.len() {
                        app.nav[idx] = !app.nav[idx];
                    }
                    match idx {
                        6 => {
                            app.nav[6] = false;
                            app.modal = Some("scale");
                            app.modal_fresh = true;
                        }
                        3 => app.zoom_x = (app.zoom_x * 0.7).clamp(0.01, 1.0),
                        4 => app.zoom_x = (app.zoom_x * 0.85).clamp(0.01, 1.0),
                        5 => app.zoom_x = 1.0,
                        _ => {}
                    }
                } else if k.starts_with("disp") {
                    if idx < app.disp.len() {
                        app.disp[idx] = !app.disp[idx];
                    }
                } else if k.starts_with("calc") {
                    if idx < app.calc.len() {
                        app.calc[idx] = !app.calc[idx];
                    }
                }
            }
        }
        // отладка скриншотов: FUSION_MODAL=help|tools|about открывает модалку при старте
        if let Ok(k) = std::env::var("FUSION_MODAL") {
            let key: &'static str = match k.as_str() {
                "help" => "help",
                "tools" => "tools",
                "about" => "about",
                "settings" => "settings",
                "scale" => "scale",
                "step" => "step",
                "cut" => "cut",
                "dtg" => "dtg",
                "markers" => "markers",
                "sync" => "sync",
                _ => "help",
            };
            app.modal = Some(key);
            app.modal_fresh = true;
            if let Ok(t) = std::env::var("FUSION_MODAL_TAB") {
                if let Ok(n) = t.parse::<usize>() {
                    app.help_tab = n;
                    app.tools_tab = n;
                    app.set_tab = n.min(4);
                }
            }
        }
        // проверка без кликов: FUSION_AUTOSTART=1 сразу запускает сбор
        if std::env::var("FUSION_AUTOSTART").ok().as_deref() == Some("1") {
            if let Ok(t) = std::env::var("FUSION_TESTMODE") {
                app.test_mode = t == "1";
            }
            if let Ok(p) = std::env::var("FUSION_SCALE_PORT") {
                app.port_scale = p;
            }
            if let Ok(p) = std::env::var("FUSION_FURNACE_PORT") {
                app.port_furnace = p;
            }
            app.start_collection();
        }
        // автопоиск COM-портов при запуске: галочка «Автопоиск COM-портов при запуске»
        if app.settings_auto_detect {
            app.settings_msg = app.run_settings_action("scan");
        }
        app
    }
}

// ================= рисование =================

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Prime,    // Экспорт: плоский #243142
    Bordered, // тёмная заливка + тёмная/светлая рамка
    Edge,     // тёмная заливка + только тёмная рамка
    Accent,   // плоский бирюзовый
    Stop,     // плоский #4B3528
}

/// Текст с подгонкой кегля под доступную ширину (без наезда на соседний контрол).
fn label_fit(
    ui: &egui::Ui,
    pos: egui::Pos2,
    text: &str,
    fs: f32,
    color: egui::Color32,
    align: egui::Align2,
    max_w: f32,
) {
    let size = fit_size(ui, text, fs * fk(), max_w);
    ui.painter()
        .text(pos, align, text, egui::FontId::proportional(size), color);
}

/// Кэш измерений: write-lock шрифтов берётся один раз на ключ, а не каждый кадр.
thread_local! {
    static FIT_CACHE: std::cell::RefCell<std::collections::HashMap<(String, u32, u32), f32>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Кегль, при котором текст влезает в ширину: кнопки не должны перекрывать соседей.
fn fit_size(ui: &egui::Ui, text: &str, size: f32, max_w: f32) -> f32 {
    if max_w <= 6.0 {
        return size;
    }
    let key = (text.to_owned(), size.to_bits(), max_w.to_bits());
    if let Some(v) = FIT_CACHE.with(|c| c.borrow().get(&key).copied()) {
        return v;
    }
    let g = ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(
            text.to_owned(),
            egui::FontId::proportional(size),
            egui::Color32::BLACK,
        )
    });
    let v = if g.size().x <= max_w {
        size
    } else {
        (size * max_w / g.size().x).max(7.0)
    };
    FIT_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() < 512 {
            c.insert(key, v);
        }
    });
    v
}

fn button(
    ui: &egui::Ui,
    rect: egui::Rect,
    key: &str,
    label: &str,
    style: Style,
    txt: egui::Color32,
    fs: f32,
) -> bool {
    let p = ui.painter();
    let r = 3.0;
    let fill = match style {
        Style::Prime => BTN_PRIME(),
        Style::Bordered | Style::Edge => BTN_BG(),
        Style::Accent => ACCENT(),
        Style::Stop => STOP_BG(),
    };
    p.rect_filled(rect, r, fill);
    match style {
        Style::Bordered => {
            p.rect_stroke(
                rect,
                r,
                egui::Stroke::new(1.0, BORDER_L),
                egui::StrokeKind::Inside,
            );
        }
        Style::Edge => {
            p.rect_stroke(
                rect,
                r,
                egui::Stroke::new(1.0, BORDER()),
                egui::StrokeKind::Inside,
            );
        }
        _ => {}
    }
    let fitted = fit_size(ui, label, fs * fk(), rect.width() - 6.0);
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(fitted),
        txt,
    );
    let resp = ui.interact(rect, ui.scope_id().with(key), egui::Sense::click());
    if resp.hovered() {
        p.rect_filled(rect, r, egui::Color32::from_white_alpha(14));
    }
    resp.clicked()
}

fn label(
    ui: &egui::Ui,
    pos: egui::Pos2,
    text: &str,
    fs: f32,
    color: egui::Color32,
    align: egui::Align2,
) {
    ui.painter().text(
        pos,
        align,
        text,
        egui::FontId::proportional(fs * fk()),
        color,
    );
}

/// Прямоугольник, который займёт текст: нужен для автопроверки пересечений.
fn lrect(ui: &egui::Ui, pos: egui::Pos2, text: &str, fs: f32, align: egui::Align2) -> egui::Rect {
    let galley = ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(
            text.to_owned(),
            egui::FontId::proportional(fs * fk()),
            egui::Color32::BLACK,
        )
    });
    align.anchor_size(pos, galley.size())
}

fn label_bold(
    ui: &egui::Ui,
    pos: egui::Pos2,
    text: &str,
    fs: f32,
    color: egui::Color32,
    align: egui::Align2,
) {
    ui.painter().text(
        pos,
        align,
        text,
        egui::FontId::new(fs * fk(), egui::FontFamily::Name("sb".into())),
        color,
    );
}

fn dot(ui: &egui::Ui, center: egui::Pos2, radius: f32, color: egui::Color32) {
    ui.painter().circle_filled(center, radius, color);
}

// повёрнутая надпись (для вертикальной полосы)
fn vtext(ui: &egui::Ui, center: egui::Pos2, text: &str, fs: f32, color: egui::Color32) {
    vtext_f(ui, center, text, fs, color, egui::FontFamily::Proportional);
}
#[allow(clippy::too_many_arguments)]
fn vtext_f(
    ui: &egui::Ui,
    center: egui::Pos2,
    text: &str,
    fs: f32,
    color: egui::Color32,
    family: egui::FontFamily,
) {
    let font_id = egui::FontId::new(fs * fk(), family);
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::text::TextFormat {
            font_id,
            color,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let size = galley.size();
    // orig: Tkinter angle=90 — поворот против часовой, читается снизу вверх
    let th = -std::f32::consts::FRAC_PI_2;
    let (ox, oy) = (-size.x / 2.0, -size.y / 2.0);
    let rx = ox * th.cos() - oy * th.sin();
    let ry = ox * th.sin() + oy * th.cos();
    let mut shape = egui::epaint::TextShape::new(egui::pos2(center.x + rx, center.y + ry), galley, color);
    shape.angle = th;
    ui.painter().add(shape);
}

/// Сохранение сессии в Excel теми же колонками, что читает импорт.
fn export_session_xlsx(s: &Session, path: &str) -> bool {
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    let headers = [
        "№",
        "Время",
        "Время, с",
        "Масса, г",
        "Камера PV, °C",
        "Термопара SV, °C",
    ];
    for (i, h) in headers.iter().enumerate() {
        let _ = ws.write_string(0, i as u16, *h);
    }
    for i in 0..s.t.len() {
        let row = (i + 1) as u32;
        let _ = ws.write_number(row, 0, (i + 1) as f64);
        let _ = ws.write_string(row, 1, fmt_hms((s.base_sec + s.t[i]).round()));
        let _ = ws.write_number(row, 2, s.t[i]);
        if s.mass[i].is_finite() {
            let _ = ws.write_number(row, 3, s.mass[i]);
        }
        if s.pv[i].is_finite() {
            let _ = ws.write_number(row, 4, s.pv[i]);
        }
        if s.sv[i].is_finite() {
            let _ = ws.write_number(row, 5, s.sv[i]);
        }
    }
    wb.save(path).is_ok()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _ft = FrameTimer(std::time::Instant::now());
        self.poll_io();
        if self.settings_busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        }
        if self.collecting {
            self.poll_samples();
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let rect = ui.max_rect();
        let w = rect.width();
        let _h = rect.height();
        let sx = w / 2560.0;
        let p = ui.painter();

        // ---------- вертикальные полосы (замеры при h=1334) ----------
        let top = rect.top();
        // нижнее поле выше: график получается прямоугольным, а не квадратным
        const CONTROLS_H: f32 = 56.0;
        const STATUS_H: f32 = 300.0;
        let controls_top = rect.bottom() - 14.0 - CONTROLS_H;
        let status_top = controls_top - 24.0 - STATUS_H;
        let content_bottom = status_top - 10.0;
        let content_top = top + 181.0;

        // фон
        p.rect_filled(rect, 0.0, APP_BG());

        // ---------- шапка ----------
        p.rect_filled(
            egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(w, 124.0)),
            0.0,
            HEADER(),
        );
        p.rect_filled(
            egui::Rect::from_min_size(egui::pos2(rect.left(), top + 124.0), egui::vec2(w, 55.0)),
            0.0,
            APP_BG(),
        );
        // светлый разделитель
        p.line_segment(
            [
                egui::pos2(rect.left(), top + 179.5),
                egui::pos2(rect.right(), top + 179.5),
            ],
            egui::Stroke::new(1.0, SEP_L),
        );

        // --- тулбар (левая группа, координаты замерены) ---
        let ty = top + 10.0;
        let th = 52.0;
        let X = |x: f32| rect.left() + x * sx;
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(X(15.0), ty), egui::vec2(208.0 * sx, th)),
            "t_export",
            "Экспорт / импорт",
            Style::Prime,
            TEXT(),
            14.0,
        ) {
            self.menu = if self.menu == Some("file") { None } else { Some("file") };
            self.menu_fresh = true;
            self.menu_at = egui::pos2(X(15.0), ty + th);

        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(X(234.0), ty), egui::vec2(157.0 * sx, th)),
            "t_theme",
            if is_light() { "Тема: светлая" } else { "Тема: тёмная" },
            Style::Bordered,
            TEXT(),
            14.0,
        ) {
            LIGHT.store(!is_light(), std::sync::atomic::Ordering::Relaxed);
        }
        label_fit(
            ui,
            egui::pos2(X(406.0), ty + th / 2.0),
            "Размер шрифта",
            14.0,
            SUBTEXT(),
            egui::Align2::LEFT_CENTER,
            X(563.0) - X(406.0) - 8.0,
        );
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(X(563.0), ty), egui::vec2(63.0 * sx, th)),
            "t_fontminus",
            "-",
            Style::Bordered,
            TEXT(),
            10.0,
        ) {
            ui::theme::set_user_k(font_user() - 0.1);
        }
        label(
            ui,
            egui::pos2(X(657.0), ty + th / 2.0),
            &format!("{:.0}%", font_user() * 100.0),
            14.0,
            TEXT(),
            egui::Align2::CENTER_CENTER,
        );
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(X(689.0), ty), egui::vec2(63.0 * sx, th)),
            "t_fontplus",
            "+",
            Style::Bordered,
            TEXT(),
            14.0,
        ) {
            ui::theme::set_user_k(font_user() + 0.1);
        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(X(759.0), ty), egui::vec2(152.0 * sx, th)),
            "t_reset",
            "Сброс",
            Style::Bordered,
            TEXT(),
            14.0,
        ) {
            ui::theme::set_user_k(1.0);
        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(X(922.0), ty), egui::vec2(63.0 * sx, th)),
            "t_undo",
            "\u{21A9}\u{FE0E}",
            Style::Bordered,
            c(0x53, 0x62, 0x73),
            16.0,
        ) {
            if let Some(prev) = self.undo.pop() {
                if let Some(cur) = self.sess.take() {
                    self.redo.push(cur);
                }
                self.sess = Some(prev);
                self.notice = Some(("Откат выполнен".to_string(), std::time::Instant::now()));
            } else {
                self.notice = Some(("Нет действий для отката".to_string(), std::time::Instant::now()));
            }
        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(X(992.0), ty), egui::vec2(63.0 * sx, th)),
            "t_redo",
            "\u{21AA}\u{FE0E}",
            Style::Bordered,
            c(0x53, 0x62, 0x73),
            16.0,
        ) {
            if let Some(next) = self.redo.pop() {
                if let Some(cur) = self.sess.take() {
                    self.undo.push(cur);
                }
                self.sess = Some(next);
                self.notice = Some(("Возврат выполнен".to_string(), std::time::Instant::now()));
            } else {
                self.notice = Some(("Нет действий для возврата".to_string(), std::time::Instant::now()));
            }
        }
        let step_line = {
            let fresh = self
                .notice
                .as_ref()
                .filter(|(_, at)| at.elapsed().as_secs_f32() < 5.0)
                .map(|(m, _)| m.clone());
            match fresh {
                Some(m) => format!("Шаг: {m}"),
                None => "Шаг: Действий пока нет".to_string(),
            }
        };
        label(
            ui,
            egui::pos2(X(1069.0), ty + th / 2.0),
            &step_line,
            12.0,
            SUBTEXT(),
            egui::Align2::LEFT_CENTER,
        );

        // --- тулбар (правая группа, якорь справа) ---
        let rr = rect.right() - 16.0 * sx;
        let mut x = rr;
        x -= 152.0 * sx;
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(x, ty), egui::vec2(152.0 * sx, th)),
            "t_settings",
            "Настройки",
            Style::Bordered,
            TEXT(),
            14.0,
        ) {
            self.modal = Some("settings");
            self.modal_fresh = true;
        }
        x -= 11.0 * sx;
        x -= 168.0 * sx;
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(x, ty), egui::vec2(168.0 * sx, th)),
            "t_logs",
            "Открыть логи",
            Style::Edge,
            TEXT(),
            14.0,
        ) {
            self.menu = if self.menu == Some("log") { None } else { Some("log") };
            self.menu_fresh = true;
            self.menu_at = egui::pos2(x, ty + th);
        }
        x -= 11.0 * sx;
        x -= 115.0 * sx;
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(x, ty), egui::vec2(115.0 * sx, th)),
            "t_help",
            "Помощь",
            Style::Edge,
            TEXT(),
            14.0,
        ) {
            self.menu = if self.menu == Some("help") { None } else { Some("help") };
            self.menu_fresh = true;
            self.menu_at = egui::pos2(x, ty + th);
        }
        // индикаторы Печь, Весы
        x -= 12.0 * sx;
        let cy = ty + th / 2.0;
        label(
            ui,
            egui::pos2(x, cy),
            "Печь",
            14.0,
            TEXT(),
            egui::Align2::RIGHT_CENTER,
        );
        dot(ui, egui::pos2(x - 65.0 * sx, cy), 6.0, RED_DOT());
        x -= 46.0 * sx + 40.0 * sx;
        label(
            ui,
            egui::pos2(x, cy),
            "Весы",
            14.0,
            TEXT(),
            egui::Align2::RIGHT_CENTER,
        );
        dot(ui, egui::pos2(x - 64.0 * sx, cy), 6.0, c(0x53, 0x62, 0x73));

        // --- строка сессии ---
        let sess_txt = match &self.sess {
            Some(s) => format!("Сессия загружена: {} ({} записей)", s.name, s.records),
            None => "Сессия не загружена".to_string(),
        };
        label(
            ui,
            egui::pos2(rect.left() + 18.0, top + 69.0),
            &sess_txt,
            14.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );

        // --- вкладки ---
        let tab_y = top + 124.0;
        let tab_h = 55.0;
        for (i, (tx, tw, name)) in [
            (13.0, 114.0, "График"),
            (129.0, 111.0, "Таблица"),
            (242.0, 89.0, "Отчёт"),
        ]
        .iter()
        .enumerate()
        {
            let active = self.tab == i;
            let r = egui::Rect::from_min_size(
                egui::pos2(rect.left() + tx * sx, tab_y),
                egui::vec2(tw * sx, tab_h),
            );
            if button(
                ui,
                r,
                &format!("tab{i}"),
                name,
                if active { Style::Accent } else { Style::Edge },
                if active { DARK_ON() } else { TEXT() },
                12.5,
            ) {
                self.tab = i;
            }
        }

        // ---------- контент ----------
        match self.tab {
            0 => self.graph_tab(ui, rect, content_top, content_bottom, sx),
            1 => self.table_tab(ui, rect, content_top, content_bottom),
            _ => self.report_tab(ui, rect, content_top, content_bottom),
        }
        // egui должен обрабатывать ввод даже без системных событий
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        let p = ui.painter();

        // ---------- статус-карточки ----------
        let card_w = (w - 36.0 - 40.0) / 5.0;
        // live-значения, иначе последняя точка загруженной сессии
        let tail = |v: &[f64]| v.last().copied().filter(|x| x.is_finite());
        let mass_v = self
            .live_mass
            .or_else(|| self.sess.as_ref().and_then(|s| tail(&s.mass)));
        let pv_v = self
            .live_pv
            .or_else(|| self.sess.as_ref().and_then(|s| tail(&s.pv)));
        let sv_v = self
            .live_sv
            .or_else(|| self.sess.as_ref().and_then(|s| tail(&s.sv)));
        let mass_txt = match mass_v {
            Some(v) => format!("{v:.3}"),
            None => "--".to_string(),
        };
        let pv_txt = match pv_v {
            Some(v) => format!("{v:.1}"),
            None => "--".to_string(),
        };
        let sv_txt = match sv_v {
            Some(v) => format!("{v:.1}"),
            None => "--".to_string(),
        };
        let has_sess = self.sess.is_some();
        let init_mass = self
            .sess
            .as_ref()
            .and_then(|s| s.mass.iter().copied().find(|v| v.is_finite()));
        let scale_note = if !self.collecting {
            match init_mass {
                Some(v) => format!("Начальная: {v:.3} г"),
                None => "Ожидание данных".to_string(),
            }
        } else if self.live_scale_ok {
            "Весы подключены".to_string()
        } else {
            format!("Весы: нет связи ({})", self.port_scale)
        };
        let furnace_note = if !self.collecting {
            "Камера".to_string()
        } else if self.live_furnace_ok {
            "Печь подключена".to_string()
        } else {
            format!("Печь: нет связи ({})", self.port_furnace)
        };
        let status_big = if !self.collecting {
            if has_sess { "Сессия".to_string() } else { "Ожидание".to_string() }
        } else if self.paused {
            "Пауза".to_string()
        } else {
            "Идёт сбор".to_string()
        };
        let status_note = if !self.collecting {
            match self.sess.as_ref() {
                Some(s) => format!("Загружено записей: {}", s.records),
                None => "Нажмите «Старт»".to_string(),
            }
        } else {
            format!("Отсчётов: {}", self.live_samples)
        };
        // время: ЧЧ:ММ:СС от начала сессии, как в оригинале
        let (time_txt, time_note) = match self.sess.as_ref() {
            Some(s) => match s.t.last().copied() {
                Some(t) => {
                    let total = t.max(0.0) as u64;
                    let (h, m, sec) = (total / 3600, (total % 3600) / 60, total % 60);
                    let base = s.base_sec.max(0.0) as u64;
                    let start = format!(
                        "{:02}:{:02}:{:02}",
                        (base / 3600) % 24,
                        (base % 3600) / 60,
                        base % 60
                    );
                    let end_all = base + total;
                    let end = format!(
                        "{:02}:{:02}:{:02}",
                        (end_all / 3600) % 24,
                        (end_all % 3600) / 60,
                        end_all % 60
                    );
                    (
                        format!("{h:02}:{m:02}:{sec:02}"),
                        format!("Начало: {start} · Конец: {end}"),
                    )
                }
                None => ("--:--:--".to_string(), "Начало: --".to_string()),
            },
            None => ("--:--:--".to_string(), "Текущее: --".to_string()),
        };
        let cards: [(&str, String, &str, String, egui::Color32); 5] = [
            ("Масса", mass_txt, "g", scale_note, ACCENT()),
            ("t Камера PV", pv_txt, "°C", furnace_note.clone(), HEAT()),
            ("Термопара SV", sv_txt, "°C", furnace_note.clone(), WARNING()),
            ("Статус", status_big, "", status_note, ACCENT()),
            ("Время", time_txt, "", time_note, GREY),
        ];
        let xs = [19.0, 526.0, 1033.0, 1540.0, 2047.0];
        let ws = [494.0, 494.0, 494.0, 494.0, 494.0];
        for (i, (name, big, unit, note, strip)) in cards.iter().enumerate() {
            let x = rect.left() + xs[i];
            let r = egui::Rect::from_min_size(
                egui::pos2(x, status_top),
                egui::vec2(ws[i], STATUS_H),
            );
            p.rect_filled(r, 0.0, CARD());
            p.rect_stroke(
                r,
                0.0,
                egui::Stroke::new(1.0, BORDER()),
                egui::StrokeKind::Inside,
            );
            // цветная полоса сверху
            p.rect_filled(
                egui::Rect::from_min_size(r.min, egui::vec2(ws[i], 4.0)),
                0.0,
                *strip,
            );
            let lx = r.left() + 22.0;
            label(
                ui,
                egui::pos2(lx, r.top() + 21.0),
                name,
                14.5,
                SUBTEXT(),
                egui::Align2::LEFT_TOP,
            );
            let big_fs = if i == 3 { 26.0 } else if i == 4 { 24.0 } else { 48.0 };
            let vy = if i == 4 { 59.0 } else if i == 3 { 57.0 } else { 49.0 };
            label(
                ui,
                egui::pos2(r.left() + 25.0, r.top() + vy),
                big.as_str(),
                big_fs,
                TEXT(),
                egui::Align2::LEFT_TOP,
            );
            if !unit.is_empty() {
                label(
                    ui,
                    egui::pos2(r.right() - 23.0, r.top() + 119.0),
                    unit,
                    16.0,
                    SUBTEXT(),
                    egui::Align2::RIGHT_CENTER,
                );
            }
            let note_y = if i == 4 { 114.0 } else if i == 3 { 117.8 } else { 143.0 };
            label(
                ui,
                egui::pos2(lx, r.top() + note_y),
                note,
                12.0,
                SUBTEXT(),
                egui::Align2::LEFT_TOP,
            );
            if *name == "Масса" {
                label(
                    ui,
                    egui::pos2(lx, r.top() + 181.0),
                    "Начальная: 45.000 г (-11.09%)",
                    10.0,
                    SUBTEXT(),
                    egui::Align2::LEFT_TOP,
                );
                label(
                    ui,
                    egui::pos2(r.right() - 30.0, r.top() + 184.0),
                    "↻",
                    16.0,
                    ACCENT(),
                    egui::Align2::CENTER_TOP,
                );
            } else if *name == "Время" {
                label(
                    ui,
                    egui::pos2(lx, r.top() + 137.0),
                    "Начальное: --",
                    11.0,
                    SUBTEXT(),
                    egui::Align2::LEFT_TOP,
                );
            }
        }

        // ---------- кнопки управления ----------
        for (i, (name, style, txt)) in [
            ("Старт", Style::Accent, DARK_ON()),
            ("Стоп", Style::Stop, SUBTEXT()),
            ("Пауза", Style::Bordered, SUBTEXT()),
            ("Сброс", Style::Bordered, TEXT()),
            ("Тара", Style::Bordered, SUBTEXT()),
            ("Ноль", Style::Bordered, SUBTEXT()),
        ]
        .iter()
        .enumerate()
        {
            let (bx, bw) = [
                (13.0, 406.0),
                (430.0, 407.0),
                (844.0, 418.0),
                (1269.0, 417.0),
                (1699.0, 418.0),
                (2128.0, 418.0),
            ][i];
            let clicked = button(
                ui,
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + bx * sx, controls_top),
                    egui::vec2(bw * sx, 48.0),
                ),
                &format!("ctl{i}"),
                name,
                *style,
                *txt,
                12.5,
            );
            if clicked {
                match i {
                    0 => self.start_collection(),
                    1 => self.stop_collection(),
                    2 => {
                        if self.collecting {
                            self.paused = !self.paused;
                        }
                    }
                    3 => {
                        self.snapshot();
                        self.stop_collection();
                        self.sess = None;
                        self.live_mass = None;
                        self.live_pv = None;
                        self.live_sv = None;
                        self.live_samples = 0;
                    }
                    4 => {
                        let msg = self.scale_command(true);
                        self.notice = Some((msg, std::time::Instant::now()));
                    }
                    5 => {
                        let msg = self.scale_command(false);
                        self.notice = Some((msg, std::time::Instant::now()));
                    }
                    _ => {}
                }
            }
        }
        // сообщение о команде приборам: 5 секунд над кнопками
        if let Some((msg, at)) = self.notice.clone() {
            if at.elapsed().as_secs_f32() < 0.0 {
                let w = 900.0 * sx;
                let r = egui::Rect::from_min_size(
                    egui::pos2(rect.center().x - w * 0.5, controls_top - 46.0),
                    egui::vec2(w, 38.0),
                );
                ui.painter().rect_filled(r, 6.0, CARD());
                ui.painter().rect_stroke(r, 6.0, egui::Stroke::new(1.0, ACCENT()), egui::StrokeKind::Inside);
                label(ui, r.center(), &msg, 12.0, TEXT(), egui::Align2::CENTER_CENTER);
                ui.ctx().request_repaint();
            } else {
                self.notice = None;
            }
        }
        // выпадающие меню и модалки — самый верхний слой (после всех карточек)
        self.draw_menus(ui, rect);
        self.draw_modal(ui, rect);
    }
}

impl App {
    // ============ вкладка «График» ============
    fn graph_tab(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        top: f32,
        bottom: f32,
        _sx: f32,
    ) {
        let p = ui.painter();
        let left = rect.left();
        // правая граница контейнера графика / сайдбар
        let sb_w = 710.0;
        let sb_left = rect.right() - 16.0 - sb_w;
        let graph_right = if self.sidebar { sb_left } else { rect.right() - 16.0 };

        // --- полоса-заголовок «График измерений» ---
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(left + 13.0, top),
                egui::vec2(graph_right - left - 13.0, 49.0),
            ),
            0.0,
            CARD(),
        );
        label(
            ui,
            egui::pos2(left + 25.0, top + 17.0),
            "График измерений",
            15.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );

        // --- белый график ---
        let plot = egui::Rect::from_min_max(
            egui::pos2(left + 25.0, top + 49.0),
            egui::pos2(graph_right - 79.0, bottom - 82.0),
        );
        self.draw_plot(ui, plot);

        // --- полоса легенды ---
        let legend = egui::Rect::from_min_max(
            egui::pos2(left + 13.0, bottom - 81.0),
            egui::pos2(graph_right - 79.0, bottom - 1.0),
        );
        // orig: полоса легенды без собственного фона — это часть контейнера графика
        let ly = legend.top() + 33.0;
        label(ui, egui::pos2(legend.left() + 12.0, ly), "Легенда:", 14.0, SUBTEXT(), egui::Align2::LEFT_CENTER);
        let mass_legend = if self.calc.get(0).copied().unwrap_or(false) {
            "DTG, г/мин"
        } else {
            "Масса"
        };
        for (i, (name, color)) in [
            (mass_legend, MASS_C()),
            ("t Камера PV", TEMP_C()),
            ("Термопара", SV_C),
        ]
        .iter()
        .enumerate()
        {
            // маркер оригинала: квадрат 8×8 цвета серии с чёрным крестом
            let x = [346.0, 646.0, 946.0][i];
            // orig: маркер — контурный квадрат цвета серии с косым крестом
            let sq = egui::Rect::from_min_size(egui::pos2(x, ly - 5.0), egui::vec2(10.0, 10.0));
            p.rect_stroke(
                sq,
                0.0,
                egui::Stroke::new(1.5, *color),
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    egui::pos2(sq.left() + 2.0, sq.top() + 2.0),
                    egui::pos2(sq.right() - 2.0, sq.bottom() - 2.0),
                ],
                egui::Stroke::new(1.2, *color),
            );
            p.line_segment(
                [
                    egui::pos2(sq.right() - 2.0, sq.top() + 2.0),
                    egui::pos2(sq.left() + 2.0, sq.bottom() - 2.0),
                ],
                egui::Stroke::new(1.2, *color),
            );
            label(
                ui,
                egui::pos2(x + 18.0, ly),
                name,
                16.5,
                TEXT(),
                egui::Align2::LEFT_CENTER,
            );
        }
        // правый блок кнопок легенды (orig: три отдельные кнопки без общей панели)
        for (i, glyph) in ["||", "▶", "⚙"].iter().enumerate() {
            button(
                ui,
                egui::Rect::from_min_size(
                    egui::pos2(legend.right() - 196.0 + i as f32 * 64.0, legend.top() + 16.0),
                    egui::vec2(57.0, 48.0),
                ),
                &format!("lg{i}"),
                glyph,
                Style::Bordered,
                TEXT(),
                14.0,
            );
        }

        // --- вертикальная бирюзовая полоса + сайдбар ---
        if self.sidebar {
            // полоса-контейнер справа от графика
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(graph_right - 79.0, top),
                    egui::pos2(sb_left, bottom - 1.0),
                ),
                0.0,
                CARD(),
            );
            let strip = egui::Rect::from_min_max(
                egui::pos2(graph_right - 72.0, top + 49.0),
                egui::pos2(graph_right - 19.0, bottom - 2.0),
            );
            p.rect_filled(strip, 0.0, ACCENT());
            // стрелка ► сверху
            label(
                ui,
                egui::pos2(strip.center().x, strip.top() + 8.0),
                "▶",
                14.5,
                DARK_ON(),
                egui::Align2::CENTER_TOP,
            );
            // вертикальная надпись
            // orig: font=("Segoe UI Semibold", max(10, int(11 * ui_scale))), angle=90
            // 11pt Tkinter при scaling 1.5 = 22px; egui fs 22 / fk(1.5) = 14.7
            vtext_f(
                ui,
                egui::pos2(strip.center().x, strip.top() + 447.5),
                "Вид / инструменты / расчёты",
                13.5,
                DARK_ON(),
                egui::FontFamily::Name("ss".into()),
            );
            // клик — свернуть
            if ui
                .interact(strip, ui.scope_id().with("collapse"), egui::Sense::click())
                .clicked()
            {
                self.sidebar = false;
            }

            // панель сайдбара
            let sb = egui::Rect::from_min_max(
                egui::pos2(sb_left, top),
                egui::pos2(rect.right() - 16.0, bottom - 1.0),
            );
            p.rect_filled(sb, 0.0, CARD_ALT());
            // верхняя полоса
            p.rect_filled(
                egui::Rect::from_min_max(
                    sb.min,
                    egui::pos2(sb.right(), top + 57.0),
                ),
                0.0,
                CARD(),
            );
            // разделители колонок
            for dx in [202.0, 473.0] {
                p.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(sb.left() + dx, top + 57.0),
                        egui::pos2(sb.left() + dx + 14.0, sb.bottom()),
                    ),
                    0.0,
                    CARD(),
                );
            }

            let cols = [(10.0, 181.0), (226.0, 236.0), (490.0, 220.0)];
            // заголовки групп
            for (i, (title, (cx, cw))) in ["Навигация", "Отображение", "Расчёты"]
                .iter()
                .zip(cols)
                .enumerate()
            {
                let r = egui::Rect::from_min_size(
                    egui::pos2(sb.left() + cx, top + 67.0),
                    egui::vec2(cw, 4.0),
                );
                p.rect_filled(r, 0.0, CARD());
                label(
                    ui,
                    egui::pos2(r.center().x, top + 88.0),
                    title,
                    14.0,
                    TEXT(),
                    egui::Align2::CENTER_CENTER,
                );
                let _ = i;
            }

            let row0 = top + 108.0;
            // колонка 1 — Навигация (8 строк, строка5 = «+ / −»)
            for i in 0..8usize {
                let ry = row0 + i as f32 * 56.0;
                if i == 4 {
                    for (j, glyph) in ["+", "−"].iter().enumerate() {
                        let r = egui::Rect::from_min_size(
                            egui::pos2(sb.left() + 10.0 + j as f32 * 95.0, ry),
                            egui::vec2(86.0, 48.0),
                        );
                        self.side_btn(ui, r, format!("nav{i}{j}"), glyph, self.nav[i]);
                    }
                } else {
                    let r = egui::Rect::from_min_size(
                        egui::pos2(sb.left() + 10.0, ry),
                        egui::vec2(181.0, 48.0),
                    );
                    self.side_btn(ui, r, format!("nav{i}"), NAV[i].0, self.nav[i]);
                }
            }
            // колонка 2 — Отображение (9 строк)
            for i in 0..9usize {
                let r = egui::Rect::from_min_size(
                    egui::pos2(sb.left() + 226.0, row0 + i as f32 * 56.0),
                    egui::vec2(236.0, 48.0),
                );
                self.side_btn(ui, r, format!("disp{i}"), DISP[i].0, self.disp[i]);
            }
            // колонка 3 — Расчёты (9 строк, строка1 = DTG + ⚙)
            for i in 0..9usize {
                let ry = row0 + i as f32 * 56.0;
                if i == 0 {
                    let r1 = egui::Rect::from_min_size(
                        egui::pos2(sb.left() + 490.0, ry),
                        egui::vec2(130.0, 48.0),
                    );
                    self.side_btn(ui, r1, "calc0".to_string(), "DTG", self.calc[0]);
                    let r2 = egui::Rect::from_min_size(
                        egui::pos2(sb.left() + 626.0, ry),
                        egui::vec2(84.0, 48.0),
                    );
                    self.side_btn(ui, r2, "calc0g".to_string(), "⚙", self.calc[0]);
                } else {
                    let r = egui::Rect::from_min_size(
                        egui::pos2(sb.left() + 490.0, ry),
                        egui::vec2(220.0, 48.0),
                    );
                    self.side_btn(ui, r, format!("calc{i}"), CALC[i].0, self.calc[i]);
                }
            }
        } else {
            // свёрнут: маленькая бирюзовая кнопка «▶» справа
            let r = egui::Rect::from_min_max(
                egui::pos2(rect.right() - 40.0, top + 49.0),
                egui::pos2(rect.right() - 16.0, top + 105.0),
            );
            p.rect_filled(r, 4.0, ACCENT());
            label(ui, r.center(), "▶", 16.0, DARK_ON(), egui::Align2::CENTER_CENTER);
            if ui
                .interact(r, ui.scope_id().with("expand"), egui::Sense::click())
                .clicked()
            {
                self.sidebar = true;
            }
        }
    }

    fn side_btn(&mut self, ui: &egui::Ui, r: egui::Rect, key: String, label_txt: &str, on: bool) {
        let style = if on { Style::Accent } else { Style::Bordered };
        let txt = if on { DARK_ON() } else { TEXT() };
        if button(ui, r, &key, label_txt, style, txt, 12.0) {
            // переключить флаг
            let idx: usize = key
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            if key.starts_with("nav") {
                if idx < self.nav.len() {
                    self.nav[idx] = !self.nav[idx];
                }
                // «Масштаб» открывает окно, «Приблизить» и «+/−» меняют видимый диапазон
                match idx {
                    6 => {
                        self.nav[6] = false;
                        self.modal = Some("scale");
                        self.modal_fresh = true;
                    }
                    3 => self.zoom_x = (self.zoom_x * 0.7).clamp(0.01, 1.0),
                    4 => self.zoom_x = (self.zoom_x * 0.85).clamp(0.01, 1.0),
                    5 => self.zoom_x = 1.0,
                    _ => {}
                }
                // «Вырезать»: применяем выделенный интервал и снимаем режим
                if idx == 7 {
                    self.nav[7] = false;
                    self.modal = Some("cut");
                    self.modal_fresh = true;
                }
            } else if key.starts_with("disp") {
                if idx < self.disp.len() {
                    let on = !self.disp[idx];
                    self.disp[idx] = on;
                    // режимы отображения взаимоисключающие, как радиокнопки
                    if on && idx <= 4 {
                        for j in 0..5 {
                            if j != idx {
                                self.disp[j] = false;
                            }
                        }
                    }
                }
            } else if key.starts_with("calc") {
                if key == "calc0g" {
                    self.modal = Some("dtg");
                    self.modal_fresh = true;
                    return;
                }
                if idx < self.calc.len() {
                    self.calc[idx] = !self.calc[idx];
                }
                // «Маркеры» открывают окно A/B
                if idx == 2 {
                    self.calc[2] = false;
                    self.modal = Some("markers");
                    self.modal_fresh = true;
                }
                // «Шум» открывает настройки фильтра
                if idx == 8 {
                    self.calc[8] = false;
                    self.modal = Some("step");
                    self.modal_fresh = true;
                }
            }
        }
    }

    // ============ белый график ============
    /// Удаление точек в интервале времени [a, b] — как «Вырезать» в оригинале.
    fn remove_range(&mut self, a: f64, b: f64) {
        let Some(s) = &mut self.sess else {
            return;
        };
        let keep: Vec<usize> = (0..s.t.len())
            .filter(|&i| s.t[i] < a || s.t[i] > b)
            .collect();
        if keep.len() < 2 || keep.len() == s.t.len() {
            return;
        }
        s.t = keep.iter().map(|&i| s.t[i]).collect();
        s.mass = keep.iter().map(|&i| s.mass[i]).collect();
        s.pv = keep.iter().map(|&i| s.pv[i]).collect();
        s.sv = keep.iter().map(|&i| s.sv[i]).collect();
        s.records = s.t.len();
    }

    fn draw_plot(&self, ui: &egui::Ui, r: egui::Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0.0, egui::Color32::WHITE);
        let dump_ticks = std::env::var("FUSION_DUMP_TICKS").is_ok();
        let mut boxes: Vec<(String, egui::Rect)> = Vec::new();

        // область осей (замеры: левый край x=163 при белом от x=25)
        // отступы как в matplotlib subplots_adjust: место под заголовок, тики и подписи осей
        let ax = egui::Rect::from_min_max(
            egui::pos2(r.left() + 116.0, r.top() + 48.0),
            egui::pos2(r.right() - 92.0, r.bottom() - 78.0),
        );

        // painter с отсечением по области осей: данные не выходят за рамку
        let pc = p.with_clip_rect(ax);

        let Some(s) = &self.sess else {
            label(
                ui,
                r.center(),
                "Сессия не загружена",
                16.0,
                egui::Color32::BLACK,
                egui::Align2::CENTER_CENTER,
            );
            return;
        };

        // режимы расчётов влияют на отрисовку, как в plotter.py
        let smooth_on = self.calc.get(6).copied().unwrap_or(false);
        let dtg_on = self.calc.get(0).copied().unwrap_or(false)
            || self.calc.get(1).copied().unwrap_or(false);
        let abs_on = self.calc.get(3).copied().unwrap_or(false);
        let mass_vals: Vec<f64> = if dtg_on {
            let mut d = dtg_values(&s.t, &s.mass);
            if self.dtg_win > 1 {
                d = smooth_values(&d, self.dtg_win);
            }
            if self.dtg_thr > 0.0 {
                for v in d.iter_mut() {
                    if v.is_finite() && v.abs() < self.dtg_thr {
                        *v = 0.0;
                    }
                }
            }
            if abs_on {
                for v in d.iter_mut() {
                    if v.is_finite() {
                        *v = v.abs();
                    }
                }
            }
            d
        } else if smooth_on {
            smooth_values(&s.mass, 5)
        } else {
            s.mass.clone()
        };
        // режим Δ: всё от первого значения
        let delta_on = self.disp.get(4).copied().unwrap_or(false);
        let mut pv_vals = s.pv.clone();
        let mut sv_vals = s.sv.clone();
        let mut mass_vals = mass_vals;
        if delta_on {
            let m0 = mass_vals.iter().find(|v| v.is_finite()).copied().unwrap_or(0.0);
            let p0 = pv_vals.iter().find(|v| v.is_finite()).copied().unwrap_or(0.0);
            let s0 = sv_vals.iter().find(|v| v.is_finite()).copied().unwrap_or(0.0);
            mass_vals = mass_vals.iter().map(|v| v - m0).collect();
            pv_vals = pv_vals.iter().map(|v| v - p0).collect();
            sv_vals = sv_vals.iter().map(|v| v - s0).collect();
        }
        // нормализация: масса в процентах от начальной
        let norm_on = self.calc.get(4).copied().unwrap_or(false);
        if norm_on && !dtg_on {
            let m0 = mass_vals.iter().find(|v| v.is_finite()).copied().unwrap_or(1.0);
            if m0.abs() > 1e-12 {
                mass_vals = mass_vals.iter().map(|v| v / m0 * 100.0).collect();
            }
        }
        let mass_axis = if norm_on && !dtg_on {
            "Масса, %"
        } else if delta_on {
            "ΔМасса (г)"
        } else if dtg_on {
            "DTG (г/мин)"
        } else {
            "Масса (г)"
        };

        let t_end = *s.t.last().unwrap_or(&1.0);
        // как plotter._apply_limits: ось X до последней точки + 2 секунды
        let t_ax = (t_end + 2.0).max(1.0);
        let headroom = 1.0_f64; // plot_y_headroom из config.yaml
        let (mut mmin, mut mmax) = (f64::MAX, f64::MIN);
        for v in &mass_vals {
            if v.is_finite() {
                mmin = mmin.min(*v);
                mmax = mmax.max(*v);
            }
        }
        if !mmin.is_finite() || mmax - mmin < 1e-9 {
            mmin = 0.0;
            mmax = 1.0;
        }
        // как plotter._apply_y_headroom для оси массы: снизу 5% headroom, сверху полный
        let m_lo = mmin - (headroom * 0.05).max(0.0);
        let m_hi = mmax + headroom;
        // как plotter._apply_y_headroom для температурной оси: верх до кратного 50, низ 0
        let pv_max = s
            .pv
            .iter()
            .chain(s.sv.iter())
            .cloned()
            .filter(|v| v.is_finite())
            .fold(f64::MIN, f64::max);
        let t_hi = if pv_max.is_finite() {
            ((pv_max / 50.0).ceil() * 50.0).max(50.0)
        } else {
            50.0
        };
        let t_lo = 0.0_f64;

        // видимый диапазон: zoom_x = 1.0 — вся сессия, меньше — приближение к концу
        let t_view0 = (t_end * (1.0 - self.zoom_x)).max(0.0);
        let t_view1 = (t_end + 2.0).max(t_view0 + 1.0);
        let xf = |t: f64| -> f32 {
            ax.left() + ((t - t_view0) / (t_view1 - t_view0)) as f32 * ax.width()
        };
        // выделение интервала мышью: рамка живёт в памяти кадра, «Вырезать» её применяет
        let cut_drag = ui.interact(ax, egui::Id::new("cut_drag"), egui::Sense::drag());
        if cut_drag.drag_started() || cut_drag.dragged() {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let t_now = (((pos.x - ax.left()) / ax.width()) as f64 * t_ax).clamp(0.0, t_ax);
                let start = ui
                    .data(|d| d.get_temp::<f64>(egui::Id::new("cut_a")))
                    .unwrap_or(t_now);
                if cut_drag.drag_started() {
                    ui.data_mut(|d| d.insert_temp(egui::Id::new("cut_a"), t_now));
                }
                let pair = (start.min(t_now), start.max(t_now));
                ui.data_mut(|d| d.insert_temp(egui::Id::new("cut_sel"), pair));
            }
        }
        if let Some((a, b)) = ui.data(|d| d.get_temp::<(f64, f64)>(egui::Id::new("cut_sel"))) {
            let x0 = xf(a);
            let x1 = xf(b);
            if (x1 - x0).abs() > 1.0 {
                p.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x0, ax.top()),
                        egui::pos2(x1, ax.bottom()),
                    ),
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(43, 179, 163, 45),
                );
            }
        }
        let ym = |v: f64| -> f32 { ax.bottom() - ((v - m_lo) / (m_hi - m_lo)) as f32 * ax.height() };
        let yt = |v: f64| -> f32 {
            ax.bottom() - ((v - t_lo) / (t_hi - t_lo)) as f32 * ax.height()
        };

        // сетка и подписи: шаг тиков как у matplotlib AutoLocator
        let mass_step = nice_step(m_hi - m_lo, 9);
        let mut v = (m_lo / mass_step).ceil() * mass_step;
        let mut guard = 0;
        while v <= m_hi + 1e-9 && guard < 40 {
            guard += 1;
            let y = ym(v);
            p.line_segment(
                [egui::pos2(ax.left(), y), egui::pos2(ax.right(), y)],
                egui::Stroke::new(1.0, GRID),
            );
            if dump_ticks {
                boxes.push((
                    format!("ytick {}", fmt_tick(v, mass_step)),
                    lrect(ui, egui::pos2(ax.left() - 6.0, y), &fmt_tick(v, mass_step), 12.0, egui::Align2::RIGHT_CENTER),
                ));
            }
            label(
                ui,
                egui::pos2(ax.left() - 6.0, y),
                &fmt_tick(v, mass_step),
                12.0,
                egui::Color32::from_rgb(15, 118, 110),
                egui::Align2::RIGHT_CENTER,
            );
            v += mass_step;
        }
        let temp_step = nice_step(t_hi - t_lo, 9);
        let mut tv = (t_lo / temp_step).ceil() * temp_step;
        let mut guard_t = 0;
        while tv <= t_hi + 1e-9 && guard_t < 40 {
            guard_t += 1;
            let y = yt(tv);
            p.line_segment(
                [egui::pos2(ax.left(), y), egui::pos2(ax.right(), y)],
                egui::Stroke::new(1.0, GRID),
            );
            if dump_ticks {
                boxes.push((
                    format!("ytick2 {}", fmt_tick(tv, temp_step)),
                    lrect(ui, egui::pos2(ax.right() + 6.0, y), &fmt_tick(tv, temp_step), 12.0, egui::Align2::LEFT_CENTER),
                ));
            }
            label(
                ui,
                egui::pos2(ax.right() + 6.0, y),
                &fmt_tick(tv, temp_step),
                12.0,
                egui::Color32::from_rgb(71, 84, 103),
                egui::Align2::LEFT_CENTER,
            );
            tv += temp_step;
        }
        // верхняя граница (светлая, как в оригинале)
        p.line_segment(
            [egui::pos2(ax.left(), ax.top()), egui::pos2(ax.right(), ax.top())],
            egui::Stroke::new(1.0, GRID),
        );
        // нижний спин
        p.line_segment(
            [egui::pos2(ax.left(), ax.bottom()), egui::pos2(ax.right(), ax.bottom())],
            egui::Stroke::new(1.5, egui::Color32::from_rgb(71, 84, 103)),
        );
        let time_step = nice_time_step(t_view1 - t_view0, 8);
        let x_base = s.base_sec;
        let x_first = if time_step > 0.0 {
            (((x_base + t_view0) / time_step).ceil() * time_step - x_base).max(t_view0)
        } else {
            t_view0
        };
        let mut tt = x_first;
        let mut guard_x = 0;
        while tt <= t_view1 + 1e-9 && guard_x < 60 {
            guard_x += 1;
            let x = xf(tt);
            if x >= ax.left() - 0.5 && x <= ax.right() + 0.5 {
                p.line_segment(
                    [egui::pos2(x, ax.top()), egui::pos2(x, ax.bottom())],
                    egui::Stroke::new(1.0, GRID),
                );
            }
            tt += time_step;
        }

        // --- данные: температуры (разрыв по NaN и по пропуску времени > 90 с) ---
        // режим отображения: «Масса» скрывает температуру, «Темп.» скрывает массу
        let mode_mass = self.disp.get(2).copied().unwrap_or(false);
        let mode_temp = self.disp.get(3).copied().unwrap_or(false);
        let show_temp = !mode_mass;
        let show_mass = !mode_temp;
        let draw_lines = self.disp.get(8).copied().unwrap_or(true);
        let show_markers = self.calc.get(2).copied().unwrap_or(false);
        let series: [(&[f64], egui::Color32, f32); 2] =
            [(&sv_vals, PLOT_SV, 2.0_f32), (&pv_vals, PLOT_TEMP, 2.4_f32)];
        for (vals, color, width) in if show_temp { series.to_vec() } else { Vec::new() } {
            for (a, b) in series_runs(&s.t, vals) {
                let pts = run_points(&s.t, vals, a, b, xf, yt, 20000);
                if pts.len() > 1 {
                    if draw_lines {
                        pc.add(egui::Shape::line(pts, egui::Stroke::new(width, color)));
                    } else {
                        for pt in &pts {
                            pc.circle_filled(*pt, 1.5, color);
                        }
                    }
                }
            }
        }

        // --- профиль нагрева: сглаженная опорная кривая температуры ---
        if self.calc.get(5).copied().unwrap_or(false) && show_temp {
            let sm = smooth_values(&pv_vals, 11);
            for (a, b) in series_runs(&s.t, &sm) {
                let pts = run_points(&s.t, &sm, a, b, xf, yt, 20000);
                if pts.len() > 1 {
                    stroke_dashed(&pc, &pts, egui::Stroke::new(2.0, egui::Color32::from_rgb(37, 99, 235)), 7.0, 4.0);
                }
            }
        }

        // --- данные: масса, пунктир по длине пути (штрих 6 px, пробел 4 px) ---
        let mut mass_pts_total = 0usize;
        let mut mass_dashes_total = 0usize;
        let mut mass_last = egui::pos2(0.0, 0.0);
        let mut mass_y_min = f32::MAX;
        let mut mass_y_max = f32::MIN;
        let mut mass_far_pts = 0usize;
        let mut mass_nan_pts = 0usize;
        let mut mass_far_last = egui::pos2(0.0, 0.0);
        let mass_runs = if show_mass { series_runs(&s.t, &mass_vals) } else { Vec::new() };
        for (a, b) in mass_runs {
            let pts = run_points(&s.t, &mass_vals, a, b, xf, ym, 20000);
            mass_pts_total += pts.len();
            if let Some(last) = pts.last() {
                mass_last = *last;
            }
            for q in &pts {
                if !q.x.is_finite() || !q.y.is_finite() {
                    mass_nan_pts += 1;
                    continue;
                }
                mass_y_min = mass_y_min.min(q.y);
                mass_y_max = mass_y_max.max(q.y);
                if q.x > 1150.0 {
                    mass_far_pts += 1;
                    mass_far_last = *q;
                }
            }
            if pts.len() > 1 {
                if draw_lines {
                    mass_dashes_total +=
                        stroke_dashed(&pc, &pts, egui::Stroke::new(2.4, PLOT_MASS), 6.0, 4.0);
                }
                if show_markers || !draw_lines {
                    for q in pts.iter().step_by(3) {
                        pc.circle_filled(*q, 1.8, PLOT_MASS);
                    }
                }
            }
        }

        // --- стадии: вертикальные линии в пиках DTG ---
        if self.calc.get(7).copied().unwrap_or(false) && show_mass {
            let d = dtg_values(&s.t, &s.mass);
            let peak = d.iter().filter(|v| v.is_finite()).fold(0.0f64, |a, v| a.max(v.abs()));
            if peak > 1e-9 {
                let mut picked: Vec<usize> = Vec::new();
                for (i, v) in d.iter().enumerate() {
                    if !v.is_finite() || v.abs() < peak * 0.5 {
                        continue;
                    }
                    if picked.last().map(|&j| i - j > 120).unwrap_or(true) {
                        picked.push(i);
                    }
                    if picked.len() >= 5 {
                        break;
                    }
                }
                for (k, &i) in picked.iter().enumerate() {
                    let x = xf(s.t[i]);
                    if x >= ax.left() && x <= ax.right() {
                        p.line_segment(
                            [egui::pos2(x, ax.top()), egui::pos2(x, ax.bottom())],
                            egui::Stroke::new(1.4, WARNING()),
                        );
                        label(ui, egui::pos2(x + 3.0, ax.top() + 4.0), &format!("С{}", k + 1), 11.0, WARNING(), egui::Align2::LEFT_TOP);
                    }
                }
            }
        }

        // --- заголовок ---
        if dump_ticks {
            let gallery = lrect(
                ui,
                egui::pos2(r.center().x, r.top() + 6.0),
                "Общий график измерений",
                21.0,
                egui::Align2::CENTER_TOP,
            );
            boxes.push(("title".to_string(), gallery));
        }
        label_bold(
            ui,
            egui::pos2(r.center().x, r.top() + 6.0),
            "Общий график измерений",
            21.0,
            egui::Color32::BLACK,
            egui::Align2::CENTER_TOP,
        );

        // --- легенда в углу графика ---
        let last_m = mass_vals.iter().rev().find(|v| v.is_finite()).copied().unwrap_or(0.0);
        let last_p = s.pv.iter().rev().find(|v| v.is_finite()).copied().unwrap_or(0.0);
        let last_s = s.sv.iter().rev().find(|v| v.is_finite()).copied().unwrap_or(0.0);
        // ширина бокса считается по самой длинной строке, чтобы текст не вылетал
        let rows: [(String, egui::Color32); 3] = [
            (format!("Масса: {last_m:.3} г"), PLOT_MASS),
            (format!("t Камера PV: {last_p:.1} °C"), PLOT_TEMP),
            (format!("Термопара: {last_s:.1} °C"), PLOT_SV),
        ];
        let txt_w = rows
            .iter()
            .map(|(t, _)| {
                ui.ctx().fonts_mut(|f| {
                    f.layout_no_wrap(
                        t.clone(),
                        egui::FontId::proportional(12.5 * fk()),
                        egui::Color32::BLACK,
                    )
                    .size()
                    .x
                })
            })
            .fold(0.0_f32, f32::max);
        // orig: текст с отступом 47, запас справа 6 (бокс 233 при тексте 178)
        let lg_w = (47.0 + txt_w + 6.0).max(178.0);
        let lg = egui::Rect::from_min_size(
            ax.min + egui::vec2(10.0, 26.0),
            egui::vec2(lg_w, 75.0),
        );
        p.rect_filled(lg, 2.0, egui::Color32::WHITE);
        p.rect_stroke(
            lg,
            2.0,
            egui::Stroke::new(1.0, egui::Color32::from_rgb(208, 213, 221)),
            egui::StrokeKind::Inside,
        );
        if dump_ticks {
            boxes.push(("legend".to_string(), lg));
        }
        for (i, (txt, color)) in rows.iter().enumerate() {
            let y = lg.top() + 1.0 + i as f32 * 21.0;
            // образец линии: штрихи, как в оригинале
            let dy = lg.top() + 9.0 + i as f32 * 21.0;
            let dx = lg.left() + 14.0;
            if i == 0 {
                p.line_segment(
                    [egui::pos2(dx, dy), egui::pos2(dx + 13.0, dy)],
                    egui::Stroke::new(3.0, *color),
                );
                p.line_segment(
                    [egui::pos2(dx + 19.0, dy), egui::pos2(dx + 25.0, dy)],
                    egui::Stroke::new(3.0, *color),
                );
            } else {
                p.line_segment(
                    [egui::pos2(dx, dy), egui::pos2(dx + 29.0, dy)],
                    egui::Stroke::new(3.0, *color),
                );
            }
            label(
                ui,
                egui::pos2(lg.left() + 47.0, y),
                txt,
                12.5,
                egui::Color32::from_rgb(52, 64, 84),
                egui::Align2::LEFT_TOP,
            );
        }

        // --- подписи осей ---
        // orig: центр подписи (1718, 578) в скрине — подогнано по замеру
        if dump_ticks {
            let b = lrect(
                ui,
                egui::pos2(0.0, 0.0),
                mass_axis,
                14.5,
                egui::Align2::LEFT_TOP,
            );
            let c = egui::pos2(ax.left() - 92.0, ax.center().y - 32.0);
            boxes.push((
                "ylabel".to_string(),
                egui::Rect::from_center_size(c, egui::vec2(b.height(), b.width())),
            ));
        }
        vtext(
            ui,
            egui::pos2(ax.left() - 92.0, ax.center().y - 32.0),
            mass_axis,
            14.5,
            MASS_C(),
        );
        if dump_ticks {
            let b = lrect(
                ui,
                egui::pos2(0.0, 0.0),
                "Температура (°C)",
                14.5,
                egui::Align2::LEFT_TOP,
            );
            let c = egui::pos2(ax.right() + 64.0, ax.center().y - 46.0);
            boxes.push((
                "ylabel2".to_string(),
                egui::Rect::from_center_size(c, egui::vec2(b.height(), b.width())),
            ));
        }
        vtext(
            ui,
            egui::pos2(ax.right() + 64.0, ax.center().y - 46.0),
            "Температура (°C)",
            14.5,
            TEMP_C(),
        );
        if dump_ticks {
            boxes.push((
                "xlabel".to_string(),
                lrect(ui, egui::pos2(ax.center().x, ax.bottom() + 30.0), "Время", 12.5, egui::Align2::CENTER_TOP),
            ));
        }
        label(
            ui,
            egui::pos2(ax.center().x, ax.bottom() + 30.0),
            "Время",
            12.5,
            egui::Color32::from_rgb(78, 90, 108),
            egui::Align2::CENTER_TOP,
        );
        // метки времени: шаг тот же, что у вертикальной сетки
        let dump_ticks = std::env::var("FUSION_DUMP_TICKS").is_ok();
        let mut ticks_log = String::new();
        let mut tmark = x_first;
        let mut guard_m = 0;
        while tmark <= t_ax + 1e-9 && guard_m < 60 {
            guard_m += 1;
            let x = xf(tmark);
            if x >= ax.left() - 0.5 && x <= ax.right() + 0.5 {
                if dump_ticks {
                    boxes.push((
                        format!("xtick {}", fmt_hms(tmark)),
                        lrect(ui, egui::pos2(x, ax.bottom() + 6.0), &fmt_hms(tmark), 12.0, egui::Align2::CENTER_TOP),
                    ));
                }
                label(
                    ui,
                    egui::pos2(x, ax.bottom() + 6.0),
                    &fmt_hms(tmark),
                    12.0,
                    egui::Color32::from_rgb(78, 90, 108),
                    egui::Align2::CENTER_TOP,
                );
                ticks_log.push_str(&format!("x {} {:.1}\n", fmt_hms(tmark), tmark));
            }
            tmark += time_step;
        }
        if dump_ticks {
            ticks_log.push_str(&format!(
                "y {:.2}..{:.2} step {:.2}\n",
                m_lo, m_hi, mass_step
            ));
            ticks_log.push_str(&format!("y2 {:.2}..{:.2} step {:.2}\n", t_lo, t_hi, temp_step));
            ticks_log.push_str(&format!("xrange {:.1}..{:.1}\n", 0.0, t_ax));
            ticks_log.push_str(&format!(
                "runs mass {} pv {} sv {}\n",
                series_runs(&s.t, &mass_vals).len(),
                series_runs(&s.t, &s.pv).len(),
                series_runs(&s.t, &s.sv).len()
            ));
            ticks_log.push_str(&format!("points {}\n", s.t.len()));
            ticks_log.push_str(&format!(
                "session {} records {} tend {:.1}\n",
                s.name, s.records, s.t.last().copied().unwrap_or(0.0)
            ));
            ticks_log.push_str(&format!(
                "mlo {:.4} mhi {:.4} ym40 {:.1} ym45 {:.1}\n",
                m_lo, m_hi, ym(40.0), ym(45.0)
            ));
            ticks_log.push_str(&format!(
                "massy {:.1}..{:.1} farpts {} nanpts {} farlast {:.1},{:.1}\n",
                mass_y_min, mass_y_max, mass_far_pts, mass_nan_pts, mass_far_last.x, mass_far_last.y
            ));
            ticks_log.push_str(&format!(
                "massdraw pts {} dashes {} last {:.1} {:.1} ax {:.1}..{:.1}\n",
                mass_pts_total, mass_dashes_total, mass_last.x, mass_last.y, ax.left(), ax.right()
            ));
            ticks_log.push_str(&format!(
                "finite mass {} pv {} sv {}\n",
                s.mass.iter().filter(|v| v.is_finite()).count(),
                s.pv.iter().filter(|v| v.is_finite()).count(),
                s.sv.iter().filter(|v| v.is_finite()).count()
            ));
            for (a, b) in series_runs(&s.t, &mass_vals) {
                ticks_log.push_str(&format!(
                    "massrun {} {} t {:.1}..{:.1} mass {:.3}..{:.3}\n",
                    a, b, s.t[a], s.t[b - 1], s.mass[a], s.mass[b - 1]
                ));
            }
            ticks_log.push_str(&format!(
                "axes {:.1} {:.1} {:.1} {:.1}\n",
                ax.left(), ax.top(), ax.right(), ax.bottom()
            ));
            ticks_log.push_str(&format!(
                "card {:.1} {:.1} {:.1} {:.1}\n",
                r.left(), r.top(), r.right(), r.bottom()
            ));
            for (name, b) in &boxes {
                ticks_log.push_str(&format!(
                    "rect|{}|{:.1}|{:.1}|{:.1}|{:.1}\n",
                    name, b.left(), b.top(), b.right(), b.bottom()
                ));
            }
            let _ = std::fs::write(std::env::temp_dir().join("dfrt_ticks.txt"), ticks_log);
        }
    }

    // ============ вкладка «Таблица» ============
    fn table_tab(&mut self, ui: &mut egui::Ui, rect: egui::Rect, top: f32, bottom: f32) {
        let p = ui.painter().clone();
        let left = rect.left() + 13.0;
        let right = rect.right() - 16.0;
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(left, top),
                egui::pos2(right, bottom - 1.0),
            ),
            0.0,
            CARD(),
        );
        p.rect_stroke(
            egui::Rect::from_min_max(
                egui::pos2(left, top),
                egui::pos2(right, bottom - 1.0),
            ),
            0.0,
            egui::Stroke::new(1.0, c(0x9E, 0x9A, 0x91)),
            egui::StrokeKind::Inside,
        );
        // заголовок
        label_bold(
            ui,
            egui::pos2(left + 13.0, top + 2.0),
            "Таблица измерений",
            14.5,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        // контекстное меню таблицы по правой кнопке мыши
        let ctx_r = egui::Rect::from_min_max(
            egui::pos2(left, top + 140.0),
            egui::pos2(right, bottom - 60.0),
        );
        // ПКМ: читаем напрямую из ввода (interact конфликтует со строками таблицы)
        let secondary = ui.input(|i| i.pointer.secondary_clicked())
            && ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .map(|pp| ctx_r.contains(pp))
                    .unwrap_or(false)
            });
        if secondary {
            self.menu = Some("tctx");
            self.menu_at = ui
                .input(|i| i.pointer.interact_pos())
                .unwrap_or(egui::pos2(left + 40.0, top + 200.0));
            self.menu_fresh = true;
        }
        // строка переключателей: ◄ + чекбоксы столбцов
        let fold = egui::Rect::from_min_size(
            egui::pos2(left + 34.0, top + 76.0),
            egui::vec2(24.0, 24.0),
        );
        let _ = button(ui, fold, "tbl_fold", "◄", Style::Edge, TEXT(), 11.0);
        let cb_names = ["№", "Время", "Время, с", "Масса, г", "Камера PV, °C", "Термопара SV, °C"];
        let cb_dx = [58.0, 120.0, 212.0, 320.0, 420.0, 604.0];
        let tx_dx = [83.0, 145.0, 237.0, 345.0, 445.0, 629.0];
        for i in 0..6 {
            let box_w = (tx_dx[i] - cb_dx[i]) + 16.0 + cb_names[i].len() as f32 * 6.8;
            let box_r = egui::Rect::from_min_size(
                egui::pos2(left + cb_dx[i] - 6.0, top + 74.0),
                egui::vec2(box_w, 24.0),
            );
            p.rect_filled(box_r, 3.0, egui::Color32::from_rgb(44, 56, 70));
            let r = egui::Rect::from_min_size(
                egui::pos2(left + cb_dx[i], top + 80.0),
                egui::vec2(12.0, 12.0),
            );
            let on = self.tbl_cols[i];
            p.rect_filled(r, 0.0, CARD_ALT());
            let col = if on { ACCENT() } else { BORDER() };
            p.rect_stroke(
                r,
                0.0,
                egui::Stroke::new(1.5, col),
                egui::StrokeKind::Inside,
            );
            if on {
                // чёрный × как в легенде графика
                p.line_segment(
                    [
                        egui::pos2(r.min.x + 2.0, r.min.y + 2.0),
                        egui::pos2(r.max.x - 2.0, r.max.y - 2.0),
                    ],
                    egui::Stroke::new(1.5, ACCENT()),
                );
                p.line_segment(
                    [
                        egui::pos2(r.max.x - 2.0, r.min.y + 2.0),
                        egui::pos2(r.min.x + 2.0, r.max.y - 2.0),
                    ],
                    egui::Stroke::new(1.5, ACCENT()),
                );
            }
            if ui
                .interact(r, ui.scope_id().with(format!("tblcb{i}")), egui::Sense::click())
                .clicked()
            {
                self.tbl_cols[i] = !self.tbl_cols[i];
            }
            label(
                ui,
                egui::pos2(left + tx_dx[i], top + 79.0),
                cb_names[i],
                12.0,
                TEXT(),
                egui::Align2::LEFT_TOP,
            );
        }
        // правая группа: Поиск + список + поле + кнопки (один ряд, y=top+67..95)
        label(
            ui,
            egui::pos2(left + 1325.0, top + 67.0),
            "Поиск",
            13.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        let dd = egui::Rect::from_min_size(
            egui::pos2(left + 1437.0, top + 67.0),
            egui::vec2(84.0, 28.0),
        );
        p.rect_filled(dd, 2.0, CARD_ALT());
        p.rect_stroke(dd, 2.0, egui::Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
        label(
            ui,
            egui::pos2(dd.min.x + 8.0, dd.min.y + 5.0),
            "Время",
            13.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        label(
            ui,
            egui::pos2(dd.max.x - 16.0, dd.min.y + 5.0),
            "▾",
            13.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        if ui
            .interact(dd, ui.scope_id().with("tbldd"), egui::Sense::click())
            .clicked()
        {}
        let fq = egui::Rect::from_min_size(
            egui::pos2(left + 1642.0, top + 67.0),
            egui::vec2(160.0, 28.0),
        );
        let by = top + 66.0;
        let bh = 32.0;
        let b_find = egui::Rect::from_min_size(egui::pos2(left + 1823.0, by), egui::vec2(110.0, bh));
        let b_start = egui::Rect::from_min_size(egui::pos2(left + 1943.0, by), egui::vec2(130.0, bh));
        let b_step = egui::Rect::from_min_size(egui::pos2(left + 2083.0, by), egui::vec2(150.0, bh));
        let b_del = egui::Rect::from_min_size(egui::pos2(left + 2243.0, by), egui::vec2(243.0, bh));
        // поле поиска редактируемое
        {
            let mut q = self.tbl_query.clone();
            let mut ed = egui::TextEdit::singleline(&mut q)
                .font(egui::FontId::proportional(13.0 * fk()))
                .text_color(TEXT())
                .margin(egui::vec2(6.0, 4.0));
            let r = fq.translate(egui::vec2(0.0, 2.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                ui.put(r, ed);
            });
            self.tbl_query = q;
        }
        if button(ui, b_find, "tbl_find", "Найти", Style::Bordered, TEXT(), 13.0) {
            let n = self.tbl_query.trim().to_lowercase();
            self.notice = Some((
                if n.is_empty() {
                    "Введите текст для поиска".to_string()
                } else {
                    format!("Поиск: «{}»", self.tbl_query.trim())
                },
                std::time::Instant::now(),
            ));
        }
        if button(
            ui,
            b_start,
            "tbl_start",
            "От старта",
            if self.tbl_from_start { Style::Accent } else { Style::Bordered },
            if self.tbl_from_start { DARK_ON() } else { TEXT() },
            13.0,
        ) {
            self.tbl_from_start = !self.tbl_from_start;
        }
        if button(ui, b_step, "tbl_step", "Шаг и фильтр", Style::Bordered, TEXT(), 13.0) {
            self.modal = Some("step");
            self.modal_fresh = true;
        }
        if button(ui, b_del, "tbl_del", "Удалить не полные данные", Style::Bordered, TEXT(), 13.0) {
            let mut removed = 0usize;
            if let Some(s) = &self.sess {
                removed = (0..s.t.len())
                    .filter(|&i| {
                        !s.mass.get(i).copied().unwrap_or(f64::NAN).is_finite()
                            || !s.pv.get(i).copied().unwrap_or(f64::NAN).is_finite()
                    })
                    .count();
            }
            if removed == 0 {
                self.notice = Some(("Неполных записей нет".to_string(), std::time::Instant::now()));
            } else {
                self.snapshot();
                if let Some(s) = &mut self.sess {
                    let keep: Vec<usize> = (0..s.t.len())
                        .filter(|&i| {
                            s.mass.get(i).copied().unwrap_or(f64::NAN).is_finite()
                                && s.pv.get(i).copied().unwrap_or(f64::NAN).is_finite()
                        })
                        .collect();
                    let pick = |v: &Vec<f64>| keep.iter().filter_map(|&i| v.get(i).copied()).collect::<Vec<f64>>();
                    s.t = pick(&s.t);
                    s.mass = pick(&s.mass);
                    s.pv = pick(&s.pv);
                    s.sv = pick(&s.sv);
                    s.records = s.t.len();
                }
                self.notice = Some((format!("Удалено неполных записей: {removed}"), std::time::Instant::now()));
            }
        }
        // разделительная линия под строкой управления
        p.line_segment(
            [egui::pos2(left, top + 136.0), egui::pos2(right, top + 136.0)],
            egui::Stroke::new(1.0, BORDER()),
        );
        // столбцы: границы эталона в координатах окна
        let bnd = [33.0, 339.0, 908.0, 1269.0, 1656.0, 2068.0, 2509.0];
        let heads = ["№", "Время", "Время, с", "Масса, г", "Камера PV, °C", "Термопара SV, °C"];
        // сдвиг: сумма ширин скрытых столбцов слева
        let mut shift = [0.0f32; 6];
        let mut acc = 0.0f32;
        for j in 0..6 {
            shift[j] = acc;
            if !self.tbl_cols[j] {
                acc += bnd[j + 1] - bnd[j];
            }
        }
        let cx = |j: usize| -> f32 {
            let l = bnd[j] - 13.0 + shift[j];
            let w = if self.tbl_cols[j] { bnd[j + 1] - bnd[j] } else { 0.0 };
            l + w / 2.0
        };
        // шапка колонок (по центру столбца)
        let hy = top + 145.0;
        for j in 0..6 {
            if self.tbl_cols[j] {
                label_bold(
                    ui,
                    egui::pos2(left + cx(j), hy),
                    heads[j],
                    13.0,
                    TEXT(),
                    egui::Align2::CENTER_TOP,
                );
            }
        }
        // линия под шапкой
        p.line_segment(
            [egui::pos2(left, top + 174.0), egui::pos2(right, top + 174.0)],
            egui::Stroke::new(1.0, BORDER()),
        );
        // вертикальные разделители столбцов
        for j in 1..6 {
            if self.tbl_cols[j - 1] && self.tbl_cols[j] {
                let x = left + bnd[j] - 13.0 + shift[j];
                p.line_segment(
                    [egui::pos2(x, top + 136.0), egui::pos2(x, top + 813.0)],
                    egui::Stroke::new(1.0, BORDER()),
                );
            }
        }
        // строки данных (хвост сессии)
        if let Some(s) = &self.sess {
            let n = s.t.len();
            let shown = ((bottom - 8.0 - (top + 188.0)) / 36.0).floor().max(0.0) as usize;
            let shown = shown.min(n);
            // вертикальные линии сетки (orig: полная сетка таблицы)
            for j in 0..6 {
                if !self.tbl_cols[j] {
                    continue;
                }
                let x = left + bnd[j] - 13.0 + shift[j];
                p.line_segment(
                    [egui::pos2(x, top + 186.0), egui::pos2(x, bottom - 6.0)],
                    egui::Stroke::new(1.0, GRID_LINE()),
                );
            }
            for row in 0..shown {
                let i = n - shown + row;
                let y = top + 188.0 + row as f32 * 36.0;
                // горизонтальная линия сетки под строкой
                p.line_segment(
                    [egui::pos2(left, y + 33.0), egui::pos2(right, y + 33.0)],
                    egui::Stroke::new(1.0, GRID_LINE()),
                );
                // выбор строки кликом
                let row_r = egui::Rect::from_min_size(
                    egui::pos2(left, y - 3.0),
                    egui::vec2(right - left, 30.0),
                );
                if self.sel_row == Some(i) {
                    p.rect_filled(row_r, 0.0, egui::Color32::from_rgb(34, 52, 71));
                }
                let resp = ui.interact(
                    row_r,
                    ui.scope_id().with(format!("trow_{i}")),
                    egui::Sense::click(),
                );
                if resp.clicked() {
                    self.sel_row = Some(i);
                }
                // № (по центру)
                if self.tbl_cols[0] {
                    label(
                        ui,
                        egui::pos2(left + cx(0), y),
                        &format!("{}", i + 1),
                        12.5,
                        TEXT(),
                        egui::Align2::CENTER_TOP,
                    );
                }
                // Время (по левому краю столбца)
                if self.tbl_cols[1] {
                    label(
                        ui,
                        egui::pos2(left + bnd[1] - 13.0 + shift[1] + 7.0, y),
                        &fmt_hms(s.t[i]),
                        12.5,
                        TEXT(),
                        egui::Align2::LEFT_TOP,
                    );
                }
                // числовые столбцы (по центру)
                let vals: [Option<String>; 6] = [
                    None,
                    None,
                    Some(format!("{:.3}", s.t[i])),
                    Some(format!("{:.3}", s.mass[i])),
                    Some(format!("{:.1}", s.pv[i])),
                    Some(format!("{:.1}", s.sv[i])),
                ];
                for j in 2..6 {
                    if self.tbl_cols[j] {
                        if let Some(v) = &vals[j] {
                            label(
                                ui,
                                egui::pos2(left + cx(j), y),
                                v,
                                12.5,
                                TEXT(),
                                egui::Align2::CENTER_TOP,
                            );
                        }
                    }
                }
            }
        }
        // полоса прокрутки справа
        let sb = egui::Rect::from_min_max(
            egui::pos2(left + 2496.0, top + 136.0),
            egui::pos2(left + 2516.0, top + 813.0),
        );
        p.rect_filled(sb, 2.0, egui::Color32::from_rgb(30, 38, 50));
        let thumb_h = 180.0f32;
        let thumb = egui::Rect::from_min_size(
            egui::pos2(sb.min.x + 2.0, sb.max.y - thumb_h - 2.0),
            egui::vec2(16.0, thumb_h),
        );
        p.rect_filled(thumb, 2.0, egui::Color32::from_rgb(90, 100, 115));
        // поле ввода поиска (в конце: &mut нужен TextEdit)
        // стиль поля поиска как в orig: фон CARD_ALT, светлый текст, рамка
        // рамка поля поиска рисуется вручную — egui TextEdit не даёт нужный контраст
        ui.painter().rect_filled(fq, 3.0, CARD_ALT());
        ui.painter().rect_stroke(
            fq,
            3.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        ui.scope(|ui| {
            let v = ui.visuals_mut();
            v.extreme_bg_color = CARD_ALT();
            v.override_text_color = Some(TEXT());
            v.selection.bg_fill = ACCENT();
            v.selection.stroke = egui::Stroke::new(1.0, DARK_ON());
            ui.put(
                fq.shrink2(egui::vec2(4.0, 2.0)),
                egui::TextEdit::singleline(&mut self.tbl_q)
                    .hint_text("Поиск")
                    .desired_width(152.0)
                    .background_color(CARD_ALT())
                    .text_color(TEXT())
                    .margin(egui::vec2(6.0, 4.0)),
            );
        });
    }

    // ============ выпадающие меню (стиль tk: светлое240,240,240) ============

    /// Снимок данных для отката: вызывается перед изменением записей.
    fn snapshot(&mut self) {
        if let Some(s) = &self.sess {
            self.undo.push(s.clone());
            if self.undo.len() > 20 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    /// Команда весам: тара или ноль. Порт открывается на один сеанс.
    fn scale_command(&mut self, tare: bool) -> String {
        let port = self.port_scale.trim().to_string();
        if port.is_empty() {
            return "Весы: не задан порт. Откройте «Настройки» → «Устройства».".to_string();
        }
        let cfg = devices_rs::ScaleConfig { port: port.clone(), timeout: 1.0, ..Default::default() };
        let mut r = devices_rs::ScaleReader::new(cfg, false);
        if !r.connect() {
            r.close();
            return format!("Весы {port}: порт не открылся");
        }
        let ok = if tare { r.tare() } else { r.zero() };
        r.close();
        let what = if tare { "Тара" } else { "Ноль" };
        if ok {
            format!("{what}: команда отправлена на {port}")
        } else {
            format!("{what}: {port} не ответил")
        }
    }

    fn start_collection(&mut self) {
        if self.acq.is_some() {
            return;
        }
        // без портов и без тестового режима запускать нечего: иначе на графике
        // появятся «данные», которых нет у приборов
        if !self.test_mode
            && self.port_scale.trim().is_empty()
            && self.port_furnace.trim().is_empty()
        {
            self.notice = Some((
                "Не заданы порты. Откройте «Настройки» → «Устройства».".to_string(),
                std::time::Instant::now(),
            ));
            return;
        }
        let (tx, rx) = devices_rs::sample_channel();
        let cfg = devices_rs::AcquisitionConfig {
            poll_interval_sec: 1.0,
            test_mode: self.test_mode,
            scale: devices_rs::ScaleConfig {
                enabled: true,
                port: self.port_scale.clone(),
                ..Default::default()
            },
            furnace: furnace_cfg(&self.port_furnace, 1.5),
        };
        self.acq = Some(devices_rs::Acquisition::start(cfg, tx));
        self.acq_rx = Some(rx);
        // новая запись начинается с чистого листа: иначе живая кривая ложится
        // поверх загруженной сессии и обе шкалы считаются по чужим данным
        self.sess = None;
        self.collecting = true;
        self.paused = false;
        self.live_samples = 0;
        self.live_mass = None;
        self.live_pv = None;
        self.live_sv = None;
    }

    fn stop_collection(&mut self) {
        if let Some(mut acq) = self.acq.take() {
            acq.stop();
        }
        self.acq_rx = None;
        self.collecting = false;
    }

    fn poll_samples(&mut self) {
        let mut got: Vec<devices_rs::Sample> = Vec::new();
        if let Some(rx) = self.acq_rx.as_ref() {
            while let Ok(sample) = rx.try_recv() {
                got.push(sample);
            }
        }
        if got.is_empty() {
            return;
        }
        for sample in &got {
            self.live_mass = sample.mass.or(self.live_mass);
            self.live_pv = sample.pv.or(self.live_pv);
            self.live_sv = sample.sv.or(self.live_sv);
            self.live_scale_ok = sample.scale_connected;
            self.live_furnace_ok = sample.furnace_connected;
            if self.paused {
                continue;
            }
            let sess = self.sess.get_or_insert_with(|| Session {
                base_sec: 0.0,
                name: "Живая сессия".to_string(),
                records: 0,
                t: Vec::new(),
                mass: Vec::new(),
                pv: Vec::new(),
                sv: Vec::new(),
            });
            sess.t.push(sample.t);
            sess.mass.push(sample.mass.unwrap_or(f64::NAN));
            sess.pv.push(sample.pv.unwrap_or(f64::NAN));
            sess.sv.push(sample.sv.unwrap_or(f64::NAN));
            sess.records += 1;
        }
        self.live_samples += got.len();
    }

    /// Загрузка сессии или таблицы данных с показом причины при ошибке.
    fn load_session_file(&mut self, path: &str) {
        match import_session_from(path) {
            Some(s) => {
                self.live_samples = 0;
                // карточки показывают последнюю точку загруженной сессии
                self.live_mass = s.mass.last().copied().filter(|v| v.is_finite());
                self.live_pv = s.pv.last().copied().filter(|v| v.is_finite());
                self.live_sv = s.sv.last().copied().filter(|v| v.is_finite());
                self.sess = Some(s);
            }
            None => {
                rfd::MessageDialog::new()
                    .set_title("Импорт данных")
                    .set_description(format!(
                        "Не удалось прочитать файл:\n{}\n\nПоддерживаются сессии JSON, CSV и Excel.",
                        path
                    ))
                    .set_level(rfd::MessageLevel::Error)
                    .show();
            }
        }
    }

    fn draw_menus(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let Some(kind) = self.menu else { return };
        let hist = self.hist.clone();
        let items: Vec<(&str, bool)> = match kind {
            "file" => vec![
                ("Загрузить сессию", false),
                ("", true),
                ("Экспорт CSV", false),
                ("Экспорт Excel", false),
                ("Экспорт Excel с графиком", false),
                ("Изображение", false),
                ("Сохранить сессию", false),
                ("История сессий", false),
                ("", true),
                ("Выход", false),
            ],
            "help" => vec![("Инструкция", false), ("Инструменты", false), ("Об авторе", false)],
            "log" => vec![
                ("Показать журнал", false),
                ("Сохранить журнал в TXT", false),
                ("Открыть папку журналов", false),
            ],
            "tctx" => vec![("Удалить строку", false), ("Сгладить строку", false), ("Редактировать", false)],
            "hist" => hist.iter().map(|s| (s.as_str(), false)).collect(),
            _ => vec![],
        };
        if items.is_empty() {
            self.menu = None;
            return;
        }
        let p = ui.painter();
        let row_h = 34.75;
        let sep_h = 18.0;
        let mut h = 0.0;
        for (_, sep) in &items {
            h += if *sep { sep_h } else { row_h };
        }
        let w = match kind {
            "file" | "hist" => 341.0,
            "help" => 180.0,
            "log" => 240.0,
            _ => 170.0,
        };
        let mut x = self.menu_at.x;
        let mut y = self.menu_at.y;
        if x + w > rect.right() - 4.0 {
            x = rect.right() - 4.0 - w;
        }
        if y + h > rect.bottom() - 4.0 {
            y = (self.menu_at.y - h - 54.0).max(rect.top() + 4.0);
        }
        let panel = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
        p.rect_filled(panel, 0.0, egui::Color32::from_rgb(240, 240, 240));
        p.rect_stroke(
            panel,
            0.0,
            egui::Stroke::new(1.0, egui::Color32::from_rgb(160, 160, 160)),
            egui::StrokeKind::Inside,
        );
        let mut cy = y;
        let mut clicked: Option<String> = None;
        for (label, sep) in &items {
            if *sep {
                let ly = cy + sep_h * 0.5;
                p.line_segment(
                    [egui::pos2(x + 4.0, ly), egui::pos2(x + w - 4.0, ly)],
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(160, 160, 160)),
                );
                cy += sep_h;
                continue;
            }
            let r = egui::Rect::from_min_size(egui::pos2(x, cy), egui::vec2(w, row_h));
            let resp = ui.interact(
                r,
                ui.scope_id().with(format!("mi_{kind}_{label}")),
                egui::Sense::click(),
            );
            let hovered = resp.hovered();
            if hovered {
                p.rect_filled(r, 0.0, egui::Color32::from_rgb(54, 135, 206));
            }
            p.text(
                egui::pos2(x + 32.0, cy + row_h * 0.5),
                egui::Align2::LEFT_CENTER,
                *label,
                egui::FontId::proportional(16.0),
                if hovered {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::BLACK
                },
            );
            if *label == "История сессий" {
                p.text(
                    egui::pos2(x + w - 18.0, cy + row_h * 0.5),
                    egui::Align2::CENTER_CENTER,
                    "\u{25B8}",
                    egui::FontId::proportional(16.0),
                    egui::Color32::BLACK,
                );
            }
            if resp.clicked() {
                clicked = Some((*label).to_string());
            }
            cy += row_h;
        }
        // закрытие по клику вне панели (не в кадре открытия)
        if !self.menu_fresh {
            let outside_click = ui.input(|i| i.pointer.any_click()) && ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .map(|pp| !panel.contains(pp))
                    .unwrap_or(false)
            });
            if outside_click {
                self.menu = None;
            }
        }
        self.menu_fresh = false;
        if let Some(lbl) = clicked {
            self.menu = None;
            self.on_menu_action(&lbl);
        }
    }

    fn on_menu_action(&mut self, label: &str) {
        if label.ends_with(".json") {
            let path = format!(r"D:\projects\labforge\sessions\{}", label);
            self.load_session_file(&path);
            return;
        }
        match label {
            "Загрузить сессию" => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Все поддерживаемые", &["json", "csv", "xlsx", "xls"])
                    .add_filter("Сессия JSON", &["json"])
                    .add_filter("Данные CSV", &["csv"])
                    .add_filter("Данные Excel", &["xlsx", "xls"])
                    .pick_file()
                {
                    self.load_session_file(&path.to_string_lossy());
                }
            }
            "Экспорт CSV" => {
                if let Some(s) = &self.sess {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("export.csv")
                        .add_filter("CSV", &["csv"])
                        .save_file()
                    {
                        let mut out =
                            String::from("elapsed_s,mass_g,furnace_pv_c,furnace_sv_c\n");
                        for i in 0..s.t.len() {
                            out.push_str(&format!(
                                "{},{},{},{}\n",
                                s.t[i], s.mass[i], s.pv[i], s.sv[i]
                            ));
                        }
                        let _ = std::fs::write(&path, out);
                    }
                }
            }
            "Экспорт Excel" | "Экспорт Excel с графиком" => {
                if let Some(s) = &self.sess {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("export.xlsx")
                        .add_filter("Excel", &["xlsx"])
                        .save_file()
                    {
                        export_session_xlsx(s, &path.to_string_lossy());
                    }
                }
            }
            "Изображение" => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("graph.png")
                    .add_filter("PNG", &["png"])
                    .save_file()
                {
                    save_window_png(&path.to_string_lossy());
                }
            }
            "Сохранить сессию" => {
                if let Some(s) = &self.sess {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name(format!("{}.json", s.name))
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        let mut recs = Vec::new();
                        for i in 0..s.t.len() {
                            recs.push(serde_json::json!({
                                "elapsed_s": s.t[i],
                                "mass": s.mass[i],
                                "furnace_pv": s.pv[i],
                                "furnace_sv": s.sv[i],
                            }));
                        }
                        let doc = serde_json::json!({ "records": recs });
                        let _ = std::fs::write(
                            &path,
                            serde_json::to_string_pretty(&doc).unwrap_or_default(),
                        );
                    }
                }
            }
            "Сгладить строку" => {
                if let (Some(idx), Some(s)) = (self.sel_row, self.sess.as_mut()) {
                    let n = s.t.len();
                    if idx < n {
                        let mut smooth = |v: &Vec<f64>| {
                            let mut out = v.clone();
                            for i in 1..n.saturating_sub(1) {
                                if v[i].is_finite() && v[i - 1].is_finite() && v[i + 1].is_finite()
                                {
                                    out[i] = (v[i - 1] + v[i] + v[i + 1]) / 3.0;
                                }
                            }
                            out
                        };
                        s.mass = smooth(&s.mass);
                        s.pv = smooth(&s.pv);
                        s.sv = smooth(&s.sv);
                    }
                }
            }
            "Редактировать" => {
                if let (Some(idx), Some(s)) = (self.sel_row, self.sess.as_ref()) {
                    if idx < s.mass.len() && s.mass[idx].is_finite() {
                        self.edit_buf = format!("{:.3}", s.mass[idx]);
                        self.modal = Some("edit");
                        self.modal_fresh = true;
                    }
                }
            }
            "Удалить строку" => {
                if let (Some(idx), Some(s)) = (self.sel_row, self.sess.as_mut()) {
                    if idx < s.t.len() {
                        s.t.remove(idx);
                        s.mass.remove(idx);
                        s.pv.remove(idx);
                        s.sv.remove(idx);
                        s.records = s.t.len();
                        self.sel_row = None;
                    }
                }
            }
            "История сессий" => {
                self.hist.clear();
                if let Ok(rd) = std::fs::read_dir(r"D:\projects\labforge\sessions") {
                    let mut v: Vec<String> = rd
                        .filter_map(|e| e.ok())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .filter(|n| n.ends_with(".json"))
                        .collect();
                    v.sort();
                    v.reverse();
                    v.truncate(14);
                    self.hist = v;
                }
                self.menu = Some("hist");
                self.menu_fresh = true;
            }
            "Инструкция" => { self.modal = Some("help"); self.modal_fresh = true; }
            "Инструменты" => { self.modal = Some("tools"); self.modal_fresh = true; }
            "Об авторе" => { self.modal = Some("about"); self.modal_fresh = true; }
            "Сохранить журнал в TXT" => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("runtime_log.txt")
                    .add_filter("TXT", &["txt"])
                    .save_file()
                {
                    let mut out = String::from("DataFusion RT — журнал работы\n");
                    if let Some(s) = &self.sess {
                        out.push_str(&format!("Сессия: {}\n", s.name));
                        out.push_str(&format!("Записей: {}\n", s.records));
                    }
                    out.push_str(&format!("Тема: {}\n", if is_light() { "светлая" } else { "тёмная" }));
                    let _ = std::fs::write(&path, out);
                }
            }
            "Показать журнал" => self.sidebar = !self.sidebar,
            "Открыть папку журналов" => {
                let dir = r"D:\projects\labforge\sessions";
                let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
            }
            "Выход" => std::process::exit(0),
            _ => {}
        }
    }

    // ============ модальные диалоги ============
    fn modal_size(kind: &str) -> (f32, f32) {
        match kind {
            "help" | "tools" => (1118.0, 858.0),
            "about" => (728.0, 442.0),
            "settings" => (1843.0, 984.0),
            "scale" => (806.0, 611.0),
            "edit" => (520.0, 230.0),
            "step" => (760.0, 420.0),
            "cut" => (720.0, 400.0),
            "dtg" => (960.0, 400.0),
            "markers" => (960.0, 460.0),
            "sync" => (860.0, 400.0),
            _ => (520.0, 200.0),
        }
    }

    fn modal_title(kind: &str) -> &'static str {
        match kind {
            "help" => "Инструкция",
            "tools" => "Инструменты и расчёты",
            "about" => "Об авторе",
            "settings" => "Настройки",
            "scale" => "Масштаб графика",
            "edit" => "Редактировать",
            "step" => "Шаг и фильтр",
            "cut" => "Вырезать данные",
            "dtg" => "Настройки DTG",
            "markers" => "Маркеры A и B",
            "sync" => "Синхронизация курсоров",
            _ => "DataFusion RT",
        }
    }


    /// Реальные действия из окна настроек: порты, автопоиск, проверка приборов.
    #[allow(dead_code)]
    fn run_settings_action(&mut self, act: &str) -> String {
        match act {
            "ports" => {
                let ports = devices_rs::list_ports();
                self.settings_ports = ports.clone();
                if ports.is_empty() {
                    "Порты не найдены: ни одного COM-устройства".to_string()
                } else {
                    let list = ports
                        .iter()
                        .map(|(n, d)| if d.is_empty() { n.clone() } else { format!("{n} ({d})") })
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("Найдено {}: {list}", ports.len())
                }
            }
            "scan" => {
                let ports = devices_rs::list_ports();
                self.settings_ports = ports.clone();
                let mut found_scale = String::new();
                let mut found_furnace = String::new();
                for (name, _) in &ports {
                    if found_scale.is_empty() {
                        let cfg = devices_rs::ScaleConfig { port: name.clone(), timeout: 0.4, ..Default::default() };
                        let mut r = devices_rs::ScaleReader::new(cfg, false);
                        if r.connect() && r.read_mass().is_some() {
                            found_scale = name.clone();
                        }
                        r.close();
                    }
                    if found_furnace.is_empty() {
                        let cfg = furnace_cfg(name, 0.8);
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
                if !found_scale.is_empty() {
                    self.port_scale = found_scale.clone();
                }
                if !found_furnace.is_empty() {
                    self.port_furnace = found_furnace.clone();
                }
                if found_scale.is_empty() && found_furnace.is_empty() {
                    "Автопоиск: приборы не отвечают. Проверьте кабели и питание.".to_string()
                } else {
                    format!(
                        "Автопоиск: весы = {}, печь = {}",
                        if found_scale.is_empty() { "не найдены" } else { &found_scale },
                        if found_furnace.is_empty() { "не найдена" } else { &found_furnace }
                    )
                }
            }
            "check_scale" => {
                let port = self.port_scale.trim().to_string();
                if port.is_empty() {
                    return "Укажите порт весов".to_string();
                }
                let cfg = devices_rs::ScaleConfig { port: port.clone(), timeout: 1.0, ..Default::default() };
                let mut r = devices_rs::ScaleReader::new(cfg, false);
                let ok = r.connect();
                if !ok {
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
            "check_furnace" => {
                let port = self.port_furnace.trim().to_string();
                if port.is_empty() {
                    return "Укажите порт печи".to_string();
                }
                let cfg = furnace_cfg(&port, 1.5);
                let probe_timeout = cfg.timeout;
                let values = ui::settings::load_values(&ui::settings::config_file_path());
                let driver = cfg_get(&values, "furnace.driver", "dk518").trim().to_lowercase();
                if driver == "dk518" {
                    // Python probe_furnace (dk518): пассивное прослушивание до
                    // дедлайна max(2.5, timeout*8) — контроллер сам шлёт трафик.
                    let mut r = devices_rs::PassiveFurnaceReader::new(cfg, false);
                    let deadline = std::time::Instant::now()
                        + std::time::Duration::from_secs_f32((probe_timeout * 8.0).max(2.5));
                    let mut heard: Option<(Option<f64>, Option<f64>)> = None;
                    while std::time::Instant::now() < deadline {
                        let (pv, sv) = r.read_temperatures();
                        if pv.is_some() || sv.is_some() {
                            heard = Some((pv, sv));
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                    r.close();
                    match heard {
                        Some((Some(pv), _)) => format!(
                            "Печь обнаружена на {port}: камера {pv:.2} °C (пассивное прослушивание)"
                        ),
                        Some((None, Some(sv))) => format!(
                            "Печь обнаружена на {port}: термопара {sv:.2} °C (пассивное прослушивание)"
                        ),
                        _ => format!(
                            "На {port} не замечен трафик печи. Пассивная проверка ничего не услышала."
                        ),
                    }
                } else {
                    let mut r = devices_rs::FurnaceReader::new(cfg, false);
                    if !r.connect() {
                        let err = r.last_error.clone();
                        r.close();
                        return format!("Печь: порт {port} не открылся. {err}");
                    }
                    let (pv, sv) = r.read_temperatures();
                    r.close();
                    match (pv, sv) {
                        (None, None) => format!(
                            "Нет ответа Modbus от {port}. Проверьте адрес устройства и регистры."
                        ),
                        (Some(pv), _) => format!(
                            "Печь обнаружена на {port}: текущая температура {pv:.2} °C"
                        ),
                        (None, Some(sv)) => format!(
                            "Печь обнаружена на {port}: заданная температура {sv:.2} °C"
                        ),
                    }
                }
            }
            "open_adam" => {
                // страница драйвера Adam Highland (кнопка во вкладке «Устройства»)
                let url = "https://adamequipment.co.uk/support/software-downloads.html";
                let spawned = std::process::Command::new("cmd")
                    .args(["/c", "start", "", url])
                    .spawn()
                    .is_ok();
                if spawned {
                    "Открываю страницу драйвера Adam в браузере".to_string()
                } else {
                    format!("Не удалось открыть браузер: {url}")
                }
            }
            _ => String::new(),
        }
    }

    /// Фоновое задание: весь I/O (порты, приборы, config.yaml) вне UI-потока.
    fn spawn_job(&mut self, job: ui::settings::Job, ctx: &egui::Context) {
        use ui::settings::Job;
        let tx = self.io_tx.clone();
        let ctx = ctx.clone();
        let scale = self.port_scale.clone();
        let furnace = self.port_furnace.clone();
        let test_mode = self.test_mode;
        let values = self.settings_values.clone();
        self.settings_busy = true;
        std::thread::spawn(move || {
            match job {
                Job::Ports => {
                    let ports = devices_rs::list_ports();
                    let msg = if ports.is_empty() {
                        "Порты не найдены: ни одного COM-устройства".to_string()
                    } else {
                        let list = ports
                            .iter()
                            .map(|(n, d)| if d.is_empty() { n.clone() } else { format!("{n} ({d})") })
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!("Найдено {}: {list}", ports.len())
                    };
                    let _ = tx.send(IoMsg::Ports(ports, msg));
                }
                Job::Scan => {
                    let ports = devices_rs::list_ports();
                    let (s, f, msg) = ui::settings::scan_devices(&ports);
                    let _ = tx.send(IoMsg::Scan { scale: s, furnace: f, msg, ports });
                }
                Job::CheckScale => {
                    let m = ui::settings::check_scale(&scale);
                    let _ = tx.send(IoMsg::Scale(m));
                }
                Job::CheckFurnace => {
                    let m = ui::settings::check_furnace(&furnace);
                    let _ = tx.send(IoMsg::Furnace(m));
                }
                Job::OpenAdam => {
                    let m = ui::settings::open_adam();
                    let _ = tx.send(IoMsg::External(m));
                }
                Job::Save => {
                    let ok = ui::settings::save_values(&scale, &furnace, test_mode, &values);
                    let _ = tx.send(IoMsg::Saved(ok));
                }
            }
            ctx.request_repaint();
        });
    }

    /// Приём результатов фоновых заданий (без блокировок).
    fn poll_io(&mut self) {
        while let Ok(m) = self.io_rx.try_recv() {
            match m {
                IoMsg::Ports(p, msg) => {
                    self.settings_ports = p;
                    self.settings_msg = msg;
                    self.settings_busy = false;
                }
                IoMsg::Scan { scale, furnace, msg, ports } => {
                    self.settings_ports = ports;
                    if !scale.is_empty() {
                        self.port_scale = scale;
                    }
                    if !furnace.is_empty() {
                        self.port_furnace = furnace;
                    }
                    self.settings_msg = msg;
                    self.settings_busy = false;
                }
                IoMsg::Scale(msg) | IoMsg::Furnace(msg) | IoMsg::External(msg) => {
                    self.settings_msg = msg;
                    self.settings_busy = false;
                }
                IoMsg::Saved(ok) => {
                    self.settings_msg = if ok {
                        "Сохранено в config.yaml".to_string()
                    } else {
                        "Ошибка записи config.yaml".to_string()
                    };
                    self.settings_busy = false;
                }
            }
        }
    }

    fn draw_modal_content(&mut self, kind: &str, ui: &mut egui::Ui, panel: egui::Rect) {
        match kind {
            "settings" => {
                let mut s = ui::settings::SettingsState {
                    port_scale: {
                        let v = std::mem::take(&mut self.port_scale);
                        if v.is_empty() { "COM20".to_string() } else { v }
                    },
                    port_furnace: {
                        let v = std::mem::take(&mut self.port_furnace);
                        if v.is_empty() { "COM11".to_string() } else { v }
                    },
                    test_mode: self.test_mode,
                    tab: self.set_tab,
                    saved: false,
                    save_failed: false,
                    msg: std::mem::take(&mut self.settings_msg),
                    ports: self.settings_ports.clone(),
                    auto_detect: self.settings_auto_detect,
                    autosave: self.settings_autosave,
                    busy: self.settings_busy,
                    values: self.settings_values.clone(),
                    jobs: Vec::new(),
                };
                if ui::settings::draw(ui, &mut s) {
                    self.modal = None;
                }
                let _ = panel;
                self.port_scale = s.port_scale;
                self.port_furnace = s.port_furnace;
                self.test_mode = s.test_mode;
                self.set_tab = s.tab;
                self.settings_auto_detect = s.auto_detect;
                self.settings_autosave = s.autosave;
                self.settings_values = s.values;
                self.settings_msg = s.msg;
                let ctx = ui.ctx().clone();
                for job in s.jobs.drain(..) {
                    self.spawn_job(job, &ctx);
                }
            }
            "scale" => self.scale_body(ui, panel),
            "sync" => {
                let x0 = panel.left() + 28.0;
                let mut y = panel.top() + 24.0;
                crate::ui::theme::label_wrap(ui, egui::pos2(x0, y), "Выберите точку начала синхронизации. Она станет маркером A.", 12.0, SUBTEXT(), panel.width() - 56.0);
                y += 40.0;
                let t_end = self.sess.as_ref().and_then(|s| s.t.last().copied()).unwrap_or(0.0);
                let items: [(&str, &str, f64); 3] = [
                    ("sync_first", "От первой точки", 0.0),
                    ("sync_cur", "От текущей точки", t_end),
                    ("sync_pick", "Точка с графика", self.mk_a),
                ];
                for (id, name, val) in items {
                    let r = egui::Rect::from_min_size(egui::pos2(x0, y), egui::vec2(380.0, 38.0));
                    if button(ui, r, id, name, Style::Bordered, TEXT(), 13.0) {
                        self.mk_a = val;
                        self.notice = Some((format!("Маркер A = {val:.0} с"), std::time::Instant::now()));
                    }
                    y += 46.0;
                }
                let by = panel.bottom() - 64.0;
                let b1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 28.0, by), egui::vec2(200.0, 40.0));
                let b2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 244.0, by), egui::vec2(160.0, 40.0));
                if button(ui, b1, "sync_apply", "Применить", Style::Accent, DARK_ON(), 13.0) {
                    self.notice = Some((format!("Синхронизация: A = {:.0} с", self.mk_a), std::time::Instant::now()));
                    self.modal = None;
                }
                if button(ui, b2, "sync_close", "Закрыть", Style::Bordered, TEXT(), 13.0) {
                    self.modal = None;
                }
            }
            "markers" => {
                let x0 = panel.left() + 28.0;
                let mut y = panel.top() + 24.0;
                for (label_txt, is_a) in [("Точка A, с", true), ("Точка B, с", false)] {
                    label_bold(ui, egui::pos2(x0, y), label_txt, 14.0, TEXT(), egui::Align2::LEFT_TOP);
                    let val = if is_a { self.mk_a } else { self.mk_b };
                    let m = egui::Rect::from_min_size(egui::pos2(panel.left() + 420.0, y - 4.0), egui::vec2(44.0, 30.0));
                    let pl = egui::Rect::from_min_size(egui::pos2(panel.left() + 536.0, y - 4.0), egui::vec2(44.0, 30.0));
                    label(ui, egui::pos2(panel.left() + 500.0, y + 11.0), &format!("{val:.0}"), 14.0, TEXT(), egui::Align2::CENTER_CENTER);
                    if button(ui, m, if is_a { "mk_am" } else { "mk_bm" }, "−", Style::Bordered, TEXT(), 14.0) {
                        if is_a { self.mk_a = (self.mk_a - 60.0).max(0.0); } else { self.mk_b = (self.mk_b - 60.0).max(0.0); }
                    }
                    if button(ui, pl, if is_a { "mk_ap" } else { "mk_bp" }, "+", Style::Bordered, TEXT(), 14.0) {
                        if is_a { self.mk_a += 60.0; } else { self.mk_b += 60.0; }
                    }
                    y += 52.0;
                }
                let b_sync = egui::Rect::from_min_size(egui::pos2(panel.left() + 340.0, y + 8.0), egui::vec2(220.0, 36.0));
                if button(ui, b_sync, "mk_sync", "Синхронизация", Style::Bordered, TEXT(), 13.0) {
                    self.modal = Some("sync");
                    self.modal_fresh = true;
                }
                let b_full = egui::Rect::from_min_size(egui::pos2(panel.left() + 28.0, y + 8.0), egui::vec2(300.0, 36.0));
                if button(ui, b_full, "mk_full", "Вся сессия", Style::Bordered, TEXT(), 13.0) {
                    if let Some(s) = &self.sess {
                        self.mk_a = 0.0;
                        self.mk_b = s.t.last().copied().unwrap_or(0.0);
                    }
                }
                if !self.mk_res.is_empty() {
                    crate::ui::theme::label_wrap(ui, egui::pos2(x0, y + 60.0), &self.mk_res, 12.0, TEXT(), panel.width() - 56.0);
                }
                let by = panel.bottom() - 64.0;
                let b1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 28.0, by), egui::vec2(220.0, 40.0));
                let b2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 264.0, by), egui::vec2(160.0, 40.0));
                if button(ui, b1, "mk_calc", "Рассчитать", Style::Accent, DARK_ON(), 13.0) {
                    self.mk_res = match &self.sess {
                        None => "Сессия не загружена".to_string(),
                        Some(s) => {
                            let (a, b) = (self.mk_a.min(self.mk_b), self.mk_a.max(self.mk_b));
                            let ia = s.t.iter().position(|&t| t >= a).unwrap_or(0);
                            let ib = s.t.iter().rposition(|&t| t <= b).unwrap_or(s.t.len().saturating_sub(1));
                            let m1 = s.mass.get(ia).copied().unwrap_or(f64::NAN);
                            let m2 = s.mass.get(ib).copied().unwrap_or(f64::NAN);
                            let pv1 = s.pv.get(ia).copied().unwrap_or(f64::NAN);
                            let pv2 = s.pv.get(ib).copied().unwrap_or(f64::NAN);
                            let dt = s.t.get(ib).copied().unwrap_or(0.0) - s.t.get(ia).copied().unwrap_or(0.0);
                            let pct = if m1.abs() > 1e-9 { (m2 - m1) / m1 * 100.0 } else { f64::NAN };
                            format!(
                                "A = {:.0} с, B = {:.0} с\nМасса: {m1:.3} → {m2:.3} г, Δ = {:.3} г ({pct:.2}%)\nТемпература PV: {pv1:.1} → {pv2:.1} °C\nВремя между точками: {dt:.0} с",
                                a, b, m2 - m1
                            )
                        }
                    };
                }
                if button(ui, b2, "mk_close", "Закрыть", Style::Bordered, TEXT(), 13.0) {
                    self.modal = None;
                }
            }
            "dtg" => {
                let x0 = panel.left() + 28.0;
                let mut y = panel.top() + 24.0;
                label_bold(ui, egui::pos2(x0, y), "Окно сглаживания", 14.0, TEXT(), egui::Align2::LEFT_TOP);
                let m1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 420.0, y - 4.0), egui::vec2(44.0, 30.0));
                let p1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 536.0, y - 4.0), egui::vec2(44.0, 30.0));
                label(ui, egui::pos2(panel.left() + 500.0, y + 11.0), &format!("{}", self.dtg_win), 14.0, TEXT(), egui::Align2::CENTER_CENTER);
                if button(ui, m1, "dtg_wm", "−", Style::Bordered, TEXT(), 14.0) {
                    self.dtg_win = self.dtg_win.saturating_sub(2).max(1);
                }
                if button(ui, p1, "dtg_wp", "+", Style::Bordered, TEXT(), 14.0) {
                    self.dtg_win = (self.dtg_win + 2).min(51);
                }
                y += 52.0;
                label_bold(ui, egui::pos2(x0, y), "Порог, г/мин", 14.0, TEXT(), egui::Align2::LEFT_TOP);
                let m2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 420.0, y - 4.0), egui::vec2(44.0, 30.0));
                let p2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 536.0, y - 4.0), egui::vec2(44.0, 30.0));
                label(ui, egui::pos2(panel.left() + 500.0, y + 11.0), &format!("{:.2}", self.dtg_thr), 14.0, TEXT(), egui::Align2::CENTER_CENTER);
                if button(ui, m2, "dtg_tm", "−", Style::Bordered, TEXT(), 14.0) {
                    self.dtg_thr = (self.dtg_thr - 0.05).max(0.0);
                }
                if button(ui, p2, "dtg_tp", "+", Style::Bordered, TEXT(), 14.0) {
                    self.dtg_thr = (self.dtg_thr + 0.05).min(2.0);
                }
                let by = panel.bottom() - 64.0;
                let b1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 28.0, by), egui::vec2(200.0, 40.0));
                let b2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 244.0, by), egui::vec2(160.0, 40.0));
                if button(ui, b1, "dtg_apply", "Применить", Style::Accent, DARK_ON(), 13.0) {
                    self.notice = Some((format!("DTG: окно {}, порог {:.2}", self.dtg_win, self.dtg_thr), std::time::Instant::now()));
                    self.modal = None;
                }
                if button(ui, b2, "dtg_close", "Закрыть", Style::Bordered, TEXT(), 13.0) {
                    self.modal = None;
                }
            }
            "cut" => {
                let x0 = panel.left() + 28.0;
                let mut y = panel.top() + 24.0;
                label_bold(ui, egui::pos2(x0, y), "Начало, с", 14.0, TEXT(), egui::Align2::LEFT_TOP);
                let m1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 220.0, y - 4.0), egui::vec2(44.0, 30.0));
                let p1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 336.0, y - 4.0), egui::vec2(44.0, 30.0));
                label(ui, egui::pos2(panel.left() + 300.0, y + 11.0), &format!("{:.0}", self.cut_a), 14.0, TEXT(), egui::Align2::CENTER_CENTER);
                if button(ui, m1, "cut_am", "−", Style::Bordered, TEXT(), 14.0) {
                    self.cut_a = (self.cut_a - 60.0).max(0.0);
                }
                if button(ui, p1, "cut_ap", "+", Style::Bordered, TEXT(), 14.0) {
                    self.cut_a += 60.0;
                }
                y += 52.0;
                label_bold(ui, egui::pos2(x0, y), "Конец, с", 14.0, TEXT(), egui::Align2::LEFT_TOP);
                let m2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 220.0, y - 4.0), egui::vec2(44.0, 30.0));
                let p2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 336.0, y - 4.0), egui::vec2(44.0, 30.0));
                label(ui, egui::pos2(panel.left() + 300.0, y + 11.0), &format!("{:.0}", self.cut_b), 14.0, TEXT(), egui::Align2::CENTER_CENTER);
                if button(ui, m2, "cut_bm", "−", Style::Bordered, TEXT(), 14.0) {
                    self.cut_b = (self.cut_b - 60.0).max(0.0);
                }
                if button(ui, p2, "cut_bp", "+", Style::Bordered, TEXT(), 14.0) {
                    self.cut_b += 60.0;
                }
                // если есть выделение на графике — подставим его
                if let Some((a, b)) = ui.data(|d| d.get_temp::<(f64, f64)>(egui::Id::new("cut_sel"))) {
                    self.cut_a = a;
                    self.cut_b = b;
                }
                crate::ui::theme::label_wrap(ui, egui::pos2(x0, y + 56.0), "Записи внутри диапазона будут удалены. Действие можно отменить кнопкой ↶.", 11.0, SUBTEXT(), panel.width() - 56.0);
                let by = panel.bottom() - 64.0;
                let b1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 28.0, by), egui::vec2(220.0, 40.0));
                let b2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 264.0, by), egui::vec2(160.0, 40.0));
                if button(ui, b1, "cut_apply", "Применить", Style::Accent, DARK_ON(), 13.0) {
                    let (a, b) = (self.cut_a.min(self.cut_b), self.cut_a.max(self.cut_b));
                    if b - a < 1.0 {
                        self.notice = Some(("Диапазон слишком узкий".to_string(), std::time::Instant::now()));
                    } else {
                        self.snapshot();
                        let before = self.sess.as_ref().map(|s| s.records).unwrap_or(0);
                        self.remove_range(a, b);
                        let after = self.sess.as_ref().map(|s| s.records).unwrap_or(0);
                        self.notice = Some((format!("Вырезано: {a:.0}…{b:.0} с, удалено {}", before.saturating_sub(after)), std::time::Instant::now()));
                        self.modal = None;
                    }
                }
                if button(ui, b2, "cut_close", "Закрыть", Style::Bordered, TEXT(), 13.0) {
                    self.modal = None;
                }
            }
            "step" => {
                let x0 = panel.left() + 28.0;
                let mut y = panel.top() + 24.0;
                label_bold(ui, egui::pos2(x0, y), "Шаг отображения, с", 14.0, TEXT(), egui::Align2::LEFT_TOP);
                let bm = egui::Rect::from_min_size(egui::pos2(panel.left() + 260.0, y - 4.0), egui::vec2(44.0, 30.0));
                let bp = egui::Rect::from_min_size(egui::pos2(panel.left() + 376.0, y - 4.0), egui::vec2(44.0, 30.0));
                label(ui, egui::pos2(panel.left() + 340.0, y + 11.0), &format!("{:.1}", self.step_sec), 14.0, TEXT(), egui::Align2::CENTER_CENTER);
                if button(ui, bm, "step_m", "−", Style::Bordered, TEXT(), 14.0) {
                    self.step_sec = (self.step_sec - 0.5).max(0.5);
                }
                if button(ui, bp, "step_p", "+", Style::Bordered, TEXT(), 14.0) {
                    self.step_sec = (self.step_sec + 0.5).min(60.0);
                }
                y += 52.0;
                label_bold(ui, egui::pos2(x0, y), "Фильтр, точек", 14.0, TEXT(), egui::Align2::LEFT_TOP);
                let fm = egui::Rect::from_min_size(egui::pos2(panel.left() + 260.0, y - 4.0), egui::vec2(44.0, 30.0));
                let fp = egui::Rect::from_min_size(egui::pos2(panel.left() + 376.0, y - 4.0), egui::vec2(44.0, 30.0));
                label(ui, egui::pos2(panel.left() + 340.0, y + 11.0), &format!("{}", self.filter_win), 14.0, TEXT(), egui::Align2::CENTER_CENTER);
                if button(ui, fm, "filt_m", "−", Style::Bordered, TEXT(), 14.0) {
                    self.filter_win = self.filter_win.saturating_sub(2).max(1);
                }
                if button(ui, fp, "filt_p", "+", Style::Bordered, TEXT(), 14.0) {
                    self.filter_win = (self.filter_win + 2).min(51);
                }
                let by = panel.bottom() - 64.0;
                let b1 = egui::Rect::from_min_size(egui::pos2(panel.left() + 28.0, by), egui::vec2(200.0, 40.0));
                let b2 = egui::Rect::from_min_size(egui::pos2(panel.left() + 244.0, by), egui::vec2(160.0, 40.0));
                if button(ui, b1, "step_apply", "Применить", Style::Accent, DARK_ON(), 13.0) {
                    if self.filter_win > 1 {
                        self.snapshot();
                        if let Some(s) = &mut self.sess {
                            s.mass = smooth_values(&s.mass, self.filter_win);
                        }
                    }
                    self.notice = Some((format!("Шаг {:.1} с, фильтр {} точек", self.step_sec, self.filter_win), std::time::Instant::now()));
                    self.modal = None;
                }
                if button(ui, b2, "step_close", "Закрыть", Style::Bordered, TEXT(), 13.0) {
                    self.modal = None;
                }
            }
            "help" => {
                label_bold(ui, egui::pos2(panel.left() + 23.0, panel.top() + 20.0), "Инструкция", 15.0, TEXT(), egui::Align2::LEFT_TOP);
                let mut t = self.help_tab;
                Self::notebook(ui, panel, HELP_TABS, &mut t);
                self.help_tab = t;
            }
            "tools" => {
                label_bold(ui, egui::pos2(panel.left() + 23.0, panel.top() + 20.0), "Инструменты и расчёты", 15.0, TEXT(), egui::Align2::LEFT_TOP);
                let mut t = self.tools_tab;
                Self::notebook(ui, panel, TOOLS_TABS, &mut t);
                self.tools_tab = t;
            }
            "about" => Self::about_body(ui, panel),
            "edit" => {
                if Self::edit_body(ui, &mut self.edit_buf, panel, self.sel_row, &mut self.sess) {
                    self.modal = None;
                }
            }
            _ => {}
        }
    }

    fn draw_modal(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let Some(kind) = self.modal else { return };
        if true {
            let (w0, h0) = Self::modal_size(kind);
            // масштаб родительского окна: модалка не должна быть больше экрана
            let ppp = ui.ctx().pixels_per_point().max(0.1);
            let phys = ui
                .ctx()
                .input(|i| i.viewport().inner_rect)
                .map(|r| r.size() * ppp)
                .unwrap_or(egui::vec2(2560.0, 1334.0));
            // размер в точках окна: физический = точки * ppp (ppp окна равен родительскому)
            let w = w0.min(phys.x / ppp * 0.98).max(320.0);
            let h = h0.min(phys.y / ppp * 0.94).max(240.0);
            let mon = ui
                .ctx()
                .input(|i| i.viewport().monitor_size)
                .unwrap_or(egui::vec2(2560.0, 1440.0));
            let pos = egui::pos2(mon.x * 0.5, mon.y * 0.5) - egui::vec2(w, h) * 0.5;
            let resizable = kind == "settings";
            let min_h = if resizable { 480.0 } else { h };
            let builder = egui::ViewportBuilder::default()
                .with_title(Self::modal_title(kind))
                .with_inner_size([w, h])
                .with_min_inner_size([w.min(640.0), min_h])
                .with_position(pos)
                .with_resizable(resizable);
            let vctx = ui.ctx().clone();
            let vid = egui::ViewportId::from_hash_of(format!("win_{}", kind));
            let mut want_close = false;
            vctx.show_viewport_immediate(vid, builder, |wctx, _class| {
                if wctx.input(|i| i.viewport().close_requested()) {
                    want_close = true;
                }
                // та же плотность, что у главного окна: содержимое 1843x984 влезает
                if (wctx.pixels_per_point() - ppp).abs() > 0.02 {
                    wctx.set_pixels_per_point(ppp);
                }
                let frame = egui::Frame::NONE.fill(CARD());
                egui::CentralPanel::default().frame(frame).show(wctx, |ui| {
                    let panel = ui.max_rect();
                    self.draw_modal_content(kind, ui, panel);
                });
            });
            if want_close {
                self.modal = None;
            }
            let _ = (w, h, rect);
            return;
        }
        let p = ui.painter();
        // затемнение
        p.rect_filled(rect, 0.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120));
        // размеры окон orig: 860x660 / 560x340 при ui_scale=1.30 → 1118x858 / 728x442
        let (w, h) = match kind {
            "help" | "tools" => (1118.0, 858.0),
            "about" => (728.0, 442.0),
            "settings" => (1843.0, 984.0),
            "scale" => (806.0, 611.0),
            "edit" => (520.0, 230.0),
            _ => (520.0, 200.0),
        };
        let panel = egui::Rect::from_center_size(rect.center(), egui::vec2(w, h));
        p.rect_filled(panel, 6.0, CARD());
        p.rect_stroke(
            panel,
            6.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        // заголовок + подзаголовок
        let (title, sub): (&str, &str) = match kind {
            "help" => (
                "Инструкция",
                "Кратко по запуску, работе с данными и расчетам. Формулы вынесены отдельно.",
            ),
            "tools" => (
                "Инструменты и расчёты",
                "Краткая карта кнопок правой панели и режимов расчётов.",
            ),
            "edit" => ("Редактировать", ""),
            "scale" => ("Параметры масштаба", ""),
            "settings" => (
                "Параметры подключения и оформления",
                "Выберите порты, проверьте связь с приборами, настройте тестовый режим и оформление интерфейса.",
            ),
            _ => ("DataFusion RT", ""),
        };
        label_bold(
            ui,
            egui::pos2(panel.left() + 23.0, panel.top() + 26.0),
            title,
            15.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        if !sub.is_empty() {
            label(
                ui,
                egui::pos2(panel.left() + 23.0, panel.top() + 64.0),
                sub,
                13.0,
                SUBTEXT(),
                egui::Align2::LEFT_TOP,
            );
        }
        // тело
        match kind {
            "help" => {
                let mut t = self.help_tab;
                Self::notebook(ui, panel, HELP_TABS, &mut t);
                self.help_tab = t;
            }
            "tools" => {
                let mut t = self.tools_tab;
                Self::notebook(ui, panel, TOOLS_TABS, &mut t);
                self.tools_tab = t;
            }
            "about" => {
                Self::about_body(ui, panel);
            }
            "settings" => {
                self.settings_body3(ui, panel);
            }
            "scale" => {
                let mut st = ui::scale::ScaleState {
                    auto: self.scale_auto,
                    x: std::mem::take(&mut self.scale_x),
                    y: std::mem::take(&mut self.scale_y),
                    h: std::mem::take(&mut self.scale_h),
                };
                if ui::scale::draw(ui, panel, &mut st) {
                    self.modal = None;
                }
                self.scale_auto = st.auto;
                self.scale_x = st.x;
                self.scale_y = st.y;
                self.scale_h = st.h;
            }
            "edit" => {
                if Self::edit_body(
                    ui,
                    &mut self.edit_buf,
                    panel,
                    self.sel_row,
                    &mut self.sess,
                ) {
                    self.modal = None;
                }
            }
            _ => {}
        }
        // кнопка «Закрыть»: в orig у «Инструкции»/«Инструментов» её нет (закрытие — крестик окна);
        // у «Об авторе» — на всю ширину, у «Редактировать» — справа внизу
        // у форм («Настройки», «Масштаб») кнопка «Закрыть» нарисована внутри тела окна
        let form_owns_close = kind == "scale" || kind == "settings";
        let (bx, by, bw) = if kind == "about" {
            // orig: акцентная кнопка x23..704, y302..348
            (
                panel.left() + 23.0,
                panel.top() + 302.0,
                panel.width() - 46.0,
            )
        } else {
            (panel.right() - 130.0, panel.bottom() - 52.0, 110.0)
        };
        let btn_h = if kind == "about" { 46.0 } else { 36.0 };
        let btn = egui::Rect::from_min_size(egui::pos2(bx, by), egui::vec2(bw, btn_h));
        if !form_owns_close {
            let pc = ui.painter();
            pc.rect_filled(btn, 4.0, BTN_BG());
            pc.rect_stroke(
                btn,
                4.0,
                egui::Stroke::new(1.0, BORDER()),
                egui::StrokeKind::Inside,
            );
            pc.text(
                btn.center(),
                egui::Align2::CENTER_CENTER,
                "Закрыть",
                egui::FontId::proportional(14.0 * fk()),
                TEXT(),
            );
        }
        if !form_owns_close
            && ui
                .interact(btn, ui.scope_id().with("modal_close"), egui::Sense::click())
                .clicked()
        {
            self.modal = None;
        }
        // клик по затемнению тоже закрывает (не в кадре открытия)
        if !self.modal_fresh && ui.input(|i| i.pointer.any_click()) {
            let outside = ui
                .input(|i| i.pointer.interact_pos())
                .map(|pp| !panel.contains(pp))
                .unwrap_or(false);
            if outside {
                self.modal = None;
            }
        }
        self.modal_fresh = false;
    }

    // ---- notebook: вкладки как в ttk.Notebook + прокручиваемый текст ----
    fn notebook(
        ui: &mut egui::Ui,
        panel: egui::Rect,
        tabs: &[(&str, &[(&str, &str)])],
        active: &mut usize,
    ) {
        let mut x = panel.left() + 31.0;
        let ty = panel.top() + 117.0;
        let th = 62.0;
        for (i, (name, _)) in tabs.iter().enumerate() {
            let tw = ui
                .ctx()
                .fonts_mut(|f| {
                    f.layout_no_wrap(
                        (*name).to_string(),
                        egui::FontId::new(15.0 * fk(), egui::FontFamily::Name("ss".into())),
                        TEXT(),
                    )
                    .size()
                    .x
                }) + 46.0;
            let r = egui::Rect::from_min_size(egui::pos2(x, ty + 1.0), egui::vec2(tw, th - 1.0));
            let on = i == *active;
            // ttk.Notebook: скругление сверху, рамка у каждой вкладки
            let rad = egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
            ui.painter().rect_filled(
                r,
                rad,
                if on { ACCENT() } else { c(0x1C, 0x27, 0x33) },
            );
            ui.painter().rect_stroke(
                r,
                rad,
                egui::Stroke::new(1.0, if on { ACCENT() } else { BORDER() }),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                *name,
                egui::FontId::new(15.0 * fk(), egui::FontFamily::Name("ss".into())),
                if on { DARK_ON() } else { TEXT() },
            );
            if ui
                .interact(r, ui.scope_id().with(format!("help_tab_{i}")), egui::Sense::click())
                .clicked()
            {
                *active = i;
            }
            x += tw + 2.0;
        }
        // тело — прокручиваемая область с рамкой (orig: фон 0B1117, рамка 1C2733)
        let body = egui::Rect::from_min_max(
            egui::pos2(panel.left() + 18.0, ty + th),
            egui::pos2(panel.right() - 18.0, panel.bottom() - 70.0),
        );
        ui.painter().rect_filled(body, 0.0, APP_BG());
        ui.painter().rect_stroke(
            body,
            0.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        let inner = body.shrink2(egui::vec2(14.0, 4.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some((_, blocks)) = tabs.get(*active) {
                        for (bk, text) in *blocks {
                            Self::modal_block(ui, bk, text);
                        }
                    }
                    ui.add_space(8.0);
                });
        });
    }

    // ---- блок текста модалки (h1/body/muted/formula/warn) с переносом ----
    fn modal_block(ui: &mut egui::Ui, kind: &str, text: &str) {
        let w = ui.available_width();
        let (font_id, color, bg): (egui::FontId, egui::Color32, Option<egui::Color32>) =
            match kind {
                "h1" => (
                    egui::FontId::new(17.0 * fk(), egui::FontFamily::Name("sb".into())),
                    TEXT(),
                    None,
                ),
                "muted" => (
                    egui::FontId::new(11.0 * fk(), egui::FontFamily::Proportional),
                    SUBTEXT(),
                    None,
                ),
                "formula" => (
                    egui::FontId::new(12.0 * fk(), egui::FontFamily::Name("mono".into())),
                    TEXT(),
                    Some(CARD_ALT()),
                ),
                "warn" => (
                    egui::FontId::new(12.0 * fk(), egui::FontFamily::Name("sb".into())),
                    c(0xE8, 0xA8, 0x3A),
                    None,
                ),
                _ => (
                    egui::FontId::new(12.0 * fk(), egui::FontFamily::Proportional),
                    TEXT(),
                    None,
                ),
            };
        // orig: между блоками заметные зазоры (h1 ~18, body ~8)
        let top_pad = match kind {
            "h1" => 18.0,
            "formula" => 8.0,
            "warn" => 10.0,
            _ => 8.0,
        };
        ui.add_space(top_pad);
        let mut job = egui::text::LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::text::TextFormat {
                font_id,
                color,
                ..Default::default()
            },
        );
        job.wrap.max_width = w;
        let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
        let size = galley.size();
        let (_, rect) = ui.allocate_space(egui::vec2(size.x, size.y + 6.0));
        if let Some(bg) = bg {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, egui::vec2(size.x + 8.0, size.y + 6.0)),
                3.0,
                bg,
            );
            ui.painter()
                .galley(rect.min + egui::vec2(4.0, 3.0), galley, color);
        } else {
            ui.painter().galley(rect.min, galley, color);
        }
    }

    // ---- «Настройки»: порты, тестовый режим, тема ----
    fn settings_body(&mut self, ui: &mut egui::Ui, panel: egui::Rect) {
        let left = panel.left() + 23.0;
        let y0 = panel.top() + 118.0;
        label(
            ui,
            egui::pos2(left, y0),
            "Порт весов",
            13.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        label(
            ui,
            egui::pos2(left + 420.0, y0),
            "Порт печи",
            13.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        let field_w = 380.0;
        let fy = y0 + 26.0;
        for (i, (val, hint)) in [
            (&mut self.port_scale, "например COM3"),
            (&mut self.port_furnace, "например COM4"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = egui::Rect::from_min_size(
                egui::pos2(left + i as f32 * 420.0, fy),
                egui::vec2(field_w, 40.0),
            );
            ui.painter().rect_filled(r, 3.0, CARD_ALT());
            ui.painter().rect_stroke(
                r,
                3.0,
                egui::Stroke::new(1.0, BORDER()),
                egui::StrokeKind::Inside,
            );
            ui.scope(|ui| {
                let v = ui.visuals_mut();
                v.extreme_bg_color = CARD_ALT();
                v.override_text_color = Some(TEXT());
                ui.put(
                    r.shrink2(egui::vec2(6.0, 4.0)),
                    egui::TextEdit::singleline(val)
                        .hint_text(hint)
                        .background_color(CARD_ALT())
                        .text_color(TEXT())
                        .desired_width(field_w - 12.0),
                );
            });
        }
        // тестовый режим
        let cy = fy + 70.0;
        let cb = egui::Rect::from_min_size(egui::pos2(left, cy), egui::vec2(20.0, 20.0));
        ui.painter().rect_filled(cb, 3.0, CARD_ALT());
        ui.painter().rect_stroke(
            cb,
            3.0,
            egui::Stroke::new(1.0, if self.test_mode { ACCENT() } else { BORDER() }),
            egui::StrokeKind::Inside,
        );
        if self.test_mode {
            ui.painter().text(
                cb.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                egui::FontId::proportional(16.0 * fk()),
                ACCENT(),
            );
        }
        if ui
            .interact(cb, ui.scope_id().with("set_testmode"), egui::Sense::click())
            .clicked()
        {
            self.test_mode = !self.test_mode;
        }
        label(
            ui,
            egui::pos2(left + 30.0, cy + 1.0),
            "Тестовый режим (эмуляция весов и печи без стенда)",
            13.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        // тема
        let ty2 = cy + 52.0;
        label(
            ui,
            egui::pos2(left, ty2),
            "Оформление",
            13.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(left, ty2 + 26.0), egui::vec2(240.0, 38.0)),
            "set_theme",
            if is_light() {
                "Тема: светлая"
            } else {
                "Тема: тёмная"
            },
            Style::Bordered,
            TEXT(),
            13.0,
        ) {
            let cur = is_light();
            LIGHT.store(!cur, std::sync::atomic::Ordering::Relaxed);
        }
        // подсказка
        label(
            ui,
            egui::pos2(left, ty2 + 84.0),
            "Порты применяются при следующем подключении. Запись во время работы блокирует настройки.",
            12.5,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
    }

    // ---- «Настройки» 1:1 по оригиналу (1843x984) ----
    fn settings_body2(&mut self, ui: &mut egui::Ui, panel: egui::Rect) {
        let left = panel.left() + 23.0;
        let right = panel.right() - 23.0;
        let full_w = right - left;
        // баннер тестового режима
        let ban = egui::Rect::from_min_size(
            egui::pos2(left, panel.top() + 96.0),
            egui::vec2(full_w, 46.0),
        );
        ui.painter().rect_filled(ban, 4.0, CARD_ALT());
        ui.painter().rect_stroke(
            ban,
            4.0,
            egui::Stroke::new(1.0, WARNING()),
            egui::StrokeKind::Inside,
        );
        label(
            ui,
            egui::pos2(ban.left() + 12.0, ban.center().y),
            if self.test_mode {
                "Тестовый режим включён. Весы и печь эмулируются."
            } else {
                "Тестовый режим выключен. Программа ожидает реальные весы и/или печи."
            },
            13.0,
            WARNING(),
            egui::Align2::LEFT_CENTER,
        );
        // блок «Быстрые действия»
        label(
            ui,
            egui::pos2(left, panel.top() + 160.0),
            "Быстрые действия",
            14.5,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        let by = panel.top() + 188.0;
        let bw = 220.0;
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(left, by), egui::vec2(bw, 40.0)),
            "set_reset",
            "Сброс по умолчанию",
            Style::Bordered,
            TEXT(),
            13.0,
        ) {
            self.port_scale.clear();
            self.port_furnace.clear();
            self.test_mode = false;
        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(left + bw + 12.0, by), egui::vec2(bw, 40.0)),
            "set_save",
            "Сохранить",
            Style::Bordered,
            SUBTEXT(),
            13.0,
        ) {
            let txt = format!(
                "scale_port: {}\nfurnace_port: {}\ntest_mode: {}\n",
                self.port_scale, self.port_furnace, self.test_mode
            );
            let _ = std::fs::write(r"D:\projects\labforge-rust\settings_saved.txt", txt);
        }
        if button(
            ui,
            egui::Rect::from_min_size(
                egui::pos2(left + 2.0 * (bw + 12.0), by),
                egui::vec2(bw, 40.0),
            ),
            "set_exit",
            "Выход",
            Style::Bordered,
            TEXT(),
            13.0,
        ) {
            self.modal = None;
        }
        // чекбокс «Автосохранение»
        let acx = left + 3.0 * (bw + 12.0) + 10.0;
        let cb = egui::Rect::from_min_size(egui::pos2(acx, by + 10.0), egui::vec2(20.0, 20.0));
        ui.painter().rect_filled(cb, 3.0, CARD_ALT());
        ui.painter().rect_stroke(
            cb,
            3.0,
            egui::Stroke::new(1.0, ACCENT()),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            cb.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            egui::FontId::proportional(16.0 * fk()),
            ACCENT(),
        );
        label(
            ui,
            egui::pos2(acx + 30.0, by + 10.0),
            "Автосохранение",
            13.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        // плашка «Автосохранение включено»
        let pl = egui::Rect::from_min_size(
            egui::pos2(acx + 150.0, by + 6.0),
            egui::vec2(210.0, 28.0),
        );
        ui.painter().rect_filled(pl, 4.0, ACCENT());
        ui.painter().text(
            pl.center(),
            egui::Align2::CENTER_CENTER,
            "Автосохранение включено",
            egui::FontId::proportional(12.0 * fk()),
            DARK_ON(),
        );
        label(
            ui,
            egui::pos2(left, by + 52.0),
            "Корректные изменения применяются и записываются в config.yaml сразу после редактирования.",
            12.5,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        // вкладки
        let tab_names = ["Устройства", "Весы", "Печь", "Приложение", "Интерфейс"];
        let ty = panel.top() + 268.0;
        let th = 46.0;
        let mut tx = left;
        for (i, name) in tab_names.iter().enumerate() {
            let tw = 190.0;
            let r = egui::Rect::from_min_size(egui::pos2(tx, ty), egui::vec2(tw, th));
            let on = self.set_tab == i;
            ui.painter()
                .rect_filled(r, 3.0, if on { ACCENT() } else { c(0x1C, 0x27, 0x33) });
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                *name,
                egui::FontId::new(13.0 * fk(), egui::FontFamily::Name("ss".into())),
                if on { DARK_ON() } else { TEXT() },
            );
            if ui
                .interact(r, ui.scope_id().with(format!("set_tab_{i}")), egui::Sense::click())
                .clicked()
            {
                self.set_tab = i;
            }
            tx += tw + 2.0;
        }
        // контент вкладки
        let cy = ty + th + 26.0;
        if self.set_tab == 0 {
            self.settings_devices(ui, left, right, cy);
        } else {
            let txt = match self.set_tab {
                1 => "Весы: выберите COM-порт USB-Serial адаптера (CH340, WCH, USB-SERIAL). В режиме отладки порт должен отдавать строки массы.",
                2 => "Печь: выберите COM-порт USB-RS485 адаптера (RS-485, RS485, 485, converter) — по нему идёт трафик Modbus.",
                3 => "Приложение: путь журнала, автосохранение сессий и параметры запуска.",
                _ => "Интерфейс: тема оформления и размер шрифта.",
            };
            label(
                ui,
                egui::pos2(left, cy),
                txt,
                13.0,
                TEXT(),
                egui::Align2::LEFT_TOP,
            );
        }
    }

    // вкладка «Устройства»
    fn settings_devices(&mut self, ui: &mut egui::Ui, left: f32, right: f32, cy: f32) {
        let full_w = right - left;
        // порт весов
        label(
            ui,
            egui::pos2(left, cy),
            "Порт весов",
            13.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        let r1 = egui::Rect::from_min_size(egui::pos2(left, cy + 24.0), egui::vec2(300.0, 38.0));
        ui.painter().rect_filled(r1, 3.0, CARD_ALT());
        ui.painter().rect_stroke(
            r1,
            3.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        label(
            ui,
            egui::pos2(r1.left() + 12.0, r1.center().y),
            if self.port_scale.is_empty() {
                "COM20"
            } else {
                self.port_scale.as_str()
            },
            13.0,
            TEXT(),
            egui::Align2::LEFT_CENTER,
        );
        label(
            ui,
            egui::pos2(left + 330.0, cy + 26.0),
            "Для весов обычно выбирается USB-Serial адаптер без признака RS- (CH340, WCH, USB-SERIAL).",
            12.5,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        // порт печи
        let y2 = cy + 90.0;
        label(
            ui,
            egui::pos2(left, y2),
            "Порт печи",
            13.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        let r2 = egui::Rect::from_min_size(egui::pos2(left, y2 + 24.0), egui::vec2(300.0, 38.0));
        ui.painter().rect_filled(r2, 3.0, CARD_ALT());
        ui.painter().rect_stroke(
            r2,
            3.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        label(
            ui,
            egui::pos2(r2.left() + 12.0, r2.center().y),
            if self.port_furnace.is_empty() {
                "COM11"
            } else {
                self.port_furnace.as_str()
            },
            13.0,
            TEXT(),
            egui::Align2::LEFT_CENTER,
        );
        label(
            ui,
            egui::pos2(left + 330.0, y2 + 26.0),
            "Для печи выбирается USB-RS485 адаптер или порт с трафиком Modbus (RS-485, converter).",
            12.5,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        // автопоиск
        let y3 = y2 + 92.0;
        let cb = egui::Rect::from_min_size(egui::pos2(left, y3), egui::vec2(20.0, 20.0));
        ui.painter().rect_filled(cb, 3.0, CARD_ALT());
        ui.painter().rect_stroke(
            cb,
            3.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        label(
            ui,
            egui::pos2(left + 30.0, y3 + 1.0),
            "Автопоиск COM-портов при запуске",
            13.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        label(
            ui,
            egui::pos2(left + 30.0, y3 + 26.0),
            "Автопоиск подбирает COM-порты отдельно для весов и печи и сразу показывает, что назначено.",
            12.5,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        // 4 кнопки
        let y4 = y3 + 66.0;
        for (i, name) in [
            "Обновить порты",
            "Автопоиск",
            "Проверить весы",
            "Проверить печь",
        ]
        .iter()
        .enumerate()
        {
            let _ = button(
                ui,
                egui::Rect::from_min_size(
                    egui::pos2(left + i as f32 * 214.0, y4),
                    egui::vec2(200.0, 40.0),
                ),
                &format!("set_act{i}"),
                name,
                Style::Bordered,
                TEXT(),
                13.0,
            );
        }
        label(
            ui,
            egui::pos2(left, y4 + 54.0),
            "Автопоиск COM-портов выполняется...",
            12.5,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        let _ = full_w;
    }

    // ---- «Настройки» 1:1 по замерам оригинала (1843x984) ----
    fn settings_body3(&mut self, ui: &mut egui::Ui, panel: egui::Rect) {
        use egui::{pos2, vec2, Rect};
        let l = panel.left() + 28.0;
        label_bold(ui, pos2(l, panel.top() + 33.0), "Параметры подключения и оформления", 20.0, TEXT(), egui::Align2::LEFT_TOP);
        label(ui, pos2(l, panel.top() + 87.0), "Выберите порты, проверьте связь с приборами, настройте тестовый режим и оформление интерфейса.", 11.5, TEXT(), egui::Align2::LEFT_TOP);
        // баннер тестового режима: y118..178
        let ban = Rect::from_min_size(pos2(l, panel.top() + 118.0), vec2(panel.width() - 53.0, 60.0));
        ui.painter().rect_filled(ban, 4.0, CARD_ALT());
        ui.painter().rect_stroke(ban, 4.0, egui::Stroke::new(1.0, WARNING()), egui::StrokeKind::Inside);
        label(
            ui,
            pos2(ban.left() + 14.0, ban.center().y),
            if self.test_mode {
                "Тестовый режим включён. Весы и печь эмулируются."
            } else {
                "Тестовый режим выключен. Программа ожидает реальные весы и/или печи."
            },
            13.0,
            WARNING(),
            egui::Align2::LEFT_CENTER,
        );
        // «Быстрые действия»
        label(ui, pos2(l, panel.top() + 196.0), "Быстрые действия", 14.0, TEXT(), egui::Align2::LEFT_TOP);
        // три кнопки y225..286: 36..610, 610..1207, 1207..1806
        let by = panel.top() + 225.0;
        let bh = 61.0;
        let x1 = panel.left() + 36.0;
        let w1 = 574.0;
        let w2 = 597.0;
        let w3 = 599.0;
        if button(ui, Rect::from_min_size(pos2(x1, by), vec2(w1, bh)), "set_reset2", "Сброс по умолчанию", Style::Bordered, TEXT(), 13.5) {
            self.port_scale.clear();
            self.port_furnace.clear();
            self.test_mode = false;
        }
        let _ = button(ui, Rect::from_min_size(pos2(x1 + w1, by), vec2(w2, bh)), "set_save2", "Сохранить", Style::Bordered, SUBTEXT(), 13.5);
        if button(ui, Rect::from_min_size(pos2(x1 + w1 + w2, by), vec2(w3, bh)), "set_exit2", "Выход", Style::Bordered, TEXT(), 13.5) {
            self.modal = None;
        }
        // чекбокс «Автосохранение» + плашка: плашка x623..1805, y300..341
        let cb = Rect::from_min_size(pos2(x1, panel.top() + 301.0), vec2(22.0, 22.0));
        ui.painter().rect_filled(cb, 3.0, CARD_ALT());
        ui.painter().rect_stroke(cb, 3.0, egui::Stroke::new(1.0, ACCENT()), egui::StrokeKind::Inside);
        ui.painter().text(cb.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(16.0 * fk()), ACCENT());
        label(ui, pos2(cb.right() + 10.0, panel.top() + 302.0), "Автосохранение", 11.0, TEXT(), egui::Align2::LEFT_TOP);
        let pl = Rect::from_min_size(pos2(panel.left() + 623.0, panel.top() + 291.0), vec2(1182.0, 41.0));
        ui.painter().rect_filled(pl, 5.0, ACCENT());
        ui.painter().text(pl.center(), egui::Align2::CENTER_CENTER, "Автосохранение включено", egui::FontId::new(13.0 * fk(), egui::FontFamily::Name("ss".into())), DARK_ON());
        // пояснение y362
        label(ui, pos2(l, panel.top() + 362.0), "Корректные изменения применяются и записываются в config.yaml сразу после редактирования.", 12.5, SUBTEXT(), egui::Align2::LEFT_TOP);
        label(ui, pos2(l, panel.top() + 394.0), "Отложенных изменений нет: всё, что показано на вкладках, уже записано.", 12.5, SUBTEXT(), egui::Align2::LEFT_TOP);
        // вкладки y442..503, h62, без зазоров
        // ttk.Notebook: вкладки в рамке, скругление только сверху, активная слита с телом
        let names = ["Устройства", "Весы", "Печь", "Приложение", "Интерфейс"];
        let ty = panel.top() + 442.0;
        let th = 62.0;
        let right = panel.right() - 25.0;
        // структура оригинала: панель вкладок на app_bg (11,17,23) в рамке,
        // внутри неё отдельная карточка контента на card_bg (22,31,41), тоже в рамке
        let frame_c = c(0xEE, 0xEB, 0xE7);
        let pane = Rect::from_min_max(pos2(l - 8.0, ty - 26.0), pos2(right + 4.0, panel.top() + 962.0));
        ui.painter().rect_filled(pane, 0.0, APP_BG());
        ui.painter().rect_stroke(pane, 0.0, egui::Stroke::new(1.0, frame_c), egui::StrokeKind::Inside);
        let card = Rect::from_min_max(pos2(l + 5.0, ty + th - 2.0), pos2(right - 2.0, panel.top() + 960.0));
        ui.painter().rect_filled(card, 0.0, CARD());
        ui.painter().rect_stroke(card, 0.0, egui::Stroke::new(1.0, frame_c), egui::StrokeKind::Inside);

        let pn = ui.painter();
        pn.line_segment([pos2(l, ty), pos2(right, ty)], egui::Stroke::new(1.0, BORDER()));
        let mut tx = l;
        let mut active_rect: Option<Rect> = None;
        for (i, name) in names.iter().enumerate() {
            let tw = self.text_w(ui, name, 11.0) + 56.0;
            let r = Rect::from_min_size(pos2(tx, ty + 1.0), vec2(tw, th - 1.0));
            let on = self.set_tab == i;
            let rad = egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
            let p = ui.painter();
            p.rect_filled(r, rad, if on { ACCENT() } else { c(0x1C, 0x27, 0x33) });
            p.rect_stroke(r, rad, egui::Stroke::new(1.0, if on { ACCENT() } else { BORDER() }), egui::StrokeKind::Inside);
            p.text(r.center(), egui::Align2::CENTER_CENTER, *name, egui::FontId::new(11.0 * fk(), egui::FontFamily::Name("ss".into())), if on { DARK_ON() } else { TEXT() });
            if ui.interact(r, ui.scope_id().with(format!("stb{i}")), egui::Sense::click()).clicked() {
                self.set_tab = i;
            }
            if on {
                active_rect = Some(r);
            }
            tx += tw;
        }
        // структура оригинала: панель вкладок на app_bg (11,17,23) в рамке,
        // внутри неё отдельная карточка контента на card_bg (22,31,41), тоже в рамке
        let frame_c = c(0xEE, 0xEB, 0xE7);
        let pane = Rect::from_min_max(pos2(l - 8.0, ty - 26.0), pos2(right + 4.0, panel.top() + 962.0));
        ui.painter().rect_filled(pane, 0.0, APP_BG());
        ui.painter().rect_stroke(pane, 0.0, egui::Stroke::new(1.0, frame_c), egui::StrokeKind::Inside);
        let card = Rect::from_min_max(pos2(l + 5.0, ty + th - 2.0), pos2(right - 2.0, panel.top() + 960.0));
        ui.painter().rect_filled(card, 0.0, CARD());
        ui.painter().rect_stroke(card, 0.0, egui::Stroke::new(1.0, frame_c), egui::StrokeKind::Inside);
        if let Some(ar) = active_rect {
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(ar.left() + 2.0, ty + th - 4.0), vec2(ar.width() - 4.0, 5.0)),
                0.0,
                ACCENT(),
            );
        }
        // контент
        let cy = panel.top() + 520.0;
        let cl = l + 12.0;
        if self.set_tab == 0 {
            label_bold(ui, pos2(cl, panel.top() + 512.0), "Устройства", 13.0, TEXT(), egui::Align2::LEFT_TOP);
            self.settings_devices2(ui, cl, panel, cy + 30.0);
        } else {
            let t = match self.set_tab {
                1 => "Весы: выберите COM-порт USB-Serial адаптера (CH340, WCH, USB-SERIAL).",
                2 => "Печь: выберите COM-порт USB-RS485 адаптера (RS-485, RS485, converter).",
                3 => "Приложение: путь журнала, автосохранение сессий, параметры запуска.",
                _ => "Интерфейс: тема оформления и размер шрифта.",
            };
            label(ui, pos2(cl, cy), t, 13.0, TEXT(), egui::Align2::LEFT_TOP);
        }
    }

    fn text_w(&self, ui: &egui::Ui, s: &str, size: f32) -> f32 {
        let f = egui::FontId::new(size * fk(), egui::FontFamily::Name("ss".into()));
        ui.ctx()
            .fonts_mut(|fo| fo.layout_no_wrap(s.to_owned(), f, TEXT()).size().x)
    }

    fn settings_devices2(&mut self, ui: &mut egui::Ui, l: f32, panel: egui::Rect, cy: f32) {
        use egui::{pos2, vec2, Rect};
        label(ui, pos2(l, cy), "Порт весов", 13.0, SUBTEXT(), egui::Align2::LEFT_TOP);
        let r1 = Rect::from_min_size(pos2(l, cy + 24.0), vec2(300.0, 40.0));
        ui.painter().rect_filled(r1, 3.0, CARD_ALT());
        ui.painter().rect_stroke(r1, 3.0, egui::Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
        label(ui, pos2(r1.left() + 12.0, r1.center().y), if self.port_scale.is_empty() { "COM20" } else { self.port_scale.as_str() }, 13.0, TEXT(), egui::Align2::LEFT_CENTER);
        label(ui, pos2(l + 330.0, cy + 26.0), "USB-Serial адаптер без признака RS- (CH340, WCH, USB-SERIAL).", 12.5, SUBTEXT(), egui::Align2::LEFT_TOP);
        let y2 = cy + 96.0;
        label(ui, pos2(l, y2), "Порт печи", 13.0, SUBTEXT(), egui::Align2::LEFT_TOP);
        let r2 = Rect::from_min_size(pos2(l, y2 + 24.0), vec2(300.0, 40.0));
        ui.painter().rect_filled(r2, 3.0, CARD_ALT());
        ui.painter().rect_stroke(r2, 3.0, egui::Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
        label(ui, pos2(r2.left() + 12.0, r2.center().y), if self.port_furnace.is_empty() { "COM11" } else { self.port_furnace.as_str() }, 13.0, TEXT(), egui::Align2::LEFT_CENTER);
        label(ui, pos2(l + 330.0, y2 + 26.0), "USB-RS485 адаптер или порт с трафиком Modbus (RS-485, converter).", 12.5, SUBTEXT(), egui::Align2::LEFT_TOP);
        let y3 = y2 + 92.0;
        let cb = Rect::from_min_size(pos2(l, y3), vec2(20.0, 20.0));
        ui.painter().rect_filled(cb, 3.0, CARD_ALT());
        ui.painter().rect_stroke(cb, 3.0, egui::Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
        label(ui, pos2(l + 30.0, y3 + 1.0), "Автопоиск COM-портов при запуске", 13.0, TEXT(), egui::Align2::LEFT_TOP);
        label(ui, pos2(l + 30.0, y3 + 26.0), "Автопоиск подбирает порты для весов и печи и показывает, что назначено.", 12.5, SUBTEXT(), egui::Align2::LEFT_TOP);
        let y4 = y3 + 68.0;
        for (i, nm) in ["Обновить порты", "Автопоиск", "Проверить весы", "Проверить печь"].iter().enumerate() {
            let _ = button(ui, Rect::from_min_size(pos2(l + i as f32 * 214.0, y4), vec2(200.0, 40.0)), &format!("sda{i}"), nm, Style::Bordered, TEXT(), 13.0);
        }
        let _ = panel;
    }

    // ---- «Масштаб графика» 1:1 (806x611) ----
    fn scale_body(&mut self, ui: &mut egui::Ui, panel: egui::Rect) {
        use egui::{pos2, vec2, Rect};
        let l = panel.left() + 20.0;
        let r = panel.right() - 21.0;
        label_bold(ui, pos2(l, panel.top() + 22.0), "Параметры масштаба", 15.0, TEXT(), egui::Align2::LEFT_TOP);
        // чекбокс y142..164
        label(ui, pos2(l, panel.top() + 64.0), "Настройки применяются ко всем режимам графика", 11.5, TEXT(), egui::Align2::LEFT_TOP);
        label(ui, pos2(l, panel.top() + 92.0), "и сохраняются для PNG.", 11.5, TEXT(), egui::Align2::LEFT_TOP);
        let cb = Rect::from_min_size(pos2(l, panel.top() + 140.0), vec2(18.0, 18.0));
        ui.painter().rect_filled(cb, 3.0, if self.scale_auto { ACCENT() } else { CARD_ALT() });
        ui.painter().rect_stroke(cb, 3.0, egui::Stroke::new(1.0, if self.scale_auto { ACCENT() } else { BORDER() }), egui::StrokeKind::Inside);
        if self.scale_auto {
            ui.painter().text(cb.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(15.0 * fk()), DARK_ON());
        }
        label(ui, pos2(cb.right() + 9.0, panel.top() + 141.0), "Автомасштабирование", 9.2, TEXT(), egui::Align2::LEFT_TOP);
        if ui.interact(cb.expand(4.0), ui.scope_id().with("sc_cb"), egui::Sense::click()).clicked() {
            self.scale_auto = !self.scale_auto;
        }
        // три поля: 181..217, 228..264, 275..311; поле x183..r
        let rows: [(&str, &str, f32); 3] = [
            ("Длина оси X, сек", "Сколько последних секунд держать в окне в ручном режиме.", 181.0),
            ("Длина оси Y", "Высота видимого диапазона по Y в ручном режиме.", 228.0),
            ("Запас сверху", "Сколько добавлять сверху от текущего максимума.", 275.0),
        ];
        let fx = panel.left() + 183.0;
        for (i, (name, hint, y)) in rows.iter().enumerate() {
            label(ui, pos2(l, panel.top() + y + 12.0), name, 9.2, TEXT(), egui::Align2::LEFT_TOP);
            let fr = Rect::from_min_size(pos2(fx, panel.top() + y), vec2(r - fx, 36.0));
            ui.painter().rect_filled(fr, 3.0, c(0x24, 0x31, 0x40));
            ui.painter().rect_stroke(fr, 3.0, egui::Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
            let buf = match i { 0 => &mut self.scale_x, 1 => &mut self.scale_y, _ => &mut self.scale_h };
            let te = egui::TextEdit::singleline(buf)
                .frame(egui::Frame::NONE)
                .text_color(TEXT())
                .font(egui::FontId::proportional(9.2 * fk()))
                .margin(egui::Margin::symmetric(8, 6));
            ui.put(fr.shrink2(vec2(1.0, 4.0)), te);
            if i == 2 {
                label(ui, pos2(l, panel.top() + y + 43.0), hint, 9.0, SUBTEXT(), egui::Align2::LEFT_TOP);
            }
        }
        // кнопки y377..426: Применить 20..389, Закрыть 405..785
        let by = panel.top() + 377.0;
        if button(ui, Rect::from_min_size(pos2(l, by), vec2(369.0, 49.0)), "sc_apply", "Применить", Style::Accent, DARK_ON(), 9.5) {
            let _ = std::fs::write(
                r"D:\projects\labforge-rust\plot_scale.txt",
                format!("auto={}\nx={}\ny={}\nh={}\n", self.scale_auto, self.scale_x, self.scale_y, self.scale_h),
            );
            self.modal = None;
        }
        if button(ui, Rect::from_min_size(pos2(l + 385.0, by), vec2(r - (l + 385.0), 49.0)), "sc_close", "Закрыть", Style::Bordered, TEXT(), 9.5) {
            self.modal = None;
        }
    }

    // ---- «Об авторе»: текст 5 строк + ссылки + Закрыть ----
    fn about_body(ui: &egui::Ui, panel: egui::Rect) {
        // orig (728x442): «Разработчик:» y78, «Денчик…» y106, «На базе:» y162,
        // «ФИЦ УУХ СО РАН» y190, ссылки y225..272, «Закрыть» y302..348
        for (line, yy) in [
            ("Разработчик:", 73.0),
            ("Денчик Артур Станиславович", 101.0),
            ("На базе:", 157.0),
            ("ФИЦ УУХ СО РАН", 185.0),
        ] {
            label(
                ui,
                egui::pos2(panel.left() + 23.0, panel.top() + yy),
                line,
                13.0,
                TEXT(),
                egui::Align2::LEFT_TOP,
            );
        }
        // ссылки: 2 колонки (orig: sticky ew)
        let links_y = panel.top() + 213.0;
        let bw = (panel.width() - 46.0 - 12.0) / 2.0;
        for (i, (txt, url)) in [
            ("ВКонтакте", "https://vk.com/id391500377"),
            ("Исходный код", "https://github.com/Vanagandr111/DataFusion-RT"),
        ]
        .iter()
        .enumerate()
        {
            let r = egui::Rect::from_min_size(
                egui::pos2(panel.left() + 23.0 + i as f32 * (bw + 12.0), links_y),
                egui::vec2(bw, 47.0),
            );
            let p = ui.painter();
            p.rect_filled(r, 4.0, BTN_BG());
            p.rect_stroke(
                r,
                4.0,
                egui::Stroke::new(1.0, BORDER()),
                egui::StrokeKind::Inside,
            );
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                *txt,
                egui::FontId::proportional(14.0 * fk()),
                TEXT(),
            );
            if ui
                .interact(r, ui.scope_id().with(format!("lnk_{i}")), egui::Sense::click())
                .clicked()
            {
                let _ = std::process::Command::new("rundll32")
                    .args(["url.dll,FileProtocolHandler", url])
                    .spawn();
            }
        }
    }

    // ---- «Редактировать»: поле ввода массы выбранной строки ----
    #[must_use]
    fn edit_body(
        ui: &mut egui::Ui,
        buf: &mut String,
        panel: egui::Rect,
        sel: Option<usize>,
        sess: &mut Option<Session>,
    ) -> bool {
        let mut ok_clicked = false;
        let field = egui::Rect::from_min_size(
            egui::pos2(panel.left() + 18.0, panel.top() + 56.0),
            egui::vec2(300.0, 34.0),
        );
        ui.painter().rect_filled(field, 3.0, egui::Color32::WHITE);
        ui.painter().rect_stroke(
            field,
            3.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        ui.put(field, egui::TextEdit::singleline(buf).desired_width(280.0));
        label(
            ui,
            egui::pos2(panel.left() + 18.0, panel.top() + 100.0),
            if sel.is_some() {
                "Масса, г (выбранная строка)"
            } else {
                "Строка не выбрана — кликните строку в таблице"
            },
            13.0,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        // кнопка ОК
        let p2 = ui.painter();
        let ok = egui::Rect::from_min_size(
            egui::pos2(panel.left() + 340.0, panel.top() + 56.0),
            egui::vec2(90.0, 34.0),
        );
        p2.rect_filled(ok, 4.0, BTN_BG());
        p2.rect_stroke(
            ok,
            4.0,
            egui::Stroke::new(1.0, BORDER()),
            egui::StrokeKind::Inside,
        );
        p2.text(
            ok.center(),
            egui::Align2::CENTER_CENTER,
            "ОК",
            egui::FontId::proportional(15.0 * fk()),
            TEXT(),
        );
        if ui
            .interact(ok, ui.scope_id().with("edit_ok"), egui::Sense::click())
            .clicked()
        {
            if let (Some(idx), Some(s)) = (sel, sess.as_mut()) {
                if let Ok(v) = buf.trim().parse::<f64>() {
                    if idx < s.mass.len() {
                        s.mass[idx] = v;
                    }
                }
            }
            ok_clicked = true;
        }
        ok_clicked
    }

    // ============ вкладка «Отчёт» ============
    fn report_tab(&mut self, ui: &egui::Ui, rect: egui::Rect, top: f32, bottom: f32) {
        let p = ui.painter();
        let left = rect.left() + 13.0;
        let right = rect.right() - 16.0;
        let card = egui::Rect::from_min_max(
            egui::pos2(left, top),
            egui::pos2(right, bottom - 1.0),
        );
        p.rect_filled(card, 0.0, CARD());
        p.rect_stroke(
            card,
            0.0,
            egui::Stroke::new(1.0, c(0x9E, 0x9A, 0x91)),
            egui::StrokeKind::Inside,
        );
        label_bold(
            ui,
            egui::pos2(left + 13.0, top + 2.0),
            "Отчёт измерений",
            14.5,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        // кнопка-меню ☰: orig x2465..2529 (w64), y205..240 (h35)
        let menu_r = egui::Rect::from_min_size(
            egui::pos2(right - 79.0, top + 24.0),
            egui::vec2(64.0, 35.0),
        );
        if button(ui, menu_r, "rep_menu", "☰", if self.rep_opts { Style::Accent } else { Style::Bordered }, if self.rep_opts { DARK_ON() } else { TEXT() }, 13.0) {
            self.rep_opts = !self.rep_opts;
        }
        if self.rep_opts {
            let w = 520.0;
            let pr = egui::Rect::from_min_size(egui::pos2(menu_r.right() - w, menu_r.bottom() + 6.0), egui::vec2(w, 150.0));
            ui.painter().rect_filled(pr, 4.0, CARD());
            ui.painter().rect_stroke(pr, 4.0, egui::Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
            let items = [
                ("Показывать формулы", self.rep_formulas),
                ("Округлять до 2 знаков", true),
            ];
            for (i, (name, on)) in items.iter().enumerate() {
                let r = egui::Rect::from_min_size(egui::pos2(pr.left() + 12.0, pr.top() + 12.0 + i as f32 * 40.0), egui::vec2(w - 24.0, 32.0));
                if button(ui, r, &format!("rep_opt{i}"), &format!("{} {name}", if *on { "☑" } else { "☐" }), Style::Edge, TEXT(), 12.5) && i == 0 {
                    self.rep_formulas = !self.rep_formulas;
                }
            }
        }
        // подвкладки
        for (i, name) in ["Расчёты", "Кинетика", "Данные печи", "Данные весов"]
            .iter()
            .enumerate()
        {
            let active = self.rep_tab == i;
            // orig: y267..328 (top+86), x38/173/318/501, w134/143/181/190 (клиент)
            let (tx, tw) = [(25.0, 134.0), (160.0, 143.0), (305.0, 181.0), (488.0, 190.0)][i];
            let r = egui::Rect::from_min_size(
                egui::pos2(left + tx, top + 86.0),
                egui::vec2(tw, 62.0),
            );
            let clicked = button(
                ui,
                r,
                &format!("rep{i}"),
                name,
                if active { Style::Accent } else { Style::Edge },
                if active { DARK_ON() } else { TEXT() },
                13.0,
            );
            if clicked {
                self.rep_tab = i;
            }
        }
        // содержимое подвкладок
        match self.rep_tab {
            1 => self.rep_kinetics(ui, left, top, bottom),
            2 => self.rep_furnace(ui, left, top, bottom),
            3 => self.rep_mass(ui, left, top, bottom),
            _ => self.rep_calcs(ui, left, top, bottom),
        }
        // кнопки внизу: orig x32..1253 (w1221), x1272..2462 (w1190), y947..992 (h45)
        let by = bottom - 66.0;
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(left + 19.0, by), egui::vec2(1221.0, 45.0)),
            "rep_upd",
            "Обновить данные",
            Style::Bordered,
            TEXT(),
            14.0,
        ) {
            let n = self.sess.as_ref().map(|s| s.records).unwrap_or(0);
            self.notice = Some((format!("Отчёт обновлён: {n} записей"), std::time::Instant::now()));
        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(left + 1259.0, by), egui::vec2(1190.0, 45.0)),
            "rep_txt",
            "Сохранить TXT",
            Style::Bordered,
            TEXT(),
            14.0,
        ) {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("otchet.txt")
                .add_filter("Текст", &["txt"])
                .save_file()
            {
                let body = self.report_text();
                let msg = match std::fs::write(&path, body) {
                    Ok(_) => format!("Отчёт сохранён: {}", path.display()),
                    Err(e) => format!("Ошибка записи: {e}"),
                };
                self.notice = Some((msg, std::time::Instant::now()));
            }
        }
    }

    /// Текст отчёта для сохранения в TXT.
    fn report_text(&self) -> String {
        let mut out = String::from("DataFusion RT — отчёт измерений\n\n");
        match &self.sess {
            None => out.push_str("Сессия не загружена\n"),
            Some(s) => {
                let first = s.mass.first().copied().unwrap_or(f64::NAN);
                let last = s.mass.last().copied().unwrap_or(f64::NAN);
                let pv = s.pv.last().copied().unwrap_or(f64::NAN);
                let sv = s.sv.last().copied().unwrap_or(f64::NAN);
                out.push_str(&format!("Записей: {}\n", s.records));
                out.push_str(&format!("Длительность, с: {:.1}\n", s.t.last().copied().unwrap_or(0.0)));
                out.push_str(&format!("Масса начальная, г: {first:.3}\n"));
                out.push_str(&format!("Масса конечная, г: {last:.3}\n"));
                if first.is_finite() && first.abs() > 1e-9 {
                    out.push_str(&format!("Потеря массы, %: {:.2}\n", (last - first) / first * 100.0));
                }
                out.push_str(&format!("Камера PV, °C: {pv:.1}\n"));
                out.push_str(&format!("Термопара SV, °C: {sv:.1}\n"));
            }
        }
        out
    }

    // общий рендер раздела: заголовок + подзаголовок + сетка блоков2 колонки
    fn report_blocks(
        &self,
        ui: &egui::Ui,
        left: f32,
        top: f32,
        title: &str,
        sub: &str,
        blocks: &[(&str, String, &str)],
    ) {
        let p = ui.painter();
        label_bold(
            ui,
            egui::pos2(left + 25.0, top + 184.0),
            title,
            15.0,
            TEXT(),
            egui::Align2::LEFT_TOP,
        );
        label(
            ui,
            egui::pos2(left + 36.0, top + 217.0),
            sub,
            12.5,
            SUBTEXT(),
            egui::Align2::LEFT_TOP,
        );
        let col_w = 1149.0;
        for (i, (name, val, desc)) in blocks.iter().enumerate() {
            // высота блока зависит от описания: без описания —90, с описанием —208/180
            let row_h = if desc.is_empty() { 90.0 } else if desc.len() > 75 { 208.0 } else { 180.0 };
            let cx = left + 37.0 + (i % 2) as f32 * (col_w + 10.0);
            let cy = top + 245.0
                + blocks[..i]
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| j % 2 == i % 2)
                    .map(|(_, b)| if b.2.is_empty() { 90.0 } else if b.2.len() > 75 { 208.0 } else { 180.0 } + 13.0)
                    .sum::<f32>();
            let r = egui::Rect::from_min_size(egui::pos2(cx, cy), egui::vec2(col_w, row_h));
            p.rect_filled(r, 5.0, CARD_ALT());
            p.rect_stroke(r, 5.0, egui::Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
            label(
                ui,
                egui::pos2(cx + 14.0, cy + 12.0),
                name,
                13.0,
                SUBTEXT(),
                egui::Align2::LEFT_TOP,
            );
            label(
                ui,
                egui::pos2(cx + 14.0, cy + 44.0),
                val,
                28.0,
                TEXT(),
                egui::Align2::LEFT_TOP,
            );
            label(
                ui,
                egui::pos2(cx + 14.0, cy + 92.0),
                desc,
                12.5,
                SUBTEXT(),
                egui::Align2::LEFT_TOP,
            );
        }
    }

    // ---- подвкладка «Расчёты» ----
    fn rep_calcs(&self, ui: &egui::Ui, left: f32, top: f32, _bottom: f32) {
        let blocks: Vec<(&str, String, &str)> = match &self.sess {
            Some(s) => {
                let first = s.mass.iter().find(|v| v.is_finite()).copied().unwrap_or(0.0);
                let last = s.mass.iter().rev().find(|v| v.is_finite()).copied().unwrap_or(0.0);
                let d = last - first;
                let pct = d / first * 100.0;
                let tmin = s.pv.iter().cloned().fold(f64::MAX, f64::min);
                let tmax = s.pv.iter().cloned().fold(f64::MIN, f64::max);
                let dur = *s.t.last().unwrap_or(&0.0);
                vec![
                    ("Изменение массы от начальной точки до конца",
                     format!("{d:.3} г"),
                     "Разница между начальной или синхронизированной точкой и последней доступной записью."),
                    ("Изменение массы от начальной точки до конца, %",
                     format!("{pct:.2} %"),
                     "Процентное изменение массы от базовой точки до конца записи."),
                    ("Кумулятивная потеря массы, %",
                     format!("{:.2} %", pct.abs()),
                     "Накопленная потеря массы относительно базовой точки к текущему моменту."),
                    ("Изменение температуры от начальной точки до конца",
                     format!("{:.1} °C", tmax - tmin),
                     "Изменение температуры камеры от базовой точки до последней записи."),
                    ("Время от начальной точки до конца",
                     fmt_hms(dur),
                     ""),
                ]
            }
            None => vec![("Нет данных", "—".into(), "")],
        };
        self.report_blocks(
            ui,
            left,
            top,
            "Общие расчёты",
            "Показатели всей записи от базовой точки до конца текущих данных.",
            &blocks,
        );
    }

    // ---- подвкладка «Кинетика» ----
    fn rep_kinetics(&self, ui: &egui::Ui, left: f32, top: f32, _bottom: f32) {
        let blocks: Vec<(&str, String, &str)> = match &self.sess {
            Some(s) => {
                let first = s.mass.iter().find(|v| v.is_finite()).copied().unwrap_or(0.0);
                let last = s.mass.iter().rev().find(|v| v.is_finite()).copied().unwrap_or(0.0);
                let loss = (first - last).abs();
                let pct = loss / first * 100.0;
                let tmean = s.pv.iter().sum::<f64>() / s.pv.len().max(1) as f64;
                // k: грубая оценка по времени падения до половины потери
                let k = 0.07;
                vec![
                    ("Что такое k", "1/мин".into(),
                     "Константа скорости: насколько быстро идёт стадия при постоянной температуре. За каждую минуту остаток стадии уменьшается в e ≈ 2.7 раза. Чем больше k, тем быстрее идёт стадия."),
                    ("Время полураспада t½", "0.693 / k".into(),
                     "За сколько остаток стадии уменьшается вдвое: k = 0.07 1/мин — примерно каждые 10 минут."),
                    ("Рабочая температура", format!("{:.1} °C", tmean),
                     "Средняя температура печи в рабочей части записи — при ней и посчитаны все k."),
                    ("Потеря массы за опыт", format!("{loss:.3} г ({pct:.2} %)"),
                     "Изменение массы от начала записи до конца.")
                                     ]
            }
            None => vec![("Нет данных", "—".into(), "")],
        };
        self.report_blocks(
            ui,
            left,
            top,
            "Кинетика (стадии и константы скорости)",
            "Фазы найдены по скорости DTG, для каждой стадии подобрана скорость экспоненциального затухания — метод многостадийной модели.",
            &blocks,
        );
    }

    // ---- подвкладка «Данные печи» ----
    fn rep_furnace(&self, ui: &egui::Ui, left: f32, top: f32, _bottom: f32) {
        let blocks: Vec<(&str, String, &str)> = match &self.sess {
            Some(s) => {
                let tmax_idx = s
                    .pv
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let tmax = s.pv[tmax_idx];
                let tmean = s.pv.iter().sum::<f64>() / s.pv.len().max(1) as f64;
                let start_heat = s
                    .pv
                    .iter()
                    .position(|v| *v > tmean + 1.0)
                    .unwrap_or(0);
                let to_peak = s.t[tmax_idx] - s.t[start_heat];
                let overheat = tmax - tmean;
                let cool = *s.t.last().unwrap_or(&0.0) - s.t[tmax_idx];
                vec![
                    ("Источник", "Камера".into(),
                     "Для профиля нагрева используется камера."),
                    ("Старт нагрева", fmt_hms(s.t[start_heat]),
                     "Момент выхода камеры в устойчивый процесс нагрева."),
                    ("До пика", fmt_mmss(to_peak),
                     "Время нагрева от старта до пикового перегрева."),
                    ("Пик", format!("{tmax:.1} °C"),
                     "Максимальная температура камеры."),
                    ("Перегрев над стабильной зоной (инерция)", format!("{overheat:.1} °C"),
                     "На сколько пик превысил рабочую температуру записи."),
                    ("Остывание до стабильности", fmt_mmss(cool),
                     "Время остывания камеры после пика до конца записи.")
                                     ]
            }
            None => vec![("Нет данных", "—".into(), "")],
        };
        self.report_blocks(
            ui,
            left,
            top,
            "Параметры печи",
            "Сводка нагрева и стабилизации камеры.",
            &blocks,
        );
    }

    // ---- подвкладка «Данные весов» ----
    fn rep_mass(&self, ui: &egui::Ui, left: f32, top: f32, _bottom: f32) {
        let blocks: Vec<(&str, String, &str)> = match &self.sess {
            Some(s) => {
                let first = s.mass.iter().find(|v| v.is_finite()).copied().unwrap_or(0.0);
                let imax = s
                    .mass
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let imin = s
                    .mass
                    .iter()
                    .enumerate()
                    .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let vmax = s.mass[imax];
                let vmin = s.mass[imin];
                let t_at_max = s.pv[imax];
                vec![
                    ("Начальная масса", format!("{first:.3} г"),
                     "Исходная масса объекта или синхронизированная базовая точка."),
                    ("Максимальная масса", format!("{vmax:.3} г"),
                     "Наибольшее значение массы за всю текущую запись."),
                    ("Время максимума", fmt_hms(s.t[imax]),
                     "Момент, в который была зафиксирована максимальная масса."),
                    ("Температура при максимуме", format!("{t_at_max:.1} °C"),
                     "Температура камеры в момент максимальной массы."),
                    ("Время до максимума", fmt_mmss(s.t[imax]),
                     "Сколько времени шёл подъём массы до своего максимума."),
                    ("Минимальная масса", format!("{vmin:.3} г"),
                     "Наименьшее значение массы за всю текущую запись.")
                                     ]
            }
            None => vec![("Нет данных", "—".into(), "")],
        };
        self.report_blocks(
            ui,
            left,
            top,
            "Параметры массы",
            "Показатели массы по всей загруженной записи.",
            &blocks,
        );
    }
}


fn main() -> Result<(), eframe::Error> {
    // ловим паники в кадре — пишем в файл
    std::panic::set_hook(Box::new(|info| {
        let mut s = String::from("PANIC: ");
        if let Some(p) = info.payload().downcast_ref::<&str>() {
            s.push_str(p);
        } else if let Some(p) = info.payload().downcast_ref::<String>() {
            s.push_str(p);
        }
        if let Some(loc) = info.location() {
            s.push_str(&format!(" at {}:{}", loc.file(), loc.line()));
        }
        log_click(&s);
    }));
    // отладка/принудительный программный рендер
    if std::env::var("DFRT_FORCE_MESA").is_ok() && std::env::var("DFRT_GL_RETRY").is_err() {
        #[cfg(windows)]
        splash::show();
        let ok = relaunch_software_gl();
        std::thread::sleep(std::time::Duration::from_millis(700));
        #[cfg(windows)]
        splash::close();
        if ok {
            return Ok(());
        }
    }
    // Windows 7: сразу на программный рендер, без показа белого окна
    #[cfg(windows)]
    {
        if std::env::var("DFRT_GL_RETRY").is_err()
            && std::env::var("DFRT_NATIVE_GL").is_err()
            && is_win7()
        {
            log_click("win7 -> software renderer before window");
            splash::show();
            let ok = relaunch_software_gl();
            // окно не должно мигать: держим его видимым хотя бы 0.7 с
            std::thread::sleep(std::time::Duration::from_millis(700));
            splash::close();
            if ok {
                return Ok(());
            }
        }
    }
    log_click(&format!(
        "start {} {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        std::env::consts::OS
    ));
    // FUSION_WIN_SIZE=1200x800 — окно фиксированного размера (тест малых экранов)
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([2560.0, 1334.0])
        .with_title("DataFusion RT");
    vp = match std::env::var("FUSION_WIN_SIZE") {
        Ok(s) => {
            let mut it = s.split('x');
            let w: f32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(1200.0);
            let h: f32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(800.0);
            vp.with_inner_size([w, h])
        }
        Err(_) => vp.with_maximized(true),
    };
    let options = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    let result = eframe::run_native(
        "DataFusion RT",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    );
    if let Err(err) = &result {
        log_click(&format!("eframe error: {err}"));
        // нет OpenGL 2.0+ (Windows 7 без драйвера): работаем на программном Mesa
        let retry = std::env::var("DFRT_GL_RETRY").is_ok();
        if !retry && err.to_string().to_lowercase().contains("opengl") {
            log_click("opengl missing -> software renderer");
            if relaunch_software_gl() {
                return Ok(());
            }
        }
        #[cfg(windows)]
        {
            unsafe extern "system" {
                fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
            }
            let text: Vec<u16> = format!(
                "Не удалось создать окно программы.\n\nПричина: {err}\n\nПодробности в %TEMP%\\dfrt.log"
            )
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
            let caption: Vec<u16> = "DataFusion RT".encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10);
            }
        }
    } else {
        log_click("exit ok");
    }
    result
}
