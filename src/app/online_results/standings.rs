//! Online results outside custom matches: casual rounds and squad races.
//! Your place is the title; everyone is ranked, with live rows for anyone
//! still typing. In casual lobbies q / e switch between this set and each
//! round of it.

use super::*;
use crate::widgets::GlassFrame;

/// One ranked row.
struct Ranked {
    id: u64,
    /// 1-based, once they finished.
    place: Option<usize>,
    finish: Option<Finish>,
    /// Still typing: (progress 0..1, wpm).
    live: Option<(f32, f32)>,
    gone: bool,
}

impl TypeFever {
    /// Casual or squad results (online, not a custom match).
    pub(in crate::app) fn standings_shown(&self) -> bool {
        self.net.is_some() && self.online.in_lobby() && !self.custom_results_shown()
    }

    /// The round of the casual set being played (0 outside casual sets).
    fn set_round(&self) -> usize {
        self.net.as_ref().and_then(|n| n.set.as_ref()).map_or(0, |s| s.round as usize)
    }

    /// Everyone ranked for `view`: 0 = this set (average per player), the
    /// current round live, earlier rounds from the round log.
    fn ranked(&self, view: usize, now: f64) -> Vec<Ranked> {
        let current = self.set_round();
        let set_id = self.net.as_ref().and_then(|n| n.set.as_ref()).map(|s| s.id);
        if current == 0 || view == current {
            let len = self.race_text.chars().count().max(1) as f32;
            let mut place = 0;
            return self
                .standings(now)
                .into_iter()
                .map(|s| {
                    let p = s.done.map(|_| {
                        place += 1;
                        place
                    });
                    let live = (s.done.is_none() && !s.gone).then_some((s.typed as f32 / len, s.wpm));
                    Ranked { id: s.id, place: p, finish: s.done, live, gone: s.gone }
                })
                .collect();
        }
        let Some(set_id) = set_id else { return Vec::new() };
        let rounds: Vec<u8> = if view == 0 { (1..=current as u8).collect() } else { vec![view as u8] };
        // Average each player's logged finishes over the rounds in view.
        let mut per: Vec<(u64, Vec<Finish>)> = Vec::new();
        for r in rounds {
            if let Some(l) = self.round_log.iter().find(|l| l.key == (set_id, r)) {
                for (id, f) in &l.finishes {
                    match per.iter_mut().find(|(p, _)| p == id) {
                        Some((_, v)) => v.push(*f),
                        None => per.push((*id, vec![*f])),
                    }
                }
            }
        }
        let mut rows: Vec<Ranked> = per
            .into_iter()
            .map(|(id, v)| {
                let n = v.len() as f32;
                let avg = |f: &dyn Fn(&Finish) -> f32| v.iter().map(f).sum::<f32>() / n;
                let finish = Finish {
                    wpm: avg(&|f| f.wpm),
                    accuracy: avg(&|f| f.accuracy),
                    seconds: avg(&|f| f.seconds),
                    errors: avg(&|f| f.errors as f32).round() as u32,
                    raw: avg(&|f| f.raw),
                    consistency: avg(&|f| f.consistency),
                };
                let gone = !self.online.members().iter().any(|m| m.id == id) && id != self.online.me();
                Ranked { id, place: None, finish: Some(finish), live: None, gone }
            })
            .collect();
        rows.sort_by(|a, b| b.finish.map_or(0.0, |f| f.wpm).total_cmp(&a.finish.map_or(0.0, |f| f.wpm)));
        for (i, r) in rows.iter_mut().enumerate() {
            r.place = Some(i + 1);
        }
        rows
    }

    /// When the next round or vote starts, as a header line.
    fn next_line(&self, now: f64) -> Option<String> {
        let at = self.casual.next?;
        let secs = (at - now).max(0.0).ceil() as u32;
        let (set, _) = self.casual.set.as_ref()?;
        Some(if set.is_last() { format!("next vote in {}:{:02}", secs / 60, secs % 60) } else { format!("round {} starts in {}:{:02}", set.round + 1, secs / 60, secs % 60) })
    }

    pub(in crate::app) fn standings_results(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        let dim = pal.text_dim.color();
        let Screen::Results(result) = &self.screen else { return };
        let result = result.clone();
        self.update_round_log(now);
        let casual = self.is_casual() && self.set_round() > 0;
        let current = self.set_round();
        let view = if casual { self.results_view.view.min(current) } else { 0 };
        let me = self.online.me();
        let host = self.online.is_host();
        let rows = self.ranked(view, now);
        let live_rows = self.ranked(if casual { current } else { 0 }, now);
        let mode = self.mode;

        // ---- header: your place is the title
        let racers = live_rows.len();
        let my_place = live_rows.iter().find(|r| r.id == me).and_then(|r| r.place);
        let title = match my_place {
            Some(p) => format!("{} of {racers}", ordinal(p)),
            None => "Results".to_string(),
        };
        let (level, gained) = self.results_level();
        let mut sub = format!("{} · {:.0} wpm", mode.label(), result.wpm);
        if gained > 0.0 {
            sub += &format!(" · +{gained:.0} XP · level {level}");
        }
        let crumbs_casual = [(icon::HOUSE, "Home"), (Group::Casual.glyph(), "Casual lobby"), (icon::TROPHY, title.as_str())];
        let crumbs_squad = [(icon::HOUSE, "Home"), (icon::USERS_THREE, "Squad"), (icon::TROPHY, title.as_str())];
        let next = self.next_line(now);
        let steps: Vec<String> = std::iter::once("Vote".to_string()).chain((1..=casual::ROUNDS).map(|r| if r == 1 { "Round 1".into() } else { r.to_string() })).collect();
        let mut crumb = None;
        if casual {
            crumb = page_header(ui, &pal, &crumbs_casual, &sub, |ui| {
                if let Some(n) = &next {
                    ui.label(egui::RichText::new(n).size(size::SMALL).color(pal.text.color()));
                    ui.add_space(10.0);
                }
                phase_stepper(ui, &pal, &steps, current);
            });
        } else {
            crumb = crumb.or(page_header(ui, &pal, &crumbs_squad, &sub, |_| {}));
        }

        // ---- action bar
        let still = live_rows.iter().filter(|r| r.live.is_some()).count();
        let mut bar = Bar::default();
        let mut keys: Vec<Nav> = Vec::new();
        let key = |k: egui::Key| Nav::Shortcut(k, egui::Modifiers::NONE);
        let next_label;
        if casual {
            bar.back = Some((icon::SIGN_OUT, "Leave lobby", "x"));
            bar.hints = vec![("q e", "round"), ("j k", "player"), ("enter", "details")];
            bar.status = match &self.casual.set {
                Some((set, _)) if set.is_last() => "The next vote opens by itself".into(),
                Some((set, _)) => format!("Round {} starts by itself", set.round + 1),
                None => String::new(),
            };
            if still > 0 && self.casual.next.is_none() {
                bar.status = format!("{still} still typing");
            }
            bar.primary = Some((icon::HANDSHAKE, "Lobby & chat", "esc"));
        } else {
            bar.back = Some((icon::CARET_LEFT, "Home", "esc"));
            bar.secondary.push((icon::USERS_THREE, "Squad", "f"));
            keys.push(key(egui::Key::F));
            bar.hints = vec![("j k", "player"), ("enter", "details")];
            if host {
                next_label = match self.still_racing(now) {
                    Some((n, left)) => format!("Next race · {n} typing · {:.0} s", left.ceil()),
                    None => "Next race".to_string(),
                };
                bar.primary = Some((icon::FLAG_CHECKERED, next_label.as_str(), "r"));
            } else {
                bar.status = format!("Waiting for {} to start the next race", self.leader_name());
            }
        }
        if self.results_replay.is_some() {
            bar.secondary.push((icon::PLAY, "Your replay", "w"));
            keys.push(key(egui::Key::W));
        }

        let mut pick: Option<(u64, bool)> = None;
        let mut pip_click = None;
        let selected = self.results_view.player;
        let hit = page_with_bar(ui, &pal, &bar, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let narrow = ui.available_width() < size::NARROW;
                // ---- view switch (casual): This set · R1 · R2 · R3
                if casual {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(widgets::keycaps_width(ui.painter(), "q", &pal), 30.0), Sense::hover());
                        let switch_start = r.left();
                        key_badge(ui.painter(), r.left_center(), Align2::LEFT_CENTER, "q", &pal);
                        let mut labels: Vec<(String, String, bool)> = vec![("This set".into(), format!("{current} round{}", if current == 1 { "" } else { "s" }), true)];
                        for v in 1..=casual::ROUNDS as usize {
                            let played = v <= current;
                            let you = if played { self.ranked(v, now).iter().find(|r| r.id == me).and_then(|r| r.place).map(|p| format!("you {}", ordinal(p))) } else { None };
                            let extra = match (played, &next) {
                                (true, _) => you.unwrap_or_default(),
                                (false, Some(_)) if v == current + 1 => "next".into(),
                                _ => String::new(),
                            };
                            labels.push((format!("R{v}"), extra, played));
                        }
                        for (i, (label, extra, on)) in labels.iter().enumerate() {
                            let text = if narrow || extra.is_empty() { label.clone() } else { format!("{label}  {extra}") };
                            let g = ui.painter().layout_no_wrap(text, FontId::proportional(size::SMALL), dim);
                            let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(22.0, 14.0), if *on { Sense::click() } else { Sense::hover() });
                            let sel = i == view;
                            if sel {
                                ui.painter().rect_filled(r, 9.0, pal.text.alpha(0.08));
                                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(r.left() + 8.0, r.bottom() - 2.0), Pos2::new(r.right() - 8.0, r.bottom())), 1.0, pal.accent.color());
                            } else if resp.hovered() && *on {
                                ui.painter().rect_filled(r, 9.0, pal.text.alpha(0.04));
                            }
                            let color = if !on { pal.text_dim.alpha(0.45) } else if sel { pal.text.color() } else { dim };
                            ui.painter().galley_with_override_text_color(r.center() - g.size() / 2.0, g, color);
                            if resp.clicked() && *on {
                                pip_click = Some(i);
                            }
                        }
                        let (r, _) = ui.allocate_exact_size(Vec2::new(widgets::keycaps_width(ui.painter(), "e", &pal), 30.0), Sense::hover());
                        widgets::text_guard(ui, Rect::from_min_max(Pos2::new(switch_start, r.top()), r.max));
                        key_badge(ui.painter(), r.left_center(), Align2::LEFT_CENTER, "e", &pal);
                        if !narrow && still > 0 && view == current {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new("live until everyone finishes").size(size::CAPTION).color(dim));
                            });
                        }
                    });
                    ui.add_space(10.0);
                }
                // ---- standings
                widgets::card(&pal).inner_margin(Margin::same(10)).show_glass(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if !narrow {
                        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
                        let p = ui.painter();
                        p.text(Pos2::new(head.left() + 10.0, head.center().y), Align2::LEFT_CENTER, "place", FontId::proportional(size::CAPTION), dim);
                        let mut x = head.right() - 12.0;
                        for h in ["time", "accuracy"] {
                            p.text(Pos2::new(x, head.center().y), Align2::RIGHT_CENTER, h, FontId::proportional(size::CAPTION), dim);
                            x -= 76.0;
                        }
                        p.text(Pos2::new(x, head.center().y), Align2::RIGHT_CENTER, "wpm", FontId::proportional(size::CAPTION), dim);
                    }
                    if rows.is_empty() {
                        ui.label(egui::RichText::new("No results logged for this round.").size(size::SMALL).color(dim));
                    }
                    for r in &rows {
                        let who = self.who(r.id, now);
                        let sel = selected == Some(r.id);
                        let mut row = PlayerRow {
                            id: r.id,
                            name: &who.name,
                            avatar: self.avatars.get(&r.id).map(|t| t.id()),
                            level: who.level,
                            lead: Some(r.place.map_or_else(|| "–".to_string(), ordinal)),
                            tags: if r.id == me { vec![("you".into(), false)] } else { Vec::new() },
                            selected: sel,
                            you: r.id == me,
                            gone: r.gone && r.finish.is_none(),
                            actions: vec![("", "details", "enter")],
                            ..Default::default()
                        };
                        match (r.finish, r.live) {
                            (Some(f), _) => {
                                row.value = Some((format!("{:.0}", f.wpm), "wpm"));
                                if !narrow {
                                    row.cols = vec![format!("{:.1}%", f.accuracy * 100.0), format_time(f.seconds as f64)];
                                }
                            }
                            (None, Some((p, w))) => {
                                row.status = Some(format!("still typing · {w:.0} wpm"));
                                row.bar = None;
                                row.value = Some((format!("{:.0}%", (p * 100.0).min(99.0)), "done"));
                            }
                            (None, None) => row.status = Some(if r.gone { "left".into() } else { "didn't finish".into() }),
                        }
                        let hit = player_row(ui, &pal, &row);
                        if hit.action.is_some() {
                            pick = Some((r.id, true));
                        } else if hit.row.clicked() {
                            pick = Some((r.id, sel));
                        }
                    }
                });
            });
        });
        match hit {
            Some(BarHit::Back) => self.online_results_nav(if casual { key(egui::Key::X) } else { Nav::Back }, now),
            Some(BarHit::Primary) => self.online_results_nav(if casual { Nav::Back } else { key(egui::Key::R) }, now),
            Some(BarHit::Secondary(i)) => {
                if let Some(n) = keys.get(i).copied() {
                    self.online_results_nav(n, now);
                }
            }
            None => {}
        }
        if let Some(i) = pip_click {
            self.results_view.view = i;
            self.ui_sound(UiSound::Move, 1.0);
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
        match crumb {
            Some(0) => self.go_home(now),
            Some(1) if casual => self.results_action(0, now),
            Some(1) => self.open_squad(now),
            _ => {}
        }
    }

    pub(super) fn standings_nav(&mut self, n: Nav, now: f64) {
        let casual = self.is_casual() && self.set_round() > 0;
        let current = self.set_round();
        let view = if casual { self.results_view.view.min(current) } else { 0 };
        let ids: Vec<u64> = self.ranked(view, now).iter().map(|r| r.id).collect();
        let me = self.online.me();
        let sel = self.results_view.player.filter(|id| ids.contains(id)).unwrap_or(me);
        let pos = ids.iter().position(|id| *id == sel).unwrap_or(0);
        match n {
            Nav::Up | Nav::Down if !ids.is_empty() => {
                let p = if n == Nav::Down { (pos + 1) % ids.len() } else { (pos + ids.len() - 1) % ids.len() };
                self.results_view.player = Some(ids[p]);
                self.ui_sound(UiSound::Move, 1.0);
            }
            Nav::Activate if !ids.is_empty() => {
                self.results_view.player = Some(sel);
                self.results_view.details = Some(sel);
                self.ui_sound(UiSound::Select, 1.0);
            }
            // Casual: back to the lobby (the round starts by itself anyway).
            Nav::Back if casual => self.results_action(0, now),
            Nav::Back => self.go_home(now),
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
                egui::Key::Q | egui::Key::E if casual => {
                    let v = if key == egui::Key::E { (view + 1).min(current) } else { view.saturating_sub(1) };
                    if v != self.results_view.view {
                        self.results_view.view = v;
                        self.ui_sound(UiSound::Move, 1.0);
                    }
                }
                egui::Key::X if casual => self.results_action(1, now),
                egui::Key::R if !casual => self.results_action(1, now),
                egui::Key::F if !casual => self.results_action(0, now),
                egui::Key::W => self.results_action(2, now),
                _ => {}
            },
            _ => {}
        }
    }
}
