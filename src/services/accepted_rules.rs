//! Las reglas que rigen en este computador. El archivo del workspace puede cambiarlo cualquiera:
//! un cambio no rige hasta que una persona lo acepta. Lo leen la app y el hook de Git, que es otro
//! proceso.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rust_i18n::t;
use serde::{Deserialize, Serialize};

use crate::core::config_file::{self, SaveError};
use crate::core::rules::Rules;
use crate::core::rules::file::{self, Mistake};

const FILE: &str = "accepted-rules.json";
/// Los workspaces que rechazan commits aunque les falte el archivo de reglas, uno por línea. Lo lee
/// el `sh` de los hooks cuando el programa ya no está.
const GUARDED: &str = "guarded-workspaces";

#[derive(Default, Serialize, Deserialize)]
struct Store {
    /// El idioma elegido, para lo que Git muestra.
    language: Option<String>,
    /// Por workspace, el texto de su archivo de reglas que se aceptó. `None` si no lo tenía.
    workspaces: BTreeMap<String, Option<String>>,
    /// Los que se abrieron con el archivo roto: nada rige hasta que alguien acepte.
    #[serde(default)]
    unaccepted: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// No hay archivo ni reglas aceptadas.
    Absent,
    InForce(Rules),
    /// El archivo dice otra cosa, o se borró: siguen las aceptadas.
    Pending {
        accepted: Rules,
        new: Rules,
    },
    /// El archivo está mal escrito: siguen las aceptadas.
    Broken {
        accepted: Rules,
        line: usize,
    },
    /// El archivo está mal escrito y nunca hubo reglas aceptadas.
    BrokenUnaccepted {
        line: usize,
    },
    /// Se abrió con el archivo roto y ahora se puede leer: falta aceptarlo.
    Unaccepted {
        new: Rules,
    },
}

/// Por qué no se sabe qué reglas cumplir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    Broken(Mistake),
    Unaccepted,
}

impl State {
    /// Hay alguna regla que cumplir, o no se puede saber cuáles son.
    pub fn has_rules(&self) -> bool {
        self.in_force() != Ok(Rules::default())
    }

    /// Lo que dice el archivo espera a que alguien lo acepte.
    pub fn awaits_acceptance(&self) -> bool {
        matches!(self, Self::Pending { .. } | Self::Unaccepted { .. })
    }

    /// Las que hay que cumplir, o por qué no se sabe.
    pub fn in_force(&self) -> Result<Rules, Unknown> {
        match self {
            Self::Absent => Ok(Rules::default()),
            Self::InForce(rules) => Ok(rules.clone()),
            Self::Pending { accepted, .. } | Self::Broken { accepted, .. } => Ok(accepted.clone()),
            Self::BrokenUnaccepted { line } => Err(Unknown::Broken(Mistake { line: *line })),
            Self::Unaccepted { .. } => Err(Unknown::Unaccepted),
        }
    }
}

/// El estado, con el archivo tal como se leyó: aceptar, rechazar y guardar valen para eso.
#[derive(Clone, Debug)]
pub struct Reading {
    pub state: State,
    file: Option<String>,
    accepted: Option<String>,
}

impl Reading {
    /// Lo que dice el archivo. `None` si no existe.
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }

    /// Lo que decía cuando se aceptó. `None` si no había archivo o nada aceptado.
    pub fn accepted_file(&self) -> Option<&str> {
        self.accepted.as_deref()
    }
}

#[derive(Clone, Debug)]
pub struct AcceptedRules {
    dir: PathBuf,
}

impl AcceptedRules {
    /// `dir` es la carpeta de datos de la app.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    /// Lo que hay, sin anotar nada.
    pub fn read(&self, root: &Path) -> Result<Reading, String> {
        let store = self.load()?;
        let (file, current) = read_file(&root.join(file::PATH))?;
        let key = key(root);
        let known = store.workspaces.get(&key);
        let accepted = known.cloned().flatten();
        let state = match (known, current) {
            (None, Ok(new)) if store.unaccepted.contains(&key) => State::Unaccepted { new },
            // La primera vez, las reglas rigen de inmediato.
            (None, Ok(_)) if file.is_none() => State::Absent,
            (None, Ok(rules)) => State::InForce(rules),
            (None | Some(None), Err(Mistake { line })) => State::BrokenUnaccepted { line },
            (Some(Some(text)), Err(Mistake { line })) => State::Broken {
                accepted: self.stored(text)?,
                line,
            },
            (Some(text), Ok(new)) => {
                let accepted = match text {
                    Some(text) => self.stored(text)?,
                    None => Rules::default(),
                };
                if new != accepted {
                    State::Pending { accepted, new }
                } else if file.is_none() && text.is_none() {
                    State::Absent
                } else {
                    // Significan lo mismo: valen las del archivo, con su orden.
                    State::InForce(new)
                }
            }
        };
        Ok(Reading {
            state,
            file,
            accepted,
        })
    }

    /// Lo mismo al abrir el workspace en la app, que anota lo que rige: desde ahí, un cambio hay
    /// que aceptarlo.
    pub fn open(&self, root: &Path) -> Result<Reading, String> {
        let reading = self.read(root)?;
        // También con el mismo significado: al rechazar vuelven los últimos comentarios.
        match reading.state {
            State::Absent | State::InForce(_) => self.remember(root, reading.file.clone())?,
            State::BrokenUnaccepted { .. } => self.distrust(root)?,
            _ => {}
        }
        Ok(reading)
    }

    /// Acepta el cambio que se mostró, aunque el archivo haya vuelto a cambiar.
    pub fn accept(&self, root: &Path, shown: &Reading) -> Result<(), String> {
        match shown.state {
            State::Pending { .. } | State::Unaccepted { .. } => {
                self.remember(root, shown.file.clone())
            }
            _ => Ok(()),
        }
    }

    /// Devuelve el archivo a las reglas aceptadas.
    pub fn reject(&self, root: &Path, shown: &Reading) -> Result<(), SaveError> {
        if !matches!(shown.state, State::Pending { .. }) {
            return Ok(());
        }
        let path = self.unchanged(root, shown)?;
        let store = self.load().map_err(SaveError::Failed)?;
        match store.workspaces.get(&key(root)).and_then(Option::as_ref) {
            Some(text) => config_file::write(&path, text).map_err(SaveError::Failed),
            None => fs::remove_file(&path).map_err(|err| SaveError::Failed(cannot(&path, &err))),
        }
    }

    /// Guarda las reglas que eligió la persona: rigen sin tener que aceptarlas. Un archivo mal
    /// escrito no se pisa.
    pub fn save(&self, root: &Path, shown: &Reading, rules: &Rules) -> Result<(), SaveError> {
        let path = self.unchanged(root, shown)?;
        // Borrado, se parte de lo aceptado: así no se pierden sus comentarios.
        let base = shown.file().or(shown.accepted_file());
        let text = file::edited(base, rules).map_err(|_| {
            let err = t!("error.settings_shape");
            SaveError::Failed(t!("error.write", path = path.display(), err = err).into_owned())
        })?;
        config_file::write(&path, &text).map_err(SaveError::Failed)?;
        self.remember(root, Some(text)).map_err(SaveError::Failed)
    }

    pub fn language(&self) -> Result<Option<String>, String> {
        Ok(self.load()?.language)
    }

    pub fn set_language(&self, code: &str) -> Result<(), String> {
        let mut store = self.load()?;
        store.language = Some(code.to_owned());
        self.store(&store)
    }

    /// Olvida lo aceptado en todos los workspaces. Sus archivos no se tocan.
    pub fn erase(&self) -> Result<(), String> {
        for path in [self.path(), self.guarded_list()] {
            match fs::remove_file(&path) {
                Err(err) if err.kind() != io::ErrorKind::NotFound => {
                    return Err(cannot(&path, &err));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Ver [`GUARDED`].
    pub fn guarded_list(&self) -> PathBuf {
        self.dir.join(GUARDED)
    }

    /// La ruta del archivo de reglas, si sigue como se mostró.
    fn unchanged(&self, root: &Path, shown: &Reading) -> Result<PathBuf, SaveError> {
        let path = root.join(file::PATH);
        if config_file::read(&path).map_err(SaveError::Failed)? != shown.file {
            return Err(SaveError::Changed);
        }
        Ok(path)
    }

    fn load(&self) -> Result<Store, String> {
        let path = self.path();
        let Some(text) = config_file::read(&path)? else {
            return Ok(Store::default());
        };
        serde_json::from_str(&text)
            .map_err(|err| t!("error.read", path = path.display(), err = err).into_owned())
    }

    fn store(&self, store: &Store) -> Result<(), String> {
        let has_rules = |text: &Option<String>| {
            let parsed = text.as_deref().map(file::parse);
            parsed.is_some_and(|rules| rules != Ok(Rules::default()))
        };
        let accepted = store.workspaces.iter();
        let accepted = accepted.filter_map(|(key, text)| has_rules(text).then_some(key));
        let guarded = accepted.chain(&store.unaccepted);
        let guarded: String = guarded.map(|key| format!("{key}\n")).collect();
        config_file::write(&self.guarded_list(), &guarded)?;

        let path = self.path();
        let text = serde_json::to_string_pretty(store)
            .map_err(|err| t!("error.write", path = path.display(), err = err).into_owned())?;
        config_file::write(&path, &text)
    }

    fn remember(&self, root: &Path, file: Option<String>) -> Result<(), String> {
        let mut store = self.load()?;
        let key = key(root);
        if store.workspaces.get(&key) == Some(&file) {
            return Ok(());
        }
        store.unaccepted.remove(&key);
        store.workspaces.insert(key, file);
        self.store(&store)
    }

    /// Anota que, sin haber aceptado nada, lo que se lea después tampoco rige solo.
    fn distrust(&self, root: &Path) -> Result<(), String> {
        let mut store = self.load()?;
        let key = key(root);
        if store.workspaces.contains_key(&key) || !store.unaccepted.insert(key) {
            return Ok(());
        }
        self.store(&store)
    }

    /// Las reglas de un texto que ya se había aceptado.
    fn stored(&self, text: &str) -> Result<Rules, String> {
        file::parse(text).map_err(|mistake| {
            let path = self.path();
            t!("error.read", path = path.display(), err = mistake.line).into_owned()
        })
    }
}

/// El archivo de reglas y lo que dice. Sin archivo no hay reglas.
fn read_file(path: &Path) -> Result<(Option<String>, Result<Rules, Mistake>), String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok((None, Ok(Rules::default())));
        }
        Err(err) => return Err(t!("error.read", path = path.display(), err = err).into_owned()),
    };
    let (text, rules) = file::decode(bytes);
    Ok((Some(text), rules))
}

/// El workspace se reconoce por su carpeta, se llegue por donde se llegue.
pub(super) fn key(root: &Path) -> String {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
    root.to_string_lossy().into_owned()
}

fn cannot(path: &Path, err: &io::Error) -> String {
    t!("error.write", path = path.display(), err = err).into_owned()
}
