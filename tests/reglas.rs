//! Las reglas de commits, con repos de verdad.

mod comun;

use std::fs;
use std::num::NonZeroU32;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use comun::reglas::{Guarded, Hooked, empty, plain, plain_command, real_git};
use comun::repos::text;
use comun::taller::Setup;
use comun::{
    Saved, app_with, click, contents, expect, has, median_and_p95, on_screen, start_agent, wait,
};
use eframe::egui::accesskit::Role;
use eframe::egui::{Context, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::App;
use repodeck::core::config_file::SaveError;
use repodeck::core::provider::Provider;
use repodeck::core::rules::Rules;
use repodeck::core::rules::file::{self, Mistake};
use repodeck::core::rules::history::{self, Fate};
use repodeck::core::workspace::Workspace;
use repodeck::services::accepted_rules::{AcceptedRules, State, Unknown};
use repodeck::services::agent::{Options, Place, Session, Start};
use repodeck::services::guard::{self, Guard};
use repodeck::services::publish;
use repodeck::services::tools::Tools;
use repodeck::services::undo_commits::{self, Stopped};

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
fn archivo_con_los_tipos_en_otro_orden_no_pide_aceptar_y_conserva_el_suyo() {
    let ws = Guarded::new(Some(r#"{"types": ["feat", "fix"]}"#));
    ws.accepted().open(&ws.root).unwrap();
    ws.write_rules(r#"{"types": ["fix", "feat"]}"#);
    let state = ws.accepted().read(&ws.root).unwrap().state;
    let State::InForce(rules) = state else {
        panic!("{state:?}");
    };
    assert_eq!(*rules.shared.types.unwrap(), ["fix", "feat"]);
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
    let unknown = Unknown::Broken(Mistake { line: 1 });
    assert_eq!(shared.read().in_force(), Err(unknown));
    // Corregido, no rige hasta que alguien lo acepte.
    shared.write(TWENTY);
    let state = State::Unaccepted { new: rules(TWENTY) };
    assert_eq!(shared.open(), state);
    assert_eq!(shared.read().in_force(), Err(Unknown::Unaccepted));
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
fn archivo_borrado_al_guardar_parte_del_texto_aceptado() {
    let commented = "{\n  // Lo acordado.\n  \"maxFiles\": 20\n}\n";
    let shared = Shared::new(Some(commented));
    shared.open();
    shared.delete();
    let shown = shared.accepted.open(&shared.root).unwrap();
    shared
        .accepted
        .save(&shared.root, &shown, &rules(FIFTY))
        .unwrap();
    let written = shared.file().unwrap();
    assert!(written.contains("// Lo acordado."), "{written}");
    assert_eq!(rules(&written), rules(FIFTY));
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

const RULES: &str = r#"{
  "signature": "remove",
  "types": ["feat", "fix", "chore"],
  "maxFiles": 2,
  "protectedBranches": { "main": true, "others": ["release"] },
  "repos": { "web": { "maxFiles": 5 } }
}"#;

const SIGNATURE: &str = "Co-Authored-By: Claude <noreply@anthropic.com>";

fn head(repo: &Path) -> String {
    text(repo, &["rev-parse", "HEAD"])
}

fn last_message(repo: &Path) -> String {
    text(repo, &["log", "-1", "--format=%B"])
}

/// Un hook propio del repo, que anota lo que ve y termina con ese código.
fn own_hook(repo: &Path, event: &str, script: &str) {
    let path = repo.join(".git/hooks").join(event);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn commit_queda_sin_la_firma_y_el_hook_del_repo_la_ve_quitada() {
    let ws = Guarded::new(Some(RULES));
    let seen = ws.dir.path().join("visto");
    own_hook(
        &ws.api,
        "commit-msg",
        &format!("cat \"$1\" > '{}'", seen.display()),
    );
    ws.stage(&ws.api, &["a"]);
    let message = format!(
        "feat: algo\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\n\n\
         Co-Authored-By: Ana <ana@example.com>\n{SIGNATURE}\n"
    );
    ws.ok(&ws.api, &["commit", "-qm", &message]);
    let kept = last_message(&ws.api);
    assert_eq!(kept, "feat: algo\n\nCo-Authored-By: Ana <ana@example.com>");
    // El hook del repo ve el mensaje ya sin firmas, antes de que Git junte las líneas vacías.
    let seen = fs::read_to_string(seen).unwrap();
    assert!(seen.contains("Ana") && !seen.contains("Claude"), "{seen}");
}

#[test]
fn commit_sin_formato_no_se_crea_y_dice_por_que() {
    let ws = Guarded::new(Some(RULES));
    ws.stage(&ws.api, &["a"]);
    let before = head(&ws.api);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "agrega moneda a los pedidos"]);
    assert_eq!(
        said,
        "RepoDeck no creó el commit: el mensaje no tiene la forma tipo: descripción.\n\n\
         Tu mensaje:  agrega moneda a los pedidos\n\
         Tipos:       feat, fix, chore\n\
         Ejemplo:     feat: agrega el total a los pedidos\n"
    );
    assert_eq!(head(&ws.api), before);
    ws.ok(&ws.api, &["commit", "-qm", "fix(api): corrige el total"]);
}

#[test]
fn commit_en_el_idioma_elegido() {
    let ws = Guarded::new(Some(RULES));
    ws.accepted().set_language("en").unwrap();
    ws.stage(&ws.api, &["a"]);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "cambios"]);
    assert!(
        said.starts_with("RepoDeck did not create the commit:"),
        "{said}"
    );
}

#[test]
fn commit_con_archivos_de_mas_se_rechaza_salvo_la_excepcion() {
    let ws = Guarded::new(Some(RULES));
    let web = ws.root.join("web");
    for repo in [&ws.api, &web] {
        ws.stage(repo, &["a", "b", "c"]);
    }
    let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: tres"]);
    assert_eq!(
        said,
        "RepoDeck no creó el commit: lleva 3 archivos y el máximo es 2.\n\
         Divídelo en commits más pequeños.\n"
    );
    ws.ok(&web, &["commit", "-qm", "feat: tres"]);
}

#[test]
fn commit_cuenta_una_vez_un_archivo_renombrado() {
    let ws = Guarded::new(Some(r#"{ "maxFiles": 1 }"#));
    plain(&ws.api, &["mv", "README.md", "LEEME.md"]);
    ws.ok(&ws.api, &["commit", "-qm", "mueve"]);
}

/// `commit -a` y `commit <archivo>` preparan un índice aparte: se cuenta ese.
#[test]
fn commit_cuenta_lo_que_va_a_llevar() {
    let ws = Guarded::new(Some(r#"{ "maxFiles": 1 }"#));
    ws.stage(&ws.api, &["a", "b"]);
    ws.ok(&ws.api, &["commit", "-qm", "uno solo", "a"]);
    ws.ok(&ws.api, &["commit", "-qm", "queda el otro"]);
    for name in ["a", "b"] {
        fs::write(ws.api.join(name), "cambio").unwrap();
    }
    let said = ws.rejected(&ws.api, &["commit", "-qam", "los dos"]);
    assert!(said.contains("lleva 2 archivos"), "{said}");
}

#[test]
fn commit_en_una_rama_protegida_se_rechaza() {
    let ws = Guarded::new(Some(RULES));
    for branch in ["main", "release"] {
        plain(&ws.api, &["switch", "-q", "-C", branch]);
        ws.stage(&ws.api, &[branch]);
        let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
        assert_eq!(
            said,
            format!(
                "RepoDeck no creó el commit: la rama {branch} está protegida.\n\
                 Pasa el trabajo a otra rama con git switch -c <nombre> y haz el commit ahí.\n"
            )
        );
    }
}

/// La rama principal es la que diga el remoto.
#[test]
fn commit_protege_la_principal_que_dice_el_remoto() {
    let ws = Guarded::new(Some(r#"{ "protectedBranches": { "main": true } }"#));
    plain(&ws.api, &["push", "-q", "origin", "trabajo:desarrollo"]);
    plain(&ws.api, &["remote", "set-head", "origin", "desarrollo"]);
    plain(&ws.api, &["switch", "-q", "main"]);
    ws.stage(&ws.api, &["a"]);
    ws.ok(&ws.api, &["commit", "-qm", "en main"]);
    plain(&ws.api, &["switch", "-q", "-c", "desarrollo"]);
    ws.stage(&ws.api, &["b"]);
    ws.rejected(&ws.api, &["commit", "-qm", "en la principal"]);
}

#[test]
fn commit_del_workspace_protege_su_principal_solo_si_se_activa() {
    let ws = Guarded::new(Some(RULES));
    plain(&ws.root, &["init", "-q", "-b", "main"]);
    ws.stage(&ws.root, &["workspace.repos"]);
    ws.ok(&ws.root, &["commit", "-qm", "chore: primero"]);
    ws.stage(&ws.root, &["a"]);
    ws.ok(&ws.root, &["commit", "-qm", "chore: en main"]);
    ws.stage(&ws.root, &["b"]);
    ws.rejected(&ws.root, &["commit", "-qm", "sin forma"]);

    ws.write_rules(r#"{ "protectedBranches": { "workspace": true } }"#);
    ws.rejected(&ws.root, &["commit", "-qm", "chore: en main"]);
}

#[test]
fn commit_primero_de_un_repo_pasa_en_main_y_con_cualquier_cantidad() {
    let ws = Guarded::new(Some(RULES));
    fs::remove_dir_all(&ws.api).unwrap();
    empty(&ws.api, &ws.dir.path().join("otro.git"));
    ws.stage(&ws.api, &["a", "b", "c", "d"]);
    ws.ok(&ws.api, &["commit", "-qm", "feat: inicial"]);
}

#[test]
fn commit_sin_mensaje_tras_quitar_la_firma() {
    let ws = Guarded::new(Some(RULES));
    ws.stage(&ws.api, &["a"]);
    let said = ws.rejected(&ws.api, &["commit", "-qm", SIGNATURE]);
    assert_eq!(
        said,
        "RepoDeck no creó el commit: sin la firma del agente, el mensaje queda vacío.\n\
         Escribe un mensaje que diga qué cambia.\n"
    );
}

#[test]
fn commit_de_un_merge_solo_responde_por_la_rama_y_la_firma() {
    let ws = Guarded::new(Some(RULES));
    plain(&ws.api, &["switch", "-q", "-c", "otra"]);
    ws.stage(&ws.api, &["a", "b", "c"]);
    plain(&ws.api, &["commit", "-qm", "feat: otra"]);
    plain(&ws.api, &["switch", "-q", "trabajo"]);
    ws.ok(&ws.api, &["merge", "-q", "--no-ff", "--no-edit", "otra"]);

    plain(&ws.api, &["switch", "-q", "main"]);
    let said = ws.rejected(&ws.api, &["merge", "-q", "--no-ff", "--no-edit", "otra"]);
    assert!(said.contains("la rama main está protegida"), "{said}");
    plain(&ws.api, &["merge", "--abort"]);
}

#[test]
fn commit_corregido_de_un_merge_se_acepta() {
    let ws = Guarded::new(Some(RULES));
    plain(&ws.api, &["switch", "-q", "-c", "otra", "main"]);
    unchecked(&ws.api, &["z"], "chore: antes");
    plain(&ws.api, &["switch", "-q", "trabajo"]);
    ws.ok(&ws.api, &["merge", "-q", "--no-ff", "--no-edit", "otra"]);
    // Ya sin `MERGE_HEAD`, con el título que Git le puso.
    ws.ok(&ws.api, &["commit", "-q", "--amend", "--no-edit"]);
    ws.rejected(&ws.api, &["commit", "-q", "--amend", "-m", "sin forma"]);
    ws.ok(&ws.api, &["push", "-q", "origin", "trabajo"]);

    // Sin un merge debajo, ese título no basta.
    ws.stage(&ws.api, &["a"]);
    ws.ok(&ws.api, &["commit", "-qm", "feat: x"]);
    ws.rejected(&ws.api, &["commit", "-q", "--amend", "-m", "Merge a mano"]);
}

#[test]
fn commit_fixup_se_puede_hacer() {
    let ws = Guarded::new(Some(RULES));
    ws.stage(&ws.api, &["a"]);
    ws.ok(&ws.api, &["commit", "-q", "--fixup", "HEAD"]);
}

#[test]
fn commit_en_un_worktree_de_fuera_usa_las_reglas_del_repo() {
    let ws = Guarded::new(Some(RULES));
    let worktree = ws.dir.path().join("aparte");
    let path = worktree.to_str().unwrap();
    ws.ok(&ws.api, &["worktree", "add", "-q", "-b", "x", path]);
    ws.stage(&worktree, &["a", "b", "c"]);
    let said = ws.rejected(&worktree, &["commit", "-qm", "feat: x"]);
    assert!(said.contains("el máximo es 2"), "{said}");
}

/// Con su carpeta de Git dentro de la del repo, o en el propio submódulo.
#[test]
fn commit_en_un_submodulo_usa_las_reglas_del_repo() {
    let ws = Guarded::new(Some(RULES));
    let source = ws.dir.path().join("lib");
    empty(&source, &ws.dir.path().join("lib.git"));
    ws.stage(&source, &["x"]);
    plain(&source, &["commit", "-qm", "chore: lib"]);
    let url = source.to_str().unwrap();
    let allow = "protocol.file.allow=always";
    plain(
        &ws.api,
        &["-c", allow, "submodule", "add", "-q", url, "integrado"],
    );
    plain(&ws.api, &["clone", "-q", url, "propio"]);
    plain(
        &ws.api,
        &["-c", allow, "submodule", "add", "-q", url, "propio"],
    );
    for name in ["integrado", "propio"] {
        let sub = ws.api.join(name);
        plain(&sub, &["switch", "-q", "-c", "x"]);
        ws.stage(&sub, &["a"]);
        let said = ws.rejected(&sub, &["commit", "-qm", "sin forma"]);
        assert!(said.contains("tipo: descripción"), "{name}: {said}");
    }
}

#[test]
fn commit_fuera_de_los_repos_del_workspace_no_se_revisa() {
    let ws = Guarded::new(Some(RULES));
    for outside in [ws.dir.path().join("ajeno"), ws.root.join("sin-anotar")] {
        empty(&outside, &ws.dir.path().join("ajeno.git"));
        ws.stage(&outside, &["a", "b", "c"]);
        ws.ok(&outside, &["commit", "-qm", "lo que sea"]);
        ws.stage(&outside, &["d"]);
        ws.ok(&outside, &["commit", "-qm", "en main"]);
    }
}

#[test]
fn commit_sigue_corriendo_el_hook_del_repo_y_si_falla_se_detiene() {
    let ws = Guarded::new(Some(RULES));
    own_hook(&ws.api, "pre-commit", "echo del repo >&2; exit 3");
    ws.stage(&ws.api, &["a"]);
    let before = head(&ws.api);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
    assert_eq!(said, "del repo\n");
    assert_eq!(head(&ws.api), before);
}

#[test]
fn commit_conserva_la_configuracion_que_ya_venia_por_variables() {
    let ws = Guarded::new(Some(RULES));
    ws.stage(&ws.api, &["a"]);
    let previous = [
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "i18n.commitEncoding"),
        ("GIT_CONFIG_VALUE_0", "UTF-8"),
    ];
    let guarded = guard::variables(&ws.program, &ws.root, &ws.data, Some("1"));
    let run = |args: &[&str]| {
        let mut command = ws.command(&ws.api, args);
        command.envs(previous).envs(guarded.clone());
        command.output().unwrap()
    };
    let mine = run(&["config", "i18n.commitEncoding"]);
    assert_eq!(mine.stdout, b"UTF-8\n");
    assert!(!run(&["commit", "-qm", "sin forma"]).status.success());
}

#[test]
fn commit_sin_el_programa_se_rechaza_solo_si_hay_reglas() {
    let ws = Guarded::new(Some(RULES));
    fs::remove_file(&ws.program).unwrap();
    ws.stage(&ws.api, &["a"]);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
    assert!(said.contains("Vuelve a abrir la terminal"), "{said}");

    fs::remove_file(ws.root.join(file::PATH)).unwrap();
    ws.ok(&ws.api, &["commit", "-qm", "lo que sea"]);
    ws.ok(&ws.api, &["push", "-q", "origin", "trabajo"]);
}

#[test]
fn commit_sin_reglas_todo_sigue_igual() {
    let ws = Guarded::new(None);
    plain(&ws.api, &["switch", "-q", "main"]);
    ws.stage(&ws.api, &["a", "b", "c"]);
    ws.ok(&ws.api, &["commit", "-qm", SIGNATURE]);
    assert_eq!(last_message(&ws.api), SIGNATURE);
    ws.ok(&ws.api, &["push", "-q", "origin", "main"]);
}

#[test]
fn commit_con_las_reglas_rotas_sin_aceptadas_se_rechaza() {
    let ws = Guarded::new(Some("{\n  \"maxFiles\": muchos\n}"));
    ws.stage(&ws.api, &["a"]);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
    let path = ws.root.join(file::PATH);
    assert_eq!(
        said,
        format!(
            "RepoDeck no creó el commit: no puede leer las reglas.\n\
             {} tiene un error en la línea 2. Corrígelo y vuelve a intentarlo.\n",
            path.display()
        )
    );
}

#[test]
fn commit_siguen_las_aceptadas_aunque_cambie_el_archivo() {
    let ws = Guarded::new(Some(RULES));
    ws.accepted().open(&ws.root).unwrap();
    ws.write_rules("{}");
    ws.stage(&ws.api, &["a"]);
    ws.rejected(&ws.api, &["commit", "-qm", "sin forma"]);
}

#[test]
fn commit_no_se_puede_revisar_y_se_rechaza() {
    let ws = Guarded::new(Some(RULES));
    ws.stage(&ws.api, &["a"]);
    fs::write(ws.accepted().path(), "{").unwrap();
    // Sin poder leer el idioma elegido, sale en el del sistema. macOS no lo toma de las variables.
    let output = ws
        .command(&ws.api, &["commit", "-qm", "feat: x"])
        .env("LC_ALL", "es_CL.UTF-8")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let said = String::from_utf8_lossy(&output.stderr);
    let spanish = ["no pudo revisar las reglas", "Vuelve a abrir la terminal"];
    let english = ["could not check the rules", "Reopen the terminal"];
    let says = |texts: [&str; 2]| texts.iter().all(|text| said.contains(text));
    assert!(
        says(spanish) || cfg!(target_os = "macos") && says(english),
        "{said}"
    );

    let unknown = Command::new(&ws.program)
        .args(["hook", "post-nada"])
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(1));
    assert!(!unknown.stderr.is_empty());
}

#[test]
fn commit_y_subida_no_cambian_nada_del_repo() {
    let ws = Guarded::new(Some(RULES));
    let settings = |repo: &Path| {
        let config = fs::read_to_string(repo.join(".git/config")).unwrap();
        (config, contents(&repo.join(".git/hooks")))
    };
    let before = settings(&ws.api);
    ws.stage(&ws.api, &["a"]);
    ws.ok(&ws.api, &["commit", "-qm", "feat: x"]);
    ws.ok(&ws.api, &["push", "-q", "origin", "trabajo"]);
    assert_eq!(settings(&ws.api), before);
    assert_eq!(text(&ws.api, &["status", "--porcelain"]), "");
}

/// Un commit que entra sin pasar por el control.
fn unchecked(repo: &Path, names: &[&str], message: &str) -> String {
    for name in names {
        fs::write(repo.join(name), name).unwrap();
    }
    plain(repo, &["add", "-A"]);
    plain(repo, &["commit", "-q", "--allow-empty", "-m", message]);
    text(repo, &["rev-parse", "--short", "HEAD"])
}

fn on_remote(ws: &Guarded, branch: &str) -> String {
    text(&ws.api, &["ls-remote", "origin", branch])
}

#[test]
fn subida_detiene_y_nombra_lo_que_entro_sin_revisar() {
    let ws = Guarded::new(Some(RULES));
    let bad = unchecked(&ws.api, &["a"], "sin forma\n\ncuerpo\n\nde varias líneas");
    plain(&ws.api, &["switch", "-q", "-c", "otra", "main"]);
    unchecked(&ws.api, &["z"], "chore: antes");
    ws.ok(&ws.api, &["cherry-pick", "trabajo"]);
    let picked = text(&ws.api, &["rev-parse", "--short", "HEAD"]);
    let many = unchecked(&ws.api, &["b", "c", "d"], "feat: tres");
    ws.ok(&ws.api, &["revert", "--no-edit", "HEAD"]);
    let reverted = text(&ws.api, &["rev-parse", "--short", "HEAD"]);

    let said = ws.rejected(&ws.api, &["push", "origin", "otra"]);
    let why = "el mensaje no tiene la forma tipo: descripción";
    for line in [
        "RepoDeck no subió nada: no se cumplen las reglas.".to_owned(),
        format!("{picked} sin forma: {why}"),
        format!("{many} feat: tres: lleva 3 archivos y el máximo es 2"),
        format!("{reverted} Revert \"feat: tres\": lleva 3 archivos y el máximo es 2"),
        "Tipos: feat, fix, chore".to_owned(),
    ] {
        assert!(said.contains(&line), "falta {line:?} en {said}");
    }
    assert!(!said.contains(&bad), "no está en esa rama: {said}");
    assert_eq!(on_remote(&ws, "otra"), "");

    ws.ok(&ws.api, &["rebase", "-q", "--force-rebase", "HEAD~2"]);
    ws.rejected(&ws.api, &["push", "origin", "otra"]);
}

#[test]
fn subida_de_una_firma_o_un_fixup_se_detiene() {
    let ws = Guarded::new(Some(RULES));
    let signed = unchecked(&ws.api, &["a"], &format!("feat: x\n\n{SIGNATURE}"));
    let fixup = unchecked(&ws.api, &["b"], "fixup! feat: x");
    let said = ws.rejected(&ws.api, &["push", "origin", "trabajo"]);
    let lines = [
        format!("{signed} feat: x: lleva la firma de un agente"),
        format!("{fixup} fixup! feat: x: todavía no se junta con su commit"),
    ];
    for line in lines {
        assert!(said.contains(&line), "falta {line:?} en {said}");
    }
}

#[test]
fn subida_a_una_rama_protegida_o_su_borrado_se_detiene() {
    let ws = Guarded::new(Some(RULES));
    unchecked(&ws.api, &["a"], "feat: x");
    let main = on_remote(&ws, "main");
    for args in [
        &["push", "origin", "trabajo:main"][..],
        &["push", "--force", "origin", "trabajo:main"],
        &["push", "origin", ":main"],
        &["push", "--delete", "origin", "main"],
    ] {
        let said = ws.rejected(&ws.api, args);
        assert!(said.contains("La rama main está protegida"), "{said}");
    }
    assert_eq!(on_remote(&ws, "main"), main);
    // La que todavía no existe en el remoto se puede crear.
    ws.ok(&ws.api, &["push", "-q", "origin", "trabajo:release"]);
    unchecked(&ws.api, &["b"], "feat: y");
    ws.rejected(&ws.api, &["push", "origin", "trabajo:release"]);
}

#[test]
fn subida_no_revisa_lo_que_el_remoto_ya_tiene() {
    let ws = Guarded::new(Some(RULES));
    unchecked(&ws.api, &["a"], "sin forma");
    plain(&ws.api, &["push", "-q", "origin", "trabajo"]);
    ws.stage(&ws.api, &["b"]);
    ws.ok(&ws.api, &["commit", "-qm", "feat: nuevo"]);
    ws.ok(&ws.api, &["push", "-q", "origin", "trabajo"]);
    // Ni con otro nombre, ni al reescribir la rama.
    ws.ok(&ws.api, &["push", "-q", "origin", "trabajo:copia"]);
    ws.ok(&ws.api, &["push", "-q", "--force", "origin", "main:copia"]);
}

#[test]
fn subida_a_un_remoto_vacio_permite_el_primer_commit_en_main() {
    let ws = Guarded::new(Some(RULES));
    fs::remove_dir_all(&ws.api).unwrap();
    empty(&ws.api, &ws.dir.path().join("nuevo.git"));
    unchecked(&ws.api, &["a", "b", "c", "d"], "feat: inicial");
    ws.ok(&ws.api, &["push", "-q", "origin", "main"]);
}

#[test]
fn subida_de_una_etiqueta_revisa_sus_commits() {
    let ws = Guarded::new(Some(RULES));
    unchecked(&ws.api, &["a"], "sin forma");
    plain(&ws.api, &["tag", "-a", "v1", "-m", "una etiqueta"]);
    ws.rejected(&ws.api, &["push", "origin", "v1"]);
    ws.ok(&ws.api, &["push", "-q", "origin", "main:refs/tags/v0"]);
}

#[test]
fn subida_con_muchos_commits_muestra_los_primeros() {
    let ws = Guarded::new(Some(RULES));
    for n in 1..=13 {
        unchecked(&ws.api, &[], &format!("sin forma {n}"));
    }
    let said = ws.rejected(&ws.api, &["push", "origin", "trabajo"]);
    assert_eq!(said.matches(": el mensaje").count(), 10, "{said}");
    assert!(said.contains("y 3 commits más"), "{said}");
}

#[test]
fn subida_pasa_por_el_hook_del_repo_y_si_falla_se_detiene() {
    let ws = Guarded::new(Some(RULES));
    let seen = ws.dir.path().join("visto");
    let script = format!("cat > '{}'; exit 1", seen.display());
    own_hook(&ws.api, "pre-push", &script);
    unchecked(&ws.api, &["a"], "feat: x");
    ws.rejected(&ws.api, &["push", "origin", "trabajo"]);
    let received = fs::read_to_string(seen).unwrap();
    assert!(received.contains("refs/heads/trabajo"), "{received}");
    assert_eq!(on_remote(&ws, "trabajo"), "");
}

#[test]
fn subida_con_las_reglas_rotas_sin_aceptadas_se_detiene() {
    let ws = Guarded::new(Some("{,"));
    let said = ws.rejected(&ws.api, &["push", "origin", "trabajo"]);
    assert!(
        said.starts_with("RepoDeck no subió nada: no puede leer"),
        "{said}"
    );
}

/// Lo que se abre desde la app, con un Git que hace cumplir las reglas o con uno que no.
const FORMAT: &str = r#"{"types": ["feat"]}"#;
const AGENT: &str = "Actualiza Git para abrir un agente";
const SHELL_BUTTON: &str = "Abrir una terminal en el workspace";
const SHELL_ROW: &str = "Terminal. todo el workspace";

/// El computador de la persona usa el Git de las pruebas.
fn new_git(setup: &Setup) {
    let git = real_git();
    let run = format!("exec '{}' \"$@\"", git.display());
    setup.computer.program("git", &run);
}

/// O uno que dice ser anterior, y anota cada vez que lo dice.
fn old_git(setup: &Setup) {
    let log = setup.computer.path("versiones");
    let run = format!(
        "echo git version 2.43.0\n[ \"$1\" != --version ] || echo >> '{}'",
        log.display()
    );
    setup.computer.program("git", &run);
}

/// Vuelve a revisar y espera la respuesta del Git anterior: si se cambiara antes, esa misma
/// revisión ya vería el nuevo.
fn check_old_git_again(setup: &Setup, harness: &mut Harness<'_, App>) {
    let answers = || fs::read(setup.computer.path("versiones")).map_or(0, |log| log.len());
    let before = answers();
    click(harness, "Volver a revisar");
    assert!(wait(|| answers() > before), "no volvió a leer la versión");
    harness.run_steps(5);
}

/// Un workspace con `api`, con estas reglas o sin ellas, antes de abrirlo.
fn taller(rules: Option<&str>) -> (Setup, PathBuf) {
    let setup = Setup::new();
    new_git(&setup);
    let root = setup.workspace("ws", &["api"]);
    if let Some(rules) = rules {
        fs::create_dir_all(root.join(".repodeck")).unwrap();
        fs::write(root.join(file::PATH), rules).unwrap();
    }
    (setup, root)
}

fn accepted(setup: &Setup) -> AcceptedRules {
    AcceptedRules::new(setup.computer.path("datos"))
}

/// Como al activarlas en Configurar.
fn activate(setup: &Setup, root: &Path) {
    let accepted = accepted(setup);
    let shown = accepted.read(root).unwrap();
    accepted.save(root, &shown, &rules(FORMAT)).unwrap();
}

fn wait_for_file(harness: &mut Harness<'_, App>, path: &Path) -> String {
    let written = wait(|| {
        harness.step();
        fs::read_to_string(path).is_ok_and(|text| !text.is_empty())
    });
    assert!(
        written,
        "falta {}: {:#?}",
        path.display(),
        on_screen(harness)
    );
    fs::read_to_string(path).unwrap()
}

fn gone(harness: &mut Harness<'_, App>, label: &str) {
    let gone = wait(|| {
        harness.step();
        !has(harness, label)
    });
    assert!(gone, "sigue «{label}»");
}

/// Lo que hace un agente abierto en `api` al intentar un commit sin formato.
fn agent_commits(setup: &Setup, harness: &mut Harness<'_, App>) -> String {
    setup.order(
        "api",
        "corre git commit --allow-empty -qm 'sin forma'; echo fin",
    );
    wait_for_file(harness, &setup.computer.path("salida-api"))
}

#[test]
fn terminal_abierta_antes_de_activar_las_reglas_tambien_las_cumple() {
    let (setup, root) = taller(None);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    click(&mut harness, SHELL_BUTTON);
    expect(&mut harness, SHELL_ROW);
    harness.run_steps(5);
    activate(&setup, &root);
    let head = head(&root.join("api"));

    let said = agent_commits(&setup, &mut harness);
    assert!(said.contains("tipo: descripción"), "{said}");

    // La terminal quedó a la vista, con el teclado.
    click(&mut harness, SHELL_ROW);
    let commit = format!(
        "'{}' -C api commit --allow-empty -qm 'sin forma' 2> salida; echo fin >> salida; mv salida listo",
        real_git().display()
    );
    harness.event(eframe::egui::Event::Text(commit));
    harness.key_press(Key::Enter);
    let said = wait_for_file(&mut harness, &root.join("listo"));
    assert!(said.contains("tipo: descripción"), "{said}");
    assert_eq!(self::head(&root.join("api")), head);
}

#[test]
fn terminal_de_un_script_cumple_y_el_repo_queda_sin_cambios() {
    let (setup, root) = taller(Some(FORMAT));
    let script = "git -C api commit --allow-empty -qm 'sin forma' 2> salida; echo fin >> salida; mv salida listo\n";
    fs::write(root.join("repos.sh"), script).unwrap();
    let repo = root.join("api");
    let state = || {
        let config = fs::read_to_string(repo.join(".git/config")).unwrap();
        let hooks = contents(&repo.join(".git/hooks"));
        (
            config,
            hooks,
            head(&repo),
            text(&repo, &["status", "--porcelain"]),
        )
    };
    let before = state();
    let mut harness = setup.open(&root);
    click(&mut harness, "Pull");
    let said = wait_for_file(&mut harness, &root.join("listo"));
    assert!(said.contains("tipo: descripción"), "{said}");
    assert_eq!(state(), before);
}

#[test]
fn terminal_conserva_lo_que_la_persona_pasa_por_variables() {
    let (setup, root) = taller(Some(FORMAT));
    setup
        .computer
        .shell("export GIT_CONFIG_KEY_0=core.abbrev GIT_CONFIG_VALUE_0=12; ");
    let mut environment = setup.computer.environment();
    let data = setup.computer.path("datos");
    let program = env!("CARGO_BIN_EXE_repodeck");
    environment.guard = Guard::new(program, data, Some("1".into()));
    let saved = Saved::with_language("es");
    let mut harness = app_with(&saved, Some(root), [1280.0, 800.0], environment);
    start_agent(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    setup.order(
        "api",
        "corre git config core.abbrev; git commit --allow-empty -qm 'sin forma'",
    );
    let said = wait_for_file(&mut harness, &setup.computer.path("salida-api"));
    assert!(said.starts_with("12\n"), "{said}");
    assert!(said.contains("tipo: descripción"), "{said}");
}

#[test]
fn terminal_de_iniciar_sesion_no_recibe_las_reglas() {
    let (setup, root) = taller(Some(FORMAT));
    let seen = setup.computer.path("env-sesion");
    setup.computer.shell(&format!(
        "case \"$*\" in *'auth login'*) env > '{}';; esac; ",
        seen.display()
    ));
    let mut harness = setup.open(&root);
    click(&mut harness, "Agregar repo");
    click(&mut harness, "Conectar con GitHub");
    let variables = wait_for_file(&mut harness, &seen);
    // Lo que la persona ya tuviera en su entorno sí llega.
    for name in ["hook.repodeck", guard::ROOT_VAR, guard::DATA_VAR] {
        assert!(!variables.contains(name), "{name}");
    }
}

#[test]
fn terminal_con_git_anterior_no_abre_un_agente_hasta_que_alcanza() {
    let (setup, root) = taller(Some(FORMAT));
    old_git(&setup);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "hola", Some("api"));
    expect(&mut harness, AGENT);
    for text in [
        "Las reglas de este workspace lo necesitan. Tampoco se pueden correr scripts.",
        "Tienes la versión 2.43 y hace falta la 2.54",
        "Puedes actualizar desde una terminal. Ahí las reglas no rigen.",
    ] {
        assert!(has(&harness, text), "{text}: {:#?}", on_screen(&harness));
    }
    let (system, other) = if cfg!(target_os = "macos") {
        ("brew install git", "Depende de tu distribución.")
    } else {
        ("Depende de tu distribución.", "brew install git")
    };
    assert!(has(&harness, system) && !has(&harness, other));

    // Sigue sin alcanzar.
    check_old_git_again(&setup, &mut harness);
    assert!(has(&harness, AGENT));
    assert!(!setup.computer.path("opened").exists());

    new_git(&setup);
    click(&mut harness, "Volver a revisar");
    let arguments = setup.arguments(&mut harness, "api", 1);
    assert!(arguments.contains(&"hola".to_owned()), "{arguments:?}");
    gone(&mut harness, AGENT);
}

#[test]
fn terminal_con_git_anterior_se_abre_despues_del_aviso() {
    let (setup, root) = taller(Some(FORMAT));
    old_git(&setup);
    let mut harness = setup.open(&root);
    let title = "Actualiza Git para correr el script";
    click(&mut harness, "Pull");
    expect(&mut harness, title);
    harness.key_press(Key::Escape);
    gone(&mut harness, title);
    assert!(!has(&harness, "repos.sh pull. todo el workspace"));

    let title = "Actualiza Git para usar las reglas";
    click(&mut harness, SHELL_BUTTON);
    expect(&mut harness, title);
    assert!(!has(&harness, SHELL_ROW));
    harness.run_steps(3);
    // El teclado parte en «Abrir una terminal».
    harness.key_press(Key::Enter);
    expect(&mut harness, SHELL_ROW);
    gone(&mut harness, title);
}

#[test]
fn terminal_y_script_pedidos_seguidos_se_abren_los_dos() {
    let (setup, root) = taller(Some(FORMAT));
    fs::write(root.join("repos.sh"), "echo fin > listo\n").unwrap();
    // Los dos se piden antes de saber la versión.
    let slow = format!("sleep 1; exec '{}' \"$@\"", real_git().display());
    setup.computer.program("git", &slow);
    let mut harness = setup.open(&root);
    click(&mut harness, "Pull");
    click(&mut harness, SHELL_BUTTON);
    expect(&mut harness, SHELL_ROW);
    wait_for_file(&mut harness, &root.join("listo"));
}

#[test]
fn terminal_con_git_anterior_y_sin_reglas_todo_sigue_igual() {
    let (setup, root) = taller(None);
    old_git(&setup);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    assert!(!has(&harness, AGENT));
}

#[test]
fn terminal_con_una_version_ilegible_o_reglas_rotas_tambien_avisa() {
    let (setup, root) = taller(Some("{,"));
    setup.computer.program("git", "exit 1");
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "", None);
    expect(&mut harness, AGENT);
    let said = "No se pudo leer tu versión y hace falta la 2.54";
    assert!(has(&harness, said), "{:#?}", on_screen(&harness));
    click(&mut harness, "Cerrar");
    gone(&mut harness, AGENT);
}

#[test]
fn terminal_con_git_anterior_no_reinicia_un_agente() {
    let (setup, root) = taller(Some(FORMAT));
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "hola", None);
    setup.arguments(&mut harness, "ws", 1);
    old_git(&setup);
    click(&mut harness, "Reiniciar");
    harness.run_steps(3);
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    expect(&mut harness, AGENT);
}

#[test]
fn terminal_del_asistente_tambien_espera_un_git_que_alcance() {
    let (setup, root) = taller(Some(FORMAT));
    old_git(&setup);
    let mut harness = setup.open(&root);
    click(&mut harness, "Configurar");
    click(&mut harness, "Skills");
    click(&mut harness, "Crear con Claude");
    let field = "¿Qué quieres enseñarle a Claude?";
    let role = Role::MultilineTextInput;
    expect(&mut harness, field);
    harness.get_by_role_and_label(role, field).focus();
    harness.run_steps(2);
    let input = harness.get_by_role_and_label(role, field);
    input.type_text("una skill");
    harness.run_steps(2);
    click(&mut harness, "Conversar con Claude");
    expect(&mut harness, AGENT);
    assert!(!setup.computer.path("opened").exists());

    new_git(&setup);
    click(&mut harness, "Volver a revisar");
    let variables = wait_for_file(&mut harness, &setup.computer.path("env-ws"));
    assert!(variables.contains(guard::ROOT_VAR), "{variables}");
}

#[test]
fn terminal_anota_las_reglas_y_el_idioma_al_abrir() {
    let (setup, root) = taller(None);
    let mut harness = setup.open(&root);
    harness.run_steps(3);
    let accepted = accepted(&setup);
    assert_eq!(accepted.language().unwrap().as_deref(), Some("es"));
    // Lo que llega después de abrirlo es un cambio externo.
    fs::create_dir_all(root.join(".repodeck")).unwrap();
    fs::write(root.join(file::PATH), FORMAT).unwrap();
    let state = accepted.read(&root).unwrap().state;
    assert!(matches!(state, State::Pending { .. }), "{state:?}");
}

const MUST_ACCEPT: &str = "hay que aceptar las reglas en RepoDeck";

/// Abierto con el archivo roto, lo primero que se pueda leer no rige por sí solo.
#[test]
fn archivo_roto_al_abrir_por_primera_vez_pide_aceptar_lo_que_llegue() {
    for broken in [&b"{,"[..], b"{\n  \"types\": [\"\xff\"]\n}"] {
        let ws = Guarded::new(None);
        fs::create_dir_all(ws.root.join(".repodeck")).unwrap();
        fs::write(ws.root.join(file::PATH), broken).unwrap();
        ws.accepted().open(&ws.root).unwrap();
        ws.stage(&ws.api, &["a"]);

        ws.write_rules("{}");
        for _ in 0..2 {
            let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
            assert!(said.contains(MUST_ACCEPT), "{said}");
            ws.accepted().open(&ws.root).unwrap();
        }
        // Borrarlo tampoco apaga nada.
        fs::remove_file(ws.root.join(file::PATH)).unwrap();
        ws.accepted().open(&ws.root).unwrap();
        let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
        assert!(said.contains(MUST_ACCEPT), "{said}");

        ws.write_rules("{}");
        let shown = ws.accepted().open(&ws.root).unwrap();
        // No hay adónde volver.
        ws.accepted().reject(&ws.root, &shown).unwrap();
        assert!(ws.root.join(file::PATH).exists());
        ws.accepted().accept(&ws.root, &shown).unwrap();
        ws.ok(&ws.api, &["commit", "-qm", "lo que sea"]);
    }
}

#[test]
fn archivo_que_no_es_utf8_no_apaga_las_aceptadas() {
    let shared = Shared::new(Some(TWENTY));
    shared.open();
    fs::write(
        shared.root.join(file::PATH),
        b"{\n  \"types\": [\"\xff\"]\n}",
    )
    .unwrap();
    let broken = State::Broken {
        accepted: rules(TWENTY),
        line: 2,
    };
    assert_eq!(shared.open(), broken);
}

#[test]
fn archivo_roto_al_abrir_se_acepta_desde_la_pantalla_sin_poder_rechazar() {
    let (setup, root) = taller(Some("{,"));
    let mut harness = setup.open(&root);
    harness.run_steps(3);
    fs::write(root.join(file::PATH), FORMAT).unwrap();
    click(&mut harness, "Configurar");
    click(&mut harness, "Reglas");
    expect(&mut harness, "Las reglas cambiaron fuera de Configurar");
    assert!(
        has(&harness, "Las reglas cambiaron. Revisar"),
        "{:#?}",
        on_screen(&harness)
    );
    assert!(!has(&harness, "Rechazar"));
    click(&mut harness, "Aceptar el cambio");
    gone(&mut harness, "Las reglas cambiaron fuera de Configurar");
    let state = accepted(&setup).read(&root).unwrap().state;
    assert_eq!(state, State::InForce(rules(FORMAT)));
}

#[test]
fn commit_con_un_mensaje_que_parte_con_numeral() {
    let ws = Guarded::new(Some(r#"{"signature": "remove"}"#));
    ws.stage(&ws.api, &["a"]);
    ws.ok(&ws.api, &["commit", "-qm", "#12 cambia el total"]);
    assert_eq!(last_message(&ws.api), "#12 cambia el total");

    let ws = Guarded::new(Some(RULES));
    ws.stage(&ws.api, &["a"]);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "#12 cambia el total"]);
    assert!(said.contains("Tu mensaje:  #12 cambia el total"), "{said}");
}

#[test]
fn commit_sin_la_firma_conserva_lo_que_no_la_toca() {
    let ws = Guarded::new(Some(RULES));
    ws.stage(&ws.api, &["a"]);
    let args = ["commit", "-qm", "fix: x", "-m", "#123", "-m", SIGNATURE];
    ws.ok(&ws.api, &args);
    assert_eq!(last_message(&ws.api), "fix: x\n\n#123");
}

/// Antes de cualquier commit de las pruebas. Un número chico Git lo toma por «ahora».
const SINCE: u64 = 1_000_000_000;

/// Lo que no cumple según la fila de un agente, desde siempre.
fn row(ws: &Guarded, rules_text: &str) -> history::Checked {
    let workspace = Workspace::open(&ws.root).unwrap();
    history::review(&workspace, &rules(rules_text), SINCE)
}

#[test]
fn commit_y_subida_de_una_rama_huerfana_no_son_los_primeros() {
    let ws = Guarded::new(Some(RULES));
    plain(&ws.api, &["switch", "-q", "--orphan", "release"]);
    ws.stage(&ws.api, &["a", "b", "c"]);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
    assert!(said.contains("la rama release está protegida"), "{said}");
    assert!(said.contains("lleva 3 archivos"), "{said}");

    plain(&ws.api, &["switch", "-q", "--orphan", "suelta"]);
    unchecked(&ws.api, &["a", "b", "c"], "feat: huérfano");
    let said = ws.rejected(&ws.api, &["push", "origin", "suelta"]);
    assert!(said.contains("feat: huérfano: lleva 3 archivos"), "{said}");
    let found = row(&ws, RULES);
    assert!(
        found.commits.iter().any(|c| c.subject == "feat: huérfano"),
        "{found:?}"
    );
}

#[test]
fn subida_de_un_repo_nuevo_con_varias_ramas_permite_su_primer_commit() {
    let ws = Guarded::new(Some(RULES));
    fs::remove_dir_all(&ws.api).unwrap();
    empty(&ws.api, &ws.dir.path().join("nuevo.git"));
    // Antes de su primer commit no hay ramas: se permite en main y con varios archivos.
    ws.stage(&ws.api, &["a", "b", "c"]);
    ws.ok(&ws.api, &["commit", "-qm", "feat: inicial"]);
    plain(&ws.api, &["branch", "release"]);
    plain(&ws.api, &["switch", "-q", "-c", "trabajo"]);
    ws.ok(
        &ws.api,
        &["push", "-q", "origin", "main", "release", "trabajo"],
    );
    assert_eq!(row(&ws, RULES).commits, []);
}

#[test]
fn subida_de_notas_de_git_pasa() {
    let ws = Guarded::new(Some(RULES));
    plain(&ws.api, &["notes", "add", "-m", "una nota"]);
    ws.ok(&ws.api, &["push", "-q", "origin", "refs/notes/commits"]);
}

#[test]
fn subida_y_fila_leen_los_commits_sin_reemplazos() {
    let ws = Guarded::new(Some(RULES));
    unchecked(&ws.api, &["a"], "sin forma");
    let bad = head(&ws.api);
    let tree = format!("{bad}^{{tree}}");
    let parent = format!("{bad}^");
    let args = ["commit-tree", &tree, "-p", &parent, "-m", "feat: x"];
    let good = text(&ws.api, &args);
    plain(&ws.api, &["replace", &bad, &good]);
    let said = ws.rejected(&ws.api, &["push", "origin", "trabajo"]);
    assert!(said.contains("sin forma"), "{said}");
    let found = row(&ws, RULES);
    assert!(
        found.commits.iter().any(|c| c.subject == "sin forma"),
        "{found:?}"
    );
}

#[test]
fn commit_de_un_repo_que_es_submodulo_del_workspace_usa_sus_reglas() {
    let text = r#"{"types": ["feat"], "repos": {"api": {"types": ["fix"]}}}"#;
    let ws = Guarded::new(Some(text));
    plain(&ws.root, &["init", "-q", "-b", "main"]);
    fs::remove_dir_all(&ws.api).unwrap();
    let remote = ws.root.parent().unwrap().join("api.git");
    let url = remote.to_str().unwrap();
    let allow = "protocol.file.allow=always";
    plain(
        &ws.root,
        &["-c", allow, "submodule", "add", "-q", url, "api"],
    );
    ws.stage(&ws.api, &["a"]);
    ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
    ws.ok(&ws.api, &["commit", "-qm", "fix: x"]);

    unchecked(&ws.api, &["b"], "feat: de api");
    let found = row(&ws, text);
    let commit = found.commits.iter().find(|c| c.subject == "feat: de api");
    let member = commit.and_then(|c| c.member.as_deref());
    assert_eq!(member, Some("api"), "{found:?}");
}

#[test]
fn commit_sin_el_programa_ni_el_archivo_se_rechaza_si_habia_reglas_aceptadas() {
    let ws = Guarded::new(Some(RULES));
    ws.accepted().open(&ws.root).unwrap();
    fs::remove_file(&ws.program).unwrap();
    fs::remove_file(ws.root.join(file::PATH)).unwrap();
    ws.stage(&ws.api, &["a"]);
    let said = ws.rejected(&ws.api, &["commit", "-qm", "feat: x"]);
    assert!(said.contains("Vuelve a abrir la terminal"), "{said}");
    ws.rejected(&ws.api, &["push", "origin", "main:otra"]);
    ws.accepted().erase().unwrap();
    ws.ok(&ws.api, &["commit", "-qm", "lo que sea"]);
}

/// Deshace lo que la fila ofrece, después de `between`, y responde por qué no se pudo.
fn undo_after(ws: &Guarded, between: impl FnOnce()) -> Vec<(String, Stopped)> {
    let accepted = ws.accepted();
    accepted.open(&ws.root).unwrap();
    let cuts = undo_commits::review(&accepted, &ws.root, SINCE).cuts;
    assert_eq!(cuts.len(), 1);
    between();
    undo_commits::undo(&accepted, &ws.root, SINCE, &cuts)
}

/// Un commit que no cumple en `trabajo`, encima de uno que sí y ya está subido.
fn one_to_undo(ws: &Guarded) -> String {
    unchecked(&ws.api, &["f"], "chore: base");
    plain(&ws.api, &["push", "-q", "origin", "trabajo"]);
    fs::write(ws.api.join("f"), "del commit").unwrap();
    unchecked(&ws.api, &[], "sin forma");
    head(&ws.api)
}

#[test]
fn deshacer_no_toca_un_repo_con_conflictos_sin_resolver() {
    let ws = Guarded::new(Some(RULES));
    unchecked(&ws.api, &["g"], "chore: otro");
    let tip = one_to_undo(&ws);
    let stopped = undo_after(&ws, || {
        fs::write(ws.api.join("f"), "guardado").unwrap();
        plain(&ws.api, &["stash"]);
        fs::write(ws.api.join("f"), "nuevo").unwrap();
        plain(&ws.api, &["add", "f"]);
        let popped = plain_command(&ws.api, &["stash", "pop"]).output().unwrap();
        assert!(!popped.status.success());
    });
    // Sin `add`, el conflicto queda solo en el índice.
    assert_eq!(stopped, [("api".to_owned(), Stopped::Unfinished)]);
    assert_eq!(head(&ws.api), tip);
}

#[test]
fn deshacer_no_toca_un_cherry_pick_sin_terminar_en_un_repo_reftable() {
    let ws = Guarded::new(Some(RULES));
    plain(&ws.api, &["refs", "migrate", "--ref-format=reftable"]);
    let tip = one_to_undo(&ws);
    let stopped = undo_after(&ws, || {
        plain(&ws.api, &["switch", "-q", "-c", "lado", "HEAD~1"]);
        fs::write(ws.api.join("f"), "del lado").unwrap();
        plain(&ws.api, &["commit", "-qam", "chore: lado"]);
        plain(&ws.api, &["switch", "-q", "trabajo"]);
        let picked = plain_command(&ws.api, &["cherry-pick", "lado"]).output();
        assert!(!picked.unwrap().status.success());
        fs::write(ws.api.join("f"), "resuelto").unwrap();
        plain(&ws.api, &["add", "f"]);
    });
    assert_eq!(stopped, [("api".to_owned(), Stopped::Unfinished)]);
    assert_eq!(head(&ws.api), tip);
}

#[test]
fn deshacer_no_se_ofrece_si_el_clon_no_trae_la_rama() {
    let ws = Guarded::new(Some(RULES));
    let remote = ws.root.parent().unwrap().join("api.git");
    fs::remove_dir_all(&ws.api).unwrap();
    let (url, to) = (remote.to_str().unwrap(), ws.api.to_str().unwrap());
    plain(
        &ws.root,
        &["clone", "-q", "--single-branch", "-b", "main", url, to],
    );
    plain(&ws.api, &["switch", "-q", "-c", "trabajo"]);
    unchecked(&ws.api, &["a"], "sin forma");
    // Pudo subirse sin que la copia lo anote.
    plain(&ws.api, &["push", "-q", "origin", "trabajo"]);
    let found = row(&ws, RULES);
    assert_eq!(found.cuts, []);
    assert_eq!(found.commits[0].fate, Fate::Unknown);

    // Sin remotos no hay adónde haberlo subido.
    plain(&ws.api, &["remote", "remove", "origin"]);
    assert_eq!(row(&ws, RULES).commits[0].fate, Fate::Undoable);
}

#[test]
fn terminal_avisa_al_activar_las_reglas_con_un_git_anterior() {
    let title = "Actualiza Git para usar las reglas";
    let (setup, root) = taller(None);
    old_git(&setup);
    let mut harness = setup.open(&root);
    click(&mut harness, "Configurar");
    click(&mut harness, "Reglas");
    click(&mut harness, "Activar reglas");
    expect(&mut harness, title);
    assert!(has(&harness, "Las reglas de este workspace lo necesitan."));
    check_old_git_again(&setup, &mut harness);
    assert!(has(&harness, title));
    new_git(&setup);
    click(&mut harness, "Volver a revisar");
    gone(&mut harness, title);
}

#[test]
fn terminal_avisa_al_aceptar_las_primeras_reglas_con_un_git_anterior() {
    let (setup, root) = taller(None);
    old_git(&setup);
    let mut harness = setup.open(&root);
    harness.run_steps(3);
    fs::create_dir_all(root.join(".repodeck")).unwrap();
    fs::write(root.join(file::PATH), FORMAT).unwrap();
    click(&mut harness, "Configurar");
    click(&mut harness, "Reglas");
    click(&mut harness, "Aceptar el cambio");
    expect(&mut harness, "Actualiza Git para usar las reglas");
}

/// Cuántas veces se mide cada commit.
const ROUNDS: usize = 20;
/// Lo que las reglas pueden sumar a un commit.
const ADDED_AT_MOST: Duration = Duration::from_millis(300);

/// Lo que tarda, y tiene que salir bien.
fn timed(mut command: Command) -> Duration {
    let start = Instant::now();
    let output = command.output().unwrap();
    let took = start.elapsed();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    took
}

/// Deja 20 archivos cambiados y preparados.
fn change_twenty(repo: &Path, round: usize) {
    for n in 0..20 {
        fs::write(repo.join(format!("archivo-{n}")), format!("{round}")).unwrap();
    }
    plain(repo, &["add", "."]);
}

#[test]
#[ignore = "mide tiempos: cargo test --release --test reglas tiempo -- --ignored --nocapture"]
fn tiempo_que_suman_las_reglas_a_un_commit() {
    let ws = Guarded::new(None);
    ws.activate_proposal();
    let message = format!("feat: algo\n\n{SIGNATURE}");
    let args = ["commit", "-qm", &message];
    let (mut alone, mut guarded) = (Vec::new(), Vec::new());
    for round in 0..ROUNDS {
        change_twenty(&ws.api, round * 2);
        alone.push(timed(plain_command(&ws.api, &args)));
        change_twenty(&ws.api, round * 2 + 1);
        guarded.push(timed(ws.command(&ws.api, &args)));
        // Las reglas corrieron: quitaron la firma.
        assert_eq!(last_message(&ws.api), "feat: algo");
    }
    let (alone, alone_p95) = median_and_p95(alone);
    let (guarded, guarded_p95) = median_and_p95(guarded);
    let added = guarded.saturating_sub(alone);
    println!("commit de 20 archivos, {ROUNDS} veces cada uno");
    println!("  Git solo:     mediana {alone:?}, p95 {alone_p95:?}");
    println!("  con RepoDeck: mediana {guarded:?}, p95 {guarded_p95:?}");
    println!("  diferencia de medianas: {added:?}");

    // La subida, solo para saber cuánto es: `api` y `web` suben lo mismo, 50 commits.
    let push = ["push", "-q", "origin", "trabajo"];
    let web = ws.root.join("web");
    for repo in [&ws.api, &web] {
        plain(repo, &push);
        for n in 0..50 {
            ws.stage(repo, &[&format!("subida-{n}")]);
            plain(repo, &["commit", "-qm", "feat: algo"]);
        }
    }
    let alone = timed(plain_command(&web, &push));
    let guarded = timed(ws.command(&ws.api, &push));
    println!("subida de 50 commits: Git solo {alone:?}, con RepoDeck {guarded:?}");

    assert!(added < ADDED_AT_MOST, "las reglas suman {added:?}");
}

/// Un agente que corre un comando de Git como el de verdad: con las variables de su terminal, sin
/// las que quite el filtro de la persona, y con las que le definen para los comandos, como se hace
/// con Codex. Lo que Git dijo queda en `dicho`.
const RUNNER: &str = r#"#!/usr/bin/env python3
import json, os, re, subprocess, sys
env = dict(os.environ)
if os.path.exists("ROOT/filtra"):
    env = {k: v for k, v in env.items() if not re.search("KEY|SECRET|TOKEN", k)}
for argument in sys.argv[1:]:
    name, _, value = argument.partition("=")
    if name.startswith("shell_environment_policy.set."):
        env[name.rsplit(".", 1)[1]] = json.loads(value)
said = subprocess.run(json.load(open("ROOT/comando")), env=env, capture_output=True, text=True)
with open("ROOT/dicho.tmp", "w") as out:
    out.write(f"{said.returncode}\n{said.stderr}")
os.rename("ROOT/dicho.tmp", "ROOT/dicho")
"#;

/// Deja en `bin` el agente de mentira con el nombre de su programa, y el shell que lo encuentra.
fn agent_in(bin: &Path, program: &str) {
    let shell = "#!/bin/sh\nPATH=ROOT:$PATH; export PATH; shift 2; exec /bin/sh \"$@\"\n";
    for (name, text) in [(program, RUNNER), ("bash", shell)] {
        let path = bin.join(name);
        fs::write(&path, text.replace("ROOT", &bin.display().to_string())).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Le pide a `provider` que corra Git en `api`. Entrega si salió bien, y lo que Git dijo.
fn agent_runs(
    ws: &Guarded,
    bin: &Path,
    provider: Provider,
    filters: bool,
    args: &[&str],
) -> (bool, String) {
    let command: Vec<_> = ["git"].iter().chain(args).collect();
    fs::write(
        bin.join("comando"),
        serde_json::to_string(&command).unwrap(),
    )
    .unwrap();
    let _ = fs::remove_file(bin.join("dicho"));
    let _ = fs::remove_file(bin.join("filtra"));
    if filters {
        fs::write(bin.join("filtra"), "").unwrap();
    }
    let shell = bin.join("bash").display().to_string();
    let tools = Tools::new(shell, Duration::from_secs(20));
    let place = Place {
        root: ws.root.clone(),
        cwd: ws.api.clone(),
    };
    let mut session = Session::open(
        &Context::default(),
        &tools,
        &Guard::new(&ws.program, &ws.data, None),
        provider,
        place,
        Options::default(),
        Start::New("hazlo".into()),
    )
    .unwrap();
    let ready = wait(|| {
        session.poll(&Context::default());
        bin.join("dicho").exists()
    });
    assert!(ready, "{}", session.terminal.text());
    let said = fs::read_to_string(bin.join("dicho")).unwrap();
    let (code, said) = said.split_once('\n').unwrap();
    (code == "0", said.to_owned())
}

/// Un commit sin forma se rechaza con su motivo, y de uno bueno se quita la firma del agente y se
/// conserva la coautoría de una persona.
fn rules_apply(ws: &Guarded, bin: &Path, provider: Provider, filters: bool, signature: &str) {
    let runs = |args: &[&str]| agent_runs(ws, bin, provider, filters, args);
    let (ok, said) = runs(&["status"]);
    assert!(ok, "{filters}: {said}");

    let name = format!("archivo-{filters}");
    ws.stage(&ws.api, &[&name]);
    let (ok, said) = runs(&["commit", "-qm", "sin forma"]);
    assert!(!ok && said.contains("RepoDeck"), "{filters}: {said}");

    let person = "Co-authored-by: Ana <ana@example.com>";
    let signed = format!("feat: algo\n\n{person}\n{signature}");
    let (ok, said) = runs(&["commit", "-qm", &signed]);
    assert!(ok, "{filters}: {said}");
    assert_eq!(last_message(&ws.api), format!("feat: algo\n\n{person}"));
}

#[test]
fn agentes_las_reglas_rigen_en_codex_aunque_la_persona_filtre_variables() {
    let ws = Guarded::new(Some(RULES));
    let bin = tempfile::tempdir().unwrap();
    agent_in(bin.path(), "codex");
    for filters in [false, true] {
        let signature = "Co-authored-by: Codex <noreply@openai.com>";
        rules_apply(&ws, bin.path(), Provider::Codex, filters, signature);
    }
}

#[test]
fn agentes_las_reglas_rigen_en_antigravity() {
    let ws = Guarded::new(Some(RULES));
    let bin = tempfile::tempdir().unwrap();
    agent_in(bin.path(), "agy");
    let signature = "Co-authored-by: Antigravity <noreply@google.com>";
    rules_apply(&ws, bin.path(), Provider::Antigravity, false, signature);
}
