//! The one reader of an option that takes one of a fixed set of words, straight into its enum.

use seampact_json::{JsonObject, stringify_json};
use seampact_target::{IrLocation, Refusal};

/// How the message of a refused word lists the words of the option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordListing {
    /// `plain, loud`.
    Bare,
    /// `'plain', 'loud'`.
    Quoted,
}

/// One option that takes one of a fixed set of words: its key, the words with their values, and the
/// code of the refusal of a word outside the set.
#[derive(Debug, Clone, Copy)]
pub struct EnumeratedOption<Value: 'static> {
    key: &'static str,
    values: &'static [(&'static str, Value)],
    invalid_code: &'static str,
    fix: Option<&'static str>,
    listing: WordListing,
}

impl<Value> EnumeratedOption<Value> {
    /// An option read from `key`, whose words are `values` in the order the option lists them, and
    /// whose refusal of any other word has the code `invalid_code`.
    #[must_use]
    pub const fn new(
        key: &'static str,
        values: &'static [(&'static str, Value)],
        invalid_code: &'static str,
    ) -> Self {
        Self {
            key,
            values,
            invalid_code,
            fix: None,
            listing: WordListing::Bare,
        }
    }

    /// The same option whose refusal message quotes each listed word, `not one of 'plain', 'loud'`.
    #[must_use]
    pub const fn with_quoted_words(self) -> Self {
        Self {
            listing: WordListing::Quoted,
            ..self
        }
    }

    /// The same option whose refusal gives `fix` instead of the generic fix.
    #[must_use]
    pub const fn with_fix(self, fix: &'static str) -> Self {
        Self {
            fix: Some(fix),
            ..self
        }
    }

    /// The words of the option, in the order it lists them.
    pub fn words(&self) -> impl Iterator<Item = &'static str> {
        self.values.iter().map(|(word, _)| *word)
    }
}

/// The value the option writes in `raw`, `None` when it writes none or a word outside the set,
/// which is refused by the option's code.
pub fn read_optional_enumerated_option<Value: Copy>(
    raw: &JsonObject,
    option: &EnumeratedOption<Value>,
    refusals: &mut Vec<Refusal>,
) -> Option<Value> {
    let written = raw.get(option.key)?;
    let known = option
        .values
        .iter()
        .find(|(word, _)| written.as_text() == Some(*word));

    if let Some((_, value)) = known {
        return Some(*value);
    }

    refusals.push(refuse_invalid_word(option, &stringify_json(written)));

    None
}

/// The value the option writes in `raw`, its default when it writes none; a word outside the set is
/// refused by the option's code and reads as the default.
pub fn read_enumerated_option<Value: Copy + Default>(
    raw: &JsonObject,
    option: &EnumeratedOption<Value>,
    refusals: &mut Vec<Refusal>,
) -> Value {
    read_optional_enumerated_option(raw, option, refusals).unwrap_or_default()
}

fn refuse_invalid_word<Value>(option: &EnumeratedOption<Value>, written: &str) -> Refusal {
    let key = option.key;
    let listed = option.words().collect::<Vec<&str>>().join(", ");
    let fix = option
        .fix
        .map_or_else(|| format!("Set '{key}' to one of {listed}."), str::to_owned);
    let message_listed = match option.listing {
        WordListing::Bare => listed,
        WordListing::Quoted => option
            .words()
            .map(|word| format!("'{word}'"))
            .collect::<Vec<String>>()
            .join(", "),
    };

    Refusal::new(
        option.invalid_code,
        format!("The option '{key}' is {written}, not one of {message_listed}."),
        fix,
    )
    .with_member(IrLocation::root().below(&[key]).member)
}

#[cfg(test)]
mod tests {
    use seampact_json::JsonValue;

    use super::*;

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    enum Tone {
        #[default]
        Plain,
        Loud,
    }

    const TONE: EnumeratedOption<Tone> = EnumeratedOption::new(
        "tone",
        &[("plain", Tone::Plain), ("loud", Tone::Loud)],
        "options.tone.invalid",
    );

    fn object_of(members: &[(&str, JsonValue)]) -> JsonObject {
        JsonObject::from_members(members.iter().cloned())
    }

    #[test]
    fn a_listed_word_reads_as_its_value_and_an_absent_key_as_the_default() {
        let mut refusals: Vec<Refusal> = Vec::new();
        let loud = object_of(&[("tone", JsonValue::text("loud"))]);

        assert_eq!(
            read_enumerated_option(&loud, &TONE, &mut refusals),
            Tone::Loud
        );
        assert_eq!(
            read_enumerated_option(&object_of(&[]), &TONE, &mut refusals),
            Tone::Plain
        );
        assert_eq!(refusals, Vec::new());
    }

    #[test]
    fn a_word_outside_the_set_is_refused_with_the_option_code_and_the_listed_words() {
        let mut refusals = Vec::new();
        let quiet = object_of(&[("tone", JsonValue::text("quiet"))]);

        assert_eq!(
            read_enumerated_option(&quiet, &TONE, &mut refusals),
            Tone::Plain
        );

        let [refusal] = refusals.as_slice() else {
            panic!("expected one refusal, got {refusals:?}");
        };

        assert_eq!(refusal.code, "options.tone.invalid");
        assert_eq!(refusal.member.as_deref(), Some("/tone"));
        assert_eq!(
            refusal.message,
            "The option 'tone' is \"quiet\", not one of plain, loud."
        );
        assert_eq!(refusal.fix, "Set 'tone' to one of plain, loud.");
    }

    #[test]
    fn an_option_with_quoted_words_lists_them_quoted_in_the_message_only() {
        const QUOTED: EnumeratedOption<Tone> = TONE.with_quoted_words();

        let mut refusals = Vec::new();
        let quiet = object_of(&[("tone", JsonValue::text("quiet"))]);

        read_enumerated_option(&quiet, &QUOTED, &mut refusals);

        assert_eq!(
            refusals[0].message,
            "The option 'tone' is \"quiet\", not one of 'plain', 'loud'."
        );
        assert_eq!(refusals[0].fix, "Set 'tone' to one of plain, loud.");
    }

    #[test]
    fn the_optional_form_reads_none_for_an_absent_key_without_a_refusal() {
        let mut refusals: Vec<Refusal> = Vec::new();

        assert_eq!(
            read_optional_enumerated_option(&object_of(&[]), &TONE, &mut refusals),
            None
        );
        assert_eq!(refusals, Vec::new());
    }

    #[test]
    fn the_optional_form_refuses_a_non_text_value_and_reads_none() {
        let mut refusals = Vec::new();
        let number = object_of(&[("tone", JsonValue::Bool(true))]);

        assert_eq!(
            read_optional_enumerated_option(&number, &TONE, &mut refusals),
            None
        );
        assert_eq!(refusals.len(), 1);
    }

    #[test]
    fn an_option_with_its_own_fix_gives_it() {
        let mut refusals = Vec::new();
        let quiet = object_of(&[("tone", JsonValue::text("quiet"))]);
        let with_fix = TONE.with_fix("Write 'tone: loud', or drop 'tone'.");

        read_optional_enumerated_option(&quiet, &with_fix, &mut refusals);

        assert_eq!(refusals[0].fix, "Write 'tone: loud', or drop 'tone'.");
    }
}
