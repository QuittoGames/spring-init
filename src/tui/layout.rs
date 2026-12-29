//! Parts common to every screen: step indicator, notice and contextual help.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::app::{App, Notice, Phase, Step, Wizard};
use crate::project::TextField;
use crate::tui::widgets::{self, ACCENT, ERROR, wrap};

const MIN_WIDTH: u16 = 32;
const MIN_HEIGHT: u16 = 8;
const MAX_NOTICE_LINES: usize = 4;
const STEPS: [&str; 5] = ["Project", "Options", "Dependencies", "Review", "Generate"];

pub struct Areas {
    pub body: Rect,
}

/// Draws the frame around the screens and returns the space left for them.
pub fn split(frame: &mut Frame, app: &App) -> Option<Areas> {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let text = format!("Terminal too small (minimum {MIN_WIDTH}x{MIN_HEIGHT})");
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), area);
        return None;
    }

    let width = usize::from(area.width);
    let notice = notice_lines(app, width);
    let help = help_lines(&help(app), width);
    let [header, body, notice_area, help_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(notice.len() as u16),
        Constraint::Length(help.len() as u16),
    ])
    .areas(area);

    frame.render_widget(header_line(app, width), header);
    frame.render_widget(Paragraph::new(notice), notice_area);
    frame.render_widget(Paragraph::new(help), help_area);

    let title = match &app.phase {
        Phase::Ready(wizard) if wizard.refreshing => {
            format!(" {} Updating options ", widgets::spinner(app.ticks))
        }
        _ => String::new(),
    };
    let block = Block::bordered().title_bottom(title);
    let inner = block.inner(body);
    frame.render_widget(block, body);
    Some(Areas { body: inner })
}

fn header_line(app: &App, width: usize) -> Line<'static> {
    let Phase::Ready(wizard) = &app.phase else {
        return Line::from(" spring-init".bold());
    };
    let current = match wizard.step {
        Step::Project => 0,
        Step::Options => 1,
        Step::Dependencies => 2,
        Step::Review => 3,
        Step::Generating { .. } | Step::Done(_) => 4,
    };

    let mut full = Line::from(" spring-init  ".bold());
    for (index, name) in STEPS.iter().enumerate() {
        let number = index + 1;
        // The brackets tell the current step without relying on color.
        full.push_span(if index == current {
            Span::from(format!("[{number} {name}] ")).fg(ACCENT).bold()
        } else {
            Span::from(format!(" {number} {name}  ")).dim()
        });
    }
    if full.width() <= width {
        return full;
    }
    let step = format!(" Step {} of 5: {}", current + 1, STEPS[current]);
    Line::from(step.fg(ACCENT).bold())
}

fn notice_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let Phase::Ready(wizard) = &app.phase else {
        return Vec::new();
    };
    let (text, is_error) = match &wizard.notice {
        Some(Notice::Error(text)) => (format!(" Error: {text}"), true),
        Some(Notice::Info(text)) => (format!(" Note: {text}"), false),
        None => return Vec::new(),
    };
    wrap(&text, width)
        .into_iter()
        .take(MAX_NOTICE_LINES)
        .map(|line| {
            if is_error {
                line.fg(ERROR).into()
            } else {
                line.fg(ACCENT).into()
            }
        })
        .collect()
}

/// Keys available right now, the most useful first.
fn help(app: &App) -> Vec<(&'static str, &'static str)> {
    let wizard = match &app.phase {
        Phase::Loading => return vec![("q", "quit")],
        Phase::LoadFailed(_) => return vec![("r", "try again"), ("q", "quit")],
        Phase::Ready(wizard) => wizard,
    };
    let mut keys = step_help(wizard);
    if wizard.is_typing() {
        keys.push(("Ctrl+C", "quit"));
        return keys;
    }
    if wizard.can_refresh() {
        keys.push(("r", "refresh"));
    }
    keys.push(("q", "quit"));
    keys
}

fn step_help(wizard: &Wizard) -> Vec<(&'static str, &'static str)> {
    match wizard.step {
        Step::Project if wizard.project.editing.is_some() => {
            vec![("Enter", "save"), ("Tab", "next field"), ("Esc", "discard")]
        }
        Step::Project if wizard.project.focus == TextField::ALL.len() => {
            vec![("Enter", "continue"), ("↑↓", "move")]
        }
        Step::Project => vec![("Enter", "edit"), ("↑↓/Tab", "move")],
        Step::Options if wizard.options.open_choice.is_some() => {
            vec![("Enter", "choose"), ("↑↓", "move"), ("Esc", "close")]
        }
        Step::Options if wizard.options.focus == wizard.option_fields().len() => {
            vec![("Enter", "continue"), ("↑↓", "move"), ("Esc", "back")]
        }
        Step::Options => vec![
            ("Enter", "list"),
            ("←→", "change"),
            ("↑↓/Tab", "move"),
            ("Esc", "back"),
        ],
        Step::Dependencies if wizard.dependencies.searching => {
            vec![("Enter", "done"), ("↑↓", "move"), ("Esc", "clear")]
        }
        Step::Dependencies => vec![
            ("Space", "select"),
            ("/", "search"),
            ("Enter", "review"),
            ("↑↓", "move"),
            ("Esc", "back"),
        ],
        Step::Review => vec![
            ("Enter", "generate"),
            ("1-3", "edit step"),
            ("↑↓", "scroll"),
            ("Esc", "back"),
        ],
        Step::Generating { cancelling: false } => vec![("Esc", "cancel")],
        Step::Generating { cancelling: true } => vec![],
        Step::Done(_) => vec![("Enter", "finish")],
    }
}

/// Breaks between keys, never inside one.
fn help_lines(keys: &[(&'static str, &'static str)], width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::default()];
    for (key, action) in keys {
        let spans = [
            Span::from(format!(" {key}")).bold(),
            format!(" {action} ").into(),
        ];
        let needed: usize = spans.iter().map(Span::width).sum();
        if lines
            .last()
            .is_some_and(|line| line.width() + needed > width)
        {
            lines.push(Line::default());
        }
        if let Some(line) = lines.last_mut() {
            line.extend(spans);
        }
    }
    lines
}
