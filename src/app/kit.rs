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
    // Bold icon on its own, no box: dimmer until the row is selected.
    let icon_color = pal.text.color().lerp_to_gamma(pal.accent.color(), t).gamma_multiply(dim * (0.8 + 0.2 * t));
    paint_icon(painter, icon_box, glyph, size::ICON + 3.0, icon_color);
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

/// Button with an icon, a label and its keyboard shortcut. `primary` is the
/// one filled accent button of a page; everything else is a quiet card.
pub(super) fn action_button(ui: &mut egui::Ui, pal: &Palette, glyph: &str, label: &str, key: &str, primary: bool) -> egui::Response {
    let text_color = if primary { pal.background.color() } else { pal.text.color() };
    let galley = ui
        .painter()
        .layout_no_wrap(format!("{glyph}  {label}").trim_end().to_string(), FontId::proportional(size::BODY + 1.0), text_color);
    let key_w = if key.is_empty() { -8.0 } else { widgets::keycaps_width(ui.painter(), key, pal) };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + key_w + 38.0, size::ROW_SMALL + 4.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && ui.is_enabled(), 0.1);
    let painter = ui.painter();
    if primary {
        // Soft glow, then the filled face.
        painter.rect_filled(rect.expand(3.0 + 2.0 * hover), 14.0, pal.accent.alpha(0.10 + 0.08 * hover));
        painter.rect_filled(rect, 11.0, pal.accent.color().lerp_to_gamma(Color32::WHITE, 0.08 * hover));
    } else {
        let fill = pal.card.color().lerp_to_gamma(pal.text.color(), 0.06 + 0.08 * hover);
        painter.rect(rect, 11.0, fill, Stroke::new(1.0, pal.text.alpha(0.07)), StrokeKind::Inside);
    }
    painter.galley(Pos2::new(rect.left() + 16.0, rect.center().y - galley.size().y / 2.0), galley, text_color);
    if !key.is_empty() {
        widgets::keycaps(painter, Pos2::new(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, key, pal, primary);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Makes the hint in `rect` press its key when clicked, if it names just one.
/// Returns how lit its text is, 0..1.
fn hint_button(ui: &egui::Ui, rect: Rect, key: &str, what: &str) -> f32 {
    let Some(press) = crate::nav::hint_key(key) else { return 0.0 };
    let resp = ui.interact(rect.expand2(Vec2::new(4.0, 2.0)), ui.scope_id().with(("hint", key, what)), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        crate::nav::press(ui.ctx(), press);
    }
    hover
}

fn key_hint(ui: &mut egui::Ui, pal: &Palette, key: &str, what: &str) {
    let cap_w = widgets::keycaps_width(ui.painter(), key, pal);
    let g = ui.painter().layout_no_wrap(what.to_string(), FontId::proportional(size::CAPTION), Color32::PLACEHOLDER);
    let gap = ui.spacing().item_spacing.x;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(cap_w + gap + g.size().x, widgets::CAP_H), Sense::hover());
    let lit = hint_button(ui, rect, key, what);
    key_badge(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, key, pal);
    let color = pal.text_dim.color().lerp_to_gamma(pal.text.color(), lit);
    ui.painter().galley(Pos2::new(rect.left() + cap_w + gap, rect.center().y - g.size().y / 2.0), g, color);
}

/// Keys and what they do. Hints of a single key can be clicked too.
pub(super) fn key_hints(ui: &mut egui::Ui, pal: &Palette, hints: &[(&str, &str)]) {
    let r = ui.horizontal_wrapped(|ui| {
        for (key, what) in hints {
            key_hint(ui, pal, key, what);
            ui.add_space(14.0);
        }
    });
    widgets::text_guard(ui, r.response.rect);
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

/// Page header: a small breadcrumb line, the page title (the last crumb),
/// and the Esc destination on the right. Earlier crumbs are clickable;
/// returns the index of the one clicked.
pub(super) fn breadcrumbs(ui: &mut egui::Ui, pal: &Palette, crumbs: &[(&str, &str)], back_hint: &str) -> Option<usize> {
    page_header(ui, pal, crumbs, "", |ui| {
        if !back_hint.is_empty() {
            key_hint(ui, pal, "esc", back_hint);
        }
    })
}

/// The right side of a page header, and how wide it came out (kept under `id`).
fn header_right(ui: &mut egui::Ui, id: egui::Id, right: impl FnOnce(&mut egui::Ui)) {
    let used = ui
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            right(ui);
            let used = ui.min_rect();
            if used.width() > 0.0 {
                widgets::text_guard(ui, used);
            }
            used.width()
        })
        .inner;
    ui.ctx().data_mut(|d| d.insert_temp(id, used.max(0.0)));
}

/// Page header with a status line under the title and `right` (laid out
/// right to left) beside it: a phase stepper, a timer or a chip.
pub(super) fn page_header(
    ui: &mut egui::Ui,
    pal: &Palette,
    crumbs: &[(&str, &str)],
    status: &str,
    right: impl FnOnce(&mut egui::Ui),
) -> Option<usize> {
    let mut clicked = None;
    let narrow = ui.available_width() < size::NARROW;
    let last = crumbs.len() - 1;
    // Crumb line: small, dim; hidden when narrow (the title says where you are).
    if !narrow && crumbs.len() > 1 {
        let crumb_line = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, (glyph, label)) in crumbs[..last].iter().enumerate() {
                let text = if i == 0 { format!("{glyph} {label}") } else { label.to_string() };
                let galley = ui.painter().layout_no_wrap(text, FontId::proportional(size::CRUMB), pal.text_dim.color());
                let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(8.0, 4.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                let color = pal.text_dim.color().lerp_to_gamma(pal.text.color(), hover);
                ui.painter().galley(rect.min + Vec2::new(4.0, 2.0), galley, color);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
                ui.label(egui::RichText::new("›").size(size::CRUMB).color(pal.text_dim.alpha(0.6)));
            }
            ui.label(egui::RichText::new(crumbs[last].1).size(size::CRUMB).color(pal.text_dim.color()));
        });
        widgets::text_guard(ui, crumb_line.response.rect);
    }
    let (glyph, title) = crumbs[last];
    let right_id = egui::Id::unique(("header_right", title));
    let mut right = Some(right);
    ui.horizontal(|ui| {
        let title_size = if narrow { size::TITLE } else { size::PAGE_TITLE };
        let glyph_r = ui.label(egui::RichText::new(glyph).size(title_size).color(pal.accent.color())).rect;
        ui.add_space(4.0);
        // What's on the right moves to a line of its own when the title
        // wouldn't fit beside it.
        let right_w = ui.ctx().data(|d| d.get_temp::<f32>(right_id)).unwrap_or(0.0);
        let full = ui.painter().layout_no_wrap(title.to_string(), FontId::proportional(title_size), pal.text.color()).size().x;
        let beside = right_w == 0.0 || full + right_w + 16.0 <= ui.available_width();
        let max = if beside { (ui.available_width() - right_w - 16.0).max(60.0) } else { ui.available_width() };
        let g = widgets::elided(ui.painter(), title, FontId::proportional(title_size), pal.text.color(), max);
        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        ui.painter().galley(r.min, g, pal.text.color());
        widgets::text_guard(ui, glyph_r.union(r));
        if beside && let Some(right) = right.take() {
            header_right(ui, right_id, right);
        }
    });
    if let Some(right) = right.take() {
        ui.add_space(4.0);
        ui.horizontal(|ui| header_right(ui, right_id, right));
        ui.add_space(4.0);
    }
    if !status.is_empty() {
        let g = widgets::elided(ui.painter(), status, FontId::proportional(size::SMALL), pal.text_dim.color(), ui.available_width());
        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        ui.painter().galley(r.min, g, pal.text_dim.color());
        widgets::text_guard(ui, r);
    }
    ui.add_space(14.0);
    clicked
}

/// Height of the pinned action bar at the bottom of a page.
pub(super) const BAR_H: f32 = 60.0;

/// What a page's action bar holds, left to right.
#[derive(Default)]
pub(super) struct Bar<'a> {
    /// Quiet back / leave on the far left: (glyph, label, key). Leaving
    /// (a sign-out glyph) is drawn in the error color.
    pub(super) back: Option<(&'a str, &'a str, &'a str)>,
    /// Other quiet actions after it.
    pub(super) secondary: Vec<(&'a str, &'a str, &'a str)>,
    /// Keys without a button.
    pub(super) hints: Vec<(&'a str, &'a str)>,
    /// A line next to the primary button ("Round 2 starts by itself").
    pub(super) status: String,
    /// The one filled button.
    pub(super) primary: Option<(&'a str, &'a str, &'a str)>,
    /// Draw the primary as a normal (unfilled) button: the page's main
    /// action isn't one you'd take by default.
    pub(super) quiet_primary: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum BarHit {
    Back,
    Secondary(usize),
    Primary,
}

/// Splits the page: `body` gets everything above the action bar, which is
/// pinned to the bottom. Returns which bar button was clicked.
pub(super) fn page_with_bar(ui: &mut egui::Ui, pal: &Palette, bar: &Bar, body: impl FnOnce(&mut egui::Ui)) -> Option<BarHit> {
    let avail = ui.available_rect_before_wrap();
    let body_rect = Rect::from_min_max(avail.min, Pos2::new(avail.right(), (avail.bottom() - BAR_H).max(avail.top())));
    ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), body);
    let bar_rect = Rect::from_min_max(Pos2::new(avail.left(), avail.bottom() - BAR_H), avail.max);
    let hit = ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| action_bar(ui, pal, bar)).inner;
    ui.allocate_rect(avail, Sense::hover());
    hit
}

/// A quiet button: icon, label and keycaps, no fill until hovered.
fn quiet_button(ui: &mut egui::Ui, pal: &Palette, glyph: &str, label: &str, key: &str, danger: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(size::BODY + 1.0), pal.text_dim.color());
    let key_w = if key.is_empty() { 0.0 } else { widgets::keycaps_width(ui.painter(), key, pal) + 10.0 };
    // Icon-only buttons need no gap after a name.
    let pad = if label.is_empty() { 32.0 } else { 44.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + key_w + pad, size::ROW_SMALL), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    let painter = ui.painter();
    if danger {
        // Leaving: outlined in red, so it's plain that x leaves.
        painter.rect(rect, 10.0, pal.error.alpha(0.08 + 0.08 * hover), Stroke::new(1.0, pal.error.alpha(0.45 + 0.3 * hover)), StrokeKind::Inside);
    } else if hover > 0.0 {
        painter.rect_filled(rect, 10.0, pal.text.alpha(0.05 * hover));
    }
    let icon_color = if danger { pal.error.color() } else { pal.text_dim.color() };
    paint_icon(painter, Rect::from_center_size(Pos2::new(rect.left() + 16.0, rect.center().y), Vec2::splat(20.0)), glyph, size::ICON, icon_color);
    let color = if danger { pal.error.color().lerp_to_gamma(pal.text.color(), 0.35 + 0.4 * hover) } else { pal.text_dim.color().lerp_to_gamma(pal.text.color(), hover) };
    painter.galley(Pos2::new(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0), galley, color);
    if !key.is_empty() {
        widgets::keycaps(painter, Pos2::new(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, key, pal, false);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn action_bar(ui: &mut egui::Ui, pal: &Palette, bar: &Bar) -> Option<BarHit> {
    let mut hit = None;
    let rect = ui.max_rect();
    let narrow = rect.width() < size::NARROW;
    // Barely room for icons: names move to tooltips.
    let tiny = rect.width() < 520.0;
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if let Some((glyph, label, key)) = bar.back {
            let danger = glyph == icon::SIGN_OUT;
            let mut button = quiet_button(ui, pal, glyph, if tiny { "" } else { label }, key, danger);
            if tiny {
                button = button.on_hover_text(label);
            }
            if button.clicked() {
                hit = Some(BarHit::Back);
            }
        }
        for (i, (glyph, label, key)) in bar.secondary.iter().enumerate() {
            let mut button = quiet_button(ui, pal, glyph, if narrow { "" } else { label }, key, false);
            if narrow {
                button = button.on_hover_text(*label);
            }
            if button.clicked() {
                hit = Some(BarHit::Secondary(i));
            }
        }
        // Right side: the primary button, then the status before it.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some((glyph, label, key)) = bar.primary
                && action_button(ui, pal, glyph, label, key, !bar.quiet_primary).clicked()
            {
                hit = Some(BarHit::Primary);
            }
            ui.add_space(8.0);
            let room = ui.available_width();
            if !bar.status.is_empty() && room > 160.0 {
                let g = widgets::elided(ui.painter(), &bar.status, FontId::proportional(size::SMALL), pal.text_dim.color(), (room * 0.5).min(280.0));
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, pal.text_dim.color());
                widgets::text_guard(ui, r);
            }
            // Hints fill what's left, from the left edge, if they fit.
            let left = ui.available_rect_before_wrap();
            let mut x = left.left() + 12.0;
            let start = x;
            let painter = ui.painter().clone();
            let painter = &painter;
            for (key, what) in &bar.hints {
                let kw = widgets::keycaps_width(painter, key, pal);
                let g = painter.layout_no_wrap(what.to_string(), FontId::proportional(size::CAPTION), Color32::PLACEHOLDER);
                if x + kw + 6.0 + g.size().x > left.right() - 8.0 {
                    break;
                }
                let w = kw + 6.0 + g.size().x;
                let rect = Rect::from_min_size(Pos2::new(x, left.center().y - widgets::CAP_H / 2.0), Vec2::new(w, widgets::CAP_H));
                let lit = hint_button(ui, rect, key, what);
                key_badge(painter, Pos2::new(x, left.center().y), Align2::LEFT_CENTER, key, pal);
                painter.galley(Pos2::new(x + kw + 6.0, left.center().y - g.size().y / 2.0), g, pal.text_dim.color().lerp_to_gamma(pal.text.color(), lit));
                x += w + 16.0;
            }
            if x > start {
                let c = left.center().y;
                widgets::text_guard(ui, Rect::from_min_max(Pos2::new(start, c - 11.0), Pos2::new(x - 16.0, c + 11.0)));
            }
        });
    });
    hit
}

/// Steps of a cycle as pills (Vote · Round 1 · 2 · 3), the current one filled.
pub(super) fn phase_stepper(ui: &mut egui::Ui, pal: &Palette, steps: &[String], current: usize) {
    // Laid out right to left by the caller's layout, so draw in reverse.
    for (i, step) in steps.iter().enumerate().rev() {
        let on = i == current;
        let done = i < current;
        let color = if on { pal.background.color() } else if done { pal.text.color() } else { pal.text_dim.color() };
        let g = ui.painter().layout_no_wrap(step.clone(), FontId::proportional(size::CAPTION), color);
        let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 18.0, 24.0), Sense::hover());
        if on {
            ui.painter().rect_filled(r, 12.0, pal.accent.color());
        } else {
            ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0, pal.text_dim.alpha(if done { 0.6 } else { 0.3 })), StrokeKind::Inside);
        }
        ui.painter().galley(r.center() - g.size() / 2.0, g, color);
        if i > 0 {
            let (l, _) = ui.allocate_exact_size(Vec2::new(10.0, 24.0), Sense::hover());
            ui.painter().line_segment([l.left_center(), l.right_center()], Stroke::new(1.0, pal.text_dim.alpha(0.4)));
        }
    }
}

/// A small header chip (icon + text); clickable.
pub(super) fn header_chip(ui: &mut egui::Ui, pal: &Palette, glyph: &str, text: &str, key: &str) -> egui::Response {
    let g = ui.painter().layout_no_wrap(format!("{glyph}  {text}"), FontId::proportional(size::SMALL), pal.text.color());
    let kw = if key.is_empty() { 0.0 } else { widgets::keycaps_width(ui.painter(), key, pal) + 8.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + kw + 22.0, 30.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    ui.painter().rect(r, 15.0, pal.card.color().lerp_to_gamma(pal.text.color(), 0.05 + 0.06 * hover), Stroke::new(1.0, pal.text.alpha(0.08)), StrokeKind::Inside);
    ui.painter().galley(Pos2::new(r.left() + 11.0, r.center().y - g.size().y / 2.0), g, pal.text.color());
    if !key.is_empty() {
        key_badge(ui.painter(), Pos2::new(r.right() - 9.0, r.center().y), Align2::RIGHT_CENTER, key, pal);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One row design for a player in every list: optional place column,
/// picture with level badge, name with tags, a dim status line, and a
/// value (with unit) and a trailing icon on the right.
pub(super) struct PlayerRow<'a> {
    pub(super) id: u64,
    pub(super) name: &'a str,
    pub(super) avatar: Option<egui::TextureId>,
    pub(super) level: Option<u32>,
    /// Left column, e.g. "1st".
    pub(super) lead: Option<String>,
    /// Small pills after the name: (text, highlighted).
    pub(super) tags: Vec<(String, bool)>,
    pub(super) status: Option<String>,
    pub(super) value: Option<(String, &'a str)>,
    pub(super) trailing: Option<&'a str>,
    /// A thin progress bar under the name (0..1), e.g. live race progress.
    pub(super) bar: Option<(f32, Color32)>,
    pub(super) selected: bool,
    pub(super) you: bool,
    /// Left the race or lobby: dimmed with an X.
    pub(super) gone: bool,
    /// Buttons shown on the right while the row is selected: (glyph, label, key).
    pub(super) actions: Vec<(&'a str, &'a str, &'a str)>,
    /// Row height (default 52).
    pub(super) height: f32,
    /// Extra right-aligned columns after the value (accuracy, time...).
    pub(super) cols: Vec<String>,
}

impl Default for PlayerRow<'_> {
    fn default() -> Self {
        Self { id: 0, name: "", avatar: None, level: None, lead: None, tags: Vec::new(), status: None, value: None, trailing: None, bar: None, selected: false, you: false, gone: false, actions: Vec::new(), height: 0.0, cols: Vec::new() }
    }
}

/// What happened on a player row: the row itself, or one of its actions.
pub(super) struct RowHit {
    pub(super) row: egui::Response,
    pub(super) action: Option<usize>,
}

pub(super) fn player_row(ui: &mut egui::Ui, pal: &Palette, r: &PlayerRow) -> RowHit {
    let height = if r.height > 0.0 { r.height } else if r.status.is_some() || r.bar.is_some() { 52.0 } else { 46.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool_with_time(egui::Id::unique(("player_row_sel", r.id, r.name)), r.selected, 0.12);
    let hover = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    let mut painter = ui.painter().clone();
    if r.you {
        painter.rect_filled(rect, 10.0, pal.accent.alpha(0.07));
    }
    widgets::highlight(&painter, rect, 10.0, hover, t, pal);
    if r.gone {
        painter.set_opacity(0.4);
    }
    let mut x = rect.left() + 10.0;
    if let Some(lead) = &r.lead {
        let color = if lead == "1st" { pal.accent.color() } else { pal.text_dim.color() };
        painter.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, lead, FontId::proportional(size::BODY), color);
        x += 38.0;
    }
    let av = Rect::from_min_size(Pos2::new(x, rect.center().y - 17.0), Vec2::splat(34.0));
    match r.avatar {
        Some(tex) => widgets::avatar_image(&painter, av, tex),
        None => {
            let initials: String = r.name.chars().take(2).collect::<String>().to_uppercase();
            widgets::avatar(&painter, av, &initials, pal, (r.id % 3) as usize);
        }
    }
    if let Some(level) = r.level {
        widgets::level_badge(&painter, av, level, pal);
    }
    if r.gone {
        super::racer_rows::crossed_out(ui.painter(), av, pal);
    }
    let tx = av.right() + 14.0;
    // Right side first, so the name knows how much room it has.
    let mut right = rect.right() - 12.0;
    let mut action = None;
    if r.selected && !r.actions.is_empty() {
        for (i, (glyph, label, key)) in r.actions.iter().enumerate().rev() {
            let narrow = rect.width() < 560.0;
            let w = small_button_width(ui.painter(), pal, if narrow { "" } else { label }, key);
            let b = Rect::from_min_size(Pos2::new(right - w, rect.center().y - 16.0), Vec2::new(w, 32.0));
            if b.left() < av.right() + 70.0 {
                break;
            }
            if small_button(ui, b, pal, glyph, if narrow { "" } else { label }, key, i).clicked() {
                action = Some(i);
            }
            right = b.left() - 6.0;
        }
        right -= 6.0;
    }
    for col in r.cols.iter().rev() {
        painter.text(Pos2::new(right, rect.center().y), Align2::RIGHT_CENTER, col, FontId::proportional(size::BODY), pal.text.color());
        right -= 76.0;
    }
    if let Some(glyph) = r.trailing {
        paint_icon(&painter, Rect::from_center_size(Pos2::new(right - 10.0, rect.center().y), Vec2::splat(20.0)), glyph, size::ICON, pal.accent.color());
        right -= 30.0;
    }
    if let Some((value, unit)) = &r.value {
        let u = painter.text(Pos2::new(right, rect.center().y + 1.0), Align2::RIGHT_CENTER, *unit, FontId::proportional(size::CAPTION), pal.text_dim.color());
        let v = painter.text(Pos2::new(u.left() - 5.0, rect.center().y), Align2::RIGHT_CENTER, value, FontId::proportional(size::LABEL + 2.0), pal.text.color());
        right = v.left() - 12.0;
    }
    let name_y = if r.status.is_some() || r.bar.is_some() { rect.center().y - 9.0 } else { rect.center().y };
    let name_g = widgets::elided(&painter, r.name, FontId::proportional(size::LABEL), pal.text.color(), (right - tx).max(30.0));
    let name_r = Rect::from_min_size(Pos2::new(tx, name_y - name_g.size().y / 2.0), name_g.size());
    painter.galley(name_r.min, name_g, pal.text.color());
    let mut tag_x = name_r.right() + 8.0;
    for (text, strong) in &r.tags {
        let g = painter.layout_no_wrap(text.clone(), FontId::proportional(size::CAPTION - 1.0), if *strong { pal.accent.color() } else { pal.text_dim.color() });
        let tr = Rect::from_min_size(Pos2::new(tag_x, name_y - 9.0), Vec2::new(g.size().x + 12.0, 18.0));
        if tr.right() > right {
            break;
        }
        let fill = if *strong { pal.accent.alpha(0.14) } else { pal.text.alpha(0.06) };
        painter.rect_filled(tr, 6.0, fill);
        painter.galley(tr.center() - g.size() / 2.0, g, pal.text.color());
        tag_x = tr.right() + 6.0;
    }
    if let Some(status) = &r.status {
        let g = widgets::elided(&painter, status, FontId::proportional(size::CAPTION), pal.text_dim.color(), (right - tx).max(30.0));
        painter.galley(Pos2::new(tx, rect.center().y + 3.0), g, pal.text_dim.color());
    } else if let Some((p, color)) = r.bar {
        let track = Rect::from_min_max(Pos2::new(tx, rect.center().y + 8.0), Pos2::new(right, rect.center().y + 12.0));
        painter.rect_filled(track, 2.0, pal.text.alpha(0.07));
        painter.rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * p.clamp(0.0, 1.0), track.height())), 2.0, color);
    }
    RowHit { row: resp.on_hover_cursor(egui::CursorIcon::PointingHand), action }
}

fn small_button_width(painter: &egui::Painter, pal: &Palette, label: &str, key: &str) -> f32 {
    let g = painter.layout_no_wrap(label.to_string(), FontId::proportional(size::SMALL), pal.text.color());
    let text = if label.is_empty() { 0.0 } else { g.size().x + 8.0 };
    34.0 + text + widgets::keycaps_width(painter, key, pal)
}

/// A compact button in a row: icon, label, keycap.
fn small_button(ui: &mut egui::Ui, rect: Rect, pal: &Palette, glyph: &str, label: &str, key: &str, salt: usize) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::unique(("small_button", salt, rect.min.y as i32)), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    let painter = ui.painter();
    painter.rect(rect, 9.0, pal.card.color().lerp_to_gamma(pal.text.color(), 0.06 + 0.08 * hover), Stroke::new(1.0, pal.text.alpha(0.08)), StrokeKind::Inside);
    let danger = glyph == icon::X || glyph == icon::USER_MINUS;
    paint_icon(painter, Rect::from_center_size(Pos2::new(rect.left() + 16.0, rect.center().y), Vec2::splat(18.0)), glyph, size::BODY, if danger { pal.error.color() } else { pal.text.color() });
    if !label.is_empty() {
        painter.text(Pos2::new(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(size::SMALL), pal.text.color());
    }
    widgets::keycaps(painter, Pos2::new(rect.right() - 7.0, rect.center().y), Align2::RIGHT_CENTER, key, pal, false);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A dialog: a scrim over the page and a centered card with a title and an
/// esc cap. Returns true when the scrim was clicked (close it).
/// `footer` sits under the scrolling body and never scrolls away.
#[allow(clippy::too_many_arguments)]
pub(super) fn dialog(
    ctx: &egui::Context,
    pal: &Palette,
    id: &str,
    glyph: &str,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut egui::Ui),
    footer: impl FnOnce(&mut egui::Ui),
) -> bool {
    let screen = ctx.content_rect();
    let mut closed = false;
    egui::Area::new(egui::Id::unique(("dialog", id)))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let scrim = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
            let w = width.min(screen.width() - 32.0);
            let h_id = egui::Id::unique(("dialog_h", id));
            let last_h = ctx.data(|d| d.get_temp::<f32>(h_id)).unwrap_or(300.0);
            let top = (screen.center().y - last_h / 2.0).max(screen.top() + 24.0);
            let card_rect = Rect::from_min_size(Pos2::new(screen.center().x - w / 2.0, top), Vec2::new(w, screen.bottom() - top - 24.0));
            let inner = ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                widgets::card(pal).fill(pal.card.color()).inner_margin(Margin::same(22)).show(ui, |ui| {
                    ui.set_width(w - 44.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(glyph).size(size::TITLE).color(pal.accent.color()));
                        let close_w = widgets::keycaps_width(ui.painter(), "esc", pal) + 60.0;
                        let g = widgets::elided(ui.painter(), title, FontId::proportional(size::TITLE), pal.text.color(), (ui.available_width() - close_w).max(40.0));
                        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(r.min, g, pal.text.color());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("close").size(size::CAPTION).color(pal.text_dim.color()));
                            let kw = widgets::keycaps_width(ui.painter(), "esc", pal);
                            let (r, _) = ui.allocate_exact_size(Vec2::new(kw, widgets::CAP_H), Sense::hover());
                            key_badge(ui.painter(), r.right_center(), Align2::RIGHT_CENTER, "esc", pal);
                        });
                    });
                    ui.add_space(14.0);
                    let foot_id = egui::Id::unique(("dialog_foot", id));
                    let foot_h = ctx.data(|d| d.get_temp::<f32>(foot_id)).unwrap_or(0.0);
                    let max_h = (card_rect.height() - 110.0 - foot_h).max(120.0);
                    egui::ScrollArea::vertical().id_salt(("dialog_scroll", id)).max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                        // Room for focus outlines, which the scroll area would clip.
                        egui::Frame::new().inner_margin(Margin::symmetric(4, 4)).show(ui, body);
                    });
                    let top = ui.cursor().top();
                    footer(ui);
                    let h = ui.cursor().top() - top;
                    ctx.data_mut(|d| d.insert_temp(foot_id, h));
                })
            });
            let h = inner.response.rect.height();
            ctx.data_mut(|d| d.insert_temp(h_id, h));
            if scrim.clicked() && !inner.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default()) {
                closed = true;
            }
        });
    closed
}

/// Cursor at a char index that sits on the next row when it falls on a wrap.
pub(super) fn next_row_cursor(index: usize) -> CCursor {
    let mut c = CCursor::new(index);
    c.prefer_next_row = true;
    c
}

/// A segmented control: choices side by side, the chosen one raised with an
/// accent underline. Never looks like a button. Returns a clicked index.
pub(super) fn segmented(ui: &mut egui::Ui, pal: &Palette, items: &[&str], selected: usize, focused: bool) -> Option<usize> {
    let mut out = None;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
    if focused {
        ui.scroll_to_rect(rect, None);
    }
    let stroke = if focused { Stroke::new(1.5, pal.accent.color()) } else { Stroke::new(1.0, pal.text.alpha(0.08)) };
    ui.painter().rect(rect, 11.0, pal.background.alpha(0.4), stroke, StrokeKind::Inside);
    let w = (rect.width() - 8.0) / items.len() as f32;
    for (i, label) in items.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left() + 4.0 + w * i as f32, rect.top() + 4.0), Vec2::new(w, rect.height() - 8.0));
        let resp = ui.interact(r, egui::Id::unique(("segmented", items[0], i)), Sense::click());
        let on = i == selected;
        if on {
            ui.painter().rect_filled(r, 8.0, pal.text.alpha(0.08));
            let u = Rect::from_min_max(Pos2::new(r.left() + 10.0, r.bottom() - 2.0), Pos2::new(r.right() - 10.0, r.bottom()));
            ui.painter().rect_filled(u, 1.0, pal.accent.color());
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 8.0, pal.text.alpha(0.04));
        }
        let color = if on { pal.text.color() } else { pal.text_dim.color() };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, FontId::proportional(size::BODY), color);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out = Some(i);
        }
    }
    out
}
