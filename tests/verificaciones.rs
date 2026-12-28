//! Las verificaciones de cada repo, con repos y procesos de verdad.

mod comun;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use comun::github::{Computer, git_settings};
use comun::inicio::saved_with;
use comun::{app_with, click, git, has, origin, wait};
use eframe::egui::Context;
use repodeck::core::checks::{self, Check, Checks, Mistake};
use repodeck::core::profile::Profile;
use repodeck::services::accepted_checks::{AcceptedChecks, State, Unknown};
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
    fingerprint::read(repo, LIMIT).unwrap()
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
    // Límite conocido: lo de adentro se verifica por el submódulo, no por quien lo contiene.
    assert_eq!(huella(&repo), outer);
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
fn huella_no_se_sabe_con_un_repo_anidado() {
    let dir = temp();
    let repo = repo(dir.path());
    let nested = repo.join("dentro");
    origin(&nested);
    assert_eq!(fingerprint::read(&repo, LIMIT), None, "sin agregar");
    git(&repo, &["add", "-A"]);
    assert_eq!(fingerprint::read(&repo, LIMIT), None, "ya agregado");
    git(&repo, &["rm", "-q", "-f", "--cached", "dentro"]);
    fs::remove_dir_all(nested.join(".git")).unwrap();
    git(&nested, &["init", "-q"]);
    assert_eq!(fingerprint::read(&repo, LIMIT), None, "sin commits");

    assert_eq!(fingerprint::read(dir.path(), LIMIT), None, "no es un repo");
    let folder = repo.join("sin-clonar");
    fs::create_dir(&folder).unwrap();
    assert_eq!(fingerprint::read(&folder, LIMIT), None, "no está clonado");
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
    assert_eq!(fingerprint::read(&repo, LIMIT), None, "un archivo");
    mode(&file, 0o644);
    mode(&folder, 0o000);
    let found = fingerprint::read(&repo, LIMIT);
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
    let found = fingerprint::read(&repo, Duration::from_secs(5));
    fs::remove_file(gate).unwrap();
    assert_eq!(found, None);
    let objects = PathBuf::from(fs::read_to_string(seen).unwrap());
    assert!(!objects.parent().unwrap().exists());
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
        let text = fs::read_to_string(self.dir.path().join(name)).unwrap_or_default();
        let pids: Vec<i32> = text
            .split_whitespace()
            .map(|pid| pid.parse().unwrap())
            .collect();
        assert_eq!(pids.len(), 2, "no se anotaron los procesos: {text}");
        pids
    }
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
    click(&mut app, "Borrar mis datos de este computador");
    click(&mut app, "Borrar mis datos");
    assert!(wait(|| {
        app.step();
        has(&app, "Empezar") || has(&app, "Get started")
    }));
    assert!(!accepted.path().exists());
}
