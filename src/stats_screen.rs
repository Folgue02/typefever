//! Stats page: a player's profile, per-mode stats, badges and latest races.
//!
//! It draws a `Profile`, not the local history, so the same page works for
//! another player's profile, and for comparing two: pass `other` and every
//! number shows how it stands against theirs.
//!
//! Keys: h/l pick the mode the page shows, j/k move through the latest races,
//! Enter replays the selected race, g races it as a ghost, a shows all races,
//! e exports the history, / finds a player.

use eframe::egui::{self, Align2, Color32, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use crate::widgets::GlassFrame;
use egui_phosphor::bold as icon;
use std::collections::BTreeSet;

use crate::modes::GameMode;
use crate::nav::Nav;
use crate::profile::{BadgeKind, ModeStats, Profile, RaceRow, tier};
use crate::settings::Palette;
use crate::sound::UiSound;
use crate::widgets::{self, size};

/// Races listed before "View all".
const SHORT_LIST: usize = 10;

#[derive(Default)]
pub struct StatsScreen {
    /// 0 = all modes, then the profile's modes in order.
    filter: usize,
    /// Selected row in the latest races, if any.
    row: Option<usize>,
    show_all: bool,
    reveal: bool,
    /// Scroll back up to the header next frame.
    to_top: bool,
}

#[derive(Default)]
pub struct Outcome {
    pub back: bool,
    pub sounds: Vec<UiSound>,
    pub toast: Option<String>,
    pub export: bool,
    /// Watch this race: (timestamp, race number).
    pub replay: Option<(u64, usize)>,
    /// Race this race's ghost.
    pub ghost: Option<u64>,
}

/// Mode ids the filter cycles through: "all", then each mode played.
fn filters(p: &Profile) -> Vec<String> {
    std::iter::once("all".to_string()).chain(p.modes.iter().map(|m| m.mode.clone())).collect()
}

fn mode_label(id: &str) -> &'static str {
    match id {
        "all" => "All modes",
        crate::history::MATCH_MODE => "Custom match",
        id => GameMode::from_id(id).map_or("Other", |m| m.label()),
    }
}

fn mode_glyph(id: &str) -> &'static str {
    match id {
        "all" => icon::SQUARES_FOUR,
        crate::history::MATCH_MODE => icon::SWORD,
        id => GameMode::from_id(id).map_or(icon::QUESTION, |m| m.glyph()),
    }
}

impl StatsScreen {
    pub fn on_open(&mut self) {
        self.row = None;
        self.show_all = false;
    }

    fn current(&self, p: &Profile) -> String {
        let f = filters(p);
        f[self.filter.min(f.len() - 1)].clone()
    }

    fn rows<'a>(&self, p: &'a Profile) -> Vec<&'a RaceRow> {
        let mode = self.current(p);
        let all: Vec<_> = p.recent.iter().filter(|r| mode == "all" || r.mode == mode).collect();
        let n = if self.show_all { all.len() } else { all.len().min(SHORT_LIST) };
        all.into_iter().take(n).collect()
    }

    fn handle(&mut self, n: Nav, p: &Profile, out: &mut Outcome) {
        let count = filters(p).len();
        let rows = self.rows(p).len();
        match n {
            Nav::Left | Nav::Right | Nav::BigLeft | Nav::BigRight => {
                let step = if matches!(n, Nav::Right | Nav::BigRight) { 1 } else { count - 1 };
                self.filter = (self.filter + step) % count;
                self.row = None;
                out.sounds.push(UiSound::Move);
            }
            Nav::Down if rows > 0 => {
                self.row = Some(self.row.map_or(0, |r| (r + 1).min(rows - 1)));
                self.reveal = true;
                out.sounds.push(UiSound::Move);
            }
            Nav::Up => {
                self.row = match self.row {
                    Some(0) | None => None,
                    Some(r) => Some(r - 1),
                };
                // Off the top of the list: back up to the header.
                self.to_top = self.row.is_none();
                self.reveal = true;
                out.sounds.push(UiSound::Move);
            }
            Nav::Activate => {
                if let Some(r) = self.row.and_then(|i| self.rows(p).get(i).copied()) {
                    out.replay = Some((r.timestamp, r.number));
                }
            }
            Nav::Back => out.back = true,
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
                egui::Key::G => {
                    if let Some(r) = self.row.and_then(|i| self.rows(p).get(i).copied()) {
                        out.ghost = Some(r.timestamp);
                    }
                }
                egui::Key::A => {
                    self.show_all = !self.show_all;
                    out.sounds.push(UiSound::Select);
                }
                egui::Key::E => out.export = true,
                egui::Key::Slash => out.toast = Some("Finding players comes with online play.".into()),
                _ => {}
            },
            _ => {}
        }
    }

    /// Draws `profile`; with `other`, numbers show how they compare to theirs.
    /// `replays`: races that have a recording on this computer.
    /// `pictures`: Steam avatars for you and the other profile, when loaded.
    #[allow(clippy::too_many_arguments)]
    pub fn ui(&mut self, ui: &mut egui::Ui, pal: &Palette, profile: &Profile, other: Option<&Profile>, pictures: [Option<egui::TextureId>; 2], replays: &BTreeSet<u64>, nav: &[Nav], now_unix: u64) -> Outcome {
        let mut out = Outcome::default();
        for &n in nav {
            self.handle(n, profile, &mut out);
        }
        let mode = self.current(profile);
        let mine = profile.stats(&mode).cloned().unwrap_or_default();
        let theirs = other.and_then(|o| o.stats(&mode)).cloned();

        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            self.header(ui, pal, profile, other, pictures, &mode, &mine, &mut out);
            ui.add_space(14.0);
            tiles(ui, pal, profile, other, &mine, theirs.as_ref());
            ui.add_space(14.0);
            badges(ui, pal, profile);
            ui.add_space(14.0);
            self.per_mode(ui, pal, profile, other, &mut out);
            ui.add_space(14.0);
            self.latest(ui, pal, profile, replays, now_unix, &mut out);
            ui.add_space(24.0);
        });
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn header(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, other: Option<&Profile>, pictures: [Option<egui::TextureId>; 2], mode: &str, mine: &ModeStats, out: &mut Outcome) {
        widgets::card(pal).inner_margin(Margin::same(20)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            // The mode column goes first (right side) so the identities can't
            // push it off the card when two profiles are shown.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.allocate_ui_with_layout(Vec2::new(240.0, 0.0), egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.label(egui::RichText::new("stats for").size(size::CAPTION).color(pal.text_dim.color()));
                    if let Some(dir) = mode_picker(ui, pal, mode) {
                        let count = filters(p).len();
                        self.filter = (self.filter + if dir > 0 { 1 } else { count - 1 }) % count;
                        self.row = None;
                        out.sounds.push(UiSound::Move);
                    }
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let v = if mine.races > 0 { format!("{:.0}", mine.recent_wpm) } else { "–".into() };
                            ui.label(egui::RichText::new("wpm").size(size::BODY).color(pal.accent.color()));
                            ui.label(egui::RichText::new(v).size(44.0).strong());
                        });
                    });
                    ui.label(egui::RichText::new("last 10 races").size(size::CAPTION).color(pal.text_dim.color()));
                    if let Some(t) = other.and_then(|o| o.stats(mode)).filter(|t| t.races > 0) {
                        ui.label(
                            egui::RichText::new(format!("{} {:.0} wpm", short(&other.map_or(String::new(), |o| o.name.clone())), t.recent_wpm))
                                .size(size::SMALL)
                                .color(them_color(pal)),
                        );
                    }
                });
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    identity(ui, pal, p, pictures[0], 0, other.is_some().then(|| pal.accent.color()));
                    if let Some(o) = other {
                        ui.add_space(16.0);
                        ui.label(egui::RichText::new("vs").size(size::HEADING).color(pal.text_dim.color()));
                        ui.add_space(16.0);
                        identity(ui, pal, o, pictures[1], 1, Some(them_color(pal)));
                    }
                });
            });
        });
    }

    fn per_mode(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, other: Option<&Profile>, out: &mut Outcome) {
        section(ui, pal, icon::LIST_BULLETS, "Stats per mode", "");
        widgets::card(pal).inner_margin(Margin::symmetric(12, 10)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            let cols = [0.0, 0.34, 0.5, 0.66, 0.82];
            header_row(ui, pal, &cols, &["mode", "races", "avg speed", "best speed", "points"]);
            if p.modes.is_empty() {
                ui.label(egui::RichText::new("Finish a race and your modes show up here.").size(size::SMALL).color(pal.text_dim.color()));
            }
            let current = self.current(p);
            for (i, m) in p.modes.iter().enumerate() {
                let theirs = other.and_then(|o| o.stats(&m.mode));
                let training = GameMode::from_id(&m.mode).is_some_and(|g| g.is_training());
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("mode_row", &m.mode)), resp.hovered(), 0.1);
                let sel = ui.ctx().animate_bool_with_time(egui::Id::unique(("mode_row_sel", &m.mode)), m.mode == current, 0.12);
                let painter = ui.painter();
                widgets::highlight(painter, rect, 8.0, hover, 0.0, pal);
                if sel > 0.0 {
                    painter.rect_filled(rect, 8.0, pal.accent.alpha(0.10 * sel));
                }
                let x = |f: f32| rect.left() + 10.0 + f * (rect.width() - 20.0);
                let y = rect.center().y;
                let dim = if training { pal.text_dim.color() } else { pal.text.color() };
                painter.text(Pos2::new(x(0.0), y), Align2::LEFT_CENTER, mode_glyph(&m.mode), FontId::proportional(size::BODY), pal.accent.color());
                painter.text(Pos2::new(x(0.0) + 24.0, y), Align2::LEFT_CENTER, mode_label(&m.mode), FontId::proportional(size::BODY), dim);
                num(painter, pal, Pos2::new(x(cols[1]), y), m.races as f64, theirs.map(|t| t.races as f64), "{:.0}", dim);
                num(painter, pal, Pos2::new(x(cols[2]), y), m.avg_wpm, theirs.map(|t| t.avg_wpm), "{:.1}", dim);
                num(painter, pal, Pos2::new(x(cols[3]), y), m.best_wpm, theirs.map(|t| t.best_wpm), "{:.0}", dim);
                if training {
                    painter.text(Pos2::new(x(cols[4]), y), Align2::LEFT_CENTER, "no points", FontId::proportional(size::SMALL), pal.text_dim.color());
                } else {
                    num(painter, pal, Pos2::new(x(cols[4]), y), m.points as f64, theirs.map(|t| t.points as f64), "{:.0}", dim);
                }
                if widgets::hover_started(ui.ctx(), &resp) {
                    out.sounds.push(UiSound::Hover);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.filter = i + 1;
                    self.row = None;
                    out.sounds.push(UiSound::Select);
                }
            }
        });
    }

    fn latest(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, replays: &BTreeSet<u64>, now_unix: u64, out: &mut Outcome) {
        let rows = self.rows(p);
        let reveal = std::mem::take(&mut self.reveal);
        let total = p.recent.iter().filter(|r| self.current(p) == "all" || r.mode == self.current(p)).count();
        section(ui, pal, icon::CLOCK_COUNTER_CLOCKWISE, "Latest races", "j k  move     enter  replay     g  race this ghost");
        widgets::card(pal).inner_margin(Margin::symmetric(12, 10)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            let cols = [0.0, 0.08, 0.30, 0.44, 0.57, 0.68, 0.78, 0.93];
            header_row(ui, pal, &cols, &["#", "mode", "speed", "accuracy", "points", "place", "date", ""]);
            if rows.is_empty() {
                ui.label(egui::RichText::new("No races here yet.").size(size::SMALL).color(pal.text_dim.color()));
            }
            for (i, r) in rows.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("race_row", r.number)), resp.hovered(), 0.1);
                let sel = ui.ctx().animate_bool_with_time(egui::Id::unique(("race_row_sel", r.number)), self.row == Some(i), 0.12);
                if self.row == Some(i) && reveal {
                    resp.scroll_to_me(Some(egui::Align::Center));
                }
                let painter = ui.painter();
                widgets::highlight(painter, rect, 8.0, hover, sel, pal);
                let x = |f: f32| rect.left() + 10.0 + f * (rect.width() - 20.0);
                let y = rect.center().y;
                let body = FontId::proportional(size::BODY);
                let text = |pos: f32, s: String, c: Color32| {
                    painter.text(Pos2::new(x(pos), y), Align2::LEFT_CENTER, s, body.clone(), c);
                };
                text(cols[0], r.number.to_string(), pal.text_dim.color());
                painter.text(Pos2::new(x(cols[1]), y), Align2::LEFT_CENTER, mode_glyph(&r.mode), body.clone(), pal.accent.color());
                painter.text(Pos2::new(x(cols[1]) + 24.0, y), Align2::LEFT_CENTER, mode_label(&r.mode), body.clone(), pal.text.color());
                text(cols[2], format!("{:.0} wpm", r.wpm), pal.accent.color());
                text(cols[3], format!("{:.1}%", r.accuracy * 100.0), pal.text.color());
                text(cols[4], r.points.to_string(), pal.text.color());
                text(cols[5], r.place.map_or("solo".into(), |(a, b)| format!("{a}/{b}")), pal.text_dim.color());
                text(cols[6], when(r.timestamp, now_unix), pal.text_dim.color());
                if widgets::hover_started(ui.ctx(), &resp) {
                    out.sounds.push(UiSound::Hover);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.row = Some(i);
                }
                // Watch / race-the-ghost buttons; dim when the race wasn't recorded.
                let has = replays.contains(&r.timestamp);
                for (k, (glyph, tip)) in [(icon::PLAY, "Watch replay"), (icon::GHOST, "Race this ghost")].into_iter().enumerate() {
                    let b = Rect::from_center_size(Pos2::new(x(cols[7]) + 12.0 + 36.0 * k as f32, y), Vec2::splat(30.0));
                    let br = ui.interact(b, egui::Id::unique(("race_action", r.number, k)), Sense::click());
                    let bh = ui.ctx().animate_bool_with_time(br.id, br.hovered() && has, 0.1);
                    ui.painter().rect_filled(b, 8.0, pal.accent.alpha(0.18 * bh));
                    let c = if has { pal.text_dim.color().lerp_to_gamma(pal.accent.color(), bh) } else { pal.text_dim.alpha(0.25) };
                    widgets::paint_icon(ui.painter(), b, glyph, size::BODY + 2.0, c);
                    let tip = if has { tip } else { "Not recorded (played before replays)" };
                    if br.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                        self.row = Some(i);
                        if k == 0 {
                            out.replay = Some((r.timestamp, r.number));
                        } else {
                            out.ghost = Some(r.timestamp);
                        }
                    }
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} of {} races", rows.len(), total))
                        .size(size::CAPTION)
                        .color(pal.text_dim.color()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let all = if self.show_all { "Show fewer" } else { "View all" };
                    if small_button(ui, pal, icon::LIST, all, "a").clicked() {
                        self.show_all = !self.show_all;
                        out.sounds.push(UiSound::Select);
                    }
                    if small_button(ui, pal, icon::DOWNLOAD_SIMPLE, "Export history", "e").clicked() {
                        out.export = true;
                    }
                });
            });
        });
    }
}

/// Avatar, name and the profile's facts, for the header.
/// `color`: the person's color when comparing (outline, name and level bar).
fn identity(ui: &mut egui::Ui, pal: &Palette, p: &Profile, picture: Option<egui::TextureId>, seed: usize, color: Option<Color32>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
    match picture {
        Some(tex) => widgets::avatar_image(ui.painter(), rect, tex),
        None => {
            let initials: String = p.name.chars().take(2).collect::<String>().to_uppercase();
            widgets::avatar(ui.painter(), rect, &initials, pal, seed);
        }
    }
    if let Some(c) = color {
        ui.painter().rect_stroke(rect.expand(3.0), 13.0, Stroke::new(2.5, c), StrokeKind::Outside);
    }
    let person = color.unwrap_or(pal.accent.color());
    ui.add_space(12.0);
    ui.vertical(|ui| {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(&p.name).size(size::TITLE).strong().color(color.unwrap_or(pal.text.color())));
        let (level, progress) = p.level();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("Lvl {level}")).size(size::SMALL).color(pal.text_dim.color()));
            let (bar, _) = ui.allocate_exact_size(Vec2::new(110.0, 6.0), Sense::hover());
            ui.painter().rect_filled(bar, 3.0, pal.text.alpha(0.08));
            ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * progress, 6.0)), 3.0, person);
        });
        let since = p.since.map_or("No races yet".to_string(), |t| format!("Racing since {}", date(t)));
        ui.label(
            egui::RichText::new(format!("{since}  ·  {} typed", duration(p.seconds_typed)))
                .size(size::SMALL)
                .color(pal.text_dim.color()),
        );
    });
}

/// "‹ Classic race ›": returns -1 / +1 when an arrow is clicked.
fn mode_picker(ui: &mut egui::Ui, pal: &Palette, mode: &str) -> Option<i32> {
    let mut dir = None;
    // Explicitly left to right: the header's right-aligned column would flip it.
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if arrow(ui, pal, icon::CARET_LEFT).clicked() {
            dir = Some(-1);
        }
        ui.label(egui::RichText::new(format!("{}  {}", mode_glyph(mode), mode_label(mode))).size(size::LABEL));
        if arrow(ui, pal, icon::CARET_RIGHT).clicked() {
            dir = Some(1);
        }
    });
    dir
}

fn arrow(ui: &mut egui::Ui, pal: &Palette, glyph: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    widgets::highlight(ui.painter(), rect, 8.0, hover, 0.0, pal);
    widgets::paint_icon(ui.painter(), rect, glyph, 16.0, pal.text_dim.color().lerp_to_gamma(pal.text.color(), hover));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The six summary tiles. Skill tier and level are for the whole profile.
fn tiles(ui: &mut egui::Ui, pal: &Palette, p: &Profile, other: Option<&Profile>, mine: &ModeStats, theirs: Option<&ModeStats>) {
    let none = mine.races == 0;
    let v = |s: String| if none { "–".to_string() } else { s };
    let (level, _) = p.level();
    // (glyph, label, value, comparison: mine, theirs, number format)
    type Tile<'a> = (&'a str, &'a str, String, Option<(f64, f64, &'a str)>);
    let items: [Tile; 6] = [
        (icon::GAUGE, "full avg", v(format!("{:.1}", mine.avg_wpm)), theirs.map(|t| (mine.avg_wpm, t.avg_wpm, "{:.1}"))),
        (icon::TROPHY, "best race", v(format!("{:.0}", mine.best_wpm)), theirs.map(|t| (mine.best_wpm, t.best_wpm, "{:.0}"))),
        (icon::ROAD_HORIZON, "races", mine.races.to_string(), theirs.map(|t| (mine.races as f64, t.races as f64, "{:.0}"))),
        (icon::CROSSHAIR, "accuracy", v(format!("{:.1}%", mine.accuracy * 100.0)), theirs.map(|t| (mine.accuracy * 100.0, t.accuracy * 100.0, "{:.1}"))),
        (icon::RANKING, "skill tier", tier(p.overall.avg_wpm).to_string(), other.map(|o| (p.overall.avg_wpm, o.overall.avg_wpm, "tier"))),
        (icon::STAR, "exp level", format!("Lvl {level}"), other.map(|o| (level as f64, o.level().0 as f64, "{:.0}"))),
    ];
    let gap = 10.0;
    let w = ui.available_width();
    // One breakpoint: six in a row, or three.
    let per_row = if w < size::NARROW { 3 } else { 6 };
    let tile_w = (w - gap * (per_row as f32 - 1.0)) / per_row as f32;
    let tile_h = if other.is_some() { 92.0 } else { 66.0 };
    let mark = (if other.is_some() { 100.0_f32 } else { tile_h * 1.15 }).min(tile_w * 0.9);
    // The rival's line: their color, lifted toward the text so it reads.
    let rival = them_color(pal).lerp_to_gamma(pal.text.color(), 0.4);
    for chunk in items.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (glyph, label, value, cmp) in chunk {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(tile_w, tile_h), Sense::hover());
                widgets::paint_glass(ui, rect, 12.0, pal);
                let painter = ui.painter();
                // A big faint mark bleeding 10% off the right, 14% off the bottom.
                let at = Pos2::new(rect.right() + mark * 0.10 - mark * 0.5, rect.bottom() + mark * 0.14 - mark * 0.5);
                painter.with_clip_rect(rect.shrink(1.0)).text(at, Align2::CENTER_CENTER, *glyph, crate::fonts::icon_light(mark), pal.accent.alpha(0.13));
                painter.text(rect.min + Vec2::new(14.0, 12.0), Align2::LEFT_TOP, value, FontId::proportional(size::HEADING + 2.0), pal.text.color());
                painter.text(rect.min + Vec2::new(14.0, 40.0), Align2::LEFT_TOP, *label, FontId::proportional(size::CAPTION), pal.text_dim.color());
                if let Some((a, b, fmt)) = cmp {
                    let (theirs_text, d) = if *fmt == "tier" {
                        // Same tier counts as level, whatever the exact averages.
                        let d = if tier(*a) == tier(*b) { 0.0 } else { *a - *b };
                        (tier(*b).to_string(), d)
                    } else {
                        (fmt_num(*b, fmt), *a - *b)
                    };
                    let even = d.abs() <= 0.05;
                    let gap_text = if even {
                        "even".to_string()
                    } else if *fmt == "tier" {
                        String::new()
                    } else {
                        format!("{}{}", if d > 0.0 { "+" } else { "−" }, fmt_num(d.abs(), fmt))
                    };
                    let at = rect.min + Vec2::new(14.0, 62.0);
                    let w = painter.text(at, Align2::LEFT_TOP, format!("rival {theirs_text}"), FontId::proportional(size::CAPTION), rival).width();
                    painter.text(at + Vec2::new(w + 8.0, 0.0), Align2::LEFT_TOP, gap_text, FontId::proportional(size::CAPTION), delta_color(pal, d));
                    // Who leads, at a glance.
                    let bar = Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.bottom() - 3.0), Pos2::new(rect.right() - 12.0, rect.bottom() - 1.0));
                    painter.rect_filled(bar, 1.0, if even { pal.text_dim.alpha(0.5) } else { delta_color(pal, d) });
                }
            }
        });
        ui.add_space(gap);
    }
}

fn badges(ui: &mut egui::Ui, pal: &Palette, p: &Profile) {
    section(ui, pal, icon::MEDAL, "Badges", "Also unlocked as Steam achievements");
    widgets::card(pal).inner_margin(Margin::same(16)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            for b in &p.badges {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(84.0, 78.0), Sense::hover());
                let painter = ui.painter();
                let tile = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 24.0), Vec2::splat(48.0));
                let color = if b.earned { pal.accent.color() } else { pal.text_dim.alpha(0.35) };
                widgets::paint_icon(painter, tile, badge_glyph(b.kind), 30.0, color);
                let label = if b.earned { pal.text.color() } else { pal.text_dim.color() };
                painter.text(Pos2::new(rect.center().x, rect.bottom() - 8.0), Align2::CENTER_CENTER, b.kind.label(), FontId::proportional(size::CAPTION), label);
                let how = if b.earned { format!("Earned. {}", b.kind.how()) } else { b.kind.how().to_string() };
                resp.on_hover_text(how);
            }
        });
    });
}

fn badge_glyph(k: BadgeKind) -> &'static str {
    match k {
        BadgeKind::Century => icon::DIAMOND,
        BadgeKind::Flawless => icon::SHIELD_CHECK,
        BadgeKind::Marathon => icon::PERSON_SIMPLE_RUN,
        BadgeKind::Streak => icon::FIRE,
        BadgeKind::Winner => icon::CROWN,
    }
}

// ---- small pieces ------------------------------------------------------------

fn section(ui: &mut egui::Ui, pal: &Palette, glyph: &str, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        let g = ui.label(egui::RichText::new(glyph).size(size::HEADING).color(pal.accent.color())).rect;
        let t = ui.label(egui::RichText::new(title).size(size::HEADING).strong()).rect;
        widgets::text_guard(ui, g.union(t));
        if !hint.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let h = ui.label(egui::RichText::new(hint).size(size::CAPTION).color(pal.text_dim.color())).rect;
                widgets::text_guard(ui, h);
            });
        }
    });
    ui.add_space(6.0);
}

fn header_row(ui: &mut egui::Ui, pal: &Palette, cols: &[f32], names: &[&str]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    for (c, n) in cols.iter().zip(names) {
        let x = rect.left() + 10.0 + c * (rect.width() - 20.0);
        ui.painter().text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, *n, FontId::proportional(size::CAPTION), pal.text_dim.color());
    }
}

/// A number, plus "+3" / "−3" against the other player's when comparing.
fn num(painter: &egui::Painter, pal: &Palette, pos: Pos2, mine: f64, theirs: Option<f64>, fmt: &str, color: Color32) {
    let text = fmt_num(mine, fmt);
    let r = painter.text(pos, Align2::LEFT_CENTER, text, FontId::proportional(size::BODY), color);
    if let Some(t) = theirs {
        let d = mine - t;
        let s = if d.abs() < 0.05 { "=".to_string() } else { format!("{}{}", if d > 0.0 { "+" } else { "−" }, fmt_num(d.abs(), fmt)) };
        painter.text(Pos2::new(r.right() + 8.0, pos.y), Align2::LEFT_CENTER, s, FontId::proportional(size::CAPTION), delta_color(pal, d));
    }
}

fn fmt_num(v: f64, fmt: &str) -> String {
    match fmt {
        "{:.1}" => format!("{v:.1}"),
        _ => format!("{v:.0}"),
    }
}

/// A name cut to fit the small comparison lines.
fn short(name: &str) -> String {
    if name.chars().count() > 10 {
        format!("{}…", name.chars().take(9).collect::<String>())
    } else {
        name.to_string()
    }
}

/// The other player's color when comparing: whichever background line color
/// stands furthest from the accent (you), or amber on gray themes.
pub fn them_color(pal: &Palette) -> Color32 {
    let a = pal.accent.color();
    let dist = |c: Color32| {
        let d = |x: u8, y: u8| (x as i32 - y as i32).pow(2);
        d(c.r(), a.r()) + d(c.g(), a.g()) + d(c.b(), a.b())
    };
    let best = pal.lines.iter().map(|l| l.color()).max_by_key(|&c| dist(c)).unwrap_or(pal.error.color());
    // Gray themes have no second hue to spare: use a warm amber.
    let chroma = best.r().max(best.g()).max(best.b()) - best.r().min(best.g()).min(best.b());
    if chroma < 60 { Color32::from_rgb(0xff, 0xb4, 0x54) } else { best }
}

/// Colored by whoever is ahead: you (accent) or them; level in dim text.
fn delta_color(pal: &Palette, d: f64) -> Color32 {
    if d > 0.05 {
        pal.accent.color()
    } else if d < -0.05 {
        them_color(pal)
    } else {
        pal.text_dim.color()
    }
}

fn small_button(ui: &mut egui::Ui, pal: &Palette, glyph: &str, label: &str, key: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(format!("{glyph}  {label}"), FontId::proportional(size::SMALL), pal.text.color());
    let key_w = key.chars().count() as f32 * 7.0 + 14.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + key_w + 30.0, 32.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    ui.painter().rect(rect, 9.0, pal.text.alpha(0.05 + 0.05 * hover), Stroke::new(1.0, pal.text.alpha(0.06)), StrokeKind::Inside);
    widgets::focus_ring(ui.painter(), rect, 9.0, hover, pal);
    ui.painter().galley(Pos2::new(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0), galley, pal.text.color());
    widgets::key_badge(ui.painter(), Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, key, pal);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "12h 05m" / "4m 30s".
fn duration(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else {
        format!("{}m {:02}s", s / 60, s % 60)
    }
}

/// "today", "3 days ago", or a date for older races.
fn when(ts: u64, now: u64) -> String {
    let ago = now.saturating_sub(ts);
    match ago {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", ago / 60),
        3600..86_400 => format!("{} h ago", ago / 3600),
        86_400..604_800 => format!("{} days ago", ago / 86_400),
        _ => date(ts),
    }
}

/// "Oct 18, 2026" from a Unix timestamp (UTC).
pub fn date(ts: u64) -> String {
    // Days to civil date (Howard Hinnant's algorithm).
    let z = (ts / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {day}, {year}", MONTHS[(month - 1) as usize])
}
