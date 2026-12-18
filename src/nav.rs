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

/// Collects navigation actions from this frame's input. Returns nothing while a
/// text field has keyboard focus, so typing in a search box doesn't navigate.
pub fn collect(ctx: &egui::Context) -> Vec<Nav> {
    if ctx.egui_wants_keyboard_input() {
        return Vec::new();
    }
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match *e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } => map(key, repeat, modifiers),
                _ => None,
            })
            .collect()
    })
}

fn map(key: Key, repeat: bool, m: Modifiers) -> Option<Nav> {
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
        // Activations and shortcuts shouldn't auto-repeat when a key is held.
        _ if repeat => return None,
        Key::Enter | Key::Space => Nav::Activate,
        Key::Escape | Key::Backspace => Nav::Back,
        other => Nav::Shortcut(other, m),
    };
    Some(nav)
}
