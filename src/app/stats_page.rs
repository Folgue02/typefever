//! The stats page around `StatsScreen`.

use super::*;

impl TypeFever {
    pub(super) fn stats_screen(&mut self, ui: &mut egui::Ui, nav: &[Nav], now: f64) {
        let pal = self.pal().clone();
        if self.profile.name.is_empty() {
            self.profile = Profile::from_history(&self.username, &self.history);
            // Debug only: TYPEFEVER_DEV_SCREEN=compare shows the comparison view
            // against a made-up rival.
            if cfg!(debug_assertions) && std::env::var("TYPEFEVER_DEV_SCREEN").as_deref() == Ok("compare") {
                self.compare_with = Some(crate::profile::dev_rival(&self.profile));
            }
        }
        ui.add_space(12.0);
        let mut crumbs = vec![(icon::HOUSE, "Home"), (icon::CHART_LINE_UP, "Stats")];
        if let Some(o) = &self.compare_with {
            crumbs.push((icon::USER, o.name.as_str()));
        }
        if breadcrumbs(ui, &pal, &crumbs, "home") == Some(0) {
            self.go_home(now);
        }
        ui.add_space(20.0);
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let picture = |id: Option<u64>| id.and_then(|id| self.avatars.get(&id)).map(|t| t.id());
        let pictures = [picture(Some(self.online.me()).filter(|&id| id != 0)), picture(self.compare_id.filter(|_| self.compare_with.is_some()))];
        let out = self.stats_screen.ui(ui, &pal, &self.profile, self.compare_with.as_ref(), pictures, self.replays.timestamps(), nav, now_unix);
        for s in out.sounds {
            self.ui_sound(s, 1.0);
        }
        if let Some(t) = out.toast {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&t, now);
        }
        if out.export {
            self.export_history(now);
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

    /// Writes the race history as CSV to the Downloads folder (or the data folder).
    pub(super) fn export_history(&mut self, now: f64) {
        let dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
            .or_else(|| directories::ProjectDirs::from("", "", "typefever").map(|d| d.data_dir().to_path_buf()));
        let Some(dir) = dir else {
            self.toast("Couldn't find a folder to save to.", now);
            return;
        };
        let path = dir.join("typefever-history.csv");
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, Profile::history_csv(&self.history))) {
            Ok(()) => {
                self.ui_sound(UiSound::Select, 1.0);
                self.toast(&format!("Saved to {}", path.display()), now);
            }
            Err(e) => self.toast(&format!("Couldn't save the history: {e}"), now),
        }
    }
}
