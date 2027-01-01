//! How an operation remembers the key of a write, so a retry does not run it again.

use seampact_ir::{DerivedIdempotency, Idempotency, IdempotencyEnforcement, Operation};
use seampact_plan::headers::fingerprint_header_names;
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use super::{ContractTables, HeaderContract};
use crate::go_literal::string_literal;
use crate::go_value::keyed_value;

/// What makes the retries of `operation` safe where Go generates it: kept by the boundary, which claims the client's key.
/// None when its retries run again, and for a form that [`ContractTables::idempotency`] refuses.
pub(crate) fn claimed_idempotency(operation: &Operation) -> Option<&DerivedIdempotency> {
    match &operation.idempotency {
        Some(Idempotency::Derived(derived))
            if derived.enforce == IdempotencyEnforcement::Boundary =>
        {
            Some(derived)
        }
        _ => None,
    }
}

impl ContractTables<'_, '_> {
    /// The idempotency contract of `operation`; none when its retries run again.
    pub(super) fn idempotency(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Option<HeaderContract> {
        let Some(derived) = claimed_idempotency(operation) else {
            self.refuse_idempotency(operation, at);

            return None;
        };

        let header = derived.header.to_ascii_lowercase();
        let counted: Vec<String> = fingerprint_header_names(&operation.params.header)
            .iter()
            .map(|name| string_literal(name))
            .collect();
        let mut entries = vec![
            ("Path".to_owned(), string_literal(&operation.path)),
            ("KeyHeader".to_owned(), string_literal(&header)),
            (
                "ReplayHeader".to_owned(),
                string_literal(&derived.replay_header),
            ),
        ];

        if !counted.is_empty() {
            entries.push((
                "CountedHeaders".to_owned(),
                format!("[]string{{{}}}", counted.join(", ")),
            ));
        }

        self.imports.standard("time");
        entries.push((
            "Lifetime".to_owned(),
            format!("{} * time.Millisecond", derived.lifetime_ms),
        ));

        Some(HeaderContract {
            value: keyed_value("&seampact.IdempotencyContract", &entries),
            header,
        })
    }

    /// Refuses the idempotency of an operation that [`claimed_idempotency`] leaves out, unless it has none.
    fn refuse_idempotency(&mut self, operation: &Operation, at: &IrLocation) {
        match &operation.idempotency {
            None | Some(Idempotency::Exempt(_)) => {}
            Some(Idempotency::Unknown(unknown)) => self
                .refusals
                .unknown_value(&at.below(&["idempotency", "kind"]), unknown.tag()),
            Some(Idempotency::Derived(derived)) => {
                self.refusals
                    .add_at_free_places(vec![refuse_not_generated_yet(
                        NotGeneratedForm::IdempotencyEnforce,
                        &format!("Idempotency enforced by '{}'", derived.enforce.as_str()),
                        &at.below(&["idempotency"]),
                    )]);
            }
        }
    }
}
