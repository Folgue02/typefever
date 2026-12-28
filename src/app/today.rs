//! Today: the day streak and the daily goal, on Home and after the race
//! that meets the goal. The counting is in `crate::daily`.

use super::*;
use crate::daily::{self, Status, Today};

impl TypeFever {
    /// Today's races, goal and streak, on the local calendar.
    pub(super) fn today(&self) -> Today {
        let now = daily::now();
        daily::today(&self.history.records, self.settings.daily_goal, now, daily::local_offset(now))
    }

    /// Results, under the XP card: only after the race that met today's goal.
    pub(super) fn daily_goal_done(&self, ui: &mut egui::Ui, pal: &Palette, since: f64) {
        let now = daily::now();
        let Some(streak) = daily::goal_just_met(&self.history.records, self.settings.daily_goal, now, daily::local_offset(now)) else {
            return;
        };
        // Fades in once the XP bar has filled.
        let t = if self.settings.reduce_motion { 1.0 } else { ((since - XP_ANIM) / 0.3).clamp(0.0, 1.0) as f32 };
        ui.add_space(12.0);
        ui.scope(|ui| {
            ui.multiply_opacity(t);
            let mut job = LayoutJob::default();
            // The side column is a little tight for the larger size.
            let text = if ui.available_width() < 380.0 { size::BODY } else { size::LABEL };
            let font = |color| egui::TextFormat { font_id: FontId::proportional(text), color, ..Default::default() };
            job.append(icon::CHECK_CIRCLE, 0.0, font(pal.accent.color()));
            job.append(&format!("  Daily goal done · {}", streak_label(streak)), 0.0, font(pal.text.color()));
            let galley = ui.painter().layout_job(job);
            let (rect, _) = ui.allocate_exact_size(galley.size() + Vec2::new(32.0, 18.0), Sense::hover());
            ui.painter().rect(rect, size::RADIUS, pal.accent.alpha(0.16), Stroke::new(1.0, pal.accent.alpha(0.55)), StrokeKind::Inside);
            ui.painter().galley(rect.min + Vec2::new(16.0, 9.0), galley, pal.text.color());
        });
    }
}

/// "1-day streak" / "4-day streak".
fn streak_label(days: usize) -> String {
    format!("{days}-day streak")
}

/// Home, under the menu: the streak and how today is going, with one
/// segment per race of the daily goal.
pub(super) fn today_row(ui: &mut egui::Ui, pal: &Palette, today: &Today) {
    let (glyph, glyph_color, label, hint) = match today.status() {
        Status::Start => (icon::FIRE, pal.text_dim.color(), "Start a streak today".to_string(), format!("Daily goal: {}", daily::races_label(today.goal))),
        // Not raced yet today: warmer, the streak ends at midnight.
        Status::Keep { streak } => (icon::FIRE, pal.error.color(), format!("Keep your {}", streak_label(streak)), "Race before midnight".to_string()),
        Status::Going { streak, races, goal } => {
            (icon::FIRE, pal.accent.color(), streak_label(streak), format!("{races} of {} today", daily::races_label(goal)))
        }
        Status::Done { streak } => (icon::CHECK_CIRCLE, pal.accent.color(), "Daily goal done".to_string(), format!("{} · {} today", streak_label(streak), daily::races_label(today.races))),
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW + 6.0), Sense::hover());
    let painter = ui.painter();
    // Same anatomy as a menu row: icon, label, hint.
    let icon_box = Rect::from_center_size(Pos2::new(rect.left() + 30.0, rect.top() + 26.0), Vec2::splat(36.0));
    paint_icon(painter, icon_box, glyph, size::ICON + 3.0, glyph_color);
    let x = icon_box.right() + 14.0;
    let text_w = rect.right() - 12.0 - x;
    let label_g = widgets::elided(painter, &label, FontId::proportional(size::LABEL), pal.text.color(), text_w);
    let hint_g = widgets::elided(painter, &hint, FontId::proportional(size::SMALL), pal.text_dim.color(), text_w);
    painter.galley(Pos2::new(x, rect.top() + 17.0 - label_g.size().y / 2.0), label_g, pal.text.color());
    painter.galley(Pos2::new(x, rect.top() + 36.0 - hint_g.size().y / 2.0), hint_g, pal.text_dim.color());

    // The goal, one segment per race.
    let gap = 4.0;
    let n = today.goal.max(1);
    let seg_w = (text_w - gap * (n - 1) as f32) / n as f32;
    let y = rect.top() + 50.0;
    for i in 0..n {
        let left = x + i as f32 * (seg_w + gap);
        let seg = Rect::from_min_size(Pos2::new(left, y), Vec2::new(seg_w, 4.0));
        let color = if i < today.races { pal.accent.color() } else { pal.text_dim.alpha(0.25) };
        painter.rect_filled(seg, 2.0, color);
    }
    resp.on_hover_text("Any finished race counts. Change the goal in Settings › Goals.");
}
