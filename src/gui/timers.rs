//! GUI: the alarm, pomodoro and clock at the right end of the tab strip, and their
//! setup dialog.
//!
//! The widgets are slanted segments, left to right: alarm, pomodoro, clock. One that
//! isn't in use is a thin empty stripe; in use, it shows its time. Hover highlights a
//! segment; a click opens its dialog (or stops it flashing after an alert). A middle
//! click on the pomodoro opens the pomodoro tab, drawn here too.
//!
//! Theme `[editor]` colors: `timer_background`, `clock`, `pomodoro`, `pomodoro_break`,
//! `alarm`, `timer_alert`.

use super::*;
use crate::app::{FieldKind, TimerKind};
use crate::timers::{Phase, Run};

/// Unix time in milliseconds (the clock's second/minute boundaries).
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A widget: which one, its text and color (None: an empty stripe), and whether it's
/// flashing.
type Segment = (TimerKind, Option<(String, Color32)>, bool);

struct TimerColors {
    bg: Color32,
    clock: Color32,
    work: Color32,
    rest: Color32,
    alarm: Color32,
    alert: Color32,
}

impl Gui {
    fn timer_colors(&self, c: &Palette) -> TimerColors {
        let key = |k: &str| self.app.syn.editor_color(k);
        TimerColors {
            bg: key("timer_background").unwrap_or(mix(c.chrome, c.fg, 0.06)),
            clock: key("clock").unwrap_or(c.fg),
            work: key("pomodoro").unwrap_or(c.accent),
            rest: key("pomodoro_break").unwrap_or(Color32::from_rgb(0x7F, 0xD1, 0x7A)),
            alarm: key("alarm").unwrap_or(c.info),
            alert: key("timer_alert").unwrap_or(c.err),
        }
    }

    /// The widgets at the right of `r` (a tab strip). Called twice a frame: with
    /// `paint` false before the tabs, to learn where they start (the x of the slanted
    /// edge at the top, and the slant), then with `paint` true after the tabs, so they
    /// cover the tabs that slide under them and take the clicks there.
    pub(super) fn draw_timers(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        r: Rect,
        c: &Palette,
        paint: bool,
    ) -> Option<(f32, f32)> {
        if r.width() < 320.0 {
            return None;
        }
        let tc = self.timer_colors(c);
        let ms = now_ms();
        let now = ms.div_euclid(1000);
        let t = &self.app.timers;
        let font = FontId::monospace(13.0);
        let blink = (ms / 500) % 2 == 0;
        // (kind, text, color, flashing)
        let pomo = t.pomodoro.remaining(now).map(|left| {
            let col = if t.pomodoro.phase == Phase::Work {
                tc.work
            } else {
                tc.rest
            };
            let col = if matches!(t.pomodoro.run, Run::Running { .. }) {
                col
            } else {
                mix(col, tc.bg, 0.45)
            };
            (crate::timers::countdown(left), col)
        });
        let alarm = t.alarm.at.map(|_| (t.alarm.time.clone(), tc.alarm));
        let segs: [Segment; 3] = [
            (TimerKind::Alarm, alarm, t.flash.1),
            (TimerKind::Pomodoro, pomo, t.flash.0),
            (
                TimerKind::Clock,
                Some((t.clock.format(now), tc.clock)),
                false,
            ),
        ];
        let h = r.height();
        let s = (h * 0.34).round(); // the slant
        let pad = 11.0;
        let gap = 3.0;
        let stripe = 7.0;
        let text_w = |txt: &str| {
            ui.ctx()
                .fonts_mut(|f| f.layout_no_wrap(txt.to_string(), font.clone(), c.fg).size().x)
        };
        // Lay out from the right: (kind, top-left x, top width (clock: to the edge)).
        let mut lay: Vec<(usize, f32, f32)> = vec![];
        let mut right = r.right();
        for (i, (kind, content, _)) in segs.iter().enumerate().rev() {
            let w = match content {
                Some((txt, _)) => text_w(txt) + 2.0 * pad,
                None => stripe,
            };
            let left = if *kind == TimerKind::Clock {
                right - w - s / 2.0
            } else {
                right - w
            };
            lay.push((i, left, right - left));
            right = left - gap;
        }
        if !paint {
            return Some((right, s));
        }
        // The strip's background behind the widgets, with the same slant on its left
        // edge: tabs slide under it along the diagonal (not a straight cut).
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(right, r.top()),
                Pos2::new(r.right(), r.top()),
                r.right_bottom(),
                Pos2::new(right + s, r.bottom()),
            ],
            c.chrome,
            Stroke::NONE,
        ));
        // They take the mouse from the middle of the slant, where the tabs stop.
        let area = Rect::from_min_max(Pos2::new(right + s / 2.0, r.top()), r.max);
        let resp = ui.interact(area, Id::unique("timer-widgets"), Sense::click());
        let hover = resp.hover_pos();
        let inside = |left: f32, w: f32, clock: bool, pt: Pos2| {
            let dx = s * (pt.y - r.top()) / h;
            pt.y >= r.top()
                && pt.y <= r.bottom()
                && pt.x >= left + dx
                && (clock || pt.x <= left + w + dx)
        };
        let clip = p.with_clip_rect(r);
        let mut clicked = None;
        let mut middle = false;
        for &(i, left, w) in &lay {
            let (kind, content, flashing) = &segs[i];
            let clock = *kind == TimerKind::Clock;
            let right_top = if clock { r.right() + s } else { left + w };
            let pts = vec![
                Pos2::new(left, r.top()),
                Pos2::new(right_top, r.top()),
                Pos2::new(right_top + s, r.bottom()),
                Pos2::new(left + s, r.bottom()),
            ];
            let hovered = hover.is_some_and(|pt| inside(left, w, clock, pt));
            let mut fill = if hovered {
                mix(tc.bg, c.fg, 0.10)
            } else {
                tc.bg
            };
            if *flashing && blink {
                fill = mix(tc.bg, tc.alert, 0.55);
            }
            clip.add(egui::Shape::convex_polygon(
                pts,
                fill,
                Stroke::new(1.0, mix(tc.bg, c.fg, if hovered { 0.30 } else { 0.16 })),
            ));
            if let Some((txt, col)) = content {
                let mid = if clock {
                    (left + s / 2.0 + r.right()) / 2.0
                } else {
                    left + w / 2.0 + s / 2.0
                };
                let col = if *flashing && blink { c.fg } else { *col };
                clip.text(
                    Pos2::new(mid, r.center().y),
                    Align2::CENTER_CENTER,
                    txt,
                    font.clone(),
                    col,
                );
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    clicked = Some(*kind);
                }
                if resp.middle_clicked() && *kind == TimerKind::Pomodoro {
                    middle = true;
                }
            }
        }
        let hovered_kind = hover.and_then(|pt| {
            lay.iter()
                .find(|&&(i, l, w)| inside(l, w, segs[i].0 == TimerKind::Clock, pt))
                .map(|&(i, _, _)| segs[i].0)
        });
        if let Some(k) = hovered_kind {
            let tip = format!(
                "{}: {}",
                match k {
                    TimerKind::Clock => "Clock",
                    TimerKind::Pomodoro => "Pomodoro",
                    TimerKind::Alarm => "Alarm",
                },
                self.app.timer_summary(k)
            );
            resp.on_hover_text_at_pointer(tip);
        }
        if let Some(k) = clicked {
            self.app.timer_widget_clicked(k);
        }
        // A middle click on the pomodoro opens its tab.
        if middle {
            self.app.open_pomodoro_tab();
        }
        ui.ctx()
            .request_repaint_after(self.app.timers.redraw_in(now_ms()));
        Some((right, s))
    }

    /// The pomodoro tab: a ring that empties as the phase runs, the time left and the
    /// phase in the middle, a dot per work session of the cycle, and buttons (Start /
    /// Pause / Resume, Skip, Reset, and the gear for the setup dialog). Work and break
    /// use the widget's colors; paused or waiting dims them; after an alert the ring
    /// flashes until clicked or a key is pressed.
    pub(super) fn draw_pomodoro_tab(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        r: Rect,
        c: &Palette,
        g: usize,
    ) {
        use crate::app::TimerAction;
        p.rect_filled(r, 0.0, c.bg);
        let tc = self.timer_colors(c);
        let ms = now_ms();
        let now = ms.div_euclid(1000);
        let pomo = &self.app.timers.pomodoro;
        let flashing = self.app.timers.flash.0;
        let blink = (ms / 500) % 2 == 0;
        let running = pomo.is_running();
        let phase = pomo.phase;
        let full = pomo.duration(phase);
        let left = pomo.remaining(now).unwrap_or(full);
        let (done, every) = (pomo.done, pomo.long_every.max(1));
        let idle = matches!(pomo.run, Run::Idle);
        let base = if phase == Phase::Work { tc.work } else { tc.rest };
        let track = mix(c.bg, c.fg, 0.10);
        let col = if running { base } else { mix(base, c.bg, 0.45) };
        let ring_col = if flashing && blink { tc.alert } else { col };

        let resp = ui.interact(r, Id::unique(("pomodoro-tab", g)), Sense::click());
        if resp.clicked() || resp.secondary_clicked() {
            self.app.focus_group(g);
            if flashing {
                self.app.timers.flash.0 = false;
            }
        }

        // Ring, time, phase and dots; the buttons and hint under them.
        let buttons_h = 32.0;
        let hint_h = 18.0;
        let below = 20.0 + buttons_h + 14.0 + hint_h;
        let radius = ((r.width() * 0.5 - 24.0).min((r.height() - below - 48.0) * 0.5))
            .clamp(36.0, 170.0);
        let center = Pos2::new(r.center().x, r.center().y - below * 0.5);
        let thick = (radius * 0.09).clamp(4.0, 12.0);
        let frac = if idle { 0.0 } else { (left as f32 / full.max(1) as f32).clamp(0.0, 1.0) };
        draw_ring(p, center, radius, thick, track, frac, ring_col);
        let time_col = if idle || !running { mix(c.fg, c.bg, 0.4) } else { c.fg };
        p.text(
            center - Vec2::new(0.0, radius * 0.06),
            Align2::CENTER_CENTER,
            crate::timers::countdown(left),
            FontId::monospace((radius * 0.42).round()),
            time_col,
        );
        let label = if idle {
            format!("{} · not started", phase.label())
        } else if running {
            phase.label().to_string()
        } else {
            format!("{} · paused", phase.label())
        };
        p.text(
            center + Vec2::new(0.0, radius * 0.28),
            Align2::CENTER_CENTER,
            label,
            FontId::monospace((radius * 0.11).clamp(11.0, 16.0)),
            col,
        );
        // A dot per work session of the cycle: done ones filled, the current one ringed.
        let dot = (radius * 0.035).clamp(2.5, 5.0);
        let step = dot * 3.0;
        let dots_y = center.y + radius * 0.5;
        let x0 = center.x - step * (every as f32 - 1.0) / 2.0;
        for k in 0..every {
            let at = Pos2::new(x0 + step * k as f32, dots_y);
            if k < done {
                p.circle_filled(at, dot, tc.work);
            } else if k == done && phase == Phase::Work && !idle {
                p.circle_stroke(at, dot - 0.6, Stroke::new(1.4, tc.work));
            } else {
                p.circle_filled(at, dot, track);
            }
        }

        // Buttons.
        let main = if running {
            "Pause"
        } else if idle {
            "Start"
        } else {
            "Resume"
        };
        let font = FontId::proportional(UI_SIZE);
        let text_w = |t: &str| {
            ui.ctx()
                .fonts_mut(|f| f.layout_no_wrap(t.to_string(), font.clone(), c.fg).size().x)
        };
        let items: [(Option<&str>, Option<TimerAction>); 4] = [
            (Some(main), Some(TimerAction::StartPause)),
            (Some("Skip"), Some(TimerAction::Skip)),
            (Some("Reset"), Some(TimerAction::Reset)),
            (None, None),
        ];
        let widths: Vec<f32> = items
            .iter()
            .map(|(t, _)| t.map_or(buttons_h, |t| text_w(t) + 32.0))
            .collect();
        let gap = 8.0;
        let total: f32 = widths.iter().sum::<f32>() + gap * (widths.len() - 1) as f32;
        let mut x = r.center().x - total / 2.0;
        let y = center.y + radius + thick + 20.0;
        let mut pressed = None;
        let mut gear = false;
        for (k, (txt, action)) in items.iter().enumerate() {
            let br = Rect::from_min_size(Pos2::new(x, y), Vec2::new(widths[k], buttons_h));
            x += widths[k] + gap;
            let bresp = ui.interact(br, Id::unique(("pomodoro-btn", g, k)), Sense::click());
            let hov = bresp.hovered();
            if hov {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let primary = k == 0;
            let fill = if primary {
                if hov { mix(col, c.fg, 0.15) } else { col }
            } else if hov {
                mix(c.bg, c.fg, 0.08)
            } else {
                c.bg
            };
            p.rect_filled(br, 5.0, fill);
            if !primary {
                p.rect_stroke(br, 5.0, Stroke::new(1.0, mix(c.bg, c.fg, 0.3)), egui::StrokeKind::Inside);
            }
            let fg = if primary { c.bg } else { c.fg };
            match txt {
                Some(t) => {
                    p.text(br.center(), Align2::CENTER_CENTER, *t, font.clone(), fg);
                }
                None => draw_gear(p, br.center(), fg),
            }
            if bresp.clicked() {
                self.app.focus_group(g);
                match action {
                    Some(a) => pressed = Some(*a),
                    None => gear = true,
                }
            }
            if txt.is_none() {
                bresp.on_hover_text("Pomodoro settings…");
            }
        }
        p.text(
            Pos2::new(r.center().x, y + buttons_h + 14.0 + hint_h / 2.0),
            Align2::CENTER_CENTER,
            format!(
                "Space {} · S skip · R reset",
                if running { "pause" } else { "start" }
            ),
            FontId::proportional(UI_SIZE - 1.0),
            c.dim,
        );
        if let Some(a) = pressed {
            self.app.pomodoro_do(a);
        }
        if gear {
            self.app.open_timer_dialog(TimerKind::Pomodoro);
        }
        let wait = if flashing {
            std::time::Duration::from_millis(500 - (ms % 500) as u64)
        } else {
            std::time::Duration::from_millis(1000 - (ms % 1000) as u64)
        };
        ui.ctx().request_repaint_after(wait);
    }

    pub(super) fn draw_timer_dialog(
        &mut self,
        ui: &mut egui::Ui,
        p: &Painter,
        full: Rect,
        c: &Palette,
    ) {
        let Some(Modal::Timers(d)) = &self.app.modal else {
            return;
        };
        let kind = d.kind;
        let summary = self.app.timer_summary(kind);
        let row_h = 32.0;
        let n = d.fields.len();
        let w = 460.0_f32.min(full.width() - 40.0);
        let h = 86.0 + n as f32 * row_h + if d.error.is_some() { 26.0 } else { 0.0 } + 34.0;
        let r = Rect::from_center_size(
            full.center() - Vec2::new(0.0, full.height() * 0.08),
            Vec2::new(w, h),
        );
        block(ui, full, "timer-dialog");
        p.rect_filled(full, 0.0, Color32::from_black_alpha(80));
        p.rect_filled(
            r.translate(Vec2::new(0.0, 5.0)),
            8.0,
            Color32::from_black_alpha(90),
        );
        p.rect_filled(r, 6.0, c.pop);
        p.rect_stroke(r, 6.0, Stroke::new(1.0, c.border), StrokeKind::Inside);
        p.text(
            Pos2::new(r.left() + 18.0, r.top() + 24.0),
            Align2::LEFT_CENTER,
            d.title(),
            FontId::proportional(16.0),
            c.fg,
        );
        p.text(
            Pos2::new(r.left() + 18.0, r.top() + 50.0),
            Align2::LEFT_CENTER,
            summary,
            FontId::proportional(12.5),
            c.dim,
        );
        let font = FontId::proportional(UI_SIZE);
        let top = r.top() + 70.0;
        let mut clicked = None;
        for (i, f) in d.fields.iter().enumerate() {
            let rr = Rect::from_min_size(
                Pos2::new(r.left() + 8.0, top + i as f32 * row_h),
                Vec2::new(r.width() - 16.0, row_h - 2.0),
            );
            let resp = ui.interact(rr, Id::unique(("timer-row", i)), Sense::click());
            let sel = i == d.sel;
            if resp.clicked() {
                clicked = Some(i);
            }
            match &f.kind {
                FieldKind::Button(_) => {
                    let b = rr.shrink2(Vec2::new(90.0, 2.0));
                    let fill = if sel {
                        c.pop_sel
                    } else if resp.hovered() {
                        mix(c.pop, c.fg, 0.10)
                    } else {
                        mix(c.pop, c.fg, 0.05)
                    };
                    p.rect_filled(b, 4.0, fill);
                    p.text(b.center(), Align2::CENTER_CENTER, &f.label, font.clone(), c.fg);
                }
                kind => {
                    if sel {
                        p.rect_filled(rr, 4.0, c.pop_sel);
                    } else if resp.hovered() {
                        p.rect_filled(rr, 4.0, mix(c.pop, c.fg, 0.05));
                    }
                    p.text(
                        Pos2::new(rr.left() + 10.0, rr.center().y),
                        Align2::LEFT_CENTER,
                        &f.label,
                        font.clone(),
                        c.fg,
                    );
                    match kind {
                        FieldKind::Text(e) => {
                            let field = Rect::from_min_max(
                                Pos2::new(rr.right() - 170.0, rr.top() + 3.0),
                                Pos2::new(rr.right() - 6.0, rr.bottom() - 3.0),
                            );
                            p.rect_filled(field, 3.0, c.bg);
                            draw_line_edit(
                                p,
                                field,
                                field.left() + 8.0,
                                e,
                                FontId::monospace(13.0),
                                c,
                                sel,
                                "",
                            );
                        }
                        FieldKind::Toggle(on) => {
                            let sw = Rect::from_center_size(
                                Pos2::new(rr.right() - 26.0, rr.center().y),
                                Vec2::new(30.0, 16.0),
                            );
                            p.rect_filled(
                                sw,
                                8.0,
                                if *on { c.accent } else { mix(c.pop, c.fg, 0.2) },
                            );
                            let kx = if *on { sw.right() - 8.0 } else { sw.left() + 8.0 };
                            p.circle_filled(Pos2::new(kx, sw.center().y), 6.0, c.fg);
                        }
                        FieldKind::Button(_) => {}
                    }
                }
            }
        }
        let mut y = top + n as f32 * row_h + 8.0;
        if let Some(e) = &d.error {
            p.text(
                Pos2::new(r.left() + 18.0, y + 6.0),
                Align2::LEFT_CENTER,
                e,
                FontId::proportional(12.5),
                c.err,
            );
            y += 26.0;
        }
        p.text(
            Pos2::new(r.center().x, y + 10.0),
            Align2::CENTER_CENTER,
            "Up/Down move · Space toggle/press · Enter apply · Esc close",
            FontId::proportional(11.5),
            c.dim,
        );
        if let Some(i) = clicked {
            self.app.timer_row_clicked(i);
        }
    }
}

/// A gear: a ring with eight teeth.
fn draw_gear(p: &Painter, at: Pos2, col: Color32) {
    let st = Stroke::new(1.6, col);
    p.circle_stroke(at, 4.2, st);
    for k in 0..8 {
        let a = std::f32::consts::TAU * k as f32 / 8.0;
        let d = Vec2::new(a.cos(), a.sin());
        p.line_segment([at + d * 5.0, at + d * 7.5], Stroke::new(2.2, col));
    }
}

/// A ring: the track all the way round, and over it, from the top clockwise, an arc for
/// `frac` of it (with round ends). Both are the same polyline at the same radius and
/// width, so the arc lies exactly on the track.
pub(super) fn draw_ring(
    p: &Painter,
    center: Pos2,
    radius: f32,
    width: f32,
    track: Color32,
    frac: f32,
    col: Color32,
) {
    const STEPS: usize = 180;
    let at = |t: f32| {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * t;
        center + Vec2::new(a.cos(), a.sin()) * radius
    };
    let full: Vec<Pos2> = (0..STEPS).map(|k| at(k as f32 / STEPS as f32)).collect();
    p.add(egui::Shape::closed_line(full, Stroke::new(width, track)));
    if frac <= 0.0 {
        return;
    }
    let n = ((frac * STEPS as f32).ceil() as usize).max(2);
    let pts: Vec<Pos2> = (0..=n).map(|k| at(frac * k as f32 / n as f32)).collect();
    p.circle_filled(pts[0], width * 0.5, col);
    p.circle_filled(pts[n], width * 0.5, col);
    if frac >= 1.0 {
        p.add(egui::Shape::closed_line(pts[..n].to_vec(), Stroke::new(width, col)));
    } else {
        p.add(egui::Shape::line(pts, Stroke::new(width, col)));
    }
}
