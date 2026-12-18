//! GUI: a PDF tab. The pages are laid out one under another on a dark backdrop; a
//! background thread (`pdf.rs`) renders the ones in view at the current zoom, and each
//! is drawn from its texture (an older one, stretched, until the new one arrives).
//!
//! Text is selected by dragging across it (double-click: a word), from the characters
//! the thread reads off each page; a bar at the bottom has the page number (click it to
//! type one), previous / next page and the zoom. Links are followed on click (Jump
//! Back returns).

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::editor::{PDF_ZOOM_MAX, PDF_ZOOM_MIN, PdfMove};
use crate::pdf::{LinkTarget, Load, MAX_SIDE, PdfChar, PdfDoc, PdfLink};

/// Space around and between pages.
const GAP: f32 = 14.0;
/// Screen pixels per PDF point at 100% (a point is 1/72 inch, a pixel about 1/96).
const PX_PER_PT: f32 = 96.0 / 72.0;
/// The bar at the bottom: its height and its distance from the pane's bottom.
const BAR_H: f32 = 30.0;
const BAR_BOTTOM: f32 = 14.0;

/// What a click on the bar does (run after drawing it).
type BarAction = Box<dyn FnOnce(&mut App)>;

/// A place between two characters: page, and the index of the character after it.
type Spot = (usize, usize);

/// An open PDF's document and page textures (kept by the GUI, by buffer id).
pub(super) struct PdfView {
    doc: PdfDoc,
    /// Page → (pixels per point it was rendered at, texture). A negative scale marks
    /// one left from before the file changed (drawn until the new one comes).
    tex: HashMap<usize, (f32, egui::TextureHandle)>,
    checked: Instant,
    /// The selection: where it started, where it ends now.
    sel: Option<(Spot, Spot)>,
    /// Copy ran: copy the selection once every page it covers has its text.
    copy_pending: bool,
    /// The pages on screen last frame, and where.
    shown: Vec<(usize, Rect)>,
}

/// Where the pages are on screen this frame.
struct Layout {
    sizes: Vec<(f32, f32)>,
    /// Screen pixels per point.
    k: f32,
    /// Each page's top within the document (the gap above it included), and the end.
    tops: Vec<f32>,
    off: f32,
    x0: f32,
    widest: f32,
    top: f32,
}

impl Layout {
    fn page_rect(&self, i: usize) -> Rect {
        let (w, h) = (self.sizes[i].0 * self.k, self.sizes[i].1 * self.k);
        let x = self.x0 + (self.widest * self.k - w) / 2.0;
        Rect::from_min_size(
            Pos2::new(x, self.top + self.tops[i] + GAP - self.off),
            Vec2::new(w, h),
        )
    }

    /// The page under (or nearest to, vertically) a screen point, and the point in that
    /// page's points.
    fn to_page(&self, pos: Pos2, pages: std::ops::RangeInclusive<usize>) -> Option<(usize, Pos2)> {
        let i = pages.min_by(|&a, &b| {
            let d = |i: usize| {
                let r = self.page_rect(i);
                (pos.y - pos.y.clamp(r.top(), r.bottom())).abs()
            };
            d(a).total_cmp(&d(b))
        })?;
        let r = self.page_rect(i);
        Some((i, ((pos - r.min) / self.k).to_pos2()))
    }
}

impl Gui {
    /// Forget the documents of PDF tabs that were closed (their threads end).
    pub(super) fn prune_pdfs(&mut self) {
        self.app.pdf_check_focus();
        if self.pdfs.is_empty() {
            return;
        }
        let open: std::collections::HashSet<usize> = (self.app.buffers.iter())
            .filter(|b| b.pdf.is_some())
            .map(|b| b.id)
            .collect();
        self.pdfs.retain(|id, _| open.contains(id));
    }

    pub(super) fn draw_pdf(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        r: Rect,
        c: &Palette,
        g: usize,
        cur: usize,
    ) {
        let backdrop = mix(c.bg, Color32::BLACK, 0.35);
        p.rect_filled(r, 0.0, backdrop);
        let bid = self.app.buffers[cur].id;
        let Some(path) = self.app.buffers[cur].pdf.as_ref().map(|t| t.path.clone()) else {
            return;
        };
        let ctx = ui.ctx().clone();
        let view = self.pdfs.entry(bid).or_insert_with(|| PdfView {
            doc: open_doc(&path, &ctx),
            tex: HashMap::new(),
            checked: Instant::now(),
            sel: None,
            copy_pending: false,
            shown: Vec::new(),
        });
        // The file changed on disk: read it again (the old pages show until the new come).
        if view.checked.elapsed() > Duration::from_secs(1) {
            view.checked = Instant::now();
            if crate::fileops::DiskStamp::of(&path) != view.doc.stamp {
                view.doc = open_doc(&path, &ctx);
                view.sel = None;
                for t in view.tex.values_mut() {
                    t.0 = -1.0;
                }
            }
        }
        for pg in view.doc.poll() {
            let img = egui::ColorImage::from_rgba_premultiplied(pg.size, &pg.rgba);
            let t = ctx.load_texture(
                format!("pdf-{bid}-{}", pg.page),
                img,
                egui::TextureOptions::LINEAR,
            );
            view.tex.insert(pg.page, (pg.scale, t));
        }

        let track = Rect::from_min_max(Pos2::new(r.right() - SCROLLBAR_W, r.top()), r.max);
        let area = Rect::from_min_max(r.min, Pos2::new(track.left(), r.bottom()));
        let resp = ui.interact(area, Id::unique(("pdf-view", g)), Sense::click_and_drag());
        if resp.clicked() || resp.secondary_clicked() || resp.drag_started() {
            self.app.focus_group(g);
        }
        let info = match &view.doc.load {
            Load::Ready(i) => i.clone(),
            Load::Loading => return,
            Load::Failed(e) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default();
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    format!("Can't show {name}: {e}"),
                    FontId::proportional(self.app.font_size),
                    c.dim,
                );
                return;
            }
        };
        let sizes = info.sizes.clone();
        let n = sizes.len();
        let Some(t) = self.app.buffers[cur].pdf.as_mut() else {
            return;
        };
        t.pages = n;
        if !Arc::ptr_eq(&t.outline, &info.outline) {
            t.outline = info.outline.clone();
        }

        // The zoom: as set, or what fits the widest page in the pane.
        let widest = sizes.iter().map(|s| s.0).fold(1.0, f32::max);
        let view_w = area.width();
        let zoom = t.zoom.unwrap_or_else(|| {
            ((view_w - 2.0 * GAP) / (widest * PX_PER_PT)).clamp(PDF_ZOOM_MIN, PDF_ZOOM_MAX)
        });
        // Ctrl+wheel (or a pinch) zooms while the pointer is over the pages.
        let over = ui.rect_contains_pointer(r) && !pointer_on_popup(ui);
        let pinch = if over {
            ctx.input(|i| i.zoom_delta())
        } else {
            1.0
        };
        let zoom = if (pinch - 1.0).abs() > 1e-4 {
            let z = (zoom * pinch).clamp(PDF_ZOOM_MIN, PDF_ZOOM_MAX);
            t.zoom = Some(z);
            z
        } else {
            zoom
        };
        t.shown_zoom = zoom;
        let k = zoom * PX_PER_PT;
        // Each page's top, with the gap above it; then the bottom of the last gap.
        let mut tops = Vec::with_capacity(n + 1);
        let mut y = 0.0;
        for s in &sizes {
            tops.push(y);
            y += s.1 * k + GAP;
        }
        let total = y + GAP;
        tops.push(y);
        let max_off = (total - r.height()).max(0.0);
        let block = |i: usize| tops[i + 1] - tops[i];
        let page_at = |off: f32| tops[..n].partition_point(|&t| t <= off).saturating_sub(1);

        // Where the view is, moved by keys, commands and the wheel.
        let mut off = tops[t.page.min(n - 1)] + t.frac * block(t.page.min(n - 1));
        for m in t.moves.drain(..) {
            off = match m {
                PdfMove::Pixels(d) => off + d,
                PdfMove::Screens(s) => off + s * r.height(),
                PdfMove::Page(i) => tops[i.min(n - 1)],
                // An outline entry: its line a little below the top of the view.
                PdfMove::Dest(i, y) => {
                    let at = tops[i.min(n - 1)] + (GAP + y.unwrap_or(0.0) * k - 24.0).max(0.0);
                    // Go to Symbol chose an entry: where the view is for it.
                    if let Some(j) = t.jumped.as_mut()
                        && j.1.is_nan()
                    {
                        j.1 = at.clamp(0.0, max_off);
                    }
                    at
                }
                PdfMove::Place(i, frac) => {
                    let i = i.min(n - 1);
                    tops[i] + frac * block(i)
                }
                PdfMove::Start => 0.0,
                PdfMove::End => max_off,
            };
        }
        let content_w = widest * k + 2.0 * GAP;
        let max_x = (content_w - view_w).max(0.0);
        if over && (pinch - 1.0).abs() <= 1e-4 {
            let (d, shift) = ctx.input(|i| (i.smooth_scroll_delta, i.modifiers.shift));
            if shift && d.x == 0.0 {
                t.x -= d.y;
            } else {
                off -= d.y;
                t.x -= d.x;
            }
        }
        // Dragging a selection past the top or bottom scrolls.
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            if pos.y < r.top() + 8.0 {
                off -= (r.top() + 8.0 - pos.y).min(60.0) * 0.5;
            } else if pos.y > r.bottom() - 8.0 {
                off += (pos.y - r.bottom() + 8.0).min(60.0) * 0.5;
            }
            ctx.request_repaint();
        }

        // Scrollbar: drag the thumb, or click the track to jump there.
        let thumb_h = (track.height() * r.height() / total).clamp(24.0, track.height());
        let span = (track.height() - thumb_h).max(1.0);
        let sresp = ui.interact(
            track,
            Id::unique(("pdf-vscroll", g)),
            Sense::click_and_drag(),
        );
        if max_off > 0.0
            && let Some(pt) = sresp.interact_pointer_pos()
        {
            let at = track.top() + span * off.clamp(0.0, max_off) / max_off;
            if sresp.drag_started()
                || (sresp.is_pointer_button_down_on() && self.pdf_grab.is_none())
            {
                let on_thumb = pt.y >= at && pt.y <= at + thumb_h;
                self.pdf_grab = Some(if on_thumb { pt.y - at } else { thumb_h / 2.0 });
            }
            let grab = self.pdf_grab.unwrap_or(thumb_h / 2.0);
            off = ((pt.y - grab - track.top()) / span).clamp(0.0, 1.0) * max_off;
        }
        if !sresp.is_pointer_button_down_on() {
            self.pdf_grab = None;
        }

        let off = off.clamp(0.0, max_off);
        // Scrolled away from the outline entry jumped to: it's no longer "the current one".
        if t.jumped
            .is_some_and(|(_, at)| at.is_nan() || (at - off).abs() > 1.0)
        {
            t.jumped = None;
        }
        t.x = t.x.clamp(0.0, max_x);
        t.page = page_at(off);
        t.frac = (off - tops[t.page]) / block(t.page);
        t.top_y = (off - tops[t.page] - GAP) / k;
        // The page most of the view shows: the one a third of the way down.
        t.current = page_at(off + r.height() / 3.0).min(n - 1);
        // The line being read: a third of the way down the view.
        let read = off + r.height() / 3.0;
        t.read_page = page_at(read).min(n - 1);
        t.read_y = (read - tops[t.read_page] - GAP) / k;
        let (current, select_all, copy) = (t.current, t.select_all, t.copy);
        t.select_all = false;
        t.copy = false;
        let x0 = if max_x > 0.0 {
            r.left() + GAP - t.x
        } else {
            r.left() + (view_w - widest * k) / 2.0
        };
        let first = page_at(off);
        let mut last = first;
        while last + 1 < n && tops[last + 1] < off + r.height() {
            last += 1;
        }
        let lay = Layout {
            sizes: sizes.clone(),
            k,
            tops: tops.clone(),
            off,
            x0,
            widest,
            top: r.top(),
        };

        // The pages in view, drawn from their textures; the rest are asked for.
        let ppp = ctx.pixels_per_point();
        let clip = p.with_clip_rect(area);
        let mut want = Vec::new();
        let center = off + r.height() / 2.0;
        let mut order: Vec<usize> = (first..=last).collect();
        order.sort_by(|&a, &b| {
            let d = |i: usize| (tops[i] + block(i) / 2.0 - center).abs();
            d(a).total_cmp(&d(b))
        });
        // One page ahead and behind, after those in view.
        order.extend((last + 1 < n).then_some(last + 1));
        order.extend(first.checked_sub(1));
        for &i in &order {
            let scale = raster_scale(sizes[i], k * ppp);
            let have = view.tex.get(&i).map(|(s, _)| *s);
            if have != Some(scale) {
                want.push((i, scale));
            }
            if i < first || i > last {
                continue;
            }
            // Their text, for selecting.
            view.doc.want_text(i);
            let pr = lay.page_rect(i);
            clip.rect_filled(
                pr.translate(Vec2::new(0.0, 2.0)).expand(1.0),
                2.0,
                Color32::from_black_alpha(70),
            );
            match view.tex.get(&i) {
                Some((_, tex)) => {
                    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                    clip.image(tex.id(), pr, uv, Color32::WHITE);
                }
                None => {
                    clip.rect_filled(pr, 0.0, Color32::WHITE);
                }
            }
        }
        view.doc.want(want);
        view.shown = (first..=last).map(|i| (i, lay.page_rect(i))).collect();
        // Textures of pages well out of view go.
        let keep = first.saturating_sub(2)..=last + 2;
        view.tex.retain(|i, _| keep.contains(i));

        // ---- selecting text
        let spot = |view: &PdfView, pos: Pos2| -> Option<Spot> {
            let (i, pt) = lay.to_page(pos, first..=last)?;
            let chars = view.doc.text.get(&i)?;
            Some((i, boundary_at(chars, pt)))
        };
        let multi = if resp.triple_clicked() {
            3
        } else if resp.double_clicked() {
            2
        } else {
            0
        };
        if multi > 0
            && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
            && let Some((i, pt)) = lay.to_page(pos, first..=last)
            && let Some(chars) = view.doc.text.get(&i)
        {
            let span = if multi == 3 {
                line_at(chars, pt)
            } else {
                word_at(chars, pt)
            };
            view.sel = span.map(|(a, b)| ((i, a), (i, b)));
        } else if resp.clicked()
            && let Some(l) = resp
                .interact_pointer_pos()
                .and_then(|p| link_at(view, &lay, p, first..=last))
        {
            // A link: a place in the document, or a web page.
            match l.target {
                LinkTarget::Page(page, y) => self.app.pdf_follow(page, y),
                LinkTarget::Uri(u) => match web_link(&u) {
                    Some(u) => ctx.open_url(egui::OpenUrl::new_tab(u)),
                    None => self
                        .app
                        .msg(format!("Not opened (only web and mail links are): {u}")),
                },
            }
            ctx.request_repaint();
        } else if resp.drag_started() {
            let from = ctx.input(|i| i.pointer.press_origin());
            view.sel = from.and_then(|p| spot(view, p)).map(|s| (s, s));
        } else if resp.clicked() {
            view.sel = None;
        }
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
            && let Some(s) = spot(view, pos)
            && let Some(sel) = view.sel.as_mut()
        {
            sel.1 = s;
        }
        if select_all {
            view.sel = Some(((0, 0), (n - 1, usize::MAX)));
        }
        if copy && view.sel.is_some() {
            view.copy_pending = true;
        }
        // The mouse's back button: Jump Back.
        if resp.hovered() && ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) {
            self.app.run(crate::commands::Command::JumpBack);
            ctx.request_repaint();
        }
        // A hand and where it goes over a link; the I-beam over text.
        let hover_link = (resp.hovered() && !resp.dragged())
            .then(|| resp.hover_pos())
            .flatten()
            .and_then(|pos| link_at(view, &lay, pos, first..=last));
        if let Some(l) = hover_link {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            let tip = match &l.target {
                LinkTarget::Page(p, _) => format!("Go to page {}", p + 1),
                LinkTarget::Uri(u) => u.clone(),
            };
            resp.clone().on_hover_text_at_pointer(tip);
        } else if resp.hovered()
            && let Some(pos) = resp.hover_pos()
            && let Some((i, pt)) = lay.to_page(pos, first..=last)
            && let Some(chars) = view.doc.text.get(&i)
            && chars.iter().any(|ch| contains(&ch.rect, pt))
        {
            ctx.set_cursor_icon(egui::CursorIcon::Text);
        }
        // The selection, over the pages in view.
        if let Some((a, b)) = view.sel.map(|(a, b)| if a <= b { (a, b) } else { (b, a) }) {
            let col = {
                let [r0, g0, b0, _] = c.accent.to_array();
                Color32::from_rgba_unmultiplied(r0, g0, b0, 80)
            };
            for i in first.max(a.0)..=last.min(b.0) {
                let Some(chars) = view.doc.text.get(&i) else {
                    continue;
                };
                let from = if i == a.0 { a.1.min(chars.len()) } else { 0 };
                let to = if i == b.0 {
                    b.1.min(chars.len())
                } else {
                    chars.len()
                };
                let pr = lay.page_rect(i);
                for run in runs(&chars[from..to.max(from)]) {
                    let rr = Rect::from_min_max(
                        pr.min + Vec2::new(run[0], run[1]) * k,
                        pr.min + Vec2::new(run[2], run[3]) * k,
                    );
                    clip.rect_filled(rr, 1.0, col);
                }
            }
        }
        // Copy: once every page it covers has its text.
        if view.copy_pending {
            match view.sel.map(|(a, b)| if a <= b { (a, b) } else { (b, a) }) {
                None => view.copy_pending = false,
                Some((a, b)) => {
                    let pages = a.0..=b.0.min(n - 1);
                    for i in pages.clone() {
                        view.doc.want_text(i);
                    }
                    if pages.clone().all(|i| view.doc.text.contains_key(&i)) {
                        let mut parts = Vec::new();
                        for i in pages {
                            let chars = &view.doc.text[&i];
                            let from = if i == a.0 { a.1.min(chars.len()) } else { 0 };
                            let to = if i == b.0 {
                                b.1.min(chars.len())
                            } else {
                                chars.len()
                            };
                            parts.push(crate::pdf::chars_text(&chars[from..to.max(from)]));
                        }
                        view.copy_pending = false;
                        let text = parts.join("\n\n").trim().to_string();
                        if !text.is_empty() {
                            self.app.copy_text(text);
                        }
                    }
                }
            }
        }

        if max_off > 0.0 {
            let wide = sresp.hovered() || sresp.dragged();
            if wide {
                ctx.set_cursor_icon(egui::CursorIcon::Default);
            }
            let tw = if wide { 8.0 } else { 5.0 };
            let ty = track.top() + span * off / max_off;
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(track.right() - tw - 2.0, ty),
                    Vec2::new(tw, thumb_h),
                ),
                tw / 2.0,
                mix(backdrop, c.fg, if wide { 0.45 } else { 0.3 }),
            );
        }
        self.draw_pdf_bar(ui, p, area, c, g, current, n);
    }

    /// The bar at the bottom of a PDF tab: ‹ [page] / pages ›  − zoom + Fit.
    #[allow(clippy::too_many_arguments)]
    fn draw_pdf_bar(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        area: Rect,
        c: &Palette,
        g: usize,
        current: usize,
        pages: usize,
    ) {
        use crate::commands::Command;
        let font = FontId::proportional(13.0);
        let editing = self.app.focus == Focus::PdfPage && g == self.app.group;
        let total = format!("/ {pages}");
        let zoom = self
            .app
            .buf()
            .and_then(|b| b.pdf.as_ref())
            .map(|t| t.shown_zoom)
            .unwrap_or(1.0);
        let zoom_text = format!("{}%", (zoom * 100.0).round());
        let width = |s: &str| {
            p.ctx()
                .fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), c.fg).size().x)
        };
        let input_w = width(&pages.to_string()).max(18.0) + 14.0;
        let btn = 24.0;
        let parts = [
            btn,
            input_w,
            width(&total) + 8.0,
            btn,
            14.0,
            btn,
            width("800%") + 8.0,
            btn,
            width("Fit") + 16.0,
        ];
        let w: f32 = parts.iter().sum::<f32>() + 12.0;
        if w > area.width() - 16.0 {
            return;
        }
        let bar = Rect::from_center_size(
            Pos2::new(area.center().x, area.bottom() - BAR_BOTTOM - BAR_H / 2.0),
            Vec2::new(w, BAR_H),
        );
        p.rect_filled(
            bar.translate(Vec2::new(0.0, 2.0)),
            6.0,
            Color32::from_black_alpha(60),
        );
        p.rect(
            bar,
            6.0,
            c.chrome,
            Stroke::new(1.0, c.border),
            egui::StrokeKind::Inside,
        );
        // The bar takes the clicks (the pages under it aren't selected).
        ui.interact(bar, Id::unique(("pdf-bar", g)), Sense::click_and_drag());
        let mut x = bar.left() + 6.0;
        let mut slot = |w: f32| {
            let s = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(w, BAR_H));
            x += w;
            s
        };
        let y = bar.center().y;
        let mut act: Option<BarAction> = None;
        let button = |ui: &egui::Ui, s: Rect, label: &str, tip: &str, key: &str| -> bool {
            let hit = s.shrink2(Vec2::new(1.0, 4.0));
            let resp = ui
                .interact(hit, Id::unique(("pdf-bar-btn", g, key)), Sense::click())
                .on_hover_text(tip);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            if resp.hovered() {
                p.rect_filled(hit, 4.0, mix(c.chrome, c.fg, 0.1));
            }
            p.text(s.center(), Align2::CENTER_CENTER, label, font.clone(), c.fg);
            resp.clicked()
        };
        let prev = slot(btn);
        if button(ui, prev, "‹", "Previous page", "prev") {
            act = Some(Box::new(move |a: &mut App| {
                a.pdf_step_page(current);
            }));
        }
        // The page number: click to type one.
        let field = slot(input_w).shrink2(Vec2::new(2.0, 5.0));
        p.rect(
            field,
            3.0,
            if editing {
                c.bg
            } else {
                mix(c.chrome, c.bg, 0.5)
            },
            Stroke::new(1.0, if editing { c.accent } else { c.border }),
            egui::StrokeKind::Inside,
        );
        if editing {
            let e = &self.app.pdf_page_input;
            draw_line_edit(p, field, field.left() + 5.0, e, font.clone(), c, true, "");
        } else {
            p.text(
                field.center(),
                Align2::CENTER_CENTER,
                (current + 1).to_string(),
                font.clone(),
                c.fg,
            );
        }
        let fresp = ui
            .interact(field, Id::unique(("pdf-bar-page", g)), Sense::click())
            .on_hover_text("Go to page");
        fresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Page number"));
        if fresp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if fresp.clicked() && !editing {
            act = Some(Box::new(move |a: &mut App| {
                a.focus_group(g);
                a.pdf_page_focus();
            }));
        }
        let tr = slot(width(&total) + 8.0);
        p.text(
            tr.center(),
            Align2::CENTER_CENTER,
            &total,
            font.clone(),
            c.dim,
        );
        let next = slot(btn);
        if button(ui, next, "›", "Next page", "next") {
            act = Some(Box::new(move |a: &mut App| {
                a.pdf_step_page(current + 2);
            }));
        }
        let sep = slot(14.0);
        p.vline(
            sep.center().x,
            (y - 8.0)..=(y + 8.0),
            Stroke::new(1.0, c.border),
        );
        let zoom_cmd = |cmd: Command| -> BarAction {
            Box::new(move |a: &mut App| {
                a.focus_group(g);
                a.run(cmd);
            })
        };
        let out = slot(btn);
        if button(ui, out, "−", "Zoom out", "out") {
            act = Some(zoom_cmd(Command::ZoomOut));
        }
        let zr = slot(width("800%") + 8.0);
        p.text(
            zr.center(),
            Align2::CENTER_CENTER,
            &zoom_text,
            font.clone(),
            c.dim,
        );
        let zin = slot(btn);
        if button(ui, zin, "+", "Zoom in", "in") {
            act = Some(zoom_cmd(Command::ZoomIn));
        }
        let fit = slot(width("Fit") + 16.0);
        if button(ui, fit, "Fit", "Fit the width (View: Reset Zoom)", "fit") {
            act = Some(zoom_cmd(Command::ZoomReset));
        }
        if let Some(f) = act {
            f(&mut self.app);
        }
    }
}

/// Start reading a PDF; the window redraws whenever a page arrives.
fn open_doc(path: &Path, ctx: &egui::Context) -> PdfDoc {
    let ctx = ctx.clone();
    PdfDoc::open(path, move || ctx.request_repaint())
}

/// The pixels per point to render a page at for `want` (screen pixels per point): rounded
/// up to a step of about 10% (zooming doesn't re-render every frame), and no bigger than
/// `MAX_SIDE` pixels on a side.
/// The link under a screen point, on the pages in view.
fn link_at(
    view: &PdfView,
    lay: &Layout,
    pos: Pos2,
    pages: std::ops::RangeInclusive<usize>,
) -> Option<PdfLink> {
    let (i, pt) = lay.to_page(pos, pages)?;
    let links = view.doc.links.get(&i)?;
    links.iter().rev().find(|l| contains(&l.rect, pt)).cloned()
}

/// A link a PDF may open: web pages and mail only (not files or programs).
fn web_link(u: &str) -> Option<String> {
    let lower = u.to_ascii_lowercase();
    let ok = ["http://", "https://", "mailto:"]
        .iter()
        .any(|s| lower.starts_with(s));
    if ok {
        Some(u.to_string())
    } else if lower.starts_with("www.") {
        Some(format!("https://{u}"))
    } else {
        None
    }
}

fn raster_scale((w, h): (f32, f32), want: f32) -> f32 {
    let step = 1.1f32;
    let s = step.powf((want.max(0.01).ln() / step.ln()).ceil());
    s.min(MAX_SIDE / w.max(h).max(1.0))
}

fn contains(r: &[f32; 4], p: Pos2) -> bool {
    p.x >= r[0] && p.x <= r[2] && p.y >= r[1] && p.y <= r[3]
}

/// The place between characters nearest a point on the page (in points): on the
/// character under it, or the nearest on its line, or else the nearest at all; before
/// that character or after it, by which half the point is in.
fn boundary_at(chars: &[PdfChar], pt: Pos2) -> usize {
    if chars.is_empty() {
        return 0;
    }
    let dist = |r: &[f32; 4]| {
        let dx = (r[0] - pt.x).max(0.0).max(pt.x - r[2]);
        let dy = (r[1] - pt.y).max(0.0).max(pt.y - r[3]);
        (dy, dx)
    };
    let i = (0..chars.len())
        .min_by(|&a, &b| {
            let (da, db) = (dist(&chars[a].rect), dist(&chars[b].rect));
            // The line first (vertical distance), then along it.
            da.0.total_cmp(&db.0).then(da.1.total_cmp(&db.1))
        })
        .unwrap_or(0);
    let r = &chars[i].rect;
    let after = if pt.y > r[3] {
        true
    } else if pt.y < r[1] {
        false
    } else {
        pt.x > (r[0] + r[2]) / 2.0
    };
    i + after as usize
}

/// The word (letters, digits, `_`) under a point: (first, past its last) character.
fn word_at(chars: &[PdfChar], pt: Pos2) -> Option<(usize, usize)> {
    let i = chars.iter().position(|c| contains(&c.rect, pt))?;
    let wordy = |c: &PdfChar| c.text.chars().all(|ch| ch.is_alphanumeric() || ch == '_');
    if !wordy(&chars[i]) {
        return Some((i, i + 1));
    }
    let same_line =
        |a: &PdfChar, b: &PdfChar| (a.rect[1] - b.rect[1]).abs() < (a.rect[3] - a.rect[1]) * 0.5;
    let mut a = i;
    while a > 0 && wordy(&chars[a - 1]) && same_line(&chars[a - 1], &chars[i]) {
        a -= 1;
    }
    let mut b = i + 1;
    while b < chars.len() && wordy(&chars[b]) && same_line(&chars[b], &chars[i]) {
        b += 1;
    }
    Some((a, b))
}

/// The line of text under a point: (first, past its last) character.
fn line_at(chars: &[PdfChar], pt: Pos2) -> Option<(usize, usize)> {
    let i = chars.iter().position(|c| contains(&c.rect, pt))?;
    let same_line = |a: &PdfChar| {
        (a.rect[1] - chars[i].rect[1]).abs() < (chars[i].rect[3] - chars[i].rect[1]) * 0.5
    };
    let mut a = i;
    while a > 0 && same_line(&chars[a - 1]) {
        a -= 1;
    }
    let mut b = i + 1;
    while b < chars.len() && same_line(&chars[b]) {
        b += 1;
    }
    Some((a, b))
}

/// Characters' boxes joined into one per run on a line (a selection drawn as bands, not
/// overlapping boxes).
fn runs(chars: &[PdfChar]) -> Vec<[f32; 4]> {
    let mut out: Vec<[f32; 4]> = Vec::new();
    for c in chars {
        let r = c.rect;
        if let Some(l) = out.last_mut() {
            let h = l[3] - l[1];
            if (r[1] - l[1]).abs() < h * 0.5 && r[0] >= l[0] - 1.0 && r[0] - l[2] < h * 2.0 {
                l[0] = l[0].min(r[0]);
                l[1] = l[1].min(r[1]);
                l[2] = l[2].max(r[2]);
                l[3] = l[3].max(r[3]);
                continue;
            }
        }
        out.push(r);
    }
    out
}

#[cfg(test)]
impl Gui {
    /// The pages of a PDF tab that have a texture from the file as it is now.
    pub(crate) fn pdf_rendered(&self, bid: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (self.pdfs.get(&bid).into_iter())
            .flat_map(|v| v.tex.iter().filter(|(_, t)| t.0 > 0.0).map(|(i, _)| *i))
            .collect();
        v.sort();
        v
    }

    /// Whether a PDF tab's document is open in the GUI (its thread running).
    pub(crate) fn pdf_open(&self, bid: usize) -> bool {
        self.pdfs.contains_key(&bid)
    }

    /// The pages of a PDF tab whose text has arrived.
    pub(crate) fn pdf_text_pages(&self, bid: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (self.pdfs.get(&bid).into_iter())
            .flat_map(|v| v.doc.text.keys().copied())
            .collect();
        v.sort();
        v
    }

    /// The selection in a PDF tab, ordered.
    pub(crate) fn pdf_selection(&self, bid: usize) -> Option<((usize, usize), (usize, usize))> {
        let (a, b) = self.pdfs.get(&bid)?.sel?;
        Some(if a <= b { (a, b) } else { (b, a) })
    }

    /// Where a character of a page is on screen (its center), once its text is in.
    /// Where a point of a page (points from its top left) is on screen, if shown.
    pub(crate) fn pdf_point(&self, bid: usize, page: usize, pt: Pos2) -> Option<Pos2> {
        let v = self.pdfs.get(&bid)?;
        let (_, rect) = v.shown.iter().find(|(p, _)| *p == page)?;
        let k = rect.width() / v.doc.info()?.sizes[page].0;
        Some(rect.min + pt.to_vec2() * k)
    }

    pub(crate) fn pdf_links(&self, bid: usize, page: usize) -> usize {
        self.pdfs
            .get(&bid)
            .and_then(|v| v.doc.links.get(&page))
            .map_or(0, |l| l.len())
    }

    pub(crate) fn pdf_char_center(&self, bid: usize, page: usize, i: usize) -> Option<Pos2> {
        let v = self.pdfs.get(&bid)?;
        let ch = v.doc.text.get(&page)?.get(i)?;
        let (_, rect) = v.shown.iter().find(|(p, _)| *p == page)?;
        let k = rect.width() / v.doc.info()?.sizes[page].0;
        Some(
            rect.min
                + Vec2::new(
                    (ch.rect[0] + ch.rect[2]) / 2.0,
                    (ch.rect[1] + ch.rect[3]) / 2.0,
                ) * k,
        )
    }
}
