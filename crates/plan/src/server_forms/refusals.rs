//! The refusals a native server target collects while it plans (`Refusals.php`): each reason
//! with its code, message and fix, one form refused once per place.

use seampact_target::{
    IrLocation, Refusal, TargetId, refusal_code::IR_VALUE_UNKNOWN, without_repeats,
};

use crate::server_forms::{Delivery, FormArrival, refuse_pending_form};

/// A fix text followed by the troubleshooting row of the generate refusals.
macro_rules! fix_with_code_row {
    ($fix:literal) => {
        concat!(
            $fix,
            " The code's row: https://jubasse.github.io/seampact/troubleshooting/generate/"
        )
    };
}

/// The fix of a form an operation uses.
pub const OPERATION_FIX: &str = fix_with_code_row!(
    "Ask the user first: remove the operation from the entry's `operations` filter."
);

/// The fix of an artefact switch of the entry, which no operation filter clears.
pub const ARTEFACT_SWITCH_FIX: &str = fix_with_code_row!(
    "Remove the switch from the entry's `artefacts`: the target then uses its default."
);

/// The fix of typed extension values, which no operation filter clears.
pub const EXTENSION_KEYS_FIX: &str = fix_with_code_row!(
    "Ask the user first: remove the api's `extensions` declarations and the extension values that use them."
);

/// The fix of absolute URLs, which no operation filter clears.
pub const ABSOLUTE_URLS_FIX: &str =
    fix_with_code_row!("Ask the user first: set `conventions.urls` to `relative`.");

/// The fix of an error that forbids caching, which no operation filter clears.
pub const ERROR_NO_STORE_FIX: &str = fix_with_code_row!(
    "Ask the user first: drop `sensitive` from the values in the error's params, or remove the operations that answer the error from `operations`."
);

/// The fix of an IR that breaks a rule the compiler guarantees.
const INCONSISTENT_FIX: &str =
    "Regenerate the IR with seampact: this document is not one it wrote.";

/// Why a native server target writes no file, collected while it plans.
///
/// The Composer-style package of the 1.x unknown-value fix is `seampact/<target>`.
#[derive(Debug, Clone)]
pub struct Refusals {
    target: TargetId,
    refusals: Vec<Refusal>,
}

impl Refusals {
    /// An empty collector for `target`, whose short name the messages carry.
    #[must_use]
    pub const fn new(target: TargetId) -> Self {
        Self {
            target,
            refusals: Vec::new(),
        }
    }

    /// Adds a refusal of `code` at `at`; the same code at the same place is kept once, at
    /// [`Refusals::into_refusals`].
    pub fn add(&mut self, code: &str, message: String, fix: &str, at: &IrLocation) {
        self.refusals.push(
            Refusal::new(code, message, fix)
                .with_operation(at.operation.clone())
                .with_member(&at.member),
        );
    }

    /// A form a later release, or a consumer, brings: `<form>.unsupported`, with the fix of an
    /// operation form.
    pub fn waiting(&mut self, form: &str, description: &str, at: &IrLocation, delivery: Delivery) {
        self.waiting_with_fix(form, description, at, delivery, OPERATION_FIX);
    }

    /// Adds the refusals another plan of the same contract gave, but for a place that has one already.
    pub fn add_at_free_places(&mut self, refusals: Vec<Refusal>) {
        for refusal in refusals {
            let is_taken = self.refusals.iter().any(|earlier| {
                earlier.operation == refusal.operation && earlier.member == refusal.member
            });

            if !is_taken {
                self.refusals.push(refusal);
            }
        }
    }

    /// A form a later release, or a consumer, brings, with the fix that suits it.
    pub fn waiting_with_fix(
        &mut self,
        form: &str,
        description: &str,
        at: &IrLocation,
        delivery: Delivery,
        fix: &str,
    ) {
        self.pending(form, description, at, FormArrival::Later(delivery), fix);
    }

    /// A form a named later release of the target brings, such as `laravel-3`.
    pub fn waiting_for_release(
        &mut self,
        form: &str,
        description: &str,
        at: &IrLocation,
        release: &'static str,
        fix: &str,
    ) {
        self.pending(form, description, at, FormArrival::InRelease(release), fix);
    }

    /// A form this release of the target does not generate, with its arrival.
    pub fn pending(
        &mut self,
        form: &str,
        description: &str,
        at: &IrLocation,
        arrival: FormArrival,
        fix: &str,
    ) {
        self.refusals.push(refuse_pending_form(
            form,
            description,
            at,
            arrival,
            self.target,
            fix,
        ));
    }

    /// An IR that breaks a rule the compiler guarantees, such as a reference to a missing
    /// schema.
    pub fn inconsistent(&mut self, code: &str, description: &str, at: &IrLocation) {
        self.add(code, format!("{description}."), INCONSISTENT_FIX, at);
    }

    /// A value this IR revision allows but this generator does not know.
    pub fn unknown_value(&mut self, at: &IrLocation, value: &str) {
        let target = self.target;

        self.add(
            IR_VALUE_UNKNOWN,
            format!("The value '{value}' is not one the {target} target knows."),
            &format!(
                "Update seampact/{target} to a release that reads this IR, or compile with the matching seampact version."
            ),
            at,
        );
    }

    /// Whether nothing is refused yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.refusals.is_empty()
    }

    /// The refusals in the order they were found, a code at one place once, the first kept.
    #[must_use]
    pub fn into_refusals(self) -> Vec<Refusal> {
        without_repeats(self.refusals)
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::OperationId;
    use seampact_target::GENERATE_TROUBLESHOOTING_URL;

    use super::*;

    const SYMFONY: TargetId = TargetId::new("symfony");

    #[test]
    fn one_form_is_refused_once_per_place() {
        let mut refusals = Refusals::new(SYMFONY);
        let first = IrLocation::operation_location(0, OperationId::from_static("getTask"))
            .below(&["paging"]);
        let second = IrLocation::operation_location(1, OperationId::from_static("listTasks"))
            .below(&["paging"]);

        refusals.waiting_for_release("paging", "Paging", &first, "symfony-3", OPERATION_FIX);
        refusals.waiting_for_release("paging", "Paging", &first, "symfony-3", OPERATION_FIX);
        refusals.waiting_for_release("paging", "Paging", &second, "symfony-3", OPERATION_FIX);

        let found = refusals.into_refusals();

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].member.as_deref(), Some("/operations/0/paging"));
        assert_eq!(found[1].member.as_deref(), Some("/operations/1/paging"));
    }

    #[test]
    fn the_refusals_of_another_plan_are_added_only_at_free_places() {
        let place = IrLocation::schema_location("Event");
        let mut other = Refusals::new(SYMFONY);

        other.waiting(
            "union",
            "A union",
            &place.below(&["tag"]),
            Delivery::Consumer,
        );
        other.waiting(
            "map",
            "A map",
            &place.below(&["values"]),
            Delivery::Consumer,
        );

        let mut refusals = Refusals::new(SYMFONY);

        refusals.waiting(
            "header",
            "A header tag",
            &place.below(&["tag"]),
            Delivery::Consumer,
        );
        refusals.add_at_free_places(other.into_refusals());

        let members: Vec<Option<String>> = refusals
            .into_refusals()
            .into_iter()
            .map(|refusal| refusal.member)
            .collect();

        assert_eq!(
            members,
            [
                Some("/schemas/Event/tag".to_owned()),
                Some("/schemas/Event/values".to_owned())
            ]
        );
    }

    #[test]
    fn a_pending_form_names_its_release_or_its_delivery() {
        let mut refusals = Refusals::new(SYMFONY);

        refusals.pending(
            "paging",
            "Paging",
            &IrLocation::root().below(&["a"]),
            FormArrival::InRelease("symfony-3"),
            OPERATION_FIX,
        );
        refusals.pending(
            "schema.union",
            "A union",
            &IrLocation::root().below(&["b"]),
            FormArrival::Later(Delivery::ContractNeed),
            OPERATION_FIX,
        );

        let found = refusals.into_refusals();

        assert_eq!(found[0].code, "paging.unsupported");
        assert_eq!(
            found[0].message,
            "Paging is not generated by the symfony target yet: symfony-3 generates it."
        );
        assert_eq!(
            found[1].message,
            "A union is not generated by the symfony target yet: it waits for a contract that needs it."
        );
    }

    #[test]
    fn the_same_code_at_two_members_is_two_refusals() {
        let mut refusals = Refusals::new(SYMFONY);

        refusals.waiting(
            "a",
            "A",
            &IrLocation::root().below(&["x"]),
            Delivery::Consumer,
        );
        refusals.waiting(
            "a",
            "A",
            &IrLocation::root().below(&["y"]),
            Delivery::Consumer,
        );

        assert_eq!(refusals.into_refusals().len(), 2);
    }

    #[test]
    fn an_unknown_value_names_the_target_and_its_package() {
        let mut refusals = Refusals::new(SYMFONY);

        refusals.unknown_value(&IrLocation::root().below(&["method"]), "trace");

        let found = refusals.into_refusals();

        assert_eq!(found[0].code, "ir.value.unknown");
        assert_eq!(
            found[0].message,
            "The value 'trace' is not one the symfony target knows."
        );
        assert_eq!(
            found[0].fix,
            "Update seampact/symfony to a release that reads this IR, or compile with the matching seampact version."
        );
    }

    #[test]
    fn an_inconsistent_ir_ends_its_message_with_a_full_stop() {
        let mut refusals = Refusals::new(SYMFONY);

        refusals.inconsistent(
            "format.undeclared",
            "The format 'x' is not declared",
            &IrLocation::root(),
        );

        let found = refusals.into_refusals();

        assert_eq!(found[0].message, "The format 'x' is not declared.");
        assert_eq!(found[0].member.as_deref(), Some(""));
    }

    #[test]
    fn the_fixes_end_with_the_generate_troubleshooting_row() {
        let row = format!(" The code's row: {GENERATE_TROUBLESHOOTING_URL}");

        for fix in [
            OPERATION_FIX,
            ARTEFACT_SWITCH_FIX,
            EXTENSION_KEYS_FIX,
            ABSOLUTE_URLS_FIX,
            ERROR_NO_STORE_FIX,
        ] {
            assert!(fix.ends_with(&row), "fix {fix}");
        }
    }
}
