//! Debug-only test screens (TYPEFEVER_DEV_SCREEN): made-up state, kept in memory.

use super::*;

impl TypeFever {
    /// Debug builds: made-up replays and ghosts for screenshots. Kept in memory
    /// only; nothing is saved.
    pub(super) fn dev_setup(&mut self, screen: Option<&str>) {
        if !cfg!(debug_assertions) {
            return;
        }
        let text = self.passages[self.passage].clone();
        if screen.is_some_and(|s| !matches!(s, "stats-new" | "offline" | "connecting" | "no-connection")) {
            self.dev_history(&text);
        }
        match screen {
            Some(which @ ("offline" | "connecting" | "no-connection")) => self.dev_connection(which),
            Some("stats-race") => self.stats_screen.open_details(1),
            Some("race-long") => {
                // The longest text, nearly done.
                self.race_text = self.passages.iter().max_by_key(|p| p.len()).cloned().unwrap_or(text);
                self.race = Race::new(&self.race_text);
                self.race.start_at(-30.0);
                let typed: Vec<char> = self.race.text().to_vec();
                for (i, &c) in typed[..typed.len() - 40].iter().enumerate() {
                    self.race.type_char(c, -30.0 + i as f64 * 0.1);
                }
            }
            Some(which @ ("daily" | "daily-offline" | "daily-empty")) => self.dev_daily(which, text),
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
            // A ghost race stuck on wrong letters, and a sprint a few lines in.
            Some(which @ ("race-blocked" | "race-caps" | "race-sprint")) => {
                if which == "race-sprint" {
                    self.mode = GameMode::Sprint30;
                    self.race_text = self.passages[..4].join(" ");
                } else {
                    let replay = crate::replay::demo(&text, "Ghost", 95.0);
                    self.mode = GameMode::Ghost;
                    self.race_text = text;
                    self.ghost = Some(GhostRun { head: Playhead::new(&replay), replay });
                }
                self.restart(0.0);
                let right = if which == "race-sprint" { 190 } else { 30 };
                let wrong = if which == "race-sprint" { 0 } else { crate::race::MAX_WRONG_TAIL };
                let typed: Vec<char> = self.race_text.chars().take(right).chain(std::iter::repeat_n('#', wrong)).collect();
                for c in typed {
                    self.race.type_char(c, 0.0);
                }
                if which == "race-caps" {
                    self.caps.letter('A', false);
                    self.caps.letter('B', false);
                }
                self.screen = Screen::Racing;
            }
            // A race just finished, on made-up history.
            Some(which @ ("results" | "results-best" | "results-ghost" | "results-daily")) => {
                let (wpm, usual) = if which == "results" { (92.0, 95.0) } else { (108.0, 95.0) };
                let run = crate::replay::demo(&text, &self.username, wpm);
                let mut race = run.new_race();
                for &i in &run.inputs {
                    race.apply(i);
                    race.tick(i.t());
                }
                let Some(result) = race.result() else { return };
                let mode = if which == "results-ghost" { GameMode::Ghost } else { GameMode::Classic };
                let rec = |i: u64, wpm: f64, accuracy: f64, seconds: f64| RaceRecord { timestamp: 1_760_000_000 + i * 600, wpm, accuracy, seconds, mode: mode.id().into(), ..Default::default() };
                self.history.records = (0..11).map(|i| rec(i, usual - 4.0 + (i % 5) as f64, 0.96, 40.0)).collect();
                let last = rec(20, result.wpm, result.accuracy, result.seconds);
                self.recap = Recap::new(&self.history.records, &last, (which == "results-ghost").then_some(Gap::Seconds(2.1)));
                let xp = self.history.xp();
                self.history.records.push(last);
                self.results_xp = (xp, self.history.xp());
                self.results_replay = Some(1);
                self.mode = mode;
                self.race_text = text.clone();
                self.screen = Screen::Results(result);
                self.screen_since = -XP_ANIM - 1.0;
                if which == "results-daily" {
                    self.dev_daily(which, text);
                }
            }
            // Made-up race days around today, in memory only.
            Some(which @ ("home-streak" | "home-done" | "home-keep" | "home-new" | "results-goal")) => {
                const DAY: u64 = 86_400;
                let now = crate::daily::now();
                let goal = self.settings.daily_goal as u64;
                let (past, today) = match which {
                    "home-streak" => (3, goal - 1),
                    "home-done" | "results-goal" => (4, goal),
                    "home-keep" => (4, 0),
                    _ => (0, 0),
                };
                let past = (1..=past).rev().map(|d| now - d * DAY);
                let today = (0..today).rev().map(|i| now - 60 * i);
                self.history.records = past
                    .chain(today)
                    .map(|timestamp| RaceRecord { timestamp, wpm: 80.0, accuracy: 0.96, seconds: 40.0, mode: "classic".into(), ..Default::default() })
                    .collect();
                let xp = self.history.xp();
                self.results_xp = (xp - 300.0, xp);
                if which == "results-goal" {
                    if let Some((last, before)) = self.history.records.split_last() {
                        let last = RaceRecord { wpm: 96.0, accuracy: 0.972, ..last.clone() };
                        self.recap = Recap::new(before, &last, None);
                    }
                    // Past the XP animation, so the goal line shows.
                    self.screen_since = -XP_ANIM - 1.0;
                }
            }
            Some("quit") => self.quit_dialog = true,
            Some("settings-goals") => self.settings_screen.show_category("Goals"),
            Some("settings-deleted") => {
                self.settings_screen.show_category("Privacy");
                self.settings.account_deleted = true;
            }
            Some(which @ ("settings-privacy" | "settings-delete")) => {
                self.settings_screen.show_category("Privacy");
                self.account.show = Some(true);
                self.account.demo = true;
                if which == "settings-delete" {
                    self.account.deleting = Some("del".into());
                }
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
            Some(which @ ("custom" | "custom-settings")) => {
                let mut setup = custom::Setup::default();
                setup.place(&[1, 2, 3, 4], 3, 0);
                self.save_setup(&setup);
                self.custom_sel = 1;
                self.custom_team = 0;
                if which == "custom-settings" {
                    self.open_match_dialog(None, 0.0);
                }
            }
            Some(which @ ("custom-race" | "custom-results" | "custom-details")) => {
                let teams = vec![(1, 0), (3, 0), (2, 1), (4, 1)];
                let m = custom::Match::from_setup(9, &custom::Setup::default(), teams.clone());
                let mut m = m;
                m.results.push(custom::RoundResult::new(1, &teams, vec![(1, 98.0), (3, 71.0), (2, 92.0), (4, 81.0)]));
                let round = m.round(2);
                self.custom_match = Some(m);
                self.begin_net_race(2, GameMode::Classic, text, None, &[1, 2, 3, 4], Some(round), -40.0);
                let peers = [(2, Some(31.0), 101.0), (3, None, 66.0), (4, Some(39.0), 85.0)];
                if let Some(net) = &mut self.net {
                    for (id, done, wpm) in peers {
                        if let Some(r) = net.racers.iter_mut().find(|r| r.id == id) {
                            r.wpm = wpm;
                            r.typed = 200;
                            r.done = done.map(|seconds| Finish { wpm, accuracy: 0.96, seconds, errors: (wpm as u32) % 7, raw: wpm * 1.04, consistency: 80.0 + (wpm % 15.0) });
                        }
                    }
                }
                if which == "custom-results" || which == "custom-details" {
                    // Made-up finishes for the player details dialog.
                    let fin = |wpm: f32, acc: f32, secs: f32, errors: u32| Finish { wpm, accuracy: acc, seconds: secs, errors, raw: wpm / acc, consistency: 78.0 + wpm % 17.0 };
                    let r1 = vec![(1, fin(98.0, 0.97, 38.0, 3)), (3, fin(71.0, 0.93, 52.0, 9)), (2, fin(92.0, 0.979, 40.0, 2)), (4, fin(81.0, 0.95, 46.0, 5))];
                    let r2 = vec![(1, fin(104.0, 0.968, 36.0, 2)), (3, fin(66.0, 0.94, 55.0, 8)), (2, fin(101.0, 0.968, 37.0, 3)), (4, fin(85.0, 0.96, 44.0, 4))];
                    self.round_log.push(RoundLog { key: (9, 1), finishes: r1 });
                    self.round_log.push(RoundLog { key: (9, 2), finishes: r2 });
                    if which == "custom-details" {
                        self.results_view.player = Some(2);
                        self.results_view.details = Some(2);
                    }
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
            Some("home-friends") => {
                self.home_focus = HomeFocus::Friends;
                self.friends = self.online.friends();
            }
            Some("casual-solo") => {
                self.online.fake_casual(&[None], &[None]);
                self.online.fake_alone();
            }
            Some("casual" | "casual-home" | "casual-leave") => {
                if screen == Some("casual-leave") {
                    self.leave_dialog = Some("the lobby");
                }
                let ballot = casual::Ballot { id: 5, options: vec!["classic".into(), "sprint30".into(), "words".into()] };
                self.online.fake_casual(
                    &[Some((5, "classic")), Some((5, "classic")), Some((5, "sprint30")), None],
                    &[Some(104.0), Some(121.0), Some(88.0), None],
                );
                self.casual.ballot = Some((ballot, 14.0));
                self.casual.ballot_sent = 0.0;
                for (from, name, text) in [
                    (0, "", "Olu joined"),
                    (2, "Marta", "classic pls, my sprints are awful"),
                    (3, "kenji_types", "sprint or riot"),
                    (1, self.username.as_str(), "gl everyone"),
                ] {
                    self.casual.chat.push(ChatLine { from, name: name.to_string(), text: text.to_string() });
                }
            }
            Some("casual-results") => {
                self.online.fake_casual(&[None; 4], &[Some(104.0), Some(121.0), Some(88.0), Some(76.0)]);
                self.begin_net_race(3, GameMode::Classic, text, None, &[1, 2, 3, 4], None, -60.0);
                self.casual_started(casual::SetRound { id: 8, round: 2 }, GameMode::Classic);
                // You finished: type the whole text, so the standings have your result.
                let go = self.net.as_ref().map_or(0.0, |n| n.go_at);
                self.race.start_at(go);
                let you = crate::replay::demo(&self.race_text, &self.username, 108.0);
                for &i in &you.inputs {
                    match i.1 {
                        crate::race::BACKSPACE => self.race.backspace(go + i.t()),
                        crate::race::DELETE_WORD => self.race.delete_word(go + i.t()),
                        c => {
                            self.race.type_char(c, go + i.t());
                        }
                    }
                }
                // Round 1 of the set, for the view switch and details.
                let fin = |wpm: f32, secs: f32| Finish { wpm, accuracy: 0.96, seconds: secs, errors: 3, raw: wpm * 1.04, consistency: 84.0 };
                self.round_log.push(RoundLog { key: (8, 1), finishes: vec![(2, fin(118.0, 30.0)), (3, fin(95.0, 38.0)), (1, fin(92.0, 39.0)), (4, fin(76.0, 47.0))] });
                let peers = [(2, Some(28.0), 124.0), (3, Some(41.0), 90.0), (4, None, 71.0)];
                if let Some(net) = &mut self.net {
                    for (id, done, wpm) in peers {
                        if let Some(r) = net.racers.iter_mut().find(|r| r.id == id) {
                            r.wpm = wpm;
                            r.typed = 200;
                            r.done = done.map(|seconds| Finish { wpm, accuracy: 0.96, seconds, errors: (wpm as u32) % 7, raw: wpm * 1.04, consistency: 80.0 + (wpm % 15.0) });
                        }
                    }
                    net.finished = vec![2, 1, 3];
                    net.place = Some((2, 4));
                }
                self.casual.scored = Some(3);
                self.casual.next = Some(9.0);
                self.screen = Screen::Results(crate::race::RaceResult {
                    wpm: 108.0,
                    accuracy: 0.964,
                    seconds: 33.0,
                    errors: 2,
                    samples: Vec::new(),
                    missed: Default::default(),
                    inputs: Vec::new(),
                });
            }
            Some("casual-warmup") => {
                // You run the clock, and a round starts during your solo race.
                self.online.fake_casual(&[None, None, None, None], &[None, None, None, None]);
                self.race_text = text;
                self.mode = GameMode::Classic;
                self.race = Race::new(&self.race_text);
                self.race.start_at(-1.0);
                let first: Vec<char> = self.race.text()[..8].to_vec();
                for (i, c) in first.into_iter().enumerate() {
                    self.race.type_char(c, -1.0 + i as f64 * 0.1);
                }
                self.screen = Screen::Racing;
                self.casual_start_round(GameMode::Classic, casual::SetRound { id: 1, round: 1 }, 0.0);
            }
            Some(which @ ("online" | "online-full")) => {
                // Neither may stay over the race.
                self.leave_dialog = Some("the squad");
                self.account.deleting = Some(String::new());
                self.begin_net_race(1, GameMode::Classic, text, None, &[1, 2, 3, 4], None, -10.0);
                let peers = [(2, 210, 96.0), (3, 120, 71.0), (4, 160, 84.0)];
                if let Some(net) = &mut self.net {
                    for (id, typed, wpm) in peers {
                        if let Some(r) = net.racers.iter_mut().find(|r| r.id == id) {
                            (r.typed, r.wpm) = (typed, wpm);
                        }
                    }
                }
                if let Some(net) = self.net.as_mut().filter(|_| which == "online-full") {
                    for (i, name) in ["Ana", "a_very_long_steam_name_here", "Tomás", "Wren"].into_iter().enumerate() {
                        let done = (i == 0).then(|| Finish { wpm: 131.0, accuracy: 0.98, seconds: 17.0, ..Default::default() });
                        net.racers.push(NetRacer { id: 5 + i as u64, name: name.into(), typed: 60 * i as u32, wpm: 70.0 + 9.0 * i as f32, done, gone: i == 3 });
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

    /// The daily challenge with a made-up leaderboard, or without one.
    fn dev_daily(&mut self, which: &str, text: String) {
        use crate::backend::asks::{Board, BoardEntry, BoardYou, Daily, NoAnswer};
        if which != "results-daily" {
            self.screen = Screen::Daily;
        }
        if which == "daily-offline" {
            self.challenge.problem = Some(NoAnswer::Offline);
            return;
        }
        let today = Daily { day: "2026-12-28".into(), mode: "classic".into(), text };
        let names = ["Marta", "kenji_types", "Olu", "a_very_long_steam_name_that_goes_on", "Priya", "sam", "Ingrid", "Bo", "Teo", "Lucía", "Noor", "Max"];
        let entries = names
            .iter()
            .enumerate()
            .map(|(i, name)| BoardEntry {
                place: i as u32 + 1,
                steam_id: (i + 100).to_string(),
                display_name: name.to_string(),
                avatar_url: None,
                wpm: 141.0 - 4.3 * i as f64,
                accuracy: 0.992 - 0.004 * i as f64,
                race_id: i.to_string(),
            })
            .collect();
        self.challenge.board = Some(match which {
            "daily-empty" => Board { entries: Vec::new(), you: None },
            _ => Board { entries, you: Some(BoardYou { place: 57, wpm: 88.0 }) },
        });
        if which == "results-daily" {
            self.challenge.racing = Some(today.clone());
        }
        self.challenge.today = Some(today);
    }

    /// Two weeks of made-up races, the latest ones with a replay.
    fn dev_history(&mut self, text: &str) {
        let now = crate::daily::now();
        for i in 0..78u64 {
            let mode = ["classic", "classic", "sprint30", "classic", "words", "classic", "ghost", "match"][(i % 8) as usize];
            let ago = (77 - i) * 4 * 3600 + 600;
            let wobble = (i as f64 * 1.7).sin();
            self.history.push(RaceRecord {
                timestamp: now - ago,
                wpm: 84.0 + 0.15 * i as f64 + 7.0 * wobble,
                accuracy: 0.965 + 0.02 * wobble,
                seconds: if mode == "sprint30" { 30.0 } else { 28.0 + 4.0 * wobble },
                mode: mode.into(),
                place: (mode == "match").then_some((2, 4)),
                ..Default::default()
            });
            if i >= 70 {
                self.replays.add(Replay { timestamp: now - ago, ..crate::replay::demo(text, &self.username, 90.0 + wobble) });
            }
        }
    }

    /// Debug builds, stats test screens: made-up races with per-key counts
    /// for the weak keys card. Kept in memory.
    pub(super) fn dev_key_records(&self) -> Option<Vec<RaceRecord>> {
        let screen = std::env::var("TYPEFEVER_DEV_SCREEN").ok().filter(|_| cfg!(debug_assertions))?;
        if !matches!(screen.as_str(), "stats" | "compare" | "stats-race") {
            return None;
        }
        // (key, times per race, miss rate in the older races, in the latest ones)
        let keys: &[(char, u32, f64, f64)] = &[
            (' ', 40, 0.070, 0.055),
            ('e', 25, 0.020, 0.020),
            ('t', 18, 0.030, 0.025),
            ('a', 16, 0.025, 0.030),
            ('o', 15, 0.040, 0.035),
            ('i', 14, 0.050, 0.070),
            ('n', 13, 0.020, 0.020),
            ('s', 12, 0.080, 0.040),
            ('r', 12, 0.060, 0.065),
            ('h', 11, 0.020, 0.010),
            ('l', 8, 0.045, 0.060),
            ('c', 6, 0.110, 0.060),
            ('y', 4, 0.130, 0.170),
            ('b', 3, 0.150, 0.152),
            ('v', 2, 0.180, 0.120),
            ('T', 1, 0.120, 0.200),
            ('q', 0, 0.5, 0.5),
        ];
        let records = (0..crate::weak_keys::WINDOW)
            .map(|i| {
                let latest = i >= crate::weak_keys::WINDOW - crate::weak_keys::RECENT;
                let keys = keys
                    .iter()
                    .map(|&(c, n, old, new)| {
                        let seen = if n == 0 { u32::from(i % 10 == 0) } else { n };
                        let rate = if latest { new } else { old };
                        // Spread the misses over the races, not all in one.
                        let missed = ((f64::from(seen) * rate * (i + 1) as f64).floor() - (f64::from(seen) * rate * i as f64).floor()) as u32;
                        (c, [seen, missed.min(seen)])
                    })
                    .collect();
                RaceRecord { timestamp: 1_800_000_000 + i as u64 * 600, wpm: 80.0, accuracy: 0.96, seconds: 40.0, mode: "classic".into(), keys, ..Default::default() }
            })
            .collect();
        Some(records)
    }
}
