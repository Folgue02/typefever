//! The daily challenge page: today's text to race, and its leaderboard.
//! What's known about today lives in `crate::challenge`.

use super::*;
use crate::backend::asks::{Answer, Ask, NoAnswer};
use crate::challenge::{Challenge, Sent, day_label, time_left};
use crate::widgets::GlassFrame;

impl TypeFever {
    pub(super) fn open_daily(&mut self, dir: Vec2, now: f64) {
        if let Some(why) = self.server_block() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{why}."), now);
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        self.daily_sel = 0;
        self.refresh_daily();
        self.refresh_account();
        self.navigate(Screen::Daily, dir, now);
    }

    /// Back to the menu it's in.
    fn close_daily(&mut self, now: f64) {
        self.play_path = vec![Group::Singleplayer];
        self.play_selected = Group::Singleplayer.entries().iter().position(|e| *e == Entry::Daily).unwrap_or(0);
        self.play_page_since = now;
        self.ui_sound(UiSound::Back, 1.0);
        self.navigate(Screen::Play, -Vec2::X, now);
    }

    /// The current race (or the one on the results) is the daily challenge.
    pub(super) fn is_daily(&self) -> bool {
        self.net.is_none()
            && self.ghost.is_none()
            && self.challenge.racing.as_ref().is_some_and(|d| d.text == self.race_text && d.mode == self.mode.id())
    }

    /// Icon and name of the current race.
    pub(super) fn race_title(&self) -> (&'static str, &'static str) {
        let daily = Entry::Daily;
        if self.is_daily() { (daily.glyph(), daily.label()) } else { (self.mode.glyph(), self.mode.label()) }
    }

    fn refresh_daily(&mut self) {
        if self.backend.is_on() {
            for ask in self.challenge.refresh(crate::daily::now()) {
                self.backend.ask(ask);
            }
        }
    }

    /// An answer from the server.
    pub(super) fn server_answered(&mut self, ask: &Ask, answer: Result<Answer, NoAnswer>, now: f64) {
        if matches!(ask, Ask::Me | Ask::ShowOnBoards(_) | Ask::Export | Ask::DeleteAccount) {
            self.account_answered(ask, answer, now);
            return;
        }
        match (ask, answer.as_ref()) {
            (Ask::Races, Ok(Answer::Races(races))) => {
                self.races_loaded(races.clone());
                self.connection_answered(None, now);
                return;
            }
            (Ask::Races, trouble) => {
                self.connection_answered(Some(trouble.err().unwrap_or(&NoAnswer::Offline)), now);
                return;
            }
            // Shown from memory; the server not having it changes little.
            (Ask::Place { .. }, _) => return,
            (Ask::Replay { race_id }, _) => self.replay_arrived(race_id, &answer, now),
            _ => {}
        }
        let Ask::Replay { race_id } = ask else {
            self.challenge.answered(ask, answer);
            return;
        };
        // The replay asked for last, if you're still here for it.
        if self.daily_watch.as_ref() != Some(race_id) {
            return;
        }
        self.daily_watch = None;
        if !matches!(self.screen, Screen::Daily) || self.transition.is_some() {
            return;
        }
        let replay = match answer {
            Ok(Answer::Replay(r)) => r.into_replay(),
            _ => None,
        };
        match replay {
            Some(r) => self.watch(r, None, now),
            None => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast("Couldn't get that replay. Try again in a moment.", now);
            }
        }
    }

    /// Your run reached the server: your place may have changed.
    pub(super) fn daily_uploaded(&mut self, receipt: &crate::backend::types::RaceReceipt, now: f64) {
        if self.challenge.uploaded(receipt) {
            // Said now: the page is about to move on to the new day.
            if Challenge::was_late(receipt) && !receipt.flagged && !matches!(self.screen, Screen::Racing) {
                self.toast("That daily challenge is over, so your run counts as a normal race.", now);
            }
            self.refresh_daily();
        }
    }

    fn start_daily(&mut self, now: f64) {
        let Some(today) = &self.challenge.today else {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Today's text isn't here yet.", now);
            return;
        };
        let Some(mode) = GameMode::from_id(&today.mode).filter(|m| m.locked().is_none()) else {
            self.toast("Today's challenge needs a newer version of typefever.", now);
            return;
        };
        self.race_text = today.text.clone();
        if let Some(i) = self.passages.iter().position(|p| *p == self.race_text) {
            self.passage = i;
        }
        self.mode = mode;
        self.ghost = None;
        self.challenge.racing = Some(today.clone());
        self.ui_sound(UiSound::Select, 1.0);
        self.restart(now);
    }

    fn watch_selected(&mut self, now: f64) {
        let Some(e) = self.challenge.board.as_ref().and_then(|b| b.entries.get(self.daily_sel)) else { return };
        let race_id = e.race_id.clone();
        let name = e.display_name.clone();
        if self.daily_watch.as_ref() == Some(&race_id) {
            return;
        }
        if self.backend.ask(Ask::Replay { race_id: race_id.clone() }) {
            self.daily_watch = Some(race_id);
            self.ui_sound(UiSound::Select, 1.0);
            self.toast(&format!("Getting {name}'s run…"), now);
        }
    }

    pub(super) fn daily_nav(&mut self, n: Nav, now: f64) {
        let rows = self.challenge.board.as_ref().map_or(0, |b| b.entries.len());
        match n {
            Nav::Down | Nav::Up if rows > 0 => {
                let step = if n == Nav::Down { 1 } else { rows - 1 };
                self.daily_sel = (self.daily_sel.min(rows - 1) + step) % rows;
                self.ui_sound(UiSound::Move, 1.0);
            }
            Nav::Activate => self.start_daily(now),
            Nav::Shortcut(egui::Key::W, m) if !m.ctrl && !m.alt => self.watch_selected(now),
            Nav::Shortcut(egui::Key::R, m) if !m.ctrl && !m.alt => {
                self.ui_sound(UiSound::Select, 1.0);
                self.refresh_daily();
            }
            Nav::Back | Nav::Left => self.close_daily(now),
            _ => {}
        }
    }

    pub(super) fn daily_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let clock = crate::daily::now();
        // Midnight passed with the page open.
        if self.backend.is_on() && self.challenge.is_old(clock) {
            self.refresh_daily();
        }
        let pal = self.pal().clone();
        let narrow = ui.available_width() < size::NARROW;

        ui.add_space(12.0);
        let status = match &self.challenge.today {
            Some(d) => format!("{} · {} words · new text in {}", day_label(&d.day), d.text.split_whitespace().count(), time_left(clock)),
            None => "One text a day, the same for everyone".into(),
        };
        let single = Group::Singleplayer;
        let crumbs = [(icon::HOUSE, "Home"), (single.glyph(), single.label()), (icon::CALENDAR_CHECK, "Daily challenge")];
        let crumb = page_header(ui, &pal, &crumbs, &status, |_| {});

        let ready = self.challenge.today.is_some();
        let bar = Bar {
            back: Some((icon::CARET_LEFT, "Back", "esc")),
            secondary: vec![(icon::ARROW_CLOCKWISE, "Refresh", "r")],
            hints: if self.challenge.board.as_ref().is_some_and(|b| !b.entries.is_empty()) { vec![("j k", "choose"), ("w", "watch a run")] } else { Vec::new() },
            status: if self.challenge.is_waiting() { "Updating…" } else { "" }.into(),
            primary: ready.then_some((icon::FLAG_CHECKERED, if self.has_daily_run() { "Race it again" } else { "Race today's text" }, "enter")),
            ..Default::default()
        };
        let mut picked = None;
        let hit = page_with_bar(ui, &pal, &bar, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if narrow {
                    self.standing_card(ui, &pal);
                    ui.add_space(12.0);
                    picked = self.daily_board(ui, &pal);
                    return;
                }
                let gap = 20.0;
                let main_w = ui.available_width() - size::SIDE - gap;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.vertical(|ui| {
                        ui.set_width(main_w);
                        picked = self.daily_board(ui, &pal);
                    });
                    ui.add_space(gap);
                    ui.vertical(|ui| {
                        ui.set_width(size::SIDE);
                        self.standing_card(ui, &pal);
                        ui.add_space(12.0);
                        rules_card(ui, &pal);
                    });
                });
            });
        });
        match crumb {
            Some(0) => return self.go_home(now),
            Some(_) => return self.close_daily(now),
            None => {}
        }
        if let Some((i, watch)) = picked {
            self.daily_sel = i;
            if watch {
                self.watch_selected(now);
            } else {
                self.ui_sound(UiSound::Move, 1.0);
            }
        }
        match hit {
            Some(BarHit::Back) => self.close_daily(now),
            Some(BarHit::Primary) => self.start_daily(now),
            Some(BarHit::Secondary(_)) => {
                self.ui_sound(UiSound::Select, 1.0);
                self.refresh_daily();
            }
            None => {}
        }
    }

    fn has_daily_run(&self) -> bool {
        self.challenge.sent != Sent::Nothing || self.challenge.board.as_ref().is_some_and(|b| b.you.is_some())
    }

    /// Today's leaderboard. Returns the row clicked, and whether to watch it.
    fn daily_board(&self, ui: &mut egui::Ui, pal: &Palette) -> Option<(usize, bool)> {
        let c = &self.challenge;
        let dim = pal.text_dim.color();
        let me = self.online.me();
        let mut picked = None;
        widgets::card(pal).inner_margin(Margin::same(10)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            let say = |ui: &mut egui::Ui, glyph: &str, text: &str| {
                ui.add_space(14.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(format!("{glyph}  {text}")).size(size::BODY).color(dim));
                });
                ui.add_space(14.0);
            };
            let Some(board) = &c.board else {
                match &c.problem {
                    Some(why) => say(ui, icon::WIFI_SLASH, trouble(why)),
                    None => say(ui, icon::HOURGLASS, "Getting today's leaderboard…"),
                }
                return;
            };
            if let Some(why) = &c.problem {
                say(ui, icon::WIFI_SLASH, trouble(why));
            }
            if board.entries.is_empty() {
                say(ui, icon::TROPHY, "Nobody has raced it yet. Be the first.");
                return;
            }
            let wide = ui.available_width() >= 520.0;
            let selected = self.daily_sel.min(board.entries.len() - 1);
            // Follow the keyboard selection when it moves.
            let key = egui::Id::unique("daily_board_sel");
            let moved = ui.data(|d| d.get_temp::<usize>(key)).is_some_and(|s| s != selected);
            ui.data_mut(|d| d.insert_temp(key, selected));
            for (i, e) in board.entries.iter().enumerate() {
                let id = e.steam_id.parse().unwrap_or(0);
                let row = PlayerRow {
                    id,
                    name: &e.display_name,
                    avatar: self.avatars.get(&id).map(|t| t.id()),
                    lead: Some(ordinal(e.place as usize)),
                    tags: if id == me { vec![("you".into(), false)] } else { Vec::new() },
                    value: Some((format!("{:.0}", e.wpm), "wpm")),
                    cols: if wide { vec![format!("{:.1}%", e.accuracy * 100.0)] } else { Vec::new() },
                    selected: i == selected,
                    you: id == me,
                    actions: vec![(icon::PLAY, "watch", "w")],
                    ..Default::default()
                };
                let hit = player_row(ui, pal, &row);
                if i == selected && moved {
                    hit.row.scroll_to_me(None);
                }
                if hit.action.is_some() {
                    picked = Some((i, true));
                } else if hit.row.clicked() {
                    picked = Some((i, false));
                }
            }
            if let Some(y) = c.you_below() {
                ui.add_space(6.0);
                let row = PlayerRow {
                    id: me,
                    name: &self.username,
                    avatar: self.avatars.get(&me).map(|t| t.id()),
                    lead: Some(y.place.to_string()),
                    tags: vec![("you".into(), false)],
                    value: Some((format!("{:.0}", y.wpm), "wpm")),
                    you: true,
                    ..Default::default()
                };
                player_row(ui, pal, &row);
            }
        });
        picked
    }

    /// Your best on today's text, and where your latest run is.
    pub(super) fn standing_card(&self, ui: &mut egui::Ui, pal: &Palette) {
        let c = &self.challenge;
        widgets::card(pal).inner_margin(Margin::same(16)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(format!("{}  You, on today's text", icon::CALENDAR_CHECK)).size(size::SMALL).color(pal.text_dim.color()));
            ui.add_space(6.0);
            match c.board.as_ref().and_then(|b| b.you.as_ref()) {
                Some(y) => {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(ordinal(y.place as usize)).size(size::DISPLAY).color(pal.accent.color()));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(format!("best {:.0} wpm", y.wpm)).size(size::LABEL).color(pal.text.color()));
                    });
                }
                None if self.account.show == Some(false) => {
                    ui.label(egui::RichText::new("Hidden").size(size::HEADING).color(pal.text.color()));
                    ui.label(egui::RichText::new("You're off the leaderboards. Change it in Settings › Privacy.").size(size::SMALL).color(pal.text_dim.color()));
                }
                // Raced or not: the server doesn't say why someone has no place.
                None if matches!(c.sent, Sent::Nothing | Sent::Counted) => {
                    let text = if c.board.is_some() { "No place yet" } else { "No leaderboard yet" };
                    ui.label(egui::RichText::new(text).size(size::HEADING).color(pal.text.color()));
                }
                None => {}
            }
            let note = match &c.sent {
                Sent::Nothing | Sent::Counted => None,
                Sent::Sending(_) => Some((icon::HOURGLASS, "Sending your last run…")),
                Sent::Flagged => Some((icon::WARNING, "Your last run looked automated to the server, so it doesn't count.")),
                Sent::Refused => Some((icon::WARNING, "The server didn't accept your last run.")),
                Sent::Lost => Some((icon::WARNING, "Your last run didn't reach the server, so it doesn't count.")),
            };
            if let Some((glyph, text)) = note {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(format!("{glyph}  {text}")).size(size::SMALL).color(pal.text_dim.color()));
            }
        });
    }
}

fn trouble(why: &NoAnswer) -> &'static str {
    match why {
        NoAnswer::Offline => "Can't reach the server. Press r to try again.",
        NoAnswer::Outdated => "Update typefever to play the daily challenge.",
        NoAnswer::Refused(_) => "The server had no answer. Press r to try again.",
    }
}

fn rules_card(ui: &mut egui::Ui, pal: &Palette) {
    widgets::card(pal).inner_margin(Margin::same(16)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        for (glyph, text) in [
            (icon::USERS_THREE, "Everyone gets the same text"),
            (icon::REPEAT, "Race it as often as you like"),
            (icon::TROPHY, "Your fastest run counts"),
            (icon::CLOCK, "A new text at midnight UTC"),
        ] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(egui::RichText::new(glyph).size(size::BODY).color(pal.accent.color()));
                ui.label(egui::RichText::new(text).size(size::SMALL).color(pal.text_dim.color()));
            });
        }
    });
}
