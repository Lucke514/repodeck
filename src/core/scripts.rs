//! Los scripts de un workspace, en Python, SH o Rust: cuáles hay, qué hacen y cómo se corren.

use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use rust_i18n::t;

use crate::core::config_file;
use crate::core::git;

pub const FOLDER: &str = ".claude/scripts";

/// Si está instalado el programa que recibe. En macOS, un `python3` que solo ofrece instalar las
/// herramientas de Apple cuenta como faltante, y no hay que llegar a correrlo.
pub const CHECK: &str = r#"
found=$(command -v "$1") || exit 1
if [ "$found" = /usr/bin/python3 ] && [ "$(uname)" = Darwin ]; then
    xcode-select -p >/dev/null 2>&1 || exit 1
fi
[ "$1" != rustc ] || rustc --version >/dev/null 2>&1"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    Python,
    Shell,
    Rust,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::Python, Self::Shell, Self::Rust];

    pub fn of(file: &Path) -> Option<Self> {
        match file.extension()?.to_str()? {
            "py" => Some(Self::Python),
            "sh" => Some(Self::Shell),
            "rs" => Some(Self::Rust),
            _ => None,
        }
    }

    /// El programa que tiene que estar instalado.
    pub fn program(self) -> &'static str {
        match self {
            Self::Python => "python3",
            Self::Shell => "sh",
            Self::Rust => "rustc",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::Shell => "SH",
            Self::Rust => "Rust",
        }
    }

    fn comment(self) -> &'static str {
        match self {
            Self::Python | Self::Shell => "#",
            Self::Rust => "//",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub name: String,
    pub path: PathBuf,
    /// `None` en un archivo que RepoDeck no sabe correr.
    pub language: Option<Language>,
    pub description: String,
}

/// Qué versión de cada script revisó la persona en este computador: ruta y huella del contenido.
pub type Reviewed = BTreeMap<PathBuf, u64>;

pub fn list(root: &Path) -> Vec<Script> {
    let mut found: Vec<_> = fs::read_dir(root.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .filter(|(name, _)| !name.starts_with('.'))
        .map(|(name, path)| {
            let language = Language::of(&path);
            let text = fs::read_to_string(&path).unwrap_or_default();
            Script {
                description: language
                    .map(|language| description(language, &text))
                    .unwrap_or_default(),
                name,
                path,
                language,
            }
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// El primer comentario del archivo, sin la línea que dice con qué se corre.
pub fn description(language: Language, text: &str) -> String {
    let mark = language.comment();
    text.lines()
        .map(str::trim)
        .skip_while(|line| line.is_empty() || line.starts_with("#!"))
        .map_while(|line| line.strip_prefix(mark))
        .map(|line| line.trim_start_matches(['/', '!', '#']).trim())
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// El archivo con `description` como primer comentario, si no empieza ya con uno.
pub fn described(language: Language, description: &str, code: &str) -> String {
    if !self::description(language, code).is_empty() || description.trim().is_empty() {
        return code.to_owned();
    }
    let comment: String = description
        .trim()
        .lines()
        .map(|line| format!("{} {line}\n", language.comment()))
        .collect();
    match code.split_once('\n') {
        Some((first, rest)) if first.starts_with("#!") => format!("{first}\n{comment}{rest}"),
        _ => comment + code,
    }
}

/// Lo que el `CLAUDE.md` dice de los scripts. Es parte de la plantilla de un workspace nuevo.
const GUIDE: &str = include_str!("../../template/scripts.md");

/// Si las instrucciones del workspace ya nombran la carpeta de scripts.
pub fn is_documented(root: &Path) -> bool {
    ["CLAUDE.md", ".claude/CLAUDE.md"]
        .iter()
        .filter_map(|name| config_file::read(&root.join(name)).ok().flatten())
        .any(|text| text.contains(FOLDER))
}

/// Agrega ese texto al final de las instrucciones.
pub fn document(root: &Path) -> Result<(), String> {
    let inside = root.join(".claude/CLAUDE.md");
    let path = if inside.exists() && !root.join("CLAUDE.md").exists() {
        inside
    } else {
        root.join("CLAUDE.md")
    };
    let text = config_file::read(&path)?.unwrap_or_default();
    let text = match text.trim_end() {
        "" => GUIDE.to_owned(),
        text => format!("{text}\n\n{GUIDE}"),
    };
    config_file::write(&path, &text)
}

pub fn check_name(name: &str) -> Result<(), String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let stem = Path::new(name).file_stem().unwrap_or_default();
    if stem.is_empty()
        || name.starts_with(['.', '-'])
        || !name.chars().all(allowed)
        || Language::of(Path::new(name)).is_none()
    {
        return Err(t!("scripts.bad_name", name = name).into_owned());
    }
    Ok(())
}

/// Guarda un script nuevo. No reemplaza a otro.
pub fn create(root: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    check_name(name)?;
    let path = root.join(FOLDER).join(name);
    if path.exists() {
        return Err(t!("scripts.taken", name = name).into_owned());
    }
    config_file::write(&path, text)?;
    Ok(path)
}

pub fn remove(path: &Path) -> Result<(), String> {
    fs::remove_file(path)
        .map_err(|err| t!("error.remove", path = path.display(), err = err).into_owned())
}

pub fn is_unrecoverable(root: &Path, path: &Path) -> bool {
    !git::is_committed(root, path)
}

/// Si la persona ya vio esta versión del script en este computador.
pub fn is_reviewed(reviewed: &Reviewed, path: &Path, text: &str) -> bool {
    reviewed.get(path) == Some(&fingerprint(text))
}

pub fn mark_reviewed(reviewed: &mut Reviewed, path: &Path, text: &str) {
    reviewed.insert(path.to_owned(), fingerprint(text));
}

/// Con qué se corre. Rust se compila fuera del workspace, y solo si cambió.
pub fn command(path: &Path, language: Language, text: &str, cache: &Path) -> Vec<String> {
    let file = path.display().to_string();
    match language {
        Language::Python => vec!["python3".into(), file],
        Language::Shell => vec!["sh".into(), file],
        Language::Rust => {
            let built = cache.join(format!("{:016x}", fingerprint(text)));
            let build = "[ -x \"$2\" ] || { mkdir -p \"$(dirname \"$2\")\" && \
                         rustc --edition 2024 -O -o \"$2.nuevo\" \"$1\" && \
                         mv \"$2.nuevo\" \"$2\"; } || exit; \
                         program=$2; shift 2; exec \"$program\" \"$@\"";
            vec![
                "sh".into(),
                "-c".into(),
                build.into(),
                "repodeck".into(),
                file,
                built.display().to_string(),
            ]
        }
    }
}

/// Un script de Rust que usa un crate de afuera. Se compila un solo archivo, así que no funciona.
pub fn needs_crate(text: &str) -> Option<&str> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("use "))
        .filter_map(|path| path.split([':', ';', ' ', '{']).next())
        .find(|name| {
            let is_local = ["std", "core", "alloc", "crate", "self", "super", ""].contains(name);
            let is_module = text.contains(&format!("mod {name}"))
                || text.contains(&format!("enum {name}"))
                || text.contains(&format!("struct {name}"));
            !is_local && !is_module
        })
}

/// Separa los argumentos como lo haría un shell, con comillas simples o dobles.
pub fn arguments(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

fn fingerprint(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn the_description_is_the_first_comment() {
        let python = "#!/usr/bin/env python3\n# Corre las pruebas\n# de cada repo.\n\n# otra\n";
        assert_eq!(
            description(Language::Python, python),
            "Corre las pruebas de cada repo."
        );
        let rust = "//! Avisa si un repo\nfn main() {}";
        assert_eq!(description(Language::Rust, rust), "Avisa si un repo");
        assert_eq!(description(Language::Shell, "echo hola\n# no"), "");
    }

    #[test]
    fn a_script_without_a_comment_gets_its_description() {
        assert_eq!(
            described(Language::Shell, "Saluda", "#!/bin/sh\necho hola\n"),
            "#!/bin/sh\n# Saluda\necho hola\n"
        );
        let own = "# Ya dice\necho hola\n";
        assert_eq!(described(Language::Shell, "Saluda", own), own);
    }

    #[test]
    fn lists_files_it_can_run_and_others() {
        let ws = tempfile::tempdir().unwrap();
        create(ws.path(), "b.sh", "# Dos\n").unwrap();
        create(ws.path(), "a.py", "# Uno\n").unwrap();
        fs::write(ws.path().join(FOLDER).join("nota.txt"), "").unwrap();
        let found: Vec<_> = list(ws.path())
            .into_iter()
            .map(|script| (script.name, script.language, script.description))
            .collect();
        assert_eq!(
            found,
            [
                ("a.py".into(), Some(Language::Python), "Uno".into()),
                ("b.sh".into(), Some(Language::Shell), "Dos".into()),
                ("nota.txt".into(), None, String::new())
            ]
        );
        assert!(create(ws.path(), "b.sh", "").is_err());
        for name in ["", ".sh", "../a.sh", "a b.sh", "a.rb", "a"] {
            assert!(create(ws.path(), name, "").is_err(), "{name}");
        }
    }

    #[test]
    fn a_change_asks_for_review_again() {
        let mut reviewed = Reviewed::new();
        let path = Path::new("/ws/a.sh");
        assert!(!is_reviewed(&reviewed, path, "uno"));
        mark_reviewed(&mut reviewed, path, "uno");
        assert!(is_reviewed(&reviewed, path, "uno"));
        assert!(!is_reviewed(&reviewed, path, "dos"));
    }

    #[test]
    fn rust_runs_outside_the_workspace_and_compiles_once() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let code = "// Saluda\nfn main() { println!(\"{:?}\", std::env::args().nth(1)); }\n";
        let path = create(&ws, "saluda.rs", code).unwrap();
        let cache = dir.path().join("cache");
        let run = |code: &str| {
            let argv = command(&path, Language::Rust, code, &cache);
            Command::new(&argv[0])
                .args(&argv[1..])
                .arg("a b")
                .output()
                .unwrap()
        };
        let out = run(code);
        assert_eq!(String::from_utf8_lossy(&out.stdout), "Some(\"a b\")\n");
        assert_eq!(fs::read_dir(ws.join(FOLDER)).unwrap().count(), 1);

        // Ya compilado: no necesita el archivo.
        fs::write(&path, "esto no compila").unwrap();
        assert!(run(code).status.success());
        let broken = run("esto no compila");
        assert!(!broken.status.success());
        assert!(String::from_utf8_lossy(&broken.stderr).contains("error"));
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
    }

    #[test]
    fn claude_is_told_about_the_scripts_once() {
        let ws = tempfile::tempdir().unwrap();
        fs::write(ws.path().join("CLAUDE.md"), "Hola\n").unwrap();
        assert!(!is_documented(ws.path()));
        document(ws.path()).unwrap();
        assert!(is_documented(ws.path()));
        let text = fs::read_to_string(ws.path().join("CLAUDE.md")).unwrap();
        assert_eq!(text, format!("Hola\n\n{GUIDE}"));
        assert!(include_str!("../../template/CLAUDE.md").contains(GUIDE.trim()));
    }

    #[test]
    fn external_crates_are_noticed() {
        assert_eq!(
            needs_crate("use std::fs;\nuse serde::Serialize;"),
            Some("serde")
        );
        assert_eq!(needs_crate("use std::{fs, io};\nuse self::a::B;"), None);
        assert_eq!(needs_crate("enum Color { A }\nuse Color::*;"), None);
    }

    #[test]
    fn arguments_keep_what_is_quoted() {
        assert_eq!(
            arguments("a 'b c'  --d=\"e f\" ''"),
            ["a", "b c", "--d=e f", ""]
        );
        assert!(arguments("  ").is_empty());
    }
}
