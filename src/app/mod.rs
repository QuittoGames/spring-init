//! Runs the application: feeds events to the state and executes the commands it asks for.

mod events;
mod input;
mod state;
mod wizard;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::Context;
use crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use events::{AppEvent, Command, GenerationJob};
pub use input::TextInput;
pub use state::{App, Phase};
pub use wizard::{Notice, ProjectForm, ReviewItem, Step, Support, Wizard};

use crate::error::{Error, Result};
use crate::initializr::InitializrClient;
use crate::project::{ensure_available, extract_project};
use crate::tui;

/// Longest wait for a key before checking network results and moving the spinner.
const TICK: Duration = Duration::from_millis(100);

/// Returns the path of the created project, if any.
pub fn run(
    terminal: &mut DefaultTerminal,
    runtime: &Handle,
    client: InitializrClient,
    output_dir: String,
) -> anyhow::Result<Option<PathBuf>> {
    let (sender, receiver) = mpsc::channel();
    let mut executor = Executor {
        runtime,
        client,
        sender,
        generation: None,
    };
    let mut app = App::new(output_dir);
    executor.execute(Command::LoadMetadata);

    loop {
        while let Ok(event) = receiver.try_recv() {
            if let Some(command) = app.handle_event(event) {
                executor.execute(command);
            }
        }
        terminal
            .draw(|frame| tui::draw(frame, &app))
            .context("Could not draw on the terminal")?;

        app.tick();
        if !event::poll(TICK).context("Could not read the keyboard")? {
            continue;
        }
        if let Event::Key(key) = event::read().context("Could not read the keyboard")?
            && key.kind != KeyEventKind::Release
        {
            match app.handle_key(key) {
                Some(Command::Quit) => break,
                Some(command) => executor.execute(command),
                None => {}
            }
        }
    }

    // A project finished in the last instant exists and has to be reported.
    executor.stop_generation();
    while let Ok(event) = receiver.try_recv() {
        app.handle_event(event);
    }
    Ok(app.created_project().cloned())
}

struct Executor<'a> {
    runtime: &'a Handle,
    client: InitializrClient,
    sender: mpsc::Sender<AppEvent>,
    generation: Option<Generation>,
}

struct Generation {
    cancel: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Executor<'_> {
    /// Never blocks: results come back through the event channel.
    fn execute(&mut self, command: Command) {
        let client = self.client.clone();
        let sender = self.sender.clone();
        // Sending fails only after the main loop ended, when nobody needs the result.
        match command {
            Command::LoadMetadata => {
                self.runtime.spawn(async move {
                    let result = client.metadata().await.map(Box::new);
                    let _ = sender.send(AppEvent::MetadataLoaded(result));
                });
            }
            Command::LoadCompatibility { boot_version } => {
                self.runtime.spawn(async move {
                    let result = client.compatible_dependencies(&boot_version).await;
                    let _ = sender.send(AppEvent::CompatibilityLoaded {
                        boot_version,
                        result,
                    });
                });
            }
            Command::Generate(job) => {
                let (cancel, cancelled) = watch::channel(false);
                let task = self.runtime.spawn(async move {
                    let result = generate(&client, job, cancelled).await;
                    let _ = sender.send(AppEvent::GenerationFinished(result));
                });
                self.generation = Some(Generation { cancel, task });
            }
            Command::CancelGeneration => {
                if let Some(generation) = &self.generation {
                    generation.cancel.send_replace(true);
                }
            }
            Command::Quit => {}
        }
    }

    /// Waits for the task, so that it removes its temporary files before the program ends.
    fn stop_generation(&mut self) {
        if let Some(generation) = self.generation.take() {
            generation.cancel.send_replace(true);
            // A failed task has nothing left to report.
            let _ = self.runtime.block_on(generation.task);
        }
    }
}

async fn generate(
    client: &InitializrClient,
    job: GenerationJob,
    mut cancelled: watch::Receiver<bool>,
) -> Result<PathBuf> {
    ensure_available(&job.destination)?;
    let archive = tokio::select! {
        archive = client.generate(&job.request) => archive?,
        _ = cancelled.wait_for(|cancelled| *cancelled) => return Err(Error::Cancelled),
    };
    tokio::task::spawn_blocking(move || {
        extract_project(&archive, &job.destination, || *cancelled.borrow())?;
        Ok(job.destination)
    })
    .await
    .map_err(|e| Error::Internal(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Cursor, Write};

    use tempfile::TempDir;
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};
    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;
    use crate::initializr::GenerationRequest;

    fn archive() -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file("pom.xml", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"<project/>").unwrap();
        writer.finish().unwrap().into_inner()
    }

    async fn run_generation(
        response: ResponseTemplate,
        workspace: &TempDir,
        cancelled: bool,
    ) -> Result<PathBuf> {
        let server = MockServer::start().await;
        Mock::given(path("/starter.zip"))
            .respond_with(response)
            .mount(&server)
            .await;
        let client = InitializrClient::with_base_url(&server.uri()).unwrap();
        let job = GenerationJob {
            request: GenerationRequest {
                path: "/starter.zip".into(),
                params: Vec::new(),
            },
            destination: workspace.path().join("demo"),
        };
        let (_cancel, receiver) = watch::channel(cancelled);
        generate(&client, job, receiver).await
    }

    #[tokio::test]
    async fn downloads_and_extracts() {
        let workspace = TempDir::new().unwrap();
        let response = ResponseTemplate::new(200).set_body_bytes(archive());
        let created = run_generation(response, &workspace, false).await.unwrap();
        assert_eq!(
            fs::read_to_string(created.join("pom.xml")).unwrap(),
            "<project/>"
        );
    }

    #[tokio::test]
    async fn failures_do_not_touch_the_disk() {
        let workspace = TempDir::new().unwrap();
        let rejected = run_generation(ResponseTemplate::new(400), &workspace, false).await;
        assert!(matches!(rejected, Err(Error::Http { status: 400, .. })));

        let html = ResponseTemplate::new(200).set_body_string("<html>");
        let invalid = run_generation(html, &workspace, false).await;
        assert!(matches!(invalid, Err(Error::InvalidArchive(_))));

        let slow = ResponseTemplate::new(200)
            .set_body_bytes(archive())
            .set_delay(Duration::from_secs(30));
        let cancelled = run_generation(slow, &workspace, true).await;
        assert!(matches!(cancelled, Err(Error::Cancelled)));

        assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 0);
    }
}
