//! The client options: `errorStyle`, how a method hands back a declared error.

use seampact_js::js_key_order;
use seampact_json::{JsonValue, stringify_json};
use seampact_target::{
    ClientErrorStyle, IrLocation, Refusal, Refused, refusal_code as target_refusal_code,
};
use serde::Deserialize;

use crate::refusal_code;

/// The only option name.
const ERROR_STYLE_KEY: &str = "errorStyle";

/// The style an entry without `errorStyle` gets.
const DEFAULT_ERROR_STYLE: ClientErrorStyle = ClientErrorStyle::Result;

/// Every style, as the option writes it, in the order the refusal lists them.
const ERROR_STYLES: [(&str, ClientErrorStyle); 2] = [
    ("result", ClientErrorStyle::Result),
    ("throw", ClientErrorStyle::Throw),
];

/// How a generated method hands back a declared error or an unexpected answer: as a result the
/// caller checks, or as a thrown `ContractError` carrying it. A network failure or a timeout
/// rejects in both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FetchClientOptions {
    /// How errors come back.
    pub error_style: ClientErrorStyle,
}

/// Accepts `{}` or `{ errorStyle: result | throw }`; any other key or value is refused by name.
/// Absent options read as `{}`.
///
/// # Errors
///
/// `options.invalid` for options that are not an object, `options.unknown` for each other key,
/// `options.errorStyle.invalid` for an `errorStyle` that is not a style.
pub fn parse_fetch_client_options(raw: Option<&JsonValue>) -> Result<FetchClientOptions, Refused> {
    let absent = JsonValue::object([]);

    let JsonValue::Object(options) = raw.unwrap_or(&absent) else {
        return Err(refused(
            Refusal::new(
                target_refusal_code::OPTIONS_INVALID,
                "The target options are not an object.",
                "Write the target's `options` as an object, or leave it out.",
            )
            .with_member(""),
        ));
    };

    let mut refusals: Vec<Refusal> = js_key_order(options.iter())
        .filter(|(key, _)| key.as_str() != ERROR_STYLE_KEY)
        .map(|(key, _)| refuse_unknown_option(key))
        .collect();

    let error_style = match options.get(ERROR_STYLE_KEY) {
        None => Some(DEFAULT_ERROR_STYLE),
        Some(written) => error_style_of(written),
    };

    let Some(error_style) = error_style else {
        refusals.push(refuse_invalid_error_style(options.get(ERROR_STYLE_KEY)));

        return Err(Refused(refusals));
    };

    if !refusals.is_empty() {
        return Err(Refused(refusals));
    }

    Ok(FetchClientOptions { error_style })
}

fn error_style_of(written: &JsonValue) -> Option<ClientErrorStyle> {
    let JsonValue::String(text) = written else {
        return None;
    };

    ERROR_STYLES
        .into_iter()
        .find(|(name, _)| name == text)
        .map(|(_, style)| style)
}

fn refuse_invalid_error_style(written: Option<&JsonValue>) -> Refusal {
    let names: Vec<&str> = ERROR_STYLES.iter().map(|(name, _)| *name).collect();
    let shown = written.map_or_else(|| "undefined".to_owned(), stringify_json);

    Refusal::new(
        refusal_code::OPTIONS_ERROR_STYLE_INVALID,
        format!(
            "The option '{ERROR_STYLE_KEY}' is {shown}, not one of {}.",
            names.join(", ")
        ),
        "Set 'errorStyle' to 'result' (the default) or 'throw'.",
    )
    .with_member(format!("/{ERROR_STYLE_KEY}"))
}

fn refuse_unknown_option(key: &str) -> Refusal {
    Refusal::new(
        target_refusal_code::OPTIONS_UNKNOWN,
        format!(
            "The option '{key}' is not one this target knows; it takes '{ERROR_STYLE_KEY}' only."
        ),
        format!("Remove '{key}' from the target's `options`."),
    )
    .with_member(IrLocation::root().below(&[key]).member)
}

fn refused(refusal: Refusal) -> Refused {
    Refused(vec![refusal])
}
