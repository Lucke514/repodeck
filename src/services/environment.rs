//! Lo que la app toma del computador. Las pruebas ponen lo suyo.

use std::path::{Path, PathBuf};

use crate::services::guard::Guard;
use crate::services::notices::{self, Notifications};
use crate::services::tools::Tools;

type PickFolder = Box<dyn FnMut(&str, bool, Option<&Path>) -> Option<PathBuf>>;
type PickFile = Box<dyn FnMut(&str, &[&str]) -> Option<PathBuf>>;
type OpenFile = Box<dyn FnMut(&Path) -> std::io::Result<()>>;

/// Los programas, las ventanas para elegir y dónde quedan los datos.
pub struct Environment {
    pub tools: Tools,
    /// Lo que reciben las terminales de un workspace.
    pub guard: Guard,
    /// Pide una carpeta, con un título, si se puede crear una nueva y dónde partir.
    pub pick_folder: PickFolder,
    /// Pide un archivo, con un título y los tipos que sirven.
    pub pick_file: PickFile,
    /// Abre un archivo en el programa que la persona tiene para ese tipo.
    pub open_file: OpenFile,
    /// Donde quedan los datos de la app, para revisar que un borrado se hizo.
    pub data_file: Option<PathBuf>,
    pub notices: Box<dyn Notifications>,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            tools: Tools::default(),
            guard: Guard::installed(),
            pick_folder: Box::new(|title, create, start| {
                let mut dialog = rfd::FileDialog::new()
                    .set_title(title)
                    .set_can_create_directories(create);
                if let Some(start) = start {
                    dialog = dialog.set_directory(start);
                }
                dialog.pick_folder()
            }),
            pick_file: Box::new(|title, kinds| {
                rfd::FileDialog::new()
                    .set_title(title)
                    .add_filter(kinds.join(", "), kinds)
                    .pick_file()
            }),
            open_file: Box::new(|path| {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                let mut child = std::process::Command::new(opener).arg(path).spawn()?;
                // Espera en otro hilo, para no dejar un proceso terminado sin recoger.
                std::thread::spawn(move || child.wait());
                Ok(())
            }),
            data_file: eframe::storage_dir("repodeck").map(|dir| dir.join("app.ron")),
            notices: notices::system(),
        }
    }
}
