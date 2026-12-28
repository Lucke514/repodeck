//! Cómo se le pide a Git lo que hay que revisar de unos commits, y cómo se lee. Lo usan la subida
//! y la revisión de lo que hizo un agente.

/// `git log` con lo que entiende [`parse`]. Las revisiones van al final.
pub const LOG: [&str; 11] = [
    "-c",
    "log.showRoot=true",
    "log",
    "-z",
    "-M",
    "--name-only",
    "--diff-merges=off",
    "--no-ext-diff",
    "--no-show-signature",
    "--encoding=UTF-8",
    "--format=%x00%H%x00%P%x00%ct%x00%B",
];

/// Un commit ya hecho, con lo que miran las reglas.
#[derive(Debug, PartialEq, Eq)]
pub struct Logged<'a> {
    pub hash: &'a str,
    /// El primero. `None` en el primer commit del repo.
    pub parent: Option<&'a str>,
    pub merge: bool,
    /// Cuándo se hizo, en segundos desde 1970.
    pub time: u64,
    pub message: String,
    pub files: usize,
}

/// Lee lo que escribe [`LOG`].
pub fn parse(log: &[u8]) -> Vec<Logged<'_>> {
    let mut fields = log.split(|&byte| byte == 0).skip(1);
    let mut commits = Vec::new();
    while let Some(hash) = fields.next() {
        let text = |field| str::from_utf8(field).ok();
        let (Some(hash), Some(parents), Some(time), Some(message)) = (
            text(hash),
            fields.next().and_then(text),
            fields.next().and_then(text),
            fields.next(),
        ) else {
            break;
        };
        // Los archivos, hasta el campo vacío con que empieza el siguiente.
        let files = fields.by_ref().take_while(|name| !name.is_empty()).count();
        commits.push(Logged {
            hash,
            parent: parents.split(' ').find(|parent| !parent.is_empty()),
            merge: parents.contains(' '),
            time: time.parse().unwrap_or(0),
            message: String::from_utf8_lossy(message).into_owned(),
            files,
        });
    }
    commits
}

/// Las referencias de donde sale cuál es la rama principal.
pub const MAIN_REFS: [&str; 7] = [
    "for-each-ref",
    "--format=%(refname) %(symref)",
    "refs/remotes/*/HEAD",
    "refs/remotes/*/main",
    "refs/remotes/*/master",
    "refs/heads/main",
    "refs/heads/master",
];

/// La rama principal según [`MAIN_REFS`]: la que diga el remoto y, si no se sabe, `main` o
/// `master`.
pub fn main_branch(refs: &str, remote: &str) -> Option<String> {
    let heads: Vec<_> = refs
        .lines()
        .filter_map(|line| {
            let (name, target) = line.split_once(' ')?;
            let prefix = name.strip_suffix("HEAD")?;
            Some((prefix, target.strip_prefix(prefix)?))
        })
        .collect();
    let of = |remote: &str| {
        let prefix = format!("refs/remotes/{remote}/");
        heads.iter().find(|(own, _)| *own == prefix)
    };
    if let Some((_, branch)) = of(remote)
        .or_else(|| of("origin"))
        .or_else(|| heads.first())
    {
        return Some((*branch).to_owned());
    }
    let exists = |branch: &&str| {
        let end = format!("/{branch}");
        refs.lines().any(|line| line.trim_end().ends_with(&end))
    };
    ["main", "master"]
        .into_iter()
        .find(exists)
        .map(str::to_owned)
}
