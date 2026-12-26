//! Lo que la persona deja a su gusto: idioma, tema y carpeta para sus workspaces.

use std::path::PathBuf;

use crate::core::place;
use crate::core::theme::Theme;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// Sin elección, la app sigue al sistema.
    pub(crate) language: Option<String>,
    /// Sin elección, Darcula.
    pub(crate) theme: Option<Theme>,
    /// Como la escribió la persona. Sin elección, `~/workspaces`.
    pub(crate) folder: Option<String>,
}

impl Preferences {
    pub fn folder(&self) -> PathBuf {
        place::expand(self.folder_text())
    }

    pub fn folder_text(&self) -> &str {
        self.folder.as_deref().unwrap_or(place::DEFAULT)
    }

    /// Por qué no sirve la carpeta elegida.
    pub fn folder_problem(&self) -> Option<String> {
        place::problem(self.folder_text())
    }

    /// La carpeta con que se abre una ventana para elegir: la de los workspaces, o la más cercana
    /// que exista.
    pub fn start_folder(&self) -> Option<PathBuf> {
        let folder = self.folder();
        place::nearest(&folder).map(std::path::Path::to_owned)
    }

    pub fn set_folder(&mut self, path: &std::path::Path) {
        self.folder = Some(place::shorten(path));
    }
}
