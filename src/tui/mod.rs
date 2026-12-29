//! Draws the application state. Nothing here changes it.

mod layout;
mod screens;
mod widgets;

use ratatui::Frame;

use crate::app::{App, Phase, Step};

pub fn draw(frame: &mut Frame, app: &App) {
    let Some(areas) = layout::split(frame, app) else {
        return;
    };
    let body = areas.body;
    match &app.phase {
        Phase::Loading => screens::status::loading(frame, body, app.ticks),
        Phase::LoadFailed(message) => screens::status::load_failed(frame, body, message),
        Phase::Ready(wizard) => match &wizard.step {
            Step::Project => screens::project::draw(frame, body, wizard),
            Step::Options => screens::options::draw(frame, body, wizard),
            Step::Dependencies => screens::dependencies::draw(frame, body, wizard, app.ticks),
            Step::Review => screens::review::draw(frame, body, wizard),
            Step::Generating { cancelling } => {
                screens::status::generating(frame, body, app.ticks, *cancelling);
            }
            Step::Done(path) => screens::status::done(frame, body, path),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use crossterm::event::{KeyCode, KeyEvent};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::app::AppEvent;
    use crate::error::Error;
    use crate::initializr::{METADATA_FIXTURE, Metadata};

    fn render(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().to_string()
    }

    fn assert_shows(app: &App, size: (u16, u16), expected: &[&str]) {
        let screen = render(app, size.0, size.1);
        for text in expected {
            assert!(screen.contains(text), "missing {text:?} in:\n{screen}");
        }
    }

    fn press(app: &mut App, codes: &[KeyCode]) {
        for code in codes {
            app.handle_key(KeyEvent::from(*code));
        }
    }

    fn ready() -> App {
        let mut app = App::new("out".into());
        let metadata = Metadata::parse(METADATA_FIXTURE.as_bytes()).map(Box::new);
        app.handle_event(AppEvent::MetadataLoaded(metadata));
        app
    }

    fn at_dependencies() -> App {
        let mut app = ready();
        press(
            &mut app,
            &[KeyCode::End, KeyCode::Enter, KeyCode::End, KeyCode::Enter],
        );
        let compatible = ["web", "h2", "lombok"].map(str::to_owned);
        app.handle_event(AppEvent::CompatibilityLoaded {
            boot_version: "4.2.1".into(),
            result: Ok(BTreeSet::from(compatible)),
        });
        app
    }

    const NORMAL: (u16, u16) = (80, 24);
    const SMALL: (u16, u16) = (40, 12);

    #[test]
    fn loading_and_failure() {
        let mut app = App::new("out".into());
        assert_shows(&app, NORMAL, &["Loading", "q quit"]);
        app.handle_event(AppEvent::MetadataLoaded(Err(Error::Http {
            status: 503,
            message: "Service Unavailable".into(),
        })));
        assert_shows(&app, NORMAL, &["HTTP 503", "r try again"]);
        assert_shows(&app, SMALL, &["HTTP 503"]);
    }

    #[test]
    fn project_step() {
        let mut app = ready();
        assert_shows(
            &app,
            NORMAL,
            &["[1 Project]", "Group ID", "com.example", "[ Continue ]"],
        );
        assert_shows(&app, SMALL, &["Step 1 of 5: Project", "> Project Name"]);

        press(&mut app, &[KeyCode::Enter, KeyCode::Char('!')]);
        assert_shows(&app, NORMAL, &["demo!", "Esc discard"]);
        press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
        press(&mut app, &[KeyCode::Char(' '), KeyCode::Char('x')]);
        press(&mut app, &[KeyCode::Enter]);
        assert_shows(&app, NORMAL, &["! Use dot-separated names"]);
    }

    #[test]
    fn long_text_keeps_the_cursor_visible() {
        let mut app = ready();
        press(&mut app, &[KeyCode::Enter]);
        press(&mut app, &[KeyCode::Char('é'); 100]);
        press(&mut app, &[KeyCode::Char('Z')]);
        assert_shows(&app, SMALL, &["éZ"]);
    }

    #[test]
    fn options_step() {
        let mut app = ready();
        press(&mut app, &[KeyCode::End, KeyCode::Enter]);
        assert_shows(
            &app,
            NORMAL,
            &["[2 Options]", "< 4.2.1 >", "Gradle - Groovy"],
        );
        press(&mut app, &[KeyCode::Enter]);
        assert_shows(&app, NORMAL, &["(*) 4.2.1", "( ) 4.2.2 (SNAPSHOT)"]);
        assert_shows(&app, SMALL, &["(*) 4.2.1"]);
    }

    #[test]
    fn dependencies_step() {
        let mut app = at_dependencies();
        press(&mut app, &[KeyCode::Down, KeyCode::Char(' ')]);
        assert_shows(
            &app,
            NORMAL,
            &["Developer Tools", "[x] Lombok", "boilerplate", "1 selected"],
        );
        assert_shows(&app, SMALL, &["> [x] Lombok"]);

        press(&mut app, &[KeyCode::Char('/')]);
        press(
            &mut app,
            &"okta".chars().map(KeyCode::Char).collect::<Vec<_>>(),
        );
        assert_shows(&app, NORMAL, &["[-] Okta", "Requires Spring Boot >=4.0.0"]);
        press(&mut app, &[KeyCode::Char('z')]);
        assert_shows(&app, NORMAL, &["No dependency matches"]);
    }

    #[test]
    fn review_generation_and_success() {
        let mut app = at_dependencies();
        press(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
        assert_shows(
            &app,
            NORMAL,
            &["Destination", "Spring Boot", "Config Format", "none"],
        );
        press(&mut app, &[KeyCode::End]);
        assert_shows(&app, SMALL, &["none"]);

        press(&mut app, &[KeyCode::Enter]);
        assert_shows(&app, NORMAL, &["Generating", "Esc cancel"]);
        let path = PathBuf::from("/work/demo");
        app.handle_event(AppEvent::GenerationFinished(Ok(path)));
        assert_shows(&app, NORMAL, &["Project created", "/work/demo"]);
    }

    #[test]
    fn any_terminal_size_is_safe() {
        let screens = [App::new("out".into()), ready(), at_dependencies()];
        for app in &screens {
            for width in 1..60 {
                for height in 1..16 {
                    render(app, width, height);
                }
            }
        }
        assert_shows(&screens[0], (24, 5), &["too small"]);
    }
}
