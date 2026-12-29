//! Los comandos que una persona aceptó correr en este computador, por workspace y repo. El archivo
//! del workspace lo puede cambiar cualquiera: lo que no se aceptó aquí no corre, tampoco la
//! primera vez.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rust_i18n::t;
use serde::{Deserialize, Serialize};

use crate::core::checks::{self, Check, Mistake};
use crate::core::config_file;
use crate::services::accepted_rules;

const FILE: &str = "accepted-checks.json";

#[derive(Default, Serialize, Deserialize)]
struct Store {
    /// Por workspace y repo, los comandos aceptados, en orden.
    workspaces: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// Lo que se puede hacer con las verificaciones de un repo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Se pueden correr estas, que son las que se compararon.
    Accepted(Vec<Check>),
    /// Falta que alguien acepte los comandos de `new`. `accepted` son los de antes.
    Pending {
        accepted: Vec<String>,
        new: Vec<Check>,
    },
}

impl State {
    /// Las verificaciones declaradas, estén aceptadas o no.
    pub fn checks(&self) -> &[Check] {
        match self {
            Self::Accepted(checks) | Self::Pending { new: checks, .. } => checks,
        }
    }
}

/// Por qué no se sabe qué se puede correr: nada está aceptado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// El archivo del workspace está mal escrito.
    Broken(Mistake),
    /// No se pudo leer ese archivo o el de los aceptados.
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct AcceptedChecks {
    dir: PathBuf,
}

impl AcceptedChecks {
    /// `dir` es la carpeta de datos de la app.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    /// Las verificaciones de cada repo que declara alguna o que tiene comandos aceptados que ya no
    /// declara. No anota nada.
    pub fn read(&self, root: &Path) -> Result<BTreeMap<String, State>, Unknown> {
        let path = root.join(checks::PATH);
        let declared = match fs::read(&path) {
            Ok(bytes) => checks::decode(bytes).1.map_err(Unknown::Broken)?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => checks::Checks::default(),
            Err(err) => {
                let err = t!("error.read", path = path.display(), err = err);
                return Err(Unknown::Failed(err.into_owned()));
            }
        };
        let mut store = self.load().map_err(Unknown::Failed)?;
        let accepted = store.workspaces.remove(&accepted_rules::key(root));
        let mut accepted = accepted.unwrap_or_default();
        let mut declared = declared.repos;
        // Quitar un comando también se vuelve a pedir.
        for repo in accepted.keys() {
            declared.entry(repo.clone()).or_default();
        }
        let states = declared.into_iter().map(|(repo, checks)| {
            let known = accepted.remove(&repo).unwrap_or_default();
            let state = if commands(&checks).eq(&known) {
                State::Accepted(checks)
            } else {
                State::Pending {
                    accepted: known,
                    new: checks,
                }
            };
            (repo, state)
        });
        Ok(states.collect())
    }

    /// Acepta los comandos de `shown`, que son los que vio la persona, aunque el archivo haya
    /// vuelto a cambiar.
    pub fn accept(&self, root: &Path, repo: &str, shown: &[Check]) -> Result<(), String> {
        let mut store = self.load()?;
        let repos = store
            .workspaces
            .entry(accepted_rules::key(root))
            .or_default();
        if shown.is_empty() {
            repos.remove(repo);
        } else {
            repos.insert(repo.to_owned(), commands(shown).cloned().collect());
        }
        config_file::write_json(&self.path(), &store)
    }

    /// Olvida lo aceptado en todos los workspaces.
    pub fn erase(&self) -> Result<(), String> {
        config_file::remove(&self.path())
    }

    fn load(&self) -> Result<Store, String> {
        config_file::read_json(&self.path())
    }
}

/// Lo que corre de cada verificación: el nombre no ejecuta nada.
pub fn commands(checks: &[Check]) -> impl Iterator<Item = &String> {
    checks.iter().map(|check| &check.command)
}
