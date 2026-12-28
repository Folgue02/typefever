//! The racers above the text. The text comes first: the rows get thinner, or go
//! side by side, before they'd push it off the window.

use super::*;

/// Between the text and the key hints under it.
pub(super) const HINT_GAP: f32 = 14.0;
/// From this many racers on, the rows are always thin.
const CROWD: usize = 5;
const ROW: f32 = 52.0;
const ROW_GAP: f32 = 10.0;
const THIN: f32 = 26.0;
const THIN_GAP: f32 = 4.0;
/// Lines of text that always get their place.
const TEXT_LINES: f32 = 3.0;

/// How the racers are drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum RacerLayout {
    Full,
    Thin,
    /// Thin, in two columns.
    Pairs,
}

pub(super) fn hints_height(width: f32) -> f32 {
    if width < 520.0 { 52.0 } else { 26.0 }
}

impl TypeFever {
    /// The roomiest layout for `n` racers that leaves the text its lines.
    pub(super) fn racer_layout(&self, ui: &egui::Ui, n: usize) -> RacerLayout {
        let gap = ui.spacing().item_spacing.y;
        // The strip, the card with its margins, the hints, and what's between.
        let line = (self.settings.fonts.passage_size * 1.6).round();
        let below = 30.0 + 6.0 + TEXT_LINES * line + 42.0 + HINT_GAP + hints_height(ui.available_width()) + 3.0 * gap;
        let room = ui.available_height() - below;
        let n_f = n as f32;
        if n < CROWD && n_f * (ROW + ROW_GAP + gap) <= room {
            RacerLayout::Full
        } else if n < 2 || n_f * (THIN + THIN_GAP + gap) + ROW_GAP <= room {
            RacerLayout::Thin
        } else {
            RacerLayout::Pairs
        }
    }
}

pub(super) fn racer_rows(ui: &mut egui::Ui, pal: &Palette, racers: &[Racer], layout: RacerLayout) {
    let per_row = match layout {
        RacerLayout::Full => {
            for r in racers {
                racer_row(ui, pal, r);
                ui.add_space(ROW_GAP);
            }
            return;
        }
        RacerLayout::Thin => 1,
        RacerLayout::Pairs => 2,
    };
    for pair in racers.chunks(per_row) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), THIN), Sense::hover());
        const BETWEEN: f32 = 24.0;
        let w = (rect.width() - BETWEEN * (per_row - 1) as f32) / per_row as f32;
        for (i, r) in pair.iter().enumerate() {
            let at = rect.min + Vec2::new(i as f32 * (w + BETWEEN), 0.0);
            thin_row(ui, pal, r, Rect::from_min_size(at, Vec2::new(w, THIN)));
        }
        ui.add_space(THIN_GAP);
    }
    ui.add_space(ROW_GAP);
}

/// One line: picture, name, bar, place and wpm.
fn thin_row(ui: &egui::Ui, pal: &Palette, r: &Racer, rect: Rect) {
    let mut painter = ui.painter().clone();
    if r.gone {
        painter.set_opacity(0.35);
    }
    let y = rect.center().y;
    let av = Rect::from_min_size(rect.min + Vec2::new(0.0, 1.0), Vec2::splat(rect.height() - 2.0));
    match r.avatar {
        Some(tex) => widgets::avatar_image(&painter, av, tex),
        None => {
            let initial: String = r.name.chars().take(1).collect::<String>().to_uppercase();
            widgets::avatar(&painter, av, &initial, pal, r.seed);
        }
    }
    let name_w = (rect.width() * 0.32).min(220.0);
    let name_x = av.right() + 10.0;
    let color = if r.you { pal.text.color() } else { pal.text_dim.color() };
    let name = widgets::elided(&painter, r.name, FontId::proportional(size::BODY), color, name_w);
    painter.galley(Pos2::new(name_x, y - name.size().y / 2.0), name, color);

    let mut right = rect.right();
    if let Some(wpm) = r.wpm {
        let color = if r.you { pal.accent.color() } else { pal.text_dim.color() };
        painter.text(Pos2::new(right, y), Align2::RIGHT_CENTER, format!("{wpm:.0}"), FontId::proportional(size::LABEL), color);
        // Always as wide, so the bars line up and don't twitch.
        right -= 44.0;
    }
    if let Some(place) = r.place {
        let color = if place == 1 { pal.accent.color() } else { pal.text_dim.color() };
        painter.text(Pos2::new(right, y), Align2::RIGHT_CENTER, ordinal(place), FontId::proportional(size::SMALL), color);
    }
    // No room for both: a finished racer's place says more than a full bar.
    if rect.width() >= 300.0 {
        right -= 36.0;
    } else if r.place.is_some() {
        return;
    }
    let track = Rect::from_x_y_ranges(name_x + name_w + 10.0..=right.max(name_x + name_w + 10.0), y - 3.0..=y + 3.0);
    painter.rect_filled(track, 3.0, pal.text.alpha(0.07));
    let w = track.width() * r.progress.clamp(0.0, 1.0);
    if w > 0.5 {
        let fill = if r.you { pal.accent.color() } else { pal.accent.alpha(0.4) };
        painter.rect_filled(Rect::from_min_size(track.min, Vec2::new(w.max(6.0), track.height())), 3.0, fill);
    }
    if r.gone {
        crossed_out(ui.painter(), av, pal);
    }
}

/// One racer above the text: you, a ghost, or another player.
pub(super) struct Racer<'a> {
    pub(super) name: &'a str,
    /// Picks the avatar colors.
    pub(super) seed: usize,
    pub(super) progress: f32,
    /// None hides the number (live stats off).
    pub(super) wpm: Option<f64>,
    pub(super) you: bool,
    /// Steam picture; initials otherwise.
    pub(super) avatar: Option<egui::TextureId>,
    /// Finishing place, online.
    pub(super) place: Option<usize>,
    /// Left the race: dimmed, with an X over the picture.
    pub(super) gone: bool,
}

/// Avatar, name, progress bar and wpm on the right.
pub(super) fn racer_row(ui: &mut egui::Ui, pal: &Palette, r: &Racer) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    let mut painter = ui.painter().clone();
    if r.gone {
        painter.set_opacity(0.35);
    }
    let painter = &painter;
    let av = Rect::from_min_size(rect.min, Vec2::splat(rect.height()));
    match r.avatar {
        Some(tex) => widgets::avatar_image(painter, av, tex),
        None => {
            let initials: String = r.name.chars().take(2).collect::<String>().to_uppercase();
            widgets::avatar(painter, av, &initials, pal, r.seed);
        }
    }
    let wpm_w = 92.0;
    let left = av.right() + 16.0;
    let right = rect.right() - wpm_w;
    let name_color = if r.you { pal.text.color() } else { pal.text_dim.color() };
    let name = painter.text(Pos2::new(left, rect.top() + 12.0), Align2::LEFT_CENTER, r.name, FontId::proportional(size::BODY), name_color);
    if let Some(place) = r.place {
        let color = if place == 1 { pal.accent.color() } else { pal.text_dim.color() };
        let glyph = if place == 1 { icon::TROPHY } else { icon::FLAG_CHECKERED };
        painter.text(
            Pos2::new(name.right() + 10.0, rect.top() + 12.0),
            Align2::LEFT_CENTER,
            format!("{glyph} {}", ordinal(place)),
            FontId::proportional(size::SMALL),
            color,
        );
    }
    // Bar
    let y = rect.bottom() - 14.0;
    let track = Rect::from_x_y_ranges(left..=right, y - 4.0..=y + 4.0);
    painter.rect_filled(track, 4.0, pal.text.alpha(0.07));
    let fill = if r.you { pal.accent.color() } else { pal.accent.alpha(0.4) };
    let w = track.width() * r.progress.clamp(0.0, 1.0);
    if w > 0.5 {
        painter.rect_filled(Rect::from_min_size(track.min, Vec2::new(w.max(8.0), track.height())), 4.0, fill);
    }
    if r.gone {
        crossed_out(&ui.painter().clone(), av, pal);
    }
    if let Some(wpm) = r.wpm {
        let x = rect.right();
        painter.text(Pos2::new(x - 34.0, y - 2.0), Align2::RIGHT_BOTTOM, format!("{wpm:.0}"), FontId::proportional(size::HEADING + 4.0), if r.you { pal.accent.color() } else { pal.text_dim.color() });
        painter.text(Pos2::new(x, y - 4.0), Align2::RIGHT_BOTTOM, "wpm", FontId::proportional(size::CAPTION), pal.text_dim.color());
    }
}

/// An X over someone's picture: they left the race.
pub(super) fn crossed_out(painter: &egui::Painter, av: Rect, pal: &Palette) {
    let c = av.center();
    let d = av.width() * 0.28;
    painter.circle_filled(c, av.width() * 0.42, pal.background.alpha(0.55));
    let stroke = Stroke::new(3.0, pal.error.color());
    painter.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
    painter.line_segment([c + Vec2::new(-d, d), c + Vec2::new(d, -d)], stroke);
}
