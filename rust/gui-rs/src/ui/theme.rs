//! Палитра и примитивы рисования: один источник цветов и шрифтов.
use eframe::egui;
use eframe::egui::{Color32, FontId, Pos2, Rect, Ui};

/// Коэффициент перевода логических единиц Tkinter в пиксели окна.
pub const SC: f32 = 1.3;
/// Масштаб шрифтов относительно базового кегля Tkinter.
pub fn fk() -> f32 {
    1.5
}

pub const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn is_light() -> bool {
    LIGHT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn app_bg() -> Color32 {
    if is_light() { c(0xF2, 0xF5, 0xF8) } else { c(0x0B, 0x11, 0x17) }
}
pub fn card() -> Color32 {
    if is_light() { c(0xFF, 0xFF, 0xFF) } else { c(0x16, 0x1F, 0x29) }
}
pub fn card_alt() -> Color32 {
    if is_light() { c(0xE9, 0xEF, 0xF4) } else { c(0x1C, 0x27, 0x33) }
}
pub fn accent() -> Color32 {
    if is_light() { c(0x0F, 0x8F, 0x80) } else { c(0x3E, 0xCF, 0xBC) }
}
pub fn text() -> Color32 {
    if is_light() { c(0x11, 0x1A, 0x22) } else { c(0xE8, 0xEE, 0xF4) }
}
pub fn subtext() -> Color32 {
    if is_light() { c(0x55, 0x63, 0x70) } else { c(0x9A, 0xA8, 0xB6) }
}
pub fn border() -> Color32 {
    if is_light() { c(0xC3, 0xCD, 0xD6) } else { c(0x33, 0x44, 0x59) }
}
pub fn dark_on() -> Color32 {
    c(0x08, 0x10, 0x16)
}
pub fn warning() -> Color32 {
    c(0xE0, 0xB0, 0x3A)
}

pub fn label(ui: &mut Ui, pos: Pos2, s: &str, size: f32, col: Color32, align: egui::Align2) {
    ui.painter().text(
        pos,
        align,
        s,
        FontId::proportional(size * fk()),
        col,
    );
}

pub fn label_semi(ui: &mut Ui, pos: Pos2, s: &str, size: f32, col: Color32, align: egui::Align2) {
    ui.painter().text(
        pos,
        align,
        s,
        FontId::new(size * fk(), egui::FontFamily::Name("ss".into())),
        col,
    );
}


/// Текст с переносом по словам в заданной ширине (как wraplength у ttk.Label).
pub fn label_wrap(ui: &mut Ui, pos: Pos2, s: &str, size: f32, col: Color32, max_w: f32) {
    let galley = ui.ctx().fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::simple(
            s.to_owned(),
            FontId::proportional(size * fk()),
            col,
            max_w,
        );
        job.wrap.max_width = max_w;
        f.layout_job(job)
    });
    ui.painter().galley(pos, galley, col);
}

/// Кнопка в стиле ttk: Bordered — мягкая с рамкой, Accent — заливка акцентом.
pub fn button(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    caption: &str,
    accent_fill: bool,
    fg: Color32,
    size: f32,
) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(id), egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if accent_fill {
        accent()
    } else if hovered {
        card_alt()
    } else {
        card_alt()
    };
    let p = ui.painter();
    p.rect_filled(rect, 4.0, fill);
    p.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, if accent_fill { accent() } else { border() }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        caption,
        FontId::proportional(size * fk()),
        fg,
    );
    resp.clicked()
}

/// Поле ввода в стиле ttk.Entry: фон, рамка, текст слева.
pub fn entry(ui: &mut Ui, rect: Rect, buf: &mut String, size: f32) -> egui::Response {
    let p = ui.painter();
    p.rect_filled(rect, 3.0, c(0x24, 0x31, 0x40));
    p.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, border()),
        egui::StrokeKind::Inside,
    );
    let te = egui::TextEdit::singleline(buf)
        .frame(egui::Frame::NONE)
        .text_color(text())
        .font(FontId::proportional(size * fk()))
        .margin(egui::Margin::symmetric(8, 4));
    ui.put(rect.shrink2(egui::vec2(2.0, 2.0)), te)
}

/// Чекбокс в стиле ttk.Checkbutton: квадрат 18x18 + подпись.
pub fn checkbox(ui: &mut Ui, rect: Rect, on: bool, caption: &str, size: f32) -> bool {
    let sq = Rect::from_min_size(egui::pos2(rect.left() - 18.0, rect.top()), egui::vec2(18.0, 18.0));
    let p = ui.painter();
    p.rect_filled(sq, 3.0, if on { accent() } else { card_alt() });
    p.rect_stroke(
        sq,
        3.0,
        egui::Stroke::new(1.0, if on { accent() } else { border() }),
        egui::StrokeKind::Inside,
    );
    if on {
        p.text(
            sq.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            FontId::proportional(14.0 * fk()),
            dark_on(),
        );
    }
    p.text(
        egui::pos2(rect.left(), rect.top()),
        egui::Align2::LEFT_TOP,
        caption,
        FontId::proportional(size * fk()),
        text(),
    );
    ui.interact(rect.expand(4.0), ui.scope_id().with("cb"), egui::Sense::click())
        .clicked()
}
