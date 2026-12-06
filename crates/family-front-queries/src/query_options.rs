//! The options every front query target reads (ADR 0021 "Options, artefacts and their
//! defaults"): the query library, which is required, the switches that turn off each behaviour
//! shaping the app's cache or data, and `keys.root`. Each target names its libraries, its own
//! option keys, and the pairs it refuses.

use seampact_js::js_key_order;
use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_plan::target_options::{
    EnumeratedOption, FrontErrors, InfiniteMode, InvalidateMode, StaleTimeMode,
    read_enumerated_option, read_optional_enumerated_option,
};
use seampact_target::{IrLocation, Refusal, Refused, refusal_code as target_refusal_code};

use crate::query_libraries::QueryLibraries;
use crate::refusal_code;

const QUERY_KEY: &str = "query";
const KEYS_KEY: &str = "keys";
const ROOT_KEY: &str = "root";

const ERRORS_KEY: &str = "errors";
const INVALIDATE_KEY: &str = "invalidate";
const STALE_TIME_KEY: &str = "staleTime";
const INFINITE_KEY: &str = "infinite";

const ERRORS_OPTION: EnumeratedOption<FrontErrors> = EnumeratedOption::new(
    ERRORS_KEY,
    FrontErrors::VALUES,
    refusal_code::OPTIONS_ERRORS_INVALID,
);
const INVALIDATE_OPTION: EnumeratedOption<InvalidateMode> = EnumeratedOption::new(
    INVALIDATE_KEY,
    InvalidateMode::VALUES,
    refusal_code::OPTIONS_INVALIDATE_INVALID,
);
const STALE_TIME_OPTION: EnumeratedOption<StaleTimeMode> = EnumeratedOption::new(
    STALE_TIME_KEY,
    StaleTimeMode::VALUES,
    refusal_code::OPTIONS_STALE_TIME_INVALID,
);
const INFINITE_OPTION: EnumeratedOption<InfiniteMode> = EnumeratedOption::new(
    INFINITE_KEY,
    InfiniteMode::VALUES,
    refusal_code::OPTIONS_INFINITE_INVALID,
);

const SWITCH_KEYS: [&str; 4] = [ERRORS_KEY, INVALIDATE_KEY, STALE_TIME_KEY, INFINITE_KEY];

// The options only a query library's cache gives a meaning to (ADR 0021 "Plain fetch"), each with
// the code of its refusal.
const CACHE_ONLY_SWITCHES: [(&str, &str); 3] = [
    (STALE_TIME_KEY, refusal_code::OPTIONS_STALE_TIME_UNSUPPORTED),
    (INVALIDATE_KEY, refusal_code::OPTIONS_INVALIDATE_UNSUPPORTED),
    (INFINITE_KEY, refusal_code::OPTIONS_INFINITE_UNSUPPORTED),
];

/// The common switches' values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchSettings {
    /// Declared errors thrown into the library's error state, or the whole result as data.
    pub errors: FrontErrors,
    /// What a mutation invalidates.
    pub invalidate: InvalidateMode,
    /// How long a query stays fresh.
    pub stale_time: StaleTimeMode,
    /// Whether a paged query gets an infinite query.
    pub infinite: InfiniteMode,
}

/// A front target's parsed options: the library, every switch, the target's own options and the
/// first key segment when renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontQueryOptions<Own, Library> {
    /// The query library, one of the library table's.
    pub query: Library,
    /// The common switches; a library with no cache has `invalidate` and `infinite` off.
    pub switches: SwitchSettings,
    /// What the target's own keys read.
    pub own: Own,
    /// The first key segment; the api id when absent.
    pub keys_root: Option<String>,
}

/// What a front target's options parser is built from.
#[derive(Debug, Clone, Copy)]
pub struct FrontQueryOptionsSpec<Own, Library> {
    /// The target's own option keys, listed after the common switches.
    pub own_keys: &'static [&'static str],
    /// How the target reads its own keys (with [`read_enumerated_option`]).
    pub read_own_options: fn(raw: &JsonObject, refusals: &mut Vec<Refusal>) -> Own,
    /// The pairs of a library and a setting the target refuses, each by name.
    pub refuse_unsupported_pairs:
        fn(query: Library, switches: SwitchSettings, keys_root: Option<&str>) -> Vec<Refusal>,
}

/// The pairs of a target that refuses none.
#[must_use]
pub fn refuse_no_pairs<Library>(
    _query: Library,
    _switches: SwitchSettings,
    _keys_root: Option<&str>,
) -> Vec<Refusal> {
    Vec::new()
}

/// Parses a front target's options, every unknown key or value, a missing `query` and each
/// unsupported pair refused by name.
///
/// # Errors
///
/// [`Refused`] with every refusal at once, in the order the options are read.
pub fn parse_front_query_options<Own, Library: Copy>(
    raw: Option<&JsonValue>,
    libraries: &QueryLibraries<Library>,
    spec: &FrontQueryOptionsSpec<Own, Library>,
) -> Result<FrontQueryOptions<Own, Library>, Refused> {
    // Absent options read as `{}`, so a missing `query` is refused by its own code.
    let absent = JsonValue::object([]);
    let JsonValue::Object(options) = raw.unwrap_or(&absent) else {
        return Err(refused(vec![
            Refusal::new(
                target_refusal_code::OPTIONS_INVALID,
                "The target options are not an object.",
                format!(
                    "Write the target's `options` as an object with a `query` library: {}.",
                    libraries.words().join(", ")
                ),
            )
            .with_member(""),
        ]));
    };

    let mut known_keys: Vec<&str> = vec![QUERY_KEY];

    known_keys.extend(SWITCH_KEYS);
    known_keys.extend(spec.own_keys);
    known_keys.push(KEYS_KEY);

    let mut refusals: Vec<Refusal> = js_key_order(options.iter())
        .filter(|(key, _)| !known_keys.contains(&key.as_str()))
        .map(|(key, _)| refuse_unknown_option(key, &known_keys))
        .collect();
    let query = query_library_of(options, libraries, &mut refusals);
    let switches = SwitchSettings {
        errors: read_enumerated_option(options, &ERRORS_OPTION, &mut refusals),
        invalidate: read_enumerated_option(options, &INVALIDATE_OPTION, &mut refusals),
        stale_time: read_enumerated_option(options, &STALE_TIME_OPTION, &mut refusals),
        infinite: read_enumerated_option(options, &INFINITE_OPTION, &mut refusals),
    };
    let own = (spec.read_own_options)(options, &mut refusals);
    let keys_root = keys_root_of(options, &mut refusals);

    let is_uncached = libraries.is_uncached(options);

    if is_uncached {
        refuse_cache_options(options, keys_root.as_deref(), libraries, &mut refusals);
    } else if let Some(library) = query {
        refusals.extend((spec.refuse_unsupported_pairs)(
            library,
            switches,
            keys_root.as_deref(),
        ));
    }

    let Some(library) = query.filter(|_| refusals.is_empty()) else {
        return Err(refused(refusals));
    };

    // Plain fetch has no cache to refresh and no infinite hook.
    let library_switches = if is_uncached {
        SwitchSettings {
            invalidate: InvalidateMode::Off,
            infinite: InfiniteMode::Off,
            ..switches
        }
    } else {
        switches
    };

    Ok(FrontQueryOptions {
        query: library,
        switches: library_switches,
        own,
        keys_root,
    })
}

fn refuse_cache_options<Library>(
    raw: &JsonObject,
    keys_root: Option<&str>,
    libraries: &QueryLibraries<Library>,
    refusals: &mut Vec<Refusal>,
) {
    let no_cache = libraries.uncached;
    let cached = libraries
        .words()
        .into_iter()
        .filter(|each| *each != no_cache)
        .collect::<Vec<&str>>()
        .join(", ");

    for (key, code) in CACHE_ONLY_SWITCHES {
        if !raw.contains_key(key) {
            continue;
        }

        let fix = if cached.is_empty() {
            format!("Drop '{key}'.")
        } else {
            format!("Drop '{key}', or choose a query library: {cached}.")
        };

        refusals.push(
            Refusal::new(
                code,
                format!(
                    "The option '{key}' needs a query library's cache, which 'query: {no_cache}' has not."
                ),
                fix,
            )
            .with_member(IrLocation::root().below(&[key]).member),
        );
    }

    if keys_root.is_none() {
        return;
    }

    refusals.push(
        Refusal::new(
            refusal_code::OPTIONS_KEYS_ROOT_UNSUPPORTED,
            format!("The option 'keys.root' has no meaning with 'query: {no_cache}': plain fetch has no keys."),
            "Drop 'keys.root'.",
        )
        .with_member(IrLocation::root().below(&[KEYS_KEY, ROOT_KEY]).member),
    );
}

fn query_library_of<Library: Copy>(
    raw: &JsonObject,
    libraries: &QueryLibraries<Library>,
    refusals: &mut Vec<Refusal>,
) -> Option<Library> {
    if !raw.contains_key(QUERY_KEY) {
        refusals.push(
            Refusal::new(
                refusal_code::OPTIONS_QUERY_MISSING,
                "The option 'query' is missing: the target has no default query library.",
                format!("Set 'query' to one of {}.", libraries.words().join(", ")),
            )
            .with_member(IrLocation::root().below(&[QUERY_KEY]).member),
        );

        return None;
    }

    let option = EnumeratedOption::new(
        QUERY_KEY,
        libraries.values,
        refusal_code::OPTIONS_QUERY_INVALID,
    );

    read_optional_enumerated_option(raw, &option, refusals)
}

fn keys_root_of(raw: &JsonObject, refusals: &mut Vec<Refusal>) -> Option<String> {
    let keys = raw.get(KEYS_KEY)?;
    let keys_location = IrLocation::root().below(&[KEYS_KEY]);

    let JsonValue::Object(keys_members) = keys else {
        refusals.push(
            Refusal::new(
                refusal_code::OPTIONS_KEYS_INVALID,
                "The option 'keys' is not an object.",
                "Write 'keys' as `{ root: <name> }`, or leave it out.",
            )
            .with_member(keys_location.member),
        );

        return None;
    };

    for (key, _) in js_key_order(keys_members.iter()).filter(|(key, _)| key.as_str() != ROOT_KEY) {
        refusals.push(
            Refusal::new(
                target_refusal_code::OPTIONS_UNKNOWN,
                format!("The option 'keys.{key}' is not one this target knows; 'keys' takes 'root' only."),
                format!("Remove '{key}' from 'keys'."),
            )
            .with_member(keys_location.below(&[key]).member),
        );
    }

    let root = keys_members.get(ROOT_KEY)?;

    if let JsonValue::String(name) = root
        && !name.is_empty()
    {
        return Some(name.clone());
    }

    refusals.push(
        Refusal::new(
            refusal_code::OPTIONS_KEYS_ROOT_INVALID,
            format!(
                "The option 'keys.root' is {}, not a non-empty string.",
                stringify_json(root)
            ),
            "Set 'keys.root' to the name the first key segment takes, or leave it out for the api id.",
        )
        .with_member(keys_location.below(&[ROOT_KEY]).member),
    );

    None
}

fn refuse_unknown_option(key: &str, known_keys: &[&str]) -> Refusal {
    Refusal::new(
        target_refusal_code::OPTIONS_UNKNOWN,
        format!(
            "The option '{key}' is not one this target knows; it takes {}.",
            known_keys.join(", ")
        ),
        format!("Remove '{key}' from the target's `options`."),
    )
    .with_member(IrLocation::root().below(&[key]).member)
}

fn refused(refusals: Vec<Refusal>) -> Refused {
    Refused(refusals)
}
