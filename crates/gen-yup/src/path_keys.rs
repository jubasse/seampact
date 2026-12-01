//! The wire names yup's issue paths cannot carry.

use seampact_plan::validators::WireNameLimit;
use seampact_target::NotGeneratedForm;

/// The characters that make a path ambiguous: yup brackets a name with a dot, so a quote or a
/// bracket in a name cannot be told from a nested path.
const PATH_AMBIGUOUS_CHARACTERS: [char; 3] = ['"', '[', ']'];

/// yup writes the path of an issue as one string, `a["c.d"][0]`. A name with a quote or a
/// bracket, or an empty one, cannot be told from a nested path in it.
pub static YUP_WIRE_NAME_LIMIT: WireNameLimit = WireNameLimit {
    is_unsafe: is_unsafe_wire_name,
    form: NotGeneratedForm::WireNameYupPath,
    description: wire_name_description,
};

fn is_unsafe_wire_name(wire_name: &str) -> bool {
    wire_name.is_empty() || wire_name.contains(PATH_AMBIGUOUS_CHARACTERS)
}

fn wire_name_description(wire_name: &str) -> String {
    format!("The wire name '{wire_name}', which yup's issue path cannot carry exactly,")
}
