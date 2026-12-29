//! Los colores de toda la app. Ninguna pantalla escribe un color propio: los pide aquí con
//! `theme::colors()` cada vez que dibuja.

use eframe::egui::{self, Color32, Context, CornerRadius, Stroke, Visuals};

use crate::core::theme::set_current;
pub use crate::core::theme::{Theme, current};

mod palettes;
pub mod picker;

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
    /// Fechas, rutas y explicaciones.
    pub muted: Color32,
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

impl Colors {
    /// El color de un aviso en una fila. En la elegida, los de aviso no se leen bien en todos los
    /// temas.
    pub fn warning_on(&self, color: Color32, selected: bool) -> Color32 {
        if selected { self.strong } else { color }
    }

    /// El fondo de una línea que lleva un signo de ese color.
    pub fn tinted(&self, sign: Color32) -> Color32 {
        self.card.lerp_to_gamma(sign, 0.18)
    }
}

impl Theme {
    pub fn colors(self) -> &'static Colors {
        match self {
            Self::Darcula => &palettes::DARCULA,
            Self::Dracula => &palettes::DRACULA,
            Self::Nord => &palettes::NORD,
            Self::CatppuccinMocha => &palettes::CATPPUCCIN_MOCHA,
            Self::TokyoNight => &palettes::TOKYO_NIGHT,
            Self::CatppuccinLatte => &palettes::CATPPUCCIN_LATTE,
        }
    }
}

/// Los colores del tema en uso.
pub fn colors() -> &'static Colors {
    current().colors()
}

/// Cambia el tema y pinta con él todo lo que egui dibuja por su cuenta, hasta la barra de título.
pub fn select(ctx: &Context, theme: Theme) {
    set_current(theme);
    let (base, system, visuals) = if theme.is_light() {
        (
            egui::Theme::Light,
            egui::SystemTheme::Light,
            Visuals::light(),
        )
    } else {
        (egui::Theme::Dark, egui::SystemTheme::Dark, Visuals::dark())
    };
    ctx.set_theme(base);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(system));
    let visuals = paint(visuals, theme.colors());
    ctx.all_styles_mut(|style| style.visuals = visuals.clone());
}

fn paint(mut visuals: Visuals, c: &Colors) -> Visuals {
    visuals.override_text_color = Some(c.text);
    visuals.weak_text_color = Some(c.muted);
    visuals.hyperlink_color = c.accent;
    visuals.warn_fg_color = c.warn;
    visuals.error_fg_color = c.error;
    visuals.panel_fill = c.panel;
    visuals.window_fill = c.card;
    visuals.window_stroke = Stroke::new(1.0, c.line);
    // La pista de la barra de desplazamiento. Los campos tienen su propio color.
    visuals.extreme_bg_color = c.line.gamma_multiply(0.5);
    visuals.text_edit_bg_color = Some(c.field);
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
        state.corner_radius = CornerRadius::same(6);
        state.expansion = 0.0;
    }
    // La barra de desplazamiento toma su color de aquí. Los botones usan `weak_bg_fill`.
    widgets.inactive.bg_fill = c.control_line;
    widgets.hovered.bg_fill = c.muted;
    widgets.active.bg_fill = c.muted;
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contraste entre dos colores, según WCAG.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |color: Color32| {
            let linear = |channel: u8| {
                let c = f32::from(channel) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn everything_reads_well_in_every_theme() {
        for theme in Theme::ALL {
            let c = theme.colors();
            let mut pairs = vec![
                ("texto sobre el acento", c.on_accent, c.accent, 4.5),
                ("botón", c.strong, c.button, 4.5),
                // También todo lo que dice la fila elegida de la paleta.
                ("elegido", c.strong, c.selected, 4.5),
                ("campo", c.strong, c.field, 4.5),
                ("terminal", c.terminal.text, c.terminal.background, 4.5),
                ("borde de un campo", c.control_line, c.card, 3.0),
                (
                    "aviso en la fila elegida",
                    c.warning_on(c.warn, true),
                    c.selected,
                    4.5,
                ),
            ];
            // Las líneas de un comando en la pregunta, sobre el fondo de su signo. Lo escondido
            // va en color de aviso sobre el de la tarjeta, que se mide abajo.
            for sign in [c.ok, c.error] {
                let back = c.tinted(sign);
                pairs.extend([
                    ("comando sobre su fondo", c.strong, back, 4.5),
                    ("signo sobre su fondo", sign, back, 3.0),
                ]);
            }
            for back in [c.panel, c.card] {
                pairs.extend([
                    ("texto", c.text, back, 4.5),
                    ("detalle", c.muted, back, 4.5),
                    ("título", c.strong, back, 4.5),
                    ("enlace", c.accent, back, 4.5),
                    ("marca", c.brand, back, 4.5),
                    ("listo", c.ok, back, 4.5),
                    ("aviso", c.warn, back, 4.5),
                    ("error", c.error, back, 4.5),
                    ("en marcha", c.busy, back, 4.5),
                ]);
            }
            for (what, front, back, least) in pairs {
                let found = contrast(front, back);
                assert!(
                    found >= least,
                    "{} en {}: {found:.2} de {least}",
                    what,
                    theme.name()
                );
            }
        }
    }

    #[test]
    fn names_are_what_gets_saved() {
        for theme in Theme::ALL {
            assert_eq!(Theme::named(theme.name()), Some(theme));
        }
        assert_eq!(Theme::named("Solarized"), None);
        assert_eq!(Theme::default(), Theme::Darcula);
    }
}
