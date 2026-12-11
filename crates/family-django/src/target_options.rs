//! The options and artefact switches every Django target reads, each unknown key and each value
//! the target does not take refused by name. The run-time defaults (`responses`,
//! `bodyValidation`, `frameworkEtag`, `catchAll`, the boot check's parts) go into the boundary's
//! declaration; `routeHelpers` decides the `routes` module. A target reads its own keys (`rules`,
//! Ninja's `views`) from the options object itself.
//!
//! The artefact switches arrive parsed, as an [`ArtefactSet`] over the target's declarations:
//! the app config refuses an artefact the target does not declare before the target runs, so the
//! 1.x refusal of an unknown switch has no counterpart here. The target declares
//! [`BOOT_CHECK_ARTEFACT`], [`ACCESS_HOOKS_ARTEFACT`] and [`ROUTE_HELPERS_ARTEFACT`] on by
//! default, so a switch in the other state is a switch the entry wrote.

use seampact_code_model::Expression;
use seampact_family_python::hooks_fail_the_boot;
use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_plan::refusal_code::{
    OPTIONS_BODY_VALIDATION_INVALID, OPTIONS_CATCH_ALL_INVALID, OPTIONS_FRAMEWORK_ETAG_INVALID,
    OPTIONS_RESPONSES_INVALID,
};
use seampact_plan::server_forms::{ARTEFACT_SWITCH_FIX, Delivery, Refusals};
use seampact_plan::target_options::{
    EnumeratedOption, FrameworkEtagMode, ResponsesMode, read_enumerated_option,
};
use seampact_target::{
    ArtefactId, ArtefactSet, FrameworkRouteCheck, HookBootCheck, IrLocation, Refusal, TargetId,
    refusal_code as target_refusal_code,
};

/// The refusal code of a naming option, which a Django target does not take.
pub const OPTIONS_NAMING_UNSUPPORTED: &str = "options.naming.unsupported";

/// The refusal code of the `layout` option, which a Django target does not take.
pub const OPTIONS_LAYOUT_UNSUPPORTED: &str = "options.layout.unsupported";

/// The `bootCheck` artefact.
pub const BOOT_CHECK_ARTEFACT: ArtefactId = ArtefactId::new("bootCheck");

/// The `accessHooks` artefact.
pub const ACCESS_HOOKS_ARTEFACT: ArtefactId = ArtefactId::new("accessHooks");

/// The `routeHelpers` artefact.
pub const ROUTE_HELPERS_ARTEFACT: ArtefactId = ArtefactId::new("routeHelpers");

const OPTIONS_KEY: &str = "options";
const HANDLERS_KEY: &str = "handlers";
const PER_RESOURCE: &str = "perResource";
const INDENT_KEY: &str = "indent";
const INDENT_SPACES: f64 = 4.0;
const NAMING_KEYS: [&str; 3] = ["suffixes", "escape", "enumCase"];
const LAYOUT_KEY: &str = "layout";
const RESPONSES_KEY: &str = "responses";
const BODY_VALIDATION_KEY: &str = "bodyValidation";
const FRAMEWORK_ETAG_KEY: &str = "frameworkEtag";
const CATCH_ALL_KEY: &str = "catchAll";
const SHARED_OPTIONS: [&str; 4] = [
    RESPONSES_KEY,
    BODY_VALIDATION_KEY,
    FRAMEWORK_ETAG_KEY,
    CATCH_ALL_KEY,
];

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

/// The boot check, on unless `bootCheck: false`; its framework-route and hook parts each turned
/// off alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootCheck {
    /// Whether the boot check runs.
    pub enabled: bool,
    /// Whether it checks the app's routes outside the contract.
    pub framework_routes: bool,
    /// Whether it fails the boot on a missing hook.
    pub hooks: bool,
}

impl Default for BootCheck {
    fn default() -> Self {
        Self {
            enabled: true,
            framework_routes: true,
            hooks: true,
        }
    }
}

/// One run-time default as the boundary declaration's attribute and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunTimeOption {
    /// The attribute of the boundary class.
    pub attribute: &'static str,
    /// Its Python literal.
    pub value: Expression,
}

/// The shared options and artefact switches of a Django target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DjangoTargetOptions {
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// What happens to an `ETag` the framework adds.
    pub framework_etag: FrameworkEtagMode,
    /// False leaves a request the contract does not serve to the app.
    pub catch_all: bool,
    /// Whether the `routes` module is written.
    pub route_helpers: bool,
    /// The boot check.
    pub boot_check: BootCheck,
}

impl Default for DjangoTargetOptions {
    fn default() -> Self {
        Self {
            responses: ResponsesMode::default(),
            body_validation: false,
            framework_etag: FrameworkEtagMode::default(),
            catch_all: true,
            route_helpers: true,
            boot_check: BootCheck::default(),
        }
    }
}

impl DjangoTargetOptions {
    /// Each run-time default as the boundary declaration's attribute and its Python literal.
    #[must_use]
    pub fn run_time_options(&self) -> Vec<RunTimeOption> {
        vec![
            run_time_option(
                "responses",
                Expression::StringLiteral(self.responses.as_str().to_owned()),
            ),
            run_time_option("body_validation", Expression::Boolean(self.body_validation)),
            run_time_option(
                "framework_etag",
                Expression::StringLiteral(self.framework_etag.as_str().to_owned()),
            ),
            run_time_option("catch_all", Expression::Boolean(self.catch_all)),
            run_time_option("boot_check", Expression::Boolean(self.boot_check.enabled)),
            run_time_option(
                "boot_check_framework_routes",
                Expression::Boolean(self.boot_check.framework_routes),
            ),
            run_time_option(
                "boot_check_hooks",
                Expression::Boolean(self.boot_check.hooks),
            ),
        ]
    }
}

fn run_time_option(attribute: &'static str, value: Expression) -> RunTimeOption {
    RunTimeOption { attribute, value }
}

/// What a Django target's options are read from.
#[derive(Debug, Clone, Copy)]
pub struct DjangoOptionsInput<'run> {
    /// The target, named by the refusals.
    pub target: TargetId,
    /// The keys the target reads itself.
    pub own_options: &'run [&'run str],
    /// The entry's options.
    pub options: &'run JsonObject,
    /// The artefacts the entry switches on.
    pub artefacts: &'run ArtefactSet,
    /// The level of `artefacts.bootCheck.hooks`.
    pub hook_check: HookBootCheck,
    /// The framework-route check of `artefacts.bootCheck.frameworkRoutes`.
    pub framework_routes: &'run FrameworkRouteCheck,
}

/// The shared options and artefacts of `input`'s target; a value it does not take is refused and
/// reads as the default.
pub fn django_target_options(
    input: &DjangoOptionsInput<'_>,
    refusals: &mut Refusals,
) -> DjangoTargetOptions {
    let options = input.options;

    for key in options.keys() {
        refuse_key(input, key, refusals);
    }

    refuse_unsupported_values(options, refusals);

    let responses = read_choice(options, &RESPONSES_OPTION, RESPONSES_KEY, refusals);
    let body_validation = read_flag(
        options,
        BODY_VALIDATION_KEY,
        OPTIONS_BODY_VALIDATION_INVALID,
        false,
        refusals,
    );
    let framework_etag = read_choice(
        options,
        &FRAMEWORK_ETAG_OPTION,
        FRAMEWORK_ETAG_KEY,
        refusals,
    );
    let catch_all = read_flag(
        options,
        CATCH_ALL_KEY,
        OPTIONS_CATCH_ALL_INVALID,
        true,
        refusals,
    );

    refuse_native_access(input.artefacts, refusals);

    DjangoTargetOptions {
        responses,
        body_validation,
        framework_etag,
        catch_all,
        route_helpers: input.artefacts.is_on(ROUTE_HELPERS_ARTEFACT),
        boot_check: BootCheck {
            enabled: input.artefacts.is_on(BOOT_CHECK_ARTEFACT),
            framework_routes: *input.framework_routes != FrameworkRouteCheck::Off,
            hooks: hooks_fail_the_boot(input.hook_check, refusals),
        },
    }
}

fn refuse_key(input: &DjangoOptionsInput<'_>, key: &str, refusals: &mut Refusals) {
    let target = input.target;

    if NAMING_KEYS.contains(&key) {
        refusals.add(
            OPTIONS_NAMING_UNSUPPORTED,
            format!(
                "The naming option '{key}' is not taken by the {target} target: it names Python with the defaults of ADR 0007, which the shared naming vectors test."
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
            &remove_key_fix(LAYOUT_KEY),
            &option_location(LAYOUT_KEY),
        );
    } else if !is_known_key(input.own_options, key) {
        let known = known_keys(input.own_options).join("', '");

        refusals.add(
            target_refusal_code::OPTIONS_UNKNOWN,
            format!("The option '{key}' is not one the {target} target knows; it takes '{known}'."),
            &remove_key_fix(key),
            &option_location(key),
        );
    }
}

fn known_keys<'run>(own_options: &[&'run str]) -> Vec<&'run str> {
    [HANDLERS_KEY, INDENT_KEY]
        .into_iter()
        .chain(own_options.iter().copied())
        .chain(SHARED_OPTIONS)
        .collect()
}

fn is_known_key(own_options: &[&str], key: &str) -> bool {
    known_keys(own_options).contains(&key)
}

fn remove_key_fix(key: &str) -> String {
    format!("Remove '{key}' from the target's `options`.")
}

fn option_location(key: &str) -> IrLocation {
    IrLocation::root().below(&[OPTIONS_KEY, key])
}

// `handlers` other than `perResource` and `indent` other than 4 wait for a consumer.
fn refuse_unsupported_values(options: &JsonObject, refusals: &mut Refusals) {
    if let Some(handlers) = options
        .get(HANDLERS_KEY)
        .filter(|handlers| handlers.as_text() != Some(PER_RESOURCE))
    {
        refusals.waiting(
            "options.handlers",
            &format!("The option 'handlers: {}'", stringify_json(handlers)),
            &option_location(HANDLERS_KEY),
            Delivery::Consumer,
        );
    }

    if let Some(indent) = options.get(INDENT_KEY).filter(|indent| !is_four(indent)) {
        refusals.waiting(
            "options.indent",
            &format!("The option 'indent: {}'", stringify_json(indent)),
            &option_location(INDENT_KEY),
            Delivery::Consumer,
        );
    }
}

fn is_four(value: &JsonValue) -> bool {
    matches!(value, JsonValue::Number(number) if (number.to_f64() - INDENT_SPACES).abs() < f64::EPSILON)
}

// An accessHooks switched off asks for native access, which waits for a consumer.
fn refuse_native_access(artefacts: &ArtefactSet, refusals: &mut Refusals) {
    if artefacts.is_on(ACCESS_HOOKS_ARTEFACT) {
        return;
    }

    refusals.waiting_with_fix(
        "artefacts.accessHooks",
        "Native access instead of hooks ('accessHooks: false')",
        &IrLocation::root().below(&["artefacts", ACCESS_HOOKS_ARTEFACT.as_str()]),
        Delivery::Consumer,
        ARTEFACT_SWITCH_FIX,
    );
}

// A word outside the set is refused at `/options/<key>` and reads as the default.
fn read_choice<Value: Copy + Default>(
    options: &JsonObject,
    option: &EnumeratedOption<Value>,
    key: &str,
    refusals: &mut Refusals,
) -> Value {
    let mut found: Vec<Refusal> = Vec::new();
    let value = read_enumerated_option(options, option, &mut found);

    for refusal in found {
        refusals.add(
            &refusal.code,
            refusal.message,
            &refusal.fix,
            &option_location(key),
        );
    }

    value
}

fn read_flag(
    options: &JsonObject,
    key: &str,
    invalid_code: &str,
    default: bool,
    refusals: &mut Refusals,
) -> bool {
    let Some(written) = options.get(key) else {
        return default;
    };

    if let JsonValue::Bool(flag) = written {
        return *flag;
    }

    refusals.add(
        invalid_code,
        format!(
            "The option '{key}' is {}, not true or false.",
            stringify_json(written)
        ),
        &format!("Set '{key}' to true or false (the default is {default})."),
        &option_location(key),
    );

    default
}
