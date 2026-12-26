//! Con qué opciones se abre Claude Code en cada carpeta del workspace.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::bridge;
use crate::claude_settings::{self, Settings};

/// Lo que una sesión recibe del workspace. En la raíz no hace falta nada: Claude Code lee ahí los
/// archivos por su cuenta.
#[derive(Debug, Default)]
pub struct Launch {
    /// Para `--settings`.
    pub settings: Map<String, Value>,
    /// Para `--add-dir`.
    pub folder: Option<PathBuf>,
    /// Algo no se pudo leer o preparar. La sesión se abre igual, sin esa parte.
    pub warning: Option<String>,
}

impl Launch {
    /// Las opciones de `claude`. Lo que siga después va separado con `--`, porque `--add-dir`
    /// acepta varias carpetas.
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = Vec::new();
        if !self.settings.is_empty() {
            let settings = Value::from(self.settings.clone()).to_string();
            arguments.extend(["--settings".into(), settings]);
        }
        if let Some(folder) = &self.folder {
            arguments.extend(["--add-dir".into(), folder.display().to_string()]);
        }
        arguments
    }
}

/// Para abrir Claude en `cwd`, dentro del workspace `root`.
pub fn claude(root: &Path, cwd: &Path) -> Launch {
    if root == cwd {
        return Launch::default();
    }
    let mut launch = Launch::default();
    let personal = claude_settings::personal_dir();
    match Settings::read(root) {
        Ok(shared) => {
            launch.settings = claude_settings::for_repo(&shared, cwd, personal.as_deref());
        }
        Err(err) => launch.warning = Some(err),
    }
    if let Some(data) = data_dir() {
        match bridge::prepare(root, cwd, &data, personal.as_deref()) {
            Ok(bridge) => {
                launch.settings.extend(bridge.settings);
                launch.folder = bridge.folder;
            }
            Err(err) => launch.warning = Some(err),
        }
    }
    launch
}

/// Donde RepoDeck guarda lo suyo en este computador.
pub fn data_dir() -> Option<PathBuf> {
    eframe::storage_dir("repodeck")
}
