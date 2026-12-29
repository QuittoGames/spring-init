//! HTTP access to Spring Initializr.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use reqwest::{Client, RequestBuilder, StatusCode, header};
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::error::{Error, Result};
use crate::initializr::{GenerationRequest, Metadata};

const OFFICIAL_URL: &str = "https://start.spring.io";
const METADATA_MEDIA_TYPE: &str = "application/vnd.initializr.v2.3+json";
const USER_AGENT: &str = concat!("spring-init/", env!("CARGO_PKG_VERSION"));
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MIB: usize = 1024 * 1024;
/// Real answers are below 100 KiB; this only stops a misbehaving server.
const MAX_RESPONSE: usize = 32 * MIB;

#[derive(Debug, Clone)]
pub struct InitializrClient {
    http: Client,
    base_url: String,
}

#[derive(Deserialize)]
struct CompatibleDependencies {
    dependencies: BTreeMap<String, IgnoredAny>,
}

#[derive(Deserialize)]
struct ErrorBody {
    message: String,
}

impl InitializrClient {
    pub fn official() -> Result<Self> {
        Self::with_base_url(OFFICIAL_URL)
    }

    pub fn with_base_url(base_url: &str) -> Result<Self> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(Error::Network)?;
        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    pub async fn metadata(&self) -> Result<Metadata> {
        let request = self
            .http
            .get(format!("{}/", self.base_url))
            .header(header::ACCEPT, METADATA_MEDIA_TYPE);
        Metadata::parse(&self.fetch(request).await?)
    }

    /// Identifiers of the dependencies that work with `boot_version`.
    pub async fn compatible_dependencies(&self, boot_version: &str) -> Result<BTreeSet<String>> {
        let request = self
            .http
            .get(format!("{}/dependencies", self.base_url))
            .header(header::ACCEPT, METADATA_MEDIA_TYPE)
            .query(&[("bootVersion", boot_version)]);
        let body: CompatibleDependencies = serde_json::from_slice(&self.fetch(request).await?)
            .map_err(|e| Error::InvalidMetadata(e.to_string()))?;
        Ok(body.dependencies.into_keys().collect())
    }

    /// Downloads the generated ZIP. Its content is validated on extraction.
    pub async fn generate(&self, request: &GenerationRequest) -> Result<Vec<u8>> {
        let request = self
            .http
            .get(format!("{}{}", self.base_url, request.path))
            .query(&request.params);
        self.fetch(request).await
    }

    async fn fetch(&self, request: RequestBuilder) -> Result<Vec<u8>> {
        let to_error = |source| Error::from_request(&self.base_url, source);
        let mut response = request.send().await.map_err(to_error)?;
        let status = response.status();

        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(to_error)? {
            if body.len() + chunk.len() > MAX_RESPONSE {
                return Err(Error::ResponseTooLarge {
                    limit_mib: MAX_RESPONSE / MIB,
                });
            }
            body.extend_from_slice(&chunk);
        }

        if status.is_success() {
            Ok(body)
        } else {
            Err(http_error(status, &body))
        }
    }
}

/// Initializr explains rejected requests in a JSON `message`; proxies and outages do not.
fn http_error(status: StatusCode, body: &[u8]) -> Error {
    let message = serde_json::from_slice::<ErrorBody>(body)
        .map(|body| body.message)
        .unwrap_or_else(|_| {
            status
                .canonical_reason()
                .unwrap_or("unexpected response")
                .to_owned()
        });
    Error::Http {
        status: status.as_u16(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::initializr::METADATA_FIXTURE;

    async fn server_answering(response: ResponseTemplate) -> (MockServer, InitializrClient) {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(response)
            .mount(&server)
            .await;
        let client = InitializrClient::with_base_url(&server.uri()).unwrap();
        (server, client)
    }

    fn generation_request() -> GenerationRequest {
        GenerationRequest {
            path: "/starter.zip".into(),
            params: vec![("description", "A & B".into())],
        }
    }

    #[tokio::test]
    async fn metadata_request_identifies_client_and_media_type() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/"))
            .and(header("accept", METADATA_MEDIA_TYPE))
            .and(header("user-agent", USER_AGENT))
            .respond_with(ResponseTemplate::new(200).set_body_string(METADATA_FIXTURE))
            .expect(1)
            .mount(&server)
            .await;
        let client = InitializrClient::with_base_url(&server.uri()).unwrap();
        assert!(client.metadata().await.is_ok());
    }

    #[tokio::test]
    async fn reads_compatible_dependency_ids() {
        let server = MockServer::start().await;
        Mock::given(path("/dependencies"))
            .and(query_param("bootVersion", "4.2.1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "bootVersion": "4.2.1",
                "dependencies": { "web": { "groupId": "g" }, "h2": {} }
            })))
            .mount(&server)
            .await;
        let client = InitializrClient::with_base_url(&server.uri()).unwrap();
        let ids = client.compatible_dependencies("4.2.1").await.unwrap();
        assert_eq!(ids, BTreeSet::from(["h2".to_owned(), "web".to_owned()]));
    }

    #[tokio::test]
    async fn generation_encodes_parameters_and_returns_the_body() {
        let server = MockServer::start().await;
        Mock::given(path("/starter.zip"))
            .and(query_param("description", "A & B"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"zip".to_vec()))
            .mount(&server)
            .await;
        let client = InitializrClient::with_base_url(&server.uri()).unwrap();
        assert_eq!(
            client.generate(&generation_request()).await.unwrap(),
            b"zip"
        );
    }

    #[tokio::test]
    async fn rejected_request_shows_the_reason_given_by_the_service() {
        let body = json!({ "status": 400, "message": "Unknown dependency 'nope'" });
        let (_server, client) =
            server_answering(ResponseTemplate::new(400).set_body_json(body)).await;
        let error = client.generate(&generation_request()).await.unwrap_err();
        assert_eq!(
            error.to_string(),
            "Spring Initializr answered HTTP 400: Unknown dependency 'nope'"
        );
    }

    #[tokio::test]
    async fn failure_without_json_uses_the_status_reason() {
        let (_server, client) =
            server_answering(ResponseTemplate::new(503).set_body_string("<html>")).await;
        let error = client.metadata().await.unwrap_err();
        assert!(
            matches!(&error, Error::Http { status: 503, message } if message == "Service Unavailable")
        );
    }

    #[tokio::test]
    async fn successful_status_with_foreign_body_is_invalid_metadata() {
        let (_server, client) =
            server_answering(ResponseTemplate::new(200).set_body_string("<html>")).await;
        assert!(matches!(
            client.metadata().await,
            Err(Error::InvalidMetadata(_))
        ));
        assert!(matches!(
            client.compatible_dependencies("4.2.1").await,
            Err(Error::InvalidMetadata(_))
        ));
    }

    #[tokio::test]
    async fn oversized_response_is_discarded() {
        let (_server, client) =
            server_answering(ResponseTemplate::new(200).set_body_bytes(vec![0; MAX_RESPONSE + 1]))
                .await;
        assert!(matches!(
            client.generate(&generation_request()).await,
            Err(Error::ResponseTooLarge { .. })
        ));
    }

    #[tokio::test]
    async fn unreachable_service_is_a_connection_error() {
        // Bind and release a port so that nothing is listening on it.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .unwrap()
            .port();
        let client = InitializrClient::with_base_url(&format!("http://127.0.0.1:{port}")).unwrap();
        assert!(matches!(
            client.metadata().await,
            Err(Error::Connection { .. })
        ));
    }
}
