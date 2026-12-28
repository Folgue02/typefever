//! The stats page around `StatsScreen`.

use super::*;
use super::my_races::ReplayFor;

impl TypeFever {
    pub(super) fn stats_screen(&mut self, ui: &mut egui::Ui, nav: &[Nav], now: f64) {
        let pal = self.pal().clone();
        if self.profile.name.is_empty() {
            self.refresh_profile();
            // Debug only: TYPEFEVER_DEV_SCREEN=compare shows the comparison view
            // against a made-up rival.
            if cfg!(debug_assertions) && std::env::var("TYPEFEVER_DEV_SCREEN").as_deref() == Ok("compare") {
                self.compare_with = Some(crate::profile::dev_rival(&self.profile));
            }
        }
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut out = self.stats_screen.handle(nav, &self.profile);
        let picture = |id: Option<u64>| id.and_then(|id| self.avatars.get(&id)).map(|t| t.id());
        let pictures = [picture(Some(self.online.me()).filter(|&id| id != 0)), picture(self.compare_id.filter(|_| self.compare_with.is_some()))];

        ui.add_space(12.0);
        let narrow = ui.available_width() < size::NARROW;
        let title = self.compare_with.as_ref().map_or("Stats".to_string(), |o| format!("You vs {}", o.name));
        let mut crumbs = vec![(icon::HOUSE, "Home")];
        if self.compare_with.is_some() {
            crumbs.push((icon::CHART_LINE_UP, "Stats"));
        }
        crumbs.push((icon::CHART_LINE_UP, title.as_str()));
        let status = crate::stats_screen::status_line(&self.profile);
        let (screen, profile) = (&mut self.stats_screen, &self.profile);
        let mut switched = false;
        let crumb = page_header(ui, &pal, &crumbs, &status, |ui| switched = screen.mode_switch(ui, &pal, profile, narrow));
        if switched {
            out.sounds.push(UiSound::Move);
        }
        match crumb {
            Some(0) => out.back = true,
            // "Stats" while comparing: just your own stats.
            Some(1) => out.compare = true,
            _ => {}
        }

        let comparing = self.compare_with.is_some();
        let bar = Bar {
            back: Some((icon::CARET_LEFT, "Home", "esc")),
            secondary: vec![
                (icon::DOWNLOAD_SIMPLE, "Export history", "s"),
                (icon::LIST, if self.stats_screen.showing_all() { "Latest races" } else { "All races" }, "a"),
            ],
            hints: vec![("q e", "mode"), ("j k", "race"), ("enter", "details")],
            // Narrow: the secondary buttons are icons only, and so is this,
            // or it covers them.
            primary: Some((icon::USERS, if narrow { "" } else if comparing { "Stop comparing" } else { "Compare" }, "/")),
            quiet_primary: true,
            ..Default::default()
        };
        let (screen, profile, other) = (&mut self.stats_screen, &self.profile, self.compare_with.as_ref());
        match page_with_bar(ui, &pal, &bar, |ui| screen.body(ui, &pal, profile, other, pictures, now_unix, &mut out)) {
            Some(BarHit::Back) => out.back = true,
            Some(BarHit::Secondary(0)) => out.export = true,
            Some(BarHit::Secondary(_)) => {
                screen.toggle_all();
                out.sounds.push(UiSound::Select);
            }
            Some(BarHit::Primary) => out.compare = true,
            None => {}
        }

        // Race details.
        if screen.details_open
            && let (Some((glyph, title)), Some((ts, number, recorded))) = (screen.details_title(profile), screen.details_race(profile, &self.replays))
        {
            let replays = &self.replays;
            let ctx = ui.ctx().clone();
            let closed = dialog(
                &ctx,
                &pal,
                "race_details",
                glyph,
                &title,
                560.0,
                |ui| screen.details_body(ui, &pal, profile, replays, now_unix),
                |ui| {
                    if recorded {
                        ui.add_space(12.0);
                        // Wraps: two buttons don't fit side by side on narrow windows.
                        ui.horizontal_wrapped(|ui| {
                            if action_button(ui, &pal, icon::FILM_STRIP, "Watch replay", "w", false).clicked() {
                                out.replay = Some((ts, number));
                            }
                            if action_button(ui, &pal, icon::GHOST, "Race this ghost", "g", false).clicked() {
                                out.ghost = Some(ts);
                            }
                        });
                    }
                },
            );
            if closed {
                screen.details_open = false;
            }
        }

        // Its replay, for the speed graph: asked for once each time it opens.
        let open = self.stats_screen.details_race(&self.profile, &self.replays).filter(|_| self.stats_screen.details_open).map(|(ts, ..)| ts);
        if open != self.details_asked {
            self.details_asked = open;
            if let Some(ts) = open {
                self.want_replay(ts, ReplayFor::Details);
            }
        }

        for s in out.sounds {
            self.ui_sound(s, 1.0);
        }
        if let Some(t) = out.toast {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&t, now);
        }
        if out.compare {
            if self.compare_with.take().is_some() {
                self.ui_sound(UiSound::Back, 0.9);
            } else {
                self.toast("To compare, open a friend's profile: from Home or your squad.", now);
            }
        }
        if out.export {
            self.export_history(now);
        }
        if out.replay.is_some() || out.ghost.is_some() {
            self.stats_screen.details_open = false;
        }
        if let Some((ts, number)) = out.replay {
            self.open_replay(ts, Some(number), now);
        }
        if let Some(ts) = out.ghost {
            if self.replays.has(ts) {
                self.ui_sound(UiSound::Select, 1.0);
            }
            self.start_ghost(ts, now);
        }
        if out.back {
            self.go_home(now);
        }
    }

    /// Works out your profile and weak keys from the history.
    pub(super) fn refresh_profile(&mut self) {
        self.profile = Profile::from_history(&self.username, &self.history);
        self.stats_screen.weak_keys = match self.dev_key_records() {
            Some(records) => crate::weak_keys::weak_keys(&records),
            None => crate::weak_keys::weak_keys(&self.history.records),
        };
    }

    /// Writes the race history as CSV to the Downloads folder (or the data folder).
    pub(super) fn export_history(&mut self, now: f64) {
        let dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
            .or_else(|| directories::ProjectDirs::from("", "", "typefever").map(|d| d.data_dir().to_path_buf()));
        let Some(dir) = dir else {
            self.toast("Couldn't find a folder to save to.", now);
            return;
        };
        let csv = Profile::history_csv(&self.history);
        match std::fs::create_dir_all(&dir).and_then(|()| crate::store::write_new(&dir, "typefever-history", "csv", csv.as_bytes())) {
            Ok(path) => {
                self.ui_sound(UiSound::Select, 1.0);
                self.toast(&format!("Saved to {}", path.display()), now);
            }
            Err(e) => self.toast(&format!("Couldn't save the history: {e}"), now),
        }
    }
}
