//! Screens that inform about something in progress or finished.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Text};
use ratatui::widgets::Paragraph;

use crate::tui::widgets::{ACCENT, ERROR, spinner, wrap};

pub fn loading(frame: &mut Frame, area: Rect, ticks: usize) {
    let title = format!("{} Loading options from start.spring.io...", spinner(ticks));
    message(frame, area, title.bold().into(), "");
}

pub fn load_failed(frame: &mut Frame, area: Rect, error: &str) {
    let title = "Could not load the options".fg(ERROR).bold();
    message(frame, area, title.into(), error);
}

pub fn generating(frame: &mut Frame, area: Rect, ticks: usize, cancelling: bool) {
    let action = if cancelling {
        "Cancelling"
    } else {
        "Generating the project"
    };
    let title = format!("{} {action}...", spinner(ticks));
    message(frame, area, title.bold().into(), "");
}

pub fn done(frame: &mut Frame, area: Rect, path: &Path) {
    let title = "Project created successfully".fg(ACCENT).bold();
    message(frame, area, title.into(), &path.display().to_string());
}

fn message(frame: &mut Frame, area: Rect, title: Line, details: &str) {
    let mut text = Text::from(title);
    text.push_line("");
    // Unlike the word wrap of `Paragraph`, this one never drops spaces inside a path.
    text.extend(wrap(details, usize::from(area.width)));
    frame.render_widget(Paragraph::new(text), area);
}
