//! Small UI pieces shared by the screens.

use super::*;

/// Lays out `add` in a column of at most `max_width`, centered.
pub(super) fn centered(ui: &mut egui::Ui, max_width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width().min(max_width);
    let side = ((ui.available_width() - width) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui);
        });
    });
}

/// A row in the home card: icon box, label, one-line hint and key badge.
/// `lock` shows a small icon in place of the badge for items that can't be used yet.
#[allow(clippy::too_many_arguments)]
pub(super) fn list_row(
    ui: &mut egui::Ui,
    pal: &Palette,
    glyph: &str,
    label: &str,
    hint: &str,
    key: Option<&str>,
    lock: Option<&str>,
    selected: bool,
    blocked: bool,
) -> egui::Response {
    let sense = if blocked { Sense::hover() } else { Sense::click() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW), sense);
    let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("list_row", label)), selected && !blocked, 0.15);
    let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("list_row_hover", label)), resp.hovered() && !blocked, 0.1);
    let painter = ui.painter();
    widgets::highlight(painter, rect, size::RADIUS, hover, t, pal);
    let dim = if blocked { 0.35 } else if lock.is_some() { 0.55 } else { 1.0 };
    let icon_box = Rect::from_center_size(Pos2::new(rect.left() + 30.0, rect.center().y), Vec2::splat(36.0));
    painter.rect_filled(icon_box, 10.0, pal.accent.alpha((0.10 + 0.12 * t) * dim));
    let icon_color = pal.accent.color().lerp_to_gamma(pal.text.color(), 0.2 * (1.0 - t)).gamma_multiply(dim);
    paint_icon(painter, icon_box, glyph, size::ICON, icon_color);
    if blocked {
        lock_corner(painter, icon_box.left_top(), pal);
    }

    // Right side: key badge, then (if locked) a lock icon before it.
    let mut right = rect.right() - 12.0;
    if let Some(k) = key {
        let badge = key_badge(painter, Pos2::new(right, rect.center().y), Align2::RIGHT_CENTER, k, pal);
        right = badge.left() - 8.0;
    }
    if let Some(l) = lock {
        let r = Rect::from_min_max(Pos2::new(right - 18.0, rect.top()), Pos2::new(right, rect.bottom()));
        paint_icon(painter, r, l, size::BODY, pal.text_dim.color());
        right = r.left() - 6.0;
    }

    let x = icon_box.right() + 14.0 + 4.0 * t;
    let text_w = right - x - 6.0;
    let label_g = widgets::elided(painter, label, FontId::proportional(size::LABEL), pal.text.color().gamma_multiply(dim.max(0.75)), text_w);
    let hint_g = widgets::elided(painter, hint, FontId::proportional(size::SMALL), pal.text_dim.color(), text_w);
    painter.galley(Pos2::new(x, rect.top() + 19.0 - label_g.size().y / 2.0), label_g, pal.text.color());
    painter.galley(Pos2::new(x, rect.top() + 38.0 - hint_g.size().y / 2.0), hint_g, pal.text_dim.color());
    if blocked { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) }
}

/// Small lock badge centred on `corner`: blocked by your squad status.
pub(super) fn lock_corner(painter: &egui::Painter, corner: Pos2, pal: &Palette) {
    let r = Rect::from_center_size(corner + Vec2::splat(2.0), Vec2::splat(20.0));
    painter.rect(r, 6.0, pal.card.color(), Stroke::new(1.0, pal.text_dim.alpha(0.6)), StrokeKind::Inside);
    paint_icon(painter, r, icon::LOCK_SIMPLE, 12.0, pal.text.color());
}

/// Button with an icon, a label and its keyboard shortcut.
pub(super) fn action_button(ui: &mut egui::Ui, pal: &Palette, glyph: &str, label: &str, key: &str, primary: bool) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(format!("{glyph}  {label}"), FontId::proportional(size::BODY + 1.0), pal.text.color());
    let key_w = if key.is_empty() { -8.0 } else { key.chars().count() as f32 * 7.0 + 14.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + key_w + 36.0, size::ROW_SMALL), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && ui.is_enabled(), 0.1);
    let fill = if primary {
        pal.accent.alpha(0.22 + 0.15 * hover)
    } else {
        pal.card.color().lerp_to_gamma(pal.text.color(), 0.06 + 0.08 * hover)
    };
    let stroke = if primary { Stroke::new(1.0, pal.accent.alpha(0.6)) } else { Stroke::new(1.0, pal.text.alpha(0.06)) };
    ui.painter().rect(rect, 10.0, fill, stroke, StrokeKind::Inside);
    widgets::focus_ring(ui.painter(), rect, 10.0, hover, pal);
    ui.painter().galley(Pos2::new(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0), galley, pal.text.color());
    if !key.is_empty() {
        key_badge(ui.painter(), Pos2::new(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, key, pal);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Key legend with icons; each item is also clickable. Returns the clicked one.
pub(super) fn icon_legend(ui: &mut egui::Ui, pal: &Palette, items: &[(&str, &str, &str)]) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, (key, glyph, label)) in items.iter().enumerate() {
            let text = ui.painter().layout_no_wrap(format!("{glyph}  {label}"), FontId::proportional(size::SMALL), pal.text_dim.color());
            let key_w = key.chars().count() as f32 * 7.0 + 14.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(key_w + 8.0 + text.size().x + 16.0, 28.0), Sense::click());
            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
            widgets::highlight(ui.painter(), rect, 8.0, hover, 0.0, pal);
            key_badge(ui.painter(), Pos2::new(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, key, pal);
            let color = pal.text_dim.color().lerp_to_gamma(pal.text.color(), hover);
            ui.painter().galley(Pos2::new(rect.left() + 8.0 + key_w + 6.0, rect.center().y - text.size().y / 2.0), text, color);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

pub(super) fn key_hints(ui: &mut egui::Ui, pal: &Palette, hints: &[(&str, &str)]) {
    ui.horizontal_wrapped(|ui| {
        for (key, what) in hints {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(key.chars().count() as f32 * 7.0 + 14.0, 20.0), Sense::hover());
            key_badge(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, key, pal);
            ui.label(egui::RichText::new(*what).size(size::CAPTION).color(pal.text_dim.color()));
            ui.add_space(14.0);
        }
    });
}

pub(super) fn format_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// 0-based index for the number keys 1..9.
pub(super) fn number_index(key: egui::Key) -> Option<usize> {
    use egui::Key::*;
    [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9].iter().position(|k| *k == key)
}

/// Large breadcrumb trail above a screen's content. Earlier crumbs are
/// clickable; returns the index of the one clicked.
pub(super) fn breadcrumbs(ui: &mut egui::Ui, pal: &Palette, crumbs: &[(&str, &str)], back_hint: &str) -> Option<usize> {
    let mut clicked = None;
    let last = crumbs.len() - 1;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (i, (glyph, label)) in crumbs.iter().enumerate() {
            if i > 0 {
                ui.label(egui::RichText::new(icon::CARET_RIGHT).size(size::CRUMB * 0.7).color(pal.text_dim.alpha(0.6)));
            }
            if i == last {
                ui.label(egui::RichText::new(*glyph).size(size::CRUMB).color(pal.accent.color()));
                ui.label(egui::RichText::new(*label).size(size::CRUMB).strong().color(pal.text.color()));
            } else {
                let text = format!("{glyph} {label}");
                let galley = ui.painter().layout_no_wrap(text, FontId::proportional(size::CRUMB), pal.text_dim.color());
                let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(16.0, 10.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                widgets::highlight(ui.painter(), rect, size::RADIUS, hover, 0.0, pal);
                let color = pal.text_dim.color().lerp_to_gamma(pal.text.color(), hover);
                ui.painter().galley(rect.min + Vec2::new(8.0, 5.0), galley, color);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(back_hint).size(size::CAPTION).color(pal.text_dim.color()));
            let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 20.0), Sense::hover());
            key_badge(ui.painter(), rect.right_center(), Align2::RIGHT_CENTER, "esc", pal);
        });
    });
    clicked
}

/// Cursor at a char index that sits on the next row when it falls on a wrap.
pub(super) fn next_row_cursor(index: usize) -> CCursor {
    let mut c = CCursor::new(index);
    c.prefer_next_row = true;
    c
}
