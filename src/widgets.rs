//! Small custom-painted widgets shared by the screens.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Vec2,
};
use egui_phosphor::bold as icon;
use egui_plot::{HLine, Line, Plot, PlotPoints};

use crate::settings::Palette;

/// One type and spacing scale for the whole app, so sizes stay consistent.
pub mod size {
    /// Hints, key badges, small labels.
    pub const CAPTION: f32 = 12.0;
    /// Descriptions and secondary text.
    pub const SMALL: f32 = 13.0;
    /// Body text and values.
    pub const BODY: f32 = 14.0;
    /// Item labels (menu entries, options).
    pub const LABEL: f32 = 16.0;
    /// Section headings inside cards.
    pub const HEADING: f32 = 18.0;
    /// Screen and card titles.
    pub const TITLE: f32 = 22.0;
    /// Breadcrumb trail above a page title.
    pub const CRUMB: f32 = 13.0;
    /// Page titles.
    pub const PAGE_TITLE: f32 = 28.0;
    /// Below this width pages stack their side panel (one breakpoint for all).
    pub const NARROW: f32 = 860.0;
    /// Side panel width on wide pages.
    pub const SIDE: f32 = 340.0;
    /// Big numbers.
    pub const DISPLAY: f32 = 38.0;
    /// Icons next to labels.
    pub const ICON: f32 = 18.0;
    /// Height of list rows (menus, options, modes, categories).
    pub const ROW: f32 = 56.0;
    /// Height of compact rows (sidebar entries, buttons).
    pub const ROW_SMALL: f32 = 40.0;
    /// Corner radius of interactive items.
    pub const RADIUS: f32 = 12.0;
    /// Corner radius of cards.
    pub const CARD_RADIUS: u8 = 16;
}

/// True on the frame the pointer moves onto `resp` (for the hover sound).
pub fn hover_started(ctx: &egui::Context, resp: &Response) -> bool {
    let key = egui::Id::unique("typefever_last_hovered");
    let moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO);
    if resp.hovered() && moved {
        let last = ctx.data(|d| d.get_temp::<egui::Id>(key));
        if last != Some(resp.id) {
            ctx.data_mut(|d| d.insert_temp(key, resp.id));
            return true;
        }
    }
    false
}

/// Single-line text that ends in "…" if it doesn't fit in `max_width`.
pub fn elided(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(10.0));
    painter.layout_job(job)
}

/// A frosted-glass card: the background shows through, softened. Draw it
/// with `.show_glass(ui, ...)` so the background knows where to blur.
pub fn card(pal: &Palette) -> Frame {
    Frame::new()
        .fill(pal.card.alpha(GLASS_FILL))
        .stroke(Stroke::new(1.0, pal.text.alpha(0.09)))
        .corner_radius(CornerRadius::same(size::CARD_RADIUS))
}

/// How opaque glass cards are (the blur does the rest).
pub const GLASS_FILL: f32 = 0.6;

fn glass_id() -> egui::Id {
    egui::Id::unique("glass_panes")
}

/// Marks `rect` (rounded by `radius`) as glass: the background blurs behind
/// it from the next frame on. Clipped to what's visible.
pub fn glass(ui: &egui::Ui, rect: Rect, radius: f32) {
    let rect = rect.intersect(ui.clip_rect());
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let opacity = ui.opacity();
    ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<(Rect, f32, f32)>>(glass_id()).push((rect, radius, opacity)));
}

/// The glass panes marked last frame (rect, radius, opacity); clears the list.
pub fn take_glass(ctx: &egui::Context) -> Vec<(Rect, f32, f32)> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Vec<(Rect, f32, f32)>>(glass_id())))
}

fn guard_id() -> egui::Id {
    egui::Id::unique("text_guards")
}

/// Marks text drawn straight on the background: from the next frame on, the
/// background lays a soft halo in its own color behind `rect`, so the lines
/// can't burn through. Cards don't need it (they're glass).
pub fn text_guard(ui: &egui::Ui, rect: Rect) {
    let rect = rect.intersect(ui.clip_rect());
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let opacity = ui.opacity();
    ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<(Rect, f32)>>(guard_id()).push((rect, opacity)));
}

/// The text guards marked last frame (rect, opacity); clears the list.
pub fn take_guards(ctx: &egui::Context) -> Vec<(Rect, f32)> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Vec<(Rect, f32)>>(guard_id())))
}

/// A glass pane drawn with the painter: fill, edge and a faint top sheen.
pub fn paint_glass(ui: &egui::Ui, rect: Rect, radius: f32, pal: &Palette) {
    glass(ui, rect, radius);
    let painter = ui.painter();
    painter.rect(rect, radius, pal.card.alpha(GLASS_FILL), Stroke::new(1.0, pal.text.alpha(0.09)), StrokeKind::Inside);
    sheen(painter, rect, radius, pal);
}

/// Light catching the top edge of a glass pane.
fn sheen(painter: &egui::Painter, rect: Rect, radius: f32, pal: &Palette) {
    let r = radius.min(rect.height() / 2.0);
    let top = Rect::from_min_max(Pos2::new(rect.left() + r, rect.top() + 0.5), Pos2::new(rect.right() - r, rect.top() + 1.5));
    painter.rect_filled(top, 0.0, pal.text.alpha(0.07));
}

/// Frames that are glass: `.show_glass` instead of `.show`.
pub trait GlassFrame {
    fn show_glass<R>(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R>;
}

impl GlassFrame for Frame {
    fn show_glass<R>(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
        let radius = self.corner_radius.nw as f32;
        let r = self.show(ui, add);
        glass(ui, r.response.rect, radius);
        let edge = ui.visuals().text_color().gamma_multiply(0.07);
        let rect = r.response.rect;
        let rr = radius.min(rect.height() / 2.0);
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(rect.left() + rr, rect.top() + 0.5), Pos2::new(rect.right() - rr, rect.top() + 1.5)), 0.0, edge);
        r
    }
}

/// Draws `glyph` centered in `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, glyph: &str, size: f32, color: Color32) {
    painter.text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(size), color);
}

/// Small keyboard-key badge, e.g. `r` or `ctrl ,`.
pub fn key_badge(painter: &egui::Painter, pos: Pos2, align: Align2, key: &str, pal: &Palette) -> Rect {
    keycaps(painter, pos, align, key, pal, false)
}

/// Height of a keycap, lip included.
pub const CAP_H: f32 = 20.0;
const CAP_LIP: f32 = 3.0;

/// One cap's label: a word or a Phosphor glyph, and how wide the cap is.
fn cap_label(token: &str) -> (&str, bool, f32) {
    // (label, is_glyph, minimum width)
    match token {
        "enter" | "↵" | "return" => (icon::ARROW_ELBOW_DOWN_LEFT, true, 30.0),
        "tab" => (icon::ARROW_LINE_RIGHT, true, 24.0),
        "shift" | "⇧" => (icon::ARROW_FAT_UP, true, 22.0),
        "backspace" | "⌫" => (icon::BACKSPACE, true, 24.0),
        "left" | "←" => (icon::ARROW_LEFT, true, 20.0),
        "right" | "→" => (icon::ARROW_RIGHT, true, 20.0),
        "up" | "↑" => (icon::ARROW_UP, true, 20.0),
        "down" | "↓" => (icon::ARROW_DOWN, true, 20.0),
        "space" => ("", false, 46.0),
        other => (other, false, 20.0),
    }
}

/// Raised keycaps for a key or a combo: one cap per key, separated by spaces
/// in `keys` ("j k", "ctrl ,", "shift l", "1-3" for a range). Modifiers get a
/// "+" after them. `accent` draws the caps for the filled primary button.
pub fn keycaps(painter: &egui::Painter, pos: Pos2, align: Align2, keys: &str, pal: &Palette, accent: bool) -> Rect {
    enum Part<'a> {
        Cap(&'a str, bool, f32),
        Sep(&'static str),
    }
    let font = FontId::monospace(size::CAPTION - 1.0);
    let glyph_font = crate::fonts::icon_bold(size::CAPTION + 1.0);
    let mut parts = Vec::new();
    for (n, token) in keys.split_whitespace().enumerate() {
        if n > 0 && !matches!(parts.last(), Some(Part::Sep(_))) {
            parts.push(Part::Sep(""));
        }
        // "1-3": two caps with a dash.
        if let Some((a, b)) = token.split_once('-').filter(|(a, b)| !a.is_empty() && !b.is_empty()) {
            let (la, ga, wa) = cap_label(a);
            let (lb, gb, wb) = cap_label(b);
            parts.push(Part::Cap(la, ga, wa));
            parts.push(Part::Sep("–"));
            parts.push(Part::Cap(lb, gb, wb));
            continue;
        }
        let (l, g, w) = cap_label(token);
        parts.push(Part::Cap(l, g, w));
        if matches!(token, "ctrl" | "alt" | "shift" | "cmd") && keys.split_whitespace().count() > n + 1 {
            parts.push(Part::Sep("+"));
        }
    }
    // On the filled primary button the caps stay dark keys, so they read as keys.
    let text_color = if accent { pal.text.color() } else { pal.text.color().gamma_multiply(0.85) };
    let sep_color = if accent { pal.background.alpha(0.8) } else { pal.text_dim.color() };
    // Measure.
    let mut layouts = Vec::new();
    let mut width = 0.0;
    for p in &parts {
        match p {
            Part::Cap(label, glyph, min_w) => {
                let g = painter.layout_no_wrap(label.to_string(), if *glyph { glyph_font.clone() } else { font.clone() }, text_color);
                let w = (g.size().x + 10.0).max(*min_w);
                width += w;
                layouts.push((Some(g), w));
            }
            Part::Sep(t) => {
                let w = if t.is_empty() { 4.0 } else { 12.0 };
                width += w;
                layouts.push((None, w));
            }
        }
    }
    let rect = align.anchor_size(pos, Vec2::new(width, CAP_H));
    let (face, lip) = if accent {
        (pal.background.color().lerp_to_gamma(pal.text.color(), 0.1), pal.background.color().lerp_to_gamma(Color32::BLACK, 0.6))
    } else {
        let face = pal.card.color().lerp_to_gamma(pal.text.color(), 0.16);
        (face, pal.card.color().lerp_to_gamma(Color32::BLACK, 0.45))
    };
    let mut x = rect.left();
    for (p, (g, w)) in parts.iter().zip(layouts) {
        match (p, g) {
            (Part::Cap(label, _, _), Some(g)) => {
                let cap = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, CAP_H));
                // Soft shadow, lip, then the face sitting on it.
                painter.rect_filled(cap.translate(Vec2::new(0.0, 1.5)), 5.0, Color32::from_black_alpha(60));
                painter.rect_filled(cap, 5.0, lip);
                let face_rect = Rect::from_min_max(cap.min, Pos2::new(cap.right(), cap.bottom() - CAP_LIP));
                painter.rect_filled(face_rect, 5.0, face);
                if label.is_empty() {
                    // Space: a small drawn bracket.
                    let y = face_rect.center().y + 2.0;
                    let (l, r) = (face_rect.left() + 12.0, face_rect.right() - 12.0);
                    let st = Stroke::new(1.2, text_color);
                    painter.line_segment([Pos2::new(l, y - 3.0), Pos2::new(l, y)], st);
                    painter.line_segment([Pos2::new(l, y), Pos2::new(r, y)], st);
                    painter.line_segment([Pos2::new(r, y), Pos2::new(r, y - 3.0)], st);
                } else {
                    painter.galley(face_rect.center() - g.size() / 2.0, g, text_color);
                }
            }
            (Part::Sep(t), _) if !t.is_empty() => {
                painter.text(Pos2::new(x + w / 2.0, rect.center().y - 1.0), Align2::CENTER_CENTER, *t, FontId::proportional(size::CAPTION), sep_color);
            }
            _ => {}
        }
        x += w;
    }
    rect
}

/// Width `keycaps` will take for `keys`.
pub fn keycaps_width(painter: &egui::Painter, keys: &str, pal: &Palette) -> f32 {
    keycaps(&painter.clone().with_clip_rect(Rect::NOTHING), Pos2::ZERO, Align2::LEFT_TOP, keys, pal, false).width()
}

/// The level chip on a player's picture, bottom-right (as in the squad corner).
pub fn level_badge(painter: &egui::Painter, avatar: Rect, level: u32, pal: &Palette) {
    let galley = painter.layout_no_wrap(level.to_string(), FontId::proportional(10.0), pal.background.color());
    let size = Vec2::new(galley.size().x + 8.0, 14.0);
    let badge = Rect::from_center_size(avatar.max - Vec2::new(size.x / 2.0 - 4.0, 2.0), size);
    painter.rect(badge, 5.0, pal.text.color(), Stroke::new(2.0, pal.card.color()), StrokeKind::Outside);
    painter.galley(badge.center() - galley.size() / 2.0, galley, pal.background.color());
}

pub fn big_stat(ui: &mut egui::Ui, pal: &Palette, label: &str, value: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(label).size(size::SMALL).color(pal.text_dim.color()));
        ui.label(egui::RichText::new(value).size(size::DISPLAY).color(color).strong());
    });
}

pub fn chip(ui: &mut egui::Ui, pal: &Palette, glyph: &str, text: &str) -> Response {
    let label = if glyph.is_empty() { text.to_string() } else { format!("{glyph}  {text}") };
    let galley = ui
        .painter()
        .layout_no_wrap(label, FontId::proportional(size::BODY), pal.text.color());
    let (rect, response) = ui.allocate_exact_size(galley.size() + Vec2::new(20.0, 10.0), Sense::hover());
    ui.painter().rect(rect, 8.0, pal.card.alpha(0.85), Stroke::NONE, StrokeKind::Inside);
    ui.painter().galley(rect.min + Vec2::new(10.0, 5.0), galley, pal.text.color());
    response
}

pub fn section_label(ui: &mut egui::Ui, pal: &Palette, glyph: &str, text: &str) {
    let r = ui.label(
        egui::RichText::new(format!("{glyph}  {text}"))
            .size(size::SMALL)
            .color(pal.text_dim.color()),
    );
    text_guard(ui, r.rect);
    ui.add_space(4.0);
}

pub fn chart(ui: &mut egui::Ui, pal: &Palette, id: &str, points: PlotPoints, x_label: &str) {
    chart_with_usual(ui, pal, id, points, x_label, None, 150.0);
}

/// `chart` of a given height, with a dashed line at `usual` wpm to compare with.
pub fn chart_with_usual(ui: &mut egui::Ui, pal: &Palette, id: &str, points: PlotPoints, x_label: &str, usual: Option<f64>, height: f32) {
    card(pal).inner_margin(Margin::same(12)).show_glass(ui, |ui| {
        Plot::new(id)
            .height(height)
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .include_y(0.0)
            .x_axis_label(x_label)
            .y_axis_label("wpm")
            .show(ui, |plot| {
                if let Some(y) = usual {
                    plot.hline(HLine::new("your usual", y).color(pal.text_dim.color()).width(1.0).style(egui_plot::LineStyle::dashed_loose()));
                }
                plot.line(Line::new("wpm", points).color(pal.accent.color()).width(2.5));
            });
    });
}

/// On/off pill. `t` is the animated position 0..1.
pub fn paint_toggle(painter: &egui::Painter, rect: Rect, t: f32, pal: &Palette) {
    let track = Rect::from_center_size(rect.center(), Vec2::new(40.0, 22.0));
    let off = pal.text_dim.alpha(0.35);
    let fill = egui::lerp(egui::Rgba::from(off)..=egui::Rgba::from(pal.accent.color()), t);
    painter.rect_filled(track, 11.0, Color32::from(fill));
    let x = egui::lerp(track.left() + 11.0..=track.right() - 11.0, t);
    painter.circle_filled(Pos2::new(x, track.center().y), 8.0, pal.text.color());
}

/// Horizontal slider track with a knob, value fraction `f` in 0..1.
pub fn paint_slider(painter: &egui::Painter, track: Rect, f: f32, pal: &Palette) {
    let y = track.center().y;
    let x = egui::lerp(track.left()..=track.right(), f.clamp(0.0, 1.0));
    painter.line_segment(
        [Pos2::new(track.left(), y), Pos2::new(track.right(), y)],
        Stroke::new(4.0, pal.text_dim.alpha(0.3)),
    );
    painter.line_segment([Pos2::new(track.left(), y), Pos2::new(x, y)], Stroke::new(4.0, pal.accent.color()));
    painter.circle_filled(Pos2::new(x, y), 7.0, pal.text.color());
}

/// Rounded-square avatar with a diagonal gradient from the palette and initials.
pub fn avatar(painter: &egui::Painter, rect: Rect, initials: &str, pal: &Palette, seed: usize) {
    let colors = pal.lines.map(|c| c.color());
    let (a, b) = (colors[seed % 3], colors[(seed + 1) % 3]);
    // Triangle fan over the rounded outline, colored by position along the diagonal.
    let outline = rounded_outline(rect, 10.0, 6);
    let diag = rect.size().x + rect.size().y;
    let color_at = |p: Pos2| {
        let t = ((p.x - rect.left()) + (p.y - rect.top())) / diag;
        a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    for &p in &outline {
        mesh.colored_vertex(p, color_at(p));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(mesh);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initials,
        FontId::proportional(rect.height() * 0.36),
        Color32::WHITE,
    );
}

/// Points around a rounded rectangle, clockwise from the top-left corner.
fn rounded_outline(rect: Rect, radius: f32, segments: usize) -> Vec<Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (Pos2::new(rect.left() + r, rect.top() + r), PI),
        (Pos2::new(rect.right() - r, rect.top() + r), 1.5 * PI),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), FRAC_PI_2),
    ];
    let mut pts = Vec::with_capacity(4 * (segments + 1));
    for (c, start) in corners {
        for k in 0..=segments {
            let a = start + FRAC_PI_2 * k as f32 / segments as f32;
            pts.push(c + Vec2::angled(a) * r);
        }
    }
    pts
}

/// Level ring (design A): a track around `avatar` that fills clockwise from
/// the top with progress to the next level, and the level on a badge at the
/// bottom-right corner.
pub fn level_ring(painter: &egui::Painter, avatar: Rect, level: u32, progress: f32, pal: &Palette) {
    let ring = avatar.expand(3.5);
    let segments = 8;
    let outline = rounded_outline(ring, 13.0, segments);
    // Start at the top middle and go clockwise.
    let mut path = vec![Pos2::new(ring.center().x, ring.top())];
    path.extend(outline.iter().cycle().skip(segments + 1).take(outline.len()));
    path.push(path[0]);
    let track = Stroke::new(2.0, pal.text_dim.alpha(0.3));
    painter.add(egui::Shape::closed_line(path[..path.len() - 1].to_vec(), track));
    let total: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * progress.clamp(0.0, 1.0);
    let mut done = vec![path[0]];
    for w in path.windows(2) {
        let d = w[0].distance(w[1]);
        if left >= d {
            done.push(w[1]);
            left -= d;
        } else {
            if d > 0.0 {
                done.push(w[0] + (w[1] - w[0]) * (left / d));
            }
            break;
        }
    }
    if done.len() > 1 {
        painter.add(egui::Shape::line(done, Stroke::new(2.5, pal.text.color())));
    }
    // Level badge.
    let galley = painter.layout_no_wrap(level.to_string(), FontId::proportional(11.0), pal.background.color());
    let size = Vec2::new(galley.size().x + 9.0, 16.0);
    let badge = Rect::from_center_size(ring.max - Vec2::new(size.x / 2.0 - 3.0, 4.0), size);
    painter.rect(badge, 6.0, pal.text.color(), Stroke::new(2.0, pal.card.color()), StrokeKind::Outside);
    painter.galley(badge.center() - galley.size() / 2.0, galley, pal.background.color());
}

/// Rank, drawn without a tile: icon over a caption. (No ranked play yet.)
pub fn rank_mark(painter: &egui::Painter, center: Pos2, pal: &Palette) {
    painter.text(center - Vec2::new(0.0, 7.0), Align2::CENTER_CENTER, icon::TROPHY, FontId::proportional(18.0), pal.text_dim.color());
    painter.text(center + Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, "unranked", FontId::proportional(size::CAPTION), pal.text_dim.color());
}

/// Empty friend slot.
/// A player's picture (their Steam avatar), with the same rounded corners
/// as `avatar`.
pub fn avatar_image(painter: &egui::Painter, rect: Rect, texture: egui::TextureId) {
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    painter.add(egui::epaint::RectShape::filled(rect, 10.0, Color32::WHITE).with_texture(texture, uv));
}

pub fn empty_slot(painter: &egui::Painter, rect: Rect, pal: &Palette) {
    painter.rect(
        rect,
        10.0,
        pal.background.alpha(0.4),
        Stroke::new(1.0, pal.text_dim.alpha(0.35)),
        StrokeKind::Inside,
    );
    paint_icon(painter, rect, icon::USER_PLUS, rect.height() * 0.42, pal.text_dim.alpha(0.7));
}

/// The one hover / selection look for every interactive item: a soft fill,
/// plus the accent outline once the item is selected (or hovered, for buttons).
/// `hover` and `selected` are 0..1 animation values.
pub fn highlight(painter: &egui::Painter, rect: Rect, radius: f32, hover: f32, selected: f32, pal: &Palette) {
    let fill = 0.05 * hover.max(selected) + 0.05 * selected;
    if fill > 0.0 {
        painter.rect_filled(rect, radius, pal.text.alpha(fill));
    }
    focus_ring(painter, rect, radius, selected, pal);
    if selected >= 0.999 {
        idle_glow(painter, rect, radius, pal);
    }
}

/// Turns the idle glow on or off; set from the settings every frame.
pub fn set_glow(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("typefever_glow_on"), on));
}

/// Seconds the selection must stay put before the glow starts, and how long one lap takes.
const GLOW_DELAY: f64 = 0.2;
const GLOW_LAP: f64 = 3.2;

/// Two soft lights that travel around the outline of the item you're resting
/// on, like console menus do. Starts after the selection stays still a moment.
/// `rect` and `radius` are the item's, as given to `focus_ring`: the light runs
/// along the middle of that ring.
pub fn idle_glow(painter: &egui::Painter, rect: Rect, radius: f32, pal: &Palette) {
    let ctx = painter.ctx();
    if !ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("typefever_glow_on"))).unwrap_or(true) {
        return;
    }
    // focus_ring: rect grown by RING_GAP, stroke RING_WIDTH outside it. Its middle line:
    let rect = rect.expand(RING_GAP + RING_WIDTH / 2.0);
    let radius = radius + RING_WIDTH / 2.0;
    // Remember when this spot became the selected one. Keyed by position, so
    // moving the selection (or the page sliding) restarts the delay.
    let now = ctx.input(|i| i.time);
    let key = egui::Id::unique(("typefever_glow", rect.min.x.round() as i32, rect.min.y.round() as i32, rect.width().round() as i32));
    let last_seen = egui::Id::unique(("typefever_glow_seen", key));
    let since = ctx.data_mut(|d| {
        let seen = d.get_temp::<f64>(last_seen);
        d.insert_temp(last_seen, now);
        // Not drawn last frame (or a long pause): start counting again.
        let since = match (seen, d.get_temp::<f64>(key)) {
            (Some(seen), Some(since)) if now - seen < 0.25 => since,
            _ => now,
        };
        d.insert_temp(key, since);
        since
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
    let fade = ((now - since - GLOW_DELAY) / 0.6).clamp(0.0, 1.0) as f32;
    if fade <= 0.0 {
        return;
    }

    let path = rounded_rect_path(rect, radius.min(rect.height() / 2.0), 4.0);
    let mut dist = vec![0.0f32];
    for w in path.windows(2) {
        dist.push(dist.last().unwrap() + w[0].distance(w[1]));
    }
    let total = *dist.last().unwrap();
    let head = (((now - since - GLOW_DELAY) / GLOW_LAP).fract() as f32) * total;
    let tail = total * 0.22;
    // Brightness at each point: full at the head, fading behind it.
    let k: Vec<f32> = dist
        .iter()
        .map(|d| {
            // Two lights, half a lap apart.
            [0.0, 0.5]
                .iter()
                .map(|off| {
                    let behind = (head + off * total - d).rem_euclid(total);
                    if behind > tail { 0.0 } else { (1.0 - behind / tail).powi(2) }
                })
                .fold(0.0f32, f32::max)
                * fade
        })
        .collect();
    let core = pal.text.color().lerp_to_gamma(pal.accent.color(), 0.25);
    glow_strip(painter, &path, &k, 16.0, pal.accent.color(), 0.5);
    glow_strip(painter, &path, &k, 3.5, core, 1.0);
}

/// A band along `path`, `width` wide, brightest on the line and fading to
/// nothing at both edges, with per-point intensity `k`. One mesh, so no seams.
fn glow_strip(painter: &egui::Painter, path: &[Pos2], k: &[f32], width: f32, color: Color32, alpha: f32) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    let mut mesh = Mesh::default();
    let n = path.len();
    for i in 0..n {
        let prev = path[i.saturating_sub(1)];
        let next = path[(i + 1).min(n - 1)];
        let dir = (next - prev).normalized();
        let normal = Vec2::new(-dir.y, dir.x) * (width / 2.0);
        let c = color.gamma_multiply(alpha * k[i]);
        for (pos, color) in [(path[i] - normal, Color32::TRANSPARENT), (path[i], c), (path[i] + normal, Color32::TRANSPARENT)] {
            mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color });
        }
        if i > 0 {
            let a = (3 * (i - 1)) as u32;
            let b = (3 * i) as u32;
            for (x, y) in [(0, 1), (1, 2)] {
                mesh.add_triangle(a + x, a + y, b + x);
                mesh.add_triangle(a + y, b + y, b + x);
            }
        }
    }
    painter.add(mesh);
}

/// Points around a rounded rectangle, clockwise from the top-left corner's end.
/// Straight edges are split every `edge_step` points so the glow moves smoothly.
fn rounded_rect_path(rect: Rect, r: f32, edge_step: f32) -> Vec<Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -FRAC_PI_2), // top-right
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),    // bottom-right
        (Pos2::new(rect.left() + r, rect.bottom() - r), FRAC_PI_2), // bottom-left
        (Pos2::new(rect.left() + r, rect.top() + r), PI),           // top-left
    ];
    let mut pts = Vec::new();
    let arc_steps = 8;
    for (i, (c, start)) in corners.iter().enumerate() {
        // Straight edge leading into this corner.
        let from = if i == 0 { Pos2::new(rect.left() + r, rect.top()) } else { *pts.last().unwrap() };
        let to = *c + Vec2::angled(*start) * r;
        let n = ((from.distance(to) / edge_step).ceil() as usize).max(1);
        for s in 0..n {
            pts.push(from.lerp(to, s as f32 / n as f32));
        }
        for s in 0..=arc_steps {
            pts.push(*c + Vec2::angled(start + FRAC_PI_2 * s as f32 / arc_steps as f32) * r);
        }
    }
    pts.push(Pos2::new(rect.left() + r, rect.top()));
    pts
}

/// Space between an item and its focus ring, and the ring's width.
const RING_GAP: f32 = 0.0;
const RING_WIDTH: f32 = 2.0;

/// Outline used to show keyboard focus / selection.
pub fn focus_ring(painter: &egui::Painter, rect: Rect, radius: f32, t: f32, pal: &Palette) {
    if t <= 0.0 {
        return;
    }
    painter.rect_stroke(
        rect.expand(RING_GAP * t),
        radius,
        Stroke::new(RING_WIDTH, pal.accent.alpha(t)),
        StrokeKind::Outside,
    );
}

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t
}
