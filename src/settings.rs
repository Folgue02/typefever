//! User settings (theme, background, sound, fonts), saved as JSON next to the
//! race history.

use std::path::PathBuf;

use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

/// An sRGB color that serializes as `[r, g, b]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Self([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    }
    pub fn color(self) -> Color32 {
        Color32::from_rgb(self.0[0], self.0[1], self.0[2])
    }
    pub fn alpha(self, a: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(self.0[0], self.0[1], self.0[2], (a.clamp(0.0, 1.0) * 255.0) as u8)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    pub name: String,
    pub background: Rgb,
    pub card: Rgb,
    pub text: Rgb,
    pub text_dim: Rgb,
    pub accent: Rgb,
    pub error: Rgb,
    /// Gradient stops for the animated background lines.
    pub lines: [Rgb; 3],
}

/// Quiet text: light enough to read at the smallest sizes.
const TEXT_DIM: u32 = 0x8b91a1;
/// What quiet text was before; now only the text still to type.
const UNTYPED: u32 = 0x6f7585;

impl Rgb {
    /// This color moved toward `to`: 0 is this one, 1 is `to`.
    pub fn mix(self, to: Rgb, t: f32) -> Rgb {
        let mut out = self.0;
        for (o, to) in out.iter_mut().zip(to.0) {
            *o = (f32::from(*o) + (f32::from(to) - f32::from(*o)) * t).round() as u8;
        }
        Rgb(out)
    }
}

impl Palette {
    /// Text you haven't typed yet: big, so it can be fainter, and typed text
    /// stands out from it.
    pub fn untyped(&self) -> Rgb {
        Rgb::hex(UNTYPED)
    }

    /// Saved palettes keep their colors: this brings the old quiet text up to date.
    pub fn refresh(&mut self) {
        if self.text_dim == Rgb::hex(UNTYPED) {
            self.text_dim = Rgb::hex(TEXT_DIM);
        }
    }

    /// The other team's color: far from the accent, also for color-blind eyes.
    pub fn rival(&self) -> Rgb {
        let [r, g, b] = self.accent.0;
        if b > r && b > g { Rgb::hex(0xffa23d) } else { Rgb::hex(0xa878ff) }
    }

    pub fn presets() -> Vec<Palette> {
        let p = |name: &str, bg, card, accent, lines: [u32; 3]| Palette {
            name: name.to_string(),
            background: Rgb::hex(bg),
            card: Rgb::hex(card),
            text: Rgb::hex(0xeceef3),
            text_dim: Rgb::hex(TEXT_DIM),
            accent: Rgb::hex(accent),
            error: Rgb::hex(0xff5c6c),
            lines: lines.map(Rgb::hex),
        };
        vec![
            p("Nebula", 0x07070d, 0x12121c, 0x8f8cff, [0x3b5bff, 0x9b4dff, 0xff4fa3]),
            p("Ember", 0x0b0807, 0x18120f, 0xffb454, [0xff3d2e, 0xff8a2b, 0xffd166]),
            p("Lagoon", 0x050b0e, 0x0e181c, 0x4fe3c1, [0x0077ff, 0x00c2d1, 0x4fffb0]),
            p("Aurora", 0x06090a, 0x101618, 0x7dffb3, [0x00ff9d, 0x00b3ff, 0xb44dff]),
            p("Rosé", 0x0d0709, 0x1a1013, 0xff8fb1, [0xff3f7f, 0xff9a8b, 0xc86bff]),
            p("Graphite", 0x09090a, 0x161618, 0xe6e6e6, [0x5a5a66, 0xa0a0b0, 0xf0f0f5]),
        ]
    }
}

impl Default for Palette {
    fn default() -> Self {
        Palette::presets().remove(0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundSettings {
    pub animated: bool,
    /// Multiplier on the animation speed.
    pub speed: f32,
    /// 0..1, overall brightness of the lines and glow.
    pub intensity: f32,
    /// Dim and slow the background while a race is running.
    pub calm_while_racing: bool,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            animated: true,
            speed: 1.0,
            intensity: 0.8,
            calm_while_racing: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ErrorSound {
    #[serde(alias = "Blip")]
    Thock,
    #[serde(alias = "Tick")]
    Bloop,
    #[serde(alias = "Thud")]
    Knock,
    #[serde(alias = "Glass")]
    Bell,
}

impl ErrorSound {
    pub const ALL: [ErrorSound; 4] = [Self::Thock, Self::Bloop, Self::Knock, Self::Bell];
    pub fn label(self) -> &'static str {
        match self {
            Self::Thock => "Deep thock",
            Self::Bloop => "Low bloop",
            Self::Knock => "Sub knock",
            Self::Bell => "Muted bell",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    /// Menu navigation sounds.
    pub ui_sounds: bool,
    /// 0..1
    pub ui_volume: f32,
    pub error_sound: bool,
    pub style: ErrorSound,
    /// 0..1
    pub volume: f32,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            ui_sounds: true,
            ui_volume: 0.5,
            error_sound: true,
            style: ErrorSound::Thock,
            volume: 0.6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontSettings {
    /// System font family for the passage; `None` uses the built-in font.
    pub passage: Option<String>,
    /// System font family for the rest of the UI.
    pub ui: Option<String>,
    pub passage_size: f32,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            passage: None,
            ui: None,
            passage_size: 24.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaretStyle {
    Line,
    Block,
    Underline,
}

impl CaretStyle {
    pub const ALL: [CaretStyle; 3] = [Self::Line, Self::Block, Self::Underline];
    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Block => "Block",
            Self::Underline => "Underline",
        }
    }
}

/// How the race screen looks: caret and what's shown around the text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RaceLook {
    pub caret_style: CaretStyle,
    /// Caret glides between letters instead of jumping.
    pub smooth_caret: bool,
    /// Caret blinks while waiting for the first key.
    pub caret_blink: bool,
    /// "⎵" under the caret when the next key is a space.
    pub space_marker: bool,
    /// WPM, accuracy and time above the text while racing.
    pub live_stats: bool,
    /// The progress track above the text.
    pub progress_bar: bool,
}

impl Default for RaceLook {
    fn default() -> Self {
        Self {
            caret_style: CaretStyle::Line,
            smooth_caret: true,
            caret_blink: true,
            space_marker: true,
            live_stats: true,
            progress_bar: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Turns off screen transitions and background motion.
    pub reduce_motion: bool,
    /// Scales the whole interface (egui zoom), 0.75..2.0.
    pub ui_scale: f32,
    pub palette: Palette,
    pub background: BackgroundSettings,
    pub sound: SoundSettings,
    pub fonts: FontSettings,
    pub race: RaceLook,
    /// Light travelling around the selected item while you rest on it.
    pub selection_glow: bool,
    /// Races per day for the daily goal (1..=10).
    #[serde(default = "daily_goal")]
    pub daily_goal: u8,
    /// You deleted your account on the server: nothing is sent until you start
    /// a new one, or the next race would.
    pub account_deleted: bool,
}

fn daily_goal() -> u8 {
    crate::daily::GOAL_DEFAULT
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            reduce_motion: false,
            ui_scale: 1.0,
            palette: Palette::default(),
            background: BackgroundSettings::default(),
            sound: SoundSettings::default(),
            fonts: FontSettings::default(),
            race: RaceLook::default(),
            selection_glow: true,
            daily_goal: daily_goal(),
            account_deleted: false,
        }
    }
}

pub const UI_SCALE_MIN: f32 = 0.75;
pub const UI_SCALE_MAX: f32 = 2.0;

fn path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "typefever").map(|d| d.data_dir().join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        Self::load_with_notice().0
    }

    /// The settings, and a line for the player if the file was damaged.
    pub fn load_with_notice() -> (Self, Option<String>) {
        let Some(p) = path() else { return (Self::default(), None) };
        let loaded = crate::store::load(&p);
        let notice = loaded.notice("settings");
        let mut settings: Self = loaded.value();
        settings.palette.refresh();
        (settings, notice)
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = path() else { return Ok(()) };
        crate::store::save(&path, self).inspect_err(|e| eprintln!("typefever: could not save settings: {e}"))
    }
}
