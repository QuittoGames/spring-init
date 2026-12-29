use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Text};
use ratatui::widgets::ListItem;

use crate::app::{ReviewItem, Wizard};
use crate::tui::widgets::{self, wrap};

pub fn draw(frame: &mut Frame, area: Rect, wizard: &Wizard) {
    let width = widgets::value_width(area);
    let items = wizard
        .review_items()
        .iter()
        .map(|item| ListItem::new(row(item, width)))
        .collect();
    widgets::list(frame, area, items, Some(wizard.review_cursor));
}

/// Values are wrapped, not cut: this is the last chance to check them.
fn row(item: &ReviewItem, width: usize) -> Text<'static> {
    wrap(&item.value, width)
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            let label = if index == 0 { item.label } else { "" };
            Line::from_iter([widgets::label(label), value.into()])
        })
        .collect()
}
