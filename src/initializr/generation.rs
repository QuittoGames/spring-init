//! Translates a configuration into the request that generates the project.

use crate::error::{Error, Result};
use crate::initializr::Metadata;
use crate::project::ProjectConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationRequest {
    pub path: String,
    pub params: Vec<(&'static str, String)>,
}

impl GenerationRequest {
    pub fn new(config: &ProjectConfig, metadata: &Metadata) -> Result<Self> {
        let path = metadata
            .generation_path(&config.project_type)
            .ok_or_else(|| {
                Error::InvalidMetadata(format!(
                    "project type \"{}\" cannot be generated",
                    config.project_type
                ))
            })?
            .to_owned();

        let mut params = vec![
            ("type", config.project_type.clone()),
            ("bootVersion", config.boot_version.clone()),
            ("javaVersion", config.java_version.clone()),
            ("language", config.language.clone()),
            ("packaging", config.packaging.clone()),
            ("groupId", config.group_id.clone()),
            ("artifactId", config.artifact_id.clone()),
            ("version", config.version.clone()),
            ("name", config.name.clone()),
            ("description", config.description.clone()),
            ("packageName", config.package_name.clone()),
        ];
        if !config.config_format.is_empty() {
            params.push(("configurationFileFormat", config.config_format.clone()));
        }
        if !config.dependencies.is_empty() {
            params.push(("dependencies", config.dependencies.join(",")));
        }
        Ok(Self { path, params })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::initializr::METADATA_FIXTURE;

    fn setup() -> (ProjectConfig, Metadata) {
        let metadata = Metadata::parse(METADATA_FIXTURE.as_bytes()).unwrap();
        let config = ProjectConfig::from_metadata(&metadata, "out".into());
        (config, metadata)
    }

    #[test]
    fn sends_every_selected_parameter() {
        let (mut config, metadata) = setup();
        config.project_type = "maven-project".into();
        config.config_format = "yaml".into();
        config.description = "A & B".into();
        config.dependencies = vec!["web".into(), "data-jpa".into()];

        let request = GenerationRequest::new(&config, &metadata).unwrap();

        assert_eq!(request.path, "/starter.zip");
        assert_eq!(
            request.params,
            [
                ("type", "maven-project"),
                ("bootVersion", "4.2.1"),
                ("javaVersion", "17"),
                ("language", "java"),
                ("packaging", "jar"),
                ("groupId", "com.example"),
                ("artifactId", "demo"),
                ("version", "0.0.1-SNAPSHOT"),
                ("name", "demo"),
                ("description", "A & B"),
                ("packageName", "com.example.demo"),
                ("configurationFileFormat", "yaml"),
                ("dependencies", "web,data-jpa"),
            ]
            .map(|(key, value)| (key, value.to_owned()))
        );
    }

    #[test]
    fn omits_unsupported_or_empty_parameters() {
        let (mut config, metadata) = setup();
        config.config_format.clear();
        let request = GenerationRequest::new(&config, &metadata).unwrap();
        assert!(
            !request
                .params
                .iter()
                .any(|(key, _)| ["dependencies", "configurationFileFormat"].contains(key))
        );
    }

    #[test]
    fn refuses_a_type_that_is_not_a_project() {
        let (mut config, metadata) = setup();
        config.project_type = "maven-build".into();
        assert!(GenerationRequest::new(&config, &metadata).is_err());
    }
}
