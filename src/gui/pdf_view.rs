//! GUI: a PDF tab. The pages are laid out one under another on a dark backdrop; a
//! background thread (`pdf.rs`) renders the ones in view at the current zoom, and each
//! is drawn from its texture (an older one, stretched, until the new one arrives).

use std::time::{Duration, Instant};

use super::*;
use crate::editor::{PDF_ZOOM_MAX, PDF_ZOOM_MIN, PdfMove};
use crate::pdf::{Load, MAX_SIDE, PdfDoc};

/// Space around and between pages.
const GAP: f32 = 14.0;
/// Screen pixels per PDF point at 100% (a point is 1/72 inch, a pixel about 1/96).
const PX_PER_PT: f32 = 96.0 / 72.0;

/// An open PDF's document and page textures (kept by the GUI, by buffer id).
pub(super) struct PdfView {
    doc: PdfDoc,
    /// Page → (pixels per point it was rendered at, texture). A negative scale marks
    /// one left from before the file changed (drawn until the new one comes).
    tex: HashMap<usize, (f32, egui::TextureHandle)>,
    checked: Instant,
}

impl Gui {
    /// Forget the documents of PDF tabs that were closed (their threads end).
    pub(super) fn prune_pdfs(&mut self) {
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
        });
        // The file changed on disk: read it again (the old pages show until the new come).
        if view.checked.elapsed() > Duration::from_secs(1) {
            view.checked = Instant::now();
            if crate::fileops::DiskStamp::of(&path) != view.doc.stamp {
                view.doc = open_doc(&path, &ctx);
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

        let resp = ui.interact(r, Id::unique(("pdf-view", g)), Sense::click());
        if resp.clicked() || resp.secondary_clicked() {
            self.app.focus_group(g);
        }
        let sizes: Vec<(f32, f32)> = match &view.doc.load {
            Load::Ready(s) => s.clone(),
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
        let Some(t) = self.app.buffers[cur].pdf.as_mut() else {
            return;
        };
        t.pages = sizes.len();

        // The zoom: as set, or what fits the widest page in the pane.
        let widest = sizes.iter().map(|s| s.0).fold(1.0, f32::max);
        let view_w = r.width() - SCROLLBAR_W;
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
        let mut tops = Vec::with_capacity(sizes.len() + 1);
        let mut y = 0.0;
        for s in &sizes {
            tops.push(y);
            y += s.1 * k + GAP;
        }
        let total = y + GAP;
        tops.push(y);
        let max_off = (total - r.height()).max(0.0);
        let block = |i: usize| tops[i + 1] - tops[i];
        let page_at = |off: f32| {
            tops[..sizes.len()]
                .partition_point(|&t| t <= off)
                .saturating_sub(1)
        };

        // Where the view is, moved by keys, commands and the wheel.
        let mut off =
            tops[t.page.min(sizes.len() - 1)] + t.frac * block(t.page.min(sizes.len() - 1));
        for m in t.moves.drain(..) {
            off = match m {
                PdfMove::Pixels(d) => off + d,
                PdfMove::Screens(s) => off + s * r.height(),
                PdfMove::Page(n) => tops[n.min(sizes.len() - 1)],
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

        // Scrollbar: drag the thumb, or click the track to jump there.
        let track = Rect::from_min_max(Pos2::new(r.right() - SCROLLBAR_W, r.top()), r.max);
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
        t.x = t.x.clamp(0.0, max_x);
        t.page = page_at(off);
        t.frac = (off - tops[t.page]) / block(t.page);
        // The page most of the view shows: the one a third of the way down.
        t.current = page_at(off + r.height() / 3.0).min(sizes.len() - 1);
        let x0 = if max_x > 0.0 {
            r.left() + GAP - t.x
        } else {
            r.left() + (view_w - widest * k) / 2.0
        };

        // The pages in view, drawn from their textures; the rest are asked for.
        let ppp = ctx.pixels_per_point();
        let clip = p.with_clip_rect(Rect::from_min_max(
            r.min,
            Pos2::new(track.left(), r.bottom()),
        ));
        let first = page_at(off);
        let mut last = first;
        while last + 1 < sizes.len() && tops[last + 1] < off + r.height() {
            last += 1;
        }
        let mut want = Vec::new();
        let center = off + r.height() / 2.0;
        let mut order: Vec<usize> = (first..=last).collect();
        order.sort_by(|&a, &b| {
            let d = |i: usize| (tops[i] + block(i) / 2.0 - center).abs();
            d(a).total_cmp(&d(b))
        });
        // One page ahead and behind, after those in view.
        order.extend((last + 1 < sizes.len()).then_some(last + 1));
        order.extend(first.checked_sub(1));
        for &i in &order {
            let (w, h) = (sizes[i].0 * k, sizes[i].1 * k);
            let scale = raster_scale(sizes[i], k * ppp);
            let have = view.tex.get(&i).map(|(s, _)| *s);
            if have != Some(scale) {
                want.push((i, scale));
            }
            if i < first || i > last {
                continue;
            }
            let x = x0 + (widest * k - w) / 2.0;
            let pr =
                Rect::from_min_size(Pos2::new(x, r.top() + tops[i] + GAP - off), Vec2::new(w, h));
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
        // Textures of pages well out of view go.
        let keep = first.saturating_sub(2)..=last + 2;
        view.tex.retain(|i, _| keep.contains(i));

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
fn raster_scale((w, h): (f32, f32), want: f32) -> f32 {
    let step = 1.1f32;
    let s = step.powf((want.max(0.01).ln() / step.ln()).ceil());
    s.min(MAX_SIDE / w.max(h).max(1.0))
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
}
