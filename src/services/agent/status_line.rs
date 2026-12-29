//! Lo común de las líneas de estado que RepoDeck pone para una sesión: el archivo donde su comando
//! deja los datos, y cómo se leen.

use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::Value;
use tempfile::TempDir;

/// El archivo donde quedan los datos, en una carpeta que se borra al soltarlo.
#[derive(Debug)]
pub(super) struct StateFile {
    folder: TempDir,
    read_at: Option<SystemTime>,
}

impl StateFile {
    pub(super) fn new() -> io::Result<Self> {
        // Solo para esta persona: el equipo puede tener otras cuentas.
        let folder = tempfile::Builder::new()
            .prefix("repodeck-")
            .permissions(Permissions::from_mode(0o700))
            .tempdir()?;
        Ok(Self {
            folder,
            read_at: None,
        })
    }

    pub(super) fn path(&self) -> PathBuf {
        self.folder.path().join("estado.json")
    }

    /// Los datos, si cambiaron desde la última vez.
    pub(super) fn changed(&mut self) -> Option<Value> {
        let written = fs::metadata(self.path()).and_then(|file| file.modified());
        let written = written.ok()?;
        if self.read_at == Some(written) {
            return None;
        }
        // Si se está escribiendo, no se entiende todavía: se vuelve a leer después.
        let data = serde_json::from_slice(&fs::read(self.path()).ok()?).ok()?;
        self.read_at = Some(written);
        Some(data)
    }
}

/// Un texto para el shell, sin que lo interprete.
pub(super) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Un dato de texto, si dice algo.
pub(super) fn text(value: &Value) -> Option<String> {
    let text = value.as_str().map(str::trim);
    text.filter(|text| !text.is_empty()).map(str::to_owned)
}

/// Un porcentaje, como entero.
pub(super) fn percentage(value: &Value) -> Option<u8> {
    let used = value.as_f64();
    used.map(|used| used.round().clamp(0.0, 100.0) as u8)
}
