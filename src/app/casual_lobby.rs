//! Casual lobbies: no visible owner. Players vote on the next mode, race it
//! for `casual::ROUNDS` rounds, then vote again; a chat runs alongside.
//! The Steam lobby owner's game runs the clock without anyone seeing it.

use super::*;

/// Casual lobby state, as this player knows it.
#[derive(Default)]
pub(super) struct CasualLobby {
    /// The open vote and when it closes (local time).
    pub(super) ballot: Option<(casual::Ballot, f64)>,
    /// Clock runner: when the ballot was last sent out.
    pub(super) ballot_sent: f64,
    /// The set being played (or last played) and its mode.
    pub(super) set: Option<(casual::SetRound, GameMode)>,
    /// When the next round (or the next vote) starts, during a break.
    pub(super) next: Option<f64>,
    /// Clock runner: the race already scored, so each is scored once.
    pub(super) scored: Option<u32>,
    /// Keyboard selection in the vote.
    pub(super) sel: usize,
    pub(super) chat: Vec<ChatLine>,
    pub(super) chat_input: String,
    /// Focus the chat box on the next frame.
    pub(super) chat_focus: bool,
}

pub(super) struct ChatLine {
    /// 0 for lobby notices ("Marta joined").
    pub(super) from: u64,
    pub(super) name: String,
    pub(super) text: String,
}

/// Lines kept in the chat.
const CHAT_KEEP: usize = 80;

impl TypeFever {
    /// In a public (casual) lobby.
    pub(super) fn is_casual(&self) -> bool {
        self.online.in_lobby() && self.online.visibility() == Visibility::Public
    }

    pub(super) fn casual_reset(&mut self) {
        self.casual = CasualLobby::default();
    }

    /// A casual round started (sent by the clock runner, or started here).
    pub(super) fn casual_started(&mut self, set: casual::SetRound, mode: GameMode) {
        if let Some(net) = &mut self.net {
            net.set = Some(set.clone());
        }
        self.casual.set = Some((set, mode));
        self.casual.ballot = None;
        self.casual.next = None;
    }

    /// The clock runner says a vote is open.
    pub(super) fn casual_ballot_in(&mut self, ballot: casual::Ballot, left: f64, now: f64) {
        let fresh = self.casual.ballot.as_ref().is_none_or(|(b, _)| b.id != ballot.id);
        self.casual.ballot = Some((ballot, now + left.max(0.0)));
        self.casual.next = None;
        if fresh {
            self.casual.sel = 0;
            self.casual.set = None;
            // Back from the last round's results to vote.
            if matches!(self.screen, Screen::Results(_)) {
                self.navigate(Screen::Lobby, -Vec2::X, now);
            }
        }
    }

    /// Clock runner: open a vote.
    fn casual_open_ballot(&mut self, now: f64) {
        let ballot = casual::Ballot::new(rand::random(), rand::random());
        self.online.send(&Msg::Ballot { ballot: ballot.clone(), left: casual::VOTE }, true);
        self.online.set_lobby_value("phase", "vote");
        self.casual.ballot_sent = now;
        self.casual_ballot_in(ballot, casual::VOTE, now);
    }

    /// Clock runner: start a round of `mode` for everyone in the lobby.
    fn casual_start_round(&mut self, mode: GameMode, set: casual::SetRound, now: f64) {
        let text = self.text_for(mode);
        let race: u32 = rand::random();
        let time_limit = mode.time_limit();
        // Whoever is in a solo race sits this round out instead of losing it.
        let racers: Vec<u64> = self.online.members().iter().filter(|m| !m.busy).map(|m| m.id).collect();
        let msg = Msg::Start { race, mode: mode.id().to_string(), text: text.clone(), time_limit, racers: racers.clone(), round: None, set: Some(set.clone()) };
        self.online.send(&msg, true);
        self.online.set_lobby_value("phase", &casual::phase(set.round, mode.id()));
        self.begin_net_race(race, mode, text, time_limit, &racers, None, now);
        self.casual_started(set, mode);
    }

    /// Every frame. Only the lobby owner's game acts: it scores rounds,
    /// runs the breaks and the vote, and starts rounds.
    pub(super) fn casual_upkeep(&mut self, now: f64) {
        if !self.is_casual() || !self.online.is_host() {
            return;
        }
        let players = self.online.members().len();

        // A round running: wait for everyone, or the cutoff.
        if let Some(net) = &self.net
            && net.set.is_some()
            && self.casual.scored != Some(net.id)
        {
            let me_done = self.race.is_finished() || net.quit;
            let all_in = net.racers.iter().all(|r| r.done.is_some() || r.gone);
            let end = self.round_end().unwrap_or(f64::INFINITY);
            if (me_done && all_in) || now > end + PLACE_WAIT {
                self.casual.scored = Some(net.id);
                self.casual.next = Some(now + casual::BREAK);
                self.online.send(&Msg::NextRound { left: casual::BREAK }, true);
            }
            return;
        }

        // The break after a round: next round, or back to voting.
        if let Some(at) = self.casual.next {
            if now >= at {
                self.casual.next = None;
                match self.casual.set.clone() {
                    Some((set, mode)) if !set.is_last() && players >= 2 => {
                        self.casual_start_round(mode, casual::SetRound { id: set.id, round: set.round + 1 }, now);
                    }
                    _ => {
                        self.casual.set = None;
                        if players >= 2 {
                            self.casual_open_ballot(now);
                        }
                    }
                }
            }
            return;
        }

        if players < 2 {
            if self.casual.ballot.take().is_some() {
                self.online.set_lobby_value("phase", "wait");
            }
            return;
        }
        match self.casual.ballot.clone() {
            None => self.casual_open_ballot(now),
            Some((ballot, ends)) if now >= ends => {
                let votes: Vec<(u32, String)> = self.online.members().iter().filter_map(|m| m.vote.clone()).collect();
                let mode = GameMode::from_id(&ballot.winner(&votes, rand::random())).unwrap_or(GameMode::Classic);
                self.casual_start_round(mode, casual::SetRound { id: rand::random(), round: 1 }, now);
            }
            // Again every second, for anyone who just joined.
            Some((ballot, ends)) if now - self.casual.ballot_sent >= 1.0 => {
                self.casual.ballot_sent = now;
                self.online.send(&Msg::Ballot { ballot, left: ends - now }, false);
            }
            Some(_) => {}
        }
    }

    /// Vote for option `i` of the open ballot.
    fn casual_vote(&mut self, i: usize, now: f64) {
        let Some((ballot, ends)) = &self.casual.ballot else { return };
        let Some(mode) = ballot.options.get(i).cloned() else { return };
        if now >= *ends {
            return;
        }
        let id = ballot.id;
        self.casual.sel = i;
        self.online.set_vote(id, &mode);
        self.ui_sound(UiSound::Select, 1.0 + 0.06 * i as f64);
    }

    /// One line on where the set stands, for the race and results screens.
    pub(super) fn casual_line(&self, now: f64) -> Option<String> {
        let (set, mode) = self.casual.set.as_ref()?;
        let mut line = format!("{}  {}   ·   round {} of {}", mode.glyph(), mode.label(), set.round, casual::ROUNDS);
        match self.casual.next {
            Some(at) if set.is_last() => line += &format!("   ·   next vote in {:.0} s", (at - now).max(0.0).ceil()),
            Some(at) => line += &format!("   ·   round {} starts in {:.0} s", set.round + 1, (at - now).max(0.0).ceil()),
            None => {}
        }
        Some(line)
    }

    pub(super) fn chat_in(&mut self, from: u64, text: &str, _now: f64) {
        let Some(text) = casual::clean_chat(text) else { return };
        let Some(name) = self.online.members().iter().find(|m| m.id == from).map(|m| m.name.clone()) else { return };
        self.chat_push(ChatLine { from, name, text });
        // Not mid-race: a chime there would break concentration.
        if !matches!(self.screen, Screen::Racing) {
            self.ui_sound(UiSound::ChatReceive, 1.0);
        }
    }

    /// A lobby notice in the chat ("Marta joined"), in casual lobbies.
    pub(super) fn chat_system(&mut self, text: &str, _now: f64) {
        if self.is_casual() {
            self.chat_push(ChatLine { from: 0, name: String::new(), text: text.to_string() });
        }
    }

    fn chat_push(&mut self, line: ChatLine) {
        self.casual.chat.push(line);
        let over = self.casual.chat.len().saturating_sub(CHAT_KEEP);
        self.casual.chat.drain(..over);
    }

    fn chat_send(&mut self) {
        let input = std::mem::take(&mut self.casual.chat_input);
        let Some(text) = casual::clean_chat(&input) else { return };
        self.online.send(&Msg::Chat { text: text.clone() }, true);
        self.ui_sound(UiSound::ChatSend, 1.0);
        let me = self.online.me();
        self.chat_push(ChatLine { from: me, name: self.username.clone(), text });
    }

    pub(super) fn casual_nav(&mut self, n: Nav, now: f64) {
        let options = self.casual.ballot.as_ref().map_or(0, |(b, _)| b.options.len());
        match n {
            Nav::Back => self.ask_leave_lobby(now),
            Nav::Down | Nav::Up if options > 0 => {
                let step = if n == Nav::Down { 1 } else { options - 1 };
                self.casual.sel = (self.casual.sel + step) % options;
                self.ui_sound(UiSound::Move, if n == Nav::Down { 0.97 } else { 1.03 });
            }
            Nav::Activate if options > 0 => self.casual_vote(self.casual.sel, now),
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt && !m.command => match key {
                egui::Key::T => self.casual.chat_focus = true,
                egui::Key::X => self.ask_leave_lobby(now),
                _ => {
                    if let Some(i) = number_index(key).filter(|&i| i < options) {
                        self.casual_vote(i, now);
                    }
                }
            },
            _ => {}
        }
    }

    pub(super) fn casual_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        ui.add_space(12.0);
        let crumbs = [(icon::HOUSE, "Home"), (Group::Multiplayer.glyph(), "Multiplayer"), (Group::Casual.glyph(), "Casual lobby")];
        let leave = matches!(breadcrumbs(ui, &pal, &crumbs, "leave"), Some(0 | 1));
        ui.add_space(20.0);

        let members = self.online.members().to_vec();
        let avatars: HashMap<u64, egui::TextureId> = self.avatars.iter().map(|(k, v)| (*k, v.id())).collect();
        let me = self.online.me();
        let ballot = self.casual.ballot.clone();
        let status = self.casual_status(&members, now);

        let avail = ui.available_size();
        let wide = avail.x >= 900.0;
        let gap = 20.0;
        let body_h = (avail.y - 44.0).max(440.0);
        let mut vote = None;
        let mut send = false;
        if wide {
            let left_w = ((avail.x - gap) * 0.55).floor();
            let right_w = avail.x - gap - left_w;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(Vec2::new(left_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    players_card(ui, &pal, &members, me, &avatars, ballot.as_ref().map(|b| &b.0));
                    ui.add_space(16.0);
                    let h = ui.available_height();
                    send = self.chat_card(ui, &pal, h);
                });
                ui.add_space(gap);
                ui.allocate_ui_with_layout(Vec2::new(right_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    vote = vote_card(ui, &pal, &members, me, &avatars, ballot.as_ref(), self.casual.sel, &status, now, body_h);
                });
            });
        } else {
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(body_h).show(ui, |ui| {
                vote = vote_card(ui, &pal, &members, me, &avatars, ballot.as_ref(), self.casual.sel, &status, now, 0.0);
                ui.add_space(16.0);
                players_card(ui, &pal, &members, me, &avatars, ballot.as_ref().map(|b| &b.0));
                ui.add_space(16.0);
                send = self.chat_card(ui, &pal, 280.0);
            });
        }
        ui.add_space(12.0);
        key_hints(ui, &pal, &[("1-3", "vote"), ("j k", "move"), ("enter", "vote"), ("t", "chat"), ("x", "leave lobby")]);

        if send {
            self.chat_send();
        }
        if let Some(i) = vote {
            self.casual_vote(i, now);
        }
        if leave {
            self.ask_leave_lobby(now);
        }
    }

    /// What the vote card says when no vote is open.
    fn casual_status(&self, members: &[online::Member], now: f64) -> (String, String) {
        let racing_here = self.net.as_ref().is_some_and(|n| n.set.is_some() && !n.quit && !self.race.is_finished());
        if let Some(at) = self.casual.next {
            let secs = (at - now).max(0.0).ceil();
            return match &self.casual.set {
                Some((set, mode)) if !set.is_last() => (format!("Round {} of {} starts in {secs:.0} s", set.round + 1, casual::ROUNDS), format!("{} again. Get ready.", mode.label())),
                _ => (format!("The next vote opens in {secs:.0} s"), "That was the last round of this mode.".into()),
            };
        }
        if let Some((round, mode)) = self.online.lobby_value("phase").as_deref().and_then(casual::parse_phase) {
            let mode = GameMode::from_id(&mode).unwrap_or(GameMode::Classic);
            let what = format!("Round {round} of {}: {} in progress", casual::ROUNDS, mode.label());
            let you = if racing_here { "You're racing it." } else { "You'll race the next round." };
            return (what, you.into());
        }
        if members.len() < 2 {
            return ("Waiting for another racer to join".into(), "The vote opens as soon as someone's here.".into());
        }
        ("The vote opens in a moment".into(), String::new())
    }

    /// The chat: recent lines and a box to type in. True when a line should be sent.
    fn chat_card(&mut self, ui: &mut egui::Ui, pal: &Palette, height: f32) -> bool {
        let mut send = false;
        let me = self.online.me();
        widgets::card(pal).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((height - 36.0).max(120.0));
            widgets::section_label(ui, pal, icon::CHAT_CIRCLE, "chat");
            let lines_h = (height - 36.0 - 84.0).max(60.0);
            egui::ScrollArea::vertical()
                .id_salt("casual_chat")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .max_height(lines_h)
                .show(ui, |ui| {
                    if self.casual.chat.is_empty() {
                        ui.label(egui::RichText::new("No messages yet. Say hi.").size(size::SMALL).color(pal.text_dim.color()));
                    }
                    for line in &self.casual.chat {
                        let mut job = LayoutJob::default();
                        let font = FontId::proportional(size::BODY);
                        if line.from == 0 {
                            job.append(&format!("· {}", line.text), 0.0, egui::TextFormat::simple(font, pal.text_dim.color()));
                        } else {
                            let color = if line.from == me { pal.accent.color() } else { pal.text.color() };
                            job.append(&line.name, 0.0, egui::TextFormat::simple(font.clone(), color));
                            job.append(&format!("  {}", line.text), 0.0, egui::TextFormat::simple(font, pal.text.color().gamma_multiply(0.85)));
                        }
                        job.wrap.max_width = ui.available_width();
                        ui.label(job);
                    }
                });
            ui.add_space(8.0);
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.casual.chat_input)
                    .hint_text("Press t to chat")
                    .char_limit(casual::MAX_CHAT)
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut self.casual.chat_focus) {
                edit.request_focus();
            }
            // Enter sends and keeps the box focused, so the next keys stay chat;
            // only Esc (or clicking away) hands the keys back to the lobby.
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                send = true;
                self.casual.chat_focus = true;
            }
        });
        send
    }
}

/// An avatar: their Steam picture, or initials.
fn face(painter: &egui::Painter, rect: Rect, m: &online::Member, i: usize, avatars: &HashMap<u64, egui::TextureId>, pal: &Palette) {
    match avatars.get(&m.id) {
        Some(tex) => widgets::avatar_image(painter, rect, *tex),
        None => {
            let initials: String = m.name.chars().take(2).collect::<String>().to_uppercase();
            widgets::avatar(painter, rect, &initials, pal, i);
        }
    }
}

/// Everyone in the lobby: level, last round's wpm and what they voted.
fn players_card(ui: &mut egui::Ui, pal: &Palette, members: &[online::Member], me: u64, avatars: &HashMap<u64, egui::TextureId>, ballot: Option<&casual::Ballot>) {
    let dim = pal.text_dim.color();
    widgets::card(pal).inner_margin(Margin::same(18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            widgets::section_label(ui, pal, icon::USERS_THREE, &format!("players · {}/{}", members.len(), online::MAX_MEMBERS));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new("last round · vote").size(size::CAPTION).color(dim));
            });
        });
        ui.add_space(4.0);
        for (i, m) in members.iter().enumerate() {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
            let painter = ui.painter();
            if m.id == me {
                painter.rect_filled(rect, 10.0, pal.accent.alpha(0.08));
            }
            let av = Rect::from_center_size(Pos2::new(rect.left() + 26.0, rect.center().y), Vec2::splat(34.0));
            face(painter, av, m, i, avatars, pal);
            if let Some(level) = m.level {
                widgets::level_ring(painter, av, level, m.progress, pal);
            }
            let name = if m.id == me { format!("{} (you)", m.name) } else { m.name.clone() };
            let x = av.right() + 16.0;
            painter.text(Pos2::new(x, rect.center().y - 8.0), Align2::LEFT_CENTER, name, FontId::proportional(size::LABEL), pal.text.color());
            let sub = m.level.map_or_else(String::new, |l| format!("Level {l}"));
            painter.text(Pos2::new(x, rect.center().y + 10.0), Align2::LEFT_CENTER, sub, FontId::proportional(size::SMALL), dim);

            // Vote, at the far right; last round's wpm before it.
            let vote_x = rect.right() - 22.0;
            let voted = ballot.and_then(|b| m.vote.as_ref().filter(|(id, _)| *id == b.id)).and_then(|(_, mode)| GameMode::from_id(mode));
            match voted {
                Some(mode) => paint_icon(painter, Rect::from_center_size(Pos2::new(vote_x, rect.center().y), Vec2::splat(22.0)), mode.glyph(), size::ICON, pal.accent.color()),
                None => {
                    painter.text(Pos2::new(vote_x, rect.center().y), Align2::CENTER_CENTER, "·", FontId::proportional(size::LABEL), pal.text_dim.alpha(0.5));
                }
            }
            let wpm_x = vote_x - 34.0;
            match m.last {
                Some(wpm) => {
                    let unit = painter.text(Pos2::new(wpm_x, rect.center().y), Align2::RIGHT_CENTER, "wpm", FontId::proportional(size::CAPTION), dim);
                    painter.text(Pos2::new(unit.left() - 5.0, rect.center().y), Align2::RIGHT_CENTER, format!("{wpm:.0}"), FontId::proportional(size::LABEL), pal.text.color());
                }
                None => {
                    painter.text(Pos2::new(wpm_x, rect.center().y), Align2::RIGHT_CENTER, "—", FontId::proportional(size::LABEL), pal.text_dim.alpha(0.5));
                }
            }
        }
    });
}

/// The vote: each option with its voters' pictures under it, and the clock.
/// Without an open vote, `status` (a title and a line) says what's happening.
#[allow(clippy::too_many_arguments)]
fn vote_card(
    ui: &mut egui::Ui,
    pal: &Palette,
    members: &[online::Member],
    me: u64,
    avatars: &HashMap<u64, egui::TextureId>,
    ballot: Option<&(casual::Ballot, f64)>,
    sel: usize,
    status: &(String, String),
    now: f64,
    min_h: f32,
) -> Option<usize> {
    let dim = pal.text_dim.color();
    let mut clicked = None;
    widgets::card(pal).inner_margin(Margin::same(18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((min_h - 36.0).max(0.0));
        ui.horizontal(|ui| {
            widgets::section_label(ui, pal, icon::CHECK_SQUARE, "vote the next mode");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{} rounds each", casual::ROUNDS)).size(size::CAPTION).color(dim));
            });
        });
        ui.add_space(6.0);
        let Some((ballot, ends)) = ballot else {
            ui.add_space(24.0);
            ui.label(egui::RichText::new(format!("{}  {}", icon::HOURGLASS, status.0)).size(size::TITLE).color(pal.text.color()));
            if !status.1.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&status.1).size(size::BODY).color(dim));
            }
            return;
        };
        let votes: Vec<(u32, String)> = members.iter().filter_map(|m| m.vote.clone()).collect();
        let counts = ballot.counts(&votes);
        let total = members.len().max(1) as f32;
        let mine = members.iter().find(|m| m.id == me).and_then(|m| m.vote.as_ref()).filter(|(id, _)| *id == ballot.id).map(|(_, m)| m.clone());
        for (i, option) in ballot.options.iter().enumerate() {
            let mode = GameMode::from_id(option).unwrap_or(GameMode::Classic);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 96.0), Sense::click());
            let ctx = ui.ctx();
            let hover = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.1);
            let t = ctx.animate_bool_with_time(egui::Id::unique(("casual_vote_sel", i)), i == sel, 0.12);
            let share = ctx.animate_value_with_time(egui::Id::unique(("casual_vote_share", ballot.id, i)), counts[i] as f32 / total, 0.25);
            let painter = ui.painter();
            painter.rect_filled(rect, 12.0, pal.text.alpha(0.03));
            if share > 0.0 {
                let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width() * share, rect.height()));
                painter.rect_filled(bar, 12.0, pal.accent.alpha(0.10));
            }
            widgets::highlight(painter, rect, 12.0, hover, t, pal);
            let voted = mine.as_deref() == Some(option.as_str());
            if voted {
                painter.rect_stroke(rect, 12.0, Stroke::new(1.5, pal.accent.color()), StrokeKind::Inside);
            }
            let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 30.0, rect.top() + 28.0), Vec2::splat(28.0));
            paint_icon(painter, icon_rect, mode.glyph(), size::ICON + 3.0, pal.accent.color());
            let x = rect.left() + 56.0;
            painter.text(Pos2::new(x, rect.top() + 20.0), Align2::LEFT_CENTER, mode.label(), FontId::proportional(size::LABEL), pal.text.color());
            painter.text(Pos2::new(x, rect.top() + 39.0), Align2::LEFT_CENTER, mode.hint(), FontId::proportional(size::SMALL), dim);
            let badge = key_badge(painter, Pos2::new(rect.right() - 14.0, rect.top() + 22.0), Align2::RIGHT_CENTER, NUMBER_KEYS[i], pal);
            let n = counts[i];
            let count = if n == 1 { "1 vote".to_string() } else { format!("{n} votes") };
            painter.text(Pos2::new(badge.left() - 10.0, rect.top() + 22.0), Align2::RIGHT_CENTER, count, FontId::proportional(size::SMALL), if n > 0 { pal.text.color() } else { dim });

            // Who voted for it, under its title.
            let voters: Vec<(usize, &online::Member)> =
                members.iter().enumerate().filter(|(_, m)| m.vote.as_ref().is_some_and(|(id, v)| *id == ballot.id && v == option)).collect();
            let y = rect.bottom() - 22.0;
            if voters.is_empty() {
                painter.text(Pos2::new(x, y), Align2::LEFT_CENTER, "no votes yet", FontId::proportional(size::CAPTION), pal.text_dim.alpha(0.6));
            }
            for (k, (idx, m)) in voters.iter().enumerate() {
                let r = Rect::from_center_size(Pos2::new(x + 13.0 + 22.0 * k as f32, y), Vec2::splat(26.0));
                painter.circle_filled(r.center(), 14.5, pal.card.color());
                face(painter, r, m, *idx, avatars, pal);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(i);
            }
            ui.add_space(8.0);
        }

        // The clock.
        ui.add_space(8.0);
        let left = (ends - now).max(0.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("voting ends in").size(size::SMALL).color(dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let secs = left.ceil() as u32;
                ui.label(egui::RichText::new(format!("{}:{:02}", secs / 60, secs % 60)).size(size::HEADING).color(pal.text.color()));
            });
        });
        let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
        ui.painter().rect_filled(bar, 2.0, pal.text.alpha(0.08));
        let frac = (left / casual::VOTE).clamp(0.0, 1.0) as f32;
        ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, bar.height())), 2.0, pal.accent.color());
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Change your vote any time. Ties are settled at random.").size(size::CAPTION).color(dim));
    });
    clicked
}
