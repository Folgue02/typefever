//! Racing and results, solo or online.

use super::*;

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
        self.new_passage(now);
    }

    pub(super) fn restart(&mut self, now: f64) {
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
    /// so you leave the squad. The first press asks, a second within 2.5 s leaves.
    pub(super) fn leave_custom_match(&mut self, now: f64) {
        if self.confirm("leave", "Press esc again to leave the match and the squad.", now) {
            self.custom_match = None;
            self.round_over_at = None;
            self.leave_lobby(now);
        }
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
        // Online: keys wait for the countdown, and the clock starts at "go"
        // for everyone, typing or not.
        let online = self.net.as_ref().map(|n| n.go_at);
        if let Some(go_at) = online
            && now >= go_at {
                self.race.start_at(go_at);
            }
        let waiting = online.is_some_and(|go| now < go);
        for event in events {
            match event {
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }
                    if online.is_some() && self.online.is_host() && self.net.as_ref().is_some_and(|n| n.round.is_some()) =>
                {
                    // The leader keeps the match going.
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("You lead this match, so you finish the round. You can end the match from the results.", now);
                }
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } if online.is_some() && self.in_custom_match() => {
                    // The next round would pull you back in: leaving means leaving the squad.
                    self.leave_custom_match(now);
                    if !self.online.in_lobby() {
                        return;
                    }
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
                    egui::Key::Escape => self.go_home(now),
                    egui::Key::Backspace if modifiers.ctrl || modifiers.alt => self.race.delete_word(now),
                    egui::Key::Backspace => self.race.backspace(now),
                    _ => {}
                },
                egui::Event::Text(text) => {
                    for c in text.chars() {
                        if self.race.type_char(c, now) == Keystroke::Wrong {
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
            self.history.push(RaceRecord {
                timestamp,
                passage: self.passage,
                wpm: result.wpm,
                accuracy: result.accuracy,
                seconds: result.seconds,
                mode: if in_round { "custom".into() } else { self.mode.id().to_string() },
                place,
            });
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
                self.results_replay = self.replays.has(timestamp).then_some(timestamp);
            }
            self.results_focus = 0;
            // Custom matches: all rounds once it's over, else the round just raced.
            let view = match &self.custom_match {
                Some(m) if !m.is_over() => self.net.as_ref().and_then(|n| n.round.as_ref()).map_or(0, |r| r.round as usize),
                _ => 0,
            };
            self.results_view = ResultsView { view, player: Some(self.online.me()), details: None };
            self.ui_sound(UiSound::Select, 1.12);
            self.navigate(Screen::Results(result), Vec2::Y, now);
        }
    }

    /// The text card: typed text, caret, space marker, and the ghost's caret.
    pub(super) fn passage_card(&self, ui: &mut egui::Ui, pal: &Palette, race: &Race, now: f64, ghost_at: Option<usize>, shake: f32) {
        let pal = pal.clone();
        let timed = race.time_limit().is_some();
        let look = &self.settings.race;
        let narrow = ui.available_width() < 520.0;
        widgets::card(&pal)
            .fill(pal.card.alpha(0.9))
            .inner_margin(Margin::same(if narrow { 16 } else { 28 }))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let job = passage_job(race, &pal, self.settings.fonts.passage_size, ui.available_width());
                let galley = ui.painter().layout_job(job);
                // After a space at a wrap, the caret belongs at the start of the next line.
                let cursor = galley.pos_from_cursor(next_row_cursor(race.typed_len()));
                let ctx = ui.ctx().clone();

                // Timed modes have a long text: show three lines that follow the caret.
                let line_h = (self.settings.fonts.passage_size * 1.6).round();
                let (view_h, scroll) = if timed {
                    let line = (cursor.min.y / line_h).floor();
                    let target = ((line - 1.0).max(0.0) * line_h).min((galley.size().y - 3.0 * line_h).max(0.0));
                    (3.0 * line_h, ctx.animate_value_with_time(egui::Id::unique("passage_scroll"), target, 0.18))
                } else {
                    (galley.size().y, 0.0)
                };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x, view_h), Sense::hover());
                let origin = rect.min + Vec2::new(shake, -scroll);
                let painter = ui.painter().with_clip_rect(rect.expand2(Vec2::new(8.0, 0.0)));
                let glide = if look.smooth_caret && !self.settings.reduce_motion { 0.07 } else { 0.0 };
                let cx = ctx.animate_value_with_time(egui::Id::unique("caret_x"), cursor.min.x, glide);
                let cy = ctx.animate_value_with_time(egui::Id::unique("caret_y"), cursor.min.y, glide);
                let blink_on = race.has_started() || !look.caret_blink || (now * 2.0).fract() < 0.5;
                // Width of the letter under the caret, for block and underline carets.
                let next_glyph = galley.pos_from_cursor(CCursor::new(race.typed_len() + 1));
                let glyph_w = if (next_glyph.min.y - cursor.min.y).abs() < 1.0 && next_glyph.min.x > cursor.min.x {
                    next_glyph.min.x - cursor.min.x
                } else {
                    self.settings.fonts.passage_size * 0.5
                };
                let caret_w = ctx.animate_value_with_time(egui::Id::unique("caret_w"), glyph_w, glide);
                // A space you still have to type is invisible, and at the end of
                // a line it looks like the next word comes straight away. Mark it
                // with a small "⎵" so it's clear a space is next.
                if look.space_marker && !race.is_finished() && race.text().get(race.typed_len()) == Some(&' ') {
                    // Mid-line the marker fills the space itself; at the end of a
                    // line there's room, so it can be a bit wider.
                    let next = galley.pos_from_cursor(CCursor::new(race.typed_len() + 1));
                    // The space at a wrap stays on its row, so look at the letter after it.
                    let after = galley.pos_from_cursor(CCursor::new(race.typed_len() + 2));
                    let line_end = after.min.y > cursor.min.y + 1.0;
                    let w = if line_end { self.settings.fonts.passage_size * 0.5 } else { (next.min.x - cursor.min.x - 4.0).max(4.0) };
                    let base = origin.y + cursor.max.y - cursor.height() * 0.2;
                    let l = origin.x + cursor.min.x + if line_end { 4.0 } else { 2.0 };
                    let r = l + w;
                    let tick = cursor.height() * 0.14;
                    let stroke = Stroke::new(2.0, pal.accent.alpha(0.85));
                    painter.line(vec![Pos2::new(l, base - tick), Pos2::new(l, base), Pos2::new(r, base), Pos2::new(r, base - tick)], stroke);
                }
                if blink_on && !race.is_finished() {
                    let h = cursor.height();
                    match look.caret_style {
                        CaretStyle::Line => {
                            let caret = Rect::from_min_size(origin + Vec2::new(cx - 1.0, cy + 3.0), Vec2::new(2.5, h - 6.0));
                            painter.rect_filled(caret, 1.0, pal.accent.color());
                        }
                        CaretStyle::Block => {
                            // Drawn under the text, so the letter stays readable.
                            let caret = Rect::from_min_size(origin + Vec2::new(cx, cy + 3.0), Vec2::new(caret_w, h - 6.0));
                            painter.rect_filled(caret, 3.0, pal.accent.alpha(0.35));
                        }
                        CaretStyle::Underline => {
                            let caret = Rect::from_min_size(origin + Vec2::new(cx, cy + h * 0.82), Vec2::new(caret_w, 3.0));
                            painter.rect_filled(caret, 1.5, pal.accent.color());
                        }
                    }
                }
                // The ghost: a faint dashed caret wherever it has got to.
                if let Some(at) = ghost_at.filter(|&a| a < race.text().len() && race.has_started()) {
                    let g = galley.pos_from_cursor(next_row_cursor(at));
                    let gx = ctx.animate_value_with_time(egui::Id::unique("ghost_x"), g.min.x, glide);
                    let gy = ctx.animate_value_with_time(egui::Id::unique("ghost_y"), g.min.y, glide);
                    let top = origin + Vec2::new(gx - 1.0, gy + 3.0);
                    let h = g.height() - 6.0;
                    let dash: f32 = 5.0;
                    let mut y = 0.0;
                    while y < h {
                        let seg = Rect::from_min_size(top + Vec2::new(0.0, y), Vec2::new(2.0, dash.min(h - y)));
                        painter.rect_filled(seg, 1.0, pal.accent.alpha(0.5));
                        y += dash * 1.8;
                    }
                }
                painter.galley(origin, galley, pal.text.color());
            });
    }

    pub(super) fn race_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        // The ghost runs on your race's clock: it starts with your first key.
        let ghost_t = if self.race.has_started() { self.race.elapsed(now) } else { -1.0 };
        if let Some(g) = &mut self.ghost {
            g.head.seek(&g.replay, ghost_t);
        }
        let race = &self.race;
        ui.add_space(24.0);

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
            ui.add_space(10.0);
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
            ui.add_space(10.0);
        } else {
            ui.add_space(42.0);
        }

        let since_err = (now - self.last_error_at) as f32;
        let shake = if since_err < 0.2 && !self.settings.reduce_motion {
            (since_err * 90.0).sin() * 5.0 * (1.0 - since_err / 0.2)
        } else {
            0.0
        };
        let ghost_at = self.ghost.as_ref().map(|g| g.head.race.typed_len());
        self.passage_card(ui, &pal, race, now, ghost_at, shake);

        ui.add_space(24.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 40.0;
            if look.live_stats {
                // With racer rows, wpm sits at the end of your row instead.
                if !look.progress_bar {
                    widgets::big_stat(ui, &pal, "wpm", &format!("{:.0}", race.wpm(now)), pal.accent.color());
                }
                widgets::big_stat(ui, &pal, "accuracy", &format!("{:.0}%", race.accuracy() * 100.0), pal.text.color());
            } else if !timed {
                return;
            }
            // Timed modes keep their clock even with live stats off.
            match race.remaining(now) {
                Some(left) => widgets::big_stat(ui, &pal, "time left", &format_time(left.ceil()), pal.text.color()),
                None => widgets::big_stat(ui, &pal, "time", &format_time(race.elapsed(now)), pal.text.color()),
            }
        });

        let countdown = self.net.as_ref().map(|n| n.go_at - now);
        if let Some(left) = countdown {
            if left > -0.7 {
                paint_countdown(ui.ctx(), &pal, left);
            }
        } else if !race.has_started() {
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(format!("{}  {}  ·  start typing to begin", self.mode.glyph(), self.mode.label()))
                    .color(pal.text_dim.color())
                    .size(size::BODY),
            );
        }
        ui.add_space(24.0);
        let leads_round = self.online.is_host() && self.net.as_ref().is_some_and(|n| n.round.is_some());
        let casual_round = self.net.as_ref().is_some_and(|n| n.set.is_some());
        let hints: &[(&str, &str)] = if leads_round {
            &[("ctrl ⌫", "delete word")]
        } else if casual_round {
            &[("esc", "sit this round out"), ("ctrl ⌫", "delete word")]
        } else if self.in_custom_match() {
            &[("esc esc", "leave match and squad"), ("ctrl ⌫", "delete word")]
        } else if self.net.is_some() {
            &[("esc", "leave race"), ("ctrl ⌫", "delete word")]
        } else if race.has_started() {
            &[("tab", "new text"), ("esc", "restart"), ("ctrl ⌫", "delete word")]
        } else {
            &[("tab", "new text"), ("esc", "home")]
        };
        key_hints(ui, &pal, hints);
    }

    pub(super) fn results_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        if self.custom_results_shown() {
            self.custom_results(ui, now);
            return;
        }
        let pal = self.pal().clone();
        let Screen::Results(result) = &self.screen else { return };
        let text = pal.text.color();
        let mut action = None;
        let mode = self.mode;
        let focus = self.results_focus;
        let (xp_before, xp_after) = self.results_xp;
        let since = now - self.screen_since;
        let online = self.net.is_some() && self.online.in_lobby();
        let host = self.online.is_host();
        let public_lobby = self.online.visibility() == Visibility::Public;
        let next_race_label = match (host, self.still_racing(now)) {
            (true, Some((n, left))) => format!("Next race · {n} still typing · {:.0} s", left.ceil()),
            (true, None) => "Next race".to_string(),
            (false, _) => "Next race (host)".to_string(),
        };
        let casual_line = self.net.as_ref().filter(|n| n.set.is_some()).and_then(|_| self.casual_line(now));
        let casual = casual_line.is_some() && online;
        let standings = if self.net.is_some() { self.standings(now) } else { Vec::new() };
        // A custom match round: the scoreboard instead of the standings.
        let round = self.net.as_ref().and_then(|n| n.round.clone());
        let custom = round.as_ref().and(self.custom_match.clone());
        let match_status = custom.as_ref().map(|m| self.match_status(m, round.as_ref().map_or(1, |r| r.round), now));
        let mut names: HashMap<u64, String> = self.online.members().iter().map(|m| (m.id, m.name.clone())).collect();
        names.insert(self.online.me(), format!("{} (you)", self.username));
        let avatars: HashMap<u64, egui::TextureId> = self.avatars.iter().map(|(k, v)| (*k, v.id())).collect();
        // Esc home lives up here, like on every other page, not in the buttons.
        ui.add_space(12.0);
        let mut go_home = false;
        let in_match = self.in_custom_match();
        let back = if in_match {
            "leave squad"
        } else if self.is_casual() && self.net.as_ref().is_some_and(|n| n.set.is_some()) {
            "lobby"
        } else {
            "home"
        };
        if breadcrumbs(ui, &pal, &[(icon::HOUSE, "Home"), (icon::FLAG_CHECKERED, "Results")], back) == Some(0) {
            go_home = true;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(20.0);
            let t = if self.settings.reduce_motion { 1.0 } else { ease_out(((since - 0.3) / (XP_ANIM - 0.3)) as f32) };
            level_card(ui, &pal, xp_before, xp_after, t);
            ui.add_space(20.0);
            if let (Some(m), Some(status)) = (&custom, &match_status) {
                let round_no = round.as_ref().map_or(1, |r| r.round);
                match_card(ui, &pal, m, round_no, &names, &standings, status);
                ui.add_space(20.0);
            } else if !standings.is_empty() {
                if let Some(line) = &casual_line {
                    ui.label(egui::RichText::new(line).size(size::BODY).color(pal.text_dim.color()));
                    ui.add_space(10.0);
                }
                standings_card(ui, &pal, &standings, &avatars);
                ui.add_space(20.0);
            }

            widgets::chip(ui, &pal, mode.glyph(), mode.label());
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 40.0;
                widgets::big_stat(ui, &pal, "wpm", &format!("{:.0}", result.wpm), pal.accent.color());
                widgets::big_stat(ui, &pal, "accuracy", &format!("{:.1}%", result.accuracy * 100.0), text);
                widgets::big_stat(ui, &pal, "time", &format_time(result.seconds), text);
                widgets::big_stat(ui, &pal, "errors", &result.errors.to_string(), text);
            });

            ui.add_space(16.0);
            let unlock = (since / RESULTS_LOCK).clamp(0.0, 1.0) as f32;
            ui.horizontal_wrapped(|ui| {
                if unlock < 1.0 {
                    ui.multiply_opacity(0.35 + 0.4 * unlock);
                    ui.disable();
                }
                let buttons = if let Some(m) = custom.as_ref().filter(|_| online) {
                    match (m.is_over(), host) {
                        (false, true) => [
                            (icon::FLAG_CHECKERED, "Next round now", "enter"),
                            (icon::STOP_CIRCLE, "End match", "e"),
                            (icon::PLAY, "Watch replay", "w"),
                        ],
                        (false, false) => [
                            (icon::HOURGLASS, "Next round (leader)", "enter"),
                            (icon::SIGN_OUT, "Leave match", "esc"),
                            (icon::PLAY, "Watch replay", "w"),
                        ],
                        (true, _) => [
                            (icon::SWORD, "Match setup", "enter"),
                            (icon::FLAG_CHECKERED, if host { "Rematch" } else { "Rematch (leader)" }, "r"),
                            (icon::PLAY, "Watch replay", "w"),
                        ],
                    }
                } else if casual {
                    [
                        (icon::HANDSHAKE, "Back to lobby", "enter"),
                        (icon::SIGN_OUT, "Leave lobby", "x"),
                        (icon::PLAY, "Watch replay", "w"),
                    ]
                } else if online {
                    [
                        (icon::HANDSHAKE, if public_lobby { "Back to lobby" } else { "Squad menu" }, "enter"),
                        (icon::FLAG_CHECKERED, next_race_label.as_str(), "r"),
                        (icon::PLAY, "Watch replay", "w"),
                    ]
                } else {
                    [
                        (icon::FLAG_CHECKERED, "Next race", "enter"),
                        (icon::ARROW_COUNTER_CLOCKWISE, "Retry text", "r"),
                        (icon::PLAY, "Watch replay", "w"),
                    ]
                };
                for (i, (glyph, label, key)) in buttons.into_iter().enumerate() {
                    let resp = action_button(ui, &pal, glyph, label, key, i == 0);
                    let ft = ui.ctx().animate_bool_with_time(egui::Id::unique(("results_focus", i)), i == focus && unlock >= 1.0, 0.12);
                    widgets::focus_ring(ui.painter(), resp.rect, 10.0, ft, &pal);
                    if resp.clicked() {
                        action = Some(i);
                    }
                }
            });
            ui.add_space(6.0);
            if custom.is_some() && online {
                if custom.as_ref().is_some_and(|m| !m.is_over()) {
                    let second = if host { ("e", "end match") } else { ("esc", "leave match and squad") };
                    key_hints(ui, &pal, &[("h l", "choose"), ("enter", "next round"), second, ("w", "replay")]);
                } else {
                    key_hints(ui, &pal, &[("h l", "choose"), ("enter", "match setup"), ("r", "rematch"), ("w", "replay"), ("esc", "leave squad")]);
                }
            } else if casual {
                key_hints(ui, &pal, &[("h l", "choose"), ("enter", "lobby"), ("x", "leave lobby"), ("w", "replay")]);
            } else if online {
                key_hints(ui, &pal, &[("h l", "choose"), ("enter", if public_lobby { "lobby" } else { "squad menu" }), ("r", "next race"), ("w", "replay")]);
            } else {
                key_hints(ui, &pal, &[("h l", "choose"), ("enter", "select"), ("r", "retry"), ("w", "replay")]);
            }

            ui.add_space(20.0);
            widgets::section_label(ui, &pal, icon::CHART_LINE_UP, "speed over this race");
            let points: PlotPoints = result.samples.iter().map(|s| [s.t, s.wpm]).collect();
            widgets::chart(ui, &pal, "race_plot", points, "seconds");

            ui.add_space(20.0);
            widgets::section_label(ui, &pal, icon::TARGET, "most missed keys");
            let mut missed: Vec<_> = result.missed.iter().collect();
            missed.sort_by(|a, b| b.1.cmp(a.1));
            ui.horizontal_wrapped(|ui| {
                if missed.is_empty() {
                    ui.label(egui::RichText::new(format!("{}  none, flawless!", icon::SPARKLE)).color(pal.text_dim.color()));
                }
                for (c, n) in missed.into_iter().take(8) {
                    let key = if *c == ' ' { "space".to_string() } else { c.to_string() };
                    widgets::chip(ui, &pal, "", &format!("{key}  ×{n}"));
                }
            });
        });
        if go_home && in_match {
            self.leave_custom_match(now);
        } else if go_home {
            self.go_home(now);
        } else if let Some(i) = action {
            self.results_action(i, now);
        }
    }
}

pub(super) fn passage_job(race: &Race, pal: &Palette, size: f32, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font = FontId::new(size, fonts::passage_family());
    let correct = race.correct_len();
    let typed = race.typed_len();
    for (i, c) in race.text().iter().enumerate() {
        let (color, background) = if i < correct {
            (pal.text.color(), Color32::TRANSPARENT)
        } else if i < typed {
            (pal.error.color(), pal.error.alpha(0.25))
        } else {
            (pal.text_dim.color(), Color32::TRANSPARENT)
        };
        job.append(
            &c.to_string(),
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                color,
                background,
                line_height: Some((size * 1.6).round()),
                ..Default::default()
            },
        );
    }
    job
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

/// Level and XP bar at the top of the results screen. The bar fills from the
/// experience before the race to after it as `t` goes 0..1, rolling over on a
/// level up.
pub(super) fn level_card(ui: &mut egui::Ui, pal: &Palette, before: f64, after: f64, t: f32) {
    use crate::history::{level_of, xp_for_level};
    let shown = before + (after - before) * t as f64;
    let (level, frac) = level_of(shown);
    let (start_level, _) = level_of(before);
    let leveled = level > start_level;
    let gained = (after - before).round().max(0.0);
    widgets::card(pal).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            // Level badge
            let (badge, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
            let pop = if leveled { 1.0 + 0.08 * (1.0 - t) } else { 1.0 };
            let b = Rect::from_center_size(badge.center(), badge.size() * pop);
            ui.painter().rect_filled(b, 14.0, pal.accent.alpha(if leveled { 0.35 } else { 0.18 }));
            ui.painter().text(b.center(), Align2::CENTER_CENTER, level.to_string(), FontId::proportional(size::TITLE), pal.text.color());
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let title = if leveled { format!("{}  Level up! Level {level}", icon::ARROW_FAT_UP) } else { format!("Level {level}") };
                    ui.label(egui::RichText::new(title).size(size::HEADING).strong().color(if leveled { pal.accent.color() } else { pal.text.color() }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("+{:.0} XP", gained * t as f64))
                                .size(size::HEADING)
                                .strong()
                                .color(pal.accent.color()),
                        );
                    });
                });
                ui.add_space(8.0);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
                let painter = ui.painter();
                let radius = 4.0;
                // Paints the part of the rounded track between fractions a..b, so
                // only the track's own ends are rounded and segments butt cleanly.
                let segment = |a: f32, b: f32, color: Color32| {
                    if b > a {
                        let clip = Rect::from_x_y_ranges(bar.left() + bar.width() * a..=bar.left() + bar.width() * b, bar.y_range());
                        painter.with_clip_rect(clip).rect_filled(bar, radius, color);
                    }
                };
                painter.rect_filled(bar, radius, pal.text.alpha(0.07));
                // XP you had before the race (none if this race leveled you up).
                let base = if level == start_level { level_of(before).1 } else { 0.0 };
                let (end_level, end_frac) = level_of(after);
                let target = if end_level == level { end_frac } else { 1.0 };
                // Where this race lands, faintly, so you see the goal while it fills.
                segment(base, target, pal.accent.alpha(0.18));
                // What you had: neutral. What this race added: accent.
                segment(0.0, base, pal.text.alpha(0.75));
                segment(base, frac, pal.accent.color());
                // Bright leading edge while it fills.
                if t < 1.0 && frac > base {
                    let x = bar.left() + bar.width() * frac;
                    painter.rect_filled(Rect::from_x_y_ranges(x - 2.0..=x, bar.y_range()), 0.0, pal.text.color().gamma_multiply(0.9));
                }
                // Notch where the old XP ends.
                if base > 0.0 && base < 1.0 {
                    let x = bar.left() + bar.width() * base;
                    painter.rect_filled(Rect::from_x_y_ranges(x - 1.0..=x + 1.0, bar.y_range()), 0.0, pal.background.color());
                }
                ui.add_space(6.0);
                let need = xp_for_level(level);
                let had_xp = base as f64 * need;
                ui.horizontal(|ui| {
                    let legend = |ui: &mut egui::Ui, color: Color32, text: String| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, 2.0, color);
                        ui.label(egui::RichText::new(text).size(size::CAPTION).color(pal.text_dim.color()));
                        ui.add_space(10.0);
                    };
                    if base > 0.0 {
                        legend(ui, pal.text.alpha(0.75), format!("{had_xp:.0} earned"));
                    }
                    legend(ui, pal.accent.color(), format!("+{:.0} this race", gained * t as f64));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0} / {:.0} XP to level {}", frac as f64 * need, need, level + 1))
                                .size(size::CAPTION)
                                .color(pal.text_dim.color()),
                        );
                    });
                });
            });
        });
    });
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
