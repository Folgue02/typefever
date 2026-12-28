//! Leaving and quitting: the confirmations.

use super::*;

impl TypeFever {
    /// Press-twice confirmation for leaving and quitting: the first press shows
    /// `prompt`, a second press of the same action within 2.5 s returns true.
    pub(super) fn confirm(&mut self, what: &'static str, prompt: &str, now: f64) -> bool {
        if self.armed.is_some_and(|(w, t)| w == what && now - t < CONFIRM_SECS) {
            self.armed = None;
            return true;
        }
        self.armed = Some((what, now));
        self.ui_sound(UiSound::Back, 0.9);
        self.toast(prompt, now);
        false
    }

    /// Leave the lobby or squad you're in: asks first, in a dialog.
    pub(super) fn ask_leave_lobby(&mut self, _now: f64) {
        let what = if self.in_custom_match() {
            "the match and the squad"
        } else if self.is_casual() {
            "the lobby"
        } else {
            "the squad"
        };
        self.ui_sound(UiSound::Select, 0.9);
        self.leave_dialog = Some(what);
    }

    /// The dialog said yes.
    fn leave_now(&mut self, now: f64) {
        self.leave_dialog = None;
        self.squad_open = false;
        self.custom_match = None;
        self.round_over_at = None;
        self.leave_lobby(now);
    }

    /// Keys while the leave dialog is open: enter or y leaves, esc or n stays.
    pub(super) fn leave_dialog_nav(&mut self, n: Nav, now: f64) {
        match n {
            Nav::Activate | Nav::Shortcut(egui::Key::Y, _) => self.leave_now(now),
            Nav::Back | Nav::Shortcut(egui::Key::N, _) => {
                self.leave_dialog = None;
                self.ui_sound(UiSound::Back, 1.0);
            }
            _ => {}
        }
    }

    pub(super) fn leave_dialog_ui(&mut self, ctx: &egui::Context, now: f64) {
        let Some(what) = self.leave_dialog else { return };
        let pal = self.pal().clone();
        let choice = std::cell::Cell::new(None);
        let title = format!("Leave {what}?");
        let closed = dialog(ctx, &pal, "leave", icon::SIGN_OUT, &title, 460.0, |ui| {
            let line = if self.is_casual() {
                "You can find a casual lobby again from Multiplayer."
            } else {
                "To race with them again, someone has to invite you back."
            };
            ui.label(egui::RichText::new(line).size(size::BODY).color(pal.text_dim.color()));
        }, |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, &pal, icon::SIGN_OUT, "Leave", "enter", true).clicked() {
                        choice.set(Some(true));
                    }
                    if action_button(ui, &pal, icon::X, "Stay", "esc", false).clicked() {
                        choice.set(Some(false));
                    }
                });
            });
        });
        match choice.get() {
            Some(true) => self.leave_now(now),
            Some(false) => {
                self.leave_dialog = None;
                self.ui_sound(UiSound::Back, 1.0);
            }
            None if closed => self.leave_dialog = None,
            None => {}
        }
    }

    /// Quit the game; asks first while you're in a lobby or racing online.
    pub(super) fn ask_quit(&mut self, ctx: &egui::Context, now: f64) {
        let busy = self.online.in_lobby() || self.racing_now();
        if !busy || self.confirm("quit", "Press again to quit typefever.", now) {
            self.ui_sound(UiSound::Back, 1.0);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
