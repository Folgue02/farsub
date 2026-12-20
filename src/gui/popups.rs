//! GUI: completion, hover and signature help popups.

use super::*;
use crate::app::HoverPart;

impl Gui {
    /// The completion list: per row the kind icon, the name with its signature (dim)
    /// right after it, and where it comes from (dim) at the right end. As wide as its
    /// rows (up to the editor); what doesn't fit ends in "…" instead of running into
    /// the next column. The selected item's detail and documentation go in a panel
    /// beside the list.
    pub(super) fn draw_completion(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        editor: Rect,
        at: Pos2,
        c: &Palette,
    ) {
        let Some(comp) = &self.app.completion else {
            return;
        };
        if comp.shown.is_empty() {
            return;
        }
        let (cw, lh, _) = self.metrics(ui);
        let font = self.mono();
        let small = FontId::proportional(11.5);
        let rows = comp.shown.len().min(10);
        // Measured over the first matches (the list's width doesn't jump while
        // scrolling through them).
        let (mut name_cols, mut desc_w) = (8usize, 0.0f32);
        for &i in comp.shown.iter().take(300) {
            let it = &comp.items[i];
            name_cols = name_cols.max(it.label.chars().count() + it.label_detail.chars().count());
            if !it.description.is_empty() {
                desc_w = desc_w.max(text_width(ui, &it.description, &small));
            }
        }
        // Icon and right padding, then the name column, a gap, the description column.
        let max_w = (editor.width() - 20.0).max(160.0);
        let gap = 24.0;
        let room = max_w - 52.0 - if comp.shown.len() > rows { 6.0 } else { 0.0 };
        let mut name_w = name_cols as f32 * cw;
        if name_w + gap + desc_w > room {
            // The name comes first: the description gives way down to a short tail
            // (`…annotation`), and goes when even that doesn't fit.
            let tail = desc_w.min(90.0);
            name_w = name_w.min(room - gap - tail).max(cw * 8.0).min(room);
            desc_w = (room - name_w - gap).min(desc_w);
            if desc_w < 40.0 {
                desc_w = 0.0;
            }
        }
        let used = 52.0
            + name_w
            + if desc_w > 0.0 { gap + desc_w } else { 0.0 }
            + if comp.shown.len() > rows { 6.0 } else { 0.0 };
        let w = used.clamp(200.0_f32.min(max_w), max_w);
        let h = rows as f32 * lh + 8.0;
        let start_cols = self
            .app
            .buf()
            .map(|b| b.cursor.col.saturating_sub(comp.start.col))
            .unwrap_or(0) as f32;
        let mut x = at.x - start_cols * cw - 34.0;
        x = x.clamp(editor.left(), (editor.right() - w).max(editor.left()));
        let below = at.y + lh + h <= editor.bottom();
        let y = if below { at.y + lh } else { at.y - h };
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        p.rect_filled(
            r.translate(Vec2::new(0.0, 3.0)),
            6.0,
            Color32::from_black_alpha(80),
        );
        block(ui, r, "completion");
        p.rect_filled(r, 4.0, c.pop);
        p.rect_stroke(r, 4.0, Stroke::new(1.0, c.border), StrokeKind::Inside);
        let first = comp.sel.unwrap_or(0).saturating_sub(rows - 1);
        let clip = p.with_clip_rect(r);
        // A thin scrollbar, like the command palette's: there are more than show.
        let more = comp.shown.len() > rows;
        let bar = more.then(|| {
            let track = Rect::from_min_max(
                Pos2::new(r.right() - 5.0, r.top() + 4.0),
                Pos2::new(r.right() - 2.0, r.bottom() - 4.0),
            );
            let max_first = (comp.shown.len() - rows) as f32;
            let th = (track.height() * rows as f32 / comp.shown.len() as f32).max(16.0);
            let ty = track.top() + (track.height() - th) * first as f32 / max_first;
            let thumb = Rect::from_min_size(Pos2::new(track.left(), ty), Vec2::new(track.width(), th));
            p.rect_filled(thumb, 1.5, mix(c.dim, c.pop, 0.4));
            thumb
        });
        // Rows stop short of it.
        let row_w = w - 8.0 - if more { 6.0 } else { 0.0 };
        let name_cols = (name_w / cw).floor().max(1.0) as usize;
        let mut clicked = None;
        let mut drawn = vec![];
        for (row, (i, &idx)) in comp
            .shown
            .iter()
            .enumerate()
            .skip(first)
            .take(rows)
            .enumerate()
        {
            let it = &comp.items[idx];
            let rr = Rect::from_min_size(
                Pos2::new(r.left() + 4.0, r.top() + 4.0 + row as f32 * lh),
                Vec2::new(row_w, lh),
            );
            if Some(i) == comp.sel {
                clip.rect_filled(rr, 3.0, c.pop_sel);
            }
            kind_icon(&clip, Pos2::new(rr.left() + 15.0, rr.center().y), it.kind);
            let (name, sig) = fit_name(&it.label, &it.label_detail, name_cols);
            let nx = rr.left() + 36.0;
            clip.text(Pos2::new(nx, rr.center().y), Align2::LEFT_CENTER, &name, font.clone(), c.fg);
            if !sig.is_empty() {
                let sx = nx + name.chars().count() as f32 * cw;
                clip.text(Pos2::new(sx, rr.center().y), Align2::LEFT_CENTER, &sig, font.clone(), c.dim);
            }
            if !it.description.is_empty() && desc_w > 0.0 {
                let d = elide_start(ui, &it.description, &small, desc_w);
                clip.text(
                    Pos2::new(rr.right() - 8.0, rr.center().y),
                    Align2::RIGHT_CENTER,
                    &d,
                    small.clone(),
                    c.dim,
                );
            }
            drawn.push((name, sig));
            if ui
                .interact(rr, Id::unique(("comp", row)), Sense::click())
                .clicked()
            {
                clicked = Some(i);
            }
        }
        #[cfg(test)]
        {
            self.comp_rows = drawn;
            self.comp_rect = Some(r);
            self.comp_bar = bar;
        }
        #[cfg(not(test))]
        let _ = (drawn, bar);
        if let Some(i) = clicked {
            if let Some(comp) = &mut self.app.completion {
                comp.sel = Some(i);
            }
            self.app.on_key(Key::new(crate::keys::KeyCode::Enter));
            return;
        }
        self.draw_completion_doc(ui, editor, r, below, c);
    }

    /// Beside the list: the selected item's detail (highlighted as code) and its
    /// documentation, asked from the server when the list left them out. On the side
    /// with room, else under (or over) the list.
    fn draw_completion_doc(&mut self, ui: &egui::Ui, editor: Rect, list: Rect, below: bool, c: &Palette) {
        self.app.comp_resolve_selected();
        #[cfg(test)]
        {
            self.comp_doc_rect = None;
        }
        let Some(md) = self.app.comp_doc_markdown() else {
            return;
        };
        if self.comp_doc.as_ref().is_none_or(|(k, _)| *k != md) {
            let parts = self.app.doc_parts(&md);
            self.comp_doc = Some((md, parts));
        }
        let Some((md, parts)) = self.comp_doc.clone() else { return };
        let right = editor.right() - list.right() - 8.0;
        let left = list.left() - editor.left() - 8.0;
        let (pw, pos, pivot) = if right >= 220.0 || (right >= left && right >= 160.0) {
            let pw = right.min(440.0);
            if below {
                (pw, list.right_top() + Vec2::new(4.0, 0.0), egui::Align2::LEFT_TOP)
            } else {
                (pw, list.right_bottom() + Vec2::new(4.0, 0.0), egui::Align2::LEFT_BOTTOM)
            }
        } else if left >= 160.0 {
            let pw = left.min(440.0);
            if below {
                (pw, list.left_top() - Vec2::new(4.0, 0.0), egui::Align2::RIGHT_TOP)
            } else {
                (pw, list.left_bottom() - Vec2::new(4.0, 0.0), egui::Align2::RIGHT_BOTTOM)
            }
        } else {
            // No room beside it: under the list when it opened downwards, else over it.
            let pw = list.width().max(220.0).min(editor.width() - 8.0);
            if below {
                (pw, list.left_bottom() + Vec2::new(0.0, 4.0), egui::Align2::LEFT_TOP)
            } else {
                (pw, list.left_top() - Vec2::new(0.0, 4.0), egui::Align2::LEFT_BOTTOM)
            }
        };
        let max_h = if below {
            editor.bottom() - pos.y - 4.0
        } else {
            pos.y - editor.top() - 4.0
        }
        .clamp(60.0, 320.0_f32.max(list.height()));
        let inner_w = pw - 20.0;
        let code_bg = mix(c.pop, c.fg, 0.05);
        // egui keeps an area's last size as the room for its contents: new contents
        // (the documentation arriving) get a new area, sized afresh.
        let resp = egui::Area::new(Id::unique(("completion-doc", &md, pw.to_bits())))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .pivot(pivot)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(c.pop)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        hover_style(ui, c);
                        egui::ScrollArea::vertical()
                            .max_height(max_h - 16.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                parts_ui(ui, &mut self.md_cache, &parts, c, inner_w, code_bg);
                            });
                    });
            })
            .response;
        let r = resp.rect;
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<Rect>>(Id::unique(POPUPS_NEXT)).push(r)
        });
        #[cfg(test)]
        {
            self.comp_doc_rect = Some(r);
        }
    }

    /// The hover popup: diagnostics, then the server's text (Markdown, code blocks
    /// highlighted like the editor), in a box that scrolls when it's taller than 60% of
    /// the editor. Above `at` when there's room, else below.
    pub(super) fn draw_hover(&mut self, ui: &egui::Ui, editor: Rect, at: Pos2, c: &Palette) {
        let Some(hv) = self.app.hover.clone() else { return };
        let max_w = (editor.width() - 40.0).min(640.0);
        let max_h = (editor.height() * 0.6).max(60.0);
        // Its size places it: the first frame of new text only measures it, out of sight.
        let key = (hv.anchor, hv.parts.len(), hv.diagnostics.len());
        let last = self.hover_size.filter(|(k, _)| *k == key).map(|(_, s)| s);
        let (pos, pivot) = match last {
            None => (Pos2::new(-10_000.0, -10_000.0), egui::Align2::LEFT_TOP),
            Some(s) => {
                let above = at.y - s.y - 4.0 >= editor.top();
                let x = at.x.clamp(editor.left() + 4.0, (editor.right() - s.x - 4.0).max(editor.left()));
                if above {
                    (Pos2::new(x, at.y - 4.0), egui::Align2::LEFT_BOTTOM)
                } else {
                    (Pos2::new(x, at.y + 26.0), egui::Align2::LEFT_TOP)
                }
            }
        };
        let code_bg = mix(c.pop, c.fg, 0.05);
        let resp = egui::Area::new(Id::unique("hover-popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .pivot(pivot)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(c.pop)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(4.0)
                    .shadow(egui::Shadow {
                        offset: [0, 3],
                        blur: 8,
                        spread: 0,
                        color: Color32::from_black_alpha(80),
                    })
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_max_width(max_w);
                        hover_style(ui, c);
                        egui::ScrollArea::vertical()
                            .max_height(max_h - 16.0)
                            .auto_shrink([true, true])
                            .show(ui, |ui| {
                                ui.set_max_width(max_w);
                                for (sev, msg) in &hv.diagnostics {
                                    let col = match sev {
                                        1 => c.err,
                                        2 => c.warn,
                                        _ => c.info,
                                    };
                                    ui.label(egui::RichText::new(msg).color(col));
                                }
                                if !hv.diagnostics.is_empty() && !hv.parts.is_empty() {
                                    ui.separator();
                                }
                                parts_ui(ui, &mut self.md_cache, &hv.parts, c, max_w, code_bg);
                            });
                    });
            })
            .response;
        let r = resp.rect;
        self.hover_size = Some((key, r.size()));
        if last.is_none_or(|l| (l - r.size()).length() > 0.5) {
            ui.ctx().request_repaint();
        }
        if last.is_none() {
            return;
        }
        // The editor below doesn't take the wheel or the pointer there.
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<Rect>>(Id::unique(POPUPS_NEXT)).push(r)
        });
        self.hover_rect = Some(r);
    }

    /// Signature help: above the caret like hover (the completion list goes below), the
    /// active parameter in the accent color and underlined, its documentation under it.
    pub(super) fn draw_signature(
        &mut self,
        ui: &egui::Ui,
        p: &Painter,
        editor: Rect,
        at: Pos2,
        c: &Palette,
    ) -> Option<Rect> {
        let sig = self.app.signature.as_ref()?;
        let max_w = (editor.width() - 40.0).min(640.0);
        let mut job = LayoutJob::default();
        job.wrap.max_width = max_w;
        let fmt = |color: Color32, font_id: FontId| egui::TextFormat {
            font_id,
            color,
            ..Default::default()
        };
        let mono = FontId::monospace(12.5);
        let chars: Vec<char> = sig.label.chars().collect();
        let (a, z) = sig
            .active
            .map(|(a, z)| (a.min(chars.len()), z.min(chars.len()).max(a.min(chars.len()))))
            .unwrap_or((chars.len(), chars.len()));
        let part = |r: std::ops::Range<usize>| chars[r].iter().collect::<String>();
        job.append(&part(0..a), 0.0, fmt(c.fg, mono.clone()));
        job.append(
            &part(a..z),
            0.0,
            egui::TextFormat {
                underline: Stroke::new(1.0, c.accent),
                ..fmt(c.accent, mono.clone())
            },
        );
        job.append(&part(z..chars.len()), 0.0, fmt(c.fg, mono.clone()));
        if let Some(n) = &sig.count {
            job.append(&format!("   {n}"), 0.0, fmt(c.dim, FontId::proportional(11.5)));
        }
        if !sig.doc.is_empty() {
            job.append(
                &format!("\n{}", sig.doc.join("\n")),
                0.0,
                fmt(c.dim, FontId::proportional(13.0)),
            );
        }
        let g = p.layout_job(job);
        let size = g.size() + Vec2::new(20.0, 12.0);
        let h = size.y.min(editor.height() * 0.4);
        let x = at.x.clamp(
            editor.left() + 4.0,
            (editor.right() - size.x - 4.0).max(editor.left()),
        );
        let lh = self.metrics(ui).1;
        let above = at.y - h - 4.0 >= editor.top();
        let y = if above { at.y - h - 4.0 } else { at.y + lh + 2.0 };
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(size.x, h));
        p.rect_filled(
            r.translate(Vec2::new(0.0, 3.0)),
            6.0,
            Color32::from_black_alpha(80),
        );
        p.rect_filled(r, 4.0, c.pop);
        p.rect_stroke(r, 4.0, Stroke::new(1.0, c.border), StrokeKind::Inside);
        p.with_clip_rect(r.shrink(4.0))
            .galley(r.min + Vec2::new(10.0, 6.0), g, c.fg);
        Some(r)
    }
}

/// Text styles inside the hover popup: the interface font for prose, the editor's
/// monospace for code.
fn hover_style(ui: &mut egui::Ui, c: &Palette) {
    use egui::TextStyle;
    let st = ui.style_mut();
    st.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
    st.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
    st.text_styles.insert(TextStyle::Heading, FontId::proportional(16.0));
    st.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));
    st.spacing.item_spacing.y = 4.0;
    let v = &mut st.visuals;
    v.override_text_color = None;
    v.widgets.noninteractive.fg_stroke.color = c.fg;
    v.widgets.inactive.fg_stroke.color = c.fg;
    v.hyperlink_color = c.info;
    v.code_bg_color = mix(c.pop, c.fg, 0.08);
    v.extreme_bg_color = mix(c.pop, c.fg, 0.05);
    v.widgets.noninteractive.bg_stroke.color = c.border;
    v.selection.bg_fill = c.sel;
}

/// A highlighted code block: each line's spans (byte ranges) in the theme's styles.
fn code_job(
    lines: &[String],
    spans: &[Vec<crate::highlight::Span>],
    fg: Color32,
    max_w: f32,
) -> LayoutJob {
    let mono = FontId::monospace(12.5);
    let plain = egui::TextFormat {
        font_id: mono.clone(),
        color: fg,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w - 32.0;
    for (n, line) in lines.iter().enumerate() {
        let mut at = 0;
        let mut sp: Vec<&crate::highlight::Span> = spans.get(n).map(|v| v.iter().collect()).unwrap_or_default();
        sp.sort_by_key(|s| s.0);
        for &&(a, z, st) in &sp {
            let (a, z) = (a.min(line.len()), z.min(line.len()));
            if a < at || !line.is_char_boundary(a) || !line.is_char_boundary(z) {
                continue;
            }
            job.append(&line[at..a], 0.0, plain.clone());
            job.append(
                &line[a..z],
                0.0,
                egui::TextFormat {
                    font_id: mono.clone(),
                    color: st.fg,
                    italics: st.italic,
                    underline: if st.underline { Stroke::new(1.0, st.fg) } else { Stroke::NONE },
                    ..Default::default()
                },
            );
            at = z;
        }
        job.append(&line[at..], 0.0, plain.clone());
        if n + 1 < lines.len() {
            job.append("\n", 0.0, plain.clone());
        }
    }
    job
}

#[cfg(test)]
impl Gui {
    pub(crate) fn hover_rect_for_test(&self) -> Option<Rect> {
        self.hover_rect
    }
}

/// Hover-style text: Markdown prose and highlighted code blocks.
fn parts_ui(
    ui: &mut egui::Ui,
    cache: &mut egui_commonmark::CommonMarkCache,
    parts: &[HoverPart],
    c: &Palette,
    max_w: f32,
    code_bg: Color32,
) {
    for (i, part) in parts.iter().enumerate() {
        ui.push_id(i, |ui| match part {
            HoverPart::Text(md) => {
                egui_commonmark::CommonMarkViewer::new().show(ui, cache, md);
            }
            HoverPart::Code(lines, spans) => {
                let job = code_job(lines, spans, c.fg, max_w);
                egui::Frame::new()
                    .fill(code_bg)
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(job).selectable(true));
                    });
            }
        });
    }
}

fn text_width(ui: &egui::Ui, s: &str, font: &FontId) -> f32 {
    ui.ctx()
        .fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x)
}

/// A completion's name and signature in `cols` monospace columns: the signature is cut
/// first, then the name, each ending in "…".
fn fit_name(name: &str, sig: &str, cols: usize) -> (String, String) {
    let n = name.chars().count();
    if n >= cols {
        return (elide_end(name, cols), String::new());
    }
    (name.to_string(), elide_end(sig, cols - n))
}

/// `s` in at most `cols` characters, ending in "…" when cut.
fn elide_end(s: &str, cols: usize) -> String {
    if s.chars().count() <= cols {
        return s.to_string();
    }
    if cols == 0 {
        return String::new();
    }
    let mut t: String = s.chars().take(cols - 1).collect();
    t.push('…');
    t
}

/// `s` in at most `w` pixels, starting with "…" when cut: the end (the class or
/// module's own name) is what stays.
fn elide_start(ui: &egui::Ui, s: &str, font: &FontId, w: f32) -> String {
    if text_width(ui, s, font) <= w {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    // The most trailing characters that fit after "…".
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let t: String = std::iter::once('…').chain(chars[chars.len() - mid..].iter().copied()).collect();
        if text_width(ui, &t, font) <= w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    std::iter::once('…').chain(chars[chars.len() - lo..].iter().copied()).collect()
}
