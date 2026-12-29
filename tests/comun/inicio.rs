//! Workspaces de prueba para el inicio y Ajustes.

use std::fs;
use std::path::{Path, PathBuf};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;

use super::github::Computer;
use super::{Saved, origin, wait};

/// Un workspace con estos repos. Los que terminan en `*` quedan con cambios, y los que terminan en
/// `?`, sin clonar.
pub fn workspace(parent: &Path, name: &str, repos: &[&str]) -> PathBuf {
    let root = parent.join(name);
    fs::create_dir_all(&root).unwrap();
    let mut manifest = String::new();
    for repo in repos {
        let plain = repo.trim_end_matches(['*', '?']);
        manifest.push_str(&format!("{plain} u\n"));
        if repo.ends_with('?') {
            continue;
        }
        let dir = root.join(plain);
        origin(&dir);
        if repo.ends_with('*') {
            fs::write(dir.join("README.md"), "uno\ndos\ntres\n").unwrap();
            fs::write(dir.join("nuevo.txt"), "a\nb\n").unwrap();
        }
    }
    fs::write(root.join("workspace.repos"), manifest).unwrap();
    root.canonicalize().unwrap()
}

/// Los datos de quien ya pasó por la bienvenida y abrió estos, el último primero.
pub fn saved_with(recents: &[PathBuf]) -> Saved {
    let mut saved = Saved::with_language("es");
    eframe::set_value(&mut saved, "recents", &recents.to_vec());
    saved
}

/// Un `claude` que anota con qué lo abren y queda trabajando.
pub fn fake_claude(computer: &Computer) -> PathBuf {
    let args = computer.path("args");
    computer.program(
        "claude",
        &format!(
            "case \"$1\" in --version|auth) exit 0 ;; esac; printf '%s\\n' \"$@\" > {}; printf '\\033]7501;state=working:app=claude-code\\033\\\\'; \
             sleep 30",
            args.display()
        ),
    );
    args
}

pub fn save(harness: &mut Harness<'_, App>, saved: &mut Saved) {
    eframe::App::save(harness.state_mut(), saved);
}

pub fn is_focused(harness: &mut Harness<'_, App>, label: &str) -> bool {
    wait(|| {
        harness.step();
        harness
            .query_all_by_label(label)
            .any(|node| node.accesskit_node().is_focused())
    })
}
