//! GUI: completion, hover and signature help popups.

use super::*;
use crate::app::HoverPart;

impl Gui {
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
        let rows = comp.shown.len().min(10);
        let label_w = comp
            .shown
            .iter()
            .map(|&i| comp.items[i].label.chars().count())
            .max()
            .unwrap_or(10)
            .min(40) as f32
            * cw;
        let w = (label_w + 260.0).min(editor.width() - 20.0);
        let h = rows as f32 * lh + 8.0;
        let start_cols = self
            .app
            .buf()
            .map(|b| b.cursor.col.saturating_sub(comp.start.col))
            .unwrap_or(0) as f32;
        let mut x = at.x - start_cols * cw - 34.0;
        x = x.clamp(editor.left(), editor.right() - w);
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
        let mut clicked = None;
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
                Vec2::new(w - 8.0, lh),
            );
            if Some(i) == comp.sel {
                clip.rect_filled(rr, 3.0, c.pop_sel);
            }
            kind_icon(&clip, Pos2::new(rr.left() + 15.0, rr.center().y), it.kind);
            clip.text(
                Pos2::new(rr.left() + 40.0, rr.center().y),
                Align2::LEFT_CENTER,
                &it.label,
                font.clone(),
                c.fg,
            );
            let dclip = p.with_clip_rect(Rect::from_min_max(
                Pos2::new(rr.left() + 50.0 + label_w, rr.top()),
                rr.max,
            ));
            dclip.text(
                Pos2::new(rr.right() - 8.0, rr.center().y),
                Align2::RIGHT_CENTER,
                &it.detail,
                FontId::proportional(11.5),
                c.dim,
            );
            if ui
                .interact(rr, Id::unique(("comp", row)), Sense::click())
                .clicked()
            {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            if let Some(comp) = &mut self.app.completion {
                comp.sel = Some(i);
            }
            self.app.on_key(Key::new(crate::keys::KeyCode::Enter));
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
                                for (i, part) in hv.parts.iter().enumerate() {
                                    ui.push_id(i, |ui| match part {
                                        HoverPart::Text(md) => {
                                            egui_commonmark::CommonMarkViewer::new()
                                                .show(ui, &mut self.md_cache, md);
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
