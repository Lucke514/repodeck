//! Un archivo de configuración que también pueden cambiar Claude o el editor de la persona.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rust_i18n::t;
use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Debug)]
pub struct ConfigFile {
    path: PathBuf,
    /// Lo que había en disco la última vez que se leyó o se guardó. `None` si no existía.
    known: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    /// Alguien lo cambió desde que se leyó. No se escribió nada.
    Changed,
    Failed(String),
}

impl ConfigFile {
    pub fn read(path: PathBuf) -> Result<Self, String> {
        let known = read(&path)?;
        Ok(Self { path, known })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn text(&self) -> &str {
        self.known.as_deref().unwrap_or_default()
    }

    /// Lo vuelve a leer y dice si había cambiado.
    pub fn reload(&mut self) -> Result<bool, String> {
        let now = read(&self.path)?;
        let changed = now != self.known;
        self.known = now;
        Ok(changed)
    }

    pub fn save(&mut self, text: &str) -> Result<(), SaveError> {
        if read(&self.path).map_err(SaveError::Failed)? != self.known {
            return Err(SaveError::Changed);
        }
        write(&self.path, text).map_err(SaveError::Failed)?;
        self.known = Some(text.to_owned());
        Ok(())
    }
}

/// `None` si el archivo no existe.
pub fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(t!("error.read", path = path.display(), err = err).into_owned()),
    }
}

/// Lo que guarda un archivo JSON de la app. Sin archivo, lo que se tiene al partir.
pub fn read_json<T: Default + DeserializeOwned>(path: &Path) -> Result<T, String> {
    let Some(text) = read(path)? else {
        return Ok(T::default());
    };
    serde_json::from_str(&text)
        .map_err(|err| t!("error.read", path = path.display(), err = err).into_owned())
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| t!("error.write", path = path.display(), err = err).into_owned())?;
    write(path, &text)
}

/// Borra el archivo, si existe.
pub fn remove(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => {
            Err(t!("error.write", path = path.display(), err = err).into_owned())
        }
        _ => Ok(()),
    }
}

/// Lo escribe completo o lo deja como estaba. Conserva los permisos y, si es un enlace, cambia su
/// destino sin romperlo.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let write = || {
        let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut name = target.file_name().unwrap_or_default().to_owned();
        name.push(format!(".repodeck-{}", std::process::id()));
        let copy = target.with_file_name(name);
        let replaced = fs::write(&copy, text)
            .and_then(|()| match fs::metadata(&target) {
                Ok(found) => fs::set_permissions(&copy, found.permissions()),
                Err(_) => Ok(()),
            })
            .and_then(|()| fs::rename(&copy, &target));
        if replaced.is_err() {
            let _ = fs::remove_file(&copy);
        }
        replaced
    };
    write().map_err(|err| t!("error.write", path = path.display(), err = err).into_owned())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn saves_exactly_what_was_written_and_creates_folders() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude/CLAUDE.md");
        let mut file = ConfigFile::read(path.clone()).unwrap();
        assert_eq!(file.text(), "");
        let text = "uno\r\n\tdos  \n\n";
        file.save(text).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_change_on_disk_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        let mut file = ConfigFile::read(path.clone()).unwrap();
        fs::write(&path, "de Claude").unwrap();
        assert_eq!(file.save("mío"), Err(SaveError::Changed));
        assert_eq!(fs::read_to_string(&path).unwrap(), "de Claude");

        assert!(file.reload().unwrap());
        assert!(!file.reload().unwrap());
        file.save("mío").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "mío");
    }

    #[test]
    fn links_and_permissions_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real"), dir.path().join("enlace"));
        fs::write(&real, "a").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&real, &link).unwrap();

        write(&link, "b").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "b");
        let mode = fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
    }

    #[test]
    fn a_failed_write_leaves_no_trace() {
        let dir = tempfile::tempdir().unwrap();
        // Una carpeta con ese nombre: no se puede reemplazar por un archivo.
        let path = dir.path().join("ocupado");
        fs::create_dir_all(path.join("algo")).unwrap();
        assert!(write(&path, "x").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(path.join("algo").is_dir());
    }
}
