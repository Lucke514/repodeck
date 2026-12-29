//! Contar los archivos de un repo no atrasa lo demás. Va aparte porque pone un Git lento en el PATH.

mod comun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::{Duration, Instant};

use comun::{Saved, app, has, on_screen, origin, wait};

#[test]
fn the_state_of_the_repos_does_not_wait_for_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ws");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("workspace.repos"), "api u\n").unwrap();
    fs::write(root.join("repos.sh"), "sleep 60\n").unwrap();
    origin(&root.join("api"));
    fs::write(root.join("api/README.md"), "cambiado").unwrap();

    // Solo contar usa `diff --name-only`: ese se demora.
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in *\" --name-only \"*) sleep 10 ;; esac\nexec {} \"$@\"\n",
        real.trim()
    );
    fs::write(bin.join("git"), script).unwrap();
    fs::set_permissions(bin.join("git"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = std::env::join_paths([bin].into_iter().chain(std::env::split_paths(&path))).unwrap();
    // SAFETY: es la única prueba de este programa y todavía no hay otros hilos que lean el entorno.
    unsafe { std::env::set_var("PATH", path) };

    let start = Instant::now();
    let saved = Saved::with_language("es");
    let mut harness = app(&saved, Some(root), [1280.0, 800.0]);
    let shown = wait(|| {
        harness.step();
        let texts = on_screen(&harness);
        texts.iter().any(|text| text.contains("1 cambio"))
    });
    assert!(shown, "{:#?}", on_screen(&harness));
    let took = start.elapsed();
    assert!(took < Duration::from_secs(8), "{took:?}");
    assert!(has(&harness, "Cambios"));

    let counted = wait(|| {
        harness.step();
        has(&harness, "Cambios. 1 archivo")
    });
    assert!(counted, "{:#?}", on_screen(&harness));
}
