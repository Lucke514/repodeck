//! Lo que se ve de las verificaciones de un agente, y el envío de lo que falló.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT;

use super::*;

const SEND: &str = "Enviar al agente";
const VERIFY: &str = "Verificar ahora";
const SEE: &str = "Ver resultados";

/// Anota lo que le pegan: termina al cerrarse el segundo bloque de ```.
const HEARS: &str = "corre n=0; while IFS= read -r l; do printf '%s\\n' \"$l\"; \
    case $l in *'```') n=$((n+1)); [ $n -eq 2 ] && break;; esac; done";

fn failing() -> Check {
    check(
        "Pruebas",
        "echo Pruebas >> ../corridos; echo se rompio; exit 3",
    )
}

/// Un agente en `api` que cambió el repo y terminó, con sus verificaciones ya corridas.
fn changed(api: &[Check]) -> Agents {
    let mut ws = Agents::new(&["api"], &[("api", api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.settled(0);
    ws
}

fn disabled(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.get_by_label(label).accesskit_node().is_disabled()
}

fn shows(ws: &mut Agents, part: &str) {
    let found = wait(|| {
        ws.harness.step();
        let texts = on_screen(&ws.harness);
        texts.iter().any(|text| text.contains(part))
    });
    assert!(found, "falta «{part}» entre {:#?}", on_screen(&ws.harness));
}

#[test]
fn resultados_un_fallo_se_ve_en_la_fila_en_el_agente_y_en_su_pantalla() {
    let mut ws = changed(&[counted("Formato"), failing()]);
    expect(&mut ws.harness, "Moneda. Sin actividad · Falla Pruebas");
    click(&mut ws.harness, "Moneda. Sin actividad · Falla Pruebas");
    expect(&mut ws.harness, "Falla Pruebas en api.");
    click(&mut ws.harness, SEE);
    expect(&mut ws.harness, "Pruebas · api");
    expect(&mut ws.harness, "Terminó con código 3");
    expect(&mut ws.harness, "se rompio");
    shows(&mut ws, "Pruebas, api. Falló · ");
    shows(&mut ws, "Formato, api. Pasó · ");
    assert!(!disabled(&ws.harness, SEND));
    assert!(!disabled(&ws.harness, VERIFY));
    // La que pasó, elegida en la lista.
    let row = ws.harness.get_by(|node| {
        node.label()
            .is_some_and(|label| label.starts_with("Formato, api."))
    });
    row.click();
    ws.harness.run_steps(3);
    expect(&mut ws.harness, "Formato · api");
    click(&mut ws.harness, "Volver");
    expect(&mut ws.harness, "Falla Pruebas en api.");
}

#[test]
fn resultados_desde_todos_los_agentes_se_ven_y_se_vuelve_ahi() {
    let mut ws = changed(&[failing()]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, "Terminó con código 3");
    click(&mut ws.harness, "Volver");
    expect(&mut ws.harness, "Ver resultados, Moneda");
}

#[test]
fn resultados_enviar_al_agente_le_pega_lo_que_fallo_y_vuelve_a_el() {
    let mut ws = changed(&[failing()]);
    ws.setup.order("api", HEARS);
    click(&mut ws.harness, "Moneda. Sin actividad · Falla Pruebas");
    click(&mut ws.harness, SEE);
    click(&mut ws.harness, SEND);
    expect(&mut ws.harness, "Falla Pruebas en api.");
    let heard = ws.setup.computer.path("salida-api");
    let done = wait(|| {
        ws.harness.step();
        heard.exists()
    });
    assert!(done, "no llegó el mensaje");
    let text = fs::read_to_string(heard).unwrap();
    for part in [
        "Repo: api",
        "Verificación: Pruebas",
        "exit 3",
        "Terminó con código 3",
        "se rompio",
    ] {
        assert!(text.contains(part), "falta {part}: {text}");
    }
}

#[test]
fn resultados_enviar_a_un_agente_cerrado_retoma_su_conversacion() {
    let mut ws = changed(&[failing()]);
    ws.setup.order("api", "sale 0");
    expect(&mut ws.harness, "Moneda. Se cerró · Falla Pruebas");
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    click(&mut ws.harness, SEND);
    let arguments = ws.setup.arguments(&mut ws.harness, "api", 2);
    let all = arguments.join("\n");
    assert!(all.contains("--resume"), "{all}");
    assert!(all.contains("Terminó con código 3"), "{all}");
}

#[test]
fn resultados_no_se_envia_si_el_agente_trabaja_o_espera() {
    let mut ws = changed(&[failing()]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    ws.setup.order("api", "trabaja");
    expect(
        &mut ws.harness,
        "El agente está trabajando. Podrás enviarle el fallo cuando termine.",
    );
    assert!(disabled(&ws.harness, SEND));
    assert!(disabled(&ws.harness, VERIFY));
    ws.setup.order("api", "permiso");
    expect(
        &mut ws.harness,
        "El agente espera una respuesta. Respóndele antes de enviarle el fallo.",
    );
    assert!(disabled(&ws.harness, SEND));
}

#[test]
fn resultados_de_antes_de_un_cambio_lo_dicen_y_no_se_envian() {
    let mut ws = changed(&[failing()]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, "Terminó con código 3");
    click(&mut ws.harness, "Volver");
    click(&mut ws.harness, "ws");
    ws.work("api", "Moneda");
    ws.write("api/otro", "2\n");
    ws.end("api", "Moneda", "falla TGltaXRl");
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(
        &mut ws.harness,
        "Este resultado es de antes de los últimos cambios del repo.",
    );
    expect(
        &mut ws.harness,
        "El repo cambió después de este resultado. Verifica de nuevo para enviarlo.",
    );
    assert!(disabled(&ws.harness, SEND));
    // Cortado también se puede verificar, y ahí vuelve a valer.
    click(&mut ws.harness, VERIFY);
    ws.until_ran(2);
    ws.settled(0);
    ws.harness.run_steps(3);
    assert!(!disabled(&ws.harness, SEND));
}

#[test]
fn resultados_la_salida_se_lee_mientras_corre() {
    let command = "echo Lenta >> ../corridos; echo primero; \
                   while [ ! -e ../seguir ]; do sleep 0.05; done; echo segundo";
    let mut ws = Agents::new(&["api"], &[("api", &[check("Lenta", command)])]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(1);
    expect(&mut ws.harness, "Moneda. Sin actividad · Verificando");
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, "primero");
    expect(&mut ws.harness, "Corriendo");
    expect(
        &mut ws.harness,
        "Podrás enviar un fallo al agente cuando terminen todas.",
    );
    assert!(disabled(&ws.harness, VERIFY));
    ws.write("seguir", "");
    expect(&mut ws.harness, "segundo");
    shows(&mut ws, "Lenta, api. Pasó · ");
    ws.settled(0);
    ws.harness.run_steps(3);
    assert!(!has(&ws.harness, SEND), "sin fallos no hay qué enviar");
}

#[test]
fn resultados_con_comandos_sin_aceptar_llevan_a_revisarlos() {
    let mut ws = Agents::new(&["api"], &[]);
    let file = checks::edited(None, &repos(&[("api", &[failing()])])).unwrap();
    ws.write(checks::PATH, &file);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.settled(0);
    expect(
        &mut ws.harness,
        "Moneda. Sin actividad · Comandos sin aceptar",
    );
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Revisar comandos, Moneda");
    expect(&mut ws.harness, "Aceptar estos comandos");
}

#[test]
fn resultados_un_agente_que_se_cierra_no_deja_la_pantalla_rota() {
    let mut ws = changed(&[failing()]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    ws.setup.order("api", "sale 0");
    let exited = ws.setup.computer.path("orden-api");
    assert!(wait(|| !exited.exists()));
    ws.harness.run_steps(10);
    // Sigue a la vista con lo suyo, y todavía se puede enviar.
    expect(&mut ws.harness, "Terminó con código 3");
    assert!(!disabled(&ws.harness, SEND));
    click(&mut ws.harness, "Volver");
    expect(&mut ws.harness, "Retomar, Moneda");
    expect(&mut ws.harness, "Ver resultados, Moneda");
}

/// Los agentes de una raíz con estas verificaciones en `api`, después de un turno que lo cambió,
/// cuando ya partieron `count`, con los resultados a la vista.
fn opened(api: &[Check], count: usize) -> Agents {
    let mut ws = Agents::new(&["api"], &[("api", api)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(count);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    ws
}

#[test]
fn resultados_abre_en_la_primera_que_fallo_aunque_otra_corra() {
    let mut ws = opened(&[counted("Formato"), failing(), held("Lenta")], 3);
    expect(&mut ws.harness, "Pruebas · api");
}

#[test]
fn resultados_sin_fallos_abre_en_la_que_corre_y_no_salta_sola() {
    let mut ws = opened(&[counted("Formato"), held("Lenta"), failing()], 2);
    expect(&mut ws.harness, "Lenta · api");
    ws.write("seguir", "");
    ws.settled(0);
    ws.harness.run_steps(5);
    expect(&mut ws.harness, "Lenta · api");
    click(&mut ws.harness, "Volver");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, "Pruebas · api");
}

#[test]
fn resultados_con_todo_pasado_abre_en_la_primera() {
    let mut ws = opened(&[counted("Formato"), counted("Tipos")], 2);
    ws.settled(0);
    expect(&mut ws.harness, "Formato · api");
}

/// Dónde empieza cada «recién» de la columna del tiempo.
fn since_column(harness: &Harness<'_, App>, since: &str) -> Vec<f32> {
    let found = harness.query_all_by_label(since);
    found.map(|node| node.rect().left()).collect()
}

/// Con una fila que pide «Revisar comandos», más ancho que «Ver resultados».
fn aligned(language: &str, [all, review, since]: [&str; 3]) {
    let mut ws = Agents::new(&["api", "web"], &[("api", &[failing()])]);
    let file = checks::edited(
        None,
        &repos(&[("api", &[failing()]), ("web", &[failing()])]),
    );
    ws.write(checks::PATH, &file.unwrap());
    for (title, repo) in [("Moneda", "api"), ("Portada", "web")] {
        ws.start(title, Some(repo));
        ws.work(repo, title);
        ws.write(&format!("{repo}/nuevo"), "1\n");
        ws.end(repo, title, "termina");
    }
    ws.settled(1);
    ws.settled(0);
    if language != "Español" {
        let is_language =
            |node: &egui_kittest::Node<'_>| node.value().as_deref() == Some("Español");
        let lists = ws.harness.get_all_by_role(Role::ComboBox);
        { lists }.find(is_language).unwrap().click();
        ws.harness.run_steps(3);
        click(&mut ws.harness, language);
    }
    click(&mut ws.harness, all);
    expect(&mut ws.harness, review);
    for size in [[1280.0, 800.0], [760.0, 460.0]] {
        ws.harness.set_size(size.into());
        ws.harness.run_steps(5);
        let column = since_column(&ws.harness, since);
        assert_eq!(column.len(), 2, "{:#?}", on_screen(&ws.harness));
        assert_eq!(column[0], column[1], "{language} {size:?}");
    }
}

#[test]
fn resultados_en_todos_los_agentes_las_columnas_quedan_alineadas() {
    let labels = ["Todos los agentes", "Revisar comandos, Portada", "recién"];
    aligned("Español", labels);
}

#[test]
fn resultados_en_todos_los_agentes_las_columnas_quedan_alineadas_en_ingles() {
    // Cambiar de idioma cambia el de todo el proceso: va en uno aparte.
    let name =
        "resultados::resultados_en_todos_los_agentes_las_columnas_quedan_alineadas_en_ingles";
    if rerun_with(name, &[]) {
        return;
    }
    let labels = ["All agents", "Review commands, Portada", "just now"];
    aligned("English", labels);
}
