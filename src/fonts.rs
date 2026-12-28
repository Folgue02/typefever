//! Fonts: lists the fonts installed on the user's system and loads the chosen
//! ones into egui. Nothing is bundled, so there is nothing to license.
//!
//! Two font families are set up:
//! - `Proportional` (the UI) gets the chosen UI font first, built-in fallbacks after.
//! - `Name("passage")` is used for the race text.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

use crate::settings::FontSettings;

pub fn passage_family() -> FontFamily {
    FontFamily::Name("passage".into())
}

pub struct FontLibrary {
    db: fontdb::Database,
    /// Sorted, de-duplicated family names that have a regular upright face.
    pub families: Vec<String>,
}

impl FontLibrary {
    pub fn load() -> Self {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut families: Vec<String> = db
            .faces()
            .filter(|f| f.style == fontdb::Style::Normal)
            .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
            .filter(|name| !name.starts_with('.'))
            .collect();
        families.sort_by_key(|s| s.to_lowercase());
        families.dedup();
        Self { db, families }
    }

    fn face_bytes(&self, family: &str) -> Option<FontData> {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb::Weight::NORMAL,
            style: fontdb::Style::Normal,
            ..Default::default()
        };
        let id = self.db.query(&query)?;
        self.db
            .with_face_data(id, |data, index| FontData::from_blob(Arc::new(data.to_vec()), index))
    }
}

const LIGHT_ICONS: &str = "phosphor-light";
const BOLD_ICONS: &str = "phosphor-bold-only";

/// The usual bold icons and nothing else, for a glyph drawn on its own.
/// Inside text the player's font comes first, and some fonts have their own
/// symbols at the same codes (Adwaita Mono has a "_" where Backspace is).
pub fn icon_bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name(BOLD_ICONS.into()))
}

/// The thin icon font at `size`, for large icons where bold looks heavy.
pub fn icon_light(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name(LIGHT_ICONS.into()))
}

/// Build font definitions for the given settings and hand them to egui.
pub fn apply(ctx: &egui::Context, library: Option<&FontLibrary>, settings: &FontSettings) {
    let mut defs = FontDefinitions::default();
    // Phosphor icons (MIT) as a fallback, so icon glyphs work inside any text.
    egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Bold);
    // A thin weight for big decorative icons, picked by family (`fonts::icon_light`).
    egui_phosphor::add_font_bytes_as_family(&mut defs, LIGHT_ICONS, egui_phosphor::Variant::Light.font_bytes());
    egui_phosphor::add_font_bytes_as_family(&mut defs, BOLD_ICONS, egui_phosphor::Variant::Bold.font_bytes());
    let builtin = defs.families[&FontFamily::Proportional].clone();

    let mut load = |key: &str, family: &Option<String>| -> bool {
        let Some(data) = family.as_deref().and_then(|f| library?.face_bytes(f)) else {
            return false;
        };
        defs.font_data.insert(key.to_string(), Arc::new(data));
        true
    };
    let has_ui = load("user-ui", &settings.ui);
    let has_passage = load("user-passage", &settings.passage);

    if has_ui {
        defs.families
            .get_mut(&FontFamily::Proportional)
            .expect("egui always defines Proportional")
            .insert(0, "user-ui".into());
    }
    let mut passage = builtin;
    if has_passage {
        passage.insert(0, "user-passage".into());
    }
    defs.families.insert(passage_family(), passage);

    ctx.set_fonts(defs);
}
