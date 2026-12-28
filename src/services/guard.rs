//! Lo que recibe una terminal del workspace para que Git revise las reglas: los hooks por
//! variables de entorno, sin tocar los repos.

use std::path::Path;

use rust_i18n::t;

use crate::core::rules::file;

/// Los hooks que atiende `repodeck hook`.
pub const EVENTS: [&str; 4] = ["pre-commit", "pre-merge-commit", "commit-msg", "pre-push"];
/// La raíz del workspace, para el hook.
pub const ROOT_VAR: &str = "REPODECK_WORKSPACE";
/// La carpeta de datos de la app, para el hook.
pub const DATA_VAR: &str = "REPODECK_DATA";
/// La primera versión de Git que acepta hooks por configuración.
pub const MIN_GIT: [u32; 3] = [2, 54, 0];

/// La versión que dice `git --version`, como `git version 2.50.1 (Apple Git-155)`.
pub fn git_version(output: &str) -> Option<[u32; 3]> {
    let said = output
        .lines()
        .find_map(|line| line.strip_prefix("git version "))?;
    let mut parts = said.split_whitespace().next()?.split('.');
    let mut next = || parts.next().and_then(|part| part.parse().ok());
    Some([next()?, next()?, next().unwrap_or(0)])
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
        let command = command(program, root, event);
        for (key, value) in [("event", event), ("command", &command)] {
            let name = format!("hook.repodeck-{event}.{key}");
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

/// Lo que corre el shell; Git le agrega los argumentos al final, y por eso es una función. Sin el
/// programa no se puede revisar: se rechaza, salvo que el workspace no tenga reglas.
fn command(program: &Path, root: &Path, event: &str) -> String {
    let program = quoted(&program.to_string_lossy());
    let rules = quoted(&root.join(file::PATH).to_string_lossy());
    let why = t!("hook.moved");
    let message = if event == "pre-push" {
        t!("hook.push", why = why)
    } else {
        t!("hook.commit", why = why)
    };
    let message = quoted(&message);
    format!(
        "f() {{ if [ -x {program} ]; then exec {program} hook {event} \"$@\"; fi; \
         [ -e {rules} ] || exit 0; printf '%s\\n' {message} >&2; exit 1; }}; f"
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
}
