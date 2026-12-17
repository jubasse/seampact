//! The doc comment lines as Laravel Pint's `phpdoc_align` and `phpdoc_separation` leave them.

const PARAM_TAG: &str = "param";

/// The tags Pint keeps together without a blank line; any other tag, or a tag of another group,
/// is set apart.
const TAG_GROUPS: [&[&str]; 5] = [
    &["deprecated", "link", "see", "since"],
    &["author", "copyright", "license"],
    &["category", "package", "subpackage"],
    &["property", "property-read", "property-write"],
    &[PARAM_TAG, "return"],
];

/// `doc` with a blank line between the description and the first tag and between tags of
/// different groups, and each `@param` line aligned as `@param  type  $name  description`.
pub(crate) fn pint_doc_lines(doc: &[String]) -> Vec<String> {
    let mut written: Vec<String> = Vec::with_capacity(doc.len());
    let mut previous_tag: Option<&str> = None;

    for line in doc {
        let Some(tag) = tag_of(line) else {
            written.push(line.clone());

            continue;
        };

        let follows_text = written.last().is_some_and(|last| !last.is_empty());

        match previous_tag {
            Some(previous) if !are_together(previous, tag) => written.push(String::new()),
            None if follows_text => written.push(String::new()),
            Some(_) | None => {}
        }

        written.push(aligned(line, tag));
        previous_tag = Some(tag);
    }

    written
}

/// The tag a line opens (`param` for `@param int $x`), none for any other line.
fn tag_of(line: &str) -> Option<&str> {
    let after_at = line.strip_prefix('@')?;
    let name = after_at.split_whitespace().next()?;

    name.starts_with(|first: char| first.is_ascii_alphabetic())
        .then_some(name)
}

fn are_together(first: &str, second: &str) -> bool {
    first == second
        || TAG_GROUPS
            .iter()
            .any(|group| group.contains(&first) && group.contains(&second))
}

fn aligned(line: &str, tag: &str) -> String {
    if tag != PARAM_TAG {
        return line.to_owned();
    }

    let Some(rest) = line
        .strip_prefix('@')
        .and_then(|text| text.strip_prefix(tag))
    else {
        return line.to_owned();
    };
    let rest = rest.trim_start();
    let Some((type_text, after_type)) = split_type(rest) else {
        return line.to_owned();
    };
    let after_type = after_type.trim_start();
    let (name, description) = after_type
        .split_once(char::is_whitespace)
        .unwrap_or((after_type, ""));

    if !name.starts_with('$') {
        return line.to_owned();
    }

    let description = description.trim();

    if description.is_empty() {
        return format!("@{tag}  {type_text}  {name}");
    }

    format!("@{tag}  {type_text}  {name}  {description}")
}

/// The type at the start of `text`, which ends at the first whitespace outside brackets, and the
/// rest after it.
fn split_type(text: &str) -> Option<(&str, &str)> {
    let mut depth: usize = 0;

    for (index, character) in text.char_indices() {
        match character {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if character.is_whitespace() && depth == 0 => {
                return text.get(..index).zip(text.get(index..));
            }
            _ => {}
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    #[test]
    fn a_param_line_is_aligned_with_two_spaces_around_its_type() {
        assert_eq!(
            pint_doc_lines(&lines(&["@param array<string, Task> $body the body"])),
            ["@param  array<string, Task>  $body  the body"]
        );
        assert_eq!(
            pint_doc_lines(&lines(&["@param Request $request"])),
            ["@param  Request  $request"]
        );
    }

    #[test]
    fn a_blank_line_sets_the_first_tag_apart_from_the_description() {
        assert_eq!(
            pint_doc_lines(&lines(&[
                "Operation 'a'.",
                "@throws AError",
                "@throws BError"
            ])),
            ["Operation 'a'.", "", "@throws AError", "@throws BError"]
        );
    }

    #[test]
    fn tags_of_different_groups_are_separated_and_a_group_stays_together() {
        assert_eq!(
            pint_doc_lines(&lines(&["@param int $a", "@return int", "@throws AError"])),
            ["@param  int  $a", "@return int", "", "@throws AError"]
        );
    }

    #[test]
    fn a_doc_without_a_tag_and_a_param_without_a_name_stay_as_written() {
        assert_eq!(
            pint_doc_lines(&lines(&["Text.", "More.", "@param list<int>"])),
            ["Text.", "More.", "", "@param list<int>"]
        );
    }
}
