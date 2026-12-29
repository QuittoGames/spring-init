//! Top-level state: loading the metadata, failing to, or running the wizard.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::wizard::{Step, Wizard};
use crate::app::{AppEvent, Command};

pub struct App {
    pub phase: Phase,
    /// Advances on every frame to animate loading indicators.
    pub ticks: usize,
    output_dir: String,
}

pub enum Phase {
    Loading,
    LoadFailed(String),
    Ready(Box<Wizard>),
}

impl App {
    pub fn new(output_dir: String) -> Self {
        Self {
            phase: Phase::Loading,
            ticks: 0,
            output_dir,
        }
    }

    pub fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
    }

    pub fn created_project(&self) -> Option<&PathBuf> {
        match &self.phase {
            Phase::Ready(wizard) => match &wizard.step {
                Step::Done(path) => Some(path),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn handle_event(&mut self, event: AppEvent) -> Option<Command> {
        match (&mut self.phase, event) {
            (Phase::Ready(wizard), AppEvent::MetadataLoaded(result)) => {
                wizard.metadata_refreshed(result)
            }
            (phase, AppEvent::MetadataLoaded(result)) => {
                *phase = match result {
                    Ok(metadata) => {
                        Phase::Ready(Box::new(Wizard::new(*metadata, self.output_dir.clone())))
                    }
                    Err(error) => Phase::LoadFailed(error.to_string()),
                };
                None
            }
            (
                Phase::Ready(wizard),
                AppEvent::CompatibilityLoaded {
                    boot_version,
                    result,
                },
            ) => {
                wizard.compatibility_loaded(&boot_version, result);
                None
            }
            (Phase::Ready(wizard), AppEvent::GenerationFinished(result)) => {
                wizard.generation_finished(result);
                None
            }
            _ => None,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Command> {
        if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
            return Some(Command::Quit);
        }
        let typing = matches!(&self.phase, Phase::Ready(wizard) if wizard.is_typing());
        if key.code == KeyCode::Char('q') && !typing {
            return Some(Command::Quit);
        }
        match &mut self.phase {
            Phase::LoadFailed(_) if key.code == KeyCode::Char('r') => {
                self.phase = Phase::Loading;
                Some(Command::LoadMetadata)
            }
            Phase::Loading | Phase::LoadFailed(_) => None,
            Phase::Ready(wizard) => wizard.handle_key(key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::initializr::{METADATA_FIXTURE, Metadata};

    fn press(app: &mut App, code: KeyCode) -> Option<Command> {
        app.handle_key(KeyEvent::from(code))
    }

    fn metadata() -> AppEvent {
        AppEvent::MetadataLoaded(Metadata::parse(METADATA_FIXTURE.as_bytes()).map(Box::new))
    }

    #[test]
    fn failed_load_can_be_retried() {
        let mut app = App::new("out".into());
        app.handle_event(AppEvent::MetadataLoaded(Err(Error::Cancelled)));
        assert!(matches!(app.phase, Phase::LoadFailed(_)));

        assert_eq!(
            press(&mut app, KeyCode::Char('r')),
            Some(Command::LoadMetadata)
        );
        app.handle_event(metadata());
        assert!(matches!(app.phase, Phase::Ready(_)));
    }

    #[test]
    fn q_quits_unless_it_is_being_typed() {
        let mut app = App::new("out".into());
        assert_eq!(press(&mut app, KeyCode::Char('q')), Some(Command::Quit));
        app.handle_event(metadata());
        assert_eq!(press(&mut app, KeyCode::Char('q')), Some(Command::Quit));

        press(&mut app, KeyCode::Enter);
        assert_eq!(press(&mut app, KeyCode::Char('q')), None);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(app.handle_key(ctrl_c), Some(Command::Quit));
    }
}
