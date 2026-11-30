//! The context of an operation module: named types are read through the schemas namespace.

use seampact_family_typescript::module_specifier_literal;
use seampact_ir::ContractIr;
use seampact_target::{ImportSpecifierStyle, Refusal, relative_module_specifier};

use crate::layout::{SCHEMAS_MODULE, SCHEMAS_NAMESPACE, TypesLayout};
use crate::type_expression::{NamedTypeStyle, TypeContext};

/// The type context of an operation module and the import lines it needs once written.
#[derive(Debug)]
pub struct OperationModuleContext<'run> {
    /// The context the module's declarations are written in.
    pub context: TypeContext<'run>,
    style: ImportSpecifierStyle,
}

impl OperationModuleContext<'_> {
    /// The import lines of the module at `from_module`: the schemas namespace, only when a
    /// declaration used it.
    #[must_use]
    pub fn import_lines(&self, from_module: &str) -> Vec<String> {
        if !self.context.is_namespace_used() {
            return Vec::new();
        }

        let specifier = relative_module_specifier(from_module, SCHEMAS_MODULE, self.style);

        vec![format!(
            "import type * as {SCHEMAS_NAMESPACE} from {};",
            module_specifier_literal(&specifier)
        )]
    }
}

/// The context of an operation module: named types are read through the schemas namespace,
/// imported only when the module uses one.
#[must_use]
pub fn operation_module_context<'run>(
    ir: &'run ContractIr,
    layout: &'run TypesLayout,
    refusals: &'run mut Vec<Refusal>,
    style: ImportSpecifierStyle,
) -> OperationModuleContext<'run> {
    OperationModuleContext {
        context: TypeContext::new(ir, layout, refusals, NamedTypeStyle::ThroughNamespace),
        style,
    }
}
