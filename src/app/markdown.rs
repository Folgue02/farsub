//! App: Markdown preview tabs.
//!
//! A preview is a view tab (`Buffer::preview`), drawn by the GUI from its file's tab
//! while that's open (so it follows edits as they're typed), else from the file on disk.
//! It lives on its own: closing the file's tab leaves it open, and reopening the file
//! links them again. The session keeps it (the file it shows, its group and place).

use super::*;
use crate::editor::Preview;

impl App {
    /// Markdown: Open Preview turns the file's tab into its preview, in place; run again
    /// in the preview, it turns back into the file, caret and scroll where they were. (A
    /// file with unsaved changes keeps its tab: its preview opens beside it.)
    /// Open Preview to the Side shows the preview in the next group, adding a column if
    /// needed; the file keeps focus. A file's preview is reused, moved where asked.
    pub fn open_markdown_preview(&mut self, side: bool) {
        self.link_markdown_previews();
        let Some(b) = self.buf() else { return };
        let in_preview = b.preview.clone();
        if in_preview.is_some() && !side {
            return self.preview_to_file(self.cur);
        }
        let si = match in_preview {
            Some(p) => match self.buf_index(p.src) {
                Some(si) => si,
                None => {
                    // To the side from a preview whose file's tab is closed: reopen it.
                    let Some(path) = p.path.clone() else { return };
                    if self.open_file(&path, true).is_none() {
                        return;
                    }
                    self.link_markdown_previews();
                    let Some(si) = self.buffers.iter().position(|x| x.path.as_ref() == Some(&path))
                    else {
                        return;
                    };
                    si
                }
            },
            None => self.cur,
        };
        if !is_markdown(&self.buffers[si]) {
            self.msg("Markdown preview is for Markdown files");
            return;
        }
        let src_id = self.buffers[si].id;
        self.completion = None;
        self.hover = None;
        self.focus = Focus::Editor;
        let src_group = self.buffers[si].group;
        let pi = match self
            .buffers
            .iter()
            .position(|x| x.preview.as_ref().is_some_and(|p| p.src == src_id))
        {
            Some(pi) => pi,
            None => {
                let path = self.buffers[si].path.clone();
                self.push_preview(src_id, path, src_group)
            }
        };
        self.markdown_preview_titles();
        if !side {
            let pid = self.buffers[pi].id;
            if self.buffers[si].path.is_some() && !self.buffers[si].modified {
                return self.file_to_preview(si, pid);
            }
            if self.buffers[pi].group != src_group {
                self.set_cur(pi);
                self.move_to_group(src_group);
            }
            if let Some(pi) = self.buf_index(pid) {
                self.set_cur(pi);
            }
            if self.buffers[si].modified {
                self.msg("Unsaved changes: the preview opens beside the file");
            }
            return;
        }
        // The group to the right, else the one to the left when the file is in the last
        // possible column.
        let target = if src_group + 1 < MAX_GROUPS {
            src_group + 1
        } else {
            src_group - 1
        };
        let pid = self.buffers[pi].id;
        if self.buffers[pi].group != target {
            self.set_cur(pi);
            self.move_to_group(target);
        } else if target >= self.layout {
            self.set_layout(target + 1);
        }
        self.group_active[target] = Some(pid);
        if let Some(si) = self.buf_index(src_id) {
            self.set_cur(si);
        }
        self.focus = Focus::Editor;
    }

    /// A new preview tab for a file (buffer `src`, or `NO_SOURCE`) at the end of group `g`;
    /// returns its index.
    pub(super) fn push_preview(&mut self, src: usize, path: Option<PathBuf>, g: usize) -> usize {
        let bid = self.next_buf_id;
        self.next_buf_id += 1;
        let mut p = Buffer::from_text(bid, None, "", HlCache::new(String::new()));
        p.read_only = true;
        p.preview = Some(Preview {
            src,
            path,
            trail: Vec::new(),
            back: None,
        });
        p.group = g;
        self.buffers.push(p);
        self.buffers.len() - 1
    }

    /// Put buffer `from` in buffer `to`'s place (its group, its spot among the tabs, its
    /// pin), close `to`, and show `from`. The closed tab isn't offered by Reopen Closed.
    fn take_place(&mut self, from: usize, to: usize) {
        let (from_id, to_id) = (self.buffers[from].id, self.buffers[to].id);
        let mut b = self.buffers.remove(from);
        let Some(at) = self.buf_index(to_id) else { return };
        b.group = self.buffers[at].group;
        b.pinned = self.buffers[at].pinned;
        self.buffers.insert(at, b);
        let Some(old) = self.buf_index(to_id) else { return };
        let closed = self.closed.len();
        self.cur = old;
        self.close_buffer_at(old);
        self.closed.truncate(closed);
        if let Some(i) = self.buf_index(from_id) {
            self.set_cur(i);
        }
        self.focus = Focus::Editor;
    }

    /// The file's tab becomes preview `pid` (remembering the caret for the way back).
    fn file_to_preview(&mut self, si: usize, pid: usize) {
        let src = &self.buffers[si];
        let back = src.path.clone().map(|path| crate::editor::PreviewBack {
            path,
            cursor: src.cursor,
            anchor: src.anchor,
            scroll: (src.scroll_y, src.scroll_x),
        });
        let Some(pi) = self.buf_index(pid) else { return };
        if let Some(p) = self.buffers[pi].preview.as_mut() {
            p.back = back;
        }
        self.take_place(pi, si);
        self.markdown_preview_titles();
    }

    /// Open Preview in a preview: back to the file it shows. An open tab of the file is
    /// just focused; otherwise the file opens in the preview's place.
    fn preview_to_file(&mut self, pi: usize) {
        let Some(p) = self.buffers[pi].preview.clone() else { return };
        if let Some(si) = self.buf_index(p.src) {
            self.set_cur(si);
            self.focus = Focus::Editor;
            return;
        }
        let Some(path) = p.path.clone() else { return };
        let pid = self.buffers[pi].id;
        let Some(si) = self.open_file(&path, false) else { return };
        let fid = self.buffers[si].id;
        if let Some(back) = p.back.as_ref().filter(|b| b.path == path) {
            let b = &mut self.buffers[si];
            b.cursor = b.clamp(back.cursor);
            b.anchor = back.anchor.map(|a| b.clamp(a));
            b.want_col = b.cursor.col;
            b.scroll_y = back.scroll.0.min(b.lines.len().saturating_sub(1));
            b.scroll_x = back.scroll.1;
        }
        let (Some(si), Some(pi)) = (self.buf_index(fid), self.buf_index(pid)) else {
            return;
        };
        self.take_place(si, pi);
        self.markdown_preview_titles();
    }

    /// Keep each preview pointing at its file: follow the open tab's path (Save As), and
    /// when the tab was closed, pick up the file again once it's reopened.
    pub(super) fn link_markdown_previews(&mut self) {
        for i in 0..self.buffers.len() {
            let Some(p) = self.buffers[i].preview.clone() else {
                continue;
            };
            let linked = match self.buf_index(p.src) {
                Some(si) => Preview { path: self.buffers[si].path.clone(), ..p.clone() },
                None => match p.path.as_ref().and_then(|path| {
                    self.buffers.iter().find(|b| b.preview.is_none() && b.path.as_ref() == Some(path))
                }) {
                    Some(b) => Preview { src: b.id, ..p.clone() },
                    None => continue,
                },
            };
            if linked != p {
                self.buffers[i].preview = Some(linked);
            }
        }
    }

    /// A link to a Markdown file was clicked in preview `pid`: show that file there,
    /// adding the one it came from to the breadcrumbs.
    pub fn markdown_preview_follow(&mut self, pid: usize, path: PathBuf) {
        let Some(i) = self.buf_index(pid) else { return };
        let Some(p) = self.buffers[i].preview.as_mut() else { return };
        if p.path.as_ref() == Some(&path) {
            return;
        }
        if let Some(from) = p.path.take() {
            p.trail.push(from);
        }
        p.path = Some(path);
        p.src = crate::editor::NO_SOURCE;
        self.markdown_preview_titles();
    }

    /// A breadcrumb was clicked: back to the `n`th file of the trail.
    pub fn markdown_preview_back(&mut self, pid: usize, n: usize) {
        let Some(i) = self.buf_index(pid) else { return };
        let Some(p) = self.buffers[i].preview.as_mut() else { return };
        if n >= p.trail.len() {
            return;
        }
        p.path = Some(p.trail[n].clone());
        p.trail.truncate(n);
        p.src = crate::editor::NO_SOURCE;
        self.markdown_preview_titles();
    }

    /// Preview tabs are titled after their file ("Preview README.md").
    pub(super) fn markdown_preview_titles(&mut self) {
        self.link_markdown_previews();
        for i in 0..self.buffers.len() {
            let Some(p) = &self.buffers[i].preview else {
                continue;
            };
            let name = match self.buf_index(p.src) {
                Some(si) => self.buffers[si].name(),
                None => match p.path.as_ref().and_then(|p| p.file_name()) {
                    Some(n) => n.to_string_lossy().into_owned(),
                    None => continue,
                },
            };
            let title = format!("Preview {name}");
            if self.buffers[i].title.as_deref() != Some(&title) {
                self.buffers[i].title = Some(title);
            }
        }
    }
}

/// A Markdown file: by its language, else by its extension (before detection ran).
pub fn is_markdown(b: &Buffer) -> bool {
    match b.lang.as_deref() {
        Some(l) => l == "markdown",
        None => b
            .path
            .as_ref()
            .and_then(|p| p.extension())
            .is_some_and(|e| {
                let e = e.to_string_lossy().to_ascii_lowercase();
                matches!(e.as_str(), "md" | "markdown" | "mdown" | "mkd")
            }),
    }
}
