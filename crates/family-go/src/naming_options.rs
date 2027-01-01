//! The options of a Go target that rename its identifiers: `suffixes` and `escape` (ADR 0007 section 5).

use seampact_json::{JsonObject, JsonValue};
use seampact_naming::{Escape, EscapePosition, IdentifierOptions, Role, Suffixes, assert_segments};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, refusal_code};

pub(crate) const SUFFIXES_OPTION: &str = "suffixes";
pub(crate) const ESCAPE_OPTION: &str = "escape";
const POSITION_MEMBER: &str = "position";
const TEXT_MEMBER: &str = "text";

/// The naming the options of an entry ask for. A value Go cannot take is refused and keeps its default.
pub fn identifier_options(options: &JsonObject, refusals: &mut Refusals) -> IdentifierOptions {
    IdentifierOptions {
        suffixes: options
            .get(SUFFIXES_OPTION)
            .and_then(|written| suffixes_of(written, refusals)),
        escape: options
            .get(ESCAPE_OPTION)
            .and_then(|written| escape_of(written, refusals)),
        enum_case: None,
    }
}

fn suffixes_of(written: &JsonValue, refusals: &mut Refusals) -> Option<Suffixes> {
    let Some(words) = written.as_object() else {
        refuse_value(
            SUFFIXES_OPTION,
            "The option 'suffixes' is not an object.",
            "Write a word per role, such as `{ \"input\": \"request\" }`.",
            refusals,
        );

        return None;
    };
    let mut suffixes = Suffixes::new();

    for (role, word) in words {
        let suffix_role = role.parse::<Role>().ok().and_then(Role::suffix_role);
        let word = word
            .as_text()
            .filter(|word| assert_segments(&[(*word).to_owned()]).is_ok());

        match (suffix_role, word) {
            (Some(suffix_role), Some(word)) => {
                suffixes = suffixes.with(suffix_role, word);
            }
            (None, _) => refuse_value(
                SUFFIXES_OPTION,
                &format!("The option 'suffixes' names '{role}', which is no role with a suffix."),
                "Name input, output, query, headers, path, response, params, error, errors, item, value or endpoints.",
                refusals,
            ),
            (Some(_), None) => refuse_value(
                SUFFIXES_OPTION,
                &format!("The suffix of '{role}' is not a word of lowercase letters and digits."),
                "Write one word such as `request`.",
                refusals,
            ),
        }
    }

    Some(suffixes)
}

fn escape_of(written: &JsonValue, refusals: &mut Refusals) -> Option<Escape> {
    let escape = written.as_object().and_then(|members| {
        let position = match members.get(POSITION_MEMBER)?.as_text()? {
            "suffix" => EscapePosition::Suffix,
            "prefix" => EscapePosition::Prefix,
            _ => return None,
        };
        let text = members.get(TEXT_MEMBER)?.as_text()?;
        let is_word = !text.is_empty()
            && text
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_');

        (is_word && members.iter().count() == 2).then(|| Escape {
            position,
            text: text.to_owned(),
        })
    });

    let Some(escape) = escape else {
        refuse_value(
            ESCAPE_OPTION,
            "The option 'escape' is not a position and a text of letters, digits and `_`.",
            "Write `{ \"position\": \"suffix\", \"text\": \"_\" }`.",
            refusals,
        );

        return None;
    };

    // Go exports a name by its first letter, so any other start of a prefix would hide it.
    let hides_names = escape.position == EscapePosition::Prefix
        && !escape
            .text
            .starts_with(|first: char| first.is_ascii_uppercase());

    if hides_names {
        refuse_value(
            ESCAPE_OPTION,
            "The prefix of the option 'escape' does not start with an uppercase letter, so Go would not export the name.",
            "Start the prefix with an uppercase letter, or make it a suffix.",
            refusals,
        );

        return None;
    }

    Some(escape)
}

fn refuse_value(option: &str, message: &str, fix: &str, refusals: &mut Refusals) {
    refusals.add(
        refusal_code::OPTIONS_INVALID,
        message.to_owned(),
        fix,
        &IrLocation::root().below(&[option]),
    );
}
