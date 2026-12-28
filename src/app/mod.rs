//! The app: screens, navigation between them and the state they share.
//! Each screen lives in its own module below; they all add methods to
//! `TypeFever`.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
    text::CCursor, text::LayoutJob,
};
use egui_phosphor::bold as icon;
use egui_plot::PlotPoints;

use crate::background;
use crate::casual;
use crate::custom;
use crate::fonts::{self, FontLibrary};
use crate::history::{History, RaceRecord};
use crate::modes::{Entry, GameMode, Group};
use crate::nav::{self, Nav};
use crate::online::{self, Event, Finish, Msg, Online, Visibility};
use crate::profile::Profile;
use crate::race::{Keystroke, Race, RaceResult, Sample};
use crate::ranking::{ordinal, rank, Standing};
use crate::backend::{self, Backend};
use crate::recap::{Gap, Recap};
use crate::replay::{Playhead, Replay, ReplayStore};
use crate::settings::{CaretStyle, FontSettings, Palette, Settings};
use crate::settings_screen::SettingsScreen;
use crate::sound::{Sfx, UiSound};
use crate::stats_screen::StatsScreen;
use crate::widgets::{self, ease_in, ease_out, key_badge, paint_icon, size};

mod banner;
mod casual_lobby;
mod custom_match;
mod daily_page;
mod dev;
mod home;
mod kit;
mod net;
mod online_results;
mod passage;
mod play;
mod racing;
mod replay_view;
mod results;
mod squad;
mod stats_page;
mod today;

use casual_lobby::*;
use custom_match::*;
use home::*;
use kit::*;
use net::*;
use online_results::*;
use racing::*;
use replay_view::*;

const CONTENT_WIDTH: f32 = 780.0;
/// How long a first \"leave\" / \"quit\" press waits for the second.
const CONFIRM_SECS: f64 = 2.5;
/// Max width of menu pages (Play, Stats, Settings), so their breadcrumbs line up.
const PAGE_WIDTH: f32 = 1240.0;
/// Below this content width the home screen stacks vertically.
const STACK_BELOW: f32 = 860.0;
const TRANSITION_OUT: f64 = 0.12;
const TRANSITION_IN: f64 = 0.30;
const SLIDE: f32 = 48.0;
/// Seconds after a race ends during which the results screen ignores input.
const RESULTS_LOCK: f64 = 1.0;
/// Length of the XP bar filling up on the results screen.
const XP_ANIM: f64 = 1.6;

#[derive(Clone)]
enum Screen {
    Home,
    /// Play menu: pick a category, then a mode.
    Play,
    Racing,
    Results(RaceResult),
    Stats,
    Settings,
    /// Watching a recorded race.
    Replay,
    /// Your online lobby (squad): who's in, the mode, invites.
    Lobby,
    /// Custom match setup: teams, mode and rounds.
    Custom,
    /// The daily challenge and its leaderboard.
    Daily,
}

impl Screen {
    fn is(&self, other: &Screen) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// Screen change in progress: the old screen slides out, then `to` slides in.
struct Transition {
    to: Screen,
    started: f64,
    dir: Vec2,
}

pub struct TypeFever {
    passages: Vec<String>,
    passage: usize,
    race: Race,
    screen: Screen,
    transition: Option<Transition>,
    /// Direction the current screen slid in from.
    enter_dir: Vec2,
    /// Time the current screen was entered.
    screen_since: f64,
    history: History,
    /// Time of the last wrong keystroke, for the flash on the text card.
    last_error_at: f64,
    /// Whether your letters look like Caps Lock is on.
    caps: crate::typing::CapsWatch,
    username: String,

    home_focus: HomeFocus,
    /// Play screen: the menus opened, from Singleplayer / Multiplayer down.
    play_path: Vec<Group>,
    /// Selected entry in the deepest open menu.
    play_selected: usize,
    /// When the Play screen's level last changed, for its small slide.
    play_page_since: f64,
    /// +1 when the last change went deeper, -1 when it went back.
    play_dir: f32,
    /// Experience before and after the race shown on the results screen.
    results_xp: (f64, f64),
    /// What the last race meant, for its results.
    recap: Recap,
    /// Sounds the results still have to play, and when.
    fanfare: Vec<(f64, UiSound)>,
    /// Mode of the current / last race.
    mode: GameMode,
    /// Text of the current race, kept for "retry".
    race_text: String,
    menu_selected: usize,
    squad_selected: usize,
    /// Squad items shown at the current window width.
    squad_items: Vec<SquadItem>,
    settings_screen: SettingsScreen,
    stats_screen: StatsScreen,
    /// Your profile as the stats page shows it; rebuilt when the page opens.
    profile: Profile,
    /// Someone to compare against on the stats page.
    compare_with: Option<Profile>,
    replays: ReplayStore,
    /// The recorded run you're racing against, in a ghost race.
    ghost: Option<GhostRun>,
    /// The replay being watched.
    replay_view: Option<ReplayView>,
    /// Replay of the race on the results screen, if it was saved.
    results_replay: Option<u64>,
    /// Multiplayer results: round in view, selected player, details dialog.
    results_view: ResultsView,
    /// Each online round's finishes, for player details.
    round_log: Vec<RoundLog>,
    toast: Option<(String, f64)>,

    /// Steam: lobby, invites and race messages.
    online: Online,
    /// Uploads finished races, when there's a server.
    backend: Backend,
    /// The daily challenge, as the server told it.
    challenge: crate::challenge::Challenge,
    /// Selected row of its leaderboard.
    daily_sel: usize,
    /// The run on it you asked to watch, until its replay arrives.
    daily_watch: Option<String>,
    /// The online race being run, or just finished.
    net: Option<NetRace>,
    /// Steam avatars by player id, and when each was last asked for.
    avatars: HashMap<u64, egui::TextureHandle>,
    avatar_asked: HashMap<u64, f64>,
    /// Focused button on the lobby screen.
    lobby_focus: usize,
    /// Lobby code being typed, while the code box is open.
    code_entry: Option<String>,
    /// Public lobbies: when the host's game starts the next race by itself.
    auto_start_at: Option<f64>,
    /// Text to put on the clipboard this frame.
    copy_text: Option<String>,
    /// Told the squad you're in a solo race.
    solo_busy: bool,
    /// Selected row of the home friends panel.
    friends_sel: usize,
    /// Activity last shown to friends.
    activity_sent: String,
    /// The custom match being played, with its rounds so far.
    custom_match: Option<custom::Match>,
    /// When the last round's result came in (the scoreboard break).
    round_over_at: Option<f64>,
    /// A leave/quit waiting for its second press: what, and when it was asked.
    armed: Option<(&'static str, f64)>,
    /// Selected player on the custom match screen.
    custom_sel: usize,
    /// Team the selection is in (it may be empty).
    custom_team: u8,
    /// Match settings dialog on the custom setup page (leader).
    match_dialog: Option<custom_match::MatchDraft>,
    /// Asking "leave?" (x): what you'd leave, e.g. "the lobby".
    leave_dialog: Option<&'static str>,
    /// Casual lobby state (votes, rounds, chat).
    casual: CasualLobby,
    /// Level and progress (in %) last told to the squad.
    level_sent: Option<(u32, u32, u32)>,
    /// Squad dialog over the current screen: open, and the selected row
    /// (members, then the invite slot).
    squad_open: bool,
    squad_sel: usize,
    /// Profile asked for (player, when), to show on the stats page.
    profile_wanted: Option<(u64, f64)>,
    /// The leader's custom match setup was open last frame (lobby value
    /// `setup`): members are brought in when it opens.
    setup_open: bool,
    /// Profile the stats page compares with when it next opens.
    next_compare: Option<Profile>,
    /// Steam id of `next_compare` / `compare_with`, for their picture.
    next_compare_id: Option<u64>,
    compare_id: Option<u64>,
    /// First press of kick (player, when); a second press within 3 s kicks.
    kick_armed: Option<(u64, f64)>,
    /// The squad dialog's invite list: open, selected row, friends
    /// (refreshed every few seconds) and who was invited.
    invite_open: bool,
    invite_sel: usize,
    friends: Vec<online::Friend>,
    friends_at: f64,
    invited: std::collections::HashSet<u64>,

    settings: Settings,
    saved_settings: Settings,
    settings_changed_at: Option<f64>,
    applied_palette: Option<Palette>,
    applied_fonts: Option<FontSettings>,

    font_library: FontLibrary,
    sfx: Sfx,
    bg_phase: f32,
    bg_calm: f32,
}

impl TypeFever {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let passages: Vec<String> = include_str!("../../assets/passages.txt")
            .split("\n\n")
            .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|p| !p.is_empty())
            .collect();
        let passage = rand::random_range(0..passages.len());
        let (settings, settings_notice) = Settings::load_with_notice();
        let username = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .ok()
            .filter(|u| !u.is_empty())
            .map(|u| {
                let mut c = u.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or(u)
            })
            .unwrap_or_else(|| "Player".into());
        // Debug builds can start on a given screen, for screenshots and testing:
        // TYPEFEVER_DEV_SCREEN=race|stats|settings|modes
        let dev_screen = std::env::var("TYPEFEVER_DEV_SCREEN").ok().filter(|_| cfg!(debug_assertions));
        let screen = match dev_screen.as_deref() {
            Some("race") => Screen::Racing,
            Some("play" | "modes" | "multiplayer") => Screen::Play,
            Some("stats" | "compare" | "stats-race" | "stats-new") => Screen::Stats,
            Some("settings" | "settings-goals") => Screen::Settings,
            Some("lobby" | "invite" | "casual" | "casual-solo" | "casual-leave") => Screen::Lobby,
            Some("squad" | "squad-home" | "home-friends") => Screen::Home,
            Some("squad-play" | "squad-multiplayer" | "solo-squad-menu") => Screen::Play,
            Some("custom" | "custom-settings") => Screen::Custom,
            Some("custom-results" | "custom-details") => Screen::Results(crate::race::RaceResult {
                wpm: 104.0,
                accuracy: 0.968,
                seconds: 36.0,
                errors: 2,
                samples: Vec::new(),
                missed: Default::default(),
                inputs: Vec::new(),
            }),
            // A made-up result, kept in memory only: nothing is saved.
            Some("results" | "results-goal") => Screen::Results(crate::race::RaceResult {
                wpm: 96.0,
                accuracy: 0.972,
                seconds: 38.0,
                errors: 3,
                samples: Vec::new(),
                missed: Default::default(),
                inputs: Vec::new(),
            }),
            _ => Screen::Home,
        };
        let mut history = History::load();
        let file_notice = history.take_notice().or(settings_notice);
        // Test screens never go online; the lobby ones get a made-up lobby.
        let online = match dev_screen.as_deref() {
            Some("lobby" | "online" | "invite" | "squad" | "squad-home" | "home-friends" | "squad-play" | "squad-multiplayer" | "custom" | "custom-settings" | "custom-race" | "custom-results" | "custom-details" | "casual" | "casual-solo" | "casual-leave" | "casual-home" | "casual-results") => {
                Online::fake(&username)
            }
            Some(_) => Online::offline("Online play is off on test screens"),
            None if std::env::var_os("TYPEFEVER_NO_STEAM").is_some() => Online::offline("Online play is turned off (TYPEFEVER_NO_STEAM)"),
            None => Online::start(),
        };
        // Test screens never upload anything.
        let backend = if dev_screen.is_some() { Backend::default() } else { Backend::start(online.me()) };
        let username = online.my_name().unwrap_or(username);
        let results_xp = if matches!(dev_screen.as_deref(), Some("results" | "results-goal")) {
            let xp = history.xp();
            (xp - 300.0, xp)
        } else {
            (0.0, 0.0)
        };
        cc_zoom_setup(&_cc.egui_ctx);
        let mut app = Self {
            race: Race::new(&passages[passage]),
            race_text: passages[passage].clone(),
            passages,
            passage,
            screen,
            transition: None,
            enter_dir: Vec2::ZERO,
            screen_since: 0.0,
            history,
            last_error_at: f64::NEG_INFINITY,
            caps: Default::default(),
            username,
            home_focus: HomeFocus::Menu,
            play_path: match dev_screen.as_deref() {
                Some("multiplayer") => vec![Group::Multiplayer],
                Some("squad-play" | "solo-squad-menu") => vec![Group::Squad],
                Some("squad-multiplayer") => vec![Group::Multiplayer],
                Some("play" | "modes") => vec![Group::Singleplayer],
                _ => Vec::new(),
            },
            play_selected: 0,
            play_dir: 1.0,
            results_xp,
            recap: Recap::default(),
            fanfare: Vec::new(),
            play_page_since: 0.0,
            mode: GameMode::Classic,
            menu_selected: 0,
            squad_selected: 0,
            squad_items: Vec::new(),
            settings_screen: SettingsScreen::new(),
            stats_screen: StatsScreen::default(),
            profile: Profile::default(),
            compare_with: None,
            replays: ReplayStore::load(),
            ghost: None,
            replay_view: None,
            results_replay: None,
            results_view: ResultsView::default(),
            round_log: Vec::new(),
            toast: None,
            online,
            backend,
            challenge: Default::default(),
            daily_sel: 0,
            daily_watch: None,
            net: None,
            avatars: HashMap::new(),
            avatar_asked: HashMap::new(),
            lobby_focus: 0,
            code_entry: None,
            auto_start_at: None,
            copy_text: None,
            solo_busy: false,
            friends_sel: 0,
            activity_sent: String::new(),
            custom_match: None,
            round_over_at: None,
            armed: None,
            custom_sel: 0,
            custom_team: 0,
            match_dialog: None,
            leave_dialog: None,
            casual: CasualLobby::default(),
            level_sent: None,
            squad_open: false,
            squad_sel: 0,
            profile_wanted: None,
            setup_open: false,
            next_compare: None,
            next_compare_id: None,
            compare_id: None,
            kick_armed: None,
            invite_open: false,
            invite_sel: 0,
            friends: Vec::new(),
            friends_at: f64::NEG_INFINITY,
            invited: Default::default(),
            saved_settings: settings.clone(),
            settings,
            settings_changed_at: None,
            applied_palette: None,
            applied_fonts: None,
            font_library: FontLibrary::load(),
            sfx: Sfx::new(),
            bg_phase: rand::random_range(0.0..1000.0),
            bg_calm: 1.0,
        };
        app.dev_setup(dev_screen.as_deref());
        if let Some(n) = file_notice {
            app.toast(&n, 0.0);
        }
        app
    }

    fn pal(&self) -> &Palette {
        &self.settings.palette
    }

    /// Go to `to`. `dir` is where the new screen comes from (+x = from the right).
    fn navigate(&mut self, to: Screen, dir: Vec2, now: f64) {
        if matches!(to, Screen::Settings) {
            self.settings_screen.on_open();
        }
        // Coming back from a replay keeps the page as it was.
        if matches!(to, Screen::Stats) && !matches!(self.screen, Screen::Replay) {
            self.stats_screen.on_open();
            self.refresh_profile();
            self.compare_with = self.next_compare.take();
            self.compare_id = self.next_compare_id.take();
        }
        // Races start instantly so the first keystrokes are never lost.
        if self.settings.reduce_motion || matches!(to, Screen::Racing) || self.screen.is(&to) {
            self.set_screen(to, dir, now);
        } else {
            self.transition = Some(Transition { to, started: now, dir });
        }
    }

    fn set_screen(&mut self, to: Screen, dir: Vec2, now: f64) {
        self.screen = to;
        self.enter_dir = dir;
        self.screen_since = now;
        self.transition = None;
    }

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
    fn leave_dialog_nav(&mut self, n: Nav, now: f64) {
        match n {
            Nav::Activate | Nav::Shortcut(egui::Key::Y, _) => self.leave_now(now),
            Nav::Back | Nav::Shortcut(egui::Key::N, _) => {
                self.leave_dialog = None;
                self.ui_sound(UiSound::Back, 1.0);
            }
            _ => {}
        }
    }

    fn leave_dialog_ui(&mut self, ctx: &egui::Context, now: f64) {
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

    fn go_home(&mut self, now: f64) {
        self.ui_sound(UiSound::Back, 1.0);
        self.navigate(Screen::Home, -Vec2::X, now);
    }

    fn open_settings(&mut self, now: f64) {
        if !matches!(self.screen, Screen::Settings) {
            self.ui_sound(UiSound::Select, 1.0);
            self.navigate(Screen::Settings, Vec2::X, now);
        }
    }

    fn change_ui_scale(&mut self, scale: f32, now: f64) {
        let scale = (scale * 20.0).round() / 20.0;
        let scale = scale.clamp(crate::settings::UI_SCALE_MIN, crate::settings::UI_SCALE_MAX);
        if scale != self.settings.ui_scale {
            self.settings.ui_scale = scale;
            self.ui_sound(UiSound::Adjust, 1.0);
        }
        self.toast(&format!("Interface scale {:.0}%", scale * 100.0), now);
    }

    fn racing_now(&self) -> bool {
        matches!(self.screen, Screen::Racing) && self.race.has_started() && !self.race.is_finished()
    }

    fn ui_sound(&mut self, sound: UiSound, pitch: f64) {
        let s = &self.settings.sound;
        if s.ui_sounds {
            self.sfx.ui(sound, s.ui_volume, pitch);
        }
    }

    fn toast(&mut self, text: &str, now: f64) {
        self.toast = Some((text.to_string(), now));
    }

    fn handle_input(&mut self, ctx: &egui::Context, now: f64) -> Vec<Nav> {
        // Global shortcuts.
        let (open_settings, open_lobby, quit, zoom) = ctx.input_mut(|i| {
            let cmd = egui::Modifiers::COMMAND;
            let zoom = if i.consume_key(cmd, egui::Key::Plus)
                || i.consume_key(cmd, egui::Key::Equals)
                || i.consume_key(cmd | egui::Modifiers::SHIFT, egui::Key::Equals)
            {
                Some(1)
            } else if i.consume_key(cmd, egui::Key::Minus) {
                Some(-1)
            } else if i.consume_key(cmd, egui::Key::Num0) {
                Some(0)
            } else {
                None
            };
            (
                i.consume_key(cmd, egui::Key::Comma),
                i.consume_key(cmd, egui::Key::L),
                i.consume_key(cmd, egui::Key::Q),
                zoom,
            )
        });
        match zoom {
            Some(0) => self.change_ui_scale(1.0, now),
            Some(d) => self.change_ui_scale(self.settings.ui_scale + 0.1 * d as f32, now),
            None => {}
        }
        if quit {
            self.ask_quit(ctx, now);
        }
        if open_lobby && !matches!(self.screen, Screen::Racing) {
            self.open_banner(now);
        }
        if open_settings && !matches!(self.screen, Screen::Racing) {
            self.open_settings(now);
        }
        if self.transition.is_some() {
            return Vec::new();
        }

        if matches!(self.screen, Screen::Racing) {
            self.race_input(ctx, now);
            return Vec::new();
        }

        let navs = nav::collect(ctx);
        if self.leave_dialog.is_some() {
            for n in navs {
                self.leave_dialog_nav(n, now);
            }
            return Vec::new();
        }
        if self.squad_page_shown() {
            for n in navs {
                self.squad_nav(n, now);
            }
            return Vec::new();
        }
        if matches!(self.screen, Screen::Settings | Screen::Stats) {
            // These screens handle their own navigation while drawing.
            return navs;
        }
        for n in navs {
            match self.screen {
                Screen::Home => self.home_nav(n, ctx, now),
                Screen::Play => self.play_nav(n, now),
                // Ignore input right after a race ends, so keys still being
                // pressed (a last backspace, a stray enter) don't leave the results.
                Screen::Results(_) if now - self.screen_since < RESULTS_LOCK => {}
                // Custom match results have their own keys. Backspace goes back
                // like Esc everywhere; the lock above covers a last stray one.
                Screen::Results(_) if self.custom_results_shown() || self.standings_shown() => self.online_results_nav(n, now),
                Screen::Results(_) => match n {
                    Nav::Activate => self.results_action(0, now),
                    Nav::Shortcut(egui::Key::G, _) if self.net.is_none() => self.race_own_ghost(now),
                    Nav::Shortcut(egui::Key::E, _) if self.in_custom_match() && self.online.is_host() => self.results_action(1, now),
                    Nav::Shortcut(egui::Key::R, _) if self.in_custom_match() && self.custom_match.as_ref().is_some_and(|m| !m.is_over()) => {}
                    Nav::Shortcut(egui::Key::R, _) if !self.is_casual() => self.results_action(1, now),
                    Nav::Shortcut(egui::Key::X, _) if self.is_casual() => self.results_action(1, now),
                    Nav::Shortcut(egui::Key::W, _) => self.results_action(2, now),
                    Nav::Shortcut(egui::Key::X, _) if self.in_custom_match() => self.leave_custom_match(now),
                    // Casual rounds: Esc goes back to the lobby, not out of it.
                    Nav::Back if self.is_casual() && self.net.as_ref().is_some_and(|n| n.set.is_some()) => self.results_action(0, now),
                    Nav::Back => self.go_home(now),
                    _ => {}
                },
                Screen::Replay => self.replay_nav(n, now),
                Screen::Lobby if self.is_casual() => self.casual_nav(n, now),
                Screen::Lobby => self.lobby_nav(n, now),
                Screen::Custom => self.custom_nav(n, now),
                Screen::Daily => self.daily_nav(n, now),
                Screen::Racing | Screen::Settings | Screen::Stats => {}
            }
        }
        Vec::new()
    }

    /// Apply palette / font changes and save settings shortly after edits.
    fn sync_settings(&mut self, ctx: &egui::Context, now: f64, closing: bool) {
        if self.applied_palette.as_ref() != Some(&self.settings.palette) {
            apply_style(ctx, &self.settings.palette);
            self.applied_palette = Some(self.settings.palette.clone());
        }
        if (ctx.zoom_factor() - self.settings.ui_scale).abs() > 1e-3 {
            ctx.set_zoom_factor(self.settings.ui_scale);
        }
        if self.applied_fonts.as_ref() != Some(&self.settings.fonts) {
            fonts::apply(ctx, Some(&self.font_library), &self.settings.fonts);
            self.applied_fonts = Some(self.settings.fonts.clone());
        }
        if self.settings != self.saved_settings {
            let since = *self.settings_changed_at.get_or_insert(now);
            if closing || now - since > 0.6 {
                self.settings.save();
                self.saved_settings = self.settings.clone();
                self.settings_changed_at = None;
            }
        }
    }

    fn paint_background(&mut self, ctx: &egui::Context, dt: f32) {
        let bg = &self.settings.background;
        let calm_target = if bg.calm_while_racing && self.racing_now() { 0.35 } else { 1.0 };
        self.bg_calm += (calm_target - self.bg_calm) * (1.0 - (-dt * 1.5).exp());
        if bg.animated && !self.settings.reduce_motion {
            self.bg_phase += dt * bg.speed * (0.3 + 0.7 * self.bg_calm);
        }
        let glass = widgets::take_glass(ctx);
        let guards = widgets::take_guards(ctx);
        let painter = ctx.layer_painter(egui::LayerId::background());
        background::paint(
            &painter,
            ctx.content_rect(),
            &background::Params {
                palette: &self.settings.palette,
                phase: self.bg_phase,
                intensity: bg.intensity * self.bg_calm,
                glass: &glass,
                guards: &guards,
            },
        );
    }

    /// Offset and opacity of the screen being drawn this frame.
    fn screen_motion(&self, now: f64) -> (Vec2, f32) {
        if self.settings.reduce_motion {
            return (Vec2::ZERO, 1.0);
        }
        if let Some(tr) = &self.transition {
            let p = ((now - tr.started) / TRANSITION_OUT) as f32;
            return (-tr.dir * ease_in(p) * SLIDE, 1.0 - ease_in(p));
        }
        let p = ((now - self.screen_since) / TRANSITION_IN) as f32;
        let e = ease_out(p);
        (self.enter_dir * (1.0 - e) * SLIDE, e)
    }

    fn paint_toast(&mut self, ctx: &egui::Context, now: f64) {
        let Some((text, since)) = &self.toast else { return };
        let age = (now - since) as f32;
        // Longer messages stay up longer: about a second per 15 characters.
        let life = (text.chars().count() as f32 / 15.0).max(2.6);
        if age > life {
            self.toast = None;
            return;
        }
        let alpha = (age / 0.2).min(1.0) * ((life - age) / 0.4).min(1.0);
        let pal = self.pal();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("toast")));
        let screen = ctx.content_rect();
        let label = format!("{}  {text}", icon::INFO);
        let galley = painter.layout(label, FontId::proportional(size::BODY), pal.text.alpha(alpha), (screen.width() - 80.0).max(200.0));
        let size = galley.size() + Vec2::new(28.0, 16.0);
        let rect = Rect::from_center_size(Pos2::new(screen.center().x, screen.bottom() - 32.0 - size.y / 2.0 + 10.0 * (1.0 - alpha)), size);
        painter.rect(rect, 12.0, pal.card.alpha(0.95 * alpha), Stroke::new(1.0, pal.accent.alpha(0.5 * alpha)), StrokeKind::Inside);
        painter.galley(rect.min + Vec2::new(14.0, 8.0), galley, pal.text.color());
    }
}

impl eframe::App for TypeFever {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        widgets::set_glow(ui.ctx(), self.settings.selection_glow && !self.settings.reduce_motion);
        let ctx = ui.ctx().clone();
        let (now, dt, closing) =
            ui.input(|i| (i.time, i.stable_dt.min(0.1), i.viewport().close_requested()));

        if let Some(tr) = &self.transition
            && now - tr.started >= TRANSITION_OUT {
                let tr = self.transition.take().unwrap();
                self.set_screen(tr.to, tr.dir, now);
            }
        self.sync_settings(&ctx, now, closing);
        self.net_poll(&ctx, now);
        let settings_nav = self.handle_input(&ctx, now);
        self.play_fanfare(now);
        if !self.fanfare.is_empty() {
            ctx.request_repaint();
        }
        self.paint_background(&ctx, dt);

        egui::Panel::top("top_bar")
            .frame(egui::Frame::new().inner_margin(Margin { left: 24, right: 20, top: 14, bottom: 4 }))
            .show_separator_line(false)
            .show(ui, |ui| self.top_bar(ui, now));

        // In a lobby, match or search while elsewhere: a reminder stripe.
        if let Some(banner) = self.banner(now) {
            let clicked = egui::Panel::top("banner")
                .frame(egui::Frame::new().inner_margin(Margin { left: 24, right: 24, top: 0, bottom: 4 }))
                .show_separator_line(false)
                .show(ui, |ui| self.banner_ui(ui, &banner, now))
                .inner;
            if clicked {
                self.open_banner(now);
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(Margin { left: 24, right: 24, top: 8, bottom: 16 }))
            .show(ui, |ui| {
                let (offset, alpha) = self.screen_motion(now);
                ui.multiply_opacity(alpha);
                let rect = ui.available_rect_before_wrap().translate(offset);
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| match self.screen {
                    _ if self.squad_page_shown() => centered(ui, PAGE_WIDTH, |ui| self.squad_page(ui, now)),
                    Screen::Home => centered(ui, PAGE_WIDTH, |ui| self.home_screen(ui, now)),
                    Screen::Play => centered(ui, PAGE_WIDTH, |ui| self.play_screen(ui, now)),
                    Screen::Racing => centered(ui, CONTENT_WIDTH, |ui| self.race_screen(ui, now)),
                    Screen::Results(_) => centered(ui, PAGE_WIDTH, |ui| self.results_screen(ui, now)),
                    Screen::Stats => centered(ui, PAGE_WIDTH, |ui| self.stats_screen(ui, &settings_nav, now)),
                    Screen::Replay => centered(ui, PAGE_WIDTH, |ui| self.replay_screen(ui, now)),
                    Screen::Lobby if self.is_casual() => centered(ui, PAGE_WIDTH, |ui| self.casual_screen(ui, now)),
                    Screen::Lobby => centered(ui, PAGE_WIDTH, |ui| self.lobby_screen(ui, now)),
                    Screen::Custom => centered(ui, PAGE_WIDTH, |ui| self.custom_screen(ui, now)),
                    Screen::Daily => centered(ui, PAGE_WIDTH, |ui| self.daily_screen(ui, now)),
                    Screen::Settings => centered(ui, PAGE_WIDTH, |ui| {
                        let pal = self.pal().clone();
                        ui.add_space(12.0);
                        if breadcrumbs(ui, &pal, &[(icon::HOUSE, "Home"), (icon::GEAR_SIX, "Settings")], "back") == Some(0) {
                            self.go_home(now);
                        }
                        ui.add_space(20.0);
                        let out = self.settings_screen.ui(ui, &mut self.settings, &self.font_library, &settings_nav);
                        for s in out.sounds {
                            self.ui_sound(s, 1.0);
                        }
                        if out.preview_error {
                            let s = &self.settings.sound;
                            self.sfx.error(s.style, s.volume.max(0.3));
                        }
                        if out.back {
                            self.go_home(now);
                        }
                    }),
                });
            });

        if let Some(text) = self.copy_text.take() {
            ctx.copy_text(text);
        }
        if self.squad_open && matches!(self.screen, Screen::Racing) {
            self.squad_open = false;
        }
        if self.squad_page_shown() {
            self.squad_dialogs(&ctx, now);
        }
        self.leave_dialog_ui(&ctx, now);
        self.paint_toast(&ctx, now);

        // Typing and transitions need every frame; the slow background alone
        // looks the same at ~30 fps and costs far less CPU.
        let animating_ui = self.racing_now()
            || self.transition.is_some()
            || now - self.screen_since < TRANSITION_IN + 0.1
            || (matches!(self.screen, Screen::Results(_)) && now - self.screen_since < XP_ANIM + 0.4)
            || (matches!(self.screen, Screen::Replay) && self.replay_view.as_ref().is_some_and(|v| v.playing))
            || self.toast.is_some()
            || (matches!(self.screen, Screen::Racing) && self.net.is_some());
        if animating_ui {
            ctx.request_repaint();
        } else if self.online.in_lobby() || self.online.busy() {
            // Keep Steam messages flowing.
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else if self.settings.background.animated && !self.settings.reduce_motion {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

fn apply_style(ctx: &egui::Context, pal: &Palette) {
    ctx.global_style_mut(|style| {
        let mut v = egui::Visuals::dark();
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = pal.card.color();
        v.extreme_bg_color = pal.background.color();
        v.faint_bg_color = pal.card.color();
        v.override_text_color = Some(pal.text.color());
        v.hyperlink_color = pal.accent.color();
        v.selection.bg_fill = pal.accent.alpha(0.45);
        v.selection.stroke = Stroke::new(1.0, pal.accent.color());
        v.slider_trailing_fill = true;
        let lift = |c: Color32, a: f32| c.lerp_to_gamma(pal.text.color(), a);
        v.widgets.inactive.bg_fill = lift(pal.card.color(), 0.06);
        v.widgets.inactive.weak_bg_fill = lift(pal.card.color(), 0.06);
        v.widgets.hovered.bg_fill = lift(pal.card.color(), 0.12);
        v.widgets.hovered.weak_bg_fill = lift(pal.card.color(), 0.12);
        v.widgets.active.bg_fill = pal.accent.alpha(0.6);
        v.widgets.active.weak_bg_fill = pal.accent.alpha(0.6);
        style.visuals = v;
    });
}

fn logo_job(pal: &Palette, size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let fmt = |color| egui::TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    job.append("type", 0.0, fmt(pal.text.color()));
    job.append("fever", 0.0, fmt(pal.accent.color()));
    job
}

/// Seconds of "3, 2, 1" before an online race.
const COUNTDOWN: f64 = 3.0;
/// Modes a lobby can race.
const ONLINE_MODES: [GameMode; 4] = [GameMode::Classic, GameMode::Words, GameMode::Sprint30, GameMode::Sprint60];
/// How long to wait for everyone's results before settling your place.
const PLACE_WAIT: f64 = 5.0;
/// Playback speeds, slowest first.
const SPEEDS: [f64; 5] = [0.5, 1.0, 1.5, 2.0, 4.0];

/// We handle ctrl +/-/0 ourselves so the scale is saved with the settings.
fn cc_zoom_setup(ctx: &egui::Context) {
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

const NUMBER_KEYS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
/// Words in one Random words race.
const WORDS_PER_RACE: usize = 50;
