//! The font picker: a search field over the installed fonts, opened from a
//! font row in the settings.

use super::*;

impl SettingsScreen {
    pub(super) fn open_picker(&mut self, row: Row, s: &mut Settings, fonts: &FontLibrary, out: &mut Outcome) {
        let current = font_mut(s, row).and_then(|f| f.clone());
        let selected = current
            .as_ref()
            .and_then(|c| fonts.families.iter().position(|f| f == c))
            .map_or(0, |i| i + 1);
        self.picker = Some(FontPicker {
            row,
            query: String::new(),
            selected,
            original: current,
            just_opened: true,
        });
        out.sounds.push(UiSound::Select);
    }

    pub(super) fn font_picker(&mut self, ui: &mut egui::Ui, s: &mut Settings, fonts: &FontLibrary, pal: &Palette, out: &mut Outcome) {
        let picker = self.picker.as_mut().unwrap();
        let title = if picker.row == Row::RaceFont { "Race text font" } else { "Interface font" };

        let needle = picker.query.to_lowercase();
        let mut entries: Vec<Option<&String>> = vec![None];
        entries.extend(fonts.families.iter().filter(|f| f.to_lowercase().contains(&needle)).map(Some));

        // Keys while the search box has focus.
        let (up, down, page_up, page_down, enter, esc) = ui.input_mut(|i| {
            let ctrl = egui::Modifiers::CTRL;
            let up = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)
                || i.consume_key(ctrl, Key::K)
                || i.consume_key(ctrl, Key::P);
            let down = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)
                || i.consume_key(ctrl, Key::J)
                || i.consume_key(ctrl, Key::N);
            (
                up,
                down,
                i.consume_key(egui::Modifiers::NONE, Key::PageUp),
                i.consume_key(egui::Modifiers::NONE, Key::PageDown),
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
            )
        });
        // The Enter that opened the picker is still in this frame's input:
        // don't let it pick (and close) right away.
        let (enter, esc) = if picker.just_opened { (false, false) } else { (enter, esc) };
        let before = picker.selected;
        let last = entries.len().saturating_sub(1);
        if up {
            picker.selected = picker.selected.saturating_sub(1);
        }
        if down {
            picker.selected = (picker.selected + 1).min(last);
        }
        if page_up {
            picker.selected = picker.selected.saturating_sub(10);
        }
        if page_down {
            picker.selected = (picker.selected + 10).min(last);
        }
        picker.selected = picker.selected.min(last);
        let moved = picker.selected != before;
        if moved {
            out.sounds.push(UiSound::Move);
        }

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(icon::TEXT_T).size(22.0).color(pal.accent.color()));
            ui.label(egui::RichText::new(title).size(22.0).strong());
        });
        ui.label(
            egui::RichText::new("type to search     ↑ ↓ / ctrl+j k  move     enter  choose     esc  cancel")
                .size(12.0)
                .color(pal.text_dim.color()),
        );
        ui.add_space(10.0);
        let search = ui.add(
            egui::TextEdit::singleline(&mut picker.query)
                .hint_text(format!("{}  search {} fonts", icon::MAGNIFYING_GLASS, fonts.families.len()))
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10, 8)),
        );
        if picker.just_opened || !search.has_focus() {
            search.request_focus();
            picker.just_opened = false;
        }
        if search.changed() {
            picker.selected = 0;
        }
        ui.add_space(8.0);

        // Live preview: the highlighted font is applied while browsing.
        let chosen = entries.get(picker.selected).copied().flatten().cloned();
        if let Some(target) = font_mut(s, picker.row)
            && *target != chosen && (moved || search.changed()) {
                *target = chosen.clone();
            }
        if picker.row == Row::RaceFont {
            widgets::card(pal).inner_margin(Margin::same(12)).show_glass(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("The quick brown fox jumps over the lazy dog. 0123456789")
                        .font(FontId::new(s.fonts.passage_size.min(28.0), crate::fonts::passage_family())),
                );
            });
            ui.add_space(8.0);
        }

        let row_h = 30.0;
        let mut clicked = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, entries.len(), |ui, range| {
            for i in range {
                let name = entries[i].map_or("Built-in", |s| s.as_str());
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
                let sel = i == picker.selected;
                if sel || resp.hovered() {
                    ui.painter().rect_filled(r, 8.0, pal.text.alpha(if sel { 0.10 } else { 0.05 }));
                }
                if sel {
                    ui.painter().rect_filled(Rect::from_min_size(r.min + Vec2::new(0.0, 7.0), Vec2::new(3.0, 16.0)), 2.0, pal.accent.color());
                    if moved {
                        resp.scroll_to_me(None);
                    }
                }
                ui.painter().text(
                    Pos2::new(r.left() + 14.0, r.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(size::BODY),
                    if sel { pal.text.color() } else { pal.text_dim.color() },
                );
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
        });

        if let Some(i) = clicked {
            picker.selected = i;
        }
        if enter || clicked.is_some() {
            let chosen = entries.get(picker.selected).copied().flatten().cloned();
            if let Some(target) = font_mut(s, picker.row) {
                *target = chosen;
            }
            self.picker = None;
            out.sounds.push(UiSound::Select);
        } else if esc {
            let original = picker.original.clone();
            if let Some(target) = font_mut(s, picker.row) {
                *target = original;
            }
            self.picker = None;
            out.sounds.push(UiSound::Back);
        }
    }
}
