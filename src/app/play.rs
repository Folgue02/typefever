//! Play menus: group tiles, mode lists and the details panel.

use super::*;
use crate::widgets::GlassFrame;

impl TypeFever {
    /// Open a sub-menu on the Play screen.
    pub(super) fn play_open(&mut self, group: Group, now: f64) {
        self.play_path.push(group);
        self.play_selected = 0;
        self.play_page_since = now;
        self.play_dir = 1.0;
    }

    /// Go back to the menu at `depth` (1 = the top Singleplayer / Multiplayer
    /// menu); 0 leaves to home.
    pub(super) fn play_back_to(&mut self, depth: usize, now: f64) {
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

    pub(super) fn play_activate(&mut self, entry: Entry, now: f64) {
        match entry {
            // Casual has no mode to pick: it's voted on in the lobby.
            Entry::Group(Group::Casual) | Entry::Online(crate::modes::Queue::Casual, _) if !self.in_squad() => self.quick_match(now),
            Entry::Group(g) => {
                self.ui_sound(UiSound::Select, 1.0);
                self.play_open(g, now);
            }
            Entry::Mode(m) => self.start_mode(m, now),
            Entry::Squad(m) => self.squad_start(m, now),
            Entry::Custom => self.open_custom(now),
            Entry::Daily => self.open_daily(Vec2::X, now),
            Entry::Online(crate::modes::Queue::Casual, _) if self.in_squad() => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast("Quick match is solo for now. Race your squad from Squad race.", now);
            }
            Entry::Online(..) => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast(&format!("{}: {}.", entry.label(), entry.locked().unwrap_or("not ready")), now);
            }
        }
    }

    /// Why `entry` can't be picked with your squad as it is, if it can't.
    pub(super) fn squad_block(&self, entry: Entry) -> Option<&'static str> {
        let squad = self.in_squad();
        match entry {
            Entry::Squad(_) | Entry::Custom if !squad => Some("Needs a squad: invite friends first"),
            Entry::Online(crate::modes::Queue::Casual, _) | Entry::Group(Group::Casual) if squad => Some("Solo only: leave your squad to quick match"),
            _ => None,
        }
    }

    pub(super) fn open_play(&mut self, root: Group, now: f64) {
        self.ui_sound(UiSound::Select, 1.0);
        self.play_path = vec![root];
        self.play_selected = 0;
        self.play_page_since = now;
        self.play_dir = 1.0;
        self.navigate(Screen::Play, Vec2::X, now);
    }

    pub(super) fn play_nav(&mut self, n: Nav, now: f64) {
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

    /// Play: breadcrumbs on top, then the open menu: big tiles when it only
    /// holds sub-menus, otherwise a list with the highlighted entry's details.
    pub(super) fn play_screen(&mut self, ui: &mut egui::Ui, now: f64) {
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
        if blocked.get(self.play_selected).copied().unwrap_or(false)
            && let Some(i) = (0..entries.len()).find(|&i| !blocked[i]) {
                self.play_selected = i;
            }
        let selected = self.play_selected.min(entries.len() - 1);
        let leader_name = self.online.members().iter().find(|m| m.id == self.online.host()).map_or_else(String::new, |m| m.name.clone());
        let racers = self.online.members().iter().filter(|m| !m.busy).count();
        let squad = self.in_squad().then_some((self.online.is_host(), leader_name.as_str(), racers));
        let closed = |e: Entry| match e {
            Entry::Daily => self.server_block(),
            _ => e.locked().map(String::from),
        };
        let mut hovered = None;
        let mut activate = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            if shows_tiles(group) {
                // Short reason on a locked tile: "Solo only: leave…" → "solo only".
                let why: Vec<Option<String>> = entries
                    .iter()
                    .map(|&e| self.squad_block(e).map(|r| r.split(':').next().unwrap_or(r).to_lowercase()))
                    .collect();
                let (h, c) = group_tiles(ui, &pal, entries, selected, &why);
                hovered = h;
                activate = c;
                return;
            }
            let avail = ui.available_size();
            let stacked = avail.x < STACK_BELOW;
            let height = (avail.y - 16.0).clamp(420.0, 720.0);
            // Follow the keyboard selection when it moves.
            let key = egui::Id::unique("play_list_sel");
            let moved = ui.data(|d| d.get_temp::<usize>(key)) != Some(selected);
            ui.data_mut(|d| d.insert_temp(key, selected));
            let mut list = |ui: &mut egui::Ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, entry) in entries.iter().enumerate() {
                    let trailing = match entry {
                        Entry::Group(_) => Some(icon::CARET_RIGHT),
                        _ => closed(*entry).map(|_| icon::LOCK_SIMPLE),
                    };
                    let resp = list_row(ui, &pal, entry.glyph(), entry.label(), entry.hint(), Some(NUMBER_KEYS[i]), trailing, i == selected, blocked[i]);
                    if i == selected && moved && !resp.hovered() {
                        resp.scroll_to_me(None);
                    }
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
                    widgets::card(&pal).inner_margin(Margin::same(14)).show_glass(ui, |ui| {
                        ui.set_width(ui.available_width());
                        list(ui);
                    });
                    ui.add_space(16.0);
                    start_clicked = entry_panel(ui, &pal, entries[selected], closed(entries[selected]), &self.history, 420.0, squad);
                });
            } else {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(380.0, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                        widgets::card(&pal).inner_margin(Margin::same(10)).show_glass(ui, |ui| {
                            // Scrolls when the window is too short for the list.
                            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(height - 20.0).show(ui, |ui| {
                                // Room for the selection's outline and glow.
                                egui::Frame::new().inner_margin(Margin::same(4)).show(ui, |ui| list(ui));
                            });
                        });
                    });
                    ui.add_space(24.0);
                    let w = ui.available_width();
                    ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                        start_clicked = entry_panel(ui, &pal, entries[selected], closed(entries[selected]), &self.history, height, squad);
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
}

/// Right-hand panel describing the highlighted Play entry: what it is, its
/// rules, your stats for it, and a Start (or Open) button.
/// `closed`: why it can't be played yet. `squad`: for squad races, (you lead, leader's name, racers).
pub(super) fn entry_panel(ui: &mut egui::Ui, pal: &Palette, entry: Entry, closed: Option<String>, history: &History, height: f32, squad: Option<(bool, &str, usize)>) -> bool {
    let mut start = false;
    let open = closed.is_none();
    widgets::card(pal).inner_margin(Margin::same(24)).show_glass(ui, |ui| {
        ui.set_min_size(Vec2::new(ui.available_width(), height - 48.0));

        // Header: big icon, name, status.
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
            paint_icon(ui.painter(), r, entry.glyph(), 34.0, pal.accent.color());
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(entry.label()).size(size::TITLE).strong());
                match &closed {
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
            Entry::Daily if open => {
                ui.add_space(18.0);
                if action_button(ui, pal, icon::CARET_RIGHT, "Open", "enter", true).clicked() {
                    start = true;
                }
            }
            Entry::Mode(mode) if open => {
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
pub(super) fn mode_stats(ui: &mut egui::Ui, pal: &Palette, mode: GameMode, history: &History) {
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

/// Whether a Play menu shows big tiles (it only holds sub-menus) instead of a list.
pub(super) fn shows_tiles(group: Group) -> bool {
    group.entries().iter().all(|e| matches!(e, Entry::Group(_)))
}

/// Sub-menus as big side-by-side tiles. Returns (newly hovered, clicked) indices.
pub(super) fn group_tiles(ui: &mut egui::Ui, pal: &Palette, entries: &[Entry], selected: usize, blocked: &[Option<String>]) -> (Option<usize>, Option<usize>) {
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
        let why = blocked.get(i).cloned().flatten();
        let off = why.is_some();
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
        widgets::paint_glass(ui, rect, size::CARD_RADIUS as f32, pal);
        let painter = ui.painter();
        widgets::highlight(painter, rect, size::CARD_RADIUS as f32, hover, t, pal);

        let modes = group.entries();
        let pad = if wide { 28.0 } else { 18.0 };

        // A big, thin, faded icon bleeding off the bottom-right corner.
        let mark = if wide { (h * 0.62).min(w * 0.6) } else { h * 0.9 };
        let mark_at = Pos2::new(rect.right() - mark * 0.32, rect.bottom() - mark * 0.26);
        painter.with_clip_rect(rect.shrink(1.0)).text(
            mark_at,
            Align2::CENTER_CENTER,
            group.glyph(),
            fonts::icon_light(mark),
            pal.accent.alpha(0.07 + 0.07 * t.max(hover)),
        );
        key_badge(painter, Pos2::new(rect.right() - pad, rect.top() + pad + 10.0), Align2::RIGHT_CENTER, NUMBER_KEYS[i], pal);

        let top = rect.top() + pad + if wide { 30.0 } else { 18.0 };
        let (tx, text_w) = (rect.left() + pad, w - 2.0 * pad - if wide { 0.0 } else { 40.0 });
        painter.text(Pos2::new(tx, top), Align2::LEFT_TOP, group.label(), FontId::proportional(size::TITLE + 8.0), pal.text.color());
        painter.text(Pos2::new(tx, top + 40.0), Align2::LEFT_TOP, group.hint(), FontId::proportional(size::BODY), pal.accent.color().lerp_to_gamma(pal.text.color(), 0.3));
        if wide {
            let desc = painter.layout(group.description().to_string(), FontId::proportional(size::BODY), pal.text_dim.color(), text_w);
            painter.galley(Pos2::new(tx, top + 68.0), desc, pal.text_dim.color());
        }

        // The modes inside, as chips along the bottom (wrapping upwards).
        let chips: Vec<_> = modes
            .iter()
            .map(|m| {
                let soon = m.locked().is_some();
                let text = if soon { format!("{} · soon", m.label()) } else { m.label().to_string() };
                let color = if soon { pal.text_dim.color() } else { pal.text.color().gamma_multiply(0.85) };
                (painter.layout_no_wrap(text, FontId::proportional(size::SMALL), color), soon)
            })
            .collect();
        let chip_h = 24.0;
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        let mut x = 0.0;
        for (k, (g, _)) in chips.iter().enumerate() {
            let cw = g.size().x + 20.0;
            if x > 0.0 && x + cw > text_w {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().unwrap().push(k);
            x += cw + 6.0;
        }
        for (r, row) in rows.iter().enumerate() {
            let y = rect.bottom() - pad - chip_h - (rows.len() - 1 - r) as f32 * (chip_h + 6.0);
            let mut x = tx;
            for &k in row {
                let (g, soon) = &chips[k];
                let chip = Rect::from_min_size(Pos2::new(x, y), Vec2::new(g.size().x + 20.0, chip_h));
                painter.rect_filled(chip, chip_h / 2.0, pal.card.alpha(0.9));
                let stroke = if *soon { pal.text_dim.alpha(0.25) } else { pal.text.alpha(0.16) };
                painter.rect_stroke(chip, chip_h / 2.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
                painter.galley(chip.center() - g.size() / 2.0, g.clone(), pal.text.color());
                x = chip.right() + 6.0;
            }
        }
        if off {
            painter.rect_filled(rect, size::CARD_RADIUS as f32, pal.background.alpha(0.55));
            // Locked: a lock and the reason in a few words, top-left, undimmed.
            if let Some(why) = &why {
                painter.text(
                        Pos2::new(rect.left() + pad, rect.top() + pad + 10.0),
                        Align2::LEFT_CENTER,
                        format!("{}  {why}", icon::LOCK_SIMPLE),
                        FontId::proportional(size::SMALL),
                        pal.text.color(),
                );
            }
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
