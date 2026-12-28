//! El archivo donde Claude Code guarda la conversación, leído a medida que crece.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::core::claude_settings;
use crate::core::transcript::Block;
use crate::core::transcript::claude::Transcript;

/// Lo más que se lee de una vez, para no detener la ventana.
const STEP: u64 = 4 << 20;

#[derive(Debug, Default)]
pub struct Log {
    path: Option<PathBuf>,
    read: u64,
    /// Una línea que todavía no termina.
    rest: Vec<u8>,
    transcript: Transcript,
}

impl Log {
    /// El de una conversación anterior. Vacío, si no está.
    pub fn find(id: &str) -> Self {
        let mut log = Self::default();
        let personal = claude_settings::personal_dir();
        if let Some(path) = personal.and_then(|personal| find_in(&personal, id)) {
            log.follow(&path);
        }
        log
    }

    pub fn follow(&mut self, path: &Path) {
        if self.path.as_deref() != Some(path) {
            *self = Self {
                path: Some(path.to_owned()),
                ..Self::default()
            };
        }
    }

    pub fn is_of(&self, id: &str) -> bool {
        let name = self.path.as_deref().and_then(Path::file_stem);
        name.is_some_and(|name| name == id)
    }

    pub fn blocks(&self) -> &[Block] {
        &self.transcript.blocks
    }

    /// Suma lo nuevo. Si el archivo no se puede leer, queda lo que ya había.
    pub fn read(&mut self) {
        let _ = self.try_read();
    }

    fn try_read(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let size = fs::metadata(path)?.len();
        if size < self.read {
            // Es otro archivo con el mismo nombre.
            let path = path.clone();
            *self = Self::default();
            self.path = Some(path);
            return self.try_read();
        }
        if size == self.read {
            return Ok(());
        }
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(self.read))?;
        let count = file.take(STEP).read_to_end(&mut self.rest)?;
        self.read += count as u64;
        let Some(end) = self.rest.iter().rposition(|byte| *byte == b'\n') else {
            return Ok(());
        };
        let after = self.rest.split_off(end + 1);
        let lines = std::mem::replace(&mut self.rest, after);
        for line in String::from_utf8_lossy(&lines).lines() {
            self.transcript.add(line);
        }
        Ok(())
    }
}

/// Cada carpeta tiene la suya dentro de `projects`; el identificador no se repite.
fn find_in(personal: &Path, id: &str) -> Option<PathBuf> {
    let folders = fs::read_dir(personal.join("projects")).ok()?.flatten();
    let name = format!("{id}.jsonl");
    folders
        .map(|folder| folder.path().join(&name))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn it_follows_the_file_and_waits_for_whole_lines() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("projects/-ws");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("abc.jsonl");
        fs::write(&path, "").unwrap();
        assert_eq!(find_in(dir.path(), "abc"), Some(path.clone()));
        assert_eq!(find_in(dir.path(), "otro"), None);

        let mut log = Log::default();
        log.follow(&path);
        let mut file = File::options().append(true).open(&path).unwrap();
        let line = |text: &str| format!(r#"{{"type":"user","message":{{"content":"{text}"}}}}"#);
        let (one, two) = (line("uno"), line("dos"));
        let (start, end) = two.split_at(20);
        write!(file, "{one}\n{start}").unwrap();
        log.read();
        assert_eq!(log.blocks(), [Block::Prompt("uno".into())]);
        writeln!(file, "{end}").unwrap();
        log.read();
        assert_eq!(log.blocks().len(), 2);

        // Otra conversación parte de cero.
        log.follow(&folder.join("def.jsonl"));
        log.read();
        assert!(log.blocks().is_empty());
    }
}
