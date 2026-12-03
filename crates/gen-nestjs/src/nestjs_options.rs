//! The `NestJS` target's options: those of every Node server target, and `reply`, who writes a
//! contract route's reply after step 10: the handler wrapper (`handler`, the default) or the
//! seampact reply interceptor (`interceptor`), which lets the app's interceptors map the result
//! first.

use seampact_family_node_server::{
    AcceptedNodeServerOptions, NodeServerOptions, parse_node_server_options,
};
use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_target::{Refusal, Refused};

use crate::refusal_code;

const REPLY_KEY: &str = "reply";

/// Who writes a contract route's reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyMode {
    /// The handler wrapper.
    Handler,
    /// The seampact reply interceptor.
    Interceptor,
}

impl ReplyMode {
    /// The mode as the option writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Handler => "handler",
            Self::Interceptor => "interceptor",
        }
    }
}

/// Every reply mode, in the order the refusal lists them.
const REPLY_MODES: [ReplyMode; 2] = [ReplyMode::Handler, ReplyMode::Interceptor];

/// The reply mode of an entry that writes none.
pub const DEFAULT_REPLY_MODE: ReplyMode = ReplyMode::Handler;

/// The options every Node server target takes, and the reply mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NestjsOptions {
    /// The options every Node server target takes.
    pub node_server: NodeServerOptions,
    /// Who writes a contract route's reply.
    pub reply: ReplyMode,
}

/// Accepts the Node server options and `reply: handler | interceptor`; any other key or value is
/// refused.
///
/// # Errors
///
/// The refusals of the Node server options, then `options.reply.invalid` for a `reply` that is no
/// mode.
pub fn parse_nestjs_options(raw: Option<&JsonValue>) -> Result<NestjsOptions, Refused> {
    let parsed = parse_node_server_options(
        raw,
        &AcceptedNodeServerOptions {
            compression: false,
            rules: false,
            target_keys: &[REPLY_KEY],
        },
    );
    let reply = reply_option_of(raw);
    let reply_mode = reply_mode_of(&reply);
    let mut refusals: Vec<Refusal> = Vec::new();

    if let Err(Refused(parse_refusals)) = &parsed {
        refusals.extend(parse_refusals.iter().cloned());
    }

    if reply_mode.is_none() {
        refusals.push(invalid_reply_refusal(&reply));
    }

    match (parsed, reply_mode) {
        (Ok(node_server), Some(reply)) => Ok(NestjsOptions { node_server, reply }),
        _ => Err(Refused(refusals)),
    }
}

/// The raw options without `reply`, which the Node server target of the reply mode parses; a
/// value that is no object stays as it is.
#[must_use]
pub fn without_reply_option(raw: &JsonValue) -> JsonValue {
    let JsonValue::Object(members) = raw else {
        return raw.clone();
    };
    let mut kept = JsonObject::new();

    for (key, value) in members.iter().filter(|(key, _)| key.as_str() != REPLY_KEY) {
        kept.insert(key.clone(), value.clone());
    }

    JsonValue::Object(kept)
}

/// The written `reply`, or the default mode when the options are no object or leave it out.
fn reply_option_of(raw: Option<&JsonValue>) -> JsonValue {
    match raw {
        Some(JsonValue::Object(members)) if members.contains_key(REPLY_KEY) => {
            members.get(REPLY_KEY).cloned().unwrap_or(JsonValue::Null)
        }
        _ => JsonValue::text(DEFAULT_REPLY_MODE.as_str()),
    }
}

fn reply_mode_of(value: &JsonValue) -> Option<ReplyMode> {
    REPLY_MODES
        .into_iter()
        .find(|mode| value.as_text() == Some(mode.as_str()))
}

fn invalid_reply_refusal(reply: &JsonValue) -> Refusal {
    let modes: Vec<&str> = REPLY_MODES.iter().map(|mode| mode.as_str()).collect();

    Refusal::new(
        refusal_code::OPTIONS_REPLY_INVALID,
        format!(
            "The option 'reply' is {}, not one of {}.",
            stringify_json(reply),
            modes.join(", ")
        ),
        "Set 'reply' to 'handler' (the default) or 'interceptor', which lets the app's interceptors map the result before seampact checks and writes it.",
    )
    .with_member(format!("/{REPLY_KEY}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn raw(value: &serde_json::Value) -> Result<JsonValue, seampact_json::JsonError> {
        JsonValue::try_from(value.clone())
    }

    fn codes(refused: Refused) -> Vec<String> {
        refused.0.into_iter().map(|refusal| refusal.code).collect()
    }

    #[test]
    fn no_options_read_as_the_default_reply_mode() {
        let parsed = parse_nestjs_options(None).map(|options| options.reply);

        assert_eq!(parsed, Ok(DEFAULT_REPLY_MODE));
    }

    #[test]
    fn each_reply_mode_is_read_and_the_node_server_options_with_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let written = raw(&json!({ "reply": "interceptor", "responses": "warn" }))?;
        let options =
            parse_nestjs_options(Some(&written)).map_err(|refused| format!("{refused:?}"))?;

        assert_eq!(options.reply, ReplyMode::Interceptor);
        assert_eq!(options.node_server.responses.as_str(), "warn");

        Ok(())
    }

    #[test]
    fn a_reply_that_is_no_mode_is_refused_with_its_json_text_at_the_member()
    -> Result<(), Box<dyn std::error::Error>> {
        for (written, text) in [
            (json!("Handler"), r#""Handler""#),
            (json!(1.5e21), "1.5e+21"),
            (json!(null), "null"),
            (json!(["handler"]), r#"["handler"]"#),
            (json!("a\u{2028}\"b"), "\"a\u{2028}\\\"b\""),
        ] {
            let Err(refused) = parse_nestjs_options(Some(&raw(&json!({ "reply": written }))?))
            else {
                return Err("a reply that is no mode was accepted".into());
            };
            let refusal = refused.0.first().ok_or("no refusal")?;

            assert_eq!(refusal.code, "options.reply.invalid");
            assert_eq!(refusal.member.as_deref(), Some("/reply"));
            assert_eq!(
                refusal.message,
                format!("The option 'reply' is {text}, not one of handler, interceptor.")
            );
        }

        Ok(())
    }

    #[test]
    fn the_refusals_of_the_node_server_options_come_before_the_reply_refusal()
    -> Result<(), Box<dyn std::error::Error>> {
        let Err(refused) = parse_nestjs_options(Some(&raw(&json!({ "reply": 3, "catchAll": 4 }))?))
        else {
            return Err("invalid options were accepted".into());
        };

        assert_eq!(
            codes(refused),
            ["options.catchAll.invalid", "options.reply.invalid"]
        );

        Ok(())
    }

    #[test]
    fn options_that_are_no_object_read_the_default_reply() -> Result<(), Box<dyn std::error::Error>>
    {
        let Err(refused) = parse_nestjs_options(Some(&raw(&json!(["reply"]))?)) else {
            return Err("an array was accepted".into());
        };

        assert_eq!(codes(refused), ["options.invalid"]);

        Ok(())
    }

    #[test]
    fn the_reply_member_leaves_the_options_and_the_other_members_keep_their_javascript_order()
    -> Result<(), Box<dyn std::error::Error>> {
        let written = raw(&json!({ "b": 1, "reply": "handler", "10": 2, "2": 3 }))?;

        assert_eq!(
            stringify_json(&without_reply_option(&written)),
            r#"{"2":3,"10":2,"b":1}"#
        );
        assert_eq!(without_reply_option(&JsonValue::Null), JsonValue::Null);
        assert_eq!(
            without_reply_option(&raw(&json!(["reply"]))?),
            raw(&json!(["reply"]))?
        );

        Ok(())
    }
}
