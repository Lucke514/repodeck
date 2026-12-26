//! Los workspaces del inicio: su carpeta y cuándo se abrió cada uno.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::dates;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recents {
    pub(crate) paths: Vec<PathBuf>,
    /// En segundos desde 1970. Falta en los que se abrieron antes de que se anotara.
    pub(crate) opened: BTreeMap<PathBuf, u64>,
}

impl Recents {
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    pub fn opened(&self, path: &Path) -> Option<u64> {
        self.opened.get(path).copied()
    }

    /// Se acaba de abrir: pasa a ser el primero.
    pub fn remember(&mut self, path: &Path) {
        self.paths.retain(|other| other != path);
        self.paths.insert(0, path.to_owned());
        self.opened.insert(path.to_owned(), dates::now());
    }

    pub fn forget(&mut self, path: &Path) {
        self.paths.retain(|other| other != path);
        self.opened.remove(path);
    }

    /// La carpeta `from` ahora está en `to`. Conserva su lugar y su fecha. Si `to` ya estaba en la
    /// lista, queda una sola.
    pub fn relocate(&mut self, from: &Path, to: &Path) {
        if from == to {
            return;
        }
        if self.paths.iter().any(|path| path == to) {
            self.forget(from);
            return;
        }
        if let Some(path) = self.paths.iter_mut().find(|path| *path == from) {
            to.clone_into(path);
        }
        if let Some(date) = self.opened.remove(from) {
            self.opened.insert(to.to_owned(), date);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recents(paths: &[&str]) -> Recents {
        let mut recents = Recents::default();
        for (index, path) in paths.iter().enumerate() {
            recents.paths.push(path.into());
            recents.opened.insert(path.into(), index as u64 + 1);
        }
        recents
    }

    #[test]
    fn the_last_one_opened_goes_first_and_none_is_dropped() {
        let mut recents = Recents::default();
        for index in 0..20 {
            recents.remember(Path::new(&format!("/ws/{index}")));
        }
        recents.remember(Path::new("/ws/3"));
        assert_eq!(recents.paths().len(), 20);
        assert_eq!(recents.paths()[0], Path::new("/ws/3"));
        assert_eq!(recents.paths()[1], Path::new("/ws/19"));
        assert!(recents.opened(Path::new("/ws/3")).unwrap() > 1_700_000_000);

        recents.forget(Path::new("/ws/3"));
        assert_eq!(recents.paths().len(), 19);
        assert_eq!(recents.opened(Path::new("/ws/3")), None);
    }

    #[test]
    fn moving_one_keeps_its_place_and_its_date() {
        let mut moved = recents(&["/a", "/b", "/c"]);
        moved.relocate(Path::new("/b"), Path::new("/nueva"));
        assert_eq!(moved.paths(), ["/a", "/nueva", "/c"].map(PathBuf::from));
        assert_eq!(moved.opened(Path::new("/nueva")), Some(2));
        assert_eq!(moved.opened(Path::new("/b")), None);

        // Apuntar a uno que ya está deja uno solo, con lo suyo.
        moved.relocate(Path::new("/c"), Path::new("/a"));
        assert_eq!(moved.paths(), ["/a", "/nueva"].map(PathBuf::from));
        assert_eq!(moved.opened(Path::new("/a")), Some(1));
        moved.relocate(Path::new("/a"), Path::new("/a"));
        assert_eq!(moved.paths().len(), 2);
    }
}
