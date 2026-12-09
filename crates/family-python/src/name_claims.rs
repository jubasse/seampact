//! The class names one module of the api's package holds, each with what took it first.

use indexmap::IndexMap;
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

/// The refusal code of two classes of one module taking one name.
const COLLISION_CODE: &str = "name.collision";

/// The names of one module, each with what took it first.
#[derive(Debug, Clone)]
pub struct NameClaims {
    module: String,
    owners: IndexMap<String, String>,
}

impl NameClaims {
    /// An empty table for the module described as `module`, such as "operation types".
    #[must_use]
    pub fn new(module: &str) -> Self {
        Self {
            module: module.to_owned(),
            owners: IndexMap::new(),
        }
    }

    /// Claims `name` for `owner` and answers it; a name another owner took is refused as
    /// `name.collision`, naming both.
    pub fn claim(
        &mut self,
        name: String,
        owner: &str,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> String {
        let previous = self
            .owners
            .entry(name.clone())
            .or_insert_with(|| owner.to_owned());

        if previous != owner {
            refusals.add(
                COLLISION_CODE,
                format!(
                    "The Python name '{name}' of the {} module would be written for both {previous} and {owner}.",
                    self.module
                ),
                "Rename one of them in the contract (a schema name, an operation's `operationId` or an error code).",
                at,
            );
        }

        name
    }
}
