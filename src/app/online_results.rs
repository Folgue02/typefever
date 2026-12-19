//! Multiplayer results: the custom match scoreboard (and, from the casual
//! lobby, the round standings), with a details dialog for any player.
//!
//! Each round's finishes are logged here as they arrive, so the details
//! dialog can show a player's numbers for any round of the match or set.

use super::*;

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
    /// The custom match results page is showing (rather than solo results).
    pub(super) fn custom_results_shown(&self) -> bool {
        self.online.in_lobby() && self.custom_match.is_some() && self.net.as_ref().is_some_and(|n| n.round.is_some())
    }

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
    pub(super) fn update_round_log(&mut self, now: f64) {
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

    /// The rounds a custom match's results can switch between: every round
    /// scored, plus the one being played if it isn't scored yet.
    fn match_rounds(&self, m: &custom::Match) -> usize {
        let live = self.net.as_ref().and_then(|n| n.round.as_ref()).map_or(0, |r| r.round as usize);
        m.results.len().max(live)
    }

    /// A player's speed in `view` (0 = average of the scored rounds).
    fn match_wpm(&self, m: &custom::Match, view: usize, id: u64, now: f64) -> Option<f32> {
        if view == 0 {
            let v: Vec<f32> = m.results.iter().filter_map(|r| r.wpm.iter().find(|(p, _)| *p == id).map(|(_, w)| *w)).collect();
            return (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32);
        }
        match m.results.get(view - 1) {
            Some(r) => r.wpm.iter().find(|(p, _)| *p == id).map(|(_, w)| *w),
            // The round still being played: live numbers.
            None => self.standings(now).into_iter().find(|s| s.id == id).map(|s| s.done.map_or(s.wpm, |f| f.wpm)),
        }
    }

    /// Custom match results: the outcome is the title, then the score with
    /// a round switch (q / e), then every player by team.
    pub(super) fn custom_results(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        let dim = pal.text_dim.color();
        let Some(m) = self.custom_match.clone() else { return };
        self.update_round_log(now);
        let rounds = self.match_rounds(&m);
        let view = self.results_view.view.min(rounds);
        let me = self.online.me();
        let leader = self.online.is_host();
        let over = m.is_over();
        let score = m.score();
        let round_no = self.net.as_ref().and_then(|n| n.round.as_ref()).map_or(1, |r| r.round);
        let status = self.match_status(&m, round_no, now);
        let mode = GameMode::from_id(&m.mode).unwrap_or(GameMode::Classic);

        // ---- title
        let [a, b] = score;
        let title = if over {
            match m.winner() {
                Some(t) => format!("{} wins {}–{}", custom::TEAMS[t as usize], a.max(b), a.min(b)),
                None => format!("Draw {a}–{b}"),
            }
        } else if m.results.is_empty() {
            format!("Round {round_no} of {}", m.rounds)
        } else if a == b {
            format!("Tied {a}–{b} · round {round_no} of {}", m.rounds)
        } else {
            let t = if a > b { 0 } else { 1 };
            format!("{} leads {}–{} · round {round_no} of {}", custom::TEAMS[t], a.max(b), a.min(b), m.rounds)
        };
        let sub = format!("{} · {} · {status}", mode.label(), custom::length_label(m.rounds, m.play_all));
        let (level, gained) = self.results_level();
        let crumbs = [(icon::HOUSE, "Home"), (Group::Squad.glyph(), "Squad race"), (icon::SWORD, "Custom match"), (icon::TROPHY, title.as_str())];
        let mut act: Option<Nav> = None;
        let mut pick: Option<(u64, bool)> = None;
        let mut go_home = false;
        let mut pip_click: Option<usize> = None;
        match page_header(ui, &pal, &crumbs, &sub, |ui| {
            let xp = if gained > 0.0 { format!("Level {level}  +{gained:.0} XP") } else { format!("Level {level}") };
            header_chip(ui, &pal, icon::STAR, &xp, "");
        }) {
            Some(0) => go_home = true,
            Some(1) => act = Some(Nav::Back),
            Some(2) => act = Some(Nav::Shortcut(egui::Key::S, egui::Modifiers::NONE)),
            _ => {}
        }

        // ---- action bar
        let mut bar = Bar { back: Some((icon::CARET_LEFT, "Squad race", "esc")), ..Default::default() };
        let mut secondary_keys: Vec<Nav> = Vec::new();
        let key = |k: egui::Key| Nav::Shortcut(k, egui::Modifiers::NONE);
        if over {
            if leader {
                bar.secondary.push((icon::ARROW_COUNTER_CLOCKWISE, "Rematch", "r"));
                secondary_keys.push(key(egui::Key::R));
            }
            bar.primary = Some((icon::SWORD, "Match setup", "s"));
        } else if leader {
            bar.secondary.push((icon::STOP_CIRCLE, "End match", "ctrl e"));
            secondary_keys.push(Nav::Shortcut(egui::Key::E, egui::Modifiers::CTRL));
            bar.primary = Some((icon::FLAG_CHECKERED, "Next round", "n"));
        } else {
            bar.status = status.clone();
        }
        if self.results_replay.is_some() {
            bar.secondary.push((icon::PLAY, "Your replay", "w"));
            secondary_keys.push(key(egui::Key::W));
        }
        bar.hints = vec![("q e", "round"), ("h j k l", "player"), ("enter", "details"), ("x", "leave squad")];

        let hit = page_with_bar(ui, &pal, &bar, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let narrow = ui.available_width() < size::NARROW;
                // ---- score and round switch
                widgets::card(&pal).inner_margin(Margin::same(18)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
                    let painter = ui.painter();
                    let c = rect.center();
                    let winner = m.winner().filter(|_| over);
                    let num_color = |t: u8| if winner == Some(t) { team_color(&pal, t) } else { pal.text.color() };
                    painter.text(c, Align2::CENTER_CENTER, "–", FontId::proportional(size::DISPLAY), dim);
                    let ra = painter.text(c - Vec2::new(30.0, 0.0), Align2::RIGHT_CENTER, a.to_string(), FontId::proportional(size::DISPLAY + 14.0), num_color(0));
                    let rb = painter.text(c + Vec2::new(30.0, 0.0), Align2::LEFT_CENTER, b.to_string(), FontId::proportional(size::DISPLAY + 14.0), num_color(1));
                    let sq_a = Rect::from_center_size(Pos2::new(ra.left() - 18.0, c.y), Vec2::splat(11.0));
                    painter.rect_filled(sq_a, 3.0, team_color(&pal, 0));
                    painter.text(Pos2::new(sq_a.left() - 10.0, c.y), Align2::RIGHT_CENTER, custom::TEAMS[0], FontId::proportional(size::LABEL), pal.text.color());
                    let sq_b = Rect::from_center_size(Pos2::new(rb.right() + 18.0, c.y), Vec2::splat(11.0));
                    painter.rect_filled(sq_b, 3.0, team_color(&pal, 1));
                    let nb = painter.text(Pos2::new(sq_b.right() + 10.0, c.y), Align2::LEFT_CENTER, custom::TEAMS[1], FontId::proportional(size::LABEL), pal.text.color());
                    if let Some(t) = winner {
                        let x = if t == 0 { sq_a.left() - 10.0 - painter.layout_no_wrap(custom::TEAMS[0].into(), FontId::proportional(size::LABEL), dim).size().x - 16.0 } else { nb.right() + 16.0 };
                        painter.text(Pos2::new(x, c.y), Align2::CENTER_CENTER, icon::TROPHY, FontId::proportional(size::ICON), team_color(&pal, t));
                    }
                    ui.add_space(8.0);
                    // Round switch.
                    let totals = |v: usize| -> (f32, f32) {
                        match v {
                            0 if !m.results.is_empty() => {
                                let t = m.totals();
                                (t[0] / m.results.len() as f32, t[1] / m.results.len() as f32)
                            }
                            0 => (0.0, 0.0),
                            v => m.results.get(v - 1).map_or((0.0, 0.0), |r| (r.avg[0], r.avg[1])),
                        }
                    };
                    let mut pips: Vec<(String, String, Option<Color32>, bool)> = Vec::new();
                    let (ta, tb) = totals(0);
                    pips.push(("All rounds".into(), if m.results.is_empty() { String::new() } else { format!("{ta:.1} vs {tb:.1}") }, None, true));
                    for v in 1..=rounds {
                        let (x, y) = totals(v);
                        let scored = m.results.get(v - 1);
                        let color = scored.and_then(|r| r.winner).map(|t| team_color(&pal, t));
                        let nums = if scored.is_some() { format!("{x:.0} vs {y:.0}") } else { "live".into() };
                        pips.push((format!("R{v}"), nums, color, true));
                    }
                    if over && (m.rounds as usize) > rounds {
                        let left = m.rounds as usize - rounds;
                        let label = if left == 1 { format!("R{}", rounds + 1) } else { format!("R{}–{}", rounds + 1, m.rounds) };
                        pips.push((label, "not needed".into(), None, false));
                    }
                    let font = FontId::proportional(size::SMALL);
                    let small = FontId::proportional(size::CAPTION - 1.0);
                    let show_nums = !narrow;
                    let widths: Vec<f32> = pips
                        .iter()
                        .map(|(l, n, c, _)| {
                            let lw = ui.painter().layout_no_wrap(l.clone(), font.clone(), dim).size().x;
                            let nw = if show_nums && !n.is_empty() { ui.painter().layout_no_wrap(n.clone(), small.clone(), dim).size().x + 8.0 } else { 0.0 };
                            lw + nw + 24.0 + if c.is_some() { 14.0 } else { 0.0 }
                        })
                        .collect();
                    let cap_w = widgets::keycaps_width(ui.painter(), "q", &pal);
                    let total: f32 = widths.iter().sum::<f32>() + 2.0 * (cap_w + 10.0);
                    egui::ScrollArea::horizontal().id_salt("round_pips").show(ui, |ui| {
                        let (row, _) = ui.allocate_exact_size(Vec2::new(total.max(ui.available_width()), 36.0), Sense::hover());
                        let mut x = row.center().x - total / 2.0;
                        x = x.max(row.left());
                        key_badge(ui.painter(), Pos2::new(x, row.center().y), Align2::LEFT_CENTER, "q", &pal);
                        x += cap_w + 10.0;
                        for (i, ((label, nums, color, live), w)) in pips.iter().zip(&widths).enumerate() {
                            let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(*w, row.height()));
                            let on = i == view;
                            let resp = ui.interact(r, egui::Id::unique(("round_pip", i)), if *live { Sense::click() } else { Sense::hover() });
                            let painter = ui.painter();
                            if on {
                                painter.rect_filled(r, 9.0, pal.text.alpha(0.08));
                                painter.rect_filled(Rect::from_min_max(Pos2::new(r.left() + 8.0, r.bottom() - 2.0), Pos2::new(r.right() - 8.0, r.bottom())), 1.0, pal.accent.color());
                            } else if !live {
                                painter.extend(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0, pal.text_dim.alpha(0.3)), 4.0, 3.0));
                            } else if resp.hovered() {
                                painter.rect_filled(r, 9.0, pal.text.alpha(0.04));
                            }
                            let mut tx = r.left() + 12.0;
                            if let Some(c) = color {
                                painter.rect_filled(Rect::from_center_size(Pos2::new(tx + 4.0, r.center().y), Vec2::splat(8.0)), 2.0, *c);
                                tx += 14.0;
                            }
                            let tc = if !live { pal.text_dim.alpha(0.5) } else if on { pal.text.color() } else { dim };
                            let lr = painter.text(Pos2::new(tx, r.center().y), Align2::LEFT_CENTER, label, font.clone(), tc);
                            if show_nums && !nums.is_empty() {
                                painter.text(Pos2::new(lr.right() + 8.0, r.center().y + 1.0), Align2::LEFT_CENTER, nums, small.clone(), pal.text_dim.alpha(if *live { 1.0 } else { 0.5 }));
                            }
                            if resp.clicked() {
                                pip_click = Some(i);
                            }
                            x += w;
                        }
                        key_badge(ui.painter(), Pos2::new(x + 10.0, row.center().y), Align2::LEFT_CENTER, "e", &pal);
                    });
                });
                ui.add_space(14.0);

                // ---- players by team
                let view_label = if view == 0 { "All rounds".to_string() } else { format!("Round {view}") };
                let selected = self.results_view.player;
                widgets::card(&pal).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        widgets::section_label(ui, &pal, icon::FLAG_CHECKERED, &view_label);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(6.0);
                            let note = match view {
                                0 if m.results.len() == 1 => "1 round so far".to_string(),
                                0 => format!("average of {} rounds per player", m.results.len()),
                                v if v > m.results.len() => "live · still being played".into(),
                                _ => String::new(),
                            };
                            ui.label(egui::RichText::new(note).size(size::CAPTION).color(dim));
                        });
                    });
                    let max = m.teams.iter().filter_map(|(id, _)| self.match_wpm(&m, view, *id, now)).fold(1.0f32, f32::max);
                    let team_col = |ui: &mut egui::Ui, t: u8, pick: &mut Option<(u64, bool)>| {
                        let color = team_color(&pal, t);
                        let ids: Vec<u64> = m.teams.iter().filter(|(_, tt)| *tt == t).map(|(id, _)| *id).collect();
                        let avg = match view {
                            0 if !m.results.is_empty() => Some(m.totals()[t as usize] / m.results.len() as f32),
                            v => m.results.get(v.wrapping_sub(1)).map(|r| r.avg[t as usize]),
                        };
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            let (sq, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                            ui.painter().rect_filled(sq, 3.0, color);
                            ui.label(egui::RichText::new(custom::TEAMS[t as usize]).size(size::LABEL).color(pal.text.color()));
                            let won = score[t as usize];
                            ui.label(egui::RichText::new(if won == 1 { "1 round won".into() } else { format!("{won} rounds won") }).size(size::CAPTION).color(dim));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(6.0);
                                if let Some(a) = avg {
                                    ui.label(egui::RichText::new("avg").size(size::CAPTION).color(dim));
                                    let lead = m.winner().filter(|_| over) == Some(t);
                                    ui.label(egui::RichText::new(format!("{a:.1}")).size(size::HEADING).color(if lead { color } else { pal.text.color() }));
                                }
                            });
                        });
                        let mut rows: Vec<(Who, Option<f32>)> = ids.iter().map(|id| (self.who(*id, now), self.match_wpm(&m, view, *id, now))).collect();
                        rows.sort_by(|x, y| y.1.unwrap_or(-1.0).total_cmp(&x.1.unwrap_or(-1.0)));
                        for (w, wpm) in rows {
                            let sel = selected == Some(w.id);
                            let row = PlayerRow {
                                id: w.id,
                                name: &w.name,
                                avatar: self.avatars.get(&w.id).map(|t| t.id()),
                                level: w.level,
                                tags: if w.id == me { vec![("you".into(), false)] } else { Vec::new() },
                                value: Some((wpm.map_or_else(|| "–".into(), |v| format!("{v:.0}")), "wpm")),
                                bar: Some((wpm.unwrap_or(0.0) / max, color)),
                                selected: sel,
                                you: w.id == me,
                                gone: w.gone,
                                actions: vec![("", "details", "enter")],
                                ..Default::default()
                            };
                            let hit = player_row(ui, &pal, &row);
                            if hit.action.is_some() {
                                *pick = Some((w.id, true));
                            } else if hit.row.clicked() {
                                *pick = Some((w.id, sel));
                            }
                        }
                    };
                    if narrow {
                        team_col(ui, 0, &mut pick);
                        ui.add_space(10.0);
                        team_col(ui, 1, &mut pick);
                    } else {
                        ui.columns(2, |cols| {
                            team_col(&mut cols[0], 0, &mut pick);
                            team_col(&mut cols[1], 1, &mut pick);
                        });
                    }
                });
            });
        });
        match hit {
            Some(BarHit::Back) => act = Some(Nav::Back),
            Some(BarHit::Secondary(i)) => act = secondary_keys.get(i).copied(),
            Some(BarHit::Primary) => act = Some(key(if over { egui::Key::S } else { egui::Key::N })),
            None => {}
        }
        if let Some((id, open)) = pick {
            self.results_view.player = Some(id);
            if open {
                self.results_view.details = Some(id);
                self.ui_sound(UiSound::Select, 1.0);
            } else {
                self.ui_sound(UiSound::Move, 1.0);
            }
        }
        if self.results_view.details.is_some() {
            self.player_details(ui.ctx(), now);
        }
        if go_home {
            self.go_home(now);
        } else if let Some(i) = pip_click {
            self.results_view.view = i;
            self.ui_sound(UiSound::Move, 1.0);
        } else if let Some(n) = act {
            self.online_results_nav(n, now);
        }
    }

    /// Your level after this race and the XP it earned. Uses your history
    /// when the race earned nothing (or wasn't yours), so it always matches
    /// the profile corner.
    pub(super) fn results_level(&self) -> (u32, f64) {
        let (before, after) = self.results_xp;
        let after = if after > 0.0 { after } else { self.history.xp() };
        (crate::history::level_of(after).0, (after - before).max(0.0).min(after))
    }

    /// Ids in the order the results list shows them, per team.
    fn result_columns(&self, now: f64) -> Vec<Vec<u64>> {
        let Some(m) = &self.custom_match else { return Vec::new() };
        let view = self.results_view.view.min(self.match_rounds(m));
        (0..2u8)
            .map(|t| {
                let mut ids: Vec<(u64, f32)> = m.teams.iter().filter(|(_, tt)| *tt == t).map(|(id, _)| (*id, self.match_wpm(m, view, *id, now).unwrap_or(-1.0))).collect();
                ids.sort_by(|x, y| y.1.total_cmp(&x.1));
                ids.into_iter().map(|(id, _)| id).collect()
            })
            .collect()
    }

    /// Keys on the multiplayer results pages.
    pub(super) fn online_results_nav(&mut self, n: Nav, now: f64) {
        if self.results_view.details.is_some() {
            self.details_nav(n, now);
            return;
        }
        let Some(m) = self.custom_match.clone() else { return };
        let over = m.is_over();
        let cols = self.result_columns(now);
        let me = self.online.me();
        let sel = self.results_view.player.unwrap_or(me);
        let (col, pos) = cols.iter().enumerate().find_map(|(c, ids)| ids.iter().position(|id| *id == sel).map(|p| (c, p))).unwrap_or((0, 0));
        let moved = |this: &mut Self, id: Option<u64>| {
            if let Some(id) = id {
                this.results_view.player = Some(id);
                this.ui_sound(UiSound::Move, 1.0);
            }
        };
        match n {
            Nav::Up | Nav::Down => {
                let ids = &cols[col];
                if !ids.is_empty() {
                    let p = if n == Nav::Down { (pos + 1) % ids.len() } else { (pos + ids.len() - 1) % ids.len() };
                    moved(self, Some(ids[p]));
                }
            }
            Nav::Left | Nav::Right => {
                let to = if n == Nav::Left { 0 } else { 1 };
                let id = cols.get(to).and_then(|ids| ids.get(pos.min(ids.len().saturating_sub(1)))).copied();
                moved(self, id);
            }
            Nav::Activate => {
                self.results_view.player = Some(sel);
                self.results_view.details = Some(sel);
                self.ui_sound(UiSound::Select, 1.0);
            }
            Nav::Back => self.open_squad_race(now),
            Nav::Shortcut(key, mods) => match key {
                egui::Key::Q | egui::Key::E if !mods.ctrl => {
                    let last = self.match_rounds(&m);
                    let v = self.results_view.view.min(last);
                    let v = if key == egui::Key::E { (v + 1).min(last) } else { v.saturating_sub(1) };
                    if v != self.results_view.view {
                        self.results_view.view = v;
                        self.ui_sound(UiSound::Move, 1.0);
                    }
                }
                egui::Key::E if mods.ctrl => self.end_match(now),
                egui::Key::N if !over => self.results_action(0, now),
                egui::Key::S if over => self.results_action(0, now),
                egui::Key::R if over => self.results_action(1, now),
                egui::Key::S | egui::Key::R => {
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("The match is still on. Setup and rematch open once it's over.", now);
                }
                egui::Key::W => self.results_action(2, now),
                egui::Key::X => self.leave_custom_match(now),
                _ => {}
            },
            _ => {}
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
    fn details_rounds(&self, id: u64) -> (u32, Vec<(u8, Option<Finish>)>) {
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
    pub(super) fn player_details(&mut self, ctx: &egui::Context, now: f64) {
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
