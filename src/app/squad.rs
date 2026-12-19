//! The squad dialog, invites and the public lobby screen.

use super::*;

impl TypeFever {
    pub(super) fn lobby_nav(&mut self, n: Nav, now: f64) {
        if self.code_entry.is_some() {
            return;
        }
        let in_lobby = self.online.in_lobby();
        match n {
            Nav::Back if self.online.busy() => {
                self.online.cancel();
                self.ui_sound(UiSound::Back, 1.0);
                self.toast("Stopped looking for a lobby.", now);
                self.go_home(now);
            }
            Nav::Back => self.go_home(now),
            Nav::Activate if in_lobby => self.host_start(now),
            Nav::Activate if !self.online.busy() => self.open_squad(now),
            Nav::Left | Nav::Right if in_lobby => {
                let i = ONLINE_MODES.iter().position(|m| *m == self.lobby_mode()).unwrap_or(0);
                let step = if n == Nav::Right { 1 } else { ONLINE_MODES.len() - 1 };
                self.set_lobby_mode(ONLINE_MODES[(i + step) % ONLINE_MODES.len()], now);
            }
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
                egui::Key::I if in_lobby => {
                    self.open_squad(now);
                    self.open_invites(now);
                }
                egui::Key::P => {
                    self.open_squad(now);
                    self.code_entry = Some(String::new());
                }
                egui::Key::X if in_lobby => self.ask_leave_lobby(now),
                _ => {
                    if let Some(i) = number_index(key).filter(|&i| i < ONLINE_MODES.len() && in_lobby) {
                        self.set_lobby_mode(ONLINE_MODES[i], now);
                    }
                }
            },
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

    pub(super) fn set_lobby_mode(&mut self, mode: GameMode, now: f64) {
        if !self.online.is_host() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Only the host can change the mode.", now);
            return;
        }
        self.ui_sound(UiSound::Move, 1.0);
        self.online.set_lobby_mode(mode.id());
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
            Start,
            Create,
            Invite,
            Code,
            Leave,
            Mode(GameMode),
        }
        let mut act = None;
        let dim = pal.text_dim.color();
        let in_lobby = self.online.in_lobby();
        let host = self.online.is_host();
        let me = self.online.me();
        let mode = self.lobby_mode();

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            widgets::card(&pal).inner_margin(Margin::same(24)).show(ui, |ui| {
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
                    ui.label(egui::RichText::new("Quick match joins an open lobby of the same mode, or opens a new one.").size(size::BODY).color(dim));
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
                    return;
                }

                // ---- header
                let public = self.online.visibility() == Visibility::Public;
                ui.horizontal(|ui| {
                    let (title, glyph) = if public { ("Public lobby", icon::GLOBE) } else { ("Your lobby", icon::HANDSHAKE) };
                    ui.label(egui::RichText::new(format!("{glyph}  {title}")).size(size::TITLE).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let count = format!("{} / {} racers", self.online.members().len(), online::MAX_MEMBERS);
                        ui.label(egui::RichText::new(count).size(size::SMALL).color(dim));
                    });
                });
                ui.add_space(16.0);

                // ---- mode
                widgets::section_label(ui, &pal, icon::FLAG_CHECKERED, if host { "mode" } else { "mode (the host picks)" });
                ui.horizontal_wrapped(|ui| {
                    for (i, m) in ONLINE_MODES.iter().enumerate() {
                        let resp = action_button(ui, &pal, m.glyph(), m.label(), NUMBER_KEYS[i], *m == mode);
                        if resp.clicked() {
                            act = Some(Act::Mode(*m));
                        }
                    }
                });
                ui.add_space(16.0);

                // ---- racers
                widgets::section_label(ui, &pal, icon::USERS_THREE, "racers");
                let owner = self.online.host();
                for (i, m) in self.online.members().iter().enumerate() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
                    let painter = ui.painter();
                    if m.id == me {
                        painter.rect_filled(rect.expand2(Vec2::new(6.0, 2.0)), 10.0, pal.accent.alpha(0.08));
                    }
                    let av = Rect::from_min_size(rect.min + Vec2::new(0.0, 2.0), Vec2::splat(44.0));
                    match self.avatars.get(&m.id) {
                        Some(tex) => widgets::avatar_image(painter, av, tex.id()),
                        None => {
                            let initials: String = m.name.chars().take(2).collect::<String>().to_uppercase();
                            widgets::avatar(painter, av, &initials, &pal, i);
                        }
                    }
                    let name = if m.id == me { format!("{} (you)", m.name) } else { m.name.clone() };
                    let name_rect = painter.text(Pos2::new(av.right() + 14.0, rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(size::LABEL), pal.text.color());
                    if m.id == owner {
                        painter.text(
                            Pos2::new(name_rect.right() + 10.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            format!("{}  host", icon::CROWN),
                            FontId::proportional(size::SMALL),
                            pal.accent.color(),
                        );
                    }
                    if let Some(level) = m.level {
                        painter.text(rect.right_center() - Vec2::new(4.0, 0.0), Align2::RIGHT_CENTER, format!("Lvl {level}"), FontId::proportional(size::SMALL), dim);
                    }
                    ui.add_space(6.0);
                }
                if (self.online.members().len() as u32) < online::MAX_MEMBERS && !public {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
                    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                    widgets::highlight(ui.painter(), rect.expand2(Vec2::new(6.0, 2.0)), 10.0, hover, 0.0, &pal);
                    let slot = Rect::from_min_size(rect.min + Vec2::new(0.0, 2.0), Vec2::splat(44.0));
                    widgets::empty_slot(ui.painter(), slot, &pal);
                    ui.painter().text(Pos2::new(slot.right() + 14.0, rect.center().y), Align2::LEFT_CENTER, "Invite a friend", FontId::proportional(size::LABEL), dim);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        act = Some(Act::Invite);
                    }
                }
                ui.add_space(16.0);

                // ---- status and actions
                let status = match (host, self.auto_start_at) {
                    (true, Some(at)) => format!("{}  The race starts in {:.0} s", icon::HOURGLASS, (at - now).max(0.0).ceil()),
                    (true, None) if public => format!("{}  Waiting for another racer to join", icon::HOURGLASS),
                    (true, None) => format!("{}  Start when everyone's in", icon::FLAG_CHECKERED),
                    (false, _) if public => format!("{}  The race starts soon", icon::HOURGLASS),
                    (false, _) => {
                        let name = self.online.members().iter().find(|m| m.id == owner).map_or("the host", |m| m.name.as_str());
                        format!("{}  Waiting for {name} to start the race", icon::HOURGLASS)
                    }
                };
                ui.label(egui::RichText::new(status).size(size::BODY).color(dim));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if host && action_button(ui, &pal, icon::PLAY, "Start race", "enter", true).clicked() {
                        act = Some(Act::Start);
                    }
                    if !public && action_button(ui, &pal, icon::PAPER_PLANE_TILT, "Invite friends", "i", !host).clicked() {
                        act = Some(Act::Invite);
                    }
                    if action_button(ui, &pal, icon::SIGN_OUT, "Leave lobby", "x", false).clicked() {
                        act = Some(Act::Leave);
                    }
                });
            });

            ui.add_space(16.0);
            if in_lobby {
                key_hints(ui, &pal, &[("enter", "start"), ("h l", "mode"), ("i", "invite"), ("x", "leave"), ("esc", "home")]);
            }
        });

        match act {
            Some(Act::Start) => self.host_start(now),
            Some(Act::Create) => self.open_squad(now),
            Some(Act::Invite) => {
                self.open_squad(now);
                self.open_invites(now);
            }
            Some(Act::Code) => {
                self.open_squad(now);
                self.code_entry = Some(String::new());
            }
            Some(Act::Leave) => self.ask_leave_lobby(now),
            Some(Act::Mode(m)) => self.set_lobby_mode(m, now),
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
        vec![online::Member { id: self.online.me(), name: self.username.clone(), level: Some(self.history.level().0), progress: self.history.level().1, busy: false, vote: None, last: None }]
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
                Nav::Back | Nav::Left | Nav::Shortcut(egui::Key::I, _) => {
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
            Nav::Back => self.close_squad(),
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
            Nav::Activate | Nav::Right => match selected {
                Some(id) => self.view_profile(id, now),
                None => self.open_invites(now),
            },
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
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

    /// Open a squad member's profile on the stats page, compared with yours.
    pub(super) fn view_profile(&mut self, id: u64, now: f64) {
        let me = self.online.me();
        if id == me {
            self.squad_open = false;
            self.ui_sound(UiSound::Select, 1.0);
            self.navigate(Screen::Stats, Vec2::X, now);
            return;
        }
        let name = self.squad_members().into_iter().find(|m| m.id == id).map_or_else(String::new, |m| m.name);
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

    pub(super) fn squad_dialog(&mut self, ctx: &egui::Context, now: f64) {
        let pal = self.pal().clone();
        let dim = pal.text_dim.color();
        #[derive(Clone, Copy)]
        enum SquadAct {
            Select(usize),
            Profile(u64),
            Leader(u64),
            Kick(u64),
            Leave,
            Invite,
            InviteFriend(usize),
            CloseInvites,
            CancelCode,
            SteamDialog,
            Copy,
            Code,
            Close,
        }
        let mut act = None;
        let members = self.squad_members();
        let me = self.online.me();
        let owner = if self.online.in_lobby() { self.online.host() } else { me };
        let leader = owner == me;
        let rows = members.len() + 1;
        let sel = self.squad_sel.min(rows - 1);

        let frame = widgets::card(&pal).inner_margin(Margin::same(22)).fill(pal.card.color());
        let modal = egui::Modal::new(egui::Id::unique("squad_dialog")).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(660.0);
            ui.set_max_width(660.0);
            if self.invite_open {
    // ---- invite list
    {
        {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::section_label(ui, &pal, icon::PAPER_PLANE_TILT, "invite friends");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, &pal, icon::ARROW_LEFT, "Back", "esc", false).clicked() {
                        act = Some(SquadAct::CloseInvites);
                    }
                    if self.online.overlay() && action_button(ui, &pal, icon::STEAM_LOGO, "Steam dialog", "s", false).clicked() {
                        act = Some(SquadAct::SteamDialog);
                    }
                });
            });
            if self.friends.is_empty() {
                ui.label(egui::RichText::new("No Steam friends yet. Share the lobby code instead.").size(size::BODY).color(dim));
            }
            let sel = self.invite_sel.min(self.friends.len().saturating_sub(1));
            egui::ScrollArea::vertical().id_salt("invite_list").max_height(360.0).show(ui, |ui| {
                // Room for the selected row's outline, which the scroll area would clip.
                egui::Frame::new().inner_margin(Margin::same(6)).show(ui, |ui| {
                for (i, f) in self.friends.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                    let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("invite_sel", f.id)), i == sel, 0.12);
                    widgets::highlight(ui.painter(), rect, 10.0, hover, t, &pal);
                    if i == sel {
                        ui.scroll_to_rect(rect, None);
                    }
                    let painter = ui.painter();
                    let av = Rect::from_min_size(rect.min + Vec2::new(6.0, 4.0), Vec2::splat(36.0));
                    match self.avatars.get(&f.id) {
                        Some(tex) => widgets::avatar_image(painter, av, tex.id()),
                        None => {
                            let initials: String = f.name.chars().take(2).collect::<String>().to_uppercase();
                            widgets::avatar(painter, av, &initials, &pal, (f.id % 3) as usize);
                        }
                    }
                    if !f.online {
                        painter.rect_filled(av, 10.0, pal.background.alpha(0.5));
                    }
                    let color = if f.online { pal.text.color() } else { dim };
                    painter.text(Pos2::new(av.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, &f.name, FontId::proportional(size::BODY), color);
                    let status = if self.invited.contains(&f.id) {
                        format!("{}  invited", icon::CHECK)
                    } else if f.in_game {
                        "in typefever".into()
                    } else if f.online {
                        "online".into()
                    } else {
                        "offline".into()
                    };
                    let status_color = if f.in_game || self.invited.contains(&f.id) { pal.accent.color() } else { dim };
                    painter.text(rect.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, status, FontId::proportional(size::SMALL), status_color);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        act = Some(SquadAct::InviteFriend(i));
                    }
                }
                });
            });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("The invite arrives in their Steam chat. They need typefever open to accept it, or they can paste the lobby code.")
                    .size(size::SMALL)
                    .color(dim),
            );
            ui.add_space(6.0);
            let mut hints = vec![("j k", "choose"), ("enter", "invite")];
            if self.online.overlay() {
                hints.push(("s", "steam dialog"));
            }
            hints.push(("esc", "back"));
            key_hints(ui, &pal, &hints);
        }
    }

                return;
            }

            // ---- header
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{}  Squad", icon::USERS_THREE)).size(size::TITLE).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, &pal, icon::X, "Close", "esc", false).clicked() {
                        act = Some(SquadAct::Close);
                    }
                });
            });
            if members.len() > 1 {
                let sub = format!("{} of {} · friends only", members.len(), online::MAX_MEMBERS);
                ui.label(egui::RichText::new(sub).size(size::SMALL).color(dim));
            }
            ui.add_space(14.0);

            // ---- members
            for (i, m) in members.iter().enumerate() {
                let selected = i == sel;
                let height = 56.0;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("squad_sel", m.id)), selected, 0.12);
                widgets::highlight(ui.painter(), rect, 12.0, hover, t, &pal);
                let top = rect;
                let av = Rect::from_min_size(top.min + Vec2::new(12.0, 8.0), Vec2::splat(40.0));
                let painter = ui.painter();
                match self.avatars.get(&m.id) {
                    Some(tex) => widgets::avatar_image(painter, av, tex.id()),
                    None => {
                        let initials: String = m.name.chars().take(2).collect::<String>().to_uppercase();
                        widgets::avatar(painter, av, &initials, &pal, i);
                    }
                }
                let (level, progress) = if m.id == me { self.history.level() } else { (m.level.unwrap_or(1), m.progress) };
                widgets::level_ring(painter, av, level, progress, &pal);
                let name = if m.id == me { format!("{} (you)", m.name) } else { m.name.clone() };
                let name_rect = painter.text(Pos2::new(av.right() + 20.0, top.center().y), Align2::LEFT_CENTER, name, FontId::proportional(size::LABEL), pal.text.color());
                let mut x = name_rect.right() + 10.0;
                if m.id == owner && members.len() > 1 {
                    let r = painter.text(
                        Pos2::new(x, top.center().y),
                        Align2::LEFT_CENTER,
                        format!("{}  leader", icon::CROWN),
                        FontId::proportional(size::SMALL),
                        pal.accent.color(),
                    );
                    x = r.right() + 12.0;
                }
                if m.busy {
                    painter.text(Pos2::new(x, top.center().y), Align2::LEFT_CENTER, format!("{}  in a solo race", icon::HOURGLASS), FontId::proportional(size::SMALL), dim);
                }
                widgets::rank_mark(painter, top.right_center() - Vec2::new(38.0, 0.0), &pal);
                if resp.clicked() {
                    act = Some(if selected { SquadAct::Profile(m.id) } else { SquadAct::Select(i) });
                }
                ui.add_space(4.0);
            }

            // ---- invite slot
            if (members.len() as u32) < online::MAX_MEMBERS {
                let selected = sel == members.len();
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                let t = ui.ctx().animate_bool_with_time(egui::Id::unique("squad_sel_invite"), selected, 0.12);
                widgets::highlight(ui.painter(), rect, 12.0, hover, t, &pal);
                let slot = Rect::from_min_size(rect.min + Vec2::new(12.0, 8.0), Vec2::splat(40.0));
                widgets::empty_slot(ui.painter(), slot, &pal);
                ui.painter().text(Pos2::new(slot.right() + 20.0, rect.center().y), Align2::LEFT_CENTER, "Invite friends", FontId::proportional(size::LABEL), dim);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    act = Some(SquadAct::Invite);
                }
            }
            ui.add_space(14.0);

            // ---- code
            if let Some(code) = &mut self.code_entry {
                widgets::section_label(ui, &pal, icon::KEY, "join a squad with its code");
                let edit = ui.add(
                    egui::TextEdit::singleline(code)
                        .hint_text("Paste or type a squad code")
                        .font(FontId::monospace(size::HEADING))
                        .desired_width(f32::INFINITY),
                );
                if !edit.has_focus() && !edit.lost_focus() {
                    edit.request_focus();
                }
                let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
                if edit.lost_focus() && enter {
                    act = Some(SquadAct::Code);
                } else if esc || (edit.lost_focus() && !enter) {
                    act = Some(SquadAct::CancelCode);
                }
                ui.add_space(6.0);
                key_hints(ui, &pal, &[("enter", "join"), ("esc", "cancel")]);
                return;
            }
            ui.horizontal(|ui| {
                if let Some(code) = self.online.code().filter(|_| self.online.visibility() == Visibility::Friends) {
                    let grouped: Vec<String> = code.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect();
                    // The code is the copy button's label: one piece, one height.
                    if action_button(ui, &pal, icon::COPY, &grouped.join("-"), "c", false).on_hover_text("Copy squad code").clicked() {
                        act = Some(SquadAct::Copy);
                    }
                }
                if action_button(ui, &pal, icon::KEY, "Join code", "p", false).clicked() {
                    act = Some(SquadAct::Code);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.online.in_lobby() && action_button(ui, &pal, icon::SIGN_OUT, "Leave squad", "x", false).clicked() {
                        act = Some(SquadAct::Leave);
                    }
                });
            });
            ui.add_space(12.0);

            // ---- what the keys do for the selected row
            let mut legend: Vec<(&str, &str, String, Option<SquadAct>)> = vec![("j k", icon::ARROWS_DOWN_UP, "move".into(), None)];
            match members.get(sel) {
                Some(m) if m.id == me => legend.push(("enter", icon::CHART_LINE_UP, "your stats".into(), Some(SquadAct::Profile(m.id)))),
                Some(m) => {
                    legend.push(("enter", icon::USER, "profile".into(), Some(SquadAct::Profile(m.id))));
                    if leader {
                        legend.push(("m", icon::CROWN, "make leader".into(), Some(SquadAct::Leader(m.id))));
                        let armed = self.kick_armed.is_some_and(|(who, at)| who == m.id && now - at < 3.0);
                        let kick = if armed { format!("kick {}? press again", m.name) } else { "kick".into() };
                        legend.push(("d", icon::USER_MINUS, kick, Some(SquadAct::Kick(m.id))));
                    }
                }
                None => legend.push(("enter", icon::PAPER_PLANE_TILT, "invite".into(), Some(SquadAct::Invite))),
            }
            let items: Vec<(&str, &str, &str)> = legend.iter().map(|(k, g, l, _)| (*k, *g, l.as_str())).collect();
            if let Some(i) = icon_legend(ui, &pal, &items)
                && let Some(a) = legend[i].3 {
                    act = Some(a);
                }
        });
        if modal.backdrop_response.clicked() {
            act = Some(SquadAct::Close);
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
            Some(SquadAct::Invite) => self.open_invites(now),
            Some(SquadAct::InviteFriend(i)) => self.invite_friend(i, now),
            Some(SquadAct::CloseInvites) => {
                self.invite_open = false;
                self.ui_sound(UiSound::Back, 1.0);
            }
            Some(SquadAct::CancelCode) => {
                self.code_entry = None;
                self.ui_sound(UiSound::Back, 1.0);
            }
            Some(SquadAct::SteamDialog) => self.online.invite_dialog(),
            Some(SquadAct::Copy) => self.copy_code(now),
            Some(SquadAct::Code) => match self.code_entry.take() {
                Some(code) if self.online.join_code(&code) => self.ui_sound(UiSound::Select, 1.0),
                Some(_) => {
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("That doesn't look like a squad code.", now);
                }
                None => {
                    self.ui_sound(UiSound::Select, 1.0);
                    self.code_entry = Some(String::new());
                }
            },
            Some(SquadAct::Close) => self.close_squad(),
            None => {}
        }
    }
}
