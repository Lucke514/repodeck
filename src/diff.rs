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
}
