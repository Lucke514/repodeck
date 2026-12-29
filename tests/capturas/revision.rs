//! «Cambios sin commit»: los comentarios, a quién se envían y la pregunta antes de perderlos.

use std::fs;
use std::path::Path;
use std::process::Command;

use egui_kittest::kittest::Queryable;

use super::comun::repos::put;
use super::comun::taller::{Setup, asks};
use super::comun::{click, git, start_agent, wait};
use super::{Screen, ana, clean_design, click_part, commit, open, shot, usual};

const SERVICE: &str = "src/pedidos/pedidos.service.ts";
const DTO: &str = "src/pedidos/crear-pedido.dto.ts";
const ENTITY_FILE: &str = "src/pedidos/pedido.entity.ts";
const PAGE: &str = "app/pedidos/page.tsx";

/// El servicio antes del cambio, con lo que va después de sus dependencias y de crear.
fn service(dependency: &str, body: &str) -> String {
    let imports: String = (1..=11)
        .map(|n| format!("import {{ Parte{n} }} from './parte-{n}';\n"))
        .collect();
    format!(
        "{imports}@Injectable()\nexport class PedidosService {{\n  constructor(\n    \
         private readonly pedidos: PedidosRepository,\n{dependency}  ) {{}}\n\n  \
         buscar(id: string) {{\n    return this.pedidos.buscar(id);\n  }}\n\n\n\
         \x20 async crear(dto: CrearPedidoDto): Promise<Pedido> {{\n{body}  }}\n}}\n"
    )
}

const BEFORE: &str = "    const total = this.sumar(dto.items);\n    \
    return this.pedidos.guardar({ ...dto, total });\n";
const AFTER: &str = "    const moneda = dto.moneda ?? 'CLP';\n    \
    const total = this.sumar(dto.items, moneda);\n\n    if (total <= 0) {\n      \
    throw new BadRequestException('El total debe ser mayor que cero');\n    }\n\n    \
    return this.pedidos.guardar({ ...dto, moneda, total });\n";

/// La página de los pedidos, con `line` en su línea 42.
fn page(line: &str) -> String {
    let before: String = (1..=41).map(|n| format!("// fila {n}\n")).collect();
    format!("{before}{line}// fin\n")
}

/// Los tres archivos cambiados de `api`.
fn api_changes(api: &Path) {
    put(
        api,
        SERVICE,
        &service("    private readonly cambios: CambiosService,\n", AFTER),
    );
    put(
        api,
        DTO,
        "export class CrearPedidoDto {\n  items: Item[];\n\n  @IsOptional()\n  \
         @IsIn(['CLP', 'USD'])\n  moneda?: Moneda;\n}\n",
    );
    put(
        api,
        ENTITY_FILE,
        &super::entity("  @Column()\n  moneda: string;\n"),
    );
}

/// El workspace del diseño antes de sus cambios, con los archivos que van a cambiar.
fn committed(setup: &Setup) -> super::Design {
    let design = clean_design(setup);
    let api = &design.api.repo;
    put(api, SERVICE, &service("", BEFORE));
    put(
        api,
        DTO,
        "export class CrearPedidoDto {\n  items: Item[];\n}\n",
    );
    put(&design.web.repo, PAGE, &page(""));
    for repo in [api, &design.web.repo] {
        git(repo, &["add", "-A"]);
        commit(repo, "chore: base");
    }
    design
}

fn write(screen: &mut Screen, text: &str) {
    let found = wait(|| {
        screen.step();
        screen.query_by_label("Comentario").is_some()
    });
    assert!(found, "falta el cuadro");
    screen.get_by_label("Comentario").type_text(text);
    screen.run_steps(3);
}

/// Elige en la lista de a quién enviar, que queda a la derecha de la barra lateral.
fn pick(screen: &mut Screen, option: &str) {
    click_part(screen, "Enviar a: ");
    let found = wait(|| {
        screen.step();
        let mut rows = screen.query_all_by_label_contains(option);
        rows.any(|node| node.rect().left() > 300.0)
    });
    assert!(found, "falta «{option}»");
    screen
        .get_all_by_label_contains(option)
        .find(|node| node.rect().left() > 300.0)
        .unwrap()
        .click();
    screen.run_steps(3);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn reviewing_the_changes() {
    let _theme = usual();
    let setup = Setup::new();
    let design = committed(&setup);
    api_changes(&design.api.repo);
    let added = "<Total valor={pedido.total} moneda={pedido.moneda} />\n";
    put(&design.web.repo, PAGE, &page(added));
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root.clone()), environment);
    let agents = [
        ("Revisar dependencias", None, "mi-workspace"),
        ("Pruebas de pago", Some("web"), "web"),
        ("Textos de la portada", Some("landing"), "landing"),
        ("Moneda en los pedidos", Some("api"), "api"),
    ];
    for (title, repo, folder) in agents {
        start_agent(&mut screen, title, repo);
        setup.arguments(&mut screen, folder, 1);
    }
    let permission = asks(
        "Edit",
        &serde_json::json!({"file_path": design.web.repo.join(PAGE)}),
    );
    for (folder, order) in [
        ("mi-workspace", "termina"),
        ("web", "trabaja"),
        ("landing", "pregunta"),
        ("api", "permiso"),
        ("api", permission.as_str()),
    ] {
        setup.order(folder, order);
    }

    click_part(&mut screen, "Cambios. 4 archivos");
    click_part(&mut screen, "pedidos.service.ts. +");
    shot(&mut screen, "PropuestaRevision", "Comentar la línea 26");
    click_part(&mut screen, "Comentar la línea 26: + ");
    write(
        &mut screen,
        "Si el pedido no trae moneda, usa la del cliente.",
    );
    shot(
        &mut screen,
        "PropuestaRevisionComentario",
        "Agregar comentario",
    );
    click(&mut screen, "Agregar comentario");
    click_part(&mut screen, "Comentar la línea 29: + ");
    write(&mut screen, "El mensaje debe decir qué pedido falló.");
    click(&mut screen, "Agregar comentario");
    click_part(&mut screen, "page.tsx. +");
    click_part(&mut screen, "Comentar la línea 42: + ");
    write(&mut screen, "Muestra también la moneda en el total.");
    click(&mut screen, "Agregar comentario");
    click_part(&mut screen, "pedidos.service.ts. +");

    pick(&mut screen, "Revisar dependencias. ");
    shot(
        &mut screen,
        "PropuestaRevisionEnviar",
        "Enviar 3 comentarios",
    );
    click_part(&mut screen, "Enviar a: ");
    shot(
        &mut screen,
        "PropuestaRevisionDestino",
        "Nuevo agente, Enviar a",
    );
    screen.key_press(eframe::egui::Key::Escape);
    screen.run_steps(3);

    pick(&mut screen, "Moneda en los pedidos. ");
    let changed = "<Total valor={pedido.total} moneda={moneda} />\n";
    put(&design.web.repo, PAGE, &page(changed));
    shot(&mut screen, "PropuestaRevisionOcupado", "La línea cambió");

    put(&design.web.repo, PAGE, &page(added));
    pick(&mut screen, "Revisar dependencias. ");
    screen.set_size(eframe::egui::vec2(760.0, 460.0));
    screen.run_steps(5);
    shot(
        &mut screen,
        "PropuestaRevisionAngosta",
        "Enviar 3 comentarios",
    );

    screen.set_size(super::SIZE.into());
    // Sin agentes trabajando: la pregunta habla solo de los comentarios.
    for folder in ["web", "landing", "api"] {
        setup.order(folder, "termina");
    }
    screen.run_steps(10);
    click(&mut screen, "Cerrar mi-workspace");
    shot(&mut screen, "PropuestaRevisionCerrar", "se pierden");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn states_of_the_review() {
    let _theme = usual();
    let setup = Setup::new();
    let design = committed(&setup);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root.clone()), environment);
    click(&mut screen, "Cambios");
    shot(
        &mut screen,
        "PropuestaRevisionEstadosSinCambios",
        "Todo está en commits",
    );

    // Git falla en `web`, e `infra` queda con un choque sin resolver.
    api_changes(&design.api.repo);
    fs::write(design.web.repo.join(".git/index"), "basura").unwrap();
    let infra = design.root.join("infra");
    let branch = |args: &[&str], text: &str| {
        git(&infra, args);
        put(&infra, "red.tf", text);
        git(&infra, &["add", "-A"]);
        commit(&infra, "chore: red");
    };
    branch(&["switch", "-qc", "otra"], "de otra\n");
    branch(&["switch", "-q", "main"], "de main\n");
    let merge = Command::new("git")
        .arg("-C")
        .arg(&infra)
        .args(["merge", "-q", "otra"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    shot(&mut screen, "PropuestaRevisionEstados", "Ver infra");
}
