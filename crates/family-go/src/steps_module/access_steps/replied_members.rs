//! The rights of the members of the reply only some callers may see, asked of each object that has one.

use std::mem;

use seampact_diagnostics::InternalError;
use seampact_ir::ValueSource;
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use crate::go_literal::string_literal;
use crate::hook_names::{HookMethodNames, SUBJECT_ID_FIELD};
use crate::operations_module::output_rights;
use crate::steps_module::access_steps::{AccessSteps, AskedRight, Given, Guarded, Moment};

/// The variable of the JSON of the reply, in the method `restrict`.
pub(in crate::steps_module) const RESTRICTED_BODY: &str = "body";
/// The variable of an object of the reply that has the member.
pub(super) const HOLDER: &str = "holder";
const SUBJECT_ID: &str = "subjectID";
/// The Go type of the only id the runtime reads in a reply.
const TEXT_TYPE: &str = "string";

impl AccessSteps<'_, '_> {
    /// Writes the questions of each restricted member the reply has, in the order of the contract. One right is asked of
    /// what the rights before it left.
    pub(in crate::steps_module) fn replied_members(&mut self) -> Result<(), InternalError> {
        self.moment = Moment::InputChecked;

        for (index, field_right) in output_rights(self.operation) {
            let at = self.at.below_index("fieldRights", index);
            let before = mem::take(&mut self.body);

            // What each question declares is local to its loop.
            self.declared.clear();
            self.ask_right(
                AskedRight {
                    right: &field_right.right,
                    params: field_right.params.as_ref(),
                    source: field_right.subject.as_ref().map(|subject| &subject.source),
                    guarded: Guarded::Replied(&field_right.pointer),
                },
                &at,
            )?;

            let question = mem::replace(&mut self.body, before).finish();

            self.body.block(
                &format!(
                    "for _, {HOLDER} := range {RESTRICTED_BODY}.Holders({}, {})",
                    string_literal(field_right.schema.as_str()),
                    string_literal(&field_right.pointer)
                ),
                |asked| asked.line(question.trim_matches('\n')),
            );
            self.body.blank_line();
        }

        Ok(())
    }

    /// The id a right is asked of when `source` is beside the member it guards, for the field right at `at`; none for a
    /// hook that takes no text. An object without that id loses the member, and nothing is asked.
    pub(super) fn replied_subject(
        &mut self,
        hook: &HookMethodNames,
        source: &ValueSource,
        at: &IrLocation,
    ) -> Result<Option<Given>, InternalError> {
        let is_text = self.fields_of(hook)?.iter().any(|field| {
            field.name == SUBJECT_ID_FIELD && field.type_text.trim_start_matches('*') == TEXT_TYPE
        });

        if !is_text {
            self.refusals.waiting(
                "fieldRight.subject.type",
                "A right on a member of a reply, asked of an id that is no text,",
                &at.below(&["subject"]),
                Delivery::Consumer,
            );

            return Ok(None);
        }

        let name = string_literal(source.name.as_deref().unwrap_or_default());

        self.body.line(&format!(
            "{SUBJECT_ID}, isFound := {RESTRICTED_BODY}.Subject({HOLDER}, {name})"
        ));
        self.body.block("if !isFound", |hidden| {
            hidden.line(&format!("{RESTRICTED_BODY}.Hide({HOLDER})"));
            hidden.blank_line();
            hidden.line("continue");
        });

        Ok(Some(Given::held(SUBJECT_ID)))
    }
}
