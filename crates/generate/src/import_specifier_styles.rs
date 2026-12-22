//! The one import specifier style each group of linked entries generates in.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use seampact_cli_config::{CliProblem, Problems, unlocated_problem};
use seampact_target::ImportSpecifierStyle;

use crate::entry_links::links_of;
use crate::planned_entry::PlannedEntry;
use crate::stop::Stop;

/// The entries of one link group that state each style.
type StatedBy<'plan> = IndexMap<ImportSpecifierStyle, Vec<&'plan str>>;

/// The style each entry generates in: the one the targets of its link group state, `.js` when
/// none of them states one.
///
/// A target that states no style has no preference. The order of `planned` changes neither the
/// styles nor the problems.
///
/// # Errors
///
/// [`Stop::Refused`] with one problem per group whose targets state two styles.
pub fn import_specifier_styles(
    planned: &[PlannedEntry],
) -> Result<IndexMap<String, ImportSpecifierStyle>, Stop> {
    let mut styles = IndexMap::new();
    let mut problems = Vec::new();

    for group in link_groups(planned) {
        let stated = stated_by(&group, planned);

        if stated.len() > 1 {
            problems.push(mixed_styles_problem(&stated));
            continue;
        }

        let style = stated.keys().next().copied().unwrap_or_default();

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

fn stated_by<'plan>(group: &BTreeSet<&'plan str>, planned: &[PlannedEntry]) -> StatedBy<'plan> {
    let mut stated = StatedBy::new();

    for &id in group {
        let own = planned
            .iter()
            .find(|each| each.settings.id == id)
            .and_then(|each| each.target.metadata().import_specifiers);

        if let Some(style) = own {
            stated.entry(style).or_default().push(id);
        }
    }

    stated
}

fn mixed_styles_problem(stated: &StatedBy<'_>) -> CliProblem {
    let described: Vec<String> = stated
        .iter()
        .map(|(style, stating)| {
            let ids: Vec<String> = stating.iter().map(|id| format!("'{id}'")).collect();
            let verb = if ids.len() == 1 { "states" } else { "state" };

            format!("{} {verb} '{}'", ids.join(", "), style.as_str())
        })
        .collect();

    unlocated_problem(
        "link.importSpecifiers.mixed",
        format!(
            "Linked entries generate in one import specifier style, and these state two: {}.",
            described.join("; ")
        ),
        "Link the entries of each style to providers of their own, each with its own 'out'.",
    )
}

#[cfg(test)]
mod tests {
    use camino::Utf8PathBuf;
    use seampact_cli_config::format_problem;
    use seampact_gen_probe::{PROBE_CLIENT, PROBE_SERVER, Probe};
    use seampact_target::{
        ArtefactSet, Generator, InstalledRuntimes, ResolvedLinkNeeds, TargetMetadata,
    };
    use serde_json::json;

    use super::*;

    static STATES_JS: Probe = Probe::new(TargetMetadata {
        import_specifiers: Some(ImportSpecifierStyle::Js),
        ..TargetMetadata::BASE
    });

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

    #[test]
    fn a_target_stating_no_style_takes_the_one_of_the_entry_it_shares_types_with() {
        let styles = styles_in_both_orders(vec![
            entry("types", &PROBE_SERVER, &[]),
            entry("next", &PROBE_CLIENT, &["types"]),
            entry("fetch", &PROBE_SERVER, &["types"]),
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
    fn a_stated_style_reaches_every_entry_of_a_chain_of_links() {
        let styles = styles_in_both_orders(vec![
            entry("types", &PROBE_SERVER, &[]),
            entry("client", &PROBE_SERVER, &["types"]),
            entry("queries", &PROBE_CLIENT, &["client"]),
        ]);

        assert_eq!(
            styles,
            Ok(styled(&[
                ("client", EXTENSIONLESS),
                ("queries", EXTENSIONLESS),
                ("types", EXTENSIONLESS),
            ]))
        );
    }

    #[test]
    fn each_group_of_linked_entries_has_its_own_style() {
        let styles = styles_in_both_orders(vec![
            entry("web-types", &PROBE_SERVER, &[]),
            entry("web", &PROBE_CLIENT, &["web-types"]),
            entry("worker-types", &PROBE_SERVER, &[]),
            entry("worker", &PROBE_SERVER, &["worker-types"]),
        ]);

        assert_eq!(
            styles,
            Ok(styled(&[
                ("web", EXTENSIONLESS),
                ("web-types", EXTENSIONLESS),
                ("worker", JS),
                ("worker-types", JS),
            ]))
        );
    }

    #[test]
    fn a_group_stating_two_styles_is_refused_naming_who_states_each() {
        let styles = styles_in_both_orders(vec![
            entry("types", &PROBE_SERVER, &[]),
            entry("next", &PROBE_CLIENT, &["types"]),
            entry("other-next", &PROBE_CLIENT, &["types"]),
            entry("node", &STATES_JS, &["types"]),
        ]);

        assert_eq!(
            styles,
            Err(vec![
                "link.importSpecifiers.mixed: Linked entries generate in one import specifier \
                 style, and these state two: 'next', 'other-next' state 'extensionless'; 'node' \
                 states 'js'. Fix: Link the entries of each style to providers of their own, each \
                 with its own 'out'."
                    .to_owned()
            ])
        );
    }
}
