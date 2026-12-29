//! The settings collected by the wizard.

use std::path::{Path, PathBuf};

use crate::initializr::Metadata;

/// Settings typed by the user, in the order they are presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextField {
    Name,
    GroupId,
    ArtifactId,
    Version,
    Description,
    PackageName,
    OutputDir,
}

impl TextField {
    pub const ALL: [Self; 7] = [
        Self::Name,
        Self::GroupId,
        Self::ArtifactId,
        Self::Version,
        Self::Description,
        Self::PackageName,
        Self::OutputDir,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Project Name",
            Self::GroupId => "Group ID",
            Self::ArtifactId => "Artifact ID",
            Self::Version => "Version",
            Self::Description => "Description",
            Self::PackageName => "Package Name",
            Self::OutputDir => "Create in",
        }
    }
}

/// Settings chosen among the options offered by the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionField {
    BootVersion,
    JavaVersion,
    Language,
    ProjectType,
    Packaging,
    ConfigFormat,
}

impl OptionField {
    pub const ALL: [Self; 6] = [
        Self::BootVersion,
        Self::JavaVersion,
        Self::Language,
        Self::ProjectType,
        Self::Packaging,
        Self::ConfigFormat,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::BootVersion => "Spring Boot",
            Self::JavaVersion => "Java",
            Self::Language => "Language",
            Self::ProjectType => "Build System",
            Self::Packaging => "Packaging",
            Self::ConfigFormat => "Config Format",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    pub name: String,
    pub group_id: String,
    pub artifact_id: String,
    pub version: String,
    pub description: String,
    pub package_name: String,
    /// Directory that will contain the project directory.
    pub output_dir: String,

    // Identifiers taken from the metadata, never display names.
    pub boot_version: String,
    pub java_version: String,
    pub language: String,
    pub project_type: String,
    pub packaging: String,
    /// Empty when the service does not support this option.
    pub config_format: String,
    /// In selection order.
    pub dependencies: Vec<String>,
}

impl ProjectConfig {
    pub fn from_metadata(metadata: &Metadata, output_dir: String) -> Self {
        let option = |field| metadata.default_choice(field).to_owned();
        let group_id = metadata.group_id.default.clone();
        let artifact_id = metadata.artifact_id.default.clone();
        let or_else = |value: &str, fallback: String| {
            if value.is_empty() {
                fallback
            } else {
                value.to_owned()
            }
        };
        Self {
            name: or_else(&metadata.name.default, artifact_id.clone()),
            package_name: or_else(
                &metadata.package_name.default,
                derived_package(&group_id, &artifact_id),
            ),
            group_id,
            artifact_id,
            version: metadata.version.default.clone(),
            description: metadata.description.default.clone(),
            output_dir,
            boot_version: option(OptionField::BootVersion),
            java_version: option(OptionField::JavaVersion),
            language: option(OptionField::Language),
            project_type: option(OptionField::ProjectType),
            packaging: option(OptionField::Packaging),
            config_format: option(OptionField::ConfigFormat),
            dependencies: Vec::new(),
        }
    }

    pub fn text(&self, field: TextField) -> &str {
        match field {
            TextField::Name => &self.name,
            TextField::GroupId => &self.group_id,
            TextField::ArtifactId => &self.artifact_id,
            TextField::Version => &self.version,
            TextField::Description => &self.description,
            TextField::PackageName => &self.package_name,
            TextField::OutputDir => &self.output_dir,
        }
    }

    /// Name and package keep following group and artifact until they are customized.
    pub fn set_text(&mut self, field: TextField, value: String) {
        let name_follows = self.name == self.artifact_id;
        let package_follows =
            self.package_name == derived_package(&self.group_id, &self.artifact_id);

        match field {
            TextField::Name => self.name = value,
            TextField::GroupId => self.group_id = value,
            TextField::ArtifactId => self.artifact_id = value,
            TextField::Version => self.version = value,
            TextField::Description => self.description = value,
            TextField::PackageName => self.package_name = value,
            TextField::OutputDir => self.output_dir = value,
        }

        if field == TextField::ArtifactId && name_follows {
            self.name.clone_from(&self.artifact_id);
        }
        if matches!(field, TextField::GroupId | TextField::ArtifactId) && package_follows {
            self.package_name = derived_package(&self.group_id, &self.artifact_id);
        }
    }

    pub fn option(&self, field: OptionField) -> &str {
        match field {
            OptionField::BootVersion => &self.boot_version,
            OptionField::JavaVersion => &self.java_version,
            OptionField::Language => &self.language,
            OptionField::ProjectType => &self.project_type,
            OptionField::Packaging => &self.packaging,
            OptionField::ConfigFormat => &self.config_format,
        }
    }

    pub fn set_option(&mut self, field: OptionField, id: String) {
        match field {
            OptionField::BootVersion => self.boot_version = id,
            OptionField::JavaVersion => self.java_version = id,
            OptionField::Language => self.language = id,
            OptionField::ProjectType => self.project_type = id,
            OptionField::Packaging => self.packaging = id,
            OptionField::ConfigFormat => self.config_format = id,
        }
    }

    /// Absolute path of the project directory.
    pub fn destination(&self) -> PathBuf {
        let path = expand_home(&self.output_dir).join(&self.artifact_id);
        // Fails only for an empty path or without a current directory; the path still works.
        std::path::absolute(&path).unwrap_or(path)
    }
}

/// The shell expands `~`, but nobody does it for text typed inside the wizard.
fn expand_home(directory: &str) -> PathBuf {
    let path = Path::new(directory);
    match (path.strip_prefix("~"), std::env::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_owned(),
    }
}

/// `com.example` + `my-app` gives `com.example.my_app`.
fn derived_package(group_id: &str, artifact_id: &str) -> String {
    format!("{group_id}.{artifact_id}")
        .split('.')
        .map(|segment| {
            let mut name = segment.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            if name.starts_with(|c: char| c.is_ascii_digit()) {
                name.insert(0, '_');
            }
            name
        })
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::initializr::METADATA_FIXTURE;

    fn config() -> ProjectConfig {
        let metadata = Metadata::parse(METADATA_FIXTURE.as_bytes()).unwrap();
        ProjectConfig::from_metadata(&metadata, "out".into())
    }

    #[test]
    fn starts_with_service_defaults() {
        let config = config();
        assert_eq!(config.name, "demo");
        assert_eq!(config.package_name, "com.example.demo");
        assert_eq!(config.boot_version, "4.2.1");
        assert!(config.dependencies.is_empty());
    }

    #[test]
    fn name_and_package_follow_group_and_artifact() {
        let mut config = config();
        config.set_text(TextField::ArtifactId, "my-app".into());
        config.set_text(TextField::GroupId, "dev.acme".into());
        assert_eq!(config.name, "my-app");
        assert_eq!(config.package_name, "dev.acme.my_app");
    }

    #[test]
    fn customized_name_and_package_are_kept() {
        let mut config = config();
        config.set_text(TextField::Name, "Shop".into());
        config.set_text(TextField::PackageName, "dev.shop".into());
        config.set_text(TextField::ArtifactId, "my-app".into());
        assert_eq!(config.name, "Shop");
        assert_eq!(config.package_name, "dev.shop");
    }

    #[test]
    fn destination_is_absolute_and_named_after_the_artifact() {
        let destination = config().destination();
        assert!(destination.is_absolute());
        assert!(destination.ends_with("out/demo"));
    }

    #[test]
    fn home_shortcut_is_expanded() {
        let mut config = config();
        config.output_dir = "~/code".into();
        let home = std::env::home_dir().unwrap();
        assert_eq!(config.destination(), home.join("code").join("demo"));
    }
}
