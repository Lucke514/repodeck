//! La conversación en curso: lo que Claude lleva escrito y lo que se hace con ello.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui::Context;
use rust_i18n::t;

use super::super::review::Editor;
use super::super::{Cx, Note};
use super::READ_EVERY;
use super::chat::Reply;
use crate::core::diff::{self, Change, Line};
use crate::core::skills::Review;
use crate::services::agent::claude::Dialogue;
use crate::services::draft::{Content, Draft, Goal, Suggestion};
use crate::services::draft_session::{new_id, open_claude};
use crate::services::storage;
use crate::services::terminal::{State, Terminal};

/// La conversación en curso, con su borrador.
pub(super) struct Talk {
    // Se cierra antes que el borrador, para que Claude no escriba en una carpeta que ya no está.
    pub(super) terminal: Terminal,
    pub(super) dialogue: Dialogue,
    pub(super) reply: Reply,
    pub(super) draft: Draft,
    pub(super) prompt: String,
    /// El identificador de la conversación en Claude Code, para retomarla si se corta.
    pub(super) id: String,
    pub(super) content: Content,
    pub(super) read_at: Instant,
    pub(super) turns: usize,
    pub(super) is_working: bool,
    /// Cómo estaba el borrador cuando empezó el turno, y cómo está ahora.
    pub(super) before: BTreeMap<PathBuf, String>,
    pub(super) texts: BTreeMap<PathBuf, String>,
    pub(super) file: usize,
    pub(super) editor: Option<Editor>,
    pub(super) saving: Option<Saving>,
    /// Las sugerencias que se dejan fuera, y las que dan permisos y la persona acepta igual.
    pub(super) left_out: BTreeSet<PathBuf>,
    pub(super) granted: BTreeSet<PathBuf>,
    pub(super) error: Option<String>,
    /// Ya se guardó lo elegido de una sugerencia.
    pub(super) applied: bool,
}

/// Lo que se guarda si la persona confirma: justo lo que está viendo.
pub(super) struct Saving {
    pub(super) what: What,
    pub(super) file: usize,
    pub(super) error: Option<String>,
}

pub(super) enum What {
    Skill(Review),
    File { name: String, text: String },
}

impl Talk {
    pub(super) fn start(
        goal: Goal,
        existing: Option<&str>,
        prompt: &str,
        ctx: &Context,
        cx: &Cx<'_>,
    ) -> Result<Self, String> {
        let data = storage::data_dir().unwrap_or_else(std::env::temp_dir);
        let draft = Draft::new(cx.root, &data, goal, existing)?;
        let id = new_id();
        let mut dialogue = Dialogue::new(ctx);
        let terminal = open_claude(
            &draft,
            &["--session-id", &id],
            Some(prompt),
            ctx,
            cx.tools,
            cx.root,
            &dialogue,
        )?;
        dialogue.opened_with(prompt);
        let texts = draft.texts();
        Ok(Self {
            terminal,
            dialogue,
            reply: Reply::default(),
            content: draft.read(),
            draft,
            prompt: prompt.to_owned(),
            id,
            read_at: Instant::now(),
            turns: 0,
            is_working: false,
            before: texts.clone(),
            texts,
            file: 0,
            editor: None,
            saving: None,
            left_out: BTreeSet::new(),
            granted: BTreeSet::new(),
            error: None,
            applied: false,
        })
    }

    /// Hay algo que se perdería al cerrarla.
    pub(super) fn is_dirty(&self) -> bool {
        self.is_working || !matches!(self.content, Content::Empty)
    }

    /// Lo escrito sirve, y Claude no está en medio de algo.
    pub(super) fn is_ready(&self) -> bool {
        matches!(self.content, Content::Skill(_) | Content::File { .. })
            && self.editor.is_none()
            && !self.is_working
    }

    /// No va a seguir por su cuenta.
    pub(super) fn needs_person(&self) -> bool {
        let has_finished = self.turns > 0 && !self.is_working;
        has_finished
            || !self.terminal.is_running()
            || self.dialogue.ask().is_some()
            || self.dialogue.demand().is_some()
    }

    /// Se pone al día, cada cierto tiempo.
    pub(super) fn poll(&mut self, ctx: &Context) {
        self.terminal.poll();
        self.dialogue.hear(&self.terminal);
        if self.read_at.elapsed() >= READ_EVERY {
            self.read();
        }
        ctx.request_repaint_after(READ_EVERY);
    }

    /// Mira qué escribió Claude.
    pub(super) fn read(&mut self) {
        self.read_at = Instant::now();
        let (turns, is_working) = self.draft.turns();
        if turns != self.turns {
            self.turns = turns;
            self.before.clone_from(&self.texts);
        }
        self.is_working = is_working && self.terminal.is_running();
        self.dialogue.recall(&self.id);
        let state = self.terminal.report().map(|report| report.state);
        let is_blocked = matches!(state, Some(State::Blocked(_)));
        self.dialogue
            .look(&self.terminal, self.is_working && !is_blocked, is_blocked);
        let texts = self.draft.texts();
        if texts != self.texts {
            self.texts = texts;
            // Lo aceptado valía para lo que se veía.
            self.granted.clear();
        }
        self.content = self.draft.read();
    }

    /// Vuelve a abrir Claude donde quedó, con algo más que pedirle si lo hay, o desde el principio
    /// si no alcanzó a recibir el pedido.
    pub(super) fn retry(&mut self, more: Option<&str>, ctx: &Context, cx: &Cx<'_>) {
        self.read();
        let mut dialogue = Dialogue::new(ctx);
        let mut prompt = more;
        let opened = if self.turns > 0 {
            open_claude(
                &self.draft,
                &["--resume", &self.id],
                more,
                ctx,
                cx.tools,
                cx.root,
                &dialogue,
            )
        } else {
            self.id = new_id();
            let options = ["--session-id", &self.id];
            prompt = more.or(Some(&self.prompt));
            open_claude(
                &self.draft,
                &options,
                prompt,
                ctx,
                cx.tools,
                cx.root,
                &dialogue,
            )
        };
        match opened {
            Ok(terminal) => {
                dialogue.recall(&self.id);
                dialogue.opened_with(prompt.unwrap_or_default());
                self.terminal = terminal;
                self.dialogue = dialogue;
            }
            Err(err) => self.error = Some(err),
        }
    }

    /// Deja quieto lo que hay para que la persona lo revise y confirme.
    pub(super) fn review(&mut self) {
        let what = match &self.content {
            Content::Skill(review) => self.draft.freeze(review).map(What::Skill),
            Content::File { name, text } => Ok(What::File {
                name: name.clone(),
                text: text.clone(),
            }),
            _ => return,
        };
        match what {
            Ok(what) => {
                self.saving = Some(Saving {
                    what,
                    file: 0,
                    error: None,
                });
            }
            Err(err) => self.error = Some(err),
        }
    }

    /// El archivo que se puede editar a mano, dentro del borrador.
    pub(super) fn shown_file(&self) -> Option<PathBuf> {
        match &self.content {
            Content::Skill(skill) => {
                let file = skill.files.get(self.file)?;
                file.text.as_ref()?;
                Some(Path::new(&skill.name).join(&file.path))
            }
            Content::File { name, .. } => Some(name.into()),
            _ => None,
        }
    }

    /// Las sugerencias que se van a aplicar.
    pub(super) fn chosen(&self) -> Vec<Suggestion> {
        let Content::Suggestions(found) = &self.content else {
            return Vec::new();
        };
        let is_chosen = |suggestion: &&Suggestion| {
            suggestion.problem.is_none()
                && if suggestion.grants.is_empty() {
                    !self.left_out.contains(&suggestion.path)
                } else {
                    self.granted.contains(&suggestion.path)
                }
        };
        found.iter().filter(is_chosen).cloned().collect()
    }

    pub(super) fn apply(&mut self, cx: &mut Cx<'_>) {
        let mut problems = Vec::new();
        for suggestion in self.chosen() {
            let path = suggestion.path.display();
            match self.draft.accept(&suggestion) {
                Ok(true) => {}
                Ok(false) => problems.push(t!("studio.same_lines", file = path).into_owned()),
                Err(err) => problems.push(err),
            }
        }
        self.error = None;
        if problems.is_empty() {
            *cx.note = Some(Note::saved(t!("panel.applies_later")));
            self.applied = true;
        } else {
            self.error = Some(problems.join(" "));
            self.read();
        }
    }
}

/// Qué líneas de `text` no estaban al empezar el turno. Ninguna si el archivo es nuevo.
pub(super) fn new_lines(
    before: &BTreeMap<PathBuf, String>,
    path: &Path,
    text: &str,
) -> BTreeSet<usize> {
    let Some(before) = before.get(path) else {
        return BTreeSet::new();
    };
    diff::lines(before, text)
        .iter()
        .filter(|line: &&Line| line.change == Change::Added)
        .map(|line| line.number)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_in_the_turn_is_marked() {
        let before = BTreeMap::from([(PathBuf::from("a"), "uno\ndos\n".to_owned())]);
        let marked = |path: &str, text: &str| new_lines(&before, Path::new(path), text);
        assert_eq!(marked("a", "uno\nnuevo\ndos\n"), BTreeSet::from([2]));
        assert!(marked("a", "uno\n").is_empty());
        assert!(marked("b", "todo es nuevo\n").is_empty());
    }
}
