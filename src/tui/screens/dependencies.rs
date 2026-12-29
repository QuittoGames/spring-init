use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, ListItem, Paragraph, Wrap};

use crate::app::{Support, Wizard};
use crate::initializr::Dependency;
use crate::tui::widgets::{self, ACCENT, ERROR};

/// Below these sizes the details would leave too little room for the list.
const SIDE_DETAILS_WIDTH: u16 = 70;
const BOTTOM_DETAILS_HEIGHT: u16 = 12;

pub fn draw(frame: &mut Frame, area: Rect, wizard: &Wizard, ticks: usize) {
    let [search, content] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    draw_search(frame, search, wizard, ticks);

    let visible = wizard.visible_dependencies();
    if visible.is_empty() {
        let text = "No dependency matches the search. Press / to change it.";
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), content);
        return;
    }

    let current = visible
        .get(wizard.dependencies.cursor)
        .map(|(_, dependency)| *dependency);
    let list = if area.width >= SIDE_DETAILS_WIDTH {
        let [list, details] =
            Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)])
                .areas(content);
        draw_details(frame, details, wizard, current, Borders::LEFT);
        list
    } else if area.height >= BOTTOM_DETAILS_HEIGHT {
        let [list, details] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(5)]).areas(content);
        draw_details(frame, details, wizard, current, Borders::TOP);
        list
    } else {
        content
    };
    draw_list(frame, list, wizard, &visible);
}

fn draw_search(frame: &mut Frame, area: Rect, wizard: &Wizard, ticks: usize) {
    let picker = &wizard.dependencies;
    let status = if wizard.is_checking_compatibility() {
        format!(" {} checking", widgets::spinner(ticks))
    } else {
        format!(" {} selected", wizard.config.dependencies.len())
    };
    let status_width = Line::raw(status.as_str()).width() as u16;
    let [input, status_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(status_width)]).areas(area);

    let mut line = Line::from("Search: ");
    if picker.searching {
        let width = usize::from(input.width).saturating_sub(line.width());
        line.extend(widgets::text_input(&picker.query, width));
    } else if picker.query.value().is_empty() {
        line.push_span("press /".dim());
    } else {
        line.push_span(picker.query.value().to_owned());
    }
    frame.render_widget(line, input);
    frame.render_widget(status.fg(ACCENT), status_area);
}

fn draw_list(frame: &mut Frame, area: Rect, wizard: &Wizard, visible: &[(&str, &Dependency)]) {
    let mut items = Vec::new();
    let mut selected = None;
    let mut category = "";
    for (index, (group, dependency)) in visible.iter().enumerate() {
        if *group != category {
            category = group;
            items.push(ListItem::new(category.to_owned().bold().underlined()));
        }
        if index == wizard.dependencies.cursor {
            selected = Some(items.len());
        }
        let name = &dependency.name;
        items.push(ListItem::new(if wizard.is_selected(&dependency.id) {
            format!("[x] {name}").fg(ACCENT)
        } else if wizard.support(&dependency.id) == Support::Incompatible {
            format!("[-] {name}").dim()
        } else {
            format!("[ ] {name}").into()
        }));
    }
    widgets::list(frame, area, items, selected);
}

fn draw_details(
    frame: &mut Frame,
    area: Rect,
    wizard: &Wizard,
    dependency: Option<&Dependency>,
    border: Borders,
) {
    let mut text = Text::default();
    if let Some(dependency) = dependency {
        text.push_line(dependency.name.as_str().bold());
        if let Some(required) = dependency.required_boot_version() {
            let requirement = format!("Requires Spring Boot {required}");
            text.push_line(if wizard.support(&dependency.id) == Support::Incompatible {
                requirement.fg(ERROR)
            } else {
                requirement.dim()
            });
        }
        text.push_line(format!("ID: {}", dependency.id).dim());
        text.push_line(dependency.description.as_str());
    }
    if !wizard.config.dependencies.is_empty() {
        text.push_line("");
        text.push_line("Selected".bold());
        for id in &wizard.config.dependencies {
            text.push_line(format!("- {}", wizard.dependency_name(id)));
        }
    }
    let details = Paragraph::new(text)
        .wrap(Wrap { trim: true })
        .block(Block::new().borders(border));
    frame.render_widget(details, area);
}
