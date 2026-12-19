//! Multiplayer results: the custom match scoreboard (and, from the casual
//! lobby, the round standings), with a details dialog for any player.
//!
//! Each round's finishes are logged here as they arrive, so the details
//! dialog can show a player's numbers for any round of the match or set.

use super::*;

mod match_results;
mod standings;

/// Everyone's finish in one round, keyed by (match or set id, round).
pub(super) struct RoundLog {
    pub(super) key: (u32, u8),
    pub(super) finishes: Vec<(u64, Finish)>,
}

/// Which results list is open and what's selected in it.
#[derive(Default)]
pub(super) struct ResultsView {
    /// 0 = all rounds (or this set), n = round n.
    pub(super) view: usize,
    /// Selected player id.
    pub(super) player: Option<u64>,
    /// Player whose details dialog is open.
    pub(super) details: Option<u64>,
}

/// A player as the results lists show them.
#[derive(Clone)]
struct Who {
    id: u64,
    name: String,
    level: Option<u32>,
    gone: bool,
}

impl TypeFever {
    /// The key of the round being raced or just raced: (match or set id, round).
    fn round_key(&self) -> Option<(u32, u8)> {
        let net = self.net.as_ref()?;
        match (&net.round, &net.set) {
            (Some(r), _) => Some((r.id, r.round)),
            (None, Some(s)) => Some((s.id, s.round)),
            _ => None,
        }
    }

    /// Record this round's finishes as they come in.
    pub(in crate::app) fn update_round_log(&mut self, now: f64) {
        let Some(key) = self.round_key() else { return };
        let finishes: Vec<(u64, Finish)> = self.standings(now).iter().filter_map(|s| s.done.map(|f| (s.id, f))).collect();
        match self.round_log.iter_mut().find(|l| l.key == key) {
            Some(l) => {
                for (id, f) in finishes {
                    if !l.finishes.iter().any(|(p, _)| *p == id) {
                        l.finishes.push((id, f));
                    }
                }
            }
            None => {
                self.round_log.push(RoundLog { key, finishes });
                // Keep the last few matches' worth.
                if self.round_log.len() > 60 {
                    self.round_log.remove(0);
                }
            }
        }
    }

    fn logged(&self, id: u32, round: u8, player: u64) -> Option<Finish> {
        let l = self.round_log.iter().find(|l| l.key == (id, round))?;
        l.finishes.iter().find(|(p, _)| *p == player).map(|(_, f)| *f)
    }

    /// Name, level and whether they left, for anyone in this match.
    fn who(&self, id: u64, now: f64) -> Who {
        let me = self.online.me();
        if id == me {
            return Who { id, name: self.username.clone(), level: Some(self.history.level().0), gone: false };
        }
        match self.online.members().iter().find(|m| m.id == id) {
            Some(m) => Who { id, name: m.name.clone(), level: m.level, gone: false },
            None => {
                let name = self.standings(now).into_iter().find(|s| s.id == id).map_or_else(|| "someone".to_string(), |s| s.name);
                Who { id, name, level: None, gone: true }
            }
        }
    }

    /// Your level after this race and the XP it earned. Uses your history
    /// when the race earned nothing (or wasn't yours), so it always matches
    /// the profile corner.
    pub(in crate::app) fn results_level(&self) -> (u32, f64) {
        let (before, after) = self.results_xp;
        if after <= 0.0 {
            return (self.history.level().0, 0.0);
        }
        (crate::history::level_of(after).0, (after - before).max(0.0))
    }

    /// Keys on the multiplayer results pages.
    pub(in crate::app) fn online_results_nav(&mut self, n: Nav, now: f64) {
        if self.results_view.details.is_some() {
            self.details_nav(n, now);
        } else if self.custom_results_shown() {
            self.custom_results_nav(n, now);
        } else if self.standings_shown() {
            self.standings_nav(n, now);
        }
    }

    fn details_nav(&mut self, n: Nav, now: f64) {
        let Some(id) = self.results_view.details else { return };
        match n {
            Nav::Back | Nav::Activate => {
                self.results_view.details = None;
                self.ui_sound(UiSound::Back, 1.0);
            }
            Nav::Shortcut(egui::Key::P, _) => {
                self.results_view.details = None;
                self.view_profile(id, now);
            }
            Nav::Shortcut(egui::Key::W, _) if id == self.online.me() => {
                self.results_view.details = None;
                self.results_action(2, now);
            }
            Nav::Shortcut(egui::Key::W, _) => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast("Only your own races are recorded for replays.", now);
            }
            _ => {}
        }
    }

    /// The rounds `id` raced in the view: (round, their finish if logged).
    pub(super) fn details_rounds(&self, id: u64) -> (u32, Vec<(u8, Option<Finish>)>) {
        let Some((key, live)) = self.round_key() else { return (0, Vec::new()) };
        let key: u32 = key;
        let played: Vec<u8> = match &self.custom_match {
            Some(m) if self.custom_results_shown() => {
                let n = self.match_rounds(m) as u8;
                (1..=n).filter(|r| m.results.get(*r as usize - 1).is_none_or(|res| res.wpm.iter().any(|(p, _)| *p == id)) || self.logged(key, *r, id).is_some()).collect()
            }
            _ => (1..=live).collect(),
        };
        let rounds = match self.results_view.view {
            0 => played,
            v => vec![v as u8],
        };
        (key, rounds.into_iter().map(|r| (r, self.logged(key, r, id))).collect())
    }

    /// Player details: their numbers for the round in view, or each round's.
    pub(in crate::app) fn player_details(&mut self, ctx: &egui::Context, now: f64) {
        let pal = self.pal().clone();
        let dim = pal.text_dim.color();
        let Some(id) = self.results_view.details else { return };
        let who = self.who(id, now);
        let me = self.online.me();
        let (_, rounds) = self.details_rounds(id);
        let got: Vec<Finish> = rounds.iter().filter_map(|(_, f)| *f).collect();
        let mean = |f: &dyn Fn(&Finish) -> f32| (!got.is_empty()).then(|| got.iter().map(f).sum::<f32>() / got.len() as f32);
        let team = self.custom_match.as_ref().filter(|_| self.custom_results_shown()).and_then(|m| m.team_of(id));
        let view = self.results_view.view;
        let mut sub = Vec::new();
        if let Some(t) = team {
            sub.push(custom::TEAMS[t as usize].to_string());
        }
        sub.push(if view == 0 { if team.is_some() { "all rounds".into() } else { "this set".into() } } else { format!("round {view}") });
        if who.gone {
            sub.push("left".into());
        }
        // Your own race in view: the speed graph and missed keys too.
        let current = self.round_key().map(|k| k.1);
        let mine = (id == me && (view == 0 && rounds.len() == 1 || current == Some(view as u8))).then(|| match &self.screen {
            Screen::Results(r) => Some(r.clone()),
            _ => None,
        });
        let result = mine.flatten();
        let can_replay = id == me && self.results_replay.is_some();
        let avatar = self.avatars.get(&id).map(|t| t.id());
        let mut act = None;
        let closed = dialog(
            ctx,
            &pal,
            "player_details",
            icon::USER,
            &who.name,
            620.0,
            |ui| {
                ui.horizontal(|ui| {
                    let (av, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                    match avatar {
                        Some(t) => widgets::avatar_image(ui.painter(), av, t),
                        None => {
                            let initials: String = who.name.chars().take(2).collect::<String>().to_uppercase();
                            widgets::avatar(ui.painter(), av, &initials, &pal, (id % 3) as usize);
                        }
                    }
                    if let Some(l) = who.level {
                        widgets::level_badge(ui.painter(), av, l, &pal);
                    }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(sub.join(" · ")).size(size::SMALL).color(dim));
                });
                ui.add_space(12.0);
                if got.is_empty() {
                    ui.label(egui::RichText::new("No numbers for this round: they didn't finish, or their result never arrived.").size(size::SMALL).color(dim));
                } else {
                    let tiles = [
                        ("wpm", mean(&|f| f.wpm).map(|v| format!("{v:.0}")), true),
                        ("accuracy", mean(&|f| f.accuracy).map(|v| format!("{:.1}%", v * 100.0)), false),
                        ("errors", mean(&|f| f.errors as f32).map(|v| format!("{v:.0}")), false),
                        ("raw wpm", mean(&|f| f.raw).filter(|v| *v > 0.0).map(|v| format!("{v:.0}")), false),
                        ("time", mean(&|f| f.seconds).map(|v| format_time(v as f64)), false),
                        ("consistency", mean(&|f| f.consistency).filter(|v| *v > 0.0).map(|v| format!("{v:.0}%")), false),
                    ];
                    let cols = if ui.available_width() < 420.0 { 2 } else { 3 };
                    for chunk in tiles.chunks(cols) {
                        ui.columns(cols, |c| {
                            for (ui, (label, value, accent)) in c.iter_mut().zip(chunk) {
                                egui::Frame::new().fill(pal.background.alpha(0.45)).corner_radius(10).inner_margin(Margin::same(12)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(egui::RichText::new(*label).size(size::CAPTION).color(dim));
                                    let color = if *accent { pal.accent.color() } else { pal.text.color() };
                                    ui.label(egui::RichText::new(value.clone().unwrap_or_else(|| "–".into())).size(size::TITLE).color(color));
                                });
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
                // Each round, in the all-rounds view.
                if view == 0 && rounds.len() > 1 {
                    ui.add_space(6.0);
                    egui::Grid::new("details_rounds").num_columns(5).spacing([24.0, 6.0]).striped(true).show(ui, |ui| {
                        for h in ["round", "wpm", "accuracy", "errors", "time"] {
                            ui.label(egui::RichText::new(h).size(size::CAPTION).color(dim));
                        }
                        ui.end_row();
                        for (r, f) in &rounds {
                            ui.label(egui::RichText::new(format!("R{r}")).size(size::SMALL));
                            match f {
                                Some(f) => {
                                    ui.label(egui::RichText::new(format!("{:.0}", f.wpm)).size(size::SMALL));
                                    ui.label(egui::RichText::new(format!("{:.1}%", f.accuracy * 100.0)).size(size::SMALL));
                                    ui.label(egui::RichText::new(f.errors.to_string()).size(size::SMALL));
                                    ui.label(egui::RichText::new(format_time(f.seconds as f64)).size(size::SMALL));
                                }
                                None => {
                                    for _ in 0..4 {
                                        ui.label(egui::RichText::new("–").size(size::SMALL).color(dim));
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
                }
                if let Some(r) = &result {
                    ui.add_space(10.0);
                    widgets::section_label(ui, &pal, icon::CHART_LINE_UP, "speed over this race");
                    let points: PlotPoints = r.samples.iter().map(|s| [s.t, s.wpm]).collect();
                    widgets::chart(ui, &pal, "details_plot", points, "seconds");
                    let mut missed: Vec<_> = r.missed.iter().collect();
                    missed.sort_by(|a, b| b.1.cmp(a.1));
                    if !missed.is_empty() {
                        ui.add_space(8.0);
                        widgets::section_label(ui, &pal, icon::TARGET, "most missed keys");
                        ui.horizontal_wrapped(|ui| {
                            for (c, n) in missed.into_iter().take(8) {
                                let key = if *c == ' ' { "space".to_string() } else { c.to_string() };
                                widgets::chip(ui, &pal, "", &format!("{key}  ×{n}"));
                            }
                        });
                    }
                }
            },
            |ui| {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if action_button(ui, &pal, icon::USER, if id == me { "Your stats" } else { "Profile" }, "p", false).clicked() {
                        act = Some(Nav::Shortcut(egui::Key::P, egui::Modifiers::NONE));
                    }
                    if can_replay && action_button(ui, &pal, icon::PLAY, "Watch replay", "w", false).clicked() {
                        act = Some(Nav::Shortcut(egui::Key::W, egui::Modifiers::NONE));
                    }
                });
            },
        );
        if closed {
            act = Some(Nav::Back);
        }
        if let Some(n) = act {
            self.details_nav(n, now);
        }
    }
}
