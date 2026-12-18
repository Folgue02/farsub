//! App: PDF tabs. The document itself is read and drawn by the GUI (`gui/pdf_view.rs`);
//! here are opening one, and what keys and commands do in it.

use super::*;
use crate::editor::{PDF_ZOOM_MAX, PDF_ZOOM_MIN, PdfMove, PdfTab};

impl App {
    /// Open a PDF in a tab of its own (or go to the one already showing it).
    pub fn open_pdf(&mut self, path: &Path, focus: bool) -> usize {
        let i = match self.pdf_tab_of(path) {
            Some(i) => i,
            None => {
                let id = self.next_buf_id;
                self.next_buf_id += 1;
                let mut b = Buffer::from_text(id, None, "", HlCache::new(String::new()));
                b.read_only = true;
                b.title = path.file_name().map(|n| n.to_string_lossy().into_owned());
                b.pdf = Some(PdfTab::new(path.to_path_buf()));
                self.push_buffer(b)
            }
        };
        if focus {
            self.set_cur(i);
            self.focus = Focus::Editor;
            if self.config.editor.reveal_opened_file {
                self.tree.reveal(path);
                self.tree_revealed = Some(path.to_path_buf());
            }
        }
        i
    }

    /// The tab showing this PDF, if one does.
    pub(super) fn pdf_tab_of(&self, path: &Path) -> Option<usize> {
        (self.buffers.iter()).position(|b| b.pdf.as_ref().is_some_and(|p| p.path == path))
    }

    /// The current tab's PDF, while the editor has the focus.
    fn focused_pdf(&mut self) -> Option<&mut PdfTab> {
        if self.focus != Focus::Editor {
            return None;
        }
        self.buf_mut()?.pdf.as_mut()
    }

    /// What a command does in a PDF tab: moving and zooming. False when it isn't one of
    /// those (it then runs as in any other tab that isn't text).
    pub(super) fn pdf_command(&mut self, cmd: Command) -> bool {
        use Command::*;
        if matches!(cmd, GotoLine) && self.buf().is_some_and(|b| b.pdf.is_some()) {
            self.focus = Focus::Editor;
            self.open_palette(Mode::Line);
            return true;
        }
        if matches!(cmd, GotoSymbol) && self.buf().is_some_and(|b| b.pdf.is_some()) {
            self.focus = Focus::Editor;
            self.open_palette(Mode::Symbols);
            return true;
        }
        let Some(p) = self.focused_pdf() else {
            return false;
        };
        let mv = match cmd {
            MoveUp | SelectUp | ScrollLineUp => PdfMove::Pixels(-LINE),
            MoveDown | SelectDown | ScrollLineDown => PdfMove::Pixels(LINE),
            MovePageUp | SelectPageUp => PdfMove::Screens(-0.9),
            MovePageDown | SelectPageDown => PdfMove::Screens(0.9),
            MoveLeft | SelectLeft | MoveWordLeft => PdfMove::Page(p.current.saturating_sub(1)),
            MoveRight | SelectRight | MoveWordRight => PdfMove::Page(p.current + 1),
            MoveDocStart | MoveLineStart | SelectToDocStart => PdfMove::Start,
            MoveDocEnd | MoveLineEnd | SelectToDocEnd => PdfMove::End,
            ZoomIn | ZoomOut => {
                let f = if cmd == ZoomIn { 1.25 } else { 1.0 / 1.25 };
                // From the zoom set (several steps before a frame add up), else from the
                // width-fitting one shown.
                let z = p.zoom.unwrap_or(p.shown_zoom);
                p.zoom = Some((z * f).clamp(PDF_ZOOM_MIN, PDF_ZOOM_MAX));
                return true;
            }
            Copy | Cut => {
                p.copy = true;
                return true;
            }
            SelectAll => {
                p.select_all = true;
                return true;
            }
            // Where the last link, outline entry or typed page left from; with none, the
            // jumps between files.
            JumpBack => match p.back.pop() {
                Some((page, frac)) => PdfMove::Place(page, frac),
                None => return false,
            },
            // Back to fitting the pane's width.
            ZoomReset => {
                p.zoom = None;
                return true;
            }
            _ => return false,
        };
        p.moves.push(mv);
        true
    }

    /// Typing in a PDF tab: Space and Shift+Space page down and up.
    pub(super) fn pdf_char(&mut self, c: char) {
        if c == ' '
            && let Some(p) = self.focused_pdf()
        {
            p.moves.push(PdfMove::Screens(0.9));
        }
    }

    /// Go to Page (Goto Line in a PDF tab): page `n`, counted from 1.
    pub(crate) fn pdf_goto_page(&mut self, n: usize) -> bool {
        let Some(p) = self.buf_mut().and_then(|b| b.pdf.as_mut()) else {
            return false;
        };
        p.jump(PdfMove::Page(n.saturating_sub(1)));
        true
    }

    /// Next / previous page (the bar's arrows): not a jump.
    pub(crate) fn pdf_step_page(&mut self, n: usize) {
        if let Some(p) = self.buf_mut().and_then(|b| b.pdf.as_mut()) {
            p.moves.push(PdfMove::Page(n.saturating_sub(1)));
        }
    }

    /// Follow a link to a place in the PDF tab (Jump Back returns).
    pub(crate) fn pdf_follow(&mut self, page: usize, y: Option<f32>) {
        if let Some(p) = self.buf_mut().and_then(|b| b.pdf.as_mut()) {
            p.jumped = None;
            p.jump(PdfMove::Dest(page, y));
        }
    }

    /// Click on the page number at the bottom of a PDF tab: edit it (Enter goes there,
    /// Esc leaves it).
    pub fn pdf_page_focus(&mut self) {
        let Some(n) = self
            .buf()
            .and_then(|b| b.pdf.as_ref())
            .map(|p| p.current + 1)
        else {
            return;
        };
        self.pdf_page_input = LineEdit::new(&n.to_string());
        self.pdf_page_input.command(Command::SelectAll);
        self.focus = Focus::PdfPage;
    }

    pub(super) fn pdf_page_accept(&mut self) {
        self.focus = Focus::Editor;
        if let Ok(n) = self.pdf_page_input.text().trim().parse::<usize>() {
            self.pdf_goto_page(n.max(1));
        }
    }

    /// The page box keeps the focus only while its PDF tab is current.
    pub fn pdf_check_focus(&mut self) {
        if self.focus == Focus::PdfPage
            && (self.modal.is_some() || !self.buf().is_some_and(|b| b.pdf.is_some()))
        {
            self.focus = Focus::Editor;
        }
    }

    /// Go to Symbol in a PDF tab: its outline, else its pages; the entry for what the view
    /// shows is selected.
    pub(super) fn pdf_symbols(&self) -> Option<(Vec<Item>, Option<usize>)> {
        let p = self.buf()?.pdf.as_ref()?;
        let mut items: Vec<Item> = (p.outline.iter())
            .map(|o| Item {
                icon: None,
                label: format!("{}{}", "  ".repeat(o.depth), o.title),
                detail: format!("page {}", o.page + 1),
                action: Action::PdfDest(o.page, o.y),
            })
            .collect();
        if items.is_empty() {
            items = (0..p.pages)
                .map(|i| Item {
                    icon: None,
                    label: format!("Page {}", i + 1),
                    detail: String::new(),
                    action: Action::PdfDest(i, None),
                })
                .collect();
        }
        // The entry just jumped to (the view hasn't moved since), else the last one at or
        // above the line being read.
        let jumped = p.jumped.map(|(i, _)| i).filter(|&i| i < items.len());
        let here = (p.read_page, p.read_y);
        let sel = jumped.or_else(|| {
            (items.iter()).rposition(|it| match it.action {
                Action::PdfDest(pg, y) => (pg, y.unwrap_or(0.0)) <= here,
                _ => false,
            })
        });
        Some((items, sel))
    }

    /// Text copied in a PDF tab: onto the clipboard (and FarSub's own, for pasting).
    pub fn copy_text(&mut self, t: String) {
        self.clip = t.clone();
        self.clip_line = false;
        self.clip_parts = None;
        self.pending_copy = Some(t);
    }

    /// The status bar's text for a PDF tab: "Page 3 of 12" and the zoom.
    pub fn pdf_status(&self) -> Option<String> {
        let p = self.buf()?.pdf.as_ref()?;
        if p.pages == 0 {
            return Some(String::new());
        }
        Some(format!(
            "Page {} of {}    {}%{}",
            p.current + 1,
            p.pages,
            (p.shown_zoom * 100.0).round(),
            if p.zoom.is_none() { " (fit width)" } else { "" }
        ))
    }
}

/// Pixels an arrow key scrolls a PDF.
const LINE: f32 = 48.0;
