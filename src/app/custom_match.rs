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
        if self.match_dialog.is_some() {
            self.match_dialog_nav(n, now);
            return;
        }
        let setup = self.custom_setup();
        let rows = self.custom_rows(&setup);
        let team = self.custom_team;
        // Index into `rows` of each player on the selected team.
        let mine: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].1 == team).collect();
        let pos = mine.iter().position(|&i| i == self.custom_sel);
        let selected = pos.map(|_| rows[self.custom_sel].0.id);
        match n {
            Nav::Back => self.open_squad_race(now),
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
                egui::Key::S => self.open_match_dialog(None, now),
                egui::Key::M => self.open_match_dialog(Some(Focus::Mode), now),
                egui::Key::R => self.open_match_dialog(Some(Focus::Rounds), now),
                egui::Key::G => self.open_match_dialog(Some(Focus::Grace), now),
                egui::Key::T => {
                    let seed: u64 = rand::random();
                    self.custom_edit(now, |s, ids| s.shuffle(ids, seed));
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// The Squad race page, with Custom match selected.
    pub(super) fn open_squad_race(&mut self, now: f64) {
        self.ui_sound(UiSound::Back, 1.0);
        self.play_path = vec![Group::Squad];
        self.play_selected = Group::Squad.entries().len() - 1;
        self.play_page_since = now;
        self.navigate(Screen::Play, -Vec2::X, now);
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
        self.custom_match = Some(custom::Match::from_setup(rand::random(), &setup, teams));
        self.start_round(now);
    }

    /// Leader: start the match's next round.
    pub(super) fn start_round(&mut self, now: f64) {
        let Some(m) = &self.custom_match else { return };
        let Some(n) = m.next_round() else { return };
        let mode = GameMode::from_id(&m.mode).unwrap_or(GameMode::Classic);
        let round = m.round(n);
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
        Some(match &net.round {
            Some(r) => custom::round_end(net.go_at, first, r.grace),
            None => casual::round_end(net.go_at, first),
        })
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

    /// Custom match setup: the teams get the page; mode, rounds and grace
    /// time live in the Match settings dialog (s).
    pub(super) fn custom_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        enum Act {
            Select(usize, u8),
            Team(u64, u8),
            Nav(Nav),
        }
        let mut act = None;
        let setup = self.custom_setup();
        let rows = self.custom_rows(&setup);
        let sel = Some(self.custom_sel).filter(|&i| rows.get(i).is_some_and(|r| r.1 == self.custom_team));
        let leader = self.online.is_host();
        let me = self.online.me();
        let owner = self.online.host();
        let dim = pal.text_dim.color();
        let biggest = (0..2u8).map(|t| rows.iter().filter(|r| r.1 == t).count()).max().unwrap_or(0).max(1);
        let my_recent = self.history.recent_wpm();
        let recent = move |m: &online::Member| if m.id == me { my_recent } else { m.recent };
        let avg = |t: u8| {
            let v: Vec<f32> = rows.iter().filter(|r| r.1 == t).filter_map(|r| recent(&r.0)).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32)
        };
        let avgs = [avg(0), avg(1)];

        ui.add_space(12.0);
        let crumbs = [(icon::HOUSE, "Home"), (Group::Squad.glyph(), "Squad race"), (icon::SWORD, "Custom match")];
        let mode = GameMode::from_id(&setup.mode).unwrap_or(GameMode::Classic);
        let summary = format!("{} · {} · {} s grace", mode.label(), custom::length_label(setup.rounds, setup.play_all), setup.grace);
        let mut chip = false;
        let status = "Two teams type the same text. The higher team average takes the round.";
        let mut home = false;
        match page_header(ui, &pal, &crumbs, status, |ui| {
            chip = header_chip(ui, &pal, mode.glyph(), &summary, "s").clicked();
        }) {
            Some(0) => home = true,
            Some(1) => act = Some(Act::Nav(Nav::Back)),
            _ => {}
        }
        if chip {
            act = Some(Act::Nav(Nav::Shortcut(egui::Key::S, egui::Modifiers::NONE)));
        }

        let waiting = format!("Waiting for {} to start", self.leader_name());
        let mut bar = Bar { back: Some((icon::CARET_LEFT, "Squad race", "esc")), ..Default::default() };
        if leader {
            bar.secondary.push((icon::SHUFFLE, "Shuffle teams", "t"));
            bar.hints = vec![("j k", "player"), ("shift h-l", "move to team")];
            bar.primary = Some((icon::PLAY, "Start match", "enter"));
        } else {
            bar.hints = vec![("j k", "player")];
            bar.status = waiting;
        }
        let hit = page_with_bar(ui, &pal, &bar, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let narrow = ui.available_width() < size::NARROW;
                // ---- balance bar
                if let [Some(a), Some(b)] = avgs {
                    widgets::card(&pal).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("Team A {a:.0}")).size(size::SMALL).color(dim));
                            let note = if !narrow {
                                let gap = (a - b).abs() / a.max(b).max(1.0);
                                let even = if gap < 0.06 { "even" } else if gap < 0.15 { "fairly even" } else { "lopsided" };
                                format!("· recent average wpm · {even}")
                            } else {
                                String::new()
                            };
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !note.is_empty() {
                                    ui.label(egui::RichText::new(note).size(size::CAPTION).color(dim));
                                }
                                ui.label(egui::RichText::new(format!("{b:.0} Team B")).size(size::SMALL).color(dim));
                                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 8.0, 8.0), Sense::hover());
                                let split = r.left() + r.width() * a / (a + b);
                                ui.painter().rect_filled(Rect::from_min_max(r.min, Pos2::new(split - 2.0, r.bottom())), 4.0, team_color(&pal, 0));
                                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(split + 2.0, r.top()), r.max), 4.0, team_color(&pal, 1));
                            });
                        });
                    });
                    ui.add_space(12.0);
                }
                // ---- teams
                let team_card = |ui: &mut egui::Ui, team: u8, act: &mut Option<Act>| {
                    let color = team_color(&pal, team);
                    let players: Vec<(usize, &(online::Member, u8))> = rows.iter().enumerate().filter(|(_, r)| r.1 == team).collect();
                    let resp = widgets::card(&pal).inner_margin(Margin::same(10)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            let (sq, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                            ui.painter().rect_filled(sq, 3.0, color);
                            ui.label(egui::RichText::new(custom::TEAMS[team as usize]).size(size::HEADING).color(pal.text.color()));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(8.0);
                                if let Some(a) = avgs[team as usize] {
                                    ui.label(egui::RichText::new("wpm avg").size(size::CAPTION).color(dim));
                                    ui.label(egui::RichText::new(format!("{a:.0}")).size(size::HEADING).color(pal.text.color()));
                                } else {
                                    let n = players.len();
                                    ui.label(egui::RichText::new(if n == 1 { "1 player".into() } else { format!("{n} players") }).size(size::SMALL).color(dim));
                                }
                            });
                        });
                        ui.add_space(6.0);
                        for (i, (m, _)) in &players {
                            let selected = Some(*i) == sel;
                            let level = if m.id == me { self.history.level().0 } else { m.level.unwrap_or(1) };
                            let mut tags = Vec::new();
                            if m.id == owner {
                                tags.push((format!("{} leader", icon::CROWN), true));
                            }
                            let mut bits = Vec::new();
                            if m.id == me {
                                bits.push("you".to_string());
                            }
                            if m.busy {
                                bits.push(format!("{} in a solo race", icon::HOURGLASS));
                            } else if let Some(w) = recent(m) {
                                bits.push(format!("{w:.0} recent"));
                            }
                            let other = 1 - team;
                            let to = format!("{} {}", custom::TEAMS[other as usize], icon::ARROW_RIGHT);
                            let key = if other == 0 { "shift h" } else { "shift l" };
                            let actions = if leader { vec![("", to.as_str(), key)] } else { Vec::new() };
                            let row = PlayerRow {
                                id: m.id,
                                name: &m.name,
                                avatar: self.avatars.get(&m.id).map(|t| t.id()),
                                level: Some(level),
                                tags,
                                status: Some(bits.join(" · ")).filter(|s| !s.is_empty()),
                                selected,
                                you: m.id == me,
                                actions,
                                ..Default::default()
                            };
                            let hit = player_row(ui, &pal, &row);
                            if hit.action.is_some() {
                                *act = Some(Act::Team(m.id, other));
                            } else if hit.row.clicked() {
                                *act = Some(if selected && leader { Act::Team(m.id, other) } else { Act::Select(*i, team) });
                            }
                        }
                        // Even card heights; an empty team says how to fill it.
                        let missing = biggest - players.len();
                        if players.is_empty() || (!narrow && missing > 0) {
                            let h = if players.is_empty() { 52.0 } else { missing as f32 * 52.0 };
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
                            if players.is_empty() || missing > 0 {
                                let slot = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::new(rect.width() - 8.0, 44.0));
                                dashed_rect(ui.painter(), slot, pal.text_dim.alpha(0.35));
                                let text = if players.is_empty() { "No one yet · shift h / l moves a player here" } else { "Room for more" };
                                ui.painter().text(slot.center(), Align2::CENTER_CENTER, text, FontId::proportional(size::CAPTION), dim);
                            }
                        }
                    });
                    // Team color stripe along the top.
                    let r = resp.response.rect;
                    ui.painter().rect_filled(Rect::from_min_size(r.min + Vec2::new(12.0, 0.0), Vec2::new(r.width() - 24.0, 3.0)), 2.0, color);
                };
                if narrow {
                    team_card(ui, 0, &mut act);
                    ui.add_space(12.0);
                    team_card(ui, 1, &mut act);
                } else {
                    ui.columns(2, |cols| {
                        team_card(&mut cols[0], 0, &mut act);
                        team_card(&mut cols[1], 1, &mut act);
                    });
                }
                ui.add_space(10.0);
                let busy: Vec<&str> = rows.iter().filter(|r| r.0.busy).map(|r| r.0.name.as_str()).collect();
                if !busy.is_empty() {
                    let who = busy.join(", ");
                    let verb = if busy.len() == 1 { "is" } else { "are" };
                    ui.label(egui::RichText::new(format!("{who} {verb} in a solo race and sit out until they're back in the menu.")).size(size::SMALL).color(dim));
                }
            });
        });
        match hit {
            Some(BarHit::Back) => act = Some(Act::Nav(Nav::Back)),
            Some(BarHit::Secondary(0)) => act = Some(Act::Nav(Nav::Shortcut(egui::Key::T, egui::Modifiers::NONE))),
            Some(BarHit::Primary) => act = Some(Act::Nav(Nav::Activate)),
            _ => {}
        }

        if self.match_dialog.is_some() {
            self.match_dialog_ui(ui.ctx(), now);
        }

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
            Some(Act::Nav(n)) => self.custom_nav(n, now),
            None => {}
        }
        if home {
            self.go_home(now);
        }
    }

    /// Leader: open Match settings on a copy of the setup, focused on `focus`.
    pub(super) fn open_match_dialog(&mut self, focus: Option<Focus>, now: f64) {
        if !self.leader_check(now) {
            return;
        }
        let setup = self.custom_setup();
        let mode = ONLINE_MODES.iter().position(|m| m.id() == setup.mode).unwrap_or(0);
        let focus = match focus {
            Some(f) => f,
            None => Focus::Mode,
        };
        self.match_dialog = Some(MatchDraft { setup, focus, mode, typed: None });
        self.ui_sound(UiSound::Select, 1.0);
    }

    fn match_dialog_nav(&mut self, n: Nav, now: f64) {
        let Some(d) = &mut self.match_dialog else { return };
        let mut sound = Some((UiSound::Move, 1.0));
        match n {
            Nav::Back => {
                self.match_dialog = None;
                self.ui_sound(UiSound::Back, 1.0);
                return;
            }
            Nav::Activate => {
                self.save_match_dialog(now);
                return;
            }
            Nav::Down => d.focus = d.focus.next(),
            Nav::Up => d.focus = d.focus.prev(),
            Nav::Left | Nav::Right | Nav::BigLeft | Nav::BigRight => {
                let up = matches!(n, Nav::Right | Nav::BigRight);
                d.typed = None;
                match d.focus {
                    Focus::Mode => {
                        let len = ONLINE_MODES.len();
                        d.mode = if up { (d.mode + 1) % len } else { (d.mode + len - 1) % len };
                    }
                    Focus::Rounds => d.setup.rounds = step_rounds(d.setup.rounds, up),
                    Focus::Length => d.setup.play_all = up,
                    Focus::Grace => d.setup.grace = step_grace(d.setup.grace, up),
                }
            }
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
                egui::Key::M => d.focus = Focus::Mode,
                egui::Key::R => d.focus = Focus::Rounds,
                egui::Key::G => d.focus = Focus::Grace,
                egui::Key::S => {
                    self.match_dialog = None;
                    self.ui_sound(UiSound::Back, 1.0);
                    return;
                }
                _ => {
                    let digit = if key == egui::Key::Num0 { Some(0) } else { number_index(key).map(|i| i as u8 + 1) };
                    match (digit, d.focus) {
                        (Some(x), Focus::Rounds) => {
                            // Two quick digits make a two-digit number.
                            let n = match d.typed {
                                Some((prev, at)) if now - at < 1.2 && prev * 10 + x <= custom::MAX_ROUNDS => prev * 10 + x,
                                _ => x,
                            };
                            d.typed = Some((n, now));
                            if n >= 1 {
                                d.setup.rounds = n;
                            }
                        }
                        (Some(x), Focus::Mode) if (1..=ONLINE_MODES.len() as u8).contains(&x) => d.mode = x as usize - 1,
                        _ => sound = None,
                    }
                }
            },
            _ => sound = None,
        }
        if let Some((s, p)) = sound {
            self.ui_sound(s, p);
        }
    }

    fn save_match_dialog(&mut self, now: f64) {
        let Some(d) = self.match_dialog.take() else { return };
        let mode = ONLINE_MODES[d.mode.min(ONLINE_MODES.len() - 1)].id().to_string();
        self.custom_edit(now, |s, _| {
            s.mode = mode;
            s.rounds = d.setup.rounds.clamp(1, custom::MAX_ROUNDS);
            s.play_all = d.setup.play_all;
            s.grace = d.setup.grace.clamp(custom::GRACE_MIN, custom::GRACE_MAX);
        });
    }

    fn match_dialog_ui(&mut self, ctx: &egui::Context, now: f64) {
        let pal = self.pal().clone();
        let dim = pal.text_dim.color();
        let Some(d) = self.match_dialog.clone() else { return };
        let mut set: Option<MatchDraft> = None;
        let mut save = false;
        let mut cancel = false;
        let closed = dialog(ctx, &pal, "match_settings", icon::GEAR_SIX, "Match settings", 560.0, |ui| {
            let mut nd = d.clone();
            let section = |ui: &mut egui::Ui, glyph: &str, label: &str, key: &str| {
                ui.horizontal(|ui| {
                    widgets::section_label(ui, &pal, glyph, label);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(widgets::keycaps_width(ui.painter(), key, &pal), widgets::CAP_H), Sense::hover());
                        key_badge(ui.painter(), r.right_center(), Align2::RIGHT_CENTER, key, &pal);
                    });
                });
            };
            // ---- mode
            section(ui, icon::FLAG_CHECKERED, "Mode", "m");
            for (i, m) in ONLINE_MODES.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                let focused = d.focus == Focus::Mode && d.mode == i;
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                widgets::highlight(ui.painter(), rect, 9.0, hover, if focused { 1.0 } else { 0.0 }, &pal);
                if focused {
                    ui.scroll_to_rect(rect, None);
                }
                radio(ui.painter(), Pos2::new(rect.left() + 18.0, rect.center().y), d.mode == i, &pal);
                paint_icon(ui.painter(), Rect::from_center_size(Pos2::new(rect.left() + 48.0, rect.center().y), Vec2::splat(20.0)), m.glyph(), size::ICON, pal.accent.color());
                ui.painter().text(Pos2::new(rect.left() + 70.0, rect.center().y), Align2::LEFT_CENTER, m.label(), FontId::proportional(size::BODY), pal.text.color());
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    nd.mode = i;
                    nd.focus = Focus::Mode;
                    set = Some(nd.clone());
                }
            }
            ui.add_space(14.0);
            // ---- rounds
            section(ui, icon::TROPHY, "Rounds", "r");
            let r = nd.setup.rounds;
            let (title, sub) = match (r, nd.setup.play_all) {
                (1, _) => ("1 round".to_string(), "one race decides it".to_string()),
                (n, true) => (format!("All {n} rounds"), "every round is played; most rounds won takes it".to_string()),
                (n, false) => (format!("Best of {n}"), format!("first team to {} wins", n / 2 + 1)),
            };
            if let Some(delta) = stepper_row(ui, &pal, &title, &sub, &r.to_string(), "", d.focus == Focus::Rounds) {
                nd.setup.rounds = step_rounds(r, delta);
                nd.focus = Focus::Rounds;
                set = Some(nd.clone());
            }
            ui.add_space(6.0);
            if let Some(i) = segmented(ui, &pal, &["Best of", "Play all rounds"], nd.setup.play_all as usize, d.focus == Focus::Length) {
                nd.setup.play_all = i == 1;
                nd.focus = Focus::Length;
                set = Some(nd.clone());
            }
            ui.add_space(4.0);
            key_hints(ui, &pal, &[("h l", "change · or type a number, 1–15")]);
            ui.add_space(12.0);
            // ---- grace
            section(ui, icon::HOURGLASS, "Grace time", "g");
            let g = nd.setup.grace;
            if let Some(delta) = stepper_row(ui, &pal, "After the first finisher", "late typers keep what they had", &g.to_string(), "s", d.focus == Focus::Grace) {
                nd.setup.grace = step_grace(g, delta);
                nd.focus = Focus::Grace;
                set = Some(nd.clone());
            }
        }, |ui| {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, &pal, icon::CHECK, "Save", "enter", true).clicked() {
                        save = true;
                    }
                    ui.add_space(6.0);
                    if action_button(ui, &pal, icon::X, "Cancel", "esc", false).clicked() {
                        cancel = true;
                    }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("setting").size(size::CAPTION).color(dim));
                    let (r, _) = ui.allocate_exact_size(Vec2::new(widgets::keycaps_width(ui.painter(), "j k", &pal), widgets::CAP_H), Sense::hover());
                    key_badge(ui.painter(), r.left_center(), Align2::LEFT_CENTER, "j k", &pal);
                });
            });
        });
        if let Some(nd) = set {
            self.match_dialog = Some(nd);
            self.ui_sound(UiSound::Move, 1.0);
        }
        if save {
            self.save_match_dialog(now);
        } else if cancel || closed {
            self.match_dialog = None;
            self.ui_sound(UiSound::Back, 1.0);
        }
    }
}

/// Which part of Match settings the keys change.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Focus {
    Mode,
    Rounds,
    Length,
    Grace,
}

impl Focus {
    const ALL: [Focus; 4] = [Focus::Mode, Focus::Rounds, Focus::Length, Focus::Grace];
    fn next(self) -> Self {
        let i = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(i + 1) % 4]
    }
    fn prev(self) -> Self {
        let i = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(i + 3) % 4]
    }
}

/// Match settings being edited; saved on enter.
#[derive(Clone, Debug)]
pub(super) struct MatchDraft {
    pub(super) setup: custom::Setup,
    pub(super) focus: Focus,
    /// Index into ONLINE_MODES.
    pub(super) mode: usize,
    /// A digit typed for the rounds, and when (for two-digit numbers).
    pub(super) typed: Option<(u8, f64)>,
}

fn step_rounds(r: u8, up: bool) -> u8 {
    if up { (r + 1).min(custom::MAX_ROUNDS) } else { r.saturating_sub(1).max(1) }
}

fn step_grace(g: u16, up: bool) -> u16 {
    if up { (g + custom::GRACE_STEP).min(custom::GRACE_MAX) } else { g.saturating_sub(custom::GRACE_STEP).max(custom::GRACE_MIN) }
}

/// Team A in the accent color, Team B in the palette's first line color.
pub(super) fn team_color(pal: &Palette, team: u8) -> Color32 {
    if team == 0 { pal.accent.color() } else { pal.lines[0].color() }
}

fn dashed_rect(painter: &egui::Painter, r: Rect, color: Color32) {
    let st = Stroke::new(1.0, color);
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    for w in pts.windows(2) {
        painter.extend(egui::Shape::dashed_line(&[w[0], w[1]], st, 5.0, 4.0));
    }
}

fn radio(painter: &egui::Painter, c: Pos2, on: bool, pal: &Palette) {
    painter.circle_stroke(c, 7.0, Stroke::new(1.5, if on { pal.accent.color() } else { pal.text_dim.color() }));
    if on {
        painter.circle_filled(c, 3.5, pal.accent.color());
    }
}

/// A labelled value with − / + buttons. Returns Some(up) when one was clicked.
fn stepper_row(ui: &mut egui::Ui, pal: &Palette, title: &str, sub: &str, value: &str, unit: &str, focused: bool) -> Option<bool> {
    let mut out = None;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
    if focused {
        ui.scroll_to_rect(rect, None);
    }
    let painter = ui.painter();
    painter.text(Pos2::new(rect.left() + 2.0, rect.center().y - 9.0), Align2::LEFT_CENTER, title, FontId::proportional(size::BODY), pal.text.color());
    painter.text(Pos2::new(rect.left() + 2.0, rect.center().y + 10.0), Align2::LEFT_CENTER, sub, FontId::proportional(size::CAPTION), pal.text_dim.color());
    let box_r = Rect::from_min_size(Pos2::new(rect.right() - 140.0, rect.center().y - 20.0), Vec2::new(140.0, 40.0));
    painter.rect(box_r, 12.0, pal.background.alpha(0.4), Stroke::new(if focused { 1.5 } else { 1.0 }, if focused { pal.accent.color() } else { pal.text.alpha(0.08) }), StrokeKind::Inside);
    let v = format!("{value}{}", if unit.is_empty() { String::new() } else { format!(" {unit}") });
    painter.text(box_r.center(), Align2::CENTER_CENTER, v, FontId::proportional(size::LABEL), pal.text.color());
    for (i, glyph) in [icon::MINUS, icon::PLUS].iter().enumerate() {
        let b = Rect::from_center_size(Pos2::new(if i == 0 { box_r.left() + 20.0 } else { box_r.right() - 20.0 }, box_r.center().y), Vec2::splat(30.0));
        let resp = ui.interact(b, egui::Id::unique(("stepper", title, i)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
        ui.painter().rect_filled(b, 8.0, pal.text.alpha(0.05 + 0.08 * hover));
        paint_icon(ui.painter(), b, glyph, size::BODY, pal.text.color());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out = Some(i == 1);
        }
    }
    out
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
