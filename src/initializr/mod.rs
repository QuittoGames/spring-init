//! Everything that knows how Spring Initializr speaks.

mod client;
mod generation;
mod metadata;

pub use client::InitializrClient;
pub use generation::GenerationRequest;
pub use metadata::{Dependency, Metadata};

#[cfg(test)]
pub const METADATA_FIXTURE: &str = include_str!("../../tests/fixtures/metadata.json");
