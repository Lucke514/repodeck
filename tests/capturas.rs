//! Una imagen de cada pantalla y estado de la app, para compararlas con los tableros del diseño:
//! `cargo test --test capturas -- --ignored`
//!
//! Quedan en `target/capturas/`, con el nombre de su tablero.

mod comun;
#[path = "comun/releases.rs"]
#[expect(dead_code, reason = "aquí no se prueban los engaños ni las consultas")]
mod releases;

#[path = "capturas/actualizar.rs"]
mod actualizar;
#[path = "capturas/configurar.rs"]
mod configurar;
#[path = "capturas/crear.rs"]
mod crear;
#[path = "capturas/entrada.rs"]
mod entrada;
#[path = "capturas/github.rs"]
mod github;
#[path = "capturas/repo.rs"]
mod repo;
#[path = "capturas/revision.rs"]
mod revision;
#[path = "capturas/specs.rs"]
mod specs;
#[path = "capturas/taller.rs"]
mod taller;
#[path = "capturas/temas.rs"]
mod temas;
#[path = "capturas/verificaciones.rs"]
mod verificaciones;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_system_font_provider::SystemFontProvider;
use repodeck::app::{App, Environment};
use repodeck::core::profile::Profile;
use repodeck::core::sdd;
use repodeck::core::workspace::Workspace;

use comun::repos::{Remote, commit, put};
use comun::taller::Setup;
use comun::{Saved, git, on_screen, wait};

const SIZE: [f32; 2] = [1280.0, 800.0];
const BRANCH: &str = "feature/moneda";
const ENTITY: &str = "src/pedidos/pedido.entity.ts";
/// Lo que Claude Code informa de su modelo y de su contexto.
const DATA: &str = r#"datos {"model":{"id":"claude-opus-5-6","display_name":"Opus 5.6"},"effort":{"level":"high"},"context_window":{"used_percentage":42}}"#;

type Screen = Harness<'static, App>;

/// El tema es uno para todo el programa: quien lo cambia corre solo.
static THEME: RwLock<()> = RwLock::new(());

/// Para las capturas con el tema de siempre. Va primero en cada prueba: también la aísla de lo de
/// quien la corre.
fn usual() -> RwLockReadGuard<'static, ()> {
    comun::github::git_settings(true);
    THEME.read().unwrap_or_else(PoisonError::into_inner)
}

/// Para las que cambian de tema.
fn themed() -> RwLockWriteGuard<'static, ()> {
    comun::github::git_settings(true);
    THEME.write().unwrap_or_else(PoisonError::into_inner)
}

/// La app como se ve: con las fuentes del sistema, igual que la real.
fn open(saved: &Saved, root: Option<PathBuf>, environment: Environment) -> Screen {
    Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .wgpu()
        .allow_missing_glyphs()
        .build_eframe(|cc| {
            // Lo mismo que instala eframe en la app real.
            cc.egui_ctx
                .add_font_provider(Arc::new(SystemFontProvider::new()));
            cc.egui_ctx
                .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            App::with_environment(&cc.egui_ctx, Some(saved), root, environment)
        })
}

/// Guarda la pantalla como el tablero `name`, una vez que muestra `proof` y no queda nada leyendo.
fn shot(screen: &mut Screen, name: &str, proof: &str) {
    let ready = wait(|| {
        screen.step();
        let texts = on_screen(screen);
        let reading = |text: &String| text.contains("leyendo…") || text == "Leyendo los repos";
        texts.iter().any(|text| text.contains(proof)) && !texts.iter().any(reading)
    });
    assert!(
        ready,
        "{name}: falta «{proof}» entre {:#?}",
        on_screen(screen)
    );
    // Sin el puntero encima, que dejaría resaltado lo último que se pulsó.
    screen.event(egui::Event::PointerGone);
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(700) {
        screen.step();
        std::thread::sleep(Duration::from_millis(30));
    }
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/capturas");
    fs::create_dir_all(&folder).unwrap();
    // Lo que gira depende del reloj: todas se toman al empezar una vuelta. El reloj no retrocede,
    // o una ventana abierta después de la captura anterior saldría sin pintar.
    let now = screen.ctx.input(|input| input.time);
    screen.input_mut().time = Some(3600_f64.max(now.ceil() + 1.0));
    screen.step();
    let picture = screen.render().unwrap();
    screen.input_mut().time = None;
    picture.save(folder.join(format!("{name}.png"))).unwrap();
}

/// Pulsa lo primero cuyo nombre contiene `part`.
fn click_part(screen: &mut Screen, part: &str) {
    let found = wait(|| {
        screen.step();
        screen.query_all_by_label_contains(part).next().is_some()
    });
    assert!(found, "falta «{part}» entre {:#?}", on_screen(screen));
    screen.run_steps(3);
    screen
        .get_all_by_label_contains(part)
        .next()
        .unwrap()
        .click();
    screen.run_steps(3);
}

/// Los datos de quien ya pasó por la bienvenida, con su perfil.
fn ana() -> Saved {
    let mut saved = Saved::with_language("es");
    let profile = Profile {
        name: "Ana Rojas".into(),
        typed: true,
        login: Some("ana".into()),
        photo: None,
    };
    eframe::set_value(&mut saved, "profile", &profile);
    eframe::set_value(&mut saved, "workspaces_folder", &"~/workspaces");
    saved
}

/// El workspace del diseño: `api` y `web` en su rama, con su origen, y `landing` e `infra`.
struct Design {
    root: PathBuf,
    api: Remote,
    web: Remote,
}

/// Lo que dice la entidad de los pedidos, con este campo de más.
fn entity(field: &str) -> String {
    format!(
        "import {{ Column, Entity }} from 'typeorm';\n\n@Entity()\nexport class Pedido {{\n  \
         @Column()\n  total: number;\n{field}}}\n"
    )
}

/// Con los cambios de `api` y `web` todavía sin commit.
fn design(setup: &Setup) -> Design {
    let design = clean_design(setup);
    let field = "\n  @Column({ default: 'CLP' })\n  moneda: string;\n";
    put(&design.api.repo, ENTITY, &entity(field));
    put(
        &design.api.repo,
        "src/pedidos/moneda.ts",
        "export type Moneda = 'CLP' | 'USD';\n",
    );
    put(
        &design.web.repo,
        "app/pedidos/page.tsx",
        "<Total valor={pedido.total} moneda={pedido.moneda} />\n",
    );
    design
}

/// El mismo, con todo en commits.
fn clean_design(setup: &Setup) -> Design {
    setup.computer.quiet();
    let root = setup.workspace("mi-workspace", &["landing", "infra"]);
    let remote = |name: &str, file: &str, text: &str| {
        let origin = setup.dir.path().join("origenes").join(name);
        let remote = Remote::new(origin, root.join(name));
        git(&remote.repo, &["switch", "-qc", BRANCH]);
        fs::create_dir_all(remote.repo.join(file).parent().unwrap()).unwrap();
        put(&remote.repo, file, text);
        commit(&remote.repo, "feat: pedidos");
        git(&remote.repo, &["push", "-qu", "origin", BRANCH]);
        remote
    };
    let api = remote("api", ENTITY, &entity(""));
    let web = remote(
        "web",
        "app/pedidos/page.tsx",
        "<Total valor={pedido.total} />\n",
    );
    let manifest = "api u\nweb u\nlanding u\ninfra u\n";
    fs::write(root.join("workspace.repos"), manifest).unwrap();
    Design { root, api, web }
}

/// Le suma lo que trae un workspace nuevo, con SDD activado y sus carpetas.
fn with_template(root: &Path) {
    Workspace::create(root).unwrap();
    sdd::turn_on(root, sdd::DEFAULT, None).unwrap();
}

/// Escribe un archivo y las carpetas que le falten.
fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
