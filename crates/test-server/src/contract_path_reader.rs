//! A pack's reader, applied only to the paths the contracts answer.

use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_test_harness::{FormatReader, ReadBody, SentRequest};

/// A pack's [`FormatReader`] over the paths under a surface prefix of the contracts.
///
/// A response to a path outside every prefix is the app's own (its 404 page), never a contract
/// response, so it stays as sent.
#[derive(Debug)]
pub struct ContractPathReader<'ir> {
    reader: FormatReader<'ir>,
    prefixes: Vec<&'ir str>,
}

impl<'ir> ContractPathReader<'ir> {
    pub(crate) fn new(reader: FormatReader<'ir>, contracts: &[&'ir ContractIr]) -> Self {
        let prefixes = contracts
            .iter()
            .flat_map(|contract| contract.api.surfaces.values())
            .map(|surface| surface.prefix.as_str())
            .collect();

        Self { reader, prefixes }
    }

    /// The media type of the format's success responses.
    #[must_use]
    pub fn media(&self) -> &'ir str {
        self.reader.media()
    }

    /// The media type of the format's error responses.
    #[must_use]
    pub fn error_media(&self) -> &'ir str {
        self.reader.error_media()
    }

    /// Reads `body` in the pack's format, or leaves it as sent for a path outside the contracts.
    #[must_use]
    pub fn read(&self, status: u16, body: &JsonValue, request: SentRequest<'_>) -> ReadBody {
        if !self.is_under_a_prefix(request.path) {
            return ReadBody {
                json: body.clone(),
                failures: Vec::new(),
            };
        }

        self.reader.read(status, body, request)
    }

    fn is_under_a_prefix(&self, request_path: &str) -> bool {
        let path = request_path
            .split_once('?')
            .map_or(request_path, |(path, _query)| path);

        self.prefixes.iter().any(|prefix| {
            prefix.is_empty()
                || path
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }
}
