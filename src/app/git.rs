//! App: git change marks for the files on screen, and Git: Next / Previous Change.
//!
//! Each shown file's committed text (HEAD) is read in the background, again whenever the
//! folder watcher reports changes on disk (a save, a commit, a checkout; at most once a
//! second), and compared with the editor's text as it's typed.

use std::sync::Arc;

use super::*;
use crate::git::Hunk;

/// What's known of a file's committed text.
pub struct GitBase {
    /// None: not tracked (or not in a repository).
    lines: Option<Arc<Vec<String>>>,
    /// `tree.disk_events` when it was read.
    events: u64,
    at: Instant,
    pending: bool,
    /// Bumped each time a new version arrives.
    serial: u64,
    /// The first answer from git has arrived (no marks until then).
    known: bool,
}

impl App {
    /// Called every frame: read committed text for shown files that need it and update
    /// their marks.
    pub(super) fn git_tick(&mut self) {
        if !self.config.editor.git_gutter {
            return;
        }
        for g in 0..self.layout {
            let Some(i) = self.group_shown(g) else { continue };
            if self.buffers[i].is_view() {
                continue;
            }
            let Some(path) = self.buffers[i].path.clone() else { continue };
            let events = self.tree.disk_events;
            let stale = match self.git_base.get(&path) {
                None => true,
                Some(gb) => {
                    !gb.pending
                        && gb.events != events
                        && gb.at.elapsed() >= Duration::from_secs(1)
                }
            };
            if stale {
                self.fetch_git_base(path.clone(), events);
            }
            let b = &self.buffers[i];
            let Some(gb) = self.git_base.get(&path).filter(|g| g.known) else { continue };
            let key = (b.version, gb.serial);
            if self.git_marks.get(&b.id).is_some_and(|m| m.0 == key) {
                continue;
            }
            let hunks = match &gb.lines {
                Some(base) => crate::git::hunks(base, &b.lines),
                None => Vec::new(),
            };
            self.git_marks.insert(b.id, (key, Arc::new(hunks)));
        }
    }

    fn fetch_git_base(&mut self, path: PathBuf, events: u64) {
        let serial = self.git_base.get(&path).map_or(0, |g| g.serial);
        let lines = self.git_base.get(&path).and_then(|g| g.lines.clone());
        let known = self.git_base.get(&path).is_some_and(|g| g.known);
        self.git_base.insert(
            path.clone(),
            GitBase { lines, events, at: Instant::now(), pending: true, serial, known },
        );
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let lines = crate::git::committed_lines(&path);
            let _ = tx.send(AppEvent::GitBase(path, lines));
        });
    }

    pub(super) fn on_git_base(&mut self, path: PathBuf, lines: Option<Vec<String>>) {
        if let Some(gb) = self.git_base.get_mut(&path) {
            gb.pending = false;
            gb.known = true;
            let lines = lines.map(Arc::new);
            if gb.lines != lines {
                gb.lines = lines;
                gb.serial += 1;
            }
        }
    }

    /// The change marks for a buffer (empty when there are none or git is off).
    pub fn git_hunks(&self, id: usize) -> Option<Arc<Vec<Hunk>>> {
        if !self.config.editor.git_gutter {
            return None;
        }
        self.git_marks.get(&id).map(|m| m.1.clone())
    }

    /// Git: Next Change / Previous Change: the cursor to the next (previous) changed run,
    /// wrapping around the file.
    pub(super) fn goto_git_change(&mut self, forward: bool) {
        let Some(b) = self.buf() else { return };
        let hunks = self.git_hunks(b.id).unwrap_or_default();
        if hunks.is_empty() {
            return self.msg("No changes since the last commit");
        }
        let line = b.cursor.line;
        // A run's first line (a deletion marks the line after it).
        let starts: Vec<usize> = hunks.iter().map(|h| h.start.min(b.lines.len() - 1)).collect();
        let target = if forward {
            starts.iter().copied().find(|&s| s > line).unwrap_or(starts[0])
        } else {
            // From inside a run, its own start comes first.
            starts.iter().rev().copied().find(|&s| s < line).unwrap_or(*starts.last().unwrap())
        };
        let n = starts.iter().position(|&s| s == target).unwrap_or(0) + 1;
        let total = starts.len();
        let page = self.page;
        if let Some(b) = self.buf_mut() {
            b.goto(Pos { line: target, col: 0 });
            center(b, page);
        }
        self.msg(format!("Change {n} of {total}"));
    }
}
