//! What one yup module being written uses, recorded as its declarations are rendered.

use indexmap::IndexSet;
use seampact_family_validators::{ModuleNamespace, ModuleSource, RulesMode, WireCheck};

/// How a module refers to a schema validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaReference {
    /// By its export name, from the schema module itself.
    Bare,
    /// Through the input schemas namespace, from the operation input module.
    InputNamespace,
}

/// The namespace a module imports the input schema validators under; validator exports end in
/// `Schema`, so none can take it.
pub const INPUT_SCHEMAS_NAMESPACE: &str = "inputSchemas";

/// A module's source and the names it takes from the yup support module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YupModuleSource {
    /// The declarations, the generated checks and the namespaces the module imports.
    pub source: ModuleSource,
    /// The names the module imports from the support module.
    pub support_names: IndexSet<&'static str>,
}

/// How a module refers to a schema validator, to a generated check and to the shared support, so
/// it can import what it uses, and which rules it renders.
#[derive(Debug)]
pub struct ModuleRendering {
    /// The rules the module renders.
    pub rules: RulesMode,
    reference: SchemaReference,
    wire_checks: IndexSet<WireCheck>,
    support_names: IndexSet<&'static str>,
    /// Whether the module referred to an input schema through the namespace.
    pub uses_input_schemas: bool,
    /// The namespaces the module imports.
    pub namespaces: Vec<ModuleNamespace>,
}

impl ModuleRendering {
    /// A rendering of a module that refers to schemas as `reference` says.
    #[must_use]
    pub fn new(rules: RulesMode, reference: SchemaReference) -> Self {
        Self {
            rules,
            reference,
            wire_checks: IndexSet::new(),
            support_names: IndexSet::new(),
            uses_input_schemas: false,
            namespaces: Vec::new(),
        }
    }

    /// The text that names the schema validator `export_name` in this module.
    pub fn refer_to_schema(&mut self, export_name: &str) -> String {
        match self.reference {
            SchemaReference::Bare => export_name.to_owned(),
            SchemaReference::InputNamespace => {
                self.uses_input_schemas = true;

                format!("{INPUT_SCHEMAS_NAMESPACE}.{export_name}")
            }
        }
    }

    /// Records that the module uses the generated `check` and names it.
    pub fn wire_check(&mut self, check: WireCheck) -> &'static str {
        self.wire_checks.insert(check);

        check.as_str()
    }

    /// Records that the module uses `name` of the support module and names it.
    pub fn support_name(&mut self, name: &'static str) -> &'static str {
        self.support_names.insert(name);

        name
    }

    /// The module's source, with what the rendering recorded.
    #[must_use]
    pub fn source(self, declarations: Vec<String>) -> YupModuleSource {
        YupModuleSource {
            source: ModuleSource {
                declarations,
                wire_checks: self.wire_checks,
                namespaces: self.namespaces,
            },
            support_names: self.support_names,
        }
    }
}
