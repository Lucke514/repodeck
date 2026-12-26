//! Cuál es el tema en uso. Sus colores están en `ui/theme`.

use std::sync::atomic::{AtomicU8, Ordering};

/// Los temas que trae la app, en el orden en que se ofrecen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Theme {
    #[default]
    Darcula,
    Dracula,
    Nord,
    CatppuccinMocha,
    TokyoNight,
    CatppuccinLatte,
}

impl Theme {
    pub const ALL: [Self; 6] = [
        Self::Darcula,
        Self::Dracula,
        Self::Nord,
        Self::CatppuccinMocha,
        Self::TokyoNight,
        Self::CatppuccinLatte,
    ];

    /// Su nombre, igual en todos los idiomas. También es como queda guardado.
    pub fn name(self) -> &'static str {
        match self {
            Self::Darcula => "Darcula",
            Self::Dracula => "Dracula",
            Self::Nord => "Nord",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::TokyoNight => "Tokyo Night",
            Self::CatppuccinLatte => "Catppuccin Latte",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.name() == name)
    }

    pub fn is_light(self) -> bool {
        self == Self::CatppuccinLatte
    }

    /// El tema de Claude Code que escribe con los 16 colores de la terminal.
    pub fn for_claude(self) -> &'static str {
        if self.is_light() {
            "light-ansi"
        } else {
            "dark-ansi"
        }
    }
}

/// El tema en uso. Es de todo el proceso, como el idioma: la terminal responde sus colores desde
/// otro hilo.
static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Theme {
    Theme::ALL[usize::from(CURRENT.load(Ordering::Relaxed))]
}

/// Deja este tema como el que está en uso. Para que se vea, `ui::theme::select`.
pub fn set_current(theme: Theme) {
    CURRENT.store(theme as u8, Ordering::Relaxed);
}
