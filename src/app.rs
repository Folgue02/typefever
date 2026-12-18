use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
    text::CCursor, text::LayoutJob,
};
use egui_phosphor::regular as icon;
use egui_plot::PlotPoints;

use crate::background;
use crate::custom;
use crate::fonts::{self, FontLibrary};
use crate::history::{History, RaceRecord};
use crate::modes::{Entry, GameMode, Group};
use crate::nav::{self, Nav};
use crate::online::{self, Event, Finish, Msg, Online, Visibility};
use crate::race::{Keystroke, Race, RaceResult, Sample};
use crate::replay::{Playhead, Replay, ReplayStore};
use crate::settings::{CaretStyle, FontSettings, Palette, Settings};
use crate::profile::Profile;
use crate::settings_screen::SettingsScreen;
use crate::stats_screen::StatsScreen;
use crate::sound::{Sfx, UiSound};
use crate::widgets::{self, ease_in, ease_out, key_badge, paint_icon, size};

const CONTENT_WIDTH: f32 = 780.0;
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
const RESULT_ACTIONS: usize = 3;

// ---- screens & menus -------------------------------------------------------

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

#[derive(Clone, Copy, PartialEq)]
enum MenuItem {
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
enum HomeFocus {
    Menu,
    Squad,
    /// The friends panel on the right.
    Friends,
}

/// Items of the top-right bar, left to right.
#[derive(Clone, Copy, PartialEq)]
enum SquadItem {
    /// The whole squad card: squad slots and your profile.
    Squad,
    Settings,
}

// ---- app -------------------------------------------------------------------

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
    /// Time of the last wrong keystroke, for the shake animation.
    last_error_at: f64,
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
    /// Focused button on the results screen (see `results_action`).
    results_focus: usize,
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
    toast: Option<(String, f64)>,

    /// Steam: lobby, invites and race messages.
    online: Online,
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
    /// Friend to invite once the lobby for it exists.
    pending_invite: Option<u64>,
    /// Activity last shown to friends.
    activity_sent: String,
    /// The custom match being played, with its rounds so far.
    custom_match: Option<custom::Match>,
    /// When the last round's result came in (the scoreboard break).
    round_over_at: Option<f64>,
    /// Selected player on the custom match screen.
    custom_sel: usize,
    /// Team the selection is in (it may be empty).
    custom_team: u8,
    /// Level and progress (in %) last told to the squad.
    level_sent: Option<(u32, u32)>,
    /// Squad dialog over the current screen: open, and the selected row
    /// (members, then the invite slot).
    squad_open: bool,
    squad_sel: usize,
    /// Profile asked for (player, when), to show on the stats page.
    profile_wanted: Option<(u64, f64)>,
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
        let passages: Vec<String> = include_str!("../assets/passages.txt")
            .split("\n\n")
            .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|p| !p.is_empty())
            .collect();
        let passage = rand::random_range(0..passages.len());
        let settings = Settings::load();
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
            Some("stats" | "compare") => Screen::Stats,
            Some("settings") => Screen::Settings,
            Some("lobby" | "invite") => Screen::Lobby,
            Some("squad" | "squad-home") => Screen::Home,
            Some("squad-play" | "squad-multiplayer" | "solo-squad-menu") => Screen::Play,
            Some("custom") => Screen::Custom,
            Some("custom-results") => Screen::Results(crate::race::RaceResult {
                wpm: 104.0,
                accuracy: 0.968,
                seconds: 36.0,
                errors: 2,
                samples: Vec::new(),
                missed: Default::default(),
                inputs: Vec::new(),
            }),
            // A made-up result, kept in memory only: nothing is saved.
            Some("results") => Screen::Results(crate::race::RaceResult {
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
        let history = History::load();
        // Test screens never go online; the lobby ones get a made-up lobby.
        let online = match dev_screen.as_deref() {
            Some("lobby" | "online" | "invite" | "squad" | "squad-home" | "squad-play" | "squad-multiplayer" | "custom" | "custom-race" | "custom-results") => {
                Online::fake(&username)
            }
            Some(_) => Online::offline("Online play is off on test screens"),
            None if std::env::var_os("TYPEFEVER_NO_STEAM").is_some() => Online::offline("Online play is turned off (TYPEFEVER_NO_STEAM)"),
            None => Online::start(),
        };
        let username = online.my_name().unwrap_or(username);
        let results_xp = if dev_screen.as_deref() == Some("results") {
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
            results_focus: 0,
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
            toast: None,
            online,
            net: None,
            avatars: HashMap::new(),
            avatar_asked: HashMap::new(),
            lobby_focus: 0,
            code_entry: None,
            auto_start_at: None,
            copy_text: None,
            solo_busy: false,
            friends_sel: 0,
            pending_invite: None,
            activity_sent: String::new(),
            custom_match: None,
            round_over_at: None,
            custom_sel: 0,
            custom_team: 0,
            level_sent: None,
            squad_open: false,
            squad_sel: 0,
            profile_wanted: None,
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
        app
    }

    /// Debug builds: made-up replays and ghosts for screenshots. Kept in memory
    /// only; nothing is saved.
    fn dev_setup(&mut self, screen: Option<&str>) {
        if !cfg!(debug_assertions) {
            return;
        }
        let text = self.passages[self.passage].clone();
        match screen {
            Some("replay") => {
                let replay = crate::replay::demo(&text, &self.username, 92.0);
                let (samples, mistakes) = replay.analyse();
                self.replay_view = Some(ReplayView {
                    head: Playhead::new(&replay),
                    replay,
                    t: 0.0,
                    playing: true,
                    speed: 1.0,
                    samples,
                    mistakes,
                    back: Screen::Stats,
                    number: Some(21),
                });
                self.screen = Screen::Replay;
            }
            Some("ghost") => {
                let replay = crate::replay::demo(&text, "Ghost", 95.0);
                let you = crate::replay::demo(&text, &self.username, 80.0);
                self.mode = GameMode::Ghost;
                self.race_text = text;
                self.ghost = Some(GhostRun { head: Playhead::new(&replay), replay });
                self.restart(0.0);
                // You've typed the first two seconds' worth; the clock keeps running.
                for &i in you.inputs.iter().filter(|i| i.t() < 2.0) {
                    self.race.apply(i);
                }
                self.screen = Screen::Racing;
            }
            Some("invite") => {
                self.squad_open = true;
                self.open_invites(0.0);
                self.invited.insert(11);
            }
            Some("squad") => {
                self.squad_open = true;
                self.squad_sel = 1;
            }
            Some("custom") => {
                let mut setup = custom::Setup::default();
                setup.place(&[1, 2, 3, 4], 3, 0);
                self.save_setup(&setup);
                self.custom_sel = 1;
                self.custom_team = 0;
            }
            Some(which @ ("custom-race" | "custom-results")) => {
                let teams = vec![(1, 0), (3, 0), (2, 1), (4, 1)];
                let m = custom::Match { id: 9, mode: "classic".into(), rounds: 3, teams: teams.clone(), results: Vec::new() };
                let mut m = m;
                m.results.push(custom::RoundResult::new(1, &teams, vec![(1, 98.0), (3, 71.0), (2, 92.0), (4, 81.0)]));
                self.custom_match = Some(m);
                let round = custom::Round { id: 9, round: 2, rounds: 3, teams: teams.clone() };
                self.begin_net_race(2, GameMode::Classic, text, None, &[1, 2, 3, 4], Some(round), -40.0);
                let peers = [(2, Some(31.0), 101.0), (3, None, 66.0), (4, Some(39.0), 85.0)];
                if let Some(net) = &mut self.net {
                    for (id, done, wpm) in peers {
                        if let Some(r) = net.racers.iter_mut().find(|r| r.id == id) {
                            r.wpm = wpm;
                            r.typed = 200;
                            r.done = done.map(|seconds| Finish { wpm, accuracy: 0.96, seconds });
                        }
                    }
                }
                if which == "custom-results" {
                    let result = custom::RoundResult::new(2, &teams, vec![(1, 104.0), (3, 66.0), (2, 101.0), (4, 85.0)]);
                    self.apply_round(9, result, -2.0);
                    self.screen = Screen::Results(crate::race::RaceResult {
                        wpm: 104.0,
                        accuracy: 0.968,
                        seconds: 36.0,
                        errors: 2,
                        samples: Vec::new(),
                        missed: Default::default(),
                        inputs: Vec::new(),
                    });
                } else {
                    self.screen = Screen::Racing;
                }
            }
            Some("online") => {
                self.begin_net_race(1, GameMode::Classic, text, None, &[1, 2, 3, 4], None, -10.0);
                let peers = [(2, 210, 96.0), (3, 120, 71.0), (4, 160, 84.0)];
                if let Some(net) = &mut self.net {
                    for (id, typed, wpm) in peers {
                        if let Some(r) = net.racers.iter_mut().find(|r| r.id == id) {
                            (r.typed, r.wpm) = (typed, wpm);
                        }
                    }
                }
                let go = self.net.as_ref().map_or(0.0, |n| n.go_at);
                self.race.start_at(go);
                let you = crate::replay::demo(&self.race_text, &self.username, 80.0);
                for &i in you.inputs.iter().filter(|i| i.t() < 2.0) {
                    self.race.type_char(i.1, go + i.t());
                }
                self.screen = Screen::Racing;
            }
            _ => {}
        }
    }

    fn pal(&self) -> &Palette {
        &self.settings.palette
    }

    // ---- navigation --------------------------------------------------------

    /// Go to `to`. `dir` is where the new screen comes from (+x = from the right).
    fn navigate(&mut self, to: Screen, dir: Vec2, now: f64) {
        if matches!(to, Screen::Settings) {
            self.settings_screen.on_open();
        }
        // Coming back from a replay keeps the page as it was.
        if matches!(to, Screen::Stats) && !matches!(self.screen, Screen::Replay) {
            self.stats_screen.on_open();
            self.profile = Profile::from_history(&self.username, &self.history);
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

    fn random_passage(&mut self) -> usize {
        if self.passages.len() > 1 {
            let mut next = self.passage;
            while next == self.passage {
                next = rand::random_range(0..self.passages.len());
            }
            self.passage = next;
        }
        self.passage
    }

    /// New text for the current mode, then start.
    fn new_passage(&mut self, now: f64) {
        if self.mode == GameMode::Ghost {
            // Your best run so far, which may be the one you just beat.
            match self.replays.best(&self.history) {
                Some(ts) => self.start_ghost(ts, now),
                None => self.toast("Finish a race first, then race its ghost.", now),
            }
            return;
        }
        self.ghost = None;
        self.race_text = self.text_for(self.mode);
        self.restart(now);
    }

    /// A fresh text for `mode`.
    fn text_for(&mut self, mode: GameMode) -> String {
        if mode == GameMode::Words {
            random_words(WORDS_PER_RACE)
        } else if mode.time_limit().is_some() {
            // Timed modes chain passages so the text never runs out.
            let parts: Vec<String> = (0..10).map(|_| {
                let i = self.random_passage();
                self.passages[i].clone()
            }).collect();
            parts.join(" ")
        } else {
            let i = self.random_passage();
            self.passages[i].clone()
        }
    }

    fn start_mode(&mut self, mode: GameMode, now: f64) {
        if let Some(why) = mode.locked() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{}: {why}.", mode.label()), now);
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        self.mode = mode;
        self.new_passage(now);
    }

    /// Race against the recorded run `timestamp`, on its text and rules.
    fn start_ghost(&mut self, timestamp: u64, now: f64) {
        let Some(replay) = self.replays.get(timestamp) else {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("That race has no replay.", now);
            return;
        };
        self.mode = GameMode::Ghost;
        self.race_text = replay.text.clone();
        self.ghost = Some(GhostRun { head: Playhead::new(&replay), replay });
        self.restart(now);
    }

    /// Watch the recorded race `timestamp`.
    fn open_replay(&mut self, timestamp: u64, number: Option<usize>, now: f64) {
        let Some(replay) = self.replays.get(timestamp) else {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("No replay for this race. Races are recorded from now on.", now);
            return;
        };
        self.ui_sound(UiSound::Select, 1.0);
        let (samples, mistakes) = replay.analyse();
        self.replay_view = Some(ReplayView {
            head: Playhead::new(&replay),
            replay,
            t: 0.0,
            playing: true,
            speed: 1.0,
            samples,
            mistakes,
            back: self.screen.clone(),
            number,
        });
        self.navigate(Screen::Replay, Vec2::X, now);
    }

    fn close_replay(&mut self, now: f64) {
        self.ui_sound(UiSound::Back, 1.0);
        let back = self.replay_view.take().map_or(Screen::Home, |v| v.back);
        // Back to results without replaying their entrance lock and XP animation.
        if matches!(back, Screen::Results(_)) {
            self.set_screen(back, -Vec2::X, now - XP_ANIM - 1.0);
        } else {
            self.navigate(back, -Vec2::X, now);
        }
    }

    /// Open a sub-menu on the Play screen.
    fn play_open(&mut self, group: Group, now: f64) {
        self.play_path.push(group);
        self.play_selected = 0;
        self.play_page_since = now;
        self.play_dir = 1.0;
    }

    /// Go back to the menu at `depth` (1 = the top Singleplayer / Multiplayer
    /// menu); 0 leaves to home.
    fn play_back_to(&mut self, depth: usize, now: f64) {
        if depth == 0 {
            self.go_home(now);
            return;
        }
        if depth >= self.play_path.len() {
            return;
        }
        let child = self.play_path[depth];
        self.play_path.truncate(depth);
        let parent = self.play_path[depth - 1];
        self.play_selected = parent.entries().iter().position(|e| *e == Entry::Group(child)).unwrap_or(0);
        self.play_page_since = now;
        self.play_dir = -1.0;
        self.ui_sound(UiSound::Back, 1.0);
    }

    fn play_activate(&mut self, entry: Entry, now: f64) {
        match entry {
            Entry::Group(g) => {
                self.ui_sound(UiSound::Select, 1.0);
                self.play_open(g, now);
            }
            Entry::Mode(m) => self.start_mode(m, now),
            Entry::Squad(m) => self.squad_start(m, now),
            Entry::Custom => self.open_custom(now),
            Entry::Online(crate::modes::Queue::Casual, _) if self.in_squad() => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast("Quick match is solo for now. Race your squad from Squad race.", now);
            }
            Entry::Online(crate::modes::Queue::Casual, m) => self.quick_match(m, now),
            Entry::Online(..) => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast(&format!("{}: {}.", entry.label(), entry.locked().unwrap_or("not ready")), now);
            }
        }
    }

    /// Why `entry` can't be picked with your squad as it is, if it can't.
    fn squad_block(&self, entry: Entry) -> Option<&'static str> {
        let squad = self.in_squad();
        match entry {
            Entry::Squad(_) | Entry::Custom if !squad => Some("Needs a squad: invite friends first"),
            Entry::Online(crate::modes::Queue::Casual, _) | Entry::Group(Group::Casual) if squad => Some("Solo only: leave your squad to quick match"),
            _ => None,
        }
    }

    fn open_play(&mut self, root: Group, now: f64) {
        self.ui_sound(UiSound::Select, 1.0);
        self.play_path = vec![root];
        self.play_selected = 0;
        self.play_page_since = now;
        self.play_dir = 1.0;
        self.navigate(Screen::Play, Vec2::X, now);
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

    fn restart(&mut self, now: f64) {
        let limit = match &mut self.ghost {
            Some(g) => {
                g.head = Playhead::new(&g.replay);
                g.replay.time_limit
            }
            None => self.mode.time_limit(),
        };
        self.race = match limit {
            Some(limit) => Race::timed(&self.race_text, limit),
            None => Race::new(&self.race_text),
        };
        let dir = if matches!(self.screen, Screen::Home) { Vec2::X } else { Vec2::Y };
        self.navigate(Screen::Racing, dir, now);
    }

    /// 0: next race, 1: retry the same text, 2: watch the replay. (Esc goes home.)
    fn results_action(&mut self, action: usize, now: f64) {
        let in_round = self.net.as_ref().is_some_and(|n| n.round.is_some());
        if in_round && self.online.in_lobby() {
            match action {
                0 => {
                    self.ui_sound(UiSound::Select, 1.0);
                    self.custom_sel = 0;
                    self.custom_team = 0;
                    self.navigate(Screen::Custom, -Vec2::X, now);
                    return;
                }
                1 => {
                    if self.leader_check(now) {
                        let m = self.custom_match.as_ref();
                        if m.is_some_and(|m| m.is_over()) {
                            self.custom_start(now);
                        } else if self.round_over_at.is_some() {
                            self.start_round(now);
                        } else {
                            self.ui_sound(UiSound::Back, 0.9);
                            self.toast("This round isn't over yet.", now);
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        if self.net.is_some() && self.online.in_lobby() {
            match action {
                0 => {
                    self.ui_sound(UiSound::Select, 1.0);
                    if self.online.is_host() {
                        self.online.set_racing(false);
                    }
                    self.leave_net_race(now);
                    return;
                }
                1 => {
                    self.host_start(now);
                    return;
                }
                _ => {}
            }
        }
        match action {
            2 => match self.results_replay {
                Some(ts) => self.open_replay(ts, Some(self.history.records.len()), now),
                None => {
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("This race couldn't be recorded.", now);
                }
            },
            0 => {
                self.ui_sound(UiSound::Select, 1.0);
                self.new_passage(now);
            }
            1 => {
                self.ui_sound(UiSound::Select, 1.0);
                self.restart(now);
            }
            _ => self.go_home(now),
        }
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

    // ---- online ------------------------------------------------------------

    /// Quick match: join or open a public lobby racing `mode`.
    fn quick_match(&mut self, mode: GameMode, now: f64) {
        if let Some(why) = self.online.unavailable() {
            let why = why.to_string();
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{why}."), now);
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        self.online.quick_match(mode.id());
        self.lobby_focus = 0;
        self.navigate(Screen::Lobby, Vec2::X, now);
    }

    fn leave_lobby(&mut self, now: f64) {
        self.online.leave();
        self.net = None;
        self.auto_start_at = None;
        self.ui_sound(UiSound::Back, 1.0);
        self.toast("You left the lobby.", now);
        self.navigate(Screen::Home, -Vec2::X, now);
    }

    /// Mode the lobby races, as the host set it.
    fn lobby_mode(&self) -> GameMode {
        self.online
            .lobby_mode()
            .and_then(|m| GameMode::from_id(&m))
            .filter(|m| ONLINE_MODES.contains(m))
            .unwrap_or(GameMode::Classic)
    }

    /// Leader: start `mode` for the squad, from the Play menu.
    fn squad_start(&mut self, mode: GameMode, now: f64) {
        if !self.in_squad() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Your squad is just you. Invite friends first.", now);
            return;
        }
        if !self.online.is_host() {
            let leader = self.online.members().iter().find(|m| m.id == self.online.host()).map_or_else(|| "the leader".into(), |m| m.name.clone());
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("Waiting for {leader} to start a race."), now);
            return;
        }
        self.online.set_lobby_mode(mode.id());
        self.host_start_mode(mode, now);
    }

    /// Host: start a race in the lobby's mode.
    fn host_start(&mut self, now: f64) {
        let mode = self.lobby_mode();
        self.host_start_mode(mode, now);
    }

    /// Host: start a `mode` race for everyone not in a solo race.
    fn host_start_mode(&mut self, mode: GameMode, now: f64) {
        if !self.online.is_host() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Only the leader can start races.", now);
            return;
        }
        let text = self.text_for(mode);
        let race: u32 = rand::random();
        let time_limit = mode.time_limit();
        let racers: Vec<u64> = self.online.members().iter().filter(|m| !m.busy).map(|m| m.id).collect();
        let skipped = self.online.members().len() - racers.len();
        self.online.send(&Msg::Start { race, mode: mode.id().to_string(), text: text.clone(), time_limit, racers: racers.clone(), round: None }, true);
        self.online.set_racing(true);
        self.begin_net_race(race, mode, text, time_limit, &racers, None, now);
        if skipped > 0 {
            let who = if skipped == 1 { "1 racer is" } else { "some racers are" };
            self.toast(&format!("{who} in a solo race and will join the next one."), now);
        }
    }

    // ---- custom matches ----------------------------------------------------

    fn open_custom(&mut self, now: f64) {
        if !self.in_squad() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Custom matches need a squad. Invite friends first.", now);
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        self.custom_sel = 0;
        self.custom_team = 0;
        self.navigate(Screen::Custom, Vec2::X, now);
    }

    /// The leader's setup, shared as lobby data.
    fn custom_setup(&self) -> custom::Setup {
        self.online.lobby_value("custom").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    fn save_setup(&mut self, setup: &custom::Setup) {
        if let Ok(v) = serde_json::to_string(setup) {
            self.online.set_lobby_value("custom", &v);
        }
    }

    /// Members with their team, Team A first.
    fn custom_rows(&self, setup: &custom::Setup) -> Vec<(online::Member, u8)> {
        let members = self.squad_members();
        let ids: Vec<u64> = members.iter().map(|m| m.id).collect();
        let teams = setup.teams_for(&ids);
        let mut rows: Vec<(online::Member, u8)> = members.into_iter().zip(teams.into_iter().map(|t| t.1)).collect();
        rows.sort_by_key(|(_, t)| *t);
        rows
    }

    fn leader_name(&self) -> String {
        self.online.members().iter().find(|m| m.id == self.online.host()).map_or_else(|| "the leader".into(), |m| m.name.clone())
    }

    /// Leader only; otherwise says who decides.
    fn leader_check(&mut self, now: f64) -> bool {
        if self.online.is_host() {
            return true;
        }
        let leader = self.leader_name();
        self.ui_sound(UiSound::Back, 0.9);
        self.toast(&format!("{leader} sets up the match."), now);
        false
    }

    fn custom_edit(&mut self, now: f64, change: impl FnOnce(&mut custom::Setup, &[u64])) {
        if !self.leader_check(now) {
            return;
        }
        let ids: Vec<u64> = self.squad_members().iter().map(|m| m.id).collect();
        let mut setup = self.custom_setup();
        change(&mut setup, &ids);
        self.save_setup(&setup);
        self.ui_sound(UiSound::Move, 1.0);
    }

    fn custom_nav(&mut self, n: Nav, now: f64) {
        let setup = self.custom_setup();
        let rows = self.custom_rows(&setup);
        let team = self.custom_team;
        // Index into `rows` of each player on the selected team.
        let mine: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].1 == team).collect();
        let pos = mine.iter().position(|&i| i == self.custom_sel);
        let selected = pos.map(|_| rows[self.custom_sel].0.id);
        match n {
            Nav::Back => {
                self.ui_sound(UiSound::Back, 1.0);
                self.play_path = vec![Group::Squad];
                self.play_selected = Group::Squad.entries().len() - 1;
                self.play_page_since = now;
                self.navigate(Screen::Play, -Vec2::X, now);
            }
            Nav::Up | Nav::Down if !mine.is_empty() => {
                let len = mine.len();
                let p = pos.unwrap_or(0);
                let p = if n == Nav::Down { (p + 1) % len } else { (p + len - 1) % len };
                self.custom_sel = mine[p];
                self.ui_sound(UiSound::Move, 1.0);
            }
            // h / l: over to the other team, at the same height.
            Nav::Left | Nav::Right => {
                let to = if n == Nav::Left { 0 } else { 1 };
                if to != team {
                    let theirs: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].1 == to).collect();
                    self.custom_team = to;
                    if let Some(&i) = theirs.get(pos.unwrap_or(0).min(theirs.len().saturating_sub(1))) {
                        self.custom_sel = i;
                    }
                    self.ui_sound(UiSound::Move, 1.0);
                }
            }
            // Shift+h / Shift+l: move the selected player to that team.
            Nav::BigLeft | Nav::BigRight => {
                let to = if n == Nav::BigLeft { 0 } else { 1 };
                if let Some(id) = selected.filter(|_| to != team) {
                    self.custom_edit(now, |s, ids| s.place(ids, id, to));
                    self.custom_select(id);
                }
            }
            Nav::Activate => self.custom_start(now),
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => match key {
                egui::Key::M => self.custom_edit(now, |s, _| {
                    let i = ONLINE_MODES.iter().position(|m| m.id() == s.mode).unwrap_or(0);
                    s.mode = ONLINE_MODES[(i + 1) % ONLINE_MODES.len()].id().to_string();
                }),
                egui::Key::R => self.custom_edit(now, |s, _| {
                    let i = custom::ROUNDS.iter().position(|&r| r == s.rounds).unwrap_or(0);
                    s.rounds = custom::ROUNDS[(i + 1) % custom::ROUNDS.len()];
                }),
                egui::Key::S => {
                    let seed: u64 = rand::random();
                    self.custom_edit(now, |s, ids| s.shuffle(ids, seed));
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Select `id` wherever it is now.
    fn custom_select(&mut self, id: u64) {
        let rows = self.custom_rows(&self.custom_setup());
        if let Some(i) = rows.iter().position(|(m, _)| m.id == id) {
            self.custom_sel = i;
            self.custom_team = rows[i].1;
        }
    }

    /// Leader: start a new match with the current setup.
    fn custom_start(&mut self, now: f64) {
        if !self.leader_check(now) {
            return;
        }
        let setup = self.custom_setup();
        let all: Vec<u64> = self.online.members().iter().map(|m| m.id).collect();
        let free: Vec<u64> = self.online.members().iter().filter(|m| !m.busy).map(|m| m.id).collect();
        let teams: Vec<(u64, u8)> = setup.teams_for(&all).into_iter().filter(|(id, _)| free.contains(id)).collect();
        if !teams.iter().any(|t| t.1 == 0) || !teams.iter().any(|t| t.1 == 1) {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Both teams need someone who isn't in a solo race.", now);
            return;
        }
        self.custom_match = Some(custom::Match { id: rand::random(), mode: setup.mode, rounds: setup.rounds, teams, results: Vec::new() });
        self.start_round(now);
    }

    /// Leader: start the match's next round.
    fn start_round(&mut self, now: f64) {
        let Some(m) = &self.custom_match else { return };
        let Some(n) = m.next_round() else { return };
        let mode = GameMode::from_id(&m.mode).unwrap_or(GameMode::Classic);
        let round = custom::Round { id: m.id, round: n, rounds: m.rounds, teams: m.teams.clone() };
        let members: Vec<u64> = self.online.members().iter().map(|m| m.id).collect();
        let racers: Vec<u64> = round.teams.iter().map(|t| t.0).filter(|id| members.contains(id)).collect();
        let text = self.text_for(mode);
        let race: u32 = rand::random();
        let time_limit = mode.time_limit();
        let msg = Msg::Start { race, mode: mode.id().to_string(), text: text.clone(), time_limit, racers: racers.clone(), round: Some(round.clone()) };
        self.online.send(&msg, true);
        self.online.set_racing(true);
        self.squad_open = false;
        self.begin_net_race(race, mode, text, time_limit, &racers, Some(round), now);
    }

    /// When this custom round ends for you: 50 s after the first finisher.
    fn round_end(&self) -> Option<f64> {
        let net = self.net.as_ref()?;
        net.round.as_ref()?;
        let mine = self.race.is_finished().then(|| self.race.elapsed(0.0));
        let first = net.racers.iter().filter_map(|r| r.done.map(|f| f.seconds as f64)).chain(mine).reduce(f64::min);
        Some(custom::round_end(net.go_at, first))
    }

    /// A round's result, from the leader (or worked out here as the leader).
    fn apply_round(&mut self, id: u32, result: custom::RoundResult, now: f64) {
        let Some(m) = &mut self.custom_match else { return };
        if m.id != id || m.results.len() + 1 != result.round as usize {
            return;
        }
        let mine = m.team_of(self.online.me());
        let won = result.winner.is_some() && result.winner == mine;
        m.results.push(result);
        let over = m.is_over();
        self.round_over_at = Some(now);
        self.ui_sound(UiSound::Select, if won { 1.25 } else { 0.95 });
        if over && self.online.is_host() {
            self.online.set_racing(false);
        }
    }

    /// Leader: score the round once everyone's in or the cutoff has passed,
    /// and start the next one after the scoreboard break.
    fn custom_upkeep(&mut self, now: f64) {
        if !self.online.is_host() {
            return;
        }
        let pending = match (&self.net, &self.custom_match) {
            (Some(net), Some(m)) => net.round.as_ref().filter(|r| r.id == m.id && m.results.len() + 1 == r.round as usize).cloned(),
            _ => None,
        };
        if let (Some(round), Some(net)) = (pending, &self.net) {
            let all_in = net.racers.iter().all(|r| r.done.is_some() || r.gone);
            let end = self.round_end().unwrap_or(now);
            if self.race.is_finished() && (all_in || now > end + PLACE_WAIT) {
                let mut wpm = vec![(self.online.me(), self.race.wpm(now) as f32)];
                wpm.extend(net.racers.iter().filter(|r| !r.gone).map(|r| (r.id, r.done.map_or(r.wpm, |f| f.wpm))));
                let result = custom::RoundResult::new(round.round, &round.teams, wpm);
                self.online.send(&Msg::RoundOver { id: round.id, result: result.clone() }, true);
                self.apply_round(round.id, result, now);
            }
        }
        let next = self.custom_match.as_ref().is_some_and(|m| !m.is_over());
        if next && self.round_over_at.is_some_and(|at| now - at >= custom::BREAK) {
            self.start_round(now);
        }
    }

    /// One line on where the match stands.
    fn match_status(&self, m: &custom::Match, round: u8, now: f64) -> String {
        let scored = m.results.len() >= round as usize;
        if !scored {
            let first_done = self.net.as_ref().is_some_and(|n| n.racers.iter().any(|r| r.done.is_some())) || self.race.is_finished();
            return match self.round_end().filter(|_| first_done) {
                Some(end) if end > now => format!("Waiting for everyone to finish · round ends in {:.0} s", (end - now).ceil()),
                _ => "Waiting for the round's results…".into(),
            };
        }
        if m.is_over() {
            let [a, b] = m.score();
            return match m.winner() {
                Some(t) if a == b => format!("{} wins the match on total speed", custom::TEAMS[t as usize]),
                Some(t) => format!("{} wins the match {}–{}", custom::TEAMS[t as usize], a.max(b), a.min(b)),
                None => "The match is a draw".into(),
            };
        }
        let last = m.results.last();
        let took = match last.and_then(|r| r.winner) {
            Some(t) => format!("{} takes round {round}", custom::TEAMS[t as usize]),
            None => format!("Round {round} is a draw"),
        };
        match self.round_over_at {
            Some(at) => format!("{took} · next round in {:.0} s", (custom::BREAK - (now - at)).max(0.0).ceil()),
            None => took,
        }
    }

    /// Everyone's race starts here, after the countdown.
    #[allow(clippy::too_many_arguments)]
    fn begin_net_race(&mut self, id: u32, mode: GameMode, text: String, time_limit: Option<f64>, racers: &[u64], round: Option<custom::Round>, now: f64) {
        // A custom round: join (or start following) its match.
        match &round {
            Some(r) if self.custom_match.as_ref().is_none_or(|m| m.id != r.id) => {
                self.custom_match = Some(custom::Match::from_round(r, mode.id()));
            }
            Some(_) => {}
            None => self.custom_match = None,
        }
        self.round_over_at = None;
        self.ghost = None;
        self.replay_view = None;
        self.auto_start_at = None;
        self.mode = mode;
        self.race_text = text;
        self.race = match time_limit {
            Some(limit) => Race::timed(&self.race_text, limit),
            None => Race::new(&self.race_text),
        };
        let me = self.online.me();
        let racers = self
            .online
            .members()
            .iter()
            .filter(|m| m.id != me && racers.contains(&m.id))
            .map(|m| NetRacer { id: m.id, name: m.name.clone(), typed: 0, wpm: 0.0, done: None, gone: false })
            .collect();
        self.net = Some(NetRace { id, go_at: now + COUNTDOWN, racers, last_sent: f64::NEG_INFINITY, place: None, unsettled: None, finished: Vec::new(), round });
        self.ui_sound(UiSound::Select, 1.1);
        self.set_screen(Screen::Racing, Vec2::Y, now);
    }

    /// After an online race: public lobbies wait on the lobby screen, squads
    /// go back to the squad menu.
    fn leave_net_race(&mut self, now: f64) {
        if self.online.visibility() == Visibility::Public && self.online.in_lobby() {
            self.lobby_focus = 0;
            self.navigate(Screen::Lobby, -Vec2::X, now);
        } else if self.in_squad() {
            self.play_path = vec![Group::Squad];
            self.play_selected = 0;
            self.play_page_since = now;
            self.navigate(Screen::Play, -Vec2::X, now);
        } else {
            self.navigate(Screen::Home, -Vec2::X, now);
        }
    }

    /// Steam upkeep, every frame: callbacks, messages, avatars, progress.
    fn net_poll(&mut self, ctx: &egui::Context, now: f64) {
        for event in self.online.poll() {
            match event {
                Event::Entered => {
                    self.level_sent = None;
                    if let Some(id) = self.pending_invite.take() {
                        if let Some(i) = self.friends.iter().position(|f| f.id == id) {
                            self.invite_friend(i, now);
                        }
                    }
                    self.ui_sound(UiSound::Select, 1.1);
                    if self.online.is_host() {
                        let text = if self.online.visibility() == Visibility::Public {
                            "Waiting for other racers to join."
                        } else {
                            "Lobby ready. Invite friends or share its code."
                        };
                        self.toast(text, now);
                    } else {
                        self.toast("You joined the lobby.", now);
                    }
                    let public = self.online.visibility() == Visibility::Public;
                    if public && !matches!(self.screen, Screen::Racing | Screen::Lobby) {
                        self.lobby_focus = 0;
                        self.navigate(Screen::Lobby, Vec2::X, now);
                    } else if !public && !self.online.is_host() && !matches!(self.screen, Screen::Racing) {
                        // Joined a friend's squad: show who's in it.
                        self.open_squad(now);
                    }
                }
                Event::Failed(why) => {
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast(&format!("{why}."), now);
                }
                Event::Joined(name) => {
                    self.ui_sound(UiSound::Select, 1.2);
                    self.toast(&format!("{name} joined the lobby."), now);
                }
                Event::Left(name) => {
                    if let Some(net) = &mut self.net {
                        net.racers.iter_mut().filter(|r| r.name == name).for_each(|r| r.gone = true);
                    }
                    self.toast(&format!("{name} left the lobby."), now);
                }
                Event::NowHost => self.toast("The host left. You're the host now.", now),
                Event::Message(from, msg) => self.on_message(from, msg, now),
            }
        }

        // Avatars: ask Steam again for any that changed or haven't arrived.
        for id in self.online.take_avatar_changes() {
            self.avatars.remove(&id);
            self.avatar_asked.remove(&id);
        }
        let friends_shown = self.invite_open || matches!(self.screen, Screen::Home);
        if friends_shown && now - self.friends_at > 3.0 {
            self.friends = self.online.friends();
            self.friends_at = now;
            self.invite_sel = self.invite_sel.min(self.friends.len().saturating_sub(1));
        }
        if !self.squad_open {
            self.invite_open = false;
        }
        let mut ids: Vec<u64> = self.online.members().iter().map(|m| m.id).collect();
        ids.push(self.online.me());
        if friends_shown {
            ids.extend(self.friends.iter().filter(|f| f.online || self.invite_open).take(40).map(|f| f.id));
        }
        for id in ids {
            if id == 0 || self.avatars.contains_key(&id) || self.avatar_asked.get(&id).is_some_and(|t| now - t < 1.0) {
                continue;
            }
            self.avatar_asked.insert(id, now);
            if let Some(rgba) = self.online.avatar(id).filter(|b| b.len() == 64 * 64 * 4) {
                let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
                self.avatars.insert(id, ctx.load_texture(format!("avatar-{id}"), image, egui::TextureOptions::LINEAR));
            }
        }

        // What you're doing, for friends' home screens.
        let activity = if self.net.as_ref().is_some_and(|n| n.round.is_some()) {
            "In a custom match".to_string()
        } else if self.net.is_some() {
            "Racing their squad".to_string()
        } else if self.racing_now() {
            "Racing solo".to_string()
        } else if self.in_squad() {
            format!("In a squad ({}/{})", self.online.members().len(), online::MAX_MEMBERS)
        } else {
            "In the menus".to_string()
        };
        if activity != self.activity_sent {
            self.online.set_activity(&activity);
            self.activity_sent = activity;
        }

        // Your level and progress, for the others' squad rows.
        if self.online.in_lobby() {
            let (level, progress) = self.history.level();
            let key = (level, (progress * 100.0) as u32);
            if self.level_sent != Some(key) {
                self.level_sent = Some(key);
                self.online.set_level(level, progress);
            }
        }

        // Squad races skip whoever is in a solo race.
        let busy = self.net.is_none() && self.racing_now();
        if busy != self.solo_busy && self.online.in_lobby() {
            self.solo_busy = busy;
            self.online.set_busy(busy);
        }

        // Your progress, a few times a second while racing.
        if let Some(net) = &mut self.net {
            if now >= net.go_at && !self.race.is_finished() && now - net.last_sent >= 0.1 {
                net.last_sent = now;
                let msg = Msg::Progress { race: net.id, typed: self.race.correct_len() as u32, wpm: self.race.wpm(now) as f32, done: None };
                self.online.send(&msg, false);
            }
        }

        // Your place is final once everyone has finished or left (or after
        // a wait): a faster finisher's message may arrive after your own finish.
        if let Some((at, timestamp)) = self.net.as_ref().and_then(|n| n.unsettled) {
            let all_in = self.net.as_ref().is_some_and(|n| n.racers.iter().all(|r| r.done.is_some() || r.gone));
            if all_in || now - at > PLACE_WAIT {
                let place = self.standings(now).iter().position(|s| s.you).unwrap_or(0) + 1;
                if let Some(net) = &mut self.net {
                    let place = (place.min(255) as u8, (net.racers.len() + 1).min(255) as u8);
                    net.place = Some(place);
                    net.unsettled = None;
                    self.history.set_place(timestamp, place);
                }
            }
        }

        self.custom_upkeep(now);

        // Public lobbies start by themselves once two racers are in.
        let auto = self.online.is_host()
            && self.online.visibility() == Visibility::Public
            && self.online.members().len() >= 2
            && matches!(self.screen, Screen::Lobby);
        match (auto, self.auto_start_at) {
            (false, _) => self.auto_start_at = None,
            (true, None) => self.auto_start_at = Some(now + AUTO_START),
            (true, Some(at)) if now >= at => self.host_start(now),
            _ => {}
        }
    }

    fn on_message(&mut self, from: u64, msg: Msg, now: f64) {
        match msg {
            Msg::Start { race, mode, text, time_limit, racers, round } => {
                if from != self.online.host() {
                    return;
                }
                if !racers.contains(&self.online.me()) {
                    // You were in a solo race when it started.
                    self.toast("Your squad started a race. You'll join the next one.", now);
                    return;
                }
                let mode = GameMode::from_id(&mode).unwrap_or(GameMode::Classic);
                self.squad_open = false;
                self.begin_net_race(race, mode, text, time_limit, &racers, round, now);
            }
            Msg::RoundOver { id, result } => {
                if from == self.online.host() {
                    self.apply_round(id, result, now);
                }
            }
            Msg::Hello => {}
            Msg::Kick { who } => {
                if from == self.online.host() && who == self.online.me() {
                    self.online.leave();
                    self.net = None;
                    self.squad_open = false;
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("The leader removed you from the squad.", now);
                    if matches!(self.screen, Screen::Lobby | Screen::Racing) {
                        self.navigate(Screen::Home, -Vec2::X, now);
                    }
                }
            }
            Msg::ProfileRequest => {
                let profile = Profile::from_history(&self.username, &self.history);
                self.online.send_to(from, &Msg::Profile(Box::new(profile)), true);
            }
            Msg::Profile(profile) => {
                if self.profile_wanted.is_some_and(|(id, _)| id == from) {
                    self.profile_wanted = None;
                    self.next_compare = Some(*profile);
                    self.next_compare_id = Some(from);
                    self.squad_open = false;
                    self.ui_sound(UiSound::Select, 1.0);
                    self.navigate(Screen::Stats, Vec2::X, now);
                }
            }
            Msg::Progress { race, typed, wpm, done } => {
                let Some(net) = &mut self.net else { return };
                if net.id != race {
                    return;
                }
                if let Some(r) = net.racers.iter_mut().find(|r| r.id == from) {
                    r.typed = typed;
                    r.wpm = wpm;
                    if r.done.is_none() && done.is_some() {
                        r.done = done;
                        net.finished.push(from);
                    }
                }
            }
        }
    }

    /// Everyone in the online race, best first: finishers in finishing order
    /// (by wpm in timed races), then the rest by how far they are.
    fn standings(&self, now: f64) -> Vec<Standing> {
        let Some(net) = &self.net else { return Vec::new() };
        let me = self.online.me();
        let timed = self.race.time_limit().is_some();
        let you_done = self.race.result().map(|r| Finish { wpm: r.wpm as f32, accuracy: r.accuracy as f32, seconds: r.seconds as f32 });
        let mut rows: Vec<Standing> = std::iter::once(Standing {
            id: me,
            name: self.username.clone(),
            you: true,
            typed: self.race.correct_len() as u32,
            wpm: self.race.wpm(now) as f32,
            done: you_done,
            gone: false,
            order: net.finished.iter().position(|&id| id == me),
        })
        .chain(net.racers.iter().map(|r| Standing {
            id: r.id,
            name: r.name.clone(),
            you: false,
            typed: r.typed,
            wpm: r.wpm,
            done: r.done,
            gone: r.gone,
            order: net.finished.iter().position(|&id| id == r.id),
        }))
        .collect();
        rank(&mut rows, timed);
        rows
    }

    /// The home menu: squad races come first while you're in a squad.
    fn menu_items(&self) -> Vec<MenuItem> {
        let mut items = vec![MenuItem::Singleplayer, MenuItem::Multiplayer, MenuItem::Stats, MenuItem::Settings, MenuItem::Quit];
        if self.in_squad() {
            items.insert(0, MenuItem::Squad);
        }
        items
    }

    /// In a squad with at least one other player.
    fn in_squad(&self) -> bool {
        self.online.in_lobby() && self.online.visibility() == Visibility::Friends && self.online.members().len() > 1
    }

    fn activate_menu(&mut self, item: MenuItem, ctx: &egui::Context, now: f64) {
        match item {
            MenuItem::Squad => self.open_play(Group::Squad, now),
            MenuItem::Singleplayer => self.open_play(Group::Singleplayer, now),
            MenuItem::Multiplayer => self.open_play(Group::Multiplayer, now),
            MenuItem::Stats => {
                self.ui_sound(UiSound::Select, 1.0);
                self.navigate(Screen::Stats, Vec2::X, now);
            }
            MenuItem::Settings => self.open_settings(now),
            MenuItem::Quit => {
                self.ui_sound(UiSound::Back, 1.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn activate_squad(&mut self, item: SquadItem, now: f64) {
        match item {
            SquadItem::Squad => self.open_squad(now),
            SquadItem::Settings => self.open_settings(now),
        }
    }

    // ---- input -------------------------------------------------------------

    fn handle_input(&mut self, ctx: &egui::Context, now: f64) -> Vec<Nav> {
        // Global shortcuts.
        let (open_settings, quit, zoom) = ctx.input_mut(|i| {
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
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
        if self.squad_open {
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
                Screen::Results(_) => match n {
                    // Only Esc leaves; backspace is too easy to hit while finishing.
                    Nav::Back if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) => {}
                    Nav::Left | Nav::Right => {
                        let step = if n == Nav::Right { 1 } else { RESULT_ACTIONS - 1 };
                        self.results_focus = (self.results_focus + step) % RESULT_ACTIONS;
                        self.ui_sound(UiSound::Move, 1.0);
                    }
                    Nav::Activate => self.results_action(self.results_focus, now),
                    Nav::Shortcut(egui::Key::R, _) => self.results_action(1, now),
                    Nav::Shortcut(egui::Key::W, _) => self.results_action(2, now),
                    Nav::Back => self.go_home(now),
                    _ => {}
                },
                Screen::Replay => self.replay_nav(n, now),
                Screen::Lobby => self.lobby_nav(n, now),
                Screen::Custom => self.custom_nav(n, now),
                Screen::Racing | Screen::Settings | Screen::Stats => {}
            }
        }
        Vec::new()
    }

    fn home_nav(&mut self, n: Nav, ctx: &egui::Context, now: f64) {
        let items = self.menu_items();
        let menu_len = items.len();
        self.menu_selected = self.menu_selected.min(menu_len - 1);
        let squad_len = self.squad_items.len().max(1);
        match (self.home_focus, n) {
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
            (HomeFocus::Menu, Nav::Activate | Nav::Right) => {
                self.activate_menu(items[self.menu_selected], ctx, now);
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

    fn play_nav(&mut self, n: Nav, now: f64) {
        let Some(&group) = self.play_path.last() else {
            self.go_home(now);
            return;
        };
        let entries = group.entries();
        let len = entries.len();
        let tiles = shows_tiles(group);
        let (next, prev) = if tiles { (Nav::Right, Nav::Left) } else { (Nav::Down, Nav::Up) };
        let open = |i: usize| self.squad_block(entries[i]).is_none();
        // Next pickable entry in a direction, skipping blocked ones.
        let step = |from: usize, by: usize| (1..=len).map(|k| (from + k * by) % len).find(|&i| open(i)).unwrap_or(from);
        match n {
            _ if n == next || (tiles && n == Nav::Down) => {
                self.play_selected = step(self.play_selected, 1);
                self.ui_sound(UiSound::Move, 0.97);
            }
            _ if n == prev || (tiles && n == Nav::Up) => {
                self.play_selected = step(self.play_selected, len - 1);
                self.ui_sound(UiSound::Move, 1.03);
            }
            Nav::Activate | Nav::Right => self.play_activate(entries[self.play_selected.min(len - 1)], now),
            Nav::Back | Nav::Left => self.play_back_to(self.play_path.len() - 1, now),
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt => {
                if let Some(i) = number_index(key).filter(|&i| i < len) {
                    if let Some(why) = self.squad_block(entries[i]) {
                        self.ui_sound(UiSound::Back, 0.9);
                        self.toast(&format!("{why}."), now);
                    } else {
                        self.play_selected = i;
                        self.play_activate(entries[i], now);
                    }
                }
            }
            _ => {}
        }
    }

    fn race_input(&mut self, ctx: &egui::Context, now: f64) {
        let events = ctx.input(|i| i.events.clone());
        // Online: keys wait for the countdown, and the clock starts at "go"
        // for everyone, typing or not.
        let online = self.net.as_ref().map(|n| n.go_at);
        if let Some(go_at) = online {
            if now >= go_at {
                self.race.start_at(go_at);
            }
        }
        let waiting = online.is_some_and(|go| now < go);
        for event in events {
            match event {
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }
                    if online.is_some() && self.online.is_host() && self.net.as_ref().is_some_and(|n| n.round.is_some()) =>
                {
                    // The leader keeps the match going.
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("You lead this match. The round ends 50 s after the first finisher.", now);
                }
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } if online.is_some() => {
                    // Leaving an online race; the others race on.
                    self.net = None;
                    self.ui_sound(UiSound::Back, 1.0);
                    self.leave_net_race(now);
                    return;
                }
                _ if waiting => {}
                egui::Event::Key { key: egui::Key::Tab, pressed: true, .. } if online.is_some() => {}
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => match key {
                    egui::Key::Tab => self.new_passage(now),
                    // First Esc resets the race, a second one goes home.
                    egui::Key::Escape if self.race.has_started() => self.restart(now),
                    egui::Key::Escape => self.go_home(now),
                    egui::Key::Backspace if modifiers.ctrl || modifiers.alt => self.race.delete_word(now),
                    egui::Key::Backspace => self.race.backspace(now),
                    _ => {}
                },
                egui::Event::Text(text) => {
                    for c in text.chars() {
                        if self.race.type_char(c, now) == Keystroke::Wrong {
                            self.last_error_at = now;
                            let s = &self.settings.sound;
                            if s.error_sound {
                                self.sfx.error(s.style, s.volume);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(end) = self.round_end().filter(|&end| now >= end) {
            self.race.cut(end);
        }
        self.race.tick(now);
        if let Some(result) = self.race.result() {
            let in_round = self.net.as_ref().is_some_and(|n| n.round.is_some());
            let place = self.finish_online(&result, now);
            // Custom rounds earn XP but no places or bests.
            let place = if in_round { None } else { place };
            let xp_before = self.history.xp();
            let mut timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            // Replays are named by timestamp, so two races can't share one.
            if let Some(last) = self.history.records.last() {
                timestamp = timestamp.max(last.timestamp + 1);
            }
            self.history.push(RaceRecord {
                timestamp,
                passage: self.passage,
                wpm: result.wpm,
                accuracy: result.accuracy,
                seconds: result.seconds,
                mode: if in_round { "custom".into() } else { self.mode.id().to_string() },
                place,
            });
            if let Some(net) = self.net.as_mut().filter(|_| !in_round) {
                net.unsettled = Some((now, timestamp));
            }
            self.results_xp = (xp_before, self.history.xp());
            self.results_replay = None;
            if !result.inputs.is_empty() {
                let replay = Replay {
                    version: crate::replay::VERSION,
                    timestamp,
                    mode: self.mode.id().to_string(),
                    name: self.username.clone(),
                    text: self.race_text.clone(),
                    time_limit: self.race.time_limit(),
                    wpm: result.wpm,
                    accuracy: result.accuracy,
                    seconds: result.seconds,
                    inputs: result.inputs.clone(),
                };
                self.replays.save(&replay, &self.history);
                self.results_replay = self.replays.has(timestamp).then_some(timestamp);
            }
            self.results_focus = 0;
            self.ui_sound(UiSound::Select, 1.12);
            self.navigate(Screen::Results(result), Vec2::Y, now);
        }
    }

    /// Online: tell the others you finished, and work out your place.
    fn finish_online(&mut self, result: &RaceResult, now: f64) -> Option<(u8, u8)> {
        let me = self.online.me();
        let net = self.net.as_mut()?;
        let done = Finish { wpm: result.wpm as f32, accuracy: result.accuracy as f32, seconds: result.seconds as f32 };
        if !net.finished.contains(&me) {
            net.finished.push(me);
        }
        let msg = Msg::Progress { race: net.id, typed: self.race.correct_len() as u32, wpm: done.wpm, done: Some(done) };
        self.online.send(&msg, true);
        let place = self.standings(now).iter().position(|s| s.you).unwrap_or(0) + 1;
        let racers = self.net.as_ref().map_or(1, |n| n.racers.len() + 1);
        let place = (place.min(255) as u8, racers.min(255) as u8);
        if let Some(net) = &mut self.net {
            net.place = Some(place);
        }
        Some(place)
    }

    // ---- per-frame upkeep --------------------------------------------------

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
        let painter = ctx.layer_painter(egui::LayerId::background());
        background::paint(
            &painter,
            ctx.content_rect(),
            &background::Params {
                palette: &self.settings.palette,
                phase: self.bg_phase,
                intensity: bg.intensity * self.bg_calm,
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
}

impl eframe::App for TypeFever {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        widgets::set_glow(ui.ctx(), self.settings.selection_glow && !self.settings.reduce_motion);
        let ctx = ui.ctx().clone();
        let (now, dt, closing) =
            ui.input(|i| (i.time, i.stable_dt.min(0.1), i.viewport().close_requested()));

        if let Some(tr) = &self.transition {
            if now - tr.started >= TRANSITION_OUT {
                let tr = self.transition.take().unwrap();
                self.set_screen(tr.to, tr.dir, now);
            }
        }
        self.sync_settings(&ctx, now, closing);
        self.net_poll(&ctx, now);
        let settings_nav = self.handle_input(&ctx, now);
        self.paint_background(&ctx, dt);

        egui::Panel::top("top_bar")
            .frame(egui::Frame::new().inner_margin(Margin { left: 24, right: 20, top: 14, bottom: 4 }))
            .show_separator_line(false)
            .show(ui, |ui| self.top_bar(ui, now));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(Margin { left: 24, right: 24, top: 8, bottom: 16 }))
            .show(ui, |ui| {
                let (offset, alpha) = self.screen_motion(now);
                ui.multiply_opacity(alpha);
                let rect = ui.available_rect_before_wrap().translate(offset);
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| match self.screen {
                    Screen::Home => centered(ui, PAGE_WIDTH, |ui| self.home_screen(ui, now)),
                    Screen::Play => centered(ui, PAGE_WIDTH, |ui| self.play_screen(ui, now)),
                    Screen::Racing => centered(ui, CONTENT_WIDTH, |ui| self.race_screen(ui, now)),
                    Screen::Results(_) => centered(ui, PAGE_WIDTH, |ui| self.results_screen(ui, now)),
                    Screen::Stats => centered(ui, PAGE_WIDTH, |ui| self.stats_screen(ui, &settings_nav, now)),
                    Screen::Replay => centered(ui, PAGE_WIDTH, |ui| self.replay_screen(ui, now)),
                    Screen::Lobby => centered(ui, PAGE_WIDTH, |ui| self.lobby_screen(ui, now)),
                    Screen::Custom => centered(ui, PAGE_WIDTH, |ui| self.custom_screen(ui, now)),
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
        if self.squad_open {
            if matches!(self.screen, Screen::Racing) {
                self.squad_open = false;
            } else {
                self.squad_dialog(&ctx, now);
            }
        }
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

/// Lays out `add` in a column of at most `max_width`, centered.
fn centered(ui: &mut egui::Ui, max_width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width().min(max_width);
    let side = ((ui.available_width() - width) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui);
        });
    });
}

// ---- top bar & squad -------------------------------------------------------

impl TypeFever {
    fn top_bar(&mut self, ui: &mut egui::Ui, now: f64) {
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
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !matches!(self.screen, Screen::Home) {
                self.go_home(now);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let mut clicked = None;

                // Settings box, separate from the squad card.
                let (gear_rect, gear) = ui.allocate_exact_size(Vec2::splat(tile + 12.0), Sense::click());
                let gear_sel = squad_focused && self.squad_selected == 1;
                let hover = gear.hovered();
                ui.painter().rect(
                    gear_rect,
                    14.0,
                    pal.card.alpha(if hover { 0.95 } else { 0.8 }),
                    Stroke::new(1.0, pal.text.alpha(0.06)),
                    StrokeKind::Inside,
                );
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
                ui.painter().rect(card, 16.0, pal.card.alpha(0.8), Stroke::new(1.0, pal.text.alpha(0.06)), StrokeKind::Inside);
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

    fn paint_profile(&self, ui: &egui::Ui, r: Rect, pal: &Palette, show_name: bool) {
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

    fn paint_toast(&mut self, ctx: &egui::Context, now: f64) {
        let Some((text, since)) = &self.toast else { return };
        let age = (now - since) as f32;
        if age > 2.6 {
            self.toast = None;
            return;
        }
        let alpha = (age / 0.2).min(1.0) * ((2.6 - age) / 0.4).min(1.0);
        let pal = self.pal();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("toast")));
        let screen = ctx.content_rect();
        let label = format!("{}  {text}", icon::INFO);
        let galley = painter.layout_no_wrap(label, FontId::proportional(size::BODY), pal.text.alpha(alpha));
        let size = galley.size() + Vec2::new(28.0, 16.0);
        let rect = Rect::from_center_size(Pos2::new(screen.center().x, screen.bottom() - 40.0 + 10.0 * (1.0 - alpha)), size);
        painter.rect(rect, 12.0, pal.card.alpha(0.95 * alpha), Stroke::new(1.0, pal.accent.alpha(0.5 * alpha)), StrokeKind::Inside);
        painter.galley(rect.min + Vec2::new(14.0, 8.0), galley, pal.text.color());
    }
}

// ---- screens ---------------------------------------------------------------

impl TypeFever {
    fn home_screen(&mut self, ui: &mut egui::Ui, now: f64) {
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
                    widgets::card(&pal).inner_margin(Margin::same(14)).show(ui, |ui| {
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
                    widgets::card(&pal).inner_margin(Margin::same(14)).show(ui, |ui| {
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
    fn home_friends(&self) -> Vec<online::Friend> {
        self.friends.iter().filter(|f| f.online).cloned().collect()
    }

    /// Enter on a friend: join their squad if you can, otherwise invite them.
    fn friend_act(&mut self, i: usize, now: f64) {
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

    fn friend_invite(&mut self, i: usize, now: f64) {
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

    /// Play: breadcrumbs on top, then the open menu: big tiles when it only
    /// holds sub-menus, otherwise a list with the highlighted entry's details.
    fn play_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        let Some(&group) = self.play_path.last() else { return };
        let page_t = if self.settings.reduce_motion { 1.0 } else { ease_out(((now - self.play_page_since) / TRANSITION_IN) as f32) };
        let page_dir = self.play_dir;

        // ---- breadcrumbs
        ui.add_space(12.0);
        let mut crumbs = vec![(icon::HOUSE, "Home")];
        crumbs.extend(self.play_path.iter().map(|g| (g.glyph(), g.label())));
        let back_hint = match self.play_path.len() {
            1 => "home".to_string(),
            n => self.play_path[n - 2].label().to_lowercase(),
        };
        let crumb_clicked = breadcrumbs(ui, &pal, &crumbs, &back_hint);
        ui.add_space(20.0);

        // ---- body, sliding in from the side it came from
        ui.multiply_opacity(page_t);
        let body = ui.available_rect_before_wrap().translate(Vec2::new(page_dir * (1.0 - page_t) * 28.0, 0.0));
        let entries = group.entries();
        // Entries your squad status rules out can't be picked.
        let blocked: Vec<bool> = entries.iter().map(|&e| self.squad_block(e).is_some()).collect();
        if blocked.get(self.play_selected).copied().unwrap_or(false) {
            if let Some(i) = (0..entries.len()).find(|&i| !blocked[i]) {
                self.play_selected = i;
            }
        }
        let selected = self.play_selected.min(entries.len() - 1);
        let leader_name = self.online.members().iter().find(|m| m.id == self.online.host()).map_or_else(String::new, |m| m.name.clone());
        let racers = self.online.members().iter().filter(|m| !m.busy).count();
        let squad = self.in_squad().then_some((self.online.is_host(), leader_name.as_str(), racers));
        let mut hovered = None;
        let mut activate = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            if shows_tiles(group) {
                let (h, c) = group_tiles(ui, &pal, entries, selected, &blocked);
                hovered = h;
                activate = c;
                return;
            }
            let avail = ui.available_size();
            let stacked = avail.x < STACK_BELOW;
            let height = (avail.y - 16.0).clamp(420.0, 720.0);
            let mut list = |ui: &mut egui::Ui| {
                for (i, entry) in entries.iter().enumerate() {
                    let trailing = match entry {
                        Entry::Group(_) => Some(icon::CARET_RIGHT),
                        _ => entry.locked().map(|_| icon::LOCK_SIMPLE),
                    };
                    let resp = list_row(ui, &pal, entry.glyph(), entry.label(), entry.hint(), Some(NUMBER_KEYS[i]), trailing, i == selected, blocked[i]);
                    if blocked[i] {
                        resp.on_hover_text(self.squad_block(*entry).unwrap_or_default());
                    } else {
                        if widgets::hover_started(ui.ctx(), &resp) {
                            hovered = Some(i);
                        }
                        if resp.clicked() {
                            activate = Some(i);
                        }
                    }
                    ui.add_space(6.0);
                }
            };
            let mut start_clicked = false;
            if stacked {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    widgets::card(&pal).inner_margin(Margin::same(14)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        list(ui);
                    });
                    ui.add_space(16.0);
                    start_clicked = entry_panel(ui, &pal, entries[selected], &self.history, 420.0, squad);
                });
            } else {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(380.0, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                        widgets::card(&pal).inner_margin(Margin::same(14)).show(ui, |ui| {
                            ui.set_min_size(Vec2::new(ui.available_width(), height - 28.0));
                            list(ui);
                        });
                    });
                    ui.add_space(24.0);
                    let w = ui.available_width();
                    ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                        start_clicked = entry_panel(ui, &pal, entries[selected], &self.history, height, squad);
                    });
                });
            }
            if start_clicked {
                activate = Some(selected);
            }
        });

        if let Some(i) = hovered {
            self.ui_sound(UiSound::Hover, 1.0);
            self.play_selected = i;
        }
        if let Some(i) = activate {
            self.play_selected = i;
            self.play_activate(entries[i], now);
        }
        if let Some(depth) = crumb_clicked {
            self.play_back_to(depth, now);
        }
    }

    /// The text card: typed text, caret, space marker, and the ghost's caret.
    fn passage_card(&self, ui: &mut egui::Ui, pal: &Palette, race: &Race, now: f64, ghost_at: Option<usize>, shake: f32) {
        let pal = pal.clone();
        let timed = race.time_limit().is_some();
        let look = &self.settings.race;
        let narrow = ui.available_width() < 520.0;
        widgets::card(&pal)
            .fill(pal.card.alpha(0.9))
            .inner_margin(Margin::same(if narrow { 16 } else { 28 }))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let job = passage_job(race, &pal, self.settings.fonts.passage_size, ui.available_width());
                let galley = ui.painter().layout_job(job);
                // After a space at a wrap, the caret belongs at the start of the next line.
                let cursor = galley.pos_from_cursor(next_row_cursor(race.typed_len()));
                let ctx = ui.ctx().clone();

                // Timed modes have a long text: show three lines that follow the caret.
                let line_h = (self.settings.fonts.passage_size * 1.6).round();
                let (view_h, scroll) = if timed {
                    let line = (cursor.min.y / line_h).floor();
                    let target = ((line - 1.0).max(0.0) * line_h).min((galley.size().y - 3.0 * line_h).max(0.0));
                    (3.0 * line_h, ctx.animate_value_with_time(egui::Id::unique("passage_scroll"), target, 0.18))
                } else {
                    (galley.size().y, 0.0)
                };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x, view_h), Sense::hover());
                let origin = rect.min + Vec2::new(shake, -scroll);
                let painter = ui.painter().with_clip_rect(rect.expand2(Vec2::new(8.0, 0.0)));
                let glide = if look.smooth_caret && !self.settings.reduce_motion { 0.07 } else { 0.0 };
                let cx = ctx.animate_value_with_time(egui::Id::unique("caret_x"), cursor.min.x, glide);
                let cy = ctx.animate_value_with_time(egui::Id::unique("caret_y"), cursor.min.y, glide);
                let blink_on = race.has_started() || !look.caret_blink || (now * 2.0).fract() < 0.5;
                // Width of the letter under the caret, for block and underline carets.
                let next_glyph = galley.pos_from_cursor(CCursor::new(race.typed_len() + 1));
                let glyph_w = if (next_glyph.min.y - cursor.min.y).abs() < 1.0 && next_glyph.min.x > cursor.min.x {
                    next_glyph.min.x - cursor.min.x
                } else {
                    self.settings.fonts.passage_size * 0.5
                };
                let caret_w = ctx.animate_value_with_time(egui::Id::unique("caret_w"), glyph_w, glide);
                // A space you still have to type is invisible, and at the end of
                // a line it looks like the next word comes straight away. Mark it
                // with a small "⎵" so it's clear a space is next.
                if look.space_marker && !race.is_finished() && race.text().get(race.typed_len()) == Some(&' ') {
                    // Mid-line the marker fills the space itself; at the end of a
                    // line there's room, so it can be a bit wider.
                    let next = galley.pos_from_cursor(CCursor::new(race.typed_len() + 1));
                    // The space at a wrap stays on its row, so look at the letter after it.
                    let after = galley.pos_from_cursor(CCursor::new(race.typed_len() + 2));
                    let line_end = after.min.y > cursor.min.y + 1.0;
                    let w = if line_end { self.settings.fonts.passage_size * 0.5 } else { (next.min.x - cursor.min.x - 4.0).max(4.0) };
                    let base = origin.y + cursor.max.y - cursor.height() * 0.2;
                    let l = origin.x + cursor.min.x + if line_end { 4.0 } else { 2.0 };
                    let r = l + w;
                    let tick = cursor.height() * 0.14;
                    let stroke = Stroke::new(2.0, pal.accent.alpha(0.85));
                    painter.line(vec![Pos2::new(l, base - tick), Pos2::new(l, base), Pos2::new(r, base), Pos2::new(r, base - tick)], stroke);
                }
                if blink_on && !race.is_finished() {
                    let h = cursor.height();
                    match look.caret_style {
                        CaretStyle::Line => {
                            let caret = Rect::from_min_size(origin + Vec2::new(cx - 1.0, cy + 3.0), Vec2::new(2.5, h - 6.0));
                            painter.rect_filled(caret, 1.0, pal.accent.color());
                        }
                        CaretStyle::Block => {
                            // Drawn under the text, so the letter stays readable.
                            let caret = Rect::from_min_size(origin + Vec2::new(cx, cy + 3.0), Vec2::new(caret_w, h - 6.0));
                            painter.rect_filled(caret, 3.0, pal.accent.alpha(0.35));
                        }
                        CaretStyle::Underline => {
                            let caret = Rect::from_min_size(origin + Vec2::new(cx, cy + h * 0.82), Vec2::new(caret_w, 3.0));
                            painter.rect_filled(caret, 1.5, pal.accent.color());
                        }
                    }
                }
                // The ghost: a faint dashed caret wherever it has got to.
                if let Some(at) = ghost_at.filter(|&a| a < race.text().len() && race.has_started()) {
                    let g = galley.pos_from_cursor(next_row_cursor(at));
                    let gx = ctx.animate_value_with_time(egui::Id::unique("ghost_x"), g.min.x, glide);
                    let gy = ctx.animate_value_with_time(egui::Id::unique("ghost_y"), g.min.y, glide);
                    let top = origin + Vec2::new(gx - 1.0, gy + 3.0);
                    let h = g.height() - 6.0;
                    let dash: f32 = 5.0;
                    let mut y = 0.0;
                    while y < h {
                        let seg = Rect::from_min_size(top + Vec2::new(0.0, y), Vec2::new(2.0, dash.min(h - y)));
                        painter.rect_filled(seg, 1.0, pal.accent.alpha(0.5));
                        y += dash * 1.8;
                    }
                }
                painter.galley(origin, galley, pal.text.color());
            });
    }

    fn race_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        // The ghost runs on your race's clock: it starts with your first key.
        let ghost_t = if self.race.has_started() { self.race.elapsed(now) } else { -1.0 };
        if let Some(g) = &mut self.ghost {
            g.head.seek(&g.replay, ghost_t);
        }
        let race = &self.race;
        ui.add_space(24.0);

        let progress = ui.ctx().animate_value_with_time(egui::Id::unique("progress"), race.progress_at(now), 0.15);
        let timed = race.time_limit().is_some();
        let look = self.settings.race.clone();
        if let (Some(round), Some(m)) = (self.net.as_ref().and_then(|n| n.round.as_ref()), &self.custom_match) {
            let score = m.score();
            let mut line = format!("{}  Round {} of {}   ·   {} {} – {} {}", icon::SWORD, round.round, round.rounds, custom::TEAMS[0], score[0], score[1], custom::TEAMS[1]);
            let first_done = self.net.as_ref().is_some_and(|n| n.racers.iter().any(|r| r.done.is_some())) || race.is_finished();
            if let Some(end) = self.round_end().filter(|_| first_done) {
                line += &format!("   ·   round ends in {:.0} s", (end - now).max(0.0).ceil());
            }
            ui.label(egui::RichText::new(line).size(size::BODY).color(pal.text_dim.color()));
            ui.add_space(14.0);
        }
        if self.net.is_some() {
            // Online: everyone, best first.
            let standings = self.standings(now);
            let total = race.text().len().max(1) as f32;
            let lead = standings.iter().map(|s| s.typed).max().unwrap_or(0).max(1) as f32;
            let team = |id: u64| self.custom_match.as_ref().filter(|_| self.net.as_ref().is_some_and(|n| n.round.is_some())).and_then(|m| m.team_of(id));
            let names: Vec<String> = standings
                .iter()
                .map(|s| {
                    let name = if s.gone { format!("{} (left)", s.name) } else { s.name.clone() };
                    match team(s.id) {
                        Some(t) => format!("{name}  ·  {}", custom::TEAMS[t as usize]),
                        None => name,
                    }
                })
                .collect();
            // Rows keep a fixed order (you, then join order) so they don't
            // jump around while you type; places show as racers finish.
            let join_order = |id: u64| self.net.as_ref().and_then(|n| n.racers.iter().position(|r| r.id == id)).unwrap_or(0);
            let mut rows: Vec<usize> = (0..standings.len()).collect();
            rows.sort_by_key(|&i| (!standings[i].you, join_order(standings[i].id)));
            for i in rows {
                let s = &standings[i];
                let share = if timed { s.typed as f32 / lead * race.progress_at(now) } else { s.typed as f32 / total };
                let shown = if s.you { progress } else { share };
                let p = ui.ctx().animate_value_with_time(egui::Id::unique(("net_progress", s.id)), shown, 0.15);
                let wpm = match s.done {
                    Some(f) => Some(f.wpm as f64),
                    None if s.you => look.live_stats.then(|| race.wpm(now)),
                    None => look.live_stats.then_some(s.wpm as f64),
                };
                racer_row(
                    ui,
                    &pal,
                    &Racer {
                        name: &names[i],
                        seed: (s.id % 3) as usize,
                        progress: p,
                        wpm,
                        you: s.you,
                        avatar: self.avatars.get(&s.id).map(|t| t.id()),
                        place: s.done.map(|_| i + 1),
                    },
                );
                ui.add_space(10.0);
            }
            ui.add_space(10.0);
        } else if look.progress_bar {
            let mut racers = vec![Racer {
                name: &self.username,
                seed: 0,
                progress,
                wpm: look.live_stats.then(|| race.wpm(now)),
                you: true,
                avatar: self.avatars.get(&self.online.me()).map(|t| t.id()),
                place: None,
            }];
            if let Some(g) = &self.ghost {
                let gt = g.head.now(&g.replay);
                racers.push(Racer {
                    name: "Ghost",
                    seed: 1,
                    progress: ui.ctx().animate_value_with_time(egui::Id::unique("ghost_progress"), g.head.race.progress_at(gt), 0.15),
                    wpm: look.live_stats.then(|| g.head.race.wpm(gt)),
                    you: false,
                    avatar: None,
                    place: None,
                });
            }
            for r in &racers {
                racer_row(ui, &pal, r);
                ui.add_space(10.0);
            }
            ui.add_space(10.0);
        } else {
            ui.add_space(42.0);
        }

        let since_err = (now - self.last_error_at) as f32;
        let shake = if since_err < 0.2 && !self.settings.reduce_motion {
            (since_err * 90.0).sin() * 5.0 * (1.0 - since_err / 0.2)
        } else {
            0.0
        };
        let ghost_at = self.ghost.as_ref().map(|g| g.head.race.typed_len());
        self.passage_card(ui, &pal, race, now, ghost_at, shake);

        ui.add_space(24.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 40.0;
            if look.live_stats {
                // With racer rows, wpm sits at the end of your row instead.
                if !look.progress_bar {
                    widgets::big_stat(ui, &pal, "wpm", &format!("{:.0}", race.wpm(now)), pal.accent.color());
                }
                widgets::big_stat(ui, &pal, "accuracy", &format!("{:.0}%", race.accuracy() * 100.0), pal.text.color());
            } else if !timed {
                return;
            }
            // Timed modes keep their clock even with live stats off.
            match race.remaining(now) {
                Some(left) => widgets::big_stat(ui, &pal, "time left", &format_time(left.ceil()), pal.text.color()),
                None => widgets::big_stat(ui, &pal, "time", &format_time(race.elapsed(now)), pal.text.color()),
            }
        });

        let countdown = self.net.as_ref().map(|n| n.go_at - now);
        if let Some(left) = countdown {
            if left > -0.7 {
                paint_countdown(ui.ctx(), &pal, left);
            }
        } else if !race.has_started() {
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(format!("{}  {}  ·  start typing to begin", self.mode.glyph(), self.mode.label()))
                    .color(pal.text_dim.color())
                    .size(size::BODY),
            );
        }
        ui.add_space(24.0);
        let hints: &[(&str, &str)] = if self.net.is_some() {
            &[("esc", "leave race"), ("ctrl ⌫", "delete word")]
        } else if race.has_started() {
            &[("tab", "new text"), ("esc", "restart"), ("ctrl ⌫", "delete word")]
        } else {
            &[("tab", "new text"), ("esc", "home")]
        };
        key_hints(ui, &pal, hints);
    }

    fn results_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        let Screen::Results(result) = &self.screen else { return };
        let text = pal.text.color();
        let mut action = None;
        let mode = self.mode;
        let focus = self.results_focus;
        let (xp_before, xp_after) = self.results_xp;
        let since = now - self.screen_since;
        let online = self.net.is_some() && self.online.in_lobby();
        let host = self.online.is_host();
        let public_lobby = self.online.visibility() == Visibility::Public;
        let standings = if self.net.is_some() { self.standings(now) } else { Vec::new() };
        // A custom match round: the scoreboard instead of the standings.
        let round = self.net.as_ref().and_then(|n| n.round.clone());
        let custom = round.as_ref().and(self.custom_match.clone());
        let match_status = custom.as_ref().map(|m| self.match_status(m, round.as_ref().map_or(1, |r| r.round), now));
        let mut names: HashMap<u64, String> = self.online.members().iter().map(|m| (m.id, m.name.clone())).collect();
        names.insert(self.online.me(), format!("{} (you)", self.username));
        let avatars: HashMap<u64, egui::TextureId> = self.avatars.iter().map(|(k, v)| (*k, v.id())).collect();
        // Esc home lives up here, like on every other page, not in the buttons.
        ui.add_space(12.0);
        let mut go_home = false;
        if breadcrumbs(ui, &pal, &[(icon::HOUSE, "Home"), (icon::FLAG_CHECKERED, "Results")], "home") == Some(0) {
            go_home = true;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(20.0);
            let t = if self.settings.reduce_motion { 1.0 } else { ease_out(((since - 0.3) / (XP_ANIM - 0.3)) as f32) };
            level_card(ui, &pal, xp_before, xp_after, t);
            ui.add_space(20.0);
            if let (Some(m), Some(status)) = (&custom, &match_status) {
                let round_no = round.as_ref().map_or(1, |r| r.round);
                match_card(ui, &pal, m, round_no, &names, &standings, status);
                ui.add_space(20.0);
            } else if !standings.is_empty() {
                standings_card(ui, &pal, &standings, &avatars);
                ui.add_space(20.0);
            }

            widgets::chip(ui, &pal, mode.glyph(), mode.label());
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 40.0;
                widgets::big_stat(ui, &pal, "wpm", &format!("{:.0}", result.wpm), pal.accent.color());
                widgets::big_stat(ui, &pal, "accuracy", &format!("{:.1}%", result.accuracy * 100.0), text);
                widgets::big_stat(ui, &pal, "time", &format_time(result.seconds), text);
                widgets::big_stat(ui, &pal, "errors", &result.errors.to_string(), text);
            });

            ui.add_space(16.0);
            let unlock = (since / RESULTS_LOCK).clamp(0.0, 1.0) as f32;
            ui.horizontal_wrapped(|ui| {
                if unlock < 1.0 {
                    ui.multiply_opacity(0.35 + 0.4 * unlock);
                    ui.disable();
                }
                let buttons = if let Some(m) = custom.as_ref().filter(|_| online) {
                    let next = match (host, m.is_over()) {
                        (true, true) => "Rematch",
                        (true, false) => "Next round now",
                        (false, _) => "Next round (leader)",
                    };
                    [
                        (icon::SWORD, "Match setup", "enter"),
                        (icon::FLAG_CHECKERED, next, "r"),
                        (icon::PLAY, "Watch replay", "w"),
                    ]
                } else if online {
                    [
                        (icon::HANDSHAKE, if public_lobby { "Back to lobby" } else { "Squad menu" }, "enter"),
                        (icon::FLAG_CHECKERED, if host { "Next race" } else { "Next race (host)" }, "r"),
                        (icon::PLAY, "Watch replay", "w"),
                    ]
                } else {
                    [
                        (icon::FLAG_CHECKERED, "Next race", "enter"),
                        (icon::ARROW_COUNTER_CLOCKWISE, "Retry text", "r"),
                        (icon::PLAY, "Watch replay", "w"),
                    ]
                };
                for (i, (glyph, label, key)) in buttons.into_iter().enumerate() {
                    let resp = action_button(ui, &pal, glyph, label, key, i == 0);
                    let ft = ui.ctx().animate_bool_with_time(egui::Id::unique(("results_focus", i)), i == focus && unlock >= 1.0, 0.12);
                    widgets::focus_ring(ui.painter(), resp.rect, 10.0, ft, &pal);
                    if resp.clicked() {
                        action = Some(i);
                    }
                }
            });
            ui.add_space(6.0);
            if custom.is_some() && online {
                key_hints(ui, &pal, &[("h l", "choose"), ("enter", "match setup"), ("r", "next round"), ("w", "replay")]);
            } else if online {
                key_hints(ui, &pal, &[("h l", "choose"), ("enter", if public_lobby { "lobby" } else { "squad menu" }), ("r", "next race"), ("w", "replay")]);
            } else {
                key_hints(ui, &pal, &[("h l", "choose"), ("enter", "select"), ("r", "retry"), ("w", "replay")]);
            }

            ui.add_space(20.0);
            widgets::section_label(ui, &pal, icon::CHART_LINE_UP, "speed over this race");
            let points: PlotPoints = result.samples.iter().map(|s| [s.t, s.wpm]).collect();
            widgets::chart(ui, &pal, "race_plot", points, "seconds");

            ui.add_space(20.0);
            widgets::section_label(ui, &pal, icon::TARGET, "most missed keys");
            let mut missed: Vec<_> = result.missed.iter().collect();
            missed.sort_by(|a, b| b.1.cmp(a.1));
            ui.horizontal_wrapped(|ui| {
                if missed.is_empty() {
                    ui.label(egui::RichText::new(format!("{}  none, flawless!", icon::SPARKLE)).color(pal.text_dim.color()));
                }
                for (c, n) in missed.into_iter().take(8) {
                    let key = if *c == ' ' { "space".to_string() } else { c.to_string() };
                    widgets::chip(ui, &pal, "", &format!("{key}  ×{n}"));
                }
            });
        });
        if go_home {
            self.go_home(now);
        } else if let Some(i) = action {
            self.results_action(i, now);
        }
    }

    fn lobby_nav(&mut self, n: Nav, now: f64) {
        if self.code_entry.is_some() {
            return;
        }
        let in_lobby = self.online.in_lobby();
        match n {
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
                egui::Key::X if in_lobby => self.leave_lobby(now),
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
    fn open_invites(&mut self, now: f64) {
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

    fn invite_friend(&mut self, i: usize, now: f64) {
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

    fn set_lobby_mode(&mut self, mode: GameMode, now: f64) {
        if !self.online.is_host() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Only the host can change the mode.", now);
            return;
        }
        self.ui_sound(UiSound::Move, 1.0);
        self.online.set_lobby_mode(mode.id());
    }

    fn copy_code(&mut self, now: f64) {
        if let Some(code) = self.online.code() {
            self.copy_text = Some(code);
            self.ui_sound(UiSound::Select, 1.1);
            self.toast("Lobby code copied. Friends paste it with p in their lobby screen.", now);
        }
    }

    /// Custom match setup: two teams side by side, then mode and rounds.
    fn custom_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        ui.add_space(12.0);
        let crumbs = [(icon::HOUSE, "Home"), (Group::Squad.glyph(), "Squad race"), (icon::SWORD, "Custom match")];
        match breadcrumbs(ui, &pal, &crumbs, "back") {
            Some(0) => self.go_home(now),
            Some(1) => self.custom_nav(Nav::Back, now),
            _ => {}
        }
        ui.add_space(20.0);

        enum Act {
            Select(usize, u8),
            Team(u64, u8),
            Mode(GameMode),
            Rounds(u8),
            Nav(Nav),
        }
        let mut act = None;
        let setup = self.custom_setup();
        let rows = self.custom_rows(&setup);
        let sel = Some(self.custom_sel).filter(|&i| rows.get(i).is_some_and(|r| r.1 == self.custom_team));
        let view = self.custom_team;
        let leader = self.online.is_host();
        let me = self.online.me();
        let owner = self.online.host();
        let dim = pal.text_dim.color();
        let biggest = (0..2u8).map(|t| rows.iter().filter(|r| r.1 == t).count()).max().unwrap_or(0).max(1);

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // ---- teams: side by side, or one at a time on narrow windows
            let narrow = ui.available_width() < 760.0 || (cfg!(debug_assertions) && std::env::var_os("TYPEFEVER_DEV_NARROW").is_some());
            if narrow {
                ui.horizontal(|ui| {
                    for (glyph, to, enabled) in [(icon::CARET_LEFT, 0u8, view == 1), (icon::CARET_RIGHT, 1u8, view == 0)] {
                        if to == 1 {
                            let label = format!("{}  ·  {} of 2", custom::TEAMS[view as usize], view + 1);
                            ui.label(egui::RichText::new(label).size(size::BODY).color(dim));
                        }
                        let resp = ui.add_enabled(enabled, egui::Button::new(egui::RichText::new(glyph).size(size::LABEL)).frame(false));
                        if resp.clicked() {
                            act = Some(Act::Nav(if to == 0 { Nav::Left } else { Nav::Right }));
                        }
                    }
                });
                ui.add_space(8.0);
            }
            let shown: Vec<u8> = if narrow { vec![view] } else { vec![0, 1] };
            ui.columns(shown.len(), |cols| {
                for (ui, &team) in cols.iter_mut().zip(&shown) {
                    widgets::card(&pal).inner_margin(Margin::same(14)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let players: Vec<(usize, &(online::Member, u8))> = rows.iter().enumerate().filter(|(_, r)| r.1 == team).collect();
                        ui.horizontal(|ui| {
                            let glyph = if team == 0 { icon::SHIELD } else { icon::SWORD };
                            ui.label(egui::RichText::new(format!("{glyph}  {}", custom::TEAMS[team as usize])).size(size::TITLE).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let n = players.len();
                                ui.label(egui::RichText::new(if n == 1 { "1 player".into() } else { format!("{n} players") }).size(size::SMALL).color(dim));
                            });
                        });
                        ui.add_space(10.0);
                        for (i, (m, _)) in &players {
                            let selected = Some(*i) == sel;
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
                            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                            let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("custom_sel", m.id)), selected, 0.12);
                            widgets::highlight(ui.painter(), rect, 12.0, hover, t, &pal);
                            let painter = ui.painter();
                            let av = Rect::from_min_size(rect.min + Vec2::new(12.0, 8.0), Vec2::splat(40.0));
                            match self.avatars.get(&m.id) {
                                Some(tex) => widgets::avatar_image(painter, av, tex.id()),
                                None => {
                                    let initials: String = m.name.chars().take(2).collect::<String>().to_uppercase();
                                    widgets::avatar(painter, av, &initials, &pal, (m.id % 3) as usize);
                                }
                            }
                            let (level, progress) = if m.id == me { self.history.level() } else { (m.level.unwrap_or(1), m.progress) };
                            widgets::level_ring(painter, av, level, progress, &pal);
                            let name = if m.id == me { format!("{} (you)", m.name) } else { m.name.clone() };
                            let mut x = painter.text(Pos2::new(av.right() + 20.0, rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(size::LABEL), pal.text.color()).right() + 10.0;
                            if m.id == owner {
                                x = painter.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, icon::CROWN, FontId::proportional(size::SMALL), pal.accent.color()).right() + 10.0;
                            }
                            if m.busy {
                                painter.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, format!("{}  in a solo race", icon::HOURGLASS), FontId::proportional(size::SMALL), dim);
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                act = Some(if selected && leader { Act::Team(m.id, 1 - team) } else { Act::Select(*i, team) });
                            }
                            ui.add_space(4.0);
                        }
                        // Even card heights.
                        let missing = biggest - players.len();
                        if players.is_empty() {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
                            ui.painter().text(rect.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, "No one yet", FontId::proportional(size::BODY), dim);
                            ui.add_space(4.0 + (missing.saturating_sub(1)) as f32 * 60.0);
                        } else {
                            ui.add_space(missing as f32 * 60.0);
                        }
                    });
                }
            });
            ui.add_space(16.0);

            // ---- mode and rounds
            widgets::card(&pal).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::section_label(ui, &pal, icon::FLAG_CHECKERED, if leader { "mode" } else { "mode (the leader picks)" });
                ui.horizontal_wrapped(|ui| {
                    for m in ONLINE_MODES {
                        if action_button(ui, &pal, m.glyph(), m.label(), "", m.id() == setup.mode).clicked() {
                            act = Some(Act::Mode(m));
                        }
                    }
                });
                ui.add_space(14.0);
                widgets::section_label(ui, &pal, icon::TROPHY, "rounds");
                ui.horizontal_wrapped(|ui| {
                    for n in custom::ROUNDS {
                        let label = if n == 1 { "1 round".to_string() } else { format!("Best of {n}") };
                        if action_button(ui, &pal, icon::FLAG_CHECKERED, &label, "", n == setup.rounds).clicked() {
                            act = Some(Act::Rounds(n));
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Everyone types the same text each round. The team with the higher average speed takes it; a round ends 50 s after its first finisher.")
                        .size(size::SMALL)
                        .color(dim),
                );
                ui.add_space(16.0);
                if leader {
                    if action_button(ui, &pal, icon::PLAY, "Start match", "enter", true).clicked() {
                        act = Some(Act::Nav(Nav::Activate));
                    }
                } else {
                    let leader = self.leader_name();
                    ui.label(egui::RichText::new(format!("{}  Waiting for {leader} to start the match", icon::HOURGLASS)).size(size::BODY).color(dim));
                }
            });
            ui.add_space(12.0);
            let mut legend: Vec<(&str, &str, &str, Option<Nav>)> = vec![("h j k l", icon::ARROWS_OUT_CARDINAL, "move", None)];
            if leader {
                legend.push(("H L", icon::ARROWS_LEFT_RIGHT, "move to team", None));
                legend.push(("s", icon::SHUFFLE, "shuffle", Some(Nav::Shortcut(egui::Key::S, egui::Modifiers::NONE))));
                legend.push(("m", icon::FLAG_CHECKERED, "mode", Some(Nav::Shortcut(egui::Key::M, egui::Modifiers::NONE))));
                legend.push(("r", icon::TROPHY, "rounds", Some(Nav::Shortcut(egui::Key::R, egui::Modifiers::NONE))));
            }
            legend.push(("esc", icon::ARROW_LEFT, "back", Some(Nav::Back)));
            let items: Vec<(&str, &str, &str)> = legend.iter().map(|(k, g, l, _)| (*k, *g, *l)).collect();
            if let Some(n) = icon_legend(ui, &pal, &items).and_then(|i| legend[i].3) {
                act = Some(Act::Nav(n));
            }
        });

        match act {
            Some(Act::Select(i, team)) => {
                self.custom_sel = i;
                self.custom_team = team;
                self.ui_sound(UiSound::Move, 1.0);
            }
            Some(Act::Team(id, team)) => {
                self.custom_edit(now, |s, ids| s.place(ids, id, team));
                self.custom_select(id);
            }
            Some(Act::Mode(m)) => self.custom_edit(now, |s, _| s.mode = m.id().to_string()),
            Some(Act::Rounds(n)) => self.custom_edit(now, |s, _| s.rounds = n),
            Some(Act::Nav(n)) => self.custom_nav(n, now),
            None => {}
        }
    }

    fn lobby_screen(&mut self, ui: &mut egui::Ui, now: f64) {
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
            Some(Act::Leave) => self.leave_lobby(now),
            Some(Act::Mode(m)) => self.set_lobby_mode(m, now),
            None => {}
        }
    }

    // ---- squad dialog ------------------------------------------------------

    fn open_squad(&mut self, now: f64) {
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

    fn close_squad(&mut self) {
        self.squad_open = false;
        self.invite_open = false;
        self.code_entry = None;
        self.ui_sound(UiSound::Back, 1.0);
    }

    /// Who's in your squad: the lobby's members, or just you.
    fn squad_members(&self) -> Vec<online::Member> {
        if self.online.in_lobby() {
            return self.online.members().to_vec();
        }
        vec![online::Member { id: self.online.me(), name: self.username.clone(), level: Some(self.history.level().0), progress: self.history.level().1, busy: false }]
    }

    fn squad_nav(&mut self, n: Nav, now: f64) {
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
                egui::Key::X => match selected {
                    Some(id) if id != self.online.me() => self.kick(id, now),
                    _ => {}
                },
                egui::Key::Q if self.online.in_lobby() => {
                    self.squad_open = false;
                    self.leave_lobby(now);
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Open a squad member's profile on the stats page, compared with yours.
    fn view_profile(&mut self, id: u64, now: f64) {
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

    fn make_leader(&mut self, id: u64, now: f64) {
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
    fn kick(&mut self, id: u64, now: f64) {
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

    fn squad_dialog(&mut self, ctx: &egui::Context, now: f64) {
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
                    if self.online.in_lobby() && action_button(ui, &pal, icon::SIGN_OUT, "Leave squad", "q", false).clicked() {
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
                        legend.push(("x", icon::USER_MINUS, kick, Some(SquadAct::Kick(m.id))));
                    }
                }
                None => legend.push(("enter", icon::PAPER_PLANE_TILT, "invite".into(), Some(SquadAct::Invite))),
            }
            let items: Vec<(&str, &str, &str)> = legend.iter().map(|(k, g, l, _)| (*k, *g, l.as_str())).collect();
            if let Some(i) = icon_legend(ui, &pal, &items) {
                if let Some(a) = legend[i].3 {
                    act = Some(a);
                }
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
            Some(SquadAct::Leave) => {
                self.squad_open = false;
                self.leave_lobby(now);
            }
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

    fn replay_nav(&mut self, n: Nav, now: f64) {
        let Some(v) = &mut self.replay_view else { return };
        let end = v.replay.seconds;
        let mut sound = Some(UiSound::Move);
        match n {
            Nav::Activate => {
                if !v.playing && v.t >= end {
                    v.t = 0.0;
                }
                v.playing = !v.playing;
            }
            Nav::Left => v.t = (v.t - 2.0).max(0.0),
            Nav::Right => v.t = (v.t + 2.0).min(end),
            // Jump between mistakes.
            Nav::BigLeft => v.t = v.mistakes.iter().rev().find(|&&m| m < v.t - 0.3).map_or(0.0, |m| (m - 0.6).max(0.0)),
            Nav::BigRight => {
                if let Some(m) = v.mistakes.iter().find(|&&m| m > v.t + 0.7) {
                    v.t = (m - 0.6).max(0.0);
                }
            }
            Nav::Up | Nav::Down => {
                let i = SPEEDS.iter().position(|&s| s == v.speed).unwrap_or(1);
                let i = if n == Nav::Up { (i + 1).min(SPEEDS.len() - 1) } else { i.saturating_sub(1) };
                v.speed = SPEEDS[i];
            }
            Nav::Shortcut(egui::Key::Num0 | egui::Key::Home, _) => v.t = 0.0,
            Nav::Shortcut(egui::Key::G, _) => {
                let ts = v.replay.timestamp;
                self.replay_view = None;
                self.ui_sound(UiSound::Select, 1.0);
                self.start_ghost(ts, now);
                return;
            }
            Nav::Back => {
                self.close_replay(now);
                return;
            }
            _ => sound = None,
        }
        if let Some(s) = sound {
            self.ui_sound(s, 1.0);
        }
    }

    fn replay_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        let Some(mut v) = self.replay_view.take() else { return };
        let end = v.replay.seconds;
        if v.playing {
            v.t += f64::from(ui.input(|i| i.stable_dt).min(0.1)) * v.speed;
            if v.t >= end {
                v.t = end;
                v.playing = false;
            }
        }
        v.head.seek(&v.replay, v.t);
        let rt = v.head.now(&v.replay);

        ui.add_space(12.0);
        let mode = GameMode::from_id(&v.replay.mode);
        let title = match v.number {
            Some(n) => format!("Replay #{n}"),
            None => "Replay".to_string(),
        };
        let from_results = matches!(v.back, Screen::Results(_));
        let crumbs = if from_results {
            vec![(icon::HOUSE, "Home"), (icon::FLAG_CHECKERED, "Results"), (icon::PLAY, title.as_str())]
        } else {
            vec![(icon::HOUSE, "Home"), (icon::CHART_LINE_UP, "Stats"), (icon::PLAY, title.as_str())]
        };
        let mut close = false;
        let mut home = false;
        match breadcrumbs(ui, &pal, &crumbs, "back") {
            Some(0) => home = true,
            Some(1) => close = true,
            _ => {}
        }
        ui.add_space(16.0);

        let race = &v.head.race;
        let look = &self.settings.race;
        racer_row(
            ui,
            &pal,
            &Racer {
                name: &v.replay.name,
                seed: 0,
                progress: race.progress_at(rt),
                wpm: Some(race.wpm(rt)),
                you: true,
                avatar: None,
                place: None,
            },
        );
        ui.add_space(20.0);
        let _ = look;
        self.passage_card(ui, &pal, race, rt, None, 0.0);
        ui.add_space(18.0);

        // ---- timeline
        let mut seek = None;
        let mut toggle = false;
        let mut speed = None;
        widgets::card(&pal).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let glyph = if v.playing { icon::PAUSE } else { icon::PLAY };
                let (b, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                ui.painter().rect_filled(b, 10.0, pal.accent.alpha(0.15 + 0.1 * hover));
                paint_icon(ui.painter(), b, glyph, 18.0, pal.accent.color());
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    toggle = true;
                }
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(format!("{}  /  {}", format_time(v.t), format_time(end)))
                        .size(size::BODY)
                        .color(pal.text.color()),
                );
                if let Some(m) = mode {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new(format!("{}  {}", m.glyph(), m.label())).size(size::SMALL).color(pal.text_dim.color()));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for &sp in SPEEDS.iter().rev() {
                        let on = sp == v.speed;
                        let label = if sp.fract() == 0.0 { format!("{sp:.0}×") } else { format!("{sp}×") };
                        let galley = ui.painter().layout_no_wrap(label, FontId::proportional(size::SMALL), pal.text.color());
                        let (r, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(16.0, 10.0), Sense::click());
                        let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                        ui.painter().rect_filled(r, 7.0, if on { pal.accent.alpha(0.22) } else { pal.text.alpha(0.04 * hover) });
                        let c = if on { pal.accent.color() } else { pal.text_dim.color() };
                        ui.painter().galley(r.center() - galley.size() / 2.0, galley, c);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            speed = Some(sp);
                        }
                    }
                });
            });
            ui.add_space(10.0);

            // WPM over time, mistakes underneath, and the playhead.
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 70.0), Sense::click_and_drag());
            let painter = ui.painter();
            let plot = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - 12.0));
            painter.rect_filled(plot, 8.0, pal.text.alpha(0.03));
            let x_at = |t: f64| plot.left() + plot.width() * (t / end.max(0.01)).clamp(0.0, 1.0) as f32;
            let max_wpm = v.samples.iter().map(|s| s.wpm).fold(10.0, f64::max) * 1.15;
            let y_at = |w: f64| plot.bottom() - plot.height() * (w / max_wpm) as f32;
            let pts: Vec<Pos2> = std::iter::once(Pos2::new(plot.left(), plot.bottom()))
                .chain(v.samples.iter().map(|s| Pos2::new(x_at(s.t), y_at(s.wpm))))
                .collect();
            let px = x_at(v.t);
            // Played part bright, the rest dim.
            painter.with_clip_rect(Rect::from_x_y_ranges(plot.left()..=px, rect.y_range())).line(pts.clone(), Stroke::new(2.0, pal.accent.color()));
            painter.with_clip_rect(Rect::from_x_y_ranges(px..=plot.right(), rect.y_range())).line(pts, Stroke::new(2.0, pal.text_dim.alpha(0.4)));
            for &m in &v.mistakes {
                let x = x_at(m);
                painter.rect_filled(Rect::from_x_y_ranges(x - 1.5..=x + 1.5, rect.bottom() - 8.0..=rect.bottom()), 1.0, pal.error.alpha(0.85));
            }
            painter.line_segment([Pos2::new(px, plot.top()), Pos2::new(px, rect.bottom())], Stroke::new(2.0, pal.text.color()));
            painter.circle_filled(Pos2::new(px, plot.top()), 5.0, pal.text.color());
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
                seek = Some(f64::from((p.x - plot.left()) / plot.width()).clamp(0.0, 1.0) * end);
            }
            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        });
        ui.add_space(8.0);
        key_hints(
            ui,
            &pal,
            &[("space", "play / pause"), ("h l", "2 s"), ("H L", "mistakes"), ("j k", "speed"), ("g", "race this ghost"), ("esc", "back")],
        );

        if toggle {
            if !v.playing && v.t >= end {
                v.t = 0.0;
            }
            v.playing = !v.playing;
        }
        if let Some(t) = seek {
            v.t = t;
        }
        if let Some(sp) = speed {
            v.speed = sp;
        }
        self.replay_view = Some(v);
        if home {
            self.replay_view = None;
            self.go_home(now);
        } else if close {
            self.close_replay(now);
        }
    }

    fn stats_screen(&mut self, ui: &mut egui::Ui, nav: &[Nav], now: f64) {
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
    fn export_history(&mut self, now: f64) {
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

// ---- helpers ---------------------------------------------------------------

/// Big panel on the home screen. Leaderboards, news etc. will live here.
/// What the home friends panel shows.
struct FriendsPanel {
    offline_reason: Option<String>,
    /// Online friends, playing typefever first.
    friends: Vec<online::Friend>,
    offline: usize,
    avatars: HashMap<u64, egui::TextureId>,
    selected: Option<usize>,
    invited: std::collections::HashSet<u64>,
    my_lobby: Option<u64>,
}

/// Home, right side: friends playing typefever (join their squad) and
/// friends online (invite them). Returns the clicked friend.
fn friends_panel(ui: &mut egui::Ui, pal: &Palette, p: &FriendsPanel, height: f32) -> Option<usize> {
    let mut clicked = None;
    let dim = pal.text_dim.color();
    widgets::card(pal).inner_margin(Margin::same(20)).show(ui, |ui| {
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
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(height - 150.0).show(ui, |ui| {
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

/// A row in the home card: icon box, label, one-line hint and key badge.
/// `lock` shows a small icon in place of the badge for items that can't be used yet.
#[allow(clippy::too_many_arguments)]
fn list_row(
    ui: &mut egui::Ui,
    pal: &Palette,
    glyph: &str,
    label: &str,
    hint: &str,
    key: Option<&str>,
    lock: Option<&str>,
    selected: bool,
    blocked: bool,
) -> egui::Response {
    let sense = if blocked { Sense::hover() } else { Sense::click() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW), sense);
    let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("list_row", label)), selected && !blocked, 0.15);
    let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("list_row_hover", label)), resp.hovered() && !blocked, 0.1);
    let painter = ui.painter();
    widgets::highlight(painter, rect, size::RADIUS, hover, t, pal);
    let dim = if blocked { 0.35 } else if lock.is_some() { 0.55 } else { 1.0 };
    let icon_box = Rect::from_center_size(Pos2::new(rect.left() + 30.0, rect.center().y), Vec2::splat(36.0));
    painter.rect_filled(icon_box, 10.0, pal.accent.alpha((0.10 + 0.12 * t) * dim));
    let icon_color = pal.accent.color().lerp_to_gamma(pal.text.color(), 0.2 * (1.0 - t)).gamma_multiply(dim);
    paint_icon(painter, icon_box, glyph, size::ICON, icon_color);
    if blocked {
        lock_corner(painter, icon_box.left_top(), pal);
    }

    // Right side: key badge, then (if locked) a lock icon before it.
    let mut right = rect.right() - 12.0;
    if let Some(k) = key {
        let badge = key_badge(painter, Pos2::new(right, rect.center().y), Align2::RIGHT_CENTER, k, pal);
        right = badge.left() - 8.0;
    }
    if let Some(l) = lock {
        let r = Rect::from_min_max(Pos2::new(right - 18.0, rect.top()), Pos2::new(right, rect.bottom()));
        paint_icon(painter, r, l, size::BODY, pal.text_dim.color());
        right = r.left() - 6.0;
    }

    let x = icon_box.right() + 14.0 + 4.0 * t;
    let text_w = right - x - 6.0;
    let label_g = widgets::elided(painter, label, FontId::proportional(size::LABEL), pal.text.color().gamma_multiply(dim.max(0.75)), text_w);
    let hint_g = widgets::elided(painter, hint, FontId::proportional(size::SMALL), pal.text_dim.color(), text_w);
    painter.galley(Pos2::new(x, rect.top() + 19.0 - label_g.size().y / 2.0), label_g, pal.text.color());
    painter.galley(Pos2::new(x, rect.top() + 38.0 - hint_g.size().y / 2.0), hint_g, pal.text_dim.color());
    if blocked { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) }
}

/// Small lock badge centred on `corner`: blocked by your squad status.
fn lock_corner(painter: &egui::Painter, corner: Pos2, pal: &Palette) {
    let r = Rect::from_center_size(corner + Vec2::splat(2.0), Vec2::splat(20.0));
    painter.rect(r, 6.0, pal.card.color(), Stroke::new(1.0, pal.text_dim.alpha(0.6)), StrokeKind::Inside);
    paint_icon(painter, r, icon::LOCK_SIMPLE, 12.0, pal.text.color());
}

/// Right-hand panel describing the highlighted Play entry: what it is, its
/// rules, your stats for it, and a Start (or Open) button.
/// `squad`: for squad races, (you lead, leader's name, racers).
fn entry_panel(ui: &mut egui::Ui, pal: &Palette, entry: Entry, history: &History, height: f32, squad: Option<(bool, &str, usize)>) -> bool {
    let mut start = false;
    widgets::card(pal).inner_margin(Margin::same(24)).show(ui, |ui| {
        ui.set_min_size(Vec2::new(ui.available_width(), height - 48.0));

        // Header: big icon, name, status.
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
            ui.painter().rect_filled(r, 14.0, pal.accent.alpha(0.16));
            paint_icon(ui.painter(), r, entry.glyph(), 28.0, pal.accent.color());
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(entry.label()).size(size::TITLE).strong());
                match entry.locked() {
                    Some(why) => ui.label(egui::RichText::new(format!("{}  {why}", icon::LOCK_SIMPLE)).size(size::SMALL).color(pal.text_dim.color())),
                    None => ui.label(egui::RichText::new(entry.hint()).size(size::SMALL).color(pal.text_dim.color())),
                };
            });
        });
        ui.add_space(14.0);
        ui.label(egui::RichText::new(entry.description()).size(size::BODY).color(pal.text.color()));
        ui.add_space(12.0);
        for (glyph, text) in entry.rules() {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(*glyph).size(size::BODY).color(pal.accent.color()));
                ui.label(egui::RichText::new(*text).size(size::SMALL).color(pal.text_dim.color()));
            });
        }

        match entry {
            Entry::Group(g) => {
                ui.add_space(18.0);
                widgets::section_label(ui, pal, icon::LIST, "inside");
                for e in g.entries() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(e.glyph()).size(size::BODY).color(pal.accent.color()));
                        ui.label(egui::RichText::new(e.label()).size(size::BODY));
                        if e.locked().is_some() {
                            ui.label(egui::RichText::new(icon::LOCK_SIMPLE).size(size::SMALL).color(pal.text_dim.color()));
                        }
                    });
                }
                ui.add_space(14.0);
                if action_button(ui, pal, icon::CARET_RIGHT, "Open", "enter", true).clicked() {
                    start = true;
                }
            }
            Entry::Squad(mode) => {
                ui.add_space(18.0);
                mode_stats(ui, pal, mode, history);
                ui.add_space(14.0);
                match squad {
                    Some((true, _, racers)) => {
                        if action_button(ui, pal, icon::PLAY, &format!("Start for {racers} racers"), "enter", true).clicked() {
                            start = true;
                        }
                    }
                    Some((false, leader, _)) => {
                        ui.label(egui::RichText::new(format!("{}  Waiting for {leader} to start a race", icon::HOURGLASS)).size(size::BODY).color(pal.text_dim.color()));
                    }
                    None => {
                        ui.label(egui::RichText::new("Invite friends to your squad to race them.").size(size::BODY).color(pal.text_dim.color()));
                    }
                }
            }
            Entry::Mode(mode) if mode.locked().is_none() => {
                ui.add_space(18.0);
                mode_stats(ui, pal, mode, history);
                ui.add_space(14.0);
                if action_button(ui, pal, icon::PLAY, "Start", "enter", true).clicked() {
                    start = true;
                }
            }
            _ => {}
        }
    });
    start
}

/// Your best, recent average and accuracy in one mode, with a small chart.
fn mode_stats(ui: &mut egui::Ui, pal: &Palette, mode: GameMode, history: &History) {
    let records: Vec<_> = history.of_mode(mode.id()).collect();
    if records.is_empty() {
        widgets::section_label(ui, pal, icon::CHART_LINE_UP, "your stats");
        ui.label(
            egui::RichText::new("No races in this mode yet. Your best and average will show up here.")
                .size(size::SMALL)
                .color(pal.text_dim.color()),
        );
        return;
    }
    let best = records.iter().map(|r| r.wpm).fold(0.0, f64::max);
    let last: Vec<_> = records.iter().rev().take(10).collect();
    let avg = last.iter().map(|r| r.wpm).sum::<f64>() / last.len() as f64;
    let acc = last.iter().map(|r| r.accuracy).sum::<f64>() / last.len() as f64;
    let n = records.len();
    widgets::section_label(ui, pal, icon::CHART_LINE_UP, &format!("your stats  ·  {n} race{}", if n == 1 { "" } else { "s" }));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(28.0, 8.0);
        widgets::big_stat(ui, pal, "best", &format!("{best:.0}"), pal.accent.color());
        widgets::big_stat(ui, pal, "last 10 avg", &format!("{avg:.0}"), pal.text.color());
        widgets::big_stat(ui, pal, "accuracy", &format!("{:.1}%", acc * 100.0), pal.text.color());
    });
    if records.len() > 1 && ui.available_height() > 190.0 {
        ui.add_space(8.0);
        let start = records.len().saturating_sub(30);
        let points: PlotPoints = records[start..]
            .iter()
            .enumerate()
            .map(|(i, r)| [(start + i + 1) as f64, r.wpm])
            .collect();
        widgets::chart(ui, pal, &format!("mode_chart_{}", mode.id()), points, "race #");
    }
}

/// Button with an icon, a label and its keyboard shortcut.
fn action_button(ui: &mut egui::Ui, pal: &Palette, glyph: &str, label: &str, key: &str, primary: bool) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(format!("{glyph}  {label}"), FontId::proportional(size::BODY + 1.0), pal.text.color());
    let key_w = if key.is_empty() { -8.0 } else { key.chars().count() as f32 * 7.0 + 14.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + key_w + 36.0, size::ROW_SMALL), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && ui.is_enabled(), 0.1);
    let fill = if primary {
        pal.accent.alpha(0.22 + 0.15 * hover)
    } else {
        pal.card.color().lerp_to_gamma(pal.text.color(), 0.06 + 0.08 * hover)
    };
    let stroke = if primary { Stroke::new(1.0, pal.accent.alpha(0.6)) } else { Stroke::new(1.0, pal.text.alpha(0.06)) };
    ui.painter().rect(rect, 10.0, fill, stroke, StrokeKind::Inside);
    widgets::focus_ring(ui.painter(), rect, 10.0, hover, pal);
    ui.painter().galley(Pos2::new(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0), galley, pal.text.color());
    if !key.is_empty() {
        key_badge(ui.painter(), Pos2::new(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, key, pal);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Key legend with icons; each item is also clickable. Returns the clicked one.
fn icon_legend(ui: &mut egui::Ui, pal: &Palette, items: &[(&str, &str, &str)]) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, (key, glyph, label)) in items.iter().enumerate() {
            let text = ui.painter().layout_no_wrap(format!("{glyph}  {label}"), FontId::proportional(size::SMALL), pal.text_dim.color());
            let key_w = key.chars().count() as f32 * 7.0 + 14.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(key_w + 8.0 + text.size().x + 16.0, 28.0), Sense::click());
            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
            widgets::highlight(ui.painter(), rect, 8.0, hover, 0.0, pal);
            key_badge(ui.painter(), Pos2::new(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, key, pal);
            let color = pal.text_dim.color().lerp_to_gamma(pal.text.color(), hover);
            ui.painter().galley(Pos2::new(rect.left() + 8.0 + key_w + 6.0, rect.center().y - text.size().y / 2.0), text, color);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

fn key_hints(ui: &mut egui::Ui, pal: &Palette, hints: &[(&str, &str)]) {
    ui.horizontal_wrapped(|ui| {
        for (key, what) in hints {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(key.chars().count() as f32 * 7.0 + 14.0, 20.0), Sense::hover());
            key_badge(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, key, pal);
            ui.label(egui::RichText::new(*what).size(size::CAPTION).color(pal.text_dim.color()));
            ui.add_space(14.0);
        }
    });
}

fn passage_job(race: &Race, pal: &Palette, size: f32, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font = FontId::new(size, fonts::passage_family());
    let correct = race.correct_len();
    let typed = race.typed_len();
    for (i, c) in race.text().iter().enumerate() {
        let (color, background) = if i < correct {
            (pal.text.color(), Color32::TRANSPARENT)
        } else if i < typed {
            (pal.error.color(), pal.error.alpha(0.25))
        } else {
            (pal.text_dim.color(), Color32::TRANSPARENT)
        };
        job.append(
            &c.to_string(),
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                color,
                background,
                line_height: Some((size * 1.6).round()),
                ..Default::default()
            },
        );
    }
    job
}

/// Seconds of "3, 2, 1" before an online race.
const COUNTDOWN: f64 = 3.0;
/// Public lobbies start this long after a second racer is in.
const AUTO_START: f64 = 10.0;
/// Modes a lobby can race.
const ONLINE_MODES: [GameMode; 4] = [GameMode::Classic, GameMode::Words, GameMode::Sprint30, GameMode::Sprint60];

/// An online race in progress, or just finished.
struct NetRace {
    id: u32,
    /// When typing opens, after the countdown.
    go_at: f64,
    /// Everyone else, as they were when the race started.
    racers: Vec<NetRacer>,
    last_sent: f64,
    /// Your (place, racers) once you finish.
    place: Option<(u8, u8)>,
    /// When you finished and the history record it went into, until the
    /// place is settled.
    unsettled: Option<(f64, u64)>,
    /// Ids in the order they finished, you included.
    finished: Vec<u64>,
    /// Set for a custom match round.
    round: Option<custom::Round>,
}

struct NetRacer {
    id: u64,
    name: String,
    /// Correct characters so far.
    typed: u32,
    wpm: f32,
    done: Option<Finish>,
    /// Left the lobby mid-race.
    gone: bool,
}

/// Best first. Finishers come first, ordered by their own time from "go"
/// (by wpm in timed races), not by when their message happened to arrive;
/// then everyone still racing, furthest first.
fn rank(rows: &mut [Standing], timed: bool) {
    rows.sort_by(|a, b| {
        let key = |s: &Standing| match s.done {
            Some(f) => (0, if timed { -f.wpm } else { f.seconds }, s.order.unwrap_or(usize::MAX)),
            None => (1, -(s.typed as f32), usize::MAX),
        };
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1)).then(ka.2.cmp(&kb.2))
    });
}

/// How long to wait for everyone's results before settling your place.
const PLACE_WAIT: f64 = 5.0;

/// One line of the online standings.
struct Standing {
    id: u64,
    name: String,
    you: bool,
    typed: u32,
    wpm: f32,
    done: Option<Finish>,
    gone: bool,
    order: Option<usize>,
}

struct GhostRun {
    replay: Replay,
    head: Playhead,
}

struct ReplayView {
    replay: Replay,
    head: Playhead,
    /// Seconds into the replay.
    t: f64,
    playing: bool,
    speed: f64,
    samples: Vec<Sample>,
    /// Times of wrong keys.
    mistakes: Vec<f64>,
    /// Where Esc goes back to.
    back: Screen,
    /// Race number shown in the breadcrumbs.
    number: Option<usize>,
}

/// Playback speeds, slowest first.
const SPEEDS: [f64; 5] = [0.5, 1.0, 1.5, 2.0, 4.0];

/// One racer above the text: you, a ghost, or another player.
struct Racer<'a> {
    name: &'a str,
    /// Picks the avatar colors.
    seed: usize,
    progress: f32,
    /// None hides the number (live stats off).
    wpm: Option<f64>,
    you: bool,
    /// Steam picture; initials otherwise.
    avatar: Option<egui::TextureId>,
    /// Finishing place, online.
    place: Option<usize>,
}

/// Avatar, name, progress bar and wpm on the right.
fn racer_row(ui: &mut egui::Ui, pal: &Palette, r: &Racer) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    let painter = ui.painter();
    let av = Rect::from_min_size(rect.min, Vec2::splat(rect.height()));
    match r.avatar {
        Some(tex) => widgets::avatar_image(painter, av, tex),
        None => {
            let initials: String = r.name.chars().take(2).collect::<String>().to_uppercase();
            widgets::avatar(painter, av, &initials, pal, r.seed);
        }
    }
    let wpm_w = 92.0;
    let left = av.right() + 16.0;
    let right = rect.right() - wpm_w;
    let name_color = if r.you { pal.text.color() } else { pal.text_dim.color() };
    let name = painter.text(Pos2::new(left, rect.top() + 12.0), Align2::LEFT_CENTER, r.name, FontId::proportional(size::BODY), name_color);
    if let Some(place) = r.place {
        let color = if place == 1 { pal.accent.color() } else { pal.text_dim.color() };
        let glyph = if place == 1 { icon::TROPHY } else { icon::FLAG_CHECKERED };
        painter.text(
            Pos2::new(name.right() + 10.0, rect.top() + 12.0),
            Align2::LEFT_CENTER,
            format!("{glyph} {}", ordinal(place)),
            FontId::proportional(size::SMALL),
            color,
        );
    }
    // Bar
    let y = rect.bottom() - 14.0;
    let track = Rect::from_x_y_ranges(left..=right, y - 4.0..=y + 4.0);
    painter.rect_filled(track, 4.0, pal.text.alpha(0.07));
    let fill = if r.you { pal.accent.color() } else { pal.accent.alpha(0.4) };
    let w = track.width() * r.progress.clamp(0.0, 1.0);
    if w > 0.5 {
        painter.rect_filled(Rect::from_min_size(track.min, Vec2::new(w.max(8.0), track.height())), 4.0, fill);
    }
    if let Some(wpm) = r.wpm {
        let x = rect.right();
        painter.text(Pos2::new(x - 34.0, y - 2.0), Align2::RIGHT_BOTTOM, format!("{wpm:.0}"), FontId::proportional(size::HEADING + 4.0), if r.you { pal.accent.color() } else { pal.text_dim.color() });
        painter.text(Pos2::new(x, y - 4.0), Align2::RIGHT_BOTTOM, "wpm", FontId::proportional(size::CAPTION), pal.text_dim.color());
    }
}

/// Online results: everyone's place, speed and accuracy, filling in as
/// racers finish.
fn standings_card(ui: &mut egui::Ui, pal: &Palette, rows: &[Standing], avatars: &HashMap<u64, egui::TextureId>) {
    widgets::section_label(ui, pal, icon::TROPHY, "standings");
    widgets::card(pal).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (i, s) in rows.iter().enumerate() {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
            let painter = ui.painter();
            if s.you {
                painter.rect_filled(rect.expand2(Vec2::new(6.0, 2.0)), 8.0, pal.accent.alpha(0.08));
            }
            let done = s.done.is_some();
            let place = if done { ordinal(i + 1) } else { "–".into() };
            let place_color = if done && i == 0 { pal.accent.color() } else { pal.text_dim.color() };
            painter.text(Pos2::new(rect.left() + 4.0, rect.center().y), Align2::LEFT_CENTER, place, FontId::proportional(size::BODY), place_color);
            let av = Rect::from_min_size(Pos2::new(rect.left() + 48.0, rect.top() + 2.0), Vec2::splat(36.0));
            match avatars.get(&s.id) {
                Some(&tex) => widgets::avatar_image(painter, av, tex),
                None => {
                    let initials: String = s.name.chars().take(2).collect::<String>().to_uppercase();
                    widgets::avatar(painter, av, &initials, pal, (s.id % 3) as usize);
                }
            }
            let name = if s.you { format!("{} (you)", s.name) } else { s.name.clone() };
            painter.text(Pos2::new(av.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(size::BODY), pal.text.color());
            let right = match s.done {
                Some(f) => format!("{:.0} wpm   {:.1}%   {}", f.wpm, f.accuracy * 100.0, format_time(f.seconds as f64)),
                None if s.gone => "left".into(),
                None => "still racing…".into(),
            };
            let color = if done { pal.text.color() } else { pal.text_dim.color() };
            painter.text(Pos2::new(rect.right() - 4.0, rect.center().y), Align2::RIGHT_CENTER, right, FontId::proportional(size::BODY), color);
        }
    });
}

/// Custom match scoreboard: the score, each team's players this round, the
/// rounds so far and where the match stands.
fn match_card(ui: &mut egui::Ui, pal: &Palette, m: &custom::Match, round: u8, names: &HashMap<u64, String>, live: &[Standing], status: &str) {
    let dim = pal.text_dim.color();
    widgets::section_label(ui, pal, icon::SWORD, &format!("custom match · round {round} of {}", m.rounds));
    widgets::card(pal).inner_margin(Margin::same(18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let score = m.score();
        let winner = m.winner();
        // Score line.
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
        let painter = ui.painter();
        let c = rect.center();
        painter.text(c, Align2::CENTER_CENTER, format!("{}  –  {}", score[0], score[1]), FontId::proportional(size::DISPLAY), pal.text.color());
        for t in 0..2usize {
            let won = winner == Some(t as u8);
            let color = if won { pal.accent.color() } else { pal.text.color() };
            let label = if won { format!("{}  {}", icon::TROPHY, custom::TEAMS[t]) } else { custom::TEAMS[t].to_string() };
            let (pos, align) = if t == 0 { (rect.left_center(), Align2::LEFT_CENTER) } else { (rect.right_center(), Align2::RIGHT_CENTER) };
            painter.text(pos, align, label, FontId::proportional(size::TITLE), color);
        }
        ui.add_space(10.0);

        // This round, per team.
        let result = m.results.get(round as usize - 1);
        ui.spacing_mut().item_spacing.x = 48.0;
        ui.columns(2, |cols| {
            for (t, ui) in cols.iter_mut().enumerate() {
                for &(id, _) in m.teams.iter().filter(|(_, team)| *team as usize == t) {
                    let name = names.get(&id).cloned().unwrap_or_else(|| "Player".into());
                    let speed = match result {
                        Some(r) => r.wpm.iter().find(|(p, _)| *p == id).map_or("left".into(), |(_, w)| format!("{w:.0} wpm")),
                        None => match live.iter().find(|s| s.id == id) {
                            Some(s) if s.gone => "left".into(),
                            Some(s) => match s.done {
                                Some(f) => format!("{:.0} wpm", f.wpm),
                                None => format!("{:.0} wpm…", s.wpm),
                            },
                            None => "–".into(),
                        },
                    };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(name).size(size::BODY).color(pal.text.color()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(speed).size(size::BODY).color(dim));
                        });
                    });
                }
                if let Some(r) = result {
                    ui.add_space(4.0);
                    let color = if r.winner == Some(t as u8) { pal.accent.color() } else { pal.text.color() };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("team average").size(size::SMALL).color(dim));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{:.1} wpm", r.avg[t])).size(size::LABEL).strong().color(color));
                        });
                    });
                }
            }
        });

        // Rounds so far.
        if !m.results.is_empty() {
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                for r in &m.results {
                    let who = match r.winner {
                        Some(0) => "A",
                        Some(_) => "B",
                        None => "draw",
                    };
                    widgets::chip(ui, pal, icon::FLAG_CHECKERED, &format!("R{}  {:.0} · {:.0}  {who}", r.round, r.avg[0], r.avg[1]));
                }
            });
        }
        ui.add_space(12.0);
        ui.label(egui::RichText::new(status).size(size::BODY).color(if m.is_over() { pal.accent.color() } else { dim }));
    });
}

/// Big "3, 2, 1, go" over the middle of the window. `left` is seconds to go.
fn paint_countdown(ctx: &egui::Context, pal: &Palette, left: f64) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("countdown")));
    let screen = ctx.content_rect();
    let (text, frac) = if left > 0.0 {
        (format!("{}", left.ceil() as u32), (left.fract() as f32).max(0.0))
    } else {
        ("Go!".to_string(), (1.0 + left as f32 / 0.7).max(0.0))
    };
    // Each number pops in big and settles.
    let pop = 1.0 + 0.25 * (frac - 0.6).max(0.0) / 0.4;
    let alpha = if left > 0.0 { 1.0 } else { frac };
    let center = screen.center() - Vec2::new(0.0, 30.0);
    let disc = Rect::from_center_size(center, Vec2::splat(150.0 * pop));
    painter.rect_filled(disc, 75.0 * pop, pal.card.alpha(0.92 * alpha));
    painter.rect_stroke(disc, 75.0 * pop, Stroke::new(2.0, pal.accent.alpha(0.7 * alpha)), StrokeKind::Inside);
    painter.text(center, Align2::CENTER_CENTER, text, FontId::proportional(64.0 * pop), pal.accent.alpha(alpha));
}

/// 1st, 2nd, 3rd, 4th...
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

fn format_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// 0-based index for the number keys 1..9.
fn number_index(key: egui::Key) -> Option<usize> {
    use egui::Key::*;
    [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9].iter().position(|k| *k == key)
}

/// We handle ctrl +/-/0 ourselves so the scale is saved with the settings.
fn cc_zoom_setup(ctx: &egui::Context) {
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

const NUMBER_KEYS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// Large breadcrumb trail above a screen's content. Earlier crumbs are
/// clickable; returns the index of the one clicked.
fn breadcrumbs(ui: &mut egui::Ui, pal: &Palette, crumbs: &[(&str, &str)], back_hint: &str) -> Option<usize> {
    let mut clicked = None;
    let last = crumbs.len() - 1;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (i, (glyph, label)) in crumbs.iter().enumerate() {
            if i > 0 {
                ui.label(egui::RichText::new(icon::CARET_RIGHT).size(size::CRUMB * 0.7).color(pal.text_dim.alpha(0.6)));
            }
            if i == last {
                ui.label(egui::RichText::new(*glyph).size(size::CRUMB).color(pal.accent.color()));
                ui.label(egui::RichText::new(*label).size(size::CRUMB).strong().color(pal.text.color()));
            } else {
                let text = format!("{glyph} {label}");
                let galley = ui.painter().layout_no_wrap(text, FontId::proportional(size::CRUMB), pal.text_dim.color());
                let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(16.0, 10.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                widgets::highlight(ui.painter(), rect, size::RADIUS, hover, 0.0, pal);
                let color = pal.text_dim.color().lerp_to_gamma(pal.text.color(), hover);
                ui.painter().galley(rect.min + Vec2::new(8.0, 5.0), galley, color);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(back_hint).size(size::CAPTION).color(pal.text_dim.color()));
            let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 20.0), Sense::hover());
            key_badge(ui.painter(), rect.right_center(), Align2::RIGHT_CENTER, "esc", pal);
        });
    });
    clicked
}

/// Whether a Play menu shows big tiles (it only holds sub-menus) instead of a list.
fn shows_tiles(group: Group) -> bool {
    group.entries().iter().all(|e| matches!(e, Entry::Group(_)))
}

/// Sub-menus as big side-by-side tiles. Returns (newly hovered, clicked) indices.
fn group_tiles(ui: &mut egui::Ui, pal: &Palette, entries: &[Entry], selected: usize, blocked: &[bool]) -> (Option<usize>, Option<usize>) {
    let mut hovered = None;
    let mut clicked = None;
    let n = entries.len();
    let avail = ui.available_size();
    let gap = 20.0;
    let wide = avail.x >= 720.0;
    let (w, h) = if wide {
        ((avail.x - gap * (n as f32 - 1.0)) / n as f32, (avail.y - 24.0).clamp(240.0, 420.0))
    } else {
        (avail.x, 170.0)
    };
    let origin = ui.available_rect_before_wrap().min;
    for (i, entry) in entries.iter().enumerate() {
        let Entry::Group(group) = *entry else { continue };
        let min = if wide {
            origin + Vec2::new(i as f32 * (w + gap), 0.0)
        } else {
            origin + Vec2::new(0.0, i as f32 * (h + gap * 0.6))
        };
        let rect = Rect::from_min_size(min, Vec2::new(w, h));
        let off = blocked.get(i).copied().unwrap_or(false);
        let resp = ui.interact(rect, egui::Id::unique(("play_tile", group.label())), if off { Sense::hover() } else { Sense::click() });
        if !off && widgets::hover_started(ui.ctx(), &resp) {
            hovered = Some(i);
        }
        if !off && resp.clicked() {
            clicked = Some(i);
        }
        let ctx = ui.ctx();
        let t = ctx.animate_bool_with_time(egui::Id::unique(("play_tile_sel", group.label())), i == selected && !off, 0.15);
        let hover = ctx.animate_bool_with_time(egui::Id::unique(("play_tile_hover", group.label())), resp.hovered() && !off, 0.1);
        let painter = ui.painter();
        painter.rect(rect, size::CARD_RADIUS as f32, pal.card.alpha(0.85), Stroke::new(1.0, pal.text.alpha(0.06)), StrokeKind::Inside);
        widgets::highlight(painter, rect, size::CARD_RADIUS as f32, hover, t, pal);

        let modes = group.entries();
        let open = modes.iter().filter(|m| m.locked().is_none()).count();
        let pad = if wide { 28.0 } else { 18.0 };
        let icon_size = if wide { 72.0 } else { 52.0 };
        let icon_rect = Rect::from_min_size(rect.min + Vec2::splat(pad), Vec2::splat(icon_size));
        painter.rect_filled(icon_rect, 16.0, pal.accent.alpha(0.12 + 0.10 * t));
        paint_icon(painter, icon_rect, group.glyph(), icon_size * 0.5, pal.accent.color());
        key_badge(painter, Pos2::new(rect.right() - pad, rect.top() + pad + 10.0), Align2::RIGHT_CENTER, NUMBER_KEYS[i], pal);

        let (tx, ty, text_w) = if wide {
            (rect.left() + pad, icon_rect.bottom() + 22.0, w - 2.0 * pad)
        } else {
            (icon_rect.right() + 18.0, rect.top() + pad, w - icon_size - 3.0 * pad - 30.0)
        };
        painter.text(Pos2::new(tx, ty), Align2::LEFT_TOP, group.label(), FontId::proportional(size::TITLE + 4.0), pal.text.color());
        painter.text(Pos2::new(tx, ty + 34.0), Align2::LEFT_TOP, group.hint(), FontId::proportional(size::BODY), pal.accent.color().lerp_to_gamma(pal.text.color(), 0.3));
        let desc = painter.layout(group.description().to_string(), FontId::proportional(size::BODY), pal.text_dim.color(), text_w);
        painter.galley(Pos2::new(tx, ty + 62.0), desc, pal.text_dim.color());

        let footer = if open == 0 {
            format!("{}  {} modes · coming soon", icon::LOCK_SIMPLE, modes.len())
        } else {
            format!("{} modes · {} ready", modes.len(), open)
        };
        painter.text(Pos2::new(tx, rect.bottom() - pad), Align2::LEFT_BOTTOM, footer, FontId::proportional(size::SMALL), pal.text_dim.color());
        if off {
            // Dim it, and mark the corner.
            painter.rect_filled(rect, size::CARD_RADIUS as f32, pal.background.alpha(0.55));
            lock_corner(painter, icon_rect.left_top(), pal);
        } else {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    let total = if wide { Vec2::new(avail.x, h) } else { Vec2::new(avail.x, n as f32 * (h + gap * 0.6)) };
    ui.allocate_space(total);
    ui.add_space(16.0);
    let jump = format!("1-{n}");
    key_hints(ui, pal, &[("h l", "choose"), ("enter", "open"), (jump.as_str(), "jump"), ("esc", "back")]);
    (hovered, clicked)
}

/// Level and XP bar at the top of the results screen. The bar fills from the
/// experience before the race to after it as `t` goes 0..1, rolling over on a
/// level up.
fn level_card(ui: &mut egui::Ui, pal: &Palette, before: f64, after: f64, t: f32) {
    use crate::history::{level_of, xp_for_level};
    let shown = before + (after - before) * t as f64;
    let (level, frac) = level_of(shown);
    let (start_level, _) = level_of(before);
    let leveled = level > start_level;
    let gained = (after - before).round().max(0.0);
    widgets::card(pal).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            // Level badge
            let (badge, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
            let pop = if leveled { 1.0 + 0.08 * (1.0 - t) } else { 1.0 };
            let b = Rect::from_center_size(badge.center(), badge.size() * pop);
            ui.painter().rect_filled(b, 14.0, pal.accent.alpha(if leveled { 0.35 } else { 0.18 }));
            ui.painter().text(b.center(), Align2::CENTER_CENTER, level.to_string(), FontId::proportional(size::TITLE), pal.text.color());
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let title = if leveled { format!("{}  Level up! Level {level}", icon::ARROW_FAT_UP) } else { format!("Level {level}") };
                    ui.label(egui::RichText::new(title).size(size::HEADING).strong().color(if leveled { pal.accent.color() } else { pal.text.color() }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("+{:.0} XP", gained * t as f64))
                                .size(size::HEADING)
                                .strong()
                                .color(pal.accent.color()),
                        );
                    });
                });
                ui.add_space(8.0);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
                let painter = ui.painter();
                let radius = 4.0;
                // Paints the part of the rounded track between fractions a..b, so
                // only the track's own ends are rounded and segments butt cleanly.
                let segment = |a: f32, b: f32, color: Color32| {
                    if b > a {
                        let clip = Rect::from_x_y_ranges(bar.left() + bar.width() * a..=bar.left() + bar.width() * b, bar.y_range());
                        painter.with_clip_rect(clip).rect_filled(bar, radius, color);
                    }
                };
                painter.rect_filled(bar, radius, pal.text.alpha(0.07));
                // XP you had before the race (none if this race leveled you up).
                let base = if level == start_level { level_of(before).1 } else { 0.0 };
                let (end_level, end_frac) = level_of(after);
                let target = if end_level == level { end_frac } else { 1.0 };
                // Where this race lands, faintly, so you see the goal while it fills.
                segment(base, target, pal.accent.alpha(0.18));
                // What you had: neutral. What this race added: accent.
                segment(0.0, base, pal.text.alpha(0.75));
                segment(base, frac, pal.accent.color());
                // Bright leading edge while it fills.
                if t < 1.0 && frac > base {
                    let x = bar.left() + bar.width() * frac;
                    painter.rect_filled(Rect::from_x_y_ranges(x - 2.0..=x, bar.y_range()), 0.0, pal.text.color().gamma_multiply(0.9));
                }
                // Notch where the old XP ends.
                if base > 0.0 && base < 1.0 {
                    let x = bar.left() + bar.width() * base;
                    painter.rect_filled(Rect::from_x_y_ranges(x - 1.0..=x + 1.0, bar.y_range()), 0.0, pal.background.color());
                }
                ui.add_space(6.0);
                let need = xp_for_level(level);
                let had_xp = base as f64 * need;
                ui.horizontal(|ui| {
                    let legend = |ui: &mut egui::Ui, color: Color32, text: String| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, 2.0, color);
                        ui.label(egui::RichText::new(text).size(size::CAPTION).color(pal.text_dim.color()));
                        ui.add_space(10.0);
                    };
                    if base > 0.0 {
                        legend(ui, pal.text.alpha(0.75), format!("{had_xp:.0} earned"));
                    }
                    legend(ui, pal.accent.color(), format!("+{:.0} this race", gained * t as f64));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0} / {:.0} XP to level {}", frac as f64 * need, need, level + 1))
                                .size(size::CAPTION)
                                .color(pal.text_dim.color()),
                        );
                    });
                });
            });
        });
    });
}

/// Words in one Random words race.
const WORDS_PER_RACE: usize = 50;

/// `n` common words in random order, never the same word twice in a row.
fn random_words(n: usize) -> String {
    let list: Vec<&str> = include_str!("../assets/words.txt").split_whitespace().collect();
    let mut out: Vec<&str> = Vec::with_capacity(n);
    while out.len() < n {
        let w = list[rand::random_range(0..list.len())];
        if out.last() != Some(&w) {
            out.push(w);
        }
    }
    out.join(" ")
}

/// Cursor at a char index that sits on the next row when it falls on a wrap.
fn next_row_cursor(index: usize) -> CCursor {
    let mut c = CCursor::new(index);
    c.prefer_next_row = true;
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, typed: u32, done: Option<(f32, f32)>, order: Option<usize>) -> Standing {
        Standing {
            id,
            name: id.to_string(),
            you: id == 1,
            typed,
            wpm: 0.0,
            done: done.map(|(wpm, seconds)| Finish { wpm, accuracy: 1.0, seconds }),
            gone: false,
            order,
        }
    }

    fn ids(rows: &[Standing]) -> Vec<u64> {
        rows.iter().map(|r| r.id).collect()
    }

    #[test]
    fn finish_time_beats_message_order() {
        // 2's message arrived first, but 3 finished sooner after "go".
        let mut rows = vec![row(1, 50, None, None), row(2, 300, Some((80.0, 41.0)), Some(0)), row(3, 300, Some((90.0, 39.5)), Some(1))];
        rank(&mut rows, false);
        assert_eq!(ids(&rows), [3, 2, 1]);
    }

    #[test]
    fn timed_races_rank_by_speed() {
        let mut rows = vec![row(1, 200, Some((70.0, 30.0)), Some(0)), row(2, 260, Some((92.0, 30.0)), Some(1)), row(3, 120, None, None)];
        rank(&mut rows, true);
        assert_eq!(ids(&rows), [2, 1, 3]);
    }

    #[test]
    fn unfinished_by_distance() {
        let mut rows = vec![row(1, 40, None, None), row(2, 90, None, None), row(3, 60, None, None)];
        rank(&mut rows, false);
        assert_eq!(ids(&rows), [2, 3, 1]);
    }

    #[test]
    fn ordinals() {
        assert_eq!([1, 2, 3, 4, 11, 12, 13, 21, 22].map(ordinal), ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd"]);
    }
}
