//! Single-line text editing.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Default)]
pub struct TextInput {
    value: String,
    /// Position in characters, not bytes.
    cursor: usize,
}

impl TextInput {
    pub fn new(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            cursor: value.chars().count(),
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    /// Text before and after the cursor.
    pub fn split(&self) -> (&str, &str) {
        self.value.split_at(self.byte_index(self.cursor))
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        let length = self.value.chars().count();
        // AltGr arrives as Ctrl+Alt on Windows and does type characters.
        let shortcut = key.modifiers.contains(KeyModifiers::CONTROL)
            != key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Char('u') if shortcut => self.clear(),
            KeyCode::Char(c) if !shortcut => {
                self.value.insert(self.byte_index(self.cursor), c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.value.remove(self.byte_index(self.cursor));
            }
            KeyCode::Delete if self.cursor < length => {
                self.value.remove(self.byte_index(self.cursor));
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(length),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = length,
            _ => {}
        }
    }

    fn byte_index(&self, position: usize) -> usize {
        self.value
            .char_indices()
            .nth(position)
            .map_or(self.value.len(), |(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(input: &mut TextInput, codes: &[KeyCode]) {
        for code in codes {
            input.handle_key(KeyEvent::from(*code));
        }
    }

    #[test]
    fn edits_multibyte_text_at_the_cursor() {
        let mut input = TextInput::new("ação");
        press(
            &mut input,
            &[KeyCode::Left, KeyCode::Backspace, KeyCode::Char('é')],
        );
        assert_eq!(input.value(), "açéo");
        press(
            &mut input,
            &[KeyCode::Home, KeyCode::Delete, KeyCode::Delete],
        );
        assert_eq!(input.value(), "éo");
        assert_eq!(input.split(), ("", "éo"));
    }

    #[test]
    fn stays_inside_the_text() {
        let mut input = TextInput::new("a");
        press(&mut input, &[KeyCode::Right, KeyCode::Delete, KeyCode::End]);
        press(&mut input, &[KeyCode::Backspace, KeyCode::Backspace]);
        press(&mut input, &[KeyCode::Left]);
        assert_eq!(input.value(), "");
    }

    #[test]
    fn tells_shortcuts_from_altgr() {
        let mut input = TextInput::new("a");
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        input.handle_key(KeyEvent::new(KeyCode::Char('/'), altgr));
        input.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL));
        assert_eq!(input.value(), "a/");
        input.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(input.value(), "");
    }
}
