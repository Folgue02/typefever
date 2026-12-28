//! Quitting: at once from the menu, after a question with the q key.

use eframe::egui::{Event, Key, Modifiers, Vec2, ViewportCommand, ViewportId};
use egui_kittest::Harness;
use typefever::app::TypeFever;

fn open() -> Harness<'static, TypeFever> {
    // SAFETY: the only test in this file, so nothing else reads these.
    unsafe {
        std::env::set_var("TYPEFEVER_MUTE", "1");
        std::env::set_var("TYPEFEVER_DEV_SCREEN", "home");
        // Not your own settings.
        std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("typefever-quit-test"));
    }
    let mut h = Harness::builder().with_size(Vec2::new(1280.0, 900.0)).build_eframe(|cc| TypeFever::new(cc));
    h.run_steps(30);
    h
}

/// Presses a key; true if the game closes.
fn press(h: &mut Harness<TypeFever>, key: Key, modifiers: Modifiers) -> bool {
    let mut closes = false;
    for pressed in [true, false] {
        h.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
        h.step();
        closes |= h.output().viewport_output.get(&ViewportId::ROOT).is_some_and(|v| v.commands.contains(&ViewportCommand::Close));
    }
    closes
}

#[test]
fn q_asks_and_the_menu_doesnt() {
    let mut h = open();
    let none = Modifiers::NONE;
    assert!(!press(&mut h, Key::Q, none), "asks");
    assert!(!press(&mut h, Key::Space, none), "space isn't a yes");
    assert!(!press(&mut h, Key::N, none));
    assert!(!press(&mut h, Key::Y, none), "no longer asking");
    assert!(!press(&mut h, Key::Q, none));
    assert!(press(&mut h, Key::Y, none), "yes");
    assert!(!press(&mut h, Key::Q, Modifiers::COMMAND), "ctrl+q asks too");
    assert!(press(&mut h, Key::Enter, none));

    // The Quit row, with the keyboard: chosen on purpose.
    let mut h = open();
    for _ in 0..4 {
        assert!(!press(&mut h, Key::J, none));
        h.run_steps(5);
    }
    assert!(press(&mut h, Key::Enter, none), "at once");
}
