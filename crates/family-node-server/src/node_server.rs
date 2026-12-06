//! The Node server adapter: a registry entry is a `static` instance of it over a framework's row.

use seampact_diagnostics::InternalError;
use seampact_json::JsonValue;
use seampact_target::{
    CompatibilityKey, CompatibilityMatrix, GenerateInput, Generated, Refusal, Refused,
    TargetDefinition, TargetFailure, TargetMetadata,
};

use crate::boundary_files::node_server_boundary_files;
use crate::node_framework::NodeFramework;
use crate::options::{NodeServerOptions, parse_node_server_options};
use crate::server_runtime_check::RuntimeGenerator;

/// A Node server target: it reads the operation types through the `types` link and the input
/// validators through the `validators` link, which is optional when the framework writes its own
/// validators, and provides nothing.
#[derive(Debug)]
pub struct NodeServer {
    /// The framework the target serves.
    pub framework: &'static NodeFramework,
}

impl TargetDefinition for NodeServer {
    type Options = NodeServerOptions;

    fn metadata(&self) -> &TargetMetadata {
        &self.framework.metadata
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<NodeServerOptions, TargetFailure> {
        let parsed = parse_node_server_options(raw, &self.framework.accepted_options);

        refuse_own_options(parsed, raw, self.framework).map_err(TargetFailure::from)
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, NodeServerOptions>,
    ) -> Result<Generated, TargetFailure> {
        let metadata = &self.framework.metadata;

        node_server_boundary_files(
            input,
            self.framework,
            &RuntimeGenerator {
                package_name: metadata.id.as_str(),
                package_version: metadata.version,
            },
        )
    }
}

/// `parsed` with the refusals of the framework's own keys after those of the shared options; the
/// own keys are read only from options that are an object.
fn refuse_own_options(
    parsed: Result<NodeServerOptions, Refused>,
    raw: Option<&JsonValue>,
    framework: &NodeFramework,
) -> Result<NodeServerOptions, Refused> {
    let (Some(check), Some(JsonValue::Object(members))) = (framework.check_own_options, raw) else {
        return parsed;
    };
    let mut own_refusals: Vec<Refusal> = Vec::new();

    check(members, &mut own_refusals);

    match parsed {
        Ok(options) if own_refusals.is_empty() => Ok(options),
        Ok(_) => Err(Refused(own_refusals)),
        Err(Refused(mut refusals)) => {
            refusals.extend(own_refusals);

            Err(Refused(refusals))
        }
    }
}

/// The library the compatibility data records for the validators `framework` writes itself;
/// `None` for a framework that writes none.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the framework writes its own validators and the compatibility
/// data records none for it.
pub fn own_validators_library(
    framework: &NodeFramework,
    matrix: &CompatibilityMatrix,
) -> Result<Option<String>, TargetFailure> {
    if framework.own_validators.is_none() {
        return Ok(None);
    }

    let package = match framework.metadata.compatibility {
        Some(CompatibilityKey::Server(package) | CompatibilityKey::Client(package)) => package,
        None => framework.metadata.id.as_str(),
    };
    let recorded = matrix
        .server_target(package)
        .map_err(|error| InternalError::new(error.to_string()))?;

    match recorded.own_validators.first() {
        Some(own_validator) => Ok(Some(own_validator.library.clone())),
        None => Err(InternalError::new(format!(
            "{package} writes its own validators, and the compatibility matrix records none for it."
        ))
        .into()),
    }
}
