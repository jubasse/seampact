//! The options of a Python server target entry and the readers of the keys every Python target
//! shares: `handlers`, `indent`, `responses`, `bodyValidation`, `frameworkEtag`, `catchAll` and
//! `rules`, with the refusal of each key and value a Python target does not take.
//!
//! A target reads its options inside `generate`, so its option refusals join the others of the
//! run, as the 1.x targets add them to one list.

use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_plan::refusal_code::{
    OPTIONS_FRAMEWORK_ETAG_INVALID, OPTIONS_RESPONSES_INVALID, OPTIONS_RULES_INVALID,
};
use seampact_plan::server_forms::Refusals;
use seampact_plan::target_options::{
    EnumeratedOption, FrameworkEtagMode, ResponsesMode, RulesMode, read_enumerated_option,
    read_flag_option,
};
use seampact_target::{IrLocation, Refusal, TargetId, refusal_code as target_refusal_code};

use crate::class_parts::python_repr;

/// The refusal code of a naming option, which a Python target does not take.
pub const OPTIONS_NAMING_UNSUPPORTED: &str = "options.naming.unsupported";

/// The refusal code of the `layout` option, which a Python target does not take.
pub const OPTIONS_LAYOUT_UNSUPPORTED: &str = "options.layout.unsupported";

/// The refusal code of a `handlers` option other than `perResource`.
pub const OPTIONS_HANDLERS_UNSUPPORTED: &str = "options.handlers.unsupported";

/// The refusal code of an `indent` option other than four spaces.
pub const OPTIONS_INDENT_UNSUPPORTED: &str = "options.indent.unsupported";

/// The spaces of an indent, as ruff formats Python.
pub const INDENT_SPACES: u32 = 4;

const OPTIONS_KEY: &str = "options";
const HANDLERS_KEY: &str = "handlers";
const PER_RESOURCE: &str = "perResource";
const INDENT_KEY: &str = "indent";
const LAYOUT_KEY: &str = "layout";
const RULES_KEY: &str = "rules";

/// The key of the transitional option that makes a placement take the app's input rules.
pub const INPUT_RULES_KEY: &str = "inputRules";
const RESPONSES_KEY: &str = "responses";
const BODY_VALIDATION_KEY: &str = "bodyValidation";
const FRAMEWORK_ETAG_KEY: &str = "frameworkEtag";
const CATCH_ALL_KEY: &str = "catchAll";
const NAMING_KEYS: [&str; 3] = ["suffixes", "escape", "enumCase"];

/// The keys every Python target lists as known, in the order its refusal names them; the
/// target's own keys follow `handlers` and `indent`.
const SHARED_KEYS: [&str; 4] = [
    RESPONSES_KEY,
    BODY_VALIDATION_KEY,
    FRAMEWORK_ETAG_KEY,
    CATCH_ALL_KEY,
];

const RULES_OPTION: EnumeratedOption<RulesMode> = EnumeratedOption::new(
    RULES_KEY,
    &[
        ("native", RulesMode::Native),
        ("seampact-consistent", RulesMode::SeampactConsistent),
    ],
    OPTIONS_RULES_INVALID,
)
.with_fix("Set 'rules' to 'native' (the default) or another listed value.")
.with_quoted_words();

const RESPONSES_OPTION: EnumeratedOption<ResponsesMode> = EnumeratedOption::new(
    RESPONSES_KEY,
    &[
        ("strict", ResponsesMode::Strict),
        ("warn", ResponsesMode::Warn),
    ],
    OPTIONS_RESPONSES_INVALID,
)
.with_fix("Set 'responses' to 'strict' (the default) or another listed value.")
.with_quoted_words();

const FRAMEWORK_ETAG_OPTION: EnumeratedOption<FrameworkEtagMode> = EnumeratedOption::new(
    FRAMEWORK_ETAG_KEY,
    &[
        ("strip", FrameworkEtagMode::Strip),
        ("keep", FrameworkEtagMode::Keep),
    ],
    OPTIONS_FRAMEWORK_ETAG_INVALID,
)
.with_fix("Set 'frameworkEtag' to 'strip' (the default) or another listed value.")
.with_quoted_words();

/// The options of a Python target entry: the object the config wrote, read by the target.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PythonOptions {
    /// The members of the entry's `options`.
    pub values: JsonObject,
}

/// The run-time defaults every Python target reads from the options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunTimeDefaults {
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// What happens to an `ETag` the framework adds.
    pub framework_etag: FrameworkEtagMode,
    /// False leaves a request the contract does not serve to the app.
    pub catch_all: bool,
}

/// The options of an entry when its `options` is an object, or absent.
///
/// # Errors
///
/// The refusal of an `options` value that is not an object.
pub fn parse_python_options(raw: Option<&JsonValue>) -> Result<PythonOptions, Vec<Refusal>> {
    match raw {
        None => Ok(PythonOptions::default()),
        Some(JsonValue::Object(values)) => Ok(PythonOptions {
            values: values.clone(),
        }),
        Some(_) => Err(vec![
            Refusal::new(
                target_refusal_code::OPTIONS_INVALID,
                "The target options are not an object.",
                "Write the target's `options` as an object, or leave it out.",
            )
            .with_member(""),
        ]),
    }
}

/// The location of the option `key`.
#[must_use]
pub fn option_location(key: &str) -> IrLocation {
    IrLocation::root().below(&[OPTIONS_KEY, key])
}

/// Refuses each key of `options` the target does not know: a naming option, `layout`, or a key
/// outside `handlers`, `indent`, `own_keys` and the shared four.
pub fn refuse_unknown_options(
    target: TargetId,
    options: &JsonObject,
    own_keys: &[&str],
    refusals: &mut Refusals,
) {
    let known: Vec<&str> = [HANDLERS_KEY, INDENT_KEY]
        .into_iter()
        .chain(own_keys.iter().copied())
        .chain(SHARED_KEYS)
        .collect();

    for key in options.keys() {
        if known.contains(&key.as_str()) {
            continue;
        }

        if NAMING_KEYS.contains(&key.as_str()) {
            refusals.add(
                OPTIONS_NAMING_UNSUPPORTED,
                format!(
                    "The naming option '{key}' is not taken by the {target} target yet: it names Python with the defaults of ADR 0007, which the shared naming vectors test."
                ),
                &remove_key_fix(key),
                &option_location(key),
            );
        } else if key == LAYOUT_KEY {
            refusals.add(
                OPTIONS_LAYOUT_UNSUPPORTED,
                format!(
                    "The option 'layout' is set; the {target} target writes one package per api, the only layout it takes."
                ),
                &remove_key_fix(key),
                &option_location(key),
            );
        } else {
            refusals.add(
                target_refusal_code::OPTIONS_UNKNOWN,
                format!(
                    "The option '{key}' is not one the {target} target knows; it takes '{}'.",
                    known.join("', '")
                ),
                &remove_key_fix(key),
                &option_location(key),
            );
        }
    }
}

/// Refuses a `handlers` other than `perResource` and an `indent` other than four spaces.
pub fn refuse_unsupported_option_values(
    target: TargetId,
    options: &JsonObject,
    refusals: &mut Refusals,
) {
    if let Some(handlers) = options
        .get(HANDLERS_KEY)
        .filter(|handlers| handlers.as_text() != Some(PER_RESOURCE))
    {
        refusals.add(
            OPTIONS_HANDLERS_UNSUPPORTED,
            format!(
                "The option 'handlers' is {}; the {target} target groups operations per resource only (ADR 0007 'perResource'), and 'perOperation' waits for an app that needs it.",
                python_value_repr(handlers)
            ),
            "Set 'handlers' to 'perResource', or leave it out.",
            &option_location(HANDLERS_KEY),
        );
    }

    if let Some(indent) = options
        .get(INDENT_KEY)
        .filter(|indent| !is_indent_spaces(indent))
    {
        refusals.add(
            OPTIONS_INDENT_UNSUPPORTED,
            format!(
                "The option 'indent' is {}; the {target} target writes the four spaces ruff formats with.",
                python_value_repr(indent)
            ),
            &format!("Set 'indent' to {INDENT_SPACES}, or leave it out."),
            &option_location(INDENT_KEY),
        );
    }
}

/// The `rules` option; a word outside the set is refused and reads as the default.
pub fn read_rules_option(options: &JsonObject, refusals: &mut Refusals) -> RulesMode {
    read_choice(options, &RULES_OPTION, RULES_KEY, refusals)
}

/// The transitional `inputRules` option: whether the placement takes the app's own input rules.
/// Off by default, so an api that registers none keeps its generated text; a value that is not a
/// boolean is refused and reads as off.
pub fn read_input_rules_option(options: &JsonObject, refusals: &mut Refusals) -> bool {
    read_flag(options, INPUT_RULES_KEY, false, python_value_repr, refusals)
}

/// The run-time defaults of `options`; a value outside its set is refused and reads as its
/// default.
pub fn read_run_time_defaults(options: &JsonObject, refusals: &mut Refusals) -> RunTimeDefaults {
    RunTimeDefaults {
        responses: read_choice(options, &RESPONSES_OPTION, RESPONSES_KEY, refusals),
        body_validation: read_flag(
            options,
            BODY_VALIDATION_KEY,
            false,
            python_value_repr,
            refusals,
        ),
        framework_etag: read_choice(
            options,
            &FRAMEWORK_ETAG_OPTION,
            FRAMEWORK_ETAG_KEY,
            refusals,
        ),
        catch_all: read_flag(options, CATCH_ALL_KEY, true, python_value_repr, refusals),
    }
}

/// The word `options` writes for `option`, its default when it writes none; a word outside the
/// set is refused at `/options/<key>` and reads as the default.
pub fn read_choice<Value: Copy + Default>(
    options: &JsonObject,
    option: &EnumeratedOption<Value>,
    key: &str,
    refusals: &mut Refusals,
) -> Value {
    let mut found: Vec<Refusal> = Vec::new();
    let value = read_enumerated_option(options, option, &mut found);

    refuse_at_option(found, key, refusals);

    value
}

/// The flag `options` writes for `key`, `default` when it writes none; a value that is not a
/// boolean is refused at `/options/<key>` and reads as `default`. `describe_value` writes it into
/// the message.
pub fn read_flag(
    options: &JsonObject,
    key: &str,
    default: bool,
    describe_value: fn(&JsonValue) -> String,
    refusals: &mut Refusals,
) -> bool {
    let mut found: Vec<Refusal> = Vec::new();
    let flag = read_flag_option(options, key, default, describe_value, &mut found);

    refuse_at_option(found, key, refusals);

    flag
}

// What a shared reader found for the option `key`, placed at `/options/<key>`.
fn refuse_at_option(found: Vec<Refusal>, key: &str, refusals: &mut Refusals) {
    for refusal in found {
        refusals.add(
            &refusal.code,
            refusal.message,
            &refusal.fix,
            &option_location(key),
        );
    }
}

fn remove_key_fix(key: &str) -> String {
    format!("Remove '{key}' from the target's `options`.")
}

fn is_indent_spaces(value: &JsonValue) -> bool {
    matches!(value, JsonValue::Number(number) if (number.to_f64() - f64::from(INDENT_SPACES)).abs() < f64::EPSILON)
}

/// `value` as Python's `repr` writes it, for the text of a message.
fn python_value_repr(value: &JsonValue) -> String {
    match value {
        JsonValue::Null => "None".to_owned(),
        JsonValue::Bool(true) => "True".to_owned(),
        JsonValue::Bool(false) => "False".to_owned(),
        JsonValue::String(text) => python_repr(text),
        _ => stringify_json(value),
    }
}
