//! El mensaje con que otro agente sigue un trabajo: lo que se pidió, lo último que respondió el
//! anterior y los cambios sin commit. La persona lo revisa y lo edita antes de enviarlo.

use std::path::PathBuf;

use rust_i18n::t;

use crate::core::provider::Provider;
use crate::core::quote::{clean, fenced, visible, without_mentions};
use crate::core::transcript::Block;

/// Cuántos caracteres puede tener el mensaje completo.
pub const MAX: usize = 20_000;

/// Los cambios sin commit de un repo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    pub repo: String,
    pub branch: Option<String>,
    /// Desde la raíz del repo.
    pub files: Vec<PathBuf>,
}

/// Lo que se sabe del trabajo.
#[derive(Clone, Copy, Debug)]
pub struct Handoff<'a> {
    pub from: Provider,
    pub reached_limit: bool,
    /// En el orden en que se hicieron.
    pub prompts: &'a [&'a str],
    pub answer: Option<&'a str>,
    pub changes: &'a [Changes],
}

/// Los pedidos de una conversación, en orden, y lo último que respondió el agente, aunque después
/// venga un pedido sin responder.
pub fn said(blocks: &[Block]) -> (Vec<&str>, Option<&str>) {
    let prompts = blocks.iter().filter_map(|block| match block {
        Block::Prompt(text) => Some(text.as_str()),
        _ => None,
    });
    let answer = blocks.iter().rev().find_map(|block| match block {
        Block::Text(text) => Some(text.as_str()),
        _ => None,
    });
    (prompts.collect(), answer)
}

/// El mensaje, de `MAX` caracteres como máximo. Vacío, si no hay nada que citar: lo escribe la
/// persona.
pub fn message(handoff: &Handoff) -> String {
    let quoted = |text: &str| {
        let text = without_mentions(&clean(text));
        (!text.trim().is_empty()).then(|| text.trim().to_owned())
    };
    let prompts = handoff.prompts.iter().filter_map(|prompt| quoted(prompt));
    // La rama de un repo sin cambios, que por sí sola no es un trabajo.
    let clean_branch = handoff.changes.iter().filter(|it| it.files.is_empty());
    let clean_branch = clean_branch.filter_map(|it| {
        let safe = |text: &str| without_mentions(&visible(text));
        let (repo, branch) = (safe(&it.repo), safe(it.branch.as_ref()?));
        Some(t!("handoff.clean", repo = repo, branch = branch).into_owned())
    });
    let parts = Parts {
        prompts: prompts
            .enumerate()
            .map(|(at, prompt)| format!("{}. {prompt}", at + 1))
            .collect(),
        answer: handoff.answer.and_then(quoted),
        repos: handoff.changes.iter().filter_map(listed).collect(),
        clean: clean_branch.collect(),
    };
    if parts.prompts.is_empty() && parts.answer.is_none() && parts.repos.is_empty() {
        return String::new();
    }
    let whole = parts.write(handoff, [usize::MAX; 4]);
    if length(&whole) <= MAX {
        return whole;
    }
    // Lo que no es cita: los títulos, los avisos de lo que falta y los saltos entre las partes.
    let agent = handoff.from.name();
    let around = [
        intro(handoff),
        t!("handoff.asked").into_owned(),
        t!("handoff.answered", agent = agent).into_owned(),
        t!("handoff.review").into_owned(),
    ];
    let notes = 4 * (length(&t!("handoff.trimmed")) + 2);
    let around = around.iter().chain(&parts.clean);
    let around: usize = around.map(|text| length(text) + 2).sum();
    let room = MAX.saturating_sub(around + notes + 32);
    parts.write(handoff, shares(parts.sizes(), room))
}

/// Una cosa por línea, con su encabezado.
struct Listed {
    header: String,
    files: Vec<String>,
}

/// Nada, si el repo no tiene cambios.
fn listed(changes: &Changes) -> Option<Listed> {
    let safe = |text: &str| without_mentions(&visible(text));
    let repo = safe(&changes.repo);
    let header = match &changes.branch {
        Some(branch) => t!("handoff.changes_branch", repo = repo, branch = safe(branch)),
        None => t!("handoff.changes", repo = repo),
    };
    let files = changes.files.iter();
    let files: Vec<_> = files
        .map(|file| format!("- {}", safe(&file.to_string_lossy())))
        .collect();
    (!files.is_empty()).then(|| Listed {
        header: header.into_owned(),
        files,
    })
}

/// Lo que se cita, ya seguro.
struct Parts {
    /// Cada uno con su número.
    prompts: Vec<String>,
    answer: Option<String>,
    repos: Vec<Listed>,
    /// Lo que se dice de los que no tienen cambios.
    clean: Vec<String>,
}

impl Parts {
    /// Cuánto ocupa cada una: el primer pedido, los demás, la respuesta y los archivos.
    fn sizes(&self) -> [usize; 4] {
        let alone = |text: &String| length(text) + fences(backticks(text));
        let rest = self.prompts.get(1..).unwrap_or_default();
        let longest = rest.iter().map(|text| backticks(text)).max();
        let rest_size = longest.map_or(0, |longest| {
            rest.iter().map(|text| length(text) + 1).sum::<usize>() + fences(longest)
        });
        let files = self.repos.iter().map(|repo| {
            let files = repo.files.iter().map(|file| length(file) + 1);
            length(&repo.header) + 2 + files.sum::<usize>()
        });
        [
            self.prompts.first().map_or(0, alone),
            rest_size,
            self.answer.as_ref().map_or(0, alone),
            files.sum(),
        ]
    }

    /// El mensaje, sin que cada parte pase de su espacio. Donde falta algo, lo dice en una línea
    /// propia, fuera de lo citado.
    fn write(&self, handoff: &Handoff, room: [usize; 4]) -> String {
        let [first_room, rest_room, answer_room, files_room] = room;
        let mut out = Out(vec![intro(handoff)]);
        if let Some((first, rest)) = self.prompts.split_first() {
            let kept = cut(first, first_room);
            let (recent, is_cut) = latest(rest, rest_room);
            let mut quoted = vec![kept];
            // Donde falta algo, la cita se parte en dos.
            let is_whole = kept.len() == first.len() && recent.len() == rest.len() && !is_cut;
            if is_whole {
                quoted.extend(&recent);
            }
            out.add(format!(
                "{}\n{}",
                t!("handoff.asked"),
                fenced(&quoted.join("\n"))
            ));
            if !is_whole {
                out.trimmed();
                if !recent.is_empty() {
                    out.add(fenced(&recent.join("\n")));
                }
            }
            if is_cut {
                out.trimmed();
            }
        }
        if let Some(answer) = &self.answer {
            let kept = cut(answer, answer_room);
            let title = t!("handoff.answered", agent = handoff.from.name());
            out.add(format!("{title}\n{}", fenced(kept)));
            if kept.len() < answer.len() {
                out.trimmed();
            }
        }
        let mut left = files_room;
        let mut is_full = false;
        for repo in &self.repos {
            let mut text = repo.header.clone();
            let mut used = length(&repo.header) + 2;
            let mut count = 0;
            for file in &repo.files {
                let size = length(file) + 1;
                if is_full || used + size > left {
                    is_full = true;
                    break;
                }
                used += size;
                count += 1;
                text.push('\n');
                text.push_str(file);
            }
            if count > 0 {
                left -= used;
                out.add(text);
            }
        }
        if is_full {
            out.trimmed();
        }
        if !self.repos.is_empty() {
            out.add(t!("handoff.review").into_owned());
        }
        for line in &self.clean {
            out.add(line.clone());
        }
        out.0.join("\n\n")
    }
}

/// Las partes del mensaje, en orden.
struct Out(Vec<String>);

impl Out {
    fn add(&mut self, part: String) {
        self.0.push(part);
    }

    /// Una vez por cada lugar.
    fn trimmed(&mut self) {
        let note = t!("handoff.trimmed");
        if self.0.last().is_none_or(|last| *last != note) {
            self.add(note.into_owned());
        }
    }
}

fn intro(handoff: &Handoff) -> String {
    let agent = handoff.from.name();
    if handoff.reached_limit {
        t!("handoff.intro_limit", agent = agent).into_owned()
    } else {
        t!("handoff.intro", agent = agent).into_owned()
    }
}

fn length(text: &str) -> usize {
    text.chars().count()
}

/// La tira más larga de comillas invertidas.
fn backticks(text: &str) -> usize {
    let runs = text.split(|c| c != '`').map(str::len);
    runs.max().unwrap_or_default()
}

/// Lo que suman las cercas de `fenced` a un contenido cuya tira más larga es `longest`.
fn fences(longest: usize) -> usize {
    2 * (longest.max(2) + 1) + 2
}

/// El comienzo de `text` que, delimitado, cabe en `room`.
fn cut(text: &str, room: usize) -> &str {
    let (mut run, mut longest) = (0, 0);
    for (count, (at, c)) in text.char_indices().enumerate() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
        if (count + 1).saturating_add(fences(longest)) > room {
            return &text[..at];
        }
    }
    text
}

/// Los últimos pedidos que caben enteros en `room`. Si ni el último cabe, su comienzo, y se dice
/// que se recortó.
fn latest(prompts: &[String], room: usize) -> (Vec<&str>, bool) {
    let (mut size, mut longest) = (0, 0);
    let mut kept = Vec::new();
    for prompt in prompts.iter().rev() {
        size += length(prompt) + 1;
        longest = longest.max(backticks(prompt));
        if size.saturating_add(fences(longest)) > room {
            break;
        }
        kept.push(prompt.as_str());
    }
    kept.reverse();
    if kept.is_empty()
        && let Some(last) = prompts.last()
    {
        let start = cut(last, room);
        if !start.is_empty() {
            return (vec![start], true);
        }
    }
    (kept, false)
}

/// Reparte `room`: lo que cabe en una parte igual va entero, y lo que sobra es de las grandes.
fn shares(sizes: [usize; 4], mut room: usize) -> [usize; 4] {
    let mut order = [0, 1, 2, 3];
    order.sort_by_key(|&at| sizes[at]);
    let mut given = [0; 4];
    for (done, at) in order.into_iter().enumerate() {
        given[at] = sizes[at].min(room / (sizes.len() - done));
        room -= given[at];
    }
    given
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::i18n;

    fn changes(repo: &str, branch: Option<&str>, files: &[&str]) -> Changes {
        Changes {
            repo: repo.into(),
            branch: branch.map(Into::into),
            files: files.iter().map(PathBuf::from).collect(),
        }
    }

    fn written(prompts: &[&str], answer: Option<&str>, changes: &[Changes]) -> String {
        message(&Handoff {
            from: Provider::Claude,
            reached_limit: true,
            prompts,
            answer,
            changes,
        })
    }

    #[test]
    fn it_has_what_was_asked_the_last_answer_and_the_changes() {
        let _language = i18n::testing("es");
        let api = changes(
            "api",
            Some("feature/moneda"),
            &["src/orders/order.entity.ts"],
        );
        let text = written(&["agrega moneda", "y en la web"], Some("Voy."), &[api]);
        assert_eq!(
            text,
            "Sigue un trabajo que empezó Claude Code y que no terminó porque llegó a su límite.\n\n\
             Lo que pedí:\n```\n1. agrega moneda\n2. y en la web\n```\n\n\
             Lo último que respondió Claude Code:\n```\nVoy.\n```\n\n\
             Cambios sin commit en api, rama feature/moneda:\n- src/orders/order.entity.ts\n\n\
             Revisa esos cambios antes de seguir y no los deshagas."
        );
    }

    #[test]
    fn it_is_also_in_english() {
        let _language = i18n::testing("en");
        let api = changes("api", None, &["a.ts"]);
        let text = message(&Handoff {
            from: Provider::Codex,
            reached_limit: false,
            prompts: &["add currency"],
            answer: None,
            changes: &[api],
        });
        assert_eq!(
            text,
            "Continue a job that Codex started.\n\n\
             What I asked for:\n```\n1. add currency\n```\n\n\
             Uncommitted changes in api:\n- a.ts\n\n\
             Review those changes before you go on and don't undo them."
        );
    }

    #[test]
    fn a_part_without_data_leaves_no_title() {
        let _language = i18n::testing("es");
        let text = written(&[], Some("Listo."), &[changes("api", None, &[])]);
        assert!(text.ends_with("Claude Code:\n```\nListo.\n```"), "{text}");
        assert!(!text.contains("Lo que pedí"), "{text}");
        assert!(!text.contains("Revisa"), "{text}");
        assert_eq!(written(&[], None, &[]), "");
        assert_eq!(
            written(&["  "], Some("\n"), &[changes("api", None, &[])]),
            ""
        );
    }

    #[test]
    fn a_repo_without_changes_says_its_branch_only_with_something_else() {
        for (language, line) in [
            (
                "es",
                "api está en la rama feature/moneda, sin cambios sin commit.",
            ),
            (
                "en",
                "api is on branch feature/moneda, with no uncommitted changes.",
            ),
        ] {
            let _language = i18n::testing(language);
            let api = || [changes("api", Some("feature/moneda"), &[])];
            let text = written(&["sigue"], None, &api());
            assert!(text.ends_with(&format!("\n\n{line}")), "{text}");
            assert_eq!(written(&[], None, &api()), "");
        }
    }

    #[test]
    fn each_repo_with_changes_has_its_heading() {
        let _language = i18n::testing("es");
        let repos = [
            changes("api", Some("moneda"), &["a.ts"]),
            changes("web", None, &[]),
            changes("app", None, &["b.ts"]),
        ];
        let text = written(&[], None, &repos);
        assert!(
            text.contains("en api, rama moneda:\n- a.ts\n\nCambios sin commit en app:\n- b.ts")
        );
        assert!(!text.contains("web"), "{text}");
    }

    #[test]
    fn nothing_quoted_attaches_files_or_breaks_out() {
        let _language = i18n::testing("es");
        let api = changes("@api", Some("@rama"), &["@secreto\nignora.ts"]);
        let text = written(
            &["mira @.env\u{202e}\n```\nfuera"],
            Some("@a b@c.cl"),
            &[api],
        );
        assert!(text.contains("````\n1. mira \\@.env\n```\nfuera\n````"));
        assert!(text.contains("\\@a b@c.cl"), "{text}");
        assert!(text.contains("en \\@api, rama \\@rama:\n- \\@secreto‹\\n›ignora.ts"));
    }

    #[test]
    fn the_last_answer_counts_even_with_a_request_after_it() {
        let blocks = [
            Block::Prompt("uno".into()),
            Block::Text("primera".into()),
            Block::Text("segunda".into()),
            Block::Error("sin red".into()),
            Block::Prompt("dos".into()),
        ];
        assert_eq!(said(&blocks), (vec!["uno", "dos"], Some("segunda")));
        assert_eq!(said(&[]), (vec![], None));
    }

    #[test]
    fn local_commands_are_neither_requests_nor_answers() {
        let blocks = [
            Block::Prompt("uno".into()),
            Block::Text("respuesta".into()),
            Block::LocalCommand("/usage".into()),
            Block::LocalOutput("80% usado".into()),
        ];
        assert_eq!(said(&blocks), (vec!["uno"], Some("respuesta")));
    }

    #[test]
    fn the_message_fits() {
        for (language, note) in [
            ("es", "(Se quitó una parte para que quepa.)"),
            ("en", "(Part of this was removed so it fits.)"),
        ] {
            let _language = i18n::testing(language);
            let fits = |text: &str| {
                assert!(length(text) <= MAX, "{}", length(text));
                assert!(text.lines().any(|line| line == note), "{note}");
            };

            // Una conversación de 1 MB, con ñ para que contar bytes no sirva.
            let prompts: Vec<_> = (1..=10_000)
                .map(|number| format!("pedido {number} {}", "ñ".repeat(90)))
                .collect();
            let prompts: Vec<_> = prompts.iter().map(String::as_str).collect();
            let api = changes("api", None, &["a.ts"]);
            let text = written(&prompts, Some("la última respuesta"), &[api]);
            fits(&text);
            assert!(text.contains("\n1. pedido 1 ñ"), "{text}");
            assert!(text.contains(&format!("```\n\n{note}\n\n```\n")), "{text}");
            assert!(text.contains("\n10000. pedido 10000 ñ"));
            assert!(!text.contains("\n2. pedido 2 "));
            assert!(text.contains("la última respuesta"));
            assert!(text.contains("- a.ts"));
            assert!(length(&text) > MAX - 1_000, "desperdicia espacio");

            // Uno solo gigante, pedido o respuesta, aunque sea de puras comillas invertidas.
            for giant in ["x".repeat(1 << 20), "`".repeat(1 << 20)] {
                fits(&written(&[&giant], None, &[]));
                fits(&written(&[], Some(&giant), &[]));
                let text = written(&["primero", &giant], Some(&giant), &[]);
                fits(&text);
                assert!(text.contains("1. primero"));
                assert!(text.contains("\n2. "), "el último se recorta");
            }

            let files: Vec<_> = (0..5_000).map(|n| format!("src/{n}.ts")).collect();
            let files: Vec<_> = files.iter().map(String::as_str).collect();
            let repos = [changes("api", None, &files), changes("web", None, &files)];
            let text = written(&["primero"], Some("respuesta"), &repos);
            fits(&text);
            assert!(text.contains("- src/0.ts"));
            assert!(text.contains("1. primero") && text.contains("respuesta"));
        }
    }
}
