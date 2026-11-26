//! Окно «Масштаб графика» — координаты из spec_scale.json (логические единицы Tkinter).
use super::theme::*;
use eframe::egui;
use eframe::egui::{vec2, Align2, Rect, Ui};

pub struct ScaleState {
    pub auto: bool,
    pub x: String,
    pub y: String,
    pub h: String,
}

/// Рисует окно. Возвращает true, если пользователь закрыл его кнопкой.
pub fn draw(ui: &mut Ui, panel: Rect, st: &mut ScaleState) -> bool {
    let o = panel.min; // начало клиентской области окна
    let mut close = false;

    label_semi(
        ui,
        o + vec2(15.38 * SC, 15.38 * SC),
        "Параметры масштаба",
        13.0,
        text(),
        Align2::LEFT_TOP,
    );
    // подзаголовок: две строки, wraplength 520 (spec: 500.77x46.15)
    const SUB: &str = "Настройки применяются ко всем режимам графика и сохраняются для PNG.";
    let mut parts = SUB.splitn(2, "и сохраняются");
    let sub1 = parts.next().unwrap_or(SUB).trim_end();
    let sub2 = parts.next().unwrap_or("");
    label(
        ui,
        o + vec2(15.38 * SC, 45.38 * SC),
        sub1,
        10.5,
        text(),
        Align2::LEFT_TOP,
    );
    label(
        ui,
        o + vec2(15.38 * SC, 45.38 * SC + 20.0 * SC),
        sub2,
        10.5,
        text(),
        Align2::LEFT_TOP,
    );

    // чекбокс «Автомасштабирование» (spec: y 103.08, h 26.15)
    let cb = Rect::from_min_size(o + vec2(15.38 * SC, 103.08 * SC), vec2(184.62 * SC, 26.15 * SC));
    if checkbox(ui, cb, st.auto, "Автомасштабирование", 10.5) {
        st.auto = !st.auto;
    }

    // три поля: подпись (col 0) и entry (col 1) в одной строке
    let rows: [(&str, &str, f32, f32); 3] = [
        ("Длина оси X, сек", "Сколько последних секунд держать в окне в ручном режиме.", 140.77, 139.23),
        ("Длина оси Y", "Высота видимого диапазона по Y в ручном режиме.", 176.92, 175.38),
        ("Запас сверху", "Сколько добавлять сверху от текущего максимума.", 213.08, 211.54),
    ];
    for (i, (name, hint, ly, ey)) in rows.iter().enumerate() {
        label(
            ui,
            o + vec2(15.38 * SC, ly * SC),
            name,
            10.5,
            text(),
            Align2::LEFT_TOP,
        );
        let er = Rect::from_min_size(
            o + vec2(140.77 * SC, ey * SC),
            vec2(463.85 * SC, 28.46 * SC),
        );
        let buf = match i {
            0 => &mut st.x,
            1 => &mut st.y,
            _ => &mut st.h,
        };
        entry(ui, er, buf, 10.5);
        // подсказка идёт строкой ниже (spec: row+1, наложение как в оригинале)
        label(
            ui,
            o + vec2(15.38 * SC, (ly + 24.62) * SC),
            hint,
            9.5,
            subtext(),
            Align2::LEFT_TOP,
        );
    }

    // кнопки: frame y290.0 h38.46, Применить 284.62 шириной, Закрыть 293.85
    let by = o + vec2(15.38 * SC, 290.0 * SC);
    let r1 = Rect::from_min_size(by + vec2(0.0, 0.77 * SC), vec2(284.62 * SC, 36.15 * SC));
    if button(ui, r1, "scale_apply", "Применить", true, dark_on(), 10.5) {
        let _ = std::fs::write(
            r"D:\projects\labforge-rust\plot_scale.txt",
            format!("auto={}\nx={}\ny={}\nh={}\n", st.auto, st.x, st.y, st.h),
        );
        close = true;
    }
    let r2 = Rect::from_min_size(
        by + vec2(295.38 * SC, 0.0),
        vec2(293.85 * SC, 38.46 * SC),
    );
    if button(ui, r2, "scale_close", "Закрыть", false, text(), 10.5) {
        close = true;
    }
    close
}
