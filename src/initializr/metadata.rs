//! Typed view of the capabilities document served at the root of Spring Initializr.

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::project::OptionField;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    #[serde(rename = "type")]
    project_type: SingleSelect,
    boot_version: SingleSelect,
    java_version: SingleSelect,
    language: SingleSelect,
    packaging: SingleSelect,
    /// Missing on Initializr instances older than this capability.
    #[serde(default)]
    configuration_file_format: SingleSelect,
    dependencies: DependencyCatalog,

    #[serde(default)]
    pub name: TextDefault,
    #[serde(default)]
    pub group_id: TextDefault,
    #[serde(default)]
    pub artifact_id: TextDefault,
    #[serde(default)]
    pub version: TextDefault,
    #[serde(default)]
    pub description: TextDefault,
    #[serde(default)]
    pub package_name: TextDefault,
}

/// Default of a free-text parameter; empty when the service does not offer one.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TextDefault {
    #[serde(default)]
    pub default: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct SingleSelect {
    default: Option<String>,
    #[serde(default)]
    values: Vec<Choice>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    /// Only project types have one: the path that generates them.
    action: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct DependencyCatalog {
    values: Vec<DependencyGroup>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DependencyGroup {
    pub name: String,
    #[serde(default)]
    pub values: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    version_range: Option<String>,
}

impl Metadata {
    pub fn parse(json: &[u8]) -> Result<Self> {
        let mut metadata: Self =
            serde_json::from_slice(json).map_err(|e| Error::InvalidMetadata(e.to_string()))?;

        // Types such as `maven-build` return a lone build file, not a project to extract.
        metadata
            .project_type
            .values
            .retain(|choice| choice.archive_action().is_some());

        for field in OptionField::ALL {
            if field != OptionField::ConfigFormat && metadata.choices(field).is_empty() {
                return Err(Error::InvalidMetadata(format!(
                    "no options for \"{}\"",
                    field.label()
                )));
            }
        }
        Ok(metadata)
    }

    fn select(&self, field: OptionField) -> &SingleSelect {
        match field {
            OptionField::BootVersion => &self.boot_version,
            OptionField::JavaVersion => &self.java_version,
            OptionField::Language => &self.language,
            OptionField::ProjectType => &self.project_type,
            OptionField::Packaging => &self.packaging,
            OptionField::ConfigFormat => &self.configuration_file_format,
        }
    }

    pub fn choices(&self, field: OptionField) -> &[Choice] {
        &self.select(field).values
    }

    /// The service's default when it is really offered, otherwise the first option.
    /// Empty only for an option the service does not support.
    pub fn default_choice(&self, field: OptionField) -> &str {
        let select = self.select(field);
        select
            .values
            .iter()
            .find(|choice| Some(&choice.id) == select.default.as_ref())
            .or(select.values.first())
            .map_or("", |choice| &choice.id)
    }

    /// Display name of an option, falling back to its identifier.
    pub fn choice_name<'a>(&'a self, field: OptionField, id: &'a str) -> &'a str {
        self.choices(field)
            .iter()
            .find(|choice| choice.id == id)
            .map_or(id, |choice| &choice.name)
    }

    pub fn generation_path(&self, project_type: &str) -> Option<&str> {
        self.project_type
            .values
            .iter()
            .find(|choice| choice.id == project_type)?
            .archive_action()
    }

    pub fn dependency_groups(&self) -> &[DependencyGroup] {
        &self.dependencies.values
    }

    pub fn dependency(&self, id: &str) -> Option<&Dependency> {
        self.dependency_groups()
            .iter()
            .flat_map(|group| &group.values)
            .find(|dependency| dependency.id == id)
    }
}

impl Choice {
    fn archive_action(&self) -> Option<&str> {
        self.action
            .as_deref()
            .filter(|action| action.starts_with('/') && action.ends_with(".zip"))
    }
}

impl Dependency {
    /// `query` must already be lowercase. Every word has to appear somewhere.
    pub fn matches(&self, query: &str) -> bool {
        let haystack = format!("{}\n{}\n{}", self.name, self.id, self.description).to_lowercase();
        query.split_whitespace().all(|word| haystack.contains(word))
    }

    /// Readable form of the range: `[4.0.0,4.2.0-M1)` becomes `>=4.0.0 and <4.2.0-M1`.
    pub fn required_boot_version(&self) -> Option<String> {
        let range = self.version_range.as_deref()?;
        let Some((lower, upper)) = range.split_once(',') else {
            return Some(format!(">={range}"));
        };
        let lower_operator = if lower.starts_with('(') { ">" } else { ">=" };
        let upper_operator = if upper.ends_with(')') { "<" } else { "<=" };
        Some(format!(
            "{lower_operator}{} and {upper_operator}{}",
            lower.trim_start_matches(['[', '(']).trim(),
            upper.trim_end_matches([']', ')']).trim(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::initializr::METADATA_FIXTURE;

    fn fixture() -> Metadata {
        Metadata::parse(METADATA_FIXTURE.as_bytes()).unwrap()
    }

    fn parse_modified(change: impl FnOnce(&mut Value)) -> Result<Metadata> {
        let mut json: Value = serde_json::from_str(METADATA_FIXTURE).unwrap();
        change(&mut json);
        Metadata::parse(json.to_string().as_bytes())
    }

    #[test]
    fn reads_options_and_defaults() {
        let metadata = fixture();
        assert_eq!(metadata.default_choice(OptionField::BootVersion), "4.2.1");
        assert_eq!(metadata.default_choice(OptionField::JavaVersion), "17");
        assert_eq!(metadata.group_id.default, "com.example");
        assert_eq!(metadata.name.default, "", "the live service omits it");
        assert_eq!(
            metadata.choice_name(OptionField::ConfigFormat, "yaml"),
            "YAML"
        );
    }

    #[test]
    fn offers_only_types_that_generate_an_archive() {
        let metadata = fixture();
        let ids: Vec<_> = metadata
            .choices(OptionField::ProjectType)
            .iter()
            .map(|choice| choice.id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["gradle-project", "gradle-project-kotlin", "maven-project"]
        );
        assert_eq!(
            metadata.generation_path("maven-project"),
            Some("/starter.zip")
        );
        assert_eq!(metadata.generation_path("maven-build"), None);
    }

    #[test]
    fn reads_dependencies_by_category() {
        let metadata = fixture();
        let group = &metadata.dependency_groups()[0];
        assert_eq!(group.name, "Developer Tools");
        assert!(group.values.iter().any(|d| d.id == "lombok"));
        assert!(metadata.dependency("web").is_some());
        assert!(metadata.dependency("nope").is_none());
    }

    #[test]
    fn describes_version_ranges() {
        let mut dependency = fixture().dependency("okta").unwrap().clone();
        assert_eq!(
            dependency.required_boot_version().unwrap(),
            ">=4.0.0 and <4.2.0-M1"
        );
        dependency.version_range = Some("(4.0.0,4.1.0]".into());
        assert_eq!(
            dependency.required_boot_version().unwrap(),
            ">4.0.0 and <=4.1.0"
        );
        dependency.version_range = Some("4.1.0".into());
        assert_eq!(dependency.required_boot_version().unwrap(), ">=4.1.0");
    }

    #[test]
    fn searches_name_id_and_description() {
        let metadata = fixture();
        let lombok = metadata.dependency("lombok").unwrap();
        assert!(lombok.matches("lomb"));
        assert!(lombok.matches("boilerplate java"));
        assert!(!lombok.matches("lombok postgres"));
        assert!(metadata.dependency("data-jpa").unwrap().matches("data-jpa"));
    }

    #[test]
    fn default_that_is_not_offered_falls_back_to_first_option() {
        let metadata = parse_modified(|json| json["bootVersion"]["default"] = json!("9.9.9"));
        assert_eq!(
            metadata.unwrap().default_choice(OptionField::BootVersion),
            "4.2.2-SNAPSHOT"
        );
    }

    #[test]
    fn configuration_format_is_optional() {
        let metadata = parse_modified(|json| {
            json.as_object_mut()
                .unwrap()
                .remove("configurationFileFormat");
        });
        assert_eq!(
            metadata.unwrap().default_choice(OptionField::ConfigFormat),
            ""
        );
    }

    #[test]
    fn rejects_unusable_metadata() {
        let without_versions = parse_modified(|json| json["bootVersion"]["values"] = json!([]));
        assert!(matches!(without_versions, Err(Error::InvalidMetadata(_))));
        assert!(matches!(
            Metadata::parse(b"<html>maintenance</html>"),
            Err(Error::InvalidMetadata(_))
        ));
    }
}
