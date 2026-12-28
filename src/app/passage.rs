//! The text you type in a race, and the line that says why typing is stuck.

use super::*;
use crate::widgets::GlassFrame;

impl TypeFever {
    /// The text card: typed text, your caret and the space marker.
    ///
    /// Two rules, so nothing distracts from typing: yours is the only caret in
    /// the text (the ghost and other racers race in the rows above), and the
    /// text never slides or shakes. A mistake lights the card's edge instead;
    /// `flash` is how bright, 0..1.
    pub(super) fn passage_card(&self, ui: &mut egui::Ui, pal: &Palette, race: &Race, now: f64, flash: f32) {
        let pal = pal.clone();
        let timed = race.time_limit().is_some();
        let look = &self.settings.race;
        let narrow = ui.available_width() < 520.0;
        let card = widgets::card(&pal)
            .fill(pal.card.alpha(0.9))
            .inner_margin(Margin::same(if narrow { 16 } else { 28 }))
            .show_glass(ui, |ui| {
                ui.set_width(ui.available_width());
                let job = passage_job(race, &pal, self.settings.fonts.passage_size, ui.available_width());
                let galley = ui.painter().layout_job(job);
                // After a space at a wrap, the caret belongs at the start of the next line.
                let cursor = galley.pos_from_cursor(next_row_cursor(race.typed_len()));
                let ctx = ui.ctx().clone();

                // Timed modes have a long text: show a few lines at a time.
                const SHOWN: usize = 3;
                let line_h = (self.settings.fonts.passage_size * 1.6).round();
                let (view_h, skipped) = if timed {
                    let line = (cursor.min.y / line_h).round().max(0.0) as usize;
                    (SHOWN as f32 * line_h, crate::typing::first_line(line, galley.rows.len(), SHOWN) as f32 * line_h)
                } else {
                    (galley.size().y, 0.0)
                };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x, view_h), Sense::hover());
                let origin = rect.min - Vec2::new(0.0, skipped);
                let painter = ui.painter().with_clip_rect(rect.expand2(Vec2::new(8.0, 0.0)));
                let glide = if look.smooth_caret && !self.settings.reduce_motion { 0.07 } else { 0.0 };
                let cx = ctx.animate_value_with_time(egui::Id::unique("caret_x"), cursor.min.x, glide);
                // Only along the line: a new line is a jump, like the text's.
                let cy = cursor.min.y;
                let blink_on = race.has_started() || !look.caret_blink || (now * 2.0).fract() < 0.5;
                // Width of the letter under the caret, for block and underline carets.
                let next_glyph = galley.pos_from_cursor(CCursor::new(race.typed_len() + 1));
                let glyph_w = if (next_glyph.min.y - cursor.min.y).abs() < 1.0 && next_glyph.min.x > cursor.min.x {
                    next_glyph.min.x - cursor.min.x
                } else {
                    self.settings.fonts.passage_size * 0.5
                };
                let caret_w = ctx.animate_value_with_time(egui::Id::unique("caret_w"), glyph_w, glide);
                // A space you still have to type is invisible, and at the end of
                // a line it looks like the next word comes straight away. Mark it
                // with a small "⎵" so it's clear a space is next.
                if look.space_marker && !race.is_finished() && race.text().get(race.typed_len()) == Some(&' ') {
                    // Mid-line the marker fills the space itself; at the end of a
                    // line there's room, so it can be a bit wider.
                    let next = galley.pos_from_cursor(CCursor::new(race.typed_len() + 1));
                    // The space at a wrap stays on its row, so look at the letter after it.
                    let after = galley.pos_from_cursor(CCursor::new(race.typed_len() + 2));
                    let line_end = after.min.y > cursor.min.y + 1.0;
                    let w = if line_end { self.settings.fonts.passage_size * 0.5 } else { (next.min.x - cursor.min.x - 4.0).max(4.0) };
                    let base = origin.y + cursor.max.y - cursor.height() * 0.2;
                    let l = origin.x + cursor.min.x + if line_end { 4.0 } else { 2.0 };
                    let r = l + w;
                    let tick = cursor.height() * 0.14;
                    let stroke = Stroke::new(2.0, pal.accent.alpha(0.85));
                    painter.line(vec![Pos2::new(l, base - tick), Pos2::new(l, base), Pos2::new(r, base), Pos2::new(r, base - tick)], stroke);
                }
                if blink_on && !race.is_finished() {
                    let h = cursor.height();
                    match look.caret_style {
                        CaretStyle::Line => {
                            let caret = Rect::from_min_size(origin + Vec2::new(cx - 1.0, cy + 3.0), Vec2::new(2.5, h - 6.0));
                            painter.rect_filled(caret, 1.0, pal.accent.color());
                        }
                        CaretStyle::Block => {
                            // Drawn under the text, so the letter stays readable.
                            let caret = Rect::from_min_size(origin + Vec2::new(cx, cy + 3.0), Vec2::new(caret_w, h - 6.0));
                            painter.rect_filled(caret, 3.0, pal.accent.alpha(0.35));
                        }
                        CaretStyle::Underline => {
                            let caret = Rect::from_min_size(origin + Vec2::new(cx, cy + h * 0.82), Vec2::new(caret_w, 3.0));
                            painter.rect_filled(caret, 1.5, pal.accent.color());
                        }
                    }
                }
                painter.galley(origin, galley, pal.text.color());
            });
        if flash > 0.0 {
            ui.painter().rect_stroke(card.response.rect, size::CARD_RADIUS as f32, Stroke::new(2.0, pal.error.alpha(0.8 * flash)), StrokeKind::Inside);
        }
    }

    /// Why typing isn't working, if it isn't: one line in a slot that's always
    /// there, so the text below stays put when it shows up.
    pub(super) fn typing_notice(&self, ui: &mut egui::Ui, pal: &Palette) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
        if !self.race.has_started() || self.race.is_finished() {
            return;
        }
        let narrow = rect.width() < 520.0;
        let text = match (self.caps.is_on(), self.race.is_blocked()) {
            (true, true) if !narrow => format!("{}  Caps Lock is on. Turn it off, then Backspace over the red letters", icon::WARNING),
            (true, _) => format!("{}  Caps Lock is on", icon::WARNING),
            (false, true) if narrow => format!("{}  Backspace over the red letters", icon::WARNING),
            (false, true) => format!("{}  Too many wrong letters. Backspace over the red ones to keep going", icon::WARNING),
            (false, false) => return,
        };
        let color = pal.error.color();
        let g = widgets::elided(ui.painter(), &text, FontId::proportional(size::BODY), color, rect.width());
        let at = Pos2::new(rect.left() + 4.0, rect.center().y - g.size().y / 2.0);
        widgets::text_guard(ui, Rect::from_min_size(at, g.size()));
        ui.painter().galley(at, g, color);
    }
}

pub(super) fn passage_job(race: &Race, pal: &Palette, size: f32, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font = FontId::new(size, fonts::passage_family());
    let correct = race.correct_len();
    let typed = race.typed_len();
    for (i, c) in race.text().iter().enumerate() {
        let (color, background) = if i < correct {
            (pal.text.color(), Color32::TRANSPARENT)
        } else if i < typed {
            (pal.error.color(), pal.error.alpha(0.25))
        } else {
            (pal.text_dim.color(), Color32::TRANSPARENT)
        };
        job.append(
            &c.to_string(),
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                color,
                background,
                line_height: Some((size * 1.6).round()),
                ..Default::default()
            },
        );
    }
    job
}
