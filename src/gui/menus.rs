//! GUI: the in-window menu bar, dropdowns, keymap viewer and context menus.

use super::*;

impl Gui {
    pub(super) fn draw_menu_bar(&mut self, ui: &mut egui::Ui, p: &Painter, r: Rect, c: &Palette) {
        p.rect_filled(r, 0.0, c.chrome);
        p.line_segment(
            [r.left_bottom(), r.right_bottom()],
            Stroke::new(1.0, c.border),
        );
        let font = FontId::proportional(UI_SIZE);
        let open = self.app.menu.map(|m| m.menu);
        let mut x = r.left() + 6.0;
        self.menu_titles.clear();
        let mut action: Option<Option<usize>> = None;
        let titles: Vec<String> = self.app.menus.iter().map(|m| m.title.clone()).collect();
        for (i, title) in titles.iter().enumerate() {
            let w = ui.ctx().fonts_mut(|f| {
                f.layout_no_wrap(title.to_string(), font.clone(), c.fg)
                    .size()
                    .x
            }) + 20.0;
            let tr = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(w, r.height()));
            x += w;
            self.menu_titles.push(tr);
            let resp = ui.interact(tr, Id::unique(("menu", i)), Sense::click());
            if open == Some(i) {
                p.rect_filled(tr.shrink2(Vec2::new(0.0, 2.0)), 3.0, c.pop_sel);
            } else if resp.hovered() {
                p.rect_filled(
                    tr.shrink2(Vec2::new(0.0, 2.0)),
                    3.0,
                    mix(c.chrome, c.fg, 0.08),
                );
            }
            p.text(
                tr.center(),
                Align2::CENTER_CENTER,
                title.as_str(),
                font.clone(),
                if open == Some(i) {
                    c.fg
                } else {
                    mix(c.fg, c.chrome, 0.15)
                },
            );
            // Menus open on press, like native menu bars.
            if pressed(ui, &resp) {
                action = Some(if open == Some(i) { None } else { Some(i) });
            } else if open.is_some() && open != Some(i) && resp.hovered() {
                action = Some(Some(i));
            }
        }
        p.text(
            Pos2::new(r.right() - 10.0, r.center().y),
            Align2::RIGHT_CENTER,
            {
                use crate::commands::Command::{OpenMenu, ShowKeymap};
                let k = |c| self.app.keymap.shortcut(c);
                format!("{} menu   ·   {} shortcuts", k(OpenMenu), k(ShowKeymap))
            },
            FontId::proportional(11.0),
            c.dim,
        );
        if let Some(a) = action {
            self.app.set_menu(a);
        }
    }

    pub(super) fn draw_menu_dropdown(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        full: Rect,
        c: &Palette,
    ) {
        let Some(m) = self.app.menu else { return };
        let Some(title) = self.menu_titles.get(m.menu).copied() else {
            return;
        };
        let items: Vec<Option<(crate::commands::Command, String, String)>> = self
            .app
            .menus
            .get(m.menu)
            .map(|mm| {
                mm.items
                    .iter()
                    .map(|i| {
                        i.as_ref()
                            .map(|i| (i.cmd, i.label.clone(), self.app.keymap.shortcut(i.cmd)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let font = FontId::proportional(UI_SIZE);
        let small = FontId::proportional(12.0);
        let mut label_w: f32 = 120.0;
        let mut key_w: f32 = 0.0;
        for it in items.iter().flatten() {
            let lw = ui
                .ctx()
                .fonts_mut(|f| f.layout_no_wrap(it.1.clone(), font.clone(), c.fg).size().x);
            let kw = ui.ctx().fonts_mut(|f| {
                f.layout_no_wrap(it.2.clone(), small.clone(), c.dim)
                    .size()
                    .x
            });
            label_w = label_w.max(lw);
            key_w = key_w.max(kw);
        }
        let w = label_w + key_w + 64.0;
        let rows: Vec<Option<PopupRow>> = (items.iter())
            .map(|it| {
                it.as_ref().map(|(cmd, label, keys)| PopupRow {
                    label: label.clone(),
                    keys: keys.clone(),
                    enabled: self.app.enabled(*cmd),
                })
            })
            .collect();
        let h = popup_height(&rows);
        let x = title.left().min(full.right() - w - 4.0);
        // As tall as there's room for below the menu bar; more scrolls.
        let view_h = h
            .min(full.bottom() - 4.0 - title.bottom())
            .max(MENU_ROW + 8.0);
        let r = Rect::from_min_size(Pos2::new(x, title.bottom()), Vec2::new(w, view_h));
        // The keyboard moved the selection (hovering updates the item last seen too): show it.
        let (scroll, follow) = match self.menu_scroll {
            Some((menu, scroll, seen)) if menu == m.menu => (scroll, seen != m.item),
            _ => (0.0, true),
        };
        let out = draw_popup(
            ui,
            p,
            c,
            r,
            &rows,
            Some(m.item),
            scroll,
            follow,
            "menuitem",
            true,
        );
        let (hovered, clicked) = (out.hovered, out.clicked);
        self.menu_scroll = Some((m.menu, out.scroll, hovered.unwrap_or(m.item)));
        if let Some(i) = clicked {
            self.app.menu_activate(m.menu, i);
            return;
        }
        if let Some(i) = hovered
            && let Some(ms) = &mut self.app.menu
        {
            ms.item = i;
        }
        // Clicking anywhere else closes the menu.
        let (pressed, pos) = ui
            .ctx()
            .input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos()));
        if pressed
            && let Some(pos) = pos
            && !r.contains(pos)
            && !self.menu_titles.iter().any(|t| t.contains(pos))
        {
            self.app.menu = None;
        }
    }

    pub(super) fn draw_keymap(&mut self, ui: &mut egui::Ui, p: &Painter, full: Rect, c: &Palette) {
        let Some(Modal::Keymap(v)) = &self.app.modal else {
            return;
        };
        let rows = crate::app::keymap_rows(&self.app.keymap, v.query.text());
        block(ui, full, "keymap");
        p.rect_filled(full, 0.0, Color32::from_black_alpha(90));
        let r = Rect::from_center_size(
            full.center(),
            Vec2::new(
                (full.width() * 0.75).clamp(480.0, 920.0),
                full.height() * 0.84,
            ),
        );
        p.rect_filled(
            r.translate(Vec2::new(0.0, 5.0)),
            8.0,
            Color32::from_black_alpha(90),
        );
        p.rect_filled(r, 6.0, c.pop);
        p.rect_stroke(r, 6.0, Stroke::new(1.0, c.border), StrokeKind::Inside);
        let font = FontId::proportional(UI_SIZE);
        p.text(
            Pos2::new(r.left() + 18.0, r.top() + 22.0),
            Align2::LEFT_CENTER,
            "Keyboard Shortcuts",
            FontId::proportional(16.0),
            c.fg,
        );
        p.text(
            Pos2::new(r.right() - 18.0, r.top() + 22.0),
            Align2::RIGHT_CENTER,
            "type to filter · Up/Down select · Enter runs the command · Esc closes",
            FontId::proportional(11.5),
            c.dim,
        );
        let input = Rect::from_min_size(
            Pos2::new(r.left() + 14.0, r.top() + 42.0),
            Vec2::new(r.width() - 28.0, 30.0),
        );
        p.rect_filled(input, 4.0, c.bg);
        draw_line_edit(
            p,
            input.shrink(2.0),
            input.left() + 10.0,
            &v.query,
            FontId::proportional(14.0),
            c,
            true,
            "Search shortcuts or actions…",
        );

        // Flatten into lines: section headers + rows.
        let mut lines: Vec<(Option<&str>, Option<usize>)> = vec![];
        let mut last = "";
        for (i, row) in rows.iter().enumerate() {
            if row.section != last {
                lines.push((Some(row.section.as_str()), None));
                last = row.section.as_str();
            }
            lines.push((None, Some(i)));
        }
        let list = Rect::from_min_max(
            Pos2::new(r.left() + 8.0, input.bottom() + 8.0),
            Pos2::new(r.right() - 8.0, r.bottom() - 8.0),
        );
        let lh = 26.0;
        let n_vis = ((list.height() / lh).floor() as usize).max(1);
        let sel = v.sel.min(rows.len().saturating_sub(1));
        let sel_line = lines.iter().position(|l| l.1 == Some(sel)).unwrap_or(0);
        let mut scroll = v.scroll;
        if sel_line < scroll + 1 {
            scroll = sel_line.saturating_sub(1);
        } else if sel_line >= scroll + n_vis {
            scroll = sel_line + 1 - n_vis;
        }
        let resp = ui.interact(list, Id::unique("keymap-list"), Sense::click());
        let wheel = if resp.hovered() {
            ui.ctx().input(|i| i.smooth_scroll_delta.y)
        } else {
            0.0
        };
        let mut new_sel = None;
        if wheel != 0.0 {
            let max = lines.len().saturating_sub(n_vis);
            scroll = ((scroll as f32 - wheel / lh).round().max(0.0) as usize).min(max);
        }
        let key_col = list.left() + list.width() * 0.62;
        let clip = p.with_clip_rect(list);
        for (row, (header, idx)) in lines.iter().enumerate().skip(scroll).take(n_vis) {
            let y = list.top() + (row - scroll) as f32 * lh;
            let rr = Rect::from_min_size(Pos2::new(list.left(), y), Vec2::new(list.width(), lh));
            if let Some(h) = header {
                clip.text(
                    Pos2::new(rr.left() + 10.0, rr.center().y + 3.0),
                    Align2::LEFT_CENTER,
                    h.to_uppercase(),
                    FontId::proportional(11.0),
                    c.accent,
                );
                continue;
            }
            let i = idx.unwrap();
            let it = &rows[i];
            if i == sel {
                clip.rect_filled(rr, 4.0, c.pop_sel);
            }
            clip.text(
                Pos2::new(rr.left() + 18.0, rr.center().y),
                Align2::LEFT_CENTER,
                &it.desc,
                font.clone(),
                c.fg,
            );
            // Keys drawn as little caps.
            let mut kx = key_col;
            for (j, k) in it.keys.split(", ").filter(|k| !k.is_empty()).enumerate() {
                if j > 0 {
                    kx += 8.0;
                }
                let g = p
                    .ctx()
                    .fonts_mut(|f| f.layout_no_wrap(k.to_string(), FontId::monospace(12.0), c.fg));
                let kr = Rect::from_min_size(
                    Pos2::new(kx, rr.center().y - 10.0),
                    Vec2::new(g.size().x + 12.0, 20.0),
                );
                if kr.right() > rr.right() - 4.0 {
                    break;
                }
                clip.rect_filled(kr, 4.0, c.bg);
                clip.rect_stroke(kr, 4.0, Stroke::new(1.0, c.border), StrokeKind::Inside);
                clip.galley(
                    Pos2::new(kr.left() + 6.0, kr.center().y - g.size().y / 2.0),
                    g,
                    c.fg,
                );
                kx = kr.right();
            }
            if resp.clicked()
                && let Some(pos) = resp.interact_pointer_pos()
                && rr.contains(pos)
            {
                new_sel = Some(i);
            }
        }
        if rows.is_empty() {
            clip.text(
                Pos2::new(list.left() + 18.0, list.top() + 16.0),
                Align2::LEFT_CENTER,
                "No matching shortcuts",
                font,
                c.dim,
            );
        }
        if let Some(Modal::Keymap(v)) = &mut self.app.modal {
            v.scroll = scroll;
            v.sel = new_sel.unwrap_or(sel);
        }
    }

    /// A right-click menu (mouse or Shift+F10).
    pub(super) fn draw_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        full: Rect,
        c: &Palette,
    ) {
        let Some(cm) = self.app.context_menu.clone() else {
            return;
        };
        let font = FontId::proportional(UI_SIZE);
        let small = FontId::proportional(12.0);
        let rows: Vec<Option<(crate::commands::Command, String, String, bool)>> = cm
            .items
            .iter()
            .map(|i| {
                i.as_ref().map(|i| {
                    (
                        i.cmd,
                        i.label.clone(),
                        self.app.keymap.shortcut(i.cmd),
                        self.app.enabled(i.cmd),
                    )
                })
            })
            .collect();
        let mut lw: f32 = 120.0;
        let mut kw: f32 = 0.0;
        for (_, l, k, _) in rows.iter().flatten() {
            lw = lw.max(
                ui.ctx()
                    .fonts_mut(|f| f.layout_no_wrap(l.clone(), font.clone(), c.fg).size().x),
            );
            kw = kw.max(
                ui.ctx()
                    .fonts_mut(|f| f.layout_no_wrap(k.clone(), small.clone(), c.dim).size().x),
            );
        }
        let w = lw + kw + 56.0;
        let h = popup_height(&rows);
        let at = match cm.pos {
            Some((x, y)) => Pos2::new(x, y),
            None => match cm.kind {
                crate::menu::ContextKind::Sidebar => self.sidebar_sel_px.unwrap_or(full.center()),
                crate::menu::ContextKind::Editor | crate::menu::ContextKind::Tab => {
                    self.keyboard_spot.unwrap_or(full.center())
                }
                _ => full.center() - Vec2::new(w / 2.0, 0.0),
            },
        };
        let x = at.x.min(full.right() - w - 4.0).max(full.left() + 4.0);
        // Taller than the window: as tall as it, and it scrolls.
        let view_h = h.min(full.height() - 8.0).max(MENU_ROW + 8.0);
        let y = if at.y + view_h > full.bottom() - 4.0 {
            (at.y - view_h).max(full.top() + 4.0)
        } else {
            at.y
        };
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, view_h));
        let rows: Vec<Option<PopupRow>> = (rows.into_iter())
            .map(|row| {
                row.map(|(_, label, keys, enabled)| PopupRow {
                    label,
                    keys,
                    enabled,
                })
            })
            .collect();
        let out = draw_popup(
            ui, p, c, r, &rows, cm.sel, cm.scroll, cm.follow, "ctx", false,
        );
        let (hovered, clicked) = (out.hovered, out.clicked);
        if let Some(cm) = &mut self.app.context_menu {
            cm.scroll = out.scroll;
            cm.follow = false;
        }
        if let Some(i) = clicked {
            self.app.context_activate(i);
            return;
        }
        if let Some(i) = hovered
            && let Some(cm) = &mut self.app.context_menu
        {
            cm.sel = Some(i);
        }
        // A click outside closes it (the right-click that opened it doesn't count).
        let (pressed, pos, secondary) = ui.ctx().input(|i| {
            (
                i.pointer.any_pressed(),
                i.pointer.interact_pos(),
                i.pointer.secondary_pressed(),
            )
        });
        if pressed
            && !secondary
            && let Some(pos) = pos
            && !r.contains(pos)
        {
            self.app.context_menu = None;
        }
    }
}

/// A row of a menu-bar dropdown or a right-click menu (`None` is a separator).
struct PopupRow {
    label: String,
    keys: String,
    enabled: bool,
}

struct PopupOut {
    hovered: Option<usize>,
    clicked: Option<usize>,
    scroll: f32,
}

const SEPARATOR_ROW: f32 = 9.0;

fn popup_height<T>(rows: &[Option<T>]) -> f32 {
    rows.iter()
        .map(|r| if r.is_some() { MENU_ROW } else { SEPARATOR_ROW })
        .sum::<f32>()
        + 8.0
}

/// Draw a menu's box at `r`, which may be shorter than its rows: then it scrolls (decided
/// 2026-12-14; rows used to fall off the window). The wheel scrolls it, arrows at the top
/// and bottom show there's more and scroll it while the pointer rests on them, and with
/// `follow` (the keyboard moved the selection) it scrolls the selected row into view.
/// Rows work only where they show. `dim_disabled_keys` greys a disabled row's shortcut
/// further (the menu bar's look).
#[allow(clippy::too_many_arguments)]
fn draw_popup(
    ui: &egui::Ui,
    p: &Painter,
    c: &Palette,
    r: Rect,
    rows: &[Option<PopupRow>],
    sel: Option<usize>,
    scroll: f32,
    follow: bool,
    id: &'static str,
    dim_disabled_keys: bool,
) -> PopupOut {
    let font = FontId::proportional(UI_SIZE);
    let small = FontId::proportional(12.0);
    let w = r.width();
    let max_scroll = (popup_height(rows) - r.height()).max(0.0);
    // Row tops, before scrolling.
    let mut tops = Vec::with_capacity(rows.len());
    let mut acc = 4.0;
    for row in rows {
        tops.push(acc);
        acc += if row.is_some() {
            MENU_ROW
        } else {
            SEPARATOR_ROW
        };
    }
    let mut scroll = scroll.clamp(0.0, max_scroll);
    let arrow_h = 16.0;
    if max_scroll > 0.0 {
        if follow && let Some(i) = sel.filter(|&i| i < tops.len()) {
            // Keep the row clear of the arrows.
            let top = tops[i] - arrow_h;
            let bottom = tops[i] + MENU_ROW + arrow_h - r.height();
            scroll = scroll.min(top).max(bottom).clamp(0.0, max_scroll);
        }
        let over = ui
            .ctx()
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|q| r.contains(q));
        if over {
            let dy = ui.ctx().input(|i| i.smooth_scroll_delta.y);
            scroll = (scroll - dy).clamp(0.0, max_scroll);
        }
    }
    let up = scroll > 0.0;
    let down = scroll < max_scroll;
    let up_r = Rect::from_min_size(r.min, Vec2::new(w, arrow_h));
    let down_r = Rect::from_min_size(
        Pos2::new(r.left(), r.bottom() - arrow_h),
        Vec2::new(w, arrow_h),
    );
    // Rows can be used only where they show, between the arrows.
    let mut rows_r = r.shrink2(Vec2::new(0.0, 1.0));
    if up {
        rows_r.min.y = up_r.bottom();
    }
    if down {
        rows_r.max.y = down_r.top();
    }
    p.rect_filled(
        r.translate(Vec2::new(0.0, 4.0)),
        6.0,
        Color32::from_black_alpha(90),
    );
    block(ui, r, id);
    p.rect_filled(r, 5.0, c.pop);
    p.rect_stroke(r, 5.0, Stroke::new(1.0, c.border), StrokeKind::Inside);
    let rp = p.with_clip_rect(rows_r.intersect(p.clip_rect()));
    let mut out = PopupOut {
        hovered: None,
        clicked: None,
        scroll,
    };
    for (i, row) in rows.iter().enumerate() {
        let yy = r.top() + tops[i] - scroll;
        let Some(row) = row else {
            rp.line_segment(
                [
                    Pos2::new(r.left() + 10.0, yy + 4.5),
                    Pos2::new(r.right() - 10.0, yy + 4.5),
                ],
                Stroke::new(1.0, c.border),
            );
            continue;
        };
        let rr = Rect::from_min_size(Pos2::new(r.left() + 4.0, yy), Vec2::new(w - 8.0, MENU_ROW));
        let shown = rr.intersect(rows_r);
        if shown.height() <= 0.0 {
            continue;
        }
        if sel == Some(i) && row.enabled {
            rp.rect_filled(rr, 4.0, c.pop_sel);
        }
        let col = if row.enabled {
            c.fg
        } else {
            mix(c.fg, c.pop, 0.6)
        };
        rp.text(
            Pos2::new(rr.left() + 12.0, rr.center().y),
            Align2::LEFT_CENTER,
            &row.label,
            font.clone(),
            col,
        );
        rp.text(
            Pos2::new(rr.right() - 12.0, rr.center().y),
            Align2::RIGHT_CENTER,
            &row.keys,
            small.clone(),
            if row.enabled || !dim_disabled_keys {
                c.dim
            } else {
                mix(c.dim, c.pop, 0.5)
            },
        );
        let resp = ui.interact(shown, Id::unique((id, i)), Sense::click());
        if resp.hovered() && row.enabled {
            out.hovered = Some(i);
        }
        if resp.clicked() && row.enabled {
            out.clicked = Some(i);
        }
    }
    // Arrows where there's more; resting the pointer on one scrolls that way.
    for (on, ar, dir) in [(up, up_r, -1.0), (down, down_r, 1.0)] {
        if !on {
            continue;
        }
        let a = ar.center();
        let t = 4.0 * dir;
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(a.x - 5.0, a.y - t / 2.0),
                Pos2::new(a.x + 5.0, a.y - t / 2.0),
                Pos2::new(a.x, a.y + t / 2.0 + t / 4.0),
            ],
            c.dim,
            Stroke::NONE,
        ));
        let resp = ui.interact(ar, Id::unique((id, "arrow", dir as i32)), Sense::hover());
        if resp.hovered() {
            let dt = ui.ctx().input(|i| i.stable_dt).min(0.1);
            out.scroll = (out.scroll + dir * 400.0 * dt).clamp(0.0, max_scroll);
            ui.ctx().request_repaint();
        }
    }
    out
}
