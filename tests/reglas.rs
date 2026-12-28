//! Las reglas de commits, con repos de verdad.

mod comun;

use std::fs;
use std::num::NonZeroU32;
use std::path::PathBuf;

use comun::reglas::Hooked;
use comun::repos::text;
use repodeck::core::config_file::SaveError;
use repodeck::core::rules::Rules;
use repodeck::core::rules::file;
use repodeck::core::workspace::Workspace;
use repodeck::services::accepted_rules::{AcceptedRules, State};
use repodeck::services::publish;

/// Los dos, en el orden en que tienen que correr.
fn both(events: &[&str]) -> Vec<String> {
    let both = |event: &&str| [format!("repodeck {event}"), format!("repo {event}")];
    events.iter().flat_map(both).collect()
}

/// Commit, merge y subida: cada evento pasa por el programa de RepoDeck y después por el del repo.
fn every_hook_runs_after_ours(hooks_path: Option<&str>) {
    let hooked = Hooked::new(hooks_path);
    let repo = &hooked.repo;
    hooked.ok(repo, &["switch", "-q", "-c", "otra"]);
    hooked.stage(repo, "a");
    hooked.ok(repo, &["commit", "-qm", "a"]);
    assert_eq!(hooked.ran(), both(&["pre-commit", "commit-msg"]));

    hooked.ok(repo, &["switch", "-q", "main"]);
    hooked.ok(repo, &["merge", "-q", "--no-ff", "-m", "une", "otra"]);
    assert_eq!(hooked.ran(), both(&["pre-merge-commit", "commit-msg"]));

    hooked.ok(repo, &["push", "-q", "origin", "main"]);
    assert_eq!(hooked.ran(), both(&["pre-push"]));
    let received = hooked.received("repodeck");
    assert!(received.contains("refs/heads/main"), "{received}");
    assert_eq!(received, hooked.received("repo"));
}

#[test]
fn git_suma_los_hooks_a_los_de_git_hooks() {
    every_hook_runs_after_ours(None);
}

#[test]
fn git_suma_los_hooks_a_los_de_un_hookspath_propio() {
    every_hook_runs_after_ours(Some("mis-hooks"));
}

#[test]
fn git_se_detiene_si_el_hook_agregado_falla() {
    let hooked = Hooked::new(None).rejecting();
    let repo = &hooked.repo;
    let head = text(repo, &["rev-parse", "HEAD"]);
    hooked.stage(repo, "a");
    assert!(!hooked.run(repo, &["commit", "-qm", "a"]).status.success());
    assert_eq!(text(repo, &["rev-parse", "HEAD"]), head);
    assert!(
        !hooked
            .run(repo, &["push", "-q", "origin", "main:nueva"])
            .status
            .success()
    );
    let remote = hooked.dir.path().join("remoto.git");
    assert_eq!(text(&remote, &["branch", "--list", "nueva"]), "");
}

#[test]
fn git_aplica_los_hooks_en_un_worktree() {
    let hooked = Hooked::new(None);
    let worktree = hooked.dir.path().join("aparte");
    let path = worktree.to_str().unwrap();
    hooked.ok(&hooked.repo, &["worktree", "add", "-q", "-b", "otra", path]);
    hooked.ran();
    hooked.stage(&worktree, "a");
    hooked.ok(&worktree, &["commit", "-qm", "a"]);
    assert_eq!(hooked.ran(), both(&["pre-commit", "commit-msg"]));
}

/// Por eso la subida se revisa también: estos commits no pasan por el control del commit.
#[test]
fn git_solo_revisa_al_subir_lo_que_se_salta_el_commit() {
    let hooked = Hooked::new(None);
    let repo = &hooked.repo;
    let checked = |ran: Vec<String>| {
        let of_the_commit = |line: &String| line.ends_with("pre-commit") || line.ends_with("msg");
        ran.iter().any(of_the_commit)
    };
    hooked.ok(repo, &["switch", "-q", "-c", "otra"]);
    hooked.stage(repo, "a");
    hooked.ok(repo, &["commit", "-q", "--no-verify", "-m", "a"]);
    assert!(!checked(hooked.ran()), "commit --no-verify");

    hooked.ok(repo, &["switch", "-q", "main"]);
    hooked.stage(repo, "b");
    hooked.ok(repo, &["commit", "-q", "--no-verify", "-m", "b"]);
    hooked.ran();
    for args in [
        &["cherry-pick", "otra"][..],
        &["revert", "--no-edit", "HEAD"],
        &["rebase", "-q", "--force-rebase", "HEAD~2"],
    ] {
        hooked.ok(repo, args);
        assert!(!checked(hooked.ran()), "{args:?}");
    }

    hooked.ok(repo, &["push", "-q", "origin", "main"]);
    assert_eq!(hooked.ran(), both(&["pre-push"]));
    hooked.ok(repo, &["push", "-q", "--no-verify", "origin", "otra"]);
    assert_eq!(hooked.ran(), Vec::<String>::new());
}

const TWENTY: &str = "// del equipo\n{ \"maxFiles\": 20 }\n";
const FIFTY: &str = "{ \"maxFiles\": 50 }\n";

/// Un workspace y, aparte, la carpeta de datos de la app.
struct Shared {
    dir: tempfile::TempDir,
    root: PathBuf,
    accepted: AcceptedRules,
}

impl Shared {
    fn new(text: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        fs::create_dir(&root).unwrap();
        let accepted = AcceptedRules::new(dir.path().join("datos"));
        let shared = Self {
            dir,
            root,
            accepted,
        };
        if let Some(text) = text {
            shared.write(text);
        }
        shared
    }

    fn write(&self, text: &str) {
        let path = self.root.join(file::PATH);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn delete(&self) {
        fs::remove_file(self.root.join(file::PATH)).unwrap();
    }

    fn file(&self) -> Option<String> {
        fs::read_to_string(self.root.join(file::PATH)).ok()
    }

    /// Como la app al abrir el workspace.
    fn open(&self) -> State {
        self.accepted.open(&self.root).unwrap().state
    }

    /// Como el hook, que no anota nada.
    fn read(&self) -> State {
        self.accepted.read(&self.root).unwrap().state
    }
}

fn rules(text: &str) -> Rules {
    file::parse(text).unwrap()
}

fn pending(accepted: &str, new: &str) -> State {
    State::Pending {
        accepted: rules(accepted),
        new: rules(new),
    }
}

#[test]
fn archivo_las_primeras_reglas_rigen_de_inmediato() {
    let shared = Shared::new(Some(TWENTY));
    assert_eq!(shared.read(), State::InForce(rules(TWENTY)));
    assert!(!shared.dir.path().join("datos").exists(), "leer no anota");
    assert_eq!(shared.open(), State::InForce(rules(TWENTY)));
    shared.write(FIFTY);
    assert_eq!(shared.read(), pending(TWENTY, FIFTY));
}

#[test]
fn archivo_un_cambio_externo_queda_pendiente_y_siguen_las_anteriores() {
    let shared = Shared::new(Some(TWENTY));
    shared.open();
    shared.write("{\n\n  /* otra nota */ \"maxFiles\":20}");
    assert_eq!(shared.open(), State::InForce(rules(TWENTY)));

    shared.write(FIFTY);
    for state in [shared.open(), shared.read(), shared.open()] {
        assert_eq!(state.in_force(), Ok(rules(TWENTY)));
        assert_eq!(state, pending(TWENTY, FIFTY));
    }
}

#[test]
fn archivo_aceptar_toma_lo_que_se_mostro() {
    let shared = Shared::new(Some(TWENTY));
    shared.open();
    shared.write(FIFTY);
    let shown = shared.accepted.open(&shared.root).unwrap();
    // Cambió otra vez mientras la persona miraba.
    shared.write("{}");
    shared.accepted.accept(&shared.root, &shown).unwrap();
    assert_eq!(shared.open(), pending(FIFTY, "{}"));
}

#[test]
fn archivo_rechazar_lo_devuelve_a_las_aceptadas() {
    let shared = Shared::new(Some(TWENTY));
    shared.open();
    // Los comentarios que se agregan sin cambiar las reglas no se pierden.
    let commented = "// revisado\n{ \"maxFiles\": 20 }\n";
    shared.write(commented);
    shared.open();
    for delete in [false, true] {
        if delete {
            shared.delete();
            assert_eq!(shared.open(), pending(TWENTY, "{}"));
        } else {
            shared.write(FIFTY);
        }
        let shown = shared.accepted.open(&shared.root).unwrap();
        shared.accepted.reject(&shared.root, &shown).unwrap();
        assert_eq!(shared.file().as_deref(), Some(commented));
        assert_eq!(shared.open(), State::InForce(rules(TWENTY)));
    }

    shared.write(FIFTY);
    let shown = shared.accepted.open(&shared.root).unwrap();
    shared.write("{}");
    assert_eq!(
        shared.accepted.reject(&shared.root, &shown),
        Err(SaveError::Changed)
    );
    assert_eq!(shared.file().as_deref(), Some("{}"));
}

#[test]
fn archivo_borrado_tambien_se_acepta() {
    let shared = Shared::new(Some(TWENTY));
    shared.open();
    shared.delete();
    let shown = shared.accepted.open(&shared.root).unwrap();
    assert_eq!(shown.state, pending(TWENTY, "{}"));
    shared.accepted.accept(&shared.root, &shown).unwrap();
    assert_eq!(shared.open(), State::Absent);
}

#[test]
fn archivo_que_llega_despues_de_abrir_se_acepta() {
    let shared = Shared::new(None);
    assert_eq!(shared.open(), State::Absent);
    assert_eq!(shared.read().in_force(), Ok(Rules::default()));
    // Como con un pull.
    shared.write(TWENTY);
    let shown = shared.accepted.open(&shared.root).unwrap();
    assert_eq!(shown.state, pending("{}", TWENTY));
    shared.accepted.reject(&shared.root, &shown).unwrap();
    assert_eq!(shared.file(), None);
}

#[test]
fn archivo_roto_no_cambia_lo_que_rige_ni_se_pisa() {
    let shared = Shared::new(Some(TWENTY));
    shared.open();
    shared.write("{\n  \"maxFiles\": muchos\n}");
    let shown = shared.accepted.open(&shared.root).unwrap();
    let broken = State::Broken {
        accepted: rules(TWENTY),
        line: 2,
    };
    assert_eq!(shown.state, broken);
    assert_eq!(shown.state.in_force(), Ok(rules(TWENTY)));
    let saved = shared.accepted.save(&shared.root, &shown, &rules(FIFTY));
    assert!(matches!(saved, Err(SaveError::Failed(_))), "{saved:?}");
    assert!(shared.file().unwrap().contains("muchos"));
}

#[test]
fn archivo_roto_sin_aceptadas_no_deja_revisar() {
    let shared = Shared::new(Some("{,"));
    assert_eq!(shared.open(), State::BrokenUnaccepted { line: 1 });
    assert_eq!(shared.read().in_force().map_err(|m| m.line), Err(1));
    // Corregido, son las primeras reglas.
    shared.write(TWENTY);
    assert_eq!(shared.open(), State::InForce(rules(TWENTY)));
}

#[test]
fn archivo_guardado_desde_la_app_rige_sin_aceptar() {
    let shared = Shared::new(None);
    let shown = shared.accepted.open(&shared.root).unwrap();
    let mut new = Rules::default();
    new.shared.max_files = NonZeroU32::new(20);
    shared.accepted.save(&shared.root, &shown, &new).unwrap();
    assert_eq!(shared.open(), State::InForce(new.clone()));

    // Si cambió desde que se mostró, no se pisa.
    let shown = shared.accepted.open(&shared.root).unwrap();
    shared.write(FIFTY);
    assert_eq!(
        shared.accepted.save(&shared.root, &shown, &new),
        Err(SaveError::Changed)
    );
    assert_eq!(shared.file().as_deref(), Some(FIFTY));
}

#[test]
fn archivo_de_las_aceptadas_guarda_el_idioma_y_se_borra() {
    let shared = Shared::new(Some(TWENTY));
    assert_eq!(shared.accepted.language().unwrap(), None);
    shared.accepted.set_language("en").unwrap();
    shared.open();
    // Otro programa lee lo mismo de la misma carpeta.
    let hook = AcceptedRules::new(shared.dir.path().join("datos"));
    assert_eq!(hook.language().unwrap().as_deref(), Some("en"));
    shared.write(FIFTY);
    assert_eq!(
        hook.read(&shared.root).unwrap().state,
        pending(TWENTY, FIFTY)
    );

    hook.erase().unwrap();
    hook.erase().unwrap();
    assert!(!hook.path().exists());
    assert_eq!(shared.open(), State::InForce(rules(FIFTY)));
}

/// Si no se puede leer, no se dan por primeras las del archivo.
#[test]
fn archivo_de_las_aceptadas_ilegible_es_un_error() {
    let shared = Shared::new(Some(TWENTY));
    shared.open();
    fs::write(shared.accepted.path(), "{").unwrap();
    assert!(shared.accepted.open(&shared.root).is_err());
}

#[test]
fn archivo_de_reglas_sube_al_publicar_el_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let (workspace, _) = Workspace::create_listing(dir.path()).unwrap();
    let root = &workspace.root;
    publish::init(root).unwrap();
    let accepted = AcceptedRules::new(dir.path().join("datos"));
    let shown = accepted.open(root).unwrap();
    accepted.save(root, &shown, &rules(TWENTY)).unwrap();
    let contents = publish::contents(root, &workspace.repos).unwrap();
    assert!(contents.files.iter().any(|f| f.path == file::PATH));
}
