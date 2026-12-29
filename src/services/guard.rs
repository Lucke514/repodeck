//! Lo que recibe una terminal del workspace para que Git revise las reglas: los hooks por
//! variables de entorno, sin tocar los repos.

use std::io;
use std::path::{Path, PathBuf};
use std::process;

use eframe::egui::Context;
use rust_i18n::t;

use crate::core::rules::file;
use crate::services::accepted_checks::AcceptedChecks;
use crate::services::accepted_rules::{self, AcceptedRules};
use crate::services::storage;
use crate::services::terminal::{Command, Terminal};

/// Los hooks que atiende `repodeck hook`.
pub const EVENTS: [&str; 4] = ["pre-commit", "pre-merge-commit", "commit-msg", "pre-push"];
/// La raíz del workspace, para el hook.
pub const ROOT_VAR: &str = "REPODECK_WORKSPACE";
/// La carpeta de datos de la app, para el hook.
pub const DATA_VAR: &str = "REPODECK_DATA";
/// La primera versión de Git que acepta hooks por configuración.
pub const MIN_GIT: [u32; 3] = [2, 54, 0];

/// Lo que la app pone en las terminales de un workspace. Toda terminal de uno se abre con `spawn`.
#[derive(Clone, Debug)]
pub struct Guard {
    /// El programa que llaman los hooks: este mismo.
    program: PathBuf,
    /// La carpeta de datos de la app.
    data: PathBuf,
    /// El `GIT_CONFIG_COUNT` con que se abrió la app.
    config_count: Option<String>,
}

impl Guard {
    pub fn new(
        program: impl Into<PathBuf>,
        data: impl Into<PathBuf>,
        config_count: Option<String>,
    ) -> Self {
        Self {
            program: program.into(),
            data: data.into(),
            config_count,
        }
    }

    /// El de esta app. Se arma al partir: después de una actualización, Linux ya no sabe decir
    /// dónde estaba el programa. Sin saberlo, los hooks no lo encuentran y rechazan.
    pub fn installed() -> Self {
        Self::new(
            std::env::current_exe().unwrap_or_default(),
            storage::data_dir().unwrap_or_else(std::env::temp_dir),
            std::env::var("GIT_CONFIG_COUNT").ok(),
        )
    }

    /// El programa de RepoDeck, para lo que otros corren por él.
    pub(super) fn program(&self) -> &Path {
        &self.program
    }

    pub fn accepted(&self) -> AcceptedRules {
        AcceptedRules::new(&self.data)
    }

    pub fn accepted_checks(&self) -> AcceptedChecks {
        AcceptedChecks::new(&self.data)
    }

    /// Si el workspace tiene reglas que cumplir. Si no se puede saber, se toma que sí.
    pub fn has_rules(&self, root: &Path) -> bool {
        let reading = self.accepted().read(root);
        reading.map_or(true, |reading| reading.state.has_rules())
    }

    /// Las que reciben las terminales del workspace `root`.
    pub(super) fn variables(&self, root: &Path) -> Vec<(String, String)> {
        let count = self.config_count.as_deref();
        variables(&self.program, root, &self.data, count)
    }

    /// Los nombres de la configuración que la app heredó por `GIT_CONFIG_COUNT`. El filtro de Codex
    /// quita las variables con `KEY`, así que hay que dárselos. Los valores le llegan solos y no se
    /// incluyen: pueden traer secretos, y los argumentos de un programa los ve todo el computador.
    pub(super) fn inherited(&self) -> Vec<(String, String)> {
        let var = |name: &str| std::env::var(name).ok();
        inherited(self.config_count.as_deref(), var)
    }

    /// Abre en `cwd` una terminal del workspace `root`. Las variables van siempre, haya reglas o
    /// no: así, activarlas rige también en lo que ya está abierto.
    pub fn spawn(
        &self,
        ctx: &Context,
        mut command: Command,
        root: &Path,
        cwd: &Path,
    ) -> io::Result<Terminal> {
        for (name, value) in self.variables(root) {
            command = command.env(&name, &value);
        }
        Terminal::spawn(ctx, command, cwd)
    }
}

/// La versión que dice `git --version`, como `git version 2.50.1 (Apple Git-155)`.
pub fn git_version(output: &str) -> Option<[u32; 3]> {
    let said = output
        .lines()
        .find_map(|line| line.strip_prefix("git version "))?;
    let (major, minor, patch) = dotted(said.split_whitespace().next()?)?;
    Some([major, minor, patch.unwrap_or(0)])
}

/// Los números de una versión como `2.50.1.rc1`. El tercero falta en `3.0`.
pub(crate) fn dotted(word: &str) -> Option<(u32, u32, Option<u32>)> {
    let mut parts = word.split('.');
    let mut next = || parts.next().and_then(|part| part.parse().ok());
    Some((next()?, next()?, next()))
}

/// Las variables de una terminal. `config_count` es el `GIT_CONFIG_COUNT` que ya tenía: lo que la
/// persona pasa por ahí se conserva.
pub fn variables(
    program: &Path,
    root: &Path,
    data: &Path,
    config_count: Option<&str>,
) -> Vec<(String, String)> {
    let mut count: u32 = config_count.and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut variables = Vec::new();
    for event in EVENTS {
        let command = command(program, root, data, event);
        for (key, value) in [("event", event), ("command", &command)] {
            let name = format!("{HOOK}{event}.{key}");
            variables.push((format!("GIT_CONFIG_KEY_{count}"), name));
            variables.push((format!("GIT_CONFIG_VALUE_{count}"), value.to_owned()));
            count = count.saturating_add(1);
        }
    }
    let path = |path: &Path| path.to_string_lossy().into_owned();
    variables.push(("GIT_CONFIG_COUNT".into(), count.to_string()));
    variables.push((ROOT_VAR.into(), path(root)));
    variables.push((DATA_VAR.into(), path(data)));
    variables
}

fn inherited(
    config_count: Option<&str>,
    var: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let count: u32 = config_count.and_then(|n| n.parse().ok()).unwrap_or(0);
    let named = |name: String| var(&name).map(|value| (name, value));
    (0..count)
        .map_while(|n| named(format!("GIT_CONFIG_KEY_{n}")))
        .collect()
}

/// Cómo parte el nombre de cada hook que agregan las variables.
const HOOK: &str = "hook.repodeck-";

/// Deja a `command` sin lo que `variables` puso en el entorno de este proceso, como cuando
/// RepoDeck se abre desde una de sus terminales. Lo que la persona tenía se conserva.
pub(crate) fn unhook(command: &mut process::Command) {
    command.env_remove(ROOT_VAR).env_remove(DATA_VAR);
    let var = |name: String| std::env::var_os(name);
    let count: u32 = var("GIT_CONFIG_COUNT".into())
        .and_then(|count| count.to_str()?.parse().ok())
        .unwrap_or(0);
    let pairs: Vec<_> = (0..count)
        .map_while(|n| {
            let key = var(format!("GIT_CONFIG_KEY_{n}"))?;
            Some((key, var(format!("GIT_CONFIG_VALUE_{n}"))?))
        })
        .collect();
    let ours = |key: &std::ffi::OsStr| key.to_string_lossy().starts_with(HOOK);
    if !pairs.iter().any(|(key, _)| ours(key)) {
        return;
    }
    for n in 0..pairs.len() {
        command.env_remove(format!("GIT_CONFIG_KEY_{n}"));
        command.env_remove(format!("GIT_CONFIG_VALUE_{n}"));
    }
    command.env_remove("GIT_CONFIG_COUNT");
    let kept = pairs.iter().filter(|(key, _)| !ours(key));
    for (n, (key, value)) in kept.enumerate() {
        command.env(format!("GIT_CONFIG_KEY_{n}"), key);
        command.env(format!("GIT_CONFIG_VALUE_{n}"), value);
        command.env("GIT_CONFIG_COUNT", (n + 1).to_string());
    }
}

/// Lo que corre el shell; Git le agrega los argumentos al final, y por eso es una función. Sin el
/// programa no se puede revisar: se rechaza, salvo que el workspace no tenga archivo de reglas ni
/// esté en la lista de los que las tienen aceptadas. La lista se lee solo con lo que trae `sh`.
fn command(program: &Path, root: &Path, data: &Path, event: &str) -> String {
    let program = quoted(&program.to_string_lossy());
    let rules = quoted(&root.join(file::PATH).to_string_lossy());
    let list = AcceptedRules::new(data).guarded_list();
    let list = quoted(&list.to_string_lossy());
    let workspace = quoted(&accepted_rules::key(root));
    let why = t!("hook.moved");
    let message = if event == "pre-push" {
        t!("hook.push", why = why)
    } else {
        t!("hook.commit", why = why)
    };
    let message = quoted(&message);
    format!(
        "f() {{ if [ -x {program} ]; then exec {program} hook {event} \"$@\"; fi; \
         if [ ! -e {rules} ]; then found=; if [ -r {list} ]; then while IFS= read -r line; do \
         [ \"$line\" = {workspace} ] && found=1; done < {list}; fi; \
         [ \"$found\" ] || exit 0; fi; printf '%s\\n' {message} >&2; exit 1; }}; f"
    )
}

/// Un texto como una sola palabra del shell.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_git_says() {
        for (said, version) in [
            ("git version 2.54.0\n", Some([2, 54, 0])),
            ("git version 2.50.1 (Apple Git-155)\n", Some([2, 50, 1])),
            ("aviso\ngit version 2.55.0.rc1\n", Some([2, 55, 0])),
            ("git version 3.0\n", Some([3, 0, 0])),
            ("command not found", None),
        ] {
            assert_eq!(git_version(said), version, "{said}");
        }
        assert!([2, 50, 1] < MIN_GIT && [3, 0, 0] > MIN_GIT);
    }

    #[test]
    fn the_hooks_come_after_what_was_already_there() {
        let variables = |count| {
            let path = Path::new("/x");
            variables(path, path, path, count)
        };
        let get = |all: &[(String, String)], name: &str| {
            let found = all.iter().find(|(key, _)| key == name);
            found.map(|(_, value)| value.clone())
        };
        let after = variables(Some("2"));
        assert_eq!(get(&after, "GIT_CONFIG_COUNT").as_deref(), Some("10"));
        assert_eq!(get(&after, "GIT_CONFIG_KEY_1"), None);
        let first = get(&after, "GIT_CONFIG_KEY_2");
        assert_eq!(first.as_deref(), Some("hook.repodeck-pre-commit.event"));
        for invalid in [None, Some(""), Some("-1"), Some("dos")] {
            let count = get(&variables(invalid), "GIT_CONFIG_COUNT");
            assert_eq!(count.as_deref(), Some("8"), "{invalid:?}");
        }
    }

    #[test]
    fn the_inherited_names_go_without_their_values() {
        let var = |name: &str| (!name.ends_with('2')).then(|| format!("de {name}"));
        let names = |count| {
            let pairs = inherited(count, var).into_iter();
            pairs.map(|(name, _)| name).collect::<Vec<_>>()
        };
        assert_eq!(names(Some("1")), ["GIT_CONFIG_KEY_0"]);
        // Sin el que falta, no se sigue.
        assert_eq!(names(Some("9")), ["GIT_CONFIG_KEY_0", "GIT_CONFIG_KEY_1"]);
        assert!(names(None).is_empty());
        assert!(names(Some("no")).is_empty());
    }
}
