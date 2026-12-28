//! Headless screenshots of the test screens: the real app, drawn offscreen
//! with wgpu, no window. Ignored by default (it needs a GPU or a software
//! Vulkan driver); run it with
//!
//!     TYPEFEVER_SHOTS=casual,stats cargo test --test screens -- --ignored
//!
//! PNGs go to `target/screens/<screen>.png`. Options (env):
//! - `TYPEFEVER_SHOTS`: comma-separated screens (default: all of them)
//! - `TYPEFEVER_SHOT_SIZE`: window size in pixels (default `1900x1150`)
//!
//! The game's own UI scale (from your settings) applies, like in the window.

use egui_kittest::Harness;
use typefever::app::TypeFever;

const ALL: &[&str] = &[
    "home", "home-friends", "play", "multiplayer", "race", "race-long", "results", "stats", "compare", "stats-race", "stats-new", "settings",
    "squad", "squad-home", "squad-play", "custom", "custom-settings", "custom-results", "custom-details",
    "casual", "casual-solo", "casual-leave", "casual-home", "casual-results",
    "home-streak", "home-done", "home-keep", "home-new", "results-goal", "settings-goals",
    "ghost", "race-blocked", "race-caps", "race-sprint", "results-best", "results-ghost",
    "daily", "daily-offline", "daily-empty", "results-daily",
    "settings-privacy", "settings-delete", "settings-deleted",
    "online", "online-full", "casual-warmup",
    "connecting", "no-connection", "offline", "quit",
];

/// Frames to run before the picture, at 60 per second: enough for the
/// screen's entrance animation to settle, short enough that timers
/// (votes, breaks) don't move the screen on.
const FRAMES: usize = 60;

#[test]
#[ignore]
fn screens() {
    let wanted: Vec<String> = match std::env::var("TYPEFEVER_SHOTS") {
        Ok(list) => list.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        Err(_) => ALL.iter().map(|s| s.to_string()).collect(),
    };
    let (w, h) = std::env::var("TYPEFEVER_SHOT_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
        .unwrap_or((1900.0f32, 1150.0f32));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/screens");
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: this test is the only thread reading or writing these.
    unsafe {
        std::env::set_var("TYPEFEVER_MUTE", "1");
    }
    for screen in wanted {
        // SAFETY: as above; the app reads this once, while it's being built.
        unsafe {
            std::env::set_var("TYPEFEVER_DEV_SCREEN", &screen);
        }
        let mut harness = Harness::builder()
            .with_size(eframe::egui::Vec2::new(w, h))
            .with_pixels_per_point(1.0)
            .with_step_dt(1.0 / 60.0)
            .build_eframe(|cc| TypeFever::new(cc));
        for _ in 0..FRAMES {
            harness.step();
        }
        let image = harness.render().expect("render the screen offscreen");
        let path = dir.join(format!("{screen}.png"));
        image.save(&path).unwrap();
        eprintln!("saved {}", path.display());
    }
}
