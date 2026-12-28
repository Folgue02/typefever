use eframe::egui::{self, Event, Key, Modifiers, RawInput};
use typefever::nav::{self, Nav, REPEAT_DELAY, REPEAT_EVERY};

fn key(key: Key, pressed: bool, repeat: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE }
}

/// Runs one frame at time `t` with `events`; returns the navigation it gave.
fn frame(ctx: &egui::Context, t: f64, events: Vec<Event>) -> Vec<Nav> {
    let mut got = Vec::new();
    let mut full = ctx.run_ui(RawInput { time: Some(t), events, ..Default::default() }, |ui| got = nav::collect(ui.ctx()));
    full.textures_delta.clear();
    got
}

#[test]
fn held_movement_repeats_on_the_games_clock() {
    let ctx = egui::Context::default();
    assert_eq!(frame(&ctx, 0.0, vec![key(Key::J, true, false)]), vec![Nav::Down]);
    // Nothing before the delay, and the system's own repeats are ignored.
    assert!(frame(&ctx, REPEAT_DELAY - 0.05, vec![key(Key::J, true, true)]).is_empty());
    assert_eq!(frame(&ctx, REPEAT_DELAY + 0.001, vec![]), vec![Nav::Down]);
    assert!(frame(&ctx, REPEAT_DELAY + REPEAT_EVERY / 2.0, vec![]).is_empty());
    assert_eq!(frame(&ctx, REPEAT_DELAY + REPEAT_EVERY + 0.002, vec![]), vec![Nav::Down]);
    // Let go: no more.
    assert!(frame(&ctx, 1.0, vec![key(Key::J, false, false)]).is_empty());
    assert!(frame(&ctx, 2.0, vec![]).is_empty());
}

#[test]
fn held_enter_does_not_repeat() {
    let ctx = egui::Context::default();
    assert_eq!(frame(&ctx, 0.0, vec![key(Key::Enter, true, false)]), vec![Nav::Activate]);
    assert!(frame(&ctx, 1.0, vec![key(Key::Enter, true, true)]).is_empty());
}

#[test]
fn a_clicked_hint_presses_its_key_once() {
    let ctx = egui::Context::default();
    let clicked = |t: f64| {
        let mut got = Vec::new();
        let mut full = ctx.run_ui(RawInput { time: Some(t), ..Default::default() }, |ui| {
            nav::take_press(ui.ctx());
            got = nav::collect(ui.ctx());
        });
        full.textures_delta.clear();
        got
    };
    nav::press(&ctx, nav::hint_key("esc").unwrap());
    assert_eq!(clicked(0.0), vec![Nav::Back]);
    assert!(clicked(0.1).is_empty());
    nav::press(&ctx, nav::hint_key("g").unwrap());
    assert_eq!(clicked(0.2), vec![Nav::Shortcut(Key::G, Modifiers::NONE)]);
    // Hints of several keys can't be clicked.
    assert!(nav::hint_key("j k").is_none() && nav::hint_key("1-3").is_none());
}
