//! The project being created: its settings, their rules and its files on disk.

mod config;
mod extraction;
mod validation;

pub use config::{OptionField, ProjectConfig, TextField};
pub use extraction::{ensure_available, extract_project};
pub use validation::{FieldError, validate};
