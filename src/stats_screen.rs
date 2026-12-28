//! Stats page: a player's profile, per-mode stats, badges and latest races.
//!
//! It draws a `Profile`, not the local history, so the same page works for
//! another player's profile, and for comparing two: pass `other` and every
//! number shows how it stands against theirs.
//!
//! The page header, action bar and the race details dialog's frame belong to
//! the app (`app/stats_page.rs`); this draws what's in them.
//!
//! Keys: q/e pick the mode the whole page shows, j/k move through the latest
//! races, Enter opens a race's details (w watches its replay, g races its
//! ghost), a shows all races, s exports the history, / compares.

use eframe::egui::{self, Align2, Color32, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use egui_phosphor::bold as icon;

use crate::fonts;
use crate::history::xp_for_level;
use crate::modes::GameMode;
use crate::nav::Nav;
use crate::profile::{BadgeKind, ModeStats, Profile, RaceRow, tier};
use crate::race::Sample;
use crate::replay::{Replay, ReplayStore};
use crate::settings::Palette;
use crate::sound::UiSound;
use crate::widgets::{self, GlassFrame, size};

mod weak_keys;

/// Races listed before "All races".
const SHORT_LIST: usize = 10;
/// Height of a row in the races and per-mode lists.
const ROW_H: f32 = 40.0;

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
    /// The race details dialog is open, for the selected race.
    pub details_open: bool,
    /// The open race's replay, played through once: (timestamp, what it showed).
    details: Option<(u64, Option<Details>)>,
    /// Your weak keys, worked out from the history by the app (they aren't
    /// part of a `Profile`, so they stay on this machine).
    pub weak_keys: Vec<crate::weak_keys::WeakKey>,
}

/// What a recorded race's replay tells beyond the history.
pub struct Details {
    pub samples: Vec<Sample>,
    pub errors: usize,
    pub raw_wpm: f64,
    pub consistency: f64,
}

impl Details {
    pub fn of(replay: &Replay) -> Self {
        let (samples, mistakes) = replay.analyse();
        let raw_wpm = if replay.accuracy > 0.0 { replay.wpm / replay.accuracy } else { replay.wpm };
        Self { consistency: crate::race::consistency(&samples), errors: mistakes.len(), raw_wpm, samples }
    }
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
    /// Compare was asked for (/).
    pub compare: bool,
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

/// The label without " race", for tight places ("Classic", "Ghost").
fn short_label(id: &str) -> &'static str {
    mode_label(id).trim_end_matches(" race")
}

fn mode_glyph(id: &str) -> &'static str {
    match id {
        "all" => icon::SQUARES_FOUR,
        crate::history::MATCH_MODE => icon::SWORD,
        id => GameMode::from_id(id).map_or(icon::QUESTION, |m| m.glyph()),
    }
}

/// "Racing since Dec 18, 2026 · 20m 19s typed · 44 races".
pub fn status_line(p: &Profile) -> String {
    let races: usize = p.modes.iter().map(|m| m.races).sum();
    match p.since {
        Some(t) => format!("Racing since {} · {} typed · {races} races", date(t), duration(p.seconds_typed)),
        None => "No races yet: finish one and it shows up here".into(),
    }
}

impl StatsScreen {
    pub fn on_open(&mut self) {
        self.row = None;
        self.show_all = false;
        self.details_open = false;
    }

    fn current(&self, p: &Profile) -> String {
        let f = filters(p);
        f[self.filter.min(f.len() - 1)].clone()
    }

    fn set_filter(&mut self, i: usize) {
        self.filter = i;
        self.row = None;
        self.details_open = false;
    }

    fn all_rows<'a>(&self, p: &'a Profile) -> Vec<&'a RaceRow> {
        let mode = self.current(p);
        p.recent.iter().filter(|r| mode == "all" || r.mode == mode).collect()
    }

    fn rows<'a>(&self, p: &'a Profile) -> Vec<&'a RaceRow> {
        let all = self.all_rows(p);
        let n = if self.show_all { all.len() } else { all.len().min(SHORT_LIST) };
        all.into_iter().take(n).collect()
    }

    fn selected<'a>(&self, p: &'a Profile) -> Option<&'a RaceRow> {
        self.row.and_then(|i| self.rows(p).get(i).copied())
    }

    /// Every race is listed, not just the latest.
    pub fn showing_all(&self) -> bool {
        self.show_all
    }

    pub fn toggle_all(&mut self) {
        self.show_all = !self.show_all;
        self.row = self.row.filter(|&r| self.show_all || r < SHORT_LIST);
    }

    /// Debug screens: open the details of the `row`th latest race.
    pub fn open_details(&mut self, row: usize) {
        self.row = Some(row);
        self.details_open = true;
    }

    /// Runs this frame's keys.
    pub fn handle(&mut self, nav: &[Nav], p: &Profile) -> Outcome {
        let mut out = Outcome::default();
        for &n in nav {
            self.handle_one(n, p, &mut out);
        }
        out
    }

    fn handle_one(&mut self, n: Nav, p: &Profile, out: &mut Outcome) {
        let plain = |m: egui::Modifiers| !m.ctrl && !m.alt && !m.command;
        if self.details_open {
            match n {
                Nav::Back | Nav::Activate => {
                    self.details_open = false;
                    out.sounds.push(UiSound::Back);
                }
                Nav::Shortcut(egui::Key::W, m) if plain(m) => out.replay = self.selected(p).map(|r| (r.timestamp, r.number)),
                Nav::Shortcut(egui::Key::G, m) if plain(m) => out.ghost = self.selected(p).map(|r| r.timestamp),
                _ => {}
            }
            return;
        }
        let count = filters(p).len();
        let rows = self.rows(p).len();
        match n {
            Nav::Shortcut(key @ (egui::Key::Q | egui::Key::E), m) if plain(m) => {
                let step = if key == egui::Key::E { 1 } else { count - 1 };
                self.set_filter((self.filter.min(count - 1) + step) % count);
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
                if self.selected(p).is_some() {
                    self.details_open = true;
                    out.sounds.push(UiSound::Select);
                }
            }
            Nav::Back => out.back = true,
            Nav::Shortcut(key, m) if plain(m) => match key {
                egui::Key::W => out.replay = self.selected(p).map(|r| (r.timestamp, r.number)),
                egui::Key::G => out.ghost = self.selected(p).map(|r| r.timestamp),
                egui::Key::A => {
                    self.toggle_all();
                    out.sounds.push(UiSound::Select);
                }
                egui::Key::S => out.export = true,
                egui::Key::Slash => out.compare = true,
                _ => {}
            },
            _ => {}
        }
    }

    /// The segmented mode switch for the page header: q [modes] e.
    /// Returns true when a mode was clicked.
    pub fn mode_switch(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, icons_only: bool) -> bool {
        let ids = filters(p);
        let current = self.filter.min(ids.len() - 1);
        let font = FontId::proportional(size::SMALL);
        let painter = ui.painter().clone();
        let items: Vec<(String, f32)> = ids
            .iter()
            .map(|id| {
                let text = if icons_only { mode_glyph(id).to_string() } else { format!("{}  {}", mode_glyph(id), short_label(id)) };
                let w = painter.layout_no_wrap(text.clone(), font.clone(), pal.text.color()).size().x + if icons_only { 28.0 } else { 26.0 };
                (text, w)
            })
            .collect();
        let cap = widgets::keycaps_width(&painter, "q", pal);
        let seg_w: f32 = items.iter().map(|i| i.1).sum::<f32>() + 8.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(cap * 2.0 + 16.0 + seg_w, 40.0), Sense::hover());
        widgets::key_badge(&painter, rect.left_center(), Align2::LEFT_CENTER, "q", pal);
        widgets::key_badge(&painter, rect.right_center(), Align2::RIGHT_CENTER, "e", pal);
        let seg = Rect::from_min_size(Pos2::new(rect.left() + cap + 8.0, rect.top()), Vec2::new(seg_w, 40.0));
        painter.rect(seg, 11.0, pal.background.alpha(0.4), Stroke::new(1.0, pal.text.alpha(0.08)), StrokeKind::Inside);
        let mut x = seg.left() + 4.0;
        let mut clicked = None;
        for (i, (text, w)) in items.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x, seg.top() + 4.0), Vec2::new(*w, seg.height() - 8.0));
            x += w;
            let resp = ui.interact(r, egui::Id::unique(("stats_mode", i)), Sense::click());
            let on = i == current;
            if on {
                painter.rect_filled(r, 8.0, pal.text.alpha(0.08));
                let u = Rect::from_min_max(Pos2::new(r.left() + 10.0, r.bottom() - 2.0), Pos2::new(r.right() - 10.0, r.bottom()));
                painter.rect_filled(u, 1.0, pal.accent.color());
            } else if resp.hovered() {
                painter.rect_filled(r, 8.0, pal.text.alpha(0.04));
            }
            let color = if on { pal.text.color() } else { pal.text_dim.color() };
            painter.text(r.center(), Align2::CENTER_CENTER, text, font.clone(), color);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = if icons_only { resp.on_hover_text(mode_label(&ids[i])) } else { resp };
            if resp.clicked() && !on {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            self.set_filter(i);
        }
        clicked.is_some()
    }

    /// Everything between the page header and the action bar.
    /// `pictures`: Steam avatars for you and the other profile, when loaded.
    #[allow(clippy::too_many_arguments)]
    pub fn body(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, other: Option<&Profile>, pictures: [Option<egui::TextureId>; 2], now_unix: u64, out: &mut Outcome) {
        let mode = self.current(p);
        let mine = p.stats(&mode).cloned().unwrap_or_default();
        let theirs = other.and_then(|o| o.stats(&mode)).cloned();
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            let narrow = ui.available_width() < size::NARROW;
            identity_card(ui, pal, p, other, pictures, narrow);
            ui.add_space(10.0);
            tiles(ui, pal, other.is_some(), &mine, theirs.as_ref(), p, other, narrow);
            ui.add_space(4.0);
            if narrow {
                self.latest(ui, pal, p, now_unix, true, out);
                ui.add_space(12.0);
                self.per_mode(ui, pal, p, other, out);
                ui.add_space(12.0);
                badges(ui, pal, p);
                self.weak_keys_card(ui, pal, other.is_some());
            } else {
                let w = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    ui.vertical(|ui| {
                        ui.set_width(w - size::SIDE - 24.0);
                        self.latest(ui, pal, p, now_unix, false, out);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(size::SIDE);
                        self.per_mode(ui, pal, p, other, out);
                        ui.add_space(12.0);
                        badges(ui, pal, p);
                        self.weak_keys_card(ui, pal, other.is_some());
                    });
                });
            }
            ui.add_space(16.0);
        });
    }

    /// Only yours, so it's left out while comparing.
    fn weak_keys_card(&self, ui: &mut egui::Ui, pal: &Palette, comparing: bool) {
        if !comparing {
            ui.add_space(12.0);
            weak_keys::card(ui, pal, &self.weak_keys);
        }
    }

    fn latest(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, now_unix: u64, narrow: bool, out: &mut Outcome) {
        let rows = self.rows(p);
        let total = self.all_rows(p).len();
        let reveal = std::mem::take(&mut self.reveal);
        widgets::card(pal).inner_margin(Margin::same(14)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, pal, icon::CLOCK_COUNTER_CLOCKWISE, "Latest races", &format!("{} of {total}", rows.len()));
            // (header, x as a share of the row, right-aligned)
            let cols: &[(&str, f32, bool)] = if narrow {
                &[("mode", 0.0, false), ("speed", 0.55, true), ("accuracy", 0.78, true), ("when", 1.0, true)]
            } else {
                &[("#", 0.0, false), ("mode", 0.07, false), ("speed", 0.44, true), ("accuracy", 0.58, true), ("points", 0.70, true), ("place", 0.81, true), ("when", 1.0, true)]
            };
            let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
            for (name, at, right) in cols {
                cell(ui.painter(), head, *at, *right, name.to_string(), FontId::proportional(size::CAPTION), pal.text_dim.color());
            }
            if rows.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new("No races here yet.").size(size::SMALL).color(pal.text_dim.color()));
            }
            for (i, r) in rows.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
                // Thousands of races: only the ones in view are drawn.
                if !ui.is_rect_visible(rect) && !(self.row == Some(i) && reveal) {
                    continue;
                }
                let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("race_row", r.number)), resp.hovered(), 0.1);
                let sel = ui.ctx().animate_bool_with_time(egui::Id::unique(("race_row_sel", r.number)), self.row == Some(i), 0.12);
                if self.row == Some(i) && reveal {
                    resp.scroll_to_me(Some(egui::Align::Center));
                }
                let painter = ui.painter();
                widgets::highlight(painter, rect, 10.0, hover, sel, pal);
                widgets::focus_ring(painter, rect, 10.0, sel, pal);
                let body = FontId::proportional(size::BODY);
                for (name, at, right) in cols {
                    match *name {
                        "#" => _ = cell(painter, rect, *at, *right, r.number.to_string(), body.clone(), pal.text_dim.color()),
                        "mode" => {
                            let x = cell(painter, rect, *at, *right, mode_glyph(&r.mode).to_string(), body.clone(), pal.accent.color());
                            painter.text(Pos2::new(x.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, mode_label(&r.mode), body.clone(), pal.text.color());
                        }
                        "speed" => {
                            let u = cell(painter, rect, *at, *right, "wpm".into(), FontId::proportional(size::CAPTION), pal.text_dim.color());
                            painter.text(Pos2::new(u.left() - 4.0, rect.center().y), Align2::RIGHT_CENTER, format!("{:.0}", r.wpm), body.clone(), pal.text.color());
                        }
                        "accuracy" => _ = cell(painter, rect, *at, *right, format!("{:.1}%", r.accuracy * 100.0), body.clone(), pal.text.color()),
                        "points" => {
                            let training = GameMode::from_id(&r.mode).is_some_and(|g| g.is_training());
                            let pts = if training { "–".to_string() } else { r.points.to_string() };
                            _ = cell(painter, rect, *at, *right, pts, body.clone(), pal.text.color());
                        }
                        "place" => _ = cell(painter, rect, *at, *right, r.place.map_or("solo".into(), |(a, b)| format!("{a}/{b}")), body.clone(), pal.text_dim.color()),
                        _ => _ = cell(painter, rect, *at, *right, when(r.timestamp, now_unix), body.clone(), pal.text_dim.color()),
                    }
                }
                if widgets::hover_started(ui.ctx(), &resp) {
                    out.sounds.push(UiSound::Hover);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if self.row == Some(i) {
                        self.details_open = true;
                    } else {
                        self.row = Some(i);
                    }
                    out.sounds.push(UiSound::Select);
                }
            }
        });
    }

    fn per_mode(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, other: Option<&Profile>, out: &mut Outcome) {
        let current = self.current(p);
        widgets::card(pal).inner_margin(Margin::same(14)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, pal, icon::LIST_BULLETS, "Per mode", "races · avg · best");
            if p.modes.is_empty() {
                ui.label(egui::RichText::new("Finish a race and your modes show up here.").size(size::SMALL).color(pal.text_dim.color()));
            }
            let body = FontId::proportional(size::BODY);
            for (i, m) in p.modes.iter().enumerate() {
                let theirs = other.and_then(|o| o.stats(&m.mode));
                let training = GameMode::from_id(&m.mode).is_some_and(|g| g.is_training());
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("mode_row", &m.mode)), resp.hovered(), 0.1);
                let sel = ui.ctx().animate_bool_with_time(egui::Id::unique(("mode_row_sel", &m.mode)), m.mode == current, 0.12);
                let painter = ui.painter();
                widgets::highlight(painter, rect, 10.0, hover, sel, pal);
                let dim = if training { pal.text_dim.color() } else { pal.text.color() };
                let x = cell(painter, rect, 0.0, false, mode_glyph(&m.mode).to_string(), body.clone(), pal.accent.color());
                // Numbers from the right edge: best, avg (and the gap to
                // theirs), races; the name gets what's left.
                let y = rect.center().y;
                let best_x = rect.right() - 12.0;
                let avg_x = best_x - if theirs.is_some() { 80.0 } else { 64.0 };
                let races_x = avg_x - if theirs.is_some() { 48.0 } else { 66.0 };
                let num = |x: f32, s: String| painter.text(Pos2::new(x, y), Align2::RIGHT_CENTER, s, body.clone(), dim);
                num(best_x, format!("{:.0}", m.best_wpm));
                // Comparing: whole numbers, so the gap fits beside them.
                num(avg_x, if theirs.is_some() { format!("{:.0}", m.avg_wpm) } else { format!("{:.1}", m.avg_wpm) });
                num(races_x, m.races.to_string());
                if let Some(t) = theirs {
                    let d = m.avg_wpm - t.avg_wpm;
                    let s = if d.abs() <= 0.05 { "=".to_string() } else { format!("{}{:.0}", if d > 0.0 { "+" } else { "−" }, d.abs()) };
                    painter.text(Pos2::new(avg_x + 5.0, y + 1.0), Align2::LEFT_CENTER, s, FontId::proportional(size::CAPTION), delta_color(pal, d));
                }
                let name_w = races_x - 22.0 - x.right() - 10.0;
                let g = widgets::elided(painter, short_label(&m.mode), body.clone(), dim, name_w.max(20.0));
                painter.galley(Pos2::new(x.right() + 10.0, y - g.size().y / 2.0), g, dim);
                if widgets::hover_started(ui.ctx(), &resp) {
                    out.sounds.push(UiSound::Hover);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show this mode").clicked() {
                    self.set_filter(i + 1);
                    out.sounds.push(UiSound::Select);
                }
            }
            // Points, as a note: where they came from.
            let earned: Vec<String> = p.modes.iter().filter(|m| m.points > 0).map(|m| format!("{} {}", short_label(&m.mode), m.points)).collect();
            let none: Vec<&str> = p.modes.iter().filter(|m| GameMode::from_id(&m.mode).is_some_and(|g| g.is_training())).map(|m| short_label(&m.mode)).collect();
            let mut note = String::new();
            if !earned.is_empty() {
                note = format!("Points: {}.", earned.join(" · "));
            }
            if !none.is_empty() {
                note.push_str(&format!("{}{} {} none.", if note.is_empty() { "" } else { " " }, none.join(", "), if none.len() == 1 { "earns" } else { "earn" }));
            }
            if !note.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(egui::RichText::new(note).size(size::CAPTION).color(pal.text_dim.color())).wrap());
                });
            }
        });
    }

    /// The race details dialog's title: (glyph, "Ghost race · #42").
    pub fn details_title(&self, p: &Profile) -> Option<(&'static str, String)> {
        self.selected(p).map(|r| (mode_glyph(&r.mode), format!("{} · #{}", mode_label(&r.mode), r.number)))
    }

    /// The selected race: (timestamp, number), and whether it was recorded.
    pub fn details_race(&self, p: &Profile, replays: &ReplayStore) -> Option<(u64, usize, bool)> {
        self.selected(p).map(|r| (r.timestamp, r.number, replays.has(r.timestamp)))
    }

    /// The race details dialog's body: facts, numbers and the speed graph.
    pub fn details_body(&mut self, ui: &mut egui::Ui, pal: &Palette, p: &Profile, replays: &ReplayStore, now_unix: u64) {
        let Some(r) = self.selected(p).cloned() else {
            return;
        };
        // Again once its replay has come from the server.
        if self.details.as_ref().is_none_or(|d| d.0 != r.timestamp || d.1.is_none()) {
            self.details = Some((r.timestamp, replays.get(r.timestamp).map(Details::of)));
        }
        let d = self.details.as_ref().and_then(|d| d.1.as_ref());
        let training = GameMode::from_id(&r.mode).is_some_and(|g| g.is_training());
        let place = r.place.map_or("solo".to_string(), |(a, b)| format!("{a} of {b}"));
        let points = if training { "no points".to_string() } else { format!("{} points", r.points) };
        ui.label(egui::RichText::new(format!("{} · {place} · {points}", when(r.timestamp, now_unix))).size(size::SMALL).color(pal.text_dim.color()));
        ui.add_space(12.0);
        let dash = || "–".to_string();
        let secs = r.seconds.max(0.0) as u64;
        let boxes = [
            ("wpm", format!("{:.0}", r.wpm), true),
            ("accuracy", format!("{:.1}%", r.accuracy * 100.0), false),
            ("errors", d.map_or_else(dash, |d| d.errors.to_string()), false),
            ("raw wpm", d.map_or_else(dash, |d| format!("{:.0}", d.raw_wpm)), false),
            ("time", format!("{}:{:02}", secs / 60, secs % 60), false),
            ("consistency", d.map_or_else(dash, |d| format!("{:.0}%", d.consistency)), false),
        ];
        let gap = 8.0;
        let w = (ui.available_width() - 2.0 * gap) / 3.0;
        for row in boxes.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (label, value, accent) in row {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 66.0), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, 10.0, pal.background.alpha(0.45));
                    painter.text(rect.min + Vec2::new(12.0, 10.0), Align2::LEFT_TOP, *label, FontId::proportional(size::CAPTION), pal.text_dim.color());
                    let color = if *accent { pal.accent.color() } else { pal.text.color() };
                    painter.text(rect.min + Vec2::new(12.0, 30.0), Align2::LEFT_TOP, value, FontId::proportional(size::TITLE), color);
                }
            });
            ui.add_space(gap);
        }
        match d {
            Some(d) if d.samples.len() >= 2 => {
                ui.add_space(4.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
                speed_line(ui.painter(), rect, &d.samples, pal);
            }
            Some(_) => {}
            None => {
                let text = if !replays.has(r.timestamp) {
                    "No speed graph, replay or ghost for this one."
                } else if replays.failed(r.timestamp) {
                    "The speed graph couldn't be loaded. Open the race again to retry."
                } else {
                    "Loading the speed graph…"
                };
                ui.label(
                    egui::RichText::new(text)
                        .size(size::SMALL)
                        .color(pal.text_dim.color()),
                );
            }
        }
    }
}

/// The speed over the race, as one line.
fn speed_line(painter: &egui::Painter, rect: Rect, samples: &[Sample], pal: &Palette) {
    let t_max = samples.last().map_or(1.0, |s| s.t).max(1.0);
    let hi = samples.iter().map(|s| s.wpm).fold(0.0, f64::max).max(1.0);
    let lo = samples.iter().map(|s| s.wpm).fold(f64::MAX, f64::min).min(hi);
    let span = (hi - lo).max(hi * 0.2);
    let pts: Vec<Pos2> = samples
        .iter()
        .map(|s| {
            let x = rect.left() + (s.t / t_max) as f32 * rect.width();
            let y = rect.bottom() - ((s.wpm - (hi - span)) / span) as f32 * rect.height();
            Pos2::new(x, y)
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(2.0, pal.accent.color())));
}

/// Text in a list row: `at` is a share of the row's inner width; right-aligned
/// cells end there. Returns where the text went.
fn cell(painter: &egui::Painter, row: Rect, at: f32, right: bool, text: String, font: FontId, color: Color32) -> Rect {
    let x = row.left() + 12.0 + at * (row.width() - 24.0);
    let align = if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
    painter.text(Pos2::new(x, row.center().y), align, text, font, color)
}

/// A card's title row: the section label inside the card, a note on the right.
fn card_title(ui: &mut egui::Ui, pal: &Palette, glyph: &str, title: &str, note: &str) {
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("{glyph}  {title}")).size(size::SMALL).color(pal.text_dim.color()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(note).size(size::CAPTION).color(pal.text_dim.color()));
        });
    });
    ui.add_space(6.0);
}

// ---- identity ----------------------------------------------------------------

const AVATAR: f32 = 52.0;
const RANK_W: f32 = 64.0;

/// One person's picture (with the level ring), name, level line and rank.
struct Person<'a> {
    p: &'a Profile,
    picture: Option<egui::TextureId>,
    seed: usize,
    name_color: Color32,
}

impl Person<'_> {
    fn level_line(&self) -> String {
        let (level, progress) = self.p.level();
        let left = xp_for_level(level) * (1.0 - progress as f64);
        format!("Level {level} · {left:.0} XP to {}", level + 1)
    }

    fn width(&self, painter: &egui::Painter) -> f32 {
        let name = painter.layout_no_wrap(self.p.name.clone(), FontId::proportional(size::LABEL), Color32::WHITE).size().x;
        let line = painter.layout_no_wrap(self.level_line(), FontId::proportional(size::SMALL), Color32::WHITE).size().x;
        AVATAR + 18.0 + name.max(line).min(260.0) + 20.0 + RANK_W
    }

    fn paint(&self, painter: &egui::Painter, pal: &Palette, left: f32, cy: f32) {
        let av = Rect::from_min_size(Pos2::new(left + 4.0, cy - AVATAR / 2.0), Vec2::splat(AVATAR));
        match self.picture {
            Some(tex) => widgets::avatar_image(painter, av, tex),
            None => {
                let initials: String = self.p.name.chars().take(2).collect::<String>().to_uppercase();
                widgets::avatar(painter, av, &initials, pal, self.seed);
            }
        }
        let (level, progress) = self.p.level();
        widgets::level_ring(painter, av, level, progress, pal);
        let tx = av.right() + 18.0;
        let text_w = self.width(painter) - AVATAR - 18.0 - 20.0 - RANK_W;
        let name = widgets::elided(painter, &self.p.name, FontId::proportional(size::LABEL), self.name_color, text_w);
        painter.galley(Pos2::new(tx, cy - 4.0 - name.size().y), name, self.name_color);
        let line = widgets::elided(painter, &self.level_line(), FontId::proportional(size::SMALL), pal.text_dim.color(), text_w);
        painter.galley(Pos2::new(tx, cy + 4.0), line, pal.text_dim.color());
        widgets::rank_mark(painter, Pos2::new(tx + text_w + 20.0 + RANK_W / 2.0, cy), pal);
    }
}

/// The identity card: you, or you vs them, centered.
fn identity_card(ui: &mut egui::Ui, pal: &Palette, p: &Profile, other: Option<&Profile>, pictures: [Option<egui::TextureId>; 2], narrow: bool) {
    let me = Person { p, picture: pictures[0], seed: 0, name_color: pal.text.color() };
    let them = other.map(|o| Person { p: o, picture: pictures[1], seed: 1, name_color: them_color(pal) });
    let stacked = narrow && them.is_some();
    let h = if stacked { 184.0 } else { 86.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    widgets::paint_glass(ui, rect, size::CARD_RADIUS as f32, pal);
    let painter = ui.painter();
    let vs = |pos: Pos2| painter.text(pos, Align2::CENTER_CENTER, "vs", FontId::proportional(size::BODY), pal.text_dim.color());
    match &them {
        None => {
            let w = me.width(painter);
            me.paint(painter, pal, rect.center().x - w / 2.0, rect.center().y);
        }
        Some(them) if stacked => {
            let (a, b) = (me.width(painter), them.width(painter));
            me.paint(painter, pal, rect.center().x - a / 2.0, rect.top() + 48.0);
            vs(Pos2::new(rect.center().x, rect.center().y));
            them.paint(painter, pal, rect.center().x - b / 2.0, rect.bottom() - 48.0);
        }
        Some(them) => {
            let (a, b) = (me.width(painter), them.width(painter));
            let gap = 36.0;
            let total = a + gap * 2.0 + b;
            let left = rect.center().x - total / 2.0;
            me.paint(painter, pal, left, rect.center().y);
            vs(Pos2::new(left + a + gap, rect.center().y));
            them.paint(painter, pal, left + a + gap * 2.0, rect.center().y);
        }
    }
}

// ---- tiles -------------------------------------------------------------------

/// (mine, theirs, number format: "{:.1}", "{:.0}" or "tier")
type Cmp = (f64, f64, &'static str);

struct Tile {
    glyph: &'static str,
    value: String,
    /// Small unit after the value ("wpm" on the hero tile).
    unit: &'static str,
    /// Value in the accent (the hero tile).
    accent: bool,
    label: &'static str,
    cmp: Option<Cmp>,
}

#[allow(clippy::too_many_arguments)]
fn tiles(ui: &mut egui::Ui, pal: &Palette, comparing: bool, mine: &ModeStats, theirs: Option<&ModeStats>, p: &Profile, other: Option<&Profile>, narrow: bool) {
    let none = mine.races == 0;
    let v = |s: String| if none { "–".to_string() } else { s };
    let (level, _) = p.level();
    let t = |glyph, value, label, cmp| Tile { glyph, value, unit: "", accent: false, label, cmp };
    let hero = Tile {
        glyph: icon::CHART_LINE_UP,
        value: v(format!("{:.0}", mine.recent_wpm)),
        unit: "wpm",
        accent: true,
        label: "last 10 races",
        cmp: theirs.map(|t| (mine.recent_wpm, t.recent_wpm, "{:.0}")),
    };
    let rest = [
        t(icon::GAUGE, v(format!("{:.1}", mine.avg_wpm)), "full avg", theirs.map(|t| (mine.avg_wpm, t.avg_wpm, "{:.1}"))),
        t(icon::TROPHY, v(format!("{:.0}", mine.best_wpm)), "best race", theirs.map(|t| (mine.best_wpm, t.best_wpm, "{:.0}"))),
        t(icon::ROAD_HORIZON, mine.races.to_string(), "races", theirs.map(|t| (mine.races as f64, t.races as f64, "{:.0}"))),
        t(icon::CROSSHAIR, v(format!("{:.1}%", mine.accuracy * 100.0)), "accuracy", theirs.map(|t| (mine.accuracy * 100.0, t.accuracy * 100.0, "{:.1}"))),
        t(icon::RANKING, tier(p.overall.avg_wpm).to_string(), "skill tier", other.map(|o| (p.overall.avg_wpm, o.overall.avg_wpm, "tier"))),
        t(icon::STAR, format!("Lvl {level}"), "exp level", other.map(|o| (level as f64, o.level().0 as f64, "{:.0}"))),
    ];
    let gap = 10.0;
    let h = if comparing { 92.0 } else { 66.0 };
    let w = ui.available_width();
    let row = |ui: &mut egui::Ui, items: &[(&Tile, f32)]| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (tile, tw) in items {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(*tw, h), Sense::hover());
                paint_tile(ui, pal, rect, tile, comparing);
            }
        });
        ui.add_space(gap);
    };
    if narrow {
        row(ui, &[(&hero, w)]);
        let tw = (w - gap * 2.0) / 3.0;
        for chunk in rest.chunks(3) {
            let items: Vec<(&Tile, f32)> = chunk.iter().map(|t| (t, tw)).collect();
            row(ui, &items);
        }
    } else {
        // The hero tile is 1.3 tiles wide.
        let unit = (w - gap * 6.0) / 7.3;
        let items: Vec<(&Tile, f32)> = std::iter::once((&hero, unit * 1.3)).chain(rest.iter().map(|t| (t, unit))).collect();
        row(ui, &items);
    }
}

fn paint_tile(ui: &egui::Ui, pal: &Palette, rect: Rect, t: &Tile, comparing: bool) {
    widgets::paint_glass(ui, rect, 12.0, pal);
    let painter = ui.painter();
    // A big faint mark bleeding 10% off the right, 14% off the bottom.
    let mark = (if comparing { 100.0_f32 } else { rect.height() * 1.15 }).min(rect.width() * 0.9);
    let at = Pos2::new(rect.right() + mark * 0.10 - mark * 0.5, rect.bottom() + mark * 0.14 - mark * 0.5);
    painter.with_clip_rect(rect.shrink(1.0)).text(at, Align2::CENTER_CENTER, t.glyph, fonts::icon_light(mark), pal.accent.alpha(0.13));
    let color = if t.accent { pal.accent.color() } else { pal.text.color() };
    let v = painter.text(rect.min + Vec2::new(14.0, 12.0), Align2::LEFT_TOP, &t.value, FontId::proportional(size::HEADING + 2.0), color);
    if !t.unit.is_empty() {
        painter.text(Pos2::new(v.right() + 4.0, v.top() + 2.0), Align2::LEFT_TOP, t.unit, FontId::proportional(size::CAPTION), color);
    }
    painter.text(rect.min + Vec2::new(14.0, 40.0), Align2::LEFT_TOP, t.label, FontId::proportional(size::CAPTION), pal.text_dim.color());
    if let Some((a, b, fmt)) = t.cmp {
        let (theirs_text, d) = if fmt == "tier" {
            // Same tier counts as level, whatever the exact averages.
            let d = if tier(a) == tier(b) { 0.0 } else { a - b };
            (if d == 0.0 { "same".to_string() } else { tier(b).to_string() }, d)
        } else {
            (fmt_num(b, fmt), a - b)
        };
        let even = d.abs() <= 0.05;
        let gap_text = if fmt == "tier" {
            String::new()
        } else if even {
            "even".to_string()
        } else {
            format!("{}{}", if d > 0.0 { "+" } else { "−" }, fmt_num(d.abs(), fmt))
        };
        // The rival's line: their color, lifted toward the text so it reads.
        let rival = them_color(pal).lerp_to_gamma(pal.text.color(), 0.4);
        let at = rect.min + Vec2::new(14.0, 62.0);
        let w = painter.text(at, Align2::LEFT_TOP, format!("rival {theirs_text}"), FontId::proportional(size::CAPTION), rival).width();
        painter.text(at + Vec2::new(w + 8.0, 0.0), Align2::LEFT_TOP, gap_text, FontId::proportional(size::CAPTION), delta_color(pal, d));
        // Who leads, at a glance.
        let bar = Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.bottom() - 3.0), Pos2::new(rect.right() - 12.0, rect.bottom() - 1.0));
        painter.rect_filled(bar, 1.0, if even { pal.text_dim.alpha(0.5) } else { delta_color(pal, d) });
    }
}

// ---- badges ------------------------------------------------------------------

fn badges(ui: &mut egui::Ui, pal: &Palette, p: &Profile) {
    widgets::card(pal).inner_margin(Margin::same(14)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        let earned = p.badges.iter().filter(|b| b.earned).count();
        card_title(ui, pal, icon::MEDAL, "Badges", &format!("{earned} of {}", p.badges.len()));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
            for b in &p.badges {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(58.0, 74.0), Sense::hover());
                let painter = ui.painter();
                let tile = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 20.0), Vec2::splat(40.0));
                let color = if b.earned { pal.accent.color() } else { pal.text_dim.alpha(0.35) };
                widgets::paint_icon(painter, tile, badge_glyph(b.kind), 26.0, color);
                let label = if b.earned { pal.text.color() } else { pal.text_dim.color() };
                // Two lines for the longer names.
                let mut job = egui::text::LayoutJob::simple(b.kind.label().into(), FontId::proportional(size::CAPTION - 1.0), label, rect.width());
                job.halign = egui::Align::Center;
                painter.galley(Pos2::new(rect.center().x, rect.top() + 43.0), painter.layout_job(job), label);
                let how = if b.earned { format!("{}. Earned: {}", b.kind.label(), b.kind.how()) } else { format!("{}: {}", b.kind.label(), b.kind.how()) };
                resp.on_hover_text(how);
            }
        });
    });
}

pub fn badge_glyph(k: BadgeKind) -> &'static str {
    match k {
        BadgeKind::Century => icon::DIAMOND,
        BadgeKind::Flawless => icon::SHIELD_CHECK,
        BadgeKind::Marathon => icon::PERSON_SIMPLE_RUN,
        BadgeKind::Streak => icon::FIRE,
        BadgeKind::Winner => icon::CROWN,
    }
}

// ---- small pieces ------------------------------------------------------------

fn fmt_num(v: f64, fmt: &str) -> String {
    match fmt {
        "{:.1}" => format!("{v:.1}"),
        _ => format!("{v:.0}"),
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
        86_400..172_800 => "1 day ago".into(),
        172_800..604_800 => format!("{} days ago", ago / 86_400),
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
