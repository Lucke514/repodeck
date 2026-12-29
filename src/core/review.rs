//! Lo que muestra la vista de un repo: los archivos sin commit, el código de uno, lo que falta
//! resolver y las ramas que se pueden traer. No toca los archivos ni las ramas, y no usa la red.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::core::git::{self, Failure};

/// Con más líneas cambiadas que estas, el código no se muestra.
pub const TOO_LONG: u64 = 5_000;
/// Lo mismo, en bytes: una sola línea también puede ser enorme.
const TOO_BIG: u64 = 1024 * 1024;
/// Las líneas sin cambios que acompañan a cada cambio.
const CONTEXT: usize = 3;
const IMAGES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tiff"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Review {
    /// `None` con el HEAD desacoplado.
    pub branch: Option<String>,
    /// El commit en que está, abreviado. Vacío en un repo sin commits.
    pub commit: String,
    /// El remoto de la rama o, si no tiene, el del repo.
    pub remote: Option<String>,
    /// La rama de GitHub que sigue esta.
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<FileChange>,
    /// Un merge o un rebase sin terminar.
    pub operation: Option<Operation>,
    /// Los archivos con versiones por resolver.
    pub unmerged: Vec<Unmerged>,
    /// El archivo que se ve y lo que se muestra de él.
    pub shown: Option<(PathBuf, Content)>,
}

impl Review {
    pub fn added(&self) -> u64 {
        self.files.iter().map(|file| file.added).sum()
    }

    pub fn removed(&self) -> u64 {
        self.files.iter().map(|file| file.removed).sum()
    }

    /// Hay algo que terminar antes de traer otra cosa.
    fn merging(&self) -> bool {
        matches!(self.operation, Some(Operation::Merge { .. }))
    }

    pub fn is_stuck(&self) -> bool {
        self.operation.is_some() || !self.unmerged.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Image,
    Binary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    /// Desde la raíz del repo.
    pub path: PathBuf,
    /// El nombre anterior de uno que cambió de nombre.
    pub old: Option<PathBuf>,
    pub added: u64,
    pub removed: u64,
    pub kind: Kind,
    /// Git todavía no lo sigue.
    untracked: bool,
}

impl FileChange {
    /// Uno sin líneas contadas.
    #[cfg(test)]
    pub(crate) fn new(path: PathBuf, kind: Kind) -> Self {
        Self {
            path,
            old: None,
            added: 0,
            removed: 0,
            kind,
            untracked: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Con el nombre de la rama que se está uniendo, o su commit.
    Merge { from: String },
    /// Con la rama que se está moviendo.
    Rebase { branch: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmerged {
    pub path: PathBuf,
    /// Ya no le quedan marcas: se puede dar por resuelto.
    pub resolved: bool,
    /// Las líneas de cada versión.
    pub mine: u64,
    pub theirs: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    /// Comienza un trozo, desde esta línea.
    From(usize),
    Same(usize, String),
    Added(usize, String),
    Removed(usize, String),
    /// Comienza la versión propia de un choque.
    Mine,
    /// Comienza la que llega.
    Theirs,
    /// Termina el choque.
    End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Rows(Vec<Row>),
    /// Un archivo que no es texto, con su tamaño antes y después. Falta el que no existe.
    Binary {
        image: bool,
        before: Option<u64>,
        after: Option<u64>,
    },
    /// Cambió demasiadas líneas.
    TooLong {
        lines: u64,
    },
    /// Ocupa demasiado.
    TooBig {
        bytes: u64,
    },
    /// Cambió el nombre o los permisos, no lo que dice.
    Nothing,
}

/// El estado del repo y lo que se ve del archivo `selected` o, sin él, del primero.
pub fn read(path: &Path, selected: Option<&Path>, limit: Duration) -> Result<Review, Failure> {
    let repo = Repo::new(path, limit);
    let (mut review, base) = repo.review()?;
    if review.is_stuck() {
        let wanted = review
            .unmerged
            .iter()
            .find(|file| Some(&*file.path) == selected);
        if let Some(file) = wanted.or(review.unmerged.first()) {
            review.shown = Some((
                file.path.clone(),
                repo.conflict(&file.path, &base, review.merging())?,
            ));
        }
    }
    if review.shown.is_none() && review.unmerged.is_empty() {
        let wanted = review
            .files
            .iter()
            .find(|file| Some(&*file.path) == selected);
        if let Some(file) = wanted.or(review.files.first()) {
            review.shown = Some((file.path.clone(), repo.content(&base, file)?));
        }
    }
    Ok(review)
}

/// El estado de un repo y el código de algunos de sus archivos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub review: Review,
    pub contents: HashMap<PathBuf, Content>,
}

/// El estado del repo y el código de los archivos de `wanted` que tengan cambios. Con archivos por
/// resolver no se lee ninguno.
pub fn read_files(path: &Path, wanted: &[PathBuf], limit: Duration) -> Result<Files, Failure> {
    let repo = Repo::new(path, limit);
    let (review, base) = repo.review()?;
    let mut contents = HashMap::new();
    if review.unmerged.is_empty() {
        for file in review
            .files
            .iter()
            .filter(|file| wanted.contains(&file.path))
        {
            contents.insert(file.path.clone(), repo.content(&base, file)?);
        }
    }
    Ok(Files { review, contents })
}

/// Cuántos archivos tienen cambios sin commit, contados como en `read` pero sin leer ninguno.
pub fn count(path: &Path, limit: Duration) -> Result<usize, Failure> {
    let repo = Repo::new(path, limit);
    let (status, base) = repo.status()?;
    let mut files = status.untracked;
    if !status.tracked.is_empty() {
        let output = repo.git(&[
            "diff",
            "--name-only",
            "-z",
            "-M",
            "--no-ext-diff",
            "--no-relative",
            &base,
            "--",
        ])?;
        files.extend(names(&output));
    }
    Ok(files.len())
}

/// Una rama del remoto que se puede traer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// Sin el nombre del remoto.
    pub name: String,
    /// Como se le pide a git.
    pub full: String,
    /// Es la rama en que se está.
    pub current: bool,
    /// Es la principal del repo.
    pub principal: bool,
    /// Los commits que le faltan a la rama actual.
    pub behind: u32,
}

/// Las ramas del remoto, según la última consulta: primero la actual, después las principales y
/// después las demás, de la más reciente a la más antigua.
pub fn branches(path: &Path, limit: Duration) -> Result<Vec<Branch>, Failure> {
    let repo = Repo::new(path, limit);
    let head = repo
        .line(&["symbolic-ref", "--quiet", "--short", "HEAD"])
        .ok();
    let Some(remote) = repo.remote(head.as_deref())? else {
        return Ok(Vec::new());
    };
    let upstream = repo
        .line(&["rev-parse", "--symbolic-full-name", "@{upstream}"])
        .ok();
    let prefix = format!("refs/remotes/{remote}/");
    let default = repo
        .line(&["symbolic-ref", "--quiet", &format!("{prefix}HEAD")])
        .ok();
    let refs = repo.text(&[
        "for-each-ref",
        "--sort=-committerdate",
        "--format=%(refname)",
        &prefix,
    ])?;

    let mut branches = Vec::new();
    for full in refs.lines() {
        let Some(name) = full.strip_prefix(&prefix).filter(|name| *name != "HEAD") else {
            continue;
        };
        let current = upstream.as_deref() == Some(full);
        let principal =
            default.as_deref() == Some(full) || matches!(name, "main" | "master" | "production");
        let range = format!("HEAD..{full}");
        branches.push(Branch {
            name: name.to_owned(),
            full: full.to_owned(),
            current,
            principal: principal && !current,
            behind: repo.count(&range)?,
        });
    }
    branches.sort_by_key(|branch| (!branch.current, !branch.principal));
    Ok(branches)
}

/// Lo que pasaría al traer una rama.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub commits: u32,
    /// Los archivos sin commit que lo que llega también cambia.
    pub touched: Vec<PathBuf>,
    /// Los archivos que chocan. `None` si este git no lo puede saber sin unir.
    pub conflicts: Option<usize>,
    /// Hay cambios preparados: git no une sin apartarlos.
    pub staged: bool,
    /// La rama actual tiene commits que la otra no: unirlas crea un commit.
    pub diverged: bool,
}

pub fn preview(path: &Path, full: &str, limit: Duration) -> Result<Preview, Failure> {
    let repo = Repo::new(path, limit);
    let status = repo.git(&["status", "--porcelain=v2", "-z", "--untracked-files=all"])?;
    let status = Status::parse(&status);
    let range = format!("HEAD...{full}");
    let incoming = repo.git(&["diff", "--name-only", "-z", "--no-renames", &range, "--"])?;
    let incoming: BTreeSet<_> = names(&incoming).collect();
    let mut dirty = status.tracked;
    dirty.extend(status.untracked);
    Ok(Preview {
        commits: repo.count(&format!("HEAD..{full}"))?,
        touched: dirty
            .into_iter()
            .filter(|file| incoming.contains(file))
            .collect(),
        conflicts: repo.would_conflict(full),
        staged: status.staged,
        diverged: repo.count(&format!("{full}..HEAD"))? > 0,
    })
}

/// Los archivos que están por resolver.
pub fn unmerged_names(path: &Path, limit: Duration) -> Result<Vec<PathBuf>, Failure> {
    let repo = Repo::new(path, limit);
    let status = repo.git(&["status", "--porcelain=v2", "-z"])?;
    Ok(Status::parse(&status).unmerged)
}

#[derive(Default)]
struct Status {
    oid: String,
    branch: Option<String>,
    upstream: Option<String>,
    ahead: u32,
    behind: u32,
    /// Lo que git sigue y cambió, con ambos nombres si cambió de nombre.
    tracked: BTreeSet<PathBuf>,
    untracked: BTreeSet<PathBuf>,
    unmerged: Vec<PathBuf>,
    staged: bool,
}

impl Status {
    /// Lo que dice `git status --porcelain=v2 -z`.
    fn parse(output: &[u8]) -> Self {
        let mut status = Self::default();
        let mut records = output.split(|&byte| byte == 0);
        while let Some(record) = records.next() {
            let fields = |count| record.splitn(count, |&byte| byte == b' ');
            let text = String::from_utf8_lossy(record);
            match record.first() {
                Some(b'#') => {
                    if let Some(oid) = text.strip_prefix("# branch.oid ") {
                        if oid != "(initial)" {
                            status.oid = oid.to_owned();
                        }
                    } else if let Some(upstream) = text.strip_prefix("# branch.upstream ") {
                        status.upstream = Some(upstream.to_owned());
                    } else {
                        let found = git::parse(&text);
                        status.branch = status.branch.or(found.branch);
                        status.ahead = status.ahead.max(found.ahead);
                        status.behind = status.behind.max(found.behind);
                    }
                }
                Some(b'1') => {
                    status.staged |= record.get(2) != Some(&b'.');
                    status.tracked.extend(fields(9).nth(8).map(path_of));
                }
                Some(b'2') => {
                    status.staged |= record.get(2) != Some(&b'.');
                    status.tracked.extend(fields(10).nth(9).map(path_of));
                    status.tracked.extend(records.next().map(path_of));
                }
                Some(b'u') => {
                    if let Some(name) = fields(11).nth(10) {
                        status.tracked.insert(path_of(name));
                        status.unmerged.push(path_of(name));
                    }
                }
                Some(b'?') => status.untracked.extend(record.get(2..).map(path_of)),
                _ => {}
            }
        }
        status
    }
}

fn path_of(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(bytes))
}

fn names(output: &[u8]) -> impl Iterator<Item = PathBuf> {
    let parts = output.split(|&byte| byte == 0);
    parts.filter(|name| !name.is_empty()).map(path_of)
}

struct Repo<'a> {
    path: &'a Path,
    deadline: Instant,
}

impl<'a> Repo<'a> {
    fn new(path: &'a Path, limit: Duration) -> Self {
        Self {
            path,
            deadline: Instant::now() + limit,
        }
    }

    fn git<S: AsRef<OsStr>>(&self, args: &[S]) -> Result<Vec<u8>, Failure> {
        git::run(self.path, args, self.deadline)
    }

    fn text(&self, args: &[&str]) -> Result<String, Failure> {
        Ok(String::from_utf8_lossy(&self.git(args)?).into_owned())
    }

    /// Lo que dice `git status`, y contra qué se comparan sus cambios.
    fn status(&self) -> Result<(Status, String), Failure> {
        let status = self.git(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
        ])?;
        let status = Status::parse(&status);
        let base = self.base(&status.oid)?;
        Ok((status, base))
    }

    /// El estado del repo, sin el código de ningún archivo, y contra qué se compara.
    fn review(&self) -> Result<(Review, String), Failure> {
        let (status, base) = self.status()?;
        let mut review = Review {
            branch: status.branch,
            upstream: status.upstream,
            ahead: status.ahead,
            behind: status.behind,
            ..Review::default()
        };
        review.commit = status.oid.chars().take(7).collect();
        review.operation = self.operation()?;
        review.remote = self.remote(review.branch.as_deref())?;
        review.files = self.files(&base, &status.untracked, !status.tracked.is_empty())?;
        for name in status.unmerged {
            let file = self.unmerged(name, review.merging())?;
            review.unmerged.push(file);
        }
        Ok((review, base))
    }

    fn line(&self, args: &[&str]) -> Result<String, Failure> {
        Ok(self.text(args)?.trim().to_owned())
    }

    fn count(&self, range: &str) -> Result<u32, Failure> {
        let count = self.line(&["rev-list", "--count", range, "--"])?;
        Ok(count.parse().unwrap_or(0))
    }

    fn git_dir(&self) -> Result<PathBuf, Failure> {
        let dir = self.line(&["rev-parse", "--absolute-git-dir"])?;
        Ok(PathBuf::from(dir))
    }

    fn operation(&self) -> Result<Option<Operation>, Failure> {
        let dir = self.git_dir()?;
        for folder in ["rebase-merge", "rebase-apply"] {
            let folder = dir.join(folder);
            if folder.is_dir() {
                let head = fs::read_to_string(folder.join("head-name")).unwrap_or_default();
                let branch = head.trim().trim_start_matches("refs/heads/").to_owned();
                return Ok(Some(Operation::Rebase { branch }));
            }
        }
        let Ok(head) = fs::read_to_string(dir.join("MERGE_HEAD")) else {
            return Ok(None);
        };
        let message = fs::read_to_string(dir.join("MERGE_MSG")).unwrap_or_default();
        let from = merged_branch(&message).unwrap_or_else(|| head.trim().chars().take(7).collect());
        Ok(Some(Operation::Merge { from }))
    }

    /// El remoto de la rama o, si no tiene, `origin` o el primero.
    fn remote(&self, branch: Option<&str>) -> Result<Option<String>, Failure> {
        let remotes = self.text(&["remote"])?;
        let of_branch = branch.and_then(|branch| {
            let key = format!("branch.{branch}.remote");
            self.line(&["config", "--get", &key]).ok()
        });
        let names: Vec<_> = remotes.lines().collect();
        let chosen = of_branch
            .as_deref()
            .filter(|name| names.contains(name))
            .or_else(|| names.iter().copied().find(|name| *name == "origin"))
            .or_else(|| names.first().copied());
        Ok(chosen.map(str::to_owned))
    }

    /// Contra qué se compara. Un repo sin commits se compara con nada.
    fn base(&self, oid: &str) -> Result<String, Failure> {
        if oid.is_empty() {
            self.line(&["hash-object", "-t", "tree", "/dev/null"])
        } else {
            Ok("HEAD".to_owned())
        }
    }

    fn files(
        &self,
        base: &str,
        untracked: &BTreeSet<PathBuf>,
        has_tracked: bool,
    ) -> Result<Vec<FileChange>, Failure> {
        let mut files = BTreeMap::new();
        if has_tracked {
            let output = self.git(&[
                "diff",
                "--numstat",
                "-z",
                "-M",
                "--no-ext-diff",
                "--no-textconv",
                "--no-relative",
                base,
                "--",
            ])?;
            for file in numstat(&output) {
                files.entry(file.path.clone()).or_insert(file);
            }
        }
        for name in untracked {
            let scan = scan(&self.path.join(name), self.deadline)?;
            let file = FileChange {
                path: name.clone(),
                old: None,
                added: scan.lines,
                removed: 0,
                kind: if scan.binary {
                    kind_of_binary(name)
                } else {
                    Kind::Text
                },
                untracked: true,
            };
            files.insert(name.clone(), file);
        }
        Ok(files.into_values().collect())
    }

    fn unmerged(&self, name: PathBuf, merging: bool) -> Result<Unmerged, Failure> {
        let full = self.path.join(&name);
        let text = read_small(&full);
        let rows = text.as_deref().map(conflict_rows).unwrap_or_default();
        let rows = sided(rows, merging);
        let (mut mine, mut theirs, mut side) = (0, 0, None);
        for row in &rows {
            match row {
                Row::Mine => side = Some(true),
                Row::Theirs => side = Some(false),
                Row::End => side = None,
                Row::From(_) => {}
                _ if side == Some(true) => mine += 1,
                _ if side == Some(false) => theirs += 1,
                _ => {}
            }
        }
        // Uno que una de las dos partes borró no tiene marcas: se resuelve con git.
        let stages = self.git(&[
            OsStr::new("ls-files"),
            OsStr::new("-u"),
            OsStr::new("--"),
            name.as_os_str(),
        ])?;
        let has = |stage: &str| {
            let text = String::from_utf8_lossy(&stages);
            text.lines()
                .any(|line| line.split_whitespace().nth(2) == Some(stage))
        };
        let both = has("2") && has("3");
        let marked = rows.contains(&Row::Mine);
        Ok(Unmerged {
            resolved: both && text.is_some() && !marked,
            path: name,
            mine,
            theirs,
        })
    }

    /// Un archivo por resolver: las dos versiones de cada parte o, ya sin marcas, sus cambios.
    fn conflict(&self, name: &Path, base: &str, merging: bool) -> Result<Content, Failure> {
        let full = self.path.join(name);
        if let Some(text) = read_small(&full) {
            let rows = sided(conflict_rows(&text), merging);
            if !rows.is_empty() {
                return Ok(Content::Rows(rows));
            }
        }
        let file = FileChange {
            path: name.to_owned(),
            old: None,
            added: 0,
            removed: 0,
            kind: if scan(&full, self.deadline)?.binary {
                kind_of_binary(name)
            } else {
                Kind::Text
            },
            untracked: false,
        };
        self.content(base, &file)
    }

    fn content(&self, base: &str, file: &FileChange) -> Result<Content, Failure> {
        let full = self.path.join(&file.path);
        let size = fs::symlink_metadata(&full).ok().map(|data| data.len());
        if file.kind != Kind::Text {
            let before = (!file.untracked && base == "HEAD")
                .then(|| self.size_in_head(file.old.as_deref().unwrap_or(&file.path)))
                .flatten();
            return Ok(Content::Binary {
                image: file.kind == Kind::Image,
                before,
                after: size,
            });
        }
        let lines = file.added + file.removed;
        if lines > TOO_LONG {
            return Ok(Content::TooLong { lines });
        }
        if file.untracked {
            if let Some(bytes) = size.filter(|&bytes| bytes > TOO_BIG) {
                return Ok(Content::TooBig { bytes });
            }
            let text = match fs::read_link(&full) {
                Ok(target) => target.display().to_string(),
                Err(_) => read_small(&full).unwrap_or_default(),
            };
            let rows: Vec<_> = text
                .lines()
                .enumerate()
                .map(|(index, line)| Row::Added(index + 1, line.to_owned()))
                .collect();
            return Ok(with_header(rows));
        }
        let context = format!("-U{CONTEXT}");
        let words = [
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-relative",
            "-M",
            &context,
            base,
            "--",
        ];
        let mut args: Vec<_> = words.iter().map(OsStr::new).collect();
        args.extend(file.old.iter().map(|old| old.as_os_str()));
        args.push(file.path.as_os_str());
        let output = self.git(&args)?;
        if output.len() as u64 > TOO_BIG {
            let bytes = size.unwrap_or(output.len() as u64);
            return Ok(Content::TooBig { bytes });
        }
        let rows = diff_rows(&String::from_utf8_lossy(&output));
        if rows.is_empty() {
            Ok(Content::Nothing)
        } else {
            Ok(Content::Rows(rows))
        }
    }

    fn size_in_head(&self, name: &Path) -> Option<u64> {
        let mut object = std::ffi::OsString::from("HEAD:");
        object.push(name);
        let args = [OsStr::new("cat-file"), OsStr::new("-s"), &object];
        let output = self.git(&args).ok()?;
        String::from_utf8_lossy(&output).trim().parse().ok()
    }

    /// Une sin tocar nada, para saber cuántos archivos chocarían.
    fn would_conflict(&self, full: &str) -> Option<usize> {
        let output = Command::new("git")
            .arg("-C")
            .arg(self.path)
            .args([
                "merge-tree",
                "--write-tree",
                "--name-only",
                "--no-messages",
                "-z",
            ])
            .args(["HEAD", full])
            .stdin(Stdio::null())
            .output()
            .ok()?;
        match output.status.code() {
            Some(0) => Some(0),
            // El árbol y después los archivos que chocan.
            Some(1) => Some(names(&output.stdout).count().saturating_sub(1)),
            _ => None,
        }
    }
}

/// Lo que dice `git diff --numstat -z`. Un archivo binario viene con guiones.
fn numstat(output: &[u8]) -> Vec<FileChange> {
    let mut fields = output.split(|&byte| byte == 0);
    let mut files = Vec::new();
    while let Some(field) = fields.next() {
        let mut parts = field.splitn(3, |&byte| byte == b'\t');
        let (Some(added), Some(removed), Some(name)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (mut name, mut old) = (path_of(name), None);
        if name.as_os_str().is_empty() {
            // Uno con otro nombre: siguen el anterior y el nuevo.
            old = fields.next().map(path_of);
            name = fields.next().map(path_of).unwrap_or_default();
        }
        let number = |text: &[u8]| str::from_utf8(text).ok().and_then(|n| n.parse().ok());
        let (added, removed) = (number(added), number(removed));
        let kind = if added.is_none() {
            kind_of_binary(&name)
        } else {
            Kind::Text
        };
        files.push(FileChange {
            path: name,
            old,
            added: added.unwrap_or(0),
            removed: removed.unwrap_or(0),
            kind,
            untracked: false,
        });
    }
    files
}

fn kind_of_binary(name: &Path) -> Kind {
    let extension = name.extension().and_then(OsStr::to_str).unwrap_or_default();
    let extension = extension.to_lowercase();
    if IMAGES.contains(&extension.as_str()) {
        Kind::Image
    } else {
        Kind::Binary
    }
}

struct Scan {
    lines: u64,
    binary: bool,
}

/// Las líneas de un archivo nuevo, como las contaría git al agregarlo.
fn scan(path: &Path, deadline: Instant) -> Result<Scan, Failure> {
    let none = Scan {
        lines: 0,
        binary: false,
    };
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return Ok(none);
    };
    if metadata.is_symlink() {
        // Git guarda a dónde apunta, en una línea.
        return Ok(Scan { lines: 1, ..none });
    }
    if !metadata.is_file() {
        return Ok(none);
    }
    let Ok(mut file) = File::open(path) else {
        return Ok(none);
    };
    let mut buffer = [0; 64 * 1024];
    let (mut lines, mut last, mut first) = (0, b'\n', true);
    loop {
        if Instant::now() >= deadline {
            return Err(Failure::Silent);
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => &buffer[..read],
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Ok(none),
        };
        // El mismo criterio de git para saber si es binario.
        if first && read[..read.len().min(8000)].contains(&0) {
            return Ok(Scan {
                binary: true,
                ..none
            });
        }
        first = false;
        lines += read.iter().filter(|&&byte| byte == b'\n').count() as u64;
        last = read[read.len() - 1];
    }
    Ok(Scan {
        lines: lines + u64::from(last != b'\n'),
        binary: false,
    })
}

/// El texto de un archivo que no es enorme ni binario.
fn read_small(path: &Path) -> Option<String> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > TOO_BIG {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes[..bytes.len().min(8000)].contains(&0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Un solo trozo, desde la primera línea.
fn with_header(rows: Vec<Row>) -> Content {
    if rows.is_empty() {
        return Content::Nothing;
    }
    let mut all = vec![Row::From(1)];
    all.extend(rows);
    Content::Rows(all)
}

/// Las líneas de `git diff` de un archivo, con su número.
fn diff_rows(diff: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    let (mut old, mut new) = (0, 0);
    let (mut left, mut right) = (0, 0);
    for line in diff.split('\n') {
        if left == 0 && right == 0 {
            if let Some(((a, b), (c, d))) = hunk(line) {
                (old, left, new, right) = (a, b, c, d);
                rows.push(Row::From(if d == 0 { a.max(1) } else { c }));
            }
            continue;
        }
        let mut chars = line.chars();
        let sign = chars.next();
        let text = chars.as_str().trim_end_matches('\r').to_owned();
        match sign {
            Some('+') => {
                rows.push(Row::Added(new, text));
                new += 1;
                right -= 1;
            }
            Some('-') => {
                rows.push(Row::Removed(old, text));
                old += 1;
                left -= 1;
            }
            Some('\\') => {}
            _ => {
                rows.push(Row::Same(new, text));
                old += 1;
                new += 1;
                left = left.saturating_sub(1);
                right = right.saturating_sub(1);
            }
        }
    }
    rows
}

/// `@@ -a,b +c,d @@`: desde qué línea y cuántas, antes y después.
fn hunk(line: &str) -> Option<((usize, usize), (usize, usize))> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let range = |text: &str| {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    Some((range(old)?, range(new)?))
}

/// Las dos versiones de cada choque de un archivo, con unas líneas alrededor. Vacío sin marcas.
/// Git pone primero la versión sobre la que está parado. En un merge esa es la de la persona;
/// en un rebase o al reponer cambios guardados es la que llegó. Aquí `Mine` es siempre la suya.
fn sided(rows: Vec<Row>, merging: bool) -> Vec<Row> {
    if merging {
        return rows;
    }
    let mut inside = false;
    rows.into_iter()
        .map(|row| match row {
            Row::Mine => {
                inside = true;
                Row::Theirs
            }
            Row::Theirs => Row::Mine,
            Row::End => {
                inside = false;
                Row::End
            }
            Row::Added(number, text) if inside => Row::Removed(number, text),
            Row::Removed(number, text) if inside => Row::Added(number, text),
            row => row,
        })
        .collect()
}

fn conflict_rows(text: &str) -> Vec<Row> {
    #[derive(PartialEq)]
    enum Part {
        Outside,
        Mine,
        Base,
        Theirs,
    }
    let marker = |line: &str, mark: char| {
        let rest = line.trim_start_matches(mark);
        line.len() - rest.len() == 7 && (rest.is_empty() || rest.starts_with(' '))
    };
    let mut rows = Vec::new();
    let mut part = Part::Outside;
    // La línea que tendría en el archivo ya resuelto con la versión propia.
    let (mut number, mut theirs) = (1, 1);
    for line in text.lines() {
        match part {
            Part::Outside if marker(line, '<') => {
                part = Part::Mine;
                theirs = number;
                rows.push(Row::Mine);
            }
            Part::Outside => {
                rows.push(Row::Same(number, line.to_owned()));
                number += 1;
            }
            Part::Mine if marker(line, '|') => part = Part::Base,
            Part::Mine | Part::Base if marker(line, '=') => {
                part = Part::Theirs;
                rows.push(Row::Theirs);
            }
            Part::Mine => {
                rows.push(Row::Added(number, line.to_owned()));
                number += 1;
            }
            Part::Base => {}
            Part::Theirs if marker(line, '>') => {
                part = Part::Outside;
                rows.push(Row::End);
            }
            Part::Theirs => {
                rows.push(Row::Removed(theirs, line.to_owned()));
                theirs += 1;
            }
        }
    }
    if !rows.contains(&Row::End) {
        return Vec::new();
    }
    around(rows)
}

/// Deja los choques y las líneas cercanas, cada trozo con desde dónde parte.
fn around(rows: Vec<Row>) -> Vec<Row> {
    let near: Vec<_> = (0..rows.len())
        .filter(|&at| !matches!(rows[at], Row::Same(..)))
        .collect();
    let keep = |at: usize| near.iter().any(|&other| other.abs_diff(at) <= CONTEXT);
    let mut kept = Vec::new();
    let mut inside = false;
    for (at, row) in rows.into_iter().enumerate() {
        if !keep(at) {
            inside = false;
            continue;
        }
        if !inside && let Row::Same(number, _) = &row {
            kept.push(Row::From(*number));
        }
        inside = true;
        kept.push(row);
    }
    kept
}

/// La rama que se está uniendo, según el mensaje que git prepara para el commit.
fn merged_branch(message: &str) -> Option<String> {
    let first = message.lines().next()?;
    let (_, rest) = first.split_once('\'')?;
    let (name, _) = rest.split_once('\'')?;
    if first.starts_with("Merge remote-tracking branch") {
        let name = name.trim_start_matches("refs/remotes/");
        return name.split_once('/').map(|(_, branch)| branch.to_owned());
    }
    Some(name.to_owned())
}

#[cfg(test)]
mod tests;
