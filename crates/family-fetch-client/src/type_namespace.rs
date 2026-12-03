//! The name a generated module imports an output module's types by.

const NAMESPACE_SUFFIX: &str = "Types";

/// The namespace `module` is imported as: `operations/input` is imported as
/// `operationsInputTypes`; a module path is letters, digits, `-`, `_` and `/`.
#[must_use]
pub fn type_namespace_name(module: &str) -> String {
    let mut camel = String::new();
    let words = module
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());

    for (index, word) in words.enumerate() {
        if index == 0 {
            camel.push_str(word);

            continue;
        }

        let mut characters = word.chars();

        if let Some(first) = characters.next() {
            camel.push(first.to_ascii_uppercase());
            camel.push_str(characters.as_str());
        }
    }

    format!("{camel}{NAMESPACE_SUFFIX}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_the_words_of_a_module_path_in_camel_case() {
        assert_eq!(
            type_namespace_name("operations/input"),
            "operationsInputTypes"
        );
        assert_eq!(type_namespace_name("task-list_item"), "taskListItemTypes");
    }

    #[test]
    fn ignores_runs_and_edges_of_separators() {
        assert_eq!(type_namespace_name("/a//b-/"), "aBTypes");
        assert_eq!(type_namespace_name(""), "Types");
    }

    #[test]
    fn leaves_the_first_word_and_the_rest_of_each_word_as_written() {
        assert_eq!(type_namespace_name("Orders/ByID"), "OrdersByIDTypes");
    }

    #[test]
    fn splits_at_any_character_that_is_not_an_ascii_letter_or_digit() {
        assert_eq!(type_namespace_name("é/x"), "xTypes");
        assert_eq!(type_namespace_name("a😀b"), "aBTypes");
    }
}
