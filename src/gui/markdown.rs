//! GUI: a Markdown preview tab, rendered with egui_commonmark from its file's current
//! text (re-read only when the file's version changes). Top-level tables are drawn here
//! instead: egui_commonmark's have no gap between columns and no header styling.
//!
//! Links to other Markdown files open in the preview itself; a bar of breadcrumbs above
//! the text shows the files followed to get there (click one to go back).

use std::sync::Arc;

use super::*;

impl Gui {
    pub(super) fn draw_markdown_preview(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        r: Rect,
        c: &Palette,
        g: usize,
        cur: usize,
    ) {
        p.rect_filled(r, 0.0, c.bg);
        let resp = ui.interact(r, Id::unique(("md-preview", g)), Sense::click());
        if resp.clicked() || resp.secondary_clicked() {
            self.app.focus_group(g);
        }
        let pid = self.app.buffers[cur].id;
        let Some(pv) = self.app.buffers[cur].preview.clone() else {
            return;
        };
        let doc = match self.app.buf_index_of(pv.src) {
            // The file's tab: its current text, unsaved edits included.
            Some(si) => {
                let src = &self.app.buffers[si];
                match self.md_text.get(&src.id) {
                    Some((v, d)) if *v == src.version => d.clone(),
                    _ => {
                        let d = Arc::new(Doc::parse(&src.lines.join("\n")));
                        self.md_text.insert(src.id, (src.version, d.clone()));
                        d
                    }
                }
            }
            // Its tab is closed: the file on disk, read again when it changes.
            None => {
                let Some(path) = pv.path.as_ref() else { return };
                let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
                match self.md_disk.get(path) {
                    Some((t, d)) if *t == mtime => d.clone(),
                    _ => {
                        let d = Arc::new(match std::fs::read(path) {
                            Ok(bytes) => Doc::parse(&String::from_utf8_lossy(&bytes)),
                            Err(e) => Doc::parse(&format!(
                                "*Can't read {}: {e}*",
                                path.display()
                            )),
                        });
                        self.md_disk.insert(path.clone(), (mtime, d.clone()));
                        d
                    }
                }
            }
        };
        // Relative image paths are read from the file's folder.
        let base = match pv.path.as_ref().and_then(|p| p.parent()) {
            Some(d) => format!("file://{}/", d.display()),
            None => "file://".to_string(),
        };

        // Breadcrumbs: the files whose links led here.
        let r = if pv.trail.is_empty() {
            r
        } else {
            let bar = Rect::from_min_size(r.min, Vec2::new(r.width(), 30.0));
            p.rect_filled(bar, 0.0, mix(c.bg, c.fg, 0.04));
            p.hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, c.border));
            let mut back = None;
            let mut bu = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(bar.shrink2(Vec2::new(14.0, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            bu.set_clip_rect(bar);
            bu.visuals_mut().hyperlink_color = c.info;
            let font = egui::FontId::proportional(self.app.font_size);
            for (n, path) in pv.trail.iter().enumerate() {
                let name = self.app.rel(path);
                let l = bu.link(egui::RichText::new(name).font(font.clone()).color(c.info));
                if l.on_hover_text(path.display().to_string()).clicked() {
                    back = Some(n);
                }
                bu.label(egui::RichText::new("›").font(font.clone()).color(c.dim));
            }
            if let Some(path) = &pv.path {
                bu.label(egui::RichText::new(self.app.rel(path)).font(font).color(c.fg));
            }
            if let Some(n) = back {
                self.app.markdown_preview_back(pid, n);
            }
            Rect::from_min_max(Pos2::new(r.left(), bar.bottom() + 1.0), r.max)
        };

        // A readable column: centered, at most ~860px wide.
        let pad = ((r.width() - 860.0) / 2.0).max(24.0);
        let inner = Rect::from_min_max(
            Pos2::new(r.left() + pad, r.top()),
            Pos2::new(r.right() - pad + 12.0, r.bottom()),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(r);
        let size = self.app.font_size;
        {
            let st = child.style_mut();
            use egui::{FontId, TextStyle};
            st.text_styles
                .insert(TextStyle::Body, FontId::proportional(size + 2.0));
            st.text_styles
                .insert(TextStyle::Button, FontId::proportional(size + 2.0));
            st.text_styles
                .insert(TextStyle::Monospace, FontId::monospace(size));
            st.text_styles
                .insert(TextStyle::Heading, FontId::proportional(size * 2.0));
            st.text_styles
                .insert(TextStyle::Small, FontId::proportional(size));
            st.spacing.item_spacing.y = 6.0;
            let v = &mut st.visuals;
            // Text takes its color from the widget strokes (an override would also take
            // over links' color).
            v.override_text_color = None;
            v.widgets.noninteractive.fg_stroke.color = c.fg;
            v.widgets.inactive.fg_stroke.color = c.fg;
            // Bold text is also brighter (and only brighter when the interface font has no
            // bold face: egui has no bold of its own).
            let dark = (c.bg.r() as u32 + c.bg.g() as u32 + c.bg.b() as u32) < 384;
            v.widgets.active.fg_stroke.color = if dark { Color32::WHITE } else { Color32::BLACK };
            v.hyperlink_color = c.info;
            v.code_bg_color = mix(c.bg, c.fg, 0.08);
            v.extreme_bg_color = mix(c.bg, c.fg, 0.05);
            v.faint_bg_color = mix(c.bg, c.fg, 0.04);
            v.widgets.noninteractive.bg_stroke.color = c.border;
            v.selection.bg_fill = c.sel;
        }
        let width = inner.width() - 12.0;
        // Links clicked while drawing this preview (not another one in the frame).
        let first_cmd = ui.ctx().output(|o| o.commands.len());
        egui::ScrollArea::vertical()
            // Each file keeps its own scroll position (back via the breadcrumbs).
            .id_salt(("md-preview-scroll", pid, pv.path.clone()))
            .auto_shrink(false)
            .show(&mut child, |ui| {
                ui.add_space(16.0);
                ui.set_max_width(width);
                for (i, part) in doc.parts.iter().enumerate() {
                    ui.push_id(i, |ui| match part {
                        Part::Text(text, anchor) => {
                            // A link to this section was followed: scroll it to the top.
                            if anchor.is_some() && self.md_anchor.get(&pid) == anchor.as_ref() {
                                self.md_anchor.remove(&pid);
                                let at = Rect::from_min_size(ui.cursor().min, Vec2::splat(1.0));
                                ui.scroll_to_rect_animation(at, Some(egui::Align::TOP), egui::style::ScrollAnimation::none());
                            }
                            egui_commonmark::CommonMarkViewer::new()
                                .default_implicit_uri_scheme(&base)
                                .max_image_width(Some(width.max(1.0) as usize))
                                .show(ui, &mut self.md_cache, text);
                        }
                        Part::Table(t) => {
                            ui.add_space(4.0);
                            draw_table(ui, t, c);
                            ui.add_space(12.0);
                        }
                    });
                }
                ui.add_space(40.0);
            });
        // An anchor this file doesn't have: forget it.
        if self.md_anchor.contains_key(&pid) && !doc.parts.iter().any(|p| matches!(p, Part::Text(_, Some(a)) if Some(a) == self.md_anchor.get(&pid))) {
            self.md_anchor.remove(&pid);
        }
        self.preview_links(ui.ctx(), first_cmd, pid, pv.path.as_deref());
    }

    /// Links clicked in the preview: a Markdown file opens in the preview (with
    /// breadcrumbs), another text file in an editor tab (decided 2026-12-14; it used to
    /// open in its app), anything else local (an image, a PDF, a folder) in its app (the
    /// link made absolute), a missing one says so; web links go to the browser untouched.
    fn preview_links(&mut self, ctx: &egui::Context, from: usize, pid: usize, file: Option<&Path>) {
        let dir = file.and_then(Path::parent).map(Path::to_path_buf);
        let mut follow = None;
        let mut edit = None;
        let mut missing = None;
        let mut anchor = None;
        ctx.output_mut(|o| {
            let mut i = from;
            while i < o.commands.len() {
                // A link to a heading in this file: scroll there.
                if let egui::OutputCommand::OpenUrl(u) = &o.commands[i]
                    && let Some(a) = u.url.strip_prefix('#')
                {
                    anchor = Some(a.to_lowercase());
                    o.commands.remove(i);
                    continue;
                }
                if let egui::OutputCommand::OpenUrl(u) = &mut o.commands[i]
                    && let Some(path) = local_link(&u.url, dir.as_deref())
                {
                    if let Some((_, a)) = u.url.split_once('#')
                        && is_markdown_path(&path)
                    {
                        anchor = Some(a.to_lowercase());
                    }
                    if !path.exists() {
                        missing = Some(path);
                    } else if is_markdown_path(&path) {
                        follow = Some(path);
                    } else if path.is_file()
                        && (crate::encoding::file_looks_text(&path) || crate::pdf::is_pdf(&path))
                    {
                        edit = Some(path);
                    } else if let Ok(abs) = url::Url::from_file_path(&path) {
                        u.url = abs.to_string();
                        i += 1;
                        continue;
                    }
                    o.commands.remove(i);
                    continue;
                }
                i += 1;
            }
        });
        if let Some(path) = follow {
            self.app.markdown_preview_follow(pid, path);
        }
        if let Some(path) = edit {
            self.app.open_file(&path, true);
        }
        if let Some(a) = anchor.filter(|_| missing.is_none()) {
            self.md_anchor.insert(pid, a);
        }
        if let Some(path) = missing {
            self.app.msg(format!("No such file: {}", path.display()));
        }
    }
}

/// The file a link points to, when it's a local one: a `file://` URL, or a path relative to
/// the previewed file's folder (an anchor or query after it is dropped).
fn local_link(url: &str, dir: Option<&Path>) -> Option<PathBuf> {
    if url.starts_with("file://") {
        let u = url::Url::parse(url).ok()?;
        return u.to_file_path().ok();
    }
    // Any other scheme (https:, mailto:…) isn't ours.
    let scheme = url.split_once(':').map(|(s, _)| s);
    if scheme.is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) && s.len() > 1) {
        return None;
    }
    if url.starts_with('#') || url.is_empty() {
        return None;
    }
    let path = url.split(['#', '?']).next()?;
    if path.starts_with('/') {
        return Some(PathBuf::from(path));
    }
    let base = url::Url::from_directory_path(dir?).ok()?;
    base.join(path).ok()?.to_file_path().ok()
}

fn is_markdown_path(p: &Path) -> bool {
    p.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_ascii_lowercase();
        matches!(e.as_str(), "md" | "markdown" | "mdown" | "mkd")
    })
}

/// A Markdown file split into runs of ordinary Markdown and the top-level tables
/// between them.
pub(super) struct Doc {
    parts: Vec<Part>,
}

enum Part {
    /// Markdown text; a section that starts with a heading has that heading's anchor
    /// (`#getting-started`).
    Text(String, Option<String>),
    Table(Table),
}

struct Table {
    align: Vec<pulldown_cmark::Alignment>,
    head: Vec<Cell>,
    rows: Vec<Vec<Cell>>,
}

type Cell = Vec<Span>;

#[derive(Default, Clone)]
struct Span {
    text: String,
    code: bool,
    strong: bool,
    em: bool,
    strike: bool,
    link: Option<String>,
}

impl Doc {
    /// Splits `text` with the same options egui_commonmark parses it with.
    fn parse(text: &str) -> Doc {
        use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
        let opts = Options::ENABLE_TABLES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_DEFINITION_LIST;
        let parser = Parser::new_ext(text, opts);
        // Each text run is shown on its own, so reference-style links get the whole
        // file's definitions appended.
        let mut defs = String::new();
        for (label, d) in parser.reference_definitions().iter() {
            defs.push_str(&format!("[{label}]: <{}>", d.dest));
            if let Some(t) = &d.title {
                defs.push_str(&format!(" \"{}\"", t.replace('"', "\\\"")));
            }
            defs.push('\n');
        }
        let mut parts = Vec::new();
        let mut from = 0;
        let mut depth = 0usize;
        let mut table: Option<Table> = None;
        let mut row: Vec<Cell> = Vec::new();
        let mut cell: Cell = Vec::new();
        let mut style = Span::default();
        // Top-level headings start sections, so links to them (#anchor) can scroll there.
        let mut heading: Option<String> = None;
        let mut anchor: Option<String> = None;
        let mut slugs: HashMap<String, usize> = HashMap::new();
        let push_text = |parts: &mut Vec<Part>, s: &str, anchor: &mut Option<String>| {
            if !s.trim().is_empty() {
                let mut s = s.to_string();
                if !defs.is_empty() {
                    s.push_str("\n\n");
                    s.push_str(&defs);
                }
                parts.push(Part::Text(s, anchor.take()));
            }
        };
        for (ev, range) in parser.into_offset_iter() {
            if let Some(t) = table.as_mut() {
                let mut add = |s: &str, style: &Span| {
                    let mut sp = style.clone();
                    sp.text = s.to_string();
                    cell.push(sp);
                };
                match ev {
                    Event::End(TagEnd::Table) => {
                        parts.push(Part::Table(table.take().unwrap()));
                        from = range.end;
                        depth -= 1;
                    }
                    Event::End(TagEnd::TableCell) => row.push(std::mem::take(&mut cell)),
                    Event::End(TagEnd::TableHead) => t.head = std::mem::take(&mut row),
                    Event::End(TagEnd::TableRow) => t.rows.push(std::mem::take(&mut row)),
                    Event::Start(Tag::Strong) => style.strong = true,
                    Event::End(TagEnd::Strong) => style.strong = false,
                    Event::Start(Tag::Emphasis) => style.em = true,
                    Event::End(TagEnd::Emphasis) => style.em = false,
                    Event::Start(Tag::Strikethrough) => style.strike = true,
                    Event::End(TagEnd::Strikethrough) => style.strike = false,
                    Event::Start(Tag::Link { dest_url, .. }) => {
                        style.link = Some(dest_url.to_string())
                    }
                    Event::End(TagEnd::Link) => style.link = None,
                    Event::Code(s) => {
                        let mut st = style.clone();
                        st.code = true;
                        add(&s, &st);
                    }
                    Event::Text(s) | Event::InlineHtml(s) | Event::Html(s) => add(&s, &style),
                    Event::SoftBreak | Event::HardBreak => add(" ", &style),
                    Event::FootnoteReference(s) => add(&format!("[{s}]"), &style),
                    _ => {}
                }
                continue;
            }
            if let Some(h) = heading.as_mut() {
                match &ev {
                    Event::Text(s) | Event::Code(s) => h.push_str(s),
                    Event::End(TagEnd::Heading(_)) => {
                        // GitHub's anchors: lowercase, punctuation dropped, spaces to
                        // dashes, repeats numbered (-1, -2…).
                        let base: String = h
                            .to_lowercase()
                            .chars()
                            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
                            .map(|c| if c == ' ' { '-' } else { c })
                            .collect();
                        let n = slugs.entry(base.clone()).or_insert(0);
                        anchor = Some(if *n == 0 { base } else { format!("{base}-{n}") });
                        *n += 1;
                        heading = None;
                    }
                    _ => {}
                }
            }
            match ev {
                Event::Start(Tag::Heading { .. }) if depth == 0 => {
                    push_text(&mut parts, &text[from..range.start], &mut anchor);
                    from = range.start;
                    heading = Some(String::new());
                    depth += 1;
                }
                Event::Start(Tag::Table(align)) if depth == 0 => {
                    push_text(&mut parts, &text[from..range.start], &mut anchor);
                    table = Some(Table { align, head: Vec::new(), rows: Vec::new() });
                    style = Span::default();
                    depth += 1;
                }
                Event::Start(_) => depth += 1,
                Event::End(_) => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        push_text(&mut parts, &text[from..], &mut anchor);
        Doc { parts }
    }
}

/// A table in a bordered frame: a bold header row on a tinted band with a rule under
/// it, striped rows, and room between columns. Wider than the column, it scrolls sideways.
fn draw_table(ui: &mut egui::Ui, t: &Table, c: &Palette) {
    use pulldown_cmark::Alignment;
    let id = ui.scope_id().with("md-table");
    let frame = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, c.border))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 8));
    let mut rule = None;
    let band = ui.painter().add(egui::Shape::Noop);
    let stripe = mix(c.bg, c.fg, 0.04);
    let out = frame.show(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
            egui::Grid::new(id)
                .spacing([28.0, 8.0])
                // Every other body row, starting with the second.
                .with_row_color(move |row, _| (row >= 2 && row % 2 == 0).then_some(stripe))
                .show(ui, |ui| {
                    let cells = |ui: &mut egui::Ui, row: &[Cell], head: bool| -> f32 {
                        let mut bottom = f32::MIN;
                        for (i, cell) in row.iter().enumerate() {
                            let r = ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                // Aligned by padding: the grid gives each cell its
                                // column's width from the last frame.
                                let free = ui.available_width() - cell_width(ui, cell, head);
                                let pad = match t.align.get(i) {
                                    Some(Alignment::Right) => free,
                                    Some(Alignment::Center) => free / 2.0,
                                    _ => 0.0,
                                };
                                ui.add_space(pad.max(0.0));
                                for sp in cell {
                                    draw_span(ui, sp, head);
                                }
                            });
                            bottom = bottom.max(r.response.rect.bottom());
                        }
                        ui.end_row();
                        bottom
                    };
                    let b = cells(ui, &t.head, true);
                    rule = Some(b + 4.0);
                    for row in &t.rows {
                        cells(ui, row, false);
                    }
                });
        });
    });
    if let Some(y) = rule {
        let r = out.response.rect;
        let head = Rect::from_min_max(r.min, Pos2::new(r.right(), y));
        let corners = egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
        ui.painter().set(band, egui::Shape::rect_filled(head, corners, mix(c.bg, c.fg, 0.07)));
        ui.painter().hline(r.left()..=r.right(), y, egui::Stroke::new(1.0, c.border));
    }
}

fn span_text(ui: &egui::Ui, sp: &Span, head: bool) -> egui::RichText {
    let mut t = egui::RichText::new(&sp.text);
    if sp.code {
        t = t.code();
    }
    if sp.strong || head {
        t = t.strong();
        let bold = egui::FontFamily::Name(super::BOLD_FAMILY.into());
        if !sp.code && ui.ctx().fonts(|f| f.definitions().families.contains_key(&bold)) {
            t = t.family(bold);
        }
    }
    if sp.em {
        t = t.italics();
    }
    if sp.strike {
        t = t.strikethrough();
    }
    t
}

fn cell_width(ui: &egui::Ui, cell: &Cell, head: bool) -> f32 {
    cell.iter()
        .map(|sp| {
            egui::WidgetText::from(span_text(ui, sp, head))
                .into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body)
                .size()
                .x
        })
        .sum()
}

fn draw_span(ui: &mut egui::Ui, sp: &Span, head: bool) {
    let t = span_text(ui, sp, head);
    match &sp.link {
        // Relative links are resolved where clicks are handled (`preview_links`).
        Some(url) => {
            ui.hyperlink_to(t, url);
        }
        None => {
            ui.label(t);
        }
    }
}
