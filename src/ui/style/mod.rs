//! Controles de las pantallas, según «Base visual» del diseño.

mod buttons;
mod containers;
mod files;
mod inputs;
mod marks;
mod scroll;
mod text;

use eframe::egui::style::Spacing;
use eframe::egui::{self, Context, CornerRadius, FontId, Ui, vec2};

use crate::ui::theme::{self, Theme};

pub use buttons::{
    INLINE, MORE, add, back, buttons, check_button, checkbox, chip, compact, danger, github,
    icon_button, inline_pair, more, primary, quiet, secondary, selector, selector_widths, small,
    tab, way, wide, width_of,
};
pub use containers::{
    Row, beside, blank, card, entry, floating, modal, notice, rule, rule_across, scroll_in_modal,
    top_modal, trailing, warning_box,
};
pub use files::{
    code_block, command, diff_lines, diff_view, draft_view, file_view, markdown, marked_file,
};
pub use inputs::{
    Closed, choice_card, choices, code_field, field, labeled_field, list, option, segmented,
    segmented_width, select, small_choices, state_card, switch, text_area,
};
pub use marks::{
    avatar, caution_icon, check, check_icon, counter, dot, error_icon, field_name, focus_ring,
    name, named_for, quiet_check_icon, scroll_keys, waiting, warning, warning_icon, working_icon,
};
pub use scroll::{CHANNEL, CHANNELS, own_fills, scroll_in_margin};
pub use text::{brief, code, heading, line, marked, message, strong, text_width, title, warned};

const RADIUS: CornerRadius = CornerRadius::same(6);
const ICON: f32 = 16.0;

/// Los colores y las medidas de toda la app.
pub fn install(ctx: &Context, theme: Theme) {
    theme::select(ctx, theme);
    ctx.all_styles_mut(|style| measure(&mut style.spacing));
}

/// Las medidas de lo que se dibuje después en `ui`. Los colores los pone `theme::select`.
pub fn apply(ui: &mut Ui) {
    measure(ui.spacing_mut());
}

fn measure(spacing: &mut Spacing) {
    spacing.item_spacing = vec2(8.0, 8.0);
    spacing.button_padding = vec2(14.0, 6.0);
    spacing.interact_size.y = 30.0;
    scroll::measure(spacing);
}

fn font_of(ui: &Ui) -> FontId {
    egui::TextStyle::Body.resolve(ui.style())
}
