//! The connection to typefever's server: the dialog when the game opens, the
//! stripe while there's none, and trying again.

use super::*;
use crate::backend::asks::{Ask, NoAnswer};

/// Seconds before each new try; the last one repeats.
const RETRIES: [f64; 4] = [5.0, 10.0, 20.0, 30.0];
/// "Connecting" shows at least this long, so it doesn't just flash by.
const MIN_SHOWN: f64 = 0.8;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Link {
    /// The first try since the game opened.
    #[default]
    Connecting,
    Online,
    Offline,
}

#[derive(Default)]
pub(super) struct Connection {
    pub(super) link: Link,
    /// Why there's none.
    pub(super) why: String,
    /// Trying again by itself can help.
    pub(super) can_retry: bool,
    /// Your races have been loaded since the game opened.
    pub(super) loaded: bool,
    /// The dialog is open.
    pub(super) dialog: bool,
    /// Asking the server right now, and when that started.
    asking: bool,
    asked_at: f64,
    /// When the first try since the game opened started.
    opened_at: Option<f64>,
    failures: usize,
    retry_at: f64,
    /// Red in the background while the dialog says it failed, 0..1.
    pub(super) alarm: f32,
}

impl Connection {
    /// For test screens: connected, and nothing to do.
    pub(super) fn online() -> Self {
        Self { link: Link::Online, loaded: true, ..Default::default() }
    }

    pub(super) fn opening() -> Self {
        Self { dialog: true, can_retry: true, ..Default::default() }
    }

    fn offline(&mut self, why: String, can_retry: bool, now: f64) {
        self.link = Link::Offline;
        self.why = why;
        self.can_retry = can_retry;
        self.retry_at = now + RETRIES[self.failures.min(RETRIES.len() - 1)];
        self.failures += 1;
    }

    fn just_asked(&self, now: f64) -> bool {
        self.asking || now - self.asked_at < MIN_SHOWN
    }
}

impl TypeFever {
    /// Every frame: connects, and tries again when there's no connection.
    pub(super) fn connection_upkeep(&mut self, now: f64) {
        if self.test_screen || self.connection.link == Link::Online || self.connection.asking {
            return;
        }
        if let Some(why) = self.server_block() {
            if self.connection.link == Link::Connecting || self.connection.can_retry {
                // Deleting your account was your choice: nothing to warn about.
                self.connection.dialog &= !self.settings.account_deleted;
                self.connection.opened_at.get_or_insert(now);
                self.connection.offline(why, false, now);
            }
            return;
        }
        if self.connection.can_retry && now >= self.connection.retry_at {
            self.connect(now);
        }
    }

    fn connect(&mut self, now: f64) {
        if !self.connection.asking && self.backend.ask(Ask::Races) {
            self.connection.asking = true;
            self.connection.asked_at = now;
            self.connection.opened_at.get_or_insert(now);
        }
    }

    /// After the server was turned on again.
    pub(super) fn reconnect(&mut self, now: f64) {
        self.connection = Connection { can_retry: true, ..Default::default() };
        self.connect(now);
    }

    /// The answer to the question that makes the connection.
    pub(super) fn connection_answered(&mut self, trouble: Option<&NoAnswer>, now: f64) {
        let c = &mut self.connection;
        c.asking = false;
        match trouble {
            None => {
                let back = c.link == Link::Offline && !c.dialog;
                (c.link, c.loaded, c.failures) = (Link::Online, true, 0);
                if back && !matches!(self.screen, Screen::Racing) {
                    self.toast("Connected again: your races are being saved.", now);
                }
            }
            Some(NoAnswer::Offline) => c.offline("The server didn't answer".into(), true, now),
            Some(NoAnswer::Outdated) => c.offline("This version of typefever is too old: update it to play online".into(), false, now),
            Some(NoAnswer::Refused(code)) => {
                eprintln!("typefever: the server wouldn't give your races: {code}");
                c.offline("The server is having trouble".into(), true, now);
            }
        }
    }

    /// Something else found that the server can't be reached.
    pub(super) fn connection_lost(&mut self, now: f64) {
        if self.connection.link == Link::Online && !self.test_screen {
            self.connection.failures = 0;
            self.connection.offline("The server didn't answer".into(), true, now);
        }
    }

    /// Something else reached it.
    pub(super) fn connection_seen(&mut self) {
        if self.connection.link == Link::Offline && self.connection.can_retry {
            self.connection.retry_at = 0.0;
        }
    }

    // ---- the dialog

    /// What the dialog shows, if it's open: true once it has failed.
    pub(super) fn connection_dialog_shown(&self, now: f64) -> Option<bool> {
        let c = &self.connection;
        if !c.dialog || matches!(self.screen, Screen::Racing) {
            return None;
        }
        match c.link {
            _ if c.link == Link::Connecting || c.opened_at.is_some_and(|t| now - t < MIN_SHOWN) => Some(false),
            Link::Offline => Some(true),
            _ => None,
        }
    }

    pub(super) fn close_connection_dialog(&mut self) {
        self.connection.dialog = false;
        self.ui_sound(UiSound::Back, 1.0);
    }

    pub(super) fn connection_dialog(&mut self, ctx: &egui::Context, now: f64) {
        let Some(failed) = self.connection_dialog_shown(now) else {
            // Connected: it closes by itself.
            if self.connection.link == Link::Online {
                self.connection.dialog = false;
            }
            return;
        };
        let mut pal = self.pal().clone();
        let ok = std::cell::Cell::new(false);
        let closed = if failed {
            pal.accent = pal.error;
            let c = &self.connection;
            dialog(ctx, &pal, "connection", icon::WIFI_SLASH, "You're offline", 560.0, |ui| {
                ui.label(egui::RichText::new("Couldn't connect to online services.").size(size::BODY).color(pal.error.color()));
                ui.add_space(4.0);
                ui.label(egui::RichText::new(format!("{}.", c.why)).size(size::BODY).color(pal.text_dim.color()));
                ui.add_space(12.0);
                ui.label(egui::RichText::new("You can still play, but until you're connected:").size(size::BODY).color(pal.text.color()));
                ui.add_space(6.0);
                for (glyph, text) in [
                    (icon::FLOPPY_DISK, "Races you finish aren't saved. They're gone when you close typefever."),
                    (icon::CHART_LINE_UP, "Your stats, level and replays can't be loaded."),
                    (icon::RANKING, "The daily challenge and leaderboards are closed."),
                ] {
                    ui.horizontal_top(|ui| {
                        ui.label(egui::RichText::new(glyph).size(size::BODY).color(pal.text_dim.color()));
                        ui.add(egui::Label::new(egui::RichText::new(text).size(size::BODY).color(pal.text_dim.color())).wrap());
                    });
                    ui.add_space(4.0);
                }
                if c.can_retry {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("typefever keeps trying to connect.").size(size::SMALL).color(pal.text_dim.color()));
                }
            }, |ui| {
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ok.set(action_button(ui, &pal, icon::CHECK, "OK", "enter", true).clicked());
                });
            })
        } else {
            dialog(ctx, &pal, "connection", icon::WIFI_HIGH, "Connecting…", 560.0, |ui| {
                ui.add_space(10.0);
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(44.0).color(pal.accent.color()));
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("Connecting to online services").size(size::BODY).color(pal.text_dim.color()));
                });
                ui.add_space(6.0);
            }, |_| {})
        };
        if closed || ok.get() {
            self.close_connection_dialog();
        }
    }

    /// The colors behind everything: red while the dialog says there's no connection.
    pub(super) fn background_palette(&mut self, now: f64, dt: f32) -> Palette {
        let target = if self.connection_dialog_shown(now) == Some(true) { 1.0 } else { 0.0 };
        let c = &mut self.connection;
        c.alarm += (target - c.alarm) * (1.0 - (-dt * 5.0).exp());
        let mut pal = self.settings.palette.clone();
        if self.connection.alarm > 0.005 {
            let red = pal.error;
            pal.background = pal.background.mix(red, 0.14 * self.connection.alarm);
            pal.lines = pal.lines.map(|l| l.mix(red, self.connection.alarm));
        }
        pal
    }

    // ---- the stripe

    pub(super) fn offline_banner_shown(&self) -> bool {
        self.connection.link != Link::Online && !self.connection.dialog && !matches!(self.screen, Screen::Racing)
    }

    /// Click or ctrl+r on the stripe: try now, or say why that can't help.
    pub(super) fn retry_connection(&mut self, now: f64) {
        if !self.offline_banner_shown() {
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        if self.connection.can_retry {
            self.connect(now);
        } else if self.settings.account_deleted {
            self.settings_screen.show_category("Privacy");
            self.open_settings(now);
        } else {
            self.connection.dialog = true;
        }
    }

    /// Under the top bar; true when it was clicked.
    pub(super) fn offline_banner(&self, ui: &mut egui::Ui, now: f64) -> bool {
        let pal = self.pal();
        let c = &self.connection;
        let trying = c.just_asked(now) && c.can_retry;
        let narrow = ui.available_width() < 700.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
        let y = rect.center().y;
        ui.painter().rect(rect, 10.0, pal.error.alpha(0.12 + 0.06 * hover), Stroke::new(1.0, pal.error.alpha(0.45)), StrokeKind::Inside);
        let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 20.0, y), Vec2::splat(20.0));
        paint_icon(ui.painter(), icon_rect, icon::WIFI_SLASH, size::BODY + 2.0, pal.error.color());

        let mut right = rect.right() - 12.0;
        if trying {
            egui::Spinner::new().size(16.0).color(pal.text.color()).paint_at(ui, Rect::from_center_size(Pos2::new(right - 8.0, y), Vec2::splat(16.0)));
            right -= 24.0;
        } else {
            right = key_badge(ui.painter(), Pos2::new(right, y), Align2::RIGHT_CENTER, "ctrl r", pal).left() - 6.0;
        }
        let state = if trying {
            "connecting…".to_string()
        } else if c.can_retry {
            format!("{}{:.0} s", if narrow { "" } else { "trying again in " }, (c.retry_at - now).max(0.0).ceil())
        } else {
            "more".into()
        };
        let state = ui.painter().text(Pos2::new(right, y), Align2::RIGHT_CENTER, state, FontId::proportional(size::CAPTION), pal.text_dim.color());
        let text = if self.settings.account_deleted {
            "Account deleted: races aren't saved"
        } else if narrow {
            "Offline: races aren't saved"
        } else if c.loaded {
            "Not connected: races aren't being saved"
        } else {
            "Not connected: your stats aren't loaded, and races aren't saved"
        };
        let galley = widgets::elided(ui.painter(), text, FontId::proportional(size::BODY), pal.text.color(), (state.left() - icon_rect.right() - 20.0).max(0.0));
        ui.painter().galley(Pos2::new(icon_rect.right() + 10.0, y - galley.size().y / 2.0), galley, pal.text.color());
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}.", c.why)).clicked()
    }

    /// Test screens of the dialog and the stripe.
    pub(super) fn dev_connection(&mut self, which: &str) {
        self.connection = Connection { can_retry: true, dialog: which != "offline", ..Default::default() };
        if which != "connecting" {
            self.connection.asked_at = -10.0;
            self.connection.offline("The server didn't answer".into(), true, 0.0);
        }
    }
}
