//! The one import specifier style each group of linked entries generates in.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use seampact_cli_config::{CliProblem, Problems, entry_where, located_problem, unlocated_problem};
use seampact_target::{ImportSpecifierStyle, TargetRole};

use crate::entry_links::links_of;
use crate::planned_entry::PlannedEntry;
use crate::stop::Stop;

const MIXED_STYLES_CODE: &str = "link.importSpecifiers.mixed";

/// The order the styles are named in.
const STYLES: [ImportSpecifierStyle; 2] = [
    ImportSpecifierStyle::Js,
    ImportSpecifierStyle::Extensionless,
];

/// The entry ids asking for each style that one asks for.
type AskedBy<'plan> = Vec<(ImportSpecifierStyle, Vec<&'plan str>)>;

/// The style each entry generates in: the one its link group asks for, `.js` when no entry of
/// the group asks for one.
///
/// A server that states no style asks for `.js`; a client or a provider that states none has no
/// preference. The order of `planned` changes neither the styles nor the problems.
///
/// # Errors
///
/// [`Stop::Refused`] for the groups that ask for two styles: one problem per entry imported in
/// both, else one for the group.
pub fn import_specifier_styles(
    planned: &[PlannedEntry],
) -> Result<IndexMap<String, ImportSpecifierStyle>, Stop> {
    let mut styles = IndexMap::new();
    let mut problems = Vec::new();

    for group in link_groups(planned) {
        let members = members_of(&group, planned);
        let asked = by_style(members.iter().filter_map(|each| ask_of(each)));

        if asked.len() > 1 {
            problems.extend(mixed_styles_problems(&members, &asked));
            continue;
        }

        let style = asked.first().map(|(style, _)| *style).unwrap_or_default();

        styles.extend(group.into_iter().map(|id| (id.to_owned(), style)));
    }

    Problems::refuse_any(problems)?;

    Ok(styles)
}

/// The entry ids in groups joined by links, directly or through others, the groups and their ids
/// in id order.
fn link_groups(planned: &[PlannedEntry]) -> Vec<BTreeSet<&str>> {
    let mut groups: Vec<BTreeSet<&str>> = Vec::new();

    for each in planned {
        let mut group: BTreeSet<&str> = links_of(&each.settings)
            .into_iter()
            .map(|(_, provider_id)| provider_id)
            .collect();

        group.insert(each.settings.id.as_str());

        let (joined, apart): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|other| !other.is_disjoint(&group));

        group.extend(joined.into_iter().flatten());
        groups = apart;
        groups.push(group);
    }

    groups.sort();

    groups
}

fn members_of<'plan>(
    group: &BTreeSet<&str>,
    planned: &'plan [PlannedEntry],
) -> Vec<&'plan PlannedEntry> {
    let mut members: Vec<&PlannedEntry> = planned
        .iter()
        .filter(|each| group.contains(each.settings.id.as_str()))
        .collect();

    members.sort_by(|left, right| left.settings.id.cmp(&right.settings.id));

    members
}

/// The style `entry` asks its group for, with its id. A server that states none asks for `.js`,
/// the only specifiers a Node ES module server loads.
fn ask_of(entry: &PlannedEntry) -> Option<(ImportSpecifierStyle, &str)> {
    let stated = entry.target.metadata().import_specifiers;
    let asked = match entry.role {
        TargetRole::Server => Some(stated.unwrap_or_default()),
        TargetRole::Client | TargetRole::Provider => stated,
    };

    asked.map(|style| (style, entry.settings.id.as_str()))
}

fn by_style<'plan>(
    asks: impl Iterator<Item = (ImportSpecifierStyle, &'plan str)>,
) -> AskedBy<'plan> {
    let asks: Vec<_> = asks.collect();

    STYLES
        .into_iter()
        .map(|style| {
            let ids = asks.iter().filter(|(asked, _)| *asked == style);

            (style, ids.map(|(_, id)| *id).collect::<Vec<_>>())
        })
        .filter(|(_, ids)| !ids.is_empty())
        .collect()
}

/// The asks on the files of `entry_id`: its own, and one per link to it.
fn asked_of_files<'plan>(entry_id: &str, members: &[&'plan PlannedEntry]) -> AskedBy<'plan> {
    by_style(members.iter().flat_map(|&each| {
        let own = usize::from(each.settings.id == entry_id);
        let links = links_of(&each.settings)
            .into_iter()
            .filter(|(_, provider_id)| *provider_id == entry_id)
            .count();

        ask_of(each)
            .into_iter()
            .flat_map(move |ask| std::iter::repeat_n(ask, own + links))
    }))
}

/// One problem per entry of the group whose files are asked for in two styles; when the two
/// styles only meet through other entries, one for the group.
fn mixed_styles_problems(
    members: &[&PlannedEntry],
    asked_of_group: &AskedBy<'_>,
) -> Vec<CliProblem> {
    let problems: Vec<CliProblem> = members
        .iter()
        .filter_map(|each| {
            let id = each.settings.id.as_str();
            let asked = asked_of_files(id, members);

            (asked.len() > 1).then(|| shared_entry_problem(id, &asked))
        })
        .collect();

    if problems.is_empty() {
        return vec![joined_entries_problem(asked_of_group)];
    }

    problems
}

fn shared_entry_problem(entry_id: &str, asked: &AskedBy<'_>) -> CliProblem {
    located_problem(
        MIXED_STYLES_CODE,
        format!(
            "The entry '{entry_id}' is linked from entries that import its files differently: {}.",
            described(asked)
        ),
        &format!(
            "Give each group of entries its own '{entry_id}' entry, with its own 'out', and link each group to its own."
        ),
        entry_where(entry_id, None),
    )
}

fn joined_entries_problem(asked: &AskedBy<'_>) -> CliProblem {
    unlocated_problem(
        MIXED_STYLES_CODE,
        format!(
            "Entries joined by links import their files differently: {}.",
            described(asked)
        ),
        "Give each group of entries its own linked entries, each with its own 'out', and link each group to its own.",
    )
}

fn described(asked: &AskedBy<'_>) -> String {
    let described: Vec<String> = asked
        .iter()
        .map(|(style, asking)| {
            let ids: Vec<String> = asking.iter().map(|id| format!("'{id}'")).collect();

            format!(
                "{} import with '{}' specifiers",
                ids.join(", "),
                style.as_str()
            )
        })
        .collect();

    described.join("; ")
}

#[cfg(test)]
mod tests {
    use camino::Utf8PathBuf;
    use seampact_cli_config::format_problem;
    use seampact_gen_probe::{PROBE_PROVIDER, PROBE_SERVER, Probe};
    use seampact_target::{
        ArtefactSet, Generator, InstalledRuntimes, ResolvedLinkNeeds, TargetMetadata,
    };
    use serde_json::json;

    use super::*;

    static NEXT: Probe = Probe::new(TargetMetadata {
        role: TargetRole::Server,
        import_specifiers: Some(ImportSpecifierStyle::Extensionless),
        ..TargetMetadata::BASE
    });

    static FETCH: Probe = Probe::new(TargetMetadata {
        role: TargetRole::Client,
        ..TargetMetadata::BASE
    });

    /// A server stating no style.
    static HONO: &Probe = &PROBE_SERVER;

    static TYPES: &Probe = &PROBE_PROVIDER;

    const EXTENSIONLESS: ImportSpecifierStyle = ImportSpecifierStyle::Extensionless;
    const JS: ImportSpecifierStyle = ImportSpecifierStyle::Js;

    fn entry(id: &str, target: &'static dyn Generator, providers: &[&str]) -> PlannedEntry {
        let link: serde_json::Map<String, serde_json::Value> = providers
            .iter()
            .enumerate()
            .map(|(position, provider)| (format!("kind-{position}"), json!(provider)))
            .collect();
        let settings = serde_json::from_value(json!({"id": id, "use": "probe", "link": link}));

        PlannedEntry {
            settings: settings.unwrap(),
            root: Utf8PathBuf::from(id),
            target,
            role: target.metadata().role,
            artefacts: ArtefactSet::default(),
            needs: ResolvedLinkNeeds::default(),
            installed_runtimes: InstalledRuntimes::default(),
            apis: Vec::new(),
        }
    }

    /// The styles of `planned`, checked to be the same with the entries in the opposite order.
    fn styles_in_both_orders(
        mut planned: Vec<PlannedEntry>,
    ) -> Result<Vec<(String, ImportSpecifierStyle)>, Vec<String>> {
        let styles_of = |planned: &[PlannedEntry]| match import_specifier_styles(planned) {
            Ok(styles) => {
                let mut styles: Vec<(String, ImportSpecifierStyle)> = styles.into_iter().collect();

                styles.sort_by(|left, right| left.0.cmp(&right.0));

                Ok(styles)
            }
            Err(Stop::Refused(problems)) => {
                Err(problems.as_slice().iter().map(format_problem).collect())
            }
            Err(Stop::Failed(failure)) => panic!("the styles cannot fail: {failure}"),
        };
        let given = styles_of(&planned);

        planned.reverse();

        assert_eq!(styles_of(&planned), given, "with the entries reversed");

        given
    }

    fn styled(entries: &[(&str, ImportSpecifierStyle)]) -> Vec<(String, ImportSpecifierStyle)> {
        entries
            .iter()
            .map(|(id, style)| ((*id).to_owned(), *style))
            .collect()
    }

    fn mixed(problem: &str) -> String {
        format!("link.importSpecifiers.mixed: {problem}")
    }

    #[test]
    fn a_client_stating_no_style_takes_the_one_of_the_next_server_it_shares_types_with() {
        let styles = styles_in_both_orders(vec![
            entry("types", TYPES, &[]),
            entry("next", &NEXT, &["types"]),
            entry("fetch", &FETCH, &["types"]),
        ]);

        assert_eq!(
            styles,
            Ok(styled(&[
                ("fetch", EXTENSIONLESS),
                ("next", EXTENSIONLESS),
                ("types", EXTENSIONLESS),
            ]))
        );
    }

    #[test]
    fn a_server_stating_no_style_cannot_share_types_with_a_next_server() {
        let styles = styles_in_both_orders(vec![
            entry("types", TYPES, &[]),
            entry("next", &NEXT, &["types"]),
            entry("fetch", &FETCH, &["types"]),
            entry("hono", HONO, &["types"]),
        ]);

        assert_eq!(
            styles,
            Err(vec![mixed(
                "entry 'types': The entry 'types' is linked from entries that import its files \
                 differently: 'hono' import with 'js' specifiers; 'next' import with \
                 'extensionless' specifiers. Fix: Give each group of entries its own 'types' \
                 entry, with its own 'out', and link each group to its own."
            )])
        );
    }

    #[test]
    fn styles_meeting_only_through_a_client_are_refused_for_the_group() {
        let styles = styles_in_both_orders(vec![
            entry("types", TYPES, &[]),
            entry("validators", TYPES, &[]),
            entry("next", &NEXT, &["types"]),
            entry("fetch", &FETCH, &["types", "validators"]),
            entry("hono", HONO, &["validators"]),
        ]);

        assert_eq!(
            styles,
            Err(vec![mixed(
                "Entries joined by links import their files differently: 'hono' import with 'js' \
                 specifiers; 'next' import with 'extensionless' specifiers. Fix: Give each group \
                 of entries its own linked entries, each with its own 'out', and link each group \
                 to its own."
            )])
        );
    }

    #[test]
    fn a_stated_style_reaches_every_entry_of_a_chain_of_links() {
        let styles = styles_in_both_orders(vec![
            entry("types", TYPES, &[]),
            entry("next", &NEXT, &["types"]),
            entry("client", &FETCH, &["types"]),
            entry("queries", &FETCH, &["client"]),
        ]);

        assert_eq!(
            styles,
            Ok(styled(&[
                ("client", EXTENSIONLESS),
                ("next", EXTENSIONLESS),
                ("queries", EXTENSIONLESS),
                ("types", EXTENSIONLESS),
            ]))
        );
    }

    #[test]
    fn each_group_of_linked_entries_has_its_own_style() {
        let styles = styles_in_both_orders(vec![
            entry("web-types", TYPES, &[]),
            entry("web", &NEXT, &["web-types"]),
            entry("worker-types", TYPES, &[]),
            entry("worker", HONO, &["worker-types"]),
            entry("worker-client", &FETCH, &["worker-types"]),
            entry("admin-types", TYPES, &[]),
            entry("admin", &FETCH, &["admin-types"]),
        ]);

        assert_eq!(
            styles,
            Ok(styled(&[
                ("admin", JS),
                ("admin-types", JS),
                ("web", EXTENSIONLESS),
                ("web-types", EXTENSIONLESS),
                ("worker", JS),
                ("worker-client", JS),
                ("worker-types", JS),
            ]))
        );
    }
}
