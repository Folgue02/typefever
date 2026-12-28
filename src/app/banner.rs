//! The stripe under the top bar that reminds you you're in a lobby, a
//! match or a search while you look at other screens.

use super::*;

/// What the banner says, and where clicking it (or ctrl+L) takes you.
pub(super) struct Banner {
    glyph: &'static str,
    text: String,
    target: Option<Screen>,
    /// Something to read once: x puts it away instead of leaving.
    notice: bool,
}

impl TypeFever {
    /// The banner for this frame, if one should show.
    pub(super) fn banner(&self, now: f64) -> Option<Banner> {
        // Screens that already show the lobby, match or race themselves.
        if self.squad_page_shown() || matches!(self.screen, Screen::Lobby | Screen::Racing | Screen::Custom) || (matches!(self.screen, Screen::Results(_)) && self.net.is_some()) {
            return None;
        }
        if self.online.busy() {
            return Some(Banner { glyph: icon::MAGNIFYING_GLASS, text: "Looking for a lobby…".into(), target: Some(Screen::Lobby), notice: false });
        }
        if !self.online.in_lobby() {
            let text = "Your races go to typefever's server, with every key you type in them".into();
            return self.server_notice().then_some(Banner { glyph: icon::CLOUD_ARROW_UP, text, target: Some(Screen::Settings), notice: true });
        }
        if self.is_casual() {
            let players = self.online.members().len();
            let text = if let Some((_, ends)) = &self.casual.ballot {
                format!("Casual lobby  ·  voting the next mode, {:.0} s left", (ends - now).max(0.0).ceil())
            } else if let Some(line) = self.casual_line(now) {
                format!("Casual lobby  ·  {line}")
            } else if players < 2 {
                "Casual lobby  ·  waiting for other racers".into()
            } else {
                format!("Casual lobby  ·  {players} racers")
            };
            return Some(Banner { glyph: icon::HANDSHAKE, text, target: Some(Screen::Lobby), notice: false });
        }
        if let Some(m) = self.custom_match.as_ref().filter(|m| !m.is_over()) {
            let [a, b] = m.score();
            let next = match self.round_over_at {
                Some(at) => format!("  ·  next round in {:.0} s", (custom::BREAK - (now - at)).max(0.0).ceil()),
                None => String::new(),
            };
            let text = format!("Custom match  ·  {} {a} – {b} {}{next}", custom::TEAMS[0], custom::TEAMS[1]);
            return Some(Banner { glyph: icon::SWORD, text, target: Some(Screen::Custom), notice: false });
        }
        if self.setup_is_open() {
            let text = format!("Custom match  ·  {} is picking teams", self.leader_name());
            return Some(Banner { glyph: icon::SWORD, text, target: Some(Screen::Custom), notice: false });
        }
        if self.in_squad() {
            let n = self.online.members().len();
            let who = if self.online.is_host() { "you start the races".to_string() } else { format!("{} starts the races", self.leader_name()) };
            return Some(Banner { glyph: icon::USERS_THREE, text: format!("In a squad of {n}  ·  {who}"), target: Some(Screen::Lobby), notice: false });
        }
        None
    }

    /// Draws the banner; returns true when it was clicked.
    pub(super) fn banner_ui(&mut self, ui: &mut egui::Ui, banner: &Banner, now: f64) -> bool {
        let pal = self.pal().clone();
        // A notice is read whole, on as many lines as it takes. Without the
        // open key where space is short: a click opens it too.
        let brief = banner.notice && ui.available_width() < size::NARROW;
        let notice = banner.notice.then(|| {
            let room = ui.available_width() - if brief { 110.0 } else { 220.0 };
            ui.painter().layout(banner.text.clone(), FontId::proportional(size::SMALL), pal.text.color(), room)
        });
        let height = notice.as_ref().map_or(34.0, |n| (n.size().y + 16.0).max(34.0));
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let painter = ui.painter();
        let pulse = 0.5 + 0.5 * ((now * 2.0).sin() as f32);
        let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
        painter.rect(rect, 10.0, pal.accent.alpha(0.10 + 0.06 * hover), Stroke::new(1.0, pal.accent.alpha(0.25 + 0.2 * pulse)), StrokeKind::Inside);
        let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(20.0));
        paint_icon(painter, icon_rect, banner.glyph, size::BODY + 2.0, pal.accent.color());
        // x leaves, ctrl l opens.
        let leave_cap = key_badge(painter, Pos2::new(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, "x", &pal);
        let leave = painter.text(Pos2::new(leave_cap.left() - 6.0, rect.center().y), Align2::RIGHT_CENTER, if banner.notice { "ok" } else { "leave" }, FontId::proportional(size::CAPTION), if banner.notice { pal.text_dim.color() } else { pal.error.color().lerp_to_gamma(pal.text.color(), 0.35) });
        let room_end = if brief {
            leave.left()
        } else {
            let badge = key_badge(painter, Pos2::new(leave.left() - 16.0, rect.center().y), Align2::RIGHT_CENTER, "ctrl l", &pal);
            painter.text(Pos2::new(badge.left() - 6.0, rect.center().y), Align2::RIGHT_CENTER, "open", FontId::proportional(size::CAPTION), pal.text_dim.color()).left()
        };
        let galley = notice.unwrap_or_else(|| {
            let room = room_end - icon_rect.right() - 20.0;
            widgets::elided(painter, &banner.text, FontId::proportional(size::BODY), pal.text.color(), room)
        });
        painter.galley(Pos2::new(icon_rect.right() + 10.0, rect.center().y - galley.size().y / 2.0), galley, pal.text.color());
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// Go to what the banner is about.
    pub(super) fn open_banner(&mut self, now: f64) {
        if let Some(Banner { target: Some(to), .. }) = self.banner(now) {
            self.ui_sound(UiSound::Select, 1.0);
            if matches!(to, Screen::Settings) {
                self.settings.server_notice_seen = true;
                self.navigate(to, Vec2::X, now);
                self.settings_screen.show_category(crate::settings_screen::PRIVACY);
                return;
            }
            if matches!(to, Screen::Lobby) {
                self.lobby_focus = 0;
            }
            self.navigate(to, Vec2::X, now);
        }
    }
}
