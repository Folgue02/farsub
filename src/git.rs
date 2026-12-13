//! Git: a file's committed text (HEAD), and how the text in the editor differs from it,
//! for the change marks in the gutter.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// How lines differ from the committed version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Lines that aren't in the commit.
    Added,
    /// Lines that replaced committed ones.
    Modified,
    /// Committed lines removed here: marked between lines (`start == end`).
    Deleted,
}

/// A run of changed lines `start..end` (0-based, end exclusive). A deletion is empty and
/// sits before line `start`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// The file as committed in HEAD, split into lines. `None` when it isn't in a git
/// repository or isn't tracked (no marks); a file added to the index but not committed
/// yet has an empty base (every line is new).
pub fn committed_lines(path: &Path) -> Option<Vec<String>> {
    let dir = path.parent()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let git = |args: &[&str]| {
        let mut c = Command::new("git");
        c.arg("-C").arg(dir).args(args);
        c.stdin(Stdio::null()).stderr(Stdio::null());
        crate::proc::hidden(&mut c).output().ok()
    };
    let out = git(&["show", &format!("HEAD:./{name}")])?;
    if out.status.success() {
        let (text, _) = crate::encoding::decode(&out.stdout)?;
        return Some(split(&text));
    }
    // Not in HEAD: new but tracked (staged) counts as all added.
    let tracked = git(&["ls-files", "--error-unmatch", "--", &name])?;
    tracked.status.success().then(Vec::new)
}

fn split(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n");
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    // The editor keeps a last, empty line after a final newline; so does this.
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// The changed runs, in order. A long diff gives up after a moment (marks then cover
/// what it found, roughly).
pub fn hunks(base: &[String], lines: &[String]) -> Vec<Hunk> {
    use similar::{Algorithm, DiffOp, capture_diff_slices_deadline};
    let deadline = std::time::Instant::now() + Duration::from_millis(30);
    let ops = capture_diff_slices_deadline(Algorithm::Myers, base, lines, Some(deadline));
    let mut out: Vec<Hunk> = Vec::new();
    for op in ops {
        let h = match op {
            DiffOp::Equal { .. } => continue,
            DiffOp::Insert { new_index, new_len, .. } => Hunk {
                start: new_index,
                end: new_index + new_len,
                kind: Kind::Added,
            },
            DiffOp::Delete { new_index, .. } => Hunk {
                start: new_index,
                end: new_index,
                kind: Kind::Deleted,
            },
            DiffOp::Replace { new_index, new_len, .. } => Hunk {
                start: new_index,
                end: new_index + new_len,
                kind: Kind::Modified,
            },
        };
        // A deletion right before an insertion at the same place is a modification.
        if let Some(last) = out.last_mut()
            && last.kind == Kind::Deleted
            && h.kind == Kind::Added
            && last.start == h.start
        {
            *last = Hunk { kind: Kind::Modified, ..h };
            continue;
        }
        out.push(h);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn added_modified_deleted() {
        let base = v(&["a", "b", "c", "d", ""]);
        // b changed, a line added after c, d removed.
        let now = v(&["a", "B", "c", "new", ""]);
        assert_eq!(
            hunks(&base, &now),
            vec![
                Hunk { start: 1, end: 2, kind: Kind::Modified },
                Hunk { start: 3, end: 4, kind: Kind::Modified },
            ]
        );
        let now = v(&["a", "b", "x", "y", "c", "d", ""]);
        assert_eq!(hunks(&base, &now), vec![Hunk { start: 2, end: 4, kind: Kind::Added }]);
        let now = v(&["a", "d", ""]);
        assert_eq!(hunks(&base, &now), vec![Hunk { start: 1, end: 1, kind: Kind::Deleted }]);
        assert!(hunks(&base, &base).is_empty());
        assert_eq!(hunks(&[], &v(&["x", ""])), vec![Hunk { start: 0, end: 2, kind: Kind::Added }]);
    }
}
