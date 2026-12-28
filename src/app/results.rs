//! Solo results: what the race meant, your numbers against your usual, and
//! what it earned. The words come from `crate::recap`.

use super::*;
use crate::history::{level_of, xp_for_level};
use crate::widgets::GlassFrame;

impl TypeFever {
    /// The race just ended: line up its sounds, and say it in a toast online,
    /// where the results are about everyone.
    pub(super) fn celebrate(&mut self, recap: Recap, now: f64) {
        self.fanfare.clear();
        self.ui_sound(if recap.is_win() { UiSound::Best } else { UiSound::Select }, if recap.is_win() { 1.0 } else { 1.12 });
        if !recap.badges.is_empty() {
            self.fanfare.push((now + 0.9, UiSound::Badge));
        }
        if recap.level_up.is_some() {
            // When the bar has filled.
            self.fanfare.push((now + if self.settings.reduce_motion { 0.5 } else { XP_ANIM }, UiSound::LevelUp));
        }
        if self.net.is_some() {
            if let Some(b) = recap.badges.first() {
                self.toast(&format!("Badge unlocked: {}", b.label()), now);
            } else if recap.beaten_best.is_some() {
                self.toast(&format!("New personal best: {:.0} wpm", recap.wpm), now);
            } else if let Some(level) = recap.level_up {
                self.toast(&format!("Level up! Level {level}"), now);
            }
        }
        self.recap = recap;
    }

    /// Plays the results' sounds when their moment comes. Moving on drops them.
    pub(super) fn play_fanfare(&mut self, now: f64) {
        if self.fanfare.is_empty() {
            return;
        }
        if !matches!(self.screen, Screen::Results(_)) && self.transition.is_none() {
            self.fanfare.clear();
            return;
        }
        let (due, later): (Vec<_>, Vec<_>) = self.fanfare.drain(..).partition(|&(at, _)| now >= at);
        self.fanfare = later;
        for (_, s) in due {
            self.ui_sound(s, 1.0);
        }
    }

    pub(super) fn results_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        if self.custom_results_shown() {
            self.custom_results(ui, now);
            return;
        }
        if self.standings_shown() {
            self.standings_results(ui, now);
            return;
        }
        let pal = self.pal().clone();
        let Screen::Results(result) = &self.screen else { return };
        let since = now - self.screen_since;
        let narrow = ui.available_width() < size::NARROW;

        ui.add_space(12.0);
        let words = self.race_text.split_whitespace().count();
        let mut start: String = self.race_text.chars().take(40).collect();
        if start.len() < self.race_text.len() {
            start = format!("{}…", start.trim_end());
        }
        let status = if self.mode.time_limit().is_some() || self.race_text.is_empty() {
            format_time(result.seconds)
        } else {
            format!("{} · {words} words · “{start}”", format_time(result.seconds))
        };
        let home = page_header(ui, &pal, &[(icon::HOUSE, "Home"), self.race_title()], &status, |_| {}) == Some(0);

        let daily = self.is_daily();
        let mut secondary = vec![(icon::ARROW_COUNTER_CLOCKWISE, "Retry text", "r")];
        if self.results_replay.is_some() {
            secondary.push((icon::FILM_STRIP, "Watch replay", "w"));
            // No room for a third one in a very narrow window; g still works.
            if ui.available_width() >= 520.0 {
                secondary.push((icon::GHOST, "Race this ghost", "g"));
            }
        }
        let bar = Bar {
            back: Some((icon::CARET_LEFT, "Home", "esc")),
            secondary,
            primary: Some(if daily { (icon::RANKING, "Leaderboard", "enter") } else { (icon::FLAG_CHECKERED, "Next race", "enter") }),
            ..Default::default()
        };
        let t = if self.settings.reduce_motion { 1.0 } else { ease_out(((since - 0.3) / (XP_ANIM - 0.3)).clamp(0.0, 1.0) as f32) };
        let (before, after) = self.results_xp;
        let recap = &self.recap;
        let reward = |ui: &mut egui::Ui| {
            if daily {
                self.standing_card(ui, &pal);
                ui.add_space(12.0);
            }
            level_side(ui, &pal, before, after, t);
            self.daily_goal_done(ui, &pal, since);
            for &b in &recap.badges {
                ui.add_space(12.0);
                badge_card(ui, &pal, b);
            }
        };
        let hit = page_with_bar(ui, &pal, &bar, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if narrow {
                    banner(ui, &pal, recap);
                    ui.add_space(12.0);
                    tiles(ui, &pal, recap, result);
                    ui.add_space(12.0);
                    reward(ui);
                    ui.add_space(12.0);
                    speed_card(ui, &pal, recap, result);
                    ui.add_space(12.0);
                    missed_card(ui, &pal, result);
                    return;
                }
                let gap = 20.0;
                let main_w = ui.available_width() - size::SIDE - gap;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.vertical(|ui| {
                        ui.set_width(main_w);
                        banner(ui, &pal, recap);
                        ui.add_space(12.0);
                        tiles(ui, &pal, recap, result);
                        ui.add_space(12.0);
                        speed_card(ui, &pal, recap, result);
                    });
                    ui.add_space(gap);
                    ui.vertical(|ui| {
                        ui.set_width(size::SIDE);
                        reward(ui);
                        ui.add_space(12.0);
                        missed_card(ui, &pal, result);
                    });
                });
            });
        });
        if home {
            self.go_home(now);
            return;
        }
        // Same grace as the keys: a click meant for the race doesn't count.
        if since < RESULTS_LOCK {
            return;
        }
        match hit {
            Some(BarHit::Back) => self.go_home(now),
            Some(BarHit::Primary) => self.results_action(0, now),
            Some(BarHit::Secondary(0)) => self.results_action(1, now),
            Some(BarHit::Secondary(1)) => self.results_action(2, now),
            Some(BarHit::Secondary(_)) => self.race_own_ghost(now),
            None => {}
        }
    }

    /// Race the run you just finished.
    pub(super) fn race_own_ghost(&mut self, now: f64) {
        match self.results_replay {
            Some(ts) => {
                self.ui_sound(UiSound::Select, 1.0);
                self.start_ghost(ts, now);
            }
            None => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast("This race couldn't be recorded.", now);
            }
        }
    }
}

/// The headline: your speed, and what it means. Lit up for a win.
fn banner(ui: &mut egui::Ui, pal: &Palette, r: &Recap) {
    let win = r.is_win();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
    let radius = f32::from(size::CARD_RADIUS);
    widgets::paint_glass(ui, rect, f32::from(size::CARD_RADIUS), pal);
    let painter = ui.painter();
    if win {
        painter.rect(rect, radius, pal.accent.alpha(0.14), Stroke::new(1.5, pal.accent.alpha(0.6)), StrokeKind::Inside);
    }
    let y = rect.center().y;
    let n = painter.text(Pos2::new(rect.left() + 22.0, y), Align2::LEFT_CENTER, format!("{:.0}", r.wpm), FontId::proportional(48.0), pal.accent.color());
    let u = painter.text(Pos2::new(n.right() + 6.0, y - 8.0), Align2::LEFT_CENTER, "wpm", FontId::proportional(size::LABEL), pal.accent.color());
    let mut right = rect.right() - 20.0;
    if win {
        paint_icon(painter, Rect::from_center_size(Pos2::new(right - 18.0, y), Vec2::splat(36.0)), icon::TROPHY, 34.0, pal.accent.color());
        right -= 52.0;
    }
    let x = u.right() + 22.0;
    let w = (right - x).max(40.0);
    // Narrow windows wrap the words instead of cutting them.
    let mut job = LayoutJob::default();
    job.wrap.max_width = w;
    let part = |size: f32, color| egui::TextFormat { font_id: FontId::proportional(size), color, ..Default::default() };
    job.append(&r.headline(), 0.0, part(size::HEADING, pal.text.color()));
    if w > 260.0 {
        job.append(&format!("\n{}", r.detail()), 0.0, part(size::SMALL, pal.text_dim.color()));
    }
    let g = painter.layout_job(job);
    painter.galley(Pos2::new(x, y - g.size().y / 2.0), g, pal.text.color());
}

/// Speed, accuracy, errors and time, against your usual.
fn tiles(ui: &mut egui::Ui, pal: &Palette, r: &Recap, result: &RaceResult) {
    let gap = 10.0;
    let cols = if ui.available_width() < 520.0 { 2 } else { 4 };
    let w = (ui.available_width() - gap * (cols - 1) as f32) / cols as f32;
    let u = r.usual;
    let cells = [
        ("speed", format!("{:.1}", result.wpm), u.map(|u| (result.wpm - u.wpm, format!("usual {:.0}", u.wpm)))),
        ("accuracy", format!("{:.1}%", result.accuracy * 100.0), u.map(|u| ((result.accuracy - u.accuracy) * 100.0, format!("usual {:.1}%", u.accuracy * 100.0)))),
        ("errors", result.errors.to_string(), None),
        ("consistency", format!("{:.0}%", result.consistency()), None),
    ];
    let rows = cells.len() / cols;
    let h = 72.0;
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * h + (rows - 1) as f32 * gap), Sense::hover());
    for (i, (label, value, usual)) in cells.into_iter().enumerate() {
        let at = area.min + Vec2::new((i % cols) as f32 * (w + gap), (i / cols) as f32 * (h + gap));
        let rect = Rect::from_min_size(at, Vec2::new(w, h));
        widgets::paint_glass(ui, rect, f32::from(size::CARD_RADIUS), pal);
        let painter = ui.painter();
        let x = rect.left() + 14.0;
        painter.text(Pos2::new(x, rect.top() + 15.0), Align2::LEFT_CENTER, label, FontId::proportional(size::CAPTION), pal.text_dim.color());
        let v = painter.text(Pos2::new(x, rect.top() + 36.0), Align2::LEFT_CENTER, value, FontId::proportional(size::TITLE), pal.text.color());
        let note = match (label, &usual) {
            (_, Some((_, note))) => note.clone(),
            ("errors", _) if result.errors == 0 => "flawless".into(),
            ("consistency", _) => "how even it was".into(),
            _ => String::new(),
        };
        painter.text(Pos2::new(x, rect.top() + 57.0), Align2::LEFT_CENTER, note, FontId::proportional(size::CAPTION), pal.text_dim.color());
        if let Some((d, _)) = usual
            && d.abs() >= 0.05
        {
            // Slower isn't a mistake: only gains get a color.
            let (sign, color) = if d > 0.0 { ("+", pal.accent.color()) } else { ("−", pal.text_dim.color()) };
            painter.text(Pos2::new(v.right() + 8.0, rect.top() + 38.0), Align2::LEFT_CENTER, format!("{sign}{:.1}", d.abs()), FontId::proportional(size::SMALL), color);
        }
    }
}

fn speed_card(ui: &mut egui::Ui, pal: &Palette, r: &Recap, result: &RaceResult) {
    let title = if r.usual.is_some() { "speed over this race · dashed: your usual" } else { "speed over this race" };
    widgets::section_label(ui, pal, icon::CHART_LINE_UP, title);
    let points: PlotPoints = result.samples.iter().map(|s| [s.t, s.wpm]).collect();
    widgets::chart_with_usual(ui, pal, "race_plot", points, "seconds", r.usual.map(|u| u.wpm), 130.0);
}

fn missed_card(ui: &mut egui::Ui, pal: &Palette, result: &RaceResult) {
    widgets::card(pal).inner_margin(Margin::same(16)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new(format!("{}  Missed keys", icon::TARGET)).size(size::SMALL).color(pal.text_dim.color()));
        ui.add_space(6.0);
        let mut missed: Vec<_> = result.missed.iter().collect();
        missed.sort_by(|a, b| b.1.cmp(a.1));
        ui.horizontal_wrapped(|ui| {
            if missed.is_empty() {
                ui.label(egui::RichText::new(format!("{}  none, flawless!", icon::SPARKLE)).size(size::BODY).color(pal.text.color()));
            }
            for (c, n) in missed.into_iter().take(8) {
                let key = if *c == ' ' { "space".to_string() } else { c.to_string() };
                widgets::chip(ui, pal, "", &format!("{key} ×{n}"));
            }
        });
    });
}

fn badge_card(ui: &mut egui::Ui, pal: &Palette, b: crate::profile::BadgeKind) {
    widgets::card(pal).stroke(Stroke::new(1.0, pal.accent.alpha(0.55))).inner_margin(Margin::same(16)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            paint_icon(ui.painter(), r, crate::stats_screen::badge_glyph(b), 32.0, pal.accent.color());
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(format!("Badge unlocked: {}", b.label())).size(size::BODY).color(pal.text.color()));
                ui.label(egui::RichText::new(b.how()).size(size::SMALL).color(pal.text_dim.color()));
            });
        });
    });
}

/// The XP card for the side column.
fn level_side(ui: &mut egui::Ui, pal: &Palette, before: f64, after: f64, t: f32) {
    let (level, frac) = level_of(before + (after - before) * t as f64);
    let leveled = level > level_of(before).0;
    widgets::card(pal).inner_margin(Margin::same(16)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let title = if leveled { format!("{}  Level up! Level {level}", icon::ARROW_FAT_UP) } else { format!("Level {level}") };
            ui.label(egui::RichText::new(title).size(size::LABEL).color(if leveled { pal.accent.color() } else { pal.text.color() }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("+{:.0} XP", (after - before).max(0.0) * t as f64)).size(size::LABEL).color(pal.accent.color()));
            });
        });
        ui.add_space(6.0);
        xp_bar(ui, pal, before, after, t);
        ui.add_space(4.0);
        let need = xp_for_level(level);
        ui.label(egui::RichText::new(format!("{:.0} XP to level {}", (1.0 - frac as f64) * need, level + 1)).size(size::CAPTION).color(pal.text_dim.color()));
    });
}

/// The XP bar: what you had, and what this race added.
fn xp_bar(ui: &mut egui::Ui, pal: &Palette, before: f64, after: f64, t: f32) {
    let (level, frac) = level_of(before + (after - before) * t as f64);
    let (start_level, _) = level_of(before);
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
}
