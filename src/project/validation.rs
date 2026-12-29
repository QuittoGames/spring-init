//! Rules for the values typed by the user, checked before any request is made.
//!
//! Initializr silently replaces some invalid values (a bad package name, for example),
//! so catching them here avoids generating something different from what was asked.

use crate::project::{ProjectConfig, TextField};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    pub field: TextField,
    pub message: &'static str,
}

pub fn validate(config: &ProjectConfig) -> Vec<FieldError> {
    TextField::ALL
        .into_iter()
        .filter_map(|field| {
            let message = check(field, config.text(field)).err()?;
            Some(FieldError { field, message })
        })
        .collect()
}

fn check(field: TextField, value: &str) -> Result<(), &'static str> {
    if value.chars().any(char::is_control) {
        return Err("Control characters are not allowed");
    }
    if value.trim().is_empty() && field != TextField::Description {
        return Err("This field is required");
    }
    match field {
        TextField::Name | TextField::Description | TextField::OutputDir => Ok(()),
        TextField::GroupId => ensure(
            value.split('.').all(is_group_segment),
            "Use dot-separated names, like com.example",
        ),
        TextField::ArtifactId => {
            ensure(
                is_artifact_id(value),
                "Use letters, digits, '-', '_' or '.', like my-app",
            )?;
            ensure(
                !is_reserved_on_windows(value),
                "This name is reserved by Windows",
            )
        }
        TextField::Version => ensure(
            value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c)),
            "Use letters, digits, '.', '-', '_' or '+'",
        ),
        TextField::PackageName => {
            ensure(
                value.split('.').all(is_java_identifier),
                "Use a valid Java package, like com.example.demo",
            )?;
            ensure(
                !value.split('.').any(|part| JAVA_KEYWORDS.contains(&part)),
                "A Java keyword cannot be part of the package",
            )
        }
    }
}

fn ensure(valid: bool, message: &'static str) -> Result<(), &'static str> {
    if valid { Ok(()) } else { Err(message) }
}

fn is_group_segment(segment: &str) -> bool {
    segment.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
}

/// Also names the project directory, hence no separators and no `.` or `..`.
fn is_artifact_id(value: &str) -> bool {
    value.split('.').all(is_group_segment)
}

fn is_java_identifier(segment: &str) -> bool {
    segment.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && segment != "_"
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_reserved_on_windows(value: &str) -> bool {
    let stem = value.split('.').next().unwrap_or(value).to_uppercase();
    let numbered = |prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|n: &str| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit())
    };
    ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT")
}

const JAVA_KEYWORDS: [&str; 53] = [
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "true",
    "try",
    "void",
    "volatile",
    "while",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_all(field: TextField, valid: &[&str], invalid: &[&str]) {
        for value in valid {
            assert_eq!(check(field, value), Ok(()), "{field:?} {value:?}");
        }
        for value in invalid {
            assert!(check(field, value).is_err(), "{field:?} {value:?}");
        }
    }

    #[test]
    fn group_id() {
        assert_all(
            TextField::GroupId,
            &["com.example", "io.my-org", "demo"],
            &["", "com..example", ".com", "com example", "com/example"],
        );
    }

    #[test]
    fn artifact_id_is_a_safe_directory_name() {
        assert_all(
            TextField::ArtifactId,
            &["demo", "my-app", "app_2", "a.b", "com10", "console"],
            &[
                "", ".", "..", "../x", "a/b", "a\\b", "C:", "a.", "nul", "com1.x",
            ],
        );
    }

    #[test]
    fn package_name() {
        assert_all(
            TextField::PackageName,
            &["com.example.demo", "a_b"],
            &["com.my-app", "com.1demo", "com.new", "com.", "com._"],
        );
    }

    #[test]
    fn version() {
        assert_all(
            TextField::Version,
            &["0.0.1-SNAPSHOT", "1.0+build"],
            &["", "1.0 beta", "1/2"],
        );
    }

    #[test]
    fn only_description_may_be_empty() {
        assert_all(TextField::Description, &["", "Olá, mundo"], &["a\nb"]);
        assert_all(TextField::Name, &["My App"], &["", "  "]);
        assert_all(TextField::OutputDir, &["."], &[""]);
    }
}
