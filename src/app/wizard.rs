//! State of the wizard: one configuration edited across consecutive steps.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent};

use crate::app::{Command, GenerationJob, TextInput};
use crate::error::{Error, Result};
use crate::initializr::{Dependency, GenerationRequest, Metadata};
use crate::project::{
    FieldError, OptionField, ProjectConfig, TextField, ensure_available, validate,
};

/// Rows skipped by Page Up and Page Down.
const PAGE: usize = 10;

pub struct Wizard {
    pub metadata: Metadata,
    pub config: ProjectConfig,
    pub step: Step,
    pub project: ProjectForm,
    pub options: OptionsForm,
    pub dependencies: DependencyPicker,
    /// Selected row of the review.
    pub review_cursor: usize,
    pub notice: Option<Notice>,
    /// The metadata is being downloaded again.
    pub refreshing: bool,
    compatibility: Option<Compatibility>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Project,
    Options,
    Dependencies,
    Review,
    Generating { cancelling: bool },
    Done(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Info(String),
    Error(String),
}

#[derive(Default)]
pub struct ProjectForm {
    /// Index in [`TextField::ALL`]; one past the end is the continue button.
    pub focus: usize,
    pub editing: Option<TextInput>,
    pub errors: Vec<FieldError>,
}

#[derive(Default)]
pub struct OptionsForm {
    /// Index in [`Wizard::option_fields`]; one past the end is the continue button.
    pub focus: usize,
    /// Highlighted choice while the list of the focused option is open.
    pub open_choice: Option<usize>,
}

#[derive(Default)]
pub struct DependencyPicker {
    /// Index in [`Wizard::visible_dependencies`].
    pub cursor: usize,
    pub query: TextInput,
    pub searching: bool,
}

struct Compatibility {
    boot_version: String,
    status: CompatibilityStatus,
}

enum CompatibilityStatus {
    Loading,
    Known(BTreeSet<String>),
    /// The service did not tell; it still validates the final request.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    Compatible,
    Incompatible,
    Unknown,
}

pub struct ReviewItem<'a> {
    pub label: &'static str,
    pub value: std::borrow::Cow<'a, str>,
}

impl Wizard {
    pub fn new(metadata: Metadata, output_dir: String) -> Self {
        Self {
            config: ProjectConfig::from_metadata(&metadata, output_dir),
            metadata,
            step: Step::Project,
            project: ProjectForm::default(),
            options: OptionsForm::default(),
            dependencies: DependencyPicker::default(),
            review_cursor: 0,
            notice: None,
            refreshing: false,
            compatibility: None,
        }
    }

    pub fn is_typing(&self) -> bool {
        match self.step {
            Step::Project => self.project.editing.is_some(),
            Step::Dependencies => self.dependencies.searching,
            _ => false,
        }
    }

    // ----- Data shown by the screens -----

    /// Options supported by the service.
    pub fn option_fields(&self) -> Vec<OptionField> {
        OptionField::ALL
            .into_iter()
            .filter(|field| !self.metadata.choices(*field).is_empty())
            .collect()
    }

    /// Dependencies matching the search, each with the name of its category.
    pub fn visible_dependencies(&self) -> Vec<(&str, &Dependency)> {
        let query = self.dependencies.query.value().to_lowercase();
        self.metadata
            .dependency_groups()
            .iter()
            .flat_map(|group| group.values.iter().map(|d| (group.name.as_str(), d)))
            .filter(|(_, dependency)| dependency.matches(&query))
            .collect()
    }

    pub fn is_selected(&self, dependency_id: &str) -> bool {
        self.config
            .dependencies
            .iter()
            .any(|id| id == dependency_id)
    }

    pub fn support(&self, dependency_id: &str) -> Support {
        match self.compatibility.as_ref().map(|c| &c.status) {
            Some(CompatibilityStatus::Known(ids)) if ids.contains(dependency_id) => {
                Support::Compatible
            }
            Some(CompatibilityStatus::Known(_)) => Support::Incompatible,
            _ => Support::Unknown,
        }
    }

    pub fn is_checking_compatibility(&self) -> bool {
        self.compatibility
            .as_ref()
            .is_some_and(|c| matches!(c.status, CompatibilityStatus::Loading))
    }

    pub fn review_items(&self) -> Vec<ReviewItem<'_>> {
        let text = |label, value: &str| ReviewItem {
            label,
            value: value.to_owned().into(),
        };
        let mut items: Vec<_> = TextField::ALL
            .into_iter()
            .filter(|field| *field != TextField::OutputDir)
            .map(|field| text(field.label(), self.config.text(field)))
            .collect();
        items.push(ReviewItem {
            label: "Destination",
            value: self.config.destination().display().to_string().into(),
        });
        items.extend(self.option_fields().into_iter().map(|field| {
            ReviewItem {
                label: field.label(),
                value: self
                    .metadata
                    .choice_name(field, self.config.option(field))
                    .into(),
            }
        }));
        if self.config.dependencies.is_empty() {
            items.push(text("Dependencies", "none"));
        }
        for (index, id) in self.config.dependencies.iter().enumerate() {
            items.push(ReviewItem {
                label: if index == 0 { "Dependencies" } else { "" },
                value: self.dependency_name(id).into(),
            });
        }
        items
    }

    pub fn dependency_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.metadata.dependency(id).map_or(id, |d| &d.name)
    }

    // ----- Results of background work -----

    pub fn metadata_refreshed(&mut self, result: Result<Box<Metadata>>) -> Option<Command> {
        self.refreshing = false;
        match result {
            Ok(metadata) => {
                self.metadata = *metadata;
                self.options = OptionsForm::default();
                self.notice = Some(self.reconcile_with_metadata());
                self.compatibility = None;
                self.clamp_cursors();
                if matches!(self.step, Step::Dependencies | Step::Review) {
                    return self.request_compatibility();
                }
            }
            Err(error) => {
                self.notice = Some(Notice::Error(format!(
                    "{error} The previous options are still in use."
                )));
            }
        }
        None
    }

    /// Replaces choices that the service no longer offers.
    fn reconcile_with_metadata(&mut self) -> Notice {
        let mut changes = Vec::new();
        for field in OptionField::ALL {
            let current = self.config.option(field);
            let offered = self.metadata.choices(field);
            if !offered.iter().any(|choice| choice.id == current) {
                let default = self.metadata.default_choice(field).to_owned();
                changes.push(format!("{} is now {default}", field.label()));
                self.config.set_option(field, default);
            }
        }
        self.config.dependencies.retain(|id| {
            let offered = self.metadata.dependency(id).is_some();
            if !offered {
                changes.push(format!("{id} was removed"));
            }
            offered
        });
        Notice::Info(if changes.is_empty() {
            "Options updated.".into()
        } else {
            format!("Options updated: {}.", changes.join(", "))
        })
    }

    pub fn compatibility_loaded(&mut self, boot_version: &str, result: Result<BTreeSet<String>>) {
        // The user may have chosen another version while this one was loading.
        let Some(current) = &mut self.compatibility else {
            return;
        };
        if current.boot_version != boot_version {
            return;
        }
        match result {
            Ok(compatible) => {
                let (kept, removed): (Vec<_>, Vec<_>) =
                    std::mem::take(&mut self.config.dependencies)
                        .into_iter()
                        .partition(|id| compatible.contains(id));
                self.config.dependencies = kept;
                current.status = CompatibilityStatus::Known(compatible);
                if !removed.is_empty() {
                    let names: Vec<_> = removed.iter().map(|id| self.dependency_name(id)).collect();
                    self.notice = Some(Notice::Info(format!(
                        "Not compatible with Spring Boot {boot_version}, removed: {}.",
                        names.join(", ")
                    )));
                }
                self.clamp_cursors();
            }
            Err(error) => {
                current.status = CompatibilityStatus::Unavailable;
                self.notice = Some(Notice::Error(format!(
                    "Compatibility could not be checked now. {error}"
                )));
            }
        }
    }

    pub fn generation_finished(&mut self, result: Result<PathBuf>) {
        match result {
            Ok(path) => {
                self.notice = None;
                self.step = Step::Done(path);
            }
            Err(error) => {
                self.step = Step::Review;
                self.notice = Some(match error {
                    Error::Cancelled => Notice::Info(error.to_string()),
                    _ => Notice::Error(error.to_string()),
                });
            }
        }
    }

    fn request_compatibility(&mut self) -> Option<Command> {
        let boot_version = &self.config.boot_version;
        let up_to_date = self.compatibility.as_ref().is_some_and(|c| {
            c.boot_version == *boot_version && !matches!(c.status, CompatibilityStatus::Unavailable)
        });
        if up_to_date {
            return None;
        }
        self.compatibility = Some(Compatibility {
            boot_version: boot_version.clone(),
            status: CompatibilityStatus::Loading,
        });
        Some(Command::LoadCompatibility {
            boot_version: boot_version.clone(),
        })
    }

    // ----- Keyboard -----

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Command> {
        self.notice = None;
        if key.code == KeyCode::Char('r') && self.can_refresh() {
            self.refreshing = true;
            return Some(Command::LoadMetadata);
        }
        match self.step {
            Step::Project => {
                self.handle_project_key(key);
                None
            }
            Step::Options => self.handle_options_key(key),
            Step::Dependencies => {
                self.handle_dependencies_key(key);
                None
            }
            Step::Review => self.handle_review_key(key),
            Step::Generating { cancelling: false } if key.code == KeyCode::Esc => {
                self.step = Step::Generating { cancelling: true };
                Some(Command::CancelGeneration)
            }
            Step::Generating { .. } => None,
            Step::Done(_) => (key.code == KeyCode::Enter).then_some(Command::Quit),
        }
    }

    pub fn can_refresh(&self) -> bool {
        let configuring = !matches!(self.step, Step::Generating { .. } | Step::Done(_));
        configuring && !self.refreshing && !self.is_typing()
    }

    fn handle_project_key(&mut self, key: KeyEvent) {
        let button = TextField::ALL.len();
        if let Some(input) = &mut self.project.editing {
            match key.code {
                KeyCode::Esc => self.project.editing = None,
                KeyCode::Enter => self.commit_text(),
                KeyCode::Tab | KeyCode::BackTab => {
                    self.commit_text();
                    move_cursor(&mut self.project.focus, key.code, button + 1);
                    self.edit_focused_text();
                }
                KeyCode::Up | KeyCode::Down => {
                    self.commit_text();
                    move_cursor(&mut self.project.focus, key.code, button + 1);
                }
                _ => input.handle_key(key),
            }
            return;
        }
        match key.code {
            KeyCode::Enter if self.project.focus == button => self.finish_project(),
            KeyCode::Enter => self.edit_focused_text(),
            _ => move_cursor(&mut self.project.focus, key.code, button + 1),
        }
    }

    fn edit_focused_text(&mut self) {
        self.project.editing = TextField::ALL
            .get(self.project.focus)
            .map(|field| TextInput::new(self.config.text(*field)));
    }

    fn commit_text(&mut self) {
        let Some(input) = self.project.editing.take() else {
            return;
        };
        if let Some(field) = TextField::ALL.get(self.project.focus) {
            self.config
                .set_text(*field, input.value().trim().to_owned());
            self.project.errors = validate(&self.config);
        }
    }

    fn finish_project(&mut self) {
        if self.accept_project() {
            self.step = Step::Options;
        }
    }

    /// Checks the typed values, taking the user to the first invalid one.
    fn accept_project(&mut self) -> bool {
        self.project.errors = validate(&self.config);
        let Some(first) = self.project.errors.first() else {
            return true;
        };
        self.project.focus = TextField::ALL
            .iter()
            .position(|field| *field == first.field)
            .unwrap_or_default();
        self.step = Step::Project;
        self.notice = Some(Notice::Error(
            "Fix the highlighted fields to continue.".into(),
        ));
        false
    }

    fn handle_options_key(&mut self, key: KeyEvent) -> Option<Command> {
        let fields = self.option_fields();
        let Some(field) = fields.get(self.options.focus).copied() else {
            // The continue button.
            match key.code {
                KeyCode::Enter => {
                    self.step = Step::Dependencies;
                    return self.request_compatibility();
                }
                KeyCode::Esc => self.step = Step::Project,
                _ => move_cursor(&mut self.options.focus, key.code, fields.len() + 1),
            }
            return None;
        };

        let choices = self.metadata.choices(field);
        let current = choices
            .iter()
            .position(|choice| choice.id == self.config.option(field))
            .unwrap_or_default();

        if let Some(highlighted) = &mut self.options.open_choice {
            match key.code {
                KeyCode::Esc => self.options.open_choice = None,
                KeyCode::Enter => {
                    if let Some(choice) = choices.get(*highlighted) {
                        self.config.set_option(field, choice.id.clone());
                    }
                    self.options.open_choice = None;
                }
                _ => move_cursor(highlighted, key.code, choices.len()),
            }
            return None;
        }
        match key.code {
            KeyCode::Esc => self.step = Step::Project,
            KeyCode::Enter => self.options.open_choice = Some(current),
            KeyCode::Left | KeyCode::Right => {
                let step = if key.code == KeyCode::Right {
                    1
                } else {
                    choices.len() - 1
                };
                let next = choices[(current + step) % choices.len()].id.clone();
                self.config.set_option(field, next);
            }
            _ => move_cursor(&mut self.options.focus, key.code, fields.len() + 1),
        }
        None
    }

    fn handle_dependencies_key(&mut self, key: KeyEvent) {
        let visible = self.visible_dependencies().len();
        if self.dependencies.searching {
            match key.code {
                KeyCode::Enter => self.dependencies.searching = false,
                KeyCode::Esc => {
                    self.dependencies = DependencyPicker::default();
                }
                KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                    move_cursor(&mut self.dependencies.cursor, key.code, visible);
                }
                _ => {
                    self.dependencies.query.handle_key(key);
                    self.dependencies.cursor = 0;
                }
            }
            return;
        }
        match key.code {
            KeyCode::Char('/') => self.dependencies.searching = true,
            KeyCode::Char(' ') => self.toggle_dependency(),
            KeyCode::Esc => self.step = Step::Options,
            KeyCode::Enter if self.is_checking_compatibility() => {
                self.notice = Some(Notice::Info(
                    "Wait a moment: compatibility is still being checked.".into(),
                ));
            }
            KeyCode::Enter => {
                self.review_cursor = 0;
                self.step = Step::Review;
            }
            _ => move_cursor(&mut self.dependencies.cursor, key.code, visible),
        }
    }

    fn toggle_dependency(&mut self) {
        let Some((_, dependency)) = self
            .visible_dependencies()
            .get(self.dependencies.cursor)
            .copied()
        else {
            return;
        };
        let id = dependency.id.clone();
        if self.is_selected(&id) {
            self.config.dependencies.retain(|selected| *selected != id);
        } else if self.support(&id) == Support::Incompatible {
            let required = dependency
                .required_boot_version()
                .unwrap_or_else(|| "another version".into());
            self.notice = Some(Notice::Error(format!(
                "{} requires Spring Boot {required}.",
                dependency.name
            )));
        } else {
            self.config.dependencies.push(id);
        }
    }

    fn handle_review_key(&mut self, key: KeyEvent) -> Option<Command> {
        match key.code {
            KeyCode::Esc => self.step = Step::Dependencies,
            KeyCode::Char('1') => self.step = Step::Project,
            KeyCode::Char('2') => self.step = Step::Options,
            KeyCode::Char('3') => self.step = Step::Dependencies,
            KeyCode::Enter => return self.start_generation(),
            _ => {
                let rows = self.review_items().len();
                move_cursor(&mut self.review_cursor, key.code, rows);
            }
        }
        None
    }

    fn start_generation(&mut self) -> Option<Command> {
        if self.refreshing || self.is_checking_compatibility() {
            self.notice = Some(Notice::Info(
                "Wait a moment: options are still being updated.".into(),
            ));
            return None;
        }
        if !self.accept_project() {
            return None;
        }
        let destination = self.config.destination();
        let request = ensure_available(&destination)
            .and_then(|()| GenerationRequest::new(&self.config, &self.metadata));
        match request {
            Ok(request) => {
                self.step = Step::Generating { cancelling: false };
                Some(Command::Generate(GenerationJob {
                    request,
                    destination,
                }))
            }
            Err(error) => {
                self.notice = Some(Notice::Error(error.to_string()));
                None
            }
        }
    }

    fn clamp_cursors(&mut self) {
        let last_dependency = self.visible_dependencies().len().saturating_sub(1);
        self.dependencies.cursor = self.dependencies.cursor.min(last_dependency);
        let last_review = self.review_items().len().saturating_sub(1);
        self.review_cursor = self.review_cursor.min(last_review);
    }
}

/// Shared by every list. Arrows stop at the ends; Tab wraps around.
fn move_cursor(cursor: &mut usize, key: KeyCode, count: usize) {
    let last = count.saturating_sub(1);
    *cursor = match key {
        KeyCode::Up => cursor.saturating_sub(1),
        KeyCode::Down => (*cursor + 1).min(last),
        KeyCode::Tab if *cursor >= last => 0,
        KeyCode::Tab => *cursor + 1,
        KeyCode::BackTab if *cursor == 0 => last,
        KeyCode::BackTab => *cursor - 1,
        KeyCode::PageUp => cursor.saturating_sub(PAGE),
        KeyCode::PageDown => (*cursor + PAGE).min(last),
        KeyCode::Home => 0,
        KeyCode::End => last,
        _ => *cursor,
    };
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::initializr::METADATA_FIXTURE;

    fn metadata() -> Metadata {
        Metadata::parse(METADATA_FIXTURE.as_bytes()).unwrap()
    }

    fn wizard() -> Wizard {
        Wizard::new(metadata(), "out".into())
    }

    fn press(wizard: &mut Wizard, codes: &[KeyCode]) -> Option<Command> {
        let mut command = None;
        for code in codes {
            command = wizard.handle_key(KeyEvent::from(*code));
        }
        command
    }

    fn type_text(wizard: &mut Wizard, text: &str) {
        for c in text.chars() {
            press(wizard, &[KeyCode::Char(c)]);
        }
    }

    fn ids(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// At the dependencies step, with only `web`, `h2` and `lombok` compatible.
    fn at_dependencies() -> Wizard {
        let mut wizard = wizard();
        press(&mut wizard, &[KeyCode::End, KeyCode::Enter]);
        let command = press(&mut wizard, &[KeyCode::End, KeyCode::Enter]);
        assert_eq!(
            command,
            Some(Command::LoadCompatibility {
                boot_version: "4.2.1".into()
            })
        );
        wizard.compatibility_loaded("4.2.1", Ok(ids(&["web", "h2", "lombok"])));
        wizard
    }

    fn search(wizard: &mut Wizard, text: &str) {
        press(wizard, &[KeyCode::Char('/')]);
        type_text(wizard, text);
        press(wizard, &[KeyCode::Enter]);
    }

    #[test]
    fn edits_and_validates_text_fields() {
        let mut wizard = wizard();
        // Third field: the artifact ID, whose text is replaced by an invalid one.
        press(&mut wizard, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
        type_text(&mut wizard, " q/");
        press(&mut wizard, &[KeyCode::Enter, KeyCode::End, KeyCode::Enter]);
        assert_eq!(wizard.step, Step::Project);
        assert_eq!(wizard.project.focus, 2);
        assert_eq!(wizard.project.errors[0].field, TextField::ArtifactId);

        press(&mut wizard, &[KeyCode::Enter]);
        press(&mut wizard, &[KeyCode::Backspace; 3]);
        press(&mut wizard, &[KeyCode::Tab]);
        assert!(wizard.is_typing(), "Tab keeps editing in the next field");
        press(&mut wizard, &[KeyCode::Esc, KeyCode::End, KeyCode::Enter]);
        assert_eq!(wizard.step, Step::Options);
        assert_eq!(wizard.config.artifact_id, "demo");
    }

    #[test]
    fn escape_discards_the_edition() {
        let mut wizard = wizard();
        press(
            &mut wizard,
            &[KeyCode::Enter, KeyCode::Char('x'), KeyCode::Esc],
        );
        assert_eq!(wizard.config.name, "demo");
    }

    #[test]
    fn chooses_options_from_the_list_or_inline() {
        let mut wizard = wizard();
        press(&mut wizard, &[KeyCode::End, KeyCode::Enter]);
        press(
            &mut wizard,
            &[KeyCode::Enter, KeyCode::Home, KeyCode::Enter],
        );
        assert_eq!(wizard.config.boot_version, "4.2.2-SNAPSHOT");
        press(&mut wizard, &[KeyCode::Left]);
        assert_eq!(wizard.config.boot_version, "4.0.11", "wraps around");
        press(&mut wizard, &[KeyCode::Right]);
        assert_eq!(wizard.config.boot_version, "4.2.2-SNAPSHOT");
    }

    #[test]
    fn selects_dependencies_by_id_and_refuses_incompatible_ones() {
        let mut wizard = at_dependencies();
        search(&mut wizard, "spring mvc");
        press(&mut wizard, &[KeyCode::Char(' ')]);
        assert_eq!(wizard.config.dependencies, ["web"]);

        press(&mut wizard, &[KeyCode::Char('/'), KeyCode::Esc]);
        search(&mut wizard, "okta");
        press(&mut wizard, &[KeyCode::Char(' ')]);
        assert_eq!(wizard.config.dependencies, ["web"]);
        assert!(matches!(&wizard.notice, Some(Notice::Error(text)) if text.contains(">=4.0.0")));

        press(&mut wizard, &[KeyCode::Char('/'), KeyCode::Esc]);
        search(&mut wizard, "spring mvc");
        press(&mut wizard, &[KeyCode::Char(' ')]);
        assert!(wizard.config.dependencies.is_empty());
    }

    #[test]
    fn search_without_results_is_harmless() {
        let mut wizard = at_dependencies();
        search(&mut wizard, "zzz");
        press(
            &mut wizard,
            &[
                KeyCode::Down,
                KeyCode::Char(' '),
                KeyCode::Tab,
                KeyCode::BackTab,
            ],
        );
        assert!(wizard.config.dependencies.is_empty());
    }

    #[test]
    fn changing_the_boot_version_drops_incompatible_dependencies() {
        let mut wizard = at_dependencies();
        wizard.config.dependencies = vec!["h2".into(), "web".into()];
        press(&mut wizard, &[KeyCode::Esc, KeyCode::Home, KeyCode::Right]);
        let version = wizard.config.boot_version.clone();
        press(&mut wizard, &[KeyCode::End, KeyCode::Enter]);

        wizard.compatibility_loaded("4.2.1", Ok(ids(&[])));
        assert!(
            wizard.is_checking_compatibility(),
            "stale answer is ignored"
        );
        press(&mut wizard, &[KeyCode::Enter]);
        assert_eq!(wizard.step, Step::Dependencies, "waits for the answer");

        wizard.compatibility_loaded(&version, Ok(ids(&["web"])));
        assert_eq!(wizard.config.dependencies, ["web"]);
        assert!(matches!(&wizard.notice, Some(Notice::Info(text)) if text.contains("H2")));
    }

    #[test]
    fn unknown_compatibility_does_not_block_the_user() {
        let mut wizard = at_dependencies();
        wizard.compatibility = None;
        wizard.request_compatibility();
        wizard.compatibility_loaded("4.2.1", Err(Error::Cancelled));
        assert_eq!(wizard.support("okta"), Support::Unknown);
        press(&mut wizard, &[KeyCode::Enter]);
        assert_eq!(wizard.step, Step::Review);
    }

    #[test]
    fn refresh_replaces_choices_no_longer_offered() {
        let mut wizard = at_dependencies();
        wizard.config.boot_version = "3.0.0".into();
        wizard.config.dependencies = vec!["gone".into(), "web".into()];
        assert_eq!(
            press(&mut wizard, &[KeyCode::Char('r')]),
            Some(Command::LoadMetadata)
        );
        let command = wizard.metadata_refreshed(Ok(Box::new(metadata())));
        assert_eq!(wizard.config.boot_version, "4.2.1");
        assert_eq!(wizard.config.dependencies, ["web"]);
        assert!(matches!(command, Some(Command::LoadCompatibility { .. })));
    }

    #[test]
    fn failed_refresh_keeps_the_configuration() {
        let mut wizard = wizard();
        press(&mut wizard, &[KeyCode::Char('r')]);
        wizard.metadata_refreshed(Err(Error::Cancelled));
        assert!(!wizard.refreshing);
        assert_eq!(wizard.config.boot_version, "4.2.1");
        assert!(matches!(wizard.notice, Some(Notice::Error(_))));
    }

    #[test]
    fn generates_after_review_and_recovers_from_failure() {
        let workspace = TempDir::new().unwrap();
        let mut wizard = at_dependencies();
        wizard.config.output_dir = workspace.path().display().to_string();
        let command = press(&mut wizard, &[KeyCode::Enter, KeyCode::Enter]);
        let Some(Command::Generate(job)) = command else {
            panic!("unexpected {command:?}");
        };
        assert_eq!(job.destination, workspace.path().join("demo"));

        assert_eq!(
            press(&mut wizard, &[KeyCode::Esc]),
            Some(Command::CancelGeneration)
        );
        assert_eq!(press(&mut wizard, &[KeyCode::Esc]), None);
        wizard.generation_finished(Err(Error::Cancelled));
        assert_eq!(wizard.step, Step::Review);

        wizard.generation_finished(Ok(job.destination.clone()));
        assert_eq!(wizard.step, Step::Done(job.destination));
        assert_eq!(press(&mut wizard, &[KeyCode::Enter]), Some(Command::Quit));
    }

    #[test]
    fn existing_destination_is_reported_before_any_request() {
        let workspace = TempDir::new().unwrap();
        std::fs::create_dir(workspace.path().join("demo")).unwrap();
        let mut wizard = at_dependencies();
        wizard.config.output_dir = workspace.path().display().to_string();
        assert_eq!(press(&mut wizard, &[KeyCode::Enter, KeyCode::Enter]), None);
        assert_eq!(wizard.step, Step::Review);
        assert!(matches!(wizard.notice, Some(Notice::Error(_))));
    }

    #[test]
    fn escape_walks_back_through_the_steps() {
        let mut wizard = at_dependencies();
        press(&mut wizard, &[KeyCode::Enter]);
        assert_eq!(wizard.step, Step::Review);
        for expected in [
            Step::Dependencies,
            Step::Options,
            Step::Project,
            Step::Project,
        ] {
            press(&mut wizard, &[KeyCode::Esc]);
            assert_eq!(wizard.step, expected);
        }
    }
}
