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
    ///
    /// The card is at most `room` high: a text that doesn't fit shows as many
    /// lines as do, and moves on when you reach the last of them.
    pub(super) fn passage_card(&self, ui: &mut egui::Ui, pal: &Palette, race: &Race, now: f64, flash: f32, room: f32) {
        let pal = pal.clone();
        let timed = race.time_limit().is_some();
        let look = &self.settings.race;
        let narrow = ui.available_width() < 520.0;
        const MARGIN_Y: i8 = 20;
        let card = widgets::card(&pal)
            .fill(pal.card.alpha(0.9))
            .inner_margin(Margin::symmetric(if narrow { 16 } else { 28 }, MARGIN_Y))
            .show_glass(ui, |ui| {
                ui.set_width(ui.available_width());
                let job = passage_job(race, &pal, self.settings.fonts.passage_size, ui.available_width());
                let galley = ui.painter().layout_job(job);
                // After a space at a wrap, the caret belongs at the start of the next line.
                let cursor = galley.pos_from_cursor(next_row_cursor(race.typed_len()));
                let ctx = ui.ctx().clone();

                let line_h = (self.settings.fonts.passage_size * 1.6).round();
                let total = galley.rows.len();
                let fit = ((room - 2.0 * f32::from(MARGIN_Y) - 2.0) / line_h).floor().max(2.0) as usize;
                // Timed modes have a very long text: three lines are plenty.
                let shown = total.min(fit).min(if timed { 3 } else { usize::MAX });
                let (view_h, skipped) = if shown < total {
                    let line = (cursor.min.y / line_h).round().max(0.0) as usize;
                    (shown as f32 * line_h, crate::typing::first_line(line, total, shown) as f32 * line_h)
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

    /// The line between the racers and the text: what to know on the left,
    /// your numbers on the right. Always the same height, so the text below
    /// never moves.
    pub(super) fn race_strip(&self, ui: &mut egui::Ui, pal: &Palette, now: f64) {
        let race = &self.race;
        let look = &self.settings.race;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
        let narrow = rect.width() < 520.0;
        let painter = ui.painter();

        // Numbers, from the right edge.
        let mut stats: Vec<(String, &str, Color32)> = Vec::new();
        // Timed modes keep their clock even with live stats off.
        match race.remaining(now) {
            Some(left) => stats.push((format_time(left.ceil()), "left", pal.text.color())),
            None if look.live_stats => stats.push((format_time(race.elapsed(now)), "time", pal.text.color())),
            None => {}
        }
        if look.live_stats {
            stats.push((format!("{:.0}%", race.accuracy() * 100.0), "accuracy", pal.text.color()));
            // With racer rows, wpm sits at the end of your row instead.
            if !look.progress_bar && self.net.is_none() {
                stats.push((format!("{:.0}", race.wpm(now)), "wpm", pal.accent.color()));
            }
        }
        let mut x = rect.right() - 4.0;
        for (value, label, color) in &stats {
            if !narrow {
                x = painter.text(Pos2::new(x, rect.center().y + 3.0), Align2::RIGHT_CENTER, *label, FontId::proportional(size::SMALL), pal.text_dim.color()).left() - 6.0;
            }
            x = painter.text(Pos2::new(x, rect.center().y), Align2::RIGHT_CENTER, value, FontId::proportional(size::TITLE), *color).left() - if narrow { 14.0 } else { 24.0 };
        }
        if !stats.is_empty() {
            widgets::text_guard(ui, Rect::from_x_y_ranges(x + 14.0..=rect.right() - 4.0, rect.y_range()));
        }

        let Some((text, color)) = self.race_notice(pal, narrow) else { return };
        let left = rect.left() + 4.0;
        let g = widgets::elided(ui.painter(), &text, FontId::proportional(size::BODY), color, (x - left).max(40.0));
        let at = Pos2::new(left, rect.center().y - g.size().y / 2.0);
        widgets::text_guard(ui, Rect::from_min_size(at, g.size()));
        ui.painter().galley(at, g, color);
    }

    /// Before the race: the mode. During it: why typing isn't working, if it isn't.
    fn race_notice(&self, pal: &Palette, narrow: bool) -> Option<(String, Color32)> {
        if !self.race.has_started() {
            let what = if narrow { "type to begin" } else { "start typing to begin" };
            return self.net.is_none().then(|| (format!("{}  {}  ·  {what}", self.race_title().0, self.race_title().1), pal.text_dim.color()));
        }
        if self.race.is_finished() {
            return None;
        }
        let text = match (self.caps.is_on(), self.race.is_blocked()) {
            (true, true) if !narrow => "Caps Lock is on. Turn it off, then fix the red letters",
            (true, _) => "Caps Lock is on",
            (false, true) if narrow => "Fix the red letters",
            (false, true) => "Too many mistakes. Backspace over the red letters",
            (false, false) => return None,
        };
        Some((format!("{}  {text}", icon::WARNING), pal.error.color()))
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
            (pal.untyped().color(), Color32::TRANSPARENT)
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
