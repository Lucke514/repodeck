use super::*;

const LIMIT: Duration = Duration::from_secs(20);

fn git(dir: &Path, args: &[&str]) {
    // Sin firma: las pruebas no tocan las llaves de quien las corre.
    let identity = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
    ];
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(identity)
        .args(args)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    dir
}

fn put(dir: &Path, name: &str, content: impl AsRef<[u8]>) {
    fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
    fs::write(dir.join(name), content).unwrap();
}

fn commit(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "paso"]);
}

fn review(dir: &Path, name: &str) -> Review {
    read(dir, Some(Path::new(name)), LIMIT).unwrap()
}

fn rows(review: &Review) -> &[Row] {
    match &review.shown {
        Some((_, Content::Rows(rows))) => rows,
        other => panic!("sin líneas: {other:?}"),
    }
}

fn lines(count: usize) -> String {
    (1..=count).map(|n| format!("{n}\n")).collect()
}

#[test]
fn each_file_has_its_counts_and_new_files_count() {
    let dir = repo();
    let dir = dir.path();
    put(dir, "a.txt", lines(20));
    put(dir, "movido.txt", lines(5));
    commit(dir);
    put(dir, "a.txt", lines(20).replace("10\n", "diez\n"));
    put(dir, "nueva/b [1].txt", "uno\ndos");
    git(dir, &["mv", "movido.txt", "otro.txt"]);

    let found = review(dir, "a.txt");
    let files: Vec<_> = found
        .files
        .iter()
        .map(|file| (file.path.to_str().unwrap(), file.added, file.removed))
        .collect();
    assert_eq!(
        files,
        [
            ("a.txt", 1, 1),
            ("nueva/b [1].txt", 2, 0),
            ("otro.txt", 0, 0)
        ]
    );
    assert_eq!((found.added(), found.removed()), (3, 1));
    assert_eq!(found.commit.len(), 7);
    assert_eq!(found.branch.as_deref(), Some("main"));
    assert_eq!(
        rows(&found),
        [
            Row::From(7),
            Row::Same(7, "7".into()),
            Row::Same(8, "8".into()),
            Row::Same(9, "9".into()),
            Row::Removed(10, "10".into()),
            Row::Added(10, "diez".into()),
            Row::Same(11, "11".into()),
            Row::Same(12, "12".into()),
            Row::Same(13, "13".into()),
        ]
    );
    assert_eq!(
        rows(&review(dir, "nueva/b [1].txt")),
        [
            Row::From(1),
            Row::Added(1, "uno".into()),
            Row::Added(2, "dos".into())
        ]
    );
    let renamed = review(dir, "otro.txt");
    assert_eq!(renamed.shown.unwrap().1, Content::Nothing);
}

#[test]
fn a_deleted_line_that_looks_like_a_header_is_still_a_line() {
    let diff = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1 @@\n--- guiones\n queda\n";
    assert_eq!(
        diff_rows(diff),
        [
            Row::From(1),
            Row::Removed(1, "-- guiones".into()),
            Row::Same(1, "queda".into())
        ]
    );
}

#[test]
fn binary_and_huge_files_say_how_much_changed() {
    let dir = repo();
    let dir = dir.path();
    put(dir, "logo.png", [0_u8; 100]);
    put(dir, "datos.bin", [0_u8; 10]);
    put(dir, "largo.txt", lines(10));
    put(dir, "ancho.txt", "x\n");
    commit(dir);
    put(dir, "logo.png", [0_u8; 200]);
    fs::remove_file(dir.join("datos.bin")).unwrap();
    put(dir, "largo.txt", lines(6_000));
    put(dir, "ancho.txt", "x".repeat(2 * 1024 * 1024));

    let shown = |name| review(dir, name).shown.unwrap().1;
    assert_eq!(
        shown("logo.png"),
        Content::Binary {
            image: true,
            before: Some(100),
            after: Some(200)
        }
    );
    assert_eq!(
        shown("datos.bin"),
        Content::Binary {
            image: false,
            before: Some(10),
            after: None
        }
    );
    assert_eq!(shown("largo.txt"), Content::TooLong { lines: 5_990 });
    assert_eq!(
        shown("ancho.txt"),
        Content::TooBig {
            bytes: 2 * 1024 * 1024
        }
    );
}

#[test]
fn a_repo_without_commits_or_changes_can_be_read() {
    let dir = repo();
    let dir = dir.path();
    assert_eq!(read(dir, None, LIMIT).unwrap().shown, None);
    put(dir, "a.txt", "uno\n");
    git(dir, &["add", "."]);
    let found = review(dir, "a.txt");
    assert_eq!((found.added(), &*found.commit), (1, ""));
    assert_eq!(rows(&found), [Row::From(1), Row::Added(1, "uno".into())]);
}

#[test]
fn a_merge_that_stops_shows_both_versions() {
    let dir = repo();
    let dir = dir.path();
    put(dir, "a.txt", lines(9));
    put(dir, "borrado.txt", "x\n");
    commit(dir);
    git(dir, &["switch", "-qc", "otra"]);
    put(dir, "a.txt", lines(9).replace("5\n", "de la otra\n"));
    put(dir, "borrado.txt", "cambiado\n");
    commit(dir);
    git(dir, &["switch", "-q", "main"]);
    put(dir, "a.txt", lines(9).replace("5\n", "lo mío\ny más\n"));
    fs::remove_file(dir.join("borrado.txt")).unwrap();
    commit(dir);
    let preview = preview(dir, "otra", LIMIT).unwrap();
    assert_eq!((preview.commits, preview.conflicts), (1, Some(2)));
    assert!(preview.diverged);
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["merge", "-q", "otra"])
        .output()
        .unwrap();

    let found = review(dir, "a.txt");
    assert_eq!(
        found.operation,
        Some(Operation::Merge {
            from: "otra".into()
        })
    );
    let [a, deleted] = &found.unmerged[..] else {
        panic!("{:?}", found.unmerged);
    };
    assert_eq!((a.mine, a.theirs, a.resolved), (2, 1, false));
    assert!(!deleted.resolved);
    assert_eq!(
        rows(&found),
        [
            Row::From(2),
            Row::Same(2, "2".into()),
            Row::Same(3, "3".into()),
            Row::Same(4, "4".into()),
            Row::Mine,
            Row::Added(5, "lo mío".into()),
            Row::Added(6, "y más".into()),
            Row::Theirs,
            Row::Removed(5, "de la otra".into()),
            Row::End,
            Row::Same(7, "6".into()),
            Row::Same(8, "7".into()),
            Row::Same(9, "8".into()),
        ]
    );
    put(dir, "a.txt", lines(9));
    assert!(review(dir, "a.txt").unmerged[0].resolved);
}

#[test]
fn the_merged_branch_is_named_as_people_call_it() {
    for (message, name) in [
        ("Merge branch 'main' into feature/x", "main"),
        (
            "Merge remote-tracking branch 'origin/feature/pagos' into x",
            "feature/pagos",
        ),
        (
            "Merge remote-tracking branch 'refs/remotes/origin/main'",
            "main",
        ),
    ] {
        assert_eq!(merged_branch(message).as_deref(), Some(name));
    }
}
