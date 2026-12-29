//! Lo que se ve de las verificaciones de un agente, y el envío de lo que falló.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT;

use super::*;

const SEND: &str = "Enviar al agente";
const VERIFY: &str = "Verificar ahora";
const SEE: &str = "Ver resultados";

/// Anota lo que le pegan: termina al cerrarse el segundo bloque de ```.
const HEARS: &str = "corre n=0; while IFS= read -r l; do printf '%s\\n' \"$l\"; \
    case $l in *'```') n=$((n+1)); [ $n -eq 4 ] && break;; esac; done";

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
    expect(
        &mut ws.harness,
        "Moneda. Claude Code, sin actividad · Falla Pruebas",
    );
    click(
        &mut ws.harness,
        "Moneda. Claude Code, sin actividad · Falla Pruebas",
    );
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
    click(
        &mut ws.harness,
        "Moneda. Claude Code, sin actividad · Falla Pruebas",
    );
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
    expect(
        &mut ws.harness,
        "Moneda. Claude Code, se cerró · Falla Pruebas",
    );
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
    expect(
        &mut ws.harness,
        "Moneda. Claude Code, sin actividad · Verificando",
    );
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
        "Moneda. Claude Code, sin actividad · Comandos sin aceptar",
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

/// Los resultados de un agente que falló, con esto en la línea donde se escribe.
fn with_typed(order: &str) -> Agents {
    let mut ws = changed(&[failing()]);
    ws.setup.order("api", order);
    let taken = ws.setup.computer.path("orden-api");
    assert!(wait(|| !taken.exists()));
    ws.harness.run_steps(10);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    ws
}

const TYPED: &str = "Hay algo escrito en la terminal del agente. Envíalo o bórralo antes de \
                     enviarle el fallo.";

#[test]
fn resultados_no_se_envia_sobre_lo_que_hay_escrito_en_la_terminal() {
    for order in ["escribe a medias", "escribe primera\\n  segunda"] {
        let mut ws = with_typed(order);
        expect(&mut ws.harness, TYPED);
        assert!(disabled(&ws.harness, SEND), "{order}");
    }
}

#[test]
fn resultados_no_se_envia_sin_reconocer_la_linea_donde_se_escribe() {
    let mut ws = with_typed("tapa otra cosa");
    expect(&mut ws.harness, TYPED);
    assert!(disabled(&ws.harness, SEND));
}

#[test]
fn resultados_el_texto_gris_de_ejemplo_no_cuenta_como_escrito() {
    let mut ws = with_typed("ejemplo how do I log an error?");
    ws.harness.run_steps(5);
    assert!(!has(&ws.harness, TYPED));
    assert!(!disabled(&ws.harness, SEND));
}

#[test]
fn resultados_lo_enviado_no_se_envia_otra_vez() {
    let mut ws = changed(&[failing()]);
    ws.setup.order("api", HEARS);
    click(
        &mut ws.harness,
        "Moneda. Claude Code, sin actividad · Falla Pruebas",
    );
    click(&mut ws.harness, SEE);
    click(&mut ws.harness, SEND);
    expect(&mut ws.harness, "Falla Pruebas en api.");
    click(&mut ws.harness, SEE);
    expect(
        &mut ws.harness,
        "Ya se le envió. Espera a que el agente lo reciba.",
    );
    assert!(disabled(&ws.harness, SEND));
}

#[test]
fn resultados_no_se_envia_a_un_agente_que_no_informa_su_estado() {
    let mut ws = changed(&[failing()]);
    // Al retomarlo, este no vuelve a informar.
    fs::write(ws.setup.computer.path("mudo"), "").unwrap();
    ws.setup.order("api", "sale 0");
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Retomar, Moneda");
    ws.setup.arguments(&mut ws.harness, "api", 2);
    ws.harness.run_steps(20);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(
        &mut ws.harness,
        "El agente no informa su estado: no se sabe si está libre.",
    );
    assert!(disabled(&ws.harness, SEND));
}

#[test]
fn resultados_junto_a_enviar_se_dice_cuantos_fallos_van() {
    let mut ws = changed(&[failing(), check("Tipos", "exit 2")]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(
        &mut ws.harness,
        "Se le enviarán 2 fallos con el final de sus salidas.",
    );
}

#[test]
fn resultados_con_el_archivo_roto_no_dicen_que_no_hay_nada_que_verificar() {
    let mut ws = changed(&[failing()]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    ws.write(checks::PATH, "{");
    expect(&mut ws.harness, "No pudimos leer las verificaciones");
    assert!(!has(&ws.harness, "Nada que verificar"));
}

#[test]
fn resultados_la_salida_se_recorre_con_el_teclado() {
    let long = check("Larga", "seq 1 500; exit 1");
    let mut ws = changed(&[long]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, "500");
    ws.harness.get_by_label("Salida de «Larga» en api").focus();
    ws.harness.run_steps(3);
    for (key, line) in [
        (egui::Key::Home, "1"),
        (egui::Key::End, "500"),
        (egui::Key::PageUp, "470"),
    ] {
        ws.harness.key_press(key);
        ws.harness.run_steps(10);
        assert!(
            has(&ws.harness, line),
            "{key:?}: {:#?}",
            on_screen(&ws.harness)
        );
    }
    assert!(!has(&ws.harness, "500"), "subió una pantalla");
}

#[test]
fn resultados_mientras_se_compara_un_turno_no_se_muestra_el_anterior() {
    let mut ws = changed(&[counted("Pruebas")]);
    expect(
        &mut ws.harness,
        "Moneda. Claude Code, sin actividad · Verificado",
    );
    // Un filtro que tarda cuando existe `lento`: la comparación dura lo que él.
    let api = ws.root.join("api");
    let slow = "test ! -e ../lento || sleep 3; cat";
    git(&api, &["config", "filter.lento.clean", slow]);
    ws.write("api/.git/info/attributes", "*.txt filter=lento\n");
    ws.work("api", "Moneda");
    ws.write("lento", "");
    ws.write("api/otro.txt", "2\n");
    ws.setup.order("api", "termina");
    ws.until("la comparación", |it| it.is_looking());
    ws.harness.run_steps(3);
    assert!(ws.verification().is_looking());
    let texts = on_screen(&ws.harness);
    assert!(
        !texts.iter().any(|text| text.contains("Verificado")),
        "{texts:#?}"
    );
}

#[test]
fn resultados_junto_a_enviar_con_un_fallo_va_en_singular() {
    let mut ws = changed(&[failing()]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(
        &mut ws.harness,
        "Se le enviará 1 fallo con el final de su salida.",
    );
}

/// Activa las reglas del workspace, con un Git que espera mientras exista `freno` antes de decir su
/// versión, y que dice una anterior mientras exista `viejo`.
fn rules_that_ask_git(ws: &Agents) {
    let (hold, old) = (
        ws.setup.computer.path("freno"),
        ws.setup.computer.path("viejo"),
    );
    let run = format!(
        "[ \"$1\" = --version ] || exec '{}' \"$@\"\n\
         while [ -e '{}' ]; do sleep 0.05; done\n\
         if [ -e '{}' ]; then echo git version 2.43.0; else echo git version 2.54.0; fi",
        real_git().display(),
        hold.display(),
        old.display()
    );
    ws.setup.computer.program("git", &run);
    ws.write(rules::PATH, r#"{"types": ["feat"]}"#);
    let accepted = AcceptedRules::new(ws.setup.computer.path("datos"));
    let shown = accepted.read(&ws.root).unwrap();
    let new = rules::parse(r#"{"types": ["feat"]}"#).unwrap();
    accepted.save(&ws.root, &shown, &new).unwrap();
}

/// Un agente cerrado, con un fallo por enviarle, en la pantalla de resultados.
fn closed_with_rules() -> Agents {
    let mut ws = changed(&[failing()]);
    ws.setup.order("api", "sale 0");
    expect(
        &mut ws.harness,
        "Moneda. Claude Code, se cerró · Falla Pruebas",
    );
    rules_that_ask_git(&ws);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    ws
}

#[test]
fn resultados_mientras_se_espera_saber_que_git_hay_no_se_envia_otra_vez() {
    let mut ws = closed_with_rules();
    let hold = ws.setup.computer.path("freno");
    fs::write(&hold, "").unwrap();
    click(&mut ws.harness, SEND);
    click(&mut ws.harness, SEE);
    expect(
        &mut ws.harness,
        "Ya se le envió. Espera a que el agente lo reciba.",
    );
    assert!(disabled(&ws.harness, SEND));
    fs::remove_file(hold).unwrap();
    ws.setup.arguments(&mut ws.harness, "api", 2);
    ws.harness.run_steps(20);
    let opened = fs::read_to_string(ws.setup.computer.path("opened")).unwrap();
    assert_eq!(opened.lines().count(), 2, "{opened}");
}

#[test]
fn resultados_un_envio_que_git_no_dejo_pasar_se_puede_reintentar() {
    let mut ws = closed_with_rules();
    let old = ws.setup.computer.path("viejo");
    fs::write(&old, "").unwrap();
    click(&mut ws.harness, SEND);
    expect(&mut ws.harness, "Actualiza Git para abrir un agente");
    click(&mut ws.harness, "Cerrar");
    click(&mut ws.harness, SEE);
    assert!(!disabled(&ws.harness, SEND));
    fs::remove_file(old).unwrap();
    click(&mut ws.harness, SEND);
    let arguments = ws.setup.arguments(&mut ws.harness, "api", 2);
    let all = arguments.join("\n");
    assert!(all.contains("Terminó con código 3"), "{all}");
}

#[test]
fn resultados_en_todos_los_agentes_la_fila_dice_como_va_y_se_mueve_mientras_verifica() {
    let mut ws = Agents::new(&["api"], &[("api", &[check("Pruebas", HANGS)])]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.pids();
    click(&mut ws.harness, "Todos los agentes");
    shows(&mut ws, "Verificando");
    // El arco pide el cuadro siguiente para girar.
    let turning = wait(|| {
        ws.harness.step();
        let output = ws.harness.output();
        let asked = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        asked > Duration::ZERO && asked <= Duration::from_millis(33)
    });
    assert!(turning, "no se mueve");
    ws.write("seguir", "");
    ws.settled(0);
    shows(&mut ws, "Verificado");
}

#[test]
fn resultados_una_salida_larga_dice_que_se_corto() {
    let long = check("Pruebas", "yes linea | head -c 400000; exit 3");
    let mut ws = changed(&[long]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(
        &mut ws.harness,
        "La salida se cortó por larga: se muestra el final.",
    );
}

#[test]
fn resultados_de_antes_de_un_cambio_no_dicen_tambien_que_valen() {
    const HOLDS: &str = "Al verificar cambiaron archivos del repo. El resultado vale.";
    let mut ws = changed(&[check("Genera", "echo x > generado")]);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, HOLDS);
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
    assert!(!has(&ws.harness, HOLDS));
}
