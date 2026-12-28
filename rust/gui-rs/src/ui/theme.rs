//! Палитра и примитивы рисования: один источник цветов и шрифтов.
use eframe::egui;
use eframe::egui::{vec2, Align2, Color32, FontId, Pos2, Rect, Ui};

/// Коэффициент перевода логических единиц Tkinter в пиксели окна.
pub const SC: f32 = 1.3;
/// Компенсация мелкого экрана: 1.0 при полном масштабе, до 2.0 на маленьком.
static TEXT_K: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F800000);

/// Пользовательский масштаб текста главного окна (кнопки −/+ в шапке и в настройках).
static USER_K: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F800000);

pub fn set_user_k(k: f32) {
    USER_K.store(k.clamp(0.7, 1.8).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub fn user_k() -> f32 {
    f32::from_bits(USER_K.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn set_text_k(k: f32) {
    TEXT_K.store(k.clamp(1.0, 2.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub fn text_k() -> f32 {
    f32::from_bits(TEXT_K.load(std::sync::atomic::Ordering::Relaxed))
}

/// Масштаб шрифтов относительно базового кегля Tkinter.
pub fn fk() -> f32 {
    1.65 * text_k()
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

// ---------- токены из app/theme.py + blueprint_settings.json ----------
/// header_bg / input_bg окна настроек (#0F1821).
pub fn header_bg() -> Color32 {
    c(0x0F, 0x18, 0x21)
}
/// Заливка SettingsSoft.TButton (#1C2733).
pub fn soft_fill() -> Color32 {
    if is_light() { c(0xEE, 0xF2, 0xF7) } else { c(0x1C, 0x27, 0x33) }
}
/// Рамка секции Section.TLabelframe (#243140).
pub fn section_border() -> Color32 {
    c(0x24, 0x31, 0x40)
}
/// Чёткая светло-серая линия рамки секции — снята с оригинала (ridge Labelframe).
pub fn frame_line() -> Color32 {
    if is_light() { c(0x8A, 0x94, 0x9E) } else { c(0x9E, 0x9A, 0x91) }
}
/// Видимая рамка кнопок, полей ввода, ComboBox и квадратов чекбоксов.
pub fn widget_line() -> Color32 {
    if is_light() { c(0x9A, 0xA5, 0xB0) } else { c(0x6E, 0x7C, 0x8A) }
}
/// Кегль виджетов: база Tkinter × коэффициент плотности.
pub fn tf(x: f32) -> f32 {
    x * 1.35
}
/// Disabled-акцент кнопки «Сохранить» (#234A49).
pub fn accent_dim() -> Color32 {
    c(0x23, 0x4A, 0x49)
}
/// Рамка disabled-акцента (#2E5F5C).
pub fn accent_dim_border() -> Color32 {
    c(0x2E, 0x5F, 0x5C)
}
/// Текст disabled-кнопки (#536273).
pub fn disabled_text() -> Color32 {
    c(0x53, 0x62, 0x73)
}
/// Янтарный текст баннера (#FBBF24).
pub fn amber() -> Color32 {
    c(0xFB, 0xBF, 0x24)
}
/// Успех (#34D399).
pub fn success() -> Color32 {
    c(0x34, 0xD3, 0x99)
}
/// Тёмная плашка баннера / поле ввода (#101820 / #0F1821).
pub fn banner_bg() -> Color32 {
    c(0x10, 0x18, 0x20)
}

/// Section.TLabelframe: фон #161F29, чёткая рамка, заголовок на линии рамки.
/// Возвращает внутреннюю область под содержимое.
pub fn section_box(ui: &mut Ui, rect: Rect, title: &str) -> Rect {
    let p = ui.painter();
    p.rect_filled(rect, 2.0, card());
    p.rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, section_border()),
        egui::StrokeKind::Inside,
    );
    let tp = egui::pos2(rect.left() + 12.0 * SC, rect.top());
    p.rect_filled(
        Rect::from_min_size(tp - vec2(2.0, 8.0 * SC), vec2(110.0 * SC, 16.0 * SC)),
        0.0,
        card(),
    );
    label(ui, tp, title, 11.5, text(), Align2::LEFT_TOP);
    Rect::from_min_max(
        rect.min + vec2(12.0 * SC, 44.0 * SC),
        rect.max - vec2(12.0 * SC, 12.0 * SC),
    )
}

/// Card.TFrame: заливка карточки без рамки.
pub fn card_box(ui: &mut Ui, rect: Rect) {
    ui.painter().rect_filled(rect, 0.0, card());
}

/// Кнопка SettingsSoft: #1C2733 + рамка #243140, паддинг (20, 14).
pub fn soft_btn(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    caption: &str,
    size: f32,
) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(id), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, if resp.hovered() { card_alt() } else { soft_fill() });
    p.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, section_border()),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(size * fk()),
        text(),
    );
    resp.clicked()
}

/// Кнопка SettingsAccent: #3ECFBC, текст #081016.
pub fn accent_btn(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    caption: &str,
    size: f32,
) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(id), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, accent());
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(size * fk()),
        dark_on(),
    );
    resp.clicked()
}

/// Disabled-акцент (кнопка «Сохранить» при автосохранении): #234A49 + #536273.
pub fn accent_disabled_btn(ui: &mut Ui, rect: Rect, caption: &str, size: f32) {
    let p = ui.painter();
    p.rect_filled(rect, 4.0, accent_dim());
    p.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, accent_dim_border()),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(size * fk()),
        disabled_text(),
    );
}

/// Раскладка строки настроек: 3 колонки (лейбл / контрол / пояснение).
/// Ширины — по blueprint_settings.json для секции шириной `w`.
pub struct RowCols {
    pub label: Rect,
    pub control: Rect,
    pub hint: Rect,
}

/// `w` — ширина секции (без внутренних отступов), `y` — верх строки, `h` — высота строки.
pub fn settings_row(area: Rect, y: f32, h: f32, ctrl_x: f32, hint_x: f32) -> RowCols {
    let px = |v: f32| v * SC;
    // Колонки по чертежу: лейбл x=13.1, контрол ctrl_x, пояснение hint_x
    // (относительно секции; area уже смещена на +2 design внутри секции).
    let label_x = px(11.1);
    let label_w = px(ctrl_x - 26.1);
    let ctrl_off = px(ctrl_x - 2.0);
    let hint_off = px(hint_x - 2.0);
    let top = area.min.y + y;
    let control_w = (hint_off - ctrl_off - px(13.0)).max(px(120.0));
    let hint_w = (area.width() - hint_off - px(13.0)).max(px(120.0));
    RowCols {
        label: Rect::from_min_size(egui::pos2(area.min.x + label_x, top), vec2(label_w, h)),
        // поле ввода на6.15 design выше лейбла (чертёж:126.9 против133.1)
        control: Rect::from_min_size(
            egui::pos2(area.min.x + ctrl_off, top - px(6.15)),
            vec2(control_w, h),
        ),
        // пояснение на15.4 design выше лейбла (чертёж:41.5 против56.9)
        hint: Rect::from_min_size(
            egui::pos2(area.min.x + hint_off, top - px(15.4)),
            vec2(hint_w, h),
        ),
    }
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
    // интерьер поля ввода в оригинале #0F1821 (замер скриншота), рамка #243140
    p.rect_filled(rect, 3.0, c(0x0F, 0x18, 0x21));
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


// ================= interactive widgets (новый стандарт) =================

/// Фон при наведении (#243140) — заметно светлее inactive.
pub fn hover_fill() -> Color32 {
    c(0x24, 0x31, 0x40)
}

/// Фон нажатия.
pub fn press_fill() -> Color32 {
    c(0x2E, 0x5F, 0x5C)
}

/// Единый стиль живых виджетов: inactive / hover / active / disabled.
pub fn install_widget_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
    let w = &mut style.visuals.widgets;
    w.noninteractive.bg_fill = card();
    w.noninteractive.weak_bg_fill = card();
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0, section_border());
    w.noninteractive.fg_stroke = egui::Stroke::new(1.0, text());

    w.inactive.bg_fill = c(0x3A, 0x4B, 0x5E);
    w.inactive.weak_bg_fill = soft_fill();
    w.inactive.bg_stroke = egui::Stroke::new(1.0, widget_line());
    w.inactive.corner_radius = egui::CornerRadius::same(1);
    w.inactive.fg_stroke = egui::Stroke::new(1.0, text());

    w.hovered.bg_fill = hover_fill();
    w.hovered.weak_bg_fill = hover_fill();
    w.hovered.bg_stroke = egui::Stroke::new(1.0, accent());
    w.hovered.corner_radius = egui::CornerRadius::ZERO;
    w.hovered.fg_stroke = egui::Stroke::new(1.5, text());

    w.active.bg_fill = press_fill();
    w.active.weak_bg_fill = press_fill();
    w.active.bg_stroke = egui::Stroke::new(1.0, accent());
    w.active.corner_radius = egui::CornerRadius::ZERO;
    w.active.fg_stroke = egui::Stroke::new(1.5, text());

    style.visuals.selection.bg_fill = accent();
    style.visuals.selection.stroke = egui::Stroke::new(1.0, dark_on());
    style.visuals.extreme_bg_color = header_bg();
    style.visuals.faint_bg_color = card_alt();
    style.visuals.panel_fill = app_bg();
    style.visuals.window_fill = card();
    style.visuals.window_corner_radius = egui::CornerRadius::same(2);
    style.spacing.scroll.bar_width = 10.0;
    style.spacing.scroll.floating = false;
    style.spacing.button_padding = egui::vec2(16.0, 10.0);
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.interact_size.y = 30.0;
    });
}

/// Курсор-рука на интерактивных элементах.
pub fn pointing(resp: egui::Response) -> egui::Response {
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Карточка: фон #161F29, без рамки.
pub fn frame_card() -> egui::Frame {
    egui::Frame::NONE
        .fill(card())
        .inner_margin(egui::Margin::same(20))
}

/// Секция Section.TLabelframe: фон + рамка.
pub fn frame_section() -> egui::Frame {
    egui::Frame::NONE
        .fill(card())
        .stroke(egui::Stroke::new(1.0, frame_line()))
        .corner_radius(egui::CornerRadius::same(1))
        .inner_margin(egui::Margin::same(14))
}

/// Плашка баннера: тёмный фон, без яркой рамки.
pub fn frame_banner() -> egui::Frame {
    egui::Frame::NONE
        .fill(header_bg())
        .corner_radius(egui::CornerRadius::ZERO)
        .inner_margin(egui::Margin::symmetric(14, 10))
}

/// Кнопка SettingsSoft как живой виджет.
pub fn soft_button(text_label: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text_label.into()).size(tf(15.0)))
        .fill(soft_fill())
        .stroke(egui::Stroke::new(1.0, widget_line()))
        .corner_radius(egui::CornerRadius::ZERO)
}

/// Кнопка SettingsAccent как живой виджет.
pub fn accent_button(text_label: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text_label.into())
            .size(tf(15.0))
            .color(dark_on()),
    )
    .fill(accent())
    .stroke(egui::Stroke::new(1.0, widget_line()))
    .corner_radius(egui::CornerRadius::same(1))
}
