//! Custom matches: team setup, rounds, cutoff and scoreboard.

use super::*;

impl TypeFever {
    pub(super) fn open_custom(&mut self, now: f64) {
        if !self.in_squad() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Custom matches need a squad. Invite friends first.", now);
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        self.custom_sel = 0;
        self.custom_team = 0;
        self.navigate(Screen::Custom, Vec2::X, now);
    }

    /// The leader's setup, shared as lobby data.
    pub(super) fn custom_setup(&self) -> custom::Setup {
        self.online.lobby_value("custom").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    pub(super) fn save_setup(&mut self, setup: &custom::Setup) {
        if let Ok(v) = serde_json::to_string(setup) {
            self.online.set_lobby_value("custom", &v);
        }
    }

    /// Members with their team, Team A first.
    pub(super) fn custom_rows(&self, setup: &custom::Setup) -> Vec<(online::Member, u8)> {
        let members = self.squad_members();
        let ids: Vec<u64> = members.iter().map(|m| m.id).collect();
        let teams = setup.teams_for(&ids);
        let mut rows: Vec<(online::Member, u8)> = members.into_iter().zip(teams.into_iter().map(|t| t.1)).collect();
        rows.sort_by_key(|(_, t)| *t);
        rows
    }

    /// Leader only; otherwise says who decides.
    pub(super) fn leader_check(&mut self, now: f64) -> bool {
        if self.online.is_host() {
            return true;
        }
        let leader = self.leader_name();
        self.ui_sound(UiSound::Back, 0.9);
        self.toast(&format!("{leader} sets up the match."), now);
        false
    }

    pub(super) fn custom_edit(&mut self, now: f64, change: impl FnOnce(&mut custom::Setup, &[u64])) {
        if !self.leader_check(now) {
            return;
        }
        let ids: Vec<u64> = self.squad_members().iter().map(|m| m.id).collect();
        let mut setup = self.custom_setup();
        change(&mut setup, &ids);
        self.save_setup(&setup);
        self.ui_sound(UiSound::Move, 1.0);
    }

    pub(super) fn custom_nav(&mut self, n: Nav, now: f64) {
        let setup = self.custom_setup();
        let rows = self.custom_rows(&setup);
        let team = self.custom_team;
        // Index into `rows` of each player on the selected team.
        let mine: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].1 == team).collect();
        let pos = mine.iter().position(|&i| i == self.custom_sel);
        let selected = pos.map(|_| rows[self.custom_sel].0.id);
        match n {
            Nav::Back => {
                self.ui_sound(UiSound::Back, 1.0);
                self.play_path = vec![Group::Squad];
                self.play_selected = Group::Squad.entries().len() - 1;
                self.play_page_since = now;
                self.navigate(Screen::Play, -Vec2::X, now);
            }
            Nav::Up | Nav::Down if !mine.is_empty() => {
                let len = mine.len();
                let p = pos.unwrap_or(0);
                let p = if n == Nav::Down { (p + 1) % len } else { (p + len - 1) % len };
                self.custom_sel = mine[p];
                self.ui_sound(UiSound::Move, 1.0);
            }
            // h / l: over to the other team, at the same height.
            Nav::Left | Nav::Right => {
                let to = if n == Nav::Left { 0 } else { 1 };
                if to != team {
                    let theirs: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].1 == to).collect();
                    self.custom_team = to;
                    if let Some(&i) = theirs.get(pos.unwrap_or(0).min(theirs.len().saturating_sub(1))) {
                        self.custom_sel = i;
                    }
                    self.ui_sound(UiSound::Move, 1.0);
                }
            }
            // Shift+h / Shift+l: move the selected player to that team.
            Nav::BigLeft | Nav::BigRight => {
                let to = if n == Nav::BigLeft { 0 } else { 1 };
                if let Some(id) = selected.filter(|_| to != team) {
                    self.custom_edit(now, |s, ids| s.place(ids, id, to));
                    self.custom_select(id);
                }
            }
            Nav::Activate => self.custom_start(now),
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
                egui::Key::M => self.custom_edit(now, |s, _| {
                    let i = ONLINE_MODES.iter().position(|m| m.id() == s.mode).unwrap_or(0);
                    s.mode = ONLINE_MODES[(i + 1) % ONLINE_MODES.len()].id().to_string();
                }),
                egui::Key::R => self.custom_edit(now, |s, _| {
                    let i = custom::ROUNDS.iter().position(|&r| r == s.rounds).unwrap_or(0);
                    s.rounds = custom::ROUNDS[(i + 1) % custom::ROUNDS.len()];
                }),
                egui::Key::S => {
                    let seed: u64 = rand::random();
                    self.custom_edit(now, |s, ids| s.shuffle(ids, seed));
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Select `id` wherever it is now.
    pub(super) fn custom_select(&mut self, id: u64) {
        let rows = self.custom_rows(&self.custom_setup());
        if let Some(i) = rows.iter().position(|(m, _)| m.id == id) {
            self.custom_sel = i;
            self.custom_team = rows[i].1;
        }
    }

    /// Leader: end the running match for everyone (asks first).
    pub(super) fn end_match(&mut self, now: f64) {
        if !self.leader_check(now) {
            return;
        }
        let Some(id) = self.custom_match.as_ref().filter(|m| !m.is_over()).map(|m| m.id) else { return };
        if self.confirm("end_match", "Press again to end the match for everyone.", now) {
            self.online.send(&Msg::EndMatch { id }, true);
            self.match_ended(now, "You ended the match.");
        }
    }

    /// The match stops early: no more rounds start.
    pub(super) fn match_ended(&mut self, now: f64, why: &str) {
        if let Some(m) = &mut self.custom_match {
            m.ended = true;
        }
        self.round_over_at = None;
        if self.online.is_host() {
            self.online.set_racing(false);
        }
        self.ui_sound(UiSound::Back, 1.0);
        self.toast(why, now);
    }

    /// Leader: start a new match with the current setup.
    pub(super) fn custom_start(&mut self, now: f64) {
        if !self.leader_check(now) {
            return;
        }
        // Starting over mid-match would wipe the score: ask first.
        if self.custom_match.as_ref().is_some_and(|m| !m.is_over())
            && !self.confirm("restart_match", "A match is still running. Press again to abandon it and start a new one.", now)
        {
            return;
        }
        let setup = self.custom_setup();
        let all: Vec<u64> = self.online.members().iter().map(|m| m.id).collect();
        let free: Vec<u64> = self.online.members().iter().filter(|m| !m.busy).map(|m| m.id).collect();
        let teams: Vec<(u64, u8)> = setup.teams_for(&all).into_iter().filter(|(id, _)| free.contains(id)).collect();
        if !teams.iter().any(|t| t.1 == 0) || !teams.iter().any(|t| t.1 == 1) {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Both teams need someone who isn't in a solo race.", now);
            return;
        }
        self.custom_match = Some(custom::Match { id: rand::random(), mode: setup.mode, rounds: setup.rounds, teams, results: Vec::new(), ended: false });
        self.start_round(now);
    }

    /// Leader: start the match's next round.
    pub(super) fn start_round(&mut self, now: f64) {
        let Some(m) = &self.custom_match else { return };
        let Some(n) = m.next_round() else { return };
        let mode = GameMode::from_id(&m.mode).unwrap_or(GameMode::Classic);
        let round = custom::Round { id: m.id, round: n, rounds: m.rounds, teams: m.teams.clone() };
        let members: Vec<u64> = self.online.members().iter().map(|m| m.id).collect();
        let racers: Vec<u64> = round.teams.iter().map(|t| t.0).filter(|id| members.contains(id)).collect();
        let text = self.text_for(mode);
        let race: u32 = rand::random();
        let time_limit = mode.time_limit();
        let msg = Msg::Start { race, mode: mode.id().to_string(), text: text.clone(), time_limit, racers: racers.clone(), round: Some(round.clone()), set: None };
        self.online.send(&msg, true);
        self.online.set_racing(true);
        self.squad_open = false;
        self.begin_net_race(race, mode, text, time_limit, &racers, Some(round), now);
    }

    /// When this custom or casual round ends for you: a while after the
    /// first finisher (50 s in custom matches, 30 s in casual lobbies).
    pub(super) fn round_end(&self) -> Option<f64> {
        let net = self.net.as_ref()?;
        if net.round.is_none() && net.set.is_none() {
            return None;
        }
        let mine = self.race.is_finished().then(|| self.race.elapsed(0.0));
        let first = net.racers.iter().filter_map(|r| r.done.map(|f| f.seconds as f64)).chain(mine).reduce(f64::min);
        Some(if net.round.is_some() { custom::round_end(net.go_at, first) } else { casual::round_end(net.go_at, first) })
    }

    /// A round's result, from the leader (or worked out here as the leader).
    pub(super) fn apply_round(&mut self, id: u32, result: custom::RoundResult, now: f64) {
        let Some(m) = &mut self.custom_match else { return };
        if m.id != id || m.results.len() + 1 != result.round as usize {
            return;
        }
        let mine = m.team_of(self.online.me());
        let won = result.winner.is_some() && result.winner == mine;
        m.results.push(result);
        let over = m.is_over();
        self.round_over_at = Some(now);
        self.ui_sound(UiSound::Select, if won { 1.25 } else { 0.95 });
        if over && self.online.is_host() {
            self.online.set_racing(false);
        }
    }

    /// Leader: score the round once everyone's in or the cutoff has passed,
    /// and start the next one after the scoreboard break.
    pub(super) fn custom_upkeep(&mut self, now: f64) {
        if !self.online.is_host() {
            return;
        }
        // A team with nobody left in the squad ends the match.
        if let Some(m) = self.custom_match.as_ref().filter(|m| !m.is_over()) {
            let members: Vec<u64> = self.online.members().iter().map(|m| m.id).collect();
            let empty = (0..2u8).find(|t| !m.teams.iter().any(|(id, team)| team == t && members.contains(id)));
            if let Some(t) = empty {
                let id = m.id;
                self.online.send(&Msg::EndMatch { id }, true);
                self.match_ended(now, &format!("Nobody is left on {}, so the match ended.", custom::TEAMS[t as usize]));
            }
        }
        let pending = match (&self.net, &self.custom_match) {
            (Some(net), Some(m)) => net.round.as_ref().filter(|r| r.id == m.id && m.results.len() + 1 == r.round as usize).cloned(),
            _ => None,
        };
        if let (Some(round), Some(net)) = (pending, &self.net) {
            let all_in = net.racers.iter().all(|r| r.done.is_some() || r.gone);
            let end = self.round_end().unwrap_or(now);
            if self.race.is_finished() && (all_in || now > end + PLACE_WAIT) {
                let mut wpm = vec![(self.online.me(), self.race.wpm(now) as f32)];
                wpm.extend(net.racers.iter().filter(|r| !r.gone).map(|r| (r.id, r.done.map_or(r.wpm, |f| f.wpm))));
                let result = custom::RoundResult::new(round.round, &round.teams, wpm);
                self.online.send(&Msg::RoundOver { id: round.id, result: result.clone() }, true);
                self.apply_round(round.id, result, now);
            }
        }
        let next = self.custom_match.as_ref().is_some_and(|m| !m.is_over());
        if next && self.round_over_at.is_some_and(|at| now - at >= custom::BREAK) {
            self.start_round(now);
        }
    }

    /// One line on where the match stands.
    pub(super) fn match_status(&self, m: &custom::Match, round: u8, now: f64) -> String {
        let scored = m.results.len() >= round as usize;
        if !scored {
            let first_done = self.net.as_ref().is_some_and(|n| n.racers.iter().any(|r| r.done.is_some())) || self.race.is_finished();
            return match self.round_end().filter(|_| first_done) {
                Some(end) if end > now => format!("Waiting for everyone to finish · round ends in {:.0} s", (end - now).ceil()),
                _ => "Waiting for the round's results…".into(),
            };
        }
        if m.ended {
            return "The match ended early".into();
        }
        if m.is_over() {
            let [a, b] = m.score();
            return match m.winner() {
                Some(t) if a == b => format!("{} wins the match on total speed", custom::TEAMS[t as usize]),
                Some(t) => format!("{} wins the match {}–{}", custom::TEAMS[t as usize], a.max(b), a.min(b)),
                None => "The match is a draw".into(),
            };
        }
        let last = m.results.last();
        let took = match last.and_then(|r| r.winner) {
            Some(t) => format!("{} takes round {round}", custom::TEAMS[t as usize]),
            None => format!("Round {round} is a draw"),
        };
        match self.round_over_at {
            Some(at) => format!("{took} · next round in {:.0} s", (custom::BREAK - (now - at)).max(0.0).ceil()),
            None => took,
        }
    }

    /// Custom match setup: two teams side by side, then mode and rounds.
    pub(super) fn custom_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        ui.add_space(12.0);
        let crumbs = [(icon::HOUSE, "Home"), (Group::Squad.glyph(), "Squad race"), (icon::SWORD, "Custom match")];
        match breadcrumbs(ui, &pal, &crumbs, "back") {
            Some(0) => self.go_home(now),
            Some(1) => self.custom_nav(Nav::Back, now),
            _ => {}
        }
        ui.add_space(20.0);

        enum Act {
            Select(usize, u8),
            Team(u64, u8),
            Mode(GameMode),
            Rounds(u8),
            Nav(Nav),
        }
        let mut act = None;
        let setup = self.custom_setup();
        let rows = self.custom_rows(&setup);
        let sel = Some(self.custom_sel).filter(|&i| rows.get(i).is_some_and(|r| r.1 == self.custom_team));
        let view = self.custom_team;
        let leader = self.online.is_host();
        let me = self.online.me();
        let owner = self.online.host();
        let dim = pal.text_dim.color();
        let biggest = (0..2u8).map(|t| rows.iter().filter(|r| r.1 == t).count()).max().unwrap_or(0).max(1);

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // ---- teams: side by side, or one at a time on narrow windows
            let narrow = ui.available_width() < 760.0 || (cfg!(debug_assertions) && std::env::var_os("TYPEFEVER_DEV_NARROW").is_some());
            if narrow {
                ui.horizontal(|ui| {
                    for (glyph, to, enabled) in [(icon::CARET_LEFT, 0u8, view == 1), (icon::CARET_RIGHT, 1u8, view == 0)] {
                        if to == 1 {
                            let label = format!("{}  ·  {} of 2", custom::TEAMS[view as usize], view + 1);
                            ui.label(egui::RichText::new(label).size(size::BODY).color(dim));
                        }
                        let resp = ui.add_enabled(enabled, egui::Button::new(egui::RichText::new(glyph).size(size::LABEL)).frame(false));
                        if resp.clicked() {
                            act = Some(Act::Nav(if to == 0 { Nav::Left } else { Nav::Right }));
                        }
                    }
                });
                ui.add_space(8.0);
            }
            let shown: Vec<u8> = if narrow { vec![view] } else { vec![0, 1] };
            ui.columns(shown.len(), |cols| {
                for (ui, &team) in cols.iter_mut().zip(&shown) {
                    widgets::card(&pal).inner_margin(Margin::same(14)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let players: Vec<(usize, &(online::Member, u8))> = rows.iter().enumerate().filter(|(_, r)| r.1 == team).collect();
                        ui.horizontal(|ui| {
                            let glyph = if team == 0 { icon::SHIELD } else { icon::SWORD };
                            ui.label(egui::RichText::new(format!("{glyph}  {}", custom::TEAMS[team as usize])).size(size::TITLE).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let n = players.len();
                                ui.label(egui::RichText::new(if n == 1 { "1 player".into() } else { format!("{n} players") }).size(size::SMALL).color(dim));
                            });
                        });
                        ui.add_space(10.0);
                        for (i, (m, _)) in &players {
                            let selected = Some(*i) == sel;
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
                            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                            let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("custom_sel", m.id)), selected, 0.12);
                            widgets::highlight(ui.painter(), rect, 12.0, hover, t, &pal);
                            let painter = ui.painter();
                            let av = Rect::from_min_size(rect.min + Vec2::new(12.0, 8.0), Vec2::splat(40.0));
                            match self.avatars.get(&m.id) {
                                Some(tex) => widgets::avatar_image(painter, av, tex.id()),
                                None => {
                                    let initials: String = m.name.chars().take(2).collect::<String>().to_uppercase();
                                    widgets::avatar(painter, av, &initials, &pal, (m.id % 3) as usize);
                                }
                            }
                            let (level, progress) = if m.id == me { self.history.level() } else { (m.level.unwrap_or(1), m.progress) };
                            widgets::level_ring(painter, av, level, progress, &pal);
                            let name = if m.id == me { format!("{} (you)", m.name) } else { m.name.clone() };
                            let mut x = painter.text(Pos2::new(av.right() + 20.0, rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(size::LABEL), pal.text.color()).right() + 10.0;
                            if m.id == owner {
                                x = painter.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, icon::CROWN, FontId::proportional(size::SMALL), pal.accent.color()).right() + 10.0;
                            }
                            if m.busy {
                                painter.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, format!("{}  in a solo race", icon::HOURGLASS), FontId::proportional(size::SMALL), dim);
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                act = Some(if selected && leader { Act::Team(m.id, 1 - team) } else { Act::Select(*i, team) });
                            }
                            ui.add_space(4.0);
                        }
                        // Even card heights.
                        let missing = biggest - players.len();
                        if players.is_empty() {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
                            ui.painter().text(rect.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, "No one yet", FontId::proportional(size::BODY), dim);
                            ui.add_space(4.0 + (missing.saturating_sub(1)) as f32 * 60.0);
                        } else {
                            ui.add_space(missing as f32 * 60.0);
                        }
                    });
                }
            });
            ui.add_space(16.0);

            // ---- mode and rounds
            widgets::card(&pal).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::section_label(ui, &pal, icon::FLAG_CHECKERED, if leader { "mode" } else { "mode (the leader picks)" });
                ui.horizontal_wrapped(|ui| {
                    for m in ONLINE_MODES {
                        if action_button(ui, &pal, m.glyph(), m.label(), "", m.id() == setup.mode).clicked() {
                            act = Some(Act::Mode(m));
                        }
                    }
                });
                ui.add_space(14.0);
                widgets::section_label(ui, &pal, icon::TROPHY, "rounds");
                ui.horizontal_wrapped(|ui| {
                    for n in custom::ROUNDS {
                        let label = if n == 1 { "1 round".to_string() } else { format!("Best of {n}") };
                        if action_button(ui, &pal, icon::FLAG_CHECKERED, &label, "", n == setup.rounds).clicked() {
                            act = Some(Act::Rounds(n));
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Everyone types the same text each round. The team with the higher average speed takes it; a round ends 50 s after its first finisher.")
                        .size(size::SMALL)
                        .color(dim),
                );
                ui.add_space(16.0);
                if leader {
                    if action_button(ui, &pal, icon::PLAY, "Start match", "enter", true).clicked() {
                        act = Some(Act::Nav(Nav::Activate));
                    }
                } else {
                    let leader = self.leader_name();
                    ui.label(egui::RichText::new(format!("{}  Waiting for {leader} to start the match", icon::HOURGLASS)).size(size::BODY).color(dim));
                }
            });
            ui.add_space(12.0);
            let mut legend: Vec<(&str, &str, &str, Option<Nav>)> = vec![("h j k l", icon::ARROWS_OUT_CARDINAL, "move", None)];
            if leader {
                legend.push(("H L", icon::ARROWS_LEFT_RIGHT, "move to team", None));
                legend.push(("s", icon::SHUFFLE, "shuffle", Some(Nav::Shortcut(egui::Key::S, egui::Modifiers::NONE))));
                legend.push(("m", icon::FLAG_CHECKERED, "mode", Some(Nav::Shortcut(egui::Key::M, egui::Modifiers::NONE))));
                legend.push(("r", icon::TROPHY, "rounds", Some(Nav::Shortcut(egui::Key::R, egui::Modifiers::NONE))));
            }
            legend.push(("esc", icon::ARROW_LEFT, "back", Some(Nav::Back)));
            let items: Vec<(&str, &str, &str)> = legend.iter().map(|(k, g, l, _)| (*k, *g, *l)).collect();
            if let Some(n) = icon_legend(ui, &pal, &items).and_then(|i| legend[i].3) {
                act = Some(Act::Nav(n));
            }
        });

        match act {
            Some(Act::Select(i, team)) => {
                self.custom_sel = i;
                self.custom_team = team;
                self.ui_sound(UiSound::Move, 1.0);
            }
            Some(Act::Team(id, team)) => {
                self.custom_edit(now, |s, ids| s.place(ids, id, team));
                self.custom_select(id);
            }
            Some(Act::Mode(m)) => self.custom_edit(now, |s, _| s.mode = m.id().to_string()),
            Some(Act::Rounds(n)) => self.custom_edit(now, |s, _| s.rounds = n),
            Some(Act::Nav(n)) => self.custom_nav(n, now),
            None => {}
        }
    }
}

/// Custom match scoreboard: the score, each team's players this round, the
/// rounds so far and where the match stands.
pub(super) fn match_card(ui: &mut egui::Ui, pal: &Palette, m: &custom::Match, round: u8, names: &HashMap<u64, String>, live: &[Standing], status: &str) {
    let dim = pal.text_dim.color();
    widgets::section_label(ui, pal, icon::SWORD, &format!("custom match · round {round} of {}", m.rounds));
    widgets::card(pal).inner_margin(Margin::same(18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let score = m.score();
        let winner = m.winner();
        // Score line.
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
        let painter = ui.painter();
        let c = rect.center();
        painter.text(c, Align2::CENTER_CENTER, format!("{}  –  {}", score[0], score[1]), FontId::proportional(size::DISPLAY), pal.text.color());
        for t in 0..2usize {
            let won = winner == Some(t as u8);
            let color = if won { pal.accent.color() } else { pal.text.color() };
            let label = if won { format!("{}  {}", icon::TROPHY, custom::TEAMS[t]) } else { custom::TEAMS[t].to_string() };
            let (pos, align) = if t == 0 { (rect.left_center(), Align2::LEFT_CENTER) } else { (rect.right_center(), Align2::RIGHT_CENTER) };
            painter.text(pos, align, label, FontId::proportional(size::TITLE), color);
        }
        ui.add_space(10.0);

        // This round, per team.
        let result = m.results.get(round as usize - 1);
        ui.spacing_mut().item_spacing.x = 48.0;
        ui.columns(2, |cols| {
            for (t, ui) in cols.iter_mut().enumerate() {
                for &(id, _) in m.teams.iter().filter(|(_, team)| *team as usize == t) {
                    let name = names.get(&id).cloned().unwrap_or_else(|| "Player".into());
                    let speed = match result {
                        Some(r) => r.wpm.iter().find(|(p, _)| *p == id).map_or("left".into(), |(_, w)| format!("{w:.0} wpm")),
                        None => match live.iter().find(|s| s.id == id) {
                            Some(s) if s.gone => "left".into(),
                            Some(s) => match s.done {
                                Some(f) => format!("{:.0} wpm", f.wpm),
                                None => format!("{:.0} wpm…", s.wpm),
                            },
                            None => "–".into(),
                        },
                    };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(name).size(size::BODY).color(pal.text.color()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(speed).size(size::BODY).color(dim));
                        });
                    });
                }
                if let Some(r) = result {
                    ui.add_space(4.0);
                    let color = if r.winner == Some(t as u8) { pal.accent.color() } else { pal.text.color() };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("team average").size(size::SMALL).color(dim));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{:.1} wpm", r.avg[t])).size(size::LABEL).strong().color(color));
                        });
                    });
                }
            }
        });

        // Rounds so far.
        if !m.results.is_empty() {
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                for r in &m.results {
                    let who = match r.winner {
                        Some(0) => "A",
                        Some(_) => "B",
                        None => "draw",
                    };
                    widgets::chip(ui, pal, icon::FLAG_CHECKERED, &format!("R{}  {:.0} · {:.0}  {who}", r.round, r.avg[0], r.avg[1]));
                }
            });
        }
        ui.add_space(12.0);
        ui.label(egui::RichText::new(status).size(size::BODY).color(if m.is_over() { pal.accent.color() } else { dim }));
    });
}
