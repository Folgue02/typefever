//! Settings screen, laid out like a desktop app's preferences: a sidebar of
//! categories on the left and the selected category's options on the right.
//!
//! Keyboard: in the sidebar j/k (↑/↓) pick a category and l/Enter (→) moves
//! into its options. In the options, j/k move, h/l change the value (Shift for
//! bigger steps), Enter toggles or opens, and h at a value's edge or Esc
//! returns to the sidebar. Esc in the sidebar leaves the settings.

use eframe::egui::{
    self, Align2, FontId, Key, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};
use egui_phosphor::bold as icon;
use crate::widgets::GlassFrame;

use crate::fonts::FontLibrary;
use crate::nav::Nav;
use crate::settings::{CaretStyle, ErrorSound, Palette, Rgb, Settings};
use crate::sound::UiSound;
use crate::widgets::size;
use crate::widgets::{self, paint_icon};

mod font_picker;

// ---- structure -------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    UiScale,
    SelectionGlow,
    Palette,
    CaretStyle,
    SmoothCaret,
    CaretBlink,
    SpaceMarker,
    LiveStats,
    ProgressBar,
    BgAnimated,
    BgSpeed,
    BgIntensity,
    BgCalm,
    UiSounds,
    UiVolume,
    MistakeSound,
    MistakeStyle,
    MistakeVolume,
    RaceFont,
    RaceFontSize,
    UiFont,
    ReduceMotion,
    DailyGoal,
    ShowOnBoards,
    ExportData,
    DeleteAccount,
}

struct Category {
    name: &'static str,
    glyph: &'static str,
    group: &'static str,
    sections: &'static [(&'static str, &'static [Row])],
}

/// The page about the server and your account on it.
const PRIVACY: &str = "Privacy";
const SERVER_NOTE: &str = "Your races go to typefever's server with every key you type in them, for your stats, leaderboards, replays and catching cheaters. They're kept there, not on this computer. Nothing you type outside a race is sent.";

const CATEGORIES: &[Category] = &[
    Category {
        name: "Appearance",
        glyph: icon::PALETTE,
        group: "Look & feel",
        sections: &[
            ("Interface", &[Row::UiScale, Row::SelectionGlow]),
            ("Theme", &[Row::Palette]),
            ("Caret", &[Row::CaretStyle, Row::SmoothCaret, Row::CaretBlink]),
            ("Race screen", &[Row::SpaceMarker, Row::LiveStats, Row::ProgressBar]),
        ],
    },
    Category {
        name: "Background",
        glyph: icon::WAVE_SINE,
        group: "Look & feel",
        sections: &[
            ("Motion", &[Row::BgAnimated, Row::BgSpeed, Row::BgCalm]),
            ("Light", &[Row::BgIntensity]),
        ],
    },
    Category {
        name: "Fonts",
        glyph: icon::TEXT_AA,
        group: "Look & feel",
        sections: &[
            ("Race text", &[Row::RaceFont, Row::RaceFontSize]),
            ("Interface", &[Row::UiFont]),
        ],
    },
    Category {
        name: "Goals",
        glyph: icon::FIRE,
        group: "Experience",
        sections: &[("Every day", &[Row::DailyGoal])],
    },
    Category {
        name: "Sound",
        glyph: icon::SPEAKER_HIGH,
        group: "Experience",
        sections: &[
            ("Menus", &[Row::UiSounds, Row::UiVolume]),
            ("Mistakes", &[Row::MistakeSound, Row::MistakeStyle, Row::MistakeVolume]),
        ],
    },
    Category {
        name: "Accessibility",
        glyph: icon::EYE,
        group: "Experience",
        sections: &[("Motion", &[Row::ReduceMotion])],
    },
    Category {
        name: PRIVACY,
        glyph: icon::SHIELD_CHECK,
        group: "Experience",
        sections: &[
            ("Leaderboards", &[Row::ShowOnBoards]),
            ("Your account", &[Row::ExportData, Row::DeleteAccount]),
        ],
    },
];

impl Category {
    fn rows(&self) -> Vec<Row> {
        self.sections.iter().flat_map(|(_, rows)| rows.iter().copied()).collect()
    }
}

struct RowInfo {
    glyph: &'static str,
    label: &'static str,
    help: &'static str,
}

fn info(row: Row) -> RowInfo {
    let i = |glyph, label, help| RowInfo { glyph, label, help };
    match row {
        Row::UiScale => i(icon::MAGNIFYING_GLASS_PLUS, "Interface scale", "Size of everything on screen. Also ctrl +, ctrl - and ctrl 0."),
        Row::Palette => i(icon::SWATCHES, "Palette", "Colors for the whole game, background lines included."),
        Row::SelectionGlow => i(icon::SPARKLE, "Selection glow", "A light circles the item you rest on."),
        Row::CaretStyle => i(icon::CURSOR_TEXT, "Caret style", "How the caret in the race text looks."),
        Row::SmoothCaret => i(icon::WAVE_SINE, "Smooth caret", "Glide between letters. Off: jump straight there."),
        Row::CaretBlink => i(icon::EYE_CLOSED, "Blink before start", "Blink while waiting for your first key."),
        Row::SpaceMarker => i(icon::KEY_RETURN, "Mark pending spaces", "A small mark under the caret when a space is next."),
        Row::LiveStats => i(icon::GAUGE, "Live stats", "WPM, accuracy and time above the text."),
        Row::ProgressBar => i(icon::FLAG_CHECKERED, "Progress track", "The track above the text."),
        Row::BgAnimated => i(icon::PLAY, "Animate", "Let the lines drift, twist and breathe."),
        Row::BgSpeed => i(icon::GAUGE, "Speed", "How fast the background moves."),
        Row::BgCalm => i(icon::MOON, "Calm while racing", "Dim and slow the lines during a race."),
        Row::BgIntensity => i(icon::SUN, "Intensity", "Brightness of the lines and glow."),
        Row::UiSounds => i(icon::SPEAKER_SIMPLE_HIGH, "Menu sounds", "Soft sounds when moving and selecting."),
        Row::UiVolume => i(icon::SPEAKER_HIGH, "Menu volume", ""),
        Row::MistakeSound => i(icon::WARNING_CIRCLE, "Sound on mistakes", "A low tap when you type a wrong key."),
        Row::MistakeStyle => i(icon::WAVEFORM, "Mistake sound", "Changing it plays a preview."),
        Row::MistakeVolume => i(icon::SPEAKER_HIGH, "Mistake volume", ""),
        Row::RaceFont => i(icon::TEXT_T, "Font", "Enter to search, h/l to browse your installed fonts."),
        Row::RaceFontSize => i(icon::TEXT_AA, "Size", ""),
        Row::UiFont => i(icon::TEXT_ALIGN_LEFT, "Font", "Used for menus and labels."),
        Row::ReduceMotion => i(icon::HAND_PALM, "Reduce motion", "No screen transitions or moving background."),
        Row::DailyGoal => i(icon::TARGET, "Daily goal", "Races a day. Home shows how today is going."),
        Row::ShowOnBoards => i(icon::RANKING, "Show me on leaderboards", "Off: others can't see you there or watch your runs."),
        Row::ExportData => i(icon::DOWNLOAD_SIMPLE, "Save a copy", "Everything the server has about you, in one file."),
        Row::DeleteAccount => i(icon::TRASH, "Delete my account", "For good, with your races, stats and replays."),
    }
}

enum Kind {
    Toggle,
    Slider { min: f32, max: f32, step: f32, percent: bool },
    Choice,
    Font,
    /// Kept by the server, so the game does it (`Outcome::account`).
    Account(AccountAct),
}

fn kind(row: Row) -> Kind {
    let pct = |step| Kind::Slider { min: 0.0, max: 1.0, step, percent: true };
    match row {
        Row::BgAnimated
        | Row::BgCalm
        | Row::UiSounds
        | Row::MistakeSound
        | Row::ReduceMotion
        | Row::SelectionGlow
        | Row::SmoothCaret
        | Row::CaretBlink
        | Row::SpaceMarker
        | Row::LiveStats
        | Row::ProgressBar => Kind::Toggle,
        Row::UiScale => Kind::Slider { min: crate::settings::UI_SCALE_MIN, max: crate::settings::UI_SCALE_MAX, step: 0.05, percent: true },
        Row::BgSpeed => Kind::Slider { min: 0.2, max: 3.0, step: 0.1, percent: false },
        Row::BgIntensity | Row::UiVolume | Row::MistakeVolume => pct(0.05),
        Row::RaceFontSize => Kind::Slider { min: 16.0, max: 40.0, step: 1.0, percent: false },
        Row::Palette | Row::MistakeStyle | Row::CaretStyle | Row::DailyGoal => Kind::Choice,
        Row::RaceFont | Row::UiFont => Kind::Font,
        Row::ShowOnBoards => Kind::Account(AccountAct::ToggleShow),
        Row::ExportData => Kind::Account(AccountAct::Export),
        Row::DeleteAccount => Kind::Account(AccountAct::Delete),
    }
}

fn toggle_mut(s: &mut Settings, row: Row) -> Option<&mut bool> {
    Some(match row {
        Row::BgAnimated => &mut s.background.animated,
        Row::BgCalm => &mut s.background.calm_while_racing,
        Row::UiSounds => &mut s.sound.ui_sounds,
        Row::MistakeSound => &mut s.sound.error_sound,
        Row::ReduceMotion => &mut s.reduce_motion,
        Row::SelectionGlow => &mut s.selection_glow,
        Row::SmoothCaret => &mut s.race.smooth_caret,
        Row::CaretBlink => &mut s.race.caret_blink,
        Row::SpaceMarker => &mut s.race.space_marker,
        Row::LiveStats => &mut s.race.live_stats,
        Row::ProgressBar => &mut s.race.progress_bar,
        _ => return None,
    })
}

fn slider_mut(s: &mut Settings, row: Row) -> Option<&mut f32> {
    Some(match row {
        Row::UiScale => &mut s.ui_scale,
        Row::BgSpeed => &mut s.background.speed,
        Row::BgIntensity => &mut s.background.intensity,
        Row::UiVolume => &mut s.sound.ui_volume,
        Row::MistakeVolume => &mut s.sound.volume,
        Row::RaceFontSize => &mut s.fonts.passage_size,
        _ => return None,
    })
}

fn font_mut(s: &mut Settings, row: Row) -> Option<&mut Option<String>> {
    match row {
        Row::RaceFont => Some(&mut s.fonts.passage),
        Row::UiFont => Some(&mut s.fonts.ui),
        _ => None,
    }
}

// ---- state -----------------------------------------------------------------

#[derive(PartialEq, Eq, Clone, Copy)]
enum Focus {
    Sidebar,
    Options,
}

struct FontPicker {
    row: Row,
    query: String,
    selected: usize,
    /// Value before opening, restored on Esc.
    original: Option<String>,
    just_opened: bool,
}

pub struct SettingsScreen {
    category: usize,
    row: usize,
    focus: Focus,
    /// Changing the selected option's value with h/l (entered with Enter).
    editing: bool,
    picker: Option<FontPicker>,
    /// Scroll the selected row into view on the next frame.
    reveal: bool,
    /// What the game knows of your account; set before drawing.
    pub account: AccountView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountAct {
    ToggleShow,
    Export,
    Delete,
}

/// Your account on the server, for the Privacy page.
#[derive(Default)]
pub struct AccountView {
    /// The server can't be used (off, or no Steam).
    pub closed: bool,
    /// You deleted it: the delete row starts a new one instead.
    pub deleted: bool,
    /// Shown on leaderboards; None until the server says.
    pub show: Option<bool>,
    /// It couldn't be reached.
    pub trouble: bool,
    pub busy: Option<AccountAct>,
}

#[derive(Default)]
pub struct Outcome {
    pub back: bool,
    pub account: Option<AccountAct>,
    pub sounds: Vec<UiSound>,
    pub preview_error: bool,
}

impl SettingsScreen {
    pub fn new() -> Self {
        Self {
            category: 0,
            row: 0,
            focus: Focus::Sidebar,
            editing: false,
            picker: None,
            reveal: false,
            account: AccountView::default(),
        }
    }

    /// Show the category with this name, focus on its options (test screens).
    pub fn show_category(&mut self, name: &str) {
        if let Some(i) = CATEGORIES.iter().position(|c| c.name == name) {
            self.category = i;
            self.row = 0;
            self.focus = Focus::Options;
        }
    }

    /// Reset to the sidebar when the screen is (re)opened.
    pub fn on_open(&mut self) {
        self.focus = Focus::Sidebar;
        self.editing = false;
        self.picker = None;
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        fonts: &FontLibrary,
        nav: &[Nav],
    ) -> Outcome {
        let mut out = Outcome::default();
        let pal = settings.palette.clone();

        if self.picker.is_some() {
            // The picker reads raw keys itself (a text field has focus).
        } else {
            for &n in nav {
                self.handle_nav(n, settings, fonts, &mut out);
            }
        }

        let narrow = ui.available_width() < 640.0;
        let sidebar_w = if narrow { 60.0 } else { 230.0 };
        let height = ui.available_height().max(320.0);

        // One card, like Discord's settings: categories on a darker strip at
        // the left, a separator, then the options.
        let (card, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let radius = size::CARD_RADIUS as f32;
        let painter = ui.painter().clone();
        widgets::paint_glass(ui, card, radius, &pal);
        let pad = if narrow { 8.0 } else { 14.0 };
        let strip = Rect::from_min_max(card.min, Pos2::new(card.left() + sidebar_w + 2.0 * pad, card.bottom()));
        // Only the card's own (left) corners are rounded on the strip.
        painter.with_clip_rect(strip).rect_filled(card, radius, pal.background.alpha(0.35));
        painter.line_segment(
            [Pos2::new(strip.right(), card.top()), Pos2::new(strip.right(), card.bottom())],
            Stroke::new(1.0, pal.text.alpha(0.08)),
        );
        painter.rect_stroke(card, radius, Stroke::new(1.0, pal.text.alpha(0.06)), StrokeKind::Inside);

        self.sidebar(ui, strip.shrink(pad), &pal, narrow, &mut out);

        let content = Rect::from_min_max(Pos2::new(strip.right(), card.top()), card.max)
            .shrink2(Vec2::new(if narrow { 14.0 } else { 28.0 }, 20.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.set_min_size(content.size());
            if self.picker.is_some() {
                self.font_picker(ui, settings, fonts, &pal, &mut out);
            } else {
                self.options(ui, settings, fonts, &pal, &mut out);
            }
        });
        out
    }

    fn handle_nav(&mut self, n: Nav, s: &mut Settings, fonts: &FontLibrary, out: &mut Outcome) {
        let cat_count = CATEGORIES.len();
        match self.focus {
            Focus::Sidebar => match n {
                Nav::Up | Nav::PrevSection => {
                    self.category = (self.category + cat_count - 1) % cat_count;
                    self.row = 0;
                    out.sounds.push(UiSound::Move);
                }
                Nav::Down | Nav::NextSection => {
                    self.category = (self.category + 1) % cat_count;
                    self.row = 0;
                    out.sounds.push(UiSound::Move);
                }
                Nav::Right | Nav::Activate => {
                    self.focus = Focus::Options;
                    self.reveal = true;
                    out.sounds.push(UiSound::Select);
                }
                Nav::Back | Nav::Left => out.back = true,
                _ => {}
            },
            Focus::Options => {
                let rows = CATEGORIES[self.category].rows();
                let row = rows[self.row.min(rows.len() - 1)];

                // While editing a value, h/l change it; Enter or Esc finishes.
                if self.editing {
                    match n {
                        Nav::Left | Nav::Right | Nav::BigLeft | Nav::BigRight => {
                            let dir = if matches!(n, Nav::Left | Nav::BigLeft) { -1 } else { 1 };
                            let big = matches!(n, Nav::BigLeft | Nav::BigRight);
                            adjust(row, dir, big, s, fonts, out);
                            return;
                        }
                        Nav::Activate | Nav::Back => {
                            self.editing = false;
                            out.sounds.push(UiSound::Back);
                            return;
                        }
                        // Moving away also finishes editing.
                        _ => self.editing = false,
                    }
                }

                match n {
                    Nav::Up => {
                        if self.row > 0 {
                            self.row -= 1;
                            self.reveal = true;
                            out.sounds.push(UiSound::Move);
                        }
                    }
                    Nav::Down => {
                        if self.row + 1 < rows.len() {
                            self.row += 1;
                            self.reveal = true;
                            out.sounds.push(UiSound::Move);
                        }
                    }
                    Nav::PrevSection | Nav::NextSection => {
                        // Jump between sections within the category.
                        let starts = section_starts(&CATEGORIES[self.category]);
                        let target = if n == Nav::NextSection {
                            starts.iter().copied().find(|&i| i > self.row)
                        } else {
                            starts.iter().rev().copied().find(|&i| i < self.row)
                        };
                        if let Some(t) = target {
                            self.row = t;
                            self.reveal = true;
                            out.sounds.push(UiSound::Move);
                        }
                    }
                    Nav::Activate => match kind(row) {
                        Kind::Toggle => adjust(row, 1, false, s, fonts, out),
                        Kind::Font => self.open_picker(row, s, fonts, out),
                        Kind::Account(act) => out.account = Some(act),
                        Kind::Slider { .. } | Kind::Choice => {
                            self.editing = true;
                            out.sounds.push(UiSound::Select);
                        }
                    },
                    Nav::Left | Nav::BigLeft | Nav::Back => {
                        self.focus = Focus::Sidebar;
                        out.sounds.push(UiSound::Back);
                    }
                    _ => {}
                }
            }
        }
    }

    // ---- drawing -----------------------------------------------------------

    fn sidebar(&mut self, ui: &mut egui::Ui, rect: Rect, pal: &Palette, narrow: bool, out: &mut Outcome) {
        let painter = ui.painter().clone();
        let mut y = rect.top() + 4.0;
        let mut last_group = "";
        let sidebar_focused = self.focus == Focus::Sidebar && self.picker.is_none();
        for (i, cat) in CATEGORIES.iter().enumerate() {
            if cat.group != last_group && !narrow {
                if !last_group.is_empty() {
                    y += 10.0;
                    painter.line_segment(
                        [Pos2::new(rect.left() + 8.0, y), Pos2::new(rect.right() - 8.0, y)],
                        Stroke::new(1.0, pal.text_dim.alpha(0.2)),
                    );
                    y += 12.0;
                }
                painter.text(
                    Pos2::new(rect.left() + 12.0, y + 8.0),
                    Align2::LEFT_CENTER,
                    cat.group,
                    FontId::proportional(size::CAPTION),
                    pal.text_dim.color(),
                );
                y += 24.0;
                last_group = cat.group;
            }
            let item = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), size::ROW_SMALL));
            let resp = ui.interact(item, egui::Id::unique(("cat", i)), Sense::click());
            if widgets::hover_started(ui.ctx(), &resp) {
                out.sounds.push(UiSound::Hover);
            }
            let selected = i == self.category;
            // Outlined while the sidebar has focus; just filled while you're in its options.
            let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("cat_sel", i)), selected && sidebar_focused, 0.12);
            let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("cat_hover", i)), resp.hovered(), 0.1);
            if selected && !sidebar_focused {
                painter.rect_filled(item, 10.0, pal.text.alpha(0.08));
            }
            widgets::highlight(&painter, item, 10.0, hover, t, pal);
            let color = if selected { pal.text.color() } else { pal.text_dim.color() };
            if narrow {
                paint_icon(&painter, item, cat.glyph, size::ICON + 2.0, color);
            } else {
                painter.text(
                    Pos2::new(item.left() + 24.0, item.center().y),
                    Align2::CENTER_CENTER,
                    cat.glyph,
                    FontId::proportional(size::ICON),
                    if selected { pal.accent.color() } else { color },
                );
                painter.text(
                    Pos2::new(item.left() + 44.0, item.center().y),
                    Align2::LEFT_CENTER,
                    cat.name,
                    FontId::proportional(size::BODY + 1.0),
                    color,
                );
            }
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() && !selected {
                self.category = i;
                self.row = 0;
                self.focus = Focus::Sidebar;
                self.picker = None;
                out.sounds.push(UiSound::Move);
            }
            y += size::ROW_SMALL + 4.0;
        }

    }

    fn options(&mut self, ui: &mut egui::Ui, s: &mut Settings, fonts: &FontLibrary, pal: &Palette, out: &mut Outcome) {
        let cat = &CATEGORIES[self.category];
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(cat.glyph).size(size::TITLE).color(pal.accent.color()));
            ui.label(egui::RichText::new(cat.name).size(size::TITLE).strong());
        });
        let hint = match (self.focus, self.editing) {
            (Focus::Sidebar, _) => "l / enter  open these options",
            (Focus::Options, false) => "j k  move     enter  change     h / esc  back to categories",
            (Focus::Options, true) => "h l  adjust     shift  bigger steps     enter / esc  done",
        };
        ui.label(egui::RichText::new(hint).size(size::CAPTION).color(pal.text_dim.color()));
        if cat.name == PRIVACY {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(SERVER_NOTE).size(size::SMALL).color(pal.text_dim.color()));
        }
        ui.add_space(8.0);

        let reveal = std::mem::take(&mut self.reveal);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut index = 0;
                for (si, (title, rows)) in cat.sections.iter().enumerate() {
                    if si > 0 {
                        ui.add_space(10.0);
                        let r = ui.available_rect_before_wrap();
                        ui.painter().line_segment(
                            [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
                            Stroke::new(1.0, pal.text_dim.alpha(0.18)),
                        );
                        ui.add_space(14.0);
                    }
                    ui.label(egui::RichText::new(*title).size(size::HEADING).strong());
                    ui.add_space(6.0);
                    for &row in *rows {
                        let selected = self.focus == Focus::Options && index == self.row;
                        let resp = self.option_row(ui, row, selected, s, fonts, pal, out);
                        if selected && reveal {
                            resp.scroll_to_me(Some(egui::Align::Center));
                        }
                        if resp.clicked() {
                            if !(self.focus == Focus::Options && self.row == index) {
                                out.sounds.push(UiSound::Move);
                            }
                            self.focus = Focus::Options;
                            self.row = index;
                            // Clicking a slider, choice or color row starts editing it, like Enter.
                            self.editing = matches!(kind(row), Kind::Slider { .. } | Kind::Choice);
                        }
                        index += 1;
                    }
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn option_row(
        &mut self,
        ui: &mut egui::Ui,
        row: Row,
        selected: bool,
        s: &mut Settings,
        fonts: &FontLibrary,
        pal: &Palette,
        out: &mut Outcome,
    ) -> egui::Response {
        let inf = if row == Row::DeleteAccount && self.account.deleted {
            RowInfo { glyph: icon::USER_PLUS, label: "Start a new account", help: "You deleted yours, so your races aren't sent. This starts an empty one." }
        } else {
            info(row)
        };
        let width = ui.available_width();
        // Narrow: a slider, choice or font goes under its label, not beside it.
        let stacked = width < 520.0 && !matches!(kind(row), Kind::Toggle | Kind::Account(_));
        let height = if stacked { size::ROW + 36.0 } else { size::ROW };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        if widgets::hover_started(ui.ctx(), &resp) {
            out.sounds.push(UiSound::Hover);
        }
        let editing = selected && self.editing;
        let painter = ui.painter().clone();
        let t = ui.ctx().animate_bool_with_time(egui::Id::unique(("row_sel", inf.label, row_key(row))), selected, 0.12);
        let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("row_hover", inf.label, row_key(row))), resp.hovered(), 0.1);
        widgets::highlight(&painter, rect, 10.0, hover, t, pal);

        // Value area on the right; narrower windows give it a bigger share.
        let value_w = match kind(row) {
            // A switch or an arrow: the rest is for the text.
            Kind::Toggle => 52.0,
            Kind::Account(act) => {
                let a = &self.account;
                let words = (a.closed && !(a.deleted && act == AccountAct::Delete)) || a.busy == Some(act) || (act == AccountAct::ToggleShow && a.show.is_none());
                if words { 180.0 } else { 52.0 }
            }
            _ if stacked => (width - 56.0).min(300.0),
            _ => (width * 0.42).min(300.0),
        };
        let head = Rect::from_min_size(rect.min, Vec2::new(width, size::ROW));
        let value = if stacked {
            Rect::from_min_max(Pos2::new(rect.left() + 46.0, rect.top() + 44.0), Pos2::new(rect.left() + 46.0 + value_w, rect.bottom()))
        } else {
            Rect::from_min_max(Pos2::new(rect.right() - value_w - 10.0, rect.top()), Pos2::new(rect.right() - 10.0, rect.bottom()))
        };

        if editing {
            // The value being changed gets its own ring.
            let ring = value.expand2(Vec2::new(6.0, -8.0));
            painter.rect_stroke(ring, 8.0, Stroke::new(1.5, pal.accent.color()), StrokeKind::Outside);
        }
        painter.text(
            Pos2::new(rect.left() + 24.0, head.center().y),
            Align2::CENTER_CENTER,
            inf.glyph,
            FontId::proportional(size::ICON),
            if selected { pal.accent.color() } else { pal.text_dim.color() },
        );
        let label_x = rect.left() + 46.0;
        let text_w = if stacked { rect.right() - 10.0 } else { value.left() - 12.0 } - label_x;
        let label_y = if inf.help.is_empty() { head.center().y } else { rect.top() + 19.0 };
        // A label that's a little too long gets smaller before it's cut.
        let fits = painter.layout_no_wrap(inf.label.to_string(), FontId::proportional(size::LABEL), pal.text.color()).size().x <= text_w;
        let label_size = if fits { size::LABEL } else { size::BODY };
        let galley = widgets::elided(&painter, inf.label, FontId::proportional(label_size), pal.text.color(), text_w);
        painter.galley(Pos2::new(label_x, label_y - galley.size().y / 2.0), galley, pal.text.color());
        if !inf.help.is_empty() {
            // One line, cut with "…" when it doesn't fit; the hover shows all of it.
            let galley = widgets::elided(&painter, inf.help, FontId::proportional(size::SMALL), pal.text_dim.color(), text_w);
            painter.galley(Pos2::new(label_x, rect.top() + 30.0), galley, pal.text_dim.color());
        }

        match kind(row) {
            Kind::Toggle => {
                let on = *toggle_mut(s, row).unwrap();
                let tt = ui.ctx().animate_bool_with_time(egui::Id::unique(("toggle", inf.label, row_key(row))), on, 0.12);
                let pill = Rect::from_min_size(Pos2::new(value.right() - 44.0, value.top()), Vec2::new(44.0, value.height()));
                widgets::paint_toggle(&painter, pill, tt, pal);
                if resp.clicked() {
                    adjust(row, 1, false, s, fonts, out);
                }
            }
            Kind::Slider { min, max, percent, .. } => {
                let v = slider_mut(s, row).unwrap();
                let text = if percent { format!("{:.0}%", *v * 100.0) } else if max > 10.0 { format!("{v:.0}") } else { format!("{v:.1}×") };
                painter.text(Pos2::new(value.left(), value.center().y), Align2::LEFT_CENTER, text, FontId::proportional(size::BODY), pal.text.color());
                let track = Rect::from_min_max(Pos2::new(value.left() + 52.0, value.center().y - 8.0), Pos2::new(value.right() - 8.0, value.center().y + 8.0));
                let drag = ui.interact(track.expand(6.0), egui::Id::unique(("slider", inf.label, row_key(row))), Sense::click_and_drag());
                if let Some(p) = drag.interact_pointer_pos()
                    && (drag.dragged() || drag.clicked()) {
                        let f = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
                        *v = min + f * (max - min);
                        if max > 10.0 {
                            *v = v.round();
                        }
                    }
                let v = *slider_mut(s, row).unwrap();
                widgets::paint_slider(&painter, track, (v - min) / (max - min), pal);
            }
            Kind::Choice => {
                let (label, swatch) = match row {
                    Row::Palette => (s.palette.name.clone(), Some(s.palette.lines)),
                    Row::MistakeStyle => (s.sound.style.label().to_string(), None),
                    Row::CaretStyle => (s.race.caret_style.label().to_string(), None),
                    Row::DailyGoal => (crate::daily::races_label(s.daily_goal as usize), None),
                    _ => unreachable!(),
                };
                let left = Rect::from_center_size(Pos2::new(value.left() + 12.0, value.center().y), Vec2::splat(24.0));
                let right = Rect::from_center_size(Pos2::new(value.right() - 12.0, value.center().y), Vec2::splat(24.0));
                paint_icon(&painter, left, icon::CARET_LEFT, 16.0, pal.text_dim.color());
                paint_icon(&painter, right, icon::CARET_RIGHT, 16.0, pal.text_dim.color());
                let mut cx = value.center().x;
                if let Some(lines) = swatch {
                    let sw = Rect::from_center_size(Pos2::new(value.left() + 52.0, value.center().y), Vec2::new(28.0, 10.0));
                    gradient_bar(&painter, sw, lines);
                    cx += 18.0;
                }
                painter.text(Pos2::new(cx, value.center().y), Align2::CENTER_CENTER, label, FontId::proportional(size::BODY), pal.text.color());
                let l = ui.interact(left.expand(4.0), egui::Id::unique(("cl", row_key(row))), Sense::click());
                let r = ui.interact(right.expand(4.0), egui::Id::unique(("cr", row_key(row))), Sense::click());
                if l.clicked() {
                    adjust(row, -1, false, s, fonts, out);
                } else if r.clicked() || (resp.clicked() && !l.hovered()) {
                    adjust(row, 1, false, s, fonts, out);
                }
            }
            Kind::Font => {
                let name = font_mut(s, row).unwrap().clone().unwrap_or_else(|| "Built-in".into());
                let r = Rect::from_min_max(Pos2::new(value.left(), value.center().y - 15.0), Pos2::new(value.right(), value.center().y + 15.0));
                painter.rect(r, 8.0, pal.background.alpha(0.5), Stroke::new(1.0, pal.text_dim.alpha(0.3)), StrokeKind::Inside);
                painter.text(Pos2::new(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, icon::MAGNIFYING_GLASS, FontId::proportional(size::BODY), pal.text_dim.color());
                let galley = painter.layout_no_wrap(name, FontId::proportional(size::BODY), pal.text.color());
                let clip = Rect::from_min_max(Pos2::new(r.left() + 30.0, r.top()), Pos2::new(r.right() - 8.0, r.bottom()));
                painter.with_clip_rect(clip).galley(Pos2::new(clip.left(), r.center().y - galley.size().y / 2.0), galley, pal.text.color());
                if resp.clicked() {
                    self.open_picker(row, s, fonts, out);
                }
            }
            Kind::Account(act) => {
                let a = &self.account;
                let say = |text: &str| {
                    painter.text(Pos2::new(value.right(), value.center().y), Align2::RIGHT_CENTER, text, FontId::proportional(size::SMALL), pal.text_dim.color());
                };
                if a.closed && !(a.deleted && act == AccountAct::Delete) {
                    say(&format!("{}  unavailable", icon::LOCK_SIMPLE));
                } else if a.busy == Some(act) && act != AccountAct::ToggleShow {
                    say("working…");
                } else if act != AccountAct::ToggleShow {
                    paint_icon(&painter, Rect::from_center_size(Pos2::new(value.right() - 10.0, value.center().y), Vec2::splat(20.0)), icon::CARET_RIGHT, 16.0, pal.text_dim.color());
                } else if let Some(on) = a.show {
                    let tt = ui.ctx().animate_bool_with_time(egui::Id::unique("toggle_show"), on, 0.12);
                    let pill = Rect::from_min_size(Pos2::new(value.right() - 44.0, value.top()), Vec2::new(44.0, value.height()));
                    widgets::paint_toggle(&painter, pill, tt, pal);
                } else {
                    say(if a.trouble { "can't reach the server" } else { "checking…" });
                }
                if resp.clicked() {
                    out.account = Some(act);
                }
            }
        }
        let resp = if inf.help.is_empty() { resp } else { resp.on_hover_text(inf.help) };
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

fn section_starts(cat: &Category) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut i = 0;
    for (_, rows) in cat.sections {
        starts.push(i);
        i += rows.len();
    }
    starts
}

/// Distinguishes rows that share a label (e.g. the two "Font" rows).
fn row_key(row: Row) -> String {
    format!("{row:?}")
}

fn adjust(row: Row, dir: i32, big: bool, s: &mut Settings, fonts: &FontLibrary, out: &mut Outcome) {
    match kind(row) {
        Kind::Toggle => {
            let v = toggle_mut(s, row).unwrap();
            *v = !*v;
            out.sounds.push(UiSound::Adjust);
        }
        Kind::Slider { min, max, step, .. } => {
            let v = slider_mut(s, row).unwrap();
            let new = (*v + step * dir as f32 * if big { 5.0 } else { 1.0 }).clamp(min, max);
            // Round to the step to avoid float drift.
            let new = ((new - min) / step).round() * step + min;
            if (new - *v).abs() > f32::EPSILON {
                *v = new.clamp(min, max);
                out.sounds.push(UiSound::Adjust);
            }
        }
        Kind::Choice => match row {
            Row::Palette => {
                let presets = Palette::presets();
                let i = presets.iter().position(|p| p.name == s.palette.name).unwrap_or(0) as i32;
                let n = presets.len() as i32;
                s.palette = presets[((i + dir).rem_euclid(n)) as usize].clone();
                out.sounds.push(UiSound::Adjust);
            }
            Row::CaretStyle => {
                let all = CaretStyle::ALL;
                let i = all.iter().position(|c| *c == s.race.caret_style).unwrap_or(0) as i32;
                s.race.caret_style = all[((i + dir).rem_euclid(all.len() as i32)) as usize];
                out.sounds.push(UiSound::Adjust);
            }
            Row::MistakeStyle => {
                let all = ErrorSound::ALL;
                let i = all.iter().position(|e| *e == s.sound.style).unwrap_or(0) as i32;
                s.sound.style = all[((i + dir).rem_euclid(all.len() as i32)) as usize];
                out.preview_error = true;
            }
            Row::DailyGoal => {
                // A count, not a cycle: stops at the ends.
                let new = (s.daily_goal as i32 + dir).clamp(crate::daily::GOAL_MIN as i32, crate::daily::GOAL_MAX as i32) as u8;
                if new != s.daily_goal {
                    s.daily_goal = new;
                    out.sounds.push(UiSound::Adjust);
                }
            }
            _ => {}
        },
        Kind::Font => {
            // Browse installed fonts directly with h/l.
            let families = &fonts.families;
            let Some(target) = font_mut(s, row) else { return };
            let i = target
                .as_ref()
                .and_then(|c| families.iter().position(|f| f == c))
                .map_or(0, |i| i as i32 + 1);
            let n = families.len() as i32 + 1;
            let step = if big { 10 } else { 1 };
            let j = (i + dir * step).rem_euclid(n);
            *target = if j == 0 { None } else { Some(families[(j - 1) as usize].clone()) };
            out.sounds.push(UiSound::Adjust);
        }
        Kind::Account(_) => {}
    }
}

fn gradient_bar(painter: &egui::Painter, rect: Rect, lines: [Rgb; 3]) {
    let mut mesh = egui::Mesh::default();
    let xs = [rect.left(), rect.center().x, rect.right()];
    for (x, c) in xs.iter().zip(lines) {
        mesh.colored_vertex(Pos2::new(*x, rect.top()), c.color());
        mesh.colored_vertex(Pos2::new(*x, rect.bottom()), c.color());
    }
    for k in [0u32, 2] {
        mesh.add_triangle(k, k + 1, k + 3);
        mesh.add_triangle(k, k + 3, k + 2);
    }
    painter.add(mesh);
}

impl Default for SettingsScreen {
    fn default() -> Self {
        Self::new()
    }
}
