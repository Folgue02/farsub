//! App: the Problems list (a bottom panel tab): every error, warning and note the
//! language servers reported, by file.

use super::*;

/// A row of the Problems list.
#[derive(Clone, Debug, PartialEq)]
pub enum ProblemRow {
    /// A file, with how many problems it has.
    File { path: PathBuf, count: usize },
    /// One problem: where it starts, its severity (1 error … 3 note) and its message.
    Problem {
        path: PathBuf,
        at: Pos,
        severity: u8,
        message: String,
    },
}

/// The Problems tab's selection and scroll (rows from the top).
#[derive(Default)]
pub struct ProblemsView {
    pub sel: usize,
    pub scroll: usize,
    /// The selection the list was last scrolled to (a new one is scrolled into view).
    pub followed: Option<usize>,
}

impl App {
    /// The Problems list: files by name (the current file first), each followed by its
    /// problems by position. Hints (severity 4, like "unused") are left out.
    pub fn problem_rows(&self) -> Vec<ProblemRow> {
        let current = self.buf().and_then(|b| b.path.clone());
        let mut files: Vec<(&PathBuf, Vec<&Diag>)> = self
            .diagnostics
            .iter()
            .map(|(p, ds)| (p, ds.iter().filter(|d| d.severity <= 3).collect::<Vec<_>>()))
            .filter(|(_, ds)| !ds.is_empty())
            .collect();
        files.sort_by_key(|(p, _)| (Some(*p) != current.as_ref(), self.rel(p)));
        let mut rows = vec![];
        for (path, mut ds) in files {
            ds.sort_by_key(|d| (d.start, d.severity));
            rows.push(ProblemRow::File {
                path: path.clone(),
                count: ds.len(),
            });
            rows.extend(ds.into_iter().map(|d| ProblemRow::Problem {
                path: path.clone(),
                at: d.start,
                severity: d.severity,
                message: d.message.clone(),
            }));
        }
        rows
    }

    /// (errors, warnings) across every file.
    pub fn problem_counts(&self) -> (usize, usize) {
        let all = self.diagnostics.values().flatten();
        all.fold((0, 0), |(e, w), d| match d.severity {
            1 => (e + 1, w),
            2 => (e, w + 1),
            _ => (e, w),
        })
    }

    /// Row `i` as text: a file's path, or "path:line:col: message" for a problem.
    pub fn problem_text(&self, i: usize) -> Option<String> {
        Some(match self.problem_rows().into_iter().nth(i)? {
            ProblemRow::File { path, .. } => self.rel(&path),
            ProblemRow::Problem { path, at, message, .. } => {
                format!("{}:{}:{}: {message}", self.rel(&path), at.line + 1, at.col + 1)
            }
        })
    }

    pub fn problems_shown(&self) -> bool {
        self.panel.visible && self.panel.tab == PanelTab::Problems
    }

    /// View: Show Problems (Cmd+Shift+M): show and focus the list; again while it has
    /// focus hides the panel.
    pub fn toggle_problems(&mut self) {
        if self.problems_shown() && self.focus == Focus::Problems {
            self.panel.visible = false;
            self.focus = Focus::Editor;
        } else {
            self.panel.visible = true;
            self.panel.tab = PanelTab::Problems;
            self.focus = Focus::Problems;
            self.completion = None;
            self.hover = None;
        }
    }

    /// Open row `i`'s file, at the problem for a problem row. The list keeps its
    /// selection; `focus_editor` moves the keys to the file (Enter, a click).
    pub fn open_problem(&mut self, i: usize, focus_editor: bool) {
        let Some(row) = self.problem_rows().into_iter().nth(i) else {
            return;
        };
        self.problems.sel = i;
        match row {
            ProblemRow::File { path, .. } => {
                self.open_file(&path, true);
            }
            ProblemRow::Problem { path, at, message, .. } => {
                self.open_at(&path, Some(at.line + 1), Some(at.col + 1));
                self.msg(message.lines().next().unwrap_or("").to_string());
            }
        }
        self.focus = if focus_editor { Focus::Editor } else { Focus::Problems };
    }

    /// Keys in the Problems list: Up/Down (Page Up/Down, Home/End) select, Enter opens
    /// the problem in its file, Esc hides the panel.
    pub(super) fn problems_key(&mut self, k: Key) -> bool {
        let n = self.problem_rows().len();
        let v = &mut self.problems;
        let last = n.saturating_sub(1);
        match k.code {
            KeyCode::Up => v.sel = v.sel.saturating_sub(1),
            KeyCode::Down => v.sel = (v.sel + 1).min(last),
            KeyCode::PageUp => v.sel = v.sel.saturating_sub(10),
            KeyCode::PageDown => v.sel = (v.sel + 10).min(last),
            KeyCode::Home => v.sel = 0,
            KeyCode::End => v.sel = last,
            KeyCode::Enter => {
                let i = v.sel;
                self.open_problem(i, true);
            }
            KeyCode::Esc => {
                self.panel.visible = false;
                self.focus = Focus::Editor;
            }
            _ => return false,
        }
        true
    }
}
