//! Los colores de toda la app. Ninguna pantalla escribe un color propio: los pide aquí con
//! `theme::colors()` cada vez que dibuja.

use eframe::egui::{Color32, Context, Stroke, Visuals};

/// Los colores de un tema, con los nombres de «Base visual» del diseño.
#[derive(Debug)]
pub struct Colors {
    /// Fondo del inicio y de la barra lateral.
    pub panel: Color32,
    /// Tarjetas y ventanas.
    pub card: Color32,
    pub field: Color32,
    pub button: Color32,
    pub line: Color32,
    /// Borde de lo que se puede usar.
    pub control_line: Color32,
    pub text: Color32,
    /// Títulos, nombres y botones.
    pub strong: Color32,
    /// Acción principal y enlaces.
    pub accent: Color32,
    /// Texto sobre `accent`.
    pub on_accent: Color32,
    pub selected: Color32,
    /// El nombre RepoDeck.
    pub brand: Color32,
    /// Limpio, listo y líneas agregadas.
    pub ok: Color32,
    /// Con cambios.
    pub warn: Color32,
    /// Errores y líneas eliminadas.
    pub error: Color32,
    /// En marcha, y los nombres de archivo.
    pub busy: Color32,
    pub terminal: Terminal,
}

/// Los colores de la terminal, que también usa Claude Code.
#[derive(Debug)]
pub struct Terminal {
    pub background: Color32,
    pub text: Color32,
    pub cursor: Color32,
    pub selection: Color32,
    pub ansi: [Color32; 16],
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// El Darcula de JetBrains, con los tonos ajustados que marca la lámina «Paletas» y el gris 8 de la
/// terminal más claro.
static DARCULA: Colors = Colors {
    panel: rgb(0x3c_3f_41),
    card: rgb(0x2b_2b_2b),
    field: rgb(0x45_49_4a),
    button: rgb(0x4c_50_52),
    line: rgb(0x5e_60_60),
    control_line: rgb(0x8b_99_9f),
    text: rgb(0xbb_bb_bb),
    strong: rgb(0xff_ff_ff),
    accent: rgb(0x73_ad_f7),
    on_accent: rgb(0x00_00_00),
    selected: rgb(0x36_58_80),
    brand: rgb(0xda_9e_6b),
    ok: rgb(0x4f_c4_14),
    warn: rgb(0xe5_bf_00),
    error: rgb(0xff_86_83),
    busy: rgb(0x28_b3_ff),
    terminal: Terminal {
        background: rgb(0x2b_2b_2b),
        text: rgb(0xbb_bb_bb),
        cursor: rgb(0x73_ad_f7),
        selection: rgb(0x36_58_80),
        ansi: [
            rgb(0x00_00_00),
            rgb(0xf0_52_4f),
            rgb(0x5c_96_2c),
            rgb(0xa6_8a_0d),
            rgb(0x39_93_d4),
            rgb(0xa7_71_bf),
            rgb(0x00_a3_a3),
            rgb(0x80_80_80),
            rgb(0x7b_7b_7b),
            rgb(0xff_40_50),
            rgb(0x4f_c4_14),
            rgb(0xe5_bf_00),
            rgb(0x1f_b0_ff),
            rgb(0xed_7e_ed),
            rgb(0x00_e5_e5),
            rgb(0xff_ff_ff),
        ],
    },
};

/// Los del tema en uso.
pub fn colors() -> &'static Colors {
    &DARCULA
}

/// Pinta con el tema en uso todo lo que egui dibuja por su cuenta.
pub fn apply(ctx: &Context) {
    ctx.set_theme(eframe::egui::Theme::Dark);
    ctx.all_styles_mut(|style| style.visuals = visuals(Visuals::dark()));
}

fn visuals(mut visuals: Visuals) -> Visuals {
    let c = colors();
    visuals.override_text_color = Some(c.text);
    visuals.weak_text_color = Some(c.text);
    visuals.hyperlink_color = c.accent;
    visuals.warn_fg_color = c.warn;
    visuals.error_fg_color = c.error;
    visuals.panel_fill = c.panel;
    visuals.window_fill = c.card;
    visuals.window_stroke = Stroke::new(1.0, c.line);
    visuals.extreme_bg_color = c.field;
    visuals.faint_bg_color = c.card;
    visuals.selection.bg_fill = c.selected;
    visuals.selection.stroke = Stroke::new(1.0, c.accent);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, c.text);
    for (state, fill, line) in [
        (&mut widgets.inactive, c.button, c.control_line),
        (&mut widgets.hovered, c.field, c.accent),
        (&mut widgets.active, c.selected, c.accent),
        (&mut widgets.open, c.field, c.accent),
    ] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.fg_stroke = Stroke::new(1.0, c.strong);
        state.corner_radius = eframe::egui::CornerRadius::same(6);
        state.expansion = 0.0;
    }
    visuals
}
