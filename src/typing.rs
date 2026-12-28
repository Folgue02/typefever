//! Small rules for the typing area, kept apart from drawing.

/// Works out from the letters themselves whether Caps Lock is on, since
/// neither egui nor winit reports it: a capital typed without Shift, or a
/// small letter typed with it.
#[derive(Debug, Default, Clone, Copy)]
pub struct CapsWatch {
    /// Letters in a row that only make sense with Caps Lock on.
    hits: u8,
}

impl CapsWatch {
    /// One odd letter can be a Shift let go a moment early; two can't.
    const SURE: u8 = 2;

    pub fn letter(&mut self, c: char, shift: bool) {
        match (c.is_ascii_uppercase(), c.is_ascii_lowercase()) {
            (true, _) if !shift => self.hits = self.hits.saturating_add(1),
            (_, true) if shift => self.hits = self.hits.saturating_add(1),
            (_, true) => self.hits = 0,
            // Shift + capital is normal typing, but macOS also types capitals
            // with both on, so it settles nothing. Nor do other characters.
            _ => {}
        }
    }

    pub fn is_on(&self) -> bool {
        self.hits >= Self::SURE
    }
}

/// First line to show of a text too long for the card, `shown` lines at a time.
///
/// The text stands still while you type a line and the next; then it moves on
/// at once, never sliding. There's always a line to read ahead, except at the
/// end of the text.
pub fn first_line(caret_line: usize, total: usize, shown: usize) -> usize {
    let step = shown.saturating_sub(1).max(1);
    (caret_line / step * step).min(total.saturating_sub(shown))
}
