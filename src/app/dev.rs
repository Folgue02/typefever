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
}
