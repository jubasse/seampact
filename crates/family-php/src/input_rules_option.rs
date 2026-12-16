//! The transitional `inputRules` option of a PHP target that takes the app's input rules only when
//! asked: off by default, so an api that registers none keeps its generated text.

use seampact_json::{JsonObject, stringify_json};
use seampact_plan::target_options::read_flag_option;
use seampact_target::Refusal;

/// The key of the option, which a target lists among its own option keys.
pub const INPUT_RULES_KEY: &str = "inputRules";

/// Whether `own`, the raw members of a target's own option keys, turns the app's input rules on.
///
/// A value that is not a boolean is refused at the member `/inputRules`, as every shared option is, and reads as off.
pub fn read_input_rules_option(own: &JsonObject, refusals: &mut Vec<Refusal>) -> bool {
    read_flag_option(own, INPUT_RULES_KEY, false, stringify_json, refusals)
}
