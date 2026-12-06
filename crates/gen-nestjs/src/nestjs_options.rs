//! The `NestJS` target's own option `reply`, who writes a contract route's reply after step 10: the
//! handler wrapper (`handler`, the default) or the seampact reply interceptor (`interceptor`),
//! which lets the app's interceptors map the result first. The Node server library reads the
//! options every Node server target takes and calls [`check_reply_option`] for this one.

use seampact_json::{JsonObject, JsonValue};
use seampact_plan::target_options::{EnumeratedOption, read_optional_enumerated_option};
use seampact_target::Refusal;

use crate::refusal_code;

/// The key of the option.
pub const REPLY_KEY: &str = "reply";

/// Who writes a contract route's reply.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReplyMode {
    /// The handler wrapper, the mode of an entry that writes none.
    #[default]
    Handler,
    /// The seampact reply interceptor.
    Interceptor,
}

impl ReplyMode {
    /// The words of the `reply` option with their modes, in the order the refusal lists them.
    pub const VALUES: &'static [(&'static str, Self)] = &[
        (Self::Handler.as_str(), Self::Handler),
        (Self::Interceptor.as_str(), Self::Interceptor),
    ];

    /// The mode as the option writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Handler => "handler",
            Self::Interceptor => "interceptor",
        }
    }
}

const REPLY_OPTION: EnumeratedOption<ReplyMode> = EnumeratedOption::new(
    REPLY_KEY,
    ReplyMode::VALUES,
    refusal_code::OPTIONS_REPLY_INVALID,
)
.with_fix(
    "Set 'reply' to 'handler' (the default) or 'interceptor', which lets the app's interceptors map the result before seampact checks and writes it.",
);

/// Refuses a `reply` that is no mode, `options.reply.invalid` at the member; the Node server
/// library calls it after the options every Node server target takes.
pub fn check_reply_option(raw: &JsonObject, refusals: &mut Vec<Refusal>) {
    read_optional_enumerated_option(raw, &REPLY_OPTION, refusals);
}

/// The mode `raw` selects: the handler wrapper for options that are no object, leave out `reply` or
/// write a word that is no mode, which [`check_reply_option`] refuses.
#[must_use]
pub fn selected_reply_mode(raw: Option<&JsonValue>) -> ReplyMode {
    let Some(JsonValue::Object(members)) = raw else {
        return ReplyMode::default();
    };
    let written = members.get(REPLY_KEY).and_then(JsonValue::as_text);

    ReplyMode::VALUES
        .iter()
        .find(|(word, _)| Some(*word) == written)
        .map_or_else(ReplyMode::default, |(_, mode)| *mode)
}

#[cfg(test)]
mod tests {
    use seampact_family_node_server::{NodeServer, NodeServerOptions};
    use seampact_json::stringify_json;
    use seampact_target::{TargetDefinition, TargetFailure};
    use serde_json::json;

    use super::*;
    use crate::target::NESTJS_HANDLER_FRAMEWORK;

    const SERVER: NodeServer = NodeServer {
        framework: &NESTJS_HANDLER_FRAMEWORK,
    };

    fn raw(value: &serde_json::Value) -> Result<JsonValue, seampact_json::JsonError> {
        JsonValue::try_from(value.clone())
    }

    fn parsed(written: &JsonValue) -> Result<NodeServerOptions, Vec<Refusal>> {
        match SERVER.parse_options(Some(written)) {
            Ok(options) => Ok(options),
            Err(TargetFailure::Refused(refused)) => Err(refused.0),
            Err(TargetFailure::Internal(_)) => Err(Vec::new()),
        }
    }

    fn codes(refusals: Vec<Refusal>) -> Vec<String> {
        refusals.into_iter().map(|refusal| refusal.code).collect()
    }

    #[test]
    fn no_options_select_the_handler_reply_mode() {
        assert_eq!(selected_reply_mode(None), ReplyMode::Handler);
    }

    #[test]
    fn each_reply_mode_is_selected_and_the_node_server_options_are_read_with_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let written = raw(&json!({ "reply": "interceptor", "responses": "warn" }))?;
        let options = parsed(&written).map_err(|refusals| format!("{refusals:?}"))?;

        assert_eq!(selected_reply_mode(Some(&written)), ReplyMode::Interceptor);
        assert_eq!(options.responses.as_str(), "warn");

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
            let written = raw(&json!({ "reply": written }))?;
            let Err(refusals) = parsed(&written) else {
                return Err("a reply that is no mode was accepted".into());
            };
            let refusal = refusals.first().ok_or("no refusal")?;

            assert_eq!(refusal.code, "options.reply.invalid");
            assert_eq!(refusal.member.as_deref(), Some("/reply"));
            assert_eq!(
                refusal.message,
                format!("The option 'reply' is {text}, not one of handler, interceptor.")
            );
            assert_eq!(selected_reply_mode(Some(&written)), ReplyMode::Handler);
        }

        Ok(())
    }

    #[test]
    fn the_refusals_of_the_node_server_options_come_before_the_reply_refusal()
    -> Result<(), Box<dyn std::error::Error>> {
        let Err(refusals) = parsed(&raw(&json!({ "reply": 3, "catchAll": 4 }))?) else {
            return Err("invalid options were accepted".into());
        };

        assert_eq!(
            codes(refusals),
            ["options.catchAll.invalid", "options.reply.invalid"]
        );

        Ok(())
    }

    #[test]
    fn options_that_are_no_object_select_the_default_reply_and_are_refused_once()
    -> Result<(), Box<dyn std::error::Error>> {
        let written = raw(&json!(["reply"]))?;
        let Err(refusals) = parsed(&written) else {
            return Err("an array was accepted".into());
        };

        assert_eq!(codes(refusals), ["options.invalid"]);
        assert_eq!(selected_reply_mode(Some(&written)), ReplyMode::Handler);
        assert_eq!(stringify_json(&written), r#"["reply"]"#);

        Ok(())
    }
}
