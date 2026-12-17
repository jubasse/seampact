//! The routes of one api as Laravel registers them (`RouteTable.php`): each placeholder named
//! after its input property and pinned to one whole segment, a segment Laravel's patterns read
//! as syntax refused by name, the registration order (literal segments before placeholders,
//! since Laravel matches in registration order), the route name, the access kind and the CSRF
//! decision, and the run-time defaults the entry's options set.

use std::cmp::Ordering;

use seampact_ir::{ContractIr, Operation};
use seampact_plan::server_forms::{
    AccessKind, Refusals, access_kind_of, is_signed, placeholder_names_of, placeholder_wire_name,
    reads_cookie, route_name,
};
use seampact_target::{IrLocation, TargetFailure};

use crate::convention::options::LaravelOptions;

/// The setting the app's own config adds, which the route table has no default for.
pub(crate) const PUBLIC_ORIGIN_SETTING: &str = "public_origin";

const ENV_PREFIX: &str = "SEAMPACT_";
const ENV_SEPARATOR: char = '_';
const PATH_SEPARATOR: char = '/';
const SYNTAX_CHARACTERS: [char; 3] = ['{', '}', '?'];
const PATH_MIXED_FORM: &str = "path.segment.mixed";
const PATH_LITERAL_FORM: &str = "path.segment.literal";
const PATH_FIX: &str =
    "Give the segment its own path parameter, or rename it without '{', '}' or '?'.";

/// What a path segment is, in registration order: a literal sorts before a placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SegmentKind {
    /// Static text.
    Literal,
    /// One whole `{name}`.
    Placeholder,
}

/// The handler a route calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RouteAction {
    /// The endpoints interface of the operation's resource, fully qualified.
    pub endpoints_class: String,
    /// The method of the operation on it.
    pub method_name: String,
}

/// One registered route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RouteEntry {
    /// The operation's id.
    pub operation_id: String,
    /// The HTTP method, lowercase.
    pub method: String,
    /// The Laravel pattern, mount included.
    pub uri: String,
    /// The placeholder names in path order.
    pub placeholders: Vec<String>,
    /// The name the route is registered under.
    pub route_name: String,
    /// The access the IR declares: `public`, `optional` or `identity`.
    pub access_tag: String,
    /// The kind the app's middleware list is chosen by.
    pub access_kind: AccessKind,
    /// Whether the operation is a signed request.
    pub signed: bool,
    /// Whether the route is registered without the CSRF middleware.
    pub cookieless: bool,
    /// The handler.
    pub action: RouteAction,
    segment_kinds: Vec<SegmentKind>,
}

/// The routes of an api, in the order the operations were added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RoutePlan {
    entries: Vec<RouteEntry>,
}

impl RoutePlan {
    /// Adds `entry`.
    pub(crate) fn push(&mut self, entry: RouteEntry) {
        self.entries.push(entry);
    }

    /// The routes in registration order: fewer segments first, then literal before placeholder
    /// at the first segment that differs; routes of one rank keep the order they were added in.
    pub(crate) fn ordered(&self) -> Vec<&RouteEntry> {
        let mut routes: Vec<&RouteEntry> = self.entries.iter().collect();

        routes.sort_by(|first, second| depth_order(first, second));

        routes
    }

    /// Whether a route is a signed request.
    pub(crate) fn any_signed(&self) -> bool {
        self.entries.iter().any(|entry| entry.signed)
    }

    /// Whether a route skips the CSRF middleware.
    pub(crate) fn any_cookieless(&self) -> bool {
        self.entries.iter().any(|entry| entry.cookieless)
    }

    /// Whether the plan has routes and every one of them skips the CSRF middleware.
    pub(crate) fn all_cookieless(&self) -> bool {
        !self.entries.is_empty() && self.entries.iter().all(|entry| entry.cookieless)
    }
}

// PHP compares arrays by their count first, then element by element.
fn depth_order(first: &RouteEntry, second: &RouteEntry) -> Ordering {
    first
        .segment_kinds
        .len()
        .cmp(&second.segment_kinds.len())
        .then_with(|| first.segment_kinds.cmp(&second.segment_kinds))
}

/// The route of `operation`, or `None` when a parameter yields no name (refused with its input
/// type) or a segment is refused here.
///
/// `member_identifier` is the target's identifier of a wire name, `None` when it yields none.
///
/// # Errors
///
/// [`TargetFailure::Internal`] from `member_identifier`.
pub(crate) fn plan_route(
    ir: &ContractIr,
    operation: &Operation,
    action: RouteAction,
    mount: &str,
    at: &IrLocation,
    refusals: &mut Refusals,
    member_identifier: impl Fn(&str) -> Result<Option<String>, TargetFailure>,
) -> Result<Option<RouteEntry>, TargetFailure> {
    let full_path = format!("{mount}{}", operation.path);
    let path_segments: Vec<&str> = full_path.split(PATH_SEPARATOR).collect();
    let identifiers = placeholder_identifiers(&path_segments, member_identifier)?;
    let lookup = |wire_name: &str| {
        identifiers
            .iter()
            .find(|(known, _)| known == wire_name)
            .and_then(|(_, identifier)| identifier.clone())
    };
    // A parameter that yields no name is refused with its input type, so its route is only left out here.
    let Some(placeholders) = placeholder_names_of(&path_segments, lookup) else {
        return Ok(None);
    };
    let Some((uri, segment_kinds)) = uri_of(&path_segments, &placeholders, at, refusals) else {
        return Ok(None);
    };
    let signed = is_signed(ir, operation);

    Ok(Some(RouteEntry {
        operation_id: operation.id.to_string(),
        method: operation.method.as_str().to_owned(),
        uri,
        placeholders,
        route_name: route_name(ir.api.id.as_str(), operation.id.as_str()),
        access_tag: operation.access.tag().to_owned(),
        access_kind: access_kind_of(ir, operation),
        signed,
        cookieless: signed || !reads_cookie(ir, operation),
        action,
        segment_kinds,
    }))
}

fn placeholder_identifiers(
    path_segments: &[&str],
    member_identifier: impl Fn(&str) -> Result<Option<String>, TargetFailure>,
) -> Result<Vec<(String, Option<String>)>, TargetFailure> {
    path_segments
        .iter()
        .filter_map(|segment| placeholder_wire_name(segment))
        .map(|wire_name| Ok((wire_name.to_owned(), member_identifier(wire_name)?)))
        .collect()
}

fn uri_of(
    path_segments: &[&str],
    placeholders: &[String],
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<(String, Vec<SegmentKind>)> {
    let mut unplaced = placeholders.iter();
    let mut written = Vec::with_capacity(path_segments.len());
    let mut kinds = Vec::with_capacity(path_segments.len());

    for segment in path_segments {
        if placeholder_wire_name(segment).is_some() {
            written.push(format!("{{{}}}", unplaced.next()?));
            kinds.push(SegmentKind::Placeholder);

            continue;
        }

        if holds_placeholder(segment) {
            refuse_segment(
                refusals,
                PATH_MIXED_FORM,
                &format!(
                    "The segment '{segment}' mixes a placeholder with literal text, which Laravel's patterns do not read as the contract does"
                ),
                at,
            );

            return None;
        }

        if segment.contains(SYNTAX_CHARACTERS) {
            refuse_segment(
                refusals,
                PATH_LITERAL_FORM,
                &format!(
                    "The static segment '{segment}' holds '{{', '}}' or '?', which Laravel's patterns read as syntax"
                ),
                at,
            );

            return None;
        }

        written.push((*segment).to_owned());
        kinds.push(SegmentKind::Literal);
    }

    Some((written.join("/"), kinds))
}

// `\{[^{}/]+\}` found anywhere in the segment.
fn holds_placeholder(segment: &str) -> bool {
    segment.split('{').skip(1).any(|after_open| {
        after_open
            .char_indices()
            .find(|(_, character)| matches!(*character, '}' | PATH_SEPARATOR))
            .is_some_and(|(name_length, character)| name_length > 0 && character == '}')
    })
}

fn refuse_segment(refusals: &mut Refusals, form: &str, description: &str, at: &IrLocation) {
    refusals.add(
        &format!("{form}.unsupported"),
        format!("{description}."),
        PATH_FIX,
        &at.below(&["path"]),
    );
}

/// One run-time default of the route table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RouteDefault {
    /// The setting's name.
    pub name: &'static str,
    /// Its value.
    pub value: SettingValue,
}

/// The value of a run-time default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingValue {
    /// A word of an option.
    Word(&'static str),
    /// A switch.
    Flag(bool),
}

/// The defaults the entry's options set, in the order the route table and the config write them.
pub(crate) fn route_defaults(options: &LaravelOptions) -> [RouteDefault; 4] {
    [
        RouteDefault {
            name: "responses",
            value: SettingValue::Word(options.responses.as_str()),
        },
        RouteDefault {
            name: "body_validation",
            value: SettingValue::Flag(options.body_validation),
        },
        RouteDefault {
            name: "framework_etag",
            value: SettingValue::Word(options.framework_etag.as_str()),
        },
        RouteDefault {
            name: "catch_all",
            value: SettingValue::Flag(options.catch_all),
        },
    ]
}

/// The prefix of the `env()` variables of the api's settings: `SEAMPACT_<API>_`, the api's id
/// split between a lowercase letter or digit and a capital, every other run of characters a
/// separator.
pub(crate) fn config_env_prefix(api_id: &str) -> String {
    let mut written = String::from(ENV_PREFIX);
    let mut previous: Option<char> = None;
    let mut in_separator_run = false;

    for character in api_id.chars() {
        if !character.is_ascii_alphanumeric() {
            if !in_separator_run {
                written.push(ENV_SEPARATOR);
            }

            in_separator_run = true;
            previous = Some(character);

            continue;
        }

        let starts_word = character.is_ascii_uppercase()
            && previous
                .is_some_and(|before| before.is_ascii_lowercase() || before.is_ascii_digit());

        if starts_word {
            written.push(ENV_SEPARATOR);
        }

        written.push(character.to_ascii_uppercase());
        in_separator_run = false;
        previous = Some(character);
    }

    written.push(ENV_SEPARATOR);

    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placeholder_among_literal_text_is_found_wherever_it_stands() {
        assert!(holds_placeholder("task-{id}"));
        assert!(holds_placeholder("{id}.json"));
        assert!(!holds_placeholder("{}"));
        assert!(!holds_placeholder("{a{"));
        assert!(!holds_placeholder("plain"));
    }

    #[test]
    fn the_env_prefix_splits_words_and_replaces_every_other_run() {
        assert_eq!(config_env_prefix("tasks"), "SEAMPACT_TASKS_");
        assert_eq!(config_env_prefix("taskBoard"), "SEAMPACT_TASK_BOARD_");
        assert_eq!(
            config_env_prefix("task-board.v2"),
            "SEAMPACT_TASK_BOARD_V2_"
        );
    }
}
