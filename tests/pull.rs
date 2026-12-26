//! Traer cambios, con repos y orígenes temporales: ni red ni cuentas.

mod comun;

use std::fs;

use repodeck::core::review::{self, Content, Operation, Row};
use repodeck::services::pull::{self, Outcome};
use repodeck::services::tools::Tools;
use tempfile::TempDir;

use comun::github::Computer;
use comun::repos::{Remote, commit, lines, put};

struct Setup {
    computer: Computer,
    _dir: TempDir,
    remote: Remote,
    tools: Tools,
}

fn setup() -> Setup {
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new(dir.path().join("origen"), dir.path().join("api"));
    let tools = computer.tools();
    Setup {
        computer,
        _dir: dir,
        remote,
        tools,
    }
}

impl Setup {
    fn read(&self) -> review::Review {
        review::read(&self.remote.repo, None, std::time::Duration::from_secs(20)).unwrap()
    }

    /// La rama `otra` del origen, ya consultada.
    fn bring_other(&self) -> Outcome {
        pull::fetch(&self.tools, &self.remote.repo, "origin").unwrap();
        pull::merge(
            &self.tools,
            &self.remote.repo,
            "refs/remotes/origin/otra",
            "otra",
        )
    }

    fn hook(&self, name: &str, text: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = self.remote.repo.join(".git/hooks").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Los cambios sin commit: uno preparado, uno sin preparar y uno nuevo.
    fn work(&self) {
        put(&self.remote.repo, "a.txt", &lines(&[(2, "preparado")]));
        self.remote.git(&["add", "a.txt"]);
        put(&self.remote.repo, "b.txt", &lines(&[(18, "sin preparar")]));
        put(&self.remote.repo, "nuevo.txt", "nuevo\n");
    }

    fn status(&self) -> String {
        self.remote.git(&["status", "--porcelain"])
    }
}

#[test]
fn pulling_the_own_branch_moves_forward_and_keeps_the_changes() {
    let setup = setup();
    setup
        .remote
        .push("main", "a.txt", &lines(&[(15, "de GitHub")]));
    setup.work();
    let before = setup.status();

    assert_eq!(pull::pull(&setup.tools, &setup.remote.repo), Outcome::Done);
    assert_eq!(
        setup.remote.read("a.txt"),
        lines(&[(2, "preparado"), (15, "de GitHub")])
    );
    assert_eq!(
        setup.status(),
        before,
        "sigue sin commit, y preparado lo mismo"
    );
    assert_eq!(setup.remote.git(&["stash", "list"]), "");
    assert_eq!(pull::pending(&setup.remote.repo), None);
    assert_eq!(setup.read().behind, 0);
}

#[test]
fn separate_commits_are_only_merged_when_asked() {
    let setup = setup();
    setup
        .remote
        .push("main", "a.txt", &lines(&[(15, "de GitHub")]));
    put(&setup.remote.repo, "b.txt", &lines(&[(1, "mío")]));
    commit(&setup.remote.repo, "mío");
    let head = setup.remote.git(&["rev-parse", "HEAD"]);

    assert_eq!(
        pull::pull(&setup.tools, &setup.remote.repo),
        Outcome::Diverged
    );
    assert_eq!(setup.remote.git(&["rev-parse", "HEAD"]), head);

    let merged = pull::merge(&setup.tools, &setup.remote.repo, "@{upstream}", "main");
    assert_eq!(merged, Outcome::Done);
    assert_eq!(setup.remote.git(&["log", "-1", "--format=%an"]), "Prueba");
    assert_eq!(
        setup
            .remote
            .git(&["rev-list", "--count", "--merges", "HEAD"]),
        "1"
    );
    // No se sube solo.
    assert_eq!(setup.read().ahead, 2);
}

#[test]
fn without_reaching_the_remote_the_reason_is_told_and_nothing_changes() {
    let setup = setup();
    setup.work();
    let before = setup.status();
    fs::remove_dir_all(&setup.remote.origin).unwrap();
    let Outcome::Failed(why) = pull::pull(&setup.tools, &setup.remote.repo) else {
        panic!("tenía que fallar");
    };
    assert!(why.contains("origen"), "{why}");
    assert_eq!(setup.status(), before);
}

#[test]
fn a_conflict_can_be_undone_leaving_everything_as_before() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "mío")]));
    commit(&setup.remote.repo, "mío");
    put(&setup.remote.repo, "b.txt", &lines(&[(3, "preparado")]));
    setup.remote.git(&["add", "b.txt"]);
    put(&setup.remote.repo, "nuevo.txt", "nuevo\n");
    let (before, head) = (setup.status(), setup.remote.git(&["rev-parse", "HEAD"]));

    assert_eq!(setup.bring_other(), Outcome::Conflicts);
    let found = setup.read();
    assert_eq!(found.unmerged.len(), 1);
    assert_eq!(pull::pending(&setup.remote.repo).unwrap().from, "otra");
    // Con algo a medias no se parte otro.
    assert!(matches!(setup.bring_other(), Outcome::Failed(_)));

    assert_eq!(pull::undo(&setup.tools, &setup.remote.repo), Outcome::Done);
    assert_eq!(setup.status(), before);
    assert_eq!(setup.remote.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(setup.remote.read("a.txt"), lines(&[(10, "mío")]));
    assert_eq!(setup.remote.git(&["stash", "list"]), "");
    assert_eq!(pull::pending(&setup.remote.repo), None);
}

#[test]
fn once_resolved_the_merge_is_finished_and_the_changes_return() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "mío")]));
    commit(&setup.remote.repo, "mío");
    put(&setup.remote.repo, "b.txt", &lines(&[(3, "preparado")]));
    setup.remote.git(&["add", "b.txt"]);
    assert_eq!(setup.bring_other(), Outcome::Conflicts);
    assert_eq!(
        pull::finish(&setup.tools, &setup.remote.repo),
        Outcome::Conflicts
    );

    put(&setup.remote.repo, "a.txt", &lines(&[(10, "los dos")]));
    assert_eq!(
        pull::finish(&setup.tools, &setup.remote.repo),
        Outcome::Done
    );
    assert_eq!(setup.read().operation, None);
    assert_eq!(setup.status(), "M  b.txt");
    assert_eq!(
        setup
            .remote
            .git(&["rev-list", "--count", "--merges", "HEAD"]),
        "1"
    );
    assert_eq!(setup.remote.git(&["stash", "list"]), "");
}

#[test]
fn a_merge_finished_elsewhere_gets_the_changes_back() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "mío")]));
    commit(&setup.remote.repo, "mío");
    put(&setup.remote.repo, "b.txt", &lines(&[(3, "preparado")]));
    setup.remote.git(&["add", "b.txt"]);
    assert_eq!(setup.bring_other(), Outcome::Conflicts);

    put(&setup.remote.repo, "a.txt", &lines(&[(10, "los dos")]));
    setup.remote.git(&["add", "a.txt"]);
    setup.remote.git(&["commit", "--no-edit", "--quiet"]);
    assert!(pull::needs_restore(&setup.remote.repo, &setup.read()));
    assert_eq!(
        pull::restore(&setup.tools, &setup.remote.repo),
        Outcome::Done
    );
    assert_eq!(setup.status(), "M  b.txt");
}

#[test]
fn changes_that_conflict_on_the_way_back_are_not_lost() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "sin commit")]));

    assert_eq!(setup.bring_other(), Outcome::Kept);
    assert!(pull::pending(&setup.remote.repo).unwrap().kept);
    let kept = setup.remote.git(&["stash", "list"]);
    assert!(
        kept.contains("RepoDeck: antes de traer otra") || kept.contains("RepoDeck: before"),
        "{kept}"
    );
    assert!(setup.remote.read("a.txt").contains("sin commit"));
    let found = setup.read();
    assert_eq!(found.unmerged.len(), 1);
    // Aunque git las ponga al revés, lo de la persona se presenta como suyo.
    let Some((_, Content::Rows(rows))) = found.shown else {
        panic!("tenía que haber un choque");
    };
    assert!(
        rows.contains(&Row::Added(10, "sin commit".into())),
        "{rows:?}"
    );
    assert!(
        rows.contains(&Row::Removed(10, "de la otra".into())),
        "{rows:?}"
    );

    put(&setup.remote.repo, "a.txt", &lines(&[(10, "los dos")]));
    assert_eq!(
        pull::mark_resolved(&setup.tools, &setup.remote.repo),
        Outcome::Done
    );
    assert_eq!(setup.status(), "M a.txt");
    assert_ne!(setup.remote.git(&["stash", "list"]), "", "la copia queda");

    // Sin nada por resolver, no suelta lo que la persona preparó.
    setup.remote.git(&["add", "a.txt"]);
    pull::mark_resolved(&setup.tools, &setup.remote.repo);
    assert_eq!(setup.status(), "M  a.txt");
}

#[test]
fn a_rejected_commit_shows_the_message_and_can_be_undone() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "b.txt", &lines(&[(1, "mío")]));
    commit(&setup.remote.repo, "mío");
    put(&setup.remote.repo, "a.txt", &lines(&[(1, "sin commit")]));
    let head = setup.remote.git(&["rev-parse", "HEAD"]);
    setup.hook("pre-merge-commit", "echo 'la revisión falló'; exit 1");

    assert_eq!(setup.bring_other(), Outcome::Rejected);
    let pending = pull::pending(&setup.remote.repo).unwrap();
    assert_eq!(pending.rejected.as_deref(), Some("la revisión falló"));
    assert_eq!(
        setup.read().operation,
        Some(Operation::Merge {
            from: "otra".into()
        })
    );
    assert_eq!(pull::undo(&setup.tools, &setup.remote.repo), Outcome::Done);
    assert_eq!(setup.remote.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(setup.remote.read("a.txt"), lines(&[(1, "sin commit")]));
}

#[test]
fn a_merge_that_someone_else_started_is_not_undone() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "mío")]));
    commit(&setup.remote.repo, "mío");
    pull::fetch(&setup.tools, &setup.remote.repo, "origin").unwrap();
    setup.remote.git(&["merge", "-q", "origin/otra"]);
    assert_eq!(pull::pending(&setup.remote.repo), None);
    assert!(matches!(
        pull::undo(&setup.tools, &setup.remote.repo),
        Outcome::Failed(_)
    ));
    assert!(matches!(setup.bring_other(), Outcome::Failed(_)));
    assert_eq!(setup.read().unmerged.len(), 1);
    let _ = &setup.computer;
}
