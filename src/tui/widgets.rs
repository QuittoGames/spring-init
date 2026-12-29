//! Small pieces shared by the screens.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{HighlightSpacing, List, ListItem, ListState};

use crate::app::TextInput;

pub const ACCENT: Color = Color::Green;
pub const ERROR: Color = Color::Red;
/// Width of the label column in forms and in the review.
pub const LABEL_WIDTH: usize = 15;
const POINTER: &str = "> ";

pub fn spinner(ticks: usize) -> char {
    ['|', '/', '-', '\\'][ticks % 4]
}

/// List whose selected row is always visible, marked by a pointer besides the style.
pub fn list(frame: &mut Frame, area: Rect, items: Vec<ListItem>, selected: Option<usize>) {
    let list = List::new(items)
        .highlight_symbol(POINTER)
        .highlight_spacing(HighlightSpacing::Always)
        .highlight_style(Style::new().fg(ACCENT).bold())
        .scroll_padding(1);
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

/// Width available for a value placed after the pointer and the label.
pub fn value_width(area: Rect) -> usize {
    usize::from(area.width).saturating_sub(POINTER.len() + LABEL_WIDTH)
}

pub fn label(text: &str) -> Span<'static> {
    format!("{text:<LABEL_WIDTH$}").into()
}

pub fn button(text: &str) -> ListItem<'static> {
    ListItem::new(format!("[ {text} ]"))
}

/// Visible part of a text being edited, with the cursor drawn in reverse video.
pub fn text_input(input: &TextInput, width: usize) -> Vec<Span<'static>> {
    let (before, after) = input.split();
    let mut after = after.chars();
    let under_cursor = after.next().unwrap_or(' ');

    let mut available = width.saturating_sub(char_width(under_cursor));
    let mut start = before.len();
    for (index, c) in before.char_indices().rev() {
        let Some(left) = available.checked_sub(char_width(c)) else {
            break;
        };
        available = left;
        start = index;
    }
    vec![
        before[start..].to_owned().into(),
        Span::from(under_cursor.to_string()).reversed(),
        after.collect::<String>().into(),
    ]
}

/// Breaks at spaces, or inside words that do not fit in a line, such as paths.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = vec![String::new()];
    let mut used = 0;
    for word in text.split_inclusive(' ') {
        let word_width = Line::raw(word.trim_end()).width();
        if used > 0 && used + word_width > width && word_width <= width {
            lines.push(String::new());
            used = 0;
        }
        for c in word.chars() {
            let c_width = char_width(c);
            if used + c_width > width {
                if c == ' ' {
                    continue;
                }
                lines.push(String::new());
                used = 0;
            }
            if let Some(line) = lines.last_mut() {
                line.push(c);
                used += c_width;
            }
        }
    }
    lines
}

fn char_width(c: char) -> usize {
    Span::raw(c.to_string()).width()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_words_and_long_paths() {
        assert_eq!(wrap("one two three", 8), ["one two ", "three"]);
        assert_eq!(wrap("/very/long/path", 6), ["/very/", "long/p", "ath"]);
        assert_eq!(wrap("exact fit", 5), ["exact", "fit"]);
        assert_eq!(wrap("", 5), [""]);
    }
}
