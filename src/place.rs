//! La carpeta donde la persona junta sus workspaces, y cómo se muestran las rutas.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use rust_i18n::t;

pub const DEFAULT: &str = "~/workspaces";

/// La ruta con `~` en lugar de la carpeta personal.
pub fn shorten(path: &Path) -> String {
    shorten_from(path, std::env::home_dir().as_deref())
}

fn shorten_from(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// La ruta que escribió la persona, con `~` resuelto.
pub fn expand(text: &str) -> PathBuf {
    let text = text.trim();
    let rest = match text.strip_prefix('~') {
        Some("") => Some(""),
        Some(rest) => rest.strip_prefix('/'),
        None => None,
    };
    match (rest, std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}

/// La carpeta más cercana que existe, para que una ventana parta ahí.
pub fn nearest(path: &Path) -> Option<&Path> {
    path.ancestors().find(|path| path.is_dir())
}

/// Por qué no se pueden guardar workspaces ahí, si no se puede. No crea nada.
pub fn problem(text: &str) -> Option<String> {
    let path = expand(text);
    if !path.is_absolute() {
        return Some(t!("folder.not_absolute").into_owned());
    }
    let existing = path.ancestors().find(|path| path.exists())?;
    if !existing.is_dir() {
        return Some(t!("folder.is_a_file", path = shorten(existing)).into_owned());
    }
    (!can_write(existing)).then(|| t!("folder.no_write", path = shorten(existing)).into_owned())
}

fn can_write(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` es una cadena terminada en cero que vive hasta después de la llamada.
    unsafe { libc::access(path.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

/// Deja creada la carpeta.
pub fn prepare(text: &str) -> Result<(), String> {
    if let Some(problem) = problem(text) {
        return Err(problem);
    }
    let path = expand(text);
    std::fs::create_dir_all(&path)
        .map_err(|err| t!("error.create", path = shorten(&path), err = err).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_shown_and_read_as_a_tilde() {
        let home = std::env::home_dir().unwrap();
        for (path, text) in [
            (home.clone(), "~"),
            (home.join("a/b"), "~/a/b"),
            ("/otra/a".into(), "/otra/a"),
        ] {
            assert_eq!(shorten(&path), text);
            assert_eq!(expand(text), path);
        }
        // «~ana» es la carpeta de otra persona: no se adivina.
        assert_eq!(expand(" ~ana/x "), Path::new("~ana/x"));
        let sibling = shorten_from(Path::new("/home/ana2/x"), Some(Path::new("/home/ana")));
        assert_eq!(sibling, "/home/ana2/x");
    }

    #[test]
    fn a_place_that_does_not_work_says_why_and_is_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("archivo");
        std::fs::write(&file, "").unwrap();
        let inside = file.join("adentro");
        for bad in ["", "workspaces", "~ana/x"] {
            assert!(problem(bad).is_some(), "{bad}");
        }
        assert!(problem(file.to_str().unwrap()).is_some());
        assert!(problem(inside.to_str().unwrap()).is_some());

        let new = dir.path().join("a/b");
        assert_eq!(problem(new.to_str().unwrap()), None);
        assert!(!new.exists());
        assert_eq!(nearest(&new), Some(dir.path()));
        prepare(new.to_str().unwrap()).unwrap();
        prepare(new.to_str().unwrap()).unwrap();
        assert!(new.is_dir());
        assert!(prepare(file.to_str().unwrap()).is_err());
    }
}
