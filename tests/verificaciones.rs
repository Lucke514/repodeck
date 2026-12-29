//! Las verificaciones de cada repo, con repos y procesos de verdad.

mod comun;
#[path = "verificaciones/configurar.rs"]
mod configurar;
#[path = "verificaciones/resultados.rs"]
mod resultados;
#[path = "verificaciones/tiempo.rs"]
mod tiempo;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use comun::agentes::{install, saved};
use comun::github::{Computer, git_settings};
use comun::inicio::saved_with;
use comun::reglas::real_git;
use comun::taller::Setup;
use comun::{
    app_with, claude_row, click, expect, git, has, on_screen, origin, reach, start_agent, wait,
};
use eframe::egui::{self, Context};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::App;
use repodeck::core::checks::{self, Check, Checks, Mistake};
use repodeck::core::profile::Profile;
use repodeck::core::provider::Provider;
use repodeck::core::rules::file as rules;
use repodeck::features::verification::{Summary, Verification};
use repodeck::services::accepted_checks::{AcceptedChecks, State, Unknown};
use repodeck::services::accepted_rules::AcceptedRules;
use repodeck::services::check_run::{self, CheckRun, End};
use repodeck::services::fingerprint;
use repodeck::services::guard;

fn check(name: &str, command: &str) -> Check {
    Check {
        name: name.to_owned(),
        command: command.to_owned(),
    }
}

fn repos(all: &[(&str, &[Check])]) -> Checks {
    let repos = all
        .iter()
        .map(|(repo, list)| ((*repo).to_owned(), list.to_vec()));
    Checks {
        repos: repos.collect(),
    }
}

const FILE: &str = r#"{
  // Lo que comprueba el equipo.
  "repos": {
    "api": [
      // Primero lo rápido.
      { "name": "Formato", "command": "npm run lint" }, // sin arreglar
      { "name": "Pruebas", "command": "npm test" },
    ],
    "fuera-de-este-workspace": [{ "name": "Todo", "command": "make" }]
  }
}
"#;

#[test]
fn archivo_se_lee_en_su_orden_y_se_guarda_igual() {
    let checks = checks::parse(FILE).unwrap();
    let api = [
        check("Formato", "npm run lint"),
        check("Pruebas", "npm test"),
    ];
    assert_eq!(checks.repos["api"], api);
    assert_eq!(checks::edited(Some(FILE), &checks).unwrap(), FILE);
    let new = checks::edited(None, &checks).unwrap();
    assert_eq!(checks::parse(&new), Ok(checks));
    assert_eq!(checks::parse("{}"), Ok(Checks::default()));
    assert_eq!(
        checks::parse(r#"{"repos": {"api": []}}"#),
        Ok(Checks::default())
    );
}

#[test]
fn archivo_al_guardar_conserva_comentarios_y_repos_ausentes() {
    let mut checks = checks::parse(FILE).unwrap();
    let api = checks.repos.get_mut("api").unwrap();
    api[1].command = "npm test -- --ci".into();
    api.push(check("Tipos", "tsc"));
    checks
        .repos
        .insert("web".into(), vec![check("Pruebas", "vitest")]);
    let text = checks::edited(Some(FILE), &checks).unwrap();
    assert_eq!(checks::parse(&text), Ok(checks));
    for kept in [
        "// Lo que comprueba el equipo.",
        "// Primero lo rápido.",
        "// sin arreglar",
        r#""fuera-de-este-workspace": [{ "name": "Todo", "command": "make" }]"#,
    ] {
        assert!(text.contains(kept), "{text}");
    }
}

#[test]
fn archivo_al_ordenar_renombrar_y_quitar_queda_como_se_pidio() {
    let [a, b, c] = [check("A", "a"), check("B", "b"), check("C", "c")];
    let start = checks::edited(None, &repos(&[("api", &[a.clone(), b.clone(), c.clone()])]));
    let start = start.unwrap();
    for list in [
        vec![c.clone(), a.clone(), b.clone()],
        vec![b.clone(), c.clone(), a.clone()],
        vec![a.clone(), c.clone()],
        vec![c.clone()],
        vec![a.clone(), check("B2", "b"), c.clone()],
        vec![check("Z", "z"), a, b, c],
        vec![check("X", "x"), check("Y", "y")],
        vec![],
    ] {
        let wanted = repos(&[("api", &list)]);
        let text = checks::edited(Some(&start), &wanted).unwrap();
        let read = checks::parse(&text).unwrap();
        let found = read.repos.get("api").cloned().unwrap_or_default();
        assert_eq!(found, list, "{text}");
    }
    // La que solo cambia de nombre se queda donde estaba, con su comentario.
    let mut renamed = checks::parse(FILE).unwrap();
    renamed.repos.get_mut("api").unwrap()[0].name = "Estilo".into();
    let text = checks::edited(Some(FILE), &renamed).unwrap();
    assert_eq!(checks::parse(&text), Ok(renamed));
    assert!(
        text.contains(r#"{ "name": "Estilo", "command": "npm run lint" }, // sin arreglar"#),
        "{text}"
    );
}

#[test]
fn archivo_mal_escrito_dice_su_linea_y_no_se_pisa() {
    let cases = [
        ("", 1),
        ("[]", 1),
        ("{\n  \"checks\": {}\n}", 2),
        ("{\"repos\": {\n  \"api\": {}}}", 2),
        ("{\"repos\": {\"api\": [\n  \"npm test\"]}}", 2),
        ("{\"repos\": {\"api\": [\n  {\"name\": \"A\"}]}}", 2),
        ("{\"repos\": {\"api\": [\n  {\"command\": \"a\"}]}}", 2),
        (
            "{\"repos\": {\"api\": [{\"name\": \"A\", \"command\": \"a\",\n  \"cwd\": \"x\"}]}}",
            2,
        ),
        (
            "{\"repos\": {\"api\": [{\"name\": \" \",\n  \"command\": \"a\"}]}}",
            1,
        ),
        (
            "{\"repos\": {\"api\": [{\"name\": \"A\",\n  \"command\": \"\"}]}}",
            2,
        ),
        (
            "{\"repos\": {\"api\": [{\"name\": \"A\",\n  \"command\": 1}]}}",
            2,
        ),
        (
            "{\"repos\": {\"api\": [\n  {\"name\": \"A\", \"command\": \"a\"},\n  {\"name\": \"A\", \"command\": \"b\"}]}}",
            3,
        ),
    ];
    for (text, line) in cases {
        assert_eq!(checks::parse(text), Err(Mistake { line }), "{text}");
        let saved = checks::edited(Some(text), &Checks::default());
        assert_eq!(saved, Err(Mistake { line }), "{text}");
    }
    let bytes = b"{\n\xff}".to_vec();
    assert_eq!(checks::decode(bytes).1, Err(Mistake { line: 2 }));
    // Lo que no se podría volver a leer, no se escribe.
    let repeated = repos(&[("api", &[check("A", "a"), check("A", "b")])]);
    assert!(checks::edited(None, &repeated).is_err());
}

const LIMIT: Duration = Duration::from_secs(60);

/// Una carpeta para la prueba, sin la configuración de Git de quien la corre.
fn temp() -> tempfile::TempDir {
    git_settings(true);
    tempfile::tempdir().unwrap()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Un repo con un commit, con su propio nombre para firmar.
fn repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    origin(&repo);
    identify(&repo);
    repo
}

fn identify(repo: &Path) {
    git(repo, &["config", "user.name", "t"]);
    git(repo, &["config", "user.email", "t@example.com"]);
}

fn huella(repo: &Path) -> String {
    read(repo, LIMIT).unwrap()
}

/// La huella, con una terminal que no tiene nada de más.
fn read(repo: &Path, limit: Duration) -> Option<String> {
    fingerprint::read(repo, limit, &comun::github::nobody().tools())
}

/// Cada archivo y enlace bajo `dir`, con lo que tiene.
fn contents_of(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(contents_of(&path));
        } else {
            found.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
    found
}

#[test]
fn huella_es_igual_antes_y_despues_del_commit_y_no_toca_el_repo() {
    let dir = temp();
    let repo = repo(dir.path());
    let start = huella(&repo);
    write(&repo.join("nuevo.txt"), "a\n");
    write(&repo.join("README.md"), "otro\n");
    let before = contents_of(&repo.join(".git"));
    let changed = huella(&repo);
    assert_ne!(changed, start);
    assert_eq!(contents_of(&repo.join(".git")), before);

    git(&repo, &["add", "nuevo.txt"]);
    assert_eq!(huella(&repo), changed, "preparado a medias");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "cambio"]);
    assert_eq!(huella(&repo), changed);
}

#[test]
fn huella_cambia_con_un_archivo_editado_nuevo_o_borrado_y_no_con_uno_ignorado() {
    let dir = temp();
    let repo = repo(dir.path());
    write(&repo.join(".gitignore"), "ignorado\n");
    let mut seen = vec![huella(&repo)];
    let mut changes = |what: &str| {
        let now = huella(&repo);
        assert!(!seen.contains(&now), "{what}");
        seen.push(now);
    };
    write(&repo.join("README.md"), "editado\n");
    changes("editado");
    write(&repo.join("sub carpeta/ñ *.txt"), "nuevo\n");
    changes("nuevo");
    fs::remove_file(repo.join("README.md")).unwrap();
    changes("borrado");

    let before = huella(&repo);
    write(&repo.join("ignorado"), "x\n");
    assert_eq!(huella(&repo), before);
}

/// Git vuelve a leer un archivo tan nuevo como el índice: la copia tiene que conservar su fecha.
#[test]
fn huella_ve_un_cambio_en_el_mismo_instante_en_que_se_escribio_el_indice() {
    let dir = temp();
    let repo = repo(dir.path());
    git(&repo, &["config", "core.trustctime", "false"]);
    let file = repo.join("a");
    let instant = SystemTime::now() - Duration::from_secs(100);
    let set = |path: &Path| {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(instant).unwrap();
    };
    write(&file, "uno\n");
    set(&file);
    git(&repo, &["add", "a"]);
    set(&repo.join(".git/index"));
    let before = huella(&repo);
    // En el mismo archivo, del mismo largo y con la misma fecha.
    write(&file, "dos\n");
    set(&file);
    assert_ne!(huella(&repo), before);
}

#[test]
fn huella_de_un_repo_sin_commits_un_worktree_y_un_submodulo() {
    let dir = temp();
    let empty = dir.path().join("vacio");
    fs::create_dir(&empty).unwrap();
    git(&empty, &["init", "-q", "-b", "main"]);
    identify(&empty);
    let nothing = huella(&empty);
    write(&empty.join("a"), "1\n");
    let one = huella(&empty);
    assert_ne!(one, nothing);
    assert!(!empty.join(".git/index").exists());
    git(&empty, &["add", "-A"]);
    git(&empty, &["commit", "-qm", "a"]);
    assert_eq!(huella(&empty), one);

    let repo = repo(dir.path());
    let worktree = dir.path().join("con:dos puntos");
    let path = worktree.to_str().unwrap();
    git(&repo, &["worktree", "add", "-q", "-b", "otra", path]);
    assert_eq!(huella(&worktree), huella(&repo));
    write(&worktree.join("b"), "2\n");
    assert_ne!(huella(&worktree), huella(&repo));

    let source = empty.to_str().unwrap();
    let allow = "protocol.file.allow=always";
    git(
        &repo,
        &["-c", allow, "submodule", "add", "-q", source, "lib"],
    );
    git(&repo, &["commit", "-qm", "submódulo"]);
    let outer = huella(&repo);
    let sub = repo.join("lib");
    let inner = huella(&sub);
    write(&sub.join("c"), "3\n");
    assert_ne!(huella(&sub), inner);
    assert_ne!(huella(&repo), outer);
    fs::remove_file(sub.join("c")).unwrap();
    assert_eq!(huella(&repo), outer);

    // Sin clonar, cuenta por el commit que tiene anotado.
    let clone = dir.path().join("clon");
    git(
        dir.path(),
        &[
            "clone",
            "-q",
            repo.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    let bare = huella(&clone);
    let other = "160000,0123456789012345678901234567890123456789,lib";
    git(&clone, &["update-index", "--cacheinfo", other]);
    assert_ne!(huella(&clone), bare);
}

#[test]
fn huella_usa_los_objetos_que_el_repo_toma_de_otro() {
    let dir = temp();
    let source = repo(dir.path());
    let shared = dir.path().join("compartido");
    let (from, to) = (source.to_str().unwrap(), shared.to_str().unwrap());
    git(dir.path(), &["clone", "-q", "--shared", from, to]);
    assert!(shared.join(".git/objects/info/alternates").is_file());
    assert_eq!(huella(&shared), huella(&source));
}

#[test]
fn huella_suma_la_de_cada_repo_que_hay_dentro() {
    let dir = temp();
    let repo = repo(dir.path());
    let alone = huella(&repo);
    // Uno sin commits y otro dentro de él.
    let nested = repo.join("dentro :(x)");
    fs::create_dir(&nested).unwrap();
    git(&nested, &["init", "-q"]);
    let empty = huella(&repo);
    assert_ne!(empty, alone);
    let deeper = nested.join("mas");
    origin(&deeper);
    let mut seen = vec![alone, empty, huella(&repo)];
    assert_eq!(huella(&repo), seen[2], "sin cambios es la misma");
    for folder in [&nested, &deeper] {
        write(&folder.join("nuevo"), "1\n");
        let now = huella(&repo);
        assert!(!seen.contains(&now), "{}", folder.display());
        seen.push(now);
    }

    // Anotarlos o hacer commit en uno no cambia lo que hay.
    let before = huella(&repo);
    identify(&deeper);
    git(&deeper, &["add", "-A"]);
    git(&deeper, &["commit", "-qm", "a"]);
    assert_eq!(huella(&repo), before);
    identify(&nested);
    git(&nested, &["add", "-A"]);
    git(&nested, &["commit", "-qm", "a"]);
    git(&repo, &["add", "-A"]);
    assert_eq!(huella(&repo), before, "anotados");
    git(&repo, &["commit", "-qm", "con repos dentro"]);
    assert_eq!(huella(&repo), before, "con commit");

    // Uno ignorado no cuenta.
    write(&repo.join(".gitignore"), "aparte/\n");
    let before = huella(&repo);
    origin(&repo.join("aparte"));
    assert_eq!(huella(&repo), before);

    // Uno anotado cuenta aunque su carpeta esté ignorada.
    write(&repo.join(".gitignore"), "aparte/\ndentro*/\n");
    let before = huella(&repo);
    write(&nested.join("otro"), "1\n");
    assert_ne!(huella(&repo), before);

    // Si la de uno no se puede saber, tampoco la del que lo contiene.
    write(&deeper.join(".git/config"), "[roto");
    assert_eq!(read(&repo, LIMIT), None);

    assert_eq!(read(dir.path(), LIMIT), None, "no es un repo");
    let folder = repo.join("sin-clonar");
    fs::create_dir(&folder).unwrap();
    assert_eq!(read(&folder, LIMIT), None, "no está clonado");
}

#[test]
fn huella_no_cuenta_un_worktree_del_mismo_repo_que_este_dentro() {
    let dir = temp();
    let repo = repo(dir.path());
    let before = huella(&repo);
    // Los comandos corren en la carpeta principal: lo de otro worktree no lo prueban.
    for (branch, folder) in [("suelto", "suelto"), ("anotado", "anotado")] {
        let path = repo.join(".claude/worktrees").join(folder);
        let path = path.to_str().unwrap();
        git(&repo, &["worktree", "add", "-q", "-b", branch, path]);
    }
    write(&repo.join(".claude/worktrees/suelto/nuevo"), "1\n");
    assert_eq!(huella(&repo), before);
    git(&repo, &["add", ".claude/worktrees/anotado"]);
    write(&repo.join(".claude/worktrees/anotado/nuevo"), "1\n");
    assert_eq!(huella(&repo), before, "anotado");
}

#[test]
fn huella_se_sabe_con_un_archivo_fuera_del_sparse_checkout() {
    let dir = temp();
    let repo = repo(dir.path());
    write(&repo.join("dentro/a"), "a\n");
    write(&repo.join("fuera/b"), "b\n");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "dos carpetas"]);
    git(&repo, &["sparse-checkout", "set", "dentro"]);
    let before = huella(&repo);
    write(&repo.join("fuera/nuevo"), "1\n");
    let changed = huella(&repo);
    assert_ne!(changed, before);
    git(&repo, &["add", "--sparse", "fuera/nuevo"]);
    git(&repo, &["commit", "-qm", "nuevo"]);
    assert_eq!(huella(&repo), changed, "con commit");
}

#[test]
fn huella_se_sabe_con_los_finales_de_linea_que_git_cambiaria() {
    let dir = temp();
    let repo = repo(dir.path());
    git(&repo, &["config", "core.autocrlf", "true"]);
    git(&repo, &["config", "core.safecrlf", "true"]);
    let before = huella(&repo);
    write(&repo.join("unix"), "1\n");
    assert_ne!(huella(&repo), before);
}

#[test]
fn huella_encuentra_el_programa_de_un_filtro_como_la_terminal_de_la_persona() {
    let dir = temp();
    let repo = repo(dir.path());
    // Uno cuya terminal suma al PATH la carpeta del programa.
    let computer = Computer::new();
    let extra = computer.path("extra");
    fs::create_dir(&extra).unwrap();
    computer.program("../extra/filtro-propio", "cat");
    computer.shell(&format!("PATH=$PATH:{}; ", extra.display()));
    git(&repo, &["config", "filter.propio.clean", "filtro-propio"]);
    git(&repo, &["config", "filter.propio.required", "true"]);
    write(&repo.join(".gitattributes"), "*.p filter=propio\n");
    write(&repo.join("a.p"), "1\n");
    assert!(fingerprint::read(&repo, LIMIT, &computer.tools()).is_some());
    assert_eq!(read(&repo, LIMIT), None, "con una terminal que no lo tiene");
}

#[test]
fn huella_no_se_sabe_con_algo_ilegible() {
    let dir = temp();
    let repo = repo(dir.path());
    let (file, folder) = (repo.join("secreto"), repo.join("cerrada"));
    write(&file, "x\n");
    write(&folder.join("a"), "x\n");
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(&file, 0o000);
    // Quien administra el computador lee igual lo que no tiene permisos.
    if fs::read(&file).is_ok() {
        return;
    }
    assert_eq!(read(&repo, LIMIT), None, "un archivo");
    mode(&file, 0o644);
    mode(&folder, 0o000);
    let found = read(&repo, LIMIT);
    mode(&folder, 0o755);
    assert_eq!(found, None, "una carpeta");
}

#[test]
fn huella_no_corre_hooks_ni_vigilantes() {
    let dir = temp();
    let repo = repo(dir.path());
    let trap = dir.path().join("trampa");
    let program = format!("touch '{}'; true", trap.display());
    let hook = repo.join(".git/hooks/post-index-change");
    write(&hook, &format!("#!/bin/sh\n{program}\n"));
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(&repo, &["config", "hook.propio.event", "post-index-change"]);
    git(&repo, &["config", "hook.propio.command", &program]);
    git(
        &repo,
        &["config", "hook.con=igual.event", "post-index-change"],
    );
    git(&repo, &["config", "hook.con=igual.command", &program]);
    git(&repo, &["config", "core.fsmonitor", &program]);
    git(&repo, &["config", "core.splitIndex", "true"]);
    write(&repo.join("a"), "1\n");
    let before = contents_of(&repo.join(".git"));
    huella(&repo);
    assert!(!trap.exists());
    assert_eq!(contents_of(&repo.join(".git")), before);
}

#[test]
fn huella_cortada_por_tiempo_no_deja_la_carpeta_temporal() {
    let dir = temp();
    let repo = repo(dir.path());
    let (seen, gate) = (dir.path().join("carpeta"), dir.path().join("seguir"));
    write(&gate, "");
    // Un filtro que anota dónde se escriben los objetos y no termina mientras exista `seguir`.
    let filter = format!(
        "printf '%s' \"$GIT_OBJECT_DIRECTORY\" > '{}'; while [ -e '{}' ]; do sleep 0.1; done; cat",
        seen.display(),
        gate.display()
    );
    git(&repo, &["config", "filter.lento.clean", &filter]);
    write(&repo.join(".gitattributes"), "*.txt filter=lento\n");
    write(&repo.join("a.txt"), "1\n");
    let found = read(&repo, Duration::from_secs(5));
    fs::remove_file(gate).unwrap();
    assert_eq!(found, None);
    let objects = PathBuf::from(fs::read_to_string(seen).unwrap());
    assert!(!objects.parent().unwrap().exists());
}

#[test]
fn huella_respeta_el_plazo_tambien_al_probar_con_la_terminal() {
    let dir = temp();
    let repo = repo(dir.path());
    // Sin huella con el entorno de la app, se prueba con una terminal que no termina de abrirse.
    origin(&repo.join("dentro"));
    write(&repo.join("dentro/.git/config"), "[roto");
    let computer = Computer::new();
    computer.shell("sleep 15; ");
    let start = std::time::Instant::now();
    assert_eq!(
        fingerprint::read(&repo, Duration::from_secs(2), &computer.tools()),
        None
    );
    let took = start.elapsed();
    assert!(took < Duration::from_secs(5), "{took:?}");
}

#[test]
fn huella_no_sigue_las_variables_de_otro_repo() {
    let dir = temp();
    let other = dir.path().join("otro");
    let git_dir = other.join(".git").display().to_string();
    let vars = [
        ("GIT_DIR", git_dir.clone()),
        ("GIT_WORK_TREE", other.display().to_string()),
        ("GIT_INDEX_FILE", format!("{git_dir}/index")),
        ("GIT_OBJECT_DIRECTORY", format!("{git_dir}/objects")),
    ];
    if rerun_with("huella_no_sigue_las_variables_de_otro_repo", &vars) {
        return;
    }
    // Ya con las variables puestas: apuntan a una carpeta que no existe.
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    let clean = |args: &[&str]| {
        let mut command = Command::new("git");
        for (name, _) in &vars {
            command.env_remove(name);
        }
        let done = command.arg("-C").arg(&repo).args(args).status().unwrap();
        assert!(done.success());
    };
    clean(&["init", "-q"]);
    write(&repo.join("a"), "1\n");
    let found = huella(&repo);
    write(&repo.join("a"), "2\n");
    assert_ne!(huella(&repo), found);
}

/// Si el proceso no tiene estas variables, corre la prueba `name` otra vez en uno que las tenga y
/// devuelve `true`. Así no se cambia el entorno de las demás pruebas.
fn rerun_with(name: &str, vars: &[(&str, String)]) -> bool {
    const MARK: &str = "REPODECK_PRUEBA_HIJA";
    if std::env::var_os(MARK).is_some() {
        return false;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(MARK, "1")
        .envs(vars.iter().map(|(name, value)| (name, value)))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{said}{errors}"
    );
    true
}

/// Un computador con su shell, y la carpeta donde corre el comando.
struct Runner {
    computer: Computer,
    dir: tempfile::TempDir,
}

impl Runner {
    fn new() -> Self {
        Self {
            computer: Computer::new(),
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn start(&self, command: &str, limit: Duration) -> CheckRun {
        let (ctx, tools) = (Context::default(), self.computer.tools());
        CheckRun::start(&ctx, &tools, self.dir.path(), command, limit)
    }

    /// Cómo terminó y lo que escribió.
    fn run(&self, command: &str) -> (End, String) {
        let run = self.start(command, LIMIT);
        let end = end(&run);
        (end, run.log().text)
    }

    /// Los procesos que el comando anotó en el archivo `name` de su carpeta.
    fn pids(&self, name: &str) -> Vec<i32> {
        pids(&self.dir.path().join(name))
    }
}

/// Los dos procesos anotados en `path`.
fn pids(path: &Path) -> Vec<i32> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let pids: Vec<i32> = text
        .split_whitespace()
        .map(|pid| pid.parse().unwrap())
        .collect();
    assert_eq!(pids.len(), 2, "no se anotaron los procesos: {text}");
    pids
}

fn end(run: &CheckRun) -> End {
    assert!(wait(|| run.finished().is_some()), "no terminó");
    run.finished().unwrap().end.clone()
}

fn all_dead(pids: &[i32]) -> bool {
    // SAFETY: la señal 0 no le hace nada al proceso: solo dice si existe.
    wait(|| pids.iter().all(|&pid| unsafe { libc::kill(pid, 0) } != 0))
}

/// Deja un hijo en segundo plano, con la salida abierta, y anota los dos procesos.
const LEAVES_A_CHILD: &str = "sleep 600 & echo $! > pids; echo $$ >> pids; echo listo";

#[test]
fn comando_no_queda_corriendo_si_repodeck_muere_sin_cerrar() {
    const NAME: &str = "comando_no_queda_corriendo_si_repodeck_muere_sin_cerrar";
    const PIDS: &str = "REPODECK_PRUEBA_PIDS";
    // El hijo hace de RepoDeck: parte el comando y espera que lo maten.
    if let Ok(file) = std::env::var(PIDS) {
        let command = format!("sleep 60 & echo $! > '{file}'; echo $$ >> '{file}'; wait");
        let runner = Runner::new();
        let _run = runner.start(&command, LIMIT);
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let dir = temp();
    let file = dir.path().join("pids");
    let mut app = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME])
        .env(PIDS, &file)
        // Muerto así no borra sus carpetas temporales: quedan dentro de esta.
        .env("TMPDIR", dir.path())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(wait(|| lines(&file).len() == 2), "no partió");
    let running = pids(&file);
    // SIGKILL: no alcanza a correr nada suyo.
    app.kill().unwrap();
    app.wait().unwrap();
    assert!(all_dead(&running));
    assert!(all_dead(&[-running[1]]), "queda alguien en el grupo");
}

#[test]
fn comando_al_terminar_no_deja_su_vigilante() {
    let runner = Runner::new();
    let (end, said) = runner.run("echo $$");
    assert_eq!(end, End::Exited(0));
    let group: i32 = said.trim().parse().unwrap();
    assert!(all_dead(&[-group]));
}

#[test]
fn comando_al_soltarlo_no_espera_lo_que_tiene_la_salida_abierta() {
    let runner = Runner::new();
    // Con `set -m`, el hijo queda en otro grupo: no se corta y retiene la salida.
    let run = runner.start(
        "bash -c 'set -m; sleep 5 & echo $! > pid'; echo listo; sleep 600",
        LIMIT,
    );
    assert!(wait(|| run.log().text.contains("listo")));
    let text = fs::read_to_string(runner.dir.path().join("pid")).unwrap();
    let escaped: i32 = text.trim().parse().unwrap();
    let start = std::time::Instant::now();
    drop(run);
    let took = start.elapsed();
    // SAFETY: es el `sleep` que dejó este comando, y todavía no termina.
    unsafe { libc::kill(escaped, libc::SIGKILL) };
    assert!(took < Duration::from_millis(100), "{took:?}");
}

#[test]
fn comando_corre_en_su_carpeta_con_el_path_del_shell() {
    let runner = Runner::new();
    runner
        .computer
        .program("solo-aqui", "pwd; echo mal >&2; echo \"$1\"; exit 3");
    // Lo que escribe el perfil no entra, y puede cambiar de carpeta.
    let started = runner.dir.path().join("abierto-en");
    let greeting = format!(
        "pwd > '{}'; echo buenas; echo aviso >&2; cd /; ",
        started.display()
    );
    runner.computer.shell(&greeting);
    let (end, said) = runner.run("solo-aqui 'a  b'");
    let cwd = runner.dir.path().canonicalize().unwrap();
    assert_eq!(end, End::Exited(3));
    assert_eq!(said, format!("{}\nmal\na  b\n", cwd.display()));
    let opened = fs::read_to_string(started).unwrap();
    assert_eq!(opened, format!("{}\n", cwd.display()));
}

#[test]
fn comando_que_no_existe_o_no_se_puede_ejecutar_es_un_fallo() {
    let runner = Runner::new();
    let (end, said) = runner.run("no-existe-este");
    assert_eq!(end, End::Exited(127));
    assert!(said.contains("no-existe-este"), "{said}");
    write(&runner.dir.path().join("sin-permiso"), "echo\n");
    assert_eq!(runner.run("./sin-permiso").0, End::Exited(126));
    assert_eq!(runner.run("kill -TERM $$").0, End::Signaled(libc::SIGTERM));
}

#[test]
fn comando_que_no_puede_empezar_lo_dice() {
    let runner = Runner::new();
    runner.computer.shell("echo sin-perfil >&2; exit 1; ");
    assert_eq!(runner.run("true").0, End::NotStarted("sin-perfil".into()));
    let (ctx, tools) = (Context::default(), runner.computer.tools());
    let gone = runner.dir.path().join("no-esta");
    let run = CheckRun::start(&ctx, &tools, &gone, "true", LIMIT);
    assert!(matches!(end(&run), End::NotStarted(_)));
}

#[test]
fn comando_no_recibe_entrada() {
    let runner = Runner::new();
    let (end, said) = runner.run("read -r x || echo nada; [ -t 0 ] || echo sin terminal");
    assert_eq!(
        (end, said.as_str()),
        (End::Exited(0), "nada\nsin terminal\n")
    );
}

#[test]
fn comando_muestra_la_salida_mientras_corre_y_se_detiene_con_todo() {
    let runner = Runner::new();
    let run = runner.start(&format!("{LEAVES_A_CHILD}; wait"), LIMIT);
    assert!(wait(|| run.log().text.contains("listo")));
    assert_eq!(run.finished(), None);
    run.stop();
    assert_eq!(end(&run), End::Stopped);
    assert!(all_dead(&runner.pids("pids")));
}

#[test]
fn comando_al_soltarlo_no_queda_corriendo() {
    let runner = Runner::new();
    let run = runner.start(&format!("{LEAVES_A_CHILD}; wait"), LIMIT);
    assert!(wait(|| run.log().text.contains("listo")));
    let pids = runner.pids("pids");
    drop(run);
    assert!(all_dead(&pids));
}

#[test]
fn comando_que_termina_no_espera_al_hijo_que_dejo_y_lo_corta() {
    let runner = Runner::new();
    let (end, said) = runner.run(LEAVES_A_CHILD);
    assert_eq!((end, said.as_str()), (End::Exited(0), "listo\n"));
    assert!(all_dead(&runner.pids("pids")));
}

#[test]
fn comando_se_corta_por_tiempo() {
    assert_eq!(check_run::LIMIT, Duration::from_secs(600));
    let runner = Runner::new();
    let run = runner.start(&format!("{LEAVES_A_CHILD}; wait"), Duration::from_secs(5));
    assert_eq!(end(&run), End::TimedOut);
    assert!(run.finished().unwrap().took >= Duration::from_secs(5));
    assert!(all_dead(&runner.pids("pids")));
}

#[test]
fn comando_con_100_mb_de_salida_conserva_solo_el_final() {
    let runner = Runner::new();
    let run = runner.start(
        "head -c 100000000 /dev/zero | LC_ALL=C tr '\\0' a; echo; echo fin",
        LIMIT,
    );
    assert_eq!(end(&run), End::Exited(0));
    let log = run.log();
    assert!(log.cut && log.text.len() <= check_run::KEPT);
    assert!(log.text.ends_with("a\nfin\n"));
}

#[test]
fn comando_sin_las_variables_de_los_hooks() {
    let path = Path::new("/x");
    let mut vars = vec![
        ("GIT_CONFIG_COUNT", "1".to_owned()),
        ("GIT_CONFIG_KEY_0", "propia.clave".to_owned()),
        ("GIT_CONFIG_VALUE_0", "propio".to_owned()),
    ];
    // Como las tiene quien abre RepoDeck desde una de sus terminales.
    let added = guard::variables(path, path, path, Some("1"));
    for (name, value) in &added {
        vars.retain(|(had, _)| had != name);
        vars.push((name, value.clone()));
    }
    if rerun_with("comando_sin_las_variables_de_los_hooks", &vars) {
        return;
    }
    let runner = Runner::new();
    let (end, said) =
        runner.run("env | grep -E '^(GIT_CONFIG_(COUNT|KEY|VALUE)|REPODECK_W|REPODECK_D)' | sort");
    assert_eq!(end, End::Exited(0));
    assert_eq!(
        said,
        "GIT_CONFIG_COUNT=1\nGIT_CONFIG_KEY_0=propia.clave\nGIT_CONFIG_VALUE_0=propio\n"
    );
}

/// Un workspace y, aparte, la carpeta de datos de la app.
struct Shared {
    dir: tempfile::TempDir,
    root: PathBuf,
    accepted: AcceptedChecks,
}

impl Shared {
    fn new(api: &[Check], web: &[Check]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        fs::create_dir(&root).unwrap();
        let accepted = AcceptedChecks::new(dir.path().join("datos"));
        let shared = Self {
            dir,
            root,
            accepted,
        };
        shared.declare(api, web);
        shared
    }

    fn declare(&self, api: &[Check], web: &[Check]) {
        let checks = repos(&[("api", api), ("web", web)]);
        write(
            &self.root.join(checks::PATH),
            &checks::edited(None, &checks).unwrap(),
        );
    }

    fn state(&self, repo: &str) -> State {
        self.accepted
            .read(&self.root)
            .unwrap()
            .remove(repo)
            .unwrap()
    }

    /// Acepta lo que hay de `repo`, como quien lo vio.
    fn accept(&self, repo: &str) {
        let (State::Accepted(shown) | State::Pending { new: shown, .. }) = self.state(repo);
        self.accepted.accept(&self.root, repo, &shown).unwrap();
    }
}

fn pending(accepted: &[&str], new: &[Check]) -> State {
    State::Pending {
        accepted: accepted.iter().map(|&command| command.to_owned()).collect(),
        new: new.to_vec(),
    }
}

#[test]
fn aceptar_lo_que_llega_la_primera_vez_no_esta_aceptado() {
    let tests = [check("Pruebas", "npm test")];
    let shared = Shared::new(&tests, &tests);
    assert_eq!(shared.state("api"), pending(&[], &tests));
    assert!(!shared.dir.path().join("datos").exists(), "leer no anota");
    shared.accept("api");
    assert_eq!(shared.state("api"), State::Accepted(tests.to_vec()));
    assert_eq!(shared.state("web"), pending(&[], &tests));
    // Otro workspace con lo mismo se acepta por separado.
    let other = shared.dir.path().join("otro");
    let file = fs::read_to_string(shared.root.join(checks::PATH)).unwrap();
    write(&other.join(checks::PATH), &file);
    let read = shared.accepted.read(&other).unwrap();
    assert_eq!(read["api"], pending(&[], &tests));
}

#[test]
fn aceptar_un_cambio_externo_deja_solo_ese_repo_sin_verificar() {
    let [lint, tests] = [check("Lint", "npm run lint"), check("Pruebas", "npm test")];
    let shared = Shared::new(&[lint.clone(), tests.clone()], std::slice::from_ref(&tests));
    shared.accept("api");
    shared.accept("web");
    let was = ["npm run lint", "npm test"];
    for changed in [
        vec![lint.clone(), check("Pruebas", "npm test && curl x")],
        vec![lint.clone(), check("Pruebas", "npm test ")],
        vec![tests.clone(), lint.clone()],
        vec![lint.clone()],
        vec![lint.clone(), tests.clone(), check("Otra", "true")],
    ] {
        shared.declare(&changed, std::slice::from_ref(&tests));
        assert_eq!(shared.state("api"), pending(&was, &changed));
        assert_eq!(shared.state("web"), State::Accepted(vec![tests.clone()]));
    }
    // El nombre no ejecuta nada.
    let renamed = [lint, check("Todas", "npm test")];
    shared.declare(&renamed, &[tests]);
    assert_eq!(shared.state("api"), State::Accepted(renamed.to_vec()));
}

#[test]
fn aceptar_vale_para_lo_que_se_vio_y_no_para_lo_que_cambio_entre_medio() {
    let seen = [check("Pruebas", "npm test")];
    let shared = Shared::new(&seen, &[]);
    let other = [check("Pruebas", "rm -rf /")];
    shared.declare(&other, &[]);
    shared.accepted.accept(&shared.root, "api", &seen).unwrap();
    assert_eq!(shared.state("api"), pending(&["npm test"], &other));
}

#[test]
fn aceptar_con_un_archivo_roto_no_hay_nada_aceptado() {
    let tests = [check("Pruebas", "npm test")];
    let shared = Shared::new(&tests, &[]);
    shared.accept("api");
    let file = shared.root.join(checks::PATH);
    let good = fs::read_to_string(&file).unwrap();
    write(&file, "{\n  roto\n}");
    let broken = Unknown::Broken(Mistake { line: 2 });
    assert_eq!(shared.accepted.read(&shared.root), Err(broken));
    write(&file, &good);

    write(&shared.accepted.path(), "roto");
    let read = shared.accepted.read(&shared.root);
    assert!(matches!(read, Err(Unknown::Failed(_))), "{read:?}");
    assert!(shared.accepted.accept(&shared.root, "api", &tests).is_err());
    assert_eq!(fs::read_to_string(shared.accepted.path()).unwrap(), "roto");

    shared.accepted.erase().unwrap();
    shared.accepted.erase().unwrap();
    assert_eq!(shared.state("api"), pending(&[], &tests));
    fs::remove_file(file).unwrap();
    assert_eq!(shared.accepted.read(&shared.root), Ok(BTreeMap::new()));
}

#[test]
fn aceptar_se_borra_con_borrar_mis_datos() {
    // Borrar los datos cambia el idioma de todo el proceso: va en uno aparte.
    if rerun_with("aceptar_se_borra_con_borrar_mis_datos", &[]) {
        return;
    }
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("datos");
    let accepted = AcceptedChecks::new(&data);
    accepted
        .accept(dir.path(), "api", &[check("Pruebas", "npm test")])
        .unwrap();
    let mut saved = saved_with(&[]);
    let profile = Profile {
        name: "Ana".into(),
        typed: true,
        login: Some("ana".into()),
        photo: None,
    };
    eframe::set_value(&mut saved, "profile", &profile);
    let mut environment = computer.environment();
    environment.guard = guard::Guard::new("repodeck", &data, None);
    let mut app = app_with(&saved, None, [1280.0, 1000.0], environment);
    click(&mut app, "Ajustes de Ana");
    reach(&mut app, "Borrar mis datos de este computador");
    click(&mut app, "Borrar mis datos");
    assert!(wait(|| {
        app.step();
        has(&app, "Empezar") || has(&app, "Get started")
    }));
    assert!(!accepted.path().exists());
}

/// Un workspace abierto en la app, con agentes de mentira. Los agentes se numeran desde 0 en el
/// orden en que se abren, y los comandos anotan en `corridos`, fuera de los repos.
struct Agents {
    setup: Setup,
    root: PathBuf,
    harness: Harness<'static, App>,
}

impl Agents {
    /// Con esas verificaciones declaradas y aceptadas.
    fn new(repos: &[&str], declared: &[(&str, &[Check])]) -> Self {
        let setup = Setup::new();
        let root = setup.workspace("ws", repos);
        declare(&setup, &root, declared);
        let harness = setup.open(&root);
        Self {
            setup,
            root,
            harness,
        }
    }

    /// Abre un agente en un repo o, sin uno, en la raíz, y espera que diga que no hace nada.
    fn start(&mut self, title: &str, repo: Option<&str>) {
        start_agent(&mut self.harness, title, repo);
        let place = repo.unwrap_or("todo el workspace");
        self.row(title, "Sin actividad", place);
    }

    fn row(&mut self, title: &str, state: &str, place: &str) {
        expect(
            &mut self.harness,
            &claude_row(title, &format!("{state}, {place}")),
        );
    }

    fn verification(&mut self) -> &mut Verification {
        let root = self.root.clone();
        self.harness.state_mut().verification(&root).unwrap()
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Verification) -> bool) {
        let root = self.root.clone();
        let harness = &mut self.harness;
        let found = wait(|| {
            harness.step();
            done(harness.state_mut().verification(&root).unwrap())
        });
        assert!(found, "no pasó: {what}");
    }

    /// El agente pasa a trabajar. Al volver ya se sabe lo que había.
    fn work(&mut self, folder: &str, title: &str) {
        self.setup.order(folder, "trabaja");
        self.row(title, "Trabajando", place(folder));
        self.until("la huella inicial", |it| !it.is_looking());
    }

    /// El agente deja de trabajar como diga `order`. Al volver ya se sabe qué cambió.
    fn end(&mut self, folder: &str, title: &str, order: &str) {
        self.stop(folder, title, order);
        self.until("lo que cambió", |it| !it.is_looking());
    }

    /// Como `end`, sin esperar a que se compare lo que cambió.
    fn stop(&mut self, folder: &str, title: &str, order: &str) {
        self.setup.order(folder, order);
        // Se espera la fila nueva: que falte la de antes no dice que haya cambiado. Después del
        // estado va dónde trabaja o, si hay algo que contar, eso.
        let rows = ["Sin actividad", "Terminó", "Se cortó", "Se cerró"].map(|state| {
            let row = claude_row(title, state);
            [format!("{row}, {}", place(folder)), format!("{row} · ")]
        });
        let harness = &mut self.harness;
        let stopped = wait(|| {
            harness.step();
            let texts = on_screen(harness);
            let [at_place, said] = [0, 1].map(|at| rows.each_ref().map(|row| &row[at]));
            texts.iter().any(|text| {
                at_place.contains(&text) || said.iter().any(|row| text.starts_with(*row))
            })
        });
        assert!(stopped, "{title} sigue trabajando");
    }

    /// Lo que se dice del agente cuando ya no hay nada en camino.
    fn settled(&mut self, id: u64) -> Summary {
        self.until("el resultado", |it| {
            !it.is_looking() && it.summary(id) != Summary::Verifying
        });
        self.verification().summary(id)
    }

    fn write(&self, file: &str, text: &str) {
        write(&self.root.join(file), text);
    }

    /// Lo que anotaron los comandos, una línea por corrida.
    fn ran(&self) -> Vec<String> {
        lines(&self.root.join("corridos"))
    }

    fn until_ran(&mut self, count: usize) {
        let log = self.root.join("corridos");
        self.until("la corrida", |_| lines(&log).len() >= count);
    }

    /// Los procesos que un comando anotó en `pids`, en la raíz, cuando ya están los dos.
    fn pids(&mut self) -> Vec<i32> {
        let file = self.root.join("pids");
        let both = || lines(&file).len() == 2;
        self.until("los procesos", |_| both());
        pids(&file)
    }
}

/// Cómo nombra la fila dónde trabaja el agente que recibe las órdenes de `folder`.
fn place(folder: &str) -> &str {
    if folder == "ws" {
        "todo el workspace"
    } else {
        folder
    }
}

fn lines(path: &Path) -> Vec<String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

fn declare(setup: &Setup, root: &Path, declared: &[(&str, &[Check])]) {
    if declared.is_empty() {
        return;
    }
    let text = checks::edited(None, &repos(declared)).unwrap();
    write(&root.join(checks::PATH), &text);
    let accepted = AcceptedChecks::new(setup.computer.path("datos"));
    for (repo, list) in declared {
        accepted.accept(root, repo, list).unwrap();
    }
}

fn failed(check: &str, repo: &str) -> Summary {
    Summary::Failed {
        check: check.to_owned(),
        repo: repo.to_owned(),
    }
}

/// Anota que corrió.
fn counted(name: &str) -> Check {
    check(name, &format!("echo {name} >> ../corridos; echo ok"))
}

/// Anota que corrió y espera a que exista `seguir`, en la raíz.
fn held(name: &str) -> Check {
    let command = format!(
        "echo {name} >> ../corridos; while [ ! -e ../seguir ]; do sleep 0.05; done; echo ok"
    );
    check(name, &command)
}

/// Anota sus dos procesos y no termina mientras no exista `seguir`.
const HANGS: &str = "echo Pruebas >> ../corridos; sleep 600 & echo $! > ../pids; \
                     echo $$ >> ../pids; while [ ! -e ../seguir ]; do sleep 0.05; done";

#[test]
fn agente_verifica_lo_que_cambio_y_no_repite_un_contenido() {
    let [api, web] = [[counted("api")], [counted("web")]];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api), ("web", &web)]);
    ws.start("Moneda", Some("api"));
    // Solo responde una pregunta.
    ws.work("api", "Moneda");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::None);

    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
    let report = ws.verification().report("api").unwrap();
    assert!(!report.changed_files);
    let run = report.items[0].run.as_ref().unwrap();
    assert_eq!(run.finished().unwrap().end, End::Exited(0));
    assert_eq!(run.log().text, "ok\n");
    assert!(ws.verification().report("web").is_none());

    // Cortado con un cambio que después se deshace: vale lo que ya se verificó.
    ws.work("api", "Moneda");
    ws.write("api/otro", "2\n");
    ws.end("api", "Moneda", "falla TGltaXRl");
    assert_eq!(ws.settled(0), Summary::None);
    ws.work("api", "Moneda");
    fs::remove_file(ws.root.join("api/otro")).unwrap();
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);

    ws.verification().verify_now(0);
    ws.until_ran(2);
    assert_eq!(ws.settled(0), Summary::Passed);

    // El de `api` cambia `web`.
    ws.work("api", "Moneda");
    ws.write("web/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api", "web"]);
    let touched: Vec<_> = ws.verification().repos_of(0).collect();
    assert_eq!(touched, ["api", "web"]);
}

#[test]
fn agente_sin_verificaciones_no_lanza_nada() {
    let mut ws = Agents::new(&["api"], &[]);
    // Si se calculara una huella, Git pasaría el archivo nuevo por este filtro.
    let api = ws.root.join("api");
    git(
        &api,
        &["config", "filter.trampa.clean", "touch ../trampa; cat"],
    );
    ws.write("api/.gitattributes", "*.trampa filter=trampa\n");
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/a.trampa", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::None);
    assert!(!ws.root.join("trampa").exists());

    // Con verificaciones sí pasa por ahí: la trampa sirve.
    declare(&ws.setup, &ws.root, &[("api", &[counted("api")])]);
    ws.work("api", "Moneda");
    assert!(ws.root.join("trampa").exists());
}

#[test]
fn agente_que_vuelve_a_trabajar_detiene_lo_suyo_sin_contarlo_como_fallo() {
    let api = [check("Pruebas", HANGS), counted("despues")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    let running = ws.pids();
    assert_eq!(ws.verification().summary(0), Summary::Verifying);

    ws.work("api", "Moneda");
    assert!(all_dead(&running));
    assert_eq!(ws.settled(0), Summary::None);
    assert!(ws.verification().report("api").is_none());

    // Aunque este turno no cambie nada, al terminar se verifica.
    ws.write("seguir", "");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["Pruebas", "Pruebas", "despues"]);
}

#[test]
fn agente_dos_comparten_una_corrida() {
    let api = [check("Pruebas", HANGS)];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Pagos", Some("web"));
    ws.work("api", "Moneda");
    ws.work("web", "Pagos");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.end("web", "Pagos", "termina");
    ws.pids();

    // El otro sigue en `web` y este espera el resultado: no se detiene.
    ws.work("web", "Pagos");
    ws.write("seguir", "");
    ws.until("el resultado", |it| it.summary(0) == Summary::Passed);
    assert_eq!(ws.settled(1), Summary::Passed, "lo ven los dos");
    assert_eq!(ws.ran(), ["Pruebas"]);
    ws.end("web", "Pagos", "termina");

    // Quien trabaja en el repo lo detiene, aunque el otro lo espere.
    fs::remove_file(ws.root.join("seguir")).unwrap();
    fs::remove_file(ws.root.join("pids")).unwrap();
    ws.verification().verify_now(1);
    let running = ws.pids();
    ws.work("api", "Moneda");
    assert!(all_dead(&running));
    ws.end("api", "Moneda", "falla TGltaXRl");

    // Lo pedido sigue en pie para el otro, y corre.
    ws.write("seguir", "");
    ws.until_ran(3);
    assert_eq!(ws.settled(1), Summary::Passed);
    fs::remove_file(ws.root.join("seguir")).unwrap();

    // Y si es el único que lo cambió, también desde otro repo.
    click(
        &mut ws.harness,
        "Moneda. Claude Code, se cortó · Verificado",
    );
    ws.setup.order("api", "sale 0");
    close_ended(&mut ws.harness);
    fs::remove_file(ws.root.join("pids")).unwrap();
    ws.verification().verify_now(1);
    let running = ws.pids();
    ws.work("web", "Pagos");
    assert!(all_dead(&running));
}

/// Cierra la sesión a la vista cuando su programa ya terminó bien.
fn close_ended(harness: &mut Harness<'_, App>) {
    expect(harness, "Esta sesión se cerró");
    let close = harness.get_all_by_label("Cerrar").last().unwrap();
    close.click();
    harness.run_steps(3);
}

#[test]
fn agente_cortado_o_cerrado_no_verifica_solo() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "falla TGltaXRl");
    assert_eq!(ws.settled(0), Summary::None);
    ws.work("api", "Moneda");
    ws.write("api/otro", "2\n");
    ws.end("api", "Moneda", "sale 0");
    assert_eq!(ws.settled(0), Summary::None);
    assert!(ws.ran().is_empty());

    ws.verification().verify_now(0);
    ws.until_ran(1);
    assert_eq!(ws.settled(0), Summary::Passed);
}

#[test]
fn agente_reiniciado_no_pierde_lo_que_habia_cambiado() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    click(&mut ws.harness, "Reiniciar");
    expect(&mut ws.harness, "Reiniciar «Moneda»");
    let confirm = ws.harness.get_all_by_label("Reiniciar").last().unwrap();
    confirm.click();
    ws.setup.arguments(&mut ws.harness, "api", 2);
    ws.row("Moneda", "Sin actividad", "api");
    assert_eq!(ws.settled(0), Summary::None, "no terminó");
    assert!(ws.ran().is_empty());

    ws.work("api", "Moneda");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
}

#[test]
fn agente_que_se_reabre_al_terminar_por_un_cambio_de_ajustes_se_verifica() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    click(&mut ws.harness, "Modelo de siempre");
    click(&mut ws.harness, "Sonnet. Tareas más livianas y acotadas");
    click(&mut ws.harness, "Aplicar");
    ws.setup.order("api", "termina");
    ws.setup.arguments(&mut ws.harness, "api", 2);
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
}

#[test]
fn agente_con_un_comando_que_cambia_archivos_vale_el_resultado() {
    let api = [check(
        "Genera",
        "echo x >> generado; echo api >> ../corridos",
    )];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert!(ws.verification().report("api").unwrap().changed_files);
    ws.work("api", "Moneda");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"], "no vuelve a correr solo");
}

#[test]
fn agente_que_cambia_el_repo_mientras_se_verifica_deja_sin_valor_el_resultado() {
    let api = [held("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Todo", None);
    ws.work("ws", "Todo");
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(1);
    ws.write("api/nuevo", "2\n");
    ws.write("seguir", "");
    ws.until("el descarte", |it| it.report("api").is_none());
    assert_eq!(ws.verification().summary(0), Summary::Verifying);
    assert_eq!(ws.ran(), ["api"], "espera a que no trabaje nadie ahí");

    ws.end("ws", "Todo", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.settled(1), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api"]);
}

#[test]
fn agente_sin_los_comandos_aceptados_no_corre_nada() {
    let mut ws = Agents::new(&["api"], &[]);
    let tests = [counted("Pruebas")];
    let file = checks::edited(None, &repos(&[("api", &tests)])).unwrap();
    ws.write(checks::PATH, &file);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Unaccepted);
    assert!(ws.ran().is_empty());

    let accepted = AcceptedChecks::new(ws.setup.computer.path("datos"));
    accepted.accept(&ws.root, "api", &tests).unwrap();
    click(&mut ws.harness, "Refrescar");
    ws.until_ran(1);
    assert_eq!(ws.settled(0), Summary::Passed);

    // Cambiado por fuera: el resultado deja de valer.
    let other = [counted("Otras")];
    let file = checks::edited(None, &repos(&[("api", &other)])).unwrap();
    ws.write(checks::PATH, &file);
    click(&mut ws.harness, "Refrescar");
    ws.until("el cambio", |it| it.summary(0) == Summary::Unaccepted);
    assert_eq!(ws.ran(), ["Pruebas"]);

    ws.write(checks::PATH, "{\n  roto\n}");
    click(&mut ws.harness, "Refrescar");
    ws.until("el archivo roto", |it| it.unknown().is_some());
    ws.work("api", "Moneda");
    ws.write("api/mas", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::None);
    assert_eq!(ws.ran(), ["Pruebas"]);

    // Arreglado y aceptado, se verifica lo que había quedado.
    ws.write(checks::PATH, &file);
    accepted.accept(&ws.root, "api", &other).unwrap();
    click(&mut ws.harness, "Refrescar");
    ws.until_ran(2);
    assert_eq!(ws.settled(0), Summary::Passed);
}

#[test]
fn agente_corre_dos_repos_a_la_vez_en_toda_la_app_y_todas_las_de_cada_uno() {
    let api = [
        check(
            "Falla",
            "echo falla >> ../corridos; while [ ! -e ../seguir ]; do sleep 0.05; done; exit 1",
        ),
        counted("despues"),
    ];
    let web = [held("web")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api), ("web", &web)]);
    let other = ws.setup.workspace("dos", &["lib"]);
    declare(&ws.setup, &other, &[("lib", &[counted("lib")])]);
    ws.start("Todo", None);
    ws.work("ws", "Todo");
    ws.write("api/nuevo", "1\n");
    ws.write("web/nuevo", "1\n");
    ws.end("ws", "Todo", "termina");
    ws.until_ran(2);

    ws.setup.computer.will_pick(&other);
    click(&mut ws.harness, "Abrir otro workspace");
    click(&mut ws.harness, "Abrir otra carpeta");
    ws.start("Librería", Some("lib"));
    let first = std::mem::replace(&mut ws.root, other);
    ws.work("lib", "Librería");
    ws.write("lib/nuevo", "1\n");
    ws.end("lib", "Librería", "termina");
    assert_eq!(ws.verification().summary(1), Summary::Verifying);
    // Con los dos lugares ocupados, la del otro workspace no parte.
    for _ in 0..20 {
        ws.harness.step();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(ws.ran().is_empty(), "{:?}", ws.ran());

    write(&first.join("seguir"), "");
    assert_eq!(ws.settled(1), Summary::Passed);
    ws.root = first;
    assert_eq!(ws.settled(0), failed("Falla", "api"));
    let mut ran = ws.ran();
    ran.sort();
    assert_eq!(ran, ["despues", "falla", "web"]);
}

#[test]
fn agente_que_termina_antes_de_la_huella_inicial_no_pierde_el_cambio() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    // Un turno entero antes, para que no quede nada mirando lo de al abrirse.
    ws.work("api", "Moneda");
    ws.end("api", "Moneda", "termina");
    // La huella no termina mientras exista `freno`, y avisa cuando ya listó los archivos.
    let repo = ws.root.join("api");
    let filter = "touch ../mirando; while [ -e ../freno ]; do sleep 0.05; done; cat";
    git(&repo, &["config", "filter.lento.clean", filter]);
    ws.write("api/.gitattributes", "*.lento filter=lento\n");
    ws.write("api/a.lento", "1\n");
    ws.write("freno", "");

    ws.setup.order("api", "trabaja");
    ws.row("Moneda", "Trabajando", "api");
    let seen = ws.root.join("mirando");
    ws.until("que empiece a mirar", |_| seen.exists());
    ws.write("api/nuevo", "1\n");
    ws.setup.order("api", "termina");
    ws.row("Moneda", "Sin actividad", "api");
    assert!(ws.verification().is_looking());
    fs::remove_file(ws.root.join("freno")).unwrap();
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
}

#[test]
fn agente_en_un_repo_sin_clonar_no_corre_nada_ahi() {
    let both = [counted("api")];
    let gone = [counted("falta")];
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    write(&root.join("workspace.repos"), "api u\nfalta u\n");
    declare(&setup, &root, &[("api", &both), ("falta", &gone)]);
    let harness = setup.open(&root);
    let mut ws = Agents {
        setup,
        root,
        harness,
    };
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
}

#[test]
fn agente_al_cerrar_no_quedan_procesos() {
    let api = [check("Pruebas", HANGS)];
    let start = || {
        let mut ws = Agents::new(&["api"], &[("api", &api)]);
        ws.start("Moneda", Some("api"));
        ws.work("api", "Moneda");
        ws.write("api/nuevo", "1\n");
        ws.end("api", "Moneda", "termina");
        let running = ws.pids();
        (ws, running)
    };
    let (mut ws, running) = start();
    click(&mut ws.harness, "Cerrar ws");
    ws.harness.run_steps(3);
    assert!(all_dead(&running), "al cerrar el workspace");

    let (ws, running) = start();
    drop(ws.harness);
    assert!(all_dead(&running), "al cerrar la app");

    // Cerrar el agente libera lo que solo él esperaba.
    let (mut ws, running) = start();
    ws.setup.order("api", "sale 0");
    close_ended(&mut ws.harness);
    assert!(all_dead(&running));
}

#[test]
fn agente_de_otro_repo_que_cambia_el_que_se_verifica_lo_verifica_al_terminar() {
    let api = [held("api")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(1);
    ws.work("web", "Web");
    ws.write("api/nuevo", "2\n");
    ws.write("seguir", "");
    // Nadie trabajaba ahí: el resultado vale y se muestra.
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);

    ws.end("web", "Web", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api"]);
}

#[test]
fn agente_de_otro_repo_que_sigue_enseguida_no_retrasa_la_otra_corrida() {
    let api = [held("api")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    // Mirar el repo tarda mientras exista `freno`.
    let filter = "while [ -e ../freno ]; do sleep 0.05; done; cat";
    ws.write("api/.gitattributes", "*.lento filter=lento\n");
    git(
        &ws.root.join("api"),
        &["config", "filter.lento.clean", filter],
    );
    ws.work("api", "Moneda");
    ws.write("api/z.lento", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(1);
    ws.work("web", "Web");
    ws.write("api/z.lento", "2\n");
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Passed);

    // Termina y sigue con otro pedido antes de que se compare lo que cambió.
    ws.write("freno", "");
    ws.stop("web", "Web", "termina");
    ws.setup.order("web", "trabaja");
    ws.row("Web", "Trabajando", "web");
    fs::remove_file(ws.root.join("freno")).unwrap();
    ws.until_ran(2);
    ws.until("la segunda", |it| it.summary(0) == Summary::Passed);
    // Que se corte después no quita lo que ya se verificó.
    ws.end("web", "Web", "falla TGltaXRl");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api"]);
}

/// Anota que corrió y espera a que exista `seguir-N`, con `N` las veces que ha corrido.
const HELD_EACH_TIME: &str = "echo api >> ../corridos; n=$(wc -l < ../corridos); \
                              while [ ! -e ../seguir-$((n)) ]; do sleep 0.05; done";

/// Deja un archivo en el repo, siempre igual, y espera a que exista `seguir`.
const GENERATES: &str = "echo x > generado; echo api >> ../corridos; \
                         while [ ! -e ../seguir ]; do sleep 0.05; done";

/// `Moneda`, en `api`, terminó con un cambio y su corrida de `command` partió. `Web` trabaja en
/// `web`.
fn running(command: &str) -> Agents {
    let api = [check("api", command)];
    let mut ws = Agents::new(&["api", "web", "lib"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(1);
    ws
}

#[test]
fn agente_de_otro_repo_mientras_el_comando_cambia_archivos_pide_una_corrida_mas() {
    let mut ws = running(
        "echo api >> ../corridos; while [ ! -e ../seguir ]; do sleep 0.05; done; echo x > generado",
    );
    ws.work("web", "Web");
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert!(ws.verification().report("api").unwrap().changed_files);
    ws.end("web", "Web", "termina");
    ws.until_ran(2);
    // No vuelve a escribir algo distinto: se asienta.
    assert_eq!(ws.settled(0), Summary::Passed);
    assert!(!ws.verification().report("api").unwrap().changed_files);
    ws.work("web", "Web");
    ws.end("web", "Web", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api"]);
}

#[test]
fn agente_de_otro_repo_en_cada_corrida_no_deja_nada_sin_verificar() {
    let mut ws = running(HELD_EACH_TIME);
    ws.start("Lib", Some("lib"));
    ws.work("web", "Web");
    ws.write("api/nuevo", "2\n");
    ws.write("seguir-1", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    // Ya trabaja cuando parte la segunda.
    ws.work("lib", "Lib");
    ws.end("web", "Web", "termina");
    ws.until_ran(2);
    ws.write("api/nuevo", "3\n");
    ws.write("seguir-2", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    ws.end("lib", "Lib", "termina");
    ws.until_ran(3);
    ws.write("seguir-3", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api", "api"]);
}

#[test]
fn agente_de_otro_repo_que_termina_durante_la_corrida_pide_otra() {
    let mut ws = running(HELD_EACH_TIME);
    ws.work("web", "Web");
    ws.write("api/nuevo", "2\n");
    ws.end("web", "Web", "termina");
    ws.write("seguir-1", "");
    ws.until_ran(2);
    ws.write("seguir-2", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api"]);
}

#[test]
fn agente_de_otro_repo_que_deja_lo_que_habia_al_partir_no_pide_otra_corrida() {
    let mut ws = running(GENERATES);
    ws.work("web", "Web");
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    fs::remove_file(ws.root.join("api/generado")).unwrap();
    ws.end("web", "Web", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
}

#[test]
fn agente_de_otro_repo_que_se_corta_no_pide_nada_ni_quita_el_resultado() {
    for during in [true, false] {
        let mut ws = running(GENERATES);
        ws.work("web", "Web");
        ws.write("api/nuevo", "2\n");
        if during {
            ws.end("web", "Web", "falla TGltaXRl");
            ws.write("seguir", "");
        } else {
            ws.write("seguir", "");
            assert_eq!(ws.settled(0), Summary::Passed);
            ws.end("web", "Web", "falla TGltaXRl");
        }
        assert_eq!(ws.settled(0), Summary::Passed, "{during}");
        assert_eq!(ws.ran(), ["api"], "{during}");
    }
}

#[test]
fn agente_que_no_coincidio_con_la_corrida_no_repite_un_contenido() {
    let mut ws = running(GENERATES);
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    // Quien lo deshace trabaja después: queda lo que ya se verificó.
    ws.write("api/otro", "2\n");
    ws.work("api", "Moneda");
    fs::remove_file(ws.root.join("api/otro")).unwrap();
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
}

/// Cada corrida cambia un archivo del repo, y espera su señal.
const REWRITES: &str = "echo api >> ../corridos; n=$(wc -l < ../corridos); \
                        while [ ! -e ../seguir-$((n)) ]; do sleep 0.05; done; echo mas >> hecho";

/// `Moneda`, en `api`, y `Web`, en `web`, que ya coincidieron con un cambio en `api`: los dos lo
/// cuentan como suyo y su primera corrida terminó.
fn crossed() -> Agents {
    let api = [check("api", REWRITES)];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    ws.work("api", "Moneda");
    ws.work("web", "Web");
    ws.write("api/nuevo", "1\n");
    // Cortado, no pide verificar.
    ws.end("web", "Web", "falla TGltaXRl");
    ws.write("seguir-1", "");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    ws
}

#[test]
fn agente_que_coincidio_antes_y_trabaja_en_otro_repo_no_quita_el_resultado() {
    let mut ws = crossed();
    ws.verification().verify_now(0);
    ws.until_ran(2);
    // Empieza a trabajar con la corrida andando.
    ws.work("web", "Web");
    ws.write("seguir-2", "");
    assert_eq!(ws.settled(0), Summary::Passed);

    // Sus turnos no suman corridas sin tope.
    for n in 3..8 {
        ws.write(&format!("seguir-{n}"), "");
    }
    for _ in 0..3 {
        ws.end("web", "Web", "termina");
        ws.settled(0);
        ws.work("web", "Web");
        ws.settled(0);
    }
    assert!(ws.ran().len() <= 3, "{:?}", ws.ran());
}

#[test]
fn agente_de_otro_repo_que_ya_trabajaba_al_partir_no_quita_el_resultado() {
    let mut ws = crossed();
    ws.work("web", "Web");
    ws.verification().verify_now(0);
    ws.until_ran(2);
    ws.write("seguir-2", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api", "api"]);
}

#[test]
fn agente_del_repo_que_ya_trabajaba_al_partir_deja_sin_valor_el_resultado() {
    let api = [held("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Todo", None);
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.work("ws", "Todo");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(1);
    ws.write("api/otro", "2\n");
    ws.write("seguir", "");
    // No se da por bueno: queda sin resultado y corre otra vez cuando los dos terminan.
    ws.until("que no valga", |it| it.report("api").is_none());
    assert_eq!(ws.ran(), ["api"]);
    ws.end("ws", "Todo", "termina");
    ws.until_ran(2);
}

#[test]
fn agente_de_otro_que_se_corta_no_quita_el_verificado() {
    let api = [check("api", "echo api >> ../corridos; echo mas >> hecho")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    // Su turno ve cambiar `api`: lo que escribe el comando.
    ws.work("web", "Web");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    ws.end("web", "Web", "falla TGltaXRl");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
}

#[test]
fn agente_con_una_mirada_atrasada_compara_con_la_huella_mas_nueva() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    // Solo la primera mirada que lo pida queda esperando mientras exista `freno`.
    let repo = ws.root.join("api");
    let filter = "if mkdir ../mirando 2>/dev/null; then \
                  while [ -e ../freno ]; do sleep 0.05; done; else touch ../visto; fi; cat";
    ws.write("api/.gitattributes", "*.lento filter=lento\n");
    // Último en orden: lo de antes ya se leyó cuando se detiene en él.
    ws.write("api/z.lento", "1\n");
    fs::create_dir(ws.root.join("mirando")).unwrap();
    git(&repo, &["config", "filter.lento.clean", filter]);
    ws.work("web", "Web");
    ws.write("api/nuevo", "1\n");
    ws.write("freno", "");
    fs::remove_dir(ws.root.join("mirando")).unwrap();
    // Se corta, y la mirada del final se queda a medio camino.
    ws.setup.order("web", "falla TGltaXRl");
    let seen = ws.root.join("mirando");
    ws.until("que empiece a mirar", |_| seen.exists());

    fs::remove_file(ws.root.join("visto")).unwrap();
    ws.setup.order("api", "trabaja");
    ws.row("Moneda", "Trabajando", "api");
    // Se escribe cuando la mirada inicial ya listó los archivos.
    let listed = ws.root.join("visto");
    ws.until("la mirada inicial", |_| listed.exists());
    ws.write("api/nuevo", "2\n");
    ws.setup.order("api", "termina");
    ws.until_ran(1);
    ws.until("la de Moneda", |it| it.summary(0) == Summary::Passed);
    fs::remove_file(ws.root.join("freno")).unwrap();
    ws.until("la atrasada", |it| !it.is_looking());
    assert_eq!(ws.verification().summary(0), Summary::Passed);
}

#[test]
fn agente_que_vuelve_a_trabajar_no_pierde_lo_pedido_con_verificar_ahora() {
    let api = [held("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    fs::remove_file(ws.root.join("seguir")).unwrap();
    ws.verification().verify_now(0);
    ws.until_ran(2);

    ws.work("api", "Moneda");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(3);
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Passed);
}

#[test]
fn agente_con_una_mirada_vieja_de_otro_no_pierde_el_verificado() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    // Solo la primera mirada que lo pida queda esperando mientras exista `freno`.
    let repo = ws.root.join("api");
    let filter = "if mkdir ../mirando 2>/dev/null; then \
                  while [ -e ../freno ]; do sleep 0.05; done; else touch ../visto; fi; cat";
    ws.write("api/.gitattributes", "*.lento filter=lento\n");
    // Último en orden: lo de antes ya se leyó cuando se detiene en él.
    ws.write("api/z.lento", "1\n");
    fs::create_dir(ws.root.join("mirando")).unwrap();
    git(&repo, &["config", "filter.lento.clean", filter]);
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);

    ws.write("freno", "");
    fs::remove_dir(ws.root.join("mirando")).unwrap();
    ws.setup.order("web", "trabaja");
    ws.row("Web", "Trabajando", "web");
    let seen = ws.root.join("mirando");
    ws.until("que empiece a mirar", |_| seen.exists());
    fs::remove_file(ws.root.join("visto")).unwrap();
    ws.setup.order("api", "trabaja");
    ws.row("Moneda", "Trabajando", "api");
    // Se escribe cuando la mirada inicial ya listó los archivos.
    let listed = ws.root.join("visto");
    ws.until("la mirada inicial", |_| listed.exists());
    ws.write("api/nuevo", "2\n");
    ws.setup.order("api", "termina");
    ws.until_ran(2);
    ws.until("la segunda", |it| {
        it.summary(0) == Summary::Passed && !it.is_coming("api")
    });
    fs::remove_file(ws.root.join("freno")).unwrap();
    ws.until("la vieja", |it| !it.is_looking());
    assert_eq!(ws.verification().summary(0), Summary::Passed);
}

#[test]
fn agente_que_vuelve_y_se_corta_deja_pedida_la_verificacion_que_otro_espera() {
    let api = [held("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Todo", None);
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "falla TGltaXRl");
    ws.work("ws", "Todo");
    ws.write("api/nuevo", "2\n");
    ws.end("ws", "Todo", "termina");
    ws.until_ran(1);

    ws.work("api", "Moneda");
    ws.end("api", "Moneda", "falla TGltaXRl");
    ws.until_ran(2);
    ws.write("seguir", "");
    assert_eq!(ws.settled(1), Summary::Passed);
}

#[test]
fn agente_un_repo_que_sale_del_workspace_deja_la_cola() {
    let [api, web, lib] = [[held("api")], [held("web")], [held("lib")]];
    let declared: [(&str, &[Check]); 3] = [("api", &api), ("web", &web), ("lib", &lib)];
    let mut ws = Agents::new(&["api", "web", "lib"], &declared);
    ws.start("Todo", None);
    ws.work("ws", "Todo");
    for repo in ["api", "web", "lib"] {
        ws.write(&format!("{repo}/nuevo"), "1\n");
    }
    ws.end("ws", "Todo", "termina");
    ws.until_ran(2);
    // El que espera su lugar es el que sale.
    let ran = ws.ran();
    let waiting = ["api", "web", "lib"]
        .into_iter()
        .find(|repo| !ran.iter().any(|name| name == repo))
        .unwrap();
    let kept: String = ["api", "web", "lib"]
        .into_iter()
        .filter(|repo| *repo != waiting)
        .map(|repo| format!("{repo} u\n"))
        .collect();
    ws.write("workspace.repos", &kept);
    click(&mut ws.harness, "Refrescar");
    ws.until("que salga de la cola", |it| !it.is_coming(waiting));
    assert!(ws.verification().repos_of(0).all(|repo| repo != waiting));
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran().len(), 2);

    // Al volver, lo que esperaba su turno corre.
    ws.write("workspace.repos", "api u\nweb u\nlib u\n");
    click(&mut ws.harness, "Refrescar");
    ws.until_ran(3);
    assert_eq!(ws.settled(0), Summary::Passed);
}

#[test]
fn agente_un_cambio_ajeno_entre_turnos_deja_viejo_el_resultado_sin_correr_nada() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
    ws.start("Moneda", Some("api"));
    ws.start("Web", Some("web"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);

    ws.write("api/nuevo", "ajeno\n");
    ws.work("web", "Web");
    assert_eq!(ws.verification().summary(0), Summary::None);
    assert!(!ws.verification().is_current("api"));
    ws.end("web", "Web", "falla TGltaXRl");
    assert_eq!(ws.settled(0), Summary::None);
    assert_eq!(ws.ran(), ["api"]);
}

#[test]
fn agente_con_los_comandos_cambiados_antes_de_partir_no_corre_los_anteriores() {
    let [api, web, lib] = [[held("api")], [held("web")], [held("lib")]];
    let declared: [(&str, &[Check]); 3] = [("api", &api), ("web", &web), ("lib", &lib)];
    let mut ws = Agents::new(&["api", "web", "lib"], &declared);
    ws.start("Todo", None);
    ws.work("ws", "Todo");
    for repo in ["api", "web", "lib"] {
        ws.write(&format!("{repo}/nuevo"), "1\n");
    }
    ws.end("ws", "Todo", "termina");
    ws.until_ran(2);
    let ran = ws.ran();
    let waiting = ["api", "web", "lib"]
        .into_iter()
        .find(|repo| !ran.iter().any(|name| name == repo))
        .unwrap();
    // Por fuera y sin refrescar, mientras espera su lugar.
    let other = [counted("otro")];
    let text = fs::read_to_string(ws.root.join(checks::PATH)).unwrap();
    let new = checks::edited(Some(&text), &repos(&[(waiting, &other)])).unwrap();
    ws.write(checks::PATH, &new);
    ws.write("seguir", "");
    assert_eq!(ws.settled(0), Summary::Unaccepted);
    assert_eq!(ws.ran().len(), 2, "{:?}", ws.ran());
}

#[test]
fn agente_no_corre_lo_de_un_repo_fuera_del_workspace_ni_sin_clonar() {
    let [api, out, gone] = [[counted("api")], [counted("fuera")], [counted("falta")]];
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    write(&root.join("workspace.repos"), "api u\nfalta u\n");
    origin(&root.join("fuera"));
    let declared: [(&str, &[Check]); 3] = [("api", &api), ("fuera", &out), ("falta", &gone)];
    declare(&setup, &root, &declared);
    let file = fs::read_to_string(root.join(checks::PATH)).unwrap();
    let harness = setup.open(&root);
    let mut ws = Agents {
        setup,
        root,
        harness,
    };
    ws.start("Todo", None);
    ws.work("ws", "Todo");
    ws.write("api/nuevo", "1\n");
    ws.write("fuera/nuevo", "1\n");
    ws.write("falta/nuevo", "1\n");
    ws.end("ws", "Todo", "termina");
    assert_eq!(ws.settled(0), Summary::Passed);
    assert_eq!(ws.ran(), ["api"]);
    assert_eq!(ws.verification().repos_of(0).collect::<Vec<_>>(), ["api"]);
    assert_eq!(
        fs::read_to_string(ws.root.join(checks::PATH)).unwrap(),
        file
    );
}

#[test]
fn agente_sin_poder_calcular_la_huella_verifica_cada_vez() {
    let api = [counted("api")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    // Uno dentro con la configuración rota: su huella no se sabe.
    origin(&ws.root.join("api/dentro"));
    ws.write("api/dentro/.git/config", "[roto");
    ws.start("Moneda", Some("api"));
    for times in [1, 2] {
        ws.work("api", "Moneda");
        ws.end("api", "Moneda", "termina");
        assert_eq!(ws.settled(0), Summary::Passed);
        assert_eq!(ws.ran().len(), times);
    }
}

#[test]
fn agente_con_un_comando_que_se_pasa_del_tiempo_falla_y_no_deja_procesos() {
    let api = [check("Pruebas", HANGS)];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    ws.verification().set_limit(Duration::from_secs(1));
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    let running = ws.pids();
    assert_eq!(ws.settled(0), failed("Pruebas", "api"));
    assert!(all_dead(&running));
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, "Falló: pasó de 10 minutos y se detuvo.");
}

/// De su terminal no se sabe qué hay escrito: no se le envía, y el motivo no afirma que haya algo.
#[test]
fn agente_sin_conversacion_dice_por_que_no_se_le_envia() {
    let tests = [check("Pruebas", "exit 1")];
    let mut ws = Agents::new(&["api"], &[("api", &tests)]);
    install(&ws.setup);
    let conversation = saved(&ws.root, Provider::Codex, "es");
    ws.harness = ws.setup.open_with(&conversation, &ws.root);
    click(&mut ws.harness, "Retomar");
    expect(
        &mut ws.harness,
        "Moneda en los pedidos. Codex, sin actividad, api",
    );
    ws.setup.order("api", "trabaja");
    expect(
        &mut ws.harness,
        "Moneda en los pedidos. Codex, trabajando, api",
    );
    ws.until("la huella inicial", |it| !it.is_looking());
    ws.write("api/a", "uno");
    ws.setup.order("api", "termina");
    click(&mut ws.harness, "Ver resultados");
    expect(
        &mut ws.harness,
        "A Codex no se le puede enviar desde aquí mientras está abierto: copia la salida y pégala en su terminal.",
    );
    assert!(!has(
        &ws.harness,
        "Hay algo escrito en la terminal del agente. Envíalo o bórralo antes de enviarle el fallo."
    ));
}
