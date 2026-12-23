use std::ops::Range;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Private-use sentinel emitted by Android `QuadInputConnection` to erase one
/// character backwards in exact FIFO order inside `get_char_pressed()` (used
/// for `deleteSurroundingText` and Vietnamese Telex/VNI composing replacements).
pub const IME_BACKSPACE_CHAR: char = '\u{E008}';

pub(crate) fn search_key(value: &str) -> String {
    value
        .nfd()
        .filter(|&c| !is_combining_mark(c))
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'đ' { 'd' } else { c })
        .collect()
}

#[derive(Default)]
pub(crate) struct TextEditor {
    pub cursor: usize,
    pub anchor: usize,
}

impl TextEditor {
    pub fn at_end(value: &str) -> Self {
        let cursor = value.chars().count();
        Self {
            cursor,
            anchor: cursor,
        }
    }

    pub fn selection(&self, value: &str) -> Range<usize> {
        let length = value.chars().count();
        self.cursor.min(self.anchor).min(length)..self.cursor.max(self.anchor).min(length)
    }

    pub fn move_to(&mut self, position: usize, value: &str, extend: bool) {
        self.cursor = position.min(value.chars().count());
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub fn move_by(&mut self, direction: isize, value: &str, extend: bool) {
        let selection = self.selection(value);
        let position = if !extend && !selection.is_empty() {
            if direction < 0 {
                selection.start
            } else {
                selection.end
            }
        } else {
            self.cursor.saturating_add_signed(direction)
        };
        self.move_to(position, value, extend);
    }

    pub fn selected_text(&self, value: &str) -> String {
        let range = self.selection(value);
        value.chars().skip(range.start).take(range.len()).collect()
    }

    pub fn insert(&mut self, value: &mut String, input: &str, maximum: usize) {
        let selection = self.selection(value);
        let available = maximum.saturating_sub(value.chars().count() - selection.len());
        let replacement = input
            .chars()
            .filter(|character| !character.is_control())
            .take(available)
            .collect::<String>();
        if replacement.is_empty() {
            return;
        }
        let start = byte_index(value, selection.start);
        let end = byte_index(value, selection.end);
        value.replace_range(start..end, &replacement);
        self.cursor = selection.start + replacement.chars().count();
        self.anchor = self.cursor;
    }

    pub fn erase(&mut self, value: &mut String, backwards: bool) {
        let mut selection = self.selection(value);
        if selection.is_empty() {
            if backwards {
                selection.start = selection.start.saturating_sub(1);
            } else {
                selection.end = (selection.end + 1).min(value.chars().count());
            }
        }
        let start = byte_index(value, selection.start);
        let end = byte_index(value, selection.end);
        value.replace_range(start..end, "");
        self.cursor = selection.start;
        self.anchor = self.cursor;
    }
}

fn byte_index(value: &str, character: usize) -> usize {
    value
        .char_indices()
        .nth(character)
        .map_or(value.len(), |(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_edits_in_the_middle_without_splitting_vietnamese_characters() {
        let mut value = "NgọcRồng".to_owned();
        let mut editor = TextEditor::at_end(&value);
        editor.move_to(4, &value, false);
        editor.insert(&mut value, " ", 30);
        assert_eq!(value, "Ngọc Rồng");
        editor.erase(&mut value, true);
        assert_eq!(value, "NgọcRồng");
        editor.erase(&mut value, false);
        assert_eq!(value, "Ngọcồng");
        assert_eq!(editor.cursor, 4);
    }

    #[test]
    fn ime_backspace_sentinel_preserves_fifo_order_for_vietnamese_telex_composing() {
        let mut value = String::new();
        let mut editor = TextEditor::at_end(&value);
        // Simulate Gboard Vietnamese Telex typing "chào" ("c","h","a" -> BS+"à" -> "o")
        for ch in ['c', 'h', 'a', IME_BACKSPACE_CHAR, 'à', 'o'] {
            if ch == IME_BACKSPACE_CHAR {
                editor.erase(&mut value, true);
            } else {
                editor.insert(&mut value, &ch.to_string(), 50);
            }
        }
        assert_eq!(value, "chào");
        // Simulate multi-char replacement "nguoi" -> "người" (3x BS + "ười")
        value.clear();
        editor = TextEditor::at_end(&value);
        for ch in [
            'n',
            'g',
            'u',
            'o',
            'i',
            IME_BACKSPACE_CHAR,
            IME_BACKSPACE_CHAR,
            IME_BACKSPACE_CHAR,
            'ư',
            'ờ',
            'i',
        ] {
            if ch == IME_BACKSPACE_CHAR {
                editor.erase(&mut value, true);
            } else {
                editor.insert(&mut value, &ch.to_string(), 50);
            }
        }
        assert_eq!(value, "người");
    }

    #[test]
    fn selection_replacement_and_paste_respect_the_character_limit() {
        let mut value = "abcdef".to_owned();
        let mut editor = TextEditor::at_end(&value);
        editor.move_to(0, &value, true);
        assert_eq!(editor.selected_text(&value), "abcdef");
        editor.insert(&mut value, "a\r\nb\tcđềfgh", 6);
        assert_eq!(value, "abcđềf");
        assert_eq!(editor.cursor, 6);
        editor.insert(&mut value, "more", 6);
        assert_eq!(value, "abcđềf");
        editor.move_to(2, &value, false);
        editor.move_to(4, &value, true);
        editor.erase(&mut value, false);
        assert_eq!(value, "abềf");
    }

    #[test]
    fn arrow_without_shift_collapses_selection_and_empty_edits_are_safe() {
        let mut value = String::new();
        let mut editor = TextEditor::default();
        editor.erase(&mut value, true);
        editor.erase(&mut value, false);
        editor.move_by(-1, &value, false);
        editor.insert(&mut value, "abcd", 4);
        editor.move_to(1, &value, true);
        editor.move_by(1, &value, false);
        assert_eq!(editor.cursor, 4);
        editor.move_to(1, &value, true);
        editor.move_by(-1, &value, false);
        assert_eq!(editor.cursor, 1);
        assert!(editor.selection(&value).is_empty());
    }
}
