use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, ListItem};

use crate::app::Wizard;
use crate::project::OptionField;
use crate::tui::widgets;

pub fn draw(frame: &mut Frame, area: Rect, wizard: &Wizard) {
    let fields = wizard.option_fields();
    let mut items: Vec<_> = fields
        .iter()
        .map(|field| {
            let id = wizard.config.option(*field);
            let name = wizard.metadata.choice_name(*field, id);
            ListItem::new(Line::from_iter([
                widgets::label(field.label()),
                format!("< {name} >").into(),
            ]))
        })
        .collect();
    items.push(widgets::button("Continue"));
    widgets::list(frame, area, items, Some(wizard.options.focus));

    if let (Some(field), Some(highlighted)) =
        (fields.get(wizard.options.focus), wizard.options.open_choice)
    {
        draw_choices(frame, area, wizard, *field, highlighted);
    }
}

fn draw_choices(
    frame: &mut Frame,
    area: Rect,
    wizard: &Wizard,
    field: OptionField,
    highlighted: usize,
) {
    let choices = wizard.metadata.choices(field);
    let current = wizard.config.option(field);
    let items = choices
        .iter()
        .map(|choice| {
            let mark = if choice.id == current { "(*)" } else { "( )" };
            ListItem::new(format!("{mark} {}", choice.name))
        })
        .collect();

    let height = u16::try_from(choices.len() + 2).unwrap_or(u16::MAX);
    let popup = area.centered(
        Constraint::Length(area.width.min(44)),
        Constraint::Length(height.min(area.height)),
    );
    let block = Block::bordered().title(format!(" {} ", field.label()));
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
    widgets::list(frame, inner, items, Some(highlighted));
}
