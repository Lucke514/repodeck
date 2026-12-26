//! Publicar el workspace de punta a punta, con un GitHub de mentira.

mod comun;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use eframe::egui::{Event, Key, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::core::workspace::Workspace;

use comun::github::Computer;
use comun::{Saved, app_with, click, contents, expect, git, has, on_screen, origin, wait};

const SIZE: [f32; 2] = [1200.0, 900.0];

fn open(computer: &Computer, root: Option<&Path>) -> Harness<'static, App> {
    let saved = Saved::with_language("es");
    let root = root.map(Path::to_owned);
    let harness = app_with(&saved, root, SIZE, computer.environment());
    // La flecha de los commits por subir sale de una fuente del sistema.
    let policy = eframe::egui::MissingGlyphPolicy::Tofu;
    harness.ctx.set_missing_glyph_policy(policy);
    harness
}

/// Lo que responde git en esa carpeta.
fn read(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn folder(computer: &Computer, name: &str) -> PathBuf {
    let path = computer.path(name);
    fs::create_dir(&path).unwrap();
    path.canonicalize().unwrap()
}

/// Un workspace que se crea desde el inicio, con su primer commit.
fn create<'a>(computer: &Computer, root: &Path) -> Harness<'a, App> {
    let mut harness = open(computer, None);
    computer.will_pick(root);
    click(&mut harness, "Usar una carpeta");
    expect(&mut harness, "Solo en este computador");
    assert!(wait(|| {
        harness.step();
        read(root, &["rev-list", "--count", "HEAD"]) == "1"
    }));
    harness
}

fn remote(computer: &Computer, name: &str) -> PathBuf {
    computer.path("remotes").join(format!("{name}.git"))
}

fn uploaded(computer: &Computer, name: &str) -> Vec<String> {
    let files = read(
        &remote(computer, name),
        &["ls-tree", "-r", "--name-only", "main"],
    );
    files.lines().map(str::to_owned).collect()
}

fn enabled(harness: &Harness<'_, App>, label: &str) -> bool {
    !harness.get_by_label(label).accesskit_node().is_disabled()
}

fn choose_owner(harness: &mut Harness<'_, App>, owner: &str) {
    // El selector de idioma, al pie de la barra, también es una lista.
    let owners = |harness: &Harness<'_, App>| {
        harness
            .get_all_by_role(Role::ComboBox)
            .find(|node| node.value().is_some_and(|value| value.contains('(')))
            .unwrap()
            .click();
    };
    harness.run_steps(8);
    owners(harness);
    harness.run_steps(3);
    click(harness, owner);
}

#[test]
fn a_new_workspace_is_in_git_and_nothing_leaves_the_computer() {
    let computer = Computer::signed_in();
    let root = folder(&computer, "mi-workspace");
    fs::write(root.join("notas.md"), "mías").unwrap();
    let harness = create(&computer, &root);
    let committed = read(&root, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(committed.contains("CLAUDE.md") && committed.contains("workspace.repos"));
    assert!(!committed.contains("notas.md"));
    assert_eq!(read(&root, &["branch", "--show-current"]), "main");
    assert_eq!(read(&root, &["remote"]), "");
    let calls = computer.calls();
    assert!(
        !calls.contains("push") && !calls.contains("POST"),
        "{calls}"
    );
    drop(harness);
}

#[test]
fn publishing_uploads_what_is_in_the_list_to_an_organization() {
    let computer = Computer::signed_in();
    let root = folder(&computer, "mi-workspace");
    let mut harness = create(&computer, &root);
    let mut workspace = Workspace::open(&root).unwrap();
    workspace
        .add_repo("https://github.com/acme/api.git", "")
        .unwrap();
    origin(&root.join("api"));
    fs::write(root.join(".env"), "CLAVE=1").unwrap();
    fs::write(root.join("notas.md"), "x").unwrap();
    fs::write(root.join("borrador.md"), "x").unwrap();
    click(&mut harness, "Refrescar");

    click(&mut harness, "Publicar");
    expect(&mut harness, "Publicar mi-workspace en GitHub");
    expect(&mut harness, ".env");
    harness.run_steps(8);
    // Lo que parece un secreto viene desmarcado, y los repos clonados no están.
    let on = |harness: &Harness<'_, App>, label: &str| {
        let node = harness.get_by_label(label);
        node.accesskit_node().toggled() == Some(eframe::egui::accesskit::Toggled::True)
    };
    assert!(!on(&harness, ".env") && on(&harness, "notas.md"));
    assert!(!on_screen(&harness).iter().any(|text| text.contains("api/")));
    assert!(on(&harness, "Privado") && !on(&harness, "Público"));
    click(&mut harness, "borrador.md");
    choose_owner(&mut harness, "acme (organización)");
    click(&mut harness, "Publicar como privado");
    expect(&mut harness, "Privado en acme");
    expect(&mut harness, "limpio");

    let files = uploaded(&computer, "acme/mi-workspace");
    for name in ["CLAUDE.md", "workspace.repos", "notas.md", ".gitignore"] {
        assert!(
            files.contains(&name.to_owned()),
            "falta {name} en {files:?}"
        );
    }
    assert!(
        !files
            .iter()
            .any(|file| { file.starts_with("api") || file == ".env" || file == "borrador.md" })
    );
    let private = fs::read_to_string(remote(&computer, "acme/mi-workspace").join("private"));
    assert_eq!(private.unwrap().trim(), "true");
    let ignored = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(ignored.contains("/.env\n") && ignored.contains("/borrador.md\n"));
    assert_eq!(
        read(&root, &["remote", "get-url", "origin"]),
        "https://github.com/acme/mi-workspace.git"
    );
    // La configuración global no cambió.
    assert!(!computer.calls().contains("setup-git"));

    // Después, la app solo muestra lo que falta subir.
    let head = read(&root, &["rev-parse", "HEAD"]);
    let mut workspace = Workspace::open(&root).unwrap();
    workspace.add_repo("https://x/o/web.git", "").unwrap();
    click(&mut harness, "Refrescar");
    expect(&mut harness, "2 cambios");
    git(&root, &["commit", "-qam", "agrego web"]);
    click(&mut harness, "Refrescar");
    expect(&mut harness, "↑1");
    assert_ne!(read(&root, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        read(
            &remote(&computer, "acme/mi-workspace"),
            &["rev-parse", "main"]
        ),
        head
    );
}

#[test]
fn public_needs_an_explicit_confirmation_every_time() {
    let computer = Computer::signed_in();
    let root = folder(&computer, "abierto");
    let mut harness = create(&computer, &root);
    let mut workspace = Workspace::open(&root).unwrap();
    for name in ["api", "web"] {
        let url = format!("https://github.com/acme/{name}.git");
        workspace.add_repo(&url, "").unwrap();
    }
    click(&mut harness, "Refrescar");
    click(&mut harness, "Publicar");
    click(&mut harness, "Público");
    expect(
        &mut harness,
        "Cualquiera podrá ver los nombres y las urls de tus 2 repos, tu CLAUDE.md, los ajustes de \
         Claude Code con sus variables de entorno, las skills, los subagentes, los scripts y las \
         specs.",
    );
    assert!(!enabled(&harness, "Publicar como público"));
    click(&mut harness, "Entiendo y lo quiero público");
    assert!(enabled(&harness, "Publicar como público"));
    // Volver atrás pide confirmar de nuevo.
    click(&mut harness, "Privado");
    click(&mut harness, "Público");
    assert!(!enabled(&harness, "Publicar como público"));
    harness.get_by_label("Publicar como público").click();
    harness.run_steps(5);
    assert!(!computer.calls().contains("POST"));

    click(&mut harness, "Entiendo y lo quiero público");
    click(&mut harness, "Publicar como público");
    expect(&mut harness, "Público en ana");
    assert!(computer.calls().contains("private=false"));
}

#[test]
fn a_taken_name_and_a_refusal_leave_everything_as_it_was() {
    let computer = Computer::signed_in();
    computer.set("no-public", true);
    let taken = remote(&computer, "ana/mi-workspace");
    origin(&taken);
    let before = contents(&taken);
    let root = folder(&computer, "mi-workspace");
    let mut harness = create(&computer, &root);
    click(&mut harness, "Publicar");
    click(&mut harness, "Publicar como privado");
    expect(
        &mut harness,
        "ana ya tiene un repo con ese nombre. Elige otro; no tocamos el que existe.",
    );
    assert_eq!(contents(&taken), before);
    assert_eq!(read(&root, &["remote"]), "");

    choose_owner(&mut harness, "acme (organización)");
    click(&mut harness, "Público");
    click(&mut harness, "Entiendo y lo quiero público");
    click(&mut harness, "Publicar como público");
    click(&mut harness, "Hacerlo privado");
    assert_eq!(read(&root, &["remote"]), "");
    click(&mut harness, "Publicar como privado");
    expect(&mut harness, "Privado en acme");
}

#[test]
fn nothing_goes_up_with_the_wrong_visibility() {
    let computer = Computer::signed_in();
    computer.set("wrong-visibility", true);
    let root = folder(&computer, "ws");
    let mut harness = create(&computer, &root);
    click(&mut harness, "Publicar");
    click(&mut harness, "Publicar como privado");
    expect(
        &mut harness,
        "GitHub creó el repo con otra visibilidad, así que no subimos nada. Revísalo en GitHub y \
         elige otro nombre aquí.",
    );
    assert!(!computer.calls().contains(" push "));
    assert!(uploaded(&computer, "ana/ws").is_empty());
}

#[test]
fn a_failed_upload_is_retried_on_the_same_repo() {
    let computer = Computer::signed_in();
    computer.set("push-fails", true);
    let root = folder(&computer, "ws");
    let mut harness = create(&computer, &root);
    click(&mut harness, "Publicar");
    click(&mut harness, "Publicar como privado");
    expect(&mut harness, "Falta subir tus archivos");
    click(&mut harness, "Más tarde");
    expect(&mut harness, "Creado, sin subir");

    // Sigue pendiente al abrir la app otro día.
    let mut harness = open(&computer, Some(&root));
    expect(&mut harness, "Creado, sin subir");
    computer.set("push-fails", false);
    click(&mut harness, "Reintentar");
    expect(&mut harness, "limpio");
    assert!(!has(&harness, "Creado, sin subir"));
    assert_eq!(computer.calls().matches("--method POST").count(), 1);
    assert!(uploaded(&computer, "ana/ws").contains(&"CLAUDE.md".to_owned()));
}

#[test]
fn a_secret_already_in_a_commit_blocks_publishing() {
    let computer = Computer::signed_in();
    let root = folder(&computer, "ws");
    let harness = create(&computer, &root);
    drop(harness);
    fs::write(root.join(".env"), "CLAVE=1").unwrap();
    git(&root, &["add", ".env"]);
    git(&root, &["commit", "-qm", "sin querer"]);

    let mut harness = open(&computer, Some(&root));
    click(&mut harness, "Publicar");
    expect(
        &mut harness,
        "Desmarcar no basta: ya está en un commit y se publicaría igual. Hay que sacarlo de la \
         historia antes: .env",
    );
    expect(
        &mut harness,
        "Este workspace ya usaba Git: se publica también 1 commit anterior.",
    );
    assert!(!enabled(&harness, "Publicar como privado"));
    click(&mut harness, "Resolverlo con Claude");
    assert!(wait(|| {
        harness.step();
        let calls = computer.calls();
        calls.contains("Ayúdame a sacar estos archivos") && calls.contains(": .env")
    }));
    assert!(!computer.calls().contains("POST"));

    // Si la persona decide que puede ir, lo marca.
    click(&mut harness, "Publicar");
    click(&mut harness, ".env");
    assert!(enabled(&harness, "Publicar como privado"));
}

#[test]
fn an_expired_session_asks_to_connect_and_goes_on() {
    let computer = Computer::new();
    let root = folder(&computer, "ws");
    let mut harness = create(&computer, &root);
    click(&mut harness, "Publicar");
    expect(&mut harness, "Conecta tu GitHub para publicar");
    click(&mut harness, "Conectar con GitHub");
    expect(&mut harness, "Copiar código");
    harness.run_steps(3);
    harness.key_press(Key::Enter);
    click(&mut harness, "Publicar como privado");
    expect(&mut harness, "Privado en ana");
}

#[test]
fn existing_folders_are_respected() {
    let computer = Computer::signed_in();
    // Uno con remoto propio no ofrece publicarse.
    let root = folder(&computer, "con-remoto");
    Workspace::create(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(
        &root,
        &["remote", "add", "origin", "https://gitlab.com/o/ws.git"],
    );
    let mut harness = open(&computer, Some(&root));
    expect(&mut harness, "Conectado a otro servidor");
    assert!(!has(&harness, "Publicar"));

    // Uno sin Git funciona igual, y se inicia solo si la persona quiere.
    let root = folder(&computer, "sin-git");
    Workspace::create(&root).unwrap();
    let before = contents(&root);
    let mut harness = open(&computer, Some(&root));
    expect(&mut harness, "Todavía no usa Git");
    harness.run_steps(10);
    assert_eq!(contents(&root), before);
    click(&mut harness, "Iniciar Git");
    expect(&mut harness, "Solo en este computador");
    assert!(root.join(".git").exists());
    assert_eq!(read(&root, &["rev-list", "--all", "--count"]), "0");
    click(&mut harness, "Publicar");
    click(&mut harness, "Publicar como privado");
    expect(&mut harness, "Privado en ana");
    assert!(uploaded(&computer, "ana/sin-git").contains(&"workspace.repos".to_owned()));
}

#[test]
fn a_folder_inside_another_repo_is_announced_first() {
    let computer = Computer::signed_in();
    let outer = folder(&computer, "otro-repo");
    origin(&outer);
    let inside = outer.join("ws");
    fs::create_dir(&inside).unwrap();
    let head = fs::read(outer.join(".git/index")).unwrap();
    let mut harness = open(&computer, None);
    computer.will_pick(&inside);
    click(&mut harness, "Usar una carpeta");
    expect(&mut harness, "Esta carpeta está dentro de otro repo");
    click(&mut harness, "Cancelar");
    assert!(contents(&inside).is_empty());

    computer.will_pick(&inside);
    click(&mut harness, "Usar una carpeta");
    click(&mut harness, "Crear aquí igual");
    expect(&mut harness, "Solo en este computador");
    assert!(inside.join(".git").exists());
    assert_eq!(fs::read(outer.join(".git/index")).unwrap(), head);
}

#[test]
fn publishing_works_with_the_keyboard_alone() {
    let computer = Computer::signed_in();
    let root = folder(&computer, "ws");
    let mut harness = create(&computer, &root);
    fs::write(root.join("zfuera.md"), "x").unwrap();
    click(&mut harness, "Abrir una terminal en el workspace");
    expect(&mut harness, "Cerrar");
    let press = |harness: &mut Harness<'_, App>, key| {
        harness.key_press(key);
        harness.run_steps(3);
    };
    harness.get_by_label("Publicar").focus();
    harness.run_steps(2);
    press(&mut harness, Key::Enter);
    expect(&mut harness, "CLAUDE.md");
    harness.run_steps(3);
    let focused = |harness: &Harness<'_, App>| {
        harness
            .root()
            .children_recursive()
            .find(|node| node.accesskit_node().is_focused())
            .map(|node| {
                let node = node.accesskit_node();
                node.label().or(node.value()).unwrap_or_default()
            })
            .unwrap_or_default()
    };
    let tab_to = |harness: &mut Harness<'_, App>, label: &str| {
        for _ in 0..25 {
            if focused(harness) == label {
                return;
            }
            press(harness, Key::Tab);
        }
        panic!(
            "no se llega a «{label}» con Tab, foco en «{}»",
            focused(harness)
        );
    };
    // Parte en el nombre.
    harness.event(Event::Text("-nuevo".into()));
    harness.run_steps(2);
    tab_to(&mut harness, "Público");
    press(&mut harness, Key::Space);
    tab_to(&mut harness, "Entiendo y lo quiero público");
    press(&mut harness, Key::Space);
    // Está más abajo de lo que se ve: la lista baja con el foco.
    tab_to(&mut harness, "zfuera.md");
    press(&mut harness, Key::Space);
    tab_to(&mut harness, "Publicar como público");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Público en ana");
    let files = uploaded(&computer, "ana/ws-nuevo");
    assert!(files.contains(&"CLAUDE.md".to_owned()) && !files.contains(&"zfuera.md".to_owned()));

    // El teclado vuelve a la terminal.
    harness.run_steps(3);
    harness.event(Event::Text("touch llegó".into()));
    harness.key_press(Key::Enter);
    assert!(wait(|| {
        harness.step();
        root.join("llegó").exists()
    }));
}

#[test]
fn unsaved_changes_are_decided_before_publishing() {
    let computer = Computer::signed_in();
    let root = folder(&computer, "ws");
    let mut harness = create(&computer, &root);
    click(&mut harness, "Configurar");
    click(&mut harness, "No incluir");
    click(&mut harness, "Publicar");
    click(&mut harness, "Guardar y cerrar");
    let settings = fs::read_to_string(root.join(".claude/settings.json")).unwrap();
    assert!(settings.contains("\"sessionUrl\": false"));
    assert!(!has(&harness, "Publicar ws en GitHub"));
    click(&mut harness, "Publicar");
    expect(&mut harness, "Publicar ws en GitHub");
}
