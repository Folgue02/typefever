//! Home: the menu, the squad card in the top bar and the friends panel.

use super::*;
use crate::widgets::GlassFrame;

impl TypeFever {
    /// The home menu: squad races come first while you're in a squad.
    pub(super) fn menu_items(&self) -> Vec<MenuItem> {
        let mut items = vec![MenuItem::Singleplayer, MenuItem::Multiplayer, MenuItem::Stats, MenuItem::Settings, MenuItem::Quit];
        if self.in_squad() {
            items.insert(0, MenuItem::Squad);
        }
        items
    }

    pub(super) fn activate_menu(&mut self, item: MenuItem, ctx: &egui::Context, now: f64) {
        match item {
            MenuItem::Squad => self.open_play(Group::Squad, now),
            MenuItem::Singleplayer => self.open_play(Group::Singleplayer, now),
            MenuItem::Multiplayer => self.open_play(Group::Multiplayer, now),
            MenuItem::Stats => {
                self.ui_sound(UiSound::Select, 1.0);
                self.navigate(Screen::Stats, Vec2::X, now);
            }
            MenuItem::Settings => self.open_settings(now),
            MenuItem::Quit => self.ask_quit(ctx, now),
        }
    }

    /// Mid online race, the top bar can't take you away: Esc leaves properly.
    pub(super) fn top_bar_locked(&mut self, now: f64) -> bool {
        let locked = matches!(self.screen, Screen::Racing) && self.net.is_some();
        if locked {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("You're in an online race. Press esc to leave it first.", now);
        }
        locked
    }

    pub(super) fn activate_squad(&mut self, item: SquadItem, now: f64) {
        if self.top_bar_locked(now) {
            return;
        }
        match item {
            SquadItem::Squad => self.open_squad(now),
            SquadItem::Settings => self.open_settings(now),
        }
    }

    pub(super) fn home_nav(&mut self, n: Nav, ctx: &egui::Context, now: f64) {
        let items = self.menu_items();
        let menu_len = items.len();
        self.menu_selected = self.menu_selected.min(menu_len - 1);
        let squad_len = self.squad_items.len().max(1);
        match (self.home_focus, n) {
            // In a lobby or squad: x leaves it (twice), from home too.
            (_, Nav::Shortcut(egui::Key::X, m)) if !m.ctrl && !m.alt && self.online.in_lobby() => self.ask_leave_lobby(now),
            (_, Nav::Shortcut(egui::Key::F, _)) => {
                self.home_focus = if self.home_focus == HomeFocus::Squad { HomeFocus::Menu } else { HomeFocus::Squad };
                self.squad_selected = self.squad_selected.min(squad_len - 1);
                self.ui_sound(UiSound::Move, 1.08);
            }
            (_, Nav::Shortcut(egui::Key::O, _)) => {
                self.home_focus = if self.home_focus == HomeFocus::Friends { HomeFocus::Menu } else { HomeFocus::Friends };
                self.ui_sound(UiSound::Move, 1.08);
            }
            (HomeFocus::Friends, Nav::Up | Nav::Down) => {
                let len = self.home_friends().len().max(1);
                let step = if n == Nav::Down { 1 } else { len - 1 };
                self.friends_sel = (self.friends_sel + step) % len;
                self.ui_sound(UiSound::Move, 1.0);
            }
            (HomeFocus::Friends, Nav::Activate) => self.friend_act(self.friends_sel, now),
            (HomeFocus::Friends, Nav::Shortcut(egui::Key::I, _)) => self.friend_invite(self.friends_sel, now),
            (HomeFocus::Friends, Nav::Left | Nav::Back) => {
                self.home_focus = HomeFocus::Menu;
                self.ui_sound(UiSound::Move, 0.95);
            }
            (_, Nav::Shortcut(egui::Key::P | egui::Key::R, _)) => self.activate_menu(MenuItem::Singleplayer, ctx, now),
            (_, Nav::Shortcut(egui::Key::M, _)) => self.activate_menu(MenuItem::Multiplayer, ctx, now),
            (_, Nav::Shortcut(egui::Key::T, _)) if items.contains(&MenuItem::Squad) => self.activate_menu(MenuItem::Squad, ctx, now),
            (_, Nav::Shortcut(egui::Key::S, _)) => self.activate_menu(MenuItem::Stats, ctx, now),
            (_, Nav::Shortcut(egui::Key::Comma, _)) => self.activate_menu(MenuItem::Settings, ctx, now),
            (_, Nav::Shortcut(egui::Key::Q, _)) => self.activate_menu(MenuItem::Quit, ctx, now),

            (HomeFocus::Menu, Nav::Down) => {
                self.menu_selected = (self.menu_selected + 1) % menu_len;
                self.ui_sound(UiSound::Move, 0.97);
            }
            (HomeFocus::Menu, Nav::Up) if self.menu_selected == 0 => {
                // Moving up from the first item reaches the squad bar above.
                self.home_focus = HomeFocus::Squad;
                self.squad_selected = squad_len.saturating_sub(2).min(squad_len - 1);
                self.ui_sound(UiSound::Move, 1.08);
            }
            (HomeFocus::Menu, Nav::Up) => {
                self.menu_selected -= 1;
                self.ui_sound(UiSound::Move, 1.03);
            }
            (HomeFocus::Menu, Nav::Activate) => {
                self.activate_menu(items[self.menu_selected], ctx, now);
            }
            // l / → crosses over to the friends panel; only Enter picks.
            (HomeFocus::Menu, Nav::Right) => {
                self.home_focus = HomeFocus::Friends;
                self.ui_sound(UiSound::Move, 1.08);
            }

            (HomeFocus::Squad, Nav::Left) => {
                self.squad_selected = self.squad_selected.saturating_sub(1);
                self.ui_sound(UiSound::Move, 0.97);
            }
            (HomeFocus::Squad, Nav::Right) => {
                self.squad_selected = (self.squad_selected + 1).min(squad_len - 1);
                self.ui_sound(UiSound::Move, 1.03);
            }
            (HomeFocus::Squad, Nav::Activate) => {
                if let Some(&item) = self.squad_items.get(self.squad_selected) {
                    self.activate_squad(item, now);
                }
            }
            (HomeFocus::Squad, Nav::Down | Nav::Back) => {
                self.home_focus = HomeFocus::Menu;
                self.ui_sound(UiSound::Move, 0.95);
            }
            _ => {}
        }
    }

    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        // Calm the top bar down while typing.
        let calm = ui.ctx().animate_bool_with_time(egui::Id::unique("bar_calm"), self.racing_now(), 0.4);
        ui.multiply_opacity(1.0 - 0.65 * calm);

        let width = ui.available_width();
        // Fewer squad slots as the window narrows.
        let slots = if width >= 1100.0 { 3 } else if width >= 860.0 { 2 } else if width >= 640.0 { 1 } else { 0 };
        let show_name = width >= 520.0;
        self.squad_items = vec![SquadItem::Squad, SquadItem::Settings];
        self.squad_selected = self.squad_selected.min(1);
        let squad_focused = matches!(self.screen, Screen::Home) && self.home_focus == HomeFocus::Squad && !self.squad_open;
        // Squad slots show the others in your squad.
        let me = self.online.me();
        let squad: Vec<(String, Option<egui::TextureId>)> = self
            .online
            .members()
            .iter()
            .filter(|m| m.id != me)
            .map(|m| (m.name.clone(), self.avatars.get(&m.id).map(|t| t.id())))
            .collect();

        let tile = 52.0;
        let gap = 8.0;
        let profile_w = if show_name { tile + 150.0 + tile } else { tile };
        let slots_w = slots as f32 * (tile + gap);
        let squad_w = slots_w + if slots > 0 { 16.0 } else { 0.0 } + profile_w + 20.0;

        ui.horizontal(|ui| {
            // Logo (click to go home).
            let galley = ui.painter().layout_job(logo_job(&pal, 24.0));
            let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(0.0, 18.0), Sense::click());
            ui.painter().galley(rect.min + Vec2::new(0.0, 18.0), galley, pal.text.color());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !matches!(self.screen, Screen::Home) && !self.top_bar_locked(now) {
                self.go_home(now);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let mut clicked = None;

                // Settings box, separate from the squad card.
                let (gear_rect, gear) = ui.allocate_exact_size(Vec2::splat(tile + 12.0), Sense::click());
                let gear_sel = squad_focused && self.squad_selected == 1;
                let hover = gear.hovered();
                widgets::paint_glass(ui, gear_rect, 14.0, &pal);
                if hover {
                    ui.painter().rect_filled(gear_rect, 14.0, pal.text.alpha(0.05));
                }
                let spin = ui.ctx().animate_bool_with_time(egui::Id::unique("gear_hover"), hover || gear_sel, 0.25);
                let gear_galley = ui.painter().layout_no_wrap(icon::GEAR_SIX.to_string(), FontId::proportional(24.0), pal.text.color());
                let shape = egui::epaint::TextShape::new(gear_rect.center() - gear_galley.size() / 2.0, gear_galley, pal.text.color())
                    .with_angle_and_anchor(spin * std::f32::consts::FRAC_PI_4, Align2::CENTER_CENTER);
                ui.painter().add(shape);
                widgets::focus_ring(ui.painter(), gear_rect, 14.0, if gear_sel { 1.0 } else { 0.0 }, &pal);
                if gear.on_hover_text("Settings (ctrl+,)").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(SquadItem::Settings);
                }
                ui.add_space(10.0);

                // Squad card: the others in your squad, then you. All one button.
                let (card, card_resp) = ui.allocate_exact_size(Vec2::new(squad_w, tile + 12.0), Sense::click());
                let card_sel = squad_focused && self.squad_selected == 0;
                let hover = ui.ctx().animate_bool_with_time(card_resp.id, card_resp.hovered(), 0.1);
                widgets::paint_glass(ui, card, 16.0, &pal);
                widgets::highlight(ui.painter(), card, 16.0, hover, 0.0, &pal);
                let mut x = card.left() + 10.0;
                let y = card.top() + 6.0;
                for n in 0..slots {
                    let r = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(tile));
                    match squad.get(n) {
                        Some((_, Some(tex))) => widgets::avatar_image(ui.painter(), r, *tex),
                        Some((name, None)) => {
                            let initials: String = name.chars().take(2).collect::<String>().to_uppercase();
                            widgets::avatar(ui.painter(), r, &initials, &pal, n + 1);
                        }
                        None => widgets::empty_slot(ui.painter(), r, &pal),
                    }
                    x += tile + gap;
                }
                if slots > 0 {
                    // Divider before you.
                    ui.painter().line_segment(
                        [Pos2::new(x + 3.0, card.top() + 12.0), Pos2::new(x + 3.0, card.bottom() - 12.0)],
                        Stroke::new(1.0, pal.text_dim.alpha(0.3)),
                    );
                    x += 16.0;
                }
                let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(profile_w, tile));
                self.paint_profile(ui, r, &pal, show_name);
                widgets::focus_ring(ui.painter(), card, 16.0, if card_sel { 1.0 } else { 0.0 }, &pal);
                let tip = match squad.len() {
                    0 => "Your squad: invite friends".to_string(),
                    n => format!("Your squad: you and {n} more"),
                };
                if card_resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(SquadItem::Squad);
                }
                if let Some(item) = clicked {
                    self.activate_squad(item, now);
                }

                // Keyboard hint under the squad card.
                if matches!(self.screen, Screen::Home) && width >= 520.0 {
                    let hint = if squad_focused { "h l  move   enter  open   esc  back" } else { "squad" };
                    let pos = Pos2::new(card.left() + 10.0, card.bottom() + 12.0);
                    let badge = key_badge(ui.painter(), pos, Align2::LEFT_CENTER, "f", &pal);
                    ui.painter().text(
                        Pos2::new(badge.right() + 8.0, pos.y),
                        Align2::LEFT_CENTER,
                        hint,
                        FontId::proportional(size::CAPTION),
                        pal.text_dim.color(),
                    );
                }
            });
        });
        ui.add_space(18.0);
    }

    pub(super) fn paint_profile(&self, ui: &egui::Ui, r: Rect, pal: &Palette, show_name: bool) {
        let painter = ui.painter();
        let tile = r.height();
        // Room for the level ring around the picture.
        let av = Rect::from_min_size(r.min, Vec2::splat(tile)).shrink(4.0);
        match self.avatars.get(&self.online.me()) {
            Some(tex) => widgets::avatar_image(painter, av, tex.id()),
            None => {
                let initials: String = self.username.chars().take(2).collect::<String>().to_uppercase();
                widgets::avatar(painter, av, &initials, pal, 0);
            }
        }
        let (level, progress) = self.history.level();
        widgets::level_ring(painter, av, level, progress, pal);
        if !show_name {
            return;
        }
        let tx = r.left() + tile + 14.0;
        painter.text(Pos2::new(tx, r.top() + 17.0), Align2::LEFT_CENTER, &self.username, FontId::proportional(size::LABEL), pal.text.color());
        painter.text(Pos2::new(tx, r.top() + 37.0), Align2::LEFT_CENTER, format!("Level {level}"), FontId::proportional(12.0), pal.text_dim.color());
        widgets::rank_mark(painter, Pos2::new(r.right() - tile / 2.0, r.center().y), pal);
    }

    pub(super) fn home_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        let avail = ui.available_size();
        let stacked = avail.x < STACK_BELOW;
        let menu_focused = self.home_focus == HomeFocus::Menu;
        let mut clicked = None;
        let mut hovered: Option<usize> = None;
        let mut hover_sound = false;
        let items = self.menu_items();
        let menu_selected = self.menu_selected.min(items.len() - 1);
        let friends = self.home_friends();
        self.friends_sel = self.friends_sel.min(friends.len().saturating_sub(1));
        let panel = FriendsPanel {
            offline_reason: self.online.unavailable().map(String::from),
            friends,
            offline: self.friends.iter().filter(|f| !f.online).count(),
            avatars: self.avatars.iter().map(|(k, v)| (*k, v.id())).collect(),
            selected: (self.home_focus == HomeFocus::Friends).then_some(self.friends_sel),
            invited: self.invited.clone(),
            my_lobby: self.online.lobby_id(),
        };
        let mut friend_act: Option<usize> = None;

        let mut left = |ui: &mut egui::Ui| {
            for (i, &item) in items.iter().enumerate() {
                let resp = list_row(ui, &pal, item.glyph(), item.label(), item.hint(), Some(item.key()), None, menu_focused && i == menu_selected, false);
                if widgets::hover_started(ui.ctx(), &resp) {
                    hovered = Some(i);
                    hover_sound = true;
                }
                if resp.clicked() {
                    clicked = Some(item);
                }
                ui.add_space(6.0);
            }
        };

        if stacked {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space((avail.y * 0.04).min(30.0));
                centered(ui, 560.0, |ui| {
                    widgets::card(&pal).inner_margin(Margin::same(14)).show_glass(ui, |ui| {
                        ui.set_width(ui.available_width());
                        left(ui);
                    });
                    ui.add_space(16.0);
                    if let Some(a) = friends_panel(ui, &pal, &panel, 360.0) {
                        friend_act = Some(a);
                    }
                });
            });
        } else {
            let top = (avail.y * 0.14).clamp(12.0, 140.0);
            let height = (avail.y - top - 24.0).clamp(440.0, 640.0);
            ui.add_space(top);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(340.0, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                    widgets::card(&pal).inner_margin(Margin::same(14)).show_glass(ui, |ui| {
                        ui.set_min_size(Vec2::new(ui.available_width(), height - 28.0));
                        left(ui);
                    });
                });
                ui.add_space(28.0);
                let w = ui.available_width();
                ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                    if let Some(a) = friends_panel(ui, &pal, &panel, height) {
                        friend_act = Some(a);
                    }
                });
            });
        }

        if hover_sound {
            self.ui_sound(UiSound::Hover, 1.0);
        }
        if let Some(i) = hovered {
            self.home_focus = HomeFocus::Menu;
            self.menu_selected = i;
        }
        if let Some(item) = clicked {
            self.activate_menu(item, ui.ctx(), now);
        }
        if let Some(i) = friend_act {
            self.home_focus = HomeFocus::Friends;
            self.friends_sel = i;
            self.friend_act(i, now);
        }
    }

    /// Friends for the home panel: playing typefever first, then online.
    pub(super) fn home_friends(&self) -> Vec<online::Friend> {
        self.friends.iter().filter(|f| f.online).cloned().collect()
    }

    /// Enter on a friend: join their squad if you can, otherwise invite them.
    pub(super) fn friend_act(&mut self, i: usize, now: f64) {
        let Some(f) = self.home_friends().get(i).cloned() else { return };
        match f.lobby.filter(|&l| Some(l) != self.online.lobby_id()) {
            Some(lobby) => {
                self.ui_sound(UiSound::Select, 1.1);
                self.toast(&format!("Joining {}…", f.name), now);
                self.online.join(lobby);
            }
            None => self.friend_invite(i, now),
        }
    }

    pub(super) fn friend_invite(&mut self, i: usize, now: f64) {
        let Some(f) = self.home_friends().get(i).cloned() else { return };
        if let Some(why) = self.online.unavailable().map(String::from) {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{why}."), now);
            return;
        }
        let Some(index) = self.friends.iter().position(|x| x.id == f.id) else { return };
        if self.online.in_lobby() {
            self.invite_friend(index, now);
        } else {
            // A squad of one has no lobby yet; invite once it exists.
            self.online.ensure_lobby();
            self.pending_invite = Some(f.id);
            self.ui_sound(UiSound::Select, 1.0);
            self.toast(&format!("Making your squad to invite {}…", f.name), now);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum MenuItem {
    /// Only while you're in a squad with others.
    Squad,
    Singleplayer,
    Multiplayer,
    Stats,
    Settings,
    Quit,
}

impl MenuItem {
    fn label(self) -> &'static str {
        match self {
            Self::Squad => "Squad race",
            Self::Singleplayer => "Singleplayer",
            Self::Multiplayer => "Multiplayer",
            Self::Stats => "Stats",
            Self::Settings => "Settings",
            Self::Quit => "Quit",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::Squad => "Race your squad",
            Self::Singleplayer => "Races, words, sprints, training",
            Self::Multiplayer => "Casual and ranked races",
            Self::Stats => "Speed and accuracy over time",
            Self::Settings => "Look, sound and fonts",
            Self::Quit => "See you next time",
        }
    }
    fn glyph(self) -> &'static str {
        match self {
            Self::Squad => icon::FLAG_CHECKERED,
            Self::Singleplayer => icon::USER,
            Self::Multiplayer => icon::USERS_THREE,
            Self::Stats => icon::CHART_LINE_UP,
            Self::Settings => icon::GEAR_SIX,
            Self::Quit => icon::SIGN_OUT,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Squad => "t",
            Self::Singleplayer => "p",
            Self::Multiplayer => "m",
            Self::Stats => "s",
            Self::Settings => ",",
            Self::Quit => "q",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum HomeFocus {
    Menu,
    Squad,
    /// The friends panel on the right.
    Friends,
}

/// Items of the top-right bar, left to right.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum SquadItem {
    /// The whole squad card: squad slots and your profile.
    Squad,
    Settings,
}

/// Big panel on the home screen. Leaderboards, news etc. will live here.
/// What the home friends panel shows.
pub(super) struct FriendsPanel {
    pub(super) offline_reason: Option<String>,
    /// Online friends, playing typefever first.
    pub(super) friends: Vec<online::Friend>,
    pub(super) offline: usize,
    pub(super) avatars: HashMap<u64, egui::TextureId>,
    pub(super) selected: Option<usize>,
    pub(super) invited: std::collections::HashSet<u64>,
    pub(super) my_lobby: Option<u64>,
}

/// Home, right side: friends playing typefever (join their squad) and
/// friends online (invite them). Returns the clicked friend.
pub(super) fn friends_panel(ui: &mut egui::Ui, pal: &Palette, p: &FriendsPanel, height: f32) -> Option<usize> {
    let mut clicked = None;
    let dim = pal.text_dim.color();
    widgets::card(pal).inner_margin(Margin::same(20)).show_glass(ui, |ui| {
        ui.set_min_size(Vec2::new(ui.available_width(), height - 40.0));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("{}  Friends", icon::USERS)).size(size::TITLE).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(if p.selected.is_some() { "esc  back" } else { "friends" }).size(size::CAPTION).color(dim));
                let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::hover());
                key_badge(ui.painter(), rect.right_center(), Align2::RIGHT_CENTER, "o", pal);
            });
        });
        ui.add_space(12.0);
        if let Some(why) = &p.offline_reason {
            ui.add_space(20.0);
            ui.label(egui::RichText::new(format!("{}  {why}.", icon::WIFI_SLASH)).size(size::BODY).color(dim));
            return;
        }
        if p.friends.is_empty() {
            ui.add_space(20.0);
            ui.label(egui::RichText::new("None of your Steam friends are online right now.").size(size::BODY).color(dim));
            return;
        }
        // Fill the card, leaving room for the offline count below.
        let list_h = (ui.available_height() - if p.offline > 0 { 34.0 } else { 0.0 }).max(120.0);
        // Scroll the keyboard selection into view when it moves.
        let moved_key = egui::Id::unique("friends_panel_sel");
        let moved = ui.data(|d| d.get_temp::<Option<usize>>(moved_key)) != Some(p.selected);
        ui.data_mut(|d| d.insert_temp(moved_key, p.selected));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(list_h)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin::same(4)).show(ui, |ui| {
                let playing = p.friends.iter().filter(|f| f.in_game).count();
                for (i, f) in p.friends.iter().enumerate() {
                    if i == 0 && playing > 0 {
                        widgets::section_label(ui, pal, icon::KEYBOARD, &format!("playing typefever · {playing}"));
                    }
                    if i == playing {
                        if playing > 0 {
                            ui.add_space(8.0);
                        }
                        widgets::section_label(ui, pal, icon::CIRCLE, &format!("online · {}", p.friends.len() - playing));
                    }
                    let selected = p.selected == Some(i);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
                    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                    let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("home_friend", f.id)), selected, 0.12);
                    widgets::highlight(ui.painter(), rect, 12.0, hover, t, pal);
                    let painter = ui.painter();
                    let av = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::splat(36.0));
                    match p.avatars.get(&f.id) {
                        Some(&tex) => widgets::avatar_image(painter, av, tex),
                        None => {
                            let initials: String = f.name.chars().take(2).collect::<String>().to_uppercase();
                            widgets::avatar(painter, av, &initials, pal, (f.id % 3) as usize);
                        }
                    }
                    // Status dot: playing in the accent, online in dim.
                    let dot = if f.in_game { pal.accent.color() } else { dim };
                    painter.circle(av.right_bottom() - Vec2::splat(2.0), 5.0, dot, Stroke::new(2.0, pal.card.color()));
                    let x = av.right() + 14.0;
                    painter.text(Pos2::new(x, rect.top() + 17.0), Align2::LEFT_CENTER, &f.name, FontId::proportional(size::LABEL), pal.text.color());
                    let status = match (&f.activity, f.in_game) {
                        (Some(a), _) => a.clone(),
                        (None, true) => "Playing typefever".into(),
                        (None, false) => "Online".into(),
                    };
                    painter.text(Pos2::new(x, rect.top() + 36.0), Align2::LEFT_CENTER, status, FontId::proportional(size::SMALL), dim);
                    let joinable = f.lobby.is_some() && f.lobby != p.my_lobby;
                    let action = if joinable {
                        "join"
                    } else if p.invited.contains(&f.id) {
                        "invited"
                    } else {
                        "invite"
                    };
                    let color = if joinable { pal.accent.color() } else { dim };
                    let right = rect.right_center() - Vec2::new(12.0, 0.0);
                    let label = painter.text(right, Align2::RIGHT_CENTER, action, FontId::proportional(size::SMALL), color);
                    if selected {
                        key_badge(painter, label.left_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, "enter", pal);
                    }
                    if selected && moved {
                        resp.scroll_to_me(None);
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        clicked = Some(i);
                    }
                    ui.add_space(2.0);
                }
            });
        });
        if p.offline > 0 {
            ui.add_space(8.0);
            let n = p.offline;
            ui.label(egui::RichText::new(if n == 1 { "1 friend offline".into() } else { format!("{n} friends offline") }).size(size::SMALL).color(dim));
        }
    });
    clicked
}
