//! Keyboard navigation for menus: arrows and vim keys (hjkl) map to the same
//! actions, so every screen except the race itself can be used without a mouse.

use eframe::egui::{self, Key, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    /// Shift+h / Shift+←: bigger step left.
    BigLeft,
    /// Shift+l / Shift+→: bigger step right.
    BigRight,
    /// Shift+j / Shift+↓ / PageDown: jump to the next section.
    NextSection,
    /// Shift+k / Shift+↑ / PageUp: jump to the previous section.
    PrevSection,
    /// Enter or Space.
    Activate,
    /// Esc or Backspace.
    Back,
    /// Any other key press, for screen-specific shortcuts.
    Shortcut(Key, Modifiers),
}

/// Held movement keys start repeating after this long...
pub const REPEAT_DELAY: f64 = 0.25;
/// ...then step this often. The game times this itself instead of using the
/// system's key repeat (often 500+ ms before it starts), so menus feel the
/// same on every computer.
pub const REPEAT_EVERY: f64 = 1.0 / 25.0;

/// The movement key being held, and when it next repeats.
#[derive(Clone, Copy)]
struct Held {
    key: Key,
    next: f64,
}

fn held_id() -> egui::Id {
    egui::Id::unique("nav_held")
}

/// Collects navigation actions from this frame's input. Returns nothing while a
/// text field has keyboard focus, so typing in a search box doesn't navigate.
pub fn collect(ctx: &egui::Context) -> Vec<Nav> {
    if ctx.egui_wants_keyboard_input() {
        ctx.data_mut(|d| d.remove::<Held>(held_id()));
        return Vec::new();
    }
    let mut held = ctx.data(|d| d.get_temp::<Held>(held_id()));
    let mut out = Vec::new();
    ctx.input(|i| {
        let now = i.time;
        for e in &i.events {
            let egui::Event::Key { key, pressed, repeat, modifiers, .. } = *e else {
                continue;
            };
            if !pressed {
                if held.is_some_and(|h| h.key == key) {
                    held = None;
                }
                continue;
            }
            // The system's repeats are ignored: ours come below.
            if repeat {
                continue;
            }
            if let Some(nav) = map(key, modifiers) {
                held = moves(nav).then_some(Held { key, next: now + REPEAT_DELAY });
                out.push(nav);
            }
        }
        if let Some(h) = held.as_mut() {
            if !i.key_down(h.key) {
                held = None;
            } else if now >= h.next {
                // Current modifiers: letting go of shift mid-hold slows down.
                if let Some(nav) = map(h.key, i.modifiers).filter(|n| moves(*n)) {
                    out.push(nav);
                }
                h.next = now + REPEAT_EVERY;
            }
        }
    });
    ctx.data_mut(|d| match held {
        Some(h) => {
            d.insert_temp(held_id(), h);
        }
        None => {
            d.remove::<Held>(held_id());
        }
    });
    if held.is_some() {
        // Keep frames coming while the key is down, so the repeat runs on time.
        ctx.request_repaint();
    }
    out
}

/// The key a hint's label stands for ("esc", "ctrl ⌫", "g"), as a press; none
/// for hints that name several keys.
pub fn hint_key(label: &str) -> Option<egui::Event> {
    let (key, modifiers) = match label {
        "esc" => (Key::Escape, Modifiers::NONE),
        "enter" => (Key::Enter, Modifiers::NONE),
        "space" => (Key::Space, Modifiers::NONE),
        "tab" => (Key::Tab, Modifiers::NONE),
        "ctrl ⌫" => (Key::Backspace, Modifiers::CTRL),
        l if l.len() == 1 => (Key::from_name(&l.to_uppercase())?, Modifiers::NONE),
        _ => return None,
    };
    Some(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers })
}

fn clicked_id() -> egui::Id {
    egui::Id::unique("nav_clicked_hint")
}

/// A clicked hint presses its key, on the next frame.
pub fn press(ctx: &egui::Context, key: egui::Event) {
    ctx.data_mut(|d| d.insert_temp(clicked_id(), key));
    ctx.request_repaint();
}

/// Adds the key of a hint clicked last frame to this frame's input.
pub fn take_press(ctx: &egui::Context) {
    let clicked = ctx.data_mut(|d| {
        let key = d.get_temp::<egui::Event>(clicked_id());
        d.remove::<egui::Event>(clicked_id());
        key
    });
    if let Some(key) = clicked {
        ctx.input_mut(|i| i.events.push(key));
    }
}

/// Movement repeats while held; activations and shortcuts never do.
fn moves(nav: Nav) -> bool {
    matches!(nav, Nav::Up | Nav::Down | Nav::Left | Nav::Right | Nav::BigLeft | Nav::BigRight | Nav::NextSection | Nav::PrevSection)
}

fn map(key: Key, m: Modifiers) -> Option<Nav> {
    let plain = !m.ctrl && !m.alt && !m.command;
    let nav = match key {
        Key::ArrowUp | Key::K if plain && m.shift => Nav::PrevSection,
        Key::ArrowDown | Key::J if plain && m.shift => Nav::NextSection,
        Key::ArrowLeft | Key::H if plain && m.shift => Nav::BigLeft,
        Key::ArrowRight | Key::L if plain && m.shift => Nav::BigRight,
        Key::ArrowUp | Key::K if plain => Nav::Up,
        Key::ArrowDown | Key::J if plain => Nav::Down,
        Key::ArrowLeft | Key::H if plain => Nav::Left,
        Key::ArrowRight | Key::L if plain => Nav::Right,
        Key::PageUp => Nav::PrevSection,
        Key::PageDown => Nav::NextSection,
        Key::Enter | Key::Space => Nav::Activate,
        Key::Escape | Key::Backspace => Nav::Back,
        other => Nav::Shortcut(other, m),
    };
    Some(nav)
}
