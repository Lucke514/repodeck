//! Las verificaciones: configurarlas, aceptarlas y ver qué pasó.

use std::fs;
use std::path::Path;

use eframe::egui;
use egui_kittest::kittest::Queryable;
use repodeck::core::checks::{self, Check, Checks};
use repodeck::services::accepted_checks::AcceptedChecks;

use super::comun::taller::{Setup, sample, talk};
use super::comun::{click, expect, git, start_agent, wait};
use super::{Design, SIZE, Screen, ana, design, open, shot, themed};

const MONEDA: &str = "Moneda en los pedidos";
/// La ventana más chica.
const NARROW: [f32; 2] = [760.0, 460.0];

/// La pantalla `name`, y además en la ventana más chica y en inglés. `proofs` es lo que muestra en
/// español y en inglés.
fn shots(screen: &mut Screen, name: &str, [es, en]: [&str; 2]) {
    let variants = [
        ("es", es, "", SIZE),
        ("es", es, "-760", NARROW),
        ("en", en, "-en", SIZE),
        ("en", en, "-en-760", NARROW),
    ];
    for (language, proof, suffix, size) in variants {
        rust_i18n::set_locale(language);
        screen.set_size(size.into());
        screen.run_steps(3);
        shot(screen, &format!("{name}{suffix}"), proof);
    }
    rust_i18n::set_locale("es");
    screen.set_size(SIZE.into());
    screen.run_steps(3);
}

/// Un `npm` de mentira: lo que escribe y cómo termina depende de dónde corre.
const NPM: &str = r#"
case "$(basename "$PWD") $*" in
"api test")
    [ -e ../pasa ] && exit 0
    for i in $(seq 1 40); do echo "  PASS  src/modulo$i/servicio.spec.ts"; done
    cat <<'FIN'
  FAIL  src/pedidos/pedido.controller.spec.ts
  ● PedidoController › crea un pedido con moneda

    expect(received).toEqual(expected)

    Expected: "CLP"
    Received: undefined

      41 |     const pedido = await controller.crear({ total: 1200 });
    > 42 |     expect(pedido.moneda).toEqual('CLP');
         |                           ^

    at src/pedidos/pedido.controller.spec.ts:42:27

Test Suites: 1 failed, 17 passed, 18 total
Tests:       1 failed, 212 passed, 213 total
Time:        39.8 s
FIN
    exit 1 ;;
"api run lint")
    printf '> api@1.4.0 lint\n> eslint "src/**/*.ts" --max-warnings 0\n\n'
    for dir in clientes envios facturas pagos pedidos; do echo "Linting src/$dir …"; done
    while [ -e ../freno ]; do sleep 0.05; done ;;
"web test") while [ -e ../freno-web ]; do sleep 0.05; done; echo ok ;;
*) echo ok ;;
esac
"#;

fn list(all: &[(&str, &str)]) -> Vec<Check> {
    all.iter()
        .map(|(name, command)| Check {
            name: (*name).to_owned(),
            command: (*command).to_owned(),
        })
        .collect()
}

fn api() -> Vec<Check> {
    list(&[
        ("Pruebas", "npm test"),
        ("Lint", "npm run lint"),
        ("Tipos", "npm run typecheck"),
    ])
}

fn web() -> Vec<Check> {
    list(&[("Pruebas", "npm test"), ("Compilar", "npm run build")])
}

struct Scene {
    setup: Setup,
    design: Design,
}

impl Scene {
    fn new() -> Self {
        let setup = Setup::new();
        setup.computer.program("npm", NPM);
        let design = design(&setup);
        Self { setup, design }
    }

    fn declare(&self, declared: &[(&str, Vec<Check>)]) {
        let repos = declared.iter();
        let repos = repos.map(|(repo, list)| ((*repo).to_owned(), list.clone()));
        let checks = Checks {
            repos: repos.collect(),
        };
        let path = self.design.root.join(checks::PATH);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, checks::edited(None, &checks).unwrap()).unwrap();
    }

    fn accept(&self, declared: &[(&str, Vec<Check>)]) {
        let accepted = AcceptedChecks::new(self.setup.computer.path("datos"));
        for (repo, list) in declared {
            accepted.accept(&self.design.root, repo, list).unwrap();
        }
    }

    fn open(&self) -> Screen {
        let environment = self.setup.computer.environment();
        open(&ana(), Some(self.design.root.clone()), environment)
    }

    /// Espera a que las verificaciones terminen de mirar qué cambió.
    fn looked(&self, screen: &mut Screen) {
        let root = self.design.root.clone();
        let done = wait(|| {
            screen.step();
            !screen.state_mut().verification(&root).unwrap().is_looking()
        });
        assert!(done);
    }

    /// Un turno del agente de `folder` que cambia `files`.
    fn turn(&self, screen: &mut Screen, folder: &str, files: &[&str], order: &str) {
        self.setup.order(folder, "trabaja");
        expect_part(screen, "Claude Code, trabajando");
        self.looked(screen);
        for file in files {
            fs::write(self.design.root.join(file), format!("{folder} {order}\n")).unwrap();
        }
        self.setup.order(folder, order);
        gone_part(screen, "Claude Code, trabajando");
        self.looked(screen);
    }

    fn hold(&self, name: &str) {
        fs::write(self.design.root.join(name), "").unwrap();
    }
}

fn has_part(screen: &Screen, part: &str) -> bool {
    super::comun::on_screen(screen)
        .iter()
        .any(|text| text.contains(part))
}

fn expect_part(screen: &mut Screen, part: &str) {
    let found = wait(|| {
        screen.step();
        has_part(screen, part)
    });
    assert!(found, "falta «{part}»");
}

fn gone_part(screen: &mut Screen, part: &str) {
    let found = wait(|| {
        screen.step();
        !has_part(screen, part)
    });
    assert!(found, "sigue «{part}»");
}

fn configure(screen: &mut Screen) {
    click(screen, "Configurar");
    click(screen, "Verificaciones");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn checks_configured_and_to_accept() {
    // Cambian de idioma, que es de todo el programa: corren solas.
    let _alone = themed();
    let scene = Scene::new();
    let declared = [
        ("api", api()),
        ("web", web()),
        ("landing", list(&[("Compilar", "npm run build")])),
    ];
    scene.declare(&declared);
    scene.accept(&declared);
    let mut screen = scene.open();
    configure(&mut screen);
    click(&mut screen, "Agregar verificación, web");
    click(&mut screen, "Quitar «3» de web");
    shots(
        &mut screen,
        "VerifConfigurar",
        ["Valen para quien abra", "They apply to whoever"],
    );
    click(&mut screen, "Volver a los agentes");

    let changed = list(&[
        ("Pruebas", "npm test -- --forceExit"),
        ("Lint", "npm run lint"),
        ("Tipos", "npm run typecheck"),
    ]);
    let other = Scene::new();
    other.declare(&[("api", changed), ("web", web())]);
    other.accept(&[("api", api())]);
    let mut screen = other.open();
    click(&mut screen, "Comandos por aceptar. Revisar");
    shots(
        &mut screen,
        "VerifAceptar",
        ["Cambió fuera de Configurar", "Changed outside Configure"],
    );
    // En la ventana chica, lo que se ve al bajar por la lista.
    screen.set_size(NARROW.into());
    screen.run_steps(3);
    screen
        .get_by_label("Comandos por aceptar en la lista")
        .focus();
    screen.run_steps(3);
    screen.key_press(egui::Key::PageDown);
    shot(
        &mut screen,
        "VerifAceptar-760-lista",
        "comandos por revisar",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn checks_on_rows() {
    // Cambian de idioma, que es de todo el programa: corren solas.
    let _alone = themed();
    let scene = Scene::new();
    let declared = [
        ("api", list(&[("Pruebas", "npm test")])),
        ("web", web()),
        ("infra", list(&[("Plan", "npm run plan")])),
    ];
    let mut all = declared.to_vec();
    all.push(("landing", list(&[("Compilar", "npm run build")])));
    scene.declare(&all);
    scene.accept(&declared);
    let mut screen = scene.open();
    let agents = [
        (MONEDA, None),
        ("Pruebas de pago", Some("web")),
        ("Revisar dependencias", Some("infra")),
        ("Textos de la portada", Some("landing")),
    ];
    for (title, repo) in agents {
        start_agent(&mut screen, title, repo);
        scene
            .setup
            .arguments(&mut screen, repo.unwrap_or("mi-workspace"), 1);
    }
    scene.turn(&mut screen, "landing", &["landing/portada.md"], "termina");
    scene.turn(&mut screen, "infra", &["infra/main.tf"], "termina");
    scene.hold("freno-web");
    scene.turn(&mut screen, "web", &["web/pago.spec.ts"], "termina");
    let files = ["api/src/pedidos/moneda.ts"];
    scene.turn(&mut screen, "mi-workspace", &files, "termina");
    click(
        &mut screen,
        "Moneda en los pedidos. Claude Code, terminó · Falla Pruebas",
    );
    talk(&scene.setup, &sample(&scene.design.root));
    shots(
        &mut screen,
        "VerifFilas",
        ["Falla Pruebas en api.", "Failed: Pruebas in api."],
    );
    click(&mut screen, "Todos los agentes");
    shots(&mut screen, "VerifTodos", ["Terminaron", "Finished"]);
}

/// Un agente en la raíz que cambió `files`, con sus resultados a la vista.
fn results(scene: &Scene, files: &[&str]) -> Screen {
    let mut screen = scene.open();
    start_agent(&mut screen, MONEDA, None);
    scene.setup.arguments(&mut screen, "mi-workspace", 1);
    scene.turn(&mut screen, "mi-workspace", files, "termina");
    click(&mut screen, "Todos los agentes");
    click(&mut screen, &format!("Ver resultados, {MONEDA}"));
    screen
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn checks_failed_and_running() {
    // Cambian de idioma, que es de todo el programa: corren solas.
    let _alone = themed();
    let scene = Scene::new();
    let declared = [("api", api()), ("web", web())];
    scene.declare(&declared);
    scene.accept(&declared);
    let mut screen = results(&scene, &["api/nuevo.ts", "web/nuevo.tsx"]);
    gone_part(&mut screen, "cuando terminen todas");
    shots(
        &mut screen,
        "VerifFalla",
        ["Terminó con código 1", "Ended with code 1"],
    );

    let running = Scene::new();
    let declared = [("api", api())];
    running.declare(&declared);
    running.accept(&declared);
    running.hold("freno");
    // Como en el tablero: las pruebas ya pasaron y corre la que sigue.
    running.hold("pasa");
    let mut screen = results(&running, &["api/nuevo.ts"]);
    shots(
        &mut screen,
        "VerifCorriendo",
        ["Linting src/pedidos", "Linting src/pedidos"],
    );
    fs::remove_file(running.design.root.join("freno")).unwrap();
}

/// Elige en la lista la verificación `name` de `repo`.
fn pick(screen: &mut Screen, name: &str, repo: &str) {
    let start = format!("{name}, {repo}.");
    screen
        .get_by(|node| node.label().is_some_and(|it| it.starts_with(&start)))
        .click();
    screen.run_steps(3);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn checks_special_cases() {
    // Cambian de idioma, que es de todo el programa: corren solas.
    let _alone = themed();
    let scene = Scene::new();
    let declared = [(
        "api",
        list(&[
            ("Lint", "echo arreglado >> arreglo.ts"),
            ("Pruebas", "vitest run"),
        ]),
    )];
    scene.declare(&declared);
    scene.accept(&declared);
    let mut screen = results(&scene, &["api/nuevo.ts"]);
    gone_part(&mut screen, "cuando terminen todas");
    shots(
        &mut screen,
        "VerifAvisosNoEncontrado",
        ["Terminó con código 127", "Ended with code 127"],
    );
    pick(&mut screen, "Lint", "api");
    shots(
        &mut screen,
        "VerifAvisosCambio",
        ["cambiaron archivos del repo", "Files in the repo changed"],
    );
    scene.setup.order("mi-workspace", "trabaja");
    shots(
        &mut screen,
        "VerifAvisosTrabajando",
        ["El agente está trabajando", "The agent is working"],
    );

    let nothing = Scene::new();
    let mut screen = nothing.open();
    start_agent(&mut screen, MONEDA, Some("infra"));
    nothing.setup.arguments(&mut screen, "infra", 1);
    git(&nothing.design.root.join("infra"), &["status"]);
    click(&mut screen, "Todos los agentes");
    expect(&mut screen, &format!("Ir, {MONEDA}"));
    let broken: &Path = &nothing.design.root.join(checks::PATH);
    fs::create_dir_all(broken.parent().unwrap()).unwrap();
    let text = "{\n  \"repos\": {\n    \"api\": [\n      { \"name\": \"Pruebas\"\n        \"command\": \"npm test\" }\n    ]\n  }\n}\n";
    fs::write(broken, text).unwrap();
    click(&mut screen, "mi-workspace");
    screen.event(egui::Event::PointerGone);
    // La barra lateral lo avisa al releer el workspace, y lleva a la sección.
    click(&mut screen, "Verificaciones detenidas. Revisar");
    shots(
        &mut screen,
        "VerifAvisosArchivo",
        [
            "No pudimos leer las verificaciones",
            "We couldn’t read the checks",
        ],
    );
}
