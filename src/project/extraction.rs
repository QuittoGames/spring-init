//! Puts the generated archive on disk, entirely or not at all.

use std::fs::{self, File};
use std::io::{self, Cursor, Read};
use std::path::Path;
use std::thread;
use std::time::Duration;

use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{Error, Result};

/// Limits against decompression bombs; a generated project stays far below them.
const MAX_ENTRIES: usize = 10_000;
const MAX_EXTRACTED_BYTES: u64 = 256 * 1024 * 1024;

pub fn ensure_available(destination: &Path) -> Result<()> {
    // Unlike `exists`, this also sees broken symbolic links.
    match fs::symlink_metadata(destination) {
        Ok(_) => Err(Error::DestinationExists(destination.to_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::write(destination, e)),
    }
}

/// Extracts into a temporary sibling directory and renames it to `destination` at the end.
///
/// The destination therefore never holds a partial project: on failure or cancellation
/// the temporary directory is removed when it goes out of scope.
pub fn extract_project(
    archive: &[u8],
    destination: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(archive)).map_err(archive_error)?;
    if archive.is_empty() {
        return Err(Error::InvalidArchive("it is empty".into()));
    }
    if archive.len() > MAX_ENTRIES {
        return Err(Error::InvalidArchive("it has too many files".into()));
    }
    ensure_available(destination)?;

    // Same directory, so that the final rename does not cross file systems.
    let parent = destination.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| Error::write(parent, e))?;
    let staging = tempfile::Builder::new()
        .prefix(".spring-init-")
        .tempdir_in(parent)
        .map_err(|e| Error::write(parent, e))?;

    // Not the temporary directory itself: that one is private to the user on Unix.
    let project = staging.path().join("project");
    fs::create_dir(&project).map_err(|e| Error::write(&project, e))?;
    extract_entries(&mut archive, &project, &is_cancelled)?;

    if is_cancelled() {
        return Err(Error::Cancelled);
    }
    ensure_available(destination)?;
    rename(&project, destination).map_err(|e| Error::write(destination, e))
}

fn extract_entries(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    root: &Path,
    is_cancelled: &impl Fn() -> bool,
) -> Result<()> {
    let mut remaining = MAX_EXTRACTED_BYTES;
    for index in 0..archive.len() {
        if is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut entry = archive.by_index(index).map_err(archive_error)?;
        let unsafe_entry =
            || Error::UnsafeArchiveEntry(String::from_utf8_lossy(entry.name_raw()).into_owned());

        // `enclosed_name` refuses any `..` that leaves the root, but it silently turns an
        // absolute path into a relative one, so those are refused here.
        let relative = entry.enclosed_name().ok_or_else(unsafe_entry)?;
        if is_absolute(entry.name_raw()) || entry.is_symlink() {
            return Err(unsafe_entry());
        }
        let path = root.join(relative);

        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|e| Error::write(&path, e))?;
            continue;
        }
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory).map_err(|e| Error::write(directory, e))?;
        }
        // `create_new` also refuses two entries that resolve to the same file.
        let mut file = File::create_new(&path).map_err(|e| Error::write(&path, e))?;

        // The declared size may lie, so count what is really read.
        let copied = io::copy(&mut (&mut entry).take(remaining + 1), &mut file)
            .map_err(|e| copy_error(&path, e))?;
        remaining = remaining
            .checked_sub(copied)
            .ok_or_else(|| Error::InvalidArchive("its content is too large".into()))?;

        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            // Keeps the wrapper scripts executable.
            fs::set_permissions(&path, fs::Permissions::from_mode(mode & 0o777))
                .map_err(|e| Error::write(&path, e))?;
        }
    }
    Ok(())
}

/// Unix root, Windows root or drive letter, whatever the platform running.
fn is_absolute(name: &[u8]) -> bool {
    matches!(name, [b'/' | b'\\', ..] | [_, b':', ..])
}

/// `io::copy` mixes both sides: corrupt data comes from the archive, the rest from the disk.
fn copy_error(path: &Path, error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::InvalidData
        | io::ErrorKind::InvalidInput
        | io::ErrorKind::UnexpectedEof
        | io::ErrorKind::Other => Error::InvalidArchive(error.to_string()),
        _ => Error::write(path, error),
    }
}

fn archive_error(error: ZipError) -> Error {
    Error::InvalidArchive(error.to_string())
}

/// On Windows, antivirus software may briefly hold files that were just written.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    const ATTEMPTS: u32 = 10;
    for _ in 1..ATTEMPTS {
        match fs::rename(from, to) {
            Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
    fs::rename(from, to)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::Write;

    use tempfile::TempDir;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in entries {
            let options = SimpleFileOptions::default().unix_permissions(0o755);
            writer.start_file(*name, options).unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn assert_nothing_left(workspace: &TempDir) {
        let left: Vec<_> = fs::read_dir(workspace.path()).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn extracts_nested_files_and_creates_parents() {
        let workspace = TempDir::new().unwrap();
        let destination = workspace.path().join("new/demo");
        let archive = zip(&[
            ("pom.xml", "<project/>"),
            ("src/main/App.java", "class App {}"),
        ]);

        extract_project(&archive, &destination, || false).unwrap();

        let read = |path| fs::read_to_string(destination.join(path)).unwrap();
        assert_eq!(read("pom.xml"), "<project/>");
        assert_eq!(read("src/main/App.java"), "class App {}");
        let siblings = fs::read_dir(workspace.path().join("new")).unwrap().count();
        assert_eq!(siblings, 1, "the temporary directory must be gone");
    }

    #[cfg(unix)]
    #[test]
    fn keeps_wrapper_scripts_executable() {
        use std::os::unix::fs::PermissionsExt;
        let workspace = TempDir::new().unwrap();
        let destination = workspace.path().join("demo");
        extract_project(&zip(&[("mvnw", "#!/bin/sh")]), &destination, || false).unwrap();
        let mode = fs::metadata(destination.join("mvnw"))
            .unwrap()
            .permissions();
        assert_eq!(mode.mode() & 0o777, 0o755);
    }

    #[test]
    fn rejects_paths_that_leave_the_destination() {
        for name in [
            "../evil.txt",
            "a/../../evil.txt",
            "/evil.txt",
            "C:/evil.txt",
            "..\\evil.txt",
        ] {
            // A Unix file name may legitimately contain a backslash.
            if cfg!(unix) && name.contains('\\') {
                continue;
            }
            let outer = TempDir::new().unwrap();
            let workspace = TempDir::new_in(outer.path()).unwrap();
            let archive = zip(&[("ok.txt", "ok"), (name, "evil")]);

            let result = extract_project(&archive, &workspace.path().join("demo"), || false);

            assert!(
                matches!(result, Err(Error::UnsafeArchiveEntry(_))),
                "{name}: {result:?}"
            );
            assert_nothing_left(&workspace);
            assert_eq!(fs::read_dir(outer.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn rejects_symbolic_links() {
        let workspace = TempDir::new().unwrap();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .add_symlink("link", "/etc", SimpleFileOptions::default())
            .unwrap();
        let archive = writer.finish().unwrap().into_inner();
        let result = extract_project(&archive, &workspace.path().join("demo"), || false);
        assert!(matches!(result, Err(Error::UnsafeArchiveEntry(_))));
        assert_nothing_left(&workspace);
    }

    #[test]
    fn never_touches_an_existing_destination() {
        let workspace = TempDir::new().unwrap();
        let destination = workspace.path().join("demo");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("pom.xml"), "mine").unwrap();

        let result = extract_project(&zip(&[("pom.xml", "new")]), &destination, || false);

        assert!(matches!(result, Err(Error::DestinationExists(_))));
        assert_eq!(
            fs::read_to_string(destination.join("pom.xml")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn rejects_invalid_archives() {
        let workspace = TempDir::new().unwrap();
        let destination = workspace.path().join("demo");
        let full = zip(&[("pom.xml", "content")]);
        for bytes in [
            b"<html>".as_slice(),
            &[],
            &full[..full.len() / 2],
            &zip(&[]),
        ] {
            let result = extract_project(bytes, &destination, || false);
            assert!(matches!(result, Err(Error::InvalidArchive(_))));
        }
        assert_nothing_left(&workspace);
    }

    #[test]
    fn corrupted_content_leaves_nothing_behind() {
        let workspace = TempDir::new().unwrap();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let stored =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, content) in [("a.txt", "fine"), ("b.txt", "PAYLOAD")] {
            writer.start_file(name, stored).unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        let mut archive = writer.finish().unwrap().into_inner();
        let position = archive
            .windows(7)
            .position(|window| window == b"PAYLOAD")
            .unwrap();
        archive[position] = b'X';

        let result = extract_project(&archive, &workspace.path().join("demo"), || false);

        assert!(
            matches!(result, Err(Error::InvalidArchive(_))),
            "{result:?}"
        );
        assert_nothing_left(&workspace);
    }

    #[test]
    fn cancelling_midway_leaves_nothing_behind() {
        let workspace = TempDir::new().unwrap();
        let checks = Cell::new(0);
        let cancel_on_second_entry = || {
            checks.set(checks.get() + 1);
            checks.get() > 1
        };
        let result = extract_project(
            &zip(&[("a.txt", "a"), ("b.txt", "b")]),
            &workspace.path().join("demo"),
            cancel_on_second_entry,
        );
        assert!(matches!(result, Err(Error::Cancelled)));
        assert_nothing_left(&workspace);
    }
}
