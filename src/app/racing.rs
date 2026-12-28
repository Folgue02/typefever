//! Racing and results, solo or online.

use super::*;
use crate::backend::types::{RaceKind, RaceUpload};

impl TypeFever {
    pub(super) fn random_passage(&mut self) -> usize {
        if self.passages.len() > 1 {
            let mut next = self.passage;
            while next == self.passage {
                next = rand::random_range(0..self.passages.len());
            }
            self.passage = next;
        }
        self.passage
    }

    /// New text for the current mode, then start.
    pub(super) fn new_passage(&mut self, now: f64) {
        // The day has one text: start it over.
        if self.is_daily() {
            self.restart(now);
            return;
        }
        if self.mode == GameMode::Ghost {
            // Your best run so far, which may be the one you just beat.
            match self.replays.best(&self.history) {
                Some(ts) => self.start_ghost(ts, now),
                None => self.toast("Finish a race first, then race its ghost.", now),
            }
            return;
        }
        self.ghost = None;
        self.race_text = self.text_for(self.mode);
        self.restart(now);
    }

    /// A fresh text for `mode`.
    pub(super) fn text_for(&mut self, mode: GameMode) -> String {
        if mode == GameMode::Words {
            random_words(WORDS_PER_RACE)
        } else if mode.time_limit().is_some() {
            // Timed modes chain passages so the text never runs out.
            let parts: Vec<String> = (0..10).map(|_| {
                let i = self.random_passage();
                self.passages[i].clone()
            }).collect();
            parts.join(" ")
        } else {
            let i = self.random_passage();
            self.passages[i].clone()
        }
    }

    pub(super) fn start_mode(&mut self, mode: GameMode, now: f64) {
        if let Some(why) = mode.locked() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{}: {why}.", mode.label()), now);
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        self.mode = mode;
        self.challenge.racing = None;
        self.new_passage(now);
    }

    /// Starts a solo race on the current text.
    pub(super) fn restart(&mut self, now: f64) {
        // An online race that's over would lend this one its old clock.
        self.net = None;
        let limit = match &mut self.ghost {
            Some(g) => {
                g.head = Playhead::new(&g.replay);
                g.replay.time_limit
            }
            None => self.mode.time_limit(),
        };
        self.race = match limit {
            Some(limit) => Race::timed(&self.race_text, limit),
            None => Race::new(&self.race_text),
        };
        let dir = if matches!(self.screen, Screen::Home) { Vec2::X } else { Vec2::Y };
        self.navigate(Screen::Racing, dir, now);
    }

    /// Tells the others you stopped racing, so they show you as left.
    pub(super) fn send_quit(&mut self) {
        if let Some(net) = &self.net
            && !self.race.is_finished()
        {
            self.online.send(&Msg::Quit { race: net.id }, true);
        }
    }

    /// You're in an online custom match (playing or between its rounds).
    pub(super) fn in_custom_match(&self) -> bool {
        self.custom_match.is_some() && self.net.as_ref().is_some_and(|n| n.round.is_some()) && self.online.in_lobby()
    }

    /// Leaving a custom match: the leader's next round would pull you back in,
    /// so you leave the squad (after the leave dialog).
    pub(super) fn leave_custom_match(&mut self, now: f64) {
        self.ask_leave_lobby(now);
    }

    /// 0: next race, 1: retry the same text, 2: watch the replay. (Esc goes home.)
    pub(super) fn results_action(&mut self, action: usize, now: f64) {
        let in_round = self.net.as_ref().is_some_and(|n| n.round.is_some());
        if in_round && self.online.in_lobby() {
            let running = self.custom_match.as_ref().is_some_and(|m| !m.is_over());
            match (running, action) {
                // Mid-match, Enter plays on: setup (and its "Start match") only once it's over.
                (true, 0) => {
                    if !self.online.is_host() {
                        self.ui_sound(UiSound::Back, 0.9);
                        self.toast(&format!("The next round starts on its own, or when {} starts it.", self.leader_name()), now);
                    } else if self.round_over_at.is_some() {
                        self.start_round(now);
                    } else {
                        self.ui_sound(UiSound::Back, 0.9);
                        self.toast("This round isn't over yet.", now);
                    }
                    return;
                }
                (true, 1) => {
                    if self.online.is_host() {
                        self.end_match(now);
                    } else {
                        self.leave_custom_match(now);
                    }
                    return;
                }
                (false, 0) => {
                    self.ui_sound(UiSound::Select, 1.0);
                    self.custom_sel = 0;
                    self.custom_team = 0;
                    self.navigate(Screen::Custom, -Vec2::X, now);
                    return;
                }
                (false, 1) => {
                    if self.leader_check(now) {
                        self.custom_start(now);
                    }
                    return;
                }
                _ => {}
            }
        }
        if self.net.as_ref().is_some_and(|n| n.set.is_some()) && self.is_casual() {
            match action {
                0 => {
                    self.ui_sound(UiSound::Select, 1.0);
                    self.navigate(Screen::Lobby, -Vec2::X, now);
                    return;
                }
                1 => {
                    self.ask_leave_lobby(now);
                    return;
                }
                _ => {}
            }
        }
        if self.net.is_some() && self.online.in_lobby() {
            match action {
                0 => {
                    self.ui_sound(UiSound::Select, 1.0);
                    if self.online.is_host() {
                        self.online.set_racing(false);
                    }
                    self.leave_net_race(now);
                    return;
                }
                1 => {
                    self.host_start(now);
                    return;
                }
                _ => {}
            }
        }
        match action {
            2 => match self.results_replay {
                Some(ts) => self.open_replay(ts, Some(self.history.records.len()), now),
                None => {
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("This race couldn't be recorded.", now);
                }
            },
            0 if self.is_daily() => self.open_daily(-Vec2::X, now),
            0 => {
                self.ui_sound(UiSound::Select, 1.0);
                self.new_passage(now);
            }
            1 => {
                self.ui_sound(UiSound::Select, 1.0);
                self.restart(now);
            }
            _ => self.go_home(now),
        }
    }

    pub(super) fn race_input(&mut self, ctx: &egui::Context, now: f64) {
        let events = ctx.input(|i| i.events.clone());
        // Shift as it was for the key press each letter came from.
        let mut shift = ctx.input(|i| i.modifiers.shift);
        // Online: keys wait for the countdown, and the clock starts at "go"
        // for everyone, typing or not.
        let online = self.net.as_ref().map(|n| n.go_at);
        if let Some(go_at) = online
            && now >= go_at {
                self.race.start_at(go_at);
            }
        let waiting = online.is_some_and(|go| now < go);
        for event in events {
            if let egui::Event::Key { pressed: true, modifiers, .. } = &event {
                shift = modifiers.shift;
            }
            match event {
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }
                    if online.is_some() && self.online.is_host() && self.net.as_ref().is_some_and(|n| n.round.is_some()) =>
                {
                    // The leader keeps the match going.
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("You lead this match, so you finish the round. You can end the match from the results.", now);
                }
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } if online.is_some() && self.in_custom_match() => {
                    // Esc leaves this round only; you stay in the squad and
                    // the next round pulls you back in.
                    self.send_quit();
                    if let Some(net) = &mut self.net {
                        net.quit = true;
                    }
                    self.ui_sound(UiSound::Back, 1.0);
                    self.toast("You left this round. x on the squad page leaves the squad.", now);
                    self.navigate(Screen::Home, -Vec2::X, now);
                    return;
                }
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } if online.is_some() && self.net.as_ref().is_some_and(|n| n.set.is_some()) => {
                    // A casual round goes on without you; you race the next one.
                    self.send_quit();
                    if let Some(net) = &mut self.net {
                        net.quit = true;
                    }
                    self.ui_sound(UiSound::Back, 1.0);
                    self.toast("You left this round. You'll race the next one.", now);
                    self.navigate(Screen::Lobby, -Vec2::X, now);
                    return;
                }
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } if online.is_some() => {
                    // Leaving an online race; the others race on.
                    self.send_quit();
                    self.net = None;
                    self.ui_sound(UiSound::Back, 1.0);
                    self.leave_net_race(now);
                    return;
                }
                _ if waiting => {}
                egui::Event::Key { key: egui::Key::Tab, pressed: true, .. } if online.is_some() => {}
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => match key {
                    egui::Key::Tab => self.new_passage(now),
                    // First Esc resets the race, a second one goes home.
                    egui::Key::Escape if self.race.has_started() => self.restart(now),
                    egui::Key::Escape if self.is_daily() => self.open_daily(-Vec2::X, now),
                    egui::Key::Escape => self.go_home(now),
                    egui::Key::Backspace if modifiers.ctrl || modifiers.alt => self.race.delete_word(now),
                    egui::Key::Backspace => self.race.backspace(now),
                    _ => {}
                },
                egui::Event::Text(text) => {
                    for c in text.chars() {
                        self.caps.letter(c, shift);
                        // A key that no longer goes in gets the same alarm as a
                        // wrong one: silence would look like a broken keyboard.
                        let dropped = self.race.is_blocked();
                        if self.race.type_char(c, now) == Keystroke::Wrong || dropped {
                            self.last_error_at = now;
                            let s = &self.settings.sound;
                            if s.error_sound {
                                self.sfx.error(s.style, s.volume);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(end) = self.round_end().filter(|&end| now >= end) {
            self.race.cut(end);
        }
        self.race.tick(now);
        if let Some(result) = self.race.result() {
            let in_round = self.net.as_ref().is_some_and(|n| n.round.is_some());
            let place = self.finish_online(&result, now);
            // Custom rounds earn XP but no places or bests.
            let place = if in_round { None } else { place };
            let xp_before = self.history.xp();
            let mut timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            // Replays are named by timestamp, so two races can't share one.
            if let Some(last) = self.history.records.last() {
                timestamp = timestamp.max(last.timestamp + 1);
            }
            let record = RaceRecord {
                timestamp,
                passage: self.passage,
                wpm: result.wpm,
                accuracy: result.accuracy,
                seconds: result.seconds,
                mode: if in_round { crate::history::MATCH_MODE.into() } else { self.mode.id().to_string() },
                place,
                keys: self.race.key_counts(),
            };
            let ghost = self.ghost.as_ref().filter(|_| self.net.is_none()).map(|g| match g.replay.time_limit {
                Some(_) => Gap::Wpm(result.wpm - g.replay.wpm),
                None => Gap::Seconds(g.replay.seconds - result.seconds),
            });
            let recap = Recap::new(&self.history.records, &record, ghost);
            self.history.push(record);
            if let Some(net) = self.net.as_mut().filter(|_| !in_round) {
                net.unsettled = Some((now, timestamp));
            }
            if self.net.as_ref().is_some_and(|n| n.set.is_some()) {
                self.online.set_last(result.wpm as f32);
            }
            self.results_xp = (xp_before, self.history.xp());
            self.results_replay = None;
            if !result.inputs.is_empty() {
                let replay = Replay {
                    version: crate::replay::VERSION,
                    timestamp,
                    mode: self.mode.id().to_string(),
                    name: self.username.clone(),
                    text: self.race_text.clone(),
                    time_limit: self.race.time_limit(),
                    wpm: result.wpm,
                    accuracy: result.accuracy,
                    seconds: result.seconds,
                    inputs: result.inputs.clone(),
                };
                self.replays.save(&replay, &self.history);
                self.upload(&replay);
                self.results_replay = self.replays.has(timestamp).then_some(timestamp);
            }
            // Custom matches: all rounds once it's over, else the round just raced.
            let view = match &self.custom_match {
                Some(m) if !m.is_over() && self.net.as_ref().is_some_and(|n| n.round.is_some()) => self.net.as_ref().and_then(|n| n.round.as_ref()).map_or(0, |r| r.round as usize),
                // Casual: the round just raced.
                _ => self.net.as_ref().and_then(|n| n.set.as_ref()).map_or(0, |s| s.round as usize),
            };
            self.results_view = ResultsView { view, player: Some(self.online.me()), details: None };
            self.celebrate(recap, now);
            self.navigate(Screen::Results(result), Vec2::Y, now);
        }
    }

    /// Queues a finished race for the server, if it's one that counts.
    fn upload(&mut self, replay: &Replay) {
        // Not typed to the end: the round's time ran out.
        if self.race.was_cut() {
            return;
        }
        let kind = match &self.net {
            None if self.is_daily() => RaceKind::Daily,
            None => RaceKind::Solo,
            Some(n) if n.round.is_some() => return,
            Some(n) if n.set.is_some() => RaceKind::Casual,
            Some(_) => RaceKind::Squad,
        };
        if let Some(race) = RaceUpload::new(kind, None, replay) {
            if kind == RaceKind::Daily && self.backend.is_on() {
                self.challenge.sent = crate::challenge::Sent::Sending(race.client_race_id.clone());
            }
            self.backend.upload(race);
        }
    }

    pub(super) fn race_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        // The ghost runs on your race's clock: it starts with your first key.
        let ghost_t = if self.race.has_started() { self.race.elapsed(now) } else { -1.0 };
        if let Some(g) = &mut self.ghost {
            g.head.seek(&g.replay, ghost_t);
        }
        let race = &self.race;
        ui.add_space(16.0);

        let progress = ui.ctx().animate_value_with_time(egui::Id::unique("progress"), race.progress_at(now), 0.15);
        let timed = race.time_limit().is_some();
        let look = self.settings.race.clone();
        if let (Some(round), Some(m)) = (self.net.as_ref().and_then(|n| n.round.as_ref()), &self.custom_match) {
            let score = m.score();
            let mut line = format!("{}  Round {} of {}   ·   {} {} – {} {}", icon::SWORD, round.round, round.rounds, custom::TEAMS[0], score[0], score[1], custom::TEAMS[1]);
            let first_done = self.net.as_ref().is_some_and(|n| n.racers.iter().any(|r| r.done.is_some())) || race.is_finished();
            if let Some(end) = self.round_end().filter(|_| first_done) {
                line += &format!("   ·   round ends in {:.0} s", (end - now).max(0.0).ceil());
            }
            ui.label(egui::RichText::new(line).size(size::BODY).color(pal.text_dim.color()));
            ui.add_space(14.0);
        }
        if let Some(mut line) = self.net.as_ref().filter(|n| n.set.is_some()).and_then(|_| self.casual_line(now)) {
            let first_done = self.net.as_ref().is_some_and(|n| n.racers.iter().any(|r| r.done.is_some())) || race.is_finished();
            if let Some(end) = self.round_end().filter(|_| first_done) {
                line += &format!("   ·   round ends in {:.0} s", (end - now).max(0.0).ceil());
            }
            ui.label(egui::RichText::new(line).size(size::BODY).color(pal.text_dim.color()));
            ui.add_space(14.0);
        }
        if self.net.is_some() {
            // Online: everyone, best first.
            let standings = self.standings(now);
            let total = race.text().len().max(1) as f32;
            let lead = standings.iter().map(|s| s.typed).max().unwrap_or(0).max(1) as f32;
            let team = |id: u64| self.custom_match.as_ref().filter(|_| self.net.as_ref().is_some_and(|n| n.round.is_some())).and_then(|m| m.team_of(id));
            let names: Vec<String> = standings
                .iter()
                .map(|s| {
                    let name = if s.gone { format!("{} · left", s.name) } else { s.name.clone() };
                    match team(s.id) {
                        Some(t) => format!("{name}  ·  {}", custom::TEAMS[t as usize]),
                        None => name,
                    }
                })
                .collect();
            // Rows keep a fixed order (you, then join order) so they don't
            // jump around while you type; places show as racers finish.
            let join_order = |id: u64| self.net.as_ref().and_then(|n| n.racers.iter().position(|r| r.id == id)).unwrap_or(0);
            let mut rows: Vec<usize> = (0..standings.len()).collect();
            rows.sort_by_key(|&i| (!standings[i].you, join_order(standings[i].id)));
            for i in rows {
                let s = &standings[i];
                let share = if timed { s.typed as f32 / lead * race.progress_at(now) } else { s.typed as f32 / total };
                let shown = if s.you { progress } else { share };
                let p = ui.ctx().animate_value_with_time(egui::Id::unique(("net_progress", s.id)), shown, 0.15);
                let wpm = match s.done {
                    Some(f) => Some(f.wpm as f64),
                    None if s.you => look.live_stats.then(|| race.wpm(now)),
                    None => look.live_stats.then_some(s.wpm as f64),
                };
                racer_row(
                    ui,
                    &pal,
                    &Racer {
                        name: &names[i],
                        seed: (s.id % 3) as usize,
                        progress: p,
                        wpm,
                        you: s.you,
                        avatar: self.avatars.get(&s.id).map(|t| t.id()),
                        place: s.done.map(|_| i + 1),
                        gone: s.gone && s.done.is_none(),
                    },
                );
                ui.add_space(10.0);
            }
        } else if look.progress_bar {
            let mut racers = vec![Racer {
                name: &self.username,
                seed: 0,
                progress,
                wpm: look.live_stats.then(|| race.wpm(now)),
                you: true,
                avatar: self.avatars.get(&self.online.me()).map(|t| t.id()),
                place: None,
                gone: false,
            }];
            if let Some(g) = &self.ghost {
                let gt = g.head.now(&g.replay);
                racers.push(Racer {
                    name: "Ghost",
                    seed: 1,
                    progress: ui.ctx().animate_value_with_time(egui::Id::unique("ghost_progress"), g.head.race.progress_at(gt), 0.15),
                    wpm: look.live_stats.then(|| g.head.race.wpm(gt)),
                    you: false,
                    avatar: None,
                    place: None,
                    gone: false,
                });
            }
            for r in &racers {
                racer_row(ui, &pal, r);
                ui.add_space(10.0);
            }
        } else {
            ui.add_space(12.0);
        }

        self.race_strip(ui, &pal, now);
        ui.add_space(6.0);
        const FLASH: f64 = 0.3;
        let flash = (1.0 - (now - self.last_error_at) / FLASH).clamp(0.0, 1.0) as f32;
        if flash > 0.0 {
            ui.ctx().request_repaint();
        }
        // The text gets what's left once the key hints have their place, so
        // they never fall off the window.
        const HINT_GAP: f32 = 14.0;
        let hints_h = if ui.available_width() < 520.0 { 52.0 } else { 26.0 };
        let room = ui.available_height() - HINT_GAP - hints_h;
        self.passage_card(ui, &pal, race, now, flash, room);

        let countdown = self.net.as_ref().map(|n| n.go_at - now);
        if let Some(left) = countdown
            && left > -0.7
        {
            paint_countdown(ui.ctx(), &pal, left);
        }
        ui.add_space(HINT_GAP);
        let leads_round = self.online.is_host() && self.net.as_ref().is_some_and(|n| n.round.is_some());
        let casual_round = self.net.as_ref().is_some_and(|n| n.set.is_some());
        let hints: &[(&str, &str)] = if leads_round {
            &[("ctrl ⌫", "delete word")]
        } else if casual_round {
            &[("esc", "sit this round out"), ("ctrl ⌫", "delete word")]
        } else if self.in_custom_match() {
            &[("esc", "leave this round"), ("ctrl ⌫", "delete word")]
        } else if self.net.is_some() {
            &[("esc", "leave race"), ("ctrl ⌫", "delete word")]
        } else if self.is_daily() {
            if race.has_started() { &[("esc", "restart"), ("ctrl ⌫", "delete word")] } else { &[("esc", "leaderboard")] }
        } else if race.has_started() {
            &[("tab", "new text"), ("esc", "restart"), ("ctrl ⌫", "delete word")]
        } else {
            &[("tab", "new text"), ("esc", "home")]
        };
        key_hints(ui, &pal, hints);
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

/// Big "3, 2, 1, go" over the middle of the window. `left` is seconds to go.
pub(super) fn paint_countdown(ctx: &egui::Context, pal: &Palette, left: f64) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("countdown")));
    let screen = ctx.content_rect();
    let (text, frac) = if left > 0.0 {
        (format!("{}", left.ceil() as u32), (left.fract() as f32).max(0.0))
    } else {
        ("Go!".to_string(), (1.0 + left as f32 / 0.7).max(0.0))
    };
    // Each number pops in big and settles.
    let pop = 1.0 + 0.25 * (frac - 0.6).max(0.0) / 0.4;
    let alpha = if left > 0.0 { 1.0 } else { frac };
    let center = screen.center() - Vec2::new(0.0, 30.0);
    let disc = Rect::from_center_size(center, Vec2::splat(150.0 * pop));
    painter.rect_filled(disc, 75.0 * pop, pal.card.alpha(0.92 * alpha));
    painter.rect_stroke(disc, 75.0 * pop, Stroke::new(2.0, pal.accent.alpha(0.7 * alpha)), StrokeKind::Inside);
    painter.text(center, Align2::CENTER_CENTER, text, FontId::proportional(64.0 * pop), pal.accent.alpha(alpha));
}

/// `n` common words in random order, never the same word twice in a row.
pub(super) fn random_words(n: usize) -> String {
    let list: Vec<&str> = include_str!("../../assets/words.txt").split_whitespace().collect();
    let mut out: Vec<&str> = Vec::with_capacity(n);
    while out.len() < n {
        let w = list[rand::random_range(0..list.len())];
        if out.last() != Some(&w) {
            out.push(w);
        }
    }
    out.join(" ")
}
