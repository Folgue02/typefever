//! Your account on the server (Settings › Privacy): leaderboards,
//! saving a copy of your data, and deleting the account.

use super::*;
use crate::backend::asks::{Answer, Ask, NoAnswer};
use crate::settings_screen::{AccountAct, AccountView};

/// Typed to delete the account.
const WORD: &str = "delete";

#[derive(Default)]
pub(super) struct Account {
    /// Shown on leaderboards; None until the server says.
    pub(super) show: Option<bool>,
    waiting: bool,
    trouble: bool,
    /// What the server is doing for you.
    busy: Option<AccountAct>,
    /// The delete dialog is open, with this much of the word typed.
    pub(super) deleting: Option<String>,
    /// Test screens: act as if there were a server.
    pub(super) demo: bool,
}

impl TypeFever {
    /// Why nothing that needs the server works, if it doesn't.
    pub(super) fn server_block(&self) -> Option<String> {
        if self.backend.is_on() || self.account.demo {
            return None;
        }
        Some(if let Some(why) = self.online.unavailable() {
            why.into()
        } else if self.settings.account_deleted {
            "You deleted your account. Start a new one in Settings › Privacy".into()
        } else {
            "typefever's server isn't open yet".into()
        })
    }

    /// After deleting yours: races are sent again, and make a new one.
    fn start_account(&mut self, now: f64) {
        self.settings.account_deleted = false;
        if !self.test_screen {
            self.backend = Backend::start(self.online.me());
        }
        self.refresh_account();
        self.ui_sound(UiSound::Select, 1.0);
        self.toast("Your races are sent again, to a new account.", now);
    }

    /// Home says once that races are sent, until you've read it.
    pub(super) fn server_notice(&self) -> bool {
        matches!(self.screen, Screen::Home) && !self.settings.server_notice_seen && self.server_block().is_none()
    }

    pub(super) fn dismiss_notice(&mut self) {
        self.settings.server_notice_seen = true;
        self.ui_sound(UiSound::Back, 1.0);
    }

    pub(super) fn refresh_account(&mut self) {
        if !self.account.waiting && self.backend.ask(Ask::Me) {
            self.account.waiting = true;
        }
    }

    pub(super) fn account_view(&self) -> AccountView {
        let a = &self.account;
        AccountView { closed: self.server_block().is_some(), show: a.show, trouble: a.trouble, busy: a.busy, deleted: self.settings.account_deleted }
    }

    pub(super) fn account_act(&mut self, act: AccountAct, now: f64) {
        if act == AccountAct::Delete && self.settings.account_deleted && self.online.unavailable().is_none() {
            self.start_account(now);
            return;
        }
        let refuse = if let Some(why) = self.server_block() {
            Some(format!("{why}."))
        } else if self.account.busy.is_some() {
            Some("One moment, the server is still working on the last thing.".into())
        } else {
            None
        };
        if let Some(why) = refuse {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&why, now);
            return;
        }
        match act {
            AccountAct::ToggleShow => {
                let Some(show) = self.account.show else {
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("Asking the server again.", now);
                    self.account.trouble = false;
                    self.refresh_account();
                    return;
                };
                self.ui_sound(UiSound::Adjust, 1.0);
                if self.backend.ask(Ask::ShowOnBoards(!show)) {
                    // Shown at once; put back if the server says no.
                    self.account.show = Some(!show);
                    self.account.busy = Some(act);
                }
            }
            AccountAct::Export => {
                self.ui_sound(UiSound::Select, 1.0);
                if self.backend.ask(Ask::Export) {
                    self.account.busy = Some(act);
                }
            }
            AccountAct::Delete => {
                self.ui_sound(UiSound::Select, 0.9);
                self.account.deleting = Some(String::new());
            }
        }
    }

    pub(super) fn account_answered(&mut self, ask: &Ask, answer: Result<Answer, NoAnswer>, now: f64) {
        if *ask == Ask::Me {
            self.account.waiting = false;
        } else {
            self.account.busy = None;
        }
        self.account.trouble = answer.is_err();
        match (ask, answer) {
            // An answer from before you changed it is out of date.
            (Ask::Me, Ok(Answer::Me(me))) if self.account.busy != Some(AccountAct::ToggleShow) => {
                self.account.show = Some(me.show_on_leaderboards);
            }
            (Ask::Me, _) => {}
            (Ask::ShowOnBoards(show), Ok(_)) => {
                self.toast(if *show { "You're on the leaderboards." } else { "You're off the leaderboards, and others can't watch your runs." }, now);
            }
            (Ask::ShowOnBoards(show), Err(why)) => {
                self.account.show = Some(!show);
                self.account_trouble(&why, now);
                // It may have got there, with only the answer lost.
                self.refresh_account();
            }
            (Ask::Export, Ok(Answer::Export(json))) => self.save_export(&json, now),
            (Ask::DeleteAccount, Ok(_)) => self.account_deleted(now),
            (_, Err(why)) => self.account_trouble(&why, now),
            _ => {}
        }
    }

    fn account_trouble(&mut self, why: &NoAnswer, now: f64) {
        self.ui_sound(UiSound::Back, 0.9);
        self.toast(
            match why {
                NoAnswer::Offline => "No answer from the server. Try again in a moment.",
                NoAnswer::Outdated => "Update typefever first: this version is too old for the server.",
                NoAnswer::Refused(_) => "The server wouldn't do that. Try again later.",
            },
            now,
        );
    }

    fn save_export(&mut self, json: &str, now: f64) {
        let dirs = directories::UserDirs::new();
        let dir = dirs.as_ref().map(|d| d.download_dir().filter(|p| p.is_dir()).unwrap_or(d.home_dir()));
        let saved = dir.ok_or_else(|| std::io::Error::other("no home folder")).and_then(|d| crate::store::write_new(d, "typefever-data", "json", json.as_bytes()));
        match saved {
            Ok(path) => {
                self.ui_sound(UiSound::Select, 1.1);
                self.toast(&format!("Saved to {}", path.display()), now);
            }
            Err(e) => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast(&format!("Couldn't save the file: {e}."), now);
            }
        }
    }

    /// Any race sent from here on would make a new account, so that stops too.
    fn account_deleted(&mut self, now: f64) {
        self.backend = Backend::default();
        self.settings.account_deleted = true;
        let mut unsaved = None;
        // At once: closing the game now mustn't bring it back.
        if !self.test_screen {
            // Closing with it unsaved would send races again, to a new account.
            unsaved = self.settings.save().err();
            self.saved_settings = self.settings.clone();
        }
        self.challenge = Default::default();
        self.account = Account::default();
        self.ui_sound(UiSound::Back, 1.0);
        match unsaved {
            Some(e) => self.toast(&format!("Your account is deleted, but that couldn't be saved on this computer: {e}. Races may be sent again next time."), now),
            None => self.toast("Your account is deleted, and your races are no longer sent.", now),
        }
    }

    // ---- the delete dialog

    pub(super) fn delete_input(&mut self, ctx: &egui::Context, now: f64) {
        for event in ctx.input(|i| i.events.clone()) {
            let Some(typed) = &mut self.account.deleting else { return };
            match event {
                egui::Event::Text(text) => {
                    for c in text.chars().map(|c| c.to_ascii_lowercase()) {
                        if WORD.chars().nth(typed.chars().count()) == Some(c) {
                            typed.push(c);
                        }
                    }
                }
                egui::Event::Key { key: egui::Key::Backspace, pressed: true, .. } => {
                    typed.pop();
                }
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => self.close_delete(),
                egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, .. } => self.delete_account(now),
                _ => {}
            }
        }
    }

    fn close_delete(&mut self) {
        self.account.deleting = None;
        self.ui_sound(UiSound::Back, 1.0);
    }

    fn delete_account(&mut self, now: f64) {
        if self.account.deleting.as_deref() != Some(WORD) {
            self.ui_sound(UiSound::Back, 0.9);
            return;
        }
        self.account.deleting = None;
        self.ui_sound(UiSound::Select, 0.9);
        if self.backend.ask(Ask::DeleteAccount) {
            self.account.busy = Some(AccountAct::Delete);
            self.toast("Deleting your account…", now);
        }
    }

    pub(super) fn delete_dialog(&mut self, ctx: &egui::Context, now: f64) {
        let Some(typed) = self.account.deleting.clone() else { return };
        let pal = self.pal().clone();
        let choice = std::cell::Cell::new(None);
        let ready = typed == WORD;
        let closed = dialog(ctx, &pal, "delete_account", icon::TRASH, "Delete your account?", 520.0, |ui| {
            let line = |ui: &mut egui::Ui, text: &str| {
                ui.label(egui::RichText::new(text).size(size::BODY).color(pal.text_dim.color()));
                ui.add_space(6.0);
            };
            line(ui, "Your races, replays, leaderboard places and rating on typefever's server are deleted. Nobody can bring them back.");
            line(ui, "The races and stats on this computer stay. New races aren't sent until you start a new account.");
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Type the word to go on:").size(size::BODY).color(pal.text.color()));
            ui.add_space(4.0);
            let mut job = LayoutJob::default();
            let font = |color| egui::TextFormat { font_id: FontId::monospace(size::PAGE_TITLE), color, ..Default::default() };
            job.append(&typed, 0.0, font(pal.error.color()));
            job.append(&WORD[typed.len()..], 0.0, font(pal.text_dim.alpha(0.6)));
            ui.label(job);
        }, |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, &pal, icon::X, "Keep it", "esc", true).clicked() {
                        choice.set(Some(false));
                    }
                    ui.add_enabled_ui(ready, |ui| {
                        if action_button(ui, &pal, icon::TRASH, "Delete for good", "enter", false).clicked() {
                            choice.set(Some(true));
                        }
                    });
                });
            });
        });
        match choice.get() {
            Some(true) => self.delete_account(now),
            Some(false) => self.close_delete(),
            None if closed => self.close_delete(),
            None => {}
        }
    }
}
