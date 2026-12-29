//! What reaches the application state and what it asks for in return.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::error::Result;
use crate::initializr::{GenerationRequest, Metadata};

/// Results of background work.
#[derive(Debug)]
pub enum AppEvent {
    MetadataLoaded(Result<Box<Metadata>>),
    CompatibilityLoaded {
        boot_version: String,
        result: Result<BTreeSet<String>>,
    },
    GenerationFinished(Result<PathBuf>),
}

/// Side effects requested by the state, which never performs them itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    LoadMetadata,
    LoadCompatibility { boot_version: String },
    Generate(GenerationJob),
    CancelGeneration,
    Quit,
}

#[derive(Debug, PartialEq, Eq)]
pub struct GenerationJob {
    pub request: GenerationRequest,
    pub destination: PathBuf,
}
