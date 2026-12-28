//! Cuánto cuestan las verificaciones. Las medidas, en modo release:
//! `cargo test --release --test verificaciones tiempo -- --ignored --nocapture --test-threads=1`

use std::time::Instant;

use super::comun::median_and_p95;
use super::*;

const ROUNDS: usize = 20;
/// Archivos del repo cuya huella se mide, de a cien por carpeta.
const FILES: usize = 20_000;

fn report(what: &str, times: Vec<Duration>) {
    let (median, p95) = median_and_p95(times);
    println!("  {what}: mediana {median:?}, p95 {p95:?}");
}

/// Cuánto tarda `once`, cada vez.
fn timed(mut once: impl FnMut()) -> Vec<Duration> {
    let each = |_| {
        let start = Instant::now();
        once();
        start.elapsed()
    };
    (0..ROUNDS).map(each).collect()
}

fn commit_all(repo: &Path) {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "archivos"]);
}

fn fill(dir: &Path, files: usize) {
    for n in 0..files {
        let file = dir.join(format!("d{}/archivo-{n}.txt", n / 100));
        write(&file, &format!("contenido del archivo {n}\n"));
    }
}

#[test]
#[ignore = "mide tiempos: cargo test --release --test verificaciones tiempo -- --ignored --nocapture"]
fn tiempo_de_la_huella() {
    let dir = temp();
    let repo = repo(dir.path());
    fill(&repo, FILES);
    commit_all(&repo);
    println!("huella de un repo de {FILES} archivos, {ROUNDS} veces");
    let measure = || {
        timed(|| {
            huella(&repo);
        })
    };
    report("sin cambios", measure());
    for n in 0..100 {
        let file = repo.join(format!("d{n}/archivo-{}.txt", n * 100));
        write(&file, "cambiado\n");
    }
    report("con 100 cambiados", measure());
    git(&repo, &["checkout", "-q", "."]);
    // El repo de dentro, con mil archivos.
    let inner = repo.join("dentro");
    origin(&inner);
    identify(&inner);
    fill(&inner, 1000);
    commit_all(&inner);
    report("con un repo de 1000 archivos dentro", measure());
}

#[test]
#[ignore = "mide tiempos: cargo test --release --test verificaciones tiempo -- --ignored --nocapture"]
fn tiempo_de_la_huella_inicial_con_20_repos() {
    let names: Vec<String> = (0..20).map(|n| format!("r{n}")).collect();
    let repos: Vec<&str> = names.iter().map(String::as_str).collect();
    let checks = [counted("Pruebas")];
    let declared: Vec<(&str, &[Check])> = repos.iter().map(|repo| (*repo, &checks[..])).collect();
    let mut ws = Agents::new(&repos, &declared);
    for repo in &repos {
        let repo = ws.root.join(repo);
        identify(&repo);
        fill(&repo, 1000);
        commit_all(&repo);
    }
    ws.start("Todo", None);
    let mut times = Vec::new();
    for _ in 0..ROUNDS {
        ws.setup.order("ws", "trabaja");
        // Desde que se pide hasta que llega: el turno recién abierto todavía no la tiene.
        while !ws.verification().is_looking() {
            ws.harness.step();
        }
        let start = Instant::now();
        while ws.verification().is_looking() {
            ws.harness.step();
            std::thread::sleep(Duration::from_millis(1));
        }
        times.push(start.elapsed());
        ws.end("ws", "Todo", "termina");
    }
    println!("huella inicial de 20 repos de 1000 archivos, {ROUNDS} veces");
    report("sin cambios", times);
}

/// La memoria del proceso según Linux, en KiB. En otro sistema no se sabe.
fn memory(field: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix(field))?;
    line.trim_matches([':', ' ', '\t', 'k', 'B']).parse().ok()
}

#[test]
#[ignore = "mide tiempos: cargo test --release --test verificaciones tiempo -- --ignored --nocapture"]
fn tiempo_de_un_comando_que_escribe_100_mb() {
    let runner = Runner::new();
    let command = "yes 'una línea de salida como las de una prueba' | head -c 100000000";
    let (mut kept, mut peaks) = (0, Vec::new());
    let times = timed(|| {
        // Vuelve a contar el máximo desde aquí.
        let _ = fs::write("/proc/self/clear_refs", "5");
        let before = memory("VmRSS");
        let run = runner.start(command, LIMIT);
        assert_eq!(end(&run), End::Exited(0));
        kept = kept.max(run.log().text.len());
        peaks.extend(memory("VmHWM").zip(before).map(|(peak, was)| peak - was));
    });
    println!("un comando que escribe 100 MB, {ROUNDS} veces");
    report("tiempo", times);
    println!("  salida retenida: {} KiB como máximo", kept / 1024);
    let peak = peaks.iter().max();
    println!("  memoria del proceso: sube {peak:?} KiB como máximo");
}

fn frames(harness: &mut Harness<'_, App>) -> Vec<Duration> {
    harness.run_steps(10);
    timed(|| harness.step())
}

#[test]
#[ignore = "mide tiempos: cargo test --release --test verificaciones tiempo -- --ignored --nocapture"]
fn tiempo_por_cuadro_de_la_pantalla_de_resultados() {
    // 300 KB de una vez; después calla hasta que se le pide seguir escribiendo.
    let command = "yes 'una línea de salida como las de una prueba' | head -c 300000; \
                   echo >> ../corridos; while [ ! -e ../escribe ]; do sleep 0.05; done; \
                   while [ ! -e ../seguir ]; do echo otra línea; sleep 0.002; done";
    let mut ws = Agents::new(&["api"], &[("api", &[check("Larga", command)])]);
    ws.start("Moneda", Some("api"));
    ws.work("api", "Moneda");
    ws.write("api/nuevo", "1\n");
    ws.end("api", "Moneda", "termina");
    ws.until_ran(1);
    click(&mut ws.harness, "Todos los agentes");
    click(&mut ws.harness, "Ver resultados, Moneda");
    expect(&mut ws.harness, "Larga · api");
    println!("un cuadro de la pantalla de resultados con 256 KB de salida, {ROUNDS} veces");
    report("sin salida nueva", frames(&mut ws.harness));
    ws.write("escribe", "");
    ws.harness.run_steps(10);
    let times = (0..ROUNDS).map(|_| {
        std::thread::sleep(Duration::from_millis(20));
        let start = Instant::now();
        ws.harness.step();
        start.elapsed()
    });
    report("con salida nueva en cada cuadro", times.collect());
    ws.write("seguir", "");
    ws.settled(0);
}

/// Se corre igual en la versión anterior a las verificaciones, para comparar.
#[test]
#[ignore = "mide tiempos: cargo test --release --test verificaciones tiempo -- --ignored --nocapture"]
fn tiempo_por_cuadro_sin_verificaciones() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    for (title, repo) in [("Moneda", "api"), ("Portada", "web")] {
        start_agent(&mut harness, title, Some(repo));
        expect(
            &mut harness,
            &format!("{title}. Claude Code, sin actividad, {repo}"),
        );
    }
    println!("un cuadro de una app sin verificaciones, {ROUNDS} veces");
    report("en un agente", frames(&mut harness));
    click(&mut harness, "Todos los agentes");
    report("en «Todos los agentes»", frames(&mut harness));
}
