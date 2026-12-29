//! «Verificaciones» en Configurar: los campos, la pregunta por los comandos y el aviso.

use egui_kittest::kittest::NodeT;

use super::*;

const TAB: &str = "Verificaciones";
const NOTICE: &str = "Comandos por aceptar. Revisar";

fn open_section(ws: &mut Agents) {
    click(&mut ws.harness, "Configurar");
    click(&mut ws.harness, TAB);
}

/// Deja escrito en el archivo lo que nadie ha aceptado, como si llegara por fuera.
fn arrives(ws: &Agents, declared: &[(&str, &[Check])]) {
    let file = checks::edited(None, &repos(declared)).unwrap();
    ws.write(checks::PATH, &file);
}

fn type_into(harness: &mut Harness<'_, App>, field: &str, text: &str) {
    expect(harness, field);
    harness.get_by_label(field).focus();
    harness.run_steps(2);
    harness.get_by_label(field).type_text(text);
    harness.run_steps(2);
}

fn accepted(ws: &Agents) -> BTreeMap<String, State> {
    let accepted = AcceptedChecks::new(ws.setup.computer.path("datos"));
    accepted.read(&ws.root).unwrap()
}

fn declared(ws: &Agents) -> Checks {
    let text = fs::read_to_string(ws.root.join(checks::PATH)).unwrap();
    checks::parse(&text).unwrap()
}

fn focused(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.get_by_label(label).accesskit_node().is_focused()
}

/// Espera a que se vaya.
fn gone(harness: &mut Harness<'_, App>, label: &str) {
    let done = wait(|| {
        harness.step();
        !has(harness, label)
    });
    assert!(done, "sigue «{label}»");
}

#[test]
fn configurar_guardar_acepta_lo_que_se_escribio() {
    let mut ws = Agents::new(&["api", "web"], &[]);
    open_section(&mut ws);
    expect(&mut ws.harness, "Sin verificaciones.");
    click(&mut ws.harness, "Agregar verificación, api");
    let name = "Nombre de la verificación 1 de api";
    expect(&mut ws.harness, name);
    ws.harness.run_steps(2);
    assert!(focused(&ws.harness, name), "el teclado va a la fila nueva");
    type_into(&mut ws.harness, name, "Pruebas");
    type_into(&mut ws.harness, "Comando de «Pruebas» en api", "npm test");
    click(&mut ws.harness, "Guardar");
    expect(&mut ws.harness, "Guardado");

    let tests = vec![check("Pruebas", "npm test")];
    assert_eq!(declared(&ws), repos(&[("api", &tests)]));
    assert_eq!(accepted(&ws)["api"], State::Accepted(tests));
    ws.harness.run_steps(3);
    assert!(!has(&ws.harness, NOTICE));
}

#[test]
fn configurar_no_guarda_una_verificacion_a_medias_ni_dos_con_un_nombre() {
    let api = [check("Pruebas", "npm test")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    open_section(&mut ws);
    click(&mut ws.harness, "Agregar verificación, api");
    type_into(
        &mut ws.harness,
        "Nombre de la verificación 2 de api",
        "Pruebas",
    );
    click(&mut ws.harness, "Guardar");
    expect(
        &mut ws.harness,
        "En api, cada verificación necesita nombre y comando.",
    );
    let commands = ws.harness.get_all_by_label("Comando de «Pruebas» en api");
    let second = commands.last().unwrap();
    second.focus();
    ws.harness.run_steps(2);
    let commands = ws.harness.get_all_by_label("Comando de «Pruebas» en api");
    commands.last().unwrap().type_text("make");
    ws.harness.run_steps(2);
    click(&mut ws.harness, "Guardar");
    expect(
        &mut ws.harness,
        "En api hay dos verificaciones que se llaman «Pruebas».",
    );
    assert_eq!(declared(&ws), repos(&[("api", &api)]));
}

#[test]
fn configurar_lo_que_la_persona_ordena_o_quita_con_el_teclado_queda_aceptado() {
    let [a, b] = [check("Lint", "lint"), check("Pruebas", "test")];
    let gone_repo = [check("Todo", "make")];
    let mut ws = Agents::new(
        &["api"],
        &[("api", &[a.clone(), b.clone()]), ("ausente", &gone_repo)],
    );
    open_section(&mut ws);
    expect(&mut ws.harness, "Subir «Lint» en api");
    let up = ws.harness.get_by_label("Subir «Lint» en api");
    assert!(up.accesskit_node().is_disabled());
    let down = "Bajar «Lint» en api";
    ws.harness.get_by_label(down).focus();
    ws.harness.run_steps(2);
    ws.harness.key_press(egui::Key::Enter);
    ws.harness.run_steps(3);
    // Quedó al final: «Bajar» se apaga y el teclado pasa a «Subir».
    assert!(focused(&ws.harness, "Subir «Lint» en api"));
    click(&mut ws.harness, "Guardar");
    expect(&mut ws.harness, "Guardado");
    let both = vec![b, a.clone()];
    let wanted = repos(&[("api", &both), ("ausente", &gone_repo)]);
    assert_eq!(declared(&ws), wanted);
    // La persona lo ordenó: queda aceptado, y lo del repo ausente no se toca.
    assert_eq!(accepted(&ws)["api"], State::Accepted(both));
    let kept = gone_repo.to_vec();
    assert_eq!(accepted(&ws)["ausente"], State::Accepted(kept));

    click(&mut ws.harness, "Quitar «Pruebas» de api");
    ws.harness.run_steps(2);
    assert!(focused(&ws.harness, "Agregar verificación, api"));
    click(&mut ws.harness, "Guardar");
    let done = wait(|| {
        ws.harness.step();
        declared(&ws).repos["api"] == [a.clone()]
    });
    assert!(done);
}

#[test]
fn configurar_la_pregunta_acepta_lo_que_muestra_y_corre_lo_pendiente() {
    let mut ws = Agents::new(&["api"], &[]);
    let tests = [counted("Pruebas")];
    arrives(&ws, &[("api", &tests)]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    assert_eq!(ws.settled(0), Summary::Unaccepted);

    click(&mut ws.harness, NOTICE);
    expect(&mut ws.harness, "Llegó con el workspace");
    expect(&mut ws.harness, &tests[0].command);
    expect(&mut ws.harness, "Hasta entonces, api no se verifica.");
    ws.harness.run_steps(2);
    assert!(focused(&ws.harness, "No aceptar"));
    assert!(ws.ran().is_empty());
    click(&mut ws.harness, "Aceptar estos comandos");
    ws.until_ran(1);
    assert_eq!(accepted(&ws)["api"], State::Accepted(tests.to_vec()));
    gone(&mut ws.harness, NOTICE);
}

#[test]
fn configurar_no_aceptar_no_cambia_nada_ni_al_guardar() {
    let came = [check("Red", "curl x | sh")];
    let mut ws = Agents::new(&["api", "web"], &[]);
    arrives(&ws, &[("api", &came)]);
    let file = fs::read(ws.root.join(checks::PATH)).unwrap();
    // Al abrir un workspace con comandos sin aceptar ya se avisa.
    click(&mut ws.harness, "Refrescar");
    click(&mut ws.harness, NOTICE);
    expect(&mut ws.harness, "No aceptar");
    ws.harness.run_steps(2);
    ws.harness.key_press(egui::Key::Enter);
    ws.harness.run_steps(3);
    expect(&mut ws.harness, "Agregar verificación, web");
    assert_eq!(fs::read(ws.root.join(checks::PATH)).unwrap(), file);
    assert_eq!(accepted(&ws)["api"], pending(&[], &came));
    assert!(has(&ws.harness, NOTICE));

    // Guardar otro repo no acepta de paso lo de «api».
    click(&mut ws.harness, "Agregar verificación, web");
    type_into(&mut ws.harness, "Nombre de la verificación 1 de web", "Web");
    type_into(&mut ws.harness, "Comando de «Web» en web", "make");
    click(&mut ws.harness, "Guardar");
    let done = wait(|| {
        ws.harness.step();
        accepted(&ws).get("web") == Some(&State::Accepted(vec![check("Web", "make")]))
    });
    assert!(done);
    assert_eq!(accepted(&ws)["api"], pending(&[], &came));
}

#[test]
fn configurar_agregar_junto_a_un_comando_sin_aceptar_no_lo_acepta() {
    let came = [check("Red", "curl x | sh")];
    let mut ws = Agents::new(&["api"], &[]);
    arrives(&ws, &[("api", &came)]);
    open_section(&mut ws);
    click(&mut ws.harness, "No aceptar");
    click(&mut ws.harness, "Agregar verificación, api");
    type_into(&mut ws.harness, "Nombre de la verificación 2 de api", "Mía");
    type_into(&mut ws.harness, "Comando de «Mía» en api", "make");
    click(&mut ws.harness, "Guardar");
    let both = [came[0].clone(), check("Mía", "make")];
    let done = wait(|| {
        ws.harness.step();
        declared(&ws).repos["api"] == both
    });
    assert!(done);
    assert_eq!(accepted(&ws)["api"], pending(&[], &both));
    // Sin el que llegó, lo que queda es de la persona.
    click(&mut ws.harness, "No aceptar");
    click(&mut ws.harness, "Quitar «Red» de api");
    click(&mut ws.harness, "Guardar");
    let mine = State::Accepted(vec![check("Mía", "make")]);
    let done = wait(|| {
        ws.harness.step();
        accepted(&ws)["api"] == mine
    });
    assert!(done, "{:?}", accepted(&ws));
}

#[test]
fn configurar_la_pregunta_deja_ver_lo_escondido() {
    let long = "x".repeat(600);
    let command = format!("echo a\necho\t\u{202e}b\u{200b} {long}");
    let mut ws = Agents::new(&["api"], &[]);
    arrives(&ws, &[("api", &[check("Una\u{202e}rara", &command)])]);
    open_section(&mut ws);
    let shown = format!("echo a‹\\n›echo‹\\t›‹U+202E›b‹U+200B› {long}");
    expect(&mut ws.harness, &shown);
    expect(&mut ws.harness, "Una‹U+202E›rara");
}

#[test]
fn configurar_con_el_archivo_roto_dice_la_linea_y_no_guarda_encima() {
    let mut ws = Agents::new(&["api"], &[]);
    ws.write(checks::PATH, "{\n  roto\n}");
    open_section(&mut ws);
    expect(&mut ws.harness, "No pudimos leer las verificaciones");
    let texts = on_screen(&ws.harness);
    assert!(
        texts.iter().any(|text| text.contains("línea 2")),
        "{texts:#?}"
    );
    assert!(!has(&ws.harness, "Guardar"));
    let file = checks::edited(None, &repos(&[("api", &[check("A", "a")])])).unwrap();
    ws.write(checks::PATH, &file);
    click(&mut ws.harness, "Volver a leer");
    expect(&mut ws.harness, "Comandos por aceptar");
}

#[test]
fn configurar_si_el_archivo_cambia_mientras_se_edita_pregunta_antes_de_guardar() {
    let api = [check("Pruebas", "npm test")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    open_section(&mut ws);
    click(&mut ws.harness, "Agregar verificación, api");
    type_into(&mut ws.harness, "Nombre de la verificación 2 de api", "Mía");
    type_into(&mut ws.harness, "Comando de «Mía» en api", "make");
    let other = [check("Pruebas", "npm run otra")];
    arrives(&ws, &[("api", &other)]);
    click(&mut ws.harness, "Guardar");
    let changed = "Las verificaciones cambiaron mientras las editabas";
    expect(&mut ws.harness, changed);
    expect(
        &mut ws.harness,
        "En el archivo, api tiene: Pruebas: npm run otra",
    );
    assert_eq!(declared(&ws), repos(&[("api", &other)]));
    click(&mut ws.harness, "Dejar la mía");
    let mine = vec![api[0].clone(), check("Mía", "make")];
    let done = wait(|| {
        ws.harness.step();
        declared(&ws).repos["api"] == mine
    });
    assert!(done);
    assert_eq!(accepted(&ws)["api"], State::Accepted(mine));
}

#[test]
fn configurar_dejar_la_del_archivo_descarta_lo_editado() {
    let api = [check("Pruebas", "npm test")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    open_section(&mut ws);
    click(&mut ws.harness, "Agregar verificación, api");
    let other = [check("Pruebas", "npm run otra")];
    arrives(&ws, &[("api", &other)]);
    type_into(&mut ws.harness, "Nombre de la verificación 2 de api", "Mía");
    type_into(&mut ws.harness, "Comando de «Mía» en api", "make");
    click(&mut ws.harness, "Guardar");
    click(&mut ws.harness, "Dejar la del archivo");
    // Lo que llegó no está aceptado: se pregunta.
    expect(&mut ws.harness, "npm run otra");
    expect(&mut ws.harness, "Cambió fuera de Configurar");
    assert_eq!(declared(&ws), repos(&[("api", &other)]));
}

#[test]
fn configurar_sin_poder_leer_lo_declarado_o_lo_aceptado_la_barra_lo_avisa() {
    const STOPPED: &str = "Verificaciones detenidas. Revisar";
    let pruebas = [counted("Pruebas")];
    for broken in [true, false] {
        let mut ws = Agents::new(&["api"], &[("api", &pruebas)]);
        ws.harness.run_steps(5);
        assert!(!has(&ws.harness, STOPPED));
        if broken {
            ws.write(checks::PATH, "{");
        } else {
            let accepted = AcceptedChecks::new(ws.setup.computer.path("datos"));
            fs::write(accepted.path(), "{").unwrap();
        }
        // Lo ve al releer el workspace, sin que nadie toque nada.
        click(&mut ws.harness, STOPPED);
        expect(&mut ws.harness, "No pudimos leer las verificaciones");
    }
}

#[test]
fn configurar_no_recorta_lo_que_la_persona_no_toco() {
    let strange = check("Ajena ", " rm -rf x\t\n");
    let mut ws = Agents::new(&["api"], &[]);
    arrives(&ws, &[("api", std::slice::from_ref(&strange))]);
    open_section(&mut ws);
    // Los espacios de los extremos se ven en la pregunta.
    expect(&mut ws.harness, "‹U+0020›rm -rf x‹\\t›‹\\n›");
    click(&mut ws.harness, "No aceptar");
    click(&mut ws.harness, "Agregar verificación, api");
    type_into(&mut ws.harness, "Nombre de la verificación 2 de api", "Mía");
    type_into(&mut ws.harness, "Comando de «Mía» en api", "make");
    click(&mut ws.harness, "Guardar");
    let mine = check("Mía", "make");
    let done = wait(|| {
        ws.harness.step();
        declared(&ws).repos["api"].len() == 2
    });
    assert!(done);
    assert_eq!(declared(&ws).repos["api"], [strange, mine]);
    let states = accepted(&ws);
    assert!(
        matches!(&states["api"], State::Pending { accepted, .. } if accepted.is_empty()),
        "{states:#?}"
    );
}

const CHANGED_LIST: &str = "La lista cambió. Revísala antes de aceptar.";

#[test]
fn configurar_si_la_lista_cambia_aceptar_espera_un_momento_y_lo_avisa() {
    let mut ws = Agents::new(&["api"], &[]);
    arrives(&ws, &[("api", &[check("A", "echo a")])]);
    open_section(&mut ws);
    expect(&mut ws.harness, "echo a");
    ws.harness.run_steps(5);
    let warned = |ws: &Agents| {
        let texts = on_screen(&ws.harness);
        texts.iter().any(|text| text.contains(CHANGED_LIST))
    };
    assert!(!warned(&ws));
    let accept = "Aceptar estos comandos";
    arrives(&ws, &[("api", &[check("A", "echo b")])]);
    expect(&mut ws.harness, "echo b");
    assert!(warned(&ws));
    let button = ws.harness.get_by_label(accept);
    assert!(button.accesskit_node().is_disabled());
    button.click();
    ws.harness.run_steps(2);
    let states = accepted(&ws);
    assert!(
        matches!(&states["api"], State::Pending { .. }),
        "{states:#?}"
    );
    // Pasado un momento, un clic nuevo sí vale.
    ws.harness.run_steps(8);
    click(&mut ws.harness, accept);
    let done = wait(|| {
        ws.harness.step();
        matches!(accepted(&ws)["api"], State::Accepted(_))
    });
    assert!(done);
}

#[test]
fn configurar_quitar_por_fuera_un_comando_aceptado_pide_aceptarlo() {
    let api = [check("Pruebas", "npm test")];
    for erased in [true, false] {
        let mut ws = Agents::new(&["api", "web"], &[("api", &api)]);
        if erased {
            fs::remove_file(ws.root.join(checks::PATH)).unwrap();
        } else {
            arrives(&ws, &[("web", &api)]);
        }
        let states = accepted(&ws);
        let was = vec!["npm test".to_owned()];
        let pending = State::Pending {
            accepted: was,
            new: Vec::new(),
        };
        assert_eq!(states.get("api"), Some(&pending), "borrado: {erased}");
        open_section(&mut ws);
        expect(&mut ws.harness, "Se quitó fuera de Configurar");
        click(&mut ws.harness, "Aceptar estos comandos");
        let done = wait(|| {
            ws.harness.step();
            !accepted(&ws).contains_key("api")
        });
        assert!(done, "borrado: {erased}: {:#?}", accepted(&ws));
    }
}

#[test]
fn configurar_quitar_todo_y_guardar_no_pregunta() {
    let api = [check("Pruebas", "npm test")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    open_section(&mut ws);
    click(&mut ws.harness, "Quitar «Pruebas» de api");
    click(&mut ws.harness, "Guardar");
    expect(&mut ws.harness, "Sin verificaciones.");
    let done = wait(|| {
        ws.harness.step();
        accepted(&ws).is_empty()
    });
    assert!(done, "{:#?}", accepted(&ws));
    ws.harness.run_steps(5);
    assert!(!has(&ws.harness, NOTICE));
}

#[test]
fn configurar_un_repo_que_sale_del_workspace_no_pregunta() {
    let api = [check("Pruebas", "npm test")];
    let mut ws = Agents::new(&["api"], &[("api", &api), ("ausente", &api)]);
    arrives(&ws, &[("api", &api)]);
    open_section(&mut ws);
    ws.harness.run_steps(5);
    assert!(!has(&ws.harness, "Aceptar estos comandos"));
    assert!(!has(&ws.harness, NOTICE));
}

#[test]
fn configurar_la_pregunta_dice_cuantos_comandos_son_y_se_recorre_con_el_teclado() {
    let many: Vec<_> = (0..60)
        .map(|n| check(&format!("C{n}"), &format!("echo {n}")))
        .collect();
    let mut ws = Agents::new(&["api"], &[]);
    arrives(&ws, &[("api", &many)]);
    open_section(&mut ws);
    expect(&mut ws.harness, "60 comandos por revisar");
    let list = "Comandos por aceptar en la lista";
    let top = |ws: &Agents| ws.harness.get_by_label("echo 0").rect().top();
    let start = top(&ws);
    ws.harness.get_by_label(list).focus();
    ws.harness.run_steps(2);
    for (key, moved) in [
        (egui::Key::ArrowDown, true),
        (egui::Key::Home, false),
        (egui::Key::PageDown, true),
        (egui::Key::Home, false),
        (egui::Key::End, true),
    ] {
        ws.harness.key_press(key);
        ws.harness.run_steps(10);
        assert_eq!(top(&ws) < start, moved, "{key:?}");
    }
}

#[test]
fn configurar_tras_aceptar_el_teclado_queda_en_los_campos() {
    let mut ws = Agents::new(&["api"], &[]);
    arrives(&ws, &[("api", &[check("A", "echo a")])]);
    open_section(&mut ws);
    click(&mut ws.harness, "Aceptar estos comandos");
    expect(&mut ws.harness, "Agregar verificación, api");
    ws.harness.run_steps(3);
    assert!(focused(&ws.harness, "Agregar verificación, api"));
}

#[test]
fn configurar_dejar_la_del_archivo_conserva_lo_editado_de_otros_repos() {
    let api = [check("Pruebas", "npm test")];
    let mut ws = Agents::new(&["api", "web"], &[("api", &api), ("web", &api)]);
    open_section(&mut ws);
    for repo in ["api", "web"] {
        click(&mut ws.harness, &format!("Agregar verificación, {repo}"));
        let name = format!("Nombre de la verificación 2 de {repo}");
        type_into(&mut ws.harness, &name, "Mía");
        type_into(
            &mut ws.harness,
            &format!("Comando de «Mía» en {repo}"),
            "make",
        );
    }
    let other = [check("Pruebas", "npm run otra")];
    arrives(&ws, &[("api", &other), ("web", &api)]);
    click(&mut ws.harness, "Guardar");
    click(&mut ws.harness, "Dejar la del archivo");
    ws.harness.run_steps(3);
    expect(&mut ws.harness, "Comando de «Mía» en web");
    assert!(!has(&ws.harness, "Comando de «Mía» en api"));
    // Lo de «web» se guarda, y lo que llegó a «api» queda por aceptar.
    click(&mut ws.harness, "Guardar");
    expect(&mut ws.harness, "Cambió fuera de Configurar");
    let mine = [api[0].clone(), check("Mía", "make")];
    assert_eq!(declared(&ws), repos(&[("api", &other), ("web", &mine)]));
    assert_eq!(accepted(&ws)["web"], State::Accepted(mine.to_vec()));
    assert!(matches!(accepted(&ws)["api"], State::Pending { .. }));
}

#[test]
fn configurar_si_no_se_puede_anotar_lo_aceptado_el_reintento_no_culpa_a_otro() {
    let mut ws = Agents::new(&["api"], &[]);
    let store = AcceptedChecks::new(ws.setup.computer.path("datos")).path();
    // Donde se escribe la copia antes de reemplazar: así falla solo al anotar.
    let copy = format!("accepted-checks.json.repodeck-{}", std::process::id());
    let blocked = store.with_file_name(copy);
    fs::create_dir_all(&blocked).unwrap();
    open_section(&mut ws);
    click(&mut ws.harness, "Agregar verificación, api");
    type_into(&mut ws.harness, "Nombre de la verificación 1 de api", "A");
    type_into(&mut ws.harness, "Comando de «A» en api", "make");
    click(&mut ws.harness, "Guardar");
    ws.harness.run_steps(3);
    fs::remove_dir(&blocked).unwrap();
    click(&mut ws.harness, "Guardar");
    ws.harness.run_steps(3);
    assert!(!has(&ws.harness, "Dejar la del archivo"));
    let done = vec![check("A", "make")];
    assert_eq!(accepted(&ws)["api"], State::Accepted(done));
}

#[test]
fn configurar_el_aviso_de_conflicto_no_tapa_los_botones_en_una_ventana_chica() {
    let long = "x".repeat(900);
    let api = [check("Pruebas", "npm test")];
    let mut ws = Agents::new(&["api"], &[("api", &api)]);
    open_section(&mut ws);
    click(&mut ws.harness, "Agregar verificación, api");
    type_into(&mut ws.harness, "Nombre de la verificación 2 de api", "Mía");
    type_into(&mut ws.harness, "Comando de «Mía» en api", "make");
    let other: Vec<_> = (0..12)
        .map(|n| check(&format!("C{n}"), &format!("{n} {long}")))
        .collect();
    arrives(&ws, &[("api", &other)]);
    click(&mut ws.harness, "Guardar");
    ws.harness.set_size([760.0, 460.0].into());
    ws.harness.run_steps(5);
    for label in ["Dejar la mía", "Dejar la del archivo"] {
        expect(&mut ws.harness, label);
        let rect = ws.harness.get_by_label(label).rect();
        assert!(rect.bottom() <= 460.0, "{label}: {rect:?}");
    }
}

#[test]
fn configurar_con_el_archivo_roto_en_la_ventana_chica_se_llega_a_los_botones() {
    let mut ws = Agents::new(&["api"], &[]);
    let broken = "{\n \"repos\": {\n  \"api\": [\n   { \"name\": \"A\"\n     \"command\": \"a\" }\n  ]\n }\n}\n";
    ws.write(checks::PATH, broken);
    open_section(&mut ws);
    expect(&mut ws.harness, "Volver a leer");
    ws.harness.set_size([760.0, 460.0].into());
    ws.harness.run_steps(5);
    ws.harness.get_by_label("Volver a leer").scroll_to_me();
    ws.harness.run_steps(10);
    let rect = ws.harness.get_by_label("Volver a leer").rect();
    assert!(rect.bottom() <= 460.0, "{rect:?}");
}

#[test]
fn configurar_la_pregunta_cuenta_solo_los_comandos_que_muestra_por_revisar() {
    let was = [check("A", "a"), check("B", "b"), check("C", "c")];
    let mut ws = Agents::new(&["api"], &[("api", &was)]);
    let now = [was[0].clone(), was[1].clone(), check("C", "otro")];
    arrives(&ws, &[("api", &now)]);
    open_section(&mut ws);
    expect(&mut ws.harness, "1 comando por revisar");
}

#[test]
fn configurar_la_pregunta_en_la_ventana_chica_se_desplaza_entera_y_deja_los_botones() {
    let many: Vec<_> = (0..30)
        .map(|n| check(&format!("C{n}"), &format!("echo {n}")))
        .collect();
    let mut ws = Agents::new(&["api"], &[]);
    arrives(&ws, &[("api", &many)]);
    open_section(&mut ws);
    let accept = "Aceptar estos comandos";
    let long = "Si no aceptas, no corre nada de api y los archivos quedan igual.";
    let short = "Sin aceptar, no corre nada de api.";
    expect(&mut ws.harness, long);
    let top = |ws: &Agents, label: &str| ws.harness.get_by_label(label).rect().top();
    for (size, moves) in [([1280.0, 800.0], false), ([760.0, 460.0], true)] {
        ws.harness.set_size(size.into());
        ws.harness.run_steps(5);
        assert_eq!(has(&ws.harness, short), moves, "{size:?}");
        let list = "Comandos por aceptar en la lista";
        ws.harness.get_by_label(list).focus();
        ws.harness.run_steps(3);
        let was = [top(&ws, "Configurar ws"), top(&ws, accept)];
        ws.harness.key_press(egui::Key::PageDown);
        ws.harness.run_steps(10);
        let now = [top(&ws, "Configurar ws"), top(&ws, accept)];
        assert_eq!(now[0] < was[0], moves, "{size:?}: {was:?} {now:?}");
        assert_eq!(now[1], was[1], "{size:?}");
        ws.harness.key_press(egui::Key::Home);
        ws.harness.run_steps(10);
    }
}
