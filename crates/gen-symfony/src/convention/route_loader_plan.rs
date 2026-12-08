//! The routes of one api as the loader registers them (`RouteLoaderFile.php`): each placeholder
//! named after its input property (`{taskId}`, a name over 32 characters a positional `{p2}`),
//! so the router builds a URL by name, while the boundary reads the raw path. Per path depth a
//! literal segment comes before a placeholder, since the router matches in registration order.
//! A static segment holding `{`, `}` or `?`, or one mixing a placeholder with text, is refused.

use seampact_ir::Operation;
use seampact_plan::server_forms::{Refusals, placeholder_names_of, placeholder_wire_name};
use seampact_target::{IrLocation, TargetFailure};

const SYNTAX_CHARACTERS: [char; 3] = ['{', '}', '?'];
const PATH_SEPARATOR: char = '/';
const MIXED_CODE: &str = "path.segment.mixed.unsupported";
const LITERAL_CODE: &str = "path.segment.literal.unsupported";
const MIXED_FIX: &str = "Give the parameter a segment of its own.";
const LITERAL_FIX: &str = "Remove those characters from the path.";

/// What a path segment is, in registration order: a literal sorts before a placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SegmentKind {
    Literal,
    Placeholder,
}

/// One route of the loader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoaderRoute {
    /// The operation's id.
    pub operation_id: String,
    /// The HTTP method, upper case.
    pub method: String,
    /// The Symfony path, mount included, its placeholders named.
    pub path: String,
}

/// The routes of the operations `placed` (each with its index in the IR), in the order the
/// loader registers them. An operation whose route cannot be written is left out, and refused
/// when the cause is its path.
///
/// # Errors
///
/// [`TargetFailure::Internal`] from `member_identifier`.
pub(crate) fn plan_loader_routes(
    placed: &[(usize, &Operation)],
    mount: &str,
    refusals: &mut Refusals,
    member_identifier: impl Fn(&str) -> Result<Option<String>, TargetFailure>,
) -> Result<Vec<LoaderRoute>, TargetFailure> {
    let mut planned: Vec<(Vec<SegmentKind>, usize, LoaderRoute)> = Vec::new();

    for (position, (index, operation)) in placed.iter().enumerate() {
        let at = IrLocation::operation_location(*index, operation.id.clone()).below(&["path"]);
        let Some((path, kinds)) =
            symfony_path(operation, mount, &at, refusals, &member_identifier)?
        else {
            continue;
        };

        planned.push((
            kinds,
            position,
            LoaderRoute {
                operation_id: operation.id.to_string(),
                method: operation.method.as_str().to_uppercase(),
                path,
            },
        ));
    }

    // PHP compares two arrays by their length first, then element by element.
    planned.sort_by(
        |(first_kinds, first_position, _), (second_kinds, second_position, _)| {
            first_kinds
                .len()
                .cmp(&second_kinds.len())
                .then_with(|| first_kinds.cmp(second_kinds))
                .then_with(|| first_position.cmp(second_position))
        },
    );

    Ok(planned.into_iter().map(|(_, _, route)| route).collect())
}

fn symfony_path(
    operation: &Operation,
    mount: &str,
    at: &IrLocation,
    refusals: &mut Refusals,
    member_identifier: &impl Fn(&str) -> Result<Option<String>, TargetFailure>,
) -> Result<Option<(String, Vec<SegmentKind>)>, TargetFailure> {
    let full_path = format!("{mount}{}", operation.path);
    let segments: Vec<&str> = full_path.split(PATH_SEPARATOR).collect();
    let mut identifiers: Vec<(String, Option<String>)> = Vec::new();

    for wire_name in segments
        .iter()
        .filter_map(|segment| placeholder_wire_name(segment))
    {
        identifiers.push((wire_name.to_owned(), member_identifier(wire_name)?));
    }

    // A parameter that yields no name is refused with its input type, so its route is only left
    // out here.
    let Some(placeholders) = placeholder_names_of(&segments, |wire_name| {
        identifiers
            .iter()
            .find(|(known, _)| known == wire_name)
            .and_then(|(_, identifier)| identifier.clone())
    }) else {
        return Ok(None);
    };
    let mut unplaced = placeholders.iter();
    let mut written = Vec::with_capacity(segments.len());
    let mut kinds = Vec::with_capacity(segments.len());

    for segment in &segments {
        if placeholder_wire_name(segment).is_some() {
            let Some(name) = unplaced.next() else {
                return Ok(None);
            };

            written.push(format!("{{{name}}}"));
            kinds.push(SegmentKind::Placeholder);

            continue;
        }

        if holds_placeholder(segment) {
            refusals.add(
                MIXED_CODE,
                format!(
                    "The path segment '{segment}' mixes a parameter with literal text, which the Symfony-based targets do not route, as on Laravel, Spring and the Node targets."
                ),
                MIXED_FIX,
                at,
            );

            return Ok(None);
        }

        if segment.contains(SYNTAX_CHARACTERS) {
            refusals.add(
                LITERAL_CODE,
                format!(
                    "The static path segment '{segment}' holds '{{', '}}' or '?', which Symfony's route syntax reads."
                ),
                LITERAL_FIX,
                at,
            );

            return Ok(None);
        }

        written.push((*segment).to_owned());
        kinds.push(SegmentKind::Literal);
    }

    Ok(Some((written.join("/"), kinds)))
}

// A `{`, then no brace, then a `}`: a placeholder inside the segment.
fn holds_placeholder(segment: &str) -> bool {
    segment.split('{').skip(1).any(|after| after.contains('}'))
}
