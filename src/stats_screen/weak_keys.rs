//! The "Your weak keys" card on the stats page: the keys you miss most over
//! your latest races, as keycaps with their miss rate and trend. The numbers
//! come from `crate::weak_keys`.

use eframe::egui::{self, Align2, Color32, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use egui_phosphor::bold as icon;

use crate::settings::Palette;
use crate::weak_keys::{self as wk, Trend, WeakKey};
use crate::widgets::{self, GlassFrame, size};

const COLS: usize = 4;
const GAP: f32 = 8.0;
const CAP_H: f32 = 46.0;
const LIP: f32 = 4.0;
/// Room under the cap for the miss rate and trend.
const BELOW: f32 = 24.0;

pub(super) fn card(ui: &mut egui::Ui, pal: &Palette, keys: &[WeakKey]) {
    widgets::card(pal).inner_margin(Margin::same(14)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        let note = if keys.is_empty() { String::new() } else { format!("last {} races", wk::WINDOW) };
        super::card_title(ui, pal, icon::KEYBOARD, "Your weak keys", &note);
        if keys.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.add(egui::Label::new(egui::RichText::new("Play a few races to find your weak keys").size(size::SMALL).color(pal.text_dim.color())).wrap());
            });
            return;
        }
        let w = ui.available_width();
        let cell_w = (w - GAP * (COLS - 1) as f32) / COLS as f32;
        let worst = keys.iter().map(|k| k.rate).fold(0.0, f64::max).max(f64::EPSILON);
        for row in keys.chunks(COLS) {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, CAP_H + BELOW), Sense::hover());
            for (i, k) in row.iter().enumerate() {
                let cell = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * (cell_w + GAP), rect.top()), Vec2::new(cell_w, rect.height()));
                paint_key(ui.painter(), pal, cell, k, (k.rate / worst) as f32);
                ui.interact(cell, egui::Id::unique(("weak_key", k.key)), Sense::hover()).on_hover_text(hover(k));
            }
            ui.add_space(GAP);
        }
        // What the arrows mean.
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let cap = |s: String, c: Color32| egui::RichText::new(s).size(size::CAPTION).color(c);
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(cap(icon::ARROW_DOWN_RIGHT.into(), pal.accent.color()));
            ui.label(cap("missing less lately".into(), pal.text_dim.color()));
            ui.add_space(8.0);
            ui.label(cap(icon::ARROW_UP_RIGHT.into(), pal.error.color()));
            ui.label(cap("more".into(), pal.text_dim.color()));
        });
    });
}

/// One key: a raised keycap, its miss rate and trend under it. `heat` is the
/// key's miss rate against the worst one's, 0..1: worse keys glow redder.
fn paint_key(painter: &egui::Painter, pal: &Palette, cell: Rect, k: &WeakKey, heat: f32) {
    let label = wk::label(k.key);
    let wide = label.chars().count() > 1;
    let cap_w = cell.width().min(if wide { 96.0 } else { 56.0 });
    let cap = Rect::from_center_size(Pos2::new(cell.center().x, cell.top() + CAP_H / 2.0), Vec2::new(cap_w, CAP_H));
    let face_color = pal.card.color().lerp_to_gamma(pal.text.color(), 0.14);
    let lip_color = pal.card.color().lerp_to_gamma(Color32::BLACK, 0.45);
    // Shadow, lip, then the face sitting on it, as on the key hints.
    painter.rect_filled(cap.translate(Vec2::new(0.0, 2.0)), 9.0, Color32::from_black_alpha(70));
    painter.rect_filled(cap, 9.0, lip_color);
    let face = Rect::from_min_max(cap.min, Pos2::new(cap.right(), cap.bottom() - LIP));
    painter.rect(face, 9.0, face_color, Stroke::new(1.0, pal.error.alpha(0.15 + 0.55 * heat)), StrokeKind::Inside);
    let font = if wide { FontId::proportional(size::SMALL) } else { FontId::monospace(size::HEADING) };
    painter.text(face.center(), Align2::CENTER_CENTER, label, font, pal.text.color());

    // "12%" and the trend arrow, centered together under the cap.
    let pct = painter.layout_no_wrap(percent(k.rate), FontId::proportional(size::BODY), pal.text.color());
    let (arrow, arrow_color) = match k.trend {
        Trend::Better => (icon::ARROW_DOWN_RIGHT, pal.accent.color()),
        Trend::Worse => (icon::ARROW_UP_RIGHT, pal.error.color()),
        Trend::Same => (icon::MINUS, pal.text_dim.color()),
        Trend::Unknown => ("", pal.text_dim.color()),
    };
    let arrow_g = painter.layout_no_wrap(arrow.to_string(), FontId::proportional(size::CAPTION), arrow_color);
    let gap = if arrow.is_empty() { 0.0 } else { 4.0 };
    let total = pct.size().x + gap + arrow_g.size().x;
    let y = cap.bottom() + BELOW / 2.0;
    let left = cell.center().x - total / 2.0;
    let pct_w = pct.size().x;
    painter.galley(Pos2::new(left, y - pct.size().y / 2.0), pct, pal.text.color());
    painter.galley(Pos2::new(left + pct_w + gap, y - arrow_g.size().y / 2.0), arrow_g, arrow_color);
}

/// "12%", or "4.5%" under 10%.
fn percent(rate: f64) -> String {
    let p = rate * 100.0;
    if p < 10.0 { format!("{p:.1}%") } else { format!("{p:.0}%") }
}

fn hover(k: &WeakKey) -> String {
    let mut s = format!("{}: missed {} of {} ({})", wk::label(k.key), k.missed, k.seen, percent(k.rate));
    match (k.recent, k.before) {
        (Some(r), Some(b)) => s.push_str(&format!("\nLast {} races {}, the races before {}", wk::RECENT, percent(r), percent(b))),
        _ => s.push_str("\nNot enough races yet to show a trend"),
    }
    s
}
