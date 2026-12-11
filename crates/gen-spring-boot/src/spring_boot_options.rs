//! The options of a spring-boot target entry (`SpringBootOptions.kt`, ADR 0022 "Options and
//! registration").

use seampact_json::{JsonObject, JsonValue, js_integer_in_range, stringify_json};
use seampact_plan::refusal_code as plan_refusal_code;
use seampact_plan::target_options::{
    EnumeratedOption, FrameworkEtagMode, ResponsesMode, read_enumerated_option,
};
use seampact_target::{IrLocation, Refusal, Refused, refusal_code as target_refusal_code};

use crate::refusal_code;
use crate::security_types::SpringSecurityMode;

/// The number of spaces of one indentation level when the entry leaves `indent` out.
pub const DEFAULT_INDENT_SPACES: usize = 4;

const MAX_INDENT_SPACES: i64 = 8;
const PACKAGE_KEY: &str = "package";
const INDENT_KEY: &str = "indent";
const LAYOUT_KEY: &str = "layout";
const RESPONSES_KEY: &str = "responses";
const BODY_VALIDATION_KEY: &str = "bodyValidation";
const FRAMEWORK_ETAG_KEY: &str = "frameworkEtag";
const CATCH_ALL_KEY: &str = "catchAll";
const SPRING_SECURITY_KEY: &str = "springSecurity";
const MATCHERS_KEY: &str = "matchers";
const HANDLERS_KEY: &str = "handlers";
const PER_RESOURCE: &str = "perResource";
const NAMING_KEYS: [&str; 3] = ["suffixes", "escape", "enumCase"];

/// The keys the target knows, in the order its refusal lists them.
const KNOWN_KEYS: [&str; 12] = [
    PACKAGE_KEY,
    INDENT_KEY,
    LAYOUT_KEY,
    RESPONSES_KEY,
    BODY_VALIDATION_KEY,
    FRAMEWORK_ETAG_KEY,
    CATCH_ALL_KEY,
    SPRING_SECURITY_KEY,
    HANDLERS_KEY,
    NAMING_KEYS[0],
    NAMING_KEYS[1],
    NAMING_KEYS[2],
];

// The words `SourceVersion.isName` refuses at release 21: keywords and the three literals.
const JAVA_RESERVED_WORDS: [&str; 54] = [
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "void",
    "volatile",
    "while",
    "_",
    "true",
    "false",
    "null",
];

const RESPONSES_OPTION: EnumeratedOption<ResponsesMode> = EnumeratedOption::new(
    RESPONSES_KEY,
    &[
        ("strict", ResponsesMode::Strict),
        ("warn", ResponsesMode::Warn),
    ],
    plan_refusal_code::OPTIONS_RESPONSES_INVALID,
)
.with_fix("Set 'responses' to 'strict' (the default) or another listed value.")
.with_quoted_words();

const FRAMEWORK_ETAG_OPTION: EnumeratedOption<FrameworkEtagMode> = EnumeratedOption::new(
    FRAMEWORK_ETAG_KEY,
    &[
        ("strip", FrameworkEtagMode::Strip),
        ("keep", FrameworkEtagMode::Keep),
    ],
    plan_refusal_code::OPTIONS_FRAMEWORK_ETAG_INVALID,
)
.with_fix("Set 'frameworkEtag' to 'strip' (the default) or another listed value.")
.with_quoted_words();

/// The options of a spring-boot target entry, validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpringBootOptions {
    /// The Java package of the generated code.
    pub package_name: String,
    /// The spaces of one indentation level, from 1 to 8.
    pub indent_spaces: usize,
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// What happens to an `ETag` the framework adds.
    pub framework_etag: FrameworkEtagMode,
    /// False leaves a request the contract does not serve to the app.
    pub catch_all: bool,
    /// Whether the Spring Security beans are generated, and the opt-in customizer with them.
    pub spring_security: SpringSecurityMode,
}

/// The options of a spring-boot target entry (`SpringBootOptions.parse`).
///
/// # Errors
///
/// [`Refused`] with every refusal found: options that are not an object, an unknown key, a
/// missing or invalid `package`, a value outside its set, and each option the target refuses by
/// name.
pub(crate) fn parse_spring_boot_options(
    raw: Option<&JsonValue>,
) -> Result<SpringBootOptions, Refused> {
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
    let mut refusals = refuse_unknown_keys(options);
    let package_name = read_package(options, &mut refusals);
    let indent_spaces = read_indent(options, &mut refusals);
    let responses = read_enumerated_option(options, &RESPONSES_OPTION, &mut refusals);
    let framework_etag = read_enumerated_option(options, &FRAMEWORK_ETAG_OPTION, &mut refusals);
    let body_validation = read_flag(options, BODY_VALIDATION_KEY, false, &mut refusals);
    let catch_all = read_flag(options, CATCH_ALL_KEY, true, &mut refusals);
    let spring_security = read_spring_security(options, &mut refusals);

    refuse_unsupported_keys(options, &mut refusals);

    match package_name {
        Some(package_name) if refusals.is_empty() => Ok(SpringBootOptions {
            package_name,
            indent_spaces,
            responses,
            body_validation,
            framework_etag,
            catch_all,
            spring_security,
        }),
        _ => Err(Refused(refusals)),
    }
}

fn refuse_unknown_keys(options: &JsonObject) -> Vec<Refusal> {
    let listed = KNOWN_KEYS
        .iter()
        .map(|key| format!("'{key}'"))
        .collect::<Vec<_>>()
        .join(", ");

    options
        .keys()
        .map(String::as_str)
        .filter(|key| !KNOWN_KEYS.contains(key))
        .map(|key| {
            Refusal::new(
                target_refusal_code::OPTIONS_UNKNOWN,
                format!(
                    "The option '{key}' is not one the spring-boot target knows; it takes {listed}."
                ),
                format!("Remove '{key}' from the target's `options`."),
            )
            .with_member(IrLocation::root().below(&[key]).member)
        })
        .collect()
}

fn read_package(options: &JsonObject, refusals: &mut Vec<Refusal>) -> Option<String> {
    let at = IrLocation::root().below(&[PACKAGE_KEY]).member;
    let Some(written) = options.get(PACKAGE_KEY) else {
        refusals.push(
            Refusal::new(
                refusal_code::OPTIONS_PACKAGE_MISSING,
                "The option 'package' is missing; the spring-boot target has no default package.",
                "Set 'package' to the Java package of the generated code, such as 'com.acme.tasks.api'.",
            )
            .with_member(at),
        );

        return None;
    };

    if let Some(name) = written.as_text().filter(|name| is_java_package_name(name)) {
        return Some(name.to_owned());
    }

    refusals.push(
        Refusal::new(
            refusal_code::OPTIONS_PACKAGE_INVALID,
            format!(
                "The option 'package' is {}, not a Java package name.",
                stringify_json(written)
            ),
            "Set 'package' to dot-separated Java identifiers that are not keywords, such as 'com.acme.tasks.api'.",
        )
        .with_member(at),
    );

    None
}

// `SourceVersion.isName`: dot-separated identifiers, none a keyword or a literal.
fn is_java_package_name(name: &str) -> bool {
    name.split('.').all(|segment| {
        let mut characters = segment.chars();
        let starts_well = characters
            .next()
            .is_some_and(|first| first.is_alphabetic() || first == '_' || first == '$');

        starts_well
            && characters.all(|rest| rest.is_alphanumeric() || rest == '_' || rest == '$')
            && !JAVA_RESERVED_WORDS.contains(&segment)
    })
}

fn read_indent(options: &JsonObject, refusals: &mut Vec<Refusal>) -> usize {
    let Some(written) = options.get(INDENT_KEY) else {
        return DEFAULT_INDENT_SPACES;
    };
    let spaces = match written {
        JsonValue::Number(number) => js_integer_in_range(number, 1..=MAX_INDENT_SPACES)
            .ok()
            .and_then(|spaces| usize::try_from(spaces).ok()),
        _ => None,
    };

    if let Some(spaces) = spaces {
        return spaces;
    }

    refusals.push(
        Refusal::new(
            "options.indent.invalid",
            format!(
                "The option 'indent' is {}, not a number of spaces from 1 to {MAX_INDENT_SPACES}.",
                stringify_json(written)
            ),
            format!(
                "Set 'indent' to a whole number of spaces, or leave it out for {DEFAULT_INDENT_SPACES}."
            ),
        )
        .with_member(IrLocation::root().below(&[INDENT_KEY]).member),
    );

    DEFAULT_INDENT_SPACES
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
        .with_member(IrLocation::root().below(&[key]).member),
    );

    default
}

fn read_spring_security(options: &JsonObject, refusals: &mut Vec<Refusal>) -> SpringSecurityMode {
    // The 1.x build plugin reads the compile classpath when the key is absent and sets it on with
    // Spring Security there; the command line has no classpath, so an absent key is on, as the
    // recorded trees are.
    let Some(written) = options.get(SPRING_SECURITY_KEY) else {
        return SpringSecurityMode::On;
    };

    match written {
        JsonValue::Bool(true) => return SpringSecurityMode::On,
        JsonValue::Bool(false) => return SpringSecurityMode::Off,
        JsonValue::Object(members) if members.len() == 1 => match members.get(MATCHERS_KEY) {
            Some(JsonValue::Bool(true)) => return SpringSecurityMode::OnWithMatchers,
            Some(JsonValue::Bool(false)) => return SpringSecurityMode::On,
            _ => {}
        },
        _ => {}
    }

    refusals.push(
        Refusal::new(
            refusal_code::OPTIONS_SPRING_SECURITY_INVALID,
            format!(
                "The option 'springSecurity' is {}, not true, false or {{ matchers: true }}.",
                stringify_json(written)
            ),
            "Set 'springSecurity' to true, false or { matchers: true }, or leave it out and let the build plugin read the classpath.",
        )
        .with_member(IrLocation::root().below(&[SPRING_SECURITY_KEY]).member),
    );

    SpringSecurityMode::Off
}

fn refuse_unsupported_keys(options: &JsonObject, refusals: &mut Vec<Refusal>) {
    if let Some(layout) = options.get(LAYOUT_KEY) {
        refusals.push(refuse_unsupported(
            "options.layout.unsupported",
            LAYOUT_KEY,
            format!(
                "The option 'layout' is {}; the spring-boot target writes one file per public type under its package directory, the only layout Java allows, and takes no other yet.",
                stringify_json(layout)
            ),
            format!("Remove '{LAYOUT_KEY}' from the target's `options`."),
        ));
    }

    if let Some(handlers) = options
        .get(HANDLERS_KEY)
        .filter(|handlers| handlers.as_text() != Some(PER_RESOURCE))
    {
        refusals.push(refuse_unsupported(
            "options.handlers.unsupported",
            HANDLERS_KEY,
            format!(
                "The option 'handlers' is {}; the spring-boot target groups operations per resource only (ADR 0007 'perResource'), and 'perTag' and 'perOperation' wait for a consumer.",
                stringify_json(handlers)
            ),
            "Set 'handlers' to 'perResource', or leave it out.".to_owned(),
        ));
    }

    for key in NAMING_KEYS.iter().filter(|key| options.contains_key(key)) {
        refusals.push(refuse_unsupported(
            "options.naming.unsupported",
            key,
            format!(
                "The naming option '{key}' is not taken by the spring-boot target yet: it names Java with the defaults of ADR 0007, which the shared naming vectors test."
            ),
            format!("Remove '{key}' from the target's `options`."),
        ));
    }
}

fn refuse_unsupported(code: &str, key: &str, message: String, fix: String) -> Refusal {
    Refusal::new(code, message, fix).with_member(IrLocation::root().below(&[key]).member)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(members: &[(&str, JsonValue)]) -> JsonValue {
        JsonValue::object(members.iter().cloned())
    }

    fn refused_codes(options: &JsonValue) -> Vec<String> {
        let Err(Refused(refusals)) = parse_spring_boot_options(Some(options)) else {
            panic!("the options were not refused");
        };

        refusals.into_iter().map(|refusal| refusal.code).collect()
    }

    #[test]
    fn the_package_is_the_only_required_option() {
        let options = parse_spring_boot_options(Some(&written(&[(
            "package",
            JsonValue::text("com.acme.tasks"),
        )])))
        .expect("the package alone is enough");

        assert_eq!(options.package_name, "com.acme.tasks");
        assert_eq!(options.indent_spaces, DEFAULT_INDENT_SPACES);
        assert_eq!(options.spring_security, SpringSecurityMode::On);
    }

    #[test]
    fn a_missing_or_keyword_package_is_refused_by_name() {
        assert_eq!(refused_codes(&written(&[])), ["options.package.missing"]);
        assert_eq!(
            refused_codes(&written(&[("package", JsonValue::text("com.class.api"))])),
            ["options.package.invalid"]
        );
    }

    #[test]
    fn spring_security_reads_a_flag_or_the_matchers_member() {
        let read = |value: JsonValue| {
            parse_spring_boot_options(Some(&written(&[
                ("package", JsonValue::text("a.b")),
                ("springSecurity", value),
            ])))
            .map(|options| options.spring_security)
        };

        assert_eq!(read(JsonValue::Bool(true)), Ok(SpringSecurityMode::On));
        assert_eq!(
            read(written(&[("matchers", JsonValue::Bool(true))])),
            Ok(SpringSecurityMode::OnWithMatchers)
        );
        assert!(read(JsonValue::text("on")).is_err());
    }
}
