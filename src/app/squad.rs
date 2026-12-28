//! The squad dialog, invites and the public lobby screen.

use super::*;
use crate::widgets::GlassFrame;

impl TypeFever {
    /// The lobby screen outside a lobby: connecting, or nothing to show yet.
    /// (A friends lobby shows the squad page; a public one the casual lobby.)
    pub(super) fn lobby_nav(&mut self, n: Nav, now: f64) {
        match n {
            Nav::Back if self.online.busy() => {
                self.online.cancel();
                self.ui_sound(UiSound::Back, 1.0);
                self.toast("Stopped looking for a lobby.", now);
                self.go_home(now);
            }
            Nav::Back => self.go_home(now),
            Nav::Activate if !self.online.busy() => self.open_squad(now),
            Nav::Shortcut(egui::Key::P, m) if !m.ctrl && !m.alt && !self.online.busy() => {
                self.open_squad(now);
                self.code_entry = Some(String::new());
            }
            _ => {}
        }
    }

    /// Show the invite list: your Steam friends, sent invites through Steam
    /// chat. Works without the Steam overlay, unlike Steam's own dialog.
    pub(super) fn open_invites(&mut self, now: f64) {
        if self.online.unavailable().is_some() {
            return;
        }
        // Invites need a lobby to invite into; a squad of one has none yet.
        self.online.ensure_lobby();
        self.ui_sound(UiSound::Select, 1.0);
        self.invite_open = true;
        self.invite_sel = 0;
        self.friends = self.online.friends();
        self.friends_at = now;
    }

    pub(super) fn invite_friend(&mut self, i: usize, now: f64) {
        let Some(f) = self.friends.get(i) else { return };
        let (id, name, online) = (f.id, f.name.clone(), f.online);
        self.invite_sel = i;
        self.online.invite_friend(id);
        self.invited.insert(id);
        self.ui_sound(UiSound::Select, 1.1);
        let text = if online {
            format!("Invite sent to {name}. They accept it in Steam chat with typefever open.")
        } else {
            format!("Invite sent to {name}. They're offline; it waits in their Steam chat.")
        };
        self.toast(&text, now);
    }

    pub(super) fn copy_code(&mut self, now: f64) {
        if let Some(code) = self.online.code() {
            self.copy_text = Some(code);
            self.ui_sound(UiSound::Select, 1.1);
            self.toast("Lobby code copied. Friends paste it with p in their lobby screen.", now);
        }
    }

    pub(super) fn lobby_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        ui.add_space(12.0);
        let crumbs = [(icon::HOUSE, "Home"), (Group::Multiplayer.glyph(), "Multiplayer"), (icon::HANDSHAKE, "Lobby")];
        match breadcrumbs(ui, &pal, &crumbs, "home") {
            Some(0) => self.go_home(now),
            Some(1) => self.open_play(Group::Multiplayer, now),
            _ => {}
        }
        ui.add_space(20.0);

        #[derive(Clone, Copy)]
        enum Act {
            Create,
            Code,
        }
        let mut act = None;
        let dim = pal.text_dim.color();
        let in_lobby = self.online.in_lobby();

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            widgets::card(&pal).inner_margin(Margin::same(24)).show_glass(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(why) = self.online.unavailable() {
                    ui.label(egui::RichText::new(format!("{}  Online play is off", icon::WIFI_SLASH)).size(size::TITLE).strong());
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(format!("{why}.")).size(size::BODY).color(dim));
                    return;
                }
                if self.online.busy() {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(22.0).color(pal.accent.color()));
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Connecting to a lobby…").size(size::TITLE).strong());
                    });
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Quick match joins an open lobby, or opens a new one. You vote on the mode there.").size(size::BODY).color(dim));
                    return;
                }
                if !in_lobby {
                    ui.label(egui::RichText::new(format!("{}  You're not in a lobby", icon::HANDSHAKE)).size(size::TITLE).strong());
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("Make one and invite friends, or join a friend's with their lobby code.")
                            .size(size::BODY)
                            .color(dim),
                    );
                    ui.add_space(16.0);
                    ui.horizontal_wrapped(|ui| {
                        if action_button(ui, &pal, icon::PLUS, "Make a lobby", "enter", true).clicked() {
                            act = Some(Act::Create);
                        }
                        if action_button(ui, &pal, icon::KEY, "Join with code", "p", false).clicked() {
                            act = Some(Act::Code);
                        }
                    });
                }
            });
        });

        match act {
            Some(Act::Create) => self.open_squad(now),
            Some(Act::Code) => {
                self.open_squad(now);
                self.code_entry = Some(String::new());
            }
            None => {}
        }
    }

    pub(super) fn open_squad(&mut self, now: f64) {
        if let Some(why) = self.online.unavailable() {
            let why = why.to_string();
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{why}."), now);
            return;
        }
        if !self.squad_open {
            self.ui_sound(UiSound::Select, 1.0);
        }
        self.squad_open = true;
        self.squad_sel = 0;
        self.invite_open = false;
        self.code_entry = None;
        self.kick_armed = None;
    }

    pub(super) fn close_squad(&mut self) {
        self.squad_open = false;
        self.invite_open = false;
        self.code_entry = None;
        self.ui_sound(UiSound::Back, 1.0);
    }

    /// Who's in your squad: the lobby's members, or just you.
    pub(super) fn squad_members(&self) -> Vec<online::Member> {
        if self.online.in_lobby() {
            return self.online.members().to_vec();
        }
        vec![online::Member { id: self.online.me(), name: self.username.clone(), level: Some(self.history.level().0), busy: false, vote: None, last: None, recent: self.history.recent_wpm() }]
    }

    pub(super) fn squad_nav(&mut self, n: Nav, now: f64) {
        if self.code_entry.is_some() {
            return;
        }
        if self.invite_open {
            let len = self.friends.len();
            match n {
                Nav::Down if len > 0 => {
                    self.invite_sel = (self.invite_sel + 1) % len;
                    self.ui_sound(UiSound::Move, 0.97);
                }
                Nav::Up if len > 0 => {
                    self.invite_sel = (self.invite_sel + len - 1) % len;
                    self.ui_sound(UiSound::Move, 1.03);
                }
                Nav::Activate if len > 0 => self.invite_friend(self.invite_sel.min(len - 1), now),
                Nav::Back | Nav::Shortcut(egui::Key::I, _) => {
                    self.invite_open = false;
                    self.ui_sound(UiSound::Back, 1.0);
                }
                Nav::Shortcut(egui::Key::S, _) if self.online.overlay() => self.online.invite_dialog(),
                _ => {}
            }
            return;
        }
        let members = self.squad_members();
        let rows = members.len() + 1;
        self.squad_sel = self.squad_sel.min(rows - 1);
        let selected = members.get(self.squad_sel).map(|m| m.id);
        match n {
            Nav::Back => self.squad_back(now),
            Nav::Down => {
                self.squad_sel = (self.squad_sel + 1) % rows;
                self.kick_armed = None;
                self.ui_sound(UiSound::Move, 0.97);
            }
            Nav::Up => {
                self.squad_sel = (self.squad_sel + rows - 1) % rows;
                self.kick_armed = None;
                self.ui_sound(UiSound::Move, 1.03);
            }
            Nav::Activate => match selected {
                Some(id) => self.view_profile(id, now),
                None => self.open_invites(now),
            },
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
                egui::Key::R if self.in_squad() && self.online.is_host() => self.race_from_squad_page(now),
                egui::Key::I => self.open_invites(now),
                egui::Key::C => self.copy_code(now),
                egui::Key::P => {
                    self.ui_sound(UiSound::Select, 1.0);
                    self.code_entry = Some(String::new());
                }
                egui::Key::M => {
                    if let Some(id) = selected {
                        self.make_leader(id, now);
                    }
                }
                // d removes someone; x leaves, like on every other screen.
                egui::Key::D => match selected {
                    Some(id) if id != self.online.me() => self.kick(id, now),
                    _ => {}
                },
                egui::Key::X if self.online.in_lobby() => self.ask_leave_lobby(now),
                _ => {}
            },
            _ => {}
        }
    }

    /// The leader picks what the squad races.
    fn race_from_squad_page(&mut self, now: f64) {
        self.squad_open = false;
        self.open_play(Group::Squad, now);
    }

    /// Open a squad member's profile on the stats page, compared with yours.
    pub(super) fn view_profile(&mut self, id: u64, now: f64) {
        let me = self.online.me();
        if id == me {
            self.squad_open = false;
            self.ui_sound(UiSound::Select, 1.0);
            self.navigate(Screen::Stats, Vec2::X, now);
            return;
        }
        let name = self
            .squad_members()
            .into_iter()
            .find(|m| m.id == id)
            .map(|m| m.name)
            .or_else(|| self.friends.iter().find(|f| f.id == id).map(|f| f.name.clone()))
            .unwrap_or_default();
        if self.online.is_fake() {
            // Test screens: a made-up profile, nothing goes online.
            let mut rival = crate::profile::dev_rival(&Profile::from_history(&self.username, &self.history));
            rival.name = name;
            self.next_compare = Some(rival);
            self.next_compare_id = Some(id);
            self.squad_open = false;
            self.navigate(Screen::Stats, Vec2::X, now);
            return;
        }
        eprintln!("typefever: asking {id} for their profile");
        self.online.send_to(id, &Msg::ProfileRequest, true);
        self.profile_wanted = Some((id, now));
        self.ui_sound(UiSound::Select, 1.0);
        self.toast(&format!("Loading {name}'s profile…"), now);
    }

    pub(super) fn make_leader(&mut self, id: u64, now: f64) {
        if id == self.online.me() {
            return;
        }
        if !self.online.is_host() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Only the leader can do that.", now);
            return;
        }
        let name = self.squad_members().into_iter().find(|m| m.id == id).map_or_else(String::new, |m| m.name);
        self.online.make_leader(id);
        self.ui_sound(UiSound::Select, 1.0);
        self.toast(&format!("{name} leads the squad now."), now);
    }

    /// Kick needs two presses within 3 s.
    pub(super) fn kick(&mut self, id: u64, now: f64) {
        if !self.online.is_host() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Only the leader can remove people.", now);
            return;
        }
        let name = self.squad_members().into_iter().find(|m| m.id == id).map_or_else(String::new, |m| m.name);
        if self.kick_armed.is_some_and(|(who, at)| who == id && now - at < 3.0) {
            self.kick_armed = None;
            self.online.kick(id);
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{name} was removed from the squad."), now);
        } else {
            self.kick_armed = Some((id, now));
            self.ui_sound(UiSound::Move, 0.9);
            self.toast(&format!("Remove {name}? Press again to confirm."), now);
        }
    }

    /// The squad page shows instead of the current screen: opened from the
    /// squad corner (`squad_open`), or as the lobby screen of a friends lobby.
    pub(super) fn squad_page_shown(&self) -> bool {
        if matches!(self.screen, Screen::Racing) {
            return false;
        }
        self.squad_open || (matches!(self.screen, Screen::Lobby) && self.online.in_lobby() && !self.is_casual() && !self.online.busy())
    }

    /// The squad page: members with inline actions on the selected row,
    /// the code and an invite list on the side. Management only; races
    /// start from the menus.
    pub(super) fn squad_page(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        let dim = pal.text_dim.color();
        #[derive(Clone, Copy)]
        enum SquadAct {
            Select(usize),
            Profile(u64),
            Leader(u64),
            Kick(u64),
            Leave,
            Race,
            Invite,
            InviteFriend(usize),
            Copy,
            Code,
            Home,
        }
        let mut act = None;
        let members = self.squad_members();
        let me = self.online.me();
        let in_lobby = self.online.in_lobby();
        let owner = if in_lobby { self.online.host() } else { me };
        let leader = owner == me;
        let rows = members.len() + 1;
        let sel = self.squad_sel.min(rows - 1);
        let narrow = ui.available_width() < size::NARROW;

        ui.add_space(12.0);
        let n = members.len();
        let status = if n <= 1 {
            "Friends only · just you so far · invite friends or join a squad with its code".to_string()
        } else if leader {
            format!("Friends only · {n} of {} · you lead: start the races from Squad race", online::MAX_MEMBERS)
        } else {
            let name = members.iter().find(|m| m.id == owner).map_or("the leader", |m| m.name.as_str());
            format!("Friends only · {n} of {} · {name} leads: you race what they start", online::MAX_MEMBERS)
        };
        let crumbs = [(icon::HOUSE, "Home"), (icon::USERS_THREE, "Your squad")];
        if page_header(ui, &pal, &crumbs, &status, |_| {}) == Some(0) {
            act = Some(SquadAct::Home);
        }

        const INVITE: (&str, &str, &str) = (icon::PAPER_PLANE_TILT, "Invite friends", "i");
        let can_race = leader && self.in_squad();
        let mut bar = if can_race {
            Bar { primary: Some((Group::Squad.glyph(), "Squad race", "r")), secondary: vec![INVITE], ..Default::default() }
        } else {
            Bar { primary: Some(INVITE), ..Default::default() }
        };
        if in_lobby {
            bar.back = Some((icon::SIGN_OUT, "Leave squad", "x"));
        }
        bar.hints = vec![("j k", "member"), ("esc", "back")];
        let hit = page_with_bar(ui, &pal, &bar, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let members_card = |ui: &mut egui::Ui, act: &mut Option<SquadAct>| {
                    widgets::card(&pal).inner_margin(Margin::same(10)).show_glass(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            widgets::section_label(ui, &pal, icon::USERS_THREE, "Members");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(format!("{n} of {} seats", online::MAX_MEMBERS)).size(size::CAPTION).color(dim));
                            });
                        });
                        for (i, m) in members.iter().enumerate() {
                            let level = if m.id == me { self.history.level().0 } else { m.level.unwrap_or(1) };
                            let mut tags = Vec::new();
                            if m.id == me {
                                tags.push(("you".to_string(), false));
                            }
                            if m.id == owner && n > 1 {
                                tags.push((format!("{} leader", icon::CROWN), true));
                            }
                            let doing = if m.busy { format!("{} in a solo race", icon::HOURGLASS) } else { "in the menu".into() };
                            let selected = i == sel;
                            let mut actions = vec![(icon::USER, if m.id == me { "Your stats" } else { "Profile" }, "enter")];
                            if leader && m.id != me {
                                let armed = self.kick_armed.is_some_and(|(who, at)| who == m.id && now - at < 3.0);
                                actions.push((icon::CROWN, "Make leader", "m"));
                                actions.push((icon::X, if armed { "Kick? again" } else { "Kick" }, "d"));
                            }
                            let row = PlayerRow {
                                id: m.id,
                                name: &m.name,
                                avatar: self.avatars.get(&m.id).map(|t| t.id()),
                                level: Some(level),
                                tags,
                                status: Some(format!("Level {level} · {doing}")),
                                selected,
                                you: m.id == me,
                                actions,
                                height: 62.0,
                                ..Default::default()
                            };
                            let hit = player_row(ui, &pal, &row);
                            if selected {
                                ui.scroll_to_rect(hit.row.rect, None);
                            }
                            match hit.action {
                                Some(0) => *act = Some(SquadAct::Profile(m.id)),
                                Some(1) => *act = Some(SquadAct::Leader(m.id)),
                                Some(2) => *act = Some(SquadAct::Kick(m.id)),
                                _ if hit.row.clicked() => *act = Some(if selected { SquadAct::Profile(m.id) } else { SquadAct::Select(i) }),
                                _ => {}
                            }
                        }
                        // Invite slot.
                        if (n as u32) < online::MAX_MEMBERS {
                            let selected = sel == n;
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::click());
                            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                            let t = ui.ctx().animate_bool_with_time(egui::Id::unique("squad_sel_invite"), selected, 0.12);
                            widgets::highlight(ui.painter(), rect, 10.0, hover, t, &pal);
                            let slot = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.center().y - 17.0), Vec2::splat(34.0));
                            widgets::empty_slot(ui.painter(), slot, &pal);
                            let left = online::MAX_MEMBERS as usize - n;
                            ui.painter().text(Pos2::new(slot.right() + 14.0, rect.center().y - 9.0), Align2::LEFT_CENTER, "Invite friends", FontId::proportional(size::LABEL), dim);
                            ui.painter().text(Pos2::new(slot.right() + 14.0, rect.center().y + 10.0), Align2::LEFT_CENTER, format!("{left} seats left"), FontId::proportional(size::CAPTION), dim);
                            key_badge(ui.painter(), Pos2::new(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, "i", &pal);
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *act = Some(SquadAct::Invite);
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new(if leader { "To race together, open Squad race (r) and pick a mode. It starts for the whole squad." } else { "The leader picks the mode. The race starts for the whole squad." }).size(size::SMALL).color(dim));
                };
                let side = |ui: &mut egui::Ui, act: &mut Option<SquadAct>| {
                    // Squad code.
                    widgets::card(&pal).inner_margin(Margin::same(18)).show_glass(ui, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::section_label(ui, &pal, icon::KEY, "Squad code");
                        match self.online.code().filter(|_| self.online.visibility() == Visibility::Friends) {
                            Some(code) => {
                                let grouped: Vec<String> = code.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect();
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(grouped.join("-")).monospace().size(size::HEADING).color(pal.text.color()));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if action_button(ui, &pal, icon::COPY, "Copy", "c", false).clicked() {
                                            *act = Some(SquadAct::Copy);
                                        }
                                    });
                                });
                            }
                            None => {
                                ui.label(egui::RichText::new("Your squad gets a code once you invite someone.").size(size::SMALL).color(dim));
                            }
                        }
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new("Friends paste it under Join code.").size(size::SMALL).color(dim));
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(widgets::keycaps_width(ui.painter(), "p", &pal) + 140.0, widgets::CAP_H), Sense::click());
                            key_badge(ui.painter(), r.left_center(), Align2::LEFT_CENTER, "p", &pal);
                            let c = if resp.hovered() { pal.text.color() } else { dim };
                            ui.painter().text(r.left_center() + Vec2::new(28.0, 0.0), Align2::LEFT_CENTER, "join another squad", FontId::proportional(size::SMALL), c);
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *act = Some(SquadAct::Code);
                            }
                        });
                    });
                    ui.add_space(12.0);
                    // A few online friends to invite.
                    widgets::card(&pal).inner_margin(Margin::same(18)).show_glass(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            widgets::section_label(ui, &pal, icon::PAPER_PLANE_TILT, "Invite");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new("online friends").size(size::CAPTION).color(dim));
                            });
                        });
                        let online: Vec<(usize, &online::Friend)> = self.friends.iter().enumerate().filter(|(_, f)| f.online).collect();
                        if online.is_empty() {
                            ui.label(egui::RichText::new("No friends online right now. Invites still reach their Steam chat.").size(size::SMALL).color(dim));
                        }
                        for (i, f) in online.iter().take(4) {
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
                            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                            widgets::highlight(ui.painter(), rect, 10.0, hover, 0.0, &pal);
                            self.friend_line(ui.painter(), rect, f, &pal);
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *act = Some(SquadAct::InviteFriend(*i));
                            }
                        }
                        let more = self.friends.len().saturating_sub(online.len().min(4));
                        if more > 0 {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("+ {more} more ·")).size(size::CAPTION).color(dim));
                                let (r, _) = ui.allocate_exact_size(Vec2::new(widgets::keycaps_width(ui.painter(), "i", &pal), widgets::CAP_H), Sense::hover());
                                key_badge(ui.painter(), r.left_center(), Align2::LEFT_CENTER, "i", &pal);
                                ui.label(egui::RichText::new("full list").size(size::CAPTION).color(dim));
                            });
                        }
                    });
                };
                if narrow {
                    members_card(ui, &mut act);
                    ui.add_space(14.0);
                    side(ui, &mut act);
                } else {
                    let w = ui.available_width();
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(w - size::SIDE - 24.0);
                            members_card(ui, &mut act);
                        });
                        ui.add_space(24.0);
                        ui.vertical(|ui| {
                            ui.set_width(size::SIDE);
                            side(ui, &mut act);
                        });
                    });
                }
            });
        });
        match hit {
            Some(BarHit::Back) => act = Some(SquadAct::Leave),
            Some(BarHit::Primary) if can_race => act = Some(SquadAct::Race),
            Some(BarHit::Primary | BarHit::Secondary(_)) => act = Some(SquadAct::Invite),
            _ => {}
        }

        match act {
            Some(SquadAct::Select(i)) => {
                self.squad_sel = i;
                self.kick_armed = None;
                self.ui_sound(UiSound::Move, 1.0);
            }
            Some(SquadAct::Profile(id)) => self.view_profile(id, now),
            Some(SquadAct::Leader(id)) => self.make_leader(id, now),
            Some(SquadAct::Kick(id)) => self.kick(id, now),
            Some(SquadAct::Leave) => self.ask_leave_lobby(now),
            Some(SquadAct::Race) => self.race_from_squad_page(now),
            Some(SquadAct::Invite) => self.open_invites(now),
            Some(SquadAct::InviteFriend(i)) => self.invite_friend(i, now),
            Some(SquadAct::Copy) => self.copy_code(now),
            Some(SquadAct::Code) => {
                self.ui_sound(UiSound::Select, 1.0);
                self.code_entry = Some(String::new());
            }
            Some(SquadAct::Home) => {
                self.squad_open = false;
                self.go_home(now);
            }
            None => {}
        }
    }

    /// Esc on the squad page: back to where you opened it from.
    pub(super) fn squad_back(&mut self, now: f64) {
        if self.squad_open {
            self.close_squad();
        } else {
            self.go_home(now);
        }
    }

    /// A friend in an invite list: picture, name, what they're doing, invite state.
    fn friend_line(&self, painter: &egui::Painter, rect: Rect, f: &online::Friend, pal: &Palette) {
        let dim = pal.text_dim.color();
        let av = Rect::from_min_size(Pos2::new(rect.left() + 6.0, rect.center().y - 16.0), Vec2::splat(32.0));
        match self.avatars.get(&f.id) {
            Some(tex) => widgets::avatar_image(painter, av, tex.id()),
            None => {
                let initials: String = f.name.chars().take(2).collect::<String>().to_uppercase();
                widgets::avatar(painter, av, &initials, pal, (f.id % 3) as usize);
            }
        }
        if !f.online {
            painter.rect_filled(av, 10.0, pal.background.alpha(0.5));
        }
        let dot = if f.online { pal.accent.color() } else { pal.text_dim.alpha(0.6) };
        painter.circle(av.right_bottom() - Vec2::splat(2.0), 4.0, dot, Stroke::new(2.0, pal.card.color()));
        let color = if f.online { pal.text.color() } else { dim };
        let doing = if f.in_game { "in typefever" } else if f.online { "online" } else { "offline" };
        let invited = self.invited.contains(&f.id);
        let right = rect.right() - 8.0;
        let tag = if invited {
            let g = painter.layout_no_wrap(format!("{} invited", icon::CHECK), FontId::proportional(size::CAPTION - 1.0), pal.accent.color());
            let r = Rect::from_min_size(Pos2::new(right - g.size().x - 12.0, rect.center().y - 9.0), Vec2::new(g.size().x + 12.0, 18.0));
            painter.rect_filled(r, 6.0, pal.accent.alpha(0.14));
            painter.galley(r.center() - g.size() / 2.0, g, pal.accent.color());
            r
        } else {
            painter.text(Pos2::new(right, rect.center().y), Align2::RIGHT_CENTER, "invite", FontId::proportional(size::SMALL), dim)
        };
        let w = (tag.left() - av.right() - 20.0).max(30.0);
        let name = widgets::elided(painter, &f.name, FontId::proportional(size::BODY), color, w);
        painter.galley(Pos2::new(av.right() + 12.0, rect.center().y - 9.0 - name.size().y / 2.0), name, color);
        painter.text(Pos2::new(av.right() + 12.0, rect.center().y + 9.0), Align2::LEFT_CENTER, doing, FontId::proportional(size::CAPTION), dim);
    }

    /// Dialogs over the squad page: the full invite list and code entry.
    pub(super) fn squad_dialogs(&mut self, ctx: &egui::Context, now: f64) {
        let pal = self.pal().clone();
        let dim = pal.text_dim.color();
        if let Some(mut code) = self.code_entry.take() {
            let result = std::cell::Cell::new(None);
            let closed = dialog(ctx, &pal, "join_code", icon::KEY, "Join a squad", 520.0, |ui| {
                ui.label(egui::RichText::new("Paste or type the squad code a friend gave you.").size(size::SMALL).color(dim));
                ui.add_space(10.0);
                let edit = ui.add(egui::TextEdit::singleline(&mut code).hint_text("XXXX-XXXX-XXXX").font(FontId::monospace(size::HEADING)).desired_width(f32::INFINITY));
                if !edit.has_focus() && !edit.lost_focus() {
                    edit.request_focus();
                }
                let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
                if edit.lost_focus() && enter {
                    result.set(Some(true));
                } else if esc || (edit.lost_focus() && !enter) {
                    result.set(Some(false));
                }
            }, |ui| {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if action_button(ui, &pal, icon::SIGN_IN, "Join", "enter", true).clicked() {
                            result.set(Some(true));
                        }
                    });
                });
            });
            match result.get() {
                Some(true) => {
                    if self.online.join_code(&code) {
                        self.ui_sound(UiSound::Select, 1.0);
                    } else {
                        self.ui_sound(UiSound::Back, 0.9);
                        self.toast("That doesn't look like a squad code.", now);
                        self.code_entry = Some(code);
                    }
                }
                Some(false) => self.ui_sound(UiSound::Back, 1.0),
                None if closed => self.ui_sound(UiSound::Back, 1.0),
                None => self.code_entry = Some(code),
            }
            return;
        }
        if !self.invite_open {
            return;
        }
        let pick = std::cell::Cell::new(None);
        let mut steam = false;
        let closed = dialog(ctx, &pal, "invite_list", icon::PAPER_PLANE_TILT, "Invite friends", 560.0, |ui| {
            if self.friends.is_empty() {
                ui.label(egui::RichText::new("No Steam friends yet. Share the squad code instead.").size(size::BODY).color(dim));
            }
            let sel = self.invite_sel.min(self.friends.len().saturating_sub(1));
            let max_h = (ctx.content_rect().height() - 300.0).clamp(160.0, 420.0);
            egui::ScrollArea::vertical().id_salt("invite_list").max_height(max_h).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin::same(4)).show(ui, |ui| {
                    for (i, f) in self.friends.iter().enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0), Sense::click());
                        let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                        let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("invite_sel", f.id)), i == sel, 0.12);
                        widgets::highlight(ui.painter(), rect, 10.0, hover, t, &pal);
                        if i == sel {
                            ui.scroll_to_rect(rect, None);
                        }
                        self.friend_line(ui.painter(), rect, f, &pal);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            pick.set(Some(i));
                        }
                    }
                });
            });
        }, |ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("The invite arrives in their Steam chat. They need typefever open to accept it, or they can paste the squad code.")
                    .size(size::SMALL)
                    .color(dim),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                key_hints(ui, &pal, &[("j k", "choose")]);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.friends.is_empty() && action_button(ui, &pal, icon::PAPER_PLANE_TILT, "Invite", "enter", true).clicked() {
                        pick.set(Some(self.invite_sel.min(self.friends.len().saturating_sub(1))));
                    }
                    if self.online.overlay() && action_button(ui, &pal, icon::STEAM_LOGO, "Steam dialog", "s", false).clicked() {
                        steam = true;
                    }
                });
            });
        });
        if let Some(i) = pick.get() {
            self.invite_friend(i, now);
        }
        if steam {
            self.online.invite_dialog();
        }
        if closed {
            self.invite_open = false;
            self.ui_sound(UiSound::Back, 1.0);
        }
    }
}
