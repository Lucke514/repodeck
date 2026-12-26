//! Diferencias entre dos textos, línea por línea.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub change: Change,
    /// En el texto nuevo; en una línea quitada, en el anterior.
    pub number: usize,
    pub text: String,
}

/// Todas las líneas de ambos textos, en orden.
pub fn lines(before: &str, after: &str) -> Vec<Line> {
    let old: Vec<_> = before.lines().collect();
    let new: Vec<_> = after.lines().collect();
    let line = |change, index: usize, text: &str| Line {
        change,
        number: index + 1,
        text: text.to_owned(),
    };

    // Lo que no cambió al principio y al final no entra en la comparación, que es cuadrática.
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let left = old.len().min(new.len()) - head;
    let pairs = old.iter().rev().zip(new.iter().rev());
    let tail = pairs.take(left).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);

    // common[i][j]: cuántas líneas comparten a[i..] y b[j..].
    let mut common = vec![vec![0_u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i][j] = if a[i] == b[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }

    let mut out: Vec<_> = (0..head).map(|i| line(Change::Same, i, new[i])).collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push(line(Change::Same, head + j, b[j]));
            i += 1;
            j += 1;
        } else if j == b.len() || (i < a.len() && common[i + 1][j] >= common[i][j + 1]) {
            out.push(line(Change::Removed, head + i, a[i]));
            i += 1;
        } else {
            out.push(line(Change::Added, head + j, b[j]));
            j += 1;
        }
    }
    let from = new.len() - tail;
    out.extend((from..new.len()).map(|i| line(Change::Same, i, new[i])));
    out
}

/// Solo lo que cambió, con hasta `context` líneas alrededor.
pub fn changes(before: &str, after: &str, context: usize) -> Vec<Line> {
    let all = lines(before, after);
    let changed: Vec<_> = (0..all.len())
        .filter(|&index| all[index].change != Change::Same)
        .collect();
    let near = |index: usize| changed.iter().any(|&at| at.abs_diff(index) <= context);
    all.into_iter()
        .enumerate()
        .filter(|(index, _)| near(*index))
        .map(|(_, line)| line)
        .collect()
}

/// Una parte de la unión de dos versiones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Merged(String),
    /// Las dos cambiaron las mismas líneas.
    Conflict {
        mine: String,
        theirs: String,
    },
}

/// Une dos versiones que partieron de `base`.
pub fn merge(base: &str, mine: &str, theirs: &str) -> Vec<Piece> {
    let base: Vec<_> = base.split_inclusive('\n').collect();
    let mine = replaced(&base, mine);
    let theirs = replaced(&base, theirs);
    let mut pieces = Vec::new();
    let mut add = |piece: Piece| match (pieces.last_mut(), piece) {
        (Some(Piece::Merged(text)), Piece::Merged(more)) => text.push_str(&more),
        (_, Piece::Merged(more)) if more.is_empty() => {}
        (_, piece) => pieces.push(piece),
    };
    let (mut at, mut a, mut b) = (0, 0, 0);
    loop {
        let next = |hunks: &[Hunk], index: usize| hunks.get(index).map(|hunk| hunk.from);
        let Some(from) = [next(&mine, a), next(&theirs, b)]
            .into_iter()
            .flatten()
            .min()
        else {
            add(Piece::Merged(base[at..].concat()));
            return pieces;
        };
        add(Piece::Merged(base[at..from].concat()));
        // Junta los cambios de ambos lados que se tocan.
        let (first_a, first_b, mut to) = (a, b, from);
        loop {
            let touches = |hunk: &&Hunk| hunk.from <= to;
            if let Some(hunk) = mine.get(a).filter(touches) {
                to = to.max(hunk.to);
                a += 1;
            } else if let Some(hunk) = theirs.get(b).filter(touches) {
                to = to.max(hunk.to);
                b += 1;
            } else {
                break;
            }
        }
        let side = |hunks: &[Hunk]| {
            let (mut text, mut at) = (String::new(), from);
            for hunk in hunks {
                text.push_str(&base[at..hunk.from].concat());
                text.push_str(&hunk.text);
                at = hunk.to;
            }
            text + &base[at..to].concat()
        };
        let (ours, other) = (side(&mine[first_a..a]), side(&theirs[first_b..b]));
        add(if first_b == b || ours == other {
            Piece::Merged(ours)
        } else if first_a == a {
            Piece::Merged(other)
        } else {
            Piece::Conflict {
                mine: ours,
                theirs: other,
            }
        });
        at = to;
    }
}

/// Qué líneas de `base` cambian, y por cuáles.
struct Hunk {
    from: usize,
    to: usize,
    text: String,
}

fn replaced(base: &[&str], new: &str) -> Vec<Hunk> {
    let after: Vec<_> = new.split_inclusive('\n').collect();
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut at = 0;
    let mut is_open = false;
    // Los finales de línea se comparan aparte: solo importan en la última.
    for line in lines(&base.concat(), new) {
        let index = line.number - 1;
        let same_end = line.change == Change::Same && base[at] == after[index];
        if same_end {
            at += 1;
            is_open = false;
            continue;
        }
        if !is_open {
            hunks.push(Hunk {
                from: at,
                to: at,
                text: String::new(),
            });
            is_open = true;
        }
        let Some(hunk) = hunks.last_mut() else {
            continue;
        };
        if line.change != Change::Added {
            at += 1;
            hunk.to = at;
        }
        if line.change != Change::Removed {
            hunk.text.push_str(after[index]);
        }
    }
    hunks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(lines: &[Line]) -> String {
        let mark = |line: &Line| match line.change {
            Change::Same => ' ',
            Change::Added => '+',
            Change::Removed => '-',
        };
        let text = |line: &Line| format!("{}{}{}", mark(line), line.number, line.text);
        lines.iter().map(text).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn marks_what_was_added_and_removed() {
        assert_eq!(
            shown(&lines("a\nb\nc", "a\nx\nc\nd")),
            " 1a|-2b|+2x| 3c|+4d"
        );
        assert_eq!(shown(&lines("", "a\nb")), "+1a|+2b");
        assert_eq!(shown(&lines("a\na\na", "a\na")), " 1a| 2a|-3a");
        assert_eq!(shown(&lines("a", "a")), " 1a");
    }

    #[test]
    fn keeps_only_the_surroundings_of_each_change() {
        let before = "1\n2\n3\n4\n5\n6\n7";
        let after = before.replace('4', "x");
        assert_eq!(shown(&changes(before, &after, 1)), " 33|-44|+4x| 55");
        assert!(changes(before, before, 3).is_empty());
    }

    #[test]
    fn joins_changes_in_different_places() {
        let base = "1\n2\n3\n4\n5\n";
        let mine = "1\nx\n3\n4\n5\n";
        let theirs = "1\n2\n3\n4\n5\n6";
        assert_eq!(
            merge(base, mine, theirs),
            [Piece::Merged("1\nx\n3\n4\n5\n6".into())]
        );
        assert_eq!(merge(base, base, theirs), [Piece::Merged(theirs.into())]);
        assert_eq!(merge(base, mine, mine), [Piece::Merged(mine.into())]);
        assert_eq!(merge("", "a", ""), [Piece::Merged("a".into())]);
    }

    #[test]
    fn both_versions_are_kept_when_they_touch_the_same_lines() {
        let merged = merge("1\n2\n3\n", "1\nmía\n3\n", "1\nsuya\n3\n4\n");
        assert_eq!(
            merged,
            [
                Piece::Merged("1\n".into()),
                Piece::Conflict {
                    mine: "mía\n".into(),
                    theirs: "suya\n".into()
                },
                Piece::Merged("3\n4\n".into()),
            ]
        );
        // Quitar el final del archivo en un lado y cambiarlo en el otro.
        assert_eq!(merge("1\n2", "1", "1\n3").len(), 1);
    }
}
