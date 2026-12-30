//! The schemas that lead to a value of interest, by themselves or through others.

use std::collections::HashSet;

use seampact_ir::{ContractIr, Schema};

/// The ids of the schemas a search found.
#[derive(Debug, Clone, Default)]
pub(crate) struct ReachedSchemas<'run> {
    ids: HashSet<&'run str>,
}

impl<'run> ReachedSchemas<'run> {
    /// The schemas of `ir` for which `leads` holds, given those already found.
    pub(crate) fn of(ir: &'run ContractIr, leads: impl Fn(&Self, &'run Schema) -> bool) -> Self {
        let mut found = Self::default();

        // A schema may lead back to itself: each round adds those that hold one of the rounds before.
        loop {
            let added: Vec<&str> = ir
                .schemas
                .iter()
                .filter(|(id, schema)| !found.contains(id.as_str()) && leads(&found, schema))
                .map(|(id, _)| id.as_str())
                .collect();

            if added.is_empty() {
                return found;
            }

            found.ids.extend(added);
        }
    }

    pub(crate) fn contains(&self, schema_id: &str) -> bool {
        self.ids.contains(schema_id)
    }
}
