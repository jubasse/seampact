//! The server under test: requests sent as written, redirects and error statuses answered as
//! they are.

use std::time::Duration;

use ureq::Agent;
use ureq::http::Request;

use crate::received_response::{ReceivedResponse, ResponseHeaders};
use crate::step_error::StepError;

/// The methods whose request carries a length even without a body, as `fetch` sends them.
const BODY_METHODS: [&str; 3] = ["POST", "PUT", "PATCH"];
const BYTE_ORDER_MARK: char = '\u{FEFF}';

/// A request ready to send.
#[derive(Debug)]
pub(crate) struct OutgoingRequest {
    pub(crate) method: String,
    /// The path the case writes once filled, without the query of its `query` member.
    pub(crate) path: String,
    /// The path and query sent, resolved against the base URL.
    pub(crate) target: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Option<Vec<u8>>,
}

/// The base URL and the client that sends to it.
#[derive(Debug)]
pub(crate) struct HttpTarget {
    base_url: String,
    agent: Agent,
}

impl HttpTarget {
    pub(crate) fn new(base_url: &str, request_timeout: Duration) -> Self {
        let config = Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .allow_non_standard_methods(true)
            .proxy(None)
            .timeout_global(Some(request_timeout))
            .build();

        Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            agent: Agent::new_with_config(config),
        }
    }

    /// The URL of `target`, normalised as `fetch` does: what is not encoded yet is encoded, dot
    /// segments are resolved.
    fn url_of(&self, target: &str) -> Result<url::Url, StepError> {
        let joined = format!("{}{target}", self.base_url);

        url::Url::parse(&joined).map_err(|cause| StepError::Url { url: joined, cause })
    }

    pub(crate) fn send(&self, outgoing: &OutgoingRequest) -> Result<ReceivedResponse, StepError> {
        let url = self.url_of(&outgoing.target)?;
        let method = outgoing.method.as_str();
        let unbuildable = |cause| StepError::Request {
            method: method.to_owned(),
            url: url.to_string(),
            cause,
        };
        let unsent = |cause| StepError::Transport {
            method: method.to_owned(),
            url: url.to_string(),
            cause,
        };
        let mut builder = Request::builder().method(method).uri(url.as_str());

        for (name, value) in &outgoing.headers {
            builder = builder.header(name, value);
        }

        let body = outgoing
            .body
            .as_deref()
            .or_else(|| BODY_METHODS.contains(&method).then_some(&[]));
        let answered = match body {
            Some(bytes) => self.agent.run(builder.body(bytes).map_err(unbuildable)?),
            None => self.agent.run(builder.body(()).map_err(unbuildable)?),
        };
        let mut response = answered.map_err(unsent)?;
        let status = response.status().as_u16();
        // A header's bytes read one to one, as `fetch` reads them.
        let headers: ResponseHeaders = response
            .headers()
            .iter()
            .map(|(name, value)| {
                let text: String = value.as_bytes().iter().copied().map(char::from).collect();

                (name.as_str().to_owned(), text)
            })
            .collect();
        let bytes = response.body_mut().read_to_vec().map_err(unsent)?;
        let decoded = String::from_utf8_lossy(&bytes);
        let text = decoded
            .strip_prefix(BYTE_ORDER_MARK)
            .unwrap_or(&decoded)
            .to_owned();

        Ok(ReceivedResponse::new(status, headers, text))
    }
}
