//! The artefacts a target declares and the set an entry switches on.

use std::fmt;

use serde::Serialize;

use crate::{Refusal, refusal_code};

/// Whether an artefact is on when the app config leaves it alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtefactDefault {
    /// On unless switched off.
    On,
    /// Off unless switched on.
    Off,
}

/// What happens to an artefact switched on whose needed artefact is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissingNeed {
    /// The entry is refused.
    Refuse,
    /// The artefact is left off, as `leftOffWithoutNeeds`.
    LeaveOff,
}

/// The id of an artefact a target declares, a constant of the family's table that both its
/// declaration and its `generate` use, so a typo does not compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArtefactId(&'static str);

impl ArtefactId {
    /// The id `id`, `^[a-z][A-Za-z0-9]*$`; the registry test checks every declared id.
    #[must_use]
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// The id as an app config writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ArtefactId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

/// The artefact whose document the target follows, `nativeDocs`.
pub const NATIVE_DOCS_ARTEFACT: ArtefactId = ArtefactId::new("nativeDocs");

/// The server boot check, `bootCheck`.
pub const BOOT_CHECK_ARTEFACT: ArtefactId = ArtefactId::new("bootCheck");

/// The access hooks a server target's boundary calls, `accessHooks`.
pub const ACCESS_HOOKS_ARTEFACT: ArtefactId = ArtefactId::new("accessHooks");

/// The route helpers module of a server target, `routeHelpers`.
pub const ROUTE_HELPERS_ARTEFACT: ArtefactId = ArtefactId::new("routeHelpers");

/// One artefact a target can write, switched by the app config's `artefacts` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArtefactDeclaration {
    /// The id an app config switches, `^[a-z][A-Za-z0-9]*$`.
    pub id: ArtefactId,
    /// Its state when the app config leaves it alone.
    pub default: ArtefactDefault,
    /// The artefacts it needs on.
    pub needs: &'static [ArtefactId],
    /// What happens when a needed artefact is off.
    pub missing_need: MissingNeed,
}

impl ArtefactDeclaration {
    /// The artefact `id`, on unless switched off, needing no other.
    #[must_use]
    pub const fn on(id: ArtefactId) -> Self {
        Self {
            id,
            default: ArtefactDefault::On,
            needs: &[],
            missing_need: MissingNeed::Refuse,
        }
    }

    /// The artefact `id`, off unless switched on, needing no other.
    #[must_use]
    pub const fn off(id: ArtefactId) -> Self {
        Self {
            id,
            default: ArtefactDefault::Off,
            needs: &[],
            missing_need: MissingNeed::Refuse,
        }
    }

    /// The artefact needing `needs` on, with what happens when one is off.
    ///
    /// In a `const fn`, `needs` is a named `const` slice: a slice literal there is a temporary,
    /// not a `'static` (`E0716`).
    #[must_use]
    pub const fn needing(
        mut self,
        needs: &'static [ArtefactId],
        missing_need: MissingNeed,
    ) -> Self {
        self.needs = needs;
        self.missing_need = missing_need;
        self
    }
}

/// The artefact ids an entry switches on, in the order the run planning selected them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ArtefactSet {
    ids: Vec<String>,
}

impl ArtefactSet {
    /// No artefact.
    pub const NONE: Self = Self { ids: Vec::new() };

    /// The set of `ids`, each kept once, in first-seen order.
    #[must_use]
    pub fn new(ids: impl IntoIterator<Item = String>) -> Self {
        let mut set = Self::NONE;

        for id in ids {
            if !set.contains(&id) {
                set.ids.push(id);
            }
        }

        set
    }

    /// True when the artefact named `name` is on; for a name read from data, such as the
    /// support matrix.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.ids.iter().any(|on| on == name)
    }

    /// True when the declared artefact `id` is on.
    #[must_use]
    pub fn is_on(&self, id: ArtefactId) -> bool {
        self.contains(id.as_str())
    }

    /// The ids, in selection order.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.ids.iter().map(String::as_str)
    }

    /// The ids in UTF-16 order, as the TypeScript's `[...set].sort()`.
    #[must_use]
    pub fn sorted(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.iter().collect();

        ids.sort_by(|left, right| left.encode_utf16().cmp(right.encode_utf16()));

        ids
    }
}

impl Serialize for ArtefactSet {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

/// One `artefact.unknown` refusal per requested id the target does not declare.
#[must_use]
pub fn refuse_undeclared_artefacts(
    requested: &ArtefactSet,
    declared: &[ArtefactDeclaration],
) -> Vec<Refusal> {
    let declared_ids: Vec<&str> = declared
        .iter()
        .map(|artefact| artefact.id.as_str())
        .collect();
    let listed = declared_ids.join(", ");

    requested
        .iter()
        .filter(|id| !declared_ids.contains(id))
        .map(|id| {
            Refusal::new(
                refusal_code::ARTEFACT_UNKNOWN,
                format!("The artefact '{id}' is not one this target declares ({listed})."),
                "Remove it from the target's `artefacts` entry, or use one of the declared ids.",
            )
        })
        .collect()
}

/// The problems of a target's artefact declarations: ids an app config cannot switch, repeats,
/// needs of itself or of an undeclared id, and an artefact on by default that needs one off by
/// default, which would refuse every app config that leaves both alone. Empty for a valid list;
/// the registry test runs it over every generator.
#[must_use]
pub fn artefact_declaration_problems(declared: &[ArtefactDeclaration]) -> Vec<String> {
    declared
        .iter()
        .enumerate()
        .flat_map(|(index, artefact)| {
            let earlier = declared.get(..index).unwrap_or_default();

            problems_of(artefact, earlier, declared)
        })
        .collect()
}

fn problems_of(
    artefact: &ArtefactDeclaration,
    earlier: &[ArtefactDeclaration],
    declared: &[ArtefactDeclaration],
) -> Vec<String> {
    let id = artefact.id;
    let mut problems = Vec::new();

    if !is_switchable_id(id.as_str()) {
        problems.push(format!(
            "'{id}' is no id an app config can switch ({ARTEFACT_ID_PATTERN})."
        ));
    }

    if earlier.iter().any(|other| other.id == id) {
        problems.push(format!("'{id}' is declared twice."));
    }

    for need in artefact.needs {
        let needed = declared.iter().find(|other| other.id == *need);

        if *need == id {
            problems.push(format!("'{id}' needs itself."));
        } else if let Some(needed) = needed {
            if artefact.default == ArtefactDefault::On && needed.default == ArtefactDefault::Off {
                problems.push(format!(
                    "'{id}' is on by default and needs '{need}', which is off by default."
                ));
            }
        } else {
            problems.push(format!("'{id}' needs '{need}', which is not declared."));
        }
    }

    problems
}

/// The pattern of an artefact id, `spec/src/config/app-config.ts#ARTEFACT_ID_PATTERN`.
const ARTEFACT_ID_PATTERN: &str = "^[a-z][A-Za-z0-9]*$";

fn is_switchable_id(id: &str) -> bool {
    let mut characters = id.chars();

    characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && characters.all(|rest| rest.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn artefact(
        id: &'static str,
        default: ArtefactDefault,
        needs: &'static [ArtefactId],
    ) -> ArtefactDeclaration {
        ArtefactDeclaration {
            id: ArtefactId::new(id),
            default,
            needs,
            missing_need: MissingNeed::Refuse,
        }
    }

    const DOCS: ArtefactId = ArtefactId::new("docs");
    const MISSING: ArtefactId = ArtefactId::new("missing");

    const NEEDING_DOCS: &[ArtefactId] = &[DOCS];

    // The declarations a library builds in a `const fn`, from named `const` slices.
    const fn declared_by_a_const_fn() -> [ArtefactDeclaration; 3] {
        [
            ArtefactDeclaration::on(DOCS),
            ArtefactDeclaration::off(MISSING),
            ArtefactDeclaration::off(ArtefactId::new("hooks"))
                .needing(NEEDING_DOCS, MissingNeed::LeaveOff),
        ]
    }

    #[test]
    fn the_const_constructors_write_the_declarations_they_name() {
        assert_eq!(
            declared_by_a_const_fn(),
            [
                artefact("docs", ArtefactDefault::On, &[]),
                artefact("missing", ArtefactDefault::Off, &[]),
                ArtefactDeclaration {
                    missing_need: MissingNeed::LeaveOff,
                    ..artefact("hooks", ArtefactDefault::Off, &[DOCS])
                },
            ]
        );
    }

    #[test]
    fn is_on_answers_for_a_declared_id_only_when_the_set_holds_it() {
        let set = ArtefactSet::new(["nativeDocs".to_owned(), "routes".to_owned()]);

        assert!(set.is_on(NATIVE_DOCS_ARTEFACT));
        assert!(set.is_on(ArtefactId::new("routes")));
        assert!(!set.is_on(DOCS));
        assert!(!ArtefactSet::NONE.is_on(NATIVE_DOCS_ARTEFACT));
    }

    #[test]
    fn names_every_declaration_problem() {
        let declared = [
            artefact("routes", ArtefactDefault::On, &[DOCS]),
            artefact("docs", ArtefactDefault::Off, &[DOCS, MISSING]),
            artefact("routes", ArtefactDefault::Off, &[]),
            artefact("Bad-id", ArtefactDefault::Off, &[]),
        ];

        assert_eq!(
            artefact_declaration_problems(&declared),
            [
                "'routes' is on by default and needs 'docs', which is off by default.",
                "'docs' needs itself.",
                "'docs' needs 'missing', which is not declared.",
                "'routes' is declared twice.",
                "'Bad-id' is no id an app config can switch (^[a-z][A-Za-z0-9]*$).",
            ]
        );
    }
}
