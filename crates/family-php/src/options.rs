//! The options every PHP framework target takes (ADR 0023 and 0024 "Options and registration").
//!
//! The generated namespace is not an option: it is the PSR-4 namespace `composer.json` gives the
//! entry's output directory, where Composer loads the classes from. `layout`, `handlers:
//! perOperation` and the naming options of ADR 0007 are refused by name: a PHP target writes one
//! file per class under its PSR-4 directory and groups operations per resource.

use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_plan::target_options::{
    EnumeratedOption, FrameworkEtagMode, ResponsesMode, RulesMode, read_enumerated_option,
};
use seampact_target::{
    IrLocation, Refusal, Refused, TargetId, refusal_code as target_refusal_code,
};

use crate::refusal_code;

/// The number of spaces of one indentation level when the entry leaves `indent` out.
pub(crate) const DEFAULT_INDENT_SPACES: usize = 4;

const MAX_INDENT_SPACES_BYTE: u8 = 8;
const INDENT_KEY: &str = "indent";
const LAYOUT_KEY: &str = "layout";
const RULES_KEY: &str = "rules";
const RESPONSES_KEY: &str = "responses";
const BODY_VALIDATION_KEY: &str = "bodyValidation";
const FRAMEWORK_ETAG_KEY: &str = "frameworkEtag";
const CATCH_ALL_KEY: &str = "catchAll";
const HANDLERS_KEY: &str = "handlers";
const PER_RESOURCE: &str = "perResource";
const NAMING_KEYS: [&str; 3] = ["suffixes", "escape", "enumCase"];

/// Every key the shared options read, the ones refused by name included.
pub(crate) const SHARED_OPTION_KEYS: [&str; 11] = [
    INDENT_KEY,
    LAYOUT_KEY,
    RULES_KEY,
    RESPONSES_KEY,
    BODY_VALIDATION_KEY,
    FRAMEWORK_ETAG_KEY,
    CATCH_ALL_KEY,
    HANDLERS_KEY,
    NAMING_KEYS[0],
    NAMING_KEYS[1],
    NAMING_KEYS[2],
];

const RULES_OPTION: EnumeratedOption<RulesMode> = EnumeratedOption::new(
    RULES_KEY,
    &[
        ("native", RulesMode::Native),
        ("seampact-consistent", RulesMode::SeampactConsistent),
    ],
    seampact_plan::refusal_code::OPTIONS_RULES_INVALID,
)
.with_fix("Set 'rules' to 'native' (the default) or another listed value.")
.with_quoted_words();

const RESPONSES_OPTION: EnumeratedOption<ResponsesMode> = EnumeratedOption::new(
    RESPONSES_KEY,
    &[
        ("strict", ResponsesMode::Strict),
        ("warn", ResponsesMode::Warn),
    ],
    seampact_plan::refusal_code::OPTIONS_RESPONSES_INVALID,
)
.with_fix("Set 'responses' to 'strict' (the default) or another listed value.")
.with_quoted_words();

const FRAMEWORK_ETAG_OPTION: EnumeratedOption<FrameworkEtagMode> = EnumeratedOption::new(
    FRAMEWORK_ETAG_KEY,
    &[
        ("strip", FrameworkEtagMode::Strip),
        ("keep", FrameworkEtagMode::Keep),
    ],
    seampact_plan::refusal_code::OPTIONS_FRAMEWORK_ETAG_INVALID,
)
.with_fix("Set 'frameworkEtag' to 'strip' (the default) or another listed value.")
.with_quoted_words();

/// The shared options of a PHP framework target entry, parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhpOptions {
    /// The spaces of one indentation level, from 1 to 8.
    pub indent_spaces: usize,
    /// Whose value rules the generated validation uses.
    pub rules: RulesMode,
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// What happens to an `ETag` the framework adds.
    pub framework_etag: FrameworkEtagMode,
    /// False leaves a request the contract does not serve to the app.
    pub catch_all: bool,
    /// The members the target's own option keys name, raw, for the target to read.
    pub own: JsonObject,
}

impl Default for PhpOptions {
    fn default() -> Self {
        Self {
            indent_spaces: DEFAULT_INDENT_SPACES,
            rules: RulesMode::default(),
            responses: ResponsesMode::default(),
            body_validation: false,
            framework_etag: FrameworkEtagMode::default(),
            catch_all: true,
            own: JsonObject::new(),
        }
    }
}

/// The options of a PHP framework target entry: the shared ones read here, and the members of
/// `own_keys` handed on raw.
///
/// # Errors
///
/// [`Refused`] with every refusal found: an option that is not an object, an unknown key, a value
/// outside its set, and each option a PHP target refuses by name.
pub(crate) fn parse_php_options(
    raw: Option<&JsonValue>,
    target: TargetId,
    own_keys: &[&str],
) -> Result<PhpOptions, Refused> {
    let absent = JsonValue::object([]);

    let JsonValue::Object(options) = raw.unwrap_or(&absent) else {
        return Err(Refused(vec![
            Refusal::new(
                target_refusal_code::OPTIONS_INVALID,
                "The target options are not an object.",
                "Write the target's `options` as an object, or leave it out.",
            )
            .with_member(""),
        ]));
    };

    let mut refusals = refuse_unknown_keys(options, target, own_keys);
    let indent_spaces = read_indent(options, &mut refusals);
    let rules = read_enumerated_option(options, &RULES_OPTION, &mut refusals);
    let responses = read_enumerated_option(options, &RESPONSES_OPTION, &mut refusals);
    let framework_etag = read_enumerated_option(options, &FRAMEWORK_ETAG_OPTION, &mut refusals);
    let body_validation = read_flag(options, BODY_VALIDATION_KEY, false, &mut refusals);
    let catch_all = read_flag(options, CATCH_ALL_KEY, true, &mut refusals);

    refuse_unsupported_keys(options, target, &mut refusals);

    if !refusals.is_empty() {
        return Err(Refused(refusals));
    }

    Ok(PhpOptions {
        indent_spaces,
        rules,
        responses,
        body_validation,
        framework_etag,
        catch_all,
        own: own_members(options, own_keys),
    })
}

fn refuse_unknown_keys(options: &JsonObject, target: TargetId, own_keys: &[&str]) -> Vec<Refusal> {
    let known: Vec<&str> = SHARED_OPTION_KEYS.iter().chain(own_keys).copied().collect();
    let listed = known
        .iter()
        .map(|key| format!("'{key}'"))
        .collect::<Vec<_>>()
        .join(", ");

    options
        .iter()
        .map(|(key, _)| key.as_str())
        .filter(|key| !known.contains(key))
        .map(|key| {
            Refusal::new(
                target_refusal_code::OPTIONS_UNKNOWN,
                format!(
                    "The option '{key}' is not one the {target} target knows; it takes {listed}."
                ),
                format!("Remove '{key}' from the target's `options`."),
            )
            .with_member(IrLocation::root().below(&[key]).member)
        })
        .collect()
}

fn read_indent(options: &JsonObject, refusals: &mut Vec<Refusal>) -> usize {
    let Some(written) = options.get(INDENT_KEY) else {
        return DEFAULT_INDENT_SPACES;
    };

    if let Some(spaces) = indent_spaces_of(written) {
        return spaces;
    }

    refusals.push(
        Refusal::new(
            refusal_code::OPTIONS_INDENT_INVALID,
            format!(
                "The option 'indent' is {}, not a number of spaces from 1 to {MAX_INDENT_SPACES_BYTE}.",
                stringify_json(written)
            ),
            format!(
                "Set 'indent' to a whole number of spaces, or leave it out for {DEFAULT_INDENT_SPACES}."
            ),
        )
        .with_member(format!("/{INDENT_KEY}")),
    );

    DEFAULT_INDENT_SPACES
}

fn indent_spaces_of(written: &JsonValue) -> Option<usize> {
    let JsonValue::Number(number) = written else {
        return None;
    };

    if !number.is_integer() {
        return None;
    }

    (1..=MAX_INDENT_SPACES_BYTE)
        .find(|spaces| (f64::from(*spaces)..f64::from(*spaces) + 1.0).contains(&number.to_f64()))
        .map(usize::from)
}

fn read_flag(options: &JsonObject, key: &str, default: bool, refusals: &mut Vec<Refusal>) -> bool {
    let Some(written) = options.get(key) else {
        return default;
    };

    if let JsonValue::Bool(flag) = written {
        return *flag;
    }

    refusals.push(
        Refusal::new(
            format!("options.{key}.invalid"),
            format!(
                "The option '{key}' is {}, not true or false.",
                stringify_json(written)
            ),
            format!("Set '{key}' to true or false (the default is {default})."),
        )
        .with_member(format!("/{key}")),
    );

    default
}

fn refuse_unsupported_keys(options: &JsonObject, target: TargetId, refusals: &mut Vec<Refusal>) {
    if options.contains_key(LAYOUT_KEY) {
        refusals.push(refuse_unsupported(
            refusal_code::OPTIONS_LAYOUT_UNSUPPORTED,
            LAYOUT_KEY,
            format!(
                "The option 'layout' is set; the {target} target writes one file per class under its PSR-4 directory, the only layout Composer loads, and takes no other."
            ),
        ));
    }

    if let Some(handlers) = options.get(HANDLERS_KEY)
        && handlers.as_text() != Some(PER_RESOURCE)
    {
        refusals.push(refuse_unsupported(
            refusal_code::OPTIONS_HANDLERS_UNSUPPORTED,
            HANDLERS_KEY,
            format!(
                "The option 'handlers' is {}; the {target} target groups operations per resource only (ADR 0007 'perResource'), and 'perOperation' waits for an app that needs it.",
                stringify_json(handlers)
            ),
        ));
    }

    for key in NAMING_KEYS.iter().filter(|key| options.contains_key(key)) {
        refusals.push(refuse_unsupported(
            refusal_code::OPTIONS_NAMING_UNSUPPORTED,
            key,
            format!(
                "The naming option '{key}' is not taken by the {target} target yet: it names PHP with the defaults of ADR 0007, which the shared naming vectors test."
            ),
        ));
    }
}

fn refuse_unsupported(code: &str, key: &str, message: String) -> Refusal {
    let fix = if key == HANDLERS_KEY {
        "Set 'handlers' to 'perResource', or leave it out.".to_owned()
    } else {
        format!("Remove '{key}' from the target's `options`.")
    };

    Refusal::new(code, message, fix).with_member(format!("/{key}"))
}

fn own_members(options: &JsonObject, own_keys: &[&str]) -> JsonObject {
    JsonObject::from_members(
        options
            .iter()
            .filter(|(key, _)| own_keys.contains(&key.as_str()))
            .map(|(key, value)| (key.as_str(), value.clone())),
    )
}

#[cfg(test)]
mod tests {
    use seampact_json::JsonNumber;

    use super::*;

    const SYMFONY: TargetId = TargetId::new("symfony");

    fn parse(options: &JsonValue, own_keys: &[&str]) -> Result<PhpOptions, Refused> {
        parse_php_options(Some(options), SYMFONY, own_keys)
    }

    fn written(members: &[(&str, JsonValue)]) -> JsonValue {
        JsonValue::object(members.iter().cloned())
    }

    fn refused_codes(options: &JsonValue) -> Vec<String> {
        let Err(Refused(refusals)) = parse(options, &[]) else {
            panic!("the options were not refused");
        };
        let mut codes: Vec<String> = refusals.into_iter().map(|refusal| refusal.code).collect();

        codes.sort();

        codes
    }

    #[test]
    fn left_out_options_take_their_defaults() {
        assert_eq!(parse(&written(&[]), &[]), Ok(PhpOptions::default()));
        assert_eq!(
            parse_php_options(None, SYMFONY, &[]),
            Ok(PhpOptions::default())
        );
    }

    #[test]
    fn a_target_key_is_known_and_handed_on_raw() {
        let options = written(&[
            ("routes", JsonValue::text("warn")),
            ("indent", JsonValue::Number(JsonNumber::from_i64(2))),
        ]);
        let parsed = parse(&options, &["routes"]).expect("both keys are known");

        assert_eq!(parsed.indent_spaces, 2);
        assert_eq!(
            parsed.own,
            JsonObject::from_members([("routes", JsonValue::text("warn"))])
        );
    }

    #[test]
    fn each_refused_option_is_named() {
        let cases = [
            (("package", JsonValue::text("x")), "options.unknown"),
            (
                ("namespace", JsonValue::text("App\\Other")),
                "options.unknown",
            ),
            (
                ("indent", JsonValue::Number(JsonNumber::from_i64(9))),
                "options.indent.invalid",
            ),
            (("indent", JsonValue::text("4")), "options.indent.invalid"),
            (
                ("rules", JsonValue::text("strict")),
                "options.rules.invalid",
            ),
            (
                ("responses", JsonValue::text("loud")),
                "options.responses.invalid",
            ),
            (
                ("frameworkEtag", JsonValue::Bool(true)),
                "options.frameworkEtag.invalid",
            ),
            (
                ("bodyValidation", JsonValue::text("yes")),
                "options.bodyValidation.invalid",
            ),
            (
                ("catchAll", JsonValue::text("yes")),
                "options.catchAll.invalid",
            ),
            (
                ("layout", JsonValue::text("flat")),
                "options.layout.unsupported",
            ),
            (
                ("handlers", JsonValue::text("perOperation")),
                "options.handlers.unsupported",
            ),
            (
                ("suffixes", JsonValue::object([])),
                "options.naming.unsupported",
            ),
        ];

        for ((key, value), code) in cases {
            assert_eq!(
                refused_codes(&written(&[(key, value)])),
                [code],
                "option {key}"
            );
        }
    }

    #[test]
    fn handlers_per_resource_is_accepted() {
        let options = written(&[("handlers", JsonValue::text("perResource"))]);

        assert_eq!(parse(&options, &[]), Ok(PhpOptions::default()));
    }

    #[test]
    fn an_unknown_key_names_the_target_and_its_keys_at_the_option() {
        let Err(Refused(refusals)) =
            parse(&written(&[("package", JsonValue::text("x"))]), &["routes"])
        else {
            panic!("the option was not refused");
        };

        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].member.as_deref(), Some("/package"));
        assert!(
            refusals[0].message.starts_with(
                "The option 'package' is not one the symfony target knows; it takes 'indent', 'layout'"
            ),
            "{}",
            refusals[0].message
        );
        assert!(refusals[0].message.ends_with("'enumCase', 'routes'."));
    }

    #[test]
    fn a_word_outside_an_enumerated_option_is_refused_with_the_words_quoted() {
        let Err(Refused(refusals)) = parse(&written(&[("rules", JsonValue::text("strict"))]), &[])
        else {
            panic!("the option was not refused");
        };

        assert_eq!(
            refusals[0].message,
            "The option 'rules' is \"strict\", not one of 'native', 'seampact-consistent'."
        );
        assert_eq!(
            refusals[0].fix,
            "Set 'rules' to 'native' (the default) or another listed value."
        );
    }

    #[test]
    fn options_that_are_not_an_object_are_refused() {
        let Err(Refused(refusals)) = parse(&JsonValue::text("x"), &[]) else {
            panic!("the options were not refused");
        };

        assert_eq!(refusals[0].code, "options.invalid");
    }
}
