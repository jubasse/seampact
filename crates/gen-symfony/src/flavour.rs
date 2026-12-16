//! What a target that runs on the Symfony placement changes in it (`SymfonyFlavour.php`): the
//! row it reports as, the class its boundary subscriber extends, whether it accepts app input
//! rules, the framework routes its boot check accepts, the classes it names and writes beside
//! the placement's, and the services its bundle registers. The Symfony target is the plain
//! flavour; `api-platform` is another.

use seampact_code_model::{ApiLayout, Declaration, PhpClassFile, Statement};
use seampact_family_php::{BootCheckSwitches, PhpFramework, PhpOptions, read_input_rules_option};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::Refusals;
use seampact_target::{Refusal, TargetFailure};

use crate::convention::LoaderRoute;
use crate::php::{InputRulesSupport, PlacedOperation, SymfonyNames};

/// When a flavour generates the input rules interface the app implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputRulesPolicy {
    /// Always, as the Symfony target does.
    Always,
    /// Only with the transitional `inputRules` option, off by default, until the TypeScript oracle
    /// is retired and the rules are always written.
    WithOption,
}

impl InputRulesPolicy {
    /// What the flavour does for an entry with `options`.
    ///
    /// A value of the option that is not a boolean is pushed to `refusals` and reads as off.
    pub(crate) fn support(
        self,
        options: &PhpOptions,
        refusals: &mut Vec<Refusal>,
    ) -> InputRulesSupport {
        match self {
            Self::Always => InputRulesSupport::Accepted,
            Self::WithOption if read_input_rules_option(&options.own, refusals) => {
                InputRulesSupport::Accepted
            }
            Self::WithOption => InputRulesSupport::Refused,
        }
    }
}

/// A class of the tree with the file that names it.
pub type GeneratedClass = (PhpClassFile, Declaration);

/// What a flavour reads to claim its class names.
#[derive(Debug, Clone, Copy)]
pub struct FlavourClaim<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The kept operations that have names.
    pub operations: &'run [PlacedOperation<'run>],
}

/// What a flavour writes from: the placement's names, the routes, and what it claimed.
#[derive(Debug, Clone, Copy)]
pub struct FlavourInput<'run, Claimed> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The names of the placement's classes.
    pub names: &'run SymfonyNames,
    /// The kept operations that have names.
    pub operations: &'run [PlacedOperation<'run>],
    /// What the flavour claimed.
    pub claimed: &'run Claimed,
    /// The routes of the api's loader, in registration order.
    pub routes: &'run [LoaderRoute],
    /// The spaces of one indentation level of the files written.
    pub indent_spaces: usize,
    /// The boot check's switches, `None` when it is off.
    pub boot_check: Option<BootCheckSwitches>,
}

/// What a target that runs on the Symfony placement changes in it.
///
/// `Claimed` is what the flavour claims in the layout, handed back to its other functions.
#[derive(Debug, Clone, Copy)]
pub struct SymfonyFlavour<Claimed: 'static> {
    /// The target's framework: its id, release rows and runtime package.
    pub framework: &'static PhpFramework,
    /// The class its boundary subscriber extends, a class of the framework's runtime package.
    pub boundary_parent: &'static str,
    /// When it generates the input rules interface the app implements.
    pub input_rules: InputRulesPolicy,
    /// The controllers of a framework's own routes that the boot check accepts.
    pub framework_route_controllers: &'static [&'static str],
    /// Claims the flavour's class names in the layout.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub claim:
        fn(&FlavourClaim<'_>, &mut ApiLayout, &mut Refusals) -> Result<Claimed, TargetFailure>,
    /// The classes the flavour adds beside the placement's.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
    pub files: fn(&FlavourInput<'_, Claimed>) -> Result<Vec<GeneratedClass>, TargetFailure>,
    /// The statements the bundle's `loadExtension` runs after its own services, naming each
    /// class through the bundle's file.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
    pub bundle_statements:
        fn(&mut PhpClassFile, &FlavourInput<'_, Claimed>) -> Result<Vec<Statement>, TargetFailure>,
}
