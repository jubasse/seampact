//! The rights of the members of the request only some callers may send, asked once the whole request is checked.

use seampact_code_model::refuse_restricted_items;
use seampact_diagnostics::InternalError;
use seampact_ir::{Direction, FieldRight, Operation};
use seampact_json::pointer_segments;
use seampact_plan::server_forms::Delivery;

use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_writer::GoWriter;
use crate::steps_module::access_steps::{AccessSteps, AskedRight, Guarded, Moment};

/// The functions the questions of [`AccessSteps::restricted_members`] call. Those of a schema start with other verbs.
const SENT_MEMBER_FUNCTIONS: &str = "\
// sendsMember tells whether the body has the member at path, a null included, or one of its items does when it is a list.
func sendsMember(x *seampact.Exchange, path ...string) bool {
	// The body is checked already: these issues are of the values that are no object or no list.
	body, isSent := x.OptionalBody(new(seampact.Issues))

	return isSent && hasMember(body, path)
}

func hasMember(sent seampact.Cursor, path []string) bool {
	if object, isObject := sent.Object(); isObject {
		member, isPresent := object.Optional(path[0])

		return isPresent && (len(path) == 1 || hasMember(member, path[1:]))
	}

	return slices.ContainsFunc(sent.Items(), func(item seampact.Cursor) bool { return hasMember(item, path) })
}";

impl AccessSteps<'_, '_> {
    /// Writes the question of each restricted member that was sent, in the order of the contract.
    ///
    /// The variables of the method `access` are out of reach there: every value comes from the checked input.
    pub(in crate::steps_module) fn restricted_members(&mut self) -> Result<(), InternalError> {
        self.moment = Moment::InputChecked;

        for (index, field_right) in self.operation.field_rights.iter().enumerate() {
            let at = self.at.below_index("fieldRights", index);

            if field_right.always.is_some() {
                self.refusals.waiting(
                    "fieldRight.always",
                    "A member an operation never sends",
                    &at.below(&["always"]),
                    Delivery::Consumer,
                );
            }

            match &field_right.direction {
                Direction::Input => {
                    if refuse_restricted_items(field_right, &at, self.refusals) {
                        continue;
                    }
                }
                Direction::Output => continue,
                Direction::Unknown(unknown) => {
                    self.refusals
                        .unknown_value(&at.below(&["direction"]), unknown.as_str());

                    continue;
                }
            }

            let path = member_path(field_right)?
                .iter()
                .map(|name| string_literal(name))
                .collect::<Vec<_>>()
                .join(", ");
            let before = std::mem::take(&mut self.body);

            // What each question declares is local to its block.
            self.declared.clear();
            self.ask_right(
                AskedRight {
                    right: &field_right.right,
                    params: field_right.params.as_ref(),
                    source: field_right.subject.as_ref().map(|subject| &subject.source),
                    guarded: Guarded::Sent(&field_right.pointer),
                },
                &at,
            )?;

            let question = std::mem::replace(&mut self.body, before).finish();

            self.body
                .block(&format!("if sendsMember(x, {path})"), |sent| {
                    sent.line(question.trim_matches('\n'));
                });
            self.body.blank_line();
        }

        Ok(())
    }
}

/// The names that lead from the body, or from each of its items, to the member a field right restricts.
fn member_path(field_right: &FieldRight) -> Result<Vec<String>, InternalError> {
    pointer_segments(&field_right.pointer)
        .filter(|names| !names.is_empty())
        .ok_or_else(|| {
            InternalError::new(format!(
                "the restricted member '{}' is not one of the body",
                field_right.pointer
            ))
        })
}

/// Writes the functions that look for a restricted member, when one of `operations` has any.
pub(in crate::steps_module) fn write_sent_member_functions(
    operations: &[Operation],
    imports: &mut GoImports,
    writer: &mut GoWriter,
) {
    let is_called = operations
        .iter()
        .flat_map(|operation| &operation.field_rights)
        .any(|field_right| field_right.direction == Direction::Input);

    if !is_called {
        return;
    }

    imports.standard("slices");

    writer.blank_line();
    writer.line(SENT_MEMBER_FUNCTIONS);
}
