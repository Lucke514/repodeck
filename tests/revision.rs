//! «Cambios sin commit», de punta a punta: repos temporales, ni red ni cuentas.

mod comun;
#[path = "revision/envio.rs"]
mod envio;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use tempfile::TempDir;

use comun::github::Computer;
use comun::repos::{commit, put};
use comun::{Saved, app_with, click, expect, git, has, median_and_p95, on_screen, origin, wait};

struct Setup {
    computer: Computer,
    _dir: TempDir,
    root: PathBuf,
}

/// Un workspace con estos repos, cada uno con un commit.
fn setup(repos: &[&str]) -> Setup {
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ws");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let manifest: String = repos.iter().map(|repo| format!("{repo} u\n")).collect();
    fs::write(root.join("workspace.repos"), manifest).unwrap();
    fs::write(root.join("repos.sh"), "sleep 60\n").unwrap();
    for repo in repos {
        let repo = root.join(repo);
        origin(&repo);
        git(&repo, &["config", "user.name", "t"]);
        git(&repo, &["config", "user.email", "t@example.com"]);
    }
    Setup {
        computer,
        _dir: dir,
        root,
    }
}

impl Setup {
    fn path(&self, file: &str) -> PathBuf {
        let path = self.root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        path
    }

    fn put(&self, file: &str, text: &str) {
        fs::write(self.path(file), text).unwrap();
    }

    fn open_as(&self, language: &str) -> Harness<'static, App> {
        let environment = self.computer.environment();
        let saved = Saved::with_language(language);
        app_with(
            &saved,
            Some(self.root.clone()),
            [1280.0, 800.0],
            environment,
        )
    }

    fn open(&self) -> Harness<'static, App> {
        self.open_as("es")
    }

    /// Abre la app en la pantalla, con `files` archivos cambiados.
    fn review(&self, files: usize) -> Harness<'static, App> {
        let mut harness = self.open();
        click(&mut harness, &row(files));
        harness
    }
}

/// La fila de la barra lateral.
fn row(files: usize) -> String {
    match files {
        0 => "Cambios".to_owned(),
        1 => "Cambios. 1 archivo".to_owned(),
        files => format!("Cambios. {files} archivos"),
    }
}

fn found(harness: &Harness<'_, App>, part: &str) -> bool {
    on_screen(harness).iter().any(|text| text.contains(part))
}

fn expect_part(harness: &mut Harness<'_, App>, part: &str) {
    let shown = wait(|| {
        harness.step();
        found(harness, part)
    });
    assert!(shown, "falta «{part}» entre {:#?}", on_screen(harness));
}

fn expect_gone(harness: &mut Harness<'_, App>, part: &str) {
    let gone = wait(|| {
        harness.step();
        !found(harness, part)
    });
    assert!(gone, "sigue «{part}» entre {:#?}", on_screen(harness));
}

fn click_part(harness: &mut Harness<'_, App>, part: &str) {
    expect_part(harness, part);
    harness.run_steps(3);
    harness
        .get_all_by_label_contains(part)
        .next()
        .unwrap()
        .click();
    harness.run_steps(3);
}

fn is_focused(harness: &Harness<'_, App>, part: &str) -> bool {
    harness
        .query_all_by_label_contains(part)
        .any(|node| node.accesskit_node().is_focused())
}

fn press(harness: &mut Harness<'_, App>, key: Key) {
    harness.key_press(key);
    harness.run_steps(3);
}

/// Avanza con Tab hasta lo que contiene `part`.
fn tab_to(harness: &mut Harness<'_, App>, part: &str) {
    for _ in 0..80 {
        if is_focused(harness, part) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("Tab no llega a «{part}»: {:#?}", on_screen(harness));
}

fn write(harness: &mut Harness<'_, App>, text: &str) {
    expect(harness, "Comentario");
    harness.get_by_label("Comentario").type_text(text);
    harness.run_steps(3);
}

fn written(harness: &Harness<'_, App>) -> String {
    let field = harness.get_by_label("Comentario");
    field.accesskit_node().value().unwrap_or_default()
}

fn can_add(harness: &Harness<'_, App>) -> bool {
    let button = harness.get_by_label("Agregar comentario");
    !button.accesskit_node().is_disabled()
}

fn comment(harness: &mut Harness<'_, App>, line: &str, text: &str) {
    click_part(harness, line);
    write(harness, text);
    click(harness, "Agregar comentario");
}

/// Dónde está, de arriba abajo.
fn top(harness: &Harness<'_, App>, part: &str) -> f32 {
    harness
        .get_all_by_label_contains(part)
        .next()
        .unwrap()
        .rect()
        .top()
}

fn lines(count: usize) -> String {
    (1..=count).fold(String::new(), |mut text, n| {
        writeln!(text, "fila {n}.").unwrap();
        text
    })
}

#[test]
fn the_row_counts_every_file_without_commit_and_opens_the_screen() {
    let setup = setup(&["api", "web", "quieto"]);
    let mut harness = setup.open();
    expect(&mut harness, "Cambios");
    click(&mut harness, "Cambios");
    expect(&mut harness, "Todo está en commits");

    // Cambiado, preparado, borrado, renombrado y nuevos, también dentro de una carpeta nueva.
    let api = setup.root.join("api");
    put(&api, "a.txt", "1\n");
    put(&api, "b.txt", "1\n2\n3\n4\n5\n");
    put(&api, "c.txt", "c\n");
    put(&api, ".gitignore", "ignorado\n");
    commit(&api, "base");
    put(&api, "a.txt", "2\n");
    put(&api, "preparado.txt", "p\n");
    git(&api, &["add", "preparado.txt"]);
    fs::remove_file(api.join("c.txt")).unwrap();
    git(&api, &["mv", "b.txt", "otro.txt"]);
    put(&api, "ignorado", "x\n");
    setup.put("web/nueva/uno.txt", "1\n");
    setup.put("web/nueva/dos.txt", "2\n");

    expect(&mut harness, &row(6));
    expect(&mut harness, "en 6 archivos de 2 repos");
    expect(&mut harness, "+4");
    expect(&mut harness, "−2");
    expect_part(&mut harness, "api, main. +2 −2");
    expect_part(&mut harness, "web, main. +2 −0");
    for file in [
        "a.txt. +1 −1",
        "c.txt. +0 −1",
        "preparado.txt. +1 −0",
        "otro.txt. +0 −0",
    ] {
        expect(&mut harness, file);
    }
    expect(&mut harness, "nueva/dos.txt. +1 −0");
    assert!(!found(&harness, "ignorado. "), "{:#?}", on_screen(&harness));
    assert!(!found(&harness, "quieto, main."));

    // Fuera de la pantalla la fila sigue contando lo mismo.
    click(&mut harness, "Specs");
    harness.run_steps(3);
    expect(&mut harness, &row(6));
}

#[test]
fn it_follows_the_files_without_moving_what_is_being_read() {
    let setup = setup(&["api"]);
    setup.put("api/largo.txt", &lines(200));
    let mut harness = setup.review(1);
    expect_part(&mut harness, "+ fila 1.");
    let over = harness.get_by_label_contains("+ fila 5.").rect().center();
    harness.event(egui::Event::PointerMoved(over));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -1800.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(60);
    let before = top(&harness, "+ fila 100.");

    setup.put(
        "api/largo.txt",
        &format!("{}{}", "nueva\n".repeat(7), lines(200)),
    );
    let start = Instant::now();
    expect_part(&mut harness, "Comentar la línea 107: + fila 100.");
    let took = start.elapsed();
    assert!(took <= Duration::from_secs(5), "{took:?}");
    harness.run_steps(5);
    let after = top(&harness, "+ fila 100.");
    assert!((before - after).abs() < 1.0, "{before} → {after}");
}

#[test]
fn what_has_no_code_says_the_same_as_the_repo_view() {
    let setup = setup(&["api"]);
    setup.put("api/grande.txt", &"x".repeat(2 * 1024 * 1024));
    setup.put("api/largo.txt", &lines(6000));
    setup.put("api/logo.png", "\0\0\0");
    setup.put("api/raro.bin", "\0\0\0");
    let mut harness = setup.review(4);
    for (file, says) in [
        ("grande.txt. ", "Pesa 2,0 MB."),
        ("largo.txt. ", "Son 6.000 líneas."),
        ("logo.png. imagen", "Esta imagen es nueva"),
        ("raro.bin. binario", "Este archivo es nuevo"),
    ] {
        click_part(&mut harness, file);
        expect(&mut harness, says);
        expect(&mut harness, "Abrir en el editor");
    }
}

#[test]
fn a_repo_that_fails_or_has_conflicts_says_so_and_the_rest_is_still_listed() {
    let setup = setup(&["api", "choque", "roto"]);
    fs::write(
        setup.root.join("workspace.repos"),
        "api u\nchoque u\nroto u\nfalta u\n",
    )
    .unwrap();
    setup.put("api/nuevo.txt", "1\n");
    let repo = setup.root.join("choque");
    git(&repo, &["switch", "-qc", "otra"]);
    put(&repo, "README.md", "de otra\n");
    commit(&repo, "otra");
    git(&repo, &["switch", "-q", "main"]);
    put(&repo, "README.md", "de main\n");
    commit(&repo, "main");
    let merge = std::process::Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["merge", "-q", "otra"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    fs::write(setup.root.join("roto/.git/index"), "basura").unwrap();

    let mut harness = setup.open();
    click_part(&mut harness, "Cambios. ");
    expect(&mut harness, "nuevo.txt. +1 −0");
    expect_part(&mut harness, "error de git. ");
    assert!(found(&harness, "index"), "{:#?}", on_screen(&harness));
    assert!(!found(&harness, "falta, "), "{:#?}", on_screen(&harness));
    expect(&mut harness, "Hay archivos por resolver");
    click(&mut harness, "Ver choque");
    expect(&mut harness, "Pull desde otra rama");
}

#[test]
fn any_line_takes_a_comment_and_what_is_half_written_stays() {
    let setup = setup(&["api"]);
    let api = setup.root.join("api");
    put(&api, "a.txt", "igual\nvieja\n");
    commit(&api, "base");
    put(&api, "a.txt", "igual\nnueva\n");
    put(&api, "b.txt", "otra\n");
    let mut harness = setup.review(2);

    for line in [
        "Comentar la línea 1: igual",
        "Comentar la línea quitada 2: − vieja",
        "Comentar la línea 2: + nueva",
    ] {
        click_part(&mut harness, line);
        expect(&mut harness, "Cancelar");
        assert!(
            harness
                .get_by_label("Comentario")
                .accesskit_node()
                .is_focused()
        );
    }
    // Los cuadros en blanco no se amontonan.
    assert_eq!(harness.query_all_by_label("Cancelar").count(), 1);
    assert!(!can_add(&harness));
    write(&mut harness, "   ");
    assert!(!can_add(&harness));
    write(&mut harness, "a medias");
    assert!(can_add(&harness));

    click(&mut harness, "b.txt. +1 −0");
    expect_gone(&mut harness, "Agregar comentario");
    click(&mut harness, "a.txt. +1 −1");
    expect(&mut harness, "Agregar comentario");
    assert_eq!(written(&harness), "   a medias");
    // También al ir a otra pantalla y al salir del workspace.
    click(&mut harness, "Specs");
    click(&mut harness, "RepoDeck");
    click_part(&mut harness, "ws");
    click(&mut harness, &row(2));
    expect(&mut harness, "Agregar comentario");
    assert_eq!(written(&harness), "   a medias");

    click(&mut harness, "Cancelar");
    expect_gone(&mut harness, "Agregar comentario");
    assert!(is_focused(&harness, "+ nueva"));
}

#[test]
fn it_is_all_done_with_the_keyboard() {
    let setup = setup(&["api"]);
    setup.put("api/largo.txt", &lines(200));
    let mut harness = setup.review(1);
    expect_part(&mut harness, "+ fila 1.");

    // Las flechas desplazan el código.
    tab_to(&mut harness, "Código que cambió");
    let before = top(&harness, "+ fila 10.");
    press(&mut harness, Key::ArrowDown);
    harness.run_steps(30);
    assert!(top(&harness, "+ fila 10.") < before);
    press(&mut harness, Key::ArrowUp);
    harness.run_steps(30);

    // Con Tab se llega a cada línea, también a las que no se veían.
    tab_to(&mut harness, "+ fila 45.");
    press(&mut harness, Key::ArrowDown);
    assert!(is_focused(&harness, "+ fila 46."));
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Cancelar");
    write(&mut harness, "primero");
    tab_to(&mut harness, "Agregar comentario");
    press(&mut harness, Key::Enter);
    expect_part(&mut harness, "api/largo.txt:45. primero");
    expect_gone(&mut harness, "Cancelar");
    assert!(is_focused(&harness, "+ fila 45."));

    // Y un segundo en la misma línea, que se cancela.
    press(&mut harness, Key::Enter);
    write(&mut harness, "segundo");
    tab_to(&mut harness, "Cancelar");
    press(&mut harness, Key::Enter);
    expect_gone(&mut harness, "Agregar comentario");
    assert!(is_focused(&harness, "+ fila 45."));
    assert!(!found(&harness, "segundo"));
}

#[test]
fn comments_show_under_their_line_by_their_file_and_at_the_foot() {
    let setup = setup(&["api", "web"]);
    setup.put("api/src/pedidos/a.txt", &lines(200));
    setup.put("web/page.tsx", "pagina\n");
    let mut harness = setup.review(2);
    comment(&mut harness, "+ fila 3.", "cambia esto");
    comment(&mut harness, "+ fila 3.", "y esto");
    click(&mut harness, "page.tsx. +1 −0");
    comment(&mut harness, "+ pagina", "y aquí");

    expect(&mut harness, "src/pedidos/a.txt. +200 −0. 2 comentarios");
    expect(&mut harness, "page.tsx. +1 −0. 1 comentario");
    expect(&mut harness, "api/…/pedidos/a.txt:3. cambia esto");
    expect(&mut harness, "api/…/pedidos/a.txt:3. y esto");
    expect(&mut harness, "web/page.tsx:1. y aquí");
    // Bajo su línea, en el orden en que se agregaron.
    click(&mut harness, "api/…/pedidos/a.txt:3. y esto");
    expect(&mut harness, "cambia esto");
    assert!(is_focused(&harness, "+ fila 3."));
    let line = top(&harness, "+ fila 3.");
    let first = harness.get_by_label("cambia esto").rect().top();
    let second = harness.get_by_label("y esto").rect().top();
    assert!(line < first && first < second && second < top(&harness, "+ fila 4."));
}

#[test]
fn a_comment_moves_with_its_line_or_stays_at_the_foot() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "uno\ntotal\n");
    let mut harness = setup.review(1);
    comment(&mut harness, "+ total", "cambia");
    expect(&mut harness, "api/a.txt:2. cambia");

    setup.put("api/a.txt", "cero\nuno\ntotal\n");
    expect(&mut harness, "api/a.txt:3. cambia");
    // Sin su línea, queda al pie con el número que tenía.
    setup.put("api/a.txt", "cero\nuno\notra\n");
    expect_part(&mut harness, "+ otra");
    expect_gone(&mut harness, "Comentar la línea 3: + total");
    assert!(!has(&harness, "cambia"));
    expect(&mut harness, "api/a.txt:3. cambia. La línea cambió");
    setup.put("api/a.txt", "total\n");
    expect(&mut harness, "api/a.txt:1. cambia");
    expect(&mut harness, "cambia");
}

fn box_has_keyboard(harness: &Harness<'_, App>) -> bool {
    let field = harness.get_by_label("Comentario");
    field.accesskit_node().is_focused()
}

/// Gira la rueda sobre `over`, `points` hacia abajo.
fn scroll(harness: &mut Harness<'_, App>, over: &str, points: f32) {
    let over = harness.get_by_label_contains(over).rect().center();
    harness.event(egui::Event::PointerMoved(over));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -points),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(60);
}

#[test]
fn a_reread_keeps_the_open_box_and_its_keyboard() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "uno\ntotal\n");
    let mut harness = setup.review(1);
    click_part(&mut harness, "+ total");
    write(&mut harness, "a medias");

    setup.put("api/a.txt", "cero\nuno\ntotal\n");
    expect_part(&mut harness, "Comentar la línea 3: + total");
    harness.run_steps(5);
    assert_eq!(written(&harness), "a medias");
    assert!(box_has_keyboard(&harness));
    assert!(top(&harness, "+ total") < harness.get_by_label("Comentario").rect().top());
}

#[test]
fn a_box_with_text_stays_when_its_file_has_no_code_to_show() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "uno\ntotal\n");
    setup.put("api/b.txt", "otra\n");
    let mut harness = setup.review(2);
    click_part(&mut harness, "+ total");
    write(&mut harness, "a medias");

    // Muy largo: se explica y el cuadro sigue, con su línea encima.
    setup.put("api/a.txt", &lines(6000));
    expect(&mut harness, "Son 6.000 líneas.");
    harness.run_steps(5);
    assert_eq!(written(&harness), "a medias");
    assert!(box_has_keyboard(&harness));
    assert!(top(&harness, "+ total") < harness.get_by_label("Comentario").rect().top());

    // Con commit, ya no tiene cambios: la selección no salta y lo escrito sigue a mano.
    git(&setup.root.join("api"), &["add", "a.txt"]);
    git(&setup.root.join("api"), &["commit", "-qm", "a"]);
    expect(&mut harness, "No hay líneas que mostrar");
    harness.run_steps(5);
    assert_eq!(written(&harness), "a medias");
    assert!(box_has_keyboard(&harness));
    expect(&mut harness, "a.txt. limpio");

    // Desde otro archivo se puede volver.
    click(&mut harness, "b.txt. +1 −0");
    expect_gone(&mut harness, "Agregar comentario");
    click(&mut harness, "a.txt. limpio");
    expect(&mut harness, "Agregar comentario");
    assert_eq!(written(&harness), "a medias");

    // Al agregarlo, vuelve la selección de siempre y el teclado va al código.
    click(&mut harness, "Agregar comentario");
    expect_part(&mut harness, "api/a.txt:2. a medias");
    expect_part(&mut harness, "+ otra");
    expect_gone(&mut harness, "a.txt. limpio");
    harness.run_steps(3);
    assert!(is_focused(&harness, "Código que cambió"));
}

#[test]
fn a_comment_at_the_foot_shows_its_file_even_without_changes() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "uno\ntotal\n");
    setup.put("api/b.txt", "otra\n");
    let mut harness = setup.review(2);
    comment(&mut harness, "+ total", "cambia");
    click(&mut harness, "b.txt. +1 −0");
    git(&setup.root.join("api"), &["add", "a.txt"]);
    git(&setup.root.join("api"), &["commit", "-qm", "a"]);
    expect(&mut harness, &row(1));

    click_part(&mut harness, "api/a.txt:2. cambia");
    expect(&mut harness, "No hay líneas que mostrar");
    expect(&mut harness, "a.txt. limpio. 1 comentario");
    expect(&mut harness, "cambia");
    // Con su línea original encima.
    assert!(top(&harness, "+ total") < harness.get_by_label("cambia").rect().top());
    assert!(!found(&harness, "+ otra"));

    // Al elegir otro, deja de listarse.
    click(&mut harness, "b.txt. +1 −0");
    expect_gone(&mut harness, "a.txt. limpio");
}

#[test]
fn the_box_survives_being_scrolled_out_of_view_while_writing() {
    let setup = setup(&["api"]);
    setup.put("api/largo.txt", &lines(200));
    let mut harness = setup.review(1);
    click_part(&mut harness, "+ fila 3.");
    write(&mut harness, "a medias");

    scroll(&mut harness, "+ fila 5.", 2500.0);
    // La línea y su cuadro quedaron arriba de la ventana.
    assert!(top(&harness, "+ fila 3.") < 0.0);
    assert_eq!(written(&harness), "a medias");
    assert!(box_has_keyboard(&harness));
    harness.event(egui::Event::Text(" y más".to_owned()));
    harness.run_steps(3);
    assert_eq!(written(&harness), "a medias y más");
}

#[test]
fn the_keyboard_follows_its_line_when_the_file_changes() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "uno\ndos\ntres\n");
    let mut harness = setup.review(1);
    expect_part(&mut harness, "+ uno");
    tab_to(&mut harness, "+ dos");

    setup.put("api/a.txt", "cero\nuno\ndos\ntres\n");
    expect_part(&mut harness, "Comentar la línea 3: + dos");
    harness.run_steps(3);
    assert!(is_focused(&harness, "+ dos"), "{:#?}", on_screen(&harness));

    // Sin su línea, pasa al código, no a la que quedó con su número.
    setup.put("api/a.txt", "cero\nuno\notra\ntres\n");
    expect_part(&mut harness, "+ otra");
    harness.run_steps(3);
    assert!(is_focused(&harness, "Código que cambió"));
}

#[test]
fn what_was_asked_to_be_shown_is_tried_only_once() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "uno\ntotal\ntres\n");
    let mut harness = setup.review(1);
    comment(&mut harness, "+ total", "cambia");
    click_part(&mut harness, "+ tres");
    write(&mut harness, "a medias");

    setup.put("api/a.txt", "uno\n");
    expect_gone(&mut harness, "+ total");
    // La línea ya no está: el teclado va a la más cercana.
    let gone = "api/a.txt:2. cambia. La línea cambió";
    click(&mut harness, gone);
    assert!(is_focused(&harness, "+ uno"));
    // Lo mismo al cancelar un cuadro cuya línea cambió.
    click(&mut harness, "Cancelar");
    assert!(is_focused(&harness, "+ uno"));

    // Si vuelve, no se lleva el teclado.
    tab_to(&mut harness, gone);
    setup.put("api/a.txt", "uno\ntotal\ntres\n");
    expect_part(&mut harness, "+ total");
    harness.run_steps(5);
    assert!(is_focused(&harness, "api/a.txt:2. cambia"));
}

#[test]
fn a_failure_of_git_keeps_the_code_and_the_box() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "total\n");
    let mut harness = setup.review(1);
    click_part(&mut harness, "+ total");
    write(&mut harness, "a medias");

    fs::write(setup.root.join("api/.git/index"), "basura").unwrap();
    expect_part(&mut harness, "error de git. ");
    harness.run_steps(5);
    expect_part(&mut harness, "a.txt. +1 −0");
    expect_part(&mut harness, "Comentar la línea 1: + total");
    assert_eq!(written(&harness), "a medias");
    assert!(box_has_keyboard(&harness));
}

#[test]
fn what_is_being_read_does_not_jump_among_repeated_lines() {
    let setup = setup(&["api"]);
    let text = (1..=200).fold(String::new(), |mut text, n| {
        if n % 10 == 0 {
            writeln!(text, "fila {n}.").unwrap();
        } else {
            text.push_str("}\n");
        }
        text
    });
    setup.put("api/a.txt", &text);
    let mut harness = setup.review(1);
    expect_part(&mut harness, "Comentar la línea 1: + }");
    scroll(&mut harness, "Comentar la línea 5: + }", 1840.0);
    let before = top(&harness, "+ fila 100.");

    setup.put("api/a.txt", &format!("{}{text}", "nueva\n".repeat(7)));
    expect_part(&mut harness, "Comentar la línea 107: + fila 100.");
    harness.run_steps(5);
    let after = top(&harness, "+ fila 100.");
    assert!((before - after).abs() < 1.0, "{before} → {after}");
}

#[test]
fn shift_tab_reaches_every_comment_at_the_foot() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", &lines(8));
    let mut harness = setup.review(1);
    for n in 1..=8 {
        comment(&mut harness, &format!("+ fila {n}."), &format!("nota {n}"));
    }
    tab_to(&mut harness, "api/a.txt:8. nota 8");
    harness.run_steps(30);
    for n in (1..8).rev() {
        // Antes de la fila, sus dos botones.
        for part in [
            format!("Quitar: api/a.txt:{n}"),
            format!("Cambiar: api/a.txt:{n}"),
            format!("api/a.txt:{n}. nota {n}"),
        ] {
            harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
            harness.run_steps(30);
            assert!(is_focused(&harness, &part), "no llega a «{part}»");
        }
    }
}

#[test]
fn the_row_keeps_the_latest_number_on_leaving_the_screen() {
    let setup = setup(&["api"]);
    setup.put("api/a.txt", "1\n");
    let mut harness = setup.review(1);
    setup.put("api/b.txt", "2\n");
    expect(&mut harness, &row(2));
    click(&mut harness, "Specs");
    harness.run_steps(3);
    assert!(has(&harness, &row(2)), "{:#?}", on_screen(&harness));
}

#[test]
#[ignore = "medición: cargo test --release --test revision -- --ignored --nocapture cuadro"]
fn cuadro_con_20_repos_y_500_archivos() {
    let names: Vec<_> = (0..20).map(|n| format!("repo{n:02}")).collect();
    let repos: Vec<_> = names.iter().map(String::as_str).collect();
    let setup = setup(&repos);
    for repo in &names {
        for file in 0..25 {
            let file = format!("{repo}/src/{file:02}.txt");
            setup.put(Path::new(&file).to_str().unwrap(), &lines(200));
        }
    }
    let mut harness = setup.review(500);
    expect_part(&mut harness, "+ fila 1.");
    expect(&mut harness, "en 500 archivos de 20 repos");
    // Con comentarios a la vista, que es cuando más se dibuja.
    for n in 1..=4 {
        comment(&mut harness, &format!("+ fila {n}."), "cambia");
    }
    measure(&mut harness);
}

/// Mide 300 cuadros completos: armarlos y convertirlos en triángulos.
fn measure(harness: &mut Harness<'_, App>) {
    let times: Vec<_> = (0..300)
        .map(|_| {
            let start = Instant::now();
            harness.step();
            let shapes = harness.output().shapes.clone();
            harness
                .ctx
                .tessellate(shapes, harness.ctx.pixels_per_point());
            start.elapsed()
        })
        .collect();
    let (median, p95) = median_and_p95(times);
    println!("cuadro: mediana {median:?}, p95 {p95:?}");
    assert!(p95 < Duration::from_millis(16), "{p95:?}");
}

#[test]
#[ignore = "medición: cargo test --release --test revision -- --ignored --nocapture cuadro"]
fn cuadro_con_5000_lineas_y_50_comentarios() {
    let setup = setup(&["api"]);
    setup.put("api/largo.txt", &lines(5000));
    let mut harness = setup.review(1);
    expect_part(&mut harness, "+ fila 1.");
    click_part(&mut harness, "+ fila 1.");
    for n in 1..=50 {
        write(&mut harness, "cambia");
        click(&mut harness, "Agregar comentario");
        if n < 50 {
            press(&mut harness, Key::ArrowDown);
            press(&mut harness, Key::Enter);
        }
    }
    expect_part(&mut harness, "api/largo.txt:1. cambia");
    measure(&mut harness);
}
