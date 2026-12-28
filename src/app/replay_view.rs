//! Watching replays and racing ghosts.

use super::*;
use crate::widgets::GlassFrame;

impl TypeFever {
    /// Race against the recorded run `timestamp`, on its text and rules.
    pub(super) fn start_ghost(&mut self, timestamp: u64, now: f64) {
        let Some(replay) = self.replays.get(timestamp) else {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("That race has no replay.", now);
            return;
        };
        self.race_against(replay, now);
    }

    pub(super) fn race_against(&mut self, replay: Replay, now: f64) {
        self.challenge.racing = None;
        self.mode = GameMode::Ghost;
        self.race_text = replay.text.clone();
        self.ghost = Some(GhostRun { head: Playhead::new(&replay), replay });
        self.restart(now);
    }

    /// Watch the recorded race `timestamp`.
    pub(super) fn open_replay(&mut self, timestamp: u64, number: Option<usize>, now: f64) {
        let Some(replay) = self.replays.get(timestamp) else {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("No replay for this race. Races are recorded from now on.", now);
            return;
        };
        self.ui_sound(UiSound::Select, 1.0);
        self.watch(replay, number, now);
    }

    /// Watch a run, yours or someone else's.
    pub(super) fn watch(&mut self, replay: Replay, number: Option<usize>, now: f64) {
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

    pub(super) fn close_replay(&mut self, now: f64) {
        self.ui_sound(UiSound::Back, 1.0);
        let back = self.replay_view.take().map_or(Screen::Home, |v| v.back);
        // Back to results without replaying their entrance lock and XP animation.
        if matches!(back, Screen::Results(_)) {
            self.set_screen(back, -Vec2::X, now - XP_ANIM - 1.0);
        } else {
            self.navigate(back, -Vec2::X, now);
        }
    }

    pub(super) fn replay_nav(&mut self, n: Nav, now: f64) {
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
                // The run itself: someone else's isn't among your replays.
                let replay = v.replay.clone();
                self.replay_view = None;
                self.ui_sound(UiSound::Select, 1.0);
                self.race_against(replay, now);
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

    pub(super) fn replay_screen(&mut self, ui: &mut egui::Ui, now: f64) {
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
        let crumbs = if matches!(v.back, Screen::Daily) {
            vec![(icon::HOUSE, "Home"), (icon::CALENDAR_CHECK, "Daily challenge"), (icon::PLAY, title.as_str())]
        } else if from_results {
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
                gone: false,
            },
        );
        ui.add_space(20.0);
        let _ = look;
        self.passage_card(ui, &pal, race, rt, 0.0, f32::INFINITY);
        ui.add_space(18.0);

        // ---- timeline
        let mut seek = None;
        let mut toggle = false;
        let mut speed = None;
        widgets::card(&pal).inner_margin(Margin::symmetric(16, 12)).show_glass(ui, |ui| {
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
}

pub(super) struct GhostRun {
    pub(super) replay: Replay,
    pub(super) head: Playhead,
}

pub(super) struct ReplayView {
    pub(super) replay: Replay,
    pub(super) head: Playhead,
    /// Seconds into the replay.
    pub(super) t: f64,
    pub(super) playing: bool,
    pub(super) speed: f64,
    pub(super) samples: Vec<Sample>,
    /// Times of wrong keys.
    pub(super) mistakes: Vec<f64>,
    /// Where Esc goes back to.
    pub(super) back: Screen,
    /// Race number shown in the breadcrumbs.
    pub(super) number: Option<usize>,
}
