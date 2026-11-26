//! Окно «Настройки» — каркас; наполняется по spec_settings.json.
use super::theme::*;
use eframe::egui;
use eframe::egui::{vec2, Align2, Rect, Ui};

pub struct SettingsState {
    pub port_scale: String,
    pub port_furnace: String,
    pub test_mode: bool,
    pub tab: usize,
}

pub fn draw(ui: &mut Ui, panel: Rect, st: &mut SettingsState) -> bool {
    let o = panel.min;
    let mut close = false;
    let _ = (&mut st.port_scale, &mut st.port_furnace);
    label_semi(
        ui,
        o + vec2(11.54 * SC, 7.69 * SC),
        "⚙ Параметры подключения и оформления",
        17.0,
        text(),
        Align2::LEFT_TOP,
    );
    let _ = (st.test_mode);
    close
}
