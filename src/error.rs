//! Every failure the application can report, worded for the person at the terminal.

use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Could not connect to {url}. Check your internet connection or proxy and try again.")]
    Connection {
        url: String,
        #[source]
        source: reqwest::Error,
    },

    #[error("Spring Initializr took too long to answer. Try again in a moment.")]
    Timeout(#[source] reqwest::Error),

    #[error("Communication with Spring Initializr failed: {0}")]
    Network(#[source] reqwest::Error),

    #[error("Spring Initializr answered HTTP {status}: {message}")]
    Http { status: u16, message: String },

    #[error("Spring Initializr returned a response larger than {limit_mib} MiB; it was discarded.")]
    ResponseTooLarge { limit_mib: usize },

    #[error("Spring Initializr returned metadata this version cannot use: {0}")]
    InvalidMetadata(String),

    #[error("The generated file is not a valid ZIP archive: {0}")]
    InvalidArchive(String),

    #[error("The archive has an unsafe entry ({0}); nothing was extracted.")]
    UnsafeArchiveEntry(String),

    #[error("{} already exists. Choose another artifact ID or directory.", .0.display())]
    DestinationExists(PathBuf),

    #[error("Could not write to {}: {source}", .path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("Generation cancelled; no files were left behind.")]
    Cancelled,

    #[error("An internal task stopped unexpectedly: {0}")]
    Internal(String),
}

impl Error {
    pub fn from_request(url: &str, source: reqwest::Error) -> Self {
        // A connect timeout is both; "check your connection" is the useful advice there.
        if source.is_connect() {
            Self::Connection {
                url: url.to_owned(),
                source,
            }
        } else if source.is_timeout() {
            Self::Timeout(source)
        } else {
            Self::Network(source)
        }
    }

    pub fn write(path: &Path, source: io::Error) -> Self {
        Self::Write {
            path: path.to_owned(),
            source,
        }
    }
}
