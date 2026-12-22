//! The `pack:<name>` profile of a convention pack: the format and paging style its responses are
//! written in, its request names, and the default cases it cannot run.

use seampact_ir::{
    ContractIr, PagingParamStyle, PagingRequestRole, PagingRole, PagingStyle, WireFormat,
};
use seampact_json::{JsonObject, JsonValue};

use crate::case_header::CaseHeader;
use crate::format_reader::FormatReader;
use crate::format_writer::FormatWriter;
use crate::harness_error::HarnessError;
use crate::suite_profile::SuiteProfile;

const BARE_FORMAT: &str = "bare";
const DEFAULT_PAGING_CONVENTION: &str = "paging.default";

/// The reference's name of the page size parameter, as the default cases write it.
pub const REFERENCE_LIMIT: &str = "limit";

// The rest of the reference's paging style.
const REFERENCE_SORT: &str = "sort";
const REFERENCE_CURSOR: &str = "cursor";

/// The request of a case step, in the reference's names.
#[derive(Debug, Clone, Copy)]
pub struct CaseRequest<'run> {
    /// The path, with its query string when the case writes one there.
    pub path: &'run str,
    /// The query parameters the case names apart from the path.
    pub query: Option<&'run JsonObject>,
}

impl CaseRequest<'_> {
    fn names_parameter(&self, name: &str) -> bool {
        self.query.is_some_and(|query| query.contains_key(name))
            || self.path.contains(&format!("?{name}="))
            || self.path.contains(&format!("&{name}="))
    }
}

/// A request in the pack's names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedRequest {
    /// The path, with its query string.
    pub path: String,
    /// The query parameters named apart from the path.
    pub query: Option<JsonObject>,
}

/// What a pack makes of the contracts a target serves.
#[derive(Debug, Clone)]
pub struct PackProfile<'ir> {
    profile: SuiteProfile,
    format: &'ir WireFormat,
    paging: Option<&'ir PagingStyle>,
    /// The api that applies the pack, then the services.
    contracts: Vec<&'ir ContractIr>,
}

impl<'ir> PackProfile<'ir> {
    /// The profile of the pack `package_name`: its format (`bare` when it only sets a paging
    /// style) and paging style come from `api`, the contract that applies the pack.
    ///
    /// # Errors
    ///
    /// The pack sets neither, or more than one format, or several paging styles with none the
    /// default, or the contract holds no `bare` format to fall back on.
    pub fn try_new(
        api: &'ir ContractIr,
        services: &[&'ir ContractIr],
        package_name: &str,
    ) -> Result<Self, HarnessError> {
        let refused = |reason: String| HarnessError::UnreadablePack {
            package_name: package_name.to_owned(),
            reason,
        };
        let layer = format!("pack:{package_name}");
        let format = format_of_pack(api, &layer).map_err(refused)?;
        let paging = paging_of_pack(api, &layer).map_err(refused)?;

        if format.is_none() && paging.is_none() {
            return Err(refused(
                "sets no format and no paging style in this IR, so it has no profile".to_owned(),
            ));
        }

        let format = format
            .or_else(|| api.formats.get(BARE_FORMAT))
            .ok_or_else(|| refused("sets no format and the IR holds no 'bare' one".to_owned()))?;

        Ok(Self {
            profile: pack_profile_name(package_name),
            format,
            paging,
            contracts: [api].into_iter().chain(services.iter().copied()).collect(),
        })
    }

    /// The `pack:<name>` profile.
    #[must_use]
    pub fn profile(&self) -> &SuiteProfile {
        &self.profile
    }

    /// The reader of the responses of the operations of every contract, each in the format its
    /// route answers in.
    ///
    /// # Errors
    ///
    /// A format has a template that cannot be inverted.
    pub fn reader(&self) -> Result<FormatReader<'ir>, HarnessError> {
        let operations = self
            .contracts
            .iter()
            .flat_map(|contract| &contract.operations);
        let route_formats = self.contracts.iter().flat_map(|contract| {
            contract
                .operations
                .iter()
                .filter_map(|operation| contract.formats.get(operation.format.as_str()))
        });

        FormatReader::try_new(self.format, self.paging, operations, route_formats)
    }

    /// The writer of the pack's responses.
    ///
    /// # Errors
    ///
    /// A format has a template that cannot be inverted.
    pub fn writer(&self) -> Result<FormatWriter<'ir>, HarnessError> {
        FormatWriter::try_new(self.format, self.paging)
    }

    /// Why the pack refuses a default case, `None` when it can run it: the case reaches an api
    /// the pack's app does not serve, or writes the reference's cursor or signed sort, which the
    /// pack names otherwise.
    #[must_use]
    pub fn refusal_of(&self, header: &CaseHeader, requests: &[CaseRequest<'_>]) -> Option<String> {
        let unserved: Vec<&str> = header
            .apis
            .iter()
            .map(String::as_str)
            .filter(|api| {
                self.contracts
                    .iter()
                    .all(|contract| contract.api.id != *api)
            })
            .collect();

        if !unserved.is_empty() {
            return Some(format!(
                "the case reaches {}, which the pack's app does not serve",
                unserved.join(", ")
            ));
        }

        let names = |name| requests.iter().any(|request| request.names_parameter(name));

        if names(REFERENCE_CURSOR) {
            return Some("the case follows the reference's cursor paging style".to_owned());
        }

        let sort_matches = self.role_of(&PagingRole::Sort).is_some_and(|sort| {
            sort.name == REFERENCE_SORT && sort.style == Some(PagingParamStyle::Signed)
        });

        if names(REFERENCE_SORT) && !sort_matches {
            return Some("the case writes the reference's signed `sort` parameter, which this pack's paging style names otherwise".to_owned());
        }

        None
    }

    /// The pack's name of the reference's `limit` parameter, `limit` when it renames none.
    #[must_use]
    pub fn limit_parameter(&self) -> &'ir str {
        self.role_of(&PagingRole::Limit)
            .map_or(REFERENCE_LIMIT, |role| role.name.as_str())
    }

    /// The contracts the target serves: the api that applies the pack, then the services.
    #[must_use]
    pub fn contracts(&self) -> &[&'ir ContractIr] {
        &self.contracts
    }

    /// The request with the reference's `limit` parameter under the pack's name for it.
    #[must_use]
    pub fn rename_request(&self, request: CaseRequest<'_>) -> RenamedRequest {
        let limit = self.limit_parameter();
        let path = request
            .path
            .replacen(&format!("?{REFERENCE_LIMIT}="), &format!("?{limit}="), 1)
            .replacen(&format!("&{REFERENCE_LIMIT}="), &format!("&{limit}="), 1);
        let query = request.query.map(|query| renamed_member(query, limit));

        RenamedRequest { path, query }
    }

    /// The paging style's request parameter of the role.
    fn role_of(&self, role: &PagingRole) -> Option<&'ir PagingRequestRole> {
        self.paging?
            .request
            .iter()
            .find(|parameter| parameter.role == *role)
    }
}

fn renamed_member(query: &JsonObject, limit: &str) -> JsonObject {
    query
        .iter()
        .map(|(name, value)| {
            let name = if name == REFERENCE_LIMIT { limit } else { name };

            (name.to_owned(), value.clone())
        })
        .collect()
}

/// `pack:hal` for `@seampact/pack-hal`; a package that is no pack name keeps its whole name.
fn pack_profile_name(package_name: &str) -> SuiteProfile {
    let name = package_name
        .strip_prefix('@')
        .and_then(|scoped| scoped.split_once('/'))
        .filter(|(scope, _)| !scope.is_empty())
        .and_then(|(_, package)| package.strip_prefix("pack-"))
        .filter(|name| !name.is_empty());

    SuiteProfile::Pack(name.unwrap_or(package_name).to_owned())
}

fn format_of_pack<'ir>(
    api: &'ir ContractIr,
    layer: &str,
) -> Result<Option<&'ir WireFormat>, String> {
    let formats: Vec<&WireFormat> = api
        .formats
        .values()
        .filter(|format| format.origin.layer.to_string() == layer)
        .collect();

    if formats.len() > 1 {
        let ids: Vec<&str> = formats.iter().map(|format| format.id.as_str()).collect();

        return Err(format!(
            "sets {} formats ({}); a profile reads one",
            formats.len(),
            ids.join(", ")
        ));
    }

    Ok(formats.first().copied())
}

fn paging_of_pack<'ir>(
    api: &'ir ContractIr,
    layer: &str,
) -> Result<Option<&'ir PagingStyle>, String> {
    let pagings: Vec<&PagingStyle> = api
        .pagings
        .values()
        .filter(|paging| paging.origin.layer.to_string() == layer)
        .collect();
    let default_id = api
        .conventions
        .get(DEFAULT_PAGING_CONVENTION)
        .and_then(|convention| match &convention.value {
            JsonValue::String(id) => Some(id.as_str()),
            _ => None,
        });
    let default_style = pagings
        .iter()
        .find(|paging| Some(paging.id.as_str()) == default_id);

    if default_style.is_none() && pagings.len() > 1 {
        return Err(format!(
            "sets {} paging styles and none is the default; a profile reads one",
            pagings.len()
        ));
    }

    Ok(default_style.or_else(|| pagings.first()).copied())
}
