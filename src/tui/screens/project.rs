use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Text};
use ratatui::widgets::ListItem;

use crate::app::{ProjectForm, Wizard};
use crate::project::TextField;
use crate::tui::widgets::{self, ERROR, LABEL_WIDTH};

pub fn draw(frame: &mut Frame, area: Rect, wizard: &Wizard) {
    let ProjectForm {
        focus,
        editing,
        errors,
    } = &wizard.project;

    let mut items: Vec<_> = TextField::ALL
        .into_iter()
        .enumerate()
        .map(|(index, field)| {
            let mut line = Line::from(widgets::label(field.label()));
            match editing {
                Some(input) if index == *focus => {
                    line.extend(widgets::text_input(input, widgets::value_width(area)));
                }
                _ => line.push_span(wizard.config.text(field).to_owned()),
            }
            let mut text = Text::from(line);
            for error in errors.iter().filter(|error| error.field == field) {
                let message = format!("{:LABEL_WIDTH$}! {}", "", error.message);
                text.push_line(message.fg(ERROR));
            }
            ListItem::new(text)
        })
        .collect();
    items.push(widgets::button("Continue"));
    widgets::list(frame, area, items, Some(*focus));
}
